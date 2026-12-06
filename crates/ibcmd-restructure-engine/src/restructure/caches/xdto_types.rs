//! `ea13a2c9-0c2f-40fa-b855-710387e3271d.si`: the XDTO model, for a new catalog and a new tabular section.
//!
//! The envelope is the one of [`crate::restructure::xdto`] (`{2,1,{{#base64:...}}}`, 64 characters a
//! line, `CR CR LF`); this module adds the *types* of a new object to the model XML. The XML is
//! generated in the metadata order, so a type stands where the root lists its object:
//!
//! - a **catalog** `X` adds `<valueType name="CatalogRef.X" base="d3p1:AnyDBRef"/>` after the one of the
//!   catalog the root lists before it, and a block after the block of that catalog (its tabular
//!   sections' row types, then `CatalogObject.X`);
//! - a **tabular section** `T` of catalog `X` adds `CatalogTabularSectionRow.X.T` after the row types
//!   of the sections before it (right before `CatalogObject.X` when it is the last) and the
//!   property `T` to `CatalogObject.X` after the property of the section before it (after the last
//!   property when it is the first).
//!
//! The standard properties of `CatalogObject.X` follow the object's flags -- `IsFolder` (a hierarchy of
//! folders and items), `Ref`, `DeletionMark`, `Owner` (the subordinate catalogs), `Parent` (hierarchical),
//! `Code` (a code length; `xs:decimal` for a numeric code), `Description`, `PredefinedDataName` -- and
//! are checked against all 114 catalogs of the БСП corpus (`tests_corpus.rs`).

use std::collections::BTreeMap;

use anyhow::{Context, Result, bail, ensure};

use crate::metadata_model::brace::Brace;
use crate::module_blob::decode_base64_mime;
use crate::restructure::caches::names_tables::{NamesTables, kind_names};
use crate::restructure::entry::RefTables;
use crate::restructure::names::{deflate, inflate};
use ibcmd_1c_text::{escape_xml_text, platform_base64_token};
use ibcmd_metadata_model::metadata_model::xml_names::is_ncname;
use ibcmd_restructure::descriptor::LineNumberLength;
use ibcmd_restructure::schema::account_chart_layout as account_layout;
use ibcmd_restructure::schema::characteristic_chart_layout as chart_layout;

const PREFIX: &str = "{2,1,\r\n{\r\n";
const SUFFIX: &str = "\r\n}\r\n}";
const SEPARATOR: &str = "\r\r\n";

const CURRENT_CONFIG: &str = "http://v8.1c.ru/8.1/data/enterprise/current-config";
const ENTERPRISE: &str = "http://v8.1c.ru/8.1/data/enterprise";
const CORE: &str = "http://v8.1c.ru/8.1/data/core";
const CRLF: &str = "\r\n";
/// The closing tag of an object type, with its indent (without the line end).
const CLOSE_TYPE: &str = "\t\t</objectType>";

/// `v8:ValueStorage` and `v8:UUID`, the platform types an attribute pattern names by a type id.
const VALUE_STORAGE_TYPE: &str = "e199ca70-93cf-46ce-a54b-6edc88c3a296";
const UUID_TYPE: &str = "fc01b5df-97fe-449b-83d4-218a090e681e";

/// The decoded model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XdtoModel {
    bom: bool,
    /// The XML text without BOM, CRLF line ends.
    pub xml: String,
}

/// Complete type definitions in the metadata traversal order.
pub struct InitialObject<'a> {
    pub family: Family,
    pub name: &'a str,
    pub standard_lines: Vec<String>,
    pub attribute_lines: Vec<String>,
    pub section_blocks: Vec<String>,
}

/// Enumerations contribute a value type, but no object or section type.
/// The validated descriptor supplies the names in its native child order.
pub(crate) struct InitialEnumeration<'a> {
    pub name: &'a str,
    pub values: &'a [String],
}

fn object_block(definition: &InitialObject<'_>) -> String {
    typed_object_block(
        definition.family.object(),
        definition.name,
        &definition.section_blocks,
        definition
            .standard_lines
            .iter()
            .chain(&definition.attribute_lines),
    )
}

fn typed_object_block<'a>(
    object: &str,
    name: &str,
    section_blocks: &[String],
    lines: impl Iterator<Item = &'a String>,
) -> String {
    let mut block = section_blocks.concat();
    let name = escape_xml_text(name);
    block.push_str(&format!("\t\t<objectType name=\"{object}.{name}\">\r\n"));
    for line in lines {
        block.push_str(line);
    }
    block.push_str("\t\t</objectType>\r\n");
    block
}

fn reference_line(family: Family, name: &str) -> String {
    value_type_line(family.reference(), name)
}
fn point_reference_line(name: &str) -> String {
    value_type_line(
        ibcmd_restructure::schema::business_task_layout::POINT_REF,
        name,
    )
}
fn value_type_line(reference: &str, name: &str) -> String {
    let name = escape_xml_text(name);
    format!(
        "\t\t<valueType xmlns:d3p1=\"{ENTERPRISE}\" name=\"{reference}.{name}\" base=\"d3p1:AnyDBRef\"/>\r\n"
    )
}

pub(crate) fn enumeration_block(definition: &InitialEnumeration<'_>) -> Result<String> {
    use ibcmd_1c_text::escape_xml_character_data;

    ensure!(
        !definition.name.is_empty(),
        "empty initial XDTO enumeration name"
    );
    let mut block = format!(
        "\t\t<valueType xmlns:d3p1=\"{ENTERPRISE}\" name=\"EnumRef.{}\" base=\"d3p1:AnyMDEnum\">\r\n\t\t\t<enumeration/>\r\n",
        escape_xml_text(definition.name)
    );
    let mut seen = std::collections::BTreeSet::new();
    for name in definition.values {
        ensure!(
            !name.is_empty() && seen.insert(name.to_lowercase()),
            "empty or duplicate initial enumeration value name"
        );
        block.push_str(&format!(
            "\t\t\t<enumeration>{}</enumeration>\r\n",
            escape_xml_character_data(name)
        ));
    }
    block.push_str("\t\t</valueType>\r\n");
    Ok(block)
}

#[cfg(test)]
mod initial_enumeration_tests {
    use super::*;

    #[test]
    fn xdto_writers_escape_attribute_values_and_check_property_and_type_names() {
        assert_eq!(
            primitive_property("Sales & Service", "xs:string", false),
            "\t\t\t<property name=\"Sales &amp; Service\" type=\"xs:string\"/>\r\n"
        );
        assert!(
            reference_property("Name", "CatalogRef.Sales & Service", false)
                .contains("d4p1:CatalogRef.Sales &amp; Service")
        );
        let string =
            crate::metadata_model::brace::parse_row_strict(b"{\"Pattern\",{\"S\",10,1}}").unwrap();
        let refs = RefNames::default();
        assert!(attribute_property("Sales & Service", &string, false, &refs).is_err());
        assert!(attribute_property("Продажи-Сервис.2026", &string, false, &refs).is_ok());
        let id = "00000000-0000-0000-0000-000000000123";
        let reference = crate::metadata_model::brace::parse_row_strict(
            format!("{{\"Pattern\",{{\"#\",{id}}}}}").as_bytes(),
        )
        .unwrap();
        let refs = RefNames {
            by_type: BTreeMap::from([(id.into(), "CatalogRef.Sales & Service".into())]),
            ..RefNames::default()
        };
        assert!(attribute_property("Customer", &reference, false, &refs).is_err());
    }

