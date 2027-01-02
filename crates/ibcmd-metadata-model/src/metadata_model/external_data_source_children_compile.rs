//! Inverse of the measured external-source child descriptors for checking a
//! retained stage. Reuses the typed encoder from the compact graph reference.
//! Dimension identities are supplied by the held descriptor.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, anyhow, bail, ensure};
use ibcmd_format_schema::ObjectKind;
use ibcmd_ir::{
    db_object_codec,
    ir::{DbWriteCompat, IrValue},
};
use ibcmd_restructure::brace_list;
use ibcmd_schema::external_data_source_children as schema;
use ibcmd_schema::metadata_kind::COMMAND_KIND;
use ibcmd_xml::{AttributeKind, QName, XmlElement, XmlNode, XmlReader};

use super::attribute::compile_inline_item;
use super::brace::Brace;
use super::export::{ExportContext, write_document};
use super::external_data_source_children::{decode_row, owned_names};
use super::objects::parts::{Obj, restore_crlf};

use super::xml::Element;
use super::{DescriptorContext, ObjectXml, native_text};

/// Dimension and Resource share the same physical column namespace. The two
/// built-in dimension fields are implicit in XML but present in every EDB.
fn validate_column_names<'a>(kind: &str, names: impl Iterator<Item = &'a str>) -> Result<()> {
    let mut columns = BTreeSet::new();
    if kind == schema::DIMENSION_TABLE_KIND {
        columns.insert(schema::DIMENSION_MEMBER_BUILTIN_NAME.to_lowercase());
        columns.insert(schema::DIMENSION_PARENT_BUILTIN_NAME.to_lowercase());
    }
    for qualified in names {
        let (parent, name) = qualified
            .rsplit_once('.')
            .ok_or_else(|| anyhow!("missing EDS column name"))?;
        // Commands belong to the identity graph but project no columns.
        if parent.rsplit('.').next() == Some(COMMAND_KIND) {
            continue;
        }
        ensure!(
            columns.insert(name.to_lowercase()),
            "ambiguous EDS projected column name"
        );
    }
    Ok(())
}

fn identity(raw: &str) -> Result<String> {
    let id = uuid::Uuid::parse_str(raw)?;
    ensure!(!id.is_nil(), "nil EDS child identity");
    Ok(id.to_string())
}

fn logical_name<'a>(object: &ObjectXml<'_>, context: &'a DescriptorContext) -> Result<&'a str> {
    let full = context
        .index
        .objects_by_uuid
        .get(&object.uuid)
        .ok_or_else(|| anyhow!("EDS child missing from source graph"))?;
    let entry = context
        .index
        .objects
        .get(full)
        .ok_or_else(|| anyhow!("EDS child name has no bound source"))?;
    ensure!(
        entry.kind == object.kind && entry.name == object.name && entry.path == object.path,
        "EDS child path/identity differs from source graph"
    );
    Ok(full)
}

fn named_member(context: &DescriptorContext, full: &str, kind: &str, name: &str) -> Result<String> {
    let member = format!("{full}.{kind}.{name}");
    let entry = context
        .index
        .objects
        .get(&member)
        .ok_or_else(|| anyhow!("missing EDS child {member}"))?;
    ensure!(
        entry.kind == kind && entry.name == name,
        "invalid EDS child {member}"
    );
    identity(&entry.uuid)
}

/// Inline ChoiceForm and measured default slots may reference a CommonForm.
fn form_reference(context: &DescriptorContext, text: &str, allow_common: bool) -> Result<Brace> {
    if text.is_empty() {
        return Ok(Brace::nil_uuid());
    }
    let object = context
        .index
        .objects
        .get(text)
        .ok_or_else(|| anyhow!("missing EDS form {text}"))?;
    if object.kind == ibcmd_schema::configuration_root::COMMON_FORM_KIND {
        ensure!(
            allow_common,
            "unmeasured EDS default CommonForm in Designer {}: {text}",
            context.version
        );
    } else {
        ensure!(
            object.kind == schema::FORM_KIND,
            "EDS form slot names a non-form object: {text}"
        );
    }
    Ok(Brace::uuid(&identity(&object.uuid)?))
}

