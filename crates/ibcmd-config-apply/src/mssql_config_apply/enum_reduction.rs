//! Typed SQL Server reference migration using a private SWITCH holding generation.
//! The public securable is never moved or recreated; recovery restores its
//! original allocations and generated rowversion bytes.
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
};

use anyhow::{Context, Result, bail, ensure};
use ibcmd_restructure::{
    extension::assert_structure,
    schema::{
        Column, DbSchema, PhysicalTable, REFERENCE_DISCRIMINATOR, SqlType, UNDEFINED_DISCRIMINATOR,
    },
};
use ibcmd_restructure_engine::restructure::bootstrap::EnumOrderTransition;

use super::{
    enum_membership_recovery::{RowDigest, typed_digest_body},
    first::{
        self,
        catalog::{self, Catalog, GeneratedProof, SwitchCatalog},
    },
    model::{hex_upper, quote_ident, quote_string},
};
use crate::{
    portable::enum_reference::{self, ReferenceField, ReferenceTable},
    snapshot::ConfigurationSnapshot,
    sql::{SqlClient, SqlSession},
};

const SCHEMA_PREFIX: &str = "ibcmd_enum_recovery_";

fn relation(schema: &str, name: &str) -> Result<String> {
    Ok(format!("{}.{}", quote_ident(schema)?, quote_ident(name)?))
}

fn scoped(sql: &str) -> String {
    format!("EXEC sys.sp_executesql N'{}';\n", quote_string(sql))
}

fn binary(bytes: &[u8]) -> String {
    format!("0x{}", hex_upper(bytes))
}

fn inactive_default(column: &Column) -> Result<String> {
    let name = quote_ident(&column.name)?;
    let value=match column.sql_type {
        SqlType::Binary(width) => binary(&vec![0; width as usize]),
        SqlType::Boolean => binary(&[0]),
        SqlType::VarBinary(_) | SqlType::VarBinaryMax => "0x".into(),
        SqlType::Numeric(..) | SqlType::Int | SqlType::BigInt => "0".into(),
        SqlType::NChar(_) | SqlType::NVarChar(_) | SqlType::NVarCharMax => "N''".into(),
        SqlType::DateTime2 => "DATEADD(year,COALESCE((SELECT Offset FROM dbo._YearOffset),0),CONVERT(datetime2(0),'0001-01-01T00:00:00',126))".into(),
        _ => bail!("unsupported inactive Enum reference component {}",column.name),
    };
    Ok(if column.nullable {
        format!("({name} IS NULL OR {name}={value})")
    } else {
        format!("({name} IS NOT NULL AND {name}={value})")
    })
}

fn reference_predicate(field: &ReferenceField) -> Result<String> {
    let layout = &field.layout;
    let id = quote_ident(&layout.id.name)?;
    let mut matches = Vec::new();
    for (number, removed) in &field.removed {
        ensure!(!removed.is_empty(), "empty Enum reference match group");
        let hex = removed
            .iter()
            .map(|value| binary(value))
            .collect::<Vec<_>>()
            .join(",");
        let identity = format!("{id} IN ({hex})");
        matches.push(if let Some(ty) = &layout.table_type {
            format!(
                "({}={} AND {identity})",
                quote_ident(&ty.name)?,
                binary(number)
            )
        } else {
            ensure!(layout.target.is_some(), "unbound Enum reference type");
            format!("({identity})")
        });
    }
    ensure!(!matches.is_empty(), "empty Enum reference predicate");
    let predicate = matches.join(" OR ");
    Ok(if let Some(tag) = &layout.discriminator {
        format!(
            "({}={} AND ({predicate}))",
            quote_ident(&tag.name)?,
            binary(&REFERENCE_DISCRIMINATOR)
        )
    } else {
        format!("({predicate})")
    })
}

#[derive(Debug)]
struct Projection {
    model: PhysicalTable,
    matches: String,
    invalid: String,
    columns: Vec<String>,
    projected: Vec<String>,
    complete: Vec<String>,
}

