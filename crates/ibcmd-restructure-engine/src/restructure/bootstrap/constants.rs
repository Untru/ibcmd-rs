//! Verified first-publication Constant descriptors and singleton relations.

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::types::builtin_type_qname;
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext, brace::Brace, common::Header, export::ObjectNames, localized,
    types::type_pattern, xml::MetadataXml,
};
use ibcmd_restructure::{
    initial::InitialTableRows,
    schema::{DbSchema, PhysicalTable},
    service_cache::{
        CONSTANT_CLASS, CONSTANT_EXTENDED_PRESENTATION, CONSTANT_GENERATED_CATEGORIES,
        CONSTANT_KIND, CONSTANT_TABLE_KIND, CONSTANT_VALUE_KIND, TYPE_SET_ORDER,
    },
};

use crate::restructure::{
    caches::{
        facts::localized_pairs,
        names_tables::{Entry, NamesTables, TableRef},
        order::iteration_order,
        root::Collection,
        synonyms::Synonyms,
        type_index::{Entry as TypeEntry, Section, TypeSlot},
        type_sets::TypeSets,
    },
    entry::RefTables,
    names::DbNames,
};

pub(super) struct Constant {
    pub uuid: String,
    pub name: String,
    pub use_standard_commands: bool,
    pattern: Brace,
    slots: Vec<TypeSlot>,
    presentation: Vec<(String, String)>,
    explanation: Vec<(String, String)>,
}

impl Constant {
    pub(super) fn type_pattern(&self) -> &Brace {
        &self.pattern
    }
}

pub(super) fn decode(
    xml: &[u8],
    header: &Header,
    names: ObjectNames,
    compiler: &DescriptorContext,
) -> Result<Constant> {
    ensure!(
        names.children.is_empty() && names.type_definition.is_none(),
        "constant has an unrepresented owned descriptor"
    );
    let doc = MetadataXml::parse(xml)?;
    let props = doc
        .object()?
        .child("Properties")
        .context("constant properties")?;
    ensure!(
        props.child_text("DefaultForm").is_some_and(str::is_empty)
            && props.child_text("DataHistory") == Some("DontUse"),
        "unmeasured initial constant form or history service consequences"
    );
    let pattern = type_pattern(props.child("Type"), compiler)?;
    let expected = CONSTANT_GENERATED_CATEGORIES;
    ensure!(
        names.types.len() == expected.len(),
        "constant has unmeasured generated type count"
    );
    let mut slots = Vec::new();
    for (index, (generated, (category, prefix))) in names.types.iter().zip(expected).enumerate() {
        ensure!(
            generated.category == *category
                && generated.name == format!("{prefix}.{}", header.name),
            "constant generated type order differs"
        );
        for value in [&generated.type_id, &generated.value_id] {
            let id = super::wire_uuid(value)?;
            let builtin = builtin_type_qname(&id.to_string()).is_some();
            ensure!(
                TYPE_SET_ORDER
                    .iter()
                    .all(|reserved| !reserved.eq_ignore_ascii_case(value))
                    && !builtin,
                "constant generated identity aliases a reserved platform identity"
            );
        }
        slots.push(TypeSlot {
            type_id: generated.type_id.clone(),
            value_id: generated.value_id.clone(),
            index: u32::try_from(index)?,
        });
    }
    Ok(Constant {
        uuid: header.uuid.clone(),
        name: header.name.clone(),
        use_standard_commands: props
            .child_text("UseStandardCommands")
            .context("constant standard commands flag")?
            .parse()?,
        pattern,
        slots,
        presentation: localized_pairs(&localized(props.child(CONSTANT_EXTENDED_PRESENTATION)))?,
        explanation: localized_pairs(&localized(props.child("Explanation")))?,
    })
}

pub(super) fn append_names(
    constants: &[Constant],
    names: &DbNames,
    configuration: &str,
    tables: &mut NamesTables,
) -> Result<()> {
    if constants.is_empty() {
        return Ok(());
    }
    let mut entries = Vec::new();
    for constant in constants {
        let number = names
            .number_of(&constant.uuid, CONSTANT_TABLE_KIND)
            .context("constant table number missing")?;
        entries.push(Entry {
            name: format!("{CONSTANT_KIND}.{}", constant.name),
            russian_name: format!("Константа.{}", constant.name),
            object: constant.uuid.clone(),
            a: 1,
            b: 0,
            table: Some(TableRef {
                sql: format!("{CONSTANT_TABLE_KIND}{number}"),
                number,
                type_id: crate::metadata_model::brace::NIL_UUID.into(),
            }),
        });
    }
    entries.push(Entry {
        name: "Constants".into(),
        russian_name: "Константы".into(),
        object: configuration.into(),
        a: 3,
        b: 1,
        table: None,
    });
    entries.append(&mut tables.entries);
    tables.entries = entries;
    Ok(())
}

