//! Bind the no-remote-node registration preimage and recheck it under the
//! same SQL Server transaction as retained descriptor publication.
use super::model::{hex_upper, quote_ident, quote_string};
use crate::{
    portable::{
        is_node_relation,
        registrations::{self as reg, EmptyScope, Layout, NodeRow},
    },
    snapshot::ConfigurationSnapshot,
    sql::SqlClient,
};
use anyhow::{Context, Result, ensure};
use ibcmd_restructure::schema::{PhysicalTable, SqlType};
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;
use std::{collections::BTreeMap, fmt::Write as _};

pub(super) struct BoundEmpty {
    pub scope: EmptyScope,
    pub guard: String,
}

fn predicate() -> &'static str {
    "LOWER(s.name COLLATE Latin1_General_100_BIN2)=N'dbo' AND (LOWER(t.name COLLATE Latin1_General_100_BIN2) LIKE N'[_]node[0-9]%' OR LOWER(t.name COLLATE Latin1_General_100_BIN2) LIKE N'[_]configchngr%')"
}

fn definition_predicate(scope: &str, actual: &str, definition: &PhysicalTable) -> String {
    let object = format!("OBJECT_ID(N'{scope}dbo.{}',N'U')", quote_string(actual));
    let mut check = format!(
        "{object} IS NULL OR (SELECT COUNT(*) FROM {scope}sys.columns WHERE object_id={object})<>{}",
        definition.columns.len()
    );
    for (position, column) in definition.columns.iter().enumerate() {
        let (kind, extent) = match column.sql_type.clone() {
            SqlType::Boolean => ("binary", "c.max_length=1".into()),
            SqlType::Reference => ("binary", "c.max_length=16".into()),
            SqlType::TableKey => ("binary", "c.max_length=4".into()),
            SqlType::Binary(n) => ("binary", format!("c.max_length={n}")),
            SqlType::VarBinary(n) => ("varbinary", format!("c.max_length={n}")),
            SqlType::VarBinaryMax => ("varbinary", "c.max_length=-1".into()),
            SqlType::Numeric(p, s) => ("numeric", format!("c.precision={p} AND c.scale={s}")),
            SqlType::Int => ("int", "c.max_length=4".into()),
            SqlType::BigInt => ("bigint", "c.max_length=8".into()),
            SqlType::DateTime2 => ("datetime2", "c.scale=0".into()),
            SqlType::NVarChar(n) => ("nvarchar", format!("c.max_length={}", u64::from(n) * 2)),
            SqlType::NVarCharMax => ("nvarchar", "c.max_length=-1".into()),
            SqlType::NChar(n) => ("nchar", format!("c.max_length={}", u64::from(n) * 2)),
            SqlType::Timestamp => ("timestamp", "c.max_length=8".into()),
        };
        write!(check, " OR NOT EXISTS (SELECT 1 FROM {scope}sys.columns c JOIN {scope}sys.types t ON t.user_type_id=c.system_type_id WHERE c.object_id={object} AND c.column_id={} AND LOWER(c.name)=N'{}' AND t.name=N'{kind}' AND c.user_type_id=c.system_type_id AND c.is_nullable={} AND c.is_identity={} AND c.is_computed=0 AND {extent})", position + 1, quote_string(&column.name.to_ascii_lowercase()), u8::from(column.nullable), u8::from(column.identity)).unwrap();
    }
    check
}