impl Projection {
    fn new(table: ReferenceTable) -> Result<Self> {
        let mut assignments = BTreeMap::new();
        let mut matches = Vec::new();
        let mut invalid = Vec::new();
        for field in &table.fields {
            let layout = &field.layout;
            let condition = reference_predicate(field)?;
            matches.push(condition.clone());
            if layout.table_type.is_some() && layout.discriminator.is_none() {
                invalid.push(condition.clone());
            } else if !layout.inactive.is_empty() {
                let defaults = layout
                    .inactive
                    .iter()
                    .map(inactive_default)
                    .collect::<Result<Vec<_>>>()?
                    .join(" AND ");
                invalid.push(format!("({condition} AND NOT ({defaults}))"));
            }
            let mut changes = vec![(&layout.id, binary(&[0; 16]))];
            if let Some(ty) = &layout.table_type {
                changes.push((ty, binary(&[0; 4])));
            }
            if let Some(tag) = &layout.discriminator {
                changes.push((tag, binary(&UNDEFINED_DISCRIMINATOR)));
            }
            for (column, value) in changes {
                let name = quote_ident(&column.name)?;
                let expression = format!("CASE WHEN {condition} THEN {value} ELSE {name} END");
                ensure!(
                    assignments
                        .insert(column.name.clone(), expression)
                        .is_none(),
                    "overlapping Enum reference components"
                );
            }
        }
        ensure!(
            !matches.is_empty(),
            "empty SQL Server Enum reference projection"
        );
        let mut columns = Vec::new();
        let mut projected = Vec::new();
        let mut complete = Vec::new();
        for column in &table.definition.columns {
            let name = quote_ident(&column.name)?;
            complete.push(name.clone());
            if column.sql_type == SqlType::Timestamp {
                continue;
            }
            let expression = assignments
                .remove(&column.name)
                .unwrap_or_else(|| name.clone());
            columns.push(name);
            projected.push(expression);
        }
        ensure!(
            assignments.is_empty() && !columns.is_empty(),
            "unbound Enum reference components"
        );
        Ok(Self {
            model: table.definition,
            matches: matches.join(" OR "),
            invalid: if invalid.is_empty() {
                "1=0".into()
            } else {
                invalid.join(" OR ")
            },
            columns,
            projected,
            complete,
        })
    }

    fn count_query(&self) -> Result<String> {
        let q = relation("dbo", &self.model.name)?;
        Ok(format!(
            "SELECT N'{}',COUNT_BIG(CASE WHEN {} THEN 1 END),COUNT_BIG(CASE WHEN {} THEN 1 END) FROM {q} WITH(TABLOCKX,HOLDLOCK);\n",
            quote_string(&self.model.name),
            self.matches,
            self.invalid
        ))
    }
    fn count_guard(&self, count: i64) -> Result<String> {
        let q = relation("dbo", &self.model.name)?;
        Ok(format!(
            "IF (SELECT COUNT_BIG(*) FROM {q} WITH(TABLOCKX,HOLDLOCK) WHERE {})<>{count} OR EXISTS(SELECT 1 FROM {q} WITH(TABLOCKX,HOLDLOCK) WHERE {}) THROW 57304,'Enum dependent reference census or inactive union components differ',1;\n",
            self.matches, self.invalid
        ))
    }
    fn original_body(&self, schema: &str) -> Result<String> {
        typed_digest_body(schema, &self.model.name, &self.complete)
    }
    fn projection_body(&self) -> Result<String> {
        typed_digest_body("dbo", &self.model.name, &self.projected)
    }
    fn current_body(&self) -> Result<String> {
        typed_digest_body("dbo", &self.model.name, &self.columns)
    }
    fn holding_ddl(&self, schema: &str) -> Result<String> {
        ensure!(
            self.model.columns.iter().all(|c| !c.identity),
            "identity state requires an exact SQL Server Enum reduction policy"
        );
        let q = relation(schema, &self.model.name)?;
        let fields = self
            .model
            .columns
            .iter()
            .map(|column| -> Result<String> {
                let name = quote_ident(&column.name)?;
                let primary = if self.model.inline_pk.as_deref() == Some(column.name.as_str()) {
                    " PRIMARY KEY WITH(ALLOW_PAGE_LOCKS=OFF,ALLOW_ROW_LOCKS=ON)"
                } else {
                    ""
                };
                Ok(format!(
                    "{name} {}{}{primary}",
                    column.sql_type.ddl(),
                    if column.nullable {
                        " NULL"
                    } else {
                        " NOT NULL"
                    }
                ))
            })
            .collect::<Result<Vec<_>>>()?
            .join(",");
        let mut sql = format!(
            "CREATE TABLE {q} ({fields}); ALTER TABLE {q} SET (LOCK_ESCALATION=DISABLE);\n"
        );
        for index in &self.model.indexes {
            let name = quote_ident(&index.name)?;
            let columns = index
                .columns
                .iter()
                .map(|column| quote_ident(column))
                .collect::<Result<Vec<_>>>()?
                .join(",");
            writeln!(
                sql,
                "CREATE {}{}INDEX {name} ON {q} ({columns}) WITH(SORT_IN_TEMPDB=ON,MAXDOP=0,ALLOW_PAGE_LOCKS=OFF,ALLOW_ROW_LOCKS=ON){};",
                if index.unique { "UNIQUE " } else { "" },
                if index.clustered { "CLUSTERED " } else { "" },
                if index.clustered { "" } else { " ON [PRIMARY]" }
            )?;
        }
        Ok(sql)
    }
}