fn default_form_reference(context: &DescriptorContext, text: &str) -> Result<Brace> {
    use ibcmd_platform::XmlFormat;

    let measured = matches!(
        XmlFormat::from_dialect(&context.version),
        Some(XmlFormat::V2_20 | XmlFormat::V2_21 | XmlFormat::V2_22)
    );
    form_reference(context, text, measured)
}

fn field_id(context: &DescriptorContext, full: &str, text: &str) -> Result<String> {
    let prefix = format!("{full}.Field.");
    let name = text
        .strip_prefix(&prefix)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| anyhow!("EDS field reference is not owned by {full}: {text}"))?;
    ensure!(
        !name.contains('.'),
        "EDS field reference contains an unexpected descendant"
    );
    let uuid = context
        .index
        .children
        .get(text)
        .ok_or_else(|| anyhow!("missing EDS field {text}"))?;
    identity(uuid)
}

fn validate_field_refs(obj: &Obj<'_>, full: &str, name: &str) -> Result<()> {
    let children = obj
        .props
        .child(name)
        .map(|container| container.children.as_slice())
        .unwrap_or_default();
    let mut seen = BTreeSet::new();
    for child in children {
        ensure!(
            child.name == schema::FIELD_KIND,
            "unexpected EDS field reference member"
        );
        let id = field_id(obj.cx, full, &child.text)?;
        ensure!(seen.insert(id), "duplicate EDS field reference");
    }
    Ok(())
}

fn validate_members(obj: &Obj<'_>, full: &str, kind: &str) -> Result<()> {
    let mut seen = BTreeSet::new();
    let cube = kind == schema::CUBE_KIND;
    for child in &obj
        .xml
        .child_objects()
        .ok_or_else(|| anyhow!("EDS child graph has no ChildObjects"))?
        .children
    {
        let tag = child.name.as_str();
        let id = if matches!(tag, schema::FORM_KIND | schema::TEMPLATE_KIND)
            || (cube && tag == schema::DIMENSION_TABLE_KIND)
        {
            named_member(obj.cx, full, tag, &child.text)?
        } else if tag == COMMAND_KIND {
            inline_identity(obj, full, child)?
        } else if (cube && matches!(tag, schema::DIMENSION_KIND | schema::RESOURCE_KIND))
            || (!cube && tag == schema::FIELD_KIND)
        {
            let id = inline_identity(obj, full, child)?;
            let props = child
                .child(schema::XML_PROPERTIES)
                .ok_or_else(|| anyhow!("EDS inline member has no Properties"))?;
            form_reference(
                obj.cx,
                props.child_text("ChoiceForm").unwrap_or_default(),
                true,
            )?;
            id
        } else {
            bail!("unrepresented EDS {kind} child {tag}")
        };
        ensure!(seen.insert(id), "duplicate EDS child identity");
    }
    Ok(())
}

pub(super) fn compile_table(
    object: &ObjectXml<'_>,
    original: &[u8],
    context: &DescriptorContext,
    export: &ExportContext,
) -> Result<Brace> {
    let full = logical_name(object, context)?;
    ensure!(
        full.starts_with(ibcmd_schema::external_data_source::FULL_NAME_PREFIX)
            && full.split('.').count() == 4,
        "invalid external-source Table owner"
    );
    let obj = Obj::new(object, context)?;
    for name in ["KeyFields", "InputByString", "DataLockFields"] {
        validate_field_refs(&obj, full, name)?;
    }
    for name in ["PresentationField", "ParentField", "DataVersionField"] {
        if !obj.text(name).is_empty() {
            field_id(context, full, obj.text(name))?;
        }
    }
    finish_descriptor(
        &obj,
        ObjectKind::ExternalDataSourceTable,
        original,
        export,
        &[],
    )
}

