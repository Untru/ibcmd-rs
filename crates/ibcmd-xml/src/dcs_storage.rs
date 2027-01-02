//! Source-to-storage writer for `DataCompositionSchema` templates.
//!
//! The platform keeps a report schema as a framed run of XML documents: the
//! primary `SchemaFile`, one `Settings` document per root `settingsVariant`,
//! and a terminal `SchemaFile` holding the root-level area templates, whose
//! table-cell appearances are moved out into a de-duplicated side table the
//! cells select by ordinal. This module writes those documents from the
//! source `Template.xml` alone -- the inverse of the exporter's
//! storage-to-source transliteration
//! ([`crate::rewrite_dcs_primary_schema_storage_document`] and its terminal
//! and settings twins).
//!
//! The source document hoists every data-composition namespace onto its root;
//! storage declares a namespace where it is first needed, which is what this
//! writer reproduces:
//!
//! * an element outside the namespace in force re-declares the default
//!   namespace on itself, unless a prefix for its namespace is already in
//!   scope (the children of a `v8:LocalStringType` value are spelled through
//!   the prefix the value's own `xsi:type` declared);
//! * a QName value -- an `xsi:type`, a `v8:Type`, a colour -- whose namespace
//!   nothing in scope binds gets a prefix declared on the very element that
//!   carries it: `dcsset`, `dcscor` and `dcsat` for the three composition
//!   namespaces, the prefix the source itself spelled for a namespace it
//!   declares at the point of use (`sys`, `style`, ...), and a generated
//!   `d<depth>p<n>` for everything else;
//! * a `Settings` object re-declares the settings writer's own namespace set;
//! * declarations appear in the order their uses are met: the element name,
//!   then its attributes in order, then its character data.
//!
//! Configuration types are written the way the current platform writes them:
//! by `TypeId`, grouped behind the literal types of the same list and ordered
//! by uuid. The exporter merges such a list back into the source order; a list
//! whose source order that merge would not reproduce keeps its references
//! spelled by name instead, which storage also carries and which the exporter
//! leaves exactly in place.
//!
//! Measured against the stored bodies of the БСП demo and ERP УХ 3.2.12.6
//! (8.3.27, September 2026), this reproduces every body the current writer
//! produced byte for byte: all 69 БСП bodies and 865 of the 1 541 УХ ones.
//! The other 676 carry what older platform writers left in bodies nobody
//! re-saved -- empty `appearance`/`inputParameters`/`outputParameters`
//! placeholders, table cells pointing at empty side-table appearances, and
//! references spelled by name -- which the source export drops, so no source
//! can bring them back; every one of them still reads back as its source.

use std::collections::BTreeMap;

use crate::dcs_schema::{TypeRunMember, evidenced_type_run_permutation};
use crate::dcs_template::{DcsSchemaTemplateError, DcsSchemaTemplateOwnedDocuments};
use crate::{AttributeKind, XmlElement, XmlNode, XmlReader};

const SCHEMA: &str = "http://v8.1c.ru/8.1/data-composition-system/schema";
const COMMON: &str = "http://v8.1c.ru/8.1/data-composition-system/common";
const DCS_CORE: &str = "http://v8.1c.ru/8.1/data-composition-system/core";
const SETTINGS: &str = "http://v8.1c.ru/8.1/data-composition-system/settings";
const AREA_TEMPLATE: &str = "http://v8.1c.ru/8.1/data-composition-system/area-template";
const DATA_CORE: &str = "http://v8.1c.ru/8.1/data/core";
const DATA_UI: &str = "http://v8.1c.ru/8.1/data/ui";
const STYLE: &str = "http://v8.1c.ru/8.1/data/ui/style";
const FONTS_SYSTEM: &str = "http://v8.1c.ru/8.1/data/ui/fonts/system";
const COLORS_WEB: &str = "http://v8.1c.ru/8.1/data/ui/colors/web";
const COLORS_WINDOWS: &str = "http://v8.1c.ru/8.1/data/ui/colors/windows";
const PALETTE: &str = "http://v8.1c.ru/8.1/data/ui/colors/palette";
const XS: &str = "http://www.w3.org/2001/XMLSchema";
const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";
const CURRENT_CONFIG: &str = "http://v8.1c.ru/8.1/data/enterprise/current-config";

const UTF8_BOM: &[u8] = b"\xef\xbb\xbf";
const DOCUMENT_HEAD: &str = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n";
/// The XML declaration a source `Template.xml` opens with, after its BOM.
const SOURCE_DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";
const SCHEMA_FILE_OPEN: &str = "<SchemaFile xmlns=\"\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">";
const MAX_DEPTH: usize = 256;
const MAX_NODES: usize = 1_000_000;

/// The namespaces the source document declares on its root. The exporter
/// spells every one of them through that root declaration, so a declaration
/// storage makes for one of them never survives into the source, and a source
/// declaration of one of them says nothing about storage.
const SOURCE_ROOT_NAMESPACES: [&str; 8] = [
    SCHEMA, COMMON, DCS_CORE, SETTINGS, DATA_CORE, DATA_UI, XS, XSI,
];

/// The namespace set a `Settings` object's writer declares on its root, in
/// the order it declares them.
const SETTINGS_NAMESPACES: [(&str, &str); 10] = [
    ("", SETTINGS),
    ("dcscor", DCS_CORE),
    ("style", STYLE),
    ("sys", FONTS_SYSTEM),
    ("v8", DATA_CORE),
    ("v8ui", DATA_UI),
    ("web", COLORS_WEB),
    ("win", COLORS_WINDOWS),
    ("xs", XS),
    ("xsi", XSI),
];

/// Root-level schema children the platform keeps in the terminal document.
const TERMINAL_ELEMENTS: [&str; 5] = [
    "template",
    "fieldTemplate",
    "groupTemplate",
    "groupHeaderTemplate",
    "totalFieldsTemplate",
];

/// Reference-family protocol identifiers: the `TypeId` storage writes for a
/// `<v8:TypeSet>` naming a whole family rather than one configuration type.
const REFERENCE_FAMILIES: [(&str, &str); 12] = [
    ("ExchangePlanRef", "0a52f9de-73ea-4507-81e8-66217bead73a"),
    (
        "BusinessProcessRoutePointRef",
        "11e5f865-1501-40c6-b4d4-022095a296a5",
    ),
    ("BusinessProcessRef", "214fa4d8-6ba4-4748-a5e1-6332b5887780"),
    ("DocumentRef", "38bfd075-3e63-4aaa-a93e-94521380d579"),
    ("EnumRef", "474c3bf6-08b5-4ddc-a2ad-989cedf11583"),
    (
        "ChartOfCalculationTypesRef",
        "593cd424-0877-470d-91f9-b90a982059b4",
    ),
    ("TaskRef", "6291e9b3-8df5-44e1-b6b2-d9fe008016c0"),
    (
        "ChartOfCharacteristicTypesRef",
        "99892482-ed55-4fb5-a7f7-20888820a758",
    ),
    ("ChartOfAccountsRef", "ac606d60-0209-4159-8e4c-794bc091ce38"),
    ("CatalogRef", "e61ef7b8-f3e1-4f4b-8ac7-676e90524997"),
    ("AnyIBRef", "280f5f0e-9c8a-49cc-bf6d-4d296cc17a63"),
    // The same type set as a configuration under an older compatibility mode
    // spells it; stored by the same id (Библиотека стандартных подсистем:
    // `DataProcessors/ЗаменаИОбъединениеЭлементов/Templates/
    // ОсновнаяСхемаКомпоновкиДанных` holds `<TypeId>280f5f0e-…</TypeId>` where
    // the platform's dump of it writes `dNp1:AnyRef`).
    ("AnyRef", "280f5f0e-9c8a-49cc-bf6d-4d296cc17a63"),
];

/// Resolves a configuration generated type by name to its storage `TypeId`.
///
/// The name is the one the source spells after its current-config prefix:
/// `CatalogRef.Валюты`, `Characteristic.ВидыСубконто`, `DocumentRef.X`.
pub trait DcsStorageTypeResolver {
    fn generated_type_id(&self, qualified_name: &str) -> Option<String>;

    /// Standalone conversion can preserve unresolved QNames. A writer
    /// bound to a published configuration can require physical identities.
    fn allow_unresolved_type(&self) -> bool {
        true
    }

    fn allow_literal_style(&self, _name: &str) -> bool {
        true
    }
}

impl<F> DcsStorageTypeResolver for F
where
    F: Fn(&str) -> Option<String>,
{
    fn generated_type_id(&self, qualified_name: &str) -> Option<String> {
        self(qualified_name)
    }
}

/// How the source spells one `TypeId` the writer put into storage -- the
/// entry the exporter's type index needs to spell it back.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DcsStorageTypeSpelling {
    /// `<v8:Type>` of a configuration type, by its qualified name.
    Type(String),
    /// `<v8:TypeSet>` of a reference family or a characteristic.
    TypeSet(String),
    /// `<v8:TypeId>`, which the source already spells by id.
    Kept,
}

/// Whether a source `Template.xml` is framed by the current EDT writer: a
/// BOM, the XML declaration, a bare `\n`, and no `\r` byte anywhere in the
/// document.
///
/// The installed EDT 2026.2.2 writes its Designer-layout XML with LF line
/// breaks where the CF storage and the legacy Designer dump use CRLF. That
/// framing is a property of the source only: storage documents below are
/// always the canonical CRLF run the platform keeps, so the compile's
/// round-trip check has to re-frame the export to the source's own line
/// breaks instead of normalising the source. A source with any `\r` byte is
/// not this dialect (an in-text CRLF would not survive the re-framing), so it
/// keeps the strict CRLF comparison.
pub fn dcs_source_is_current_edt_lf(source: &[u8]) -> bool {
    let body = source.strip_prefix(UTF8_BOM).unwrap_or(source);
    body.starts_with(SOURCE_DECLARATION.as_bytes()) && !body.contains(&b'\r')
}

/// Whether two schema documents differ only in the current-EDT source
/// dialect's spelling of values the platform writer normalizes:
///
/// * an absent `SettingsParameterValue` value: the installed-EDT export omits
///   the `dcscor:value` child, while the platform's writer publishes it as
///   `<dcscor:value xsi:nil="true"/>` (the storage's empty-value spelling);
/// * an empty localized item: the installed-EDT export carries
///   `<v8:item><v8:lang>…</v8:lang><v8:content/></v8:item>`, which the
///   platform's writer drops;
/// * empty-element spelling, attribute order and element-only indentation,
///   none of which carries XML data;
/// * generated prefixes on QName values, provided the namespace binding and
///   local name are the same. Other scalar text still compares verbatim.
pub fn dcs_source_dialect_equivalent(source: &[u8], exported: &[u8]) -> bool {
    compare_source_dialects(source, exported, false)
}

/// The source comparison for Template.xml, which can contain other document types.
pub fn dcs_template_source_equivalent(source: &[u8], exported: &[u8]) -> bool {
    bounded_dcs_template(source)
        && bounded_dcs_template(exported)
        && compare_source_dialects(source, exported, true)
}

fn bounded_dcs_template(source: &[u8]) -> bool {
    use quick_xml::{NsReader, events::Event, name::ResolveResult};

    let mut reader = NsReader::from_reader(source);
    let mut seen_root = false;
    let mut depth = 0;
    let mut nodes = 0;
    loop {
        let Ok((namespace, event)) = reader.read_resolved_event() else {
            return false;
        };
        match &event {
            Event::Start(root) | Event::Empty(root) if !seen_root => {
                if root.local_name().as_ref() != b"DataCompositionSchema"
                    || !matches!(namespace, ResolveResult::Bound(uri) if uri.as_ref() == SCHEMA.as_bytes())
                {
                    return false;
                }
                seen_root = true;
            }
            Event::Eof => return seen_root && depth == 0,
            _ => {}
        }
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) if depth > 0 => depth -= 1,
            Event::End(_) => return false,
            _ => {}
        }
        nodes += usize::from(matches!(
            event,
            Event::Start(_) | Event::Empty(_) | Event::End(_)
        ));
        if depth > MAX_DEPTH || nodes > MAX_NODES {
            return false;
        }
    }
}