#[derive(Debug)]
struct BoundTable {
    projection: Projection,
    original: RowDigest,
    projected: RowDigest,
    partitions: Vec<(i64, i64)>,
}

impl BoundTable {
    fn partition_guard(&self, schema: &str) -> Result<String> {
        let q = relation(schema, &self.projection.model.name)?;
        let values = self
            .partitions
            .iter()
            .map(|(id, hobt)| format!("({id},{hobt})"))
            .collect::<Vec<_>>()
            .join(",");
        Ok(format!(
            "IF (SELECT COUNT_BIG(*) FROM sys.partitions WHERE object_id=OBJECT_ID(N'{}',N'U'))<>{} OR EXISTS(SELECT p,h FROM (VALUES {values}) x(p,h) EXCEPT SELECT partition_id,hobt_id FROM sys.partitions WHERE object_id=OBJECT_ID(N'{}',N'U')) THROW 57304,'Enum original allocation identity differs',1;\n",
            quote_string(&q),
            self.partitions.len(),
            quote_string(&q)
        ))
    }
    fn forward(&self, schema: &str) -> Result<String> {
        let table = &self.projection.model.name;
        let public = relation("dbo", table)?;
        let holding = relation(schema, table)?;
        let mut sql = self.projection.holding_ddl(schema)?;
        writeln!(
            sql,
            "ALTER TABLE {public} SWITCH TO {holding};\nIF EXISTS(SELECT 1 FROM {public} WITH(TABLOCKX,HOLDLOCK)) THROW 57304,'Enum public relation did not become empty',1;"
        )?;
        sql.push_str(&self.original.guard(&self.projection.original_body(schema)?));
        sql.push_str(&self.partition_guard(schema)?);
        writeln!(
            sql,
            "INSERT INTO {public}({}) SELECT {} FROM {holding} WITH(TABLOCKX,HOLDLOCK);",
            self.projection.columns.join(","),
            self.projection.projected.join(",")
        )?;
        sql.push_str(&self.projected.guard(&self.projection.current_body()?));
        Ok(sql)
    }
    fn restore(&self, schema: &str) -> Result<String> {
        let table = &self.projection.model.name;
        let public = relation("dbo", table)?;
        let holding = relation(schema, table)?;
        let mut sql = format!("DELETE FROM {public};\nALTER TABLE {holding} SWITCH TO {public};\n");
        sql.push_str(&self.original.guard(&self.projection.original_body("dbo")?));
        sql.push_str(&self.partition_guard("dbo")?);
        Ok(sql)
    }
}

fn preflight(
    client: &dyn SqlClient,
    database: &str,
    guard: &str,
    query: &str,
) -> Result<Vec<crate::sql::SqlRow>> {
    let mut work = first::transaction(database)?;
    work.push_str(guard);
    work.push_str(query);
    first::finish(&mut work, true);
    client.query_rows(&work, &[])
}

fn bound_catalog(
    client: &dyn SqlClient,
    database: &str,
    catalog: &Catalog,
    names: Vec<String>,
    guard: &str,
    mode: SwitchCatalog,
) -> Result<Option<GeneratedProof>> {
    if names.is_empty() {
        return Ok(None);
    }
    let query = catalog.switch_query(&names, "dbo", mode)?;
    Ok(Some(GeneratedProof::preflight_query(
        client, database, names, guard, query,
    )?))
}