fn inline_identity(obj: &Obj<'_>, full: &str, child: &Element) -> Result<String> {
    let id = identity(
        child
            .attr("uuid")
            .ok_or_else(|| anyhow!("EDS member has no identity"))?,
    )?;
    let name = child
        .path(&[schema::XML_PROPERTIES, "Name"])
        .ok_or_else(|| anyhow!("EDS member has no name"))?;
    let nested = format!("{full}.{}.{}", child.name, name.text);
    ensure!(
        obj.cx.index.children.get(&nested).map(String::as_str) == Some(id.as_str()),
        "EDS inline member identity differs from source graph: {nested}"
    );
    Ok(id)
}

/// Child descriptors in the source inventory and the owner's XML must name
/// exactly the same objects. A descriptor left on disk after removing its
/// reference must not create an unreachable Config row.
pub(super) fn verify_members(
    owner: &ObjectXml<'_>,
    context: &DescriptorContext,
    kinds: &[&str],
) -> Result<()> {
    let directory = owner.path.with_extension("");
    let mut paths = BTreeSet::new();
    if let Some(children) = owner.child_objects() {
        for child in &children.children {
            let kind = child.name.as_str();
            if !kinds.contains(&kind) {
                continue;
            }
            ensure!(
                ibcmd_1c_text::is_source_path_segment(&child.text),
                "invalid EDS member name"
            );
            let path = directory
                .join(schema::collection(kind))
                .join(format!("{}.xml", child.text));
            ensure!(paths.insert(path), "duplicate EDS member path");
        }
    }
    for entry in context
        .index
        .objects
        .values()
        .filter(|e| kinds.contains(&e.kind.as_str()))
    {
        if entry.path.parent().and_then(|p| p.parent()) == Some(directory.as_path()) {
            ensure!(
                paths.remove(&entry.path)
                    && context.index.objects_by_uuid.get(&entry.uuid) == Some(&entry.full_name),
                "unbound EDS member descriptor"
            );
        }
    }
    ensure!(paths.is_empty(), "incomplete EDS member inventory");
    Ok(())
}

pub(super) fn compile_cube(
    object: &ObjectXml<'_>,
    original: &[u8],
    context: &DescriptorContext,
    export: &ExportContext,
) -> Result<Brace> {
    let full = logical_name(object, context)?;
    ensure!(
        full.starts_with(ibcmd_schema::external_data_source::FULL_NAME_PREFIX)
            && full.split('.').count() == 4,
        "invalid external-source Cube owner"
    );
    let obj = Obj::new(object, context)?;
    finish_descriptor(
        &obj,
        ObjectKind::ExternalDataSourceCube,
        original,
        export,
        &[],
    )
}

fn source_uuid_bound(context: &DescriptorContext, id: &str) -> bool {
    context.index.objects_by_uuid.contains_key(id)
        || context.index.children.values().any(|value| value == id)
        || context
            .index
            .generated_types
            .values()
            .any(|entry| entry.type_id == id || entry.value_id == id)
        || context.index.configuration_uuid.as_deref() == Some(id)
}

fn hidden_dimension_ids(context: &DescriptorContext, ids: [String; 2]) -> Result<[String; 2]> {
    ensure!(
        ids[0] != ids[1],
        "duplicate hidden EDS dimension field identities"
    );
    for id in &ids {
        let parsed = uuid::Uuid::parse_str(id)?;
        ensure!(
            parsed.get_version_num() == 4
                && parsed.get_variant() == uuid::Variant::RFC4122
                && parsed.to_string() == *id,
            "invalid hidden EDS dimension field identity"
        );
        ensure!(
            !source_uuid_bound(context, id),
            "hidden EDS dimension field collides with source graph"
        );
    }
    Ok(ids)
}

fn scalar(name: &str, value: impl ToString) -> Element {
    Element {
        name: name.to_owned(),
        text: value.to_string(),
        ..Element::default()
    }
}

fn container(name: &str, children: Vec<Element>) -> Element {
    Element {
        name: name.to_owned(),
        children,
        ..Element::default()
    }
}

