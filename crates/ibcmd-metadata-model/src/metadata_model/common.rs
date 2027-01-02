//! Shared descriptor helpers and owner-specific form envelopes. BasicForm
//! records and owned templates use the schema-driven codecs in ibcmd-ir.

#[path = "common_export.rs"]
pub(crate) mod export;
#[path = "forms_export.rs"]
pub(crate) mod forms_export;

use anyhow::{Context, Result, anyhow};

use super::brace::Brace;
use super::root::ConfigurationShape;
use super::xml::{Element, MetadataXml};
use super::{DescriptorContext, ObjectXml, native_text, not_yet, parse_bool};
use ibcmd_format_schema::{ObjectKind, ProfileId, ValueMap, basic_form, basic_template};
use ibcmd_ir::brace_codec;
use ibcmd_restructure::brace_list;

pub fn compile(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<Brace> {
    let mut tree = compile_tree(object, context)?;
    crlf_strings(&mut tree);
    Ok(tree)
}

fn compile_tree(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<Brace> {
    if let Some(codec) = super::ir_codec::for_kind(object.kind) {
        return super::ir_codec::compile_row_from_object(codec, object, context);
    }
    use ibcmd_format_schema::metadata_kind::CommonObjectKind as K;
    use ibcmd_format_schema::metadata_kind::common_object_kind;

    let Some(kind) = common_object_kind(object.kind) else {
        return Err(not_yet(object));
    };
    Ok(match kind {
        K::ExternalDataSource => super::external_data_source::compile(object, context)?,
        K::Form => owned_form(object, context)?,
        K::CommonForm => common_form(object, context)?,
        K::Template
        | K::Interface
        | K::CommonPicture
        | K::CommonTemplate
        | K::Role
        | K::PaletteColor
        | K::Style
        | K::StyleItem
        | K::XdtoPackage
        | K::CommandGroup
        | K::CommonCommand
        | K::WsReference
        | K::Bot
        | K::IntegrationService
        | K::HttpService
        | K::WebSocketClient
        | K::WebService
        | K::Subsystem => unreachable!("handled by ir_codec"),
    })
}

// ---------------------------------------------------------------------------
// Shared pieces
// ---------------------------------------------------------------------------

/// A stored string breaks its lines with CR LF where the XML text holds a
/// bare LF (multi-line synonyms, tooltips, explanations): `native_text` over
/// every string of a compiled tree.
pub fn crlf_strings(node: &mut Brace) {
    match node {
        Brace::Str(value) if value.contains('\n') => *value = native_text(value),
        Brace::List(items) => items.iter_mut().for_each(crlf_strings),
        _ => {}
    }
}

/// `(lang, text)` pairs of a localized string.
pub type Localized = Vec<(String, String)>;

/// The `{3,{1,0,<uuid>},"Name",<synonym>,"Comment",0,0,<nil>,0}` block every
/// object and child object starts with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Header {
    pub uuid: String,
    pub name: String,
    pub synonym: Localized,
    pub comment: String,
}

/// Check the textual domains used by metadata registry serialization. Display
/// text remains unrestricted; object names and language tags are identifiers.
pub fn validate_registry_identity(name: &str, synonyms: &[(String, String)]) -> Result<()> {
    let mut chars = name.chars();
    anyhow::ensure!(
        chars
            .next()
            .is_some_and(|first| first.is_alphabetic() || first == '_')
            && chars.all(|ch| ch.is_alphanumeric() || ch == '_'),
        "metadata name is not a 1C identifier"
    );
    validate_registry_synonyms(synonyms)
}

/// Validate the registry's shared language keys independently of each
/// metadata family's name domain.
pub fn validate_registry_synonyms(synonyms: &[(String, String)]) -> Result<()> {
    let mut languages = std::collections::BTreeSet::new();
    anyhow::ensure!(
        synonyms.iter().all(|(language, _)| {
            let mut parts = language.split(['-', '_']);
            parts.next().is_some_and(|first| {
                !first.is_empty() && first.bytes().all(|ch| ch.is_ascii_alphabetic())
            }) && parts
                .all(|part| !part.is_empty() && part.bytes().all(|ch| ch.is_ascii_alphanumeric()))
                && languages.insert(language.as_str())
        }),
        "metadata synonym language is malformed, empty or duplicated"
    );
    Ok(())
}

impl Header {
    pub fn from_properties(uuid: &str, properties: &Element) -> Self {
        Self {
            uuid: uuid.to_ascii_lowercase(),
            name: text(properties, "Name").to_string(),
            synonym: localized_of(properties, "Synonym"),
            comment: text(properties, "Comment").to_string(),
        }
    }

    pub fn of(object: &ObjectXml<'_>) -> Result<Self> {
        Ok(Self::from_properties(&object.uuid, object.properties()?))
    }

    /// A child object element (`<Operation uuid=...>`).
    pub fn of_child(element: &Element) -> Result<Self> {
        let uuid = element
            .attr("uuid")
            .ok_or_else(|| anyhow!("<{}> has no uuid", element.name))?;
        Ok(Self::from_properties(uuid, child_properties(element)?))
    }

    pub fn to_brace(&self) -> Brace {
        ibcmd_ir::md_header::MdObjectHeader::native(
            &self.uuid,
            &self.name,
            self.synonym.clone(),
            &self.comment,
        )
        .encode()
        .expect("native V3 md header always encodes")
    }
}

fn child_properties(element: &Element) -> Result<&Element> {
    element
        .child("Properties")
        .ok_or_else(|| anyhow!("<{}> has no <Properties>", element.name))
}

/// `{N,"lang","text",...}`, `{0}` when empty.
pub fn localized_brace(pairs: &[(String, String)]) -> Brace {
    let mut items = vec![Brace::num(pairs.len() as i64)];
    for (lang, content) in pairs {
        items.push(Brace::str(lang.clone()));
        items.push(Brace::str(content.clone()));
    }
    Brace::List(items)
}

fn text<'a>(properties: &'a Element, name: &str) -> &'a str {
    properties.child_text(name).unwrap_or_default()
}

fn localized_of(properties: &Element, name: &str) -> Localized {
    properties
        .child(name)
        .map(Element::localized)
        .unwrap_or_default()
}