    #[test]
    fn defined_xdto_uses_the_shared_graph_without_depth_or_cycle_guessing() {
        fn reference(id: &str) -> Brace {
            Brace::List(vec![Brace::str("#"), Brace::uuid(id)])
        }
        fn pattern(items: impl IntoIterator<Item = Brace>) -> Brace {
            let mut value = vec![Brace::str("Pattern")];
            value.extend(items);
            Brace::List(value)
        }
        fn add(tables: &mut RefTables, id: &str, body: Brace) {
            tables
                .add_defined(&Brace::List(vec![
                    Brace::num(1),
                    Brace::List(vec![
                        Brace::num(0),
                        Brace::uuid(id),
                        Brace::uuid(&uuid::Uuid::nil().to_string()),
                        Brace::List(vec![]),
                        body,
                    ]),
                    Brace::num(0),
                ]))
                .unwrap();
        }

        // The lowerer itself also handles an already-represented graph,
        // independently of the stricter native initial-import policy.
        let mut tables = RefTables::default();
        let ids = (1..=64)
            .map(|n| uuid::Uuid::from_u128(n).to_string())
            .collect::<Vec<_>>();
        let target = uuid::Uuid::from_u128(100).to_string();
        let typed_alias = uuid::Uuid::from_u128(101).to_string();
        let mixed_alias = uuid::Uuid::from_u128(102).to_string();
        let cyclic_alias = uuid::Uuid::from_u128(103).to_string();
        let unknown_alias = uuid::Uuid::from_u128(104).to_string();
        for pair in ids.windows(2) {
            add(&mut tables, &pair[0], pattern([reference(&pair[1])]));
        }
        add(
            &mut tables,
            ids.last().unwrap(),
            pattern([Brace::List(vec![
                Brace::str("S"),
                Brace::num(10),
                Brace::num(1),
            ])]),
        );
        add(&mut tables, &typed_alias, pattern([reference(&target)]));
        add(
            &mut tables,
            &mixed_alias,
            pattern([reference(&typed_alias), reference(&ids[0])]),
        );
        add(
            &mut tables,
            &cyclic_alias,
            pattern([reference(&cyclic_alias)]),
        );
        add(
            &mut tables,
            &unknown_alias,
            pattern([reference(&uuid::Uuid::from_u128(105).to_string())]),
        );
        let refs = RefNames {
            by_type: BTreeMap::from([(target, "CatalogRef.Example".into())]),
            ..Default::default()
        }
        .with_defined_types(&tables);
        assert_eq!(
            attribute_property("Text", &pattern([reference(&ids[0])]), false, &refs).unwrap(),
            primitive_property("Text", "xs:string", false)
        );
        assert_eq!(
            attribute_property("Ref", &pattern([reference(&typed_alias)]), true, &refs).unwrap(),
            reference_property("Ref", "CatalogRef.Example", true)
        );
        assert_eq!(
            attribute_property("Mixed", &pattern([reference(&mixed_alias)]), false, &refs).unwrap(),
            nillable_property("Mixed", false)
        );
        assert!(
            format!(
                "{:#}",
                attribute_property("Cycle", &pattern([reference(&cyclic_alias)]), false, &refs)
                    .unwrap_err()
            )
            .contains("cyclic defined type")
        );
        assert!(
            attribute_property(
                "Missing",
                &pattern([reference(&unknown_alias)]),
                false,
                &refs
            )
            .is_err()
        );
    }

    #[test]
    fn native_xdto_exact_full_base64_line_has_a_terminal_break() {
        let xml = format!("<model>{}</model>", "x".repeat(30));
        let model = XdtoModel::from_xml(&xml);
        assert_eq!(xml.len() + 3, 48);
        let row = model.render();
        assert!(
            std::str::from_utf8(&row)
                .unwrap()
                .ends_with("\r\r\n}\r\n}\r\n}"),
            "a full 64-character base64 line ends with the native separator"
        );
        assert_eq!(XdtoModel::parse(&row).unwrap(), model);
    }

    #[test]
    fn empty_and_ordered_enumerations_use_exact_native_xdto_value_types() {
        let names = vec!["Third".into(), "First".into(), "Second".into()];
        let definitions = [
            InitialEnumeration {
                name: "AutonomyEmptyEnum",
                values: &[],
            },
            InitialEnumeration {
                name: "AutonomyValueEnum",
                values: &names,
            },
        ];
        let model = XdtoModel::initial_objects_and_enumerations(&[], &definitions).unwrap();
        // Exact value-type block from the independent 27/85 File oracle.
        let expected = concat!(
            "\t\t<valueType xmlns:d3p1=\"http://v8.1c.ru/8.1/data/enterprise\" name=\"EnumRef.AutonomyEmptyEnum\" base=\"d3p1:AnyMDEnum\">\r\n",
            "\t\t\t<enumeration/>\r\n\t\t</valueType>\r\n",
            "\t\t<valueType xmlns:d3p1=\"http://v8.1c.ru/8.1/data/enterprise\" name=\"EnumRef.AutonomyValueEnum\" base=\"d3p1:AnyMDEnum\">\r\n",
            "\t\t\t<enumeration/>\r\n\t\t\t<enumeration>Third</enumeration>\r\n\t\t\t<enumeration>First</enumeration>\r\n\t\t\t<enumeration>Second</enumeration>\r\n\t\t</valueType>\r\n"
        );
        let full = ibcmd_restructure::service_cache::EMPTY_XDTO_XML
            .replace("\t</package>", &(expected.to_owned() + "\t</package>"));
        assert_eq!(model.xml, full);
        assert_eq!(XdtoModel::parse(&model.render()).unwrap(), model);
        use sha2::{Digest, Sha256};
        // The entire native inflated SI row (not just XML fragments) is
        // identical for the two independently produced enum-only profiles.
        let native = model.render();
        assert_eq!(native.len(), 1121);
        assert_eq!(
            format!("{:x}", Sha256::digest(&native)),
            "457b7b9778f2bb65291df3f6234b1c768eccb6fc0aa4e9d416f8e1a149c87125"
        );
    }

    #[test]
    fn enum_value_types_precede_all_object_blocks_and_refuse_aliases() {
        let objects = [
            InitialObject {
                family: Family::Catalog,
                name: "Каталог",
                standard_lines: vec![],
                attribute_lines: vec![],
                section_blocks: vec![],
            },
            InitialObject {
                family: Family::Document,
                name: "Document",
                standard_lines: vec![],
                attribute_lines: vec![],
                section_blocks: vec![],
            },
        ];
        let values = vec!["Готово".into()];
        let definitions = [InitialEnumeration {
            name: "Состояние",
            values: &values,
        }];
        let model = XdtoModel::initial_objects_and_enumerations(&objects, &definitions).unwrap();
        let positions = [
            "CatalogRef.Каталог",
            "DocumentRef.Document",
            "EnumRef.Состояние",
            "<enumeration>Готово",
            "CatalogObject.Каталог",
            "DocumentObject.Document",
        ]
        .map(|name| model.xml.find(name).unwrap());
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
        let alias = vec!["First".into(), "first".into()];
        assert!(
            XdtoModel::initial_objects_and_enumerations(
                &[],
                &[InitialEnumeration {
                    name: "Enum",
                    values: &alias
                }]
            )
            .is_err()
        );
        assert!(
            XdtoModel::initial_objects_and_enumerations(
                &[],
                &[
                    InitialEnumeration {
                        name: "Enum",
                        values: &[]
                    },
                    InitialEnumeration {
                        name: "enum",
                        values: &[]
                    }
                ]
            )
            .is_err()
        );
    }
}

