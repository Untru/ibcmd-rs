//! The common attributes of the configuration and the fields they add to the tables of catalogs and
//! documents (S1-F, `docs/apply/new-object.md` 1.2).
//!
//! A common attribute is a descriptor `{1,{5,<body>,<Content>,<Indexing>,<FullTextSearch>,<DataSeparation>,
//! <AutoUse>,{1,<DataSeparationValue>},{1,<DataSeparationUse>},{1,<ConditionalSeparation>},<UsersSeparation>,
//! <AuthenticationSeparation>,<SeparatedDataUse>,<ConfigurationExtensionsSeparation>,<DataHistory>},0}` with
//! `Content = {3,<n>,<object uuid>,{2,<use>,<condition>},...}` (`use`: 0 Auto, 1 Use, 2 DontUse),
//! `DataSeparation` 0 Separate / 1 DontUse, `AutoUse` 0 Use / 1 DontUse. It becomes a field of the table
//! of every catalog and document it applies to, after the attributes, in the configuration's order:
//!
//! - an object the `Content` lists with `Use` has it, with `DontUse` has not;
//! - an object it lists with `Auto`, or does not list, has it when `AutoUse` is `Use`.
//!
//! The `Fld<n>` of the field is the number `DBNames` holds for the common attribute's uuid; its type is the
//! common attribute's own type pattern. The two separation lists of the table entry name the fields of the
//! applying common attributes that separate data (`DataSeparation` = Separate), the second one only those
//! that are used `Independently` (`SeparatedDataUse` = 0): all the БСП needs (checked on its 139 entries).

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, bail, ensure};

use crate::metadata_model::brace::Brace;
use crate::restructure::catalog::type_entries;
use crate::restructure::schema::TypeEntry;
pub use ibcmd_restructure::schema::common_attribute_layout::ContentUse;
use ibcmd_restructure::schema::common_attribute_layout::{
    self as layout, AutoUse, DataSeparation, SeparatedDataUse,
};

/// The root collection of the common attributes.
pub const COMMON_ATTRIBUTE_CLASS: &str = "15794563-ccec-41f6-a83c-ec5f7b9a5bc1";

/// One common attribute.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommonAttribute {
    pub uuid: String,
    pub name: String,
    /// The type entries of its field.
    pub types: Vec<TypeEntry>,
    /// The same native type pattern used by the XDTO property model.
    pub pattern: Brace,
    /// The objects the content lists.
    pub content: BTreeMap<String, ContentUse>,
    pub auto_use: bool,
    pub separates_data: bool,
    pub independent: bool,
    /// `Indexing`: 0 `DontIndex`, 1 `Index`, 2 `IndexWithAdditionalOrder`.
    pub indexing: i64,
}

impl CommonAttribute {
    /// Reads a descriptor row.
    pub fn parse(row: &Brace) -> Result<Self> {
        let mut attribute = Self::parse_descriptor(row)?;
        attribute.types = type_entries(&attribute.pattern)
            .with_context(|| format!("common attribute {}", attribute.name))?;
        Ok(attribute)
    }

