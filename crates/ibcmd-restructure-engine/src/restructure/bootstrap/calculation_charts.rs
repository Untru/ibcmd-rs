//! Closed, measured initial calculation charts.
use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    common::Header,
    export::ObjectNames,
    xml::{Element, MetadataXml},
    xml_names::is_ncname,
};
use ibcmd_restructure::{
    brace::Brace,
    schema::{
        DbSchema, FieldEntry, PhysicalTable, TableView, calculation_chart_entries,
        calculation_layout as l, physical_tables,
    },
    service_cache::TYPE_SET_ORDER,
};
use std::collections::BTreeSet;
use uuid::Uuid;

use crate::{
    restructure::{
        caches::{
            facts::ObjectFacts,
            help_props::HelpProps,
            names_tables::{NamesTables, NewTable},
            order::iteration_order,
            registry::initial_class,
            root::{Collection, kind_of_class},
            synonyms::Synonyms,
            type_index::{Entry, Section, TypeSlot},
            type_sets::TypeSets,
            xdto_types::{InitialObject, RefNames, attribute_property, calculation_chart_xdto},
        },
        common::CommonAttributes,
        entry::{RefTables, pattern_types},
        names::DbNames,
        plan::Running,
    },
    si::NewRecord,
};

pub(super) const KIND: &str = l::CHART_KIND;
pub(super) fn identity(names: &ObjectNames, expected: &[(&str, u32)]) -> Result<Vec<TypeSlot>> {
    ensure!(
        names.children.is_empty()
            && names.type_definition.is_none()
            && names.types.len() == expected.len(),
        "unrepresented calculation descriptor generated/member graph"
    );
    let mut slots = Vec::new();
    let mut ids = BTreeSet::new();
    for (category, index) in expected {
        let mut matches = names.types.iter().filter(|n| n.category == *category);
        let generated = matches
            .next()
            .context("calculation generated category missing")?;
        ensure!(
            matches.next().is_none(),
            "duplicate calculation generated category"
        );
        for id in [&generated.type_id, &generated.value_id] {
            ensure!(
                crate::text::is_uuid_text(id),
                "invalid calculation generated UUID spelling"
            );
            let value = Uuid::parse_str(id)?;
            ensure!(
                !value.is_nil()
                    && ids.insert(value)
                    && TYPE_SET_ORDER
                        .iter()
                        .all(|reserved| Uuid::parse_str(reserved).ok() != Some(value)),
                "calculation generated identity is nil, aliased or reserved"
            );
        }
        slots.push(TypeSlot {
            type_id: generated.type_id.clone(),
            value_id: generated.value_id.clone(),
            index: *index,
        });
    }
    Ok(slots)
}
pub(super) fn flag(props: &Element, name: &str) -> Result<bool> {
    props
        .child_text(name)
        .with_context(|| format!("missing calculation {name}"))?
        .parse::<bool>()
        .with_context(|| format!("invalid calculation {name}"))
}
fn length(props: &Element, name: &str) -> Result<u32> {
    let value = props
        .child_text(name)
        .with_context(|| format!("missing calculation {name}"))?
        .parse::<u32>()?;
    ensure!(
        value > 0 && value < 0x8000_0000,
        "unrepresented calculation string length"
    );
    Ok(value)
}
pub(super) fn validate_empty(props: &Element, properties: &[&str]) -> Result<()> {
    for name in properties {
        ensure!(
            props
                .child(name)
                .is_some_and(|v| v.children.is_empty() && v.text.is_empty()),
            "unmeasured calculation descriptor property {name}"
        );
    }
    Ok(())
}
pub(super) fn validate_shared(
    uuid: &str,
    common: &CommonAttributes,
    standard: &[&str],
) -> Result<()> {
    let mut names = standard
        .iter()
        .map(|n| n.to_ascii_lowercase())
        .collect::<BTreeSet<_>>();
    for field in common.applying(uuid) {
        ensure!(
            field.indexing == 0 && !field.separates_data,
            "unmeasured indexed/separated calculation shared field"
        );
        ensure!(
            is_ncname(&field.name) && names.insert(field.name.to_lowercase()),
            "duplicate or invalid calculation XDTO property"
        );
    }
    Ok(())
}
// Chart member phases allocate the first shared field before their own
// displacement relation; other covered owners may already have allocated it.
pub(super) fn shared_fields(
    uuid: &str,
    names: &DbNames,
    refs: &RefTables,
    common: &CommonAttributes,
) -> Result<Vec<FieldEntry>> {
    common
        .applying(uuid)
        .into_iter()
        .map(|field| {
            let number = names
                .number_of(&field.uuid, "Fld")
                .context("missing calculation chart shared field")?;
            Ok(FieldEntry::new(
                &format!("Fld{number}"),
                false,
                pattern_types(&field.pattern, refs)?,
            ))
        })
        .collect()
}
pub(super) fn shared_xdto(
    uuid: &str,
    common: &CommonAttributes,
    refs: &RefNames,
) -> Result<Vec<String>> {
    common
        .applying(uuid)
        .into_iter()
        .map(|field| attribute_property(&field.name, &field.pattern, false, refs))
        .collect()
}

