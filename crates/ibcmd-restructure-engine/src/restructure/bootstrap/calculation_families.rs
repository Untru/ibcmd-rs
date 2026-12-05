//! Closed, measured initial calculation-chart and recorder-bound register graph.
use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    common::{Header, Localized},
    export::ObjectNames,
    native_text,
    registers::owned_forms as register_forms,
    xml::{Element, MetadataXml},
    xml_names::is_ncname,
};
use ibcmd_restructure::{
    brace::{Brace, NIL_UUID},
    schema::{
        DbSchema, FieldEntry, PhysicalTable, TableView, calculation_chart_entries,
        calculation_layout as l, calculation_register_entry, physical_tables,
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
            names_tables::{Entry as NameEntry, NamesTables, NewTable, TableRef},
            order::iteration_order,
            owner_map::Entry as OwnerEntry,
            registry::initial_class,
            root::{Collection, kind_of_class},
            synonyms::Synonyms,
            type_index::{Entry, Section, TypeSlot},
            type_sets::TypeSets,
            xdto_types::{
                InitialObject, RefNames, XdtoModel, attribute_property, calculation_chart_xdto,
                calculation_register_xdto,
            },
        },
        common::CommonAttributes,
        create::Created,
        entry::{RefTables, attribute_pattern_types},
        names::DbNames,
        object::ObjectKind,
        plan::Running,
    },
    si::NewRecord,
};

pub(super) const CHART: &str = l::CHART_KIND;
pub(super) const REGISTER: &str = l::REGISTER_KIND;
pub(super) fn admitted(kind: &str) -> bool {
    matches!(kind, CHART | REGISTER)
}