pub(super) fn read(
    client: &dyn SqlClient,
    database: &str,
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
) -> Result<Option<BoundEmpty>> {
    let db = quote_ident(database)?;
    let mut inventory = BTreeMap::new();
    client.read_rows(&format!("SELECT t.name FROM {db}.sys.tables t JOIN {db}.sys.schemas s ON s.schema_id=t.schema_id WHERE {}", predicate()), &[], &mut |row| {
        let name = row.text(0)?;
        ensure!((is_node_relation(name) || reg::is_registration_relation(name)) && inventory.insert(name.to_ascii_lowercase(), name.to_owned()).is_none(), "ambiguous SQL Server distributed registration table census");
        Ok(())
    })?;
    // Existing nonempty-register workflows keep their established executor;
    // this proof is specifically for a held empty register pair. A partial
    // pair is never treated as absence.
    for table in ["_configchngr", "_configchngr_extprops"] {
        let name = inventory
            .get(table)
            .context("SQL Server registration pair is incomplete")?;
        if super::scalar_i64(
            client,
            &format!("SELECT COUNT_BIG(*) FROM {db}.dbo.{}", quote_ident(name)?),
        )? != 0
        {
            return Ok(None);
        }
    }
    let names = inventory.values().cloned().collect::<Vec<_>>();
    let Some(layout) = Layout::bind(source, profile, &names)? else {
        return Ok(None);
    };
    let name = |definition: &PhysicalTable| {
        inventory
            .get(&definition.name.to_ascii_lowercase())
            .context("SQL Server registration table absent")
    };
    let verify = |definition: &PhysicalTable| -> Result<()> {
        let condition = definition_predicate(&format!("{db}."), name(definition)?, definition);
        ensure!(
            super::scalar_i64(
                client,
                &format!("SELECT CASE WHEN {condition} THEN 0 ELSE 1 END")
            )? == 1,
            "SQL Server registration relation definition differs"
        );
        Ok(())
    };
    let mut nodes = BTreeMap::new();
    let mut counts = BTreeMap::new();
    for node in &layout.nodes {
        verify(&node.definition)?;
        let relation = quote_ident(name(&node.definition)?)?;
        let mut observed = Vec::new();
        client.read_rows(
            &format!(
                "SELECT {},{},{} FROM {db}.dbo.{relation}",
                reg::NODE_ID,
                reg::NODE_PREDEFINED,
                reg::NODE_MARKED
            ),
            &[],
            &mut |row| {
                let marked = match row.binary(2)? {
                    [0] => false,
                    [1] => true,
                    _ => anyhow::bail!("SQL Server distributed node marker is invalid"),
                };
                observed.push(NodeRow {
                    id: row.binary(0)?.try_into()?,
                    predefined: row.binary(1)?.try_into()?,
                    marked,
                });
                Ok(())
            },
        )?;
        nodes.insert(node.definition.name.clone(), observed);
    }
    for table in &layout.register {
        verify(table)?;
        counts.insert(
            table.name.clone(),
            u64::try_from(super::scalar_i64(
                client,
                &format!(
                    "SELECT COUNT_BIG(*) FROM {db}.dbo.{}",
                    quote_ident(name(table)?)?
                ),
            )?)?,
        );
    }
    let Some(scope) = EmptyScope::read(
        &layout,
        |table| {
            nodes
                .remove(&table.name)
                .context("SQL Server distributed node census missing")
        },
        |table| {
            counts
                .remove(&table.name)
                .context("SQL Server distributed register census missing")
        },
    )?
    else {
        return Ok(None);
    };
    let mut guard = String::new();
    let census = format!(
        "IF (SELECT COUNT_BIG(*) FROM sys.tables t JOIN sys.schemas s ON s.schema_id=t.schema_id WHERE {})<>{} THROW 57316,'distributed registration physical census changed',1;\n",
        predicate(),
        names.len()
    );
    guard.push_str(&census);
    guard.push_str("DECLARE @ibcmd817_registration_scope_touch int;\n");
    for actual in &names {
        writeln!(guard, "IF OBJECT_ID(N'dbo.{}',N'U') IS NULL THROW 57316,'distributed registration relation vanished',1; SELECT TOP(1) @ibcmd817_registration_scope_touch=NULL FROM dbo.{} WITH(TABLOCKX,HOLDLOCK);", quote_string(actual), quote_ident(actual)?).unwrap();
    }
    guard.push_str(&census);
    for node in &layout.nodes {
        let row = scope
            .own_nodes
            .get(&node.definition.name)
            .context("SQL Server own node proof lost")?;
        let actual = name(&node.definition)?;
        let relation = quote_ident(actual)?;
        let condition = definition_predicate("", actual, &node.definition);
        writeln!(guard, "IF {condition} OR (SELECT COUNT_BIG(*) FROM dbo.{relation})<>1 OR NOT EXISTS (SELECT 1 FROM dbo.{relation} WHERE {}=0x{} AND {}=0x{} AND {}=0x00) THROW 57316,'distributed current node preimage changed',1;", reg::NODE_ID, hex_upper(&row.id), reg::NODE_PREDEFINED, hex_upper(&row.predefined), reg::NODE_MARKED).unwrap();
    }
    for table in &layout.register {
        let actual = name(table)?;
        let condition = definition_predicate("", actual, table);
        writeln!(guard, "IF {condition} OR EXISTS (SELECT 1 FROM dbo.{}) THROW 57316,'distributed registration empty preimage changed',1;", quote_ident(actual)?).unwrap();
    }
    Ok(Some(BoundEmpty { scope, guard }))
}
