//! `DBSchema`: the table structure of the infobase, and the SQL it stands for.
//!
//! `DBSchema.SerializedData` (equal to `SchemaStorage.CurrentSchema` of `SchemaID 0`) is brace text
//! `{0,{<count>,<table>,...}}`; `SchemaStorage.NewGenCreated` has the same shape. The platform creates
//! the tables and indexes from it, so the text is enough to regenerate them.
//!
//! ```text
//! table    = {"<Name>","N",<num>,"",<fields>,<subtables>,<indexes>,1,"R"|"S",<sepA>,<sepB>,"",0,0}
//! subtable = {"VT<n>","I",0,"<Owner>",<fields>,{0},<indexes>,1,"S",{0},{0},"",0,0}
//! fields   = {<n>,<field>...}       field = {"<name>",<nullable>,{<n>,<type>...},"",0}
//! type     = {"B",len,0,"",0}       binary(len); bit 31 of len set: varbinary(len & 0x7fffffff | max)
//!            {"L",0,0,"",0}         boolean, binary(1)
//!            {"N",p,s,"",0[,1|2]}   numeric(p, s); sixth element 1 and s = 0: int / bigint; 2: identity
//!            {"T",0,0,"",0}         datetime2(0) (dates are stored +2000 years)
//!            {"S",len,0,"",0}       nvarchar(len & 0x7fffffff) if bit 31 is set, else nchar(len); 0: max
//!            {"R",0,0,"<Table>"|"",k}   a reference: typed -> RRef binary(16); untyped -> TRef binary(4) + RRef
//!            {"V",0,0,"",0}         timestamp (row version)
//!            {"E",0,0,"",0}         the discriminator of a composite type, binary(1)
//! index    = {"<name>",<unique>,{<n>,"<field>"...},<clustered>,<flag>,0,{0},0,0}
//! sepA/sepB = {0} | {1,{{<n>,"<field>"...}}}   data-separator columns of the table / of its sub-table indexes
//! ```
//!
//! Tables are read through views over the [`Brace`] tree, so a text the model does not fully understand
//! still round-trips byte for byte; the few edits (a field inserted, a table moved) are tree surgery.

use anyhow::{Context, Result, anyhow, bail, ensure};

use crate::brace::{Brace, parse_row, serialize_row};
use crate::brace_list;

// ---------------------------------------------------------------------------
// The whole text.

/// A parsed `DBSchema` (or `NewGenCreated`): the table entries in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbSchema {
    tables: Vec<Brace>,
}

impl DbSchema {
    pub fn empty() -> Self {
        Self { tables: Vec::new() }
    }

    pub fn from_tables(tables: Vec<Brace>) -> Self {
        Self { tables }
    }

    /// Parses the text (BOM optional): `{0,{<count>,<table>...}}`.
    pub fn parse(text: &[u8]) -> Result<Self> {
        let root = parse_row(text).context("DBSchema is not brace text")?;
        let outer = root.as_list().context("DBSchema is not a list")?;
        let [zero, body] = outer else {
            bail!("DBSchema has {} elements, expected 2", outer.len());
        };
        if zero.as_atom() != Some("0") {
            bail!("DBSchema does not start with 0");
        }
        let body = body.as_list().context("DBSchema has no table list")?;
        let Some((count, tables)) = body.split_first() else {
            bail!("DBSchema table list is empty");
        };
        let count: usize = count
            .as_atom()
            .and_then(|count| count.parse().ok())
            .context("DBSchema table count is not a number")?;
        if count != tables.len() {
            bail!("DBSchema counts {count} tables, holds {}", tables.len());
        }
        Ok(Self {
            tables: tables.to_vec(),
        })
    }

    /// The text with its BOM, as the platform lays it out.
    pub fn to_text(&self) -> Vec<u8> {
        let mut body = vec![Brace::atom(self.tables.len())];
        body.extend(self.tables.iter().cloned());
        serialize_row(&brace_list![Brace::num(0), Brace::List(body)])
    }

    pub fn tables(&self) -> &[Brace] {
        &self.tables
    }

    pub fn len(&self) -> usize {
        self.tables.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tables.is_empty()
    }

    /// The position of a top-level table by name (`Reference20`).
    pub fn position(&self, name: &str) -> Option<usize> {
        self.tables
            .iter()
            .position(|table| table_name(table) == Some(name))
    }

    /// Top-level logical relation name without interpreting its unrelated
    /// field and index layout.
    pub fn name_at(&self, position: usize) -> Result<&str> {
        self.tables
            .get(position)
            .and_then(table_name)
            .context("missing logical table name")
    }

    pub fn view(&self, position: usize) -> Result<TableView<'_>> {
        TableView::new(
            self.tables
                .get(position)
                .ok_or_else(|| anyhow!("no table at {position}"))?,
        )
    }

    pub fn named(&self, name: &str) -> Result<TableView<'_>> {
        let position = self
            .position(name)
            .ok_or_else(|| anyhow!("DBSchema has no table {name}"))?;
        self.view(position)
    }

    /// Removes a table and returns its entry.
    pub fn remove(&mut self, name: &str) -> Result<Brace> {
        let position = self
            .position(name)
            .ok_or_else(|| anyhow!("DBSchema has no table {name}"))?;
        Ok(self.tables.remove(position))
    }

    /// Inserts an entry before the table `anchor`, or at the end when there is
    /// no such table.
    pub fn insert_before(&mut self, anchor: &str, entry: Brace) {
        match self.position(anchor) {
            Some(position) => self.tables.insert(position, entry),
            None => self.tables.push(entry),
        }
    }

    /// First-publication order for a newly allocated relation. Unlike a
    /// rebuild, a newly created ConfigChngR stays at its allocation position
    /// before subsequent constant and job relations.
    pub fn append_initial(&mut self, entry: Brace) -> Result<()> {
        let name = table_name(&entry).context("initial table name is absent")?;
        if self.position(name).is_some() {
            bail!("initial schema already has table {name}");
        }
        self.tables.push(entry);
        Ok(())
    }

    /// Puts a table the platform makes or rebuilds where the platform puts it: at the **end** of the list, in the order it
    /// makes them, ahead of `ConfigChngR` when that is the last table. On the БСП the change register is the last table
    /// because the platform rebuilds it in every apply, after the others; on the ERP УХ, where the register is empty, the
    /// platform does not rebuild it, it stays in the middle of the list and the rebuilt tables go to the very end (traced by
    /// track rcheck on the УХ: `b1` positions 16 851-16 856 of 16 857, `c1` the same). Created tables come before the rebuilt
    /// ones (S1-F); both use this place, so the three placements compose.
    pub fn insert_rebuilt(&mut self, entry: Brace) {
        let last = self.tables.len().checked_sub(1);
        match last {
            Some(last) if table_name(&self.tables[last]) == Some("ConfigChngR") => {
                self.tables.insert(last, entry)
            }
            _ => self.tables.push(entry),
        }
    }
}

fn table_name(table: &Brace) -> Option<&str> {
    table.as_list()?.first()?.as_str()
}

// ---------------------------------------------------------------------------
// Entries.

/// One type entry `{tag,a,b,ref,k[,six]}` of a field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeEntry {
    pub tag: String,
    pub a: u64,
    pub b: u64,
    pub reference: String,
    pub k: i64,
    /// The optional sixth element: 1 an integer, 2 an identity integer.
    pub six: Option<i64>,
}

impl TypeEntry {
    pub fn new(tag: &str, a: u64, b: u64, reference: &str, k: i64) -> Self {
        Self {
            tag: tag.to_owned(),
            a,
            b,
            reference: reference.to_owned(),
            k,
            six: None,
        }
    }

    fn parse(node: &Brace) -> Result<Self> {
        let fields = node.as_list().context("a type entry is not a list")?;
        if fields.len() < 5 {
            bail!(
                "a type entry has {} elements, expected 5 or 6",
                fields.len()
            );
        }
        Ok(Self {
            tag: fields[0]
                .as_str()
                .context("a type entry has no tag")?
                .to_owned(),
            a: unsigned(&fields[1], "a type entry length")?,
            b: unsigned(&fields[2], "a type entry scale")?,
            reference: fields[3]
                .as_str()
                .context("a type entry has no reference")?
                .to_owned(),
            k: signed(&fields[4], "a type entry kind")?,
            six: match fields.get(5) {
                Some(six) => Some(signed(six, "a type entry flag")?),
                None => None,
            },
        })
    }

    pub fn to_brace(&self) -> Brace {
        let mut items = vec![
            Brace::str(&self.tag),
            Brace::atom(self.a),
            Brace::atom(self.b),
            Brace::str(&self.reference),
            Brace::num(self.k),
        ];
        if let Some(six) = self.six {
            items.push(Brace::num(six));
        }
        Brace::List(items)
    }
}

/// A field: one or more type entries (several = a composite type).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldEntry {
    pub name: String,
    pub nullable: bool,
    pub types: Vec<TypeEntry>,
}

impl FieldEntry {
    pub fn new(name: &str, nullable: bool, types: Vec<TypeEntry>) -> Self {
        Self {
            name: name.to_owned(),
            nullable,
            types,
        }
    }

    /// `{"<name>",<nullable>,{<n>,<type>...},"",0}`
    pub fn to_brace(&self) -> Brace {
        let mut types = vec![Brace::atom(self.types.len())];
        types.extend(self.types.iter().map(TypeEntry::to_brace));
        brace_list![
            Brace::str(&self.name),
            Brace::flag(self.nullable),
            Brace::List(types),
            Brace::str(""),
            Brace::num(0)
        ]
    }

    fn parse(node: &Brace) -> Result<Self> {
        let fields = node.as_list().context("a field is not a list")?;
        if fields.len() != 5 {
            bail!("a field has {} elements, expected 5", fields.len());
        }
        let name = fields[0].as_str().context("a field has no name")?;
        let types = fields[2]
            .as_list()
            .with_context(|| format!("field {name} has no type list"))?;
        let Some((count, entries)) = types.split_first() else {
            bail!("field {name} has an empty type list");
        };
        if unsigned(count, "a type count")? != entries.len() as u64 {
            bail!("field {name} counts its types wrong");
        }
        Ok(Self {
            name: name.to_owned(),
            nullable: unsigned(&fields[1], "a nullable flag")? == 1,
            types: entries
                .iter()
                .map(TypeEntry::parse)
                .collect::<Result<_>>()
                .with_context(|| format!("field {name}"))?,
        })
    }
}

/// A declared index `{"<name>",<unique>,{<n>,"<field>"...},<clustered>,...}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexEntry {
    pub name: String,
    pub unique: bool,
    pub fields: Vec<String>,
    pub clustered: bool,
}

impl IndexEntry {
    /// Native declaration for a generated index with the default index options.
    pub fn to_brace(&self) -> Brace {
        let mut keys = vec![Brace::atom(self.fields.len())];
        keys.extend(self.fields.iter().map(Brace::str));
        brace_list![
            Brace::str(&self.name),
            Brace::flag(self.unique),
            Brace::List(keys),
            Brace::flag(self.clustered),
            Brace::num(0),
            Brace::num(0),
            brace_list![Brace::num(0)],
            Brace::num(0),
            Brace::num(0)
        ]
    }