    /// The first-use allocator reads the declared type and use map before
    /// physical reference-table numbers exist.
    pub(super) fn parse_descriptor(row: &Brace) -> Result<Self> {
        let root = row
            .as_list()
            .context("a common attribute row is not a list")?;
        let record = root
            .get(1)
            .and_then(Brace::as_list)
            .context("a common attribute row has no record")?;
        if record.first().and_then(Brace::as_atom) != Some(layout::DESCRIPTOR_VERSION)
            || record.len() != layout::DESCRIPTOR_FIELDS
        {
            bail!(
                "a common attribute record of {} elements starting with {:?} is not the layout this reads",
                record.len(),
                record.first()
            );
        }
        let typed = record[1]
            .as_list()
            .and_then(|body| body.get(1))
            .and_then(Brace::as_list)
            .context("a common attribute has no typed header")?;
        let header = typed
            .get(1)
            .and_then(Brace::as_list)
            .context("a common attribute has no md header")?;
        let uuid = header
            .get(1)
            .and_then(Brace::as_list)
            .and_then(|inner| inner.get(2))
            .and_then(Brace::as_atom)
            .context("a common attribute has no uuid")?
            .to_ascii_lowercase();
        canonical_identity(&uuid)?;
        let name = header
            .get(2)
            .and_then(Brace::as_str)
            .context("a common attribute has no name")?
            .to_owned();
        let pattern = typed.get(2).context("a common attribute has no type")?;

        let items = record[layout::CONTENT_SLOT]
            .as_list()
            .context("a common attribute has no content")?;
        let count: usize = items
            .get(layout::CONTENT_COUNT_SLOT)
            .and_then(Brace::as_atom)
            .and_then(|count| count.parse().ok())
            .context("a common attribute content has no count")?;
        ensure!(
            items.first() == Some(&Brace::num(layout::CONTENT_VERSION))
                && count
                    .checked_mul(layout::CONTENT_ITEM_WIDTH)
                    .and_then(|n| n.checked_add(layout::CONTENT_ITEMS_START))
                    == Some(items.len()),
            "invalid common attribute content framing"
        );
        let mut content = BTreeMap::new();
        for pair in items[layout::CONTENT_ITEMS_START..].chunks(layout::CONTENT_ITEM_WIDTH) {
            let [object, mode] = pair else {
                bail!("the content of {name} ends inside an item");
            };
            let object = object
                .as_atom()
                .context("a content item has no object")?
                .to_ascii_lowercase();
            canonical_identity(&object)?;
            let fields = mode.as_list().context("a content item has no use record")?;
            ensure!(
                fields.len() == layout::CONTENT_USE_FIELDS
                    && fields.first() == Some(&Brace::num(layout::CONTENT_USE_VERSION)),
                "invalid common attribute owner use record"
            );
            let mode = fields[layout::CONTENT_USE_SLOT]
                .as_atom()
                .and_then(|v| v.parse::<i64>().ok())
                .and_then(ContentUse::from_code)
                .with_context(|| format!("unknown content use of {name}"))?;
            let condition = fields[layout::CONTENT_CONDITION_SLOT]
                .as_atom()
                .context("missing declared content condition")?;
            let id = uuid::Uuid::parse_str(condition)?;
            ensure!(
                id.to_string().eq_ignore_ascii_case(condition),
                "invalid declared content condition identity"
            );
            ensure!(
                content.insert(object, mode).is_none(),
                "duplicate common attribute content identity"
            );
        }
        if content.len() != count {
            bail!(
                "the content of {name} counts {count} and holds {}",
                content.len()
            );
        }
        let flag = |at: usize| -> Result<i64> {
            record[at]
                .as_atom()
                .and_then(|value| value.parse().ok())
                .with_context(|| format!("element {at} of common attribute {name} is not a number"))
        };
        let auto_use = AutoUse::from_code(flag(AutoUse::SLOT)?)
            .context("unknown common attribute AutoUse")?
            == AutoUse::Use;
        let separates_data = DataSeparation::from_code(flag(DataSeparation::SLOT)?)
            .context("unknown common attribute data-separation")?
            == DataSeparation::Separate;
        let independent = SeparatedDataUse::from_code(flag(SeparatedDataUse::SLOT)?)
            .context("unknown common attribute separated data use")?
            == SeparatedDataUse::Independently;
        let indexing = flag(layout::INDEXING_SLOT)?;
        Ok(Self {
            uuid,
            name,
            types: Vec::new(),
            pattern: pattern.clone(),
            content,
            auto_use,
            separates_data,
            independent,
            indexing,
        })
    }

    /// Whether the attribute is a field of the object's table.
    pub fn applies_to(&self, object: &str) -> bool {
        match self.content.get(&object.to_ascii_lowercase()) {
            Some(ContentUse::Use) => true,
            Some(ContentUse::DontUse) => false,
            Some(ContentUse::Auto) | None => self.auto_use,
        }
    }
}

fn canonical_identity(text: &str) -> Result<uuid::Uuid> {
    let id = uuid::Uuid::parse_str(text)?;
    ensure!(
        !id.is_nil() && id.to_string().eq_ignore_ascii_case(text),
        "invalid common attribute metadata identity"
    );
    Ok(id)
}

/// The common attributes of a configuration, in its order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommonAttributes {
    pub attributes: Vec<CommonAttribute>,
}

impl CommonAttributes {
    /// From the descriptor rows of the root collection's uuids (`rows(uuid)` gives the parsed row).
    pub fn from_rows(order: &[String], rows: &dyn Fn(&str) -> Option<Brace>) -> Result<Self> {
        Self::read_rows(order, rows, CommonAttribute::parse)
    }

    pub(super) fn descriptors_from_rows(
        order: &[String],
        rows: &dyn Fn(&str) -> Option<Brace>,
    ) -> Result<Self> {
        Self::read_rows(order, rows, CommonAttribute::parse_descriptor)
    }

    pub(super) fn with_reference_tables(
        order: &[String],
        rows: &dyn Fn(&str) -> Option<Brace>,
        refs: &crate::restructure::entry::RefTables,
    ) -> Result<Self> {
        let mut common = Self::descriptors_from_rows(order, rows)?;
        for attribute in &mut common.attributes {
            attribute.types = crate::restructure::entry::pattern_types(&attribute.pattern, refs)
                .with_context(|| format!("common attribute {}", attribute.name))?;
        }
        Ok(common)
    }

