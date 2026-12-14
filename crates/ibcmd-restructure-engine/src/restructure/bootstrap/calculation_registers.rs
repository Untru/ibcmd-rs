//! Recorder and calculation chart bindings for measured initial calculation registers.
use super::calculation_charts::{
    Chart, KIND as CHART, flag, identity, shared_fields, shared_xdto, validate_empty,
    validate_shared,
};
use crate::{
    restructure::{
        caches::{
            names_tables::{Entry as NameEntry, NamesTables, TableRef},
            owner_map::Entry as OwnerEntry,
            registry::initial_class,
            type_index::TypeSlot,
            xdto_types::{RefNames, XdtoModel, calculation_register_xdto},
        },
        common::CommonAttributes,
        create::Created,
        names::DbNames,
        object::ObjectKind,
        plan::Running,
    },
    si::NewRecord,
};
use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    common::{Header, Localized},
    export::ObjectNames,
    native_text,
    xml::{Element, MetadataXml},
};
use ibcmd_restructure::{
    brace::NIL_UUID,
    schema::{
        DbSchema, PhysicalTable, TableView, calculation_layout as l, calculation_register_entry,
        physical_tables,
    },
};

pub(super) const KIND: &str = l::REGISTER_KIND;

pub(super) struct Register {
    pub header: Header,
    chart: String,
    pub(super) slots: Vec<TypeSlot>,
    base_period: bool,
    include_help: bool,
    standard_commands: bool,
    pub(super) presentations: Vec<(&'static str, Localized)>,
}
pub(super) fn decode(
    xml: &[u8],
    mut header: Header,
    names: ObjectNames,
    compiler: &DescriptorContext,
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
            && names.full_name == format!("{KIND}.{}", header.name)
            && object
                .child("ChildObjects")
                .is_some_and(|c| c.children.is_empty()),
        "calculation register identity or own children are unrepresented"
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
    let slots = identity(&names, l::REGISTER_GENERATED)?;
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
        chart,
        slots,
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
            name: format!("{KIND}.{}", self.header.name),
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
