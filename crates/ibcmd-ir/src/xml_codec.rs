//! Single-pass, schema-driven Designer XML codec (`Designer XML <-> IrObject`).
//!
//! Emits exact native Designer XML formatting (UTF-8 BOM, CRLF, tab indentation,
//! self-closing empty tags, profile `version="2.20"/"2.21"/"2.22"`, `xmlns:pal`
//! only for `>= V8_5_1`) directly from [`ResolvedSchema`].

use anyhow::{Result, anyhow, bail};
use ibcmd_format_schema::md_object::WriteTarget;
use ibcmd_format_schema::{ObjectKind, ProfileId, ResolvedSchema, ValueKind, XmlEmptyStyle};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::ir::{
    IrObject, IrValue, LocalizedText, MapResolver, PictureIr, RefResolver, XdtoPackageRef,
    check_profile_representability, check_schema_representability, validate_profile_compatibility,
};
use crate::wire::{is_uuid, to_lf};

const UTF8_BOM: &str = "\u{feff}";

const XML_HEADER_2_20: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
    "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" ",
    "xmlns:app=\"http://v8.1c.ru/8.2/managed-application/core\" ",
    "xmlns:cfg=\"http://v8.1c.ru/8.1/data/enterprise/current-config\" ",
    "xmlns:cmi=\"http://v8.1c.ru/8.2/managed-application/cmi\" ",
    "xmlns:ent=\"http://v8.1c.ru/8.1/data/enterprise\" ",
    "xmlns:lf=\"http://v8.1c.ru/8.2/managed-application/logform\" ",
    "xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" ",
    "xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\" ",
    "xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" ",
    "xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" ",
    "xmlns:web=\"http://v8.1c.ru/8.1/data/ui/colors/web\" ",
    "xmlns:win=\"http://v8.1c.ru/8.1/data/ui/colors/windows\" ",
    "xmlns:xen=\"http://v8.1c.ru/8.3/xcf/enums\" ",
    "xmlns:xpr=\"http://v8.1c.ru/8.3/xcf/predef\" ",
    "xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" ",
    "xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" ",
    "xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" ",
    "version=\"2.20\">\r\n",
);

const XML_HEADER_2_21_PREFIX: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
    "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" ",
    "xmlns:app=\"http://v8.1c.ru/8.2/managed-application/core\" ",
    "xmlns:cfg=\"http://v8.1c.ru/8.1/data/enterprise/current-config\" ",
    "xmlns:cmi=\"http://v8.1c.ru/8.2/managed-application/cmi\" ",
    "xmlns:ent=\"http://v8.1c.ru/8.1/data/enterprise\" ",
    "xmlns:lf=\"http://v8.1c.ru/8.2/managed-application/logform\" ",
    "xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\" ",
    "xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" ",
    "xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\" ",
    "xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" ",
    "xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" ",
    "xmlns:web=\"http://v8.1c.ru/8.1/data/ui/colors/web\" ",
    "xmlns:win=\"http://v8.1c.ru/8.1/data/ui/colors/windows\" ",
    "xmlns:xen=\"http://v8.1c.ru/8.3/xcf/enums\" ",
    "xmlns:xpr=\"http://v8.1c.ru/8.3/xcf/predef\" ",
    "xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" ",
    "xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" ",
    "xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" ",
    "version=\"",
);

// ---------------------------------------------------------------------------
// Minimal DOM helper for strict parsing
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct XmlNode {
    pub local: String,
    pub prefix: String,
    pub attrs: Vec<(String, String)>,
    pub text: String,
    pub children: Vec<XmlNode>,
    /// Local `xmlns[:prefix]` declarations, followed by any nonstandard
    /// inherited binding needed to interpret the type attribute.
    pub namespaces: Vec<(String, String)>,
    /// Resolved namespace URI of a QName-valued `<Type>`/`<TypeSet>` text.
    pub type_name_namespace: Option<String>,
}

impl XmlNode {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// Standard spelling or the local name retained by detached metadata nodes.
    /// Codecs that resolve the namespace explicitly use `namespace_uri` instead.
    pub(crate) fn xsi_type_attr(&self) -> Option<&str> {
        self.attr("xsi:type").or_else(|| self.attr("type"))
    }

    pub(crate) fn namespace_uri<'a>(
        &'a self,
        prefix: &str,
        ancestors: &[&'a [(String, String)]],
    ) -> Option<&'a str> {
        self.namespaces
            .iter()
            .chain(ancestors.iter().rev().flat_map(|ns| ns.iter()))
            .find(|(declared, _)| declared == prefix)
            .map(|(_, uri)| uri.as_str())
            .or_else(|| standard_namespace(prefix))
    }

    pub fn child(&self, local: &str) -> Option<&XmlNode> {
        self.children.iter().find(|c| c.local == local)
    }

    pub fn child_text(&self, local: &str) -> Option<&str> {
        self.child(local).map(|child| child.text.as_str())
    }
}

fn resolve_type_namespaces(node: &mut XmlNode, ancestors: &[XmlNode]) {
    // A typed value can be nested several levels below its XSI declaration.
    // Retain just the binding needed by the attribute when decoding the node
    // on its own. Local declarations take precedence over inherited ones.
    for (key, _) in &node.attrs {
        if let Some(prefix) = key.strip_suffix(":type")
            && !node.namespaces.iter().any(|(name, _)| name == prefix)
            && let Some(binding) = ancestors
                .iter()
                .rev()
                .flat_map(|parent| &parent.namespaces)
                .find(|(name, _)| name == prefix)
            && Some(binding.1.as_str()) != standard_namespace(prefix)
        {
            node.namespaces.push(binding.clone());
        }
    }
    if !ibcmd_schema::metadata_storage_facts::type_description_name_member(&node.local) {
        return;
    }
    let Some((prefix, _)) = node.text.trim().split_once(':') else {
        return;
    };
    node.type_name_namespace = node
        .namespaces
        .iter()
        .chain(
            ancestors
                .iter()
                .rev()
                .flat_map(|ancestor| ancestor.namespaces.iter()),
        )
        .find(|(name, _)| name == prefix)
        .map(|(_, uri)| uri.clone());
}

pub(crate) fn parse_xml_root(bytes: &[u8]) -> Result<XmlNode> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let text = std::str::from_utf8(bytes).map_err(|e| anyhow!("XML is not UTF-8: {e}"))?;
    let mut reader = Reader::from_str(text);
    let mut stack: Vec<XmlNode> = Vec::new();
    let mut root: Option<XmlNode> = None;

    let make_node = |e: &BytesStart<'_>, reader: &Reader<&[u8]>| -> Result<XmlNode> {
        let qname = String::from_utf8(e.name().as_ref().to_vec())?;
        let (prefix, local) = qname
            .rsplit_once(':')
            .map_or(("", qname.as_str()), |(prefix, local)| (prefix, local));
        let mut attrs = Vec::new();
        let mut namespaces = Vec::new();
        for attr in e.attributes().with_checks(false) {
            let attr = attr?;
            let key = String::from_utf8(attr.key.as_ref().to_vec())?;
            let val = attr
                .decode_and_unescape_value(reader.decoder())?
                .into_owned();
            if key == "xmlns" {
                namespaces.push((String::new(), val));
            } else if let Some(prefix) = key.strip_prefix("xmlns:") {
                namespaces.push((prefix.to_owned(), val));
            } else {
                attrs.push((key, val));
            }
        }
        Ok(XmlNode {
            local: local.to_owned(),
            prefix: prefix.to_owned(),
            attrs,
            text: String::new(),
            children: Vec::new(),
            namespaces,
            type_name_namespace: None,
        })
    };

    loop {
        match reader.read_event()? {
            Event::Start(e) => {
                stack.push(make_node(&e, &reader)?);
            }
            Event::Empty(e) => {
                let mut node = make_node(&e, &reader)?;
                resolve_type_namespaces(&mut node, &stack);
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(node);
                } else {
                    root = Some(node);
                }
            }
            Event::Text(e) => {
                let s = e.decode()?;
                push_xml_text(&mut stack, &quick_xml::escape::unescape(&s)?);
            }
            Event::CData(e) => push_xml_text(&mut stack, &e.decode()?),
            Event::GeneralRef(e) => {
                if let Some(top) = stack.last_mut() {
                    if let Some(ch) = e.resolve_char_ref()? {
                        top.text.push(ch);
                    } else {
                        let name = e.decode()?;
                        let resolved = match name.as_ref() {
                            "amp" => "&",
                            "lt" => "<",
                            "gt" => ">",
                            "quot" => "\"",
                            "apos" => "'",
                            other => bail!("unsupported XML entity reference `&{other};`"),
                        };
                        top.text.push_str(resolved);
                    }
                }
            }
            Event::End(_) => {
                let mut finished = stack.pop().ok_or_else(|| anyhow!("unbalanced XML end"))?;
                resolve_type_namespaces(&mut finished, &stack);
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(finished);
                } else {
                    root = Some(finished);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }

    root.ok_or_else(|| anyhow!("empty XML document"))
}

// ---------------------------------------------------------------------------
// Metadata XML Decode / Encode
// ---------------------------------------------------------------------------

/// Decodes a Designer `<MetaDataObject>` XML file into [`IrObject`] using `ResolvedSchema`.
///
/// When `strict_unknown` is `true`, any XML child inside `<Properties>` that is
/// not declared in `ResolvedSchema(kind, profile)` fails closed.
/// Qualified CommonCommand group and picture names stay unbound until an
/// indexed writer resolves them. Use the resolver variant for eager binding.
pub fn decode_metadata_xml(
    bytes: &[u8],
    kind: ObjectKind,
    profile: ProfileId,
    strict_unknown: bool,
) -> Result<IrObject> {
    decode_metadata_xml_with_resolver(
        bytes,
        kind,
        profile,
        strict_unknown,
        &crate::command_storage::StandaloneText,
    )
}

/// Decodes Designer `<MetaDataObject>` XML with explicit reference/type resolver.
pub fn decode_metadata_xml_with_resolver(
    bytes: &[u8],
    kind: ObjectKind,
    profile: ProfileId,
    strict_unknown: bool,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let doc = parse_xml_root(bytes)?;
    decode_metadata_xml_node(&doc, kind, profile, strict_unknown, resolver)
}

