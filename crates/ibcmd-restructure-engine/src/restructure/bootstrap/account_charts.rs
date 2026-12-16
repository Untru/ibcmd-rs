//! Initial account-chart relations and services, with a closed measured
//! descriptor graph and the measured legacy predefined account.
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
                Family, InitialObject, RefNames, account_chart_standard_properties,
                attribute_property,
            },
        },
        common::CommonAttributes,
        entry::{RefTables, pattern_types},
        names::DbNames,
        plan::Running,
    },
    si::NewRecord,
};
use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    bodies_predefined::{PredefinedAccount, predefined_suffix, verified_legacy_account},
    brace::parse_row_strict,
    common::Header,
    export::ObjectNames,
    xml::MetadataXml,
    xml_names::is_ncname,
};
use ibcmd_restructure::{
    brace::Brace,
    configuration_service::inflate_complete_row,
    initial::{InitialTableRows, InitialValue},
    schema::{
        DbSchema, FieldEntry, PhysicalTable, TableView, account_chart_entry,
        account_chart_layout as l, legacy_account_chart_entry, physical_tables,
    },
    service_cache::TYPE_SET_ORDER,
};
use std::collections::BTreeSet;
use uuid::Uuid;

pub(super) const KIND: &str = l::KIND;
pub(super) struct AccountChart {
    pub facts: ObjectFacts,
    slots: Vec<TypeSlot>,
    code_length: u32,
    description_length: u32,
    order_length: u32,
    include_help: bool,
    standard_commands: bool,
    predefined: Option<PredefinedAccount>,
    legacy: bool,
}

