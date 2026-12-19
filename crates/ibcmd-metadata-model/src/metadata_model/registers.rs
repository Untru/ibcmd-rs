//! Register descriptors use the schema-driven IR. The unrelated journal,
//! sequence and numerator retain their dedicated layouts here.

use anyhow::{Context, Result, anyhow, ensure};

#[path = "registers_export.rs"]
pub(crate) mod export;
pub use export::matches_native_information_register_projection;
#[path = "registers_parts.rs"]
pub mod parts;

use self::parts::{
    StandardAttributes, code, collection, command, generated, item, md_ref_list, owned_uuids,
    reference,
};
use super::attribute;
use super::brace::Brace;
use super::xml::Element;
use super::{DescriptorContext, ObjectXml, localized, md_base};
use ibcmd_restructure::brace_list;

pub fn compile(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<Brace> {
    if let Some(spec) = ibcmd_ir::register_codec::register_spec(object.kind) {
        return super::ir_codec::compile_row_from_object(
            super::ir_codec::IrCodec::Db(spec.kind),
            object,
            context,
        );
    }
    match object.kind {
        ibcmd_schema::metadata_kind::RECALCULATION_KIND => {
            super::ir_codec::compile_row_from_object(
                super::ir_codec::IrCodec::Db(ibcmd_format_schema::ObjectKind::Recalculation),
                object,
                context,
            )
        }
        "DocumentJournal" => DocumentJournal::from_xml(object, context)?.to_brace(),
        "Sequence" => Sequence::from_xml(object, context)?.to_brace(),
        "DocumentNumerator" => DocumentNumerator::from_xml(object)?.to_brace(),
        _ => Err(super::not_yet(object)),
    }
}

// ---------------------------------------------------------------------------
// Code tables.

pub const INFORMATION_REGISTER_GENERATED_TYPES: &[&str] = &[
    "Record",
    "Manager",
    "Selection",
    "List",
    "RecordSet",
    "RecordKey",
    "RecordManager",
];

const DATA_LOCK_CONTROL_MODE: &[(&str, i64)] =
    &[("Automatic", 0), ("Managed", 1), ("AutomaticAndManaged", 2)];
const INDEXING: &[(&str, i64)] = &[
    ("DontIndex", 0),
    ("Index", 1),
    ("IndexWithAdditionalOrder", 2),
];
const INFORMATION_REGISTER_PERIODICITY: &[(&str, i64)] =
    ibcmd_schema::information_register_policy::PERIODICITY;
const WRITE_MODE: &[(&str, i64)] = ibcmd_schema::information_register_policy::WRITE_MODE;
const MOVE_BOUNDARY_ON_POSTING: &[(&str, i64)] = &[("Move", 0), ("DontMove", 1)];
const NUMBER_TYPE: &[(&str, i64)] = &[("Number", 0), ("String", 1)];
const NUMBER_ALLOWED_LENGTH: &[(&str, i64)] = &[("Fixed", 0), ("Variable", 1)];
const NUMBER_PERIODICITY: &[(&str, i64)] = &[
    ("Nonperiodical", 0),
    ("Year", 1),
    ("Quarter", 2),
    ("Month", 3),
    ("Day", 4),
];

// Collection class ids, in the order the rows keep them (sorted).
const TEMPLATES: &str = "3daea016-69b7-4ed4-9453-127911372fe6";

use ibcmd_format_schema::basic_db_object::DbCollectionKind;
use ibcmd_format_schema::information_register::{
    INFORMATION_REGISTER_ATTRIBUTE_CLASS as IR_ATTRIBUTES,
    INFORMATION_REGISTER_DIMENSION_CLASS as IR_DIMENSIONS,
    INFORMATION_REGISTER_RESOURCE_CLASS as IR_RESOURCES,
};

const JOURNAL_COLUMNS: &str = "5aee69df-0513-4c6c-9815-103102471712";
const JOURNAL_COMMANDS: &str = "a49a35ce-120a-4c80-8eea-b0618479cd70";
const JOURNAL_FORMS: &str = "ec81ad10-ca07-11d5-b9a5-0050bae0a95d";

const SEQUENCE_DIMENSIONS: &str = "437488c0-35e2-11d6-a3c7-0050bae0a776";

pub(crate) fn owned_command_collection(kind: &str) -> Option<&'static str> {
    match kind {
        ibcmd_schema::metadata_storage_facts::INFORMATION_REGISTER_KIND => {
            ibcmd_format_schema::information_register::COLLECTIONS
                .iter()
                .find_map(|c| {
                    matches!(c.kind, DbCollectionKind::Commands { .. }).then_some(c.class_uuid)
                })
        }
        ibcmd_schema::metadata_kind::DOCUMENT_JOURNAL_KIND => Some(JOURNAL_COMMANDS),
        _ => None,
    }
}

