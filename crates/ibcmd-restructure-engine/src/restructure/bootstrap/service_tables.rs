//! Owner-specific system relations share one allocation and schema traversal.
use crate::restructure::{
    caches::root::{Collection, kind_of_class},
    names::DbNames,
    plan::Running,
    schema::{DbSchema, PhysicalTable, TableView, physical_tables},
};
use anyhow::{Context, Result};
use ibcmd_restructure::schema::{
    service_relation_entry,
    service_relations::{BOT_KIND, BOT_QUEUE, INTEGRATION, INTEGRATION_SERVICE_KIND, Relation},
};

pub(super) struct Tables<'a>(Vec<(&'a str, &'static Relation)>);

impl<'a> Tables<'a> {
    pub fn collect(root: &'a [Collection]) -> Result<Self> {
        let mut tables = Vec::new();
        for (kind, layouts) in [
            (INTEGRATION_SERVICE_KIND, INTEGRATION.as_slice()),
            (BOT_KIND, std::slice::from_ref(&BOT_QUEUE)),
        ] {
            for family in root
                .iter()
                .filter(|c| kind_of_class(&c.class) == Some(kind))
            {
                for owner in &family.objects {
                    tables.try_reserve(layouts.len())?;
                    tables.extend(layouts.iter().map(|layout| (owner.as_str(), layout)));
                }
            }
        }
        Ok(Self(tables))
    }

    pub fn count(&self) -> usize {
        self.0.len()
    }

    pub fn allocate(&self, running: &mut Running) -> Result<()> {
        for (owner, layout) in &self.0 {
            running.allocate(owner, layout.kind)?;
        }
        Ok(())
    }

    pub fn append(
        &self,
        names: &DbNames,
        schema: &mut DbSchema,
        tables: &mut Vec<PhysicalTable>,
    ) -> Result<()> {
        for (owner, layout) in &self.0 {
            let number = names
                .number_of(owner, layout.kind)
                .context("missing service DBNames allocation")?;
            let entry = service_relation_entry(layout, number)?;
            tables.extend(physical_tables(&TableView::new(&entry)?)?);
            schema.append_initial(entry)?;
        }
        Ok(())
    }
}