/// A boolean property; an absent one reads `false`.
fn flag(properties: &Element, name: &str) -> Result<bool> {
    match properties.child_text(name) {
        None => Ok(false),
        Some(value) => parse_bool(value.trim()).with_context(|| format!("<{name}>")),
    }
}

/// Numeric codes used by the service caches, from the descriptor vocabulary.
fn enum_prop(properties: &Element, name: &str, map: ValueMap) -> Result<i64> {
    let entry = map
        .from_xml(Some(text(properties, name).trim()))
        .with_context(|| format!("no code for {name}"))?;
    Ok(entry.brace.parse()?)
}

/// Stored subsystem content reference to a metadata object.
pub use ibcmd_ir::typed_value::metadata_ref_uuid as design_time_reference;

/// Whether descriptors take the layout 8.5.1 introduced (form record 14,
/// `{4,...}` colours, `{8,...}` fonts): the tree's platform stores that
/// layout (the registry's `form_layout()`) and the tree is stored in it
/// ([`tree_stores_layout_8_5_1`]).
pub fn stores_layout_8_5_1(context: &DescriptorContext) -> bool {
    if context.platform().xml_format() == ibcmd_platform::XmlFormat::V2_22 {
        return true;
    }
    context.platform().form_layout() >= ibcmd_platform::FormLayout::V8_5_1
        && context.source.bound_form_layout().map_or_else(
            || {
                context
                    .source
                    .cached_tree_layout_8_5_1(|| tree_stores_layout_8_5_1(&context.root))
            },
            |layout| layout >= ibcmd_platform::FormLayout::V8_5_1,
        )
}

/// Whether platform 8.5 stores the configuration of the XML 2.21 tree at
/// `root` in the 8.5.1 layout (forms, styles, the `{76,...}` Configuration
/// tuple). Either the configuration properties require the current root,
/// the tree contains a form that requires it, or a fresh import writes
/// style or route-map primitives in that layout.
///
/// The layout is the configuration's, not the XML dialect's, and not its
/// compatibility alone. The BSP 8.5 clone (`Version8_5_1`) stores every form
/// and style item the 8.5 way; the ERP УХ 8.5 clone (`Version8_3_27`, a
/// database carried over from 8.3.27) stores all 13 053 of them the 8.3.27
/// way, while both trees spell the descriptors identically; and the
/// configuration 8.5.1.1529 built from XML at `Version8_3_27` and saved
/// (`home_page/one_column_v85/input.cf`, `_onecdec/make_home_page_fixtures.py`)
/// stores its forms (`{59,...}` bodies, `{14,...}` descriptors) and its
/// Configuration tuple (`{76,...}`) the 8.5 way. Every 2.21 form of a
/// configuration stored the 8.3.27 way names its window opening mode and
/// group, which the forms of the third one do not.
///
/// Fresh 8.5.1.1621 imports of style items and process flowcharts use V76,
/// colour 4 and font 8 even with both storage flags off. In Version8_3_12
/// this holds even with both leading form properties set. For a possible
/// V68 tree with managed forms retain the existing form evidence: carried
/// archives keep route colours 3 and fonts 7 and may mix style revisions.
/// A bound storage layout takes precedence over this XML-only decision.
pub fn tree_stores_layout_8_5_1(root: &std::path::Path) -> bool {
    use std::io::Read;
    let shape = configuration_layout(root);
    if shape == ConfigurationShape::V76 {
        return true;
    }
    let styles = root.join(ibcmd_format_schema::style_item::SOURCE_FOLDER);
    let processes = root.join(ibcmd_format_schema::business_process::SOURCE_FOLDER);
    let mut primitives = false;
    let mut managed = false;
    for entry in walkdir::WalkDir::new(root)
        .into_iter()
        .filter_entry(super::audit::source_entry)
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
    {
        let path = entry.path();
        if entry.depth() == 2
            && path.starts_with(&styles)
            && entry
                .file_name()
                .to_str()
                .is_some_and(super::audit::is_descriptor_xml)
        {
            primitives = true;
            continue;
        }
        if path.parent().and_then(|parent| parent.file_name())
            != Some(std::ffi::OsStr::new(
                ibcmd_schema::metadata_kind::BODY_DIRECTORY,
            ))
        {
            continue;
        }
        if entry.depth() == 4
            && path.starts_with(&processes)
            && entry.file_name() == super::bodies_flowchart::FLOWCHART_XML
        {
            primitives = true;
        }
        if entry.file_name() == ibcmd_schema::metadata_kind::MANAGED_FORM_BODY {
            managed = true;
            // The leading root elements precede all nested elements.
            let mut head = Vec::with_capacity(FORM_HEAD_BYTES);
            if std::fs::File::open(path)
                .and_then(|file| file.take(FORM_HEAD_BYTES as u64).read_to_end(&mut head))
                .is_ok()
                && form_needs_layout_8_5_1(&String::from_utf8_lossy(&head))
            {
                return true;
            }
        }
    }
    primitives && (shape == ConfigurationShape::V67 || !managed)
}

/// How much of a `Form.xml` [`form_needs_layout_8_5_1`] reads.
const FORM_HEAD_BYTES: usize = 64 * 1024;

/// Whether the head of a 2.21 `Form.xml` describes a form only the 8.5.1
/// layout holds: its root names no `WindowOpeningMode` or no `Group`. The
/// 8.3.27 root record has no unset state for either, and platform 8.5 prints
/// a form stored that way with both (`DontBlock`, `Vertical` when 8.3.27
/// leaves them out; `mssql_dump::form::xml_2_21_writer::upgrade_form_root`,
/// fitted on ERP УХ 8.5), so a 2.21 form without one was stored the 8.5 way,
/// where both may be unset. A head that does not reach the root's first
/// nested element (`AutoCommandBar`, `ChildItems`, ...) decides nothing.
fn form_needs_layout_8_5_1(head: &str) -> bool {
    let Some(form) = head.find("<Form ") else {
        return false;
    };
    let open_end = head[form..].find('>').map_or(head.len(), |end| form + end);
    if !head[form..open_end].contains("version=\"2.21\"") {
        return false;
    }
    let Some(leading_end) = [
        "\n\t<AutoCommandBar",
        "\n\t<Events>",
        "\n\t<ChildItems>",
        "\n\t<Attributes>",
        "\n\t<Commands>",
        "\n\t<Parameters>",
        "\n\t<CommandInterface>",
        "\n</Form>",
    ]
    .iter()
    .filter_map(|marker| head[open_end..].find(marker))
    .min() else {
        return false;
    };
    let leading = &head[open_end..open_end + leading_end];
    !leading.contains("\n\t<WindowOpeningMode>") || !leading.contains("\n\t<Group>")
}