    fn parse(node: &Brace) -> Result<Self> {
        let items = node.as_list().context("an index is not a list")?;
        if items.len() != 9 {
            bail!("an index has {} elements, expected 9", items.len());
        }
        let name = items[0].as_str().context("an index has no name")?;
        let names = items[2]
            .as_list()
            .with_context(|| format!("index {name} has no field list"))?;
        let Some((count, fields)) = names.split_first() else {
            bail!("index {name} has an empty field list");
        };
        if unsigned(count, "an index field count")? != fields.len() as u64 {
            bail!("index {name} counts its fields wrong");
        }
        Ok(Self {
            name: name.to_owned(),
            unique: unsigned(&items[1], "an index unique flag")? == 1,
            fields: fields
                .iter()
                .map(|field| {
                    field
                        .as_str()
                        .map(str::to_owned)
                        .with_context(|| format!("index {name} names a field that is not a string"))
                })
                .collect::<Result<_>>()?,
            clustered: unsigned(&items[3], "an index clustered flag")? == 1,
        })
    }
}

// ---------------------------------------------------------------------------
// A view of one table entry.

/// A read-only view of a table or sub-table entry and its optional native
/// new-generation index declarations.
#[derive(Clone, Copy, Debug)]
pub struct TableView<'a> {
    items: &'a [Brace],
}

impl<'a> TableView<'a> {
    pub fn new(node: &'a Brace) -> Result<Self> {
        let items = node.as_list().context("a table entry is not a list")?;
        if items.len() < 14 {
            bail!(
                "a table entry has {} elements, expected a complete core",
                items.len()
            );
        }
        if items[0].as_str().is_none() || items[4].as_list().is_none() {
            bail!("a table entry has no name or no fields");
        }
        let view = Self { items };
        view.additional_index_names()?;
        Ok(view)
    }

    /// `Reference20`, or `VT155` for a sub-table.
    pub fn name(&self) -> &'a str {
        self.items[0].as_str().unwrap_or_default()
    }

    /// `N` for an object's table, `I` for a sub-table.
    pub fn kind(&self) -> &'a str {
        self.items[1].as_str().unwrap_or_default()
    }

    /// Native table number. In an empty infobase's top-level system schema
    /// this is the corresponding global DBNames allocation.
    pub fn number(&self) -> Result<u64> {
        unsigned(&self.items[2], "a table number")
    }

    /// Compare the complete stored table definition excluding only its
    /// assigned top-level number. No unparsed fields are discarded.
    pub fn same_definition_except_number(&self, other: &Self) -> bool {
        self.items[..2] == other.items[..2] && self.items[3..] == other.items[3..]
    }

    /// The owner's name for a sub-table.
    pub fn owner_name(&self) -> &'a str {
        self.items[3].as_str().unwrap_or_default()
    }

    pub fn is_subtable(&self) -> bool {
        self.kind() == "I"
    }

    /// The main object relation, as opposed to an owned sub-table or a
    /// different native logical table class.
    pub fn is_object_table(&self) -> bool {
        self.kind() == "N"
    }

    pub fn fields(&self) -> Result<Vec<FieldEntry>> {
        let list = self.items[4].as_list().unwrap_or_default();
        let Some((count, fields)) = list.split_first() else {
            bail!("table {} has an empty field list", self.name());
        };
        if unsigned(count, "a field count")? != fields.len() as u64 {
            bail!("table {} counts its fields wrong", self.name());
        }
        fields
            .iter()
            .map(FieldEntry::parse)
            .collect::<Result<_>>()
            .with_context(|| format!("table {}", self.name()))
    }

    pub fn subtables(&self) -> Result<Vec<TableView<'a>>> {
        let list = self.items[5]
            .as_list()
            .with_context(|| format!("table {} has no sub-table list", self.name()))?;
        let Some((count, tables)) = list.split_first() else {
            bail!("table {} has an empty sub-table list", self.name());
        };
        if unsigned(count, "a sub-table count")? != tables.len() as u64 {
            bail!("table {} counts its sub-tables wrong", self.name());
        }
        tables.iter().map(TableView::new).collect()
    }

    pub fn indexes(&self) -> Result<Vec<IndexEntry>> {
        let list = self.items[6]
            .as_list()
            .with_context(|| format!("table {} has no index list", self.name()))?;
        let Some((count, indexes)) = list.split_first() else {
            bail!("table {} has an empty index list", self.name());
        };
        if unsigned(count, "an index count")? != indexes.len() as u64 {
            bail!("table {} counts its indexes wrong", self.name());
        }
        indexes
            .iter()
            .map(IndexEntry::parse)
            .collect::<Result<_>>()
            .with_context(|| format!("table {}", self.name()))
    }

    /// Native new-generation indexes are logical schema declarations rather
    /// than the ordinary immediate ordinal SQL/File index list.
    pub fn additional_index_names(&self) -> Result<Vec<&'a str>> {
        use ibcmd_schema::metadata_child_storage_facts::{
            ADDITIONAL_INDEX_SCHEMA_KEY, additional_index_schema_name,
        };
        let tail = &self.items[13..];
        let names = match tail {
            [zero] if zero.as_atom() == Some("0") => Vec::new(),
            [one, key, value]
                if one.as_atom() == Some("1")
                    && key.as_str() == Some(ADDITIONAL_INDEX_SCHEMA_KEY) =>
            {
                let names: Vec<_> = value
                    .as_str()
                    .context("additional index property is not a string")?
                    .split(',')
                    .collect();
                for (at, name) in names.iter().enumerate() {
                    ensure!(
                        *name == additional_index_schema_name(at + 1),
                        "invalid additional-index ordinal in table property"
                    );
                }
                names
            }
            _ => bail!("unclassified table property tail"),
        };
        let indexes = self.items[6]
            .as_list()
            .context("table index list missing")?;
        let (count, indexes) = indexes.split_first().context("table index count missing")?;
        ensure!(
            unsigned(count, "table index count")? == indexes.len() as u64,
            "table index count disagrees with declarations"
        );
        let available = if names.is_empty() {
            Vec::new()
        } else {
            self.fields()?
        };
        let mut ordinal = 0;
        let mut seen_names = std::collections::BTreeSet::new();
        for index in indexes {
            let [
                name,
                unique,
                keys,
                clustered,
                option_a,
                option_b,
                included,
                generation,
                deferred,
            ] = index.as_list().context("index declaration is not a list")?
            else {
                bail!("unclassified index declaration")
            };
            let name = name.as_str().context("index name missing")?;
            ensure!(seen_names.insert(name), "duplicate table index name");
            match (generation.as_atom(), deferred.as_atom()) {
                (Some("0"), Some("0")) => ensure!(
                    !names.contains(&name),
                    "ordinary index is listed as deferred"
                ),
                (Some("1"), Some("1")) => {
                    ensure!(
                        names.get(ordinal).copied() == Some(name),
                        "deferred declaration lacks its ordered new-generation property"
                    );
                    ordinal += 1;
                    ensure!(
                        [unique, clustered, option_a, option_b]
                            .into_iter()
                            .all(|flag| flag.as_atom() == Some("0")),
                        "unclassified deferred index options"
                    );
                    let mut seen = std::collections::BTreeSet::new();
                    for (required, values) in [(true, keys), (false, included)] {
                        let (count, fields) = values
                            .as_list()
                            .context("deferred index field list missing")?
                            .split_first()
                            .context("deferred index field count missing")?;
                        ensure!(
                            unsigned(count, "deferred index field count")? == fields.len() as u64
                                && (!required || !fields.is_empty()),
                            "invalid deferred index field count"
                        );
                        for field in fields {
                            let field = field
                                .as_str()
                                .context("deferred index field name missing")?;
                            ensure!(
                                seen.insert(field)
                                    && available.iter().any(|slot| slot.name == field),
                                "deferred index field absent or duplicated: {field}"
                            );
                        }
                    }
                }
                _ => bail!("unclassified new-generation index flags"),
            }
        }
        ensure!(
            ordinal == names.len(),
            "new-generation property lacks all its declarations"
        );
        Ok(names)
    }

    /// The fields named by the table's data-separator list (element 9).
    pub fn separators_a(&self) -> Result<Vec<String>> {
        separator_fields(&self.items[9])
    }

    /// The fields named by the separator list of the sub-table indexes (element 10).
    pub fn separators_b(&self) -> Result<Vec<String>> {
        separator_fields(&self.items[10])
    }
}

/// Add the measured new-generation logical declaration to a first-publication
/// table, leaving immediate table/index creation unchanged. The caller has
/// resolved source field identities to this table's physical logical fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitialAdditionalIndex {
    pub keys: Vec<String>,
    pub included: Vec<String>,
}

pub fn append_initial_additional_indexes(
    table: &mut Brace,
    fields: &[InitialAdditionalIndex],
) -> Result<()> {
    use ibcmd_schema::metadata_child_storage_facts::{
        ADDITIONAL_INDEX_SCHEMA_KEY, additional_index_schema_name,
    };
    let view = TableView::new(table)?;
    ensure!(
        view.additional_index_names()?.is_empty(),
        "table already has additional indexes"
    );
    let available = view.fields()?;
    let existing = view.indexes()?;
    let mut declarations = Vec::new();
    let mut names = Vec::new();
    for (ordinal, InitialAdditionalIndex { keys, included }) in fields.iter().enumerate() {
        ensure!(!keys.is_empty(), "additional index has no key fields");
        let mut seen = std::collections::BTreeSet::new();
        for key in keys.iter().chain(included) {
            ensure!(
                seen.insert(key) && available.iter().any(|slot| &slot.name == key),
                "additional index names an absent or duplicate field: {key}"
            );
        }
        let name = additional_index_schema_name(ordinal + 1);
        ensure!(
            !existing.iter().any(|index| index.name == name),
            "additional index identity collides with a declared index"
        );
        let mut declaration = IndexEntry {
            name: name.clone(),
            unique: false,
            fields: keys.clone(),
            clustered: false,
        }
        .to_brace();
        let [.., included_fields, generation, deferred] = declaration
            .as_list_mut()
            .context("additional index declaration is not a list")?
            .as_mut_slice()
        else {
            unreachable!("index builder provides flags")
        };
        *generation = Brace::num(1);
        *deferred = Brace::num(1);
        let mut included_list = vec![Brace::atom(included.len())];
        included_list.extend(included.iter().map(Brace::str));
        *included_fields = Brace::List(included_list);
        declarations.push(declaration);
        names.push(name);
    }
    let items = table.as_list_mut().context("table is not a list")?;
    let indexes = items[6].as_list_mut().context("table index list missing")?;
    indexes.extend(declarations);
    indexes[0] = Brace::atom(indexes.len() - 1);
    items[13] = Brace::flag(!names.is_empty());
    if !names.is_empty() {
        items.extend([
            Brace::str(ADDITIONAL_INDEX_SCHEMA_KEY),
            Brace::str(names.join(",")),
        ]);
    }
    TableView::new(table)?;
    Ok(())
}

/// `{0}` -> nothing; `{1,{{<n>,"<field>"...}}}` -> the names.
fn separator_fields(node: &Brace) -> Result<Vec<String>> {
    let items = node.as_list().context("a separator list is not a list")?;
    match items {
        [zero] if zero.as_atom() == Some("0") => Ok(Vec::new()),
        [one, groups] if one.as_atom() == Some("1") => {
            let mut names = Vec::new();
            for group in groups
                .as_list()
                .context("separator groups are not a list")?
            {
                let group = group.as_list().context("a separator group is not a list")?;
                let Some((count, group)) = group.split_first() else {
                    bail!("a separator group is empty");
                };
                if unsigned(count, "a separator count")? != group.len() as u64 {
                    bail!("a separator group counts its names wrong");
                }
                for name in group {
                    names.push(
                        name.as_str()
                            .context("a separator names a field that is not a string")?
                            .to_owned(),
                    );
                }
            }
            Ok(names)
        }
        _ => bail!("unknown separator list shape"),
    }
}

// ---------------------------------------------------------------------------
// Edits.