const STANDARD_XML_NAMESPACES: &[(&str, &str)] = &[
    ("xs", "http://www.w3.org/2001/XMLSchema"),
    ("v8", "http://v8.1c.ru/8.1/data/core"),
    ("xsi", "http://www.w3.org/2001/XMLSchema-instance"),
    ("v8ui", "http://v8.1c.ru/8.1/data/ui"),
    ("app", "http://v8.1c.ru/8.2/managed-application/core"),
    ("cfg", "http://v8.1c.ru/8.1/data/enterprise/current-config"),
    ("ent", "http://v8.1c.ru/8.1/data/enterprise"),
    ("xr", "http://v8.1c.ru/8.3/xcf/readable"),
    ("xen", "http://v8.1c.ru/8.3/xcf/enums"),
    ("style", "http://v8.1c.ru/8.1/data/ui/style"),
    ("web", "http://v8.1c.ru/8.1/data/ui/colors/web"),
    ("win", "http://v8.1c.ru/8.1/data/ui/colors/windows"),
    ("lf", "http://v8.1c.ru/8.2/managed-application/logform"),
    ("cmi", "http://v8.1c.ru/8.2/managed-application/cmi"),
    ("sys", "http://v8.1c.ru/8.1/data/ui/fonts/system"),
    ("xpr", "http://v8.1c.ru/8.3/xcf/predef"),
];

pub fn standard_namespace(prefix: &str) -> Option<&'static str> {
    if prefix == "pal" {
        return Some("http://v8.1c.ru/8.1/data/ui/colors/palette");
    }
    STANDARD_XML_NAMESPACES
        .iter()
        .find_map(|(p, uri)| (*p == prefix).then_some(*uri))
}

fn root_prefix(uri: &str) -> Option<&'static str> {
    STANDARD_XML_NAMESPACES
        .iter()
        .find_map(|(p, u)| (*u == uri).then_some(*p))
}

/// Returns the owner of a top-level localized property whose codec expands
/// logical LF on write. Both XML readers must normalize the physical text
/// while references such as &#xD; are still separate events.
pub fn localized_text_owner<'a, T>(
    parents: &'a [T],
    field: &str,
    local: impl Fn(&'a T) -> &'a str,
) -> Option<&'a str> {
    let [root, owner, props, _, item] = parents else {
        return None;
    };
    let owner = local(owner);
    (field == "content"
        && local(root) == "MetaDataObject"
        && local(props) == "Properties"
        && local(item) == "item"
        && ObjectKind::ALL.iter().any(|kind| {
            kind.xml_name() == owner && crate::db_object_codec::db_wire_spec(*kind).is_none()
        }))
    .then_some(owner)
}

// Common metadata expands logical LF on write. Normalize physical line
// endings before appending character references: &#xD; is data. DB objects
// and nested typed values retain their literal CRLF.
fn push_xml_text(stack: &mut [XmlNode], text: &str) {
    if let Some((node, parents)) = stack.split_last_mut() {
        // Normalize physical line endings while a character reference is
        // still a distinct event. A later pass cannot distinguish &#xD; + LF.
        if text.contains('\r')
            && let [_, owner, _] = parents
            && ibcmd_schema::metadata_kind::is_descriptor_comment(&owner.local, &node.local)
        {
            node.text.push_str(&to_lf(text));
            return;
        }
        if text.contains('\r')
            && localized_text_owner(parents, &node.local, |parent| &parent.local).is_some()
        {
            node.text.push_str(&to_lf(text));
        } else {
            node.text.push_str(text);
        }
    }
}

/// Decodes an already parsed `<MetaDataObject>` DOM node directly, without
/// serializing it back to XML and parsing again.
pub fn decode_metadata_xml_node(
    doc: &XmlNode,
    kind: ObjectKind,
    profile: ProfileId,
    strict_unknown: bool,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    if doc.local != "MetaDataObject" {
        bail!("expected <MetaDataObject>, got <{}>", doc.local);
    }
    let obj_node = doc
        .child(kind.xml_name())
        .ok_or_else(|| anyhow!("missing <{}> root element", kind.xml_name()))?;
    let object = decode_xml_object_node(
        obj_node,
        kind,
        profile,
        strict_unknown,
        resolver,
        &[&doc.namespaces],
    )?;
    validate_profile_compatibility(&object, profile)?;
    Ok(object)
}

/// A sparse XML patch keeps the generated type identities of its active row.
/// The ordinary XML decoder still requires a complete InternalInfo section.
pub fn decode_xml_patch(
    node: &XmlNode,
    active: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<IrObject> {
    let object = decode_xml_object_node_with_types(
        node,
        active.kind,
        profile,
        true,
        resolver,
        &[],
        Some(&active.generated_types),
    )?;
    validate_profile_compatibility(&object, profile)?;
    Ok(object)
}

fn decode_xml_object_node(
    obj_node: &XmlNode,
    kind: ObjectKind,
    profile: ProfileId,
    strict_unknown: bool,
    resolver: &dyn RefResolver,
    ancestor_namespaces: &[&[(String, String)]],
) -> Result<IrObject> {
    decode_xml_object_node_with_types(
        obj_node,
        kind,
        profile,
        strict_unknown,
        resolver,
        ancestor_namespaces,
        None,
    )
}

fn decode_xml_object_node_with_types(
    obj_node: &XmlNode,
    kind: ObjectKind,
    profile: ProfileId,
    strict_unknown: bool,
    resolver: &dyn RefResolver,
    ancestor_namespaces: &[&[(String, String)]],
    active_types: Option<&[crate::ir::GeneratedTypeIr]>,
) -> Result<IrObject> {
    let schema = ResolvedSchema::resolve_cached(kind, profile);
    let uuid = obj_node
        .attr("uuid")
        .ok_or_else(|| anyhow!("<{}> missing uuid attribute", kind.xml_name()))?;

    let is_strict_ws_client = kind == ObjectKind::WebSocketClient;
    if is_strict_ws_client {
        validate_websocket_client_node_shape(obj_node, uuid)?;
    }

    let mut object = IrObject::new(kind, uuid);

    let mut obj_namespaces: Vec<&[(String, String)]> =
        Vec::with_capacity(ancestor_namespaces.len() + 2);
    obj_namespaces.extend_from_slice(ancestor_namespaces);
    obj_namespaces.push(&obj_node.namespaces);

    if let Some(types) = active_types {
        object.generated_types = types.to_vec();
    } else if !schema.produced_types.is_empty() {
        let internal = obj_node
            .child("InternalInfo")
            .ok_or_else(|| anyhow!("<{}> missing <InternalInfo>", kind.xml_name()))?;
        if kind == ObjectKind::ExchangePlan {
            let id = internal
                .child_text("ThisNode")
                .map(str::trim)
                .filter(|id| is_uuid(id))
                .ok_or_else(|| anyhow!("missing or invalid ExchangePlan ThisNode"))?;
            object.this_node = Some(id.to_ascii_lowercase());
        }
        for child in &internal.children {
            if child.local != "GeneratedType" {
                continue;
            }
            let Some(category) = child.attr("category") else {
                continue;
            };
            if !schema
                .produced_types
                .iter()
                .any(|spec| spec.category == category)
            {
                continue;
            }
            let type_id = child
                .child_text("TypeId")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    anyhow!(
                        "<{}> GeneratedType `{category}` missing TypeId",
                        kind.xml_name()
                    )
                })?;
            let value_id = child
                .child_text("ValueId")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    anyhow!(
                        "<{}> GeneratedType `{category}` missing ValueId",
                        kind.xml_name()
                    )
                })?;
            object.set_generated_type(category, type_id, value_id);
        }
        if !internal.children.is_empty() || crate::db_object_codec::db_wire_spec(kind).is_none() {
            for spec in schema.produced_types {
                if object.generated_type(spec.category).is_none() {
                    bail!(
                        "<{}> missing GeneratedType `{}` in <InternalInfo>",
                        kind.xml_name(),
                        spec.category
                    );
                }
            }
        }
    }

    let props = obj_node
        .child("Properties")
        .ok_or_else(|| anyhow!("<{}> missing <Properties>", kind.xml_name()))?;

    let mut prop_namespaces = obj_namespaces.clone();
    prop_namespaces.push(&props.namespaces);
    let declared_style_type = props.child_text("Type").map(str::trim);

    let mut seen_props = if is_strict_ws_client {
        Some(std::collections::HashSet::new())
    } else {
        None
    };
    for child in &props.children {
        let Some(spec) = schema.field_by_xml(&child.local) else {
            if strict_unknown {
                bail!(
                    "{kind:?}@{profile:?}: unrecognized XML property <{}>",
                    child.local
                );
            }
            continue;
        };
        if let Some(seen) = seen_props.as_mut()
            && !seen.insert(child.local.as_str())
        {
            bail!("WebSocketClient duplicate property {}", child.local);
        }
        if is_strict_ws_client && !object.is_adopted() {
            validate_websocket_client_property(child, spec.value_kind)?;
        }
        let value = decode_xml_field(
            child,
            spec.value_kind,
            declared_style_type,
            kind,
            resolver,
            &prop_namespaces,
        )?;
        // A cube resource inherits BasicFeature but its wire projection
        // omits LinkByType. Do not silently discard an explicit link.
        if kind == ObjectKind::ExternalDataSourceCubeResource
            && matches!(value, IrValue::LinkByType(Some(_)))
        {
            bail!("ExternalDataSourceCubeResource cannot store LinkByType");
        }
        object.set(spec.id, value);
    }

    // The versioned EnumValue tuple always carries a colour, even when
    // the optional Designer property is absent.
    if let Some(spec) = schema.field(ibcmd_format_schema::enum_object::F_ENUM_VALUE_COLOR)
        && object.get(spec.id).is_none()
    {
        object.set(
            spec.id,
            IrValue::parse_text(spec.value_kind, spec.xml.default_xml)?,
        );
    }

    if is_strict_ws_client && !object.is_adopted() {
        for spec in schema.xml_fields_iter() {
            if matches!(
                spec.brace,
                ibcmd_format_schema::BraceSlot::HeaderBelonging
                    | ibcmd_format_schema::BraceSlot::HeaderExtendedObject
                    | ibcmd_format_schema::BraceSlot::HeaderActionOnConfigurationObjectMissing
            ) {
                continue;
            }
            if object.get(spec.id).is_none() {
                bail!(
                    "WebSocketClient missing required property <{}>",
                    spec.xml.tag
                );
            }
        }
    }

    // Adopted `Constant` omitting `<Type>` inherits its base configuration's `Type` if available.
    if kind == ObjectKind::Constant
        && object.is_adopted()
        && object
            .get(ibcmd_format_schema::basic_feature::F_TYPE)
            .is_none()
        && let Some(base_id) = object
            .get(ibcmd_format_schema::md_object::F_EXTENDED_OBJECT)
            .and_then(IrValue::as_str)
        && let Some(inherited) = resolver.external_constant_pattern(base_id)
    {
        object.set(
            ibcmd_format_schema::basic_feature::F_TYPE,
            IrValue::TypePattern(inherited),
        );
    }

    if let Some(child_objects) = obj_node.child("ChildObjects") {
        let mut child_ns = obj_namespaces.clone();
        child_ns.push(&child_objects.namespaces);
        if let Some(db_spec) = crate::db_object_codec::db_wire_spec(kind) {
            decode_db_child_objects(
                child_objects,
                db_spec,
                profile,
                strict_unknown,
                resolver,
                &child_ns,
                &mut object,
            )?;
        } else if ibcmd_format_schema::basic_tabular_section::is_tabular_section_kind(kind) {
            for child in &child_objects.children {
                if child.local != "Attribute" {
                    if strict_unknown {
                        bail!(
                            "{kind:?}@{profile:?}: unexpected child <{}> in <ChildObjects>",
                            child.local
                        );
                    }
                    continue;
                }
                object.children.push(decode_xml_object_node(
                    child,
                    ibcmd_format_schema::basic_tabular_section::tabular_section_attribute_kind(
                        kind,
                    ),
                    profile,
                    strict_unknown,
                    resolver,
                    &child_ns,
                )?);
            }
        } else if let Some(child_tag) = schema.child_xml_tag {
            for child in &child_objects.children {
                if child.local != child_tag {
                    if strict_unknown {
                        bail!(
                            "{kind:?}@{profile:?}: unexpected child <{}> in <ChildObjects>",
                            child.local
                        );
                    }
                    continue;
                }
                object.child_names.push(child.text.trim().to_owned());
            }
        } else if kind == ObjectKind::FilterCriterion {
            for child in &child_objects.children {
                match child.local.as_str() {
                    "Form" => {
                        object.owned_refs.push(crate::ir::OwnedChildRefIr {
                            kind: ObjectKind::Form,
                            xml_tag: "Form".to_owned(),
                            short_name: child.text.trim().to_owned(),
                            uuid: String::new(),
                        });
                    }
                    "Command" => {
                        object.children.push(decode_xml_object_node(
                            child,
                            ObjectKind::FilterCriterionCommand,
                            profile,
                            strict_unknown,
                            resolver,
                            &child_ns,
                        )?);
                    }
                    other if strict_unknown => {
                        bail!("{kind:?}@{profile:?}: unexpected child <{other}> in <ChildObjects>");
                    }
                    _ => {}
                }
            }
        } else if kind == ObjectKind::SettingsStorage {
            for child in &child_objects.children {
                match child.local.as_str() {
                    "Form" => {
                        object.owned_refs.push(crate::ir::OwnedChildRefIr {
                            kind: ObjectKind::Form,
                            xml_tag: "Form".to_owned(),
                            short_name: child.text.trim().to_owned(),
                            uuid: String::new(),
                        });
                    }
                    "Template" => {
                        object.owned_refs.push(crate::ir::OwnedChildRefIr {
                            kind: ObjectKind::Template,
                            xml_tag: "Template".to_owned(),
                            short_name: child.text.trim().to_owned(),
                            uuid: String::new(),
                        });
                    }
                    other if strict_unknown => {
                        bail!("{kind:?}@{profile:?}: unexpected child <{other}> in <ChildObjects>");
                    }
                    _ => {}
                }
            }
        } else if !schema.inline_children.is_empty() {
            for child in &child_objects.children {
                let Some(spec) = schema
                    .inline_children
                    .iter()
                    .find(|spec| spec.xml_tag == child.local)
                else {
                    if strict_unknown {
                        bail!(
                            "{kind:?}@{profile:?}: unexpected child <{}> in <ChildObjects>",
                            child.local
                        );
                    }
                    continue;
                };
                let child_obj = decode_xml_object_node(
                    child,
                    spec.kind,
                    profile,
                    strict_unknown,
                    resolver,
                    &child_ns,
                )?;
                object.children.push(child_obj);
            }
        }
    }

    crate::command_storage::bind_command(&mut object, resolver)?;
    crate::service_storage::bind(&mut object, resolver)?;
    let mut header = crate::ir::header_from_fields(&object, schema, &object.uuid);
    if kind == ObjectKind::Enum
        && object.is_adopted()
        && obj_node.child("InternalInfo").is_some_and(|internal| {
            internal.children.iter().any(|field| {
                field.local == "PropertyState"
                    && field.child_text("Property") == Some("ManagerModule")
                    && field.child_text("State") == Some("Extended")
            })
        })
    {
        let guid = ibcmd_format_schema::extension_properties::guid_for("Enum", "ManagerModule")
            .expect("Enum manager module");
        header
            .property_states
            .push((guid.into(), crate::PropertyState::Extended));
    }
    object.header = Some(header);
    Ok(object)
}