/// What decides the standard properties of `CatalogObject.X`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CatalogShape {
    pub hierarchical: bool,
    /// 0 folders and items, 1 items only.
    pub hierarchy_type: i64,
    pub owners: usize,
    pub code_length: i64,
    /// 0 number, 1 string.
    pub code_type: i64,
    pub description_length: i64,
}

impl XdtoModel {
    /// A model of the given XML text (without BOM; CRLF line ends like the platform's).
    pub fn from_xml(xml: impl Into<String>) -> Self {
        Self {
            bom: true,
            xml: xml.into(),
        }
    }

    /// Build the first model without pretending an old neighbour exists.
    /// Native writes all value types before all object/section blocks.
    pub fn initial_objects(objects: &[InitialObject<'_>]) -> Result<Self> {
        Self::initial_objects_and_enumerations(objects, &[])
    }

    /// Native writes all physical reference types first, then the ordered
    /// enumeration value types, then the reference object/section blocks.
    pub(crate) fn initial_objects_and_enumerations(
        objects: &[InitialObject<'_>],
        enumerations: &[InitialEnumeration<'_>],
    ) -> Result<Self> {
        Self::initial_objects_with_family_phases(objects, enumerations, &[], &[])
    }

    /// Calculation charts publish reference types after enum values, but
    /// their object/standard-row blocks only after constant value types.
    /// Accounting records appear immediately after the account-chart objects.
    pub(crate) fn initial_objects_with_family_phases(
        objects: &[InitialObject<'_>],
        enumerations: &[InitialEnumeration<'_>],
        deferred: &[InitialObject<'_>],
        accounting: &[String],
    ) -> Result<Self> {
        let mut model = Self::from_xml(ibcmd_restructure::service_cache::EMPTY_XDTO_XML);
        let close = "\t</package>";
        let at = model
            .xml
            .find(close)
            .context("initial model has no package end")?;
        let mut types = String::new();
        let mut seen = std::collections::BTreeSet::new();
        for object in objects {
            ensure!(
                seen.insert(format!("{}.{}", object.family.object(), object.name)),
                "duplicate initial XDTO object"
            );
            types.push_str(&reference_line(object.family, object.name));
            if object.family == Family::BusinessProcess {
                types.push_str(&point_reference_line(object.name));
            }
        }
        for enumeration in enumerations {
            ensure!(
                seen.insert(format!("EnumRef.{}", enumeration.name.to_lowercase())),
                "duplicate initial XDTO enumeration"
            );
            types.push_str(&enumeration_block(enumeration)?);
        }
        for object in deferred {
            ensure!(
                seen.insert(format!("{}.{}", object.family.object(), object.name)),
                "duplicate deferred initial XDTO object"
            );
            types.push_str(&reference_line(object.family, object.name));
        }
        let account_end = objects
            .iter()
            .rposition(|object| object.family == Family::AccountChart);
        ensure!(
            accounting.is_empty() || account_end.is_some(),
            "accounting XDTO blocks require their verified chart family"
        );
        for (position, object) in objects.iter().enumerate() {
            types.push_str(&object_block(object));
            if account_end == Some(position) {
                for block in accounting {
                    types.push_str(block);
                }
            }
        }
        model.xml.insert_str(at, &types);
        Ok(model)
    }

    pub(crate) fn append_deferred_initial_object(
        &mut self,
        definition: &InitialObject<'_>,
    ) -> Result<()> {
        let at = self
            .xml
            .find("\t</package>")
            .context("initial XDTO model has no package end")?;
        self.xml.insert_str(at, &object_block(definition));
        Ok(())
    }

    /// Native emits constant value-manager and empty value-key object types
    /// after the physical object blocks, in the declared constant order.
    pub(crate) fn append_initial_constant(&mut self, name: &str, value: &str) -> Result<()> {
        ensure!(
            is_ncname(&format!("ConstantValueManager.{name}"))
                && is_ncname(&format!("ConstantValueKey.{name}")),
            "invalid constant XDTO name"
        );
        let at = self
            .xml
            .find("\t</package>")
            .context("initial XDTO model has no package end")?;
        let name = escape_xml_text(name);
        let types = format!(
            "\t\t<objectType name=\"ConstantValueManager.{name}\">\r\n{value}\t\t</objectType>\r\n\t\t<objectType name=\"ConstantValueKey.{name}\"/>\r\n"
        );
        self.xml.insert_str(at, &types);
        Ok(())
    }

    /// Native sequence record and record-set blocks after the physical
    /// reference blocks and before constants. A multi-document recorder is a composite
    /// (untyped, nillable) XDTO property.
    pub(crate) fn append_initial_sequence(
        &mut self,
        name: &str,
        recorder: Option<&str>,
        properties: &[String],
    ) -> Result<()> {
        ensure!(
            is_ncname(&format!("SequenceRecord.{name}"))
                && is_ncname(&format!("SequenceRecordSet.{name}")),
            "invalid Sequence XDTO name"
        );
        let recorder = if let Some(recorder) = recorder {
            ensure!(
                is_ncname(&format!("DocumentRef.{recorder}")),
                "invalid Sequence recorder XDTO name"
            );
            reference_property("Recorder", &format!("DocumentRef.{recorder}"), false)
        } else {
            "\t\t\t<property name=\"Recorder\" nillable=\"true\"/>\r\n".to_owned()
        };
        let name = escape_xml_text(name);
        let at = self
            .xml
            .find("\t</package>")
            .context("initial XDTO model has no package end")?;
        let mut text = format!("\t\t<objectType name=\"SequenceRecord.{name}\">\r\n{recorder}");
        text.push_str(&primitive_property("Period", "xs:dateTime", false));
        for property in properties {
            text.push_str(property);
        }
        text.push_str(&format!("\t\t</objectType>\r\n\t\t<objectType name=\"SequenceRecordSet.{name}\">\r\n\t\t\t<property xmlns:d4p1=\"{ENTERPRISE}\" name=\"Filter\" type=\"d4p1:Filter\"/>\r\n\t\t\t<property xmlns:d4p1=\"{CURRENT_CONFIG}\" name=\"Record\" type=\"d4p1:SequenceRecord.{name}\" lowerBound=\"0\" upperBound=\"999999999\"/>\r\n\t\t</objectType>\r\n"));
        self.xml.insert_str(at, &text);
        Ok(())
    }

    pub(crate) fn append_initial_information_register(
        &mut self,
        name: &str,
        periodic: bool,
        recorder: Option<&str>,
        properties: &[String],
        keys: &[String],
    ) -> Result<()> {
        let text = Self::information_register_block(name, periodic, recorder, properties, keys)?;
        let at = self
            .xml
            .find("\t</package>")
            .context("initial XDTO model has no package end")?;
        self.xml.insert_str(at, &text);
        Ok(())
    }

    /// One complete family block used by both initial and retained publication.
    pub(crate) fn information_register_block(
        name: &str,
        periodic: bool,
        recorder: Option<&str>,
        properties: &[String],
        keys: &[String],
    ) -> Result<String> {
        ensure!(
            is_ncname(&format!("InformationRegisterRecord.{name}")),
            "invalid information register XDTO name"
        );
        let name = escape_xml_text(name);
        let mut required = String::new();
        let mut optional = String::new();
        if let Some(recorder) = recorder {
            let type_name = format!("DocumentRef.{recorder}");
            ensure!(
                is_ncname(&type_name),
                "invalid information register recorder XDTO name"
            );
            required.push_str(&reference_property("Recorder", &type_name, false));
            required.push_str(&primitive_property("Active", "xs:boolean", false));
            optional.push_str(&reference_property("Recorder", &type_name, true));
        }
        if periodic {
            required.push_str(&primitive_property("Period", "xs:dateTime", false));
            optional.push_str(&primitive_property("Period", "xs:dateTime", true));
        }
        let mut text =
            format!("\t\t<objectType name=\"InformationRegisterRecord.{name}\">\r\n{required}");
        for property in properties {
            text.push_str(property);
        }
        text.push_str(&format!("\t\t</objectType>\r\n\t\t<objectType name=\"InformationRegisterRecordSet.{name}\">\r\n\t\t\t<property xmlns:d4p1=\"{ENTERPRISE}\" name=\"Filter\" type=\"d4p1:Filter\"/>\r\n\t\t\t<property xmlns:d4p1=\"{CURRENT_CONFIG}\" name=\"Record\" type=\"d4p1:InformationRegisterRecord.{name}\" lowerBound=\"0\" upperBound=\"999999999\"/>\r\n\t\t</objectType>\r\n\t\t<objectType name=\"InformationRegisterRecordKey.{name}\">\r\n{optional}"));
        for property in keys {
            text.push_str(property);
        }
        text.push_str("\t\t</objectType>\r\n");
        Ok(text)
    }

    pub(crate) fn append_initial_accumulation_register(
        &mut self,
        name: &str,
        balance: bool,
        recorder: Option<&str>,
        properties: &[String],
    ) -> Result<()> {
        ensure!(
            is_ncname(&format!("AccumulationRegisterRecord.{name}")),
            "invalid accumulation register XDTO name"
        );
        let recorder = if let Some(recorder) = recorder {
            let type_name = format!("DocumentRef.{recorder}");
            ensure!(
                is_ncname(&type_name),
                "invalid accumulation register XDTO recorder name"
            );
            reference_property("Recorder", &type_name, false)
        } else {
            "\t\t\t<property name=\"Recorder\" nillable=\"true\"/>\r\n".to_owned()
        };
        let name = escape_xml_text(name);
        let at = self
            .xml
            .find("\t</package>")
            .context("initial XDTO model has no package end")?;
        let mut text =
            format!("\t\t<objectType name=\"AccumulationRegisterRecord.{name}\">\r\n{recorder}");
        text.push_str(&primitive_property("Period", "xs:dateTime", false));
        if balance {
            text.push_str(&format!("\t\t\t<property xmlns:d4p1=\"{ENTERPRISE}\" name=\"RecordType\" type=\"d4p1:AccumulationRecordType\"/>\r\n"));
        }
        text.push_str(&primitive_property("Active", "xs:boolean", false));
        for property in properties {
            text.push_str(property);
        }
        text.push_str(&format!("\t\t</objectType>\r\n\t\t<objectType name=\"AccumulationRegisterRecordSet.{name}\">\r\n\t\t\t<property xmlns:d4p1=\"{ENTERPRISE}\" name=\"Filter\" type=\"d4p1:Filter\"/>\r\n\t\t\t<property xmlns:d4p1=\"{CURRENT_CONFIG}\" name=\"Record\" type=\"d4p1:AccumulationRegisterRecord.{name}\" lowerBound=\"0\" upperBound=\"999999999\"/>\r\n\t\t</objectType>\r\n\t\t<objectType name=\"AccumulationRegisterRecordKey.{name}\">\r\n{recorder}"));
        text.push_str(&primitive_property("LineNumber", "xs:decimal", false));
        text.push_str("\t\t</objectType>\r\n");
        self.xml.insert_str(at, &text);
        Ok(())
    }

    /// Reads an inflated row.
    pub fn parse(row_text: &[u8]) -> Result<Self> {
        let (bom, text) = match row_text.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
            Some(rest) => (true, rest),
            None => (false, row_text),
        };
        let text = std::str::from_utf8(text).context("the model row is not UTF-8")?;
        let body = text
            .strip_prefix(PREFIX)
            .and_then(|rest| rest.strip_suffix(SUFFIX))
            .and_then(|rest| rest.strip_prefix("{#base64:"))
            .and_then(|rest| rest.strip_suffix('}'))
            .context("the row is not an XDTO model ({2,1,{{#base64:...}}})")?;
        let stripped: String = body.split(SEPARATOR).collect();
        let bytes = decode_base64_mime(&stripped).context("the model is not base64")?;
        let xml = String::from_utf8(bytes).context("the model XML is not UTF-8")?;
        let xml = xml.strip_prefix('\u{feff}').unwrap_or(&xml).to_owned();
        Ok(Self { bom, xml })
    }

    /// The inflated row text.
    pub fn render(&self) -> Vec<u8> {
        let mut xml = Vec::with_capacity(self.xml.len() + 3);
        xml.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        xml.extend_from_slice(self.xml.as_bytes());
        let token = platform_base64_token(&xml);
        let mut text = String::with_capacity(PREFIX.len() + token.len() + SUFFIX.len());
        text.push_str(PREFIX);
        text.push_str(&token);
        text.push_str(SUFFIX);
        let mut out = Vec::with_capacity(text.len() + 3);
        if self.bom {
            out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        }
        out.extend_from_slice(text.as_bytes());
        out
    }

    /// The stored (deflated) row.
    pub fn to_stored(&self) -> Result<Vec<u8>> {
        deflate(&self.render())
    }

    pub fn from_stored(stored: &[u8]) -> Result<Self> {
        Self::parse(&inflate(stored)?)
    }

    // -----------------------------------------------------------------------------------------
    // finding things
    // -----------------------------------------------------------------------------------------

    /// The byte range of the line that starts at or contains `at` (with its CRLF).
    fn line_end(&self, at: usize) -> Result<usize> {
        self.xml[at..]
            .find("\r\n")
            .map(|offset| at + offset + 2)
            .context("an unterminated line in the model")
    }

    fn value_type_line(&self, family: Family, name: &str) -> Option<(usize, usize)> {
        let reference = family.reference();
        let needle = format!("<valueType xmlns:d3p1=\"{ENTERPRISE}\" name=\"{reference}.{name}\"");
        let at = self.xml.find(&needle)?;
        let start = self.xml[..at].rfind('\n').map_or(0, |n| n + 1);
        Some((start, self.line_end(at).ok()?))
    }

    /// The range of `<objectType name="<name>">...</objectType>` including its indent and CRLF.
    fn object_type(&self, name: &str) -> Option<(usize, usize)> {
        let needle = format!("\t\t<objectType name=\"{name}\">\r\n");
        let start = self.xml.find(&needle)?;
        let close = self.xml[start..].find("\t\t</objectType>\r\n")? + start;
        Some((start, close + "\t\t</objectType>\r\n".len()))
    }

    /// The property lines (with their CRLF) inside `<objectType name="<type_name>">`.
    pub fn property_lines(&self, type_name: &str) -> Option<Vec<String>> {
        let (start, end) = self.object_type(type_name)?;
        let body = &self.xml[start..end];
        let open = body.find("\r\n")? + 2;
        let close = body.rfind("\t\t</objectType>")?;
        Some(
            body[open..close]
                .split_inclusive("\r\n")
                .map(str::to_owned)
                .collect(),
        )
    }

    /// Inserts `lines` into `<objectType name="<type_name>">` so that the first of them becomes the property
    /// line number `index` (0 = the first line; the number of lines = at the end).
    pub fn insert_property_lines(
        &mut self,
        type_name: &str,
        index: usize,
        lines: &[String],
    ) -> Result<()> {
        let (start, end) = self
            .object_type(type_name)
            .with_context(|| format!("the model has no {type_name}"))?;
        let mut at = start
            + self.xml[start..end]
                .find(CRLF)
                .context("an object type without lines")?
            + 2;
        let close = start
            + self.xml[start..end]
                .rfind(CLOSE_TYPE)
                .context("an object type is not closed")?;
        for _ in 0..index {
            ensure!(
                at < close,
                "{type_name} has fewer than {index} property lines"
            );
            at = self.line_end(at)?;
        }
        ensure!(
            at <= close,
            "{type_name} has fewer than {index} property lines"
        );
        self.xml.insert_str(at, &lines.concat());
        Ok(())
    }

    // -----------------------------------------------------------------------------------------
    // a catalog or a document
    // -----------------------------------------------------------------------------------------

    /// Adds the types of a new catalog. `predecessor` / `successor` are the catalogs the root lists
    /// before and after it. `attribute_lines` are the property lines of its attributes (and of its
    /// tabular sections' properties) in order; the row types of the sections come in
    /// `section_blocks`.
    pub fn add_catalog(
        &mut self,
        name: &str,
        shape: CatalogShape,
        predecessor: Option<&str>,
        successor: Option<&str>,
        attribute_lines: &[String],
        section_blocks: &[String],
    ) -> Result<()> {
        self.add_object(
            Family::Catalog,
            name,
            &standard_properties(name, shape),
            predecessor,
            successor,
            attribute_lines,
            section_blocks,
        )
    }

    /// Adds the types of a new document (the same layout as a catalog's).
    pub fn add_document(
        &mut self,
        name: &str,
        shape: DocumentShape,
        predecessor: Option<&str>,
        successor: Option<&str>,
        attribute_lines: &[String],
        section_blocks: &[String],
    ) -> Result<()> {
        self.add_object(
            Family::Document,
            name,
            &document_standard_properties(name, shape),
            predecessor,
            successor,
            attribute_lines,
            section_blocks,
        )
    }

    /// The types of a new object of a family: the value type after the one of the predecessor and the
    /// block (row types of the sections, then the object) after the block of the predecessor.
    #[allow(clippy::too_many_arguments)]
    pub fn add_object(
        &mut self,
        family: Family,
        name: &str,
        standard_lines: &[String],
        predecessor: Option<&str>,
        successor: Option<&str>,
        attribute_lines: &[String],
        section_blocks: &[String],
    ) -> Result<()> {
        let object = family.object();
        if self.value_type_line(family, name).is_some()
            || self.object_type(&format!("{object}.{name}")).is_some()
        {
            bail!("the model has the types of {object}.{name} already");
        }
        let block = object_block(&InitialObject {
            family,
            name,
            standard_lines: standard_lines.to_vec(),
            attribute_lines: attribute_lines.to_vec(),
            section_blocks: section_blocks.to_vec(),
        });
        let reference = family.reference();
        let value_type = reference_line(family, name);

        // positions are computed on the unchanged text; insert the later one first
        let block_at = self.block_position(family, predecessor, successor)?;
        let value_at = if let Some(predecessor) = predecessor {
            self.value_type_line(family, predecessor)
                .with_context(|| format!("the model has no {reference}.{predecessor}"))?
                .1
        } else {
            let successor = successor.context("the new object has neither neighbour")?;
            self.value_type_line(family, successor)
                .with_context(|| format!("the model has no {reference}.{successor}"))?
                .0
        };
        if value_at > block_at {
            bail!("the value types come after the object types in the model");
        }
        self.xml.insert_str(block_at, &block);
        self.xml.insert_str(value_at, &value_type);
        Ok(())
    }

    /// Where the block of a new object goes: after the block of the predecessor (the end of its
    /// object type), or before the first type of the successor's block.
    fn block_position(
        &self,
        family: Family,
        predecessor: Option<&str>,
        successor: Option<&str>,
    ) -> Result<usize> {
        let object = family.object();
        if let Some(predecessor) = predecessor {
            let (_, end) = self
                .object_type(&format!("{object}.{predecessor}"))
                .with_context(|| format!("the model has no {object}.{predecessor}"))?;
            return Ok(end);
        }
        let successor = successor.context("the new object has neither neighbour")?;
        let (mut start, _) = self
            .object_type(&format!("{object}.{successor}"))
            .with_context(|| format!("the model has no {object}.{successor}"))?;
        // step back over the row types of the successor's sections
        let row = family.row();
        let prefix = format!("\t\t<objectType name=\"{row}.{successor}.");
        loop {
            let before = &self.xml[..start];
            let Some(previous) = before.rfind("\t\t<objectType name=\"") else {
                break;
            };
            if !self.xml[previous..].starts_with(&prefix) {
                break;
            }
            start = previous;
        }
        Ok(start)
    }

    // -----------------------------------------------------------------------------------------
    // a tabular section
    // -----------------------------------------------------------------------------------------

    /// Adds a tabular section `section` to `catalog`. `after` is the section the root lists before
    /// it (`None`: it is the first). `row_lines` are the property lines of the section's attributes.
    pub fn add_tabular_section(
        &mut self,
        catalog: &str,
        section: &str,
        after: Option<&str>,
        row_lines: &[String],
        line_number_length: LineNumberLength,
    ) -> Result<()> {
        self.add_section(
            Family::Catalog,
            catalog,
            section,
            after,
            row_lines,
            line_number_length,
        )
    }

    /// The same for a document.
    pub fn add_document_section(
        &mut self,
        document: &str,
        section: &str,
        after: Option<&str>,
        row_lines: &[String],
        line_number_length: LineNumberLength,
    ) -> Result<()> {
        self.add_section(
            Family::Document,
            document,
            section,
            after,
            row_lines,
            line_number_length,
        )
    }

    fn add_section(
        &mut self,
        family: Family,
        owner: &str,
        section: &str,
        after: Option<&str>,
        row_lines: &[String],
        line_number_length: LineNumberLength,
    ) -> Result<()> {
        let row = family.row();
        let row_name = format!("{row}.{owner}.{section}");
        let object_name = format!("{}.{owner}", family.object());
        if self.object_type(&row_name).is_some() {
            bail!("the model has {row_name} already");
        }
        if after.is_none()
            && self
                .xml
                .contains(&format!("<objectType name=\"{row}.{owner}."))
        {
            bail!(
                "{owner} has tabular sections in the model: say which one the new section follows"
            );
        }
        let (object_start, object_end) = self
            .object_type(&object_name)
            .with_context(|| format!("the model has no {object_name}"))?;

        // the property of the section in the object
        let property = section_property_line(family, owner, section, line_number_length);
        let property_at = if let Some(after) = after {
            let anchor = format!("name=\"{after}\" type=\"d4p1:{row}.{owner}.{after}\"");
            let at = self.xml[object_start..object_end]
                .find(&anchor)
                .with_context(|| format!("{object_name} has no property {after}"))?
                + object_start;
            self.line_end(at)?
        } else {
            object_end - "\t\t</objectType>\r\n".len()
        };

        // the row type block
        let mut block = format!("\t\t<objectType name=\"{row_name}\">\r\n");
        for line in row_lines {
            block.push_str(line);
        }
        block.push_str("\t\t</objectType>\r\n");
        let block_at = if let Some(after) = after {
            self.object_type(&format!("{row}.{owner}.{after}"))
                .with_context(|| format!("the model has no {row}.{owner}.{after}"))?
                .1
        } else {
            // before the object's own block, after the sections of nothing
            object_start
        };
        if block_at > property_at {
            bail!("the row type of a section stands after its owner in the model");
        }
        self.xml.insert_str(property_at, &property);
        self.xml.insert_str(block_at, &block);
        Ok(())
    }
}

/// The families of objects the model treats alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Catalog,
    Document,
    ExchangePlan,
    CalculationChart,
    CharacteristicChart,
    AccountChart,
    BusinessProcess,
    Task,
}

impl Family {
    fn reference(self) -> &'static str {
        match self {
            Family::Catalog => "CatalogRef",
            Family::Document => "DocumentRef",
            Family::ExchangePlan => "ExchangePlanRef",
            Family::CalculationChart => "ChartOfCalculationTypesRef",
            Family::CharacteristicChart => chart_layout::REFERENCE_XDTO,
            Family::AccountChart => account_layout::REFERENCE_XDTO,
            Family::BusinessProcess => "BusinessProcessRef",
            Family::Task => "TaskRef",
        }
    }

    fn object(self) -> &'static str {
        match self {
            Family::Catalog => "CatalogObject",
            Family::Document => "DocumentObject",
            Family::ExchangePlan => "ExchangePlanObject",
            Family::CalculationChart => "ChartOfCalculationTypesObject",
            Family::CharacteristicChart => chart_layout::OBJECT_XDTO,
            Family::AccountChart => account_layout::OBJECT_XDTO,
            Family::BusinessProcess => "BusinessProcessObject",
            Family::Task => "TaskObject",
        }
    }

    fn row(self) -> &'static str {
        match self {
            Family::Catalog => "CatalogTabularSectionRow",
            Family::Document => "DocumentTabularSectionRow",
            Family::ExchangePlan => "ExchangePlanTabularSectionRow",
            Family::CalculationChart => "ChartOfCalculationTypesTabularSectionRow",
            Family::CharacteristicChart => chart_layout::SECTION_ROW_XDTO,
            Family::AccountChart => account_layout::SECTION_ROW_XDTO,
            Family::BusinessProcess => "BusinessProcessTabularSectionRow",
            Family::Task => "TaskTabularSectionRow",
        }
    }
}

pub(crate) fn calculation_chart_xdto(
    name: &str,
    action: bool,
    singleton_chart_domain: bool,
    mut attributes: Vec<String>,
) -> Result<InitialObject<'_>> {
    let reference_type = format!("ChartOfCalculationTypesRef.{name}");
    ensure!(
        is_ncname(&reference_type),
        "invalid calculation chart XDTO identity"
    );
    let mut standard_lines = vec![
        reference_property("Ref", &reference_type, false),
        primitive_property("DeletionMark", "xs:boolean", false),
        primitive_property("Code", "xs:string", false),
        primitive_property("Description", "xs:string", false),
    ];
    if action {
        standard_lines.push(primitive_property(
            "ActionPeriodIsBasic",
            "xs:boolean",
            false,
        ));
    }
    standard_lines.push(primitive_property("PredefinedDataName", "xs:string", true));
    let mut section_blocks = Vec::new();
    for (prefix, displacement) in [
        ("LeadingCalculationTypes", false),
        ("DisplacingCalculationTypes", true),
    ] {
        if displacement && !action {
            continue;
        }
        let row_type = format!("{prefix}Row.{name}");
        attributes.push(collection_property_line(prefix, &row_type, 99999));
        // LeadingCalculationTypes accepts the calculation-chart reference
        // domain; it is monomorphic for exactly one chart. Displacement is
        // always local to the owner chart.
        let calculation_type = if displacement || singleton_chart_domain {
            reference_property("CalculationType", &reference_type, false)
        } else {
            nillable_property("CalculationType", false)
        };
        section_blocks.push(native_named_object_block(
            &row_type,
            &[
                calculation_type,
                primitive_property("Predefined", "xs:boolean", false),
            ],
        ));
    }
    Ok(InitialObject {
        family: Family::CalculationChart,
        name,
        standard_lines,
        attribute_lines: attributes,
        section_blocks,
    })
}

