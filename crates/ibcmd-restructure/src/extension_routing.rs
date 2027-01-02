//! Service payloads for extension changes that route existing base tables.

use crate::brace::{Brace, parse_row, serialize};
use crate::brace_list;
use anyhow::{Context, Result, bail};
use ibcmd_schema::extension_schema::{
    ExtensionAdoptedCatalogFieldLayout as CatalogueLayout,
    ExtensionAdoptedDocumentFieldLayout as DocumentLayout,
    ExtensionCatalogRegistrationLayout as RegistrationLayout,
    ExtensionDefinedTypeServiceLayout as Layout,
};
use std::collections::BTreeSet;
use uuid::Uuid;

fn encode(class: &str, body: &Brace) -> Vec<u8> {
    format!("\u{feff}{class},\r\n{}", serialize(body)).into_bytes()
}

fn parse_id(node: &Brace) -> Result<Uuid> {
    let id = Uuid::parse_str(node.as_atom().context("expected a native service UUID")?)?;
    checked_id(id)?;
    Ok(id)
}

fn checked_id(id: Uuid) -> Result<()> {
    if id.is_nil() {
        bail!("nil UUID in extension service mapping");
    }
    Ok(())
}

fn counted(items: Vec<Brace>, count: usize) -> Brace {
    Brace::list(std::iter::once(Brace::atom(count)).chain(items).collect())
}

fn parse_counted(node: &Brace, width: usize) -> Result<&[Brace]> {
    let (count, items) = node
        .as_list()
        .and_then(|list| list.split_first())
        .context("missing native service collection")?;
    let count: usize = count.as_atom().context("invalid service count")?.parse()?;
    if count.checked_mul(width) != Some(items.len()) {
        bail!("invalid native service collection length");
    }
    Ok(items)
}

fn pairs(node: &Brace) -> Result<Vec<(Uuid, Uuid)>> {
    parse_counted(node, 2)?
        .chunks_exact(2)
        .map(|pair| Ok((parse_id(&pair[0])?, parse_id(&pair[1])?)))
        .collect()
}

fn write_pairs(pairs: &[(Uuid, Uuid)]) -> Brace {
    let entries = pairs
        .iter()
        .flat_map(|(left, right)| [Brace::atom(left), Brace::atom(right)])
        .collect();
    counted(entries, pairs.len())
}

fn parse_ids(node: &Brace, collection: &str) -> Result<Vec<Uuid>> {
    let values = parse_counted(node, 1)?
        .iter()
        .map(parse_id)
        .collect::<Result<Vec<_>>>()?;
    if values.iter().collect::<BTreeSet<_>>().len() != values.len() {
        bail!("duplicate {collection} in extension identity map");
    }
    Ok(values)
}

fn write_ids(ids: &[Uuid]) -> Brace {
    counted(ids.iter().map(Brace::atom).collect(), ids.len())
}

fn empty() -> Brace {
    brace_list![Brace::num(0)]
}

/// Bidirectional adopted-descriptor mapping stored on the extension registry row.
pub struct IdentityMap {
    adopted_to_base: Vec<(Uuid, Uuid)>,
    base_to_adopted: Vec<(Uuid, Uuid)>,
    expanded_types: Vec<Uuid>,
    retained_metadata: Vec<Uuid>,
}

/// The service holds the merged tree, with unbounded strings. The selected
/// CAS tree must have the bounded string types from the published schema.
pub struct FilePredefinedDelta {
    pub tree: Brace,
    pub code_length: u64,
    pub description_length: u64,
    pub description_extended: bool,
}

fn catalog_delta<'a>(
    changes: &'a [Brace],
    fields: &[crate::schema::FieldEntry],
) -> Result<(&'a [Brace], Option<FilePredefinedDelta>)> {
    use ibcmd_format_schema::{builtin_types::builtin_type_id, extension_properties::guid_for};
    let Some((last, lengths)) = changes.split_last() else {
        bail!("empty File catalog delta")
    };
    let Some([key, value]) = last.as_list() else {
        bail!("invalid File catalog property")
    };
    if key.as_atom() != Some(guid_for("Catalog", "Predefined").context("unknown Predefined")?) {
        return Ok((changes, None));
    }
    let Some([tag, kind, tree]) = value.as_list() else {
        bail!("invalid File predefined value")
    };
    if lengths.len() > 1
        || tag.as_str() != Some("#")
        || kind.as_atom() != Some(builtin_type_id("v8:ValueTree").context("unknown ValueTree")?)
        || tree.as_list().is_none()
    {
        bail!("unsupported File predefined delta");
    }
    let length = |name: &str| -> Result<u64> {
        let mut matching = fields.iter().filter(|field| field.name == name);
        let field = matching.next().context("missing predefined string field")?;
        let [ty] = field.types.as_slice() else {
            bail!("ambiguous predefined string type")
        };
        if matching.next().is_some()
            || !(0x8000_0001..=0xffff_ffff).contains(&ty.a)
            || *ty != crate::schema::TypeEntry::new("S", ty.a, 0, "", 0)
        {
            bail!("unsupported predefined string type");
        }
        Ok(ty.a - 0x8000_0000)
    };
    Ok((
        lengths,
        Some(FilePredefinedDelta {
            tree: tree.clone(),
            code_length: length("Code")?,
            description_length: length("Description")?,
            description_extended: !lengths.is_empty(),
        }),
    ))
}

/// The named File reader must bind these identities to its selected CAS graph.
#[must_use]
pub struct FileLengthOwner {
    pub adopted: Uuid,
    pub base: Uuid,
    pub class: &'static str,
    pub predefined: BTreeSet<Uuid>,
    pub predefined_delta: Option<FilePredefinedDelta>,
    table: u64,
    catalog_info: Option<u64>,
}

impl FileLengthOwner {
    /// Both catalog tables must belong to the same UUID in the applied main
    /// DBNames. A reciprocal adoption alone says nothing about its class.
    pub fn verify_base(&self, book: &crate::names::DbNames) -> Result<()> {
        let ledger = book.structural_allocation_ledger()?;
        let base = self.base.to_string();
        let owns = |number, kind: &str| {
            ledger
                .get(&number)
                .is_some_and(|entry| entry.uuid.eq_ignore_ascii_case(&base) && entry.kind == kind)
        };
        let valid = match (self.class, self.catalog_info) {
            ("Catalog", Some(info)) => owns(self.table, "Reference") && owns(info, "RefSInf"),
            ("Document", None) => owns(self.table, "Document"),
            _ => false,
        };
        if !valid {
            bail!("File length service disagrees with applied DBNames");
        }
        Ok(())
    }
}

impl IdentityMap {
    pub fn empty() -> Self {
        Self {
            adopted_to_base: Vec::new(),
            base_to_adopted: Vec::new(),
            expanded_types: Vec::new(),
            retained_metadata: Vec::new(),
        }
    }

    pub fn parse(data: &[u8]) -> Result<Self> {
        Self::parse_map(data, false)
    }

