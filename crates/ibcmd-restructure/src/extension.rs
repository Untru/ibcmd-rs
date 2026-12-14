//! Additive extension schema planning. No database access or metadata-slot guessing.

use crate::brace::Brace;
use crate::names::DbNames;
use crate::schema::{
    Column, DbSchema, FieldEntry, IndexEntry, PhysicalTable, SqlType, TableView, TypeEntry,
    create_index_sql, create_table_sql, physical_tables,
};
use anyhow::{Context, Result, bail};
use ibcmd_schema::extension_schema::ExtensionCatalogRegistrationLayout as RegistrationLayout;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// An ordered allocation requested by a typed metadata adapter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameRequest {
    pub uuid: String,
    pub kind: String,
}

/// Allocate above *all* main/extension headers, retaining every existing mapping.
pub fn allocate_names(
    before: &DbNames,
    headers: &[u64],
    requests: &[NameRequest],
) -> Result<DbNames> {
    let mut after = before.clone();
    let mut next = headers
        .iter()
        .copied()
        .chain(std::iter::once(before.max))
        .max()
        .unwrap_or(0);
    let mut seen = BTreeSet::new();
    for request in requests {
        if !is_uuid(&request.uuid)
            || !matches!(
                request.kind.as_str(),
                "Reference"
                    | "Document"
                    | "Enum"
                    | "InfoRg"
                    | "Fld"
                    | "VT"
                    | "LineNo"
                    | "ScheduledJobs"
            )
        {
            bail!(
                "invalid extension name allocation {}:{}",
                request.uuid,
                request.kind
            );
        }
        let key = (request.uuid.to_ascii_lowercase(), request.kind.clone());
        if !seen.insert(key) || before.number_of(&request.uuid, &request.kind).is_some() {
            bail!(
                "extension name allocation already exists {}:{}",
                request.uuid,
                request.kind
            );
        }
        next = next
            .checked_add(1)
            .context("extension DBNames counter overflow")?;
        after.append(&request.uuid, &request.kind, next)?;
    }
    Ok(after)
}

/// Native allocation passes can reserve a companion number for each created catalog.
#[derive(Clone, Debug)]
pub enum NameStep {
    Allocate(NameRequest),
    ReserveCatalog,
}

/// The target mappings and the shared extension header advance separately.
pub fn allocate_extension_names(
    target: &DbNames,
    system: &DbNames,
    headers: &[u64],
    steps: &[NameStep],
) -> Result<(DbNames, DbNames)> {
    let previous = target;
    let mut target = target.clone();
    let mut system = system.clone();
    let mut counter = headers
        .iter()
        .copied()
        .chain([target.max, system.max])
        .max()
        .unwrap_or(0);
    for step in steps {
        counter = counter
            .checked_add(1)
            .context("extension DBNames counter overflow")?;
        match step {
            NameStep::Allocate(request) => {
                if !is_uuid(&request.uuid)
                    || !matches!(
                        request.kind.as_str(),
                        "Reference"
                            | "Const"
                            | "Document"
                            | "Enum"
                            | "InfoRg"
                            | "ByDims"
                            | "Fld"
                            | "VT"
                            | "LineNo"
                            | "ScheduledJobs"
                    )
                    || (request.kind == "ByDims"
                        && (previous.number_of(&request.uuid, "Fld").is_some()
                            || target.number_of(&request.uuid, "Fld").is_none()))
                    || target.number_of(&request.uuid, &request.kind).is_some()
                {
                    bail!(
                        "invalid or duplicate extension allocation {}:{}",
                        request.uuid,
                        request.kind
                    );
                }
                target.append(&request.uuid, &request.kind, counter)?;
            }
            NameStep::ReserveCatalog => system.max = counter,
        }
    }
    Ok((target, system))
}

/// Allocate a new physical extension namespace from the complete retained
/// DBNames census. Existing mappings (including retired ones) are not reused;
/// multiple kinds of one genuinely new identity retain the measured rule.
pub fn allocate_new_extension_names(
    main: &DbNames,
    system: &DbNames,
    other: &[DbNames],
    steps: &[NameStep],
) -> Result<(DbNames, DbNames)> {
    let mut requested = BTreeSet::new();
    for step in steps {
        if let NameStep::Allocate(request) = step {
            let id = uuid::Uuid::parse_str(&request.uuid)
                .context("invalid fresh extension allocation identity")?;
            anyhow::ensure!(!id.is_nil(), "nil fresh extension allocation identity");
            requested.insert(request.uuid.to_ascii_lowercase());
        }
    }
    anyhow::ensure!(
        !requested.is_empty(),
        "fresh extension namespace requires a new mapping"
    );
    let mut headers = Vec::new();
    headers.try_reserve_exact(
        other
            .len()
            .checked_add(2)
            .context("DBNames ledger count overflow")?,
    )?;
    for names in [main, system].into_iter().chain(other.iter()) {
        headers.push(names.max);
        let mut identities = BTreeSet::new();
        let mut physical = BTreeSet::new();
        for entry in &names.entries {
            anyhow::ensure!(
                is_uuid(&entry.uuid)
                    && !entry.kind.is_empty()
                    && entry
                        .kind
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_'),
                "invalid retained DBNames mapping identity"
            );
            let uuid = uuid::Uuid::parse_str(&entry.uuid)?;
            let kind = entry.kind.to_ascii_lowercase();
            // Nil denotes an anonymous service mapping rather than an owned
            // allocation identity. It cannot be requested for new names.
            anyhow::ensure!(
                uuid.is_nil() || identities.insert((uuid, kind.clone())),
                "ambiguous retained DBNames identity: {}:{}",
                entry.uuid,
                entry.kind
            );
            anyhow::ensure!(
                physical.insert((kind, entry.number)),
                "ambiguous retained DBNames physical suffix: {}{}",
                entry.kind,
                entry.number
            );
            anyhow::ensure!(
                entry.number <= names.max,
                "DBNames entry is above its header: {} > {}",
                entry.number,
                names.max
            );
            anyhow::ensure!(
                !requested.contains(&entry.uuid.to_ascii_lowercase()),
                "fresh extension allocation identity is already mapped: {}",
                entry.uuid
            );
        }
    }
    allocate_extension_names(
        &DbNames {
            max: 0,
            entries: vec![],
        },
        system,
        &headers,
        steps,
    )
}

fn is_uuid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// One generated table entry. `before` is absent for a genuinely new object.
#[derive(Clone, Debug)]
pub struct TableChange {
    pub before: Option<Brace>,
    pub after: Brace,
}

/// A physical table created empty, or rebuilt with all prior columns retained.
#[derive(Clone, Debug)]
pub struct TablePlan {
    pub before: Option<PhysicalTable>,
    pub after: PhysicalTable,
    base_relocation: bool,
}

/// A plan changes only the supplied entries, leaving all others byte-for-byte intact.
#[derive(Clone, Debug)]
pub struct SchemaPlan {
    pub before: Vec<u8>,
    pub after: Vec<u8>,
    pub tables: Vec<TablePlan>,
}

const COPY_DDL_EVENTS: &str = "N'CREATE_TABLE',N'ALTER_TABLE',N'DROP_TABLE',N'CREATE_INDEX',N'ALTER_INDEX',N'DROP_INDEX',N'RENAME'";