fn native_named_object_block(name: &str, properties: &[String]) -> String {
    let name = escape_xml_text(name);
    format!(
        "\t\t<objectType name=\"{name}\">\r\n{}\t\t</objectType>\r\n",
        properties.concat()
    )
}

pub(crate) fn calculation_register_xdto(
    model: &mut XdtoModel,
    name: &str,
    recorder: &str,
    chart: &str,
    base_period: bool,
    shared: &[String],
) -> Result<()> {
    let recorder_type = format!("DocumentRef.{recorder}");
    let chart_type = format!("ChartOfCalculationTypesRef.{chart}");
    ensure!(
        is_ncname(&recorder_type)
            && is_ncname(&chart_type)
            && is_ncname(&format!("CalculationRegisterRecord.{name}")),
        "invalid calculation register XDTO identity"
    );
    let recorder = reference_property("Recorder", &recorder_type, false);
    let mut properties = vec![
        recorder.clone(),
        primitive_property("Active", "xs:boolean", false),
        primitive_property("RegistrationPeriod", "xs:dateTime", false),
        reference_property("CalculationType", &chart_type, false),
        primitive_property("ReversingEntry", "xs:boolean", false),
    ];
    if base_period {
        properties.extend([
            primitive_property("BegOfBasePeriod", "xs:dateTime", false),
            primitive_property("EndOfBasePeriod", "xs:dateTime", false),
        ]);
    }
    properties.extend_from_slice(shared);
    let mut text =
        native_named_object_block(&format!("CalculationRegisterRecord.{name}"), &properties);
    text.push_str(&native_named_object_block(
        &format!("CalculationRegisterRecordSet.{name}"),
        &[
            format!("\t\t\t<property xmlns:d4p1=\"{ENTERPRISE}\" name=\"Filter\" type=\"d4p1:Filter\"/>\r\n"),
            collection_property_line("Record", &format!("CalculationRegisterRecord.{name}"), 999999999),
        ],
    ));
    text.push_str(&native_named_object_block(
        &format!("CalculationRegisterRecordKey.{name}"),
        &[
            recorder,
            primitive_property("LineNumber", "xs:decimal", false),
        ],
    ));
    let at = model
        .xml
        .find("\t</package>")
        .context("initial XDTO model has no package end")?;
    model.xml.insert_str(at, &text);
    Ok(())
}