pub(super) struct Chart {
    pub facts: ObjectFacts,
    slots: Vec<TypeSlot>,
    code_length: u32,
    description_length: u32,
    action_period: bool,
    include_help: bool,
    standard_commands: bool,
}
pub(super) fn decode(
    xml: &[u8],
    header: Header,
    tree: &Brace,
    names: ObjectNames,
) -> Result<Chart> {
    let facts = ObjectFacts::parse(KIND, tree)?;
    let model = MetadataXml::parse(xml)?;
    let object = model.object()?;
    let props = object
        .child("Properties")
        .context("calculation chart Properties")?;
    ensure!(
        facts.uuid == header.uuid
            && facts.uuid == names.uuid
            && facts.name == header.name
            && facts.sections.is_empty()
            && object
                .child("ChildObjects")
                .is_some_and(|c| c.children.is_empty()),
        "calculation chart identity or own children are unrepresented"
    );
    validate_empty(props, l::CHART_EMPTY_PROPERTIES)?;
    ensure!(
        props.child_text("CodeType") == Some(l::CODE_TYPE)
            && props.child_text("CodeAllowedLength") == Some(l::CODE_LENGTH_KIND)
            && props.child_text("DependenceOnCalculationTypes") == Some(l::NO_DEPENDENCE)
            && props.child_text("DataHistory") == Some(l::NO_DATA_HISTORY),
        "unmeasured calculation chart code/dependence/history layout"
    );
    let slots = identity(&names, l::CHART_GENERATED)?;
    for (slot, (category, _)) in slots.iter().zip(l::CHART_GENERATED) {
        let raw = facts.generated_type(category)?;
        ensure!(
            raw.type_id == slot.type_id && raw.value_id == slot.value_id,
            "calculation chart descriptor/cache type identity differs"
        );
    }
    Ok(Chart {
        facts,
        slots,
        code_length: length(props, "CodeLength")?,
        description_length: length(props, "DescriptionLength")?,
        action_period: flag(props, "ActionPeriodUse")?,
        include_help: flag(props, "IncludeHelpInContents")?,
        standard_commands: flag(props, "UseStandardCommands")?,
    })
}
impl Chart {
    pub(super) fn record(
        &self,
        classes: &mut Vec<String>,
        configuration: &str,
    ) -> Result<NewRecord> {
        Ok(NewRecord {
            uuid: self.facts.uuid.clone(),
            parent: configuration.into(),
            kind: initial_class(classes, l::CHART_CLASS)?,
            name: self.facts.name.clone(),
            synonyms: super::escaped_synonyms(self.facts.synonym.clone()),
            flags: (
                u8::from(self.include_help),
                u8::from(self.standard_commands),
            ),
        })
    }
    pub(super) fn bind(&self, common: &CommonAttributes) -> Result<()> {
        validate_shared(&self.facts.uuid, common, l::CHART_XDTO_PROPERTIES)
    }
    pub(super) fn allocation_count(&self) -> usize {
        1 + usize::from(self.action_period)
    }
    pub(super) fn allocate_main(&self, running: &mut Running) -> Result<()> {
        running.allocate(&self.facts.uuid, l::CHART_TABLE)?;
        Ok(())
    }
    pub(super) fn allocate_displacement(&self, running: &mut Running) -> Result<()> {
        if self.action_period {
            running.allocate(&self.facts.uuid, l::DISPLACEMENT_TABLE)?;
        }
        Ok(())
    }
    pub(super) fn append_names(&self, names: &DbNames, tables: &mut NamesTables) -> Result<()> {
        tables.entries.push(
            NewTable {
                kind: KIND,
                name: &self.facts.name,
                object: &self.facts.uuid,
                table_number: names
                    .number_of(&self.facts.uuid, l::CHART_TABLE)
                    .context("calculation chart number missing")?,
                ref_type_id: &self.facts.generated_type("Ref")?.type_id,
                predecessor: None,
                successor: None,
            }
            .entry()?,
        );
        Ok(())
    }
    pub(super) fn append_tables(
        &self,
        names: &DbNames,
        refs: &RefTables,
        common: &CommonAttributes,
        schema: &mut DbSchema,
        tables: &mut Vec<PhysicalTable>,
    ) -> Result<()> {
        let shared = shared_fields(&self.facts.uuid, names, refs, common)?;
        let number = names
            .number_of(&self.facts.uuid, l::CHART_TABLE)
            .context("calculation chart number missing")?;
        let displacement = names.number_of(&self.facts.uuid, l::DISPLACEMENT_TABLE);
        for entry in calculation_chart_entries(
            number,
            displacement,
            self.code_length,
            self.description_length,
            self.action_period,
            &shared,
        )? {
            tables.extend(physical_tables(&TableView::new(&entry)?)?);
            schema.append_initial(entry)?;
        }
        Ok(())
    }
    pub(super) fn xdto<'a>(
        &'a self,
        common: &CommonAttributes,
        refs: &RefNames,
        singleton_chart_domain: bool,
    ) -> Result<InitialObject<'a>> {
        calculation_chart_xdto(
            &self.facts.name,
            self.action_period,
            singleton_chart_domain,
            shared_xdto(&self.facts.uuid, common, refs)?,
        )
    }
}