/// Reuse the common attribute encoder for the two hidden Field records.
/// Their exact shape is measured native data, not a new XML-side identity.
fn hidden_dimension_field(
    context: &DescriptorContext,
    id: &str,
    name: &str,
    pattern: Element,
) -> Result<Brace> {
    let props = container(
        schema::XML_PROPERTIES,
        vec![
            scalar("Name", name),
            pattern,
            scalar("NameInDataSource", format!("[{name}]")),
            scalar("ReadOnly", "false"),
            scalar("AllowNull", "true"),
        ],
    );
    let field = Element {
        name: schema::FIELD_KIND.to_owned(),
        attrs: vec![("uuid".to_owned(), id.to_owned())],
        children: vec![props],
        ..Element::default()
    };
    compile_inline_item(&field, ObjectKind::ExternalDataSourceField, context)
}

pub(super) fn compile_dimension_table(
    object: &ObjectXml<'_>,
    original: &[u8],
    context: &DescriptorContext,
    export: &ExportContext,
    stored_ids: [String; 2],
) -> Result<Brace> {
    let full = logical_name(object, context)?;
    ensure!(
        full.starts_with(ibcmd_schema::external_data_source::FULL_NAME_PREFIX)
            && full.split('.').count() == 6,
        "invalid external-source DimensionTable owner"
    );
    let obj = Obj::new(object, context)?;
    if !obj.text("PresentationField").is_empty() {
        field_id(context, full, obj.text("PresentationField"))?;
    }
    let [member, parent] = hidden_dimension_ids(context, stored_ids)?;
    let [reference_type, _] = obj.generated("Ref")?;
    let reference_type = reference_type
        .as_atom()
        .ok_or_else(|| anyhow!("missing generated DimensionTable Ref TypeId"))?;
    let member_pattern = container(
        "Type",
        vec![
            scalar("Type", "xs:string"),
            container(
                "StringQualifiers",
                vec![
                    scalar("Length", schema::DIMENSION_MEMBER_BUILTIN_LENGTH),
                    scalar("AllowedLength", "Variable"),
                ],
            ),
        ],
    );
    let parent_pattern = container("Type", vec![scalar("TypeId", reference_type)]);
    let builtins = [
        (
            schema::DIMENSION_MEMBER_FIELD_SLOT,
            hidden_dimension_field(
                context,
                &member,
                schema::DIMENSION_MEMBER_BUILTIN_NAME,
                member_pattern,
            )?,
        ),
        (
            schema::DIMENSION_PARENT_FIELD_SLOT,
            hidden_dimension_field(
                context,
                &parent,
                schema::DIMENSION_PARENT_BUILTIN_NAME,
                parent_pattern,
            )?,
        ),
        (
            schema::DIMENSION_MEMBER_TYPED_REF_SLOT,
            brace_list![
                Brace::num(0),
                Brace::num(1),
                super::types::metadata_ref_uuid(&member)
            ],
        ),
        (
            schema::DIMENSION_PARENT_FIELD_REF_SLOT,
            Brace::uuid(&parent),
        ),
    ];
    finish_descriptor(
        &obj,
        ObjectKind::ExternalDataSourceCubeDimensionTable,
        original,
        export,
        &builtins,
    )
}

fn finish_descriptor(
    obj: &Obj<'_>,
    object_kind: ObjectKind,
    original: &[u8],
    export: &ExportContext,
    builtins: &[(usize, Brace)],
) -> Result<Brace> {
    let kind = object_kind.xml_name();
    let full = logical_name(obj.xml, obj.cx)?;
    validate_members(obj, full, kind)?;
    for name in [
        "DefaultObjectForm",
        "DefaultRecordForm",
        "DefaultListForm",
        "DefaultChoiceForm",
    ] {
        default_form_reference(obj.cx, obj.text(name))?;
    }
    let mut ir = super::decode_metadata_element(obj.xml.element, object_kind, obj.cx)?;
    let mut data_type_normalized = false;
    if object_kind == ObjectKind::ExternalDataSourceTable {
        let data_type = obj.text(schema::TABLE_DATA_TYPE_PROPERTY);
        let normalized = schema::normalize_table_data_type(
            data_type,
            obj.props
                .child("KeyFields")
                .map_or(0, |keys| keys.children.len()),
        );
        data_type_normalized = data_type != normalized;
        if data_type_normalized {
            ir.set(
                ibcmd_format_schema::external_data_source::F_TABLE_DATA_TYPE,
                IrValue::Enum(Some(normalized.to_owned())),
            );
        }
    }
    let spec = db_object_codec::db_wire_spec(object_kind)
        .ok_or_else(|| anyhow!("no EDS wire spec for {kind}"))?;
    let mut row = db_object_codec::encode_db_object_row_with_builtins(
        &ir,
        spec,
        super::profile_for_version(&obj.cx.version)?,
        DbWriteCompat::Modern8_3_27,
        &super::ContextResolver(obj.cx),
        builtins,
    )?;
    restore_crlf(&mut row);
    validate_identity_graph(obj, kind, &row)?;

    let rendered = write_document(&decode_row(kind, &row, export)?, &export.version);
    verify_roundtrip(original, rendered.as_bytes(), data_type_normalized)?;
    Ok(row)
}