/// Inserts a field into a table entry at `at` (0 = first) and fixes the count.
pub fn insert_field(table: &mut Brace, at: usize, field: &FieldEntry) -> Result<()> {
    let items = table.as_list_mut().context("a table entry is not a list")?;
    let fields = items
        .get_mut(4)
        .and_then(Brace::as_list_mut)
        .context("a table entry has no field list")?;
    if at + 1 > fields.len() {
        bail!("cannot insert a field at {at} of {}", fields.len() - 1);
    }
    fields.insert(at + 1, field.to_brace());
    fields[0] = Brace::atom(fields.len() - 1);
    Ok(())
}

/// Replaces the field of the same name in a table entry (its type entries changed; the place stays).
pub fn replace_field(table: &mut Brace, field: &FieldEntry) -> Result<()> {
    let items = table.as_list_mut().context("a table entry is not a list")?;
    let fields = items
        .get_mut(4)
        .and_then(Brace::as_list_mut)
        .context("a table entry has no field list")?;
    let position = fields
        .iter()
        .skip(1)
        .position(|node| FieldEntry::parse(node).is_ok_and(|found| found.name == field.name))
        .with_context(|| format!("the table has no field {}", field.name))?
        + 1;
    fields[position] = field.to_brace();
    Ok(())
}

/// Removes the field `name` from a table entry, fixes the count and returns the field.
pub fn remove_field(table: &mut Brace, name: &str) -> Result<FieldEntry> {
    let items = table.as_list_mut().context("a table entry is not a list")?;
    let fields = items
        .get_mut(4)
        .and_then(Brace::as_list_mut)
        .context("a table entry has no field list")?;
    let position = fields
        .iter()
        .skip(1)
        .position(|node| FieldEntry::parse(node).is_ok_and(|field| field.name == name))
        .with_context(|| format!("the table has no field {name}"))?
        + 1;
    let field = FieldEntry::parse(&fields.remove(position))?;
    fields[0] = Brace::atom(fields.len() - 1);
    Ok(field)
}

/// Removes the declared indexes that name the field `field` from a table entry, fixes the count and
/// returns their names. The indexes the platform makes for an indexed attribute go
/// (`ByFieldFld12`, `ByOwnerFieldFld12`, `ByParentFieldFld12`, `ByField5561`); the date index of a document
/// with an additional-order attribute (`ByDocDate`, which lists the attribute last) stays and loses the field
/// from its list (case b2; the name is reported as `ByDocDate (- Fld12)`); an index of another kind that names
/// the field is refused.
pub fn remove_field_indexes(table: &mut Brace, field: &str) -> Result<Vec<String>> {
    let items = table.as_list_mut().context("a table entry is not a list")?;
    let indexes = items
        .get_mut(6)
        .and_then(Brace::as_list_mut)
        .context("a table entry has no index list")?;
    let mut removed = Vec::new();
    let mut position = 1;
    while position < indexes.len() {
        let index = IndexEntry::parse(&indexes[position])?;
        if index.fields.iter().any(|name| name == field) {
            if index.name == "ByDocDate" && index.fields.last().is_some_and(|last| last == field) {
                let names = indexes[position]
                    .as_list_mut()
                    .and_then(|entry| entry.get_mut(2))
                    .and_then(Brace::as_list_mut)
                    .context("the date index has no field list")?;
                names.pop();
                names[0] = Brace::atom(names.len() - 1);
                removed.push(format!("ByDocDate (- {field})"));
                position += 1;
                continue;
            }
            if !index.name.starts_with("By") || !index.name.contains("Field") {
                bail!(
                    "index {} names the field {field}: it is not one of the indexes of an indexed attribute",
                    index.name
                );
            }
            removed.push(index.name);
            indexes.remove(position);
        } else {
            position += 1;
        }
    }
    indexes[0] = Brace::atom(indexes.len() - 1);
    Ok(removed)
}

/// A declared index `{"<name>",<unique>,{<n>,"<field>"...},0,0,0,{0},0,0}`.
fn index_brace(name: &str, unique: bool, fields: &[&str]) -> Brace {
    declared_index_brace(name, unique, false, fields)
}

fn declared_index_brace(name: &str, unique: bool, clustered: bool, fields: &[&str]) -> Brace {
    declared_index_with_record_number(name, unique, clustered, false, fields)
}

fn declared_index_with_record_number(
    name: &str,
    unique: bool,
    clustered: bool,
    record_number: bool,
    fields: &[&str],
) -> Brace {
    let mut names = vec![Brace::atom(fields.len())];
    names.extend(fields.iter().map(|field| Brace::str(*field)));
    Brace::List(vec![
        Brace::str(name),
        Brace::num(i64::from(unique)),
        Brace::List(names),
        Brace::num(i64::from(clustered)),
        Brace::flag(record_number),
        Brace::num(0),
        Brace::List(vec![Brace::num(0)]),
        Brace::num(0),
        Brace::num(0),
    ])
}

pub use ibcmd_schema::account_chart as account_chart_layout;
pub use ibcmd_schema::accounting_register as accounting_register_layout;
pub use ibcmd_schema::accumulation_register as accumulation_register_layout;
pub use ibcmd_schema::business_task as business_task_layout;
mod business_task;
pub use business_task::*;
pub use ibcmd_schema::bot_queue;
pub use ibcmd_schema::calculation_families as calculation_layout;
pub use ibcmd_schema::characteristic_chart as characteristic_chart_layout;
pub use ibcmd_schema::document_journal as document_journal_layout;
pub use ibcmd_schema::external_data_source as external_data_source_layout;
pub use ibcmd_schema::external_data_source_children as external_data_source_child_layout;
pub use ibcmd_schema::information_register as information_register_layout;
pub use ibcmd_schema::initial_cache_phases;
pub use ibcmd_schema::integration_service as integration_service_layout;
pub use ibcmd_schema::metadata_child_storage_facts;
pub use ibcmd_schema::mssql_publication;
pub use ibcmd_schema::owned_form_references;
pub use ibcmd_schema::sequence as sequence_layout;
mod accumulation;
pub use accumulation::*;
mod account_chart;
pub use account_chart::*;
mod accounting_register;
pub use accounting_register::*;
mod calculation;
pub use calculation::*;

/// The measured reference table of a characteristic chart. Its actual
/// characteristic value domain is the generated TypeSets pattern, not a
/// column type: the TypeDescription is stored as a nullable binary body.
pub fn characteristic_chart_entry(
    number: u64,
    hierarchical: bool,
    code_length: u32,
    fixed_code: bool,
    description_length: u32,
    shared: Vec<FieldEntry>,
) -> Result<Brace> {
    use characteristic_chart_layout as l;
    anyhow::ensure!(
        number != 0
            && number <= i64::MAX as u64
            && code_length > 0
            && code_length < (1u32 << 31)
            && description_length > 0
            && description_length < (1u32 << 31),
        "invalid characteristic chart table number or string length"
    );
    let name = format!("{}{number}", l::TABLE_KIND);
    let field = |name, tag, a, nullable| {
        FieldEntry::new(name, nullable, vec![TypeEntry::new(tag, a, 0, "", 0)])
    };
    let reference = |field_name, kind| {
        FieldEntry::new(
            field_name,
            false,
            vec![TypeEntry::new("R", 0, 0, &name, kind)],
        )
    };
    let mut fields = vec![
        reference("ID", 2),
        field("Version", "V", 0, false),
        field("Marked", "L", 0, false),
        field("PredefinedID", "B", 16, false),
    ];
    if hierarchical {
        fields.extend([reference("ParentID", 3), field("Folder", "L", 0, false)]);
    }
    let variable = 1u64 << 31;
    fields.extend([
        field(
            "Code",
            "S",
            u64::from(code_length) | if fixed_code { 0 } else { variable },
            false,
        ),
        field(
            "Description",
            "S",
            u64::from(description_length) | variable,
            false,
        ),
        field("Type", "B", variable, true),
    ]);
    fields.extend(shared);
    let mut indexes = vec![
        index_brace(l::BY_PREDEFINED, false, &["PredefinedID"]),
        index_brace(l::BY_CODE, true, &["Code", "ID"]),
        index_brace(l::BY_DESCRIPTION, true, &["Description", "ID"]),
    ];
    if hierarchical {
        indexes.extend([
            index_brace(
                l::BY_PARENT_CODE,
                true,
                &["ParentID", "Folder", "Code", "ID"],
            ),
            index_brace(
                l::BY_PARENT_DESCRIPTION,
                true,
                &["ParentID", "Folder", "Description", "ID"],
            ),
        ]);
    }
    Ok(brace_list![
        Brace::str(name),
        Brace::str("N"),
        Brace::atom(number),
        Brace::str(""),
        Brace::List(
            std::iter::once(Brace::atom(fields.len()))
                .chain(fields.iter().map(FieldEntry::to_brace))
                .collect()
        ),
        brace_list![Brace::num(0)],
        Brace::List(
            std::iter::once(Brace::atom(indexes.len()))
                .chain(indexes)
                .collect()
        ),
        Brace::num(1),
        Brace::str("R"),
        brace_list![Brace::num(0)],
        brace_list![Brace::num(0)],
        Brace::str(""),
        Brace::num(0),
        Brace::num(0)
    ])
}

/// New empty incoming-message queue for a base-configuration Bot, with
/// the native unique recipient/message and recipient/position indexes.
pub fn bot_queue_entry(number: u64) -> Result<Brace> {
    if number == 0 || number > i64::MAX as u64 {
        bail!("Bot queue DBNames number is outside the native range");
    }
    let fields = bot_queue::FIELDS.iter().map(|(name, tag, a, b, nullable)| {
        FieldEntry::new(name, *nullable, vec![TypeEntry::new(tag, *a, *b, "", 0)]).to_brace()
    });
    let indexes = bot_queue::INDEXES
        .iter()
        .map(|(name, clustered, fields)| declared_index_brace(name, true, *clustered, fields));
    Ok(brace_list![
        Brace::str(format!("{}{number}", bot_queue::TABLE_KIND)),
        Brace::str("N"),
        Brace::atom(number),
        Brace::str(""),
        Brace::List(
            std::iter::once(Brace::atom(bot_queue::FIELDS.len()))
                .chain(fields)
                .collect()
        ),
        brace_list![Brace::num(0)],
        Brace::List(
            std::iter::once(Brace::atom(bot_queue::INDEXES.len()))
                .chain(indexes)
                .collect()
        ),
        Brace::num(1),
        Brace::str("S"),
        brace_list![Brace::num(0)],
        brace_list![Brace::num(0)],
        Brace::str(""),
        Brace::num(0),
        Brace::num(0)
    ])
}

/// The three initially empty owner-specific native integration-service
/// relations. Their schema-owned relation order is also the DBNames order.
pub fn integration_service_entries(numbers: [u64; 3]) -> Result<Vec<Brace>> {
    ensure!(
        numbers[0] != 0
            && numbers[2] <= i64::MAX as u64
            && numbers
                .windows(2)
                .all(|pair| pair[0].checked_add(1) == Some(pair[1])),
        "IntegrationService DBNames numbers are not consecutive in the native range"
    );
    integration_service_layout::RELATIONS
        .iter()
        .zip(numbers)
        .map(|(layout, number)| {
            let fields = layout
                .fields
                .iter()
                .map(|(name, tag, length, precision, nullable)| {
                    FieldEntry::new(
                        name,
                        *nullable,
                        vec![TypeEntry::new(tag, *length, *precision, "", 0)],
                    )
                    .to_brace()
                });
            let indexes = layout
                .indexes
                .iter()
                .map(|(name, unique, clustered, fields)| {
                    declared_index_brace(name, *unique, *clustered, fields)
                });
            Ok(brace_list![
                Brace::str(format!("{}{number}", layout.kind)),
                Brace::str("N"),
                Brace::atom(number),
                Brace::str(""),
                Brace::List(
                    std::iter::once(Brace::atom(layout.fields.len()))
                        .chain(fields)
                        .collect()
                ),
                brace_list![Brace::num(0)],
                Brace::List(
                    std::iter::once(Brace::atom(layout.indexes.len()))
                        .chain(indexes)
                        .collect()
                ),
                Brace::num(1),
                Brace::str("S"),
                brace_list![Brace::num(0)],
                brace_list![Brace::num(0)],
                Brace::str(""),
                Brace::num(0),
                Brace::num(0)
            ])
        })
        .collect()
}

