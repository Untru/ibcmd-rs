//! Exact collection ownership for first publication of inline reference members.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, bail, ensure};
use ibcmd_format_schema::{
    ObjectKind, ProfileId, ResolvedSchema,
    md_object::{ActionOnConfigurationObjectMissing, MdHeaderRevision},
};
use uuid::Uuid;

use super::{AttributeWrapper, Coll, Layout};
use crate::brace::{Brace, NIL_UUID};

fn count(value: &Brace) -> Result<usize> {
    value
        .as_atom()
        .and_then(|value| value.parse().ok())
        .context("invalid member collection count")
}

fn collection(row: &Brace) -> Result<(&str, &[Brace])> {
    let Some([class, declared, items @ ..]) = row.as_list() else {
        bail!("invalid member collection envelope");
    };
    ensure!(
        count(declared)? == items.len(),
        "member collection count mismatch"
    );
    Ok((
        class.as_atom().context("member collection has no class")?,
        items,
    ))
}

/// Exact declared value identities in the stored Enumeration collection order.
pub struct InitialEnumValues<'a> {
    pub class: &'static str,
    pub values: Vec<EnumValueIdentity<'a>>,
    records: &'a [Brace],
    profile: Option<ProfileId>,
}

pub struct EnumValueIdentity<'a> {
    pub uuid: &'a str,
    pub name: &'a str,
}

/// Declared order belongs to the registry. The first-application planner
/// must still bind every descriptor, body and service property separately.
pub struct InitialForms {
    pub class: &'static str,
    pub ids: Vec<String>,
}