/// Native characteristic chart object properties. ValueType uses the core
/// TypeDescription XDTO type, not the chart-generated Characteristic set.
pub fn characteristic_chart_standard_properties(name: &str, hierarchical: bool) -> Vec<String> {
    use chart_layout::XdtoPropertyKind;
    let reference_type = format!("{}.{name}", chart_layout::REFERENCE_XDTO);
    chart_layout::STANDARD_XDTO_PROPERTIES
        .iter()
        .filter(|property| hierarchical || !property.hierarchy_only)
        .map(|property| match property.kind {
            XdtoPropertyKind::Boolean => {
                primitive_property(property.name, "xs:boolean", property.optional)
            }
            XdtoPropertyKind::String => {
                primitive_property(property.name, "xs:string", property.optional)
            }
            XdtoPropertyKind::OwnReference => {
                reference_property(property.name, &reference_type, property.optional)
            }
            XdtoPropertyKind::TypeDescription => {
                core_property(property.name, "TypeDescription", property.optional)
            }
        })
        .collect()
}

pub fn account_chart_standard_properties(name: &str, ordered: bool) -> Vec<String> {
    use account_layout::XdtoKind;
    let reference_type = format!("{}.{name}", account_layout::REFERENCE_XDTO);
    account_layout::STANDARD_XDTO_PROPERTIES
        .iter()
        .filter(|property| ordered || !property.ordered_only)
        .map(|property| match property.kind {
            XdtoKind::Boolean => primitive_property(property.name, "xs:boolean", property.optional),
            XdtoKind::String => primitive_property(property.name, "xs:string", property.optional),
            XdtoKind::OwnReference => {
                reference_property(property.name, &reference_type, property.optional)
            }
            XdtoKind::AccountType => {
                namespaced_property(property.name, "AccountType", ENTERPRISE, property.optional)
            }
        })
        .collect()
}