/// The native empty global connection-parameter relation. It stores no
/// connection details on first publication of metadata-only source roots.
pub fn external_data_source_parameters_entry(number: u64) -> Result<Brace> {
    use external_data_source_layout as l;
    anyhow::ensure!(
        number > 0 && number <= i64::MAX as u64,
        "external parameter DBNames number is outside the native range"
    );
    let fields = l::PARAMETERS_FIELDS
        .iter()
        .map(|(name, tag, a, b, nullable)| {
            FieldEntry::new(name, *nullable, vec![TypeEntry::new(tag, *a, *b, "", 0)]).to_brace()
        });
    let index = declared_index_brace(
        l::PARAMETERS_INDEX_NAME,
        true,
        true,
        l::PARAMETERS_INDEX_FIELDS,
    );
    Ok(brace_list![
        Brace::str(l::PARAMETERS_TABLE_KIND),
        Brace::str("N"),
        Brace::atom(number),
        Brace::str(""),
        Brace::List(
            std::iter::once(Brace::atom(l::PARAMETERS_FIELDS.len()))
                .chain(fields)
                .collect()
        ),
        brace_list![Brace::num(0)],
        brace_list![Brace::num(1), index],
        Brace::num(1),
        Brace::str("S"),
        brace_list![Brace::num(0)],
        brace_list![Brace::num(0)],
        Brace::str(""),
        Brace::num(0),
        Brace::num(0)
    ])
}

/// Main and boundary relations of a newly created sequence. The caller
/// supplies physical recorder numbers, typed dimensions and allocated shared
/// properties; no database-specific DDL logic is duplicated here.
pub fn sequence_entries(
    main: u64,
    boundary: u64,
    recorders: &[u64],
    dimensions: &[FieldEntry],
    shared: &[(FieldEntry, Option<u64>)],
) -> Result<[Brace; 2]> {
    use sequence_layout as l;
    anyhow::ensure!(
        main > 0
            && boundary > 0
            && main != boundary
            && !recorders.is_empty()
            && recorders.iter().all(|n| *n > 0),
        "invalid Sequence relation identities"
    );
    let period = FieldEntry::new("Period", false, vec![TypeEntry::new("T", 0, 0, "", 0)]);
    let recorder = match recorders {
        [number] => TypeEntry::new("R", 0, 0, &format!("Document{number}"), 3),
        _ => TypeEntry::new("R", 0, 0, "", 4),
    };
    let mut main_fields = vec![
        period.clone(),
        FieldEntry::new("Recorder", false, vec![recorder]),
    ];
    main_fields.extend_from_slice(dimensions);
    main_fields.extend(shared.iter().map(|(field, _)| field.clone()));
    let dims = dimensions
        .iter()
        .map(|field| field.name.as_str())
        .collect::<Vec<_>>();
    let dims_period_recorder = dims
        .iter()
        .copied()
        .chain(["Period", "Recorder"])
        .collect::<Vec<_>>();
    let mut main_indexes = vec![
        declared_index_brace("ByRecorder", dims.is_empty(), true, &["Recorder"]),
        declared_index_brace("ByDims", true, false, &dims_period_recorder),
    ];
    for (field, index) in shared {
        if let Some(number) = index {
            main_indexes.push(declared_index_brace(
                &format!("{}{number}", l::SHARED_INDEX_KIND),
                false,
                false,
                &[&field.name],
            ));
        }
    }
    let mut boundary_fields = dimensions.to_vec();
    boundary_fields.push(period);
    boundary_fields.push(FieldEntry::new(
        "Recorder",
        false,
        vec![
            TypeEntry::new("E", 0, 0, "", 0),
            TypeEntry::new("R", 0, 0, "", 4),
        ],
    ));
    let boundary_indexes = if dims.is_empty() {
        Vec::new()
    } else {
        vec![declared_index_brace("ByDims", true, true, &dims)]
    };
    let relation =
        |kind: &str, number: u64, fields: Vec<FieldEntry>, indexes: Vec<Brace>| -> Brace {
            let fields = Brace::List(
                std::iter::once(Brace::atom(fields.len()))
                    .chain(fields.iter().map(FieldEntry::to_brace))
                    .collect(),
            );
            let indexes = Brace::List(
                std::iter::once(Brace::atom(indexes.len()))
                    .chain(indexes)
                    .collect(),
            );
            brace_list![
                Brace::str(format!("{kind}{number}")),
                Brace::str("N"),
                Brace::atom(number),
                Brace::str(""),
                fields,
                brace_list![Brace::num(0)],
                indexes,
                Brace::num(1),
                Brace::str("S"),
                brace_list![Brace::num(0)],
                brace_list![Brace::num(0)],
                Brace::str(""),
                Brace::num(0),
                Brace::num(0)
            ]
        };
    Ok([
        relation(l::TABLE_KIND, main, main_fields, main_indexes),
        relation(
            l::BOUNDARY_KIND,
            boundary,
            boundary_fields,
            boundary_indexes,
        ),
    ])
}

/// Typed relation inventory for an empty initial information register.
pub struct InformationRegisterRelations {
    pub main: u64,
    pub options: Option<u64>,
    pub last: Option<u64>,
    pub first: Option<u64>,
}

/// The supported native relations, including virtual-query backing tables.
/// All SQL/File providers interpret these same schema entries.
pub fn information_register_entries(
    numbers: &InformationRegisterRelations,
    periodical: bool,
    recorder: Option<u64>,
    dimensions: &[FieldEntry],
    values: &[FieldEntry],
) -> Result<Vec<Brace>> {
    use information_register_layout as l;
    anyhow::ensure!(
        numbers.main > 0 && !dimensions.is_empty(),
        "invalid information register relation inventory"
    );
    anyhow::ensure!(
        recorder.is_none() || !periodical,
        "unmeasured periodical recorder register"
    );
    anyhow::ensure!(
        numbers.options.is_some() == (numbers.first.is_some() || numbers.last.is_some())
            && (numbers.options.is_none() || periodical),
        "invalid information register totals relation inventory"
    );
    let mut fields = Vec::new();
    if periodical {
        fields.push(FieldEntry::new(
            "Period",
            false,
            vec![TypeEntry::new("T", 0, 0, "", 0)],
        ));
    }
    if let Some(number) = recorder {
        anyhow::ensure!(number > 0, "invalid information register recorder number");
        fields.extend([
            FieldEntry::new(
                "Recorder",
                false,
                vec![TypeEntry::new("R", 0, 0, &format!("Document{number}"), 3)],
            ),
            FieldEntry::new("LineNo", false, vec![TypeEntry::new("N", 9, 0, "", 0)]),
            FieldEntry::new("Active", false, vec![TypeEntry::new("L", 0, 0, "", 0)]),
        ]);
    }
    fields.extend_from_slice(dimensions);
    fields.extend_from_slice(values);
    let mut dims = dimensions
        .iter()
        .map(|field| field.name.as_str())
        .collect::<Vec<_>>();
    let mut indexes = Vec::new();
    if periodical {
        let by_period = std::iter::once("Period")
            .chain(dims.iter().copied())
            .collect::<Vec<_>>();
        indexes.push(declared_index_brace("ByPeriod", true, false, &by_period));
        dims.push("Period");
    }
    if recorder.is_some() {
        // Recorder indexes carry the native record-number flag in addition
        // to uniqueness and clustering.
        indexes.push(declared_index_with_record_number(
            "ByRecorder",
            true,
            true,
            true,
            &["Recorder", "LineNo"],
        ));
    }
    let by_dims = declared_index_brace("ByDims", recorder.is_none(), recorder.is_none(), &dims);
    indexes.push(by_dims.clone());
    let relation = |kind: &str, number: u64, fields: &[FieldEntry], indexes: Vec<Brace>| -> Brace {
        brace_list![
            Brace::str(format!("{kind}{number}")),
            Brace::str("N"),
            Brace::atom(number),
            Brace::str(""),
            Brace::List(
                std::iter::once(Brace::atom(fields.len()))
                    .chain(fields.iter().map(FieldEntry::to_brace))
                    .collect()
            ),
            brace_list![Brace::num(0)],
            Brace::List(
                std::iter::once(Brace::atom(indexes.len()))
                    .chain(indexes)
                    .collect()
            ),
            Brace::num(1),
            Brace::str("S"),
            brace_list![Brace::num(0)],
            brace_list![Brace::num(0)],
            Brace::str(""),
            Brace::num(0),
            Brace::num(0)
        ]
    };
    let mut result = vec![relation(l::TABLE_KIND, numbers.main, &fields, indexes)];
    if let Some(number) = numbers.options {
        result.push(relation(
            l::OPTION_KIND,
            number,
            &[FieldEntry::new(
                "SliceUsing",
                false,
                vec![TypeEntry::new("L", 0, 0, "", 0)],
            )],
            Vec::new(),
        ));
    }
    for (kind, number) in [
        (l::SLICE_LAST_KIND, numbers.last),
        (l::SLICE_FIRST_KIND, numbers.first),
    ] {
        if let Some(number) = number {
            result.push(relation(kind, number, &fields, vec![by_dims.clone()]));
        }
    }
    Ok(result)
}

/// Initial empty journal relation. Column fields and the number are already
/// resolved from the declared documents; no runtime events are fabricated.
pub fn document_journal_entry(
    number: u64,
    documents: &[u64],
    number_types: Vec<TypeEntry>,
    columns: &[(
        FieldEntry,
        document_journal_layout::ColumnIndex,
        Option<u64>,
    )],
    shared_columns: &[(
        FieldEntry,
        document_journal_layout::ColumnIndex,
        Option<u64>,
    )],
) -> Result<Brace> {
    use document_journal_layout::{self as l, ColumnIndex};
    anyhow::ensure!(
        number > 0
            && !documents.is_empty()
            && documents.iter().all(|n| *n > 0)
            && !number_types.is_empty(),
        "invalid DocumentJournal relation identities or number"
    );
    let document = if let [one] = documents {
        TypeEntry::new("R", 0, 0, &format!("Document{one}"), 3)
    } else {
        TypeEntry::new("R", 0, 0, "", 4)
    };
    let mut fields = vec![
        FieldEntry::new("Document", false, vec![document]),
        FieldEntry::new("Date_Time", false, vec![TypeEntry::new("T", 0, 0, "", 0)]),
        FieldEntry::new("Marked", false, vec![TypeEntry::new("L", 0, 0, "", 0)]),
        FieldEntry::new("Posted", false, vec![TypeEntry::new("L", 0, 0, "", 0)]),
        FieldEntry::new("Number", false, number_types),
    ];
    let date_keys = ["Date_Time", "Document", "Marked"];
    // Only own columns extend the date order. Shared indexed fields use
    // the same own-column extras but never contribute their own keys to it.
    let own_extras = columns
        .iter()
        .filter(|(_, mode, _)| *mode == ColumnIndex::AdditionalOrder)
        .map(|(field, _, _)| field.name.as_str())
        .collect::<Vec<_>>();
    let date_order = date_keys
        .into_iter()
        .chain(own_extras.iter().copied())
        .collect::<Vec<_>>();
    let mut indexes = vec![
        declared_index_brace(l::BY_DOCUMENT, true, true, &["Document"]),
        declared_index_brace(l::BY_DOCUMENT_DATE, true, false, &date_order),
    ];
    for (field, mode, index) in columns.iter().chain(shared_columns) {
        fields.push(field.clone());
        match (mode, index) {
            (ColumnIndex::None, None) => {}
            (ColumnIndex::Index, Some(id)) => indexes.push(declared_index_brace(
                &format!("{}{id}", l::BY_FIELD),
                true,
                false,
                &[&field.name, "Document"],
            )),
            (ColumnIndex::AdditionalOrder, Some(id)) => {
                let keys = std::iter::once(field.name.as_str())
                    .chain(date_keys)
                    .chain(
                        own_extras
                            .iter()
                            .copied()
                            .filter(|name| *name != field.name.as_str()),
                    )
                    .collect::<Vec<_>>();
                indexes.push(declared_index_brace(
                    &format!("{}{id}", l::BY_FIELD),
                    true,
                    false,
                    &keys,
                ));
            }
            _ => bail!("DocumentJournal column indexing and number diverge"),
        }
    }
    let fields = Brace::List(
        std::iter::once(Brace::atom(fields.len()))
            .chain(fields.iter().map(FieldEntry::to_brace))
            .collect(),
    );
    let indexes = Brace::List(
        std::iter::once(Brace::atom(indexes.len()))
            .chain(indexes)
            .collect(),
    );
    Ok(brace_list![
        Brace::str(format!("{}{number}", l::TABLE_KIND)),
        Brace::str("N"),
        Brace::atom(number),
        Brace::str(""),
        fields,
        brace_list![Brace::num(0)],
        indexes,
        Brace::num(1),
        Brace::str("R"),
        brace_list![Brace::num(0)],
        brace_list![Brace::num(0)],
        Brace::str(""),
        Brace::num(0),
        Brace::num(0)
    ])
}