fn validate_websocket_client_node_shape(obj_node: &XmlNode, uuid: &str) -> Result<()> {
    if obj_node.attrs.len() != 1 || obj_node.attr("uuid").is_none() {
        bail!("WebSocketClient requires only its UUID attribute");
    }
    if !is_uuid(uuid) {
        bail!("WebSocketClient invalid UUID `{uuid}`");
    }
    if !obj_node.text.trim().is_empty() {
        bail!("WebSocketClient unsupported object or Properties text/attributes");
    }
    let props_count = obj_node
        .children
        .iter()
        .filter(|child| child.local == "Properties")
        .count();
    if props_count != 1 {
        bail!("WebSocketClient duplicate Properties");
    }
    let props = obj_node
        .child("Properties")
        .ok_or_else(|| anyhow!("WebSocketClient missing <Properties>"))?;
    if !props.attrs.is_empty() || !props.text.trim().is_empty() {
        bail!("WebSocketClient unsupported object or Properties text/attributes");
    }
    for child in &obj_node.children {
        if child.local == "Properties" {
            continue;
        }
        if child.local == "InternalInfo"
            && child.attrs.is_empty()
            && child.text.trim().is_empty()
            && child
                .children
                .iter()
                .all(|entry| entry.local == "PropertyState")
        {
            continue;
        }
        if child.local == "ChildObjects"
            && child.children.is_empty()
            && child.attrs.is_empty()
            && child.text.trim().is_empty()
        {
            continue;
        }
        bail!("WebSocketClient unsupported child collection");
    }
    Ok(())
}

fn validate_websocket_client_property(node: &XmlNode, kind: ValueKind) -> Result<()> {
    match kind {
        ValueKind::Bool | ValueKind::UInt | ValueKind::Str | ValueKind::Int
            if !node.children.is_empty() || !node.attrs.is_empty() =>
        {
            bail!("WebSocketClient {} must be a scalar", node.local);
        }
        ValueKind::Localized => {
            if !node.attrs.is_empty() || !node.text.trim().is_empty() {
                bail!("WebSocketClient invalid {}", node.local);
            }
            for entry in &node.children {
                if entry.local != "item"
                    || !entry.attrs.is_empty()
                    || !entry.text.trim().is_empty()
                    || entry.children.len() != 2
                {
                    bail!("WebSocketClient invalid {} item", node.local);
                }
                for (field, name) in entry.children.iter().zip(["lang", "content"]) {
                    if field.local != name || !field.attrs.is_empty() || !field.children.is_empty()
                    {
                        bail!("WebSocketClient invalid {} {name}", node.local);
                    }
                }
            }
        }
        ValueKind::KeyValueStringList => {}
        _ => {}
    }
    Ok(())
}

fn decode_xml_xdto_qname(
    node: &XmlNode,
    ancestor_namespaces: &[&[(String, String)]],
) -> Result<IrValue> {
    let value = node.text.trim();
    if value.is_empty() {
        return Ok(IrValue::XdtoQName {
            namespace: String::new(),
            name: String::new(),
        });
    }
    let (prefix, name) = value.split_once(':').unwrap_or(("", value));
    let namespace = node
        .namespace_uri(prefix, ancestor_namespaces)
        .ok_or_else(|| anyhow!("undeclared XML prefix in {value:?}"))?;
    Ok(IrValue::XdtoQName {
        namespace: namespace.to_owned(),
        name: name.to_owned(),
    })
}

// Designer XDTO packages historically match the local name, including
// aliased prefixes. Keep this broader lookup confined to package values.
fn xdto_package_type(node: &XmlNode) -> Option<&str> {
    node.attrs.iter().find_map(|(k, v)| {
        (k == "type" || k.rsplit_once(':').is_some_and(|(_, local)| local == "type"))
            .then_some(v.as_str())
    })
}

fn decode_xml_xdto_packages(node: &XmlNode) -> Result<IrValue> {
    let mut items = Vec::new();
    for item in &node.children {
        if item.local != "Item" {
            continue;
        }
        let Some(value) = item.child("Value") else {
            continue;
        };
        let spelled = value.text.trim();
        match xdto_package_type(value) {
            Some("xr:MDObjectRef") => items.push(XdtoPackageRef::Reference(spelled.to_owned())),
            Some("xs:string") => items.push(XdtoPackageRef::Namespace(spelled.to_owned())),
            other => bail!("unsupported XDTOPackages item type {other:?}"),
        }
    }
    Ok(IrValue::XdtoPackages(items))
}

/// Resolve both the attribute and its QName value in the scope where
/// they occur. A nearer binding shadows a declaration on the document.
fn list_type_matches(
    node: &XmlNode,
    parents: &[&XmlNode],
    ancestors: &[&[(String, String)]],
    expected_prefix: &str,
    expected_local: &str,
) -> bool {
    let [(key, value)] = node.attrs.as_slice() else {
        return false;
    };
    let (value_prefix, local) = value.split_once(':').unwrap_or(("", value));
    // MetadataXml stores attribute local names. The extension compiler and
    // export audit pass its detached object, without the document bindings.
    if key == "type" && ancestors.first().is_some_and(|root| root.is_empty()) {
        return local == expected_local;
    }
    let Some((attr_prefix, "type")) = key.split_once(':') else {
        return false;
    };
    let namespace = |prefix: &str| {
        node.namespaces
            .iter()
            .chain(parents.iter().flat_map(|parent| parent.namespaces.iter()))
            .chain(ancestors.iter().rev().flat_map(|scope| scope.iter()))
            .find(|(name, _)| name == prefix)
            .map(|(_, uri)| uri.as_str())
    };
    local == expected_local
        && namespace(attr_prefix) == standard_namespace("xsi")
        && namespace(value_prefix) == standard_namespace(expected_prefix)
}