fn compare_source_dialects(source: &[u8], exported: &[u8], require_schema: bool) -> bool {
    let remove_source_palette =
        require_schema && crate::palette::contains_native_palette_declaration(source);
    let remove_exported_palette =
        require_schema && crate::palette::contains_native_palette_declaration(exported);
    let (Ok(source), Ok(exported)) = (
        XmlReader::from_slice(source),
        XmlReader::from_slice(exported),
    ) else {
        return false;
    };
    if require_schema {
        let is_schema = |root: &XmlElement| {
            root.name().local() == "DataCompositionSchema"
                && root.attributes().iter().any(|attribute| {
                    matches!(attribute.kind(), AttributeKind::Namespace(prefix)
                        if prefix.as_deref() == root.name().prefix())
                        && attribute.value() == SCHEMA
                })
        };
        let shell_is_whitespace = source
            .before_root()
            .iter()
            .chain(source.after_root())
            .chain(exported.before_root())
            .chain(exported.after_root())
            .all(|node| matches!(node, XmlNode::Text(text) if text.value().bytes().all(is_xml_whitespace)));
        if !shell_is_whitespace || !is_schema(source.root()) || !is_schema(exported.root()) {
            return false;
        }
    }
    let source_without_palette = remove_source_palette
        .then(|| crate::palette::without_unused_palette_namespace(&source))
        .flatten();
    let exported_without_palette = remove_exported_palette
        .then(|| crate::palette::without_unused_palette_namespace(&exported))
        .flatten();
    equivalent_elements(
        source_without_palette.as_ref().unwrap_or(&source).root(),
        exported_without_palette
            .as_ref()
            .unwrap_or(&exported)
            .root(),
        false,
        &mut Default::default(),
        &mut Default::default(),
    )
}

#[cfg(test)]
#[test]
fn generated_qname_prefixes_keep_their_namespace_and_local_name() {
    let source = format!(
        r#"<r xmlns:v8="{DATA_CORE}"><v8:Type xmlns:d5p1="{CURRENT_CONFIG}">d5p1:CatalogRef.Example</v8:Type></r>"#
    );
    let exported = source.replace("d5p1", "d4p1");
    let equivalent =
        |other: &str| dcs_source_dialect_equivalent(source.as_bytes(), other.as_bytes());
    assert!(equivalent(&exported));
    assert!(!equivalent(&exported.replace("CatalogRef", "DocumentRef")));
    assert!(!equivalent(
        &exported.replace(CURRENT_CONFIG, "urn:different")
    ));
    assert!(!dcs_source_dialect_equivalent(
        source.replace("v8:Type", "query").as_bytes(),
        exported.replace("v8:Type", "query").as_bytes()
    ));
    let typed = format!(
        r#"<DataCompositionSchema xmlns="{SCHEMA}" xmlns:xsi="{XSI}" xmlns:d5p1="{CURRENT_CONFIG}"><value xsi:type="d5p1:CatalogRef.Example"/></DataCompositionSchema>"#
    );
    let exported = typed.replace("d5p1", "d4p1");
    assert!(!dcs_template_source_equivalent(
        format!("<?unhandled data?>{typed}").as_bytes(),
        exported.as_bytes(),
    ));
    assert!(dcs_template_source_equivalent(
        typed.as_bytes(),
        exported.as_bytes()
    ));
    let palette = exported.replace(
        "<value ",
        "<value xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\" ",
    );
    assert!(dcs_template_source_equivalent(
        typed.as_bytes(),
        palette.as_bytes()
    ));
    assert!(!dcs_template_source_equivalent(
        typed.as_bytes(),
        palette
            .replace("d4p1:CatalogRef.Example", "pal:Example")
            .as_bytes()
    ));
    assert!(!dcs_template_source_equivalent(
        typed.as_bytes(),
        exported
            .replace("CatalogRef.Example", "CatalogRef.Other")
            .as_bytes()
    ));
    let shadowed = exported.replace("<value ", "<value xmlns:d4p1=\"urn:shadow\" ");
    assert!(!dcs_template_source_equivalent(
        typed.as_bytes(),
        shadowed.as_bytes()
    ));
    let bound = format!(
        r#"<r xmlns:i="{XSI}" xmlns:d5p1="{CURRENT_CONFIG}" xmlns:d5p2="urn:other"><value i:type="d5p1:CatalogRef.Example"/></r>"#
    );
    let changed_binding = bound
        .replace("xmlns:d5p1", "xmlns:swap")
        .replace("xmlns:d5p2", "xmlns:d5p1")
        .replace("xmlns:swap", "xmlns:d5p2");
    assert!(!dcs_source_dialect_equivalent(
        bound.as_bytes(),
        changed_binding.as_bytes()
    ));
    assert!(!dcs_source_dialect_equivalent(
        bound.replace("i:type", "ref").as_bytes(),
        changed_binding.replace("i:type", "ref").as_bytes()
    ));
    let padded_type = |text: &str| {
        text.replace(
            "=\"d5p1:CatalogRef.Example\"",
            "=\" d5p1:CatalogRef.Example \"",
        )
    };
    assert!(!dcs_source_dialect_equivalent(
        padded_type(&bound).as_bytes(),
        padded_type(&changed_binding).as_bytes()
    ));
    let as_type_text = |text: &str, value: &str| {
        text.replace("xmlns:i=", &format!("xmlns:v8=\"{DATA_CORE}\" xmlns:i="))
            .replace(
                r#"<value i:type="d5p1:CatalogRef.Example"/>"#,
                &format!("<v8:Type>{value}</v8:Type>"),
            )
    };
    for value in [
        "d5p1&#58;CatalogRef.Example",
        "<![CDATA[d5p1:CatalogRef.Example]]>",
    ] {
        assert!(!dcs_source_dialect_equivalent(
            as_type_text(&bound, value).as_bytes(),
            as_type_text(&changed_binding, value).as_bytes()
        ));
    }
}

#[test]
fn settings_nil_requires_a_single_typed_parameter_value() {
    let schema = |body: &str| {
        format!(
            r#"<DataCompositionSchema xmlns="{SCHEMA}" xmlns:c="{DCS_CORE}" xmlns:s="{SETTINGS}" xmlns:i="{XSI}" xmlns:f="urn:foreign">{body}</DataCompositionSchema>"#
        )
    };
    let compare = |left: &str, right: &str, expected: bool| {
        for (a, b) in [(left, right), (right, left)] {
            assert_eq!(
                dcs_template_source_equivalent(schema(a).as_bytes(), schema(b).as_bytes()),
                expected,
                "{a} vs {b}"
            );
        }
    };
    let parameter = |value: &str| {
        format!(
            r#"<c:item i:type="s:SettingsParameterValue"><c:parameter>Key</c:parameter>{value}</c:item>"#
        )
    };
    let nil = r#"<c:value i:nil="true"/>"#;
    compare(&parameter(""), &parameter(nil), true);
    compare(
        "<dataSet><query>X</query></dataSet>",
        r#"<dataSet><query>X</query><value nil="true"/></dataSet>"#,
        false,
    );
    for bad in [
        r#"<c:value nil="true"/>"#,
        r#"<c:value f:nil="true"/>"#,
        r#"<f:value i:nil="true"/>"#,
        r#"<value i:nil="true"/>"#,
        r#"<c:value i:nil="false"/>"#,
        r#"<c:value i:nil="true">x</c:value>"#,
    ] {
        compare(&parameter(""), &parameter(bad), false);
    }
    for (from, to) in [
        ("c:item", "f:item"),
        ("i:type", "f:type"),
        ("s:SettingsParameterValue", "f:SettingsParameterValue"),
        ("s:SettingsParameterValue", "s:Other"),
    ] {
        compare(
            &parameter("").replace(from, to),
            &parameter(nil).replace(from, to),
            false,
        );
    }
    compare(&parameter(""), &parameter(&nil.repeat(2)), false);
    let payload = "<c:value>X</c:value>";
    compare(
        &parameter(payload),
        &parameter(&format!("{payload}{nil}")),
        false,
    );
}

#[test]
fn empty_localization_must_not_hide_foreign_or_attributed_content() {
    let schema = |namespace: &str, child: &str| {
        format!(
            r#"<DataCompositionSchema xmlns="{SCHEMA}" xmlns:v8="{namespace}"><title>{child}</title></DataCompositionSchema>"#
        )
    };
    let item = "<v8:item><v8:lang>ru</v8:lang><v8:content/></v8:item>";
    for (ns, text) in [
        ("urn:foreign", item.to_owned()),
        (DATA_CORE, item.replace("<v8:item>", r#"<v8:item key="x">"#)),
        (
            DATA_CORE,
            item.replace("<v8:content/>", r#"<v8:content key="x"/>"#),
        ),
        (DATA_CORE, item.replace("ru", "<v8:extra/>")),
        (DATA_CORE, item.replace("ru", "ru</v8:lang><v8:lang>ro")),
    ] {
        assert!(
            !dcs_template_source_equivalent(
                schema(ns, &text).as_bytes(),
                schema(ns, "").as_bytes()
            ),
            "{ns}: {text}"
        );
    }
    assert!(dcs_template_source_equivalent(
        schema(DATA_CORE, item).as_bytes(),
        schema(DATA_CORE, "").as_bytes()
    ));
}

fn formatting_only(element: &XmlElement) -> bool {
    element.children().iter().all(|node| match node {
        XmlNode::Element(_) | XmlNode::Comment(_) | XmlNode::ProcessingInstruction(_) => true,
        XmlNode::Text(text) => text.value().bytes().all(is_xml_whitespace),
        _ => false,
    })
}

fn is_xml_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n')
}

fn is_settings_parameter_item(item: &XmlElement, scopes: &Scopes) -> bool {
    item.name().local() == "item"
        && resolve_prefix(scopes, item.name().prefix().unwrap_or("")) == Some(DCS_CORE)
        && item.attributes().iter().any(|attribute| {
            let (prefix, kind) = split_qname(attribute.value());
            matches!(attribute.kind(), AttributeKind::Ordinary(name) if is_xsi_type(name.raw(), scopes))
                && kind == "SettingsParameterValue"
                && resolve_prefix(scopes, prefix) == Some(SETTINGS)
        })
}

// The platform may write exactly one empty value for an omitted setting.
// Never hide a second value, an unqualified nil or a namespace redefinition.
fn projects_nil_setting(item: &XmlElement, scopes: &Scopes, other: &XmlElement) -> bool {
    let values =
        |node: &XmlNode| matches!(node, XmlNode::Element(e) if e.name().local() == "value");
    let mut children = item.children().iter().filter(|node| values(node));
    let Some(XmlNode::Element(value)) = children.next() else {
        return false;
    };
    let [nil] = value.attributes() else {
        return false;
    };
    children.next().is_none()
        && !other.children().iter().any(values)
        && value.children().is_empty()
        && resolve_prefix(scopes, value.name().prefix().unwrap_or("")) == Some(DCS_CORE)
        && matches!(nil.kind(), AttributeKind::Ordinary(name) if name.local() == "nil"
            && name.prefix().is_some_and(|prefix| resolve_prefix(scopes, prefix) == Some(XSI)))
        && nil.value() == "true"
}

fn is_empty_localized_item(element: &XmlElement, scopes: &Scopes) -> bool {
    if element.name().prefix() != Some("v8")
        || element.name().local() != "item"
        || resolve_prefix(scopes, "v8") != Some(DATA_CORE)
        || !element.attributes().is_empty()
    {
        return false;
    }
    let mut has_lang = false;
    let mut has_empty_content = false;
    for child in element.children() {
        match child {
            XmlNode::Element(child)
                if child.name().prefix() == Some("v8") && child.attributes().is_empty() =>
            {
                match child.name().local() {
                    "lang"
                        if !has_lang
                            && matches!(child.children(), [XmlNode::Text(text)]
                        if !text.value().trim().is_empty()) =>
                    {
                        has_lang = true
                    }
                    "content" if has_lang && !has_empty_content && child.children().is_empty() => {
                        has_empty_content = true
                    }
                    _ => return false,
                }
            }
            XmlNode::Text(text) if text.value().bytes().all(is_xml_whitespace) => {}
            _ => return false,
        }
    }
    has_empty_content
}

fn projected_nodes<'a>(
    element: &'a XmlElement,
    scopes: &Scopes,
    structural: bool,
    project_empty_items: bool,
    project_absent_values: bool,
) -> Vec<&'a XmlNode> {
    element
        .children()
        .iter()
        .filter(|node| {
            if structural
                && let XmlNode::Text(text) = node
                && text.value().bytes().all(is_xml_whitespace)
            {
                return false;
            }
            match node {
                XmlNode::Element(child) => {
                    !(project_empty_items && is_empty_localized_item(child, scopes)
                        || project_absent_values && child.name().local() == "value")
                }
                _ => true,
            }
        })
        .collect()
}

fn preserves_space(element: &XmlElement) -> bool {
    element
        .attributes()
        .iter()
        .find_map(|attribute| match attribute.kind() {
            AttributeKind::Ordinary(name) if name.raw() == "xml:space" => {
                Some(attribute.value() != "default")
            }
            _ => None,
        })
        .unwrap_or(false)
}