/// The native main table of an enumeration without data separators. The
/// enum values are records, not additional fields or DBNames allocations.
/// The common physical table lowering owns the implicit reference primary
/// key as well as the declared `ByOrder` index.
pub fn enum_main_entry(number: u64) -> Result<Brace> {
    if number == 0 || number > i64::MAX as u64 {
        bail!("enumeration DBNames number is outside the native range");
    }
    let table = format!("Enum{number}");
    let id = FieldEntry::new("ID", false, vec![TypeEntry::new("R", 0, 0, &table, 2)]);
    let order = FieldEntry::new("EnumOrder", false, vec![TypeEntry::new("N", 10, 0, "", 0)]);
    Ok(brace_list![
        Brace::str(table),
        Brace::str("N"),
        Brace::atom(number),
        Brace::str(""),
        brace_list![Brace::num(2), id.to_brace(), order.to_brace()],
        brace_list![Brace::num(0)],
        brace_list![
            Brace::num(1),
            index_brace("ByOrder", true, &["EnumOrder", "ID"])
        ],
        Brace::num(1),
        Brace::str("R"),
        brace_list![Brace::num(0)],
        brace_list![Brace::num(0)],
        Brace::str(""),
        Brace::num(0),
        Brace::num(0)
    ])
}

/// A native base-configuration constant's singleton relation. Its value
/// uses the ordinary measured field lowering; RecordKey is a clustered key.
pub fn constant_main_entry(number: u64, field_number: u64, types: Vec<TypeEntry>) -> Result<Brace> {
    use crate::service_cache::{
        CONSTANT_RECORD_KEY_FIELD, CONSTANT_TABLE_KIND, CONSTANT_VALUE_KIND,
    };
    if number == 0
        || field_number
            != number
                .checked_add(1)
                .context("constant allocation overflow")?
        || field_number > i64::MAX as u64
        || types.is_empty()
    {
        bail!("invalid constant DBNames allocation or value pattern");
    }
    let value = FieldEntry::new(
        &format!("{CONSTANT_VALUE_KIND}{field_number}"),
        false,
        types,
    );
    let record_key = FieldEntry::new(
        CONSTANT_RECORD_KEY_FIELD,
        false,
        vec![TypeEntry::new("B", 1, 0, "", 0)],
    );
    Ok(brace_list![
        Brace::str(format!("{CONSTANT_TABLE_KIND}{number}")),
        Brace::str("N"),
        Brace::atom(number),
        Brace::str(""),
        brace_list![Brace::num(2), value.to_brace(), record_key.to_brace()],
        brace_list![Brace::num(0)],
        brace_list![
            Brace::num(1),
            declared_index_brace("ByKey", true, true, &[CONSTANT_RECORD_KEY_FIELD])
        ],
        Brace::num(1),
        Brace::str("S"),
        brace_list![Brace::num(0)],
        brace_list![Brace::num(0)],
        Brace::str(""),
        Brace::num(0),
        Brace::num(0)
    ])
}

/// The measured native Node main relation, before change-registration,
/// distributed-infobase and user-member lowering.
pub fn node_main_entry(number: u64, code_length: u32, description_length: u32) -> Result<Brace> {
    node_main_entry_with_shape(number, code_length, description_length, true)
}

/// CodeAllowedLength changes the physical string type; Description remains
/// variable. Native import normalizes a zero user-facing length to its
/// declared default before this stored descriptor reaches publication.
pub fn node_main_entry_with_shape(
    number: u64,
    code_length: u32,
    description_length: u32,
    code_variable: bool,
) -> Result<Brace> {
    if number == 0 || number > i64::MAX as u64 {
        bail!("exchange plan DBNames number is outside the native range");
    }
    if !(1..=36).contains(&code_length) || !(1..=250).contains(&description_length) {
        bail!("unmeasured exchange plan code or description length");
    }
    let table = format!("Node{number}");
    let field = |name, tag, width| {
        FieldEntry::new(name, false, vec![TypeEntry::new(tag, width, 0, "", 0)]).to_brace()
    };
    let id = FieldEntry::new("ID", false, vec![TypeEntry::new("R", 0, 0, &table, 2)]);
    let variable_width = |width: u32| u64::from(width | 0x8000_0000);
    Ok(brace_list![
        Brace::str(table),
        Brace::str("N"),
        Brace::atom(number),
        Brace::str(""),
        brace_list![
            Brace::num(9),
            id.to_brace(),
            field("Version", "V", 0),
            field("Marked", "L", 0),
            field(
                "Code",
                "S",
                if code_variable {
                    variable_width(code_length)
                } else {
                    u64::from(code_length)
                }
            ),
            field("Description", "S", variable_width(description_length)),
            field("SentNo", "N", 10),
            field("ReceivedNo", "N", 10),
            field("PredefinedID", "B", 16),
            field("LastUpdate", "T", 0)
        ],
        brace_list![Brace::num(0)],
        brace_list![
            Brace::num(3),
            index_brace("PredefinedID", false, &["PredefinedID"]),
            index_brace("Code", true, &["Code", "ID"]),
            index_brace("Descr", true, &["Description", "ID"])
        ],
        Brace::num(1),
        Brace::str("R"),
        brace_list![Brace::num(0)],
        brace_list![Brace::num(0)],
        Brace::str(""),
        Brace::num(0),
        Brace::num(0)
    ])
}

/// Append a validated run of declared indexes after a complete initial
/// standard index list. Existing entries and their option bytes are retained.
pub fn append_declared_indexes(table: &mut Brace, declarations: Vec<Brace>) -> Result<()> {
    let view = TableView::new(table)?;
    let fields = view
        .fields()?
        .into_iter()
        .map(|field| field.name)
        .collect::<std::collections::BTreeSet<_>>();
    let mut names = view
        .indexes()?
        .into_iter()
        .map(|index| index.name)
        .collect::<std::collections::BTreeSet<_>>();
    for declaration in &declarations {
        let index = IndexEntry::parse(declaration)?;
        if index.fields.is_empty()
            || !index.fields.iter().all(|field| fields.contains(field))
            || !names.insert(index.name)
        {
            bail!("invalid or duplicate generated declared index");
        }
    }
    let indexes = table
        .as_list_mut()
        .and_then(|items| items.get_mut(6))
        .and_then(Brace::as_list_mut)
        .context("table entry has no index list")?;
    indexes.extend(declarations);
    indexes[0] = Brace::atom(indexes.len() - 1);
    Ok(())
}

/// The singleton configuration change register created by a distributed
/// infobase ExchangePlan. Its physical extension-properties relation is
/// lowered by the same implicit section-key machinery as other relations.
pub fn configuration_change_entry(number: u64) -> Result<Brace> {
    if number == 0 || number > i64::MAX as u64 {
        bail!("configuration change register number is outside the native range");
    }
    let field = |name, nullable, tag, width, reference, mode| {
        FieldEntry::new(
            name,
            nullable,
            vec![TypeEntry::new(tag, width, 0, reference, mode)],
        )
        .to_brace()
    };
    let extension = brace_list![
        Brace::str("ExtProps"),
        Brace::str("I"),
        Brace::num(0),
        Brace::str("ConfigChngR"),
        brace_list![
            Brace::num(1),
            field("FileName", false, "S", 0x8000_0080, "", 0)
        ],
        brace_list![Brace::num(0)],
        brace_list![Brace::num(0)],
        Brace::num(1),
        Brace::str("S"),
        brace_list![Brace::num(0)],
        brace_list![Brace::num(0)],
        Brace::str(""),
        Brace::num(0),
        Brace::num(0)
    ];
    Ok(brace_list![
        Brace::str("ConfigChngR"),
        Brace::str("N"),
        Brace::atom(number),
        Brace::str(""),
        brace_list![
            Brace::num(4),
            field("Node", false, "R", 0, "", 4),
            field("MessageNo", true, "N", 10, "", 0),
            field("MDObjID", false, "B", 16, "", 0),
            field("ID", false, "R", 0, "ConfigChngR", 2)
        ],
        brace_list![Brace::num(1), extension],
        brace_list![
            Brace::num(2),
            index_brace("ByNodeMsg", true, &["Node", "MessageNo", "MDObjID"]),
            index_brace("ByDataKey", true, &["MDObjID", "Node"])
        ],
        Brace::num(1),
        Brace::str("R"),
        brace_list![Brace::num(0)],
        brace_list![Brace::num(0)],
        Brace::str(""),
        Brace::num(0),
        Brace::num(0)
    ])
}

/// Change-registration relation for a measured reference owner. A content
/// membership requires the relation even when automatic recording is denied.
pub fn reference_change_entry(number: u64, owner_table: &str, main_kind: &str) -> Result<Brace> {
    if number == 0
        || number > i64::MAX as u64
        || !matches!(main_kind, "Reference" | "Document")
        || !owner_table
            .strip_prefix(main_kind)
            .is_some_and(|suffix| suffix.parse::<u64>().is_ok_and(|number| number > 0))
    {
        bail!("invalid measured change-registration owner or DBNames number");
    }
    let table = format!("{main_kind}ChngR{number}");
    let field = |name, nullable, tag, width, reference, mode| {
        FieldEntry::new(
            name,
            nullable,
            vec![TypeEntry::new(tag, width, 0, reference, mode)],
        )
        .to_brace()
    };
    Ok(brace_list![
        Brace::str(table),
        Brace::str("N"),
        Brace::atom(number),
        Brace::str(""),
        brace_list![
            Brace::num(3),
            field("Node", false, "R", 0, "", 4),
            field("MessageNo", true, "N", 10, "", 0),
            field("ID", false, "R", 0, owner_table, 3)
        ],
        brace_list![Brace::num(0)],
        brace_list![
            Brace::num(2),
            index_brace("ByNodeMsg", true, &["Node", "MessageNo", "ID"]),
            declared_index_brace("ByDataKey", true, true, &["ID", "Node"])
        ],
        Brace::num(1),
        Brace::str("R"),
        brace_list![Brace::num(0)],
        brace_list![Brace::num(0)],
        Brace::str(""),
        Brace::num(0),
        Brace::num(0)
    ])
}