impl Layout {
    fn initial_collections<'a>(
        &self,
        row: &'a Brace,
    ) -> Result<Vec<(&'static str, Coll, &'a [Brace])>> {
        let Some([version, _, declared, collections @ ..]) = row.as_list() else {
            bail!("invalid reference descriptor envelope");
        };
        ensure!(
            version.as_atom() == Some("1") && count(declared)? == collections.len(),
            "reference descriptor collection count mismatch"
        );
        let mut seen = BTreeSet::new();
        let mut result = Vec::new();
        for row in collections {
            let (class, items) = collection(row)?;
            ensure!(seen.insert(class), "duplicate member collection class");
            let (class, content) = self
                .collections
                .iter()
                .find(|(known, _)| *known == class)
                .context("unknown member collection class")?;
            result.push((*class, *content, items));
        }
        ensure!(
            seen.len() == self.collections.len(),
            "reference descriptor omits a declared collection"
        );
        Ok(result)
    }

    /// Admit only the complete declared collection set, with inline
    /// attributes and tabular sections. Forms and other owned descriptors
    /// remain a separate first-publication cohort.
    pub fn validate_initial_members(&self, row: &Brace, modern: bool) -> Result<()> {
        ensure!(
            self.initial_members_and_forms(row, modern)?.is_none(),
            "nested metadata outside declared inline first-application scope"
        );
        Ok(())
    }

    pub fn initial_members_and_forms(
        &self,
        row: &Brace,
        modern: bool,
    ) -> Result<Option<InitialForms>> {
        self.initial_children(row, modern, false)
    }

    /// Initial commands require a separate closed descriptor proof.
    pub fn initial_reference_forms(
        &self,
        row: &Brace,
        modern: bool,
    ) -> Result<Option<InitialForms>> {
        self.initial_children(row, modern, true)
    }

    /// Read only the single, counted inline command collection of a reference.
    pub fn owner_commands<'a>(&self, row: &'a Brace) -> Result<(&'static str, &'a [Brace])> {
        let mut commands = self
            .initial_collections(row)?
            .into_iter()
            .filter(|(_, content, _)| {
                matches!(content, Coll::Commands(super::CommandWrapper::Owner))
            });
        let (class, _, members) = commands
            .next()
            .context("owner schema has no Commands collection")?;
        ensure!(
            commands.next().is_none(),
            "repeated owner Commands collection"
        );
        Ok((class, members))
    }

    fn initial_children(
        &self,
        row: &Brace,
        modern: bool,
        commands: bool,
    ) -> Result<Option<InitialForms>> {
        let mut forms = None;
        for (class, content, items) in self.initial_collections(row)? {
            match content {
                Coll::Commands(super::CommandWrapper::Owner) if commands => {}
                Coll::Forms if !items.is_empty() => {
                    ensure!(forms.is_none(), "duplicate forms collection");
                    let mut ids = Vec::with_capacity(items.len());
                    for item in items {
                        let id = item.as_atom().context("owned Form ID must be an atom")?;
                        ensure!(
                            ibcmd_1c_text::is_uuid_like_ascii(id.as_bytes())
                                && !id.eq_ignore_ascii_case(NIL_UUID),
                            "invalid owned Form ID"
                        );
                        ids.push(id.to_ascii_lowercase());
                    }
                    forms = Some(InitialForms { class, ids });
                }
                Coll::Children("Attribute", wrappers)
                | Coll::Children(ibcmd_schema::business_task::ADDRESS_KIND, wrappers) => {
                    let wrapper = if modern {
                        wrappers.modern
                    } else {
                        wrappers.old
                    };
                    for item in items {
                        wrapper.validate_initial_item(item)?;
                    }
                }
                Coll::TabularSections {
                    wrapper,
                    attribute_class,
                    attribute,
                } => {
                    let wrapper = if modern { wrapper.modern } else { wrapper.old };
                    for item in items {
                        let Some([envelope, arity, attributes]) = item.as_list() else {
                            bail!("invalid tabular section envelope");
                        };
                        ensure!(
                            count(arity)? == 1,
                            "unknown tabular section collection count"
                        );
                        let wrapped = envelope
                            .as_list()
                            .context("tabular section has no wrapper")?;
                        wrapper.line_number_length(wrapped)?;
                        let (class, attributes) = collection(attributes)?;
                        ensure!(
                            class == attribute_class,
                            "unknown section attribute collection"
                        );
                        for item in attributes {
                            attribute.validate_initial_item(item)?;
                        }
                    }
                }
                _ => ensure!(
                    items.is_empty(),
                    "nested metadata outside declared inline first-application scope"
                ),
            }
        }
        Ok(forms)
    }

    /// Validate the full collection envelopes for an owner with no children.
    pub fn validate_empty_initial_members(&self, row: &Brace) -> Result<()> {
        ensure!(
            self.initial_collections(row)?
                .iter()
                .all(|(_, _, items)| items.is_empty()),
            "initial empty owner has declared members"
        );
        Ok(())
    }

    /// The collection can be older than its host. An empty collection
    /// supplies no evidence for the revision of a newly added value.
    pub fn enumeration_value_profile(&self, row: &Brace) -> Result<Option<ProfileId>> {
        for (_, content, items) in self.initial_collections(row)? {
            if matches!(content, Coll::EnumValues) {
                return value_profile(items);
            }
        }
        bail!("enumeration schema has no values collection")
    }

    /// The shared EnumValues declaration owns the exact envelope emitted by
    /// the reference writer. The semantic decoder separately checks palette
    /// membership; no owned form, template or command is admitted here.
    pub fn initial_enumeration_values<'a>(
        &self,
        row: &'a Brace,
        profile: ProfileId,
    ) -> Result<InitialEnumValues<'a>> {
        let mut result = None;
        for (class, content, items) in self.initial_collections(row)? {
            if matches!(content, Coll::EnumValues) {
                let stored = value_profile(items)?;
                ensure!(
                    stored.is_none_or(|stored| stored <= profile),
                    "enumeration value revision is newer than the target platform"
                );
                let values = items
                    .iter()
                    .map(|item| enum_value(item, profile))
                    .collect::<Result<Vec<_>>>()?;
                ensure!(result.is_none(), "multiple enumeration value collections");
                result = Some(InitialEnumValues {
                    class,
                    values,
                    records: items,
                    profile: stored,
                });
            } else {
                ensure!(
                    items.is_empty(),
                    "initial enumeration owned children are not implemented"
                );
            }
        }
        result.context("enumeration schema has no values collection")
    }

    /// Move complete retained value records, preserving every non-value
    /// token of the descriptor and every property of the value itself.
    pub fn permute_existing_enumeration_values(
        &self,
        row: &mut Brace,
        wanted: &[Uuid],
    ) -> Result<()> {
        let declared = self.initial_enumeration_values(row, ProfileId::V8_5_4)?;
        let class = declared.class;
        let identities = declared
            .values
            .iter()
            .map(|value| Uuid::parse_str(value.uuid))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let records: BTreeMap<_, _> = identities.iter().zip(declared.records).collect();
        let desired = wanted.iter().collect::<BTreeSet<_>>();
        ensure!(
            records.len() == identities.len()
                && desired.len() == wanted.len()
                && records.keys().copied().eq(desired),
            "Enum permutation changes or aliases a value identity"
        );
        if identities == wanted {
            return Ok(());
        }
        let ordered = wanted
            .iter()
            .map(|id| (*records[id]).clone())
            .collect::<Vec<_>>();
        let Some([_, _, _, collections @ ..]) = row.as_list_mut().map(Vec::as_mut_slice) else {
            bail!("invalid enumeration descriptor envelope");
        };
        let values = collections
            .iter_mut()
            .find_map(|entry| {
                let [kind, _, values @ ..] = entry.as_list_mut()?.as_mut_slice() else {
                    return None;
                };
                (kind.as_atom() == Some(class)).then_some(values)
            })
            .context("enumeration value collection vanished")?;
        values.clone_from_slice(&ordered);
        Ok(())
    }

    /// Remove one inline value without moving or changing any survivor.
    pub fn remove_existing_enumeration_value(
        &self,
        row: &mut Brace,
        wanted: &[Uuid],
        profile: ProfileId,
    ) -> Result<Uuid> {
        let active = self.initial_enumeration_values(row, profile)?;
        let class = active.class;
        let identities = active
            .values
            .iter()
            .map(|value| Uuid::parse_str(value.uuid))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        ensure!(
            wanted.len() + 1 == identities.len(),
            "Enum removal requires exactly one missing value"
        );
        let at = identities
            .iter()
            .zip(wanted)
            .position(|(old, new)| old != new)
            .unwrap_or(wanted.len());
        let removed = identities[at];
        ensure!(
            !removed.is_nil()
                && identities[..at] == wanted[..at]
                && identities[at + 1..] == wanted[at..]
                && !wanted.contains(&removed),
            "Enum removal changes or reorders retained value identities"
        );
        let Some([_, _, _, collections @ ..]) = row.as_list_mut().map(Vec::as_mut_slice) else {
            bail!("invalid enumeration descriptor envelope");
        };
        let fields = collections
            .iter_mut()
            .filter_map(Brace::as_list_mut)
            .find(|fields| fields.first().and_then(Brace::as_atom) == Some(class))
            .context("enumeration value collection vanished")?;
        ensure!(
            fields.len() == identities.len() + 2,
            "enumeration value collection count changed"
        );
        fields.remove(at + 2);
        fields[1] = Brace::atom(wanted.len());
        Ok(removed)
    }

    /// Insert one compiled value record while retaining the original records
    /// of every existing value.
    pub fn insert_existing_enumeration_value(
        &self,
        row: &mut Brace,
        staged: &Brace,
        profile: ProfileId,
    ) -> Result<Uuid> {
        let active = self.initial_enumeration_values(row, profile)?;
        let desired = self.initial_enumeration_values(staged, profile)?;
        ensure!(
            active.profile.is_none() || active.profile == desired.profile,
            "Enum addition changes the retained value revision"
        );
        let class = active.class;
        let retained = active
            .values
            .iter()
            .zip(active.records)
            .map(|(value, record)| Ok((Uuid::parse_str(value.uuid)?, record)))
            .collect::<Result<BTreeMap<_, _>>>()?;
        let identities = desired
            .values
            .iter()
            .map(|value| Uuid::parse_str(value.uuid))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let unique: BTreeSet<_> = identities.iter().copied().collect();
        ensure!(
            retained.len() == active.values.len()
                && unique.len() == identities.len()
                && unique.len() == retained.len() + 1
                && retained.keys().all(|id| unique.contains(id)),
            "Enum addition must insert one fresh value and keep every existing identity"
        );
        let added = unique
            .into_iter()
            .find(|id| !retained.contains_key(id))
            .filter(|id| !id.is_nil())
            .context("Enum addition has no fresh nonnil identity")?;
        let ordered = identities
            .iter()
            .zip(desired.records)
            .map(|(id, staged)| retained.get(id).copied().unwrap_or(staged).clone())
            .collect::<Vec<_>>();
        let Some([_, _, _, collections @ ..]) = row.as_list_mut().map(Vec::as_mut_slice) else {
            bail!("invalid enumeration descriptor envelope");
        };
        let values = collections
            .iter_mut()
            .find(|entry| {
                matches!(entry.as_list(), Some([kind, _, ..]) if kind.as_atom() == Some(class))
            })
            .context("enumeration value collection vanished")?;
        let mut fields = vec![Brace::atom(class), Brace::atom(ordered.len())];
        fields.extend(ordered);
        *values = Brace::List(fields);
        Ok(added)
    }
}