/// The property line of a tabular section in its owner's object type.
pub fn section_property_line(
    family: Family,
    owner: &str,
    section: &str,
    line_number_length: LineNumberLength,
) -> String {
    let row = family.row();
    collection_property_line(
        section,
        &format!("{row}.{owner}.{section}"),
        line_number_length.max_rows(),
    )
}

fn collection_property_line(name: &str, type_name: &str, maximum: u32) -> String {
    let name = escape_xml_text(name);
    let type_name = escape_xml_text(type_name);
    format!(
        "\t\t\t<property xmlns:d4p1=\"{CURRENT_CONFIG}\" name=\"{name}\" type=\"d4p1:{type_name}\" lowerBound=\"0\" upperBound=\"{maximum}\"/>\r\n"
    )
}

/// The four native object blocks of an accounting register linked to a
/// verified recorder and chart. ExtDimensions exists even when the chart
/// has zero extra dimensions; its Type and Value remain untyped.
pub(crate) fn accounting_register_blocks(
    name: &str,
    correspondence: bool,
    recorder: &str,
    account: &str,
    properties: &[String],
) -> Result<Vec<String>> {
    use ibcmd_restructure::schema::accounting_register_layout as l;
    let recorder_type = format!("DocumentRef.{recorder}");
    let account_type = format!("{}.{}", account_layout::REFERENCE_XDTO, account);
    let record_type = format!("{}.{name}", l::RECORD_XDTO);
    ensure!(
        is_ncname(&recorder_type) && is_ncname(&account_type) && is_ncname(&record_type),
        "invalid accounting register XDTO type or reference name"
    );
    let recorder = reference_property("Recorder", &recorder_type, false);
    let mut record = vec![
        recorder.clone(),
        primitive_property("Period", "xs:dateTime", false),
    ];
    if !correspondence {
        record.push(namespaced_property(
            "RecordType",
            "AccountingRecordType",
            ENTERPRISE,
            false,
        ));
    }
    record.push(primitive_property("Active", "xs:boolean", false));
    if correspondence {
        record.extend([
            reference_property("AccountDr", &account_type, false),
            reference_property("AccountCr", &account_type, false),
        ]);
    } else {
        record.push(reference_property("Account", &account_type, false));
    }
    record.extend_from_slice(properties);
    let set = [
        namespaced_property("Filter", "Filter", ENTERPRISE, false),
        collection_property_line("Record", &record_type, 999999999),
    ];
    let key = [
        recorder,
        primitive_property("LineNumber", "xs:decimal", false),
    ];
    let ext = [
        nillable_property("Type", false),
        nillable_property("Value", false),
    ];
    Ok(vec![
        typed_object_block(l::RECORD_XDTO, name, &[], record.iter()),
        typed_object_block(l::RECORD_SET_XDTO, name, &[], set.iter()),
        typed_object_block(l::RECORD_KEY_XDTO, name, &[], key.iter()),
        typed_object_block(l::EXT_DIMENSIONS_XDTO, name, &[], ext.iter()),
    ])
}