fn configuration_layout(root: &std::path::Path) -> ConfigurationShape {
    let Ok(bytes) = std::fs::read(root.join("Configuration.xml")) else {
        return ConfigurationShape::V76;
    };
    let Ok(doc) = MetadataXml::parse(&bytes) else {
        return ConfigurationShape::V76;
    };
    doc.object()
        .ok()
        .and_then(|object| object.child("Properties"))
        .map_or(ConfigurationShape::V76, |properties| {
            super::root::minimum_shape_2_21(properties, doc.version().unwrap_or_default())
        })
}

// ---------------------------------------------------------------------------
// Owned Template
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    pub header: Header,
    pub template_type: i64,
}

impl Template {
    /// The service cache only represents native header facts and TemplateType.
    /// Re-encode that exact projection, rejecting any additional stored state.
    pub fn from_owned_brace(row: &Brace) -> Result<Self> {
        let profile = ProfileId::V8_3_27;
        let object = brace_codec::decode_template_descriptor_row(row, profile)?;
        anyhow::ensure!(
            !object.is_adopted()
                && brace_codec::encode_template_descriptor_row(&object, profile)? == *row,
            "owned Template descriptor has unrepresented stored fields"
        );
        Ok(Self {
            header: super::projection::header(&object),
            template_type: super::projection::enum_code(
                &object,
                basic_template::F_TEMPLATE_TYPE,
                basic_template::TEMPLATE_TYPE_VALUES,
                "Template",
                "TemplateType",
            )?,
        })
    }

    pub fn from_xml(object: &ObjectXml<'_>) -> Result<Self> {
        Ok(Self {
            header: Header::of(object)?,
            template_type: enum_prop(
                object.properties()?,
                "TemplateType",
                basic_template::TEMPLATE_TYPE_VALUES,
            )?,
        })
    }
}

/// A canonical StyleItem descriptor value using the measured 8.5 palette
/// vocabulary. This fact is used by first publication's shape admission;
/// source compilation and export behavior remain unchanged.
pub fn style_item_uses_modern_palette(properties: &Element) -> bool {
    properties.child("Value").is_some_and(|value| {
        ibcmd_1c_vocab::palette::index_of_spelling(value.text.trim()).is_some()
    })
}

