//! Closed initial characteristic-chart service and physical model.
use anyhow::{Context, Result, ensure};
use std::collections::BTreeSet;
use uuid::Uuid;

use ibcmd_metadata_model::metadata_model::{
    common::Header, export::ObjectNames, xml::MetadataXml, xml_names::is_ncname,
};
use ibcmd_restructure::{
    brace::Brace,
    schema::{
        DbSchema, FieldEntry, PhysicalTable, TableView, characteristic_chart_entry,
        characteristic_chart_layout as l, physical_tables,
    },
    service_cache::TYPE_SET_ORDER,
};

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
            xdto_types::{
                Family, InitialObject, RefNames, attribute_property,
                characteristic_chart_standard_properties,
            },
        },
        common::CommonAttributes,
        entry::{RefTables, attribute_pattern_types},
        names::DbNames,
        plan::Running,
    },
    si::NewRecord,
};

pub(super) const KIND: &str = l::KIND;

pub(super) struct Chart {
    pub facts: ObjectFacts,
    pub generated_identities: BTreeSet<Uuid>,
    slots: Vec<TypeSlot>,
    characteristic_type: String,
    pattern: Vec<Brace>,
    hierarchical: bool,
    fixed_code: bool,
    code_length: u32,
    description_length: u32,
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
    ensure!(
        is_ncname(&format!("{}.{}", l::REFERENCE_XDTO, facts.name))
            && is_ncname(&format!("{}.{}", l::OBJECT_XDTO, facts.name)),
        "invalid characteristic chart XDTO type name"
    );
    let model = MetadataXml::parse(xml)?;
    let object = model.object()?;
    let props = object
        .child("Properties")
        .context("characteristic chart Properties")?;
    ensure!(
        facts.uuid == header.uuid
            && facts.uuid == names.uuid
            && facts.name == header.name
            && names.children.is_empty()
            && facts.sections.is_empty()
            && object
                .child("ChildObjects")
                .is_some_and(|c| c.children.is_empty()),
        "characteristic chart has unrepresented identity or own children"
    );
    for property in [
        "CharacteristicExtValues",
        "Characteristics",
        "BasedOn",
        "DataLockFields",
        "DefaultObjectForm",
        "DefaultFolderForm",
        "DefaultListForm",
        "DefaultChoiceForm",
        "DefaultFolderChoiceForm",
        "AuxiliaryObjectForm",
        "AuxiliaryFolderForm",
        "AuxiliaryListForm",
        "AuxiliaryChoiceForm",
        "AuxiliaryFolderChoiceForm",
    ] {
        ensure!(
            props
                .child(property)
                .is_some_and(|value| value.children.is_empty() && value.text.is_empty()),
            "initial characteristic chart {property} has an unrepresented consequence"
        );
    }
    ensure!(
        props.child_text("DataHistory") == Some(l::NO_HISTORY)
            && props.child_text("CodeSeries") == Some(l::WHOLE_CHART_CODE_SERIES),
        "unmeasured characteristic chart history or code series"
    );
    let flag = |key: &str| -> Result<bool> {
        Ok(props
            .child_text(key)
            .with_context(|| format!("missing {key}"))?
            .parse()?)
    };
    let hierarchical = flag("Hierarchical")?;
    ensure!(
        !hierarchical || flag("FoldersOnTop")?,
        "unmeasured characteristic chart hierarchical folder ordering"
    );
    let code_length = u32::try_from(facts.number("CodeLength")?)?;
    let description_length = u32::try_from(facts.number("DescriptionLength")?)?;
    ensure!(
        code_length > 0 && description_length > 0,
        "unmeasured zero characteristic chart code or description length"
    );
    let fixed_code = match props.child_text("CodeAllowedLength") {
        Some(l::FIXED_CODE) => true,
        Some(l::VARIABLE_CODE) => false,
        _ => anyhow::bail!("unknown characteristic chart code length kind"),
    };
    let pattern = names
        .type_definition
        .context("missing declared characteristic type pattern")?;
    let Some([tag, member]) = pattern.as_list() else {
        anyhow::bail!("unmeasured characteristic chart type pattern");
    };
    let Some([string, length, qualifier]) = member.as_list() else {
        anyhow::bail!("unmeasured characteristic chart type pattern");
    };
    // A bounded variable string is the currently witnessed domain. The
    // declared qualifier is retained, not replaced with the fixture length.
    ensure!(
        tag.as_str() == Some(l::PATTERN_TAG)
            && string.as_str() == Some(l::STRING_TAG)
            && length
                .as_atom()
                .and_then(|value| value.parse::<u32>().ok())
                .is_some_and(|len| len > 0)
            && qualifier == &Brace::num(1),
        "unmeasured characteristic chart type pattern"
    );
    ensure!(
        facts.generated.len() == l::DESCRIPTOR_GENERATED.len(),
        "characteristic chart generated type count differs"
    );
    let mut generated_identities = BTreeSet::new();
    for (generated, category) in facts.generated.iter().zip(l::DESCRIPTOR_GENERATED) {
        ensure!(
            generated.category == *category,
            "characteristic chart generated category differs"
        );
        for identity in [&generated.type_id, &generated.value_id] {
            let identity = Uuid::parse_str(identity)?;
            ensure!(
                !identity.is_nil()
                    && generated_identities.insert(identity)
                    && TYPE_SET_ORDER
                        .iter()
                        .all(|reserved| Uuid::parse_str(reserved).ok() != Some(identity)),
                "characteristic chart generated identity is nil, aliased or reserved"
            );
        }
    }
    let slots = l::TYPE_INDEX_GENERATED
        .iter()
        .map(|(category, index)| {
            let generated = facts.generated_type(category)?;
            Ok(TypeSlot {
                type_id: generated.type_id.clone(),
                value_id: generated.value_id.clone(),
                index: *index,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let listed = names
        .types
        .iter()
        .flat_map(|g| [&g.type_id, &g.value_id])
        .map(|id| Uuid::parse_str(id))
        .collect::<std::result::Result<BTreeSet<_>, _>>()?;
    ensure!(
        listed == generated_identities && names.types.len() * 2 == generated_identities.len(),
        "generated characteristic graph differs"
    );
    let characteristic_type = facts.generated_type("Characteristic")?.type_id.clone();
    Ok(Chart {
        facts,
        generated_identities,
        slots,
        characteristic_type,
        pattern: vec![member.clone()],
        hierarchical,
        fixed_code,
        code_length,
        description_length,
        include_help: flag("IncludeHelpInContents")?,
        standard_commands: flag("UseStandardCommands")?,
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
            parent: configuration.to_owned(),
            kind: initial_class(classes, l::CLASS)?,
            name: self.facts.name.clone(),
            synonyms: super::escaped_synonyms(self.facts.synonym.clone()),
            flags: (
                u8::from(self.include_help),
                u8::from(self.standard_commands),
            ),
        })
    }
    pub(super) fn bind(&self, common: &CommonAttributes) -> Result<()> {
        let mut names = l::STANDARD_XDTO_PROPERTIES
            .iter()
            .filter(|property| self.hierarchical || !property.hierarchy_only)
            .map(|property| property.name.to_lowercase())
            .collect::<BTreeSet<_>>();
        for field in common.applying(&self.facts.uuid) {
            ensure!(
                field.indexing == 0 && !field.separates_data,
                "unmeasured indexed or separated characteristic chart common attribute"
            );
            ensure!(
                is_ncname(&field.name) && names.insert(field.name.to_lowercase()),
                "duplicate or invalid characteristic chart XDTO property"
            );
        }
        Ok(())
    }
    pub(super) fn allocate_main(&self, running: &mut Running) -> Result<()> {
        running.allocate(&self.facts.uuid, l::TABLE_KIND)?;
        Ok(())
    }
    pub(super) fn require_existing_shared_names(
        &self,
        names: &DbNames,
        common: &CommonAttributes,
    ) -> Result<()> {
        for field in common.applying(&self.facts.uuid) {
            ensure!(
                names.number_of(&field.uuid, "Fld").is_some(),
                "unmeasured characteristic chart first common field allocation"
            );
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
                    .number_of(&self.facts.uuid, l::TABLE_KIND)
                    .context("characteristic chart table number missing")?,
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
        let mut shared = Vec::new();
        for field in common.applying(&self.facts.uuid) {
            let number = names
                .number_of(&field.uuid, "Fld")
                .context("chart common field number missing")?;
            shared.push(FieldEntry::new(
                &format!("Fld{number}"),
                false,
                attribute_pattern_types(&field.name, &field.pattern, refs)?,
            ));
        }
        let entry = characteristic_chart_entry(
            names
                .number_of(&self.facts.uuid, l::TABLE_KIND)
                .context("characteristic chart table number missing")?,
            self.hierarchical,
            self.code_length,
            self.fixed_code,
            self.description_length,
            shared,
        )?;
        tables.extend(physical_tables(&TableView::new(&entry)?)?);
        schema.append_initial(entry)?;
        Ok(())
    }
    pub(super) fn xdto<'a>(
        &'a self,
        common: &CommonAttributes,
        refs: &RefNames,
    ) -> Result<InitialObject<'a>> {
        let attribute_lines = common
            .applying(&self.facts.uuid)
            .into_iter()
            .map(|field| attribute_property(&field.name, &field.pattern, false, refs))
            .collect::<Result<Vec<_>>>()?;
        Ok(InitialObject {
            family: Family::CharacteristicChart,
            name: &self.facts.name,
            standard_lines: characteristic_chart_standard_properties(
                &self.facts.name,
                self.hierarchical,
            ),
            attribute_lines,
            section_blocks: Vec::new(),
        })
    }
}

pub(super) fn append_caches(
    charts: &[Chart],
    all: &[Collection],
    sections: &mut Vec<Section>,
    sets: &mut TypeSets,
    synonyms: &mut Synonyms,
    help: &mut HelpProps,
) -> Result<()> {
    if charts.is_empty() {
        return Ok(());
    }
    let order = iteration_order(charts.iter().map(|chart| chart.facts.uuid.as_str()))?;
    sections.push(Section {
        class: l::CLASS.to_owned(),
        entries: order
            .into_iter()
            .map(|uuid| {
                let chart = charts
                    .iter()
                    .find(|c| c.facts.uuid == uuid)
                    .context("missing characteristic chart type-index owner")?;
                Ok(Entry {
                    object: chart.facts.uuid.clone(),
                    types: chart.slots.clone(),
                })
            })
            .collect::<Result<Vec<_>>>()?,
    });
    let at = sets
        .sets
        .iter()
        .position(|(key, _)| key == l::OBJECT_SET)
        .context("missing characteristic chart object set")?
        + 1;
    let mut patterns = Vec::new();
    for chart in charts {
        let facts = &chart.facts;
        sets.add_object(
            KIND,
            &chart
                .slots
                .iter()
                .map(|slot| (slot.index, slot.type_id.clone()))
                .collect::<Vec<_>>(),
        )?;
        ensure!(
            !sets
                .sets
                .iter()
                .any(|(key, _)| key.eq_ignore_ascii_case(&chart.characteristic_type)),
            "duplicate characteristic chart pattern identity"
        );
        patterns.push((chart.characteristic_type.clone(), chart.pattern.clone()));
        help.entries
            .push(HelpProps::characteristic_chart_entry(facts)?);
        for property in l::PRESENTATIONS {
            let pairs = facts.localized(property)?;
            if !pairs.is_empty() {
                synonyms.add_initial_object(property, &facts.uuid, &pairs, all, &kind_of_class)?;
            }
        }
    }
    sets.sets.splice(at..at, patterns);
    Ok(())
}