fn proof_guard(proof: &Option<GeneratedProof>) -> String {
    proof
        .as_ref()
        .map(|proof| scoped(&proof.guard_sql()))
        .unwrap_or_default()
}

fn free_schema_guard(schema: &str) -> Result<String> {
    Ok(format!(
        "IF USER_NAME()<>N'dbo' THROW 57304,'Enum retained generation requires its database owner',1;\nIF SCHEMA_ID(N'{}') IS NOT NULL OR EXISTS(SELECT 1 FROM sys.schemas WHERE LEFT(name,LEN(N'{SCHEMA_PREFIX}'))=N'{SCHEMA_PREFIX}') THROW 57304,'an Enum retained generation must be resolved before another reduction',1;\n",
        quote_string(schema)
    ))
}

fn schema_guard(schema: &str, names: &[String]) -> Result<String> {
    let schema = quote_string(schema);
    let names_sql = names
        .iter()
        .map(|name| format!("N'{}'", quote_string(name)))
        .collect::<Vec<_>>()
        .join(",");
    ensure!(!names.is_empty(), "empty retained schema census");
    Ok(format!(
        "IF USER_NAME()<>N'dbo' OR NOT EXISTS(SELECT 1 FROM sys.schemas WHERE name=N'{schema}' AND principal_id=DATABASE_PRINCIPAL_ID(N'dbo')) THROW 57304,'Enum retained schema owner differs',1;\nIF (SELECT COUNT_BIG(*) FROM sys.tables WHERE schema_id=SCHEMA_ID(N'{schema}'))<>{} OR EXISTS(SELECT 1 FROM sys.tables WHERE schema_id=SCHEMA_ID(N'{schema}') AND name COLLATE Latin1_General_100_BIN2 NOT IN({names_sql})) THROW 57304,'Enum retained table inventory differs',1;\nIF EXISTS(SELECT 1 FROM sys.objects o WHERE o.schema_id=SCHEMA_ID(N'{schema}') AND NOT EXISTS(SELECT 1 FROM sys.tables t WHERE t.schema_id=o.schema_id AND (t.object_id=o.object_id OR t.object_id=o.parent_object_id))) THROW 57304,'unowned object in Enum retained schema',1;\nIF (SELECT COUNT_BIG(*) FROM sys.database_permissions WHERE class=3 AND major_id=SCHEMA_ID(N'{schema}'))<>4 OR EXISTS(SELECT 1 FROM sys.database_permissions WHERE class=3 AND major_id=SCHEMA_ID(N'{schema}') AND (state<>N'D' OR grantee_principal_id<>DATABASE_PRINCIPAL_ID(N'public') OR grantor_principal_id<>DATABASE_PRINCIPAL_ID(N'dbo') OR permission_name NOT IN(N'SELECT',N'INSERT',N'UPDATE',N'DELETE'))) THROW 57304,'Enum retained schema security differs',1;\n",
        names.len()
    ))
}

#[derive(Debug)]
pub(super) struct BoundReduction {
    schema: Option<String>,
    tables: Vec<BoundTable>,
    restored_catalog: Option<GeneratedProof>,
    pub(super) guard: String,
    pub(super) publish: String,
    post_guard: String,
    callbacks: String,
}

pub(super) struct SealedReduction {
    pub(super) schema: Option<String>,
    pub(super) guard: String,
    pub(super) restore: String,
    pub(super) discard: String,
    pub(super) callbacks: String,
}