struct Identity {
    slots: Vec<TypeSlot>,
    pub generated_identities: BTreeSet<Uuid>,
}
fn identity(names: &ObjectNames, expected: &[(&str, u32)]) -> Result<Identity> {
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
    Ok(Identity {
        slots,
        generated_identities: ids,
    })
}
fn flag(props: &Element, name: &str) -> Result<bool> {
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
fn validate_empty(props: &Element, properties: &[&str]) -> Result<()> {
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
fn validate_shared(uuid: &str, common: &CommonAttributes, standard: &[&str]) -> Result<()> {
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
// Register-only first use is not admitted by this lowering without allocation.
fn shared_fields(
    uuid: &str,
    names: &DbNames,
    refs: &RefTables,
    common: &CommonAttributes,
) -> Result<Vec<FieldEntry>> {
    common
        .applying(uuid)
        .into_iter()
        .map(|field| {
            let number = names.number_of(&field.uuid, "Fld").context(
                "calculation-first shared Fld allocation is not yet independently measured",
            )?;
            Ok(FieldEntry::new(
                &format!("Fld{number}"),
                false,
                attribute_pattern_types(&field.name, &field.pattern, refs)?,
            ))
        })
        .collect()
}
fn shared_xdto(uuid: &str, common: &CommonAttributes, refs: &RefNames) -> Result<Vec<String>> {
    common
        .applying(uuid)
        .into_iter()
        .map(|field| attribute_property(&field.name, &field.pattern, false, refs))
        .collect()
}

pub(super) struct Chart {
    pub facts: ObjectFacts,
    pub generated_identities: BTreeSet<Uuid>,
    slots: Vec<TypeSlot>,
    code_length: u32,
    description_length: u32,
    action_period: bool,
    include_help: bool,
    standard_commands: bool,
}
pub(super) fn decode_chart(
    xml: &[u8],
    header: Header,
    tree: &Brace,
    names: ObjectNames,
) -> Result<Chart> {
    let facts = ObjectFacts::parse(CHART, tree)?;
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
            && super::resources::only_template_or_form_children(object),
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
    let identity = identity(&names, l::CHART_GENERATED)?;
    for (slot, (category, _)) in identity.slots.iter().zip(l::CHART_GENERATED) {
        let raw = facts.generated_type(category)?;
        ensure!(
            raw.type_id == slot.type_id && raw.value_id == slot.value_id,
            "calculation chart descriptor/cache type identity differs"
        );
    }
    Ok(Chart {
        facts,
        generated_identities: identity.generated_identities,
        slots: identity.slots,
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
                kind: CHART,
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

pub(super) struct Register {
    pub header: Header,
    pub generated_identities: BTreeSet<Uuid>,
    pub chart: String,
    slots: Vec<TypeSlot>,
    base_period: bool,
    include_help: bool,
    standard_commands: bool,
    presentations: Vec<(&'static str, Localized)>,
}
pub(super) fn decode_register(
    xml: &[u8],
    mut header: Header,
    names: ObjectNames,
    compiler: &DescriptorContext,
    form_ids: &[String],
) -> Result<Register> {
    // Registry verification has already reproduced the complete stored AST.
    // Register names and generated pairs come from its dedicated raw decoder;
    // the generic reference-object RecordMap does not own register layout.
    let model = MetadataXml::parse(xml)?;
    let object = model.object()?;
    let props = object
        .child("Properties")
        .context("calculation register Properties")?;
    ensure!(
        names.uuid == header.uuid
            && names.full_name == format!("{REGISTER}.{}", header.name)
            && object.child("ChildObjects").is_some(),
        "calculation register identity or own children are unrepresented"
    );
    let declared_forms = object
        .child("ChildObjects")
        .context("calculation register ChildObjects")?
        .children
        .iter()
        .map(|child| {
            register_forms::source_member_identity(REGISTER, &header.name, child, compiler)
        })
        .collect::<Result<Vec<_>>>()?;
    ensure!(
        declared_forms == form_ids,
        "calculation register Form declaration differs from closed graph"
    );
    validate_empty(props, l::REGISTER_EMPTY_PROPERTIES)?;
    ensure!(
        props.child_text("Periodicity") == Some(l::PERIODICITY)
            && props.child_text("FullTextSearch") == Some(l::NO_FULL_TEXT)
            && !flag(props, "ActionPeriod")?,
        "unmeasured calculation register period/action/full-text layout"
    );
    let reference = props
        .child_text(CHART)
        .context("missing declared calculation chart")?;
    let chart = compiler
        .index
        .uuid_of(reference)
        .context("unbound calculation chart reference")?
        .to_owned();
    ensure!(
        reference
            .split_once('.')
            .is_some_and(|(kind, _)| kind == CHART),
        "calculation register chart is not a calculation chart"
    );
    let identity = identity(&names, l::REGISTER_GENERATED)?;
    let mut presentations: Vec<(&'static str, Localized)> = l::REGISTER_PRESENTATIONS
        .iter()
        .map(|&property| {
            (
                property,
                props
                    .child(property)
                    .map(Element::localized)
                    .unwrap_or_default(),
            )
        })
        .collect();
    // The closed XML roundtrip proved the descriptor's complete stored AST.
    // Its exporter removes the storage CRLF representation; restore the
    // canonical stored display strings before generating service caches.
    for (_, text) in header.synonym.iter_mut().chain(
        presentations
            .iter_mut()
            .flat_map(|(_, pairs)| pairs.iter_mut()),
    ) {
        *text = native_text(text);
    }
    Ok(Register {
        header,
        generated_identities: identity.generated_identities,
        chart,
        slots: identity.slots,
        base_period: flag(props, "BasePeriod")?,
        include_help: flag(props, "IncludeHelpInContents")?,
        standard_commands: flag(props, "UseStandardCommands")?,
        presentations,
    })
}
impl Register {
    pub(super) fn record(
        &self,
        classes: &mut Vec<String>,
        configuration: &str,
    ) -> Result<NewRecord> {
        Ok(NewRecord {
            uuid: self.header.uuid.clone(),
            parent: configuration.into(),
            kind: initial_class(classes, l::REGISTER_CLASS)?,
            name: self.header.name.clone(),
            synonyms: super::escaped_synonyms(self.header.synonym.clone()),
            flags: (
                u8::from(self.include_help),
                u8::from(self.standard_commands),
            ),
        })
    }
    fn recorder<'a>(&self, created: &'a [Created]) -> Result<&'a Created> {
        let mut chosen = None;
        for doc in created
            .iter()
            .filter(|doc| doc.kind == ObjectKind::Document)
        {
            if doc
                .facts
                .references("RegisterRecords")?
                .contains(&self.header.uuid)
            {
                ensure!(
                    chosen.replace(doc).is_none(),
                    "multiple calculation register recorders require native layout evidence"
                );
            }
        }
        chosen.context("calculation register has no declared recorder")
    }
    fn chart<'a>(&self, charts: &'a [Chart]) -> Result<&'a Chart> {
        charts
            .iter()
            .find(|c| c.facts.uuid == self.chart)
            .context("calculation register chart is not in the measured closed graph")
    }
    pub(super) fn bind(
        &self,
        charts: &[Chart],
        created: &[Created],
        common: &CommonAttributes,
    ) -> Result<()> {
        self.chart(charts)?;
        self.recorder(created)?;
        validate_shared(&self.header.uuid, common, l::REGISTER_XDTO_PROPERTIES)
    }
    pub(super) fn allocate(&self, running: &mut Running) -> Result<()> {
        running.allocate(&self.header.uuid, l::REGISTER_TABLE)?;
        Ok(())
    }
    pub(super) fn append_names(&self, names: &DbNames, tables: &mut NamesTables) -> Result<()> {
        let number = names
            .number_of(&self.header.uuid, l::REGISTER_TABLE)
            .context("calculation register number missing")?;
        tables.entries.push(NameEntry {
            name: format!("{REGISTER}.{}", self.header.name),
            russian_name: format!("{}.{}", l::REGISTER_RUSSIAN, self.header.name),
            object: self.header.uuid.clone(),
            a: 1,
            b: 0,
            table: Some(TableRef {
                sql: format!("{}{number}", l::REGISTER_TABLE),
                number,
                type_id: NIL_UUID.into(),
            }),
        });
        Ok(())
    }
    pub(super) fn append_tables(
        &self,
        names: &DbNames,
        context: &crate::restructure::create::Context,
        created: &[Created],
        schema: &mut DbSchema,
        tables: &mut Vec<PhysicalTable>,
    ) -> Result<()> {
        let shared = shared_fields(&self.header.uuid, names, &context.refs, &context.common)?;
        let entry = calculation_register_entry(
            names
                .number_of(&self.header.uuid, l::REGISTER_TABLE)
                .context("calculation register table missing")?,
            names
                .number_of(&self.recorder(created)?.uuid, "Document")
                .context("calculation recorder table missing")?,
            names
                .number_of(&self.chart, l::CHART_TABLE)
                .context("calculation chart table missing")?,
            self.base_period,
            &shared,
        )?;
        tables.extend(physical_tables(&TableView::new(&entry)?)?);
        schema.append_initial(entry)
    }
    pub(super) fn recorder_owner(&self, created: &[Created]) -> Result<OwnerEntry> {
        Ok(OwnerEntry {
            object: self.header.uuid.clone(),
            owners: vec![self.recorder(created)?.uuid.clone()],
        })
    }
    pub(super) fn append_xdto(
        &self,
        charts: &[Chart],
        created: &[Created],
        common: &CommonAttributes,
        refs: &RefNames,
        model: &mut XdtoModel,
    ) -> Result<()> {
        calculation_register_xdto(
            model,
            &self.header.name,
            &self.recorder(created)?.facts.name,
            &self.chart(charts)?.facts.name,
            self.base_period,
            &shared_xdto(&self.header.uuid, common, refs)?,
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
    registers: &[Register],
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
            CHART,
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
            REGISTER,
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