    fn parse_map(data: &[u8], file_lengths: bool) -> Result<Self> {
        let text = std::str::from_utf8(data)?;
        let (prefix, payload) = text
            .strip_prefix('\u{feff}')
            .and_then(|text| text.split_once(",\r\n"))
            .context("extension identity map lacks native framing")?;
        if prefix != Layout::IDENTITY_MAP {
            bail!("unknown extension identity map class");
        }
        let root = parse_row(payload.as_bytes())?;
        let Some([forward, reverse, types, retained, tail @ ..]) = root.as_list() else {
            bail!("incomplete extension identity map");
        };
        if tail != [empty(), empty(), empty()] {
            bail!("unmodeled extension identity map sections");
        }
        let adopted_to_base = pairs(forward)?;
        let base_to_adopted = pairs(reverse)?;
        let pairs_set: BTreeSet<_> = adopted_to_base.iter().copied().collect();
        let reciprocal: BTreeSet<_> = pairs_set
            .iter()
            .copied()
            .filter(|(left, right)| !file_lengths || left != right)
            .collect();
        if pairs_set.len() != adopted_to_base.len()
            || base_to_adopted.len() != reciprocal.len()
            || reciprocal
                != base_to_adopted
                    .iter()
                    .map(|&(base, adopted)| (adopted, base))
                    .collect()
            || pairs_set
                .iter()
                .map(|&(id, _)| id)
                .collect::<BTreeSet<_>>()
                .len()
                != pairs_set.len()
            || pairs_set
                .iter()
                .map(|&(_, id)| id)
                .collect::<BTreeSet<_>>()
                .len()
                != pairs_set.len()
        {
            bail!("ambiguous or non-invertible extension identity map");
        }
        Ok(Self {
            adopted_to_base,
            base_to_adopted,
            expanded_types: parse_ids(types, "expanded type")?,
            retained_metadata: parse_ids(retained, "retained metadata identity")?,
        })
    }

    pub fn contains_adoption(&self, adopted: Uuid, base: Uuid) -> bool {
        self.adopted_to_base.contains(&(adopted, base))
    }

    /// Read-only File export. A length change leaves an object delta keyed
    /// by the base UUID instead of the register service's registry row.
    pub fn verify_file_lengths(
        mapping: &[u8],
        owner: Uuid,
        base: Uuid,
        delta: &[u8],
        schema: &crate::schema::DbSchema,
    ) -> Result<FileLengthOwner> {
        use crate::schema::{TableView, TypeEntry};
        use ibcmd_format_schema::extension_properties::guid_for;

        // 8.5.4 appends one zero after the seven identity-map lists.
        let classic;
        let bytes = if schema.generation().is_some() {
            let body = mapping
                .strip_suffix(b",0}")
                .context("missing File identity map serial")?;
            classic = [body, b"\r\n}"].concat();
            &classic[..]
        } else {
            mapping
        };
        let map = Self::parse_map(bytes, true)?;
        if map.to_bytes() != bytes
            || !map.expanded_types.is_empty()
            || !map.retained_metadata.is_empty()
        {
            bail!("unclassified File length identity map");
        }
        let adopted = map
            .base_to_adopted
            .iter()
            .find_map(|&(id, adopted)| (id == base).then_some(adopted))
            .context("File length owner has no reciprocal adoption")?;
        let predefined = map
            .adopted_to_base
            .iter()
            .filter_map(|&(left, right)| (left == right).then_some(left))
            .collect::<BTreeSet<_>>();
        let prefix = format!("\u{feff}{},\r\n", Layout::OBJECT_DELTA);
        let payload = delta
            .strip_prefix(prefix.as_bytes())
            .context("unknown File object service")?;
        let body = crate::brace::parse_row_strict(payload)?;
        let Some([count, item, tail]) = body.as_list() else {
            bail!("invalid length delta")
        };
        let Some([registry, correlation, groups, first, second, changes]) = item.as_list() else {
            bail!("invalid length contributor")
        };
        if count.as_atom() != Some("1")
            || parse_id(registry)? != owner
            || [tail, first, second].iter().any(|node| **node != empty())
        {
            bail!("inconsistent File length contributor");
        }
        parse_id(correlation)?;
        let (table, catalog_info, class, family, collections, names) = match schema.tables() {
            [document] => (
                TableView::new(document)?,
                None,
                "Document",
                "Document",
                DocumentLayout::COLLECTIONS,
                &["Number"][..],
            ),
            [catalog, info] => {
                let info = TableView::new(info)?;
                if info.name() != format!("RefSInf{}", info.number()?) {
                    bail!("unexpected File catalog service table");
                }
                (
                    TableView::new(catalog)?,
                    Some(info.number()?),
                    "Catalog",
                    "Reference",
                    CatalogueLayout::COLLECTIONS,
                    &["Code", "Description"][..],
                )
            }
            _ => bail!("unknown File length schema"),
        };
        let groups_expected = collections
            .iter()
            .map(|id| brace_list![Brace::uuid(id), Brace::num(0)])
            .collect();
        if table.name() != format!("{family}{}", table.number()?)
            || *groups != counted(groups_expected, collections.len())
        {
            bail!("inconsistent File length collections");
        }
        let changes = parse_counted(changes, 1)?;
        let fields = table.fields()?;
        let (changes, predefined_delta) = if class == "Catalog" {
            catalog_delta(changes, &fields)?
        } else {
            (changes, None)
        };
        // The measured Predefined delta occurs alone or after DescriptionLength.
        if (changes.is_empty() && predefined_delta.is_none()) || changes.len() > names.len() {
            bail!("invalid length property count");
        }
        for (change, name) in changes.iter().zip(&names[names.len() - changes.len()..]) {
            let Some([key, value]) = change.as_list() else {
                bail!("invalid length property")
            };
            let Some([tag, width]) = value.as_list() else {
                bail!("invalid length value")
            };
            let length = width.as_atom().context("missing length")?.parse::<u64>()?;
            let guid = guid_for(class, &format!("{name}Length")).context("unknown length")?;
            let mut matching = fields.iter().filter(|field| field.name == *name);
            let field = matching.next().context("missing length field")?;
            if key.as_atom() != Some(guid)
                || tag.as_str() != Some("N")
                || !(1..0x8000_0000).contains(&length)
                || matching.next().is_some()
                || field.types != [TypeEntry::new("S", 0x8000_0000 | length, 0, "", 0)]
            {
                bail!("length delta disagrees with published schema");
            }
        }
        if class != "Catalog" && !predefined.is_empty() {
            bail!("unclassified File predefined identities");
        }
        Ok(FileLengthOwner {
            adopted,
            base,
            class,
            predefined,
            predefined_delta,
            table: table.number()?,
            catalog_info,
        })
    }

    pub fn matches_childless_adoptions(&self, expected: &[(Uuid, Uuid)]) -> bool {
        self.expanded_types.is_empty()
            && self.retained_metadata.is_empty()
            && self.adopted_to_base.len() == expected.len()
            && self
                .adopted_to_base
                .iter()
                .all(|adoption| expected.contains(adoption))
    }

    pub fn add_adoption(&mut self, adopted: Uuid, base: Uuid) -> Result<()> {
        checked_id(adopted)?;
        checked_id(base)?;
        if adopted == base
            || [adopted, base]
                .iter()
                .any(|id| self.retained_metadata.contains(id))
            || self
                .adopted_to_base
                .iter()
                .any(|&(left, right)| left == adopted || right == base)
        {
            bail!("adopted metadata already has a conflicting service identity");
        }
        self.adopted_to_base.push((adopted, base));
        self.base_to_adopted.push((base, adopted));
        Ok(())
    }