/// Adds the declared indexes the platform makes for an attribute that gets `Indexing = Index` (or
/// `IndexWithAdditionalOrder` with `additional_order`), fixes the count and returns their names. Traced on the
/// platform (cases d0 and d1):
///
/// * a catalog: `ByFieldFld<n> {2,"Fld<n>","ID"}`; a hierarchical one first gets `ByParentFieldFld<n>
///   {4,"ParentID","Folder","Fld<n>","ID"}` (the prefix is the one of its own `ParentDescr`);
///   a non-hierarchical subordinate catalog also gets `ByOwnerFieldFld<n> {3,"OwnerID","Fld<n>","ID"}`;
/// * a document: `ByFieldFld<n> {2,"Fld<n>","ID"}`;
/// * with the additional order the key goes on with the order of the object: `Description,ID,Marked` for a
///   catalog (`{6,"ParentID","Folder","Fld<n>","Description","ID","Marked"}` in the parent index), `Date_Time,ID,Marked`
///   for a document, whose date index `ByDocDate` also lists the field last.
///
/// The entries sit among the attribute indexes in the order of their attributes' fields in the table (not by
/// number, not by name); the first attribute index of a table goes after the standard ones. A table that
/// shows anything else is refused: additional order or hierarchy on a subordinate catalog,
/// several additional-order attributes in a document, a hierarchical catalog with no `ParentDescr`.
pub fn add_field_indexes(
    table: &mut Brace,
    field: &str,
    additional_order: bool,
) -> Result<Vec<String>> {
    add_field_indexes_in_layout(table, field, additional_order, false)
}

/// Measured index pair for a non-nullable date of a subordinate adopted catalogue.
pub fn add_adopted_catalogue_date_indexes(table: &mut Brace, field: &str) -> Result<Vec<String>> {
    let fields = TableView::new(table)?.fields()?;
    anyhow::ensure!(
        fields.iter().any(|entry| entry.name == "OwnerID")
            && fields.iter().any(|entry| {
                entry.name == field
                    && !entry.nullable
                    && entry.types == [TypeEntry::new("T", 0, 0, "", 0)]
            }),
        "expected a non-nullable date on a subordinate adopted catalogue"
    );
    add_field_indexes_in_layout(table, field, false, true)
}

fn add_field_indexes_in_layout(
    table: &mut Brace,
    field: &str,
    additional_order: bool,
    subordinate_date: bool,
) -> Result<Vec<String>> {
    let view = TableView::new(table)?;
    let fields: Vec<String> = view.fields()?.into_iter().map(|entry| entry.name).collect();
    let position_of = |name: &str| fields.iter().position(|candidate| candidate == name);
    let has = |name: &str| position_of(name).is_some();
    let own = position_of(field).with_context(|| format!("the table has no field {field}"))?;
    let existing = view.indexes()?;
    if let Some(index) = existing
        .iter()
        .find(|index| index.fields.iter().any(|name| name == field))
    {
        bail!("index {} already names the field {field}", index.name);
    }
    let document = has("Date_Time");
    let hierarchical = has("ParentID");
    let subordinate = has("OwnerID");
    if subordinate
        && (!subordinate_date
            || document
            || hierarchical
            || additional_order
            || !existing.iter().any(|index| {
                index.name == "OwnerDescr"
                    && index.fields.first().is_some_and(|key| key == "OwnerID")
            }))
    {
        bail!("the subordinate catalogue indexes are outside the measured layout");
    }
    if document && hierarchical {
        bail!("a table with a date and a parent is neither a catalog nor a document");
    }
    let tail: &[&str] = match (document, additional_order) {
        (_, false) => &["ID"],
        (false, true) if has("Description") => &["Description", "ID", "Marked"],
        (false, true) => {
            bail!("an additional order by a catalog with no description is not traced")
        }
        (true, true) => &["Date_Time", "ID", "Marked"],
    };
    let plain = format!("ByField{field}");
    let mut fresh: Vec<(String, Vec<&str>)> = Vec::new();
    if subordinate {
        fresh.push((format!("ByOwnerField{field}"), vec!["OwnerID", field, "ID"]));
    }
    if hierarchical {
        let parent = existing
            .iter()
            .find(|index| index.name == "ParentDescr")
            .context(
                "a hierarchical table has no ParentDescr index to take the parent prefix from",
            )?;
        let prefix: Vec<&str> = parent
            .fields
            .iter()
            .take_while(|name| name.as_str() != "Description")
            .map(String::as_str)
            .collect();
        if prefix.is_empty() || prefix.len() == parent.fields.len() {
            bail!("the ParentDescr index has no parent prefix");
        }
        let mut keys = prefix;
        keys.push(field);
        keys.extend(tail);
        fresh.push((format!("ByParentField{field}"), keys));
    }
    let mut keys = vec![field];
    keys.extend(tail);
    fresh.push((plain, keys));

    // Where they go: before the first attribute index whose field sits later in the table.
    let mut before = None;
    let mut last_attribute_index = None;
    for (at, index) in existing.iter().enumerate() {
        if !index.name.starts_with("By") || !index.name.contains("Field") {
            continue;
        }
        last_attribute_index = Some(at);
        let owner = index
            .fields
            .iter()
            .filter(|name| name.starts_with("Fld"))
            .find_map(|name| position_of(name))
            .with_context(|| format!("index {} names no attribute field", index.name))?;
        if owner > own && before.is_none() {
            before = Some(at);
        }
    }
    let at = before
        .or(last_attribute_index.map(|last| last + 1))
        .unwrap_or(existing.len());

    let items = table.as_list_mut().context("a table entry is not a list")?;
    let indexes = items
        .get_mut(6)
        .and_then(Brace::as_list_mut)
        .context("a table entry has no index list")?;
    let mut added = Vec::new();
    for (offset, (name, keys)) in fresh.iter().enumerate() {
        indexes.insert(1 + at + offset, index_brace(name, true, keys));
        added.push(name.clone());
    }
    if document && additional_order {
        // The date index lists the additional-order attribute last.
        let date = indexes
            .iter_mut()
            .skip(1)
            .find(|index| {
                index
                    .as_list()
                    .and_then(|items| items.first())
                    .and_then(Brace::as_str)
                    == Some("ByDocDate")
            })
            .context("a document has no ByDocDate index")?;
        let names = date
            .as_list_mut()
            .and_then(|entry| entry.get_mut(2))
            .and_then(Brace::as_list_mut)
            .context("the date index has no field list")?;
        if names.len() != 4 {
            bail!(
                "the date index already lists an additional-order attribute: several are not traced"
            );
        }
        names.push(Brace::str(field));
        names[0] = Brace::atom(names.len() - 1);
        added.push(format!("ByDocDate (+ {field})"));
    }
    indexes[0] = Brace::atom(indexes.len() - 1);
    Ok(added)
}

/// The entry of a sub-table (the table of a tabular section) that does not exist yet, in the layout the platform
/// stores: `{"VT<n>","I",0,"<Owner>",{<k+1>,<the line number field>,<fields>...},{0},{<indexes>},1,"S",{0},{0},"",0,0}`.
/// `line_no` is the name of the line number field (`LineNo<n+1>`, a `numeric(5,0)`: the section's
/// `LineNumberLength`), `fields` are the attributes' fields, `indexes` the declared indexes of the indexed
/// attributes as (name, fields), which the platform makes not unique (`ByFieldFld12 {2,"Fld12","ID"}`).
pub fn subtable_entry(
    name: &str,
    owner: &str,
    line_no: &str,
    fields: &[FieldEntry],
    indexes: &[(String, Vec<String>)],
) -> Brace {
    let line = FieldEntry::new(line_no, false, vec![TypeEntry::new("N", 5, 0, "", 0)]);
    let mut list = vec![Brace::atom(fields.len() + 1), line.to_brace()];
    list.extend(fields.iter().map(FieldEntry::to_brace));
    let mut declared = vec![Brace::atom(indexes.len())];
    declared.extend(indexes.iter().map(|(index, keys)| {
        let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
        index_brace(index, false, &keys)
    }));
    Brace::List(vec![
        Brace::str(name),
        Brace::str("I"),
        Brace::num(0),
        Brace::str(owner),
        Brace::List(list),
        Brace::List(vec![Brace::num(0)]),
        Brace::List(declared),
        Brace::num(1),
        Brace::str("S"),
        Brace::List(vec![Brace::num(0)]),
        Brace::List(vec![Brace::num(0)]),
        Brace::str(""),
        Brace::num(0),
        Brace::num(0),
    ])
}

/// Physical entry for a new owned enumeration on the measured 8.3.27 profile.
pub fn enumeration_entry(number: u64) -> Brace {
    let name = format!("Enum{number}");
    let id = FieldEntry::new("ID", false, vec![TypeEntry::new("R", 0, 0, &name, 2)]);
    let order = FieldEntry::new("EnumOrder", false, vec![TypeEntry::new("N", 10, 0, "", 0)]);
    brace_list![
        Brace::str(&name),
        Brace::str("N"),
        Brace::atom(number),
        Brace::str(""),
        brace_list![Brace::num(2), id.to_brace(), order.to_brace()],
        brace_list![Brace::num(0)],
        brace_list![
            Brace::num(1),
            index_brace("ByOrder", true, &["EnumOrder", "ID"])
        ],
        Brace::num(1),
        Brace::str("R"),
        brace_list![Brace::num(0)],
        brace_list![Brace::num(0)],
        Brace::str(""),
        Brace::num(0),
        Brace::num(0)
    ]
}

/// Storage of a single, non-separated owned constant.
pub fn constant_entry(number: u64, field_number: u64, value: TypeEntry) -> Brace {
    let name = format!("Const{number}");
    let value = FieldEntry::new(&format!("Fld{field_number}"), false, vec![value]);
    let key = FieldEntry::new("RecordKey", false, vec![TypeEntry::new("B", 1, 0, "", 0)]);
    let index = IndexEntry {
        name: "ByKey".into(),
        unique: true,
        fields: vec![key.name.clone()],
        clustered: true,
    };
    brace_list![
        Brace::str(name),
        Brace::str("N"),
        Brace::atom(number),
        Brace::str(""),
        brace_list![Brace::num(2), value.to_brace(), key.to_brace()],
        brace_list![Brace::num(0)],
        brace_list![Brace::num(1), index.to_brace()],
        Brace::num(1),
        Brace::str("S"),
        brace_list![Brace::num(0)],
        brace_list![Brace::num(0)],
        Brace::str(""),
        Brace::num(0),
        Brace::num(0)
    ]
}

/// The entry of the sub-table `name` in the sub-table list of an object's table entry, to edit in place
/// (`insert_field` and `add_subtable_field_index` work on it as on a table entry).
pub fn subtable_mut<'a>(table: &'a mut Brace, name: &str) -> Result<&'a mut Brace> {
    let items = table.as_list_mut().context("a table entry is not a list")?;
    let list = items
        .get_mut(5)
        .and_then(Brace::as_list_mut)
        .context("a table entry has no sub-table list")?;
    list.iter_mut()
        .skip(1)
        .find(|sub| {
            sub.as_list()
                .and_then(|items| items.first())
                .and_then(Brace::as_str)
                == Some(name)
        })
        .with_context(|| format!("the table has no sub-table {name}"))
}