fn equivalent_qname(left: &str, right: &str, left_scopes: &Scopes, right_scopes: &Scopes) -> bool {
    let left_trimmed = left.trim_ascii();
    let right_trimmed = right.trim_ascii();
    let (left_prefix, left_local) = split_qname(left_trimmed);
    let (right_prefix, right_local) = split_qname(right_trimmed);
    if !is_generated_prefix(left_prefix) && !is_generated_prefix(right_prefix) {
        return left == right;
    }
    left == left_trimmed
        && right == right_trimmed
        && left_local == right_local
        && is_generated_prefix(left_prefix)
        && is_generated_prefix(right_prefix)
        && resolve_prefix(left_scopes, left_prefix).is_some_and(|uri| {
            !uri.is_empty() && resolve_prefix(right_scopes, right_prefix) == Some(uri)
        })
}

fn is_xsi_type(name: &str, scopes: &Scopes) -> bool {
    let (prefix, local) = split_qname(name);
    !prefix.is_empty() && local == "type" && resolve_prefix(scopes, prefix) == Some(XSI)
}

fn has_generated_binding(value: &str, scopes: &Scopes) -> bool {
    let (prefix, _) = split_qname(value.trim_ascii());
    is_generated_prefix(prefix) && resolve_prefix(scopes, prefix).is_some()
}

fn equivalent_attributes(
    left: &XmlElement,
    right: &XmlElement,
    left_scopes: &Scopes,
    right_scopes: &Scopes,
) -> bool {
    #[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
    enum Key<'a> {
        Ordinary(&'a str),
        Namespace(&'a str),
        GeneratedNamespace(&'a str),
    }

    fn sorted_attributes(element: &XmlElement) -> Vec<(Key<'_>, &str)> {
        let mut attributes = element
            .attributes()
            .iter()
            .map(|attribute| {
                let value = attribute.value();
                let key = match attribute.kind() {
                    AttributeKind::Ordinary(name) => Key::Ordinary(name.raw()),
                    AttributeKind::Namespace(prefix) => match prefix.as_deref() {
                        Some(prefix) if is_generated_prefix(prefix) => {
                            Key::GeneratedNamespace(value)
                        }
                        prefix => Key::Namespace(prefix.unwrap_or("")),
                    },
                };
                (key, value)
            })
            .collect::<Vec<_>>();
        attributes.sort_unstable();
        attributes
    }
    let left = sorted_attributes(left);
    let right = sorted_attributes(right);
    left.len() == right.len()
        && left
            .into_iter()
            .zip(right)
            .all(|((key, left), (other, right))| {
                key == other
                    && match key {
                        Key::Ordinary(name) => {
                            equivalent_qname(name, name, left_scopes, right_scopes)
                                && if is_xsi_type(name, left_scopes)
                                    || has_generated_binding(left, left_scopes)
                                    || has_generated_binding(right, right_scopes)
                                {
                                    equivalent_qname(left, right, left_scopes, right_scopes)
                                } else {
                                    left == right
                                }
                        }
                        _ => left == right,
                    }
            })
}

fn equivalent_elements(
    left: &XmlElement,
    right: &XmlElement,
    inherited_space: bool,
    left_scopes: &mut Scopes,
    right_scopes: &mut Scopes,
) -> bool {
    fn declarations(element: &XmlElement) -> Vec<(String, String)> {
        element
            .attributes()
            .iter()
            .filter_map(|attribute| match attribute.kind() {
                AttributeKind::Namespace(prefix) => Some((
                    prefix.clone().unwrap_or_default(),
                    attribute.value().to_owned(),
                )),
                _ => None,
            })
            .collect()
    }

    left_scopes.push(declarations(left));
    right_scopes.push(declarations(right));
    let equivalent = equivalent_contents(left, right, inherited_space, left_scopes, right_scopes);
    left_scopes.pop();
    right_scopes.pop();
    equivalent
}

fn qname_text(element: &XmlElement, scopes: &Scopes) -> bool {
    let uri = resolve_prefix(scopes, element.name().prefix().unwrap_or(""));
    let local = element.name().local();
    if uri == Some(DATA_CORE) && matches!(local, "Type" | "TypeSet") {
        return true;
    }
    element.attributes().iter().any(|attribute| {
        if !matches!(attribute.kind(), AttributeKind::Ordinary(name) if is_xsi_type(name.raw(), scopes)) {
            return false;
        }
        let (prefix, kind) = split_qname(attribute.value());
        match (resolve_prefix(scopes, prefix), kind) {
            (Some(DATA_CORE), "Type") => true,
            (Some(DATA_UI), "Color") => uri == Some(DCS_CORE) && local == "value",
            _ => false,
        }
    })
}

fn equivalent_contents(
    left: &XmlElement,
    right: &XmlElement,
    inherited_space: bool,
    left_scopes: &mut Scopes,
    right_scopes: &mut Scopes,
) -> bool {
    if left.name() != right.name()
        || !equivalent_qname(
            left.name().raw(),
            right.name().raw(),
            left_scopes,
            right_scopes,
        )
        || !equivalent_attributes(left, right, left_scopes, right_scopes)
    {
        return false;
    }
    let qname_text = qname_text(left, left_scopes) && qname_text(right, right_scopes);
    if qname_text {
        let character_data = |element: &XmlElement| {
            element
                .children()
                .iter()
                .filter_map(|node| match node {
                    XmlNode::Text(text) => Some(text.value()),
                    XmlNode::CData(text) => Some(text.value()),
                    _ => None,
                })
                .collect::<String>()
        };
        if !equivalent_qname(
            &character_data(left),
            &character_data(right),
            left_scopes,
            right_scopes,
        ) {
            return false;
        }
    }
    let preserve = inherited_space || preserves_space(left) || preserves_space(right);
    let structural = !preserve
        && formatting_only(left)
        && formatting_only(right)
        && (left
            .children()
            .iter()
            .any(|node| matches!(node, XmlNode::Element(_)))
            || right
                .children()
                .iter()
                .any(|node| matches!(node, XmlNode::Element(_))));
    let count_empty = |element: &XmlElement, scopes: &Scopes| {
        element.children().iter().filter(|node| {
            matches!(node, XmlNode::Element(child) if is_empty_localized_item(child, scopes))
        }).count()
    };
    let source_empty_items = count_empty(left, left_scopes);
    let export_empty_items = count_empty(right, right_scopes);
    let settings = structural
        && is_settings_parameter_item(left, left_scopes)
        && is_settings_parameter_item(right, right_scopes);
    let left_nodes = projected_nodes(
        left,
        left_scopes,
        structural,
        structural && source_empty_items > export_empty_items,
        settings && projects_nil_setting(left, left_scopes, right),
    );
    let right_nodes = projected_nodes(
        right,
        right_scopes,
        structural,
        structural && export_empty_items > source_empty_items,
        settings && projects_nil_setting(right, right_scopes, left),
    );
    if left_nodes.len() != right_nodes.len() {
        return false;
    }
    left_nodes
        .into_iter()
        .zip(right_nodes)
        .all(|(left, right)| match (left, right) {
            (XmlNode::Element(left), XmlNode::Element(right)) => {
                equivalent_elements(left, right, preserve, left_scopes, right_scopes)
            }
            (XmlNode::Text(left), XmlNode::Text(right)) if qname_text => {
                equivalent_qname(left.value(), right.value(), left_scopes, right_scopes)
            }
            (XmlNode::Text(left), XmlNode::Text(right)) => left.value() == right.value(),
            (XmlNode::CData(left), XmlNode::CData(right)) => left.value() == right.value(),
            (XmlNode::Comment(left), XmlNode::Comment(right)) => left.value() == right.value(),
            (XmlNode::ProcessingInstruction(left), XmlNode::ProcessingInstruction(right)) => {
                left.value() == right.value()
            }
            _ => false,
        })
}

/// The storage documents of one schema template, plus every reference the
/// writer resolved while writing them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DcsStorageDocuments {
    documents: DcsSchemaTemplateOwnedDocuments,
    type_ids: BTreeMap<String, DcsStorageTypeSpelling>,
    style_items: BTreeMap<String, String>,
    source_edt_lf: bool,
}

impl DcsStorageDocuments {
    pub fn documents(&self) -> &DcsSchemaTemplateOwnedDocuments {
        &self.documents
    }

    pub fn into_documents(self) -> DcsSchemaTemplateOwnedDocuments {
        self.documents
    }

    /// The source-only framing facet (see [`dcs_source_is_current_edt_lf`]):
    /// `true` when the source `Template.xml` uses the current EDT LF framing,
    /// which the compile's round-trip check compares against instead of the
    /// exporter's canonical CRLF.
    pub const fn source_edt_lf(&self) -> bool {
        self.source_edt_lf
    }

    /// Lowercase `TypeId` -> the spelling the source gives it.
    pub fn type_ids(&self) -> &BTreeMap<String, DcsStorageTypeSpelling> {
        &self.type_ids
    }

    /// Lowercase `StyleItem` uuid -> its name, for every configuration style
    /// item the writer spelled by uuid.
    pub fn style_items(&self) -> &BTreeMap<String, String> {
        &self.style_items
    }
}

/// Writes the storage documents of a `DataCompositionSchema` template from
/// its source `Template.xml`.
///
/// `style_items` maps a configuration `StyleItem` name to its uuid; a style
/// reference to one of them is stored as `0:<uuid>`. `types` resolves
/// configuration types to their `TypeId` and controls whether a name
/// can remain literal when the writer cannot store an ID.
pub fn compile_dcs_schema_storage_documents(
    source: &[u8],
    style_items: &BTreeMap<String, String>,
    types: &dyn DcsStorageTypeResolver,
) -> Result<DcsStorageDocuments, DcsSchemaTemplateError> {
    let text = std::str::from_utf8(source)
        .map_err(|_| DcsSchemaTemplateError::Malformed("DCS source is not UTF-8".to_string()))?;
    let source_edt_lf = dcs_source_is_current_edt_lf(source);
    let body = strip_shell(text)?;
    let root = parse_document(body)?;
    if root.name != "DataCompositionSchema" {
        return Err(DcsSchemaTemplateError::UnsupportedSource(
            "source root is not an unprefixed DataCompositionSchema",
        ));
    }
    if !root.plain_attributes().is_empty() {
        return Err(DcsSchemaTemplateError::UnsupportedSource(
            "source root carries attributes beyond namespace declarations",
        ));
    }
    let mut source_scopes: Scopes = vec![root.declarations()];
    if resolve_prefix(&source_scopes, "") != Some(SCHEMA) {
        return Err(DcsSchemaTemplateError::UnsupportedSource(
            "source root is not in the data-composition schema namespace",
        ));
    }
    let children = root.element_children()?;

    // The area templates the platform keeps in the terminal document are the
    // run of root children standing right before the first settingsVariant:
    // that is where the exporter splices the terminal document back in. A
    // template anywhere else stays where it is, in the primary document,
    // which the exporter spells in place just the same.
    let first_variant = children
        .iter()
        .position(|child| is_root_child(child, &source_scopes, "settingsVariant"));
    let terminal_run = match first_variant {
        Some(first) => {
            let mut start = first;
            while start > 0 && is_terminal_element(children[start - 1], &source_scopes) {
                start -= 1;
            }
            let run = start..first;
            let elsewhere = children.iter().enumerate().any(|(index, child)| {
                !run.contains(&index) && is_terminal_element(child, &source_scopes)
            });
            if elsewhere { 0..0 } else { run }
        }
        None => 0..0,
    };

    let mut writer = Writer {
        style_items,
        types,
        type_ids: BTreeMap::new(),
        used_style_items: BTreeMap::new(),
        appearances: Vec::new(),
        side_table: false,
        nodes: 0,
    };
    let mut primary = String::with_capacity(body.len() + body.len() / 4);
    primary.push_str(DOCUMENT_HEAD);
    primary.push_str(SCHEMA_FILE_OPEN);
    primary.push_str("\r\n\t<dataCompositionSchema xmlns=\"");
    primary.push_str(SCHEMA);
    primary.push_str("\">");
    let mut storage_scopes = schema_storage_scopes();
    let mut settings = Vec::new();
    for (index, child) in children.iter().enumerate() {
        if terminal_run.contains(&index) {
            continue;
        }
        primary.push_str("\r\n\t\t");
        if is_root_child(child, &source_scopes, "settingsVariant") {
            settings.push(writer.write_variant(
                child,
                &mut source_scopes,
                &mut storage_scopes,
                &mut primary,
            )?);
        } else {
            writer.write_element(
                child,
                "DataCompositionSchema",
                3,
                2,
                &mut source_scopes,
                &mut storage_scopes,
                &mut primary,
            )?;
        }
    }
    primary.push_str("\r\n\t</dataCompositionSchema>\r\n</SchemaFile>");
    if settings.is_empty() {
        return Err(DcsSchemaTemplateError::UnsupportedSource(
            "a schema without a settingsVariant has no framed Settings document",
        ));
    }

    let terminal = if terminal_run.is_empty() {
        format!(
            "{DOCUMENT_HEAD}{SCHEMA_FILE_OPEN}\r\n\t<dataCompositionSchema xmlns=\"{SCHEMA}\"/>\r\n</SchemaFile>"
        )
    } else {
        let mut terminal = String::new();
        terminal.push_str(DOCUMENT_HEAD);
        terminal.push_str(SCHEMA_FILE_OPEN);
        terminal.push_str("\r\n\t<dataCompositionSchema xmlns=\"");
        terminal.push_str(SCHEMA);
        terminal.push_str("\">");
        writer.side_table = true;
        for child in &children[terminal_run] {
            terminal.push_str("\r\n\t\t");
            writer.write_element(
                child,
                "DataCompositionSchema",
                3,
                2,
                &mut source_scopes,
                &mut storage_scopes,
                &mut terminal,
            )?;
        }
        writer.side_table = false;
        terminal.push_str("\r\n\t</dataCompositionSchema>");
        for appearance in &writer.appearances {
            terminal.push_str(appearance);
        }
        terminal.push_str("\r\n</SchemaFile>");
        terminal
    };

    Ok(DcsStorageDocuments {
        documents: DcsSchemaTemplateOwnedDocuments::from_parts(
            primary.into_bytes(),
            settings.into_iter().map(String::into_bytes).collect(),
            terminal.into_bytes(),
        ),
        type_ids: writer.type_ids,
        style_items: writer.used_style_items,
        source_edt_lf,
    })
}

fn schema_storage_scopes() -> Scopes {
    vec![
        vec![
            (String::new(), String::new()),
            ("xs".to_string(), XS.to_string()),
            ("xsi".to_string(), XSI.to_string()),
        ],
        vec![(String::new(), SCHEMA.to_string())],
    ]
}

/// A root child in the schema namespace by `local`, spelled without a
/// declaration of its own.
fn is_root_child(element: &Element, scopes: &Scopes, local: &str) -> bool {
    element.local() == local
        && !element.has_declarations()
        && resolve_prefix(scopes, element.prefix()) == Some(SCHEMA)
}

fn is_terminal_element(element: &Element, scopes: &Scopes) -> bool {
    TERMINAL_ELEMENTS
        .iter()
        .any(|local| is_root_child(element, scopes, local))
}

fn strip_shell(text: &str) -> Result<&str, DcsSchemaTemplateError> {
    let mut body = text.strip_prefix('\u{feff}').unwrap_or(text);
    if let Some(after) = body.strip_prefix("<?xml") {
        let end = after.find("?>").ok_or_else(|| {
            DcsSchemaTemplateError::Malformed("DCS XML declaration is not closed".to_string())
        })?;
        body = after[end + 2..].trim_start_matches(['\r', '\n', ' ', '\t']);
    }
    Ok(body)
}

// ---------------------------------------------------------------------------
// Lexical tree: every value keeps its original escaped spelling.

#[derive(Debug)]
struct Element {
    name: String,
    attributes: Vec<(String, String)>,
    children: Vec<Node>,
}

#[derive(Debug)]
enum Node {
    Element(Element),
    Text(String),
}

impl Element {
    fn prefix(&self) -> &str {
        self.name.split_once(':').map_or("", |(prefix, _)| prefix)
    }

    fn local(&self) -> &str {
        self.name
            .split_once(':')
            .map_or(&self.name, |(_, local)| local)
    }

    fn has_declarations(&self) -> bool {
        self.attributes
            .iter()
            .any(|(key, _)| key == "xmlns" || key.starts_with("xmlns:"))
    }

    fn declarations(&self) -> Vec<(String, String)> {
        self.attributes
            .iter()
            .filter_map(|(key, value)| {
                if key == "xmlns" {
                    Some((String::new(), value.clone()))
                } else {
                    key.strip_prefix("xmlns:")
                        .map(|prefix| (prefix.to_string(), value.clone()))
                }
            })
            .collect()
    }

    fn plain_attributes(&self) -> Vec<(&str, &str)> {
        self.attributes
            .iter()
            .filter(|(key, _)| key != "xmlns" && !key.starts_with("xmlns:"))
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect()
    }

    fn attribute(&self, key: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    /// The element children, refusing character data mixed in with them: the
    /// layout between elements is regenerated, so anything but whitespace
    /// there would be lost.
    fn element_children(&self) -> Result<Vec<&Element>, DcsSchemaTemplateError> {
        let mut elements = Vec::new();
        let mut text = false;
        for child in &self.children {
            match child {
                Node::Element(element) => elements.push(element),
                Node::Text(value) => {
                    if !value
                        .bytes()
                        .all(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))
                    {
                        text = true;
                    }
                }
            }
        }
        if text && !elements.is_empty() {
            return Err(DcsSchemaTemplateError::UnsupportedSource(
                "an element mixes character data with child elements",
            ));
        }
        Ok(elements)
    }

    /// The character data of an element without element children.
    fn text(&self) -> Option<String> {
        if self
            .children
            .iter()
            .any(|child| matches!(child, Node::Element(_)))
        {
            return None;
        }
        Some(
            self.children
                .iter()
                .map(|child| match child {
                    Node::Text(value) => value.as_str(),
                    Node::Element(_) => "",
                })
                .collect(),
        )
    }
}

fn parse_document(body: &str) -> Result<Element, DcsSchemaTemplateError> {
    let malformed = |reason: &str| DcsSchemaTemplateError::Malformed(reason.to_string());
    let bytes = body.as_bytes();
    let mut stack: Vec<Element> = Vec::new();
    let mut root: Option<Element> = None;
    let mut position = 0usize;
    let mut nodes = 0usize;
    while position < bytes.len() {
        let Some(relative) = body[position..].find('<') else {
            let rest = &body[position..];
            match stack.last_mut() {
                Some(parent) => parent.children.push(Node::Text(rest.to_string())),
                None if rest.trim().is_empty() => {}
                None => return Err(malformed("DCS XML has text outside its root")),
            }
            break;
        };
        if relative > 0 {
            let text = &body[position..position + relative];
            match stack.last_mut() {
                Some(parent) => parent.children.push(Node::Text(text.to_string())),
                None if text.trim().is_empty() => {}
                None => return Err(malformed("DCS XML has text outside its root")),
            }
        }
        let start = position + relative;
        let mut quote = None::<u8>;
        let mut end = None;
        for (offset, byte) in bytes.iter().enumerate().skip(start + 1) {
            match (quote, *byte) {
                (Some(open), byte) if byte == open => quote = None,
                (Some(_), _) => {}
                (None, b'"' | b'\'') => quote = Some(*byte),
                (None, b'>') => {
                    end = Some(offset);
                    break;
                }
                (None, _) => {}
            }
        }
        let end = end.ok_or_else(|| malformed("unterminated XML tag"))?;
        let tag = &body[start..=end];
        position = end + 1;
        if tag.starts_with("<?") || tag.starts_with("<!") {
            return Err(DcsSchemaTemplateError::UnsupportedSource(
                "comments, CDATA, processing instructions and document types are outside the source shape",
            ));
        }
        nodes += 1;
        if nodes > MAX_NODES {
            return Err(DcsSchemaTemplateError::UnsupportedSource(
                "DCS XML exceeds the bounded node limit",
            ));
        }
        if let Some(name) = tag.strip_prefix("</") {
            let name = name[..name.len() - 1].trim_end();
            let element = stack
                .pop()
                .ok_or_else(|| malformed("closing element has no opener"))?;
            if element.name != name {
                return Err(malformed("DCS XML element nesting is inconsistent"));
            }
            match stack.last_mut() {
                Some(parent) => parent.children.push(Node::Element(element)),
                None if root.is_none() => root = Some(element),
                None => return Err(malformed("DCS XML contains multiple roots")),
            }
            continue;
        }
        let (element, self_closing) = parse_start_tag(tag)?;
        if stack.is_empty() && root.is_some() {
            return Err(malformed("DCS XML contains multiple roots"));
        }
        if self_closing {
            match stack.last_mut() {
                Some(parent) => parent.children.push(Node::Element(element)),
                None => root = Some(element),
            }
        } else {
            stack.push(element);
            if stack.len() > MAX_DEPTH {
                return Err(DcsSchemaTemplateError::UnsupportedSource(
                    "DCS XML depth exceeds the bounded limit",
                ));
            }
        }
    }
    if !stack.is_empty() {
        return Err(malformed("DCS XML root is unclosed"));
    }
    root.ok_or_else(|| malformed("DCS XML has no root"))
}

fn parse_start_tag(tag: &str) -> Result<(Element, bool), DcsSchemaTemplateError> {
    let malformed = |reason: &str| DcsSchemaTemplateError::Malformed(reason.to_string());
    let inner = &tag[1..tag.len() - 1];
    let (inner, self_closing) = match inner.strip_suffix('/') {
        Some(inner) => (inner, true),
        None => (inner, false),
    };
    let name_end = inner
        .find(|character: char| character.is_ascii_whitespace())
        .unwrap_or(inner.len());
    let name = &inner[..name_end];
    if !valid_qname(name) {
        return Err(malformed("invalid element name"));
    }
    let mut attributes: Vec<(String, String)> = Vec::new();
    let mut rest = &inner[name_end..];
    loop {
        rest = rest.trim_start_matches(|character: char| character.is_ascii_whitespace());
        if rest.is_empty() {
            break;
        }
        let equals = rest
            .find('=')
            .ok_or_else(|| malformed("attribute has no value"))?;
        let key = rest[..equals].trim_end();
        if !valid_qname(key) {
            return Err(malformed("invalid attribute name"));
        }
        let after = rest[equals + 1..]
            .trim_start_matches(|character: char| character.is_ascii_whitespace());
        if !after.starts_with('"') {
            // The exporter writes every attribute double-quoted; a
            // single-quoted one cannot come back the way it was written.
            return Err(DcsSchemaTemplateError::UnsupportedSource(
                "attribute values must be double-quoted",
            ));
        }
        let value_end = after[1..]
            .find('"')
            .ok_or_else(|| malformed("attribute value is not terminated"))?;
        let value = &after[1..1 + value_end];
        if value.contains('<') {
            return Err(malformed("attribute value contains `<`"));
        }
        if attributes.iter().any(|(existing, _)| existing == key) {
            return Err(malformed("duplicate attribute"));
        }
        attributes.push((key.to_string(), value.to_string()));
        rest = &after[1 + value_end + 1..];
    }
    Ok((
        Element {
            name: name.to_string(),
            attributes,
            children: Vec::new(),
        },
        self_closing,
    ))
}

fn valid_qname(name: &str) -> bool {
    let mut parts = name.split(':');
    let first = parts.next().unwrap_or_default();
    let second = parts.next();
    parts.next().is_none() && valid_ncname(first) && second.is_none_or(valid_ncname)
}

fn valid_ncname(name: &str) -> bool {
    let mut characters = name.chars();
    characters
        .next()
        .is_some_and(|first| first.is_alphabetic() || first == '_')
        && characters
            .all(|character| character.is_alphanumeric() || matches!(character, '_' | '-' | '.'))
}

// ---------------------------------------------------------------------------
// Namespace scopes.

type Scopes = Vec<Vec<(String, String)>>;

fn resolve_prefix<'a>(scopes: &'a [Vec<(String, String)>], prefix: &str) -> Option<&'a str> {
    scopes
        .iter()
        .rev()
        .find_map(|scope| {
            scope
                .iter()
                .rev()
                .find(|(declared, _)| declared == prefix)
                .map(|(_, uri)| uri.as_str())
        })
        .or(if prefix.is_empty() { Some("") } else { None })
}