fn section<'a>(
    class: &str,
    owners: impl Iterator<Item = (&'a str, &'a [TypeSlot])>,
) -> Result<Option<Section>> {
    let entries = owners.collect::<Vec<_>>();
    if entries.is_empty() {
        return Ok(None);
    }
    let order = iteration_order(entries.iter().map(|(id, _)| *id))?;
    let map = entries
        .into_iter()
        .collect::<std::collections::BTreeMap<_, _>>();
    Ok(Some(Section {
        class: class.into(),
        entries: order
            .into_iter()
            .map(|id| Entry {
                object: id.into(),
                types: map[id].to_vec(),
            })
            .collect(),
    }))
}
pub(super) fn append_caches(
    charts: &[Chart],
    registers: &[super::calculation_registers::Register],
    all: &[Collection],
    sections: &mut Vec<Section>,
    sets: &mut TypeSets,
    synonyms: &mut Synonyms,
    help: &mut HelpProps,
) -> Result<()> {
    sections.extend(section(
        l::CHART_CLASS,
        charts
            .iter()
            .map(|c| (c.facts.uuid.as_str(), c.slots.as_slice())),
    )?);
    sections.extend(section(
        l::REGISTER_CLASS,
        registers
            .iter()
            .map(|r| (r.header.uuid.as_str(), r.slots.as_slice())),
    )?);
    for chart in charts {
        let facts = &chart.facts;
        sets.add_object(
            KIND,
            &chart
                .slots
                .iter()
                .map(|s| (s.index, s.type_id.clone()))
                .collect::<Vec<_>>(),
        )?;
        help.entries
            .push(HelpProps::calculation_chart_entry(facts)?);
        for property in l::CHART_PRESENTATIONS {
            let pairs = facts.localized(property)?;
            if !pairs.is_empty() {
                synonyms.add_initial_object(property, &facts.uuid, &pairs, all, &kind_of_class)?;
            }
        }
    }
    for register in registers {
        sets.add_object(
            l::REGISTER_KIND,
            &register
                .slots
                .iter()
                .map(|s| (s.index, s.type_id.clone()))
                .collect::<Vec<_>>(),
        )?;
        for (property, pairs) in &register.presentations {
            if !pairs.is_empty() {
                synonyms.add_initial_object(
                    property,
                    &register.header.uuid,
                    pairs,
                    all,
                    &kind_of_class,
                )?;
            }
        }
    }
    Ok(())
}
