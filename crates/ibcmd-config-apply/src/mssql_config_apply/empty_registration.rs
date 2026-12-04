//! Bind the complete retained registration preimage and recheck it under the
//! same SQL Server transaction as retained descriptor publication.
use super::model::{hex_upper, quote_ident, quote_string};
use crate::{
    portable::{
        is_node_relation,
        registrations::{
            self as reg, FileEntry, Layout, NodeRow, ObservedScope, RegisterRows, Registration,
            Transition,
        },
    },
    snapshot::ConfigurationSnapshot,
    sql::SqlClient,
};
use anyhow::{Context, Result, ensure};
use ibcmd_restructure::schema::{PhysicalTable, SqlType};
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;
use std::{collections::BTreeMap, fmt::Write as _, io::Write as _, path::Path};

fn pair_presence(count: i64) -> Result<bool> {
    match count {
        0 => Ok(false),
        2 => Ok(true),
        _ => anyhow::bail!("incomplete or ambiguous configuration-registration relation pair"),
    }
}

/// An incomplete physical pair must never be interpreted as an absent
/// registration service by either ordinary or dynamic publication.
pub(super) fn read_presence(client: &dyn SqlClient, database: &str) -> Result<bool> {
    let db = quote_ident(database)?;
    pair_presence(super::scalar_i64(
        client,
        &format!(
            "SELECT (CASE WHEN OBJECT_ID(N'{db}.dbo._ConfigChngR',N'U') IS NOT NULL THEN 1 ELSE 0 END) + (CASE WHEN OBJECT_ID(N'{db}.dbo._ConfigChngR_ExtProps',N'U') IS NOT NULL THEN 1 ELSE 0 END)"
        ),
    )?)
}

/// Revalidate the complete pair after acquiring the publication lock.
pub(super) fn pair_guard(present: bool) -> &'static str {
    if present {
        "IF OBJECT_ID(N'dbo._ConfigChngR',N'U') IS NULL OR OBJECT_ID(N'dbo._ConfigChngR_ExtProps',N'U') IS NULL THROW 57316,'configuration registration pair changed',1;\n"
    } else {
        "IF OBJECT_ID(N'dbo._ConfigChngR',N'U') IS NOT NULL OR OBJECT_ID(N'dbo._ConfigChngR_ExtProps',N'U') IS NOT NULL THROW 57316,'configuration registration pair changed',1;\n"
    }
}

#[cfg(test)]
#[test]
fn registration_pair_census_never_collapses_partial_to_absent() {
    assert!(!pair_presence(0).unwrap());
    assert!(pair_presence(2).unwrap());
    for invalid in [-1, 1, 3] {
        assert!(pair_presence(invalid).is_err());
    }
    for present in [false, true] {
        let guard = pair_guard(present);
        assert!(guard.contains("_ConfigChngR'") && guard.contains("_ConfigChngR_ExtProps'"));
        assert!(guard.contains(" OR ") && guard.contains("THROW 57316"));
    }
}

pub(super) struct BoundScope {
    pub scope: ObservedScope,
    pub guard: String,
    register: String,
    files: String,
}

#[derive(Clone, Debug)]
pub(crate) struct BoundTransition {
    transition: Transition,
    pub sql: String,
    guard: String,
    removed: Vec<String>,
}

impl BoundScope {
    pub(super) fn require_source(&self, source: &ConfigurationSnapshot) -> Result<()> {
        match &self.scope {
            ObservedScope::Empty(scope) => scope.require_source(source),
            ObservedScope::Live(scope) => scope.require_source(source),
        }
    }
    pub(super) fn transition(
        &self,
        source: &ConfigurationSnapshot,
        removed: &[String],
        registry: &[u8],
    ) -> Result<Option<BoundTransition>> {
        let ObservedScope::Live(scope) = &self.scope else {
            return Ok(None);
        };
        let transition = scope.plan_registry_edit(source, removed, registry)?;
        let sql = write_rows(&self.register, &self.files, &transition)?;
        Ok(Some(BoundTransition {
            transition,
            sql,
            guard: self.guard.clone(),
            removed: removed.to_vec(),
        }))
    }