/// Cross-check the exact descriptor identity graph against the captured
/// source index, before the decoder resolves any reference. A second logical
/// source binding must not reuse a local object, field, type or value ID.
fn validate_identity_graph(obj: &Obj<'_>, kind: &str, row: &Brace) -> Result<()> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Binding {
        Object,
        Child,
        Type,
        Value,
    }
    let context = obj.cx;
    let full = logical_name(obj.xml, context)?;
    let owner = full
        .rsplit_once('.')
        .and_then(|(stem, _)| stem.rsplit_once('.'))
        .map(|(owner, _)| owner)
        .ok_or_else(|| anyhow!("invalid EDS logical owner"))?;
    let names = owned_names(kind, row, owner)?;
    validate_column_names(kind, names.children.iter().map(|(name, _)| name.as_str()))?;
    ensure!(
        names.full_name == full && names.uuid == obj.xml.uuid,
        "EDS descriptor identity disagrees with source graph"
    );
    let mut expected = BTreeMap::new();
    let mut add = |id: &str, binding: Binding, name: &str| -> Result<()> {
        ensure!(
            expected
                .insert(identity(id)?, (binding, name.to_owned()))
                .is_none(),
            "duplicate EDS object, field or generated identity"
        );
        Ok(())
    };
    add(&names.uuid, Binding::Object, &names.full_name)?;
    for (name, id) in &names.children {
        ensure!(
            context.index.children.get(name) == Some(id),
            "EDS inline child identity differs from captured graph: {name}"
        );
        add(id, Binding::Child, name)?;
    }
    for generated in &names.types {
        let captured = context
            .index
            .generated_types
            .get(&generated.name)
            .ok_or_else(|| anyhow!("missing captured EDS generated type {}", generated.name))?;
        ensure!(
            captured.category == generated.category
                && captured.type_id == generated.type_id
                && captured.value_id == generated.value_id,
            "EDS generated type differs from captured graph: {}",
            generated.name
        );
        add(&generated.type_id, Binding::Type, &generated.name)?;
        add(&generated.value_id, Binding::Value, &generated.name)?;
    }
    let same_binding = |id: &str, binding: Binding, name: &str| -> Result<()> {
        if let Some((expected_kind, expected_name)) = expected.get(id) {
            ensure!(
                *expected_kind == binding && expected_name == name,
                "EDS identity is also bound by another source object: {name}"
            );
        }
        Ok(())
    };
    for (name, entry) in &context.index.objects {
        same_binding(&entry.uuid, Binding::Object, name)?;
    }
    for (name, id) in &context.index.children {
        same_binding(id, Binding::Child, name)?;
    }
    for (name, entry) in &context.index.generated_types {
        same_binding(&entry.type_id, Binding::Type, name)?;
        same_binding(&entry.value_id, Binding::Value, name)?;
    }
    Ok(())
}

/// Namespace-aware structural comparison against the row decoder. Ignore
/// only document formatting, unused namespace declarations and ordering of
/// named property/generated-type fields. Collection item order is retained.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Signature {
    name: (String, String),
    attrs: BTreeMap<(String, String), String>,
    text: String,
    children: Vec<Signature>,
}