/// Every colour and font tuple of a tree respelled the 8.5 way, members
/// recognised by shape: a colour is `{3,<space 0-4>,{<int>}|{0,<uuid>}}`,
/// a font `{7,<kind>,<mask>,...,1,<scale>}` (kind 3 with no members, kinds
/// 1 and 2 with a reference list) or the nineteen-member absolute font --
/// the tests of `load_8_5_1::up_convert_primitives`.
pub fn up_convert_primitives_8_5_1(node: &mut Brace) {
    let Brace::List(members) = node else {
        return;
    };
    for member in members.iter_mut() {
        up_convert_primitives_8_5_1(member);
    }
    let atom = |index: usize| members.get(index).and_then(Brace::as_atom);
    let is_int = |text: Option<&str>| {
        text.is_some_and(|text| {
            let digits = text.strip_prefix('-').unwrap_or(text);
            !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
        })
    };
    let color = members.len() == 3
        && atom(0) == Some("3")
        && matches!(atom(1), Some("0" | "1" | "2" | "3" | "4"))
        && match members[2].as_list() {
            Some([Brace::Atom(value)]) => is_int(Some(value)),
            Some([Brace::Atom(zero), Brace::Atom(uuid)]) => {
                zero == "0" && super::types::is_uuid(uuid)
            }
            _ => false,
        };
    let absolute_font = members.len() == 19
        && atom(0) == Some("7")
        && atom(1) == Some("0")
        && is_int(atom(2))
        && matches!(members[16], Brace::Str(_))
        && atom(17) == Some("1")
        && is_int(atom(18));
    let font = members.len() >= 5
        && atom(0) == Some("7")
        && is_int(atom(2))
        && atom(members.len() - 2) == Some("1")
        && is_int(atom(members.len() - 1))
        && match atom(1) {
            Some("3") => members.len() == 5 && atom(2) == Some("0"),
            Some("1" | "2") => matches!(members[3], Brace::List(_)),
            _ => false,
        };
    if color {
        let space = members[1].clone();
        members[0] = Brace::num(4);
        members.push(space);
    } else if absolute_font {
        members[0] = Brace::num(8);
        members.push(Brace::num(0));
    } else if font {
        members[0] = Brace::num(8);
    }
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

#[doc(hidden)]
pub const PARAMETER_USE_MODES: &[(&str, i64)] = &[("Single", 0), ("Multiple", 1)];

/// `<OnMainServerUnavalableBehavior>`. The stored codes are read off the
/// matrix corpus: `Auto` writes `0`, `MakeDisable` `1`, `DontChangeBehavior`
/// `2` (the two commands that are not `Auto`).
#[doc(hidden)]
pub const MAIN_SERVER_UNAVAILABLE_BEHAVIORS: &[(&str, i64)] =
    &[("Auto", 0), ("MakeDisable", 1), ("DontChangeBehavior", 2)];

// ---------------------------------------------------------------------------
// Forms
// ---------------------------------------------------------------------------

pub use ibcmd_format_schema::metadata_kind::OwnerFormWrapper as FormWrapper;

/// Re-encode only the owned record, retaining the owner's envelope. A carried
/// record must round-trip through the previous profile before its upgrade.
pub fn restamp_owned_descriptor(
    kind: &str,
    folder: &str,
    row: &mut Brace,
    version: &str,
) -> Result<()> {
    use ibcmd_format_schema::metadata_kind::form_wrapper_for_dialect;
    use ibcmd_ir::db_object_codec::{decode_form_descriptor_row, encode_form_record};
    use ibcmd_schema::metadata_kind::{
        COMMON_FORM_KIND, COMMON_TEMPLATE_KIND, FORM_KIND, TEMPLATE_KIND,
    };

    fn fields(row: &mut Brace) -> Result<&mut [Brace]> {
        Ok(row
            .as_list_mut()
            .context("expected a form wrapper")?
            .as_mut_slice())
    }

    let target = super::profile_for_version(version)?;
    let old = ProfileId::V8_3_27;
    match kind {
        COMMON_TEMPLATE_KIND if target == ProfileId::V8_5_4 => {
            let resolver = ibcmd_ir::ir::MapResolver::default();
            let object = brace_codec::decode_common_template_row(row, target, &resolver)?;
            let modern = brace_codec::encode_common_template_row(&object, target, &resolver)?;
            if modern != *row {
                let previous = brace_codec::decode_common_template_row(row, old, &resolver)?;
                anyhow::ensure!(
                    !previous.is_adopted()
                        && brace_codec::encode_common_template_row(&previous, old, &resolver)?
                            == *row,
                    "unrepresented carried CommonTemplate fields"
                );
                *row = modern;
            }
        }
        TEMPLATE_KIND if target == ProfileId::V8_5_4 => {
            let object = brace_codec::decode_template_descriptor_row(row, target)?;
            let modern = brace_codec::encode_template_descriptor_row(&object, target)?;
            if modern != *row {
                Template::from_owned_brace(row)?;
                *row = modern;
            }
        }
        FORM_KIND | COMMON_FORM_KIND if target >= ProfileId::V8_5_1 => {
            if kind == COMMON_FORM_KIND {
                forms_export::common_form_fields(row)?;
            }
            let [_, body, _] = fields(row)? else {
                anyhow::bail!("invalid owned form envelope");
            };
            let record = if kind == COMMON_FORM_KIND {
                let [_, record, _, _, _] = fields(body)? else {
                    anyhow::bail!("invalid common form wrapper");
                };
                record
            } else {
                match form_wrapper_for_dialect(folder, version).context("unknown form owner")? {
                    FormWrapper::Bare => body,
                    FormWrapper::Versioned => {
                        let [_, record] = fields(body)? else {
                            anyhow::bail!("invalid versioned form wrapper");
                        };
                        record
                    }
                    FormWrapper::WithPresentation => {
                        let [_, inner] = fields(body)? else {
                            anyhow::bail!("invalid presentation form wrapper");
                        };
                        let [_, record, _] = fields(inner)? else {
                            anyhow::bail!("missing form presentation");
                        };
                        record
                    }
                }
            };
            let form = ObjectKind::FormDescriptor;
            let object = decode_form_descriptor_row(record, form, target)?;
            let modern = encode_form_record(&object, target)?;
            if modern != *record {
                let previous = decode_form_descriptor_row(record, form, old)?;
                anyhow::ensure!(
                    !previous.is_adopted() && encode_form_record(&previous, old)? == *record,
                    "unrepresented carried form fields"
                );
                *record = modern;
            }
        }
        _ => {}
    }
    Ok(())
}

fn form_record(
    object: &ObjectXml<'_>,
    context: &DescriptorContext,
    envelope_fields: &[&str],
) -> Result<Brace> {
    // CommonForm and the report/data processor wrappers carry properties
    // outside BasicForm. Only those are consumed by the envelope.
    let mut inner;
    let element = if envelope_fields.is_empty() {
        object.element
    } else {
        inner = object.element.clone();
        let properties = inner
            .child_mut("Properties")
            .context("missing form Properties")?;
        properties
            .children
            .retain(|p| !envelope_fields.contains(&p.name.as_str()));
        &inner
    };
    let profile = super::profile_for_version(&context.version)?;
    let form = super::decode_metadata_element_with_profile(
        element,
        ObjectKind::FormDescriptor,
        profile.max(ProfileId::V8_5_1),
        context,
    )?;
    anyhow::ensure!(
        form.get(basic_form::F_FORM_TYPE).is_some(),
        "missing FormType"
    );
    let storage = if stores_layout_8_5_1(context) {
        profile
    } else {
        ProfileId::V8_3_27
    };
    ibcmd_ir::db_object_codec::encode_form_record(&form, storage)
}

/// The first folder of an object's path under the tree (`Catalogs`).
fn owner_folder(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<String> {
    let relative = object
        .path
        .strip_prefix(&context.root)
        .unwrap_or(object.path);
    relative
        .components()
        .next()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .ok_or_else(|| anyhow!("{} {} has no owner folder", object.kind, object.name))
}

/// The owner determines the wrapper around the shared BasicForm record.
fn owned_form(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<Brace> {
    use ibcmd_format_schema::metadata_kind::form_wrapper_for_dialect;

    let folder = owner_folder(object, context)?;
    let version = &context.version;
    let wrapper = form_wrapper_for_dialect(&folder, version)
        .with_context(|| format!("no form wrapper for owner folder {folder} in {version}"))?;
    let extra: &[&str] = if wrapper == FormWrapper::WithPresentation {
        &["ExtendedPresentation"]
    } else {
        &[]
    };
    let record = form_record(object, context, extra)?;
    let body = match wrapper {
        FormWrapper::Bare => record,
        FormWrapper::Versioned => brace_list![Brace::num(0), record],
        FormWrapper::WithPresentation => brace_list![
            Brace::num(1),
            brace_list![
                Brace::num(0),
                record,
                super::localized(object.properties()?.child("ExtendedPresentation"))
            ],
        ],
    };
    Ok(brace_list![Brace::num(1), body, Brace::num(0)])
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommonFormServiceFacts {
    pub header: Header,
    pub include_help_in_contents: bool,
    pub use_standard_commands: bool,
    pub form_type: i64,
    pub is_managed: bool,
    pub extended_presentation: Localized,
    pub explanation: Localized,
}
pub fn form_type_code(properties: &Element) -> Result<i64> {
    enum_prop(properties, "FormType", basic_form::FORM_TYPE_VALUES)
}
pub fn common_form_service_facts(
    uuid: &str,
    properties: &Element,
) -> Result<CommonFormServiceFacts> {
    let form_type = form_type_code(properties)?;
    Ok(CommonFormServiceFacts {
        header: Header::from_properties(uuid, properties),
        include_help_in_contents: flag(properties, "IncludeHelpInContents")?,
        use_standard_commands: flag(properties, "UseStandardCommands")?,
        form_type,
        is_managed: Some(text(properties, "FormType").trim()) == basic_form::MANAGED_FORM.xml,
        extended_presentation: localized_of(properties, "ExtendedPresentation"),
        explanation: localized_of(properties, "Explanation"),
    })
}

fn common_form(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<Brace> {
    let properties = object.properties()?;
    let record = form_record(
        object,
        context,
        &["UseStandardCommands", "ExtendedPresentation", "Explanation"],
    )?;
    Ok(brace_list![
        Brace::num(1),
        brace_list![
            Brace::num(4),
            record,
            super::localized(properties.child("ExtendedPresentation")),
            super::localized(properties.child("Explanation")),
            Brace::flag(flag(properties, "UseStandardCommands")?),
        ],
        Brace::num(0),
    ])
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::metadata_model::compile_descriptor;
    use ibcmd_format_schema::DESIGN_TIME_REFERENCE_CLASS_ID as DESIGN_TIME_REFERENCE;

    const NIL: &str = "00000000-0000-0000-0000-000000000000";

    #[test]
    fn carried_common_form_upgrades_only_the_basic_form_record() -> Result<()> {
        let xml = r#"<MetaDataObject version="2.20"><CommonForm uuid="11111111-1111-4111-8111-111111111112">
            <Properties><Name>Example</Name><FormType>Managed</FormType><IncludeHelpInContents>false</IncludeHelpInContents>
            <UsePurposes/><UseStandardCommands>true</UseStandardCommands><ExtendedPresentation/><Explanation/></Properties>
            </CommonForm></MetaDataObject>"#;
        let bytes = compile_descriptor(
            "CommonForm",
            Path::new("CommonForms/Example.xml"),
            xml.as_bytes(),
            &DescriptorContext::standalone("2.20"),
        )?;
        let original = ibcmd_restructure::brace::parse_row(&bytes)?;
        for (version, revision) in [("2.21", "14"), ("2.22", "15")] {
            let mut row = original.clone();
            restamp_owned_descriptor("CommonForm", "CommonForms", &mut row, version)?;
            assert_eq!(row.at(&[1, 1, 0]).and_then(Brace::as_atom), Some(revision));
            for slot in [0, 2, 3, 4] {
                assert_eq!(row.at(&[1, slot]), original.at(&[1, slot]));
            }
            let upgraded = row.clone();
            restamp_owned_descriptor("CommonForm", "CommonForms", &mut row, version)?;
            assert_eq!(row, upgraded);
        }
        Ok(())
    }

    #[test]
    fn form_and_template_comments_distinguish_physical_crlf_from_explicit_cr() -> Result<()> {
        use crate::metadata_model::export::{ExportContext, export_descriptor};
        use crate::metadata_model::objects::parts::Compat;

        let context = DescriptorContext::standalone("2.20");
        let export = ExportContext {
            names: Default::default(),
            version: context.version.clone(),
            compat: Compat(8, 3, 27),
        };
        let form = "<FormType>Managed</FormType><IncludeHelpInContents>false</IncludeHelpInContents>\
                    <UsePurposes/>";
        let common = format!(
            "{form}<UseStandardCommands>false</UseStandardCommands>\
             <ExtendedPresentation/><Explanation/>"
        );
        for (kind, path, properties) in [
            ("Form", "Catalogs/Owner/Forms/Example.xml", form),
            (
                "Form",
                "ExternalDataSources/Source/Tables/Items/Forms/Example.xml",
                form,
            ),
            ("CommonForm", "CommonForms/Example.xml", common.as_str()),
            (
                "Template",
                "Catalogs/Owner/Templates/Example.xml",
                "<TemplateType>SpreadsheetDocument</TemplateType>",
            ),
        ] {
            let xml = format!(
                "<MetaDataObject version=\"2.20\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\">\
                 <{kind} uuid=\"11111111-1111-4111-8111-111111111111\">\
                 <Properties><Name>Example</Name><Synonym><v8:item><v8:lang>en</v8:lang>\
                 <v8:content>A\r\nB&#xD;\nC</v8:content></v8:item></Synonym><Comment>A\r\nB&#xD;\nC</Comment>\
                 {properties}</Properties></{kind}></MetaDataObject>"
            );
            let row = compile_descriptor(kind, Path::new(path), xml.as_bytes(), &context)?;
            if path.starts_with("ExternalDataSources/") {
                let stored = ibcmd_restructure::brace::parse_row(&row)?;
                assert_eq!(stored.at(&[1, 0]).and_then(Brace::as_atom), Some("13"));
            }
            // CFE compilation uses the already parsed document.
            let doc = MetadataXml::parse(xml.as_bytes())?;
            let object = ObjectXml {
                element: doc.object()?,
                kind,
                uuid: "11111111-1111-4111-8111-111111111111".into(),
                name: "Example".into(),
                path: Path::new(path),
            };
            let cfe = crate::metadata_model::compile_object(&object, &context)?;
            assert_eq!(ibcmd_restructure::brace::serialize_row(&cfe), row, "{kind}");
            let restored = export_descriptor(kind, &row, &export)?;
            assert!(
                restored.contains("<Comment>A\nB&#xD;\nC</Comment>"),
                "{kind}: {restored:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn external_source_forms_keep_the_bare_record_and_interface_mode() -> Result<()> {
        for (version, revision, arity) in [("2.21", "14", 6), ("2.22", "15", 7)] {
            let context = DescriptorContext::standalone(version);
            assert!(context.source.cached_tree_layout_8_5_1(|| true));
            let xml = format!(
                r#"<MetaDataObject version="{version}" xmlns:v8="http://v8.1c.ru/8.1/data/core"
                xmlns:app="http://v8.1c.ru/8.2/managed-application/core"
                xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
                <Form uuid="11111111-1111-4111-8111-111111111111"><Properties>
                <Name>Sample</Name><Synonym/><Comment/><FormType>Managed</FormType>
                <IncludeHelpInContents>false</IncludeHelpInContents><UsePurposes>
                <v8:Value xsi:type="app:ApplicationUsePurpose">PlatformApplication</v8:Value>
                </UsePurposes>
                <UseInInterfaceCompatibilityMode>Taxi</UseInInterfaceCompatibilityMode>
                </Properties></Form></MetaDataObject>"#
            );
            for folder in ["Tables", "Cubes", "Cubes/Data/DimensionTables"] {
                let path = format!("ExternalDataSources/Source/{folder}/Items/Forms/Sample.xml");
                let bytes = compile_descriptor("Form", Path::new(&path), xml.as_bytes(), &context)?;
                let row = ibcmd_restructure::brace::parse_row(&bytes)?;
                let record = row.at(&[1]).and_then(Brace::as_list).unwrap();
                assert_eq!(record.len(), arity);
                assert_eq!(record[0].as_atom(), Some(revision));
                assert_eq!(record[2].as_atom(), Some("0"));
                assert_eq!(record[3].as_atom(), Some("1"));
                assert_eq!(record[4].at(&[1, 2]).and_then(Brace::as_atom), Some("1"));
                assert_eq!(record[5].as_atom(), Some("1"));
                if version == "2.22" {
                    assert_eq!(record[6].as_atom(), Some("1"));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn ordinary_form_layout_follows_the_legacy_mode_root_in_221() -> Result<()> {
        use crate::metadata_model::root::configuration_facts;
        let root = crate::test_scratch::TestScratch::adopt(
            std::env::temp_dir().join(format!("ibcmd-ordinary-layout-{}", std::process::id())),
        );
        fs::create_dir_all(&root)?;
        for (mode, storage, revision) in [
            ("Version8_2_13", "Use", "14"),
            ("Version8_2_16", "Use", "14"),
            ("Version8_3_1", "Use", "14"),
            ("Version8_3_8", "Use", "14"),
            ("Version8_3_12", "Use", "14"),
            ("Version8_3_12", "DontUse", "13"),
            ("Version8_3_27", "DontUse", "13"),
            ("Version8_5_1", "DontUse", "14"),
        ] {
            let xml = format!(
                r#"<MetaDataObject version="2.21"><Configuration uuid="11111111-1111-4111-8111-111111111111"><Properties>
                <CompatibilityMode>{mode}</CompatibilityMode>
                <BinaryDataBlockStorageUseMode>{storage}</BinaryDataBlockStorageUseMode>
                </Properties></Configuration></MetaDataObject>"#
            );
            fs::write(root.join("Configuration.xml"), &xml)?;
            let mut context = DescriptorContext::standalone("2.21");
            context.root = root.to_path_buf();
            let shape = configuration_facts(xml.as_bytes())?.shape;
            assert_eq!(
                stores_layout_8_5_1(&context),
                shape == ConfigurationShape::V76,
                "{mode} {storage}"
            );
            let form = r#"<MetaDataObject version="2.21"><CommonForm uuid="11111111-1111-4111-8111-111111111112">
                <Properties><Name>Example</Name><FormType>Ordinary</FormType><IncludeHelpInContents>false</IncludeHelpInContents>
                <UsePurposes/><UseStandardCommands>false</UseStandardCommands><ExtendedPresentation/><Explanation/></Properties>
                </CommonForm></MetaDataObject>"#;
            let bytes = compile_descriptor(
                "CommonForm",
                Path::new("CommonForms/Example.xml"),
                form.as_bytes(),
                &context,
            )?;
            let row = ibcmd_restructure::brace::parse_row(&bytes)?;
            assert_eq!(
                row.at(&[1, 1, 0]).and_then(Brace::as_atom),
                Some(revision),
                "{mode} {storage}"
            );
        }
        Ok(())
    }

    #[test]
    fn native_221_style_and_route_primitives_in_older_modes() -> Result<()> {
        use crate::metadata_model::bodies_flowchart::{flowchart_path, flowchart_row};
        let scratch = crate::test_scratch::TestScratch::adopt(
            std::env::temp_dir().join(format!("ibcmd-style-route-{}", std::process::id())),
        );
        // Isolate the two kinds so neither can select the layout for the other.
        for (mode, with_form, color, font) in [
            ("Version8_2_13", false, "4", "8"),
            ("Version8_2_16", false, "4", "8"),
            ("Version8_3_12", false, "4", "8"),
            ("Version8_3_12", true, "4", "8"),
            ("Version8_3_24", false, "4", "8"),
            ("Version8_3_27", false, "4", "8"),
            ("Version8_3_27", true, "3", "7"),
        ] {
            for route in [false, true] {
                let root = scratch.join(format!("{mode}-{with_form}-{route}"));
                fs::create_dir_all(&root)?;
                fs::write(
                    root.join("Configuration.xml"),
                    format!(
                        r#"<MetaDataObject version="2.21"><Configuration uuid="11111111-1111-4111-8111-111111111111"><Properties>
                    <CompatibilityMode>{mode}</CompatibilityMode>
                    </Properties></Configuration></MetaDataObject>"#
                    ),
                )?;
                if with_form {
                    let ext = root.join("CommonForms/Example/Ext");
                    fs::create_dir_all(&ext)?;
                    fs::write(
                        ext.join("Form.xml"),
                        "<Form version=\"2.21\">\n\t<WindowOpeningMode>DontBlock</WindowOpeningMode>\n\t<Group>Vertical</Group>\n\t<AutoCommandBar/>\n</Form>",
                    )?;
                }
                let mut context = DescriptorContext::standalone("2.21");
                context.root = root.clone();
                if route {
                    let owner = root.join("BusinessProcesses/Route.xml");
                    let body = flowchart_path(&owner);
                    fs::create_dir_all(body.parent().unwrap())?;
                    fs::write(
                        body,
                        r#"<GraphicalSchema version="2.21">
                        <BackColor>auto</BackColor><GridEnabled>false</GridEnabled><DrawGridMode>Lines</DrawGridMode>
                        <GridHorizontalStep>20</GridHorizontalStep><GridVerticalStep>20</GridVerticalStep>
                        <PrintParameters><TopMargin>10</TopMargin><LeftMargin>10</LeftMargin>
                        <BottomMargin>10</BottomMargin><RightMargin>10</RightMargin><BlackAndWhite>false</BlackAndWhite>
                        <FitPageMode>Auto</FitPageMode></PrintParameters><Items/></GraphicalSchema>"#,
                    )?;
                    let row = flowchart_row(&owner, &context)?.unwrap();
                    assert_eq!(
                        row.at(&[1, 0, 1, 0]).and_then(Brace::as_atom),
                        Some(color),
                        "{mode} route"
                    );
                    continue;
                }
                let styles = root.join("StyleItems");
                fs::create_dir_all(&styles)?;
                for (kind, value, revision) in [
                    (
                        "Color",
                        r#"<Value xsi:type="v8ui:Color">#000000</Value>"#,
                        color,
                    ),
                    (
                        "Font",
                        r#"<Value xsi:type="v8ui:Font" ref="sys:DefaultGUIFont" kind="WindowsFont"/>"#,
                        font,
                    ),
                ] {
                    let xml = format!(
                        r#"<MetaDataObject version="2.21" xmlns="http://v8.1c.ru/8.3/MDClasses"
                        xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:v8ui="http://v8.1c.ru/8.1/data/ui">
                        <StyleItem uuid="11111111-1111-4111-8111-111111111112"><Properties>
                        <Name>Sample</Name><Synonym/><Comment/><Type>{kind}</Type>{value}
                        </Properties></StyleItem></MetaDataObject>"#
                    );
                    let path = styles.join("Sample.xml");
                    fs::write(&path, &xml)?;
                    let bytes = compile_descriptor("StyleItem", &path, xml.as_bytes(), &context)?;
                    let row = ibcmd_restructure::brace::parse_row(&bytes)?;
                    assert_eq!(
                        row.at(&[1, 2, 3, 0]).and_then(Brace::as_atom),
                        Some(revision),
                        "{mode} {kind}"
                    );
                }
            }
        }
        Ok(())
    }

    #[test]
    fn a_2_21_form_without_its_opening_mode_or_group_needs_the_8_5_layout() {
        let form = |leading: &str| {
            format!(
                "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<Form xmlns=\"http://v8.1c.ru/8.3/xcf/logform\" version=\"2.21\">\r\n{leading}\t<AutoCommandBar name=\"ФормаКоманднаяПанель\" id=\"-1\"/>\r\n\t<ChildItems>\r\n\t\t<Group>x</Group>\r\n\t</ChildItems>\r\n</Form>"
            )
        };
        // How 8.5 prints a form stored the 8.3.27 way (ERP УХ 8.5).
        let both =
            "\t<WindowOpeningMode>DontBlock</WindowOpeningMode>\r\n\t<Group>Vertical</Group>\r\n";
        assert!(!form_needs_layout_8_5_1(&form(both)));
        // `home_page/one_column_v85`: neither (a nested `<Group>` does not count).
        assert!(form_needs_layout_8_5_1(&form("")));
        assert!(form_needs_layout_8_5_1(&form(
            "\t<WindowOpeningMode>LockOwner</WindowOpeningMode>\r\n"
        )));
        // 2.20 is read by 8.3.27, and a head that ends inside the root's
        // leading elements decides nothing.
        assert!(!form_needs_layout_8_5_1(
            &form("").replace("version=\"2.21\"", "version=\"2.20\"")
        ));
        let whole = form("");
        let cut = whole.find("\t<AutoCommandBar").unwrap();
        assert!(!form_needs_layout_8_5_1(&whole[..cut]));
    }

    #[test]
    fn resolves_xdto_type_prefixes_declared_on_the_element() {
        let xml = concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" ",
            "xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" version=\"2.20\">",
            "<WebService uuid=\"300c8045-655d-41da-bf92-d3de432334e1\"><Properties>",
            "<Name>S</Name><Synonym/><Comment/><Namespace>urn:test</Namespace>",
            "<XDTOPackages/><DescriptorFileName>s.1cws</DescriptorFileName>",
            "<ReuseSessions>DontUse</ReuseSessions><SessionMaxAge>20</SessionMaxAge>",
            "</Properties><ChildObjects>",
            "<Operation uuid=\"0dd304ca-64fa-498e-b327-3219a9ef243e\"><Properties>",
            "<Name>Op</Name><Synonym/><Comment/>",
            "<XDTOReturningValueType xmlns:d6p1=\"urn:exchange\">d6p1:Features</XDTOReturningValueType>",
            "<Nillable>false</Nillable><Transactioned>false</Transactioned>",
            "<ProcedureName>Op</ProcedureName><DataLockControlMode>Managed</DataLockControlMode>",
            "</Properties><ChildObjects>",
            "<Parameter uuid=\"4b7df58c-b9fb-4e11-875a-9b1990515b8d\"><Properties>",
            "<Name>P</Name><Synonym/><Comment/>",
            "<XDTOValueType>xs:string</XDTOValueType>",
            "<Nillable>false</Nillable><TransferDirection>In</TransferDirection>",
            "</Properties></Parameter></ChildObjects></Operation>",
            "</ChildObjects></WebService></MetaDataObject>",
        );
        let ws = ibcmd_ir::xml_codec::decode_metadata_xml(
            xml.as_bytes(),
            ibcmd_format_schema::ObjectKind::WebService,
            ibcmd_format_schema::ProfileId::V8_3_27,
            true,
        )
        .unwrap();
        let op = &ws.children[0];
        assert_eq!(
            op.get(ibcmd_format_schema::web_service::F_OP_RETURNING_VALUE_TYPE)
                .and_then(ibcmd_ir::IrValue::as_xdto_qname),
            Some(("urn:exchange", "Features"))
        );
        let param = &op.children[0];
        assert_eq!(
            param
                .get(ibcmd_format_schema::web_service::F_PARAM_VALUE_TYPE)
                .and_then(ibcmd_ir::IrValue::as_xdto_qname),
            Some(("http://www.w3.org/2001/XMLSchema", "string"))
        );

        let xml = xml.replace("xs:string", "ValueType");
        let profile = ibcmd_format_schema::ProfileId::V8_3_27;
        let ws = ibcmd_ir::xml_codec::decode_metadata_xml(
            xml.as_bytes(),
            ibcmd_format_schema::ObjectKind::WebService,
            profile,
            true,
        )
        .unwrap();
        let output = ibcmd_ir::xml_codec::encode_metadata_xml(&ws, profile).unwrap();
        assert!(output.contains("<XDTOValueType>ValueType</XDTOValueType>"));
        assert!(output.contains(r#"<XDTOReturningValueType xmlns:d6p1="urn:exchange">d6p1:Features</XDTOReturningValueType>"#));
    }

    fn write(root: &Path, relative: &str, body: &str) -> PathBuf {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<MetaDataObject \
                 xmlns=\"http://v8.1c.ru/8.3/MDClasses\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" \
                 xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" \
                 xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\n{body}\n</MetaDataObject>"
            ),
        )
        .unwrap();
        path
    }

    #[test]
    fn compiles_a_subsystem_with_content_children_and_a_multiline_explanation() {
        let root = std::env::temp_dir().join(format!("ibcmd_rs_common_{}", std::process::id()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let _ = fs::remove_dir_all(&root);
        write(
            &root,
            "CommonModules/M.xml",
            "<CommonModule uuid=\"cccccccc-0000-0000-0000-000000000003\"><Properties><Name>M</Name>\
             </Properties></CommonModule>",
        );
        write(
            &root,
            "Subsystems/A/Subsystems/B.xml",
            "<Subsystem uuid=\"bbbbbbbb-0000-0000-0000-000000000002\"><Properties><Name>B</Name>\
             </Properties><ChildObjects/></Subsystem>",
        );
        let a = write(
            &root,
            "Subsystems/A.xml",
            "<Subsystem uuid=\"AAAAAAAA-0000-0000-0000-000000000001\"><Properties><Name>A</Name>\
             <Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>А</v8:content></v8:item></Synonym>\
             <Comment/><IncludeHelpInContents>true</IncludeHelpInContents>\
             <IncludeInCommandInterface>true</IncludeInCommandInterface>\
             <UseOneCommand>false</UseOneCommand>\
             <Explanation><v8:item><v8:lang>ru</v8:lang><v8:content>Line one\nline two</v8:content>\
             </v8:item></Explanation><Picture/>\
             <Content><xr:Item xsi:type=\"xr:MDObjectRef\">CommonModule.M</xr:Item>\
             <xr:Item xsi:type=\"xr:MDObjectRef\">0:dddddddd-0000-0000-0000-000000000004</xr:Item>\
             </Content></Properties><ChildObjects><Subsystem>B</Subsystem></ChildObjects></Subsystem>",
        );
        let context = DescriptorContext::new(&root, "2.20").unwrap();
        let compiled =
            compile_descriptor("Subsystem", &a, &fs::read(&a).unwrap(), &context).unwrap();
        let _ = fs::remove_dir_all(&root);
        let reference =
            |uuid: &str| format!("\r\n{{\"#\",{DESIGN_TIME_REFERENCE},\r\n{{1,{uuid}}}\r\n}}");
        let expected = format!(
            "\u{feff}{{1,\r\n{{22,\r\n{{3,\r\n{{1,0,aaaaaaaa-0000-0000-0000-000000000001}},\"A\",\
             \r\n{{1,\"ru\",\"А\"}},\"\",0,0,{NIL},0}},1,\r\n{{0,0}},1,\
             \r\n{{4,0,\r\n{{0}},\"\",-1,-1,1,0,\"\"}},\r\n{{1,\"ru\",\"Line one\r\nline two\"}},\
             \r\n{{0,2,{},{}\r\n}},0}},1,\r\n{{{},1,bbbbbbbb-0000-0000-0000-000000000002}}\r\n}}",
            reference("cccccccc-0000-0000-0000-000000000003"),
            reference("dddddddd-0000-0000-0000-000000000004"),
            ibcmd_format_schema::SUBSYSTEM_CHILD_COLLECTION_ID,
        );
        assert_eq!(String::from_utf8(compiled).unwrap(), expected);
    }

    #[test]
    fn review_style_item_type_aliases_preserve_the_complete_payload() {
        let root =
            std::env::temp_dir().join(format!("ibcmd-review-style-{}", uuid::Uuid::new_v4()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let canonical = "<MetaDataObject xmlns:ui=\"http://v8.1c.ru/8.1/data/ui\"><StyleItem uuid=\"aaaaaaaa-0000-0000-0000-000000000010\"><Properties><Name>Probe</Name><Synonym/><Comment/><Type>Font</Type><Value xsi:type=\"v8ui:Color\">#000000</Value></Properties></StyleItem></MetaDataObject>";
        let path = write(&root, "StyleItems/Probe.xml", canonical);
        let context = DescriptorContext::new(&root, "2.20").unwrap();
        let expected =
            compile_descriptor("StyleItem", &path, canonical.as_bytes(), &context).unwrap();
        let alias = canonical.replace("v8ui:Color", "ui:Color");
        assert_eq!(
            compile_descriptor("StyleItem", &path, alias.as_bytes(), &context).unwrap(),
            expected
        );
        let unknown = canonical.replace("v8ui:Color", "ui:Unknown");
        assert!(compile_descriptor("StyleItem", &path, unknown.as_bytes(), &context).is_err());
    }

    #[test]
    fn compiles_style_item_with_font_type_and_color_value_payload() {
        let root = std::env::temp_dir().join(format!("ibcmd_rs_style_{}", std::process::id()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let _ = fs::remove_dir_all(&root);
        let path = write(
            &root,
            "StyleItems/CovType_Font.xml",
            "<StyleItem uuid=\"aaaaaaaa-0000-0000-0000-000000000010\">\
             <Properties><Name>CovType_Font</Name><Synonym/><Comment/>\
             <Type>Font</Type><Value xsi:type=\"v8ui:Color\">#000000</Value>\
             </Properties></StyleItem>",
        );
        let context = DescriptorContext::new(&root, "2.20").unwrap();
        let compiled =
            compile_descriptor("StyleItem", &path, &fs::read(&path).unwrap(), &context).unwrap();
        let _ = fs::remove_dir_all(&root);
        let text = String::from_utf8(compiled).unwrap();
        assert!(
            text.contains("{3,1,\r\n{\"#\","),
            "kind must stay Font (1): {text}"
        );
        assert!(
            text.contains(ibcmd_format_schema::style_item::COLOR_TYPE_UUID),
            "value must encode Color type: {text}"
        );
        assert!(
            text.replace("\r\n", "").contains("{3,0,{0}}"),
            "color payload #000000: {text}"
        );
    }
}