impl SchemaPlan {
    /// Plan the first X1 routing of supported base tables. A change that also
    /// names a base relocation must use the exact active base entry as its
    /// before image. The caller must publish the matching service routing in
    /// the same transaction as this plan's SQL.
    pub fn build_with_base_relocations(
        before: &[u8],
        changes: &[TableChange],
        base: &[u8],
        base_tables: &[&str],
    ) -> Result<Self> {
        if base_tables.is_empty() {
            return Self::build(before, changes);
        }
        let mut ordinary = Vec::new();
        let mut extensions = BTreeMap::new();
        for change in changes {
            let name = TableView::new(&change.after)?.name();
            if base_tables.contains(&name) {
                if extensions.insert(name, change).is_some() {
                    bail!("duplicate change for relocated base table {name}");
                }
            } else {
                ordinary.push(change.clone());
            }
        }

        let mut plan = Self::build(before, &ordinary)?;
        let base = DbSchema::parse(base)?;
        let mut extension = DbSchema::parse(&plan.after)?;
        for &name in base_tables {
            if extension.position(name).is_some() {
                bail!("base table {name} already has an extension schema entry");
            }
            let mut entries = base.tables().iter().filter(|entry| {
                entry
                    .as_list()
                    .and_then(|items| items.first())
                    .and_then(Brace::as_str)
                    == Some(name)
            });
            let entry = entries
                .next()
                .with_context(|| format!("main schema lacks {name}"))?;
            if entries.next().is_some() {
                bail!("main schema contains multiple entries for {name}");
            }
            let view = TableView::new(entry)?;
            let original = physical_tables(&view)?;
            let (updated_entry, updated) = if let Some(change) = extensions.remove(name) {
                if change.before.as_ref() != Some(entry) {
                    bail!("relocated base table {name} differs from the supplied before image");
                }
                let next = TableView::new(&change.after)?;
                validate_adopted_catalog_append(entry, &view, &change.after, &next)?;
                (&change.after, physical_tables(&next)?)
            } else {
                validate_base_relocation(&view)?;
                if original.len() != 1 {
                    bail!("base table {name} has subtables");
                }
                (entry, original.clone())
            };
            if original.len() != updated.len() {
                bail!("base relocation changes the physical table set for {name}");
            }
            for (table, after) in original.into_iter().zip(updated) {
                if table.name != after.name {
                    bail!("base relocation changes physical table {}", table.name);
                }
                validate_addition(Some(&table), &after)?;
                if table.inline_pk.is_none()
                    && !table
                        .indexes
                        .iter()
                        .any(|index| index.unique && !index.columns.is_empty())
                {
                    bail!("base table {} has no modeled unique key", table.name);
                }
                plan.tables.push(TablePlan {
                    before: Some(table),
                    after,
                    base_relocation: true,
                });
            }
            extension.insert_rebuilt(updated_entry.clone());
        }
        plan.after = extension.to_text();
        Ok(plan)
    }

    pub fn build(before: &[u8], changes: &[TableChange]) -> Result<Self> {
        let mut schema = DbSchema::parse(before)?;
        let mut names = BTreeSet::new();
        let mut tables = Vec::new();
        for change in changes {
            let next = TableView::new(&change.after)?;
            if !names.insert(next.name().to_owned()) {
                bail!("duplicate extension table {}", next.name());
            }
            let new_tables = physical_tables(&next)?;
            let old_tables = if let Some(old) = &change.before {
                let old_view = TableView::new(old)?;
                if old_view.name() != next.name() {
                    bail!("an extension table cannot be renamed");
                }
                let pos = schema
                    .position(next.name())
                    .with_context(|| format!("extension schema lacks {}", next.name()))?;
                if &schema.tables()[pos] != old {
                    bail!(
                        "extension schema entry {} changed before planning",
                        next.name()
                    );
                }
                schema.remove(next.name())?;
                physical_tables(&old_view)?
            } else {
                if schema.position(next.name()).is_some() {
                    bail!("new extension table {} already exists", next.name());
                }
                Vec::new()
            };
            let mut old: BTreeMap<_, _> = old_tables
                .into_iter()
                .map(|t| (t.name.clone(), t))
                .collect();
            for new in new_tables {
                let prior = old.remove(&new.name);
                validate_addition(prior.as_ref(), &new)?;
                if prior.as_ref() != Some(&new) {
                    tables.push(TablePlan {
                        before: prior,
                        after: new,
                        base_relocation: false,
                    });
                }
            }
            if !old.is_empty() {
                bail!("extension migration removes existing tables");
            }
            schema.insert_rebuilt(change.after.clone());
        }
        Ok(Self {
            before: before.to_vec(),
            after: schema.to_text(),
            tables,
        })
    }

    /// Read-only shape checks, also re-run under the publication transaction.
    pub fn preflight_sql(&self) -> String {
        let mut sql = String::new();
        if self.tables.iter().any(|table| table.before.is_some()) {
            // Object-level metadata visibility cannot prove that no policy exists.
            sql.push_str("IF ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'ALTER ANY SECURITY POLICY'),0)<>1 THROW 57507,N'Table migration requires visibility of all row-level security policies',1;\n");
            sql.push_str("IF ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW DEFINITION'),0)<>1 THROW 57507,N'Table migration requires visibility of database DDL triggers',1;\n");
            writeln!(sql, "IF EXISTS(SELECT 1 FROM sys.triggers t JOIN sys.trigger_events e ON e.object_id=t.object_id WHERE t.parent_class=0 AND t.is_disabled=0 AND e.type_desc IN ({COPY_DDL_EVENTS})) THROW 57507,N'Enabled database DDL trigger can change extension copy tables',1;").unwrap();
        }
        for table in &self.tables {
            sql.push_str(&table.preflight());
        }
        sql
    }

    /// DDL/data work for the caller's transaction; metadata publication follows.
    /// Every table uses the measured extension namespace X1.
    pub fn ddl(&self) -> Result<String> {
        let mut sql = self.preflight_sql();
        if self.tables.iter().any(|table| table.before.is_some()) {
            // Server DDL triggers can see table events in this database too.
            sql.push_str("IF ISNULL(HAS_PERMS_BY_NAME(NULL,NULL,N'VIEW ANY DEFINITION'),0)<>1 THROW 57507,N'Table migration requires visibility of server DDL triggers',1;\n");
            writeln!(sql, "IF EXISTS(SELECT 1 FROM sys.server_triggers t JOIN sys.server_trigger_events e ON e.object_id=t.object_id WHERE t.is_disabled=0 AND e.type_desc IN ({COPY_DDL_EVENTS})) THROW 57507,N'Enabled server DDL trigger can change extension copy tables',1;").unwrap();
            sql.push_str("DECLARE @ExtensionSourceLock bit;\n");
        }
        for table in &self.tables {
            sql.push_str(&table.ddl()?);
        }
        Ok(sql)
    }
}

fn safe_identifier(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > 116
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        bail!("unsafe generated SQL identifier {value:?}");
    }
    Ok(())
}

fn numbered_name(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix).is_some_and(|number| {
        !number.starts_with('0')
            && !number.is_empty()
            && number.bytes().all(|byte| byte.is_ascii_digit())
    })
}

fn validate_adopted_catalog_append(
    entry: &Brace,
    before: &TableView<'_>,
    proposed: &Brace,
    after: &TableView<'_>,
) -> Result<()> {
    let name = before.name();
    if !numbered_name(name, "Reference")
        || before.kind() != "N"
        || !before.owner_name().is_empty()
        || !before.separators_a()?.is_empty()
        || !before.separators_b()?.is_empty()
    {
        bail!("base table {name} is outside the adopted catalogue layout");
    }
    let original = before.fields()?;
    let fields = after.fields()?;
    let Some([added]) = fields.strip_prefix(original.as_slice()) else {
        bail!("adopted catalogue {name} must append one field");
    };
    if !numbered_name(&added.name, "Fld") {
        bail!("adopted catalogue {name} appends an unsupported field");
    }
    let mut expected = entry.clone();
    crate::schema::insert_field(&mut expected, original.len(), added)?;
    if before.indexes()? != after.indexes()?
        && !added.nullable
        && added.types == [crate::schema::TypeEntry::new("T", 0, 0, "", 0)]
    {
        crate::schema::add_adopted_catalogue_date_indexes(&mut expected, &added.name)?;
    }
    if &expected != proposed {
        bail!("adopted catalogue {name} changes indexes, subtables or other metadata");
    }
    Ok(())
}

