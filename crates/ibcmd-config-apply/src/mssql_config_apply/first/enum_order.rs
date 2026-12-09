//! Locked SQL Server publication of one retained enumeration permutation.

pub(super) mod recovery;

use std::fmt::Write as _;

use anyhow::{Result, ensure};
use ibcmd_restructure_engine::restructure::bootstrap::EnumOrderTransition;

use super::{assert_initial_records, identifier};
use crate::{
    mssql_config_apply::model::{hex_upper, quote_ident},
    sql::SqlClient,
};

pub(super) struct Publication<'a> {
    order: &'a EnumOrderTransition,
    pub(super) object_id: i64,
}

impl<'a> Publication<'a> {
    pub(super) fn bind(
        client: &dyn SqlClient,
        database: &str,
        order: &'a EnumOrderTransition,
    ) -> Result<Self> {
        let table = order.before.table();
        identifier(table)?;
        let db = quote_ident(database)?;
        let rows = client.query_rows(
            &format!("USE {db}; SELECT CAST(ISNULL(OBJECT_ID(N'dbo.{table}',N'U'),0) AS bigint);"),
            &[],
        )?;
        ensure!(
            rows.len() == 1,
            "retained Enum relation query returned no receipt"
        );
        let object_id = rows[0].i64(0)?;
        ensure!(object_id > 0, "retained Enum relation is absent");
        Ok(Self { order, object_id })
    }

    pub(super) fn append(&self, sql: &mut String) -> Result<()> {
        self.append_direction(sql, false)
    }

    fn append_direction(&self, sql: &mut String, reverse: bool) -> Result<()> {
        let (before, after) = self.order.retained_ordinals()?;
        let (before, after, prior, post) = if reverse {
            (after, before, &self.order.after, &self.order.before)
        } else {
            (before, after, &self.order.before, &self.order.after)
        };
        let table = prior.definition();
        let [identity, ordinal] = self.order.before.columns() else {
            anyhow::bail!("Enum order column width differs");
        };
        let guarded_table = quote_ident(&table.name)?;
        let identity = quote_ident(&identity.name)?;
        let ordinal = quote_ident(&ordinal.name)?;

        // The complete row census holds an exclusive table lock through commit.
        assert_initial_records(sql, table, Some(prior), 0)?;
        let object = format!("OBJECT_ID(N'dbo.{}',N'U')", table.name);
        writeln!(
            sql,
            "IF ISNULL({object},0)<>{} THROW 57304,'retained Enum relation identity changed',1;",
            self.object_id
        )?;
        writeln!(
            sql,
            "IF EXISTS(SELECT 1 FROM sys.tables WHERE object_id={object} AND (temporal_type<>0 OR is_filetable=1)) OR EXISTS(SELECT 1 FROM sys.check_constraints WHERE parent_object_id={object}) OR EXISTS(SELECT 1 FROM sys.foreign_keys WHERE parent_object_id={object} OR referenced_object_id={object}) OR EXISTS(SELECT 1 FROM sys.indexes WHERE object_id={object} AND index_id>0 AND (type NOT IN(1,2) OR is_disabled=1 OR is_hypothetical=1 OR has_filter=1 OR ignore_dup_key=1)) OR EXISTS(SELECT 1 FROM sys.index_columns WHERE object_id={object} AND (is_descending_key=1 OR is_included_column=1 OR partition_ordinal>0)) THROW 57304,'retained Enum relation has unclassified storage behavior',1;"
        )?;

        for (reference, old) in before {
            crate::cancel::check()?;
            let next = after[&reference];
            if old != next {
                writeln!(
                    sql,
                    "UPDATE dbo.{guarded_table} SET {ordinal}={next} WHERE {identity}=0x{} AND {ordinal}={old}; IF @@ROWCOUNT<>1 THROW 57304,'retained Enum ordinal did not match exactly one row',1;",
                    hex_upper(&reference)
                )?;
            }
        }
        assert_initial_records(sql, table, Some(post), 0)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use ibcmd_restructure::initial::enumeration;

    use super::*;

    #[test]
    fn held_permutation_updates_only_changed_ordinals() -> Result<()> {
        let order = EnumOrderTransition {
            before: enumeration(42, &[[1; 16], [2; 16], [3; 16]])?.records,
            after: enumeration(42, &[[2; 16], [1; 16], [3; 16]])?.records,
            removed: None,
        };
        let mut sql = String::new();
        Publication {
            order: &order,
            object_id: 1234,
        }
        .append(&mut sql)?;

        let update = sql.find("UPDATE dbo.[_Enum42]").unwrap();
        assert!(sql[..update].contains("WITH(TABLOCKX,HOLDLOCK)"));
        assert!(sql[..update].contains("<>1234 THROW"));
        assert!(sql[update..].contains("WITH(TABLOCKX,HOLDLOCK)"));
        assert_eq!(sql.matches("UPDATE dbo.[_Enum42]").count(), 2);
        assert_eq!(sql.matches("IF @@ROWCOUNT<>1").count(), 2);
        assert!(!sql.contains("DELETE FROM dbo.[_Enum42]"));
        assert!(!sql.contains("INSERT INTO dbo.[_Enum42]"));
        Ok(())
    }

    #[test]
    fn rejects_changed_membership_before_emitting_sql() -> Result<()> {
        let order = EnumOrderTransition {
            before: enumeration(42, &[[1; 16], [2; 16]])?.records,
            after: enumeration(42, &[[2; 16], [3; 16]])?.records,
            removed: None,
        };
        let mut sql = String::new();
        let error = Publication {
            order: &order,
            object_id: 1234,
        }
        .append(&mut sql)
        .unwrap_err();

        assert!(error.to_string().contains("retained permutation"));
        assert!(sql.is_empty());
        Ok(())
    }
}