/// Resolves `prefix` against `own` (an element's declarations not yet pushed)
/// and then `scopes`.
fn resolve_with<'a>(
    scopes: &'a [Vec<(String, String)>],
    own: &'a [(String, String)],
    prefix: &str,
) -> Option<&'a str> {
    own.iter()
        .rev()
        .find(|(declared, _)| declared == prefix)
        .map(|(_, uri)| uri.as_str())
        .or_else(|| resolve_prefix(scopes, prefix))
}

fn is_generated_prefix(prefix: &str) -> bool {
    let Some(rest) = prefix.strip_prefix('d') else {
        return false;
    };
    let Some((depth, point)) = rest.split_once('p') else {
        return false;
    };
    !depth.is_empty()
        && !point.is_empty()
        && depth.bytes().all(|byte| byte.is_ascii_digit())
        && point.bytes().all(|byte| byte.is_ascii_digit())
}

fn split_qname(value: &str) -> (&str, &str) {
    value.split_once(':').unwrap_or(("", value))
}

/// One element's storage declarations, accumulated in the order of need.
struct Declarations<'a> {
    depth: usize,
    above: &'a [Vec<(String, String)>],
    own: Vec<(String, String)>,
    generated: usize,
    /// The source's own point-of-use declarations on this element for
    /// namespaces outside the source root: (uri, source prefix).
    source: Vec<(String, String)>,
}

impl<'a> Declarations<'a> {
    fn new(
        depth: usize,
        above: &'a [Vec<(String, String)>],
        source: Vec<(String, String)>,
    ) -> Self {
        Self {
            depth,
            above,
            own: Vec::new(),
            generated: 0,
            source,
        }
    }