    #[cfg(test)]
    pub(super) fn fixture(scope: ObservedScope) -> Result<Self> {
        let before = match &scope {
            ObservedScope::Live(live) => live.before.clone(),
            ObservedScope::Empty(_) => RegisterRows::default(),
        };
        let mut guard = String::new();
        rows_guard(&mut guard, reg::REGISTER, reg::FILES, &before, "before")?;
        Ok(Self {
            scope,
            guard,
            register: reg::REGISTER.into(),
            files: reg::FILES.into(),
        })
    }
}

impl BoundTransition {
    pub(super) fn changed(&self) -> bool {
        self.transition.changed()
    }
    pub(super) fn require_script(&self, input: &super::sqlgen::ScriptInputs) -> Result<()> {
        ensure!(
            !self.guard.is_empty()
                && input.help_services_guard_sql.contains(&self.guard)
                && !input.reset_change_registrations
                && input.identical_generation.is_none()
                && input.generations.is_empty()
                && input.structure_sql.is_none()
                && input.dropped_rows.is_empty()
                && input.scheduled_jobs.is_none()
                && input
                    .removed_rows
                    .iter()
                    .map(|name| name.to_ascii_lowercase())
                    .collect::<std::collections::BTreeSet<_>>()
                    == self
                        .removed
                        .iter()
                        .map(|name| name.to_ascii_lowercase())
                        .collect(),
            "retained registration SQL lacks its exact ordinary registry scope"
        );
        Ok(())
    }
    pub(super) fn write_journal(&self, dir: &Path) -> Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join("retained-registration-rows.json"))?;
        serde_json::to_writer(
            &mut file,
            &reg::RecoveryRows::from_transition(&self.transition),
        )?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        Ok(())
    }
    pub(super) fn added_rows(&self) -> i64 {
        (self.transition.after.registrations.len()
            - self.transition.preimage.before.registrations.len()) as i64
    }
    pub(super) fn added_files(&self) -> i64 {
        (self.transition.after.files.len() - self.transition.preimage.before.files.len()) as i64
    }
    pub(super) fn nodes(&self) -> usize {
        let represented = self
            .transition
            .preimage
            .before
            .registrations
            .iter()
            .map(|row| row.node_type)
            .collect::<std::collections::BTreeSet<_>>();
        self.transition
            .preimage
            .nodes
            .iter()
            .filter(|plan| plan.distributed || represented.contains(&plan.node_type))
            .map(|plan| {
                plan.nodes
                    .iter()
                    .filter(|node| node.predefined != plan.own_marker && !node.marked)
                    .count()
            })
            .sum()
    }
    pub(super) fn changed_objects(&self) -> usize {
        let before = self
            .transition
            .preimage
            .before
            .registrations
            .iter()
            .map(|row| (row.id, row))
            .collect::<BTreeMap<_, _>>();
        let old_files = self
            .transition
            .preimage
            .before
            .files
            .iter()
            .map(|row| (row.registration, row.key))
            .collect::<std::collections::BTreeSet<_>>();
        let new_file_owners = self
            .transition
            .after
            .files
            .iter()
            .filter(|row| !old_files.contains(&(row.registration, row.key)))
            .map(|row| row.registration)
            .collect::<std::collections::BTreeSet<_>>();
        self.transition
            .after
            .registrations
            .iter()
            .filter(|row| {
                before.get(&row.id).copied() != Some(*row) || new_file_owners.contains(&row.id)
            })
            .map(|row| row.object)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    }
}

fn predicate() -> &'static str {
    "LOWER(s.name COLLATE Latin1_General_100_BIN2)=N'dbo' AND (LOWER(t.name COLLATE Latin1_General_100_BIN2) LIKE N'[_]node[0-9]%' OR LOWER(t.name COLLATE Latin1_General_100_BIN2) LIKE N'[_]configchngr%')"
}

