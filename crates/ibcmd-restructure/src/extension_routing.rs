//! Service payloads for extension changes that route existing base tables.

use crate::brace::{Brace, parse_row, serialize};
use crate::brace_list;
use anyhow::{Context, Result, bail};
use ibcmd_schema::extension_schema::{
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

fn empty() -> Brace {
    brace_list![Brace::num(0)]
}

/// Bidirectional adopted-descriptor mapping stored on the extension registry row.
pub struct IdentityMap {
    adopted_to_base: Vec<(Uuid, Uuid)>,
    base_to_adopted: Vec<(Uuid, Uuid)>,
    expanded_types: BTreeSet<Uuid>,
}

impl IdentityMap {
    pub fn empty() -> Self {
        Self {
            adopted_to_base: Vec::new(),
            base_to_adopted: Vec::new(),
            expanded_types: BTreeSet::new(),
        }
    }

    pub fn parse(data: &[u8]) -> Result<Self> {
        let text = std::str::from_utf8(data)?;
        let (prefix, payload) = text
            .strip_prefix('\u{feff}')
            .and_then(|text| text.split_once(",\r\n"))
            .context("extension identity map lacks native framing")?;
        if prefix != Layout::IDENTITY_MAP {
            bail!("unknown extension identity map class");
        }
        let root = parse_row(payload.as_bytes())?;
        let Some([forward, reverse, types, tail @ ..]) = root.as_list() else {
            bail!("incomplete extension identity map");
        };
        if tail != [empty(), empty(), empty(), empty()] {
            bail!("unmodeled extension identity map sections");
        }
        let adopted_to_base = pairs(forward)?;
        let base_to_adopted = pairs(reverse)?;
        let pairs_set: BTreeSet<_> = adopted_to_base.iter().copied().collect();
        if pairs_set.len() != adopted_to_base.len()
            || base_to_adopted.len() != adopted_to_base.len()
            || pairs_set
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
        let types = parse_counted(types, 1)?;
        let expanded_types = types
            .iter()
            .map(parse_id)
            .collect::<Result<BTreeSet<_>>>()?;
        if expanded_types.len() != types.len() {
            bail!("duplicate expanded type in extension identity map");
        }
        Ok(Self {
            adopted_to_base,
            base_to_adopted,
            expanded_types,
        })
    }

    pub fn contains_adoption(&self, adopted: Uuid, base: Uuid) -> bool {
        self.adopted_to_base.contains(&(adopted, base))
    }

    pub fn matches_childless_adoptions(&self, expected: &[(Uuid, Uuid)]) -> bool {
        self.expanded_types.is_empty()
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

    pub fn add_expansion(&mut self, adopted: Uuid, base: Uuid, generated_type: Uuid) -> Result<()> {
        checked_id(generated_type)?;
        if self.expanded_types.contains(&generated_type) {
            bail!("adopted defined type already has a generated service identity");
        }
        self.add_adoption(adopted, base)?;
        self.expanded_types.insert(generated_type);
        Ok(())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        encode(
            Layout::IDENTITY_MAP,
            &brace_list![
                write_pairs(&self.adopted_to_base),
                write_pairs(&self.base_to_adopted),
                counted(
                    self.expanded_types.iter().map(Brace::atom).collect(),
                    self.expanded_types.len()
                ),
                empty(),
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

impl ObjectDeltaContext {
    /// Recover the shared correlation UUID from existing register records of the
    /// selected extension. Other object families can carry a different value.
    pub fn from_register_services<'a>(
        registry_id: Uuid,
        rows: impl IntoIterator<Item = &'a [u8]>,
    ) -> Result<Self> {
        let prefix = format!("\u{feff}{},\r\n", Layout::OBJECT_DELTA);
        let mut ids = BTreeSet::new();
        for payload in rows {
            let Some(body) = payload.strip_prefix(prefix.as_bytes()) else {
                continue;
            };
            let body = parse_row(body)?;
            let Some([version, fields, _]) = body.as_list() else {
                bail!("incomplete object service record");
            };
            let Some([owner, correlation, collections, ..]) = fields.as_list() else {
                bail!("incomplete object service identity");
            };
            if parse_id(owner)? != registry_id {
                continue;
            }
            let Some((_, collections)) = collections.as_list().and_then(|list| list.split_first())
            else {
                continue;
            };
            if collections
                .iter()
                .map(|entry| entry.at(&[0]).and_then(Brace::as_atom))
                .eq(Layout::REGISTER_COLLECTIONS.iter().copied().map(Some))
            {
                if version.as_atom() != Some("1") {
                    bail!("unsupported register service version");
                }
                ids.insert(parse_id(correlation)?);
            }
        }
        if ids.len() != 1 {
            bail!("expected a single correlation UUID in existing register service records");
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
        assert_eq!(read.expanded_types, BTreeSet::from([generated_type]));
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