    /// The innermost prefix bound to `uri` that no inner declaration shadows.
    fn prefix_for(&self, uri: &str) -> Option<String> {
        let mut seen: Vec<&str> = Vec::new();
        let scopes = self
            .above
            .iter()
            .map(Vec::as_slice)
            .chain(std::iter::once(self.own.as_slice()));
        let scopes: Vec<&[(String, String)]> = scopes.collect();
        for scope in scopes.into_iter().rev() {
            for (declared, bound) in scope.iter().rev() {
                if seen.contains(&declared.as_str()) {
                    continue;
                }
                seen.push(declared);
                if !declared.is_empty() && bound == uri {
                    return Some(declared.clone());
                }
            }
        }
        None
    }

    fn resolve(&self, prefix: &str) -> Option<&str> {
        resolve_with(self.above, &self.own, prefix)
    }

    fn element_name(&mut self, uri: &str, local: &str) -> String {
        if let Some(prefix) = self.prefix_for(uri) {
            return format!("{prefix}:{local}");
        }
        if self.resolve("") == Some(uri) {
            return local.to_string();
        }
        self.own.push((String::new(), uri.to_string()));
        local.to_string()
    }

    fn qname(&mut self, uri: &str, local: &str, allow_default: bool) -> String {
        if uri == XS {
            return format!("xs:{local}");
        }
        if allow_default && self.resolve("") == Some(uri) {
            return local.to_string();
        }
        if let Some(prefix) = self.prefix_for(uri) {
            return format!("{prefix}:{local}");
        }
        let prefix = self.declare(uri);
        format!("{prefix}:{local}")
    }

    fn declare(&mut self, uri: &str) -> String {
        let source = self
            .source
            .iter()
            .find(|(bound, _)| bound == uri)
            .map(|(_, prefix)| prefix.clone());
        let prefix = match source {
            Some(prefix) if !is_generated_prefix(&prefix) => prefix,
            _ => match uri {
                SETTINGS => "dcsset".to_string(),
                DCS_CORE => "dcscor".to_string(),
                AREA_TEMPLATE => "dcsat".to_string(),
                _ => {
                    self.generated += 1;
                    format!("d{}p{}", self.depth, self.generated)
                }
            },
        };
        self.own.push((prefix.clone(), uri.to_string()));
        prefix
    }

    fn render(&self) -> String {
        let mut out = String::new();
        for (prefix, uri) in &self.own {
            if prefix.is_empty() {
                out.push_str(" xmlns=\"");
            } else {
                out.push_str(" xmlns:");
                out.push_str(prefix);
                out.push_str("=\"");
            }
            out.push_str(uri);
            out.push('"');
        }
        out
    }
}

// ---------------------------------------------------------------------------
// The writer.

struct Writer<'a> {
    style_items: &'a BTreeMap<String, String>,
    types: &'a dyn DcsStorageTypeResolver,
    type_ids: BTreeMap<String, DcsStorageTypeSpelling>,
    used_style_items: BTreeMap<String, String>,
    /// Rendered side-table appearances, in ordinal order.
    appearances: Vec<String>,
    /// Whether table-cell appearances go to the terminal side table.
    side_table: bool,
    nodes: usize,
}

/// One member of a run of data-core type siblings.
enum TypeMember<'e> {
    /// Written as the element it is: a builtin, or a reference spelled by
    /// name.
    Literal {
        element: &'e Element,
        /// The source QName, which is what orders a builtin.
        qname: String,
        reference: bool,
    },
    /// Written as a `TypeId`.
    Id {
        element: &'e Element,
        uuid: String,
        spelling: DcsStorageTypeSpelling,
    },
}