fn validate_base_relocation(view: &TableView<'_>) -> Result<()> {
    let name = view.name();
    if view.kind() != "N" || !view.owner_name().is_empty() {
        bail!("base relocation requires a top-level table: {name}");
    }
    if numbered_name(name, RegistrationLayout::TABLE_KIND) {
        validate_catalog_registration(view)
    } else if numbered_name(name, "InfoRg")
        && view.separators_a()?.is_empty()
        && view.separators_b()?.is_empty()
    {
        Ok(())
    } else {
        bail!("base table {name} is outside the supported independent register layout");
    }
}

fn validate_catalog_registration(view: &TableView<'_>) -> Result<()> {
    let separators = view.separators_a()?;
    let [separator] = separators.as_slice() else {
        bail!("catalogue registration requires the measured single separator");
    };
    if view.separators_b()? != separators || !numbered_name(separator, "Fld") {
        bail!("catalogue registration separators do not match");
    }
    let fields = view.fields()?;
    let [node, message, owner, area] = fields.as_slice() else {
        bail!("unexpected fields in catalogue change registration");
    };
    let [reference] = owner.types.as_slice() else {
        bail!("catalogue change registration lacks a single owner reference");
    };
    if !numbered_name(&reference.reference, "Reference")
        || *node != FieldEntry::new("Node", false, vec![TypeEntry::new("R", 0, 0, "", 4)])
        || *message != FieldEntry::new("MessageNo", true, vec![TypeEntry::new("N", 10, 0, "", 0)])
        || *owner
            != FieldEntry::new(
                "ID",
                false,
                vec![TypeEntry::new("R", 0, 0, &reference.reference, 3)],
            )
        || *area != FieldEntry::new(separator, false, vec![TypeEntry::new("N", 7, 0, "", 0)])
    {
        bail!("catalogue change-registration fields differ from the measured layout");
    }
    let indexes = view.indexes()?;
    let expected = [
        IndexEntry {
            name: "ByNodeMsg".into(),
            unique: true,
            fields: ["Node", "MessageNo", "ID"].map(String::from).to_vec(),
            clustered: false,
        },
        IndexEntry {
            name: "ByDataKey".into(),
            unique: true,
            fields: ["ID", "Node"].map(String::from).to_vec(),
            clustered: true,
        },
    ];
    if indexes != expected {
        bail!("catalogue change-registration indexes differ from the measured layout");
    }
    Ok(())
}

fn validate_addition(before: Option<&PhysicalTable>, after: &PhysicalTable) -> Result<()> {
    safe_identifier(&after.name)?;
    let mut column_names = BTreeSet::new();
    for column in &after.columns {
        if !column_names.insert(column.name.to_ascii_lowercase()) {
            bail!("duplicate SQL column {}", column.name);
        }
        safe_identifier(&column.name)?;
        if column.identity {
            bail!("extension identity columns are not supported");
        }
    }
    for index in &after.indexes {
        safe_identifier(&index.name)?;
        for name in &index.columns {
            safe_identifier(name)?;
        }
    }
    if let Some(before) = before {
        let old_names: BTreeSet<_> = before.columns.iter().map(|c| c.name.as_str()).collect();
        let retained: Vec<_> = after
            .columns
            .iter()
            .filter(|c| old_names.contains(c.name.as_str()))
            .collect();
        if retained != before.columns.iter().collect::<Vec<_>>() {
            bail!(
                "extension migration removes, reorders or changes existing columns of {}",
                after.name
            );
        }
        for column in after
            .columns
            .iter()
            .filter(|c| !old_names.contains(c.name.as_str()))
        {
            default_value(column)?;
        }
        if before.inline_pk != after.inline_pk
            || !before
                .indexes
                .iter()
                .all(|index| after.indexes.contains(index))
        {
            bail!(
                "extension migration changes existing indexes of {}",
                after.name
            );
        }
    }
    Ok(())
}

fn default_value(column: &Column) -> Result<String> {
    if column.nullable {
        return Ok("NULL".into());
    }
    Ok(match &column.sql_type {
        SqlType::Boolean => "CONVERT(binary(1),0x)".into(),
        SqlType::Reference => "CONVERT(binary(16),0x)".into(),
        SqlType::TableKey => "CONVERT(binary(4),0x)".into(),
        SqlType::Binary(n) => format!("CONVERT(binary({n}),0x)"),
        SqlType::VarBinary(_) | SqlType::VarBinaryMax => "0x".into(),
        SqlType::Numeric(_, _) | SqlType::Int | SqlType::BigInt => "0".into(),
        SqlType::DateTime2 => "CONVERT(datetime2(0),'20010101',112)".into(),
        SqlType::NVarChar(_) | SqlType::NVarCharMax | SqlType::NChar(_) => "N''".into(),
        SqlType::Timestamp => bail!("a new timestamp column cannot be filled from data"),
    })
}

impl TablePlan {
    /// The first row of a new constant has the native key and an empty typed value.
    pub fn initialize_constant(&self) -> Result<String> {
        let table = &self.after;
        let [value, key] = table.columns.as_slice() else {
            bail!("constant table must have exactly two columns");
        };
        if self.before.is_some()
            || !numbered_name(table.name.trim_start_matches('_'), "Const")
            || key.name != "_RecordKey"
            || key.sql_type != SqlType::Binary(1)
            || !numbered_name(value.name.trim_end_matches("RRef"), "_Fld")
            || key.nullable
            || value.nullable
        {
            bail!("constant table is outside the measured initialization layout");
        }
        Ok(format!(
            "INSERT dbo.{}X1({},_RecordKey) VALUES({},0x31); IF @@ROWCOUNT<>1 THROW 57507,N'Constant initialization failed',1;\n",
            table.name,
            value.name,
            default_value(value)?
        ))
    }

    /// Persistent physical tables modified by this step.
    pub fn touched_table_names(&self) -> impl Iterator<Item = String> {
        self.base_relocation
            .then(|| self.after.name.clone())
            .into_iter()
            .chain(std::iter::once(format!("{}X1", self.after.name)))
    }

    fn source_suffix(&self) -> &str {
        if self.base_relocation { "" } else { "X1" }
    }

    fn row_security_check(source: &str) -> String {
        format!(
            "IF EXISTS(SELECT 1 FROM sys.security_predicates WHERE target_object_id=OBJECT_ID(N'dbo.{source}')) THROW 57507,N'Row-level security on migration source table {source}',1;\n"
        )
    }