pub(super) fn definition_predicate(
    scope: &str,
    actual: &str,
    definition: &PhysicalTable,
) -> String {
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
    let count = definition.indexes.len() + usize::from(definition.inline_pk.is_some());
    write!(check," OR (SELECT COUNT(*) FROM {scope}sys.indexes WHERE object_id={object} AND index_id>0)<>{count}").unwrap();
    let mut indexes = definition
        .indexes
        .iter()
        .map(|index| {
            (
                Some(index.name.as_str()),
                index.unique,
                index.clustered,
                index.columns.iter().map(String::as_str).collect::<Vec<_>>(),
            )
        })
        .collect::<Vec<_>>();
    if let Some(pk) = definition.inline_pk.as_deref() {
        indexes.push((None, true, true, vec![pk]));
    }
    for (name, unique, clustered, keys) in indexes {
        let identity = name.map_or_else(
            || "i.is_primary_key=1".to_owned(),
            |name| {
                format!(
                    "i.name COLLATE Latin1_General_100_BIN2=N'{}'",
                    quote_string(name)
                )
            },
        );
        let mut predicate = format!(
            "i.object_id={object} AND {identity} AND i.type={} AND i.is_unique={} AND i.is_disabled=0 AND i.is_hypothetical=0 AND i.has_filter=0 AND (SELECT COUNT(*) FROM {scope}sys.index_columns ic WHERE ic.object_id=i.object_id AND ic.index_id=i.index_id AND ic.key_ordinal>0)={}",
            if clustered { 1 } else { 2 },
            u8::from(unique),
            keys.len()
        );
        for (position, key) in keys.iter().enumerate() {
            write!(predicate," AND EXISTS(SELECT 1 FROM {scope}sys.index_columns ic JOIN {scope}sys.columns c ON c.object_id=ic.object_id AND c.column_id=ic.column_id WHERE ic.object_id=i.object_id AND ic.index_id=i.index_id AND ic.key_ordinal={} AND ic.is_descending_key=0 AND LOWER(c.name)=N'{}')",position+1,quote_string(&key.to_ascii_lowercase())).unwrap();
        }
        write!(
            check,
            " OR NOT EXISTS(SELECT 1 FROM {scope}sys.indexes i WHERE {predicate})"
        )
        .unwrap();
    }
    check
}

pub(super) fn read(
    client: &dyn SqlClient,
    database: &str,
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
) -> Result<Option<BoundScope>> {
    let db = quote_ident(database)?;
    let mut inventory = BTreeMap::new();
    client.read_rows(&format!("SELECT t.name FROM {db}.sys.tables t JOIN {db}.sys.schemas s ON s.schema_id=t.schema_id WHERE {}", predicate()), &[], &mut |row| {
        let name = row.text(0)?;
        ensure!((is_node_relation(name) || reg::is_registration_relation(name)) && inventory.insert(name.to_ascii_lowercase(), name.to_owned()).is_none(), "ambiguous SQL Server distributed registration table census");
        Ok(())
    })?;
    let register = inventory
        .get("_configchngr")
        .context("SQL Server registration pair is incomplete")?
        .clone();
    let files = inventory
        .get("_configchngr_extprops")
        .context("SQL Server registration pair is incomplete")?
        .clone();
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
    }
    let mut rows = RegisterRows::default();
    client.read_rows(&format!("SELECT _IDRRef,_NodeTRef,_NodeRRef,_MDObjID,CONVERT(varchar(32),_MessageNo) FROM {db}.dbo.{}",quote_ident(&register)?),&[],&mut |row| {
        crate::cancel::check()?;
        let message=if row.value(4)?.is_null(){None}else{Some(row.text(4)?.parse()?)};
        rows.registrations.push(Registration { id:row.binary(0)?.try_into()?,node_type:row.binary(1)?.try_into()?,node:row.binary(2)?.try_into()?,object:row.binary(3)?.try_into()?,message }); Ok(())
    })?;
    client.read_rows(&format!("SELECT _ConfigChngR_IDRRef,_KeyField,CONVERT(varbinary(max),_FileName) FROM {db}.dbo.{}",quote_ident(&files)?),&[],&mut |row| {
        crate::cancel::check()?;
        let bytes=row.binary(2)?; ensure!(bytes.len()%2==0,"registration filename has malformed UTF16");
        let file=String::from_utf16(&bytes.chunks_exact(2).map(|pair|u16::from_le_bytes([pair[0],pair[1]])).collect::<Vec<_>>())?;
        rows.files.push(FileEntry{registration:row.binary(0)?.try_into()?,key:row.binary(1)?.try_into()?,file}); Ok(())
    })?;
    let scope = ObservedScope::read(&layout, nodes.clone(), rows.clone())?;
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
        let observed = nodes
            .get(&node.definition.name)
            .context("SQL Server node proof lost")?;
        let actual = name(&node.definition)?;
        let relation = quote_ident(actual)?;
        let condition = definition_predicate("", actual, &node.definition);
        writeln!(guard, "IF {condition} OR (SELECT COUNT_BIG(*) FROM dbo.{relation})<>{} THROW 57316,'distributed node definition or census changed',1;",observed.len()).unwrap();
        for row in observed {
            writeln!(guard,"IF NOT EXISTS(SELECT 1 FROM dbo.{relation} WHERE {}=0x{} AND {}=0x{} AND {}=0x{:02x}) THROW 57316,'distributed node preimage changed',1;",reg::NODE_ID,hex_upper(&row.id),reg::NODE_PREDEFINED,hex_upper(&row.predefined),reg::NODE_MARKED,u8::from(row.marked)).unwrap();
        }
    }
    for table in &layout.register {
        let actual = name(table)?;
        let condition = definition_predicate("", actual, table);
        let relation = quote_ident(actual)?;
        writeln!(guard,"IF {condition} THROW 57316,'distributed registration definition changed',1;\nIF EXISTS(SELECT 1 FROM sys.triggers WHERE parent_id=OBJECT_ID(N'dbo.{}',N'U')) OR EXISTS(SELECT 1 FROM sys.foreign_keys WHERE parent_object_id=OBJECT_ID(N'dbo.{}',N'U') OR referenced_object_id=OBJECT_ID(N'dbo.{}',N'U')) OR EXISTS(SELECT 1 FROM sys.indexes WHERE object_id=OBJECT_ID(N'dbo.{}',N'U') AND (type NOT IN(0,1,2) OR is_disabled=1 OR has_filter=1 OR is_hypothetical=1)) THROW 57316,'registration relation has unrecognized behavior',1;",quote_string(actual),quote_string(actual),quote_string(actual),quote_string(actual)).unwrap();
        ensure!(
            !relation.is_empty(),
            "empty registration relation identifier"
        );
    }
    rows_guard(&mut guard, &register, &files, &rows, "before")?;
    Ok(Some(BoundScope {
        scope,
        guard,
        register,
        files,
    }))
}