/// The complete journal's top-level collection order belongs to its own
/// descriptor schema (not the generic reference-owner layout). Return
/// only its separately stored Form identities after binding every class.
pub fn journal_initial_forms(
    row: &Brace,
) -> Result<Option<ibcmd_restructure::descriptor::InitialForms>> {
    let [version, owner, count, groups @ ..] =
        row.as_list().context("journal descriptor envelope")?
    else {
        anyhow::bail!("journal descriptor envelope differs");
    };
    let classes = [TEMPLATES, JOURNAL_COLUMNS, JOURNAL_COMMANDS, JOURNAL_FORMS];
    ensure!(
        version.as_atom() == Some("1")
            && owner.as_list().is_some()
            && count
                .as_atom()
                .and_then(|value| value.parse::<usize>().ok())
                == Some(classes.len())
            && groups.len() == classes.len(),
        "journal collection census differs"
    );
    let mut identities = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for (group, expected) in groups.iter().zip(classes) {
        let [class, count, members @ ..] =
            group.as_list().context("journal collection envelope")?
        else {
            anyhow::bail!("journal collection envelope differs");
        };
        ensure!(
            class.as_atom() == Some(expected)
                && count
                    .as_atom()
                    .and_then(|value| value.parse::<usize>().ok())
                    == Some(members.len()),
            "journal declaring class/count differs"
        );
        if expected == JOURNAL_FORMS {
            for member in members {
                let id = member
                    .as_atom()
                    .context("journal Form identity is not an atom")?;
                let parsed = uuid::Uuid::parse_str(id)?;
                ensure!(
                    !parsed.is_nil() && parsed.to_string() == id && seen.insert(id),
                    "invalid or duplicate journal Form identity"
                );
                identities.push(id.to_owned());
            }
        }
    }
    Ok(
        (!identities.is_empty()).then_some(ibcmd_restructure::descriptor::InitialForms {
            class: JOURNAL_FORMS,
            ids: identities,
        }),
    )
}

/// Existing canonical collection classes for body-owning register families.
pub(crate) fn owned_body_classes(kind: &str) -> Option<Vec<(&'static str, &'static str)>> {
    if kind == ibcmd_schema::metadata_kind::DOCUMENT_JOURNAL_KIND {
        return Some(vec![
            (JOURNAL_FORMS, "Form"),
            (TEMPLATES, "Template"),
            (JOURNAL_COMMANDS, "Command"),
        ]);
    }
    let spec = ibcmd_ir::register_codec::register_spec(kind)?;
    let mut classes = Vec::new();
    for tag in ["Form", "Template", "Command", "Recalculation"] {
        if tag == ibcmd_schema::metadata_kind::COMMAND_KIND
            && owned_command_collection(kind).is_none()
        {
            continue;
        }
        if let Some(c) = spec.collections.iter().find(|c| c.xml_tag == tag) {
            classes.push((c.class_uuid, c.xml_tag));
        }
    }
    Some(classes)
}

// ---------------------------------------------------------------------------
// Standard attribute markers by kind.

fn marker(code: i64) -> Brace {
    brace_list![Brace::num(code)]
}

fn document_journal_marker(name: &str) -> Option<Brace> {
    Some(marker(match name {
        "Type" => -60003,
        "Ref" => -101,
        "Date" => -100,
        "Posted" => -7,
        "DeletionMark" => -4,
        "Number" => -2,
        _ => return None,
    }))
}

// ---------------------------------------------------------------------------
// Attribute-like children: the shared body and the register wrappers.

/// One `<Dimension>`, `<Resource>`, `<Attribute>` or `<Column>` child.
struct Field<'a> {
    properties: &'a Element,
    uuid: String,
}