fn value_profile(items: &[Brace]) -> Result<Option<ProfileId>> {
    let mut stored = None;
    for item in items {
        let Some([record, adoption]) = item.as_list() else {
            bail!("invalid enumeration value envelope");
        };
        ensure!(
            adoption.as_atom() == Some("0"),
            "unadmitted enumeration value adoption state"
        );
        let fields = record
            .as_list()
            .context("invalid enumeration value record")?;
        let tag = fields.first().and_then(Brace::as_atom);
        let profile = ProfileId::ALL
            .iter()
            .copied()
            .find(|&profile| {
                let revision =
                    &ResolvedSchema::resolve_cached(ObjectKind::EnumValue, profile).revision;
                tag == Some(revision.revision_tag) && fields.len() == revision.arity
            })
            .context("unknown enumeration value revision or width")?;
        ensure!(
            stored.is_none_or(|previous| previous == profile),
            "mixed enumeration value revisions"
        );
        stored = Some(profile);
    }
    Ok(stored)
}

fn enum_value(item: &Brace, profile: ProfileId) -> Result<EnumValueIdentity<'_>> {
    let Some([record, _]) = item.as_list() else {
        bail!("invalid enumeration value envelope");
    };
    let header = match record.as_list() {
        Some([_, header]) => header,
        Some([_, header, color]) => {
            let Some([version, format, index, kind]) = color.as_list() else {
                bail!("invalid enumeration color envelope");
            };
            let Some([index]) = index.as_list() else {
                bail!("invalid enumeration color index");
            };
            let index = index.as_atom().and_then(|n| n.parse::<u32>().ok());
            // The semantic color codec also resolves web and palette codes.
            let valid = match (format.as_atom(), kind.as_atom(), index) {
                (Some("0"), Some("0"), Some(rgb)) => rgb <= 0xff_ffff,
                (Some("2"), Some("2"), Some(code)) => i32::try_from(code).is_ok(),
                (Some("4"), Some("4"), Some(0)) => true,
                (Some("4"), Some("5"), Some(code)) => u8::try_from(code).is_ok(),
                _ => false,
            };
            ensure!(
                version.as_atom() == Some("4") && valid,
                "invalid enumeration color framing"
            );
            header
        }
        _ => bail!("invalid enumeration value record"),
    };
    enum_header(header, profile)
}