fn filename_hex(file: &str) -> String {
    hex_upper(
        &file
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
    )
}
fn registration_literal(row: &Registration) -> String {
    format!(
        "(0x{},0x{},0x{},0x{},{})",
        hex_upper(&row.id),
        hex_upper(&row.node_type),
        hex_upper(&row.node),
        hex_upper(&row.object),
        row.message.map_or_else(|| "NULL".into(), |n| n.to_string())
    )
}
fn file_literal(row: &FileEntry) -> String {
    format!(
        "(0x{},0x{},0x{})",
        hex_upper(&row.registration),
        hex_upper(&row.key),
        filename_hex(&row.file)
    )
}

fn rows_guard(
    sql: &mut String,
    register: &str,
    files: &str,
    rows: &RegisterRows,
    phase: &str,
) -> Result<()> {
    let r = format!("#ibcmd817_registration_{phase}");
    let f = format!("#ibcmd817_registration_files_{phase}");
    writeln!(
        sql,
        "CREATE TABLE {r}(id binary(16) NOT NULL,k binary(4) NOT NULL,n binary(16) NOT NULL,o binary(16) NOT NULL,m numeric(10,0) NULL); CREATE TABLE {f}(id binary(16) NOT NULL,k binary(4) NOT NULL,f varbinary(max) NOT NULL);"
    )?;
    for chunk in rows.registrations.chunks(500) {
        writeln!(
            sql,
            "INSERT {r} VALUES {};",
            chunk
                .iter()
                .map(registration_literal)
                .collect::<Vec<_>>()
                .join(",")
        )?;
    }
    for chunk in rows.files.chunks(500) {
        writeln!(
            sql,
            "INSERT {f} VALUES {};",
            chunk.iter().map(file_literal).collect::<Vec<_>>().join(",")
        )?;
    }
    let register = quote_ident(register)?;
    let files = quote_ident(files)?;
    let actual_reg =
        format!("SELECT _IDRRef,_NodeTRef,_NodeRRef,_MDObjID,_MessageNo FROM dbo.{register}");
    let actual_files = format!(
        "SELECT _ConfigChngR_IDRRef,_KeyField,CONVERT(varbinary(max),_FileName) AS filename_bytes FROM dbo.{files}"
    );
    for (actual, expected, count) in [
        (
            actual_reg,
            format!("SELECT id,k,n,o,m FROM {r}"),
            rows.registrations.len(),
        ),
        (
            actual_files,
            format!("SELECT id,k,f FROM {f}"),
            rows.files.len(),
        ),
    ] {
        writeln!(
            sql,
            "IF (SELECT COUNT_BIG(*) FROM ({actual}) a)<>{count} OR EXISTS({actual} EXCEPT {expected}) OR EXISTS({expected} EXCEPT {actual}) THROW 57316,'distributed registration {phase} row census changed',1;"
        )?;
    }
    writeln!(sql, "DROP TABLE {r}; DROP TABLE {f};")?;
    Ok(())
}