fn decode_xml_key_value_strings(
    node: &XmlNode,
    ancestors: &[&[(String, String)]],
) -> Result<IrValue> {
    if (!node.attrs.is_empty() || !node.children.is_empty())
        && !list_type_matches(node, &[], ancestors, "xr", "ValueList")
    {
        bail!("{} must be a ValueList", node.local);
    }
    if !node.text.trim().is_empty() {
        bail!("{} has direct text", node.local);
    }
    let mut pairs = Vec::with_capacity(node.children.len());
    for entry in &node.children {
        if entry.local != "Item"
            || entry.children.len() != 3
            || !entry.text.trim().is_empty()
            || !entry.attrs.is_empty()
        {
            bail!("invalid {} item", node.local);
        }
        let presentation = &entry.children[0];
        let state = &entry.children[1];
        let value = &entry.children[2];
        if presentation.local != "Presentation"
            || !presentation.children.is_empty()
            || !presentation.text.is_empty()
            || !presentation.attrs.is_empty()
        {
            bail!("{} presentation cannot be stored", node.local);
        }
        if state.local != "CheckState"
            || !state.children.is_empty()
            || state.text.trim() != "0"
            || !state.attrs.is_empty()
        {
            bail!("{} check state cannot be stored", node.local);
        }
        if value.local != "Value"
            || value.children.len() != 2
            || !value.text.trim().is_empty()
            || !list_type_matches(value, &[entry, node], ancestors, "v8", "KeyAndValue")
        {
            bail!("{} must contain KeyAndValue", node.local);
        }
        let key = &value.children[0];
        let text = &value.children[1];
        for (element, name) in [(key, "Key"), (text, "Value")] {
            if element.local != name
                || !element.children.is_empty()
                || !list_type_matches(element, &[value, entry, node], ancestors, "xs", "string")
            {
                bail!("{} {name} must be a string", node.local);
            }
        }
        pairs.push((to_lf(&key.text), to_lf(&text.text)));
    }
    Ok(IrValue::KeyValueStrings(pairs))
}

fn decode_db_child_objects(
    child_objects: &XmlNode,
    db_spec: &crate::db_object_codec::DbObjectWireSpec,
    profile: ProfileId,
    strict_unknown: bool,
    resolver: &dyn RefResolver,
    ancestor_namespaces: &[&[(String, String)]],
    object: &mut IrObject,
) -> Result<()> {
    for child in &child_objects.children {
        let matched = db_spec
            .collections
            .iter()
            .find(|c| c.xml_tag == child.local);
        let Some(coll) = matched else {
            if strict_unknown {
                bail!(
                    "{:?}@{profile:?}: unexpected child <{}> in <ChildObjects>",
                    db_spec.kind,
                    child.local
                );
            }
            continue;
        };
        let kind = coll.kind.child_kind();
        if coll.kind.is_owned_ref() {
            object.owned_refs.push(crate::ir::OwnedChildRefIr {
                kind,
                xml_tag: coll.xml_tag.to_owned(),
                short_name: child.text.trim().to_owned(),
                uuid: String::new(),
            });
        } else {
            object.children.push(decode_xml_object_node(
                child,
                kind,
                profile,
                strict_unknown,
                resolver,
                ancestor_namespaces,
            )?);
        }
    }
    Ok(())
}

pub(crate) fn decode_localized_xml(node: &XmlNode) -> Result<LocalizedText> {
    let mut pairs = LocalizedText::new();
    for item in &node.children {
        if item.local != "item" {
            bail!("expected <v8:item>, got <{}>", item.local);
        }
        let lang = item
            .child("lang")
            .ok_or_else(|| anyhow!("localized item missing <v8:lang>"))?
            .text
            .clone();
        let content = item
            .child("content")
            .map(|c| c.text.clone())
            .unwrap_or_default();
        pairs.push((lang, content));
    }
    Ok(pairs)
}

fn decode_xml_field(
    node: &XmlNode,
    kind: ValueKind,
    declared_style_type: Option<&str>,
    owner_kind: ObjectKind,
    resolver: &dyn RefResolver,
    ancestor_namespaces: &[&[(String, String)]],
) -> Result<IrValue> {
    match kind {
        ValueKind::Localized => Ok(IrValue::Localized(decode_localized_xml(node)?)),
        ValueKind::DesignTimeRef {
            expected_kind: Some(_),
        }
        | ValueKind::WrappedDesignTimeRef {
            expected_kind: Some(_),
        } if crate::typed_value::explicit_unbound_uuid(node.text.trim(), resolver) => {
            Ok(IrValue::Ref(node.text.trim().to_ascii_lowercase()))
        }
        ValueKind::DesignTimeRefList { expected_kind }
        | ValueKind::CompactDesignTimeRefList { expected_kind } => {
            if !node.text.trim().is_empty() {
                bail!("<{}> holds unexpected direct text", node.local);
            }
            let mut refs = Vec::with_capacity(node.children.len());
            for item in &node.children {
                if item.local != "Item" {
                    bail!("<{}> holds unexpected child <{}>", node.local, item.local);
                }
                let text = item.text.trim();
                if let Some(expected) = expected_kind
                    && !crate::typed_value::explicit_unbound_uuid(text, resolver)
                    && !text.starts_with(&format!("{expected}."))
                {
                    bail!("<{}> expected `{expected}.*`, got `{text}`", node.local);
                }
                refs.push(text.to_owned());
            }
            Ok(IrValue::RefList(refs))
        }
        ValueKind::FunctionalOptionContent => {
            let mut refs = Vec::with_capacity(node.children.len());
            for item in &node.children {
                if item.local != "Object" {
                    bail!("<{}> holds unexpected child <{}>", node.local, item.local);
                }
                let text = item.text.trim();
                if !text.is_empty() {
                    refs.push(text.to_owned());
                }
            }
            Ok(IrValue::RefList(refs))
        }
        ValueKind::CommonAttributeContent => {
            let mut items = crate::typed_value::decode_common_attribute_content_xml(node)?;
            for item in &mut items {
                // Designer clears a missing condition only on a content item
                // when binding XML to the target configuration.
                let condition = &mut item.conditional_separation;
                if is_uuid(condition)
                    && resolver.configuration_contains_uuid(&condition.to_ascii_lowercase())
                        == Some(false)
                {
                    condition.clear();
                }
            }
            Ok(IrValue::CommonAttributeContent(items))
        }
        ValueKind::XdtoQName { .. } => decode_xml_xdto_qname(node, ancestor_namespaces),
        ValueKind::XdtoPackageList => decode_xml_xdto_packages(node),
        ValueKind::KeyValueStringList => decode_xml_key_value_strings(node, ancestor_namespaces),
        ValueKind::FieldRefList => {
            let mut fields = Vec::with_capacity(node.children.len());
            for item in &node.children {
                if item.local != "Field" {
                    bail!("<{}> holds unexpected child <{}>", node.local, item.local);
                }
                fields.push(item.text.trim().to_owned());
            }
            Ok(IrValue::FieldRefList(fields))
        }
        ValueKind::StandardTabularSections => {
            let mut sections = Vec::new();
            for item in &node.children {
                if item.local != "StandardTabularSection" {
                    bail!("invalid StandardTabularSections child {}", item.local);
                }
                let loc = |name: &str| {
                    item.child(name)
                        .map(decode_localized_xml)
                        .transpose()
                        .map(Option::unwrap_or_default)
                };
                sections.push(crate::ir::StandardSectionIr {
                    name: item
                        .attr("name")
                        .ok_or_else(|| anyhow!("missing standard section name"))?
                        .to_owned(),
                    synonym: loc("Synonym")?,
                    comment: item.child_text("Comment").unwrap_or_default().to_owned(),
                    tool_tip: loc("ToolTip")?,
                    fill_checking: item
                        .child_text("FillChecking")
                        .ok_or_else(|| anyhow!("missing standard section FillChecking"))?
                        .to_owned(),
                    attributes: item
                        .child("StandardAttributes")
                        .map(|attrs| {
                            crate::typed_value::decode_standard_attributes_xml(attrs, resolver)
                        })
                        .transpose()?
                        .unwrap_or_default(),
                });
            }
            Ok(IrValue::StandardTabularSections(sections))
        }
        ValueKind::StandardAttributes => Ok(IrValue::StandardAttributes(
            crate::typed_value::decode_standard_attributes_xml(node, resolver)?,
        )),
        ValueKind::Characteristics => Ok(IrValue::Characteristics(
            crate::typed_value::decode_characteristics_xml(node, resolver)?,
        )),
        ValueKind::TypedValue => Ok(IrValue::TypedValue(
            crate::typed_value::decode_typed_value_xml(node, resolver)?,
        )),
        ValueKind::LinkByType => Ok(IrValue::LinkByType(
            crate::typed_value::decode_link_by_type_xml(node),
        )),
        ValueKind::ChoiceParameterLinks => Ok(IrValue::ChoiceParameterLinks(
            crate::typed_value::decode_choice_parameter_links_xml(node)?,
        )),
        ValueKind::ChoiceParameters => Ok(IrValue::ChoiceParameters(
            crate::typed_value::decode_choice_parameters_xml(node, resolver)?,
        )),
        ValueKind::EnumList(map) => {
            let mut values = Vec::with_capacity(node.children.len());
            for item in &node.children {
                let trimmed = item.text.trim();
                let entry = map
                    .from_xml(Some(trimmed))
                    .or_else(|| map.from_edt(Some(trimmed)))
                    .ok_or_else(|| {
                        anyhow!("{owner_kind:?}.{}: unsupported enum list value", node.local)
                    })?;
                if let Some(xml) = entry.xml {
                    values.push(xml.to_owned());
                }
            }
            Ok(IrValue::EnumList(values))
        }
        ValueKind::Picture => Ok(IrValue::Picture(crate::picture_codec::decode_designer_xml(
            node,
        )?)),
        ValueKind::Color => Ok(IrValue::Color(crate::style_codec::decode_color_designer(
            &node.text,
            &node.local,
        )?)),
        ValueKind::StyleValue => Ok(IrValue::StyleValue(
            crate::style_codec::decode_style_value_designer(
                node,
                ancestor_namespaces,
                declared_style_type,
                &node.local,
            )?,
        )),
        ValueKind::CommandGroup => {
            let reference = node.text.trim();
            Ok(IrValue::Ref(reference.to_owned()))
        }
        ValueKind::Shortcut => Ok(IrValue::Str(node.text.trim().to_owned())),
        ValueKind::TypeDescription => Ok(IrValue::TypePattern(
            crate::type_pattern::decode_designer(node, resolver)?,
        )),
        ValueKind::Str | ValueKind::WrappedStr { .. } => {
            let parsed_comment = ibcmd_schema::metadata_kind::is_descriptor_comment(
                owner_kind.xml_name(),
                &node.local,
            );
            Ok(IrValue::Str(
                if owner_kind == ObjectKind::Interface || parsed_comment {
                    node.text.clone()
                } else {
                    to_lf(&node.text)
                },
            ))
        }
        other => IrValue::parse_text(other, Some(&node.text))
            .map_err(|error| anyhow!("{owner_kind:?}.{}: {error:#}", node.local)),
    }
}