/// The measured enumeration owner and values share the same metadata header
/// framing. Require the complete payload, including the reserved fields.
pub fn validate_initial_enumeration_header(header: &Brace, profile: ProfileId) -> Result<()> {
    enum_header(header, profile).map(|_| ())
}

fn enum_header(header: &Brace, profile: ProfileId) -> Result<EnumValueIdentity<'_>> {
    let Some(
        [
            version,
            identity,
            name,
            synonym,
            comment,
            zero,
            reserved,
            nil,
            tail,
            extra @ ..,
        ],
    ) = header.as_list()
    else {
        bail!("invalid enumeration metadata header");
    };
    let Some([identity_version, identity_kind, uuid]) = identity.as_list() else {
        bail!("invalid enumeration metadata identity envelope");
    };
    let valid_revision = match extra {
        [] => version.as_atom() == Some(MdHeaderRevision::V3.tag()),
        [manual, action] => {
            profile == ProfileId::V8_5_4
                && version.as_atom() == Some(MdHeaderRevision::V4.tag())
                && manual.as_atom() == Some("0")
                && action.as_atom() == Some(ActionOnConfigurationObjectMissing::Auto.brace_code())
        }
        _ => false,
    };
    ensure!(
        valid_revision
            && identity_version.as_atom() == Some("1")
            && identity_kind.as_atom() == Some("0")
            && zero.as_atom() == Some("0")
            && reserved.as_atom() == Some("0")
            && nil.as_atom() == Some(NIL_UUID)
            && tail.as_atom() == Some("0"),
        "unknown enumeration metadata header or reserved state"
    );
    let uuid = uuid.as_atom().context("enumeration value has no UUID")?;
    let name = name.as_str().context("enumeration value has no name")?;
    ensure!(
        ibcmd_1c_text::is_uuid_like_ascii(uuid.as_bytes())
            && !uuid.eq_ignore_ascii_case(NIL_UUID)
            && !name.is_empty()
            && comment.as_str().is_some(),
        "invalid enumeration value identity or header text"
    );
    let Some((declared, pairs)) = synonym.as_list().and_then(|items| items.split_first()) else {
        bail!("invalid enumeration value synonym");
    };
    ensure!(
        count(declared)?.checked_mul(2) == Some(pairs.len())
            && pairs.iter().all(|value| value.as_str().is_some()),
        "invalid enumeration value synonym framing"
    );
    Ok(EnumValueIdentity { uuid, name })
}