fn write_rows(register: &str, files: &str, transition: &Transition) -> Result<String> {
    let mut sql = String::new();
    if !transition.changed() {
        return Ok(sql);
    }
    let register_name = quote_ident(register)?;
    let files_name = quote_ident(files)?;
    let before = &transition.preimage.before;
    let after = &transition.after;
    let old = before
        .registrations
        .iter()
        .map(|row| (row.id, row))
        .collect::<BTreeMap<_, _>>();
    let mut resets = Vec::new();
    let mut inserts = Vec::new();
    for row in &after.registrations {
        if let Some(prior) = old.get(&row.id) {
            ensure!(
                prior.node_type == row.node_type
                    && prior.node == row.node
                    && prior.object == row.object,
                "typed registration changed an existing pair"
            );
            if prior.message != row.message {
                ensure!(
                    row.message.is_none(),
                    "typed registration did not reset a message"
                );
                resets.push(row.id);
            }
        } else {
            inserts.push(row);
        }
    }
    ensure!(
        after.registrations.len() == before.registrations.len() + inserts.len(),
        "typed registration removed an existing row"
    );
    for chunk in resets.chunks(500) {
        writeln!(
            sql,
            "UPDATE dbo.{register_name} SET _MessageNo=NULL WHERE _IDRRef IN ({}); IF @@ROWCOUNT<>{} THROW 57316,'registration message reset census differs',1;",
            chunk
                .iter()
                .map(|id| format!("0x{}", hex_upper(id)))
                .collect::<Vec<_>>()
                .join(","),
            chunk.len()
        )?;
    }
    for chunk in inserts.chunks(500) {
        writeln!(
            sql,
            "INSERT dbo.{register_name}(_IDRRef,_NodeTRef,_NodeRRef,_MDObjID,_MessageNo) VALUES {}; IF @@ROWCOUNT<>{} THROW 57316,'registration insert census differs',1;",
            chunk
                .iter()
                .map(|row| registration_literal(row))
                .collect::<Vec<_>>()
                .join(","),
            chunk.len()
        )?;
    }
    let old_files = before
        .files
        .iter()
        .map(|row| ((row.registration, row.key), row))
        .collect::<BTreeMap<_, _>>();
    let mut appended = Vec::new();
    for row in &after.files {
        if let Some(prior) = old_files.get(&(row.registration, row.key)) {
            ensure!(*prior == row, "typed registration changed a historical key");
        } else {
            appended.push(row);
        }
    }
    ensure!(
        after.files.len() == before.files.len() + appended.len(),
        "typed registration removed a historical file"
    );
    for chunk in appended.chunks(500) {
        writeln!(
            sql,
            "INSERT dbo.{files_name}(_ConfigChngR_IDRRef,_KeyField,_FileName) VALUES {}; IF @@ROWCOUNT<>{} THROW 57316,'registration file insert census differs',1;",
            chunk
                .iter()
                .map(|row| format!(
                    "(0x{},0x{},CONVERT(nvarchar(max),0x{}))",
                    hex_upper(&row.registration),
                    hex_upper(&row.key),
                    filename_hex(&row.file)
                ))
                .collect::<Vec<_>>()
                .join(","),
            chunk.len()
        )?;
    }
    rows_guard(&mut sql, register, files, after, "after")?;
    Ok(sql)
}