type Namespaces = BTreeMap<String, String>;
fn expanded(name: &QName, namespaces: &Namespaces, attribute: bool) -> Result<(String, String)> {
    let uri = match name.prefix() {
        Some(prefix) => namespaces
            .get(prefix)
            .ok_or_else(|| anyhow!("undeclared XML prefix {prefix}"))?
            .clone(),
        None if !attribute => namespaces.get("").cloned().unwrap_or_default(),
        None => String::new(),
    };
    Ok((uri, name.local().to_owned()))
}

fn qname_value(text: &str, namespaces: &Namespaces) -> String {
    if let Some((prefix, local)) = text.split_once(':')
        && let Some(uri) = namespaces.get(prefix)
    {
        format!("{{{uri}}}{local}")
    } else {
        text.to_owned()
    }
}

fn signature(element: &XmlElement, inherited: &Namespaces) -> Result<Signature> {
    let mut namespaces = inherited.clone();
    for attribute in element.attributes() {
        if let AttributeKind::Namespace(prefix) = attribute.kind() {
            namespaces.insert(
                prefix.clone().unwrap_or_default(),
                attribute.value().to_owned(),
            );
        }
    }
    let name = expanded(element.name(), &namespaces, false)?;
    let mut attrs = BTreeMap::new();
    for attribute in element.attributes() {
        if let AttributeKind::Ordinary(key) = attribute.kind() {
            let key = expanded(key, &namespaces, true)?;
            let value = if key.0 == schema::XML_SCHEMA_INSTANCE_NAMESPACE
                && key.1 == schema::XML_TYPE_ATTRIBUTE
            {
                qname_value(attribute.value(), &namespaces)
            } else {
                attribute.value().to_owned()
            };
            ensure!(
                attrs.insert(key, value).is_none(),
                "duplicate EDS XML attribute"
            );
        }
    }
    let mut text = String::new();
    let mut children = Vec::new();
    for child in element.children() {
        match child {
            XmlNode::Element(child) => children.push(signature(child, &namespaces)?),
            XmlNode::Text(value) => text.push_str(value.value()),
            XmlNode::CData(value) => text.push_str(value.value()),
            XmlNode::Comment(_) => {}
            _ => bail!("unsupported EDS XML node"),
        }
    }
    if !children.is_empty() && text.trim().is_empty() {
        text.clear();
    }
    if matches!(
        name.1.as_str(),
        schema::XML_PROPERTIES | schema::XML_INTERNAL_INFO
    ) {
        children.sort();
    }
    let text = if name.0 == schema::XML_CORE_NAMESPACE && name.1 == schema::XML_TYPE_NAME {
        qname_value(&text, &namespaces)
    } else {
        native_text(&text)
    };
    Ok(Signature {
        name,
        attrs,
        text,
        children,
    })
}