/// Encodes [`IrObject`] into exact native Designer XML (UTF-8 BOM, CRLF, tabs)
/// directly in `profile`'s canonical property order.
pub fn encode_metadata_xml(object: &IrObject, profile: ProfileId) -> Result<String> {
    encode_metadata_xml_with_resolver(object, profile, &MapResolver::default())
}

/// Encodes Designer XML with an explicit reference/type resolver.
pub fn encode_metadata_xml_with_resolver(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<String> {
    check_profile_representability(object, profile)?;
    validate_profile_compatibility(object, profile)?;
    let schema = ResolvedSchema::resolve_cached(object.kind, profile);
    encode_metadata_xml_with_schema(object, profile, schema, resolver)
}

/// Encodes [`IrObject`] into Designer XML projected to `target` schema
/// revision. Properties newer than `target` are dropped instead of refused.
pub fn encode_metadata_xml_to(
    object: &IrObject,
    profile: ProfileId,
    target: WriteTarget,
) -> Result<String> {
    encode_metadata_xml_to_with_resolver(object, profile, target, &MapResolver::default())
}

/// Encodes Designer XML projected to `target` with an explicit resolver.
pub fn encode_metadata_xml_to_with_resolver(
    object: &IrObject,
    profile: ProfileId,
    target: WriteTarget,
    resolver: &dyn RefResolver,
) -> Result<String> {
    let schema = ResolvedSchema::resolve_for_target_cached(object.kind, profile, target.schema);
    check_schema_representability(object, schema)?;
    validate_profile_compatibility(object, profile)?;
    encode_metadata_xml_with_schema(object, profile, schema, resolver)
}

fn encode_metadata_xml_with_schema(
    object: &IrObject,
    profile: ProfileId,
    schema: &ResolvedSchema,
    resolver: &dyn RefResolver,
) -> Result<String> {
    let mut out = String::with_capacity(2048);
    out.push_str(UTF8_BOM);
    if profile.has_palette_namespace() {
        out.push_str(XML_HEADER_2_21_PREFIX);
        out.push_str(profile.xml_version());
        out.push_str("\">\r\n");
    } else {
        out.push_str(XML_HEADER_2_20);
    }

    let path;
    let parent = if matches!(
        object.kind,
        ObjectKind::ExternalDataSourceTable
            | ObjectKind::ExternalDataSourceCube
            | ObjectKind::ExternalDataSourceCubeDimensionTable
    ) {
        let full = resolver
            .name_of(&object.uuid)
            .ok_or_else(|| anyhow!("missing external source owner"))?;
        let (owner, _) = full
            .rsplit_once(&format!(".{}.", object.kind.xml_name()))
            .ok_or_else(|| anyhow!("invalid external source owner"))?;
        path = owner
            .split('.')
            .skip(1)
            .step_by(2)
            .collect::<Vec<_>>()
            .join(".");
        path.as_str()
    } else if object.kind == ObjectKind::Recalculation {
        resolver
            .name_of(&object.uuid)
            .and_then(|name| name.strip_prefix("CalculationRegister."))
            .and_then(|s| s.split_once(".Recalculation."))
            .map(|(register, _)| register)
            .ok_or_else(|| anyhow!("missing calculation register owner for {}", object.uuid))?
    } else {
        ""
    };
    encode_xml_object_node(&mut out, object, profile, schema, resolver, "\t", parent)?;
    out.push_str("</MetaDataObject>");
    Ok(out)
}

fn encode_xml_object_node(
    out: &mut String,
    object: &IrObject,
    profile: ProfileId,
    schema: &ResolvedSchema,
    resolver: &dyn RefResolver,
    indent: &str,
    parent_name_path: &str,
) -> Result<()> {
    write_xml_object_node(
        out,
        object,
        profile,
        schema,
        resolver,
        indent,
        parent_name_path,
    )
    .map_err(|error| {
        crate::typed_value::UnresolvedDesignTimeRef::at(error, || {
            format!("{}.{}", object.kind.xml_name(), object.name())
        })
    })
}

fn write_xml_object_node(
    out: &mut String,
    object: &IrObject,
    profile: ProfileId,
    schema: &ResolvedSchema,
    resolver: &dyn RefResolver,
    indent: &str,
    parent_name_path: &str,
) -> Result<()> {
    let root_tag = object.kind.xml_name();
    let inner_indent = format!("{indent}\t");
    let prop_indent = format!("{indent}\t\t");
    out.push_str(&format!(
        "{indent}<{root_tag} uuid=\"{}\">\r\n",
        object.uuid
    ));

    if !schema.produced_types.is_empty() {
        if object.generated_types.is_empty()
            && crate::db_object_codec::db_wire_spec(object.kind).is_some()
        {
            out.push_str(&format!("{inner_indent}<InternalInfo/>\r\n"));
        } else {
            out.push_str(&format!("{inner_indent}<InternalInfo>\r\n"));
            if let Some(node) = &object.this_node {
                out.push_str(&format!(
                    "{prop_indent}<xr:ThisNode>{}</xr:ThisNode>\r\n",
                    escape_xml(node)
                ));
            }
            for produced in schema.produced_types {
                let gt = object.generated_type(produced.category).ok_or_else(|| {
                    anyhow!(
                        "{:?}@{profile:?}: missing generated type `{}`",
                        object.kind,
                        produced.category
                    )
                })?;
                let qualified_name = if parent_name_path.is_empty() {
                    format!("{}.{}", produced.designer_type_prefix, object.name())
                } else {
                    format!(
                        "{}.{parent_name_path}.{}",
                        produced.designer_type_prefix,
                        object.name()
                    )
                };
                out.push_str(&format!(
                    "{prop_indent}<xr:GeneratedType name=\"{}\" category=\"{}\">\r\n",
                    escape_xml(&qualified_name),
                    produced.category
                ));
                out.push_str(&format!(
                    "{prop_indent}\t<xr:TypeId>{}</xr:TypeId>\r\n",
                    escape_xml(&gt.type_id)
                ));
                out.push_str(&format!(
                    "{prop_indent}\t<xr:ValueId>{}</xr:ValueId>\r\n",
                    escape_xml(&gt.value_id)
                ));
                out.push_str(&format!("{prop_indent}</xr:GeneratedType>\r\n"));
            }
            if object.enum_manager_extended() {
                out.push_str(&format!("{prop_indent}<xr:PropertyState>\r\n{prop_indent}\t<xr:Property>ManagerModule</xr:Property>\r\n{prop_indent}\t<xr:State>Extended</xr:State>\r\n{prop_indent}</xr:PropertyState>\r\n"));
            }
            out.push_str(&format!("{inner_indent}</InternalInfo>\r\n"));
        }
    }

    let adopted_db = object.checked_db_extension(schema)?.is_some();
    if adopted_db && object.kind == ObjectKind::EnumValue {
        out.push_str(&format!("{inner_indent}<InternalInfo/>\r\n"));
    }
    out.push_str(&format!("{inner_indent}<Properties>\r\n"));
    for spec in schema.xml_fields_iter() {
        if adopted_db && object.inherited_db_field(spec) {
            continue;
        }
        if !object.is_adopted()
            && matches!(
                spec.id,
                ibcmd_format_schema::md_object::F_ACTION_ON_CONFIGURATION_OBJECT_MISSING
                    | ibcmd_format_schema::md_object::F_ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR
            )
        {
            continue;
        }
        let Some(value) = object.get(spec.id) else {
            // Keep a sparse Designer input sparse. Storage requires the actual
            // values, so re-projecting IR must not make it appear complete.
            if object.kind == ObjectKind::Catalog
                && !adopted_db
                && ibcmd_format_schema::catalog::EXPLICIT_SCALARS.contains(&spec.id)
            {
                continue;
            }
            if spec.xml.empty_style == XmlEmptyStyle::SelfClosing {
                if let Some(default_xml) = spec.xml.default_xml {
                    out.push_str(&format!(
                        "{prop_indent}<{}>{}</{}>\r\n",
                        spec.xml.tag,
                        escape_xml(default_xml),
                        spec.xml.tag
                    ));
                } else {
                    match spec.value_kind {
                        ValueKind::KeyValueStringList => {
                            out.push_str(&format!(
                                "{prop_indent}<{} xsi:type=\"xr:ValueList\"/>\r\n",
                                spec.xml.tag
                            ));
                        }
                        ValueKind::Str
                        | ValueKind::WrappedStr { .. }
                        | ValueKind::Uuid
                        | ValueKind::Localized
                        | ValueKind::DesignTimeRef { .. }
                        | ValueKind::WrappedDesignTimeRef { .. }
                        | ValueKind::DesignTimeRefList { .. }
                        | ValueKind::CompactDesignTimeRefList { .. }
                        | ValueKind::FunctionalOptionContent
                        | ValueKind::CommonAttributeContent
                        | ValueKind::Handler
                        | ValueKind::EventName
                        | ValueKind::XdtoQName { .. }
                        | ValueKind::XdtoPackageList
                        | ValueKind::FieldRefList
                        | ValueKind::Characteristics
                        | ValueKind::LinkByType
                        | ValueKind::ChoiceParameterLinks
                        | ValueKind::ChoiceParameters
                        | ValueKind::Picture
                        | ValueKind::CommandGroup
                        | ValueKind::Shortcut
                        | ValueKind::TypeDescription
                        | ValueKind::EnumList(_) => {
                            out.push_str(&format!("{prop_indent}<{}/>\r\n", spec.xml.tag));
                        }
                        ValueKind::TypedValue => {
                            out.push_str(&format!(
                                "{prop_indent}<{} xsi:nil=\"true\"/>\r\n",
                                spec.xml.tag
                            ));
                        }
                        ValueKind::Enum(map) if map.from_xml(None).is_some() => {
                            out.push_str(&format!("{prop_indent}<{}/>\r\n", spec.xml.tag));
                        }
                        ValueKind::Bool
                        | ValueKind::Int
                        | ValueKind::UInt
                        | ValueKind::Color
                        | ValueKind::StyleValue
                        | ValueKind::Enum(_)
                        | ValueKind::VersionToken
                        | ValueKind::StandardTabularSections
                        | ValueKind::EnumValueColor
                        | ValueKind::StandardAttributes => {
                            bail!(
                                "{:?}@{profile:?}: missing required field `{}` (no XML default)",
                                object.kind,
                                spec.id.0
                            );
                        }
                    }
                }
            }
            continue;
        };
        if object.kind == ObjectKind::FilterCriterion
            && spec.id == ibcmd_format_schema::filter_criterion::F_TYPE
            && let IrValue::TypePattern(pattern) = value
        {
            let nodes = crate::type_pattern::encode_designer(pattern, resolver)?;
            if nodes
                .iter()
                .any(|n| n.tag == "TypeId" && !resolver.absent_type(&n.text))
            {
                bail!("FilterCriterion type contains an unresolved type id");
            }
        }
        write_xml_field(out, &prop_indent, object.kind, spec, value, resolver).map_err(
            |error| {
                crate::typed_value::UnresolvedDesignTimeRef::at(error, || spec.xml.tag.to_owned())
            },
        )?;
    }
    out.push_str(&format!("{inner_indent}</Properties>\r\n"));

    let next_parent = if parent_name_path.is_empty() {
        object.name().to_owned()
    } else {
        format!("{parent_name_path}.{}", object.name())
    };
    if let Some(db_spec) = crate::db_object_codec::db_wire_spec(object.kind) {
        write_db_child_objects(
            out,
            object,
            db_spec,
            profile,
            &inner_indent,
            &next_parent,
            resolver,
        )?;
    } else if ibcmd_format_schema::basic_tabular_section::is_tabular_section_kind(object.kind) {
        if object.children.is_empty() {
            out.push_str(&format!("{inner_indent}<ChildObjects/>\r\n"));
        } else {
            out.push_str(&format!("{inner_indent}<ChildObjects>\r\n"));
            for child in &object.children {
                let child_schema = ResolvedSchema::resolve_cached(child.kind, profile);
                encode_xml_object_node(
                    out,
                    child,
                    profile,
                    child_schema,
                    resolver,
                    &prop_indent,
                    &next_parent,
                )?;
            }
            out.push_str(&format!("{inner_indent}</ChildObjects>\r\n"));
        }
    } else if let Some(child_tag) = schema.child_xml_tag {
        let child_names = crate::list_storage::child_names(object, resolver)?;
        if child_names.is_empty() {
            out.push_str(&format!("{inner_indent}<ChildObjects/>\r\n"));
        } else {
            out.push_str(&format!("{inner_indent}<ChildObjects>\r\n"));
            for child_name in child_names.iter() {
                out.push_str(&format!(
                    "{prop_indent}<{child_tag}>{}</{child_tag}>\r\n",
                    escape_xml(child_name)
                ));
            }
            out.push_str(&format!("{inner_indent}</ChildObjects>\r\n"));
        }
    } else if object.kind == ObjectKind::FilterCriterion {
        if object.owned_refs.is_empty() && object.children.is_empty() {
            out.push_str(&format!("{inner_indent}<ChildObjects/>\r\n"));
        } else {
            out.push_str(&format!("{inner_indent}<ChildObjects>\r\n"));
            for owned in object.owned_refs.iter().filter(|r| r.xml_tag == "Form") {
                out.push_str(&format!(
                    "{prop_indent}<Form>{}</Form>\r\n",
                    escape_xml(&owned.short_name)
                ));
            }
            let cmd_schema =
                ResolvedSchema::resolve_cached(ObjectKind::FilterCriterionCommand, profile);
            for child in object
                .children
                .iter()
                .filter(|c| c.kind == ObjectKind::FilterCriterionCommand)
            {
                encode_xml_object_node(
                    out,
                    child,
                    profile,
                    cmd_schema,
                    resolver,
                    &prop_indent,
                    &next_parent,
                )?;
            }
            out.push_str(&format!("{inner_indent}</ChildObjects>\r\n"));
        }
    } else if object.kind == ObjectKind::SettingsStorage {
        if object.owned_refs.is_empty() {
            out.push_str(&format!("{inner_indent}<ChildObjects/>\r\n"));
        } else {
            out.push_str(&format!("{inner_indent}<ChildObjects>\r\n"));
            for tag in ["Form", "Template"] {
                for owned in object.owned_refs.iter().filter(|r| r.xml_tag == tag) {
                    out.push_str(&format!(
                        "{prop_indent}<{tag}>{}</{tag}>\r\n",
                        escape_xml(&owned.short_name)
                    ));
                }
            }
            out.push_str(&format!("{inner_indent}</ChildObjects>\r\n"));
        }
    } else if !schema.inline_children.is_empty() {
        if object.children.is_empty() {
            out.push_str(&format!("{inner_indent}<ChildObjects/>\r\n"));
        } else {
            out.push_str(&format!("{inner_indent}<ChildObjects>\r\n"));
            for spec in schema.inline_children {
                let child_schema = ResolvedSchema::resolve_cached(spec.kind, profile);
                for child in object
                    .children
                    .iter()
                    .filter(|child| child.kind == spec.kind)
                {
                    encode_xml_object_node(
                        out,
                        child,
                        profile,
                        child_schema,
                        resolver,
                        &prop_indent,
                        &next_parent,
                    )?;
                }
            }
            out.push_str(&format!("{inner_indent}</ChildObjects>\r\n"));
        }
    }
    out.push_str(&format!("{indent}</{root_tag}>\r\n"));
    Ok(())
}

fn write_db_child_objects(
    out: &mut String,
    object: &IrObject,
    db_spec: &crate::db_object_codec::DbObjectWireSpec,
    profile: ProfileId,
    indent: &str,
    parent_name_path: &str,
    resolver: &dyn RefResolver,
) -> Result<()> {
    if object.children.is_empty() && object.owned_refs.is_empty() {
        out.push_str(&format!("{indent}<ChildObjects/>\r\n"));
        return Ok(());
    }
    let child_indent = format!("{indent}\t");
    out.push_str(&format!("{indent}<ChildObjects>\r\n"));
    for &tag in db_spec.child_xml_order {
        // EDT embeds recalculations. Designer stores the body separately,
        // so its owner contains only the reference, as in a DB descriptor.
        if db_spec
            .collections
            .iter()
            .any(|c| c.xml_tag == tag && c.kind.is_owned_ref())
        {
            for owned in object.owned_refs.iter().filter(|r| r.xml_tag == tag) {
                out.push_str(&format!(
                    "{child_indent}<{tag}>{}</{tag}>\r\n",
                    escape_xml(&owned.short_name)
                ));
            }
            continue;
        }
        for child in object.children.iter().filter(|c| c.kind.xml_name() == tag) {
            let child_schema = ResolvedSchema::resolve_cached(child.kind, profile);
            encode_xml_object_node(
                out,
                child,
                profile,
                child_schema,
                resolver,
                &child_indent,
                parent_name_path,
            )?;
        }
    }
    out.push_str(&format!("{indent}</ChildObjects>\r\n"));
    Ok(())
}

/// Encodes form root or form control properties directly in `profile`'s XML
/// order (omitting properties equal to default when `XmlEmptyStyle::OmitWhenDefault`).
pub fn encode_form_element_properties_xml(
    object: &IrObject,
    profile: ProfileId,
    indent: &str,
) -> Result<String> {
    check_profile_representability(object, profile)?;
    let schema = ResolvedSchema::resolve_cached(object.kind, profile);
    let mut out = String::new();
    for spec in schema.xml_fields_iter() {
        if let Some(value) = object.get(spec.id) {
            write_xml_field(
                &mut out,
                indent,
                object.kind,
                spec,
                value,
                &MapResolver::default(),
            )?;
        }
    }
    Ok(out)
}

/// Decodes form root or form control property children directly against `ResolvedSchema`.
pub fn decode_form_element_properties_xml(
    xml_fragment: &str,
    kind: ObjectKind,
    profile: ProfileId,
) -> Result<IrObject> {
    let schema = ResolvedSchema::resolve_cached(kind, profile);
    let doc = parse_xml_root(xml_fragment.as_bytes())?;
    let mut object = IrObject::new(kind, "");
    for child in &doc.children {
        let Some(spec) = schema.field_by_xml(&child.local) else {
            bail!(
                "{kind:?}@{profile:?}: property <{}> is not supported in this profile",
                child.local
            );
        };
        let value = decode_xml_field(
            child,
            spec.value_kind,
            None,
            kind,
            &MapResolver::default(),
            &[&doc.namespaces],
        )?;
        object.set(spec.id, value);
    }
    Ok(object)
}

fn write_xml_field(
    out: &mut String,
    indent: &str,
    owner_kind: ObjectKind,
    spec: &ibcmd_format_schema::FieldSpec,
    value: &IrValue,
    resolver: &dyn RefResolver,
) -> Result<()> {
    let tag = spec.xml.tag;
    let empty_style = spec.xml.empty_style;
    let value_kind = spec.value_kind;
    if empty_style == XmlEmptyStyle::OmitWhenDefault && value.matches_default(spec.xml.default_xml)
    {
        return Ok(());
    }
    match value {
        IrValue::Pending(_) => anyhow::bail!("cannot encode unresolved metadata field"),
        IrValue::Bool(b) => {
            out.push_str(&format!(
                "{indent}<{tag}>{}</{tag}>\r\n",
                if *b { "true" } else { "false" }
            ));
        }
        IrValue::Int(n) => {
            out.push_str(&format!("{indent}<{tag}>{n}</{tag}>\r\n"));
        }
        IrValue::UInt(n) => {
            out.push_str(&format!("{indent}<{tag}>{n}</{tag}>\r\n"));
        }
        IrValue::Handler { module, method } => {
            let value = IrValue::Str(crate::service_storage::handler_name(
                module, method, resolver,
            )?);
            write_xml_field(out, indent, owner_kind, spec, &value, resolver)?;
        }
        IrValue::StoredList(list) => {
            let value = list.project(spec.id, resolver)?;
            write_xml_field(out, indent, owner_kind, spec, &value, resolver)?;
        }
        IrValue::StoredCommandGroup(group) => {
            let value = IrValue::Ref(group.reference(resolver)?);
            write_xml_field(out, indent, owner_kind, spec, &value, resolver)?;
        }
        IrValue::StoredPicture(picture) => {
            let value = IrValue::Picture(picture.project(Some(resolver))?);
            write_xml_field(out, indent, owner_kind, spec, &value, resolver)?;
        }
        IrValue::Str(s) | IrValue::Uuid(s) | IrValue::Ref(s) => {
            if s.is_empty() {
                if empty_style == XmlEmptyStyle::SelfClosing {
                    out.push_str(&format!("{indent}<{tag}/>\r\n"));
                }
            } else {
                // Interface strings keep their literal line endings on read.
                // Preserve CRLF pairs while still escaping a standalone CR.
                let text = if owner_kind == ObjectKind::Interface && s.contains("\r\n") {
                    s.split("\r\n")
                        .map(escape_xml)
                        .collect::<Vec<_>>()
                        .join("\r\n")
                } else {
                    escape_xml(s)
                };
                out.push_str(&format!("{indent}<{tag}>{text}</{tag}>\r\n"));
            }
        }
        IrValue::Enum(None) => {
            if empty_style == XmlEmptyStyle::SelfClosing {
                out.push_str(&format!("{indent}<{tag}/>\r\n"));
            }
        }
        IrValue::Enum(Some(s)) => {
            out.push_str(&format!("{indent}<{tag}>{}</{tag}>\r\n", escape_xml(s)));
        }
        IrValue::Localized(pairs) => {
            if pairs.is_empty() {
                if empty_style == XmlEmptyStyle::SelfClosing {
                    out.push_str(&format!("{indent}<{tag}/>\r\n"));
                }
            } else {
                out.push_str(&format!("{indent}<{tag}>\r\n"));
                for (lang, text) in pairs {
                    out.push_str(&format!("{indent}\t<v8:item>\r\n"));
                    out.push_str(&format!(
                        "{indent}\t\t<v8:lang>{}</v8:lang>\r\n",
                        escape_xml(lang)
                    ));
                    if text.is_empty() {
                        out.push_str(&format!("{indent}\t\t<v8:content/>\r\n"));
                    } else {
                        out.push_str(&format!(
                            "{indent}\t\t<v8:content>{}</v8:content>\r\n",
                            escape_xml(text)
                        ));
                    }
                    out.push_str(&format!("{indent}\t</v8:item>\r\n"));
                }
                out.push_str(&format!("{indent}</{tag}>\r\n"));
            }
        }
        IrValue::RefList(refs) => {
            if refs.is_empty() {
                if empty_style == XmlEmptyStyle::SelfClosing {
                    out.push_str(&format!("{indent}<{tag}/>\r\n"));
                }
            } else {
                out.push_str(&format!("{indent}<{tag}>\r\n"));
                if value_kind == ValueKind::FunctionalOptionContent {
                    for r in refs {
                        out.push_str(&format!(
                            "{indent}\t<xr:Object>{}</xr:Object>\r\n",
                            escape_xml(r)
                        ));
                    }
                } else {
                    for r in refs {
                        out.push_str(&format!(
                            "{indent}\t<xr:Item xsi:type=\"xr:MDObjectRef\">{}</xr:Item>\r\n",
                            escape_xml(r)
                        ));
                    }
                }
                out.push_str(&format!("{indent}</{tag}>\r\n"));
            }
        }
        IrValue::CommonAttributeContent(items) => {
            crate::typed_value::write_common_attribute_content_xml(out, indent, tag, items);
        }
        IrValue::XdtoQName { namespace, name } => {
            if namespace.is_empty() && name.is_empty() {
                if empty_style == XmlEmptyStyle::SelfClosing {
                    out.push_str(&format!("{indent}<{tag}/>\r\n"));
                }
            } else if let Some(prefix) = root_prefix(namespace) {
                out.push_str(&format!(
                    "{indent}<{tag}>{prefix}:{}</{tag}>\r\n",
                    escape_xml(name)
                ));
            } else {
                let depth = match value_kind {
                    ValueKind::XdtoQName { designer_depth } => designer_depth,
                    _ => 6,
                };
                let prefix = format!("d{depth}p1");
                out.push_str(&format!(
                    "{indent}<{tag} xmlns:{prefix}=\"{}\">{prefix}:{}</{tag}>\r\n",
                    escape_xml(namespace),
                    escape_xml(name)
                ));
            }
        }
        IrValue::XdtoPackages(items) => {
            if items.is_empty() {
                if empty_style == XmlEmptyStyle::SelfClosing {
                    out.push_str(&format!("{indent}<{tag}/>\r\n"));
                }
            } else {
                out.push_str(&format!("{indent}<{tag}>\r\n"));
                let write_pkg = |out: &mut String, ty: &str, val: &str| {
                    out.push_str(&format!("{indent}\t<xr:Item>\r\n"));
                    out.push_str(&format!("{indent}\t\t<xr:Presentation/>\r\n"));
                    out.push_str(&format!("{indent}\t\t<xr:CheckState>0</xr:CheckState>\r\n"));
                    out.push_str(&format!(
                        "{indent}\t\t<xr:Value xsi:type=\"{ty}\">{}</xr:Value>\r\n",
                        escape_xml(val)
                    ));
                    out.push_str(&format!("{indent}\t</xr:Item>\r\n"));
                };
                for item in items {
                    match item {
                        XdtoPackageRef::Uuid(id) => write_pkg(
                            out,
                            "xr:MDObjectRef",
                            &crate::service_storage::package_name(id, resolver)?,
                        ),
                        XdtoPackageRef::Reference(r) => write_pkg(out, "xr:MDObjectRef", r),
                        XdtoPackageRef::Namespace(ns) => write_pkg(out, "xs:string", ns),
                    }
                }
                out.push_str(&format!("{indent}</{tag}>\r\n"));
            }
        }
        IrValue::KeyValueStrings(pairs) => {
            if pairs.is_empty() {
                if empty_style == XmlEmptyStyle::SelfClosing {
                    out.push_str(&format!("{indent}<{tag} xsi:type=\"xr:ValueList\"/>\r\n"));
                }
            } else {
                out.push_str(&format!("{indent}<{tag} xsi:type=\"xr:ValueList\">\r\n"));
                for (key, val) in pairs {
                    out.push_str(&format!("{indent}\t<xr:Item>\r\n"));
                    out.push_str(&format!("{indent}\t\t<xr:Presentation/>\r\n"));
                    out.push_str(&format!("{indent}\t\t<xr:CheckState>0</xr:CheckState>\r\n"));
                    out.push_str(&format!(
                        "{indent}\t\t<xr:Value xsi:type=\"v8:KeyAndValue\">\r\n"
                    ));
                    if key.is_empty() {
                        out.push_str(&format!(
                            "{indent}\t\t\t<v8:Key xsi:type=\"xs:string\"/>\r\n"
                        ));
                    } else {
                        out.push_str(&format!(
                            "{indent}\t\t\t<v8:Key xsi:type=\"xs:string\">{}</v8:Key>\r\n",
                            escape_xml(key)
                        ));
                    }
                    if val.is_empty() {
                        out.push_str(&format!(
                            "{indent}\t\t\t<v8:Value xsi:type=\"xs:string\"/>\r\n"
                        ));
                    } else {
                        out.push_str(&format!(
                            "{indent}\t\t\t<v8:Value xsi:type=\"xs:string\">{}</v8:Value>\r\n",
                            escape_xml(val)
                        ));
                    }
                    out.push_str(&format!("{indent}\t\t</xr:Value>\r\n"));
                    out.push_str(&format!("{indent}\t</xr:Item>\r\n"));
                }
                out.push_str(&format!("{indent}</{tag}>\r\n"));
            }
        }
        IrValue::FieldRefList(fields) => {
            if fields.is_empty() {
                if empty_style == XmlEmptyStyle::SelfClosing {
                    out.push_str(&format!("{indent}<{tag}/>\r\n"));
                }
            } else {
                out.push_str(&format!("{indent}<{tag}>\r\n"));
                for f in fields {
                    out.push_str(&format!(
                        "{indent}\t<xr:Field>{}</xr:Field>\r\n",
                        escape_xml(f)
                    ));
                }
                out.push_str(&format!("{indent}</{tag}>\r\n"));
            }
        }
        IrValue::StandardTabularSections(sections) => {
            use crate::typed_value::{
                write_leaf, write_localized_xml, write_standard_attributes_xml,
            };
            if !sections.is_empty() {
                out.push_str(&format!("{indent}<{tag}>\r\n"));
                let inner = format!("{indent}\t\t");
                for section in sections {
                    out.push_str(&format!(
                        "{indent}\t<xr:StandardTabularSection name=\"{}\">\r\n",
                        escape_xml_attr(&section.name)
                    ));
                    write_localized_xml(out, &inner, "xr:Synonym", &section.synonym);
                    write_leaf(out, &inner, "xr:Comment", &section.comment);
                    write_localized_xml(out, &inner, "xr:ToolTip", &section.tool_tip);
                    write_leaf(out, &inner, "xr:FillChecking", &section.fill_checking);
                    if section.attributes.is_empty() {
                        write_leaf(out, &inner, "xr:StandardAttributes", "");
                    } else {
                        write_standard_attributes_xml(
                            out,
                            &inner,
                            "xr:StandardAttributes",
                            &section.attributes,
                            resolver,
                        )?;
                    }
                    out.push_str(&format!("{indent}\t</xr:StandardTabularSection>\r\n"));
                }
                out.push_str(&format!("{indent}</{tag}>\r\n"));
            }
        }
        IrValue::StandardAttributes(attrs) => {
            crate::typed_value::write_standard_attributes_xml(out, indent, tag, attrs, resolver)?;
        }
        IrValue::Characteristics(items) => {
            crate::typed_value::write_characteristics_xml(out, indent, tag, items, resolver)?;
        }
        IrValue::TypedValue(tv) => {
            crate::typed_value::write_typed_value_xml(out, indent, tag, tv, resolver)?;
        }
        IrValue::LinkByType(link) => {
            crate::typed_value::write_link_by_type_xml(out, indent, tag, link.as_ref());
        }
        IrValue::ChoiceParameterLinks(links) => {
            crate::typed_value::write_choice_parameter_links_xml(out, indent, tag, links);
        }
        IrValue::ChoiceParameters(params) => {
            crate::typed_value::write_choice_parameters_xml(out, indent, tag, params, resolver)?;
        }
        IrValue::EnumList(values) => {
            if values.is_empty() {
                if empty_style == XmlEmptyStyle::SelfClosing {
                    out.push_str(&format!("{indent}<{tag}/>\r\n"));
                }
            } else {
                out.push_str(&format!("{indent}<{tag}>\r\n"));
                for v in values {
                    out.push_str(&format!(
                        "{indent}\t<v8:Value xsi:type=\"app:ApplicationUsePurpose\">{}</v8:Value>\r\n",
                        escape_xml(v)
                    ));
                }
                out.push_str(&format!("{indent}</{tag}>\r\n"));
            }
        }
        IrValue::Picture(picture) => {
            let rendered = crate::picture_codec::encode_designer_xml(picture);
            if rendered.children.is_empty() && !matches!(picture, PictureIr::Empty) {
                bail!("picture encoder returned an empty non-empty picture");
            }
            if rendered.children.is_empty() {
                if empty_style == XmlEmptyStyle::SelfClosing {
                    out.push_str(&format!("{indent}<{tag}/>\r\n"));
                }
            } else {
                out.push_str(&format!("{indent}<{tag}>\r\n"));
                for child in &rendered.children {
                    write_xml_node(out, child, &format!("{indent}\t"))?;
                }
                out.push_str(&format!("{indent}</{tag}>\r\n"));
            }
        }
        IrValue::Color(color) => {
            let spelled = crate::style_codec::encode_color_designer(color, resolver)?;
            out.push_str(&format!(
                "{indent}<{tag}>{}</{tag}>\r\n",
                escape_xml(&spelled)
            ));
        }
        IrValue::StyleValue(value) => {
            let node = crate::style_codec::encode_style_value_designer(value, tag, resolver)?;
            write_xml_node(out, &node, indent)?;
        }
        IrValue::TypePattern(pattern) => {
            if crate::type_pattern::is_empty_pattern(pattern) {
                if empty_style == XmlEmptyStyle::SelfClosing {
                    out.push_str(&format!("{indent}<{tag}/>\r\n"));
                }
                return Ok(());
            }
            let nodes = crate::type_pattern::encode_designer(pattern, resolver)?;
            out.push_str(&format!("{indent}<{tag}>\r\n"));
            write_type_nodes(out, &nodes, &format!("{indent}\t"));
            out.push_str(&format!("{indent}</{tag}>\r\n"));
        }
    }
    Ok(())
}

fn write_xml_node(out: &mut String, node: &XmlNode, indent: &str) -> Result<()> {
    let name = if node.prefix.is_empty() {
        node.local.clone()
    } else {
        format!("{}:{}", node.prefix, node.local)
    };
    let mut attrs = String::new();
    for (key, value) in &node.attrs {
        attrs.push_str(&format!(" {key}=\"{}\"", escape_xml_attr(value)));
    }
    if node.children.is_empty() {
        if node.text.is_empty() {
            out.push_str(&format!("{indent}<{name}{attrs}/>\r\n"));
        } else {
            out.push_str(&format!(
                "{indent}<{name}{attrs}>{}</{name}>\r\n",
                escape_xml(&node.text)
            ));
        }
    } else {
        out.push_str(&format!("{indent}<{name}{attrs}>\r\n"));
        for child in &node.children {
            write_xml_node(out, child, &format!("{indent}\t"))?;
        }
        out.push_str(&format!("{indent}</{name}>\r\n"));
    }
    Ok(())
}

const ROOT_PREFIXES: &[&str] = &[
    "app", "cfg", "cmi", "ent", "lf", "pal", "style", "sys", "v8", "v8ui", "web", "win", "xen",
    "xpr", "xr", "xs", "xsi",
];

fn non_root_type_namespace(prefix: &str, local: &str) -> Option<&'static str> {
    if let Some(uri) =
        ibcmd_schema::metadata_storage_facts::data_processor_builtin_type_namespace_uri_ignoring_prefix(
            &format!("{prefix}:{local}"),
        )
    {
        return Some(uri);
    }
    Some(match prefix {
        "mxl" => "http://v8.1c.ru/8.2/data/spreadsheet",
        "dcsset" => "http://v8.1c.ru/8.1/data-composition-system/settings",
        "dcscor" => "http://v8.1c.ru/8.1/data-composition-system/core",
        "dcssch" => "http://v8.1c.ru/8.1/data-composition-system/schema",
        "fd" => "http://v8.1c.ru/8.2/data/formatted-document",
        "pdfdoc" => "http://v8.1c.ru/8.3/data/pdf",
        "pl" => "http://v8.1c.ru/8.3/data/planner",
        _ if prefix.starts_with('d') && prefix.ends_with("p1") => match local {
            "Chart" | "GanttChart" => "http://v8.1c.ru/8.2/data/chart",
            "TextDocument" => "http://v8.1c.ru/8.1/data/txtedt",
            "GeographicalSchema" => "http://v8.1c.ru/8.2/data/geo",
            "FlowchartContextType" => "http://v8.1c.ru/8.2/data/graphscheme",
            "Filter" => "http://v8.1c.ru/8.2/misc",
            "DataAnalysisTimeIntervalUnitType" => "http://v8.1c.ru/8.2/data/data-analysis",
            "ConditionalAppearance" => "http://v8.1c.ru/8.3/data/entext",
            _ => "http://v8.1c.ru/8.1/data/enterprise/current-config",
        },
        _ => return None,
    })
}