pub(super) fn decode(
    xml: &[u8],
    header: Header,
    tree: &Brace,
    names: ObjectNames,
    compiler: &DescriptorContext,
    staged: &std::collections::BTreeMap<String, &Vec<u8>>,
) -> Result<AccountChart> {
    let facts = ObjectFacts::parse(KIND, tree)?;
    ensure!(
        is_ncname(&format!("{}.{}", l::REFERENCE_XDTO, facts.name))
            && is_ncname(&format!("{}.{}", l::OBJECT_XDTO, facts.name)),
        "invalid account chart XDTO type name"
    );
    let model = MetadataXml::parse(xml)?;
    let object = model.object()?;
    let props = object
        .child("Properties")
        .context("account chart properties")?;
    ensure!(
        facts.uuid == header.uuid
            && facts.uuid == names.uuid
            && facts.name == header.name
            && names.type_definition.is_none()
            && names.children.is_empty()
            && facts.sections.is_empty()
            && object
                .child("ChildObjects")
                .is_some_and(|c| c.children.is_empty()),
        "account chart has unrepresented identity or child objects"
    );
    ensure!(
        facts.number("MaxExtDimensionCount")? == 0,
        "unmeasured account chart extra dimensions"
    );
    for property in [
        "ExtDimensionTypes",
        "BasedOn",
        "Characteristics",
        "DataLockFields",
        "CodeMask",
        "DefaultObjectForm",
        "DefaultListForm",
        "DefaultChoiceForm",
        "AuxiliaryObjectForm",
        "AuxiliaryListForm",
        "AuxiliaryChoiceForm",
    ] {
        ensure!(
            props
                .child(property)
                .is_some_and(|value| value.children.is_empty() && value.text.is_empty()),
            "initial account chart {property} has an unrepresented consequence"
        );
    }
    ensure!(
        props.child_text("DataHistory") == Some(l::NO_HISTORY)
            && props
                .child_text("CodeSeries")
                .is_some_and(|value| l::CODE_SERIES.contains(&value)),
        "unmeasured account chart history or code series"
    );
    let code_length = u32::try_from(facts.number("CodeLength")?)?;
    let description_length = u32::try_from(facts.number("DescriptionLength")?)?;
    let order_length = u32::try_from(facts.number("OrderLength")?)?;
    ensure!(
        code_length > 0 && description_length > 0,
        "unmeasured zero account chart code or description length"
    );
    let flag = |key: &str| -> Result<bool> {
        Ok(props
            .child_text(key)
            .with_context(|| format!("missing {key}"))?
            .parse()?)
    };
    ensure!(
        facts.generated.len() == l::GENERATED.len(),
        "account chart generated pair count differs"
    );
    let mut generated_identities = BTreeSet::new();
    for (generated, category) in facts.generated.iter().zip(l::GENERATED) {
        ensure!(
            generated.category == *category,
            "account chart generated descriptor categories differ"
        );
        for id in [&generated.type_id, &generated.value_id] {
            let identity = Uuid::parse_str(id)?;
            ensure!(
                !identity.is_nil()
                    && generated_identities.insert(identity)
                    && TYPE_SET_ORDER
                        .iter()
                        .all(|reserved| Uuid::parse_str(reserved).ok() != Some(identity)),
                "account chart generated identity nil, aliased or reserved"
            );
        }
    }
    // Native cache order is named and independently measured: do not infer
    // category numbers from the raw descriptor slot indices.
    let slots = l::GENERATED
        .iter()
        .enumerate()
        .map(|(index, category)| {
            let generated = facts.generated_type(category)?;
            Ok(TypeSlot {
                type_id: generated.type_id.clone(),
                value_id: generated.value_id.clone(),
                index: index as u32,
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
        "account chart generated graph differs"
    );
    let suffix = predefined_suffix(KIND).context("missing account predefined asset route")?;
    let predefined = staged
        .get(&format!("{}.{suffix}", facts.uuid))
        .map(|blob| {
            let raw = parse_row_strict(&inflate_complete_row(blob)?)?;
            verified_legacy_account(object, compiler, &raw)
        })
        .transpose()?;
    Ok(AccountChart {
        predefined,
        legacy: false,
        facts,
        slots,
        code_length,
        description_length,
        order_length,
        include_help: flag("IncludeHelpInContents")?,
        standard_commands: flag("UseStandardCommands")?,
    })
}

/// A generated rowversion must be tied to exactly one new record.
/// Each measured legacy graph contains at most one populated chart.
pub(super) fn bind_legacy(
    charts: &mut [AccountChart],
    compatibility: u32,
    file_854_compat_8327: bool,
    identities: &mut BTreeSet<Uuid>,
    seed: Option<super::exchange_plan::Seed>,
    postgres: bool,
) -> Result<Option<InitialValue>> {
    let legacy = ibcmd_metadata_model::metadata_model::root::export::version_text(compatibility)
        == l::LEGACY_COMPATIBILITY;
    let mut rowversion = None;
    let mut seen = false;
    for chart in charts {
        chart.legacy = legacy;
        let Some(account) = &chart.predefined else {
            continue;
        };
        ensure!(
            (legacy || file_854_compat_8327) && !seen,
            "unsupported predefined account compatibility or graph"
        );
        let id = super::wire_uuid(&account.id)?;
        ensure!(
            identities.insert(id),
            "predefined account aliases another metadata identity"
        );
        seen = true;
        // At compatibility 8.3.27 the file database keeps predefined
        // accounts in metadata only until the first application session.
        if !legacy {
            continue;
        }
        rowversion = Some(match seed {
            Some(super::exchange_plan::Seed::File(_)) => InitialValue::FileRowVersion,
            Some(super::exchange_plan::Seed::SqlServer(_)) => InitialValue::SqlServerRowVersion,
            Some(super::exchange_plan::Seed::Postgres(_)) => InitialValue::PostgresRowVersion,
            None if postgres => InitialValue::PostgresRowVersion,
            None => anyhow::bail!("predefined account requires a target backend"),
        });
    }
    Ok(rowversion)
}

impl AccountChart {
    pub(super) fn has_predefined(&self) -> bool {
        self.predefined.is_some()
    }

    pub(super) fn initial_row(
        &self,
        table: &PhysicalTable,
        rowversion: Option<&InitialValue>,
    ) -> Result<Option<InitialTableRows>> {
        if !self.legacy {
            return Ok(None);
        }
        let Some(item) = &self.predefined else {
            return Ok(None);
        };
        let id = super::wire_uuid(&item.id)?;
        let values = vec![
            InitialValue::reference(id.as_bytes()),
            rowversion
                .context("missing initial account rowversion")?
                .clone(),
            InitialValue::Boolean(false),
            InitialValue::Boolean(true),
            InitialValue::Reference([0; 16]),
            InitialValue::Text(item.code.clone()),
            InitialValue::Text(item.description.clone()),
            InitialValue::UnsignedDecimal(0),
            InitialValue::Boolean(false),
        ];
        Ok(Some(InitialTableRows::new(table, vec![values])?))
    }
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
            .filter(|p| self.order_length > 0 || !p.ordered_only)
            .map(|p| p.name.to_lowercase())
            .collect::<BTreeSet<_>>();
        for field in common.applying(&self.facts.uuid) {
            ensure!(
                field.indexing == 0 && !field.separates_data,
                "unmeasured indexed or separated account chart common field"
            );
            ensure!(
                is_ncname(&field.name) && names.insert(field.name.to_lowercase()),
                "duplicate or invalid account chart XDTO property"
            );
        }
        Ok(())
    }
    pub(super) fn allocate_main(&self, running: &mut Running) -> Result<()> {
        running.allocate(&self.facts.uuid, l::TABLE_KIND)?;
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
                    .context("account chart table number missing")?,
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
                .context("account chart common field missing")?;
            shared.push(FieldEntry::new(
                &format!("Fld{number}"),
                false,
                pattern_types(&field.pattern, refs)?,
            ));
        }
        let number = names
            .number_of(&self.facts.uuid, l::TABLE_KIND)
            .context("account chart table number missing")?;
        let entry = if self.legacy {
            ensure!(
                self.order_length == 0 && shared.is_empty(),
                "unmeasured legacy account chart fields"
            );
            legacy_account_chart_entry(number, self.code_length, self.description_length)?
        } else {
            account_chart_entry(
                number,
                self.code_length,
                self.description_length,
                self.order_length,
                shared,
            )?
        };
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
            family: Family::AccountChart,
            name: &self.facts.name,
            standard_lines: account_chart_standard_properties(
                &self.facts.name,
                self.order_length > 0,
            ),
            attribute_lines,
            section_blocks: Vec::new(),
        })
    }
}

pub(super) fn append_caches(
    charts: &[AccountChart],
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
                    .context("missing account chart type index owner")?;
                Ok(Entry {
                    object: chart.facts.uuid.clone(),
                    types: chart.slots.clone(),
                })
            })
            .collect::<Result<Vec<_>>>()?,
    });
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
        help.entries.push(HelpProps::account_chart_entry(facts)?);
        for property in l::PRESENTATIONS {
            let pairs = facts.localized(property)?;
            if !pairs.is_empty() {
                synonyms.add_initial_object(property, &facts.uuid, &pairs, all, &kind_of_class)?;
            }
        }
    }
    Ok(())
}