fn verify_roundtrip(original: &[u8], rendered: &[u8], data_type_normalized: bool) -> Result<()> {
    let source = XmlReader::from_slice(original)?;
    let result = XmlReader::from_slice(rendered)?;
    let mut source = signature(source.root(), &Namespaces::new())?;
    let result = signature(result.root(), &Namespaces::new())?;
    if data_type_normalized {
        // Exactly one namespace-bound property may differ when the measured
        // native multi/zero-key normalization is selected by the compiler.
        let [table] = source.children.as_mut_slice() else {
            bail!("invalid EDS Table source envelope")
        };
        ensure!(
            table.name.0 == schema::XML_METADATA_NAMESPACE && table.name.1 == schema::TABLE_KIND,
            "invalid EDS Table source namespace"
        );
        let properties = table
            .children
            .iter_mut()
            .find(|node| {
                node.name.0 == schema::XML_METADATA_NAMESPACE
                    && node.name.1 == schema::XML_PROPERTIES
            })
            .ok_or_else(|| anyhow!("missing EDS Table properties"))?;
        let mut matching = properties.children.iter_mut().filter(|node| {
            node.name.0 == schema::XML_METADATA_NAMESPACE
                && node.name.1 == schema::TABLE_DATA_TYPE_PROPERTY
        });
        let prop = matching
            .next()
            .ok_or_else(|| anyhow!("missing EDS TableDataType"))?;
        ensure!(
            matching.next().is_none()
                && prop.attrs.is_empty()
                && prop.children.is_empty()
                && prop.text == schema::TABLE_DATA_TYPE_OBJECT,
            "invalid native EDS TableDataType normalization"
        );
        prop.text = schema::TABLE_DATA_TYPE_RECORD.to_owned();
    }
    ensure!(
        source == result,
        "EDS child source contains a property, identity, or child not represented by the native descriptor"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata_model::index::ObjectEntry;

    #[test]
    fn projected_columns_have_one_namespace_per_virtual_relation() {
        let duplicate = ["Cube.Dimension.Amount", "Cube.Resource.amount"];
        assert!(validate_column_names(schema::CUBE_KIND, duplicate.into_iter()).is_err());
        for name in ["Field.member_unique_name", "Field.PARENT_UNIQUE_NAME"] {
            assert!(
                validate_column_names(schema::DIMENSION_TABLE_KIND, std::iter::once(name)).is_err()
            );
            assert!(validate_column_names(schema::TABLE_KIND, std::iter::once(name)).is_ok());
        }
    }

    #[test]
    fn default_form_reference_checks_the_indexed_kind_and_dialect() -> Result<()> {
        let id = uuid::Uuid::from_u128(1).to_string();
        for version in ["2.20", "2.21", "2.22", "2.23"] {
            let mut cx = DescriptorContext::standalone(version);
            assert_eq!(default_form_reference(&cx, "")?, Brace::nil_uuid());
            assert!(default_form_reference(&cx, "CommonForm.Missing").is_err());
            for (kind, accepted) in [
                (
                    ibcmd_schema::configuration_root::COMMON_FORM_KIND,
                    version != "2.23",
                ),
                (schema::FORM_KIND, true),
                (ibcmd_schema::metadata_kind::CATALOG_KIND, false),
            ] {
                let full_name = format!("{kind}.Example");
                cx.index.objects.insert(
                    full_name.clone(),
                    ObjectEntry {
                        kind: kind.into(),
                        name: "Example".into(),
                        uuid: id.clone(),
                        full_name: full_name.clone(),
                        path: Default::default(),
                    },
                );
                if accepted {
                    assert_eq!(default_form_reference(&cx, &full_name)?, Brace::uuid(&id));
                } else {
                    assert!(default_form_reference(&cx, &full_name).is_err());
                }
                if kind == ibcmd_schema::configuration_root::COMMON_FORM_KIND {
                    assert_eq!(form_reference(&cx, &full_name, true)?, Brace::uuid(&id));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn table_command_can_share_a_field_name_but_not_its_identity() -> Result<()> {
        let full = "ExternalDataSource.Source.Table.T";
        let field = uuid::Uuid::new_v4().to_string();
        let command = uuid::Uuid::new_v4().to_string();
        let mut context = DescriptorContext::standalone("2.20");
        context
            .index
            .children
            .insert(format!("{full}.Field.Open"), field.clone());
        let check = |context: &DescriptorContext, id: &str| -> Result<()> {
            let xml = format!(
                r#"<Table><Properties/><ChildObjects>
                <Field uuid="{field}"><Properties><Name>Open</Name></Properties></Field>
                <Command uuid="{id}"><Properties><Name>Open</Name></Properties></Command>
                </ChildObjects></Table>"#
            );
            let element = super::super::xml::parse_element_tree(xml.as_bytes())?;
            let table = ObjectXml {
                element: &element,
                kind: schema::TABLE_KIND,
                uuid: uuid::Uuid::new_v4().to_string(),
                name: "T".into(),
                path: std::path::Path::new("T.xml"),
            };
            validate_members(&Obj::new(&table, context)?, full, table.kind)?;
            validate_column_names(
                table.kind,
                context.index.children.keys().map(String::as_str),
            )
        };
        let key = format!("{full}.Command.Open");
        context.index.children.insert(key.clone(), command.clone());
        check(&context, &command)?;
        assert!(check(&context, &field).is_err());
        context.index.children.insert(key, field.clone());
        assert!(check(&context, &field).is_err());
        Ok(())
    }
}
