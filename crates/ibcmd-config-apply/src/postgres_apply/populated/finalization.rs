//! Finalization preserves the actual committed public generation, including MVCC.
use super::{super::physical, rows::State};
use crate::{snapshot::postgres::RelationName, sql::postgres::PgConnection};
use anyhow::{Result, ensure};

pub(in crate::postgres_apply) struct FinalizationImage {
    identities: Vec<serde_json::Value>,
    values: Vec<physical::TableState>,
    plain: Vec<State>,
}

impl FinalizationImage {
    pub(in crate::postgres_apply) fn read(c: &mut PgConnection) -> Result<Self> {
        physical::canonical_output(c)?;
        let identities = physical::relation_identities(c)?;
        let values = physical::relations(c)?
            .iter()
            .map(|n| physical::state(c, n))
            .collect::<Result<Vec<_>>>()?;
        let plain = physical::plain_relations(c)?
            .iter()
            .map(|n| State::read(c, &RelationName::public(n)?))
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            identities,
            values,
            plain,
        })
    }

    pub(in crate::postgres_apply) fn require_current(&self, c: &mut PgConnection) -> Result<()> {
        ensure!(
            physical::relation_identities(c)? == self.identities,
            "finalization changed actual public relation identities"
        );
        physical::verify_preserved(c, &self.values)?;
        for state in &self.plain {
            state.require_current(c)?;
        }
        Ok(())
    }
}