    /// Canonicalize each direction independently for reproducible first installs.
    /// Owning reference tables also expands the pre-existing base type sets.
    pub fn initialize_type_sets(&mut self, types: BTreeSet<Uuid>) -> Result<()> {
        if self.adopted_to_base.is_empty()
            || !self.expanded_types.is_empty()
            || !self.retained_metadata.is_empty()
        {
            bail!("expected an initial extension identity map");
        }
        for id in &types {
            checked_id(*id)?;
        }
        self.adopted_to_base.sort_unstable();
        self.base_to_adopted.sort_unstable();
        self.expanded_types.extend(types);
        Ok(())
    }

    pub fn add_expansion(&mut self, adopted: Uuid, base: Uuid, generated_type: Uuid) -> Result<()> {
        checked_id(generated_type)?;
        if self.expanded_types.contains(&generated_type) {
            bail!("adopted defined type already has a generated service identity");
        }
        self.add_adoption(adopted, base)?;
        self.expanded_types.push(generated_type);
        Ok(())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        encode(
            Layout::IDENTITY_MAP,
            &brace_list![
                write_pairs(&self.adopted_to_base),
                write_pairs(&self.base_to_adopted),
                write_ids(&self.expanded_types),
                write_ids(&self.retained_metadata),
                empty(),
                empty(),
                empty()
            ],
        )
    }
}

/// The registry and correlation UUIDs for the measured object-service profile.
pub struct ObjectDeltaContext {
    pub registry_id: Uuid,
    pub correlation_id: Uuid,
}

/// Service metadata for an added non-indexed item attribute with an enum reference.
pub struct AdoptedCatalogEnumField<'a> {
    pub id: Uuid,
    pub field_number: u64,
    pub enum_number: u64,
    pub name: &'a str,
    pub synonyms: &'a [(&'a str, &'a str)],
}

impl ObjectDeltaContext {
    /// Recover the shared correlation UUID from existing register records of the
    /// selected extension. Other object families can carry a different value.
    pub fn from_register_services<'a>(
        registry_id: Uuid,
        rows: impl IntoIterator<Item = &'a [u8]>,
    ) -> Result<Self> {
        Self::from_object_services(
            registry_id,
            rows,
            Layout::REGISTER_COLLECTIONS,
            "register",
            false,
            None,
        )
    }

    /// Recover a catalogue's correlation UUID from other catalogue members of
    /// the selected extension. A register or a document can use a different UUID.
    pub fn from_catalogue_services<'a>(
        registry_id: Uuid,
        rows: impl IntoIterator<Item = &'a [u8]>,
    ) -> Result<Self> {
        Self::from_object_services(
            registry_id,
            rows,
            CatalogueLayout::COLLECTIONS,
            "catalogue",
            false,
            None,
        )
    }

    /// On the measured 8.3.27 profile, catalogue contributors of different
    /// owners share their correlation identity. A first owner can derive it
    /// from the active catalogue records only when they all agree.
    pub fn from_shared_catalogue_services<'a>(
        registry_id: Uuid,
        rows: impl IntoIterator<Item = &'a [u8]>,
    ) -> Result<Self> {
        Self::from_object_services(
            registry_id,
            rows,
            CatalogueLayout::COLLECTIONS,
            "catalogue",
            true,
            None,
        )
    }

    /// The compact document attribute class has its own shared correlation.
    pub fn from_document_field_services<'a>(
        registry_id: Uuid,
        rows: impl IntoIterator<Item = &'a [u8]>,
    ) -> Result<Self> {
        Self::from_object_services(
            registry_id,
            rows,
            DocumentLayout::COLLECTIONS,
            "compact document field",
            true,
            Some(DocumentLayout::ATTRIBUTE),
        )
    }

    fn from_object_services<'a>(
        registry_id: Uuid,
        rows: impl IntoIterator<Item = &'a [u8]>,
        collection_ids: &[&str],
        family: &str,
        shared: bool,
        attribute_class: Option<&str>,
    ) -> Result<Self> {
        let prefix = format!("\u{feff}{},\r\n", Layout::OBJECT_DELTA);
        let mut ids = BTreeSet::new();
        for payload in rows {
            let Some(body) = payload.strip_prefix(prefix.as_bytes()) else {
                continue;
            };
            let body = parse_row(body)?;
            let Some([count, contributors @ .., _tail]) = body.as_list() else {
                bail!("incomplete object service record");
            };
            let expected = count
                .as_atom()
                .and_then(|count| count.parse::<usize>().ok());
            if contributors.is_empty() || expected != Some(contributors.len()) {
                bail!("invalid object service contributor count");
            }
            let mut owners = BTreeSet::new();
            for contributor in contributors {
                let Some([owner, correlation, collections, ..]) = contributor.as_list() else {
                    bail!("incomplete object service identity");
                };
                let owner = parse_id(owner)?;
                if !owners.insert(owner) {
                    bail!("duplicate object service contributor {owner}");
                }
                if owner != registry_id && !shared {
                    continue;
                }
                let Some((_, collections)) =
                    collections.as_list().and_then(|list| list.split_first())
                else {
                    continue;
                };
                if collections
                    .iter()
                    .map(|entry| entry.at(&[0]).and_then(Brace::as_atom))
                    .eq(collection_ids.iter().copied().map(Some))
                    && attribute_class.is_none_or(|class| {
                        collections[0]
                            .as_list()
                            .and_then(|collection| collection.get(2..))
                            .is_some_and(|attributes| {
                                attributes.iter().any(|attribute| {
                                    attribute.at(&[0]).and_then(Brace::as_atom) == Some(class)
                                })
                            })
                    })
                {
                    ids.insert(parse_id(correlation)?);
                }
            }
        }
        if ids.len() != 1 {
            bail!("expected a single correlation UUID in existing {family} service records");
        }
        Ok(Self {
            registry_id,
            correlation_id: ids.pop_first().unwrap(),
        })
    }

    fn record(&self, entries: Vec<Brace>) -> Result<Vec<u8>> {
        checked_id(self.registry_id)?;
        checked_id(self.correlation_id)?;
        let mut fields = vec![
            Brace::atom(self.registry_id),
            Brace::atom(self.correlation_id),
        ];
        fields.extend(entries);
        Ok(encode(
            Layout::OBJECT_DELTA,
            &brace_list![Brace::num(1), Brace::list(fields), empty()],
        ))
    }

    /// The service payload for a first enum-reference field on an adopted catalogue.
    /// The caller supplies the field and target identities resolved by DBNames.
    pub fn catalogue_enum_field(&self, field: &AdoptedCatalogEnumField<'_>) -> Result<Vec<u8>> {
        if field.enum_number == 0 {
            bail!("adopted catalogue field lacks an allocated enumeration");
        }
        self.catalogue_field(
            field.id,
            field.field_number,
            &format!("REF(Enum{})", field.enum_number),
            field.name,
            field.synonyms,
            false,
        )
    }

    /// The service payload for a first non-indexed boolean item field.
    pub fn catalogue_boolean_field(
        &self,
        id: Uuid,
        field_number: u64,
        name: &str,
        synonyms: &[(&str, &str)],
    ) -> Result<Vec<u8>> {
        self.catalogue_field(id, field_number, "BOOLEAN", name, synonyms, false)
    }

    /// Native service payload for an indexed date-time item field.
    pub fn catalogue_indexed_date_field(
        &self,
        id: Uuid,
        field_number: u64,
        name: &str,
        synonyms: &[(&str, &str)],
    ) -> Result<Vec<u8>> {
        self.catalogue_field(id, field_number, "DATETIME", name, synonyms, true)
    }

    /// Native compact service attribute for a bounded variable-length string.
    pub fn document_string_field(
        &self,
        id: Uuid,
        number: u64,
        length: u16,
        name: &str,
        synonyms: &[(&str, &str)],
    ) -> Result<Vec<u8>> {
        checked_id(id)?;
        if number == 0 || !(1..=4000).contains(&length) || name.is_empty() {
            bail!("document string field lacks a measured length, allocation or name");
        }
        let localized = synonyms
            .iter()
            .flat_map(|(language, caption)| [Brace::str(*language), Brace::str(*caption)])
            .collect();
        let attribute = brace_list![
            Brace::uuid(DocumentLayout::ATTRIBUTE),
            brace_list![
                Brace::atom(id),
                Brace::str(format!("Fld{number}")),
                Brace::str(format!("STRING({length}) VARYING")),
                Brace::str(name),
                Brace::num(0),
                counted(localized, synonyms.len()),
                Brace::num(1)
            ]
        ];
        let collections = vec![
            brace_list![
                Brace::uuid(DocumentLayout::COLLECTIONS[0]),
                Brace::num(1),
                attribute
            ],
            brace_list![Brace::uuid(DocumentLayout::COLLECTIONS[1]), Brace::num(0)],
        ];
        self.record(vec![
            counted(collections, DocumentLayout::COLLECTIONS.len()),
            empty(),
            empty(),
            empty(),
        ])
    }

    fn catalogue_field(
        &self,
        id: Uuid,
        number: u64,
        descriptor: &str,
        name: &str,
        synonyms: &[(&str, &str)],
        indexed: bool,
    ) -> Result<Vec<u8>> {
        checked_id(id)?;
        if number == 0 || name.is_empty() {
            bail!("adopted catalogue field lacks an allocated field or name");
        }
        let localized = synonyms
            .iter()
            .flat_map(|(language, caption)| [Brace::str(*language), Brace::str(*caption)])
            .collect();
        let attribute = brace_list![
            Brace::uuid(CatalogueLayout::ATTRIBUTE),
            brace_list![
                Brace::atom(id),
                Brace::str(format!("Fld{number}")),
                Brace::str(descriptor),
                Brace::str(name),
                Brace::num(0),
                Brace::flag(indexed),
                counted(localized, synonyms.len()),
                Brace::num(1),
                Brace::num(0)
            ]
        ];
        let collections = [
            brace_list![
                Brace::uuid(CatalogueLayout::COLLECTIONS[0]),
                Brace::num(1),
                attribute
            ],
            brace_list![Brace::uuid(CatalogueLayout::COLLECTIONS[1]), Brace::num(0)],
        ];
        self.record(vec![
            counted(collections.to_vec(), collections.len()),
            empty(),
            empty(),
            empty(),
        ])
    }

    /// The row keyed by the base defined-type descriptor, for a single added member.
    pub fn defined_type(&self, reference_type: Uuid) -> Result<Vec<u8>> {
        checked_id(reference_type)?;
        let property = brace_list![
            Brace::uuid(Layout::CONTROLLED_TYPE),
            brace_list![
                Brace::str("#"),
                Brace::uuid(Layout::TYPE_DESCRIPTION),
                pattern(reference_type)
            ]
        ];
        self.record(vec![empty(), empty(), empty(), counted(vec![property], 1)])
    }

    /// The row keyed by an independent base register with one affected dimension.
    pub fn register(&self, dimension: Uuid, reference_type: Uuid) -> Result<Vec<u8>> {
        checked_id(dimension)?;
        checked_id(reference_type)?;
        let collections = Layout::REGISTER_COLLECTIONS
            .iter()
            .map(|id| brace_list![Brace::uuid(id), Brace::num(0)])
            .collect();
        // The observed dimension profile has an empty ten-flag prefix and an
        // empty seven-flag suffix around the added reference-type collection.
        let mut flags = vec![Brace::num(0); 10];
        flags.extend([counted(vec![Brace::atom(reference_type)], 1), Brace::num(1)]);
        flags.extend(std::iter::repeat_n(Brace::num(0), 7));
        let change = brace_list![
            Brace::atom(dimension),
            pattern(reference_type),
            Brace::list(flags)
        ];
        self.record(vec![
            counted(collections, Layout::REGISTER_COLLECTIONS.len()),
            empty(),
            counted(vec![change], 1),
            empty(),
            brace_list![Brace::uuid(Layout::REGISTER_TAIL), empty()],
        ])
    }
}