    fn read_rows(
        order: &[String],
        rows: &dyn Fn(&str) -> Option<Brace>,
        parse: fn(&Brace) -> Result<CommonAttribute>,
    ) -> Result<Self> {
        let mut attributes = Vec::new();
        let mut seen = BTreeSet::new();
        for uuid in order {
            let row = rows(uuid)
                .with_context(|| format!("no descriptor row for common attribute {uuid}"))?;
            let attribute = parse(&row)?;
            ensure!(
                canonical_identity(uuid)? == canonical_identity(&attribute.uuid)?,
                "common attribute descriptor identity differs from declared owner"
            );
            ensure!(
                seen.insert(attribute.uuid.clone()),
                "duplicate declared common attribute identity"
            );
            attributes.push(attribute);
        }
        Ok(Self { attributes })
    }

    /// The attributes that are fields of the object's table, in order.
    pub fn applying(&self, object: &str) -> Vec<&CommonAttribute> {
        self.attributes
            .iter()
            .filter(|attribute| attribute.applies_to(object))
            .collect()
    }

    /// The common attributes a **new** object gets on their own, without being listed: those with
    /// `AutoUse = Use`.
    pub fn automatic(&self) -> Vec<&CommonAttribute> {
        self.attributes
            .iter()
            .filter(|attribute| attribute.auto_use)
            .collect()
    }
}

#[cfg(test)]
mod declared_separation_tests {
    use super::*;

    // A tiny synthetic descriptor with only the ordinary model fields used by
    // the common-field reader. No application DB or values are involved.
    fn fixture(separation: i64, mode: i64, auto_use: i64, duplicate: bool) -> Brace {
        let common = "91000000-0000-4000-8000-000000000001";
        let owner = "91000000-0000-4000-8000-000000000002";
        let nil = "00000000-0000-0000-0000-000000000000";
        let pattern = Brace::List(vec![
            Brace::str("Pattern"),
            Brace::List(vec![Brace::str("S"), Brace::num(10), Brace::num(1)]),
        ]);
        let header = Brace::List(vec![
            Brace::num(0),
            Brace::List(vec![Brace::num(1), Brace::num(0), Brace::atom(common)]),
            Brace::str("Ordinary"),
        ]);
        let body = Brace::List(vec![
            Brace::num(27),
            Brace::List(vec![Brace::num(2), header, pattern]),
        ]);
        let usage = Brace::List(vec![Brace::num(2), Brace::num(0), Brace::atom(nil)]);
        let mut content = vec![
            Brace::num(3),
            Brace::num(1),
            Brace::atom(owner),
            usage.clone(),
        ];
        if duplicate {
            content.extend([Brace::atom(owner), usage]);
        }
        let mut record = vec![Brace::num(0); 15];
        record[0] = Brace::num(5);
        record[1] = body;
        record[2] = Brace::List(content);
        record[5] = Brace::num(separation);
        record[6] = Brace::num(auto_use);
        record[12] = Brace::num(mode);
        Brace::List(vec![Brace::num(1), Brace::List(record), Brace::num(0)])
    }

    #[test]
    fn declared_separation_enum_is_closed() {
        assert!(
            !CommonAttribute::parse(&fixture(1, 0, 0, false))
                .unwrap()
                .separates_data
        );
        assert!(
            CommonAttribute::parse(&fixture(0, 0, 0, false))
                .unwrap()
                .separates_data
        );
        assert!(CommonAttribute::parse(&fixture(2, 0, 0, false)).is_err());
    }

    #[test]
    fn declared_separation_mode_is_closed() {
        assert!(
            CommonAttribute::parse(&fixture(0, 0, 0, false))
                .unwrap()
                .independent
        );
        assert!(
            !CommonAttribute::parse(&fixture(0, 1, 0, false))
                .unwrap()
                .independent
        );
        assert!(CommonAttribute::parse(&fixture(0, 2, 0, false)).is_err());
    }

    #[test]
    fn declared_auto_use_is_closed() {
        assert!(
            CommonAttribute::parse(&fixture(1, 0, 0, false))
                .unwrap()
                .auto_use
        );
        assert!(
            !CommonAttribute::parse(&fixture(1, 0, 1, false))
                .unwrap()
                .auto_use
        );
        assert!(CommonAttribute::parse(&fixture(1, 0, 2, false)).is_err());
    }

    #[test]
    fn declared_content_count_cannot_hide_duplicate_entries() {
        assert_eq!(
            CommonAttribute::parse(&fixture(1, 0, 0, false))
                .unwrap()
                .content
                .len(),
            1
        );
        assert!(CommonAttribute::parse(&fixture(1, 0, 0, true)).is_err());
    }
}