/// The row type block of a tabular section (`row_lines` are the property lines of its attributes).
pub fn section_row_block(
    family: Family,
    owner: &str,
    section: &str,
    row_lines: &[String],
) -> String {
    let row = family.row();
    native_named_object_block(&format!("{row}.{owner}.{section}"), row_lines)
}

/// `<property name="<name>" type="<type>"[ lowerBound="0"]/>` at the indent of an object type.
pub fn primitive_property(name: &str, xsd_type: &str, lower_bound_zero: bool) -> String {
    let name = escape_xml_text(name);
    let xsd_type = escape_xml_text(xsd_type);
    let lower = if lower_bound_zero {
        " lowerBound=\"0\""
    } else {
        ""
    };
    format!("\t\t\t<property name=\"{name}\" type=\"{xsd_type}\"{lower}/>\r\n")
}
pub(crate) fn nillable_property(name: &str, nullable: bool) -> String {
    let name = escape_xml_text(name);
    let lower = if nullable { " lowerBound=\"0\"" } else { "" };
    format!("\t\t\t<property name=\"{name}\"{lower} nillable=\"true\"/>\r\n")
}

/// A property of a type of the configuration (`CatalogRef.X`, `EnumRef.Y`).
pub fn reference_property(name: &str, type_name: &str, lower_bound_zero: bool) -> String {
    let name = escape_xml_text(name);
    let type_name = escape_xml_text(type_name);
    let lower = if lower_bound_zero {
        " lowerBound=\"0\""
    } else {
        ""
    };
    format!(
        "\t\t\t<property xmlns:d4p1=\"{CURRENT_CONFIG}\" name=\"{name}\" type=\"d4p1:{type_name}\"{lower}/>\r\n"
    )
}

/// A property of the enterprise core type library.
fn core_property(name: &str, type_name: &str, lower_bound_zero: bool) -> String {
    namespaced_property(name, type_name, CORE, lower_bound_zero)
}

/// One typed property in a measured built-in namespace. The core and
/// enterprise libraries share the same native XML framing.
fn namespaced_property(
    name: &str,
    type_name: &str,
    namespace: &str,
    lower_bound_zero: bool,
) -> String {
    let lower = if lower_bound_zero {
        " lowerBound=\"0\""
    } else {
        ""
    };
    let name = escape_xml_text(name);
    format!(
        "\t\t\t<property xmlns:d4p1=\"{namespace}\" name=\"{name}\" type=\"d4p1:{type_name}\"{lower}/>\r\n"
    )
}