pub(crate) fn write_type_nodes(
    out: &mut String,
    nodes: &[crate::type_pattern::TypeNode],
    indent: &str,
) {
    let depth = indent.len();
    for node in nodes {
        let name = if node.prefix.is_empty() {
            node.tag.to_owned()
        } else {
            format!("{}:{}", node.prefix, node.tag)
        };
        if node.children.is_empty() {
            if node.text.is_empty() {
                out.push_str(&format!("{indent}<{name}/>\r\n"));
            } else {
                let mut text: &str = &node.text;
                let rewritten;
                let mut extra_ns = String::new();
                if node.prefix == "v8"
                    && matches!(node.tag, "Type" | "TypeSet")
                    && let Some((prefix, local)) = text.split_once(':')
                    && !ROOT_PREFIXES.contains(&prefix)
                    && let Some(uri) = non_root_type_namespace(prefix, local)
                {
                    let resolved_prefix = if prefix.starts_with('d') && prefix.ends_with("p1") {
                        format!("d{}p1", depth + 1)
                    } else {
                        prefix.to_owned()
                    };
                    extra_ns = format!(" xmlns:{resolved_prefix}=\"{uri}\"");
                    rewritten = format!("{resolved_prefix}:{local}");
                    text = &rewritten;
                }
                out.push_str(&format!(
                    "{indent}<{name}{extra_ns}>{}</{name}>\r\n",
                    escape_xml(text)
                ));
            }
        } else {
            out.push_str(&format!("{indent}<{name}>\r\n"));
            write_type_nodes(out, &node.children, &format!("{indent}\t"));
            out.push_str(&format!("{indent}</{name}>\r\n"));
        }
    }
}