    fn assert_supported_copy_table(sql: &mut String, table: &PhysicalTable, suffix: &str) {
        let target = format!("{}{suffix}", table.name);
        sql.push_str(&Self::row_security_check(&target));
        sql.push_str(&format!("IF EXISTS(SELECT 1 FROM sys.triggers WHERE parent_id=OBJECT_ID(N'dbo.{target}')) OR EXISTS(SELECT 1 FROM sys.foreign_keys WHERE parent_object_id=OBJECT_ID(N'dbo.{target}') OR referenced_object_id=OBJECT_ID(N'dbo.{target}')) OR EXISTS(SELECT 1 FROM sys.check_constraints WHERE parent_object_id=OBJECT_ID(N'dbo.{target}')) OR EXISTS(SELECT 1 FROM sys.default_constraints WHERE parent_object_id=OBJECT_ID(N'dbo.{target}')) OR EXISTS(SELECT 1 FROM sys.database_permissions WHERE class=1 AND major_id=OBJECT_ID(N'dbo.{target}')) OR EXISTS(SELECT 1 FROM sys.extended_properties WHERE class=1 AND major_id=OBJECT_ID(N'dbo.{target}')) OR EXISTS(SELECT 1 FROM sys.indexes WHERE object_id=OBJECT_ID(N'dbo.{target}') AND (has_filter=1 OR is_hypothetical=1 OR is_disabled=1 OR type NOT IN(0,1,2))) OR EXISTS(SELECT 1 FROM sys.index_columns WHERE object_id=OBJECT_ID(N'dbo.{target}') AND (is_included_column=1 OR is_descending_key=1)) OR EXISTS(SELECT 1 FROM sys.columns WHERE object_id=OBJECT_ID(N'dbo.{target}') AND (is_computed=1 OR is_identity=1 OR is_sparse=1 OR is_column_set=1 OR is_rowguidcol=1 OR is_hidden=1 OR generated_always_type<>0 OR encryption_type IS NOT NULL OR is_masked=1 OR (collation_name IS NOT NULL AND collation_name<>CONVERT(nvarchar(128),DATABASEPROPERTYEX(DB_NAME(),'Collation'))))) OR EXISTS(SELECT 1 FROM sys.tables WHERE object_id=OBJECT_ID(N'dbo.{target}') AND temporal_type<>0) OR EXISTS(SELECT 1 FROM sys.partitions WHERE object_id=OBJECT_ID(N'dbo.{target}') AND data_compression<>0) THROW 57507,N'Unmodeled SQL constraints, permissions, triggers or indexes on extension table',1;\n"));
        assert_structure(sql, table, suffix);
    }

    fn preflight(&self) -> String {
        let mut sql = String::new();
        let target = format!("{}X1", self.after.name);
        let temporary = format!("{}X1NG", self.after.name);
        if self.before.is_none() || self.base_relocation {
            sql.push_str(&format!("IF OBJECT_ID(N'dbo.{target}',N'U') IS NOT NULL OR OBJECT_ID(N'dbo.{temporary}',N'U') IS NOT NULL THROW 57501,N'New extension table already exists',1;\n"));
        }
        if let Some(old) = &self.before {
            let target = format!("{}{}", old.name, self.source_suffix());
            sql.push_str(&format!("IF OBJECT_ID(N'dbo.{target}',N'U') IS NULL OR OBJECT_ID(N'dbo.{temporary}',N'U') IS NOT NULL THROW 57501,N'Extension rebuild table state changed',1;\n"));
            Self::assert_supported_copy_table(&mut sql, old, self.source_suffix());
        }
        sql
    }

    fn ddl(&self) -> Result<String> {
        let mut sql = String::new();
        let suffix = if self.before.is_some() && !self.base_relocation {
            "X1NG"
        } else {
            "X1"
        };
        let target = format!("{}X1", self.after.name);
        let temporary = format!("{}{suffix}", self.after.name);
        sql.push_str(&create_table_sql(&self.after, suffix));
        sql.push('\n');
        for index in &self.after.indexes {
            sql.push_str(&create_index_sql(&self.after.name, index, suffix));
            sql.push('\n');
        }
        if let Some(old) = &self.before {
            let source = format!("{}{}", old.name, self.source_suffix());
            // Creation of the destination may invoke database DDL triggers.
            // Recheck both table definitions under the source lock before copying.
            sql.push_str(&format!(
                "SELECT TOP (1) @ExtensionSourceLock=1 FROM dbo.{source} WITH(TABLOCKX,HOLDLOCK);\n"
            ));
            Self::assert_supported_copy_table(&mut sql, old, self.source_suffix());
            Self::assert_supported_copy_table(&mut sql, &self.after, suffix);
            let prior: BTreeSet<_> = old.columns.iter().map(|c| c.name.as_str()).collect();
            let columns: Vec<_> = self
                .after
                .columns
                .iter()
                .filter(|c| c.sql_type != SqlType::Timestamp)
                .collect();
            let names = columns
                .iter()
                .map(|c| format!("[{}]", c.name))
                .collect::<Vec<_>>()
                .join(",");
            let values = columns
                .iter()
                .map(|c| {
                    if prior.contains(c.name.as_str()) {
                        Ok(format!("[{}]", c.name))
                    } else {
                        default_value(c)
                    }
                })
                .collect::<Result<Vec<_>>>()?
                .join(",");
            sql.push_str(&format!("INSERT dbo.{temporary} ({names}) SELECT {values} FROM dbo.{source} WITH(TABLOCKX,HOLDLOCK);\nIF (SELECT COUNT_BIG(*) FROM dbo.{temporary})<>(SELECT COUNT_BIG(*) FROM dbo.{source}) THROW 57502,N'Extension data copy count differs',1;\n"));
            let retained = old
                .columns
                .iter()
                .filter(|c| c.sql_type != SqlType::Timestamp)
                .map(|c| format!("[{}]", c.name))
                .collect::<Vec<_>>()
                .join(",");
            if !retained.is_empty() {
                sql.push_str(&format!("IF EXISTS(SELECT {retained} FROM dbo.{source} EXCEPT SELECT {retained} FROM dbo.{temporary}) OR EXISTS(SELECT {retained} FROM dbo.{temporary} EXCEPT SELECT {retained} FROM dbo.{source}) THROW 57503,N'Extension data copy contents differ',1;\n"));
            }
            if self.base_relocation {
                sql.push_str(&format!("DELETE FROM dbo.{source};\nIF EXISTS(SELECT 1 FROM dbo.{source}) THROW 57508,N'Base register retained rows after extension relocation',1;\n"));
                return Ok(sql);
            }
            sql.push_str(&format!("DROP TABLE dbo.{target}; EXEC sys.sp_rename N'dbo.{temporary}',N'{target}',N'OBJECT';\n"));
            for index in &self.after.indexes {
                sql.push_str(&format!(
                    "EXEC sys.sp_rename N'dbo.{target}.{}{suffix}',N'{}X1',N'INDEX';\n",
                    index.name, index.name
                ));
            }
        } else {
            assert_structure(&mut sql, &self.after, suffix);
        }
        Ok(sql)
    }
}

fn quote(text: &str) -> String {
    text.replace('\'', "''")
}

fn assert_that(sql: &mut String, failing: &str, code: u32, message: &str) {
    writeln!(sql, "IF {failing} THROW {code}, N'{}', 1;", quote(message)).unwrap();
}

/// `name|type|max_length|precision|scale|nullable` of a column as `sys.columns` reports it (the
/// length only for the types that have one, precision and scale only for the types that have them).
fn column_signature(column: &Column) -> String {
    let (type_name, max_length, precision, scale) = match &column.sql_type {
        SqlType::Boolean => ("binary", 1, 0, 0),
        SqlType::Reference => ("binary", 16, 0, 0),
        SqlType::TableKey => ("binary", 4, 0, 0),
        SqlType::Binary(n) => ("binary", i64::from(*n), 0, 0),
        SqlType::VarBinary(n) => ("varbinary", i64::from(*n), 0, 0),
        SqlType::VarBinaryMax => ("varbinary", -1, 0, 0),
        SqlType::Numeric(p, s) => ("numeric", 0, i64::from(*p), i64::from(*s)),
        SqlType::Int => ("int", 0, 0, 0),
        SqlType::BigInt => ("bigint", 0, 0, 0),
        SqlType::DateTime2 => ("datetime2", 0, 0, 0),
        SqlType::NVarChar(n) => ("nvarchar", 2 * i64::from(*n), 0, 0),
        SqlType::NVarCharMax => ("nvarchar", -1, 0, 0),
        SqlType::NChar(n) => ("nchar", 2 * i64::from(*n), 0, 0),
        SqlType::Timestamp => ("timestamp", 0, 0, 0),
    };
    format!(
        "{}|{type_name}|{max_length}|{precision}|{scale}|{}",
        column.name,
        u8::from(column.nullable)
    )
}