impl Writer<'_> {
    fn write_variant(
        &mut self,
        variant: &Element,
        source_scopes: &mut Scopes,
        storage_scopes: &mut Scopes,
        out: &mut String,
    ) -> Result<String, DcsSchemaTemplateError> {
        if !variant.plain_attributes().is_empty() {
            return Err(DcsSchemaTemplateError::UnsupportedSource(
                "a settingsVariant carries attributes",
            ));
        }
        let children = variant.element_children()?;
        let is_settings = |child: &Element, scopes: &Scopes| {
            child.local() == "settings"
                && resolve_with(scopes, &child.declarations(), child.prefix()) == Some(SETTINGS)
        };
        let settings_index = children
            .iter()
            .position(|child| is_settings(child, source_scopes))
            .ok_or(DcsSchemaTemplateError::UnsupportedSource(
                "a settingsVariant has no settings to frame",
            ))?;
        if settings_index + 1 != children.len() {
            return Err(DcsSchemaTemplateError::UnsupportedSource(
                "a settingsVariant's settings is not its last child",
            ));
        }
        out.push_str("<settingsVariant>");
        storage_scopes.push(Vec::new());
        let mut written = Ok(());
        for child in &children[..settings_index] {
            out.push_str("\r\n\t\t\t");
            written = self.write_element(
                child,
                "settingsVariant",
                4,
                3,
                source_scopes,
                storage_scopes,
                out,
            );
            if written.is_err() {
                break;
            }
        }
        storage_scopes.pop();
        written?;
        out.push_str("\r\n\t\t</settingsVariant>");
        self.settings_document(children[settings_index], source_scopes)
    }

    fn settings_document(
        &mut self,
        settings: &Element,
        source_scopes: &mut Scopes,
    ) -> Result<String, DcsSchemaTemplateError> {
        if !settings.plain_attributes().is_empty() {
            return Err(DcsSchemaTemplateError::UnsupportedSource(
                "an inline settings element carries attributes",
            ));
        }
        // A platform 8.5 source (dialect 2.21) declares the palette namespace
        // on the inline settings; the 8.5 writer declares it on the stored
        // root too, between `dcscor` and `style` (all 132 settings documents
        // of the 8.5.1.1150 BSP schema templates).
        let xml_2_21 = settings
            .declarations()
            .iter()
            .any(|(prefix, uri)| prefix == "pal" && uri == PALETTE);
        let mut namespaces = SETTINGS_NAMESPACES.to_vec();
        if xml_2_21 {
            namespaces.insert(2, ("pal", PALETTE));
        }
        let mut out = String::from(DOCUMENT_HEAD);
        out.push_str("<Settings");
        for &(prefix, uri) in &namespaces {
            if prefix.is_empty() {
                out.push_str(" xmlns=\"");
            } else {
                out.push_str(" xmlns:");
                out.push_str(prefix);
                out.push_str("=\"");
            }
            out.push_str(uri);
            out.push('"');
        }
        let children = settings.element_children()?;
        if children.is_empty() {
            if settings.text().is_some_and(|text| !text.is_empty()) {
                return Err(DcsSchemaTemplateError::UnsupportedSource(
                    "an inline settings element carries character data",
                ));
            }
            out.push_str("/>");
            return Ok(out);
        }
        out.push('>');
        let mut storage_scopes = vec![
            namespaces
                .iter()
                .map(|(prefix, uri)| ((*prefix).to_string(), (*uri).to_string()))
                .collect::<Vec<_>>(),
        ];
        source_scopes.push(settings.declarations());
        let written = self.write_children(
            settings,
            &children,
            1,
            0,
            source_scopes,
            &mut storage_scopes,
            &mut out,
        );
        source_scopes.pop();
        written?;
        out.push_str("\r\n</Settings>");
        Ok(out)
    }

    /// Writes one source element and its subtree at storage `depth`, its
    /// opening tag indented by `level` tabs (already written by the caller).
    #[allow(clippy::too_many_arguments)]
    fn write_element(
        &mut self,
        element: &Element,
        parent_local: &str,
        depth: usize,
        level: usize,
        source_scopes: &mut Scopes,
        storage_scopes: &mut Scopes,
        out: &mut String,
    ) -> Result<(), DcsSchemaTemplateError> {
        self.nodes += 1;
        if depth > MAX_DEPTH || self.nodes > MAX_NODES {
            return Err(DcsSchemaTemplateError::UnsupportedSource(
                "DCS XML exceeds the bounded writer limits",
            ));
        }
        let own_source = element.declarations();
        let uri = resolve_with(source_scopes, &own_source, element.prefix())
            .ok_or(DcsSchemaTemplateError::UnsupportedSource(
                "an element uses an unbound namespace prefix",
            ))?
            .to_string();
        if uri.is_empty() {
            return Err(DcsSchemaTemplateError::UnsupportedSource(
                "an element is in no namespace",
            ));
        }
        if own_source
            .iter()
            .any(|(prefix, bound)| prefix.is_empty() && bound != &uri)
        {
            // A default declaration the element's own name does not use
            // would bind descendants the storage spelling knows nothing of.
            return Err(DcsSchemaTemplateError::UnsupportedSource(
                "a nested default namespace declaration is outside the source shape",
            ));
        }
        let point_of_use = own_source
            .iter()
            .filter(|(prefix, bound)| {
                !prefix.is_empty() && !SOURCE_ROOT_NAMESPACES.contains(&bound.as_str())
            })
            .map(|(prefix, bound)| (bound.clone(), prefix.clone()))
            .collect::<Vec<_>>();
        let mut declarations = Declarations::new(depth, storage_scopes, point_of_use);
        let name = declarations.element_name(&uri, element.local());
        let mut style_reference_only = false;
        let xsi_type = match element.attribute("xsi:type") {
            Some(value) => {
                let (prefix, local) = split_qname(value);
                resolve_with(source_scopes, &own_source, prefix)
                    .map(|uri| (uri.to_string(), local.to_string()))
            }
            None => None,
        };

        let mut attributes = String::new();
        for (key, value) in element.plain_attributes() {
            let (key_prefix, key_local) = split_qname(key);
            let key_out = if key_prefix.is_empty() {
                key.to_string()
            } else {
                let key_uri = resolve_with(source_scopes, &own_source, key_prefix).ok_or(
                    DcsSchemaTemplateError::UnsupportedSource(
                        "an attribute uses an unbound namespace prefix",
                    ),
                )?;
                if key_uri == XSI {
                    format!("xsi:{key_local}")
                } else {
                    let key_uri = key_uri.to_string();
                    declarations.qname(&key_uri, key_local, false)
                }
            };
            let (value_prefix, value_local) = split_qname(value);
            let value_out = if key_out == "xsi:type" {
                let value_uri = resolve_with(source_scopes, &own_source, value_prefix)
                    .ok_or(DcsSchemaTemplateError::UnsupportedSource(
                        "an xsi:type uses an unbound namespace prefix",
                    ))?
                    .to_string();
                if value_uri.is_empty() {
                    return Err(DcsSchemaTemplateError::UnsupportedSource(
                        "an xsi:type names a type in no namespace",
                    ));
                }
                declarations.qname(&value_uri, value_local, true)
            } else {
                match resolve_with(source_scopes, &own_source, value_prefix) {
                    Some(value_uri) if !value_prefix.is_empty() => {
                        let value_uri = value_uri.to_string();
                        if key_out == "ref"
                            && value_uri == STYLE
                            && !spelled_on_element(&own_source, value_prefix)
                            && let Some(uuid) = self.style_items.get(value_local)
                        {
                            style_reference_only = true;
                            self.used_style_items
                                .insert(uuid.to_ascii_lowercase(), value_local.to_string());
                            format!("0:{uuid}")
                        } else {
                            if key_out == "ref"
                                && value_uri == STYLE
                                && !self.types.allow_literal_style(value_local)
                            {
                                return Err(DcsSchemaTemplateError::Malformed(format!(
                                    "unresolved DCS style {value_local}"
                                )));
                            }
                            declarations.qname(&value_uri, value_local, false)
                        }
                    }
                    None if key_out == "ref"
                        && !value_prefix.is_empty()
                        && !self.types.allow_unresolved_type() =>
                    {
                        return Err(DcsSchemaTemplateError::Malformed(format!(
                            "unbound DCS reference {value}"
                        )));
                    }
                    _ => value.to_string(),
                }
            };
            attributes.push(' ');
            attributes.push_str(&key_out);
            attributes.push_str("=\"");
            attributes.push_str(&value_out);
            attributes.push('"');
        }

        let children = element.element_children()?;
        let mut text_out = None::<String>;
        if children.is_empty() {
            let text = element.text().unwrap_or_default();
            if !text.is_empty() {
                let type_qname = (uri == DATA_CORE
                    && matches!(element.local(), "Type" | "TypeSet"))
                    || xsi_type
                        .as_ref()
                        .is_some_and(|(type_uri, local)| type_uri == DATA_CORE && local == "Type");
                let color = uri == DCS_CORE
                    && element.local() == "value"
                    && xsi_type
                        .as_ref()
                        .is_some_and(|(type_uri, local)| type_uri == DATA_UI && local == "Color");
                text_out = Some(if type_qname {
                    if text.trim() != text {
                        return Err(DcsSchemaTemplateError::UnsupportedSource(
                            "a type QName carries surrounding whitespace",
                        ));
                    }
                    let (prefix, local) = split_qname(&text);
                    let resolved = resolve_with(source_scopes, &own_source, prefix);
                    // A reordered type run also enters this literal writer.
                    // A bound import cannot trade physical IDs for XML order.
                    if !self.types.allow_unresolved_type()
                        && (resolved == Some(CURRENT_CONFIG) || resolved.is_none())
                    {
                        return Err(DcsSchemaTemplateError::Malformed(format!(
                            "cannot store DCS type {text} by ID"
                        )));
                    }
                    let text_uri = resolved
                        .ok_or(DcsSchemaTemplateError::UnsupportedSource(
                            "a type QName uses an unbound namespace prefix",
                        ))?
                        .to_string();
                    declarations.qname(&text_uri, local, true)
                } else if color {
                    let (prefix, local) = split_qname(&text);
                    match resolve_with(source_scopes, &own_source, prefix) {
                        Some(text_uri) if !prefix.is_empty() => {
                            let text_uri = text_uri.to_string();
                            if text_uri == STYLE
                                && !spelled_on_element(&own_source, prefix)
                                && let Some(uuid) = self.style_items.get(local)
                            {
                                style_reference_only = true;
                                self.used_style_items
                                    .insert(uuid.to_ascii_lowercase(), local.to_string());
                                format!("0:{uuid}")
                            } else {
                                if text_uri == STYLE && !self.types.allow_literal_style(local) {
                                    return Err(DcsSchemaTemplateError::Malformed(format!(
                                        "unresolved DCS style {local}"
                                    )));
                                }
                                declarations.qname(&text_uri, local, false)
                            }
                        }
                        None if !prefix.is_empty() && !self.types.allow_unresolved_type() => {
                            return Err(DcsSchemaTemplateError::Malformed(format!(
                                "unbound DCS color {text}"
                            )));
                        }
                        _ => text.clone(),
                    }
                } else {
                    text.clone()
                });
            }
        }

        if element.local() == "settings"
            && (uri == SETTINGS || (uri == SCHEMA && parent_local == "nestedSchema"))
        {
            // A `Settings` object re-declares its writer's namespace set; a
            // platform 8.5 source (the palette namespace declared on the
            // element) has the palette between `dcscor` and `style`.
            let xml_2_21 = own_source
                .iter()
                .any(|(prefix, bound)| prefix == "pal" && bound == PALETTE);
            let mut namespaces = SETTINGS_NAMESPACES[1..].to_vec();
            if xml_2_21 {
                namespaces.insert(1, ("pal", PALETTE));
            }
            for (prefix, settings_uri) in &namespaces {
                if declarations.resolve(prefix) != Some(*settings_uri) {
                    declarations
                        .own
                        .push(((*prefix).to_string(), (*settings_uri).to_string()));
                }
            }
        }
        // A source point-of-use declaration no use on this element consumed
        // is carried over: the namespace is spelled by descendants.
        for (prefix, bound) in &own_source {
            if prefix.is_empty() || SOURCE_ROOT_NAMESPACES.contains(&bound.as_str()) {
                continue;
            }
            if bound == STYLE && style_reference_only {
                continue;
            }
            if declarations
                .own
                .iter()
                .any(|(_, declared)| declared == bound)
            {
                continue;
            }
            if is_generated_prefix(prefix) {
                declarations.generated += 1;
                let generated = format!("d{}p{}", depth, declarations.generated);
                declarations.own.push((generated, bound.clone()));
            } else {
                declarations.own.push((prefix.clone(), bound.clone()));
            }
        }

        out.push('<');
        out.push_str(&name);
        out.push_str(&declarations.render());
        out.push_str(&attributes);
        let own_storage = declarations.own;
        if !children.is_empty() {
            out.push('>');
            source_scopes.push(own_source);
            storage_scopes.push(own_storage);
            let written = self.write_children(
                element,
                &children,
                depth,
                level,
                source_scopes,
                storage_scopes,
                out,
            );
            storage_scopes.pop();
            source_scopes.pop();
            written?;
            out.push_str("\r\n");
            push_tabs(out, level);
            out.push_str("</");
            out.push_str(&name);
            out.push('>');
        } else if let Some(text) = text_out {
            out.push('>');
            out.push_str(&text);
            out.push_str("</");
            out.push_str(&name);
            out.push('>');
        } else {
            out.push_str("/>");
        }
        Ok(())
    }

    /// Writes the children of `parent` at storage `depth + 1`, the parent's
    /// own tag being indented by `level` tabs.
    #[allow(clippy::too_many_arguments)]
    fn write_children(
        &mut self,
        parent: &Element,
        children: &[&Element],
        depth: usize,
        level: usize,
        source_scopes: &mut Scopes,
        storage_scopes: &mut Scopes,
        out: &mut String,
    ) -> Result<(), DcsSchemaTemplateError> {
        let table_cell = self.side_table
            && parent.local() == "tableCell"
            && resolve_prefix(source_scopes, parent.prefix()) == Some(AREA_TEMPLATE);
        let mut index = 0usize;
        let mut appearance = None::<&Element>;
        while index < children.len() {
            let child = children[index];
            if is_type_member(child, source_scopes) {
                let mut end = index;
                while end < children.len() && is_type_member(children[end], source_scopes) {
                    end += 1;
                }
                self.write_type_run(
                    parent.local(),
                    &children[index..end],
                    depth,
                    level,
                    source_scopes,
                    storage_scopes,
                    out,
                )?;
                index = end;
                continue;
            }
            if table_cell
                && child.local() == "appearance"
                && resolve_with(source_scopes, &child.declarations(), child.prefix())
                    == Some(AREA_TEMPLATE)
            {
                if index + 1 != children.len() {
                    return Err(DcsSchemaTemplateError::UnsupportedSource(
                        "a table cell appearance is not the cell's last child",
                    ));
                }
                appearance = Some(child);
                index += 1;
                continue;
            }
            out.push_str("\r\n");
            push_tabs(out, level + 1);
            self.write_element(
                child,
                parent.local(),
                depth + 1,
                level + 1,
                source_scopes,
                storage_scopes,
                out,
            )?;
            index += 1;
        }
        if let Some(appearance) = appearance {
            let ordinal = self.side_table_ordinal(appearance, source_scopes)?;
            out.push_str("\r\n");
            push_tabs(out, level + 1);
            let mut declarations = Declarations::new(depth + 1, storage_scopes, Vec::new());
            let name = declarations.element_name(AREA_TEMPLATE, "appIndex");
            out.push('<');
            out.push_str(&name);
            out.push_str(&declarations.render());
            out.push('>');
            out.push_str(&ordinal.to_string());
            out.push_str("</");
            out.push_str(&name);
            out.push('>');
        }
        Ok(())
    }

    /// Renders one table-cell appearance as a side-table entry and returns its
    /// ordinal, sharing the entry of an identical earlier one.
    fn side_table_ordinal(
        &mut self,
        appearance: &Element,
        source_scopes: &mut Scopes,
    ) -> Result<usize, DcsSchemaTemplateError> {
        if !appearance.plain_attributes().is_empty() {
            return Err(DcsSchemaTemplateError::UnsupportedSource(
                "a table cell appearance carries attributes",
            ));
        }
        let items = appearance.element_children()?;
        if items.is_empty() {
            return Err(DcsSchemaTemplateError::UnsupportedSource(
                "an empty table cell appearance has no source spelling",
            ));
        }
        let mut storage_scopes = vec![
            vec![
                (String::new(), String::new()),
                ("xs".to_string(), XS.to_string()),
                ("xsi".to_string(), XSI.to_string()),
            ],
            vec![(String::new(), AREA_TEMPLATE.to_string())],
        ];
        let mut body = String::from("\r\n\t<appearance xmlns=\"");
        body.push_str(AREA_TEMPLATE);
        body.push_str("\" xsi:type=\"TableCellAppearance\">");
        let side_table = std::mem::replace(&mut self.side_table, false);
        source_scopes.push(appearance.declarations());
        let written = self.write_children(
            appearance,
            &items,
            2,
            1,
            source_scopes,
            &mut storage_scopes,
            &mut body,
        );
        source_scopes.pop();
        self.side_table = side_table;
        written?;
        body.push_str("\r\n\t</appearance>");
        if let Some(ordinal) = self
            .appearances
            .iter()
            .position(|existing| *existing == body)
        {
            return Ok(ordinal);
        }
        self.appearances.push(body);
        Ok(self.appearances.len() - 1)
    }

    #[allow(clippy::too_many_arguments)]
    fn write_type_run(
        &mut self,
        parent_local: &str,
        run: &[&Element],
        depth: usize,
        level: usize,
        source_scopes: &mut Scopes,
        storage_scopes: &mut Scopes,
        out: &mut String,
    ) -> Result<(), DcsSchemaTemplateError> {
        let mut members = Vec::with_capacity(run.len());
        for element in run {
            members.push(self.type_member(element, source_scopes)?);
        }
        // Storage writes the literal types first and the type ids after, by
        // uuid; the exporter merges them back. A run that merge would not
        // restore keeps its references spelled by name, which the exporter
        // leaves in place.
        let mut order = storage_order(&members);
        if !restores_source_order(&members, &order) {
            members =
                members
                    .into_iter()
                    .map(|member| match member {
                        TypeMember::Id {
                            element,
                            spelling:
                                DcsStorageTypeSpelling::Type(name)
                                | DcsStorageTypeSpelling::TypeSet(name),
                            ..
                        } => TypeMember::Literal {
                            element,
                            qname: name,
                            reference: true,
                        },
                        other => other,
                    })
                    .collect();
            order = storage_order(&members);
            if !restores_source_order(&members, &order) {
                return Err(DcsSchemaTemplateError::UnsupportedSource(
                    "a type list's order cannot be restored from any storage spelling",
                ));
            }
        }
        for index in order {
            out.push_str("\r\n");
            push_tabs(out, level + 1);
            match &members[index] {
                TypeMember::Literal { element, .. } => {
                    self.write_element(
                        element,
                        parent_local,
                        depth + 1,
                        level + 1,
                        source_scopes,
                        storage_scopes,
                        out,
                    )?;
                }
                TypeMember::Id { uuid, spelling, .. } => {
                    self.type_ids
                        .insert(uuid.to_ascii_lowercase(), spelling.clone());
                    let mut declarations = Declarations::new(depth + 1, storage_scopes, Vec::new());
                    let name = declarations.element_name(DATA_CORE, "TypeId");
                    out.push('<');
                    out.push_str(&name);
                    out.push_str(&declarations.render());
                    out.push('>');
                    out.push_str(uuid);
                    out.push_str("</");
                    out.push_str(&name);
                    out.push('>');
                }
            }
        }
        Ok(())
    }

    fn type_member<'e>(
        &mut self,
        element: &'e Element,
        source_scopes: &Scopes,
    ) -> Result<TypeMember<'e>, DcsSchemaTemplateError> {
        if !element.plain_attributes().is_empty() {
            return Err(DcsSchemaTemplateError::UnsupportedSource(
                "a type list member carries attributes",
            ));
        }
        let text = element
            .text()
            .ok_or(DcsSchemaTemplateError::UnsupportedSource(
                "a type list member has element content",
            ))?;
        let own = element.declarations();
        if element.local() == "TypeId" {
            if !own.is_empty() || text.trim() != text || text.is_empty() || text.contains('&') {
                return Err(DcsSchemaTemplateError::UnsupportedSource(
                    "a TypeId is outside its evidenced spelling",
                ));
            }
            return Ok(TypeMember::Id {
                element,
                uuid: text,
                spelling: DcsStorageTypeSpelling::Kept,
            });
        }
        let (prefix, local) = split_qname(text.trim());
        let uri = resolve_with(source_scopes, &own, prefix).unwrap_or_default();
        if uri == CURRENT_CONFIG && local.contains('&') && !self.types.allow_unresolved_type() {
            return Err(DcsSchemaTemplateError::Malformed(format!(
                "unresolved DCS type {local}"
            )));
        }
        if uri == CURRENT_CONFIG && !local.contains('&') {
            let resolved = if element.local() == "TypeSet" {
                REFERENCE_FAMILIES
                    .iter()
                    .find(|(family, _)| *family == local)
                    .map(|(_, uuid)| (*uuid).to_string())
                    .or_else(|| self.types.generated_type_id(local))
                    .map(|uuid| (uuid, DcsStorageTypeSpelling::TypeSet(local.to_string())))
            } else {
                self.types
                    .generated_type_id(local)
                    .map(|uuid| (uuid, DcsStorageTypeSpelling::Type(local.to_string())))
            };
            if let Some((uuid, spelling)) = resolved {
                return Ok(TypeMember::Id {
                    element,
                    uuid,
                    spelling,
                });
            }
            if !self.types.allow_unresolved_type() {
                if local.starts_with("DefinedType.") {
                    return Err(DcsSchemaTemplateError::Malformed(format!(
                        "cannot preserve DCS type {local}: the exporter retains its TypeId"
                    )));
                }
                return Err(DcsSchemaTemplateError::Malformed(format!(
                    "unresolved DCS type {local}"
                )));
            }
            return Ok(TypeMember::Literal {
                element,
                qname: local.to_string(),
                reference: true,
            });
        }
        let source_prefix = match uri {
            XS => "xs",
            DATA_CORE => "v8",
            DATA_UI => "v8ui",
            _ => "",
        };
        Ok(TypeMember::Literal {
            element,
            qname: if source_prefix.is_empty() {
                text.trim().to_string()
            } else {
                format!("{source_prefix}:{local}")
            },
            reference: false,
        })
    }
}