/// Adds the declared index the platform makes for an indexed attribute of a tabular section, fixes the count and
/// returns its name: `ByField<field> {2,"<field>","ID"}`, not unique whatever the object is (measured on the
/// 72 sub-tables of the БСП that have indexes: every one is `ByField*`, never unique, keyed by the field and the
/// owner's `ID`; traced on catalogs, hierarchical catalogs and documents, cases e1 and e3). The entries sit in
/// the order of their fields in the sub-table. A sub-table that has an index of another kind is refused.
pub fn add_subtable_field_index(table: &mut Brace, field: &str) -> Result<String> {
    let view = TableView::new(table)?;
    if !view.is_subtable() {
        bail!("{} is not a sub-table", view.name());
    }
    let fields: Vec<String> = view.fields()?.into_iter().map(|entry| entry.name).collect();
    let position_of = |name: &str| fields.iter().position(|candidate| candidate == name);
    let own = position_of(field).with_context(|| format!("the sub-table has no field {field}"))?;
    let existing = view.indexes()?;
    let mut at = existing.len();
    for (position, index) in existing.iter().enumerate() {
        if index.fields.iter().any(|name| name == field) {
            bail!("index {} already names the field {field}", index.name);
        }
        let plain = index.name.starts_with("ByFieldFld")
            && index.fields.len() == 2
            && index.fields[1] == "ID";
        if !plain {
            bail!(
                "the sub-table {} has the index {}, which is not the index of an attribute: not traced",
                view.name(),
                index.name
            );
        }
        let indexed = position_of(&index.fields[0])
            .with_context(|| format!("index {} names no field of the sub-table", index.name))?;
        if indexed > own && at == existing.len() {
            at = position;
        }
    }
    let name = format!("ByField{field}");
    let items = table.as_list_mut().context("a table entry is not a list")?;
    let indexes = items
        .get_mut(6)
        .and_then(Brace::as_list_mut)
        .context("a table entry has no index list")?;
    indexes.insert(1 + at, index_brace(&name, false, &[field, "ID"]));
    indexes[0] = Brace::atom(indexes.len() - 1);
    Ok(name)
}

/// Appends a sub-table entry to the sub-table list of an object's table entry (element 5) and fixes the count.
pub fn push_subtable(table: &mut Brace, subtable: Brace) -> Result<()> {
    let items = table.as_list_mut().context("a table entry is not a list")?;
    let list = items
        .get_mut(5)
        .and_then(Brace::as_list_mut)
        .context("a table entry has no sub-table list")?;
    list.push(subtable);
    list[0] = Brace::atom(list.len() - 1);
    Ok(())
}

// ---------------------------------------------------------------------------
// The SQL a table stands for.

/// A storage type before backend-specific SQL rendering.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub enum SqlType {
    /// Logical `L`, lowered to binary(1) on SQL Server and boolean on PostgreSQL.
    Boolean,
    /// A typed reference or a tabular section's owner reference.
    Reference,
    /// The tabular section's implicit `_KeyField`.
    TableKey,
    Binary(u32),
    VarBinary(u32),
    VarBinaryMax,
    Numeric(u32, u32),
    Int,
    BigInt,
    DateTime2,
    NVarChar(u32),
    NVarCharMax,
    NChar(u32),
    Timestamp,
}

#[cfg(test)]
mod backend_type_tests {
    use super::*;

    #[test]
    fn a_boolean_keeps_its_identity_before_backend_lowering() {
        let logical = sql_type(&TypeEntry::new("L", 0, 0, "", 0)).unwrap();
        let binary = sql_type(&TypeEntry::new("B", 1, 0, "", 0)).unwrap();
        assert_ne!(
            logical, binary,
            "PostgreSQL stores L as boolean and B as bytea"
        );
        assert_eq!(logical.ddl(), "binary(1)");
        assert_eq!(binary.ddl(), "binary(1)");
    }
}

impl SqlType {
    /// Lower logical storage roles to the SQL Server physical type. Keeping
    /// this conversion explicit lets physical-schema checks reuse one rule
    /// for binary columns without losing the source role in the plan.
    pub fn mssql_storage_type(&self) -> Self {
        match self {
            Self::Boolean => Self::Binary(1),
            Self::Reference => Self::Binary(16),
            Self::TableKey => Self::Binary(4),
            other => other.clone(),
        }
    }

    /// As the platform's DDL spells it (`numeric(7, 0)`).
    pub fn ddl(&self) -> String {
        match self {
            Self::Boolean => "binary(1)".to_owned(),
            Self::Reference => "binary(16)".to_owned(),
            Self::TableKey => "binary(4)".to_owned(),
            Self::Binary(n) => format!("binary({n})"),
            Self::VarBinary(n) => format!("varbinary({n})"),
            Self::VarBinaryMax => "varbinary(max)".to_owned(),
            Self::Numeric(p, s) => format!("numeric({p}, {s})"),
            Self::Int => "int".to_owned(),
            Self::BigInt => "bigint".to_owned(),
            Self::DateTime2 => "datetime2(0)".to_owned(),
            Self::NVarChar(n) => format!("nvarchar({n})"),
            Self::NVarCharMax => "nvarchar(max)".to_owned(),
            Self::NChar(n) => format!("nchar({n})"),
            Self::Timestamp => "timestamp".to_owned(),
        }
    }
}

/// A column of a physical table.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Column {
    pub name: String,
    pub sql_type: SqlType,
    pub nullable: bool,
    /// An identity column (the type entry's sixth element is 2): a table with
    /// one is not generated here, its values would have to be carried over.
    pub identity: bool,
}

impl Column {
    fn plain(name: String, sql_type: SqlType, nullable: bool) -> Self {
        Self {
            name,
            sql_type,
            nullable,
            identity: false,
        }
    }

    /// `_Fld1 nvarchar(50) not null` (a nullable column has no suffix).
    pub fn ddl(&self) -> String {
        format!(
            "{} {}{}",
            self.name,
            self.sql_type.ddl(),
            if self.nullable { "" } else { " not null" }
        )
    }
}

/// An index of a physical table.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct IndexDef {
    /// The SQL name; empty for the inline primary key, which SQL Server names.
    pub name: String,
    pub unique: bool,
    pub clustered: bool,
    pub columns: Vec<String>,
}

/// One physical table with its indexes in the platform's creation order.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct PhysicalTable {
    /// `_Reference20`, `_Reference20_VT155`.
    pub name: String,
    pub columns: Vec<Column>,
    /// The column of an inline `primary key` (a table without data separation).
    pub inline_pk: Option<String>,
    pub indexes: Vec<IndexDef>,
    /// How many leading columns are the sub-table's implicit ones (`_<Owner>_IDRRef`, the owner's
    /// separator columns, `_KeyField`); 0 for an object's main table.
    pub implicit_prefix: usize,
}

pub fn sql_type(entry: &TypeEntry) -> Result<SqlType> {
    let a = entry.a;
    Ok(match entry.tag.as_str() {
        "B" => {
            if a & 0x8000_0000 != 0 {
                match (a & 0x7fff_ffff) as u32 {
                    0 => SqlType::VarBinaryMax,
                    n => SqlType::VarBinary(n),
                }
            } else {
                SqlType::Binary(a as u32)
            }
        }
        "L" => SqlType::Boolean,
        "N" => match entry.six {
            Some(1 | 2) if entry.b == 0 => {
                if a <= 10 {
                    SqlType::Int
                } else {
                    SqlType::BigInt
                }
            }
            _ => SqlType::Numeric(a as u32, entry.b as u32),
        },
        "T" => SqlType::DateTime2,
        "S" => {
            let length = (a & 0x7fff_ffff) as u32;
            if a & 0x8000_0000 != 0 {
                if length == 0 {
                    SqlType::NVarCharMax
                } else {
                    SqlType::NVarChar(length)
                }
            } else if length == 0 {
                SqlType::NVarCharMax
            } else {
                SqlType::NChar(length)
            }
        }
        "V" => SqlType::Timestamp,
        other => bail!("unknown type tag {other:?}"),
    })
}

/// The columns of one field (`_Fld1RRef`, `_Fld2_TYPE`, `_Fld2_S`, ...).
pub fn field_columns(field: &FieldEntry) -> Result<Vec<Column>> {
    let base = format!("_{}", field.name);
    let multi = field.types.len() > 1;
    let mut columns = Vec::new();
    for entry in &field.types {
        let column = |name: String, sql_type: SqlType, identity: bool| Column {
            name,
            sql_type,
            nullable: field.nullable,
            identity,
        };
        match entry.tag.as_str() {
            tag @ ("B" | "L" | "N" | "T" | "S" | "V") => {
                let suffix = if multi {
                    match tag {
                        "B" => "_B",
                        "L" => "_L",
                        "N" => "_N",
                        "T" => "_T",
                        "S" => "_S",
                        _ => "",
                    }
                } else {
                    ""
                };
                columns.push(column(
                    format!("{base}{suffix}"),
                    sql_type(entry).with_context(|| field.name.clone())?,
                    tag == "N" && entry.six == Some(2),
                ));
            }
            "E" => columns.push(column(format!("{base}_TYPE"), SqlType::Binary(1), false)),
            "R" => {
                if entry.reference.is_empty() {
                    columns.push(column(
                        format!("{base}{}", if multi { "_RTRef" } else { "TRef" }),
                        SqlType::Binary(4),
                        false,
                    ));
                }
                columns.push(column(
                    format!("{base}{}", if multi { "_RRRef" } else { "RRef" }),
                    if entry.reference.is_empty() {
                        SqlType::Binary(16)
                    } else {
                        SqlType::Reference
                    },
                    false,
                ));
            }
            other => bail!("unknown type tag {other:?} in field {}", field.name),
        }
    }
    Ok(columns)
}

/// The native composite discriminator values for Undefined and a reference.
/// See 1C's storage rules for composite types (ITS i8101828).
pub const UNDEFINED_DISCRIMINATOR: [u8; 1] = [1];
pub const REFERENCE_DISCRIMINATOR: [u8; 1] = [7];

/// Bind a logical reference field to its actual physical columns without
/// guessing by a suffix on arbitrary database columns. A missing target means
/// the native table-number column specifies the reference type per record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReferenceColumnLayout {
    pub target: Option<String>,
    pub id: Column,
    pub table_type: Option<Column>,
    pub discriminator: Option<Column>,
    pub inactive: Vec<Column>,
}

pub fn reference_column_layout(field: &FieldEntry) -> Result<Option<ReferenceColumnLayout>> {
    let references = field
        .types
        .iter()
        .filter(|entry| entry.tag == "R")
        .collect::<Vec<_>>();
    if references.is_empty() {
        return Ok(None);
    }
    let [reference] = references.as_slice() else {
        bail!(
            "field {} has ambiguous physical reference types",
            field.name
        );
    };
    // Native R/k=2 is the record's own identity, not a dependent field.
    // Generated identity rows are managed by their relation's own plan.
    if reference.k == 2 {
        ensure!(
            field.types.len() == 1,
            "record identity has a composite reference layout"
        );
        return Ok(None);
    }
    let mut columns = field_columns(field)?;
    let multi = field.types.len() > 1;
    let base = format!("_{}", field.name);
    let take = |columns: &mut Vec<Column>, name: &str| -> Result<Column> {
        let hits = columns
            .iter()
            .enumerate()
            .filter(|(_, column)| column.name == name)
            .map(|(at, _)| at)
            .collect::<Vec<_>>();
        let [at] = hits.as_slice() else {
            bail!(
                "field {} has ambiguous physical reference component {name}",
                field.name
            )
        };
        Ok(columns.remove(*at))
    };
    let id = take(
        &mut columns,
        &format!("{base}{}", if multi { "_RRRef" } else { "RRef" }),
    )?;
    let target = (!reference.reference.is_empty()).then(|| reference.reference.clone());
    let table_type = if target.is_none() {
        Some(take(
            &mut columns,
            &format!("{base}{}", if multi { "_RTRef" } else { "TRef" }),
        )?)
    } else {
        None
    };
    let discriminator = if field.types.iter().any(|entry| entry.tag == "E") {
        Some(take(&mut columns, &format!("{base}_TYPE"))?)
    } else {
        None
    };
    ensure!(
        id.sql_type
            == if target.is_some() {
                SqlType::Reference
            } else {
                SqlType::Binary(16)
            }
            && table_type
                .as_ref()
                .is_none_or(|column| column.sql_type == SqlType::Binary(4))
            && discriminator
                .as_ref()
                .is_none_or(|column| column.sql_type == SqlType::Binary(1))
            && (!multi || discriminator.is_some()),
        "field {} has an inconsistent physical reference layout",
        field.name
    );
    Ok(Some(ReferenceColumnLayout {
        target,
        id,
        table_type,
        discriminator,
        inactive: columns,
    }))
}