pub(crate) fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#xD;"),
            _ => out.push(ch),
        }
    }
    out
}

fn escape_xml_attr(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_format_schema::language as lang_schema;
    use ibcmd_format_schema::{FieldId, SchemaRevision};

    #[test]
    fn edt_style_reads_xsi_or_detached_type_only() -> Result<()> {
        use crate::ir::ColorIr;
        use crate::style_codec::decode_color_edt;

        for attr in ["xsi:type", "type"] {
            let xml = format!(r#"<color {attr}="core:ColorDef"><red>17</red></color>"#);
            let color = parse_xml_root(xml.as_bytes())?;
            assert_eq!(
                decode_color_edt(&color, "color")?,
                ColorIr::Rgb { r: 17, g: 0, b: 0 }
            );
        }
        let other =
            parse_xml_root(br#"<color xmlns:other="urn:other" other:type="core:ColorDef"/>"#)?;
        assert!(decode_color_edt(&other, "color").is_err());
        Ok(())
    }

    #[test]
    fn designer_xdto_packages_read_type_by_local_name() -> Result<()> {
        let packages = parse_xml_root(
            br#"<XDTOPackages xmlns:i="http://www.w3.org/2001/XMLSchema-instance">
                <Item><Value i:type="xs:string">urn:example</Value></Item>
                <Item><Value type="xr:MDObjectRef">XDTOPackage.Example</Value></Item>
            </XDTOPackages>"#,
        )?;
        assert_eq!(
            decode_xml_xdto_packages(&packages)?,
            IrValue::XdtoPackages(vec![
                XdtoPackageRef::Namespace("urn:example".into()),
                XdtoPackageRef::Reference("XDTOPackage.Example".into()),
            ])
        );
        Ok(())
    }

    #[test]
    fn module_synonym_distinguishes_physical_newline_from_explicit_cr() -> Result<()> {
        use crate::brace_codec::{decode_common_module_row, encode_common_module_row};
        use ibcmd_format_schema::md_object::F_SYNONYM;

        let xml = concat!(
            "<MetaDataObject xmlns:v8=\"http://v8.1c.ru/8.1/data/core\">",
            "<CommonModule uuid=\"11111111-1111-4111-8111-111111111111\">",
            "<Properties><Name>Library</Name><Synonym><v8:item><v8:lang>en</v8:lang>",
            "<v8:content>A\r\nB&#xD;\nC</v8:content></v8:item></Synonym><Comment/>",
            "<Global>false</Global><ClientManagedApplication>false</ClientManagedApplication>",
            "<Server>true</Server><ExternalConnection>false</ExternalConnection>",
            "<ClientOrdinaryApplication>false</ClientOrdinaryApplication><ServerCall>false</ServerCall>",
            "<Privileged>false</Privileged><ReturnValuesReuse>DontUse</ReturnValuesReuse>",
            "</Properties></CommonModule></MetaDataObject>"
        );
        let resolver = MapResolver::default();
        for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
            let object =
                decode_metadata_xml(xml.as_bytes(), ObjectKind::CommonModule, profile, true)?;
            let row = encode_common_module_row(&object, profile, &resolver)?;
            let restored = decode_common_module_row(&row, profile, &resolver)?;
            assert_eq!(
                restored.get(F_SYNONYM),
                Some(&IrValue::Localized(vec![("en".into(), "A\nB\r\nC".into())]))
            );
        }
        Ok(())
    }

    fn schema_with_v4_field() -> (ResolvedSchema, FieldId) {
        let mut schema = ResolvedSchema::resolve(ObjectKind::Language, ProfileId::V8_3_27);
        let mut future = schema
            .fields
            .iter()
            .find(|field| field.id == lang_schema::F_LANGUAGE_CODE)
            .copied()
            .expect("LanguageCode field");
        future.id = FieldId("Language.FutureV4Field");
        future.since = SchemaRevision::V4;
        future.xml.tag = "FutureV4Field";
        future.edt = None;
        let id = future.id;
        schema.fields.push(future);
        schema.xml_order.push(id);
        (schema, id)
    }

    #[test]
    fn xml_writer_downgrades_by_dropping_v4_properties() {
        let (schema, future_id) = schema_with_v4_field();
        let mut object =
            IrObject::new(ObjectKind::Language, "00090429-5429-451f-ab46-3a46bc232a60");
        object.set(lang_schema::F_NAME, IrValue::Str("Русский".to_owned()));
        object.set(
            lang_schema::F_SYNONYM,
            IrValue::Localized(vec![("ru".to_owned(), "Русский".to_owned())]),
        );
        object.set(lang_schema::F_COMMENT, IrValue::Str(String::new()));
        object.set(lang_schema::F_LANGUAGE_CODE, IrValue::Str("ru".to_owned()));
        object.set(future_id, IrValue::Str("future".to_owned()));

        let v3 = encode_metadata_xml_with_schema(
            &object,
            ProfileId::V8_3_27,
            &schema.for_target(SchemaRevision::V3),
            &MapResolver::default(),
        )
        .unwrap();
        assert!(!v3.contains("FutureV4Field"), "{v3}");

        let v4 = encode_metadata_xml_with_schema(
            &object,
            ProfileId::V8_3_27,
            &schema.for_target(SchemaRevision::V4),
            &MapResolver::default(),
        )
        .unwrap();
        assert!(v4.contains("<FutureV4Field>future</FutureV4Field>"), "{v4}");
    }
}