impl<'a> Field<'a> {
    fn new(element: &'a Element) -> Result<Self> {
        let properties = element
            .child("Properties")
            .ok_or_else(|| anyhow!("<{}> has no <Properties>", element.name))?;
        Ok(Self {
            properties,
            uuid: element
                .attr("uuid")
                .unwrap_or_default()
                .to_ascii_lowercase(),
        })
    }
    fn text(&self, name: &str) -> &'a str {
        self.properties.child_text(name).unwrap_or_default().trim()
    }
    fn code(&self, name: &str, table: &[(&str, i64)]) -> Result<Brace> {
        if crate::metadata_model::absent_on_adopted(self.properties, name) {
            return table
                .first()
                .map(|(_, v)| Brace::num(*v))
                .ok_or_else(|| anyhow!("empty code table for {name}"));
        }
        code(name, self.text(name), table)
    }
    fn typed_header(&self, context: &DescriptorContext) -> Result<Brace> {
        attribute::typed_header(&self.uuid, self.properties, context)
    }
}

fn fields<'a>(object: &ObjectXml<'a>, tag: &'a str) -> Result<Vec<Field<'a>>> {
    match object.child_objects() {
        Some(children) => children.children_named(tag).map(Field::new).collect(),
        None => Ok(Vec::new()),
    }
}

fn wrap(items: Vec<Brace>) -> Brace {
    item(Brace::List(items))
}