/// The standard property lines of `CatalogObject.<name>`.
pub fn standard_properties(name: &str, shape: CatalogShape) -> Vec<String> {
    let reference =
        |property: &str| reference_property(property, &format!("CatalogRef.{name}"), false);
    let mut lines = Vec::new();
    if shape.hierarchical && shape.hierarchy_type == 0 {
        lines.push(primitive_property("IsFolder", "xs:boolean", false));
    }
    lines.push(reference("Ref"));
    lines.push(primitive_property("DeletionMark", "xs:boolean", false));
    if shape.owners > 0 {
        lines.push(format!(
            "\t\t\t<property xmlns:d4p1=\"{ENTERPRISE}\" name=\"Owner\" type=\"d4p1:AnyIBRef\" nillable=\"true\"/>\r\n"
        ));
    }
    if shape.hierarchical {
        lines.push(reference("Parent"));
    }
    if shape.code_length > 0 {
        let code_type = if shape.code_type == 0 {
            "xs:decimal"
        } else {
            "xs:string"
        };
        lines.push(primitive_property("Code", code_type, false));
    }
    if shape.description_length > 0 {
        lines.push(primitive_property("Description", "xs:string", false));
    }
    lines.push(primitive_property("PredefinedDataName", "xs:string", true));
    lines
}

/// The XDTO names of the reference types of the configuration: the `Ref` type of an object -> `CatalogRef.X`,
/// `EnumRef.X`, ... (the kind's name and `Ref`). The types are the ones `a07b62f0` gives the objects that
/// have a table.
#[derive(Clone, Debug, Default)]
pub struct RefNames<'a> {
    by_type: BTreeMap<String, String>,
    /// Borrow the already validated physical type graph for an initial
    /// configuration. Never duplicate its descriptor parsing or type rules.
    definitions: Option<&'a RefTables>,
}

impl<'a> RefNames<'a> {
    /// From the names and tables row.
    pub fn build(names: &NamesTables) -> Self {
        let mut by_type = BTreeMap::new();
        for entry in &names.entries {
            let (Some(table), Some((kind, name))) = (&entry.table, entry.name.split_once('.'))
            else {
                continue;
            };
            if kind_names(kind).is_none() || kind == "DocumentJournal" {
                continue;
            }
            let reference = if kind
                == ibcmd_restructure::schema::business_task_layout::BUSINESS_PROCESS
                && entry.a == 2
                && entry.b == 0
            {
                let Some(owner) = name.strip_suffix(&format!(
                    ".{}",
                    ibcmd_restructure::schema::business_task_layout::POINTS_SUFFIX
                )) else {
                    continue;
                };
                format!(
                    "{}.{owner}",
                    ibcmd_restructure::schema::business_task_layout::POINT_REF
                )
            } else {
                format!("{kind}Ref.{name}")
            };
            by_type.insert(table.type_id.to_ascii_lowercase(), reference);
        }
        Self {
            by_type,
            definitions: None,
        }
    }

    pub(crate) fn with_defined_types(mut self, definitions: &'a RefTables) -> Self {
        self.definitions = definitions.has_defined_types().then_some(definitions);
        self
    }

    pub fn get(&self, type_id: &str) -> Option<&str> {
        self.by_type
            .get(&type_id.to_ascii_lowercase())
            .map(String::as_str)
    }
}

/// The property line of an attribute from its type pattern `{"Pattern",<item>...}`. `nullable` is the
/// field's nullability (`lowerBound="0"`).
///
/// One item: `B` `xs:boolean`, `S` `xs:string`, `N` `xs:decimal`, `D` `xs:dateTime`, `{"#",<id>}` the
/// value storage and the uuid of the core namespace or a reference type of the configuration; several
/// items (a composite type): no type, `nillable="true"`.
pub fn attribute_property(
    name: &str,
    pattern: &Brace,
    nullable: bool,
    refs: &RefNames,
) -> Result<String> {
    ensure!(
        is_ncname(name),
        "XDTO property name {name:?} is not an XML NCName"
    );
    let items = pattern.as_list().context("a pattern is not a list")?;
    if items.first().and_then(Brace::as_str) != Some("Pattern") {
        bail!("not a type pattern");
    }
    // A defined-type identity is not a reference-table type. Native XDTO
    // describes the expanded domain: a single primitive/reference remains
    // typed, whereas a mixed domain is nillable. Use the same cycle-checked
    // iterative expansion as physical fields; no alias-depth cutoff.
    let item = if let Some(definitions) = refs.definitions {
        let expanded = definitions.expand(&items[1..])?;
        match expanded.as_slice() {
            [item] => *item,
            [] => bail!("the expanded pattern of {name} has no type"),
            _ => return Ok(nillable_property(name, nullable)),
        }
    } else {
        match &items[1..] {
            [item] => item,
            [] => bail!("the pattern of {name} has no type"),
            _ => return Ok(nillable_property(name, nullable)),
        }
    };
    let fields = item.as_list().context("a pattern item is not a list")?;
    let tag = fields
        .first()
        .and_then(Brace::as_str)
        .context("a pattern item has no tag")?;
    Ok(match tag {
        "B" => primitive_property(name, "xs:boolean", nullable),
        "S" => primitive_property(name, "xs:string", nullable),
        "N" => primitive_property(name, "xs:decimal", nullable),
        "D" => primitive_property(name, "xs:dateTime", nullable),
        "#" => {
            let id = fields
                .get(1)
                .and_then(Brace::as_atom)
                .context("a type item has no id")?
                .to_ascii_lowercase();
            if id == VALUE_STORAGE_TYPE {
                core_property(name, "ValueStorage", nullable)
            } else if id == UUID_TYPE {
                core_property(name, "UUID", nullable)
            } else if let Some(reference) = refs.get(&id) {
                ensure!(
                    is_ncname(reference),
                    "XDTO reference type {reference:?} is not an XML NCName"
                );
                reference_property(name, reference, nullable)
            } else {
                bail!(
                    "the type {id} of attribute {name} is neither a platform type nor a reference type of the configuration"
                )
            }
        }
        other => bail!("the pattern item {other:?} of attribute {name} is not mapped to XDTO"),
    })
}

/// What decides the standard properties of `DocumentObject.X`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DocumentShape {
    /// 0 number, 1 string. Only the string number is measured (all 25 documents of the corpus).
    pub number_type: i64,
}

/// The standard property lines of `DocumentObject.<name>`: `Ref`, `DeletionMark`, `Date`, `Number`, `Posted`.
pub fn document_standard_properties(name: &str, shape: DocumentShape) -> Vec<String> {
    let number_type = if shape.number_type == 0 {
        "xs:decimal"
    } else {
        "xs:string"
    };
    vec![
        reference_property("Ref", &format!("DocumentRef.{name}"), false),
        primitive_property("DeletionMark", "xs:boolean", false),
        primitive_property("Date", "xs:dateTime", false),
        primitive_property("Number", number_type, false),
        primitive_property("Posted", "xs:boolean", false),
    ]
}

/// Native ExchangePlanObject standard property sequence for non-empty code
/// and description lengths.
pub fn exchange_plan_standard_properties(name: &str) -> Vec<String> {
    vec![
        reference_property("Ref", &format!("ExchangePlanRef.{name}"), false),
        primitive_property("DeletionMark", "xs:boolean", false),
        primitive_property("Code", "xs:string", false),
        primitive_property("Description", "xs:string", false),
        primitive_property("SentNo", "xs:decimal", false),
        primitive_property("ReceivedNo", "xs:decimal", false),
        primitive_property("ThisNode", "xs:boolean", false),
    ]
}