impl BoundReduction {
    pub(super) fn bind(
        client: &dyn SqlClient,
        database: &str,
        source: &ConfigurationSnapshot,
        changes: &[EnumOrderTransition],
        scope: &str,
    ) -> Result<Option<Self>> {
        let mut reduction = false;
        for change in changes {
            reduction |= !change.removed_references()?.is_empty();
        }
        if !reduction {
            return Ok(None);
        }
        let models = enum_reference::plan(&DbSchema::parse(&source.published_schema)?, changes)?;
        let enum_names = changes
            .iter()
            .map(|change| change.before.table().to_ascii_lowercase())
            .collect::<BTreeSet<_>>();
        let projections = models
            .into_iter()
            .map(Projection::new)
            .collect::<Result<Vec<_>>>()?;
        let names = projections
            .iter()
            .map(|p| p.model.name.clone())
            .collect::<Vec<_>>();
        ensure!(
            names
                .iter()
                .all(|name| !enum_names.contains(&name.to_ascii_lowercase())),
            "dependent reference aliases generated Enum table"
        );
        let catalog = Catalog::read(client, database)?;
        let mut guard = String::new();
        if !names.is_empty() {
            guard.push_str(&catalog.generated_admission(&names)?);
            for projection in &projections {
                let name = quote_string(&relation("dbo", &projection.model.name)?);
                writeln!(
                    guard,
                    "IF EXISTS(SELECT 1 FROM sys.masked_columns WHERE object_id=OBJECT_ID(N'{name}',N'U') AND is_masked=1) OR EXISTS(SELECT 1 FROM sys.computed_columns WHERE object_id=OBJECT_ID(N'{name}',N'U')) THROW 57304,'Enum dependent data is not directly represented',1;"
                )?;
                assert_structure(&mut guard, &projection.model, "");
            }
        }
        let mut read_guard = String::new();
        first::assert_snapshot(&mut read_guard, source)?;
        read_guard.push_str(scope);
        read_guard.push_str(&guard);
        let queries = projections
            .iter()
            .map(Projection::count_query)
            .collect::<Result<String>>()?;
        let rows = preflight(client, database, &read_guard, &queries)?;
        ensure!(
            rows.len() == projections.len(),
            "incomplete Enum reference candidate census"
        );
        let mut selected = Vec::new();
        let mut untouched = Vec::new();
        let mut post_guard = String::new();
        for (projection, row) in projections.into_iter().zip(rows) {
            let name = &projection.model.name;
            let count = row.i64(1)?;
            let invalid = row.i64(2)?;
            ensure!(
                row.text(0)? == name && count >= 0 && invalid == 0,
                "invalid Enum dependent reference census or inactive union components"
            );
            let checked = projection.count_guard(count)?;
            guard.push_str(&checked);
            read_guard.push_str(&checked);
            post_guard.push_str(&projection.count_guard(0)?);
            if count == 0 {
                untouched.push(name.clone());
            } else {
                selected.push(projection);
            }
        }
        let mut schema = None;
        let mut callbacks = String::new();
        if !selected.is_empty() {
            let generation = source
                .validate()?
                .staged
                .context("Enum reduction has no staged generation")?
                .generation;
            let name = format!("{SCHEMA_PREFIX}{}", generation.simple());
            let free = free_schema_guard(&name)?;
            guard.push_str(&free);
            read_guard.push_str(&free);
            callbacks = catalog::callback_admission(&names)?;
            guard.push_str(&callbacks);
            read_guard.push_str(&callbacks);
            schema = Some(name);
        }
        let selected_names = selected
            .iter()
            .map(|p| p.model.name.clone())
            .collect::<Vec<_>>();
        let mut tables = Vec::new();
        for projection in selected {
            let name = &projection.model.name;
            let q = quote_string(&relation("dbo", name)?);
            let admission = format!(
                "IF EXISTS(SELECT 1 FROM sys.identity_columns WHERE object_id=OBJECT_ID(N'{q}',N'U')) OR EXISTS(SELECT 1 FROM sys.partitions WHERE object_id=OBJECT_ID(N'{q}',N'U') AND (partition_number<>1 OR data_compression<>0)) THROW 57304,'unrepresented identity or partition storage in Enum dependent relation',1;\n"
            );
            guard.push_str(&admission);
            read_guard.push_str(&admission);
            let original_body = projection.original_body("dbo")?;
            let expected_body = projection.projection_body()?;
            let query = format!(
                "{}{}",
                scoped(&RowDigest::query(&original_body)),
                scoped(&RowDigest::query(&expected_body))
            );
            let rows = preflight(client, database, &read_guard, &query)?;
            let [original, projected] = rows.as_slice() else {
                bail!("missing Enum dependent data projection")
            };
            let original = RowDigest::read(original)?;
            let projected = RowDigest::read(projected)?;
            ensure!(
                original.count > 0 && original.count == projected.count,
                "Enum dependent projected row census differs"
            );
            let original_guard = original.guard(&original_body);
            guard.push_str(&original_guard);
            read_guard.push_str(&original_guard);
            let partitions=preflight(client,database,&read_guard,&format!("SELECT partition_id,hobt_id FROM sys.partitions WHERE object_id=OBJECT_ID(N'{q}',N'U') ORDER BY partition_id;"))?.iter().map(|r|Ok((r.i64(0)?,r.i64(1)?))).collect::<Result<Vec<_>>>()?;
            ensure!(
                !partitions.is_empty(),
                "missing Enum original physical allocations"
            );
            let table = BoundTable {
                projection,
                original,
                projected,
                partitions,
            };
            let partition_guard = table.partition_guard("dbo")?;
            guard.push_str(&partition_guard);
            read_guard.push_str(&partition_guard);
            tables.push(table);
        }
        let exact = bound_catalog(
            client,
            database,
            &catalog,
            names,
            &read_guard,
            SwitchCatalog::Exact,
        )?;
        guard.push_str(&proof_guard(&exact));
        read_guard.push_str(&proof_guard(&exact));
        let unchanged = bound_catalog(
            client,
            database,
            &catalog,
            untouched,
            &read_guard,
            SwitchCatalog::Exact,
        )?;
        let definition = bound_catalog(
            client,
            database,
            &catalog,
            selected_names.clone(),
            &read_guard,
            SwitchCatalog::Definition,
        )?;
        let restored_catalog = bound_catalog(
            client,
            database,
            &catalog,
            selected_names,
            &read_guard,
            SwitchCatalog::Restored,
        )?;
        post_guard.push_str(&proof_guard(&unchanged));
        post_guard.push_str(&proof_guard(&definition));
        let mut publish = String::new();
        if let Some(schema) = &schema {
            let q = quote_ident(schema)?;
            publish.push_str(&scoped(&format!("CREATE SCHEMA {q} AUTHORIZATION dbo")));
            writeln!(
                publish,
                "DENY SELECT,INSERT,UPDATE,DELETE ON SCHEMA::{q} TO [public];"
            )?;
            for table in &tables {
                publish.push_str(&table.forward(schema)?);
            }
            publish.push_str(&schema_guard(
                schema,
                &tables
                    .iter()
                    .map(|t| t.projection.model.name.clone())
                    .collect::<Vec<_>>(),
            )?);
        }
        publish.push_str(&post_guard);
        Ok(Some(Self {
            schema,
            tables,
            restored_catalog,
            guard,
            publish,
            post_guard,
            callbacks,
        }))
    }