fn commands(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<Vec<Brace>> {
    let Some(children) = object.child_objects() else {
        return Ok(Vec::new());
    };
    children
        .children_named("Command")
        .map(|element| command(element, context))
        .collect()
}

/// Property readers of a top-level object.
struct Props<'o, 'a> {
    object: &'o ObjectXml<'a>,
    properties: &'a Element,
}

impl<'o, 'a> Props<'o, 'a> {
    fn new(object: &'o ObjectXml<'a>) -> Result<Self> {
        Ok(Self {
            object,
            properties: object.properties()?,
        })
    }
    fn flag(&self, name: &str) -> Result<Brace> {
        if crate::metadata_model::absent_on_adopted(self.properties, name) {
            return Ok(Brace::flag(false));
        }
        Ok(Brace::flag(self.object.prop_bool(name)?))
    }
    fn code(&self, name: &str, table: &[(&str, i64)]) -> Result<Brace> {
        if crate::metadata_model::absent_on_adopted(self.properties, name) {
            return table
                .first()
                .map(|(_, v)| Brace::num(*v))
                .ok_or_else(|| anyhow!("empty code table for {name}"));
        }
        code(name, self.object.prop_text(name)?.trim(), table)
    }
    fn number(&self, name: &str) -> Result<i64> {
        if crate::metadata_model::absent_on_adopted(self.properties, name) {
            return Ok(0);
        }
        self.object
            .prop_text(name)?
            .trim()
            .parse::<i64>()
            .map_err(|error| anyhow!("bad <{name}>: {error}"))
    }
    fn reference(&self, context: &DescriptorContext, name: &str) -> Result<Brace> {
        reference(context, self.properties.child_text(name))
    }
    fn localized(&self, name: &str) -> Brace {
        localized(self.properties.child(name))
    }
    fn header(&self) -> Brace {
        md_base(&self.object.uuid, self.properties)
    }
}

// ---------------------------------------------------------------------------
// DocumentJournal.

struct DocumentJournal {
    list: Vec<Brace>,
    manager: Vec<Brace>,
    selection: Vec<Brace>,
    header: Brace,
    default_form: Brace,
    use_standard_commands: Brace,
    registered_documents: Brace,
    include_help_in_contents: Brace,
    standard_attributes: Brace,
    auxiliary_form: Brace,
    presentations: [Brace; 3],
    templates: Vec<Brace>,
    columns: Vec<Brace>,
    commands: Vec<Brace>,
    forms: Vec<Brace>,
}

impl DocumentJournal {
    fn from_xml(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<Self> {
        let props = Props::new(object)?;
        let mut columns = Vec::new();
        for field in fields(object, "Column")? {
            columns.push(wrap(vec![
                Brace::num(4),
                md_base(&field.uuid, field.properties),
                md_ref_list(context, field.properties.child("References"))?,
                field.code("Indexing", INDEXING)?,
            ]));
        }
        Ok(Self {
            list: generated(object, &["List"])?,
            manager: generated(object, &["Manager"])?,
            selection: generated(object, &["Selection"])?,
            header: props.header(),
            default_form: props.reference(context, "DefaultForm")?,
            use_standard_commands: props.flag("UseStandardCommands")?,
            registered_documents: md_ref_list(
                context,
                props.properties.child("RegisteredDocuments"),
            )?,
            include_help_in_contents: props.flag("IncludeHelpInContents")?,
            standard_attributes: StandardAttributes::from_xml(
                object,
                context,
                document_journal_marker,
            )?
            .to_brace(),
            auxiliary_form: props.reference(context, "AuxiliaryForm")?,
            presentations: [
                props.localized("ListPresentation"),
                props.localized("ExtendedListPresentation"),
                props.localized("Explanation"),
            ],
            templates: owned_uuids(object, context, "Template")?,
            columns,
            commands: commands(object, context)?,
            forms: owned_uuids(object, context, "Form")?,
        })
    }

    /// `{1,{26,<List pair>,{0,<md base>},DefaultForm,UseStandardCommands,
    /// RegisteredDocuments,IncludeHelpInContents,<Manager pair>,
    /// <Selection pair>,<standard attributes>,AuxiliaryForm,
    /// ListPresentation,ExtendedListPresentation,Explanation},4,templates,
    /// columns,commands,forms}`; a column is `{4,<md base>,References,
    /// Indexing}`.
    #[allow(clippy::wrong_self_convention)]
    fn to_brace(self) -> Result<Brace> {
        let mut fields = vec![Brace::num(26)];
        fields.extend(self.list);
        fields.push(brace_list![Brace::num(0), self.header]);
        fields.extend([
            self.default_form,
            self.use_standard_commands,
            self.registered_documents,
            self.include_help_in_contents,
        ]);
        fields.extend(self.manager);
        fields.extend(self.selection);
        fields.push(self.standard_attributes);
        fields.push(self.auxiliary_form);
        fields.extend(self.presentations);
        Ok(brace_list![
            Brace::num(1),
            Brace::List(fields),
            Brace::num(4),
            collection(TEMPLATES, self.templates),
            collection(JOURNAL_COLUMNS, self.columns),
            collection(JOURNAL_COMMANDS, self.commands),
            collection(JOURNAL_FORMS, self.forms),
        ])
    }
}

// ---------------------------------------------------------------------------
// Sequence.

struct Sequence {
    generated: Vec<Brace>,
    header: Brace,
    documents: Brace,
    register_records: Brace,
    move_boundary_on_posting: Brace,
    data_lock_control_mode: Brace,
    dimensions: Vec<Brace>,
}

impl Sequence {
    fn from_xml(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<Self> {
        let props = Props::new(object)?;
        let mut dimensions = Vec::new();
        for field in fields(object, "Dimension")? {
            dimensions.push(wrap(vec![
                Brace::num(0),
                field.typed_header(context)?,
                md_ref_list(context, field.properties.child("DocumentMap"))?,
                md_ref_list(context, field.properties.child("RegisterRecordsMap"))?,
            ]));
        }
        Ok(Self {
            generated: generated(object, &["Record", "Manager", "RecordSet"])?,
            header: props.header(),
            documents: md_ref_list(context, props.properties.child("Documents"))?,
            register_records: md_ref_list(context, props.properties.child("RegisterRecords"))?,
            move_boundary_on_posting: props
                .code("MoveBoundaryOnPosting", MOVE_BOUNDARY_ON_POSTING)?,
            data_lock_control_mode: props.code("DataLockControlMode", DATA_LOCK_CONTROL_MODE)?,
            dimensions,
        })
    }

    /// `{1,{6,<3 generated pairs>,{0,<md base>},Documents,RegisterRecords,
    /// MoveBoundaryOnPosting,DataLockControlMode},1,dimensions}`; a dimension
    /// is `{0,{2,<md base>,<type>},DocumentMap,RegisterRecordsMap}`.
    #[allow(clippy::wrong_self_convention)]
    fn to_brace(self) -> Result<Brace> {
        let mut fields = vec![Brace::num(6)];
        fields.extend(self.generated);
        fields.push(brace_list![Brace::num(0), self.header]);
        fields.extend([
            self.documents,
            self.register_records,
            self.move_boundary_on_posting,
            self.data_lock_control_mode,
        ]);
        Ok(brace_list![
            Brace::num(1),
            Brace::List(fields),
            Brace::num(1),
            collection(SEQUENCE_DIMENSIONS, self.dimensions),
        ])
    }
}

// ---------------------------------------------------------------------------
// DocumentNumerator.

struct DocumentNumerator {
    header: Brace,
    number_type: Brace,
    number_length: i64,
    number_periodicity: Brace,
    check_unique: Brace,
    number_allowed_length: Brace,
}

impl DocumentNumerator {
    fn from_xml(object: &ObjectXml<'_>) -> Result<Self> {
        let props = Props::new(object)?;
        Ok(Self {
            header: props.header(),
            number_type: props.code("NumberType", NUMBER_TYPE)?,
            number_length: props.number("NumberLength")?,
            number_periodicity: props.code("NumberPeriodicity", NUMBER_PERIODICITY)?,
            check_unique: props.flag("CheckUnique")?,
            number_allowed_length: props.code("NumberAllowedLength", NUMBER_ALLOWED_LENGTH)?,
        })
    }

    /// `{1,{3,<md base>,NumberType,NumberLength,NumberPeriodicity,
    /// CheckUnique,NumberAllowedLength},0}`
    #[allow(clippy::wrong_self_convention)]
    fn to_brace(self) -> Result<Brace> {
        Ok(brace_list![
            Brace::num(1),
            brace_list![
                Brace::num(3),
                self.header,
                self.number_type,
                Brace::num(self.number_length),
                self.number_periodicity,
                self.check_unique,
                self.number_allowed_length,
            ],
            Brace::num(0),
        ])
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::parts::StandardAttributes;
    use super::*;
    use crate::metadata_model::brace::serialize;
    use crate::metadata_model::index::ConfigIndex;
    use crate::metadata_model::xml::MetadataXml;
    use ibcmd_metadata_blob::MetadataSourceContext;

    const NAMESPACES: &str = r#"xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance""#;

    fn context(compatibility: &str) -> DescriptorContext {
        let index = ConfigIndex {
            compatibility_mode: Some(compatibility.to_string()),
            ..ConfigIndex::default()
        };
        DescriptorContext {
            root: PathBuf::new(),
            index,
            source: MetadataSourceContext::new(PathBuf::new()),
            version: "2.20".to_string(),
        }
    }

    fn object<'a>(doc: &'a MetadataXml, kind: &'a str) -> ObjectXml<'a> {
        let element = doc.object().unwrap();
        ObjectXml {
            element,
            kind,
            uuid: element.attr("uuid").unwrap().to_ascii_lowercase(),
            name: element
                .path(&["Properties", "Name"])
                .map(|name| name.text.clone())
                .unwrap_or_default(),
            path: Path::new("test.xml"),
        }
    }

    #[test]
    fn numerator_matches_the_stored_row() {
        let xml = format!(
            r#"<MetaDataObject {NAMESPACES} version="2.20"><DocumentNumerator uuid="5c85fe94-66e5-42be-852a-9c90f6242257"><Properties><Name>СчетаФактурыВыданные</Name><Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>Счета-фактуры выданные</v8:content></v8:item><v8:item><v8:lang>en</v8:lang><v8:content>Issued tax invoices</v8:content></v8:item></Synonym><Comment/><NumberType>String</NumberType><NumberLength>12</NumberLength><NumberAllowedLength>Fixed</NumberAllowedLength><NumberPeriodicity>Year</NumberPeriodicity><CheckUnique>false</CheckUnique></Properties></DocumentNumerator></MetaDataObject>"#
        );
        let doc = MetadataXml::parse(xml.as_bytes()).unwrap();
        let tree = compile(
            &object(&doc, "DocumentNumerator"),
            &context("Version8_3_27"),
        )
        .unwrap();
        assert_eq!(
            serialize(&tree),
            "{1,\r\n{3,\r\n{3,\r\n{1,0,5c85fe94-66e5-42be-852a-9c90f6242257},\"СчетаФактурыВыданные\",\r\n{2,\"ru\",\"Счета-фактуры выданные\",\"en\",\"Issued tax invoices\"},\"\",0,0,00000000-0000-0000-0000-000000000000,0},1,12,1,0,0},0}"
        );
    }

    #[test]
    fn standard_attribute_bag_follows_the_compatibility_mode() {
        let xml = format!(
            r#"<MetaDataObject {NAMESPACES} version="2.20"><InformationRegister uuid="9706f479-a13c-4fed-b046-9fa602b3a01e"><Properties><Name>R</Name><StandardAttributes><xr:StandardAttribute name="Period"><xr:LinkByType/><xr:FillChecking>ShowError</xr:FillChecking><xr:MultiLine>false</xr:MultiLine><xr:FillFromFillingValue>false</xr:FillFromFillingValue><xr:CreateOnInput>Auto</xr:CreateOnInput><xr:TypeReductionMode>TransformValues</xr:TypeReductionMode><xr:MaxValue xsi:nil="true"/><xr:ToolTip><v8:item><v8:lang>ru</v8:lang><v8:content>Дата</v8:content></v8:item></xr:ToolTip><xr:ExtendedEdit>false</xr:ExtendedEdit><xr:Format/><xr:ChoiceForm/><xr:QuickChoice>Auto</xr:QuickChoice><xr:ChoiceHistoryOnInput>Auto</xr:ChoiceHistoryOnInput><xr:EditFormat/><xr:PasswordMode>false</xr:PasswordMode><xr:DataHistory>Use</xr:DataHistory><xr:MarkNegatives>false</xr:MarkNegatives><xr:MinValue xsi:nil="true"/><xr:Synonym/><xr:Comment/><xr:FullTextSearch>Use</xr:FullTextSearch><xr:ChoiceParameterLinks/><xr:FillValue xsi:nil="true"/><xr:Mask/><xr:ChoiceParameters/></xr:StandardAttribute></StandardAttributes></Properties></InformationRegister></MetaDataObject>"#
        );
        let doc = MetadataXml::parse(xml.as_bytes()).unwrap();
        let object = object(&doc, "InformationRegister");
        for (mode, header, keys) in [("Version8_3_24", "13", "24"), ("Version8_3_27", "14", "25")] {
            let tree = StandardAttributes::from_xml(&object, &context(mode), |name| {
                ibcmd_format_schema::information_register::STANDARD_ATTRIBUTES
                    .iter()
                    .find_map(|(n, v)| (*n == name).then(|| marker(*v)))
            })
            .unwrap()
            .to_brace();
            // {1,{1,1,{-2},510405d3-...,<bag>}}
            assert_eq!(tree.at(&[1, 2]), Some(&brace_list![Brace::num(-2)]));
            let bag = tree.at(&[1, 4]).unwrap();
            assert_eq!(bag.at(&[0]).and_then(Brace::as_atom), Some(header));
            assert_eq!(bag.at(&[1]).and_then(Brace::as_atom), Some(keys));
            let items = bag.as_list().unwrap();
            let tool_tip = items
                .iter()
                .position(|item| item.as_atom() == Some("4690ff70-e3fa-4914-9127-6a9acc5fc949"))
                .unwrap();
            assert_eq!(
                items[tool_tip + 1],
                brace_list![
                    Brace::str("#"),
                    Brace::atom("87024738-fc2a-4436-ada1-df79d395c424"),
                    brace_list![Brace::num(1), Brace::str("ru"), Brace::str("Дата")],
                ]
            );
        }
    }

    #[test]
    fn shortcuts_sum_the_modifiers() {
        use super::parts::shortcut;
        assert_eq!(serialize(&shortcut("Ctrl+Shift+S").unwrap()), "{0,83,12}");
        assert_eq!(serialize(&shortcut("F5").unwrap()), "{0,116,0}");
        assert_eq!(serialize(&shortcut("").unwrap()), "{0,0,0}");
        assert!(shortcut("Ctrl+Space").is_err());
    }

    fn storage_resource_case(
        platform: &str,
        version: &str,
    ) -> (Brace, crate::metadata_model::export::ExportContext) {
        use crate::metadata_model::export::{ExportContext, NameIndex};
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/1c-fixtures/coverage")
            .join(platform)
            .join("corpus-defined-type-resource/native");
        let path = root.join("InformationRegisters/CovDefinedResourceTemplate.xml");
        let source = std::fs::read(&path).unwrap();
        let descriptor = DescriptorContext::new(&root, version).unwrap();
        let row = crate::metadata_model::compile_descriptor(
            "InformationRegister",
            &path,
            &source,
            &descriptor,
        )
        .unwrap();
        let context = ExportContext {
            names: NameIndex::from_config_index(&descriptor.index),
            version: version.to_owned(),
            compat: crate::metadata_model::objects::parts::compatibility(&descriptor),
        };
        (
            crate::metadata_model::brace::parse_row(&row).unwrap(),
            context,
        )
    }

    fn first_resource(row: &mut Brace) -> &mut Vec<Brace> {
        first_field(row, IR_RESOURCES)
    }

    fn first_field<'a>(row: &'a mut Brace, class: &str) -> &'a mut Vec<Brace> {
        let collection = row
            .as_list_mut()
            .unwrap()
            .iter_mut()
            .find(|node| node.at(&[0]).and_then(Brace::as_atom) == Some(class))
            .unwrap()
            .as_list_mut()
            .unwrap();
        collection[2].as_list_mut().unwrap()[0]
            .as_list_mut()
            .unwrap()
    }

    #[test]
    fn information_register_resource_compiles_native_binary_storage_location() {
        for (platform, version) in [("8.3.27.2214", "2.20"), ("8.5.1.1150", "2.21")] {
            let (mut row, _) = storage_resource_case(platform, version);
            // The pinned platform-proven ValueStorage resource stores DontUse
            // in its wrapper, independently of the common attribute body.
            assert_eq!(first_resource(&mut row)[5], Brace::num(1), "{platform}");
        }
    }

    #[test]
    fn information_register_resource_exports_native_binary_storage_location() {
        for (platform, version) in [("8.3.27.2214", "2.20"), ("8.5.1.1150", "2.21")] {
            let (mut row, context) = storage_resource_case(platform, version);
            // Keep the native wrapper value even while testing a compiler
            // that does not yet preserve it, so the reader fails independently.
            first_resource(&mut row)[5] = Brace::num(1);
            let exported = super::export::decode("InformationRegister", &row, &context).unwrap();
            let properties = exported
                .path(&["ChildObjects", "Resource", "Properties"])
                .unwrap();
            assert_eq!(
                properties.child_text("BinaryDataStorageLocationUse"),
                Some("DontUse"),
                "{platform}"
            );
            assert_eq!(
                properties.children.last().unwrap().name,
                "BinaryDataStorageLocationUse"
            );

            first_resource(&mut row)[5] = Brace::num(0);
            let absent = super::export::decode("InformationRegister", &row, &context).unwrap();
            assert!(
                absent
                    .path(&[
                        "ChildObjects",
                        "Resource",
                        "Properties",
                        "BinaryDataStorageLocationUse"
                    ])
                    .is_none()
            );

            first_resource(&mut row)[5] = Brace::num(2);
            assert!(super::export::decode("InformationRegister", &row, &context).is_err());
        }
    }

    #[test]
    fn information_register_attribute_preserves_the_shared_storage_tail() {
        for (platform, version) in [("8.3.27.2214", "2.20"), ("8.5.1.1150", "2.21")] {
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/1c-fixtures/coverage")
                .join(platform)
                .join("corpus-defined-type-resource/native");
            let path = root.join("InformationRegisters/CovDefinedResourceTemplate.xml");
            let mut document = MetadataXml::parse(&std::fs::read(path).unwrap()).unwrap();
            let children = document.root.children[0]
                .children
                .iter_mut()
                .find(|node| node.name == "ChildObjects")
                .unwrap();
            // Synthetic Attribute witness: reuse the native ValueStorage
            // field body in the Attribute's existing shared-tail profile.
            // No fresh native Attribute measurement is claimed.
            children.children.retain(|node| node.name != "Attribute");
            children
                .children
                .iter_mut()
                .find(|node| node.name == "Resource")
                .unwrap()
                .name = "Attribute".to_owned();
            let descriptor = DescriptorContext::new(&root, version).unwrap();
            let mut row = compile(&object(&document, "InformationRegister"), &descriptor).unwrap();
            let field = first_field(&mut row, IR_ATTRIBUTES);
            assert_eq!(field[0], Brace::num(5));
            assert_eq!(field[5], Brace::num(1));
            let context = crate::metadata_model::export::ExportContext {
                names: crate::metadata_model::export::NameIndex::from_config_index(
                    &descriptor.index,
                ),
                version: version.to_owned(),
                compat: crate::metadata_model::objects::parts::compatibility(&descriptor),
            };
            let exported = super::export::decode("InformationRegister", &row, &context).unwrap();
            assert_eq!(
                exported
                    .path(&["ChildObjects", "Attribute", "Properties"])
                    .unwrap()
                    .child_text("BinaryDataStorageLocationUse"),
                Some("DontUse")
            );
            first_field(&mut row, IR_ATTRIBUTES)[5] = Brace::num(0);
            let absent = super::export::decode("InformationRegister", &row, &context).unwrap();
            assert!(
                absent
                    .path(&[
                        "ChildObjects",
                        "Attribute",
                        "Properties",
                        "BinaryDataStorageLocationUse"
                    ])
                    .is_none()
            );
        }
    }
}