/// The columns a field list stands for, plus the sub-table extras when the
/// table has an owner: `_<Owner>_IDRRef`, the owner's separator fields,
/// `_KeyField`.
pub fn table_columns(table: &TableView<'_>, owner: Option<&TableView<'_>>) -> Result<Vec<Column>> {
    let mut columns = Vec::new();
    if let Some(owner) = owner {
        columns.push(Column::plain(
            format!("_{}_IDRRef", owner.name()),
            SqlType::Reference,
            false,
        ));
        columns.extend(separator_columns(owner, &owner.separators_b()?)?);
        columns.push(Column::plain(
            "_KeyField".to_owned(),
            SqlType::TableKey,
            false,
        ));
    }
    for field in table.fields()? {
        columns.extend(field_columns(&field)?);
    }
    Ok(columns)
}

fn separator_columns(owner: &TableView<'_>, names: &[String]) -> Result<Vec<Column>> {
    let fields = owner.fields()?;
    let mut columns = Vec::new();
    for name in names {
        let field = fields
            .iter()
            .find(|field| &field.name == name)
            .with_context(|| {
                format!("separator field {name} is not a field of {}", owner.name())
            })?;
        columns.extend(field_columns(field)?);
    }
    Ok(columns)
}

fn field_column_names(fields: &[FieldEntry], name: &str) -> Result<Vec<String>> {
    let field = fields
        .iter()
        .find(|field| field.name == name)
        .with_context(|| format!("index names the unknown field {name}"))?;
    Ok(field_columns(field)?
        .into_iter()
        .map(|column| column.name)
        .collect())
}

/// SQL Server allows 16 key columns: a longer index is cut and is no longer unique.
fn cut_index(name: String, unique: bool, clustered: bool, mut columns: Vec<String>) -> IndexDef {
    let unique = if columns.len() > 16 {
        columns.truncate(16);
        false
    } else {
        unique
    };
    IndexDef {
        name,
        unique,
        clustered,
        columns,
    }
}

/// The declared indexes of a table (`_<Table>_<i>`), separator columns in front;
/// a sub-table's own `_SK` key is not among them.
pub fn declared_indexes(
    table: &TableView<'_>,
    owner: Option<&TableView<'_>>,
) -> Result<Vec<IndexDef>> {
    Ok(declared_indexes_lossless(table, owner)?
        .into_iter()
        .map(|index| cut_index(index.name, index.unique, index.clustered, index.columns))
        .collect())
}

/// Declared key columns before any server-specific count or uniqueness lowering.
/// Backends must apply only their own evidenced physical limits.
pub fn declared_indexes_lossless(
    table: &TableView<'_>,
    owner: Option<&TableView<'_>>,
) -> Result<Vec<IndexDef>> {
    let fields = table.fields()?;
    let additional = table.additional_index_names()?;
    let mut out = Vec::new();
    match owner {
        None => {
            let sql_name = format!("_{}", table.name());
            let mut prefix = Vec::new();
            for name in table.separators_a()? {
                prefix.extend(field_column_names(&fields, &name)?);
            }
            for (position, index) in table.indexes()?.iter().enumerate() {
                if additional.contains(&index.name.as_str()) {
                    continue;
                }
                let mut columns = prefix.clone();
                for name in &index.fields {
                    columns.extend(field_column_names(&fields, name)?);
                }
                out.push(IndexDef {
                    name: format!("{sql_name}_{}", position + 1),
                    unique: index.unique,
                    clustered: index.clustered,
                    columns,
                });
            }
        }
        Some(owner) => {
            let sql_name = format!("_{}_{}", owner.name(), table.name());
            let owner_fields = owner.fields()?;
            let mut prefix = Vec::new();
            for name in owner.separators_b()? {
                prefix.extend(field_column_names(&owner_fields, &name)?);
            }
            let owner_key = format!("_{}_IDRRef", owner.name());
            for (position, index) in table.indexes()?.iter().enumerate() {
                if additional.contains(&index.name.as_str()) {
                    continue;
                }
                let mut columns = prefix.clone();
                for name in &index.fields {
                    if name == "ID" {
                        columns.push(owner_key.clone());
                    } else {
                        columns.extend(field_column_names(&fields, name)?);
                    }
                }
                out.push(IndexDef {
                    name: format!("{sql_name}_{}", position + 1),
                    unique: index.unique,
                    clustered: index.clustered,
                    columns,
                });
            }
        }
    }
    Ok(out)
}

/// The indexes the platform adds beyond the declared ones. For a sub-table: the
/// clustered `_SK`. For an object's table whose `ID` refers to itself: with
/// data separation the clustered `_S_HPK` (and `_S_PK` on `_IDRRef` when the
/// sub-table separators are empty), without it the inline primary key.
pub fn implicit_indexes(
    table: &TableView<'_>,
    owner: Option<&TableView<'_>>,
) -> Result<Vec<IndexDef>> {
    match owner {
        Some(owner) => {
            let owner_fields = owner.fields()?;
            let mut columns = Vec::new();
            for name in owner.separators_b()? {
                columns.extend(field_column_names(&owner_fields, &name)?);
            }
            columns.push(format!("_{}_IDRRef", owner.name()));
            columns.push("_KeyField".to_owned());
            Ok(vec![IndexDef {
                name: format!("_{}_{}_SK", owner.name(), table.name()),
                unique: true,
                clustered: true,
                columns,
            }])
        }
        None => {
            let fields = table.fields()?;
            let Some(id) = fields.iter().find(|field| field.name == "ID") else {
                return Ok(Vec::new());
            };
            let self_reference = id.types.first().is_some_and(|entry| {
                entry.tag == "R" && entry.reference == table.name() && entry.k == 2
            });
            if !self_reference {
                return Ok(Vec::new());
            }
            let mut separators = Vec::new();
            for name in table.separators_a()? {
                separators.extend(field_column_names(&fields, &name)?);
            }
            if separators.is_empty() {
                return Ok(vec![IndexDef {
                    name: String::new(),
                    unique: true,
                    clustered: true,
                    columns: vec!["_IDRRef".to_owned()],
                }]);
            }
            let mut out = vec![IndexDef {
                name: format!("_{}_S_HPK", table.name()),
                unique: true,
                clustered: true,
                columns: separators
                    .iter()
                    .cloned()
                    .chain(std::iter::once("_IDRRef".to_owned()))
                    .collect(),
            }];
            if table.separators_b()?.is_empty() {
                out.push(IndexDef {
                    name: format!("_{}_S_PK", table.name()),
                    unique: true,
                    clustered: false,
                    columns: vec!["_IDRRef".to_owned()],
                });
            }
            Ok(out)
        }
    }
}

/// The physical tables of an object: its main table, then each sub-table, with
/// the indexes in the order the platform creates them: for the main table the
/// declared ones and then the implicit ones, for a sub-table the clustered
/// `_SK` first and then the declared ones (case a of the traces).
pub fn physical_tables(object: &TableView<'_>) -> Result<Vec<PhysicalTable>> {
    let mut out = Vec::new();
    let columns = table_columns(object, None)?;
    let implicit = implicit_indexes(object, None)?;
    let inline_pk = implicit
        .iter()
        .find(|index| index.name.is_empty())
        .map(|index| index.columns[0].clone());
    let mut indexes = declared_indexes(object, None)?;
    indexes.extend(implicit.into_iter().filter(|index| !index.name.is_empty()));
    out.push(PhysicalTable {
        name: format!("_{}", object.name()),
        columns,
        inline_pk,
        indexes,
        implicit_prefix: 0,
    });
    let owner_separators = separator_columns(object, &object.separators_b()?)?.len();
    for sub in object.subtables()? {
        let mut indexes = implicit_indexes(&sub, Some(object))?;
        indexes.extend(declared_indexes(&sub, Some(object))?);
        out.push(PhysicalTable {
            name: format!("_{}_{}", object.name(), sub.name()),
            columns: table_columns(&sub, Some(object))?,
            inline_pk: None,
            indexes,
            implicit_prefix: owner_separators + 2,
        });
    }
    Ok(out)
}

/// `create table dbo._X<suffix> (...)` as the platform writes it.
pub fn create_table_sql(table: &PhysicalTable, suffix: &str) -> String {
    render_create_table(table, suffix, false)
}

/// First-publication final catalog rule. The native CREATE TABLE trace has
/// a plain inline primary key, but its published clustered primary index
/// always disables page locks. Specify those measured options atomically
/// when creating the new relation. The raw trace renderer remains exact.
pub fn create_first_publication_table_sql(table: &PhysicalTable, suffix: &str) -> String {
    render_create_table(table, suffix, true)
}

fn render_create_table(table: &PhysicalTable, suffix: &str, first_publication: bool) -> String {
    let body = table
        .columns
        .iter()
        .map(|column| {
            let inline = if table.inline_pk.as_deref() == Some(column.name.as_str()) {
                if first_publication {
                    " primary key WITH (ALLOW_PAGE_LOCKS = OFF, ALLOW_ROW_LOCKS = ON)"
                } else {
                    " primary key"
                }
            } else {
                ""
            };
            format!("{}{inline}", column.ddl())
        })
        .collect::<Vec<_>>()
        .join(",\n");
    format!(
        "create table dbo.{name}{suffix} (\n{body}\n)\n;alter table dbo.{name}{suffix} SET (LOCK_ESCALATION = DISABLE);",
        name = table.name
    )
}

/// `CREATE [UNIQUE] [CLUSTERED] INDEX <name><suffix> ON dbo.<table><suffix> (...) WITH (...)`.
pub fn create_index_sql(table: &str, index: &IndexDef, suffix: &str) -> String {
    format!(
        "CREATE {unique}{clustered}INDEX {name}{suffix} ON dbo.{table}{suffix} ({columns}) WITH (SORT_IN_TEMPDB = ON, MAXDOP = 0, ALLOW_PAGE_LOCKS = OFF, ALLOW_ROW_LOCKS = ON){storage};",
        unique = if index.unique { "UNIQUE " } else { "" },
        clustered = if index.clustered { "CLUSTERED " } else { "" },
        name = index.name,
        columns = index.columns.join(", "),
        storage = if index.clustered { "" } else { " ON [PRIMARY]" },
    )
}

fn unsigned(node: &Brace, what: &str) -> Result<u64> {
    node.as_atom()
        .and_then(|text| text.parse::<u64>().ok())
        .with_context(|| format!("{what} is not a number"))
}

fn signed(node: &Brace, what: &str) -> Result<i64> {
    node.as_atom()
        .and_then(|text| text.parse::<i64>().ok())
        .with_context(|| format!("{what} is not a number"))
}