    pub(super) fn seal(&self, session: &mut dyn SqlSession) -> Result<SealedReduction> {
        if !self.post_guard.is_empty() {
            session.query_rows(&self.post_guard, &[])?;
        }
        let mut sealed = SealedReduction {
            schema: self.schema.clone(),
            guard: String::new(),
            restore: String::new(),
            discard: String::new(),
            callbacks: self.callbacks.clone(),
        };
        let Some(schema) = &self.schema else {
            return Ok(sealed);
        };
        let names = self
            .tables
            .iter()
            .map(|t| t.projection.model.name.clone())
            .collect::<Vec<_>>();
        sealed.guard.push_str(&schema_guard(schema, &names)?);
        for table in &self.tables {
            sealed.guard.push_str(
                &table
                    .original
                    .guard(&table.projection.original_body(schema)?),
            );
            sealed.guard.push_str(&table.partition_guard(schema)?);
        }
        session.query_rows(&sealed.guard, &[])?;
        let catalog = Catalog::read_session(session)?;
        let query = catalog.switch_query(&names, schema, SwitchCatalog::Exact)?;
        let private = GeneratedProof::capture_query(session, names, query)?;
        sealed.guard.push_str(&scoped(&private.guard_sql()));
        for table in &self.tables {
            sealed.restore.push_str(&table.restore(schema)?);
            writeln!(
                sealed.discard,
                "DROP TABLE {};",
                relation(schema, &table.projection.model.name)?
            )?;
        }
        writeln!(sealed.discard, "DROP SCHEMA {};", quote_ident(schema)?)?;
        sealed
            .restore
            .push_str(&proof_guard(&self.restored_catalog));
        sealed.restore.push_str(&sealed.discard);
        Ok(sealed)
    }
}