/// Storage's order of a type run: every literal in source order, then every
/// type id ascending by uuid.
fn storage_order(members: &[TypeMember<'_>]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..members.len())
        .filter(|index| matches!(members[*index], TypeMember::Literal { .. }))
        .collect();
    let mut ids: Vec<(String, usize)> = members
        .iter()
        .enumerate()
        .filter_map(|(index, member)| match member {
            TypeMember::Id { uuid, .. } => Some((uuid.to_ascii_lowercase(), index)),
            TypeMember::Literal { .. } => None,
        })
        .collect();
    ids.sort();
    order.extend(ids.into_iter().map(|(_, index)| index));
    order
}

/// Whether the exporter's merge of a run written in `order` yields the source
/// order (`0..members.len()`).
fn restores_source_order(members: &[TypeMember<'_>], order: &[usize]) -> bool {
    if members
        .iter()
        .all(|member| matches!(member, TypeMember::Literal { .. }))
    {
        return order.iter().copied().eq(0..members.len());
    }
    let keyed: Vec<TypeRunMember<'_>> = order
        .iter()
        .map(|index| match &members[*index] {
            TypeMember::Literal {
                qname, reference, ..
            } => {
                if *reference {
                    // A reference spelled by name sits in storage's literal
                    // group with no key of its own.
                    TypeRunMember::Builtin("")
                } else {
                    TypeRunMember::Builtin(qname.as_str())
                }
            }
            TypeMember::Id { uuid, spelling, .. } => match spelling {
                DcsStorageTypeSpelling::Type(_) => TypeRunMember::Reference(uuid.as_str()),
                DcsStorageTypeSpelling::TypeSet(_) => TypeRunMember::Family,
                DcsStorageTypeSpelling::Kept => TypeRunMember::Unevidenced,
            },
        })
        .collect();
    let Some(permutation) = evidenced_type_run_permutation(&keyed) else {
        return false;
    };
    permutation
        .iter()
        .map(|slot| order[*slot])
        .eq(0..members.len())
}

/// Whether `prefix` is one the element itself declares under a name the
/// platform spelled rather than generated (`style`, not `d7p1`).
///
/// A configuration style item the platform stored by uuid comes back from the
/// exporter under a prefix already in scope or under a generated one it
/// declares; a prefix the element itself spells by name can only have come
/// from storage holding the reference by name -- the platform does that in
/// the side table of an area template (`style:ВажнаяНадписьШрифт` in ERP УХ
/// `InformationRegisters/ДоступныеЗначенияЭлементовКонструктораВидовПродукцииИС`),
/// so such a reference stays the QName it is.
fn spelled_on_element(own: &[(String, String)], prefix: &str) -> bool {
    !is_generated_prefix(prefix) && own.iter().any(|(declared, _)| declared == prefix)
}

fn is_type_member(element: &Element, source_scopes: &Scopes) -> bool {
    matches!(element.local(), "Type" | "TypeSet" | "TypeId")
        && resolve_with(source_scopes, &element.declarations(), element.prefix()) == Some(DATA_CORE)
}

fn push_tabs(out: &mut String, count: usize) {
    for _ in 0..count {
        out.push('\t');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = "<DataCompositionSchema xmlns=\"http://v8.1c.ru/8.1/data-composition-system/schema\" xmlns:dcscom=\"http://v8.1c.ru/8.1/data-composition-system/common\" xmlns:dcscor=\"http://v8.1c.ru/8.1/data-composition-system/core\" xmlns:dcsset=\"http://v8.1c.ru/8.1/data-composition-system/settings\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">";
    const INLINE_SETTINGS: &str = "<dcsset:settings xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\" xmlns:web=\"http://v8.1c.ru/8.1/data/ui/colors/web\" xmlns:win=\"http://v8.1c.ru/8.1/data/ui/colors/windows\"";
    const VARIANT: [&str; 5] = [
        "\t<settingsVariant>",
        "\t\t<dcsset:name>Основной</dcsset:name>",
        "\t\t<dcsset:presentation xsi:type=\"xs:string\">Основной</dcsset:presentation>",
        "\t\t{inline}/>",
        "\t</settingsVariant>",
    ];

    fn source(children: &[&str]) -> Vec<u8> {
        let mut lines = vec![
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>".to_string(),
            ROOT.to_string(),
        ];
        lines.extend(
            children
                .iter()
                .map(|line| line.replace("{inline}", INLINE_SETTINGS)),
        );
        lines.push("</DataCompositionSchema>".to_string());
        lines.join("\r\n").into_bytes()
    }

    fn storage(children: &[&str]) -> String {
        let mut lines = vec![
            format!("{DOCUMENT_HEAD}{SCHEMA_FILE_OPEN}"),
            format!("\t<dataCompositionSchema xmlns=\"{SCHEMA}\">"),
        ];
        lines.extend(children.iter().map(|line| (*line).to_string()));
        lines.push("\t</dataCompositionSchema>".to_string());
        lines.push("</SchemaFile>".to_string());
        lines.join("\r\n")
    }

    const STORED_VARIANT: [&str; 4] = [
        "\t\t<settingsVariant>",
        "\t\t\t<name xmlns=\"http://v8.1c.ru/8.1/data-composition-system/settings\">Основной</name>",
        "\t\t\t<presentation xmlns=\"http://v8.1c.ru/8.1/data-composition-system/settings\" xsi:type=\"xs:string\">Основной</presentation>",
        "\t\t</settingsVariant>",
    ];

    fn no_types() -> impl Fn(&str) -> Option<String> {
        |_: &str| None
    }

    fn compile(source: &[u8], types: &dyn DcsStorageTypeResolver) -> DcsStorageDocuments {
        compile_dcs_schema_storage_documents(source, &BTreeMap::new(), types).unwrap()
    }

    fn primary(compiled: &DcsStorageDocuments) -> &str {
        std::str::from_utf8(compiled.documents().primary_schema_file()).unwrap()
    }

    #[test]
    fn declares_every_namespace_where_it_is_first_needed() {
        let mut children = vec![
            "\t<dataSet xsi:type=\"DataSetQuery\">",
            "\t\t<name>НаборДанных1</name>",
            "\t\t<field xsi:type=\"DataSetFieldField\">",
            "\t\t\t<dataPath>Сумма</dataPath>",
            "\t\t\t<field>Сумма</field>",
            "\t\t\t<title xsi:type=\"v8:LocalStringType\">",
            "\t\t\t\t<v8:item>",
            "\t\t\t\t\t<v8:lang>ru</v8:lang>",
            "\t\t\t\t\t<v8:content>Сумма</v8:content>",
            "\t\t\t\t</v8:item>",
            "\t\t\t</title>",
            "\t\t\t<role>",
            "\t\t\t\t<dcscom:dimension>true</dcscom:dimension>",
            "\t\t\t</role>",
            "\t\t\t<appearance>",
            "\t\t\t\t<dcscor:item xsi:type=\"dcsset:SettingsParameterValue\">",
            "\t\t\t\t\t<dcscor:parameter>Формат</dcscor:parameter>",
            "\t\t\t\t\t<dcscor:value xsi:type=\"xs:string\">ЧДЦ=2</dcscor:value>",
            "\t\t\t\t</dcscor:item>",
            "\t\t\t</appearance>",
            "\t\t</field>",
            "\t\t<query>ВЫБРАТЬ\r\n\t1 КАК Сумма</query>",
            "\t</dataSet>",
        ];
        children.extend(VARIANT);
        let compiled = compile(&source(&children), &no_types());
        let mut expected = vec![
            "\t\t<dataSet xsi:type=\"DataSetQuery\">",
            "\t\t\t<name>НаборДанных1</name>",
            "\t\t\t<field xsi:type=\"DataSetFieldField\">",
            "\t\t\t\t<dataPath>Сумма</dataPath>",
            "\t\t\t\t<field>Сумма</field>",
            "\t\t\t\t<title xmlns:d5p1=\"http://v8.1c.ru/8.1/data/core\" xsi:type=\"d5p1:LocalStringType\">",
            "\t\t\t\t\t<d5p1:item>",
            "\t\t\t\t\t\t<d5p1:lang>ru</d5p1:lang>",
            "\t\t\t\t\t\t<d5p1:content>Сумма</d5p1:content>",
            "\t\t\t\t\t</d5p1:item>",
            "\t\t\t\t</title>",
            "\t\t\t\t<role>",
            "\t\t\t\t\t<dimension xmlns=\"http://v8.1c.ru/8.1/data-composition-system/common\">true</dimension>",
            "\t\t\t\t</role>",
            "\t\t\t\t<appearance>",
            "\t\t\t\t\t<item xmlns=\"http://v8.1c.ru/8.1/data-composition-system/core\" xmlns:dcsset=\"http://v8.1c.ru/8.1/data-composition-system/settings\" xsi:type=\"dcsset:SettingsParameterValue\">",
            "\t\t\t\t\t\t<parameter>Формат</parameter>",
            "\t\t\t\t\t\t<value xsi:type=\"xs:string\">ЧДЦ=2</value>",
            "\t\t\t\t\t</item>",
            "\t\t\t\t</appearance>",
            "\t\t\t</field>",
            // Character data keeps its own line breaks and indentation.
            "\t\t\t<query>ВЫБРАТЬ\r\n\t1 КАК Сумма</query>",
            "\t\t</dataSet>",
        ];
        expected.extend(STORED_VARIANT);
        assert_eq!(primary(&compiled), storage(&expected));
        assert_eq!(
            compiled.documents().settings(),
            [format!(
                "{DOCUMENT_HEAD}<Settings xmlns=\"{SETTINGS}\" xmlns:dcscor=\"{DCS_CORE}\" xmlns:style=\"{STYLE}\" xmlns:sys=\"{FONTS_SYSTEM}\" xmlns:v8=\"{DATA_CORE}\" xmlns:v8ui=\"{DATA_UI}\" xmlns:web=\"{COLORS_WEB}\" xmlns:win=\"{COLORS_WINDOWS}\" xmlns:xs=\"{XS}\" xmlns:xsi=\"{XSI}\"/>"
            )
            .into_bytes()]
        );
        assert_eq!(
            compiled.documents().terminal_schema_file(),
            format!("{DOCUMENT_HEAD}{SCHEMA_FILE_OPEN}\r\n\t<dataCompositionSchema xmlns=\"{SCHEMA}\"/>\r\n</SchemaFile>")
                .as_bytes()
        );
    }

    #[test]
    fn writes_configuration_types_by_type_id_behind_the_literal_types() {
        let mut children = vec![
            "\t<parameter>",
            "\t\t<name>Счет</name>",
            "\t\t<valueType>",
            "\t\t\t<v8:Type>xs:string</v8:Type>",
            "\t\t\t<v8:Type xmlns:d4p1=\"http://v8.1c.ru/8.1/data/enterprise/current-config\">d4p1:CatalogRef.А</v8:Type>",
            "\t\t\t<v8:Type xmlns:d4p1=\"http://v8.1c.ru/8.1/data/enterprise/current-config\">d4p1:CatalogRef.Б</v8:Type>",
            "\t\t\t<v8:TypeSet xmlns:d4p1=\"http://v8.1c.ru/8.1/data/enterprise/current-config\">d4p1:DocumentRef</v8:TypeSet>",
            "\t\t\t<v8:StringQualifiers>",
            "\t\t\t\t<v8:Length>10</v8:Length>",
            "\t\t\t\t<v8:AllowedLength>Variable</v8:AllowedLength>",
            "\t\t\t</v8:StringQualifiers>",
            "\t\t</valueType>",
            "\t</parameter>",
        ];
        children.extend(VARIANT);
        let source = source(&children);
        let types = |name: &str| match name {
            "CatalogRef.А" => Some("aaaaaaaa-0000-4000-8000-000000000001".to_string()),
            "CatalogRef.Б" => Some("bbbbbbbb-0000-4000-8000-000000000002".to_string()),
            _ => None,
        };
        let compiled = compile(&source, &types);
        let mut expected = vec![
            "\t\t<parameter>",
            "\t\t\t<name>Счет</name>",
            "\t\t\t<valueType>",
            "\t\t\t\t<Type xmlns=\"http://v8.1c.ru/8.1/data/core\">xs:string</Type>",
            "\t\t\t\t<TypeId xmlns=\"http://v8.1c.ru/8.1/data/core\">38bfd075-3e63-4aaa-a93e-94521380d579</TypeId>",
            "\t\t\t\t<TypeId xmlns=\"http://v8.1c.ru/8.1/data/core\">aaaaaaaa-0000-4000-8000-000000000001</TypeId>",
            "\t\t\t\t<TypeId xmlns=\"http://v8.1c.ru/8.1/data/core\">bbbbbbbb-0000-4000-8000-000000000002</TypeId>",
            "\t\t\t\t<StringQualifiers xmlns=\"http://v8.1c.ru/8.1/data/core\">",
            "\t\t\t\t\t<Length>10</Length>",
            "\t\t\t\t\t<AllowedLength>Variable</AllowedLength>",
            "\t\t\t\t</StringQualifiers>",
            "\t\t\t</valueType>",
            "\t\t</parameter>",
        ];
        expected.extend(STORED_VARIANT);
        assert_eq!(primary(&compiled), storage(&expected));
        assert_eq!(
            compiled
                .type_ids()
                .get("aaaaaaaa-0000-4000-8000-000000000001"),
            Some(&DcsStorageTypeSpelling::Type("CatalogRef.А".to_string()))
        );
        assert_eq!(
            compiled
                .type_ids()
                .get("38bfd075-3e63-4aaa-a93e-94521380d579"),
            Some(&DcsStorageTypeSpelling::TypeSet("DocumentRef".to_string()))
        );

        // A type the configuration does not resolve stays spelled by name.
        let unresolved = compile(&source, &no_types());
        assert!(primary(&unresolved).contains(
            "<Type xmlns=\"http://v8.1c.ru/8.1/data/core\" xmlns:d5p1=\"http://v8.1c.ru/8.1/data/enterprise/current-config\">d5p1:CatalogRef.Б</Type>"
        ));
        assert!(
            !unresolved
                .type_ids()
                .contains_key("aaaaaaaa-0000-4000-8000-000000000001")
        );

        // References out of uuid order cannot come back from a TypeId run,
        // which the exporter orders by uuid, so such a run keeps them, and
        // the family beside them, spelled by name.
        let reordered = String::from_utf8(source.clone())
            .unwrap()
            .replacen("CatalogRef.А", "CatalogRef.Tmp", 1)
            .replacen("CatalogRef.Б", "CatalogRef.А", 1)
            .replacen("CatalogRef.Tmp", "CatalogRef.Б", 1);
        let kept_by_name = compile(reordered.as_bytes(), &types);
        let stored = primary(&kept_by_name);
        assert!(
            stored.find("d5p1:CatalogRef.Б</Type>").unwrap()
                < stored.find("d5p1:CatalogRef.А</Type>").unwrap()
        );
        assert!(stored.contains(
            "<TypeSet xmlns=\"http://v8.1c.ru/8.1/data/core\" xmlns:d5p1=\"http://v8.1c.ru/8.1/data/enterprise/current-config\">d5p1:DocumentRef</TypeSet>"
        ));
        assert!(!stored.contains("<TypeId"));
        assert!(kept_by_name.type_ids().is_empty());

        struct Bound<'a>(&'a dyn DcsStorageTypeResolver);
        impl DcsStorageTypeResolver for Bound<'_> {
            fn generated_type_id(&self, name: &str) -> Option<String> {
                self.0.generated_type_id(name)
            }

            fn allow_unresolved_type(&self) -> bool {
                false
            }
        }
        let bound = Bound(&types);
        assert_eq!(primary(&compile(&source, &bound)), storage(&expected));
        let error =
            compile_dcs_schema_storage_documents(reordered.as_bytes(), &BTreeMap::new(), &bound)
                .expect_err("a bound writer cannot fall back to type names");
        assert!(error.to_string().contains("CatalogRef.Б"));
    }

    #[test]
    fn moves_area_templates_to_the_terminal_document_and_shares_equal_appearances() {
        let cell = [
            "\t\t\t\t<dcsat:tableCell>",
            "\t\t\t\t\t<dcsat:item xsi:type=\"dcsat:Field\">",
            "\t\t\t\t\t\t<dcsat:value xsi:type=\"dcscor:Parameter\">П</dcsat:value>",
            "\t\t\t\t\t</dcsat:item>",
            "\t\t\t\t\t<dcsat:appearance>",
            "\t\t\t\t\t\t<dcscor:item>",
            "\t\t\t\t\t\t\t<dcscor:parameter>МинимальнаяШирина</dcscor:parameter>",
            "\t\t\t\t\t\t\t<dcscor:value xsi:type=\"xs:decimal\">2</dcscor:value>",
            "\t\t\t\t\t\t</dcscor:item>",
            "\t\t\t\t\t</dcsat:appearance>",
            "\t\t\t\t</dcsat:tableCell>",
        ];
        let mut children = vec![
            "\t<template>",
            "\t\t<name>Макет1</name>",
            "\t\t<template xmlns:dcsat=\"http://v8.1c.ru/8.1/data-composition-system/area-template\" xsi:type=\"dcsat:AreaTemplate\">",
            "\t\t\t<dcsat:item xsi:type=\"dcsat:TableRow\">",
        ];
        children.extend(cell);
        children.extend(cell);
        children.extend(["\t\t\t</dcsat:item>", "\t\t</template>", "\t</template>"]);
        children.extend(VARIANT);
        let compiled = compile(&source(&children), &no_types());
        assert_eq!(primary(&compiled), storage(&STORED_VARIANT));
        let stored_cell = [
            "\t\t\t\t\t<dcsat:tableCell>",
            "\t\t\t\t\t\t<dcsat:item xsi:type=\"dcsat:Field\">",
            "\t\t\t\t\t\t\t<dcsat:value xmlns:dcscor=\"http://v8.1c.ru/8.1/data-composition-system/core\" xsi:type=\"dcscor:Parameter\">П</dcsat:value>",
            "\t\t\t\t\t\t</dcsat:item>",
            "\t\t\t\t\t\t<dcsat:appIndex>0</dcsat:appIndex>",
            "\t\t\t\t\t</dcsat:tableCell>",
        ];
        let mut expected = vec![
            format!("{DOCUMENT_HEAD}{SCHEMA_FILE_OPEN}"),
            format!("\t<dataCompositionSchema xmlns=\"{SCHEMA}\">"),
            "\t\t<template>".to_string(),
            "\t\t\t<name>Макет1</name>".to_string(),
            "\t\t\t<template xmlns:dcsat=\"http://v8.1c.ru/8.1/data-composition-system/area-template\" xsi:type=\"dcsat:AreaTemplate\">".to_string(),
            "\t\t\t\t<dcsat:item xsi:type=\"dcsat:TableRow\">".to_string(),
        ];
        expected.extend(stored_cell.iter().map(|line| (*line).to_string()));
        expected.extend(stored_cell.iter().map(|line| (*line).to_string()));
        expected.extend(
            [
                "\t\t\t\t</dcsat:item>",
                "\t\t\t</template>",
                "\t\t</template>",
                "\t</dataCompositionSchema>",
                "\t<appearance xmlns=\"http://v8.1c.ru/8.1/data-composition-system/area-template\" xsi:type=\"TableCellAppearance\">",
                "\t\t<item xmlns=\"http://v8.1c.ru/8.1/data-composition-system/core\">",
                "\t\t\t<parameter>МинимальнаяШирина</parameter>",
                "\t\t\t<value xsi:type=\"xs:decimal\">2</value>",
                "\t\t</item>",
                "\t</appearance>",
                "</SchemaFile>",
            ]
            .iter()
            .map(|line| (*line).to_string()),
        );
        assert_eq!(
            std::str::from_utf8(compiled.documents().terminal_schema_file()).unwrap(),
            expected.join("\r\n")
        );
    }

    #[test]
    fn stores_a_configuration_style_item_by_uuid_and_a_platform_one_by_name() {
        let mut children = VARIANT[..3].to_vec();
        children.extend([
            "\t\t{inline}>",
            "\t\t\t<dcsset:conditionalAppearance>",
            "\t\t\t\t<dcsset:item>",
            "\t\t\t\t\t<dcsset:appearance>",
            "\t\t\t\t\t\t<dcscor:item xsi:type=\"dcsset:SettingsParameterValue\">",
            "\t\t\t\t\t\t\t<dcscor:parameter>ЦветТекста</dcscor:parameter>",
            "\t\t\t\t\t\t\t<dcscor:value xsi:type=\"v8ui:Color\">style:ЦветОсобогоТекста</dcscor:value>",
            "\t\t\t\t\t\t</dcscor:item>",
            "\t\t\t\t\t\t<dcscor:item xsi:type=\"dcsset:SettingsParameterValue\">",
            "\t\t\t\t\t\t\t<dcscor:parameter>ЦветФона</dcscor:parameter>",
            "\t\t\t\t\t\t\t<dcscor:value xsi:type=\"v8ui:Color\">style:ToolTipBackColor</dcscor:value>",
            "\t\t\t\t\t\t</dcscor:item>",
            "\t\t\t\t\t</dcsset:appearance>",
            "\t\t\t\t</dcsset:item>",
            "\t\t\t</dcsset:conditionalAppearance>",
            "\t\t</dcsset:settings>",
            "\t</settingsVariant>",
        ]);
        let mut style_items = BTreeMap::new();
        style_items.insert(
            "ЦветОсобогоТекста".to_string(),
            "0da019ca-1fc7-4aff-8998-3ddcccf10872".to_string(),
        );
        let compiled =
            compile_dcs_schema_storage_documents(&source(&children), &style_items, &no_types())
                .unwrap();
        let settings = std::str::from_utf8(&compiled.documents().settings()[0]).unwrap();
        assert!(settings.contains(
            "<dcscor:value xsi:type=\"v8ui:Color\">0:0da019ca-1fc7-4aff-8998-3ddcccf10872</dcscor:value>"
        ));
        assert!(settings.contains(
            "<dcscor:value xsi:type=\"v8ui:Color\">style:ToolTipBackColor</dcscor:value>"
        ));
        assert_eq!(
            compiled
                .style_items()
                .get("0da019ca-1fc7-4aff-8998-3ddcccf10872")
                .map(String::as_str),
            Some("ЦветОсобогоТекста")
        );
    }

    #[test]
    fn refuses_what_storage_cannot_carry() {
        let refused = |children: &[&str]| {
            matches!(
                compile_dcs_schema_storage_documents(
                    &source(children),
                    &BTreeMap::new(),
                    &no_types()
                ),
                Err(DcsSchemaTemplateError::UnsupportedSource(_))
            )
        };
        // No settingsVariant: nothing to frame a Settings document for.
        assert!(refused(&["\t<dataSource>", "\t</dataSource>"]));
        // A settingsVariant whose settings is not its last child.
        assert!(refused(&[
            "\t<settingsVariant>",
            "\t\t{inline}/>",
            "\t\t<dcsset:name>Основной</dcsset:name>",
            "\t</settingsVariant>",
        ]));
        // Markup the export never writes.
        let mut commented = vec!["\t<!-- note -->"];
        commented.extend(VARIANT);
        assert!(refused(&commented));
        // A table cell appearance ahead of the cell's content cannot be
        // spelled by an ordinal at the end of the cell.
        let mut misplaced = vec![
            "\t<template>",
            "\t\t<name>М</name>",
            "\t\t<template xmlns:dcsat=\"http://v8.1c.ru/8.1/data-composition-system/area-template\" xsi:type=\"dcsat:AreaTemplate\">",
            "\t\t\t<dcsat:item xsi:type=\"dcsat:TableRow\">",
            "\t\t\t\t<dcsat:tableCell>",
            "\t\t\t\t\t<dcsat:appearance>",
            "\t\t\t\t\t\t<dcscor:item>",
            "\t\t\t\t\t\t\t<dcscor:parameter>Ширина</dcscor:parameter>",
            "\t\t\t\t\t\t\t<dcscor:value xsi:type=\"xs:decimal\">2</dcscor:value>",
            "\t\t\t\t\t\t</dcscor:item>",
            "\t\t\t\t\t</dcsat:appearance>",
            "\t\t\t\t\t<dcsat:item xsi:type=\"dcsat:Field\">",
            "\t\t\t\t\t\t<dcsat:value xsi:type=\"dcscor:Parameter\">П</dcsat:value>",
            "\t\t\t\t\t</dcsat:item>",
            "\t\t\t\t</dcsat:tableCell>",
            "\t\t\t</dcsat:item>",
            "\t\t</template>",
            "\t</template>",
        ];
        misplaced.extend(VARIANT);
        assert!(refused(&misplaced));
    }
}