/// The assertion that one index of `dbo.<table><suffix>` exists (a primary key has the empty name).
fn assert_index(
    sql: &mut String,
    object: &str,
    name: &str,
    unique: bool,
    clustered: bool,
    columns: &str,
) {
    assert_that(
        sql,
        &format!(
            "NOT EXISTS (SELECT 1 FROM sys.indexes i WHERE i.object_id = OBJECT_ID(N'{object}') \
             AND i.type = {} AND i.is_unique = {} \
             AND (CASE WHEN i.is_primary_key = 1 THEN N'' ELSE i.name END) = N'{}' \
             AND (SELECT STRING_AGG(c.name, N',') WITHIN GROUP (ORDER BY ic.key_ordinal) \
             FROM sys.index_columns ic JOIN sys.columns c ON c.object_id = ic.object_id AND c.column_id = ic.column_id \
             WHERE ic.object_id = i.object_id AND ic.index_id = i.index_id AND ic.key_ordinal > 0) = N'{}')",
            if clustered { 1 } else { 2 },
            u8::from(unique),
            quote(name),
            quote(columns)
        ),
        57504,
        &format!("{object} lacks the index {name} ({columns})"),
    );
}

mod first_publication;
pub use first_publication::assert_new_structures;

const COLUMN_AGGREGATE: &str = "STRING_AGG(CONVERT(nvarchar(max), CONCAT(c.name, N'|', t.name, N'|', \
             CASE WHEN t.name IN (N'binary', N'varbinary', N'nvarchar', N'nchar') THEN c.max_length ELSE 0 END, N'|', \
             CASE WHEN t.name = N'numeric' THEN c.precision ELSE 0 END, N'|', \
             CASE WHEN t.name IN (N'numeric', N'datetime2') THEN c.scale ELSE 0 END, N'|', c.is_nullable)), N';') \
             WITHIN GROUP (ORDER BY c.column_id)";