/// Add one catalogue owner to a shared service record without interpreting
/// or rewriting the other owners' contributions. The callback returns each
/// owner's active registry order and purpose.
pub fn merge_catalogue_contributor(
    existing: &[u8],
    added: &[u8],
    rank: impl Fn(Uuid) -> Option<(i64, i64)>,
) -> Result<Vec<u8>> {
    merge_field_contributor(existing, added, CatalogueLayout::COLLECTIONS, rank)
}

/// Preserve other owners when adding an owned document field to a shared service row.
pub fn merge_document_contributor(
    existing: &[u8],
    added: &[u8],
    rank: impl Fn(Uuid) -> Option<(i64, i64)>,
) -> Result<Vec<u8>> {
    merge_field_contributor(existing, added, DocumentLayout::COLLECTIONS, rank)
}

fn field_contributors(payload: &[u8], families: &[&str]) -> Result<Vec<Brace>> {
    let prefix = format!("\u{feff}{},\r\n", Layout::OBJECT_DELTA);
    let body = parse_row(
        payload
            .strip_prefix(prefix.as_bytes())
            .context("not an object service record")?,
    )?;
    let Some([count, items @ .., tail]) = body.as_list() else {
        bail!("incomplete shared field service record");
    };
    if items.is_empty()
        || count
            .as_atom()
            .and_then(|value| value.parse::<usize>().ok())
            != Some(items.len())
        || *tail != empty()
    {
        bail!("unmeasured shared field service envelope");
    }
    for item in items {
        let Some([owner, correlation, collections, _, _, _]) = item.as_list() else {
            bail!("unmeasured shared field contributor");
        };
        checked_id(parse_id(owner)?)?;
        checked_id(parse_id(correlation)?)?;
        let Some([count, members @ ..]) = collections.as_list() else {
            bail!("invalid shared field collections");
        };
        if count.as_atom() != Some("2")
            || !members
                .iter()
                .map(|entry| entry.at(&[0]).and_then(Brace::as_atom))
                .eq(families.iter().copied().map(Some))
        {
            bail!("invalid shared field collection families");
        }
    }
    Ok(items.to_vec())
}