pub(super) fn append_tables(
    constants: &[Constant],
    names: &DbNames,
    refs: &RefTables,
    schema: &mut DbSchema,
    tables: &mut Vec<PhysicalTable>,
    rows: &mut Vec<InitialTableRows>,
) -> Result<()> {
    for item in constants {
        let number = names
            .number_of(&item.uuid, CONSTANT_TABLE_KIND)
            .context("constant table missing")?;
        let field = names
            .number_of(&item.uuid, CONSTANT_VALUE_KIND)
            .context("constant value field missing")?;
        let types = physical_types(item, refs)?;
        let relation = ibcmd_restructure::initial::constant(number, field, types)?;
        // Preserve the current ordinary first planner's C/D/Enum insertion
        // contract, including existing ConfigChngR placement.
        schema.insert_rebuilt(relation.schema_entry);
        tables.push(relation.records.definition().clone());
        rows.push(relation.records);
    }
    Ok(())
}

pub(super) fn boolean_store(constant: &Constant, refs: &RefTables) -> Result<bool> {
    let types = physical_types(constant, refs)?;
    let field = ibcmd_restructure::schema::FieldEntry::new("Value", false, types);
    let columns = ibcmd_restructure::schema::field_columns(&field)?;
    Ok(
        matches!(columns.as_slice(),[column] if column.sql_type==ibcmd_restructure::schema::SqlType::Boolean),
    )
}

fn physical_types(
    constant: &Constant,
    refs: &RefTables,
) -> Result<Vec<ibcmd_restructure::schema::TypeEntry>> {
    let pattern = constant
        .pattern
        .as_list()
        .context("constant has no type pattern")?;
    let (_, items) = pattern
        .split_first()
        .context("constant type pattern is empty")?;
    let effective = refs.expand(items)?;
    ibcmd_restructure::initial::validate_constant_pattern_items(&effective)?;
    crate::restructure::entry::pattern_types(&constant.pattern, refs)
}

pub(super) fn append_caches(
    constants: &[Constant],
    collections: &[Collection],
    sections: &mut Vec<Section>,
    sets: &mut TypeSets,
    synonyms: &mut Synonyms,
) -> Result<()> {
    if constants.is_empty() {
        return Ok(());
    }
    for item in constants {
        sets.add_object(
            CONSTANT_KIND,
            &item
                .slots
                .iter()
                .map(|slot| (slot.index, slot.type_id.clone()))
                .collect::<Vec<_>>(),
        )?;
        for (property, pairs) in [
            (CONSTANT_EXTENDED_PRESENTATION, &item.presentation),
            ("Explanation", &item.explanation),
        ] {
            if !pairs.is_empty() {
                synonyms.add_initial_object(
                    property,
                    &item.uuid,
                    pairs,
                    collections,
                    &crate::restructure::caches::root::kind_of_class,
                )?;
            }
        }
    }
    let entries = iteration_order(constants.iter().map(|item| item.uuid.as_str()))?
        .into_iter()
        .map(|id| {
            let constant = constants
                .iter()
                .find(|item| item.uuid == id)
                .context("constant type owner missing")?;
            Ok(TypeEntry {
                object: id.into(),
                types: constant.slots.clone(),
            })
        })
        .collect::<Result<_>>()?;
    sections.push(Section {
        class: CONSTANT_CLASS.into(),
        entries,
    });
    Ok(())
}

pub(super) fn append_xdto(
    constants: &[Constant],
    refs: &crate::restructure::caches::xdto_types::RefNames<'_>,
    model: &mut crate::restructure::caches::xdto_types::XdtoModel,
) -> Result<()> {
    for constant in constants {
        let value = crate::restructure::caches::xdto_types::attribute_property(
            "Value",
            &constant.pattern,
            false,
            refs,
        )?;
        model.append_initial_constant(&constant.name, &value)?;
    }
    Ok(())
}