impl AttributeWrapper {
    fn validate_initial_item(self, item: &Brace) -> Result<()> {
        let Some([record, adoption]) = item.as_list() else {
            bail!("invalid attribute item envelope");
        };
        ensure!(count(adoption)? == 0, "unadmitted attribute adoption state");
        let record = record.as_list().context("attribute has no record")?;
        let (version, length, modern_tail) = match self {
            Self::Bare => (0, 2, false),
            Self::Plain(v) => (v, 5, false),
            Self::PlainModern(v) => (v, 7, true),
            Self::Hierarchical(v) | Self::Addressing(v) => (v, 6, false),
            Self::HierarchicalModern(v) => (v, 8, true),
            Self::TabularSection => (8, 5, false),
            _ => bail!("unadmitted first-publication attribute wrapper"),
        };
        ensure!(
            record.len() == length
                && record
                    .first()
                    .and_then(Brace::as_atom)
                    .and_then(|value| value.parse().ok())
                    == Some(version),
            "unknown attribute record envelope"
        );
        if modern_tail {
            let [zero, tail] = &record[length - 2..] else {
                unreachable!()
            };
            let Some([one, identity]) = tail.as_list() else {
                bail!("unknown modern attribute record tail");
            };
            ensure!(
                count(zero)? == 0 && count(one)? == 1 && identity.as_atom() == Some(NIL_UUID),
                "unadmitted modern attribute record tail"
            );
        }
        Ok(())
    }
}