/// The physical suffix of owned document fields follows contributor order.
pub fn document_field_order(payload: &[u8]) -> Result<Vec<String>> {
    let mut fields = Vec::new();
    let mut unique = BTreeSet::new();
    for contributor in field_contributors(payload, DocumentLayout::COLLECTIONS)? {
        let Some([_, _, collections, _, _, _]) = contributor.as_list() else {
            bail!("invalid document field contributor");
        };
        let Some([_, fields_collection, sections]) = collections.as_list() else {
            bail!("invalid document field collection layout");
        };
        anyhow::ensure!(
            sections.as_list().is_some_and(|contents| {
                matches!(contents, [_, count] if count.as_atom() == Some("0"))
            }),
            "document contributor has unmeasured tabular-section changes"
        );
        let Some([_, count, attributes @ ..]) = fields_collection.as_list() else {
            bail!("invalid document attribute collection");
        };
        anyhow::ensure!(
            count
                .as_atom()
                .and_then(|value| value.parse::<usize>().ok())
                == Some(attributes.len()),
            "invalid document attribute count"
        );
        for attribute in attributes {
            let Some([class, descriptor]) = attribute.as_list() else {
                bail!("invalid owned document field descriptor");
            };
            anyhow::ensure!(
                matches!(
                    class.as_atom(),
                    Some(DocumentLayout::ATTRIBUTE | CatalogueLayout::ATTRIBUTE)
                ),
                "unmeasured document attribute class"
            );
            let Some([id, name, ..]) = descriptor.as_list() else {
                bail!("invalid owned document field allocation");
            };
            parse_id(id)?;
            let field = name
                .as_str()
                .filter(|value| {
                    value
                        .strip_prefix("Fld")
                        .is_some_and(|number| number.parse::<u64>().is_ok_and(|number| number > 0))
                })
                .context("invalid owned document field allocation")?;
            anyhow::ensure!(
                unique.insert(field.to_owned()),
                "duplicate owned document field allocation"
            );
            fields.push(field.to_owned());
        }
    }
    Ok(fields)
}

fn merge_field_contributor(
    existing: &[u8],
    added: &[u8],
    families: &[&str],
    rank: impl Fn(Uuid) -> Option<(i64, i64)>,
) -> Result<Vec<u8>> {
    let owner = |item: &Brace| parse_id(item.at(&[0]).context("contributor has no owner")?);
    let registry =
        |id: Uuid| rank(id).with_context(|| format!("missing registry order for contributor {id}"));
    let mut original = field_contributors(existing, families)?;
    let additions = field_contributors(added, families)?;
    let [addition] = additions.as_slice() else {
        bail!("expected exactly one added field contributor");
    };
    let new_owner = owner(addition)?;
    let (order, purpose) = registry(new_owner)?;
    let mut previous_order = None;
    let mut position = original.len();
    let mut owners = BTreeSet::new();
    for (index, item) in original.iter().enumerate() {
        let old_owner = owner(item)?;
        let (old_order, old_purpose) = registry(old_owner)?;
        if old_owner == new_owner
            || !owners.insert(old_owner)
            || old_purpose != purpose
            || old_order == order
            || previous_order.is_some_and(|previous| previous >= old_order)
        {
            bail!("ambiguous order or duplicate owner in shared field service record");
        }
        if old_order > order && position == original.len() {
            position = index;
        }
        previous_order = Some(old_order);
    }
    original.insert(position, addition.clone());
    let mut body = vec![Brace::atom(original.len())];
    body.extend(original);
    body.push(empty());
    Ok(encode(Layout::OBJECT_DELTA, &Brace::list(body)))
}

fn pattern(reference_type: Uuid) -> Brace {
    brace_list![
        Brace::str("Pattern"),
        brace_list![Brace::str("#"), Brace::atom(reference_type)]
    ]
}

/// Catalogue change registration for an already registered exchange extension.
/// The payload is stored under the base catalogue identity, separately from its descriptor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CatalogRegistrationService {
    registry_id: Uuid,
    correlation_id: Uuid,
    table_number: u64,
}

impl CatalogRegistrationService {
    pub fn parse(data: &[u8]) -> Result<Self> {
        let text = std::str::from_utf8(data)?;
        let (class, payload) = text
            .strip_prefix('\u{feff}')
            .and_then(|text| text.split_once(",\r\n"))
            .context("catalogue registration service lacks native framing")?;
        if class != Layout::OBJECT_DELTA {
            bail!("unknown catalogue registration service class");
        }
        let root = parse_row(payload.as_bytes())?;
        let Some([version, identity, tables]) = root.as_list() else {
            bail!("incomplete catalogue registration service");
        };
        if version.as_atom() != Some("1") {
            bail!("unsupported catalogue registration service version");
        }
        let Some([registry, correlation]) = identity.as_list() else {
            bail!("catalogue registration service lacks its identity pair");
        };
        let [table] = parse_counted(tables, 1)? else {
            bail!("expected one catalogue change-registration table");
        };
        let number = table
            .as_str()
            .and_then(|name| name.strip_prefix(RegistrationLayout::TABLE_KIND))
            .context("unexpected catalogue change-registration table family")?;
        let table_number: u64 = number.parse()?;
        if table_number == 0 || table_number.to_string() != number {
            bail!("invalid catalogue change-registration table number");
        }
        Ok(Self {
            registry_id: parse_id(registry)?,
            correlation_id: parse_id(correlation)?,
            table_number,
        })
    }

    pub fn registry_id(self) -> Uuid {
        self.registry_id
    }

    pub fn table_number(self) -> u64 {
        self.table_number
    }

    pub fn for_table(self, table_number: u64) -> Result<Self> {
        if table_number == 0 {
            bail!("catalogue change-registration table number is zero");
        }
        Ok(Self {
            table_number,
            ..self
        })
    }