/// The assertions that the columns and the indexes of `dbo.<table><suffix>` are the model's.
pub fn assert_structure(sql: &mut String, table: &PhysicalTable, suffix: &str) {
    let object = format!("dbo.{}{suffix}", table.name);
    let expected = table
        .columns
        .iter()
        .map(column_signature)
        .collect::<Vec<_>>()
        .join(";");
    assert_that(
        sql,
        &format!(
            "ISNULL((SELECT {COLUMN_AGGREGATE} \
             FROM sys.columns c JOIN sys.types t ON t.user_type_id = c.user_type_id \
             WHERE c.object_id = OBJECT_ID(N'{object}')), N'') <> N'{}'",
            quote(&expected)
        ),
        57504,
        &format!("the columns of {object} are not the model's"),
    );
    let mut count = 0usize;
    for index in &table.indexes {
        count += 1;
        assert_index(
            sql,
            &object,
            &format!("{}{suffix}", index.name),
            index.unique,
            index.clustered,
            &index.columns.join(","),
        );
    }
    if let Some(pk) = &table.inline_pk {
        count += 1;
        assert_index(sql, &object, "", true, true, pk);
    }
    assert_that(
        sql,
        &format!(
            "(SELECT COUNT(*) FROM sys.indexes WHERE object_id = OBJECT_ID(N'{object}') AND type IN (1, 2)) <> {count}"
        ),
        57504,
        &format!("{object} has indexes the model does not"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brace_list;
    use crate::schema::{FieldEntry, IndexEntry, TypeEntry};

    const UUID: &str = "aaaaaaaa-0000-4000-8000-000000000001";
    fn names(max: u64) -> DbNames {
        DbNames {
            max,
            entries: vec![],
        }
    }
    fn table(name: &str, fields: Vec<FieldEntry>) -> Brace {
        let mut f = vec![Brace::atom(fields.len())];
        f.extend(fields.into_iter().map(|f| f.to_brace()));
        brace_list![
            Brace::str(name),
            Brace::str("N"),
            Brace::num(1),
            Brace::str(""),
            Brace::List(f),
            brace_list![Brace::num(0)],
            brace_list![
                Brace::num(1),
                IndexEntry {
                    name: "ByDims".into(),
                    unique: true,
                    fields: vec!["Fld1".into()],
                    clustered: true
                }
                .to_brace()
            ],
            Brace::num(1),
            Brace::str("S"),
            brace_list![Brace::num(0)],
            brace_list![Brace::num(0)],
            Brace::str(""),
            Brace::num(0),
            Brace::num(0)
        ]
    }
    fn field(name: &str, len: u64) -> FieldEntry {
        FieldEntry::new(
            name,
            false,
            vec![TypeEntry::new("S", 0x8000_0000 | len, 0, "", 0)],
        )
    }

    #[test]
    fn catalog_reservations_advance_only_shared_header_and_do_not_reuse_numbers() {
        let target = names(20);
        let system = names(40);
        let steps = [
            NameStep::Allocate(NameRequest {
                uuid: UUID.into(),
                kind: "Reference".into(),
            }),
            NameStep::ReserveCatalog,
            NameStep::ReserveCatalog,
            NameStep::Allocate(NameRequest {
                uuid: UUID.into(),
                kind: "Fld".into(),
            }),
        ];
        let (target_after, system_after) =
            allocate_extension_names(&target, &system, &[99], &steps).unwrap();
        assert_eq!(target_after.max, 103);
        assert_eq!(
            target_after
                .entries
                .iter()
                .map(|e| e.number)
                .collect::<Vec<_>>(),
            [100, 103]
        );
        assert_eq!(
            system_after,
            DbNames {
                max: 102,
                entries: vec![]
            }
        );
        assert_eq!(target, names(20));
        assert_eq!(system, names(40));
    }

    #[test]
    fn duplicate_allocations_and_counter_overflow_are_refused() {
        let a = NameStep::Allocate(NameRequest {
            uuid: UUID.into(),
            kind: "Fld".into(),
        });
        assert!(
            allocate_extension_names(&names(1), &names(2), &[], &[a.clone(), a.clone()]).is_err()
        );
        assert!(allocate_extension_names(&names(u64::MAX), &names(0), &[], &[a]).is_err());
    }

    fn fresh_namespace_request(uuid: &str, kind: &str) -> NameStep {
        NameStep::Allocate(NameRequest {
            uuid: uuid.into(),
            kind: kind.into(),
        })
    }

    #[test]
    fn dimension_key_requires_a_new_field_and_its_own_number() {
        let field = fresh_namespace_request(UUID, "Fld");
        let index = fresh_namespace_request(UUID, "ByDims");
        let allocate =
            |steps: &[NameStep]| allocate_extension_names(&names(9), &names(10), &[], steps);
        assert!(allocate(std::slice::from_ref(&index)).is_err());
        assert!(allocate(&[index.clone(), field.clone()]).is_err());
        assert!(allocate(&[field.clone(), index.clone(), index.clone()]).is_err());
        let (retained, _) = allocate(std::slice::from_ref(&field)).unwrap();
        assert!(
            allocate_extension_names(&retained, &names(10), &[], std::slice::from_ref(&index))
                .is_err()
        );
        let (next, system) = allocate(&[field, index]).unwrap();
        assert_eq!(next.number_of(UUID, "Fld"), Some(11));
        assert_eq!(next.number_of(UUID, "ByDims"), Some(12));
        assert_eq!(system, names(10));
    }

    #[test]
    fn fresh_namespace_refuses_an_underreported_counter_in_any_ledger() {
        let mut invalid = names(100);
        invalid.append(UUID, "Fld", 110).unwrap();
        invalid.max = 80;
        let step = fresh_namespace_request("bbbbbbbb-0000-4000-8000-000000000001", "Fld");
        for (main, system, others) in [
            (invalid.clone(), names(10), vec![]),
            (names(10), invalid.clone(), vec![]),
            (names(10), names(20), vec![invalid.clone()]),
        ] {
            let error =
                allocate_new_extension_names(&main, &system, &others, std::slice::from_ref(&step))
                    .unwrap_err();
            assert!(error.to_string().contains("above its header"));
        }
    }

    #[test]
    fn fresh_namespace_refuses_previous_identity_even_with_another_kind_or_case() {
        let mut historical = names(5);
        historical.append(UUID, "Reference", 6).unwrap();
        let request = fresh_namespace_request(&UUID.to_ascii_uppercase(), "Fld");
        for (main, system, others) in [
            (historical.clone(), names(10), vec![]),
            (names(10), historical.clone(), vec![]),
            (names(10), names(20), vec![historical.clone()]),
        ] {
            let error = allocate_new_extension_names(
                &main,
                &system,
                &others,
                std::slice::from_ref(&request),
            )
            .unwrap_err();
            assert!(error.to_string().contains("already mapped"));
        }
    }

    #[test]
    fn fresh_namespace_refuses_empty_reservation_only_and_nil_requests() {
        for requests in [
            vec![],
            vec![NameStep::ReserveCatalog],
            vec![fresh_namespace_request(
                "00000000-0000-0000-0000-000000000000",
                "Reference",
            )],
        ] {
            assert!(allocate_new_extension_names(&names(10), &names(20), &[], &requests).is_err());
        }
    }

    #[test]
    fn fresh_namespace_refuses_ambiguous_retained_mapping_identities() {
        use crate::names::NameEntry;
        let mapped = "bbbbbbbb-0000-4000-8000-000000000001";
        let other = "cccccccc-0000-4000-8000-000000000001";
        let entry = |uuid: &str, kind: &str, number| NameEntry {
            uuid: uuid.into(),
            kind: kind.into(),
            number,
        };
        let request = fresh_namespace_request(UUID, "Reference");
        for entries in [
            vec![
                entry(mapped, "Fld", 5),
                entry(&mapped.to_ascii_uppercase(), "Fld", 6),
            ],
            vec![entry(mapped, "Fld", 5), entry(other, "fld", 5)],
            vec![entry("invalid-uuid", "Fld", 5)],
        ] {
            let bad = DbNames { max: 10, entries };
            for (main, system, neighbors) in [
                (bad.clone(), names(20), vec![]),
                (names(20), bad.clone(), vec![]),
                (names(20), names(30), vec![bad.clone()]),
            ] {
                assert!(
                    allocate_new_extension_names(
                        &main,
                        &system,
                        &neighbors,
                        std::slice::from_ref(&request)
                    )
                    .is_err()
                );
            }
        }
        let valid = DbNames {
            max: 10,
            entries: vec![
                entry(mapped, "Reference", 5),
                entry(mapped, "Fld", 6),
                entry(other, "VT", 5),
                entry("00000000-0000-0000-0000-000000000000", "Service", 7),
                entry("00000000-0000-0000-0000-000000000000", "Service", 8),
            ],
        };
        assert!(allocate_new_extension_names(&valid, &names(20), &[], &[request]).is_ok());
    }

    #[test]
    fn fresh_namespace_preserves_ledgers_and_allocates_above_every_counter() {
        let main = names(60);
        let mut system = names(30);
        system
            .append("bbbbbbbb-0000-4000-8000-000000000001", "Fld", 35)
            .unwrap();
        let other = vec![names(50), names(100)];
        let system_before = system.clone();
        let (target, shared) = allocate_new_extension_names(
            &main,
            &system,
            &other,
            &[
                fresh_namespace_request(UUID, "Reference"),
                NameStep::ReserveCatalog,
                fresh_namespace_request(UUID, "Fld"),
            ],
        )
        .unwrap();
        assert_eq!(target.number_of(UUID, "Reference"), Some(101));
        assert_eq!(target.number_of(UUID, "Fld"), Some(103));
        assert_eq!(target.max, 103);
        assert_eq!(shared.max, 102);
        assert_eq!(shared.entries, system_before.entries);
        assert_eq!(system, system_before);
        assert_eq!(main, names(60));
        assert_eq!(other, vec![names(50), names(100)]);
    }

    #[test]
    fn new_tables_are_created_empty_and_unknown_old_entries_stay_intact() {
        let kept = table("InfoRg1", vec![field("Fld1", 40)]);
        let before = DbSchema::from_tables(vec![kept.clone()]).to_text();
        let next = table("InfoRg2", vec![field("Fld1", 80), field("Fld2", 100)]);
        let plan = SchemaPlan::build(
            &before,
            &[TableChange {
                before: None,
                after: next.clone(),
            }],
        )
        .unwrap();
        assert_eq!(
            DbSchema::parse(&plan.after).unwrap().tables(),
            &[kept, next]
        );
        let sql = plan.ddl().unwrap();
        assert!(sql.contains("create table dbo._InfoRg2X1"));
        assert!(sql.contains("INDEX _InfoRg2_1X1 ON dbo._InfoRg2X1"));
        assert!(!sql.contains("DROP TABLE"));
        assert!(!sql.contains("INSERT dbo"));
        assert_eq!(plan.before, before);
    }

    #[test]
    fn first_base_relocation_keeps_the_schema_entry_and_moves_data_to_x1() {
        let keep = table("InfoRg2", vec![field("Fld1", 40)]);
        let relocate = table("InfoRg1", vec![field("Fld1", 40)]);
        let base = DbSchema::from_tables(vec![relocate.clone()]).to_text();
        let before = DbSchema::from_tables(vec![keep.clone()]).to_text();
        let plan =
            SchemaPlan::build_with_base_relocations(&before, &[], &base, &["InfoRg1"]).unwrap();
        assert_eq!(
            DbSchema::parse(&plan.after).unwrap().tables(),
            &[keep, relocate]
        );

        let sql = plan.ddl().unwrap();
        let admission = plan.preflight_sql();
        assert!(sql.starts_with(&admission));
        assert!(!admission.contains("DELETE FROM") && !admission.contains("create table"));
        assert_eq!(
            plan.tables[0].touched_table_names().collect::<Vec<_>>(),
            ["_InfoRg1", "_InfoRg1X1"]
        );
        assert!(sql.contains("OBJECT_ID(N'dbo._InfoRg1',N'U') IS NULL"));
        assert!(sql.contains("create table dbo._InfoRg1X1"));
        assert!(sql.contains("INSERT dbo._InfoRg1X1 ([_Fld1]) SELECT [_Fld1] FROM dbo._InfoRg1 WITH(TABLOCKX,HOLDLOCK)"));
        assert!(sql.contains("FROM dbo._InfoRg1X1 EXCEPT SELECT [_Fld1] FROM dbo._InfoRg1"));
        let check = sql.find("Extension data copy contents differ").unwrap();
        let delete = sql.find("DELETE FROM dbo._InfoRg1;").unwrap();
        assert!(check < delete);
        assert!(!sql.contains("DROP TABLE"));
        assert!(!sql.contains("sp_rename"));
    }

    fn catalog_with_sections() -> Brace {
        let source = br#"{"Reference7","N",7,"",
{6,
{"ID",0,{1,{"R",0,0,"Reference7",2}},"",0},
{"Version",0,{1,{"V",0,0,"",0}},"",0},
{"Marked",0,{1,{"L",0,0,"",0}},"",0},
{"Code",0,{1,{"S",12,0,"",0}},"",0},
{"Description",0,{1,{"S",60,0,"",0}},"",0},
{"Fld12",0,{1,{"S",8,0,"",0}},"",0}
},{0},
{2,
{"ByCode",0,{2,"Code","ID"},0,0,0,{0},0,0},
{"ByDescription",0,{2,"Description","ID"},0,0,0,{0},0,0}
},1,"R",{0},{0},"",0,0}"#;
        let mut catalog = crate::brace::parse_row(source).unwrap();
        catalog.as_list_mut().unwrap()[5] = brace_list![
            Brace::num(2),
            crate::schema::subtable_entry(
                "VT20",
                "Reference7",
                "LineNo21",
                &[field("Fld22", 20)],
                &[]
            ),
            crate::schema::subtable_entry(
                "VT30",
                "Reference7",
                "LineNo31",
                &[field("Fld32", 30)],
                &[]
            )
        ];
        catalog
    }

    #[test]
    fn first_adopted_catalog_field_relocates_existing_rows_and_both_sections() {
        let catalog = catalog_with_sections();
        let mut extended = catalog.clone();
        let new_field =
            FieldEntry::new("Fld99", false, vec![TypeEntry::new("R", 0, 0, "Enum88", 3)]);
        crate::schema::insert_field(&mut extended, 6, &new_field).unwrap();
        let base = DbSchema::from_tables(vec![catalog.clone()]).to_text();
        let before = DbSchema::empty().to_text();
        let change = TableChange {
            before: Some(catalog),
            after: extended.clone(),
        };

        let plan =
            SchemaPlan::build_with_base_relocations(&before, &[change], &base, &["Reference7"])
                .unwrap();
        assert_eq!(DbSchema::parse(&plan.after).unwrap().tables(), &[extended]);
        assert_eq!(plan.tables.len(), 3);
        let preflight = plan.preflight_sql();
        assert!(preflight.contains("ALTER ANY SECURITY POLICY"));
        let sql = plan.ddl().unwrap();
        for source in ["_Reference7", "_Reference7_VT20", "_Reference7_VT30"] {
            let predicate = format!(
                "sys.security_predicates WHERE target_object_id=OBJECT_ID(N'dbo.{source}')"
            );
            assert!(preflight.contains(&predicate));
            let policy_check = sql.rfind(&predicate).unwrap();
            let lock = sql
                .find(&format!(
                    "@ExtensionSourceLock=1 FROM dbo.{source} WITH(TABLOCKX,HOLDLOCK)"
                ))
                .unwrap();
            let copy = sql.find(&format!("INSERT dbo.{source}X1")).unwrap();
            let delete = sql.find(&format!("DELETE FROM dbo.{source};")).unwrap();
            assert!(lock < policy_check && policy_check < copy && copy < delete);
            assert!(sql[copy..delete].contains("Extension data copy contents differ"));
        }
        assert!(
            sql.contains("CONVERT(binary(16),0x) FROM dbo._Reference7 WITH(TABLOCKX,HOLDLOCK)")
        );
        assert!(!sql.contains("DROP TABLE"));
    }

    #[test]
    fn new_constant_uses_the_native_record_key_and_empty_typed_value() {
        let entry = crate::schema::constant_entry(71, 72, TypeEntry::new("R", 0, 0, "Enum81", 3));
        let expected = crate::brace::parse_row(
            br#"{"Const71","N",71,"",{2,{"Fld72",0,{1,{"R",0,0,"Enum81",3}},"",0},{"RecordKey",0,{1,{"B",1,0,"",0}},"",0}},{0},{1,{"ByKey",1,{1,"RecordKey"},1,0,0,{0},0,0}},1,"S",{0},{0},"",0,0}"#,
        ).unwrap();
        assert_eq!(entry, expected);
        let plan = SchemaPlan::build(
            &DbSchema::empty().to_text(),
            &[TableChange {
                before: None,
                after: entry,
            }],
        )
        .unwrap();
        let [table] = plan.tables.as_slice() else {
            panic!("one physical constant table")
        };
        assert_eq!(
            table.initialize_constant().unwrap(),
            "INSERT dbo._Const71X1(_Fld72RRef,_RecordKey) VALUES(CONVERT(binary(16),0x),0x31); IF @@ROWCOUNT<>1 THROW 57507,N'Constant initialization failed',1;\n",
        );
    }

    #[test]
    fn shared_catalogue_rebuild_copies_x1_and_keeps_owner_indexes() {
        let source = br#"{"Reference7","N",7,"",
{4,
{"ID",0,{1,{"R",0,0,"Reference7",1}},"",0},
{"OwnerID",0,{1,{"R",0,0,"Reference1",1}},"",0},
{"Description",0,{1,{"S",60,0,"",0}},"",0},
{"Fld12",0,{1,{"S",8,0,"",0}},"",0}
},{0},
{1,{"OwnerDescr",0,{3,"OwnerID","Description","ID"},0,0,0,{0},0,0}},
1,"R",{0},{0},"",0,0}"#;
        let catalogue = crate::brace::parse_row(source).unwrap();
        let mut extended = catalogue.clone();
        let date = FieldEntry::new("Fld99", false, vec![TypeEntry::new("T", 0, 0, "", 0)]);
        crate::schema::insert_field(&mut extended, 4, &date).unwrap();
        assert!(crate::schema::add_field_indexes(&mut extended.clone(), "Fld99", false).is_err());
        assert_eq!(
            crate::schema::add_adopted_catalogue_date_indexes(&mut extended, "Fld99").unwrap(),
            ["ByOwnerFieldFld99", "ByFieldFld99"],
        );
        let before = DbSchema::from_tables(vec![catalogue.clone()]).to_text();
        let plan = SchemaPlan::build(
            &before,
            &[TableChange {
                before: Some(catalogue),
                after: extended,
            }],
        )
        .unwrap();
        let guard =
            "sys.security_predicates WHERE target_object_id=OBJECT_ID(N'dbo._Reference7X1')";
        assert!(plan.preflight_sql().contains(guard));
        assert!(plan.preflight_sql().contains("sys.trigger_events"));
        let sql = plan.ddl().unwrap();
        assert!(
            sql.find("sys.server_trigger_events").unwrap()
                < sql.to_ascii_lowercase().find("create table").unwrap()
        );
        let lock = sql
            .find("FROM dbo._Reference7X1 WITH(TABLOCKX,HOLDLOCK)")
            .unwrap();
        let policy = sql.rfind(guard).unwrap();
        let copy = sql.find("INSERT dbo._Reference7X1NG").unwrap();
        let drop_table = sql.find("DROP TABLE dbo._Reference7X1;").unwrap();
        assert!(lock < policy && policy < copy && copy < drop_table);
        let guarded_copy = &sql[lock..copy];
        assert!(guarded_copy.contains("the columns of dbo._Reference7X1 are not the model"));
        assert!(
            guarded_copy.contains(
                "sys.foreign_keys WHERE parent_object_id=OBJECT_ID(N'dbo._Reference7X1')"
            )
        );
    }

    #[test]
    fn adopted_catalog_relocation_refuses_changed_sections_or_base_image() {
        let catalog = catalog_with_sections();
        let mut extended = catalog.clone();
        crate::schema::insert_field(&mut extended, 6, &field("Fld99", 25)).unwrap();
        let base = DbSchema::from_tables(vec![catalog.clone()]).to_text();
        let before = DbSchema::empty().to_text();

        let wrong_before = TableChange {
            before: Some(extended.clone()),
            after: extended.clone(),
        };
        assert!(
            SchemaPlan::build_with_base_relocations(
                &before,
                &[wrong_before],
                &base,
                &["Reference7"]
            )
            .unwrap_err()
            .to_string()
            .contains("differs from the supplied before image")
        );

        extended.as_list_mut().unwrap()[5] = brace_list![Brace::num(0)];
        let removed_sections = TableChange {
            before: Some(catalog),
            after: extended,
        };
        assert!(
            SchemaPlan::build_with_base_relocations(
                &before,
                &[removed_sections],
                &base,
                &["Reference7"]
            )
            .unwrap_err()
            .to_string()
            .contains("changes indexes, subtables or other metadata")
        );
    }

    #[test]
    fn first_base_relocation_rejects_conflicting_or_missing_register_entries() {
        let register = table("InfoRg1", vec![field("Fld1", 40)]);
        let base = DbSchema::from_tables(vec![register.clone()]).to_text();
        let duplicate_base = DbSchema::from_tables(vec![register.clone(), register]).to_text();
        let empty = DbSchema::from_tables(Vec::new()).to_text();
        assert!(SchemaPlan::build_with_base_relocations(&base, &[], &base, &["InfoRg1"]).is_err());
        assert!(SchemaPlan::build_with_base_relocations(&empty, &[], &base, &["InfoRg2"]).is_err());
        assert!(
            SchemaPlan::build_with_base_relocations(&empty, &[], &base, &["InfoRg1", "InfoRg1"])
                .is_err()
        );
        assert!(
            SchemaPlan::build_with_base_relocations(&empty, &[], &duplicate_base, &["InfoRg1"])
                .is_err()
        );
    }

    const SEPARATED_CATALOG_QUEUE: &[u8] = br#"{"ReferenceChngR7","N",7,"",
{4,
{"Node",0,{1,{"R",0,0,"",4}},"",0},
{"MessageNo",1,{1,{"N",10,0,"",0}},"",0},
{"ID",0,{1,{"R",0,0,"Reference19",3}},"",0},
{"Fld31",0,{1,{"N",7,0,"",0}},"",0}
},
{0},
{2,
{"ByNodeMsg",1,{3,"Node","MessageNo","ID"},0,0,0,{0},0,0},
{"ByDataKey",1,{2,"ID","Node"},1,0,0,{0},0,0}
},1,"R",{1,{{1,"Fld31"}}},{1,{{1,"Fld31"}}},"",0,0}"#;

    #[test]
    fn first_catalog_queue_relocation_preserves_registration_keys_and_separation() {
        let queue = crate::brace::parse_row(SEPARATED_CATALOG_QUEUE).unwrap();
        let base = DbSchema::from_tables(vec![queue.clone()]).to_text();
        let empty = DbSchema::empty().to_text();
        let plan =
            SchemaPlan::build_with_base_relocations(&empty, &[], &base, &["ReferenceChngR7"])
                .unwrap();

        assert_eq!(DbSchema::parse(&plan.after).unwrap().tables(), &[queue]);
        assert_eq!(
            plan.tables[0].touched_table_names().collect::<Vec<_>>(),
            ["_ReferenceChngR7", "_ReferenceChngR7X1"]
        );
        let sql = plan.ddl().unwrap();
        assert!(sql.contains("INDEX _ReferenceChngR7_1X1"));
        assert!(sql.contains("INDEX _ReferenceChngR7_2X1"));
        for column in ["_Fld31", "_NodeTRef", "_NodeRRef", "_MessageNo", "_IDRRef"] {
            assert!(sql.contains(&format!("[{column}]")));
        }
        assert!(
            sql.find("Extension data copy contents differ").unwrap()
                < sql.find("DELETE FROM dbo._ReferenceChngR7;").unwrap()
        );
        assert!(!sql.contains("DROP TABLE"));
    }

    #[test]
    fn first_catalog_queue_relocation_refuses_unmodeled_key_or_storage() {
        let source = std::str::from_utf8(SEPARATED_CATALOG_QUEUE).unwrap();
        let empty = DbSchema::empty().to_text();
        for candidate in [
            source.replace(r#""ByDataKey",1"#, r#""ByDataKey",0"#),
            source.replace(r#"{"R",0,0,"",4}"#, r#"{"R",0,0,"Reference19",3}"#),
            source.replacen(r#"{1,{{1,"Fld31"}}}"#, "{0}", 1),
        ] {
            let entry = crate::brace::parse_row(candidate.as_bytes()).unwrap();
            let base = DbSchema::from_tables(vec![entry]).to_text();
            assert!(
                SchemaPlan::build_with_base_relocations(&empty, &[], &base, &["ReferenceChngR7"],)
                    .is_err()
            );
        }
    }

    #[test]
    fn rebuild_keeps_prior_values_and_checks_both_copy_directions_before_drop() {
        let old = table("InfoRg1", vec![field("Fld1", 40)]);
        let next = table(
            "InfoRg1",
            vec![
                field("Fld1", 40),
                FieldEntry::new("Fld2", false, vec![TypeEntry::new("N", 15, 2, "", 0)]),
            ],
        );
        let before = DbSchema::from_tables(vec![old.clone()]).to_text();
        let plan = SchemaPlan::build(
            &before,
            &[TableChange {
                before: Some(old),
                after: next,
            }],
        )
        .unwrap();
        let sql = plan.ddl().unwrap();
        assert!(sql.contains("INSERT dbo._InfoRg1X1NG ([_Fld1],[_Fld2]) SELECT [_Fld1],0 FROM dbo._InfoRg1X1 WITH(TABLOCKX,HOLDLOCK)"));
        let check = sql.find("Extension data copy contents differ").unwrap();
        let drop = sql.find("DROP TABLE dbo._InfoRg1X1").unwrap();
        assert!(check < drop);
        assert!(sql.contains("FROM dbo._InfoRg1X1 EXCEPT SELECT [_Fld1] FROM dbo._InfoRg1X1NG"));
        assert!(sql.contains("FROM dbo._InfoRg1X1NG EXCEPT SELECT [_Fld1] FROM dbo._InfoRg1X1"));
    }

    #[test]
    fn destructive_edits_and_sql_identifier_injection_are_rejected_before_ddl() {
        let old = table("InfoRg1", vec![field("Fld1", 40)]);
        let before = DbSchema::from_tables(vec![old.clone()]).to_text();
        let changed = table("InfoRg1", vec![field("Fld1", 10)]);
        assert!(
            SchemaPlan::build(
                &before,
                &[TableChange {
                    before: Some(old.clone()),
                    after: changed
                }]
            )
            .is_err()
        );
        let removed = table("InfoRg1", vec![field("Fld2", 40)]);
        assert!(
            SchemaPlan::build(
                &before,
                &[TableChange {
                    before: Some(old),
                    after: removed
                }]
            )
            .is_err()
        );
        let malicious = table("InfoRg2;DROP_TABLE", vec![field("Fld1", 40)]);
        assert!(
            SchemaPlan::build(
                &before,
                &[TableChange {
                    before: None,
                    after: malicious
                }]
            )
            .is_err()
        );
    }
}