    pub fn to_bytes(self) -> Vec<u8> {
        let table = format!(
            "{}{number}",
            RegistrationLayout::TABLE_KIND,
            number = self.table_number
        );
        encode(
            Layout::OBJECT_DELTA,
            &brace_list![
                Brace::num(1),
                brace_list![
                    Brace::atom(self.registry_id),
                    Brace::atom(self.correlation_id)
                ],
                counted(vec![Brace::str(table)], 1),
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_length_delta_matches_both_published_variable_strings() -> Result<()> {
        let owner = Uuid::from_bytes([0x41; 16]);
        let base = Uuid::parse_str("68f0d800-b117-545d-8cda-078d9ad274f6")?;
        let mut map = IdentityMap::empty();
        map.add_adoption(
            Uuid::parse_str("ec474baa-f0cd-5632-89fa-f3f111593568")?,
            base,
        )?;
        let schema = crate::schema::DbSchema::parse_strict(
            br#"{0,{2,
            {"Reference56","N",56,"",{2,
            {"Code",0,{1,{"S",2147483663,0,"",0}},"",0},
            {"Description",0,{1,{"S",2147483698,0,"",0}},"",0}},
            {0},{0},1,"R",{0},{0},"",0,0},
            {"RefSInf77","N",77,"",{1,{"PDInitialized",0,{1,{"L",0,0,"",0}},"",0}},
            {0},{0},1,"S",{0},{0},"",0,0}}}"#,
        )?;
        let delta = concat!(
            "\u{feff}9f90fecc-08d6-4f99-acd9-02ea4c3c112d,\r\n{1,\r\n",
            "{41414141-4141-4141-4141-414141414141,abcb87fd-95a9-43b1-900b-60e9eeb1acdd,\r\n",
            "{2,\r\n{cf4abea7-37b2-11d4-940f-008048da11f9,0},\r\n",
            "{932159f9-95b2-4e76-a8dd-8849fe5c5ded,0}\r\n},\r\n{0},\r\n{0},\r\n",
            "{2,\r\n{37f2fa9d-b276-11d4-9435-004095e12fc7,\r\n{\"N\",15}\r\n},\r\n",
            "{37f2fa9f-b276-11d4-9435-004095e12fc7,\r\n{\"N\",50}\r\n}\r\n}\r\n},\r\n{0}\r\n}"
        );
        let check = |mapping: &[u8], body: &str| {
            IdentityMap::verify_file_lengths(mapping, owner, base, body.as_bytes(), &schema)
        };
        assert!(check(&map.to_bytes(), delta)?.predefined.is_empty());
        // Only the envelope is decoded here. The tree is compared with
        // both selected .1c bodies during archive capture.
        let first = "{37f2fa9d-b276-11d4-9435-004095e12fc7,\r\n{\"N\",15}\r\n},\r\n";
        let last = "{37f2fa9f-b276-11d4-9435-004095e12fc7,\r\n{\"N\",50}\r\n}";
        let tree = r##"{f440939a-f130-413b-9c9a-2b18c4af69c6,{"#",e603c0f2-92fb-4d47-8f38-a44a381cf235,{1,{7},{2}}}}"##;
        let mixed = delta
            .replace(first, "")
            .replace(last, &format!("{last},{tree}"));
        let only = mixed.replace(&format!("{{2,\r\n{last},"), "{1,\r\n");
        for (text, extended) in [(&mixed, true), (&only, false)] {
            let result = check(&map.to_bytes(), text)?.predefined_delta.unwrap();
            assert_eq!(result.description_extended, extended);
            assert_eq!((result.code_length, result.description_length), (15, 50));
            for bad in ["e603c0f2", "f440939a"] {
                assert!(check(&map.to_bytes(), &text.replace(bad, "00000000")).is_err());
            }
        }
        // File adds one forward-only identity for an adopted predefined item.
        let item = Uuid::from_u128(7);
        let (adopted, _) = map.adopted_to_base[0];
        let reverse = [(base, adopted)];
        let bytes = mapping(&[(adopted, base), (item, item)], &reverse);
        assert!(IdentityMap::parse(&bytes).is_err());
        let binding = check(&bytes, delta)?;
        assert_eq!(binding.adopted, adopted);
        assert_eq!(binding.predefined, BTreeSet::from([item]));
        let mut book = crate::names::DbNames::parse_strict(
            format!(r#"{{77,{{2,{{{base},"Reference",56}},{{{base},"RefSInf",77}}}}}}"#).as_bytes(),
        )?;
        binding.verify_base(&book)?;
        for index in [0, 1] {
            let mut foreign = book.clone();
            foreign.entries[index].uuid = item.to_string();
            assert!(binding.verify_base(&foreign).is_err());
        }
        book.entries[0].kind = "Document".into();
        assert!(binding.verify_base(&book).is_err());
        book.entries[0].kind = "Reference".into();
        book.entries[0].number = 55;
        assert!(binding.verify_base(&book).is_err());
        for pair in [(adopted, adopted), (base, base), (item, Uuid::from_u128(8))] {
            assert!(check(&mapping(&[(adopted, base), pair], &reverse), delta).is_err());
        }
        assert!(
            check(
                &mapping(&[(item, item), (item, item), (adopted, base)], &reverse),
                delta
            )
            .is_err()
        );
        for (old, new) in [
            ("37f2fa9d", "37f2fa9f"),
            ("41414141", "42424242"),
            (",50}", ",51}"),
        ] {
            assert!(check(&map.to_bytes(), &delta.replace(old, new)).is_err());
        }
        Ok(())
    }

    fn mapping(forward: &[(Uuid, Uuid)], reverse: &[(Uuid, Uuid)]) -> Vec<u8> {
        encode(
            Layout::IDENTITY_MAP,
            &brace_list![
                write_pairs(forward),
                write_pairs(reverse),
                empty(),
                empty(),
                empty(),
                empty(),
                empty()
            ],
        )
    }

    #[test]
    fn identity_map_preserves_both_orders_and_rejects_repeated_expansion() {
        let a = Uuid::from_u128(1);
        let b = Uuid::from_u128(2);
        let adopted = Uuid::from_u128(3);
        let base = Uuid::from_u128(4);
        let generated_type = Uuid::from_u128(5);
        let original = mapping(&[(a, b)], &[(b, a)]);
        let mut map = IdentityMap::parse(&original).unwrap();
        assert_eq!(map.to_bytes(), original);
        map.add_expansion(adopted, base, generated_type).unwrap();
        assert!(map.add_expansion(adopted, base, generated_type).is_err());
        let read = IdentityMap::parse(&map.to_bytes()).unwrap();
        assert_eq!(read.adopted_to_base, [(a, b), (adopted, base)]);
        assert_eq!(read.base_to_adopted, [(b, a), (base, adopted)]);
        assert_eq!(read.expanded_types, [generated_type]);
    }

    #[test]
    fn initial_adoption_preserves_the_existing_metadata_references() {
        let adopted = Uuid::from_u128(1);
        let base = Uuid::from_u128(2);
        let types = [Uuid::from_u128(6), Uuid::from_u128(5)];
        let retained = Uuid::from_u128(8);
        let references = [retained, adopted];
        let original = encode(
            Layout::IDENTITY_MAP,
            &brace_list![
                write_pairs(&[(adopted, base)]),
                write_pairs(&[(base, adopted)]),
                counted(types.iter().map(Brace::atom).collect(), types.len()),
                counted(
                    references.iter().map(Brace::atom).collect(),
                    references.len()
                ),
                empty(),
                empty(),
                empty()
            ],
        );
        let mut map = IdentityMap::parse(&original).unwrap();
        assert_eq!(map.to_bytes(), original);
        let new_adopted = Uuid::from_u128(3);
        let new_base = Uuid::from_u128(4);
        assert!(map.add_adoption(new_adopted, retained).is_err());
        map.add_adoption(new_adopted, new_base).unwrap();
        let updated = map.to_bytes();
        let reparsed = IdentityMap::parse(&updated).unwrap();
        assert_eq!(
            reparsed.adopted_to_base,
            [(adopted, base), (new_adopted, new_base)]
        );
        assert_eq!(
            reparsed.base_to_adopted,
            [(base, adopted), (new_base, new_adopted)]
        );
        let (_class, updated_body) = std::str::from_utf8(&updated)
            .unwrap()
            .split_once(",\r\n")
            .unwrap();
        let (_, original_body) = std::str::from_utf8(&original)
            .unwrap()
            .split_once(",\r\n")
            .unwrap();
        assert_eq!(
            parse_row(updated_body.as_bytes())
                .unwrap()
                .as_list()
                .unwrap()[2..],
            parse_row(original_body.as_bytes())
                .unwrap()
                .as_list()
                .unwrap()[2..]
        );
    }

    #[test]
    fn identity_map_rejects_repeated_metadata_and_unmeasured_sections() {
        let retained = Uuid::from_u128(1);
        let payload = |references: &[Uuid], remainder: Brace| {
            encode(
                Layout::IDENTITY_MAP,
                &brace_list![
                    empty(),
                    empty(),
                    empty(),
                    write_ids(references),
                    remainder,
                    empty(),
                    empty()
                ],
            )
        };
        assert!(IdentityMap::parse(&payload(&[retained, retained], empty())).is_err());
        assert!(IdentityMap::parse(&payload(&[retained], write_ids(&[retained]))).is_err());
    }

    #[test]
    fn identity_map_rejects_invalid_reciprocity_and_ambiguous_keys() {
        let a = Uuid::from_u128(1);
        let b = Uuid::from_u128(2);
        let c = Uuid::from_u128(3);
        assert!(IdentityMap::parse(&mapping(&[(a, b)], &[(b, c)])).is_err());
        assert!(IdentityMap::parse(&mapping(&[(a, b), (a, c)], &[(b, a), (c, a)])).is_err());
    }

    #[test]
    fn register_correlation_can_be_read_from_a_shared_object_service() {
        let selected = ObjectDeltaContext {
            registry_id: Uuid::from_u128(1),
            correlation_id: Uuid::from_u128(2),
        };
        let peer = ObjectDeltaContext {
            registry_id: Uuid::from_u128(3),
            correlation_id: Uuid::from_u128(4),
        };
        let register = |context: &ObjectDeltaContext| {
            let data = context
                .register(Uuid::from_u128(5), Uuid::from_u128(6))
                .unwrap();
            let text = std::str::from_utf8(&data).unwrap();
            parse_row(text.split_once(",\r\n").unwrap().1.as_bytes()).unwrap()
        };
        let own = register(&selected);
        let other = register(&peer);
        let contributors = [
            own.at(&[1]).unwrap().clone(),
            other.at(&[1]).unwrap().clone(),
        ];
        let row = |count, right: Brace| {
            encode(
                Layout::OBJECT_DELTA,
                &brace_list![Brace::num(count), contributors[1].clone(), right, empty()],
            )
        };
        let data = row(2, contributors[0].clone());
        let context =
            ObjectDeltaContext::from_register_services(selected.registry_id, [data.as_slice()])
                .unwrap();
        assert_eq!(context.correlation_id, selected.correlation_id);
        let wrong_count = row(1, contributors[0].clone());
        assert!(
            ObjectDeltaContext::from_register_services(
                selected.registry_id,
                [wrong_count.as_slice()]
            )
            .is_err()
        );
        let duplicate = row(2, contributors[1].clone());
        assert!(
            ObjectDeltaContext::from_register_services(peer.registry_id, [duplicate.as_slice()])
                .is_err()
        );
    }

    #[test]
    fn catalogue_enum_service_matches_native_shape_and_recovers_its_own_context() {
        let context = ObjectDeltaContext {
            registry_id: Uuid::from_u128(1),
            correlation_id: Uuid::from_u128(2),
        };
        let payload = context
            .catalogue_enum_field(&AdoptedCatalogEnumField {
                id: Uuid::from_u128(3),
                field_number: 99,
                enum_number: 88,
                name: "State",
                synonyms: &[("en", "State")],
            })
            .unwrap();
        let text = std::str::from_utf8(&payload).unwrap();
        let (class, body) = text.split_once(",\r\n").unwrap();
        assert_eq!(class.strip_prefix('\u{feff}'), Some(Layout::OBJECT_DELTA));
        let expected = br#"{1,
{00000000-0000-0000-0000-000000000001,00000000-0000-0000-0000-000000000002,
{2,
{cf4abea7-37b2-11d4-940f-008048da11f9,1,
{fbd478f7-e93e-4eb4-8f67-28a24b7a8651,
{00000000-0000-0000-0000-000000000003,"Fld99","REF(Enum88)","State",0,0,{1,"en","State"},1,0}}},
{932159f9-95b2-4e76-a8dd-8849fe5c5ded,0}},{0},{0},{0}},{0}}"#;
        assert_eq!(
            parse_row(body.as_bytes()).unwrap(),
            parse_row(expected).unwrap()
        );
        let register = ObjectDeltaContext {
            registry_id: context.registry_id,
            correlation_id: Uuid::from_u128(4),
        }
        .register(Uuid::from_u128(5), Uuid::from_u128(6))
        .unwrap();
        let recovered = ObjectDeltaContext::from_catalogue_services(
            context.registry_id,
            [register.as_slice(), payload.as_slice()],
        )
        .unwrap();
        assert_eq!(recovered.correlation_id, context.correlation_id);
        let new_owner = Uuid::from_u128(7);
        let shared = ObjectDeltaContext::from_shared_catalogue_services(
            new_owner,
            [register.as_slice(), payload.as_slice()],
        )
        .unwrap();
        assert_eq!(shared.registry_id, new_owner);
        assert_eq!(shared.correlation_id, context.correlation_id);
        let conflicting = ObjectDeltaContext {
            registry_id: Uuid::from_u128(8),
            correlation_id: Uuid::from_u128(9),
        }
        .catalogue_enum_field(&AdoptedCatalogEnumField {
            id: Uuid::from_u128(10),
            field_number: 100,
            enum_number: 88,
            name: "OtherState",
            synonyms: &[],
        })
        .unwrap();
        assert!(
            ObjectDeltaContext::from_shared_catalogue_services(
                new_owner,
                [payload.as_slice(), conflicting.as_slice()],
            )
            .is_err()
        );
        assert!(
            ObjectDeltaContext::from_catalogue_services(context.registry_id, [register.as_slice()])
                .is_err()
        );
    }

    #[test]
    fn document_field_resolves_compact_class_from_peer_and_preserves_other_contributor() {
        let owner = Uuid::from_u128(30);
        let peer = Uuid::from_u128(31);
        let compact = Uuid::from_u128(32);
        let extended = Uuid::from_u128(33);
        let observed = ObjectDeltaContext {
            registry_id: peer,
            correlation_id: compact,
        }
        .document_string_field(Uuid::from_u128(34), 89, 20, "PeerItem", &[])
        .unwrap();
        let original = ObjectDeltaContext {
            registry_id: peer,
            correlation_id: extended,
        }
        .record(vec![
            brace_list![
                Brace::num(2),
                brace_list![
                    Brace::uuid(DocumentLayout::COLLECTIONS[0]),
                    Brace::num(1),
                    brace_list![
                        Brace::uuid(CatalogueLayout::ATTRIBUTE),
                        brace_list![
                            Brace::atom(Uuid::from_u128(40)),
                            Brace::str("Fld88"),
                            Brace::str("REF(Reference10)"),
                            Brace::str("ExistingPeerItem"),
                            Brace::num(2),
                            Brace::num(0),
                            empty(),
                            Brace::num(1),
                            Brace::num(0)
                        ]
                    ]
                ],
                brace_list![Brace::uuid(DocumentLayout::COLLECTIONS[1]), Brace::num(0)]
            ],
            empty(),
            empty(),
            empty(),
        ])
        .unwrap();
        let context = ObjectDeltaContext::from_document_field_services(
            owner,
            [original.as_slice(), observed.as_slice()],
        )
        .unwrap();
        assert_eq!(
            (context.registry_id, context.correlation_id),
            (owner, compact)
        );
        assert!(
            ObjectDeltaContext::from_document_field_services(owner, [original.as_slice()]).is_err()
        );
        let created = context
            .document_string_field(
                Uuid::from_u128(35),
                90,
                50,
                "ItemCode",
                &[("en", "Item code")],
            )
            .unwrap();
        let expected = r#"{1,{00000000-0000-0000-0000-00000000001e,00000000-0000-0000-0000-000000000020,
{2,{45e46cbc-3e24-4165-8b7b-cc98a6f80211,1,{f4d10b46-c33b-4bd2-afa0-b51b0e4edc8b,
{00000000-0000-0000-0000-000000000023,"Fld90","STRING(50) VARYING","ItemCode",0,{1,"en","Item code"},1}}},
{21c53e09-8950-4b5e-a6a0-1054f1bbc274,0}},{0},{0},{0}},{0}}"#;
        let body = |payload: &[u8]| {
            let (_, raw) = std::str::from_utf8(payload)
                .unwrap()
                .split_once(",\r\n")
                .unwrap();
            parse_row(raw.as_bytes()).unwrap()
        };
        assert_eq!(body(&created), parse_row(expected.as_bytes()).unwrap());
        let rank = |id| {
            if id == owner {
                Some((1, 1))
            } else if id == peer {
                Some((4, 1))
            } else {
                None
            }
        };
        let merged_payload = merge_document_contributor(&original, &created, rank).unwrap();
        let merged = body(&merged_payload);
        assert_eq!(document_field_order(&original).unwrap(), ["Fld88"]);
        assert_eq!(
            document_field_order(&merged_payload).unwrap(),
            ["Fld90", "Fld88"]
        );
        assert_eq!(merged.at(&[0]), Some(&Brace::num(2)));
        assert_eq!(merged.at(&[1]), body(&created).at(&[1]));
        assert_eq!(merged.at(&[2]), body(&original).at(&[1]));
        let conflict = ObjectDeltaContext {
            registry_id: peer,
            correlation_id: extended,
        }
        .document_string_field(Uuid::from_u128(36), 91, 20, "Conflicting", &[])
        .unwrap();
        assert!(
            ObjectDeltaContext::from_document_field_services(
                owner,
                [observed.as_slice(), conflict.as_slice()]
            )
            .is_err()
        );
    }

    #[test]
    fn shared_catalogue_date_preserves_the_peer_in_registry_order() {
        let new_owner = Uuid::from_u128(40);
        let existing_owner = Uuid::from_u128(10);
        let correlation_id = Uuid::from_u128(30);
        let old = ObjectDeltaContext {
            registry_id: existing_owner,
            correlation_id,
        }
        .catalogue_boolean_field(Uuid::from_u128(50), 5, "Flag", &[])
        .unwrap();
        let date = ObjectDeltaContext {
            registry_id: new_owner,
            correlation_id,
        }
        .catalogue_indexed_date_field(Uuid::from_u128(60), 6, "Date", &[])
        .unwrap();

        let rank = |id| match id {
            id if id == new_owner => Some((1, 1)),
            id if id == existing_owner => Some((4, 1)),
            _ => None,
        };
        let merged = merge_catalogue_contributor(&old, &date, rank).unwrap();
        let body = |bytes: &[u8]| {
            let (_, body) = std::str::from_utf8(bytes)
                .unwrap()
                .split_once(",\r\n")
                .unwrap();
            parse_row(body.as_bytes()).unwrap()
        };
        let date_body = body(&date);
        assert_eq!(
            date_body.at(&[1, 2, 1, 2, 1, 2]).unwrap().as_str(),
            Some("DATETIME")
        );
        assert_eq!(
            date_body.at(&[1, 2, 1, 2, 1, 5]).unwrap().as_atom(),
            Some("1")
        );
        let merged_body = body(&merged);
        assert_eq!(merged_body.at(&[0]), Some(&Brace::num(2)));
        assert_eq!(merged_body.at(&[1]), date_body.at(&[1]));
        assert_eq!(merged_body.at(&[2]), body(&old).at(&[1]));
        assert!(merge_catalogue_contributor(&merged, &date, rank).is_err());
        assert!(merge_catalogue_contributor(&old, &date, |_| Some((1, 1))).is_err());
    }

    #[test]
    fn object_service_records_carry_the_generated_catalog_reference_type() {
        let context = ObjectDeltaContext {
            registry_id: Uuid::from_u128(1),
            correlation_id: Uuid::from_u128(2),
        };
        let member = Uuid::from_u128(3);
        let dimension = Uuid::from_u128(4);
        let body = |data: Vec<u8>| {
            let text = String::from_utf8(data).unwrap();
            let (class, payload) = text.split_once(",\r\n").unwrap();
            assert_eq!(class.strip_prefix('\u{feff}'), Some(Layout::OBJECT_DELTA));
            parse_row(payload.as_bytes()).unwrap()
        };
        let defined_type = body(context.defined_type(member).unwrap());
        assert_eq!(defined_type.at(&[1, 5, 1, 1, 2]), Some(&pattern(member)));
        let register = body(context.register(dimension, member).unwrap());
        assert_eq!(register.at(&[1, 4, 1, 0]), Some(&Brace::atom(dimension)));
        assert_eq!(register.at(&[1, 4, 1, 1]), Some(&pattern(member)));
        assert_eq!(
            register.at(&[1, 4, 1, 2, 10, 1]),
            Some(&Brace::atom(member))
        );
        assert_eq!(
            register
                .at(&[1, 4, 1, 2])
                .and_then(Brace::as_list)
                .map(<[_]>::len),
            Some(19)
        );
        assert!(context.defined_type(Uuid::nil()).is_err());
    }

    #[test]
    fn catalogue_registration_service_preserves_the_registry_and_correlation() {
        let registry = Uuid::from_u128(1);
        let correlation = Uuid::from_u128(2);
        let native = |number| {
            format!(
                "\u{feff}{},\r\n{{1,\r\n{{{registry},{correlation}}},\r\n{{1,\"ReferenceChngR{number}\"}}\r\n}}",
                Layout::OBJECT_DELTA,
            )
        };
        let observed = native(42);
        let mapping = CatalogRegistrationService::parse(observed.as_bytes()).unwrap();
        assert_eq!(mapping.to_bytes(), observed.as_bytes());
        assert_eq!(mapping.registry_id(), registry);
        assert_eq!(mapping.table_number(), 42);
        assert_eq!(
            mapping.for_table(7).unwrap().to_bytes(),
            native(7).as_bytes()
        );
        assert!(mapping.for_table(0).is_err());
        for malformed in [
            observed.replace("ReferenceChngR42", "DocumentChngR42"),
            observed.replace("ReferenceChngR42", "ReferenceChngR042"),
            observed.replace("{1,\"ReferenceChngR42\"}", "{2,\"ReferenceChngR42\"}"),
        ] {
            assert!(CatalogRegistrationService::parse(malformed.as_bytes()).is_err());
        }
    }
}
