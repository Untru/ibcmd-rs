//! The ordinary value table of a retained nonperiodic independent register.

use std::collections::BTreeSet;

use anyhow::{Context, Result, bail, ensure};
use ibcmd_metadata_model::metadata_model::{export::object_names, xml_names::is_ncname};
use ibcmd_restructure::{
    brace::{Brace, NIL_UUID},
    descriptor::TEMPLATES,
    names::ATTRIBUTE_FIELD_KIND,
    schema::{
        self, FieldEntry, InformationRegisterRelations, TypeEntry, information_register_layout as l,
    },
};

use crate::{
    restructure::{
        catalog::{AttributeFacts, attribute_body, md_base, md_synonyms},
        entry::verify_index_key,
        names::DbNames,
    },
    si::{self, NewRecord},
};
use l::MemberKind;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetainedInformationRegister {
    pub uuid: String,
    pub name: String,
    pub dimensions: Vec<AttributeFacts>,
    pub resources: Vec<AttributeFacts>,
    pub attributes: Vec<AttributeFacts>,
    synonyms: Vec<(String, String)>,
    flags: (u8, u8),
    shape: Brace,
    attribute_records: Vec<Brace>,
}

fn member(kind: MemberKind, item: &Brace) -> Result<AttributeFacts> {
    let Some([record, trailer]) = item.as_list() else {
        bail!("register member envelope differs");
    };
    ensure!(trailer == &Brace::num(0), "register member trailer differs");
    let record = record.as_list().context("register member record")?;
    let flag = |value: &Brace| value == &Brace::num(0) || value == &Brace::num(1);
    let (body, indexing) = match kind {
        MemberKind::Dimension => {
            let (old, modern) = l::DIMENSION_REVISIONS;
            match record {
                [
                    version,
                    body,
                    master,
                    deny_incomplete,
                    indexing,
                    main_filter,
                    search,
                    history,
                ] if version == &Brace::num(old)
                    && master == &Brace::num(0)
                    && [deny_incomplete, main_filter, search, history]
                        .into_iter()
                        .all(flag) =>
                {
                    (body, indexing)
                }
                [
                    version,
                    body,
                    master,
                    deny_incomplete,
                    indexing,
                    main_filter,
                    search,
                    history,
                    reduction,
                ] if version == &Brace::num(modern)
                    && master == &Brace::num(0)
                    && [deny_incomplete, main_filter, search, history, reduction]
                        .into_iter()
                        .all(flag) =>
                {
                    (body, indexing)
                }
                _ => bail!("register dimension has unrepresented Master or wrapper state"),
            }
        }
        kind => {
            let (old, modern) = if kind == MemberKind::Resource {
                l::RESOURCE_REVISIONS
            } else {
                l::ATTRIBUTE_REVISIONS
            };
            match record {
                [version, body, indexing, search, history]
                    if version == &Brace::num(old) && [search, history].into_iter().all(flag) =>
                {
                    (body, indexing)
                }
                [version, body, indexing, search, history, location, nil]
                    if version == &Brace::num(modern)
                        && [search, history, location].into_iter().all(flag)
                        && nil == &Brace::List(vec![Brace::num(1), Brace::uuid(NIL_UUID)]) =>
                {
                    (body, indexing)
                }
                _ => bail!("register value member has an unrepresented storage wrapper"),
            }
        }
    };
    ensure!(
        indexing == &Brace::num(0),
        "register member has an unrepresented index"
    );
    let mut facts = attribute_body(body)?;
    ensure!(
        is_ncname(&facts.name),
        "register member name is not an XML NCName"
    );
    facts.indexing = Some(0);
    Ok(facts)
}

impl RetainedInformationRegister {
    pub fn parse(row: &Brace) -> Result<Self> {
        let Some([version, owner, count, groups @ ..]) = row.as_list() else {
            bail!("register descriptor envelope differs");
        };
        let classes = [
            l::RESOURCE_CLASS,
            l::DIMENSION_CLASS,
            l::FORM_CLASS,
            TEMPLATES,
            l::ATTRIBUTE_CLASS,
            l::COMMAND_CLASS,
        ];
        ensure!(
            version == &Brace::num(1)
                && count == &Brace::atom(classes.len())
                && groups.len() == classes.len(),
            "register owner collection census differs"
        );
        let record = owner.as_list().context("register owner record")?;
        ensure!(
            record.len() == l::OWNER_WIDTH
                && record.first() == Some(&Brace::num(l::OWNER_REVISION)),
            "register owner record revision or width differs"
        );
        for slot in [
            l::PERIODICITY_SLOT,
            l::WRITE_MODE_SLOT,
            l::DATA_HISTORY_SLOT,
            l::ENABLE_TOTALS_SLICE_FIRST_SLOT,
            l::ENABLE_TOTALS_SLICE_LAST_SLOT,
        ] {
            ensure!(
                record[slot] == Brace::num(0),
                "register requires independent nonperiodic storage without history or totals"
            );
        }
        ensure!(
            l::FORM_REFERENCE_SLOTS
                .iter()
                .all(|&slot| record[slot].as_atom() == Some(NIL_UUID)),
            "register has unrepresented Form reference"
        );
        let flag = |slot: usize| -> Result<u8> {
            if record[slot] == Brace::num(0) {
                Ok(0)
            } else if record[slot] == Brace::num(1) {
                Ok(1)
            } else {
                bail!("register owner flag differs")
            }
        };
        let Some([header_tag, base]) = record[l::HEADER_SLOT].as_list() else {
            bail!("register header envelope differs");
        };
        ensure!(
            header_tag == &Brace::num(0),
            "register header wrapper differs"
        );
        let (uuid, name) = md_base(base)?;
        ensure!(is_ncname(&name), "register name is not an XML NCName");
        let mut result = Self {
            uuid,
            name,
            dimensions: Vec::new(),
            resources: Vec::new(),
            attributes: Vec::new(),
            synonyms: md_synonyms(base),
            flags: (
                flag(l::INCLUDE_HELP_SLOT)?,
                flag(l::USE_STANDARD_COMMANDS_SLOT)?,
            ),
            shape: row.clone(),
            attribute_records: Vec::new(),
        };
        let mut identifiers = BTreeSet::from([result.uuid.clone()]);
        let mut names = BTreeSet::new();
        for (class, group) in classes.into_iter().zip(groups) {
            let Some([actual, count, items @ ..]) = group.as_list() else {
                bail!("register member collection differs");
            };
            ensure!(
                actual.as_atom() == Some(class) && count == &Brace::atom(items.len()),
                "register member class or count differs"
            );
            let kind = match class {
                l::DIMENSION_CLASS => MemberKind::Dimension,
                l::RESOURCE_CLASS => MemberKind::Resource,
                l::ATTRIBUTE_CLASS => MemberKind::Attribute,
                _ => {
                    ensure!(
                        items.is_empty(),
                        "register has a separate unrepresented member collection"
                    );
                    continue;
                }
            };
            for item in items {
                let facts = member(kind, item)?;
                ensure!(
                    identifiers.insert(facts.uuid.clone())
                        && names.insert(facts.name.to_lowercase()),
                    "register has duplicate member identity or name"
                );
                match kind {
                    MemberKind::Dimension => result.dimensions.push(facts),
                    MemberKind::Resource => result.resources.push(facts),
                    MemberKind::Attribute => {
                        result.attributes.push(facts);
                        result.attribute_records.push(item.clone());
                    }
                }
            }
        }
        ensure!(
            !result.dimensions.is_empty(),
            "register has no represented dimension key"
        );
        let declared = object_names(l::KIND, row)?;
        let members = result
            .members()
            .map(|(kind, member)| {
                (
                    format!("{}.{}.{}.{}", l::KIND, result.name, kind.xml(), member.name),
                    member.uuid.clone(),
                )
            })
            .collect::<BTreeSet<_>>();
        ensure!(
            declared.uuid == result.uuid
                && declared.full_name == format!("{}.{}", l::KIND, result.name)
                && declared.children.len() == members.len()
                && declared.children.into_iter().collect::<BTreeSet<_>>() == members,
            "register member ownership differs from declared descriptor"
        );
        let attributes = result
            .shape
            .as_list_mut()
            .context("register shape")?
            .iter_mut()
            .find_map(|node| {
                let items = node.as_list_mut()?;
                (items.first().and_then(Brace::as_atom) == Some(l::ATTRIBUTE_CLASS))
                    .then_some(items)
            })
            .context("register own Attribute collection missing")?;
        attributes.truncate(2);
        attributes[1] = Brace::num(0);
        Ok(result)
    }

    pub fn check_attribute_membership(&self, after: &Self) -> Result<()> {
        ensure!(
            self.shape == after.shape,
            "register changed dimension/resource or unrelated descriptor state"
        );
        let old = self
            .attributes
            .iter()
            .map(|a| &a.uuid)
            .collect::<BTreeSet<_>>();
        let new = after
            .attributes
            .iter()
            .map(|a| &a.uuid)
            .collect::<BTreeSet<_>>();
        ensure!(
            old != new,
            "register has no own Attribute membership change"
        );
        ensure!(
            self.attributes
                .iter()
                .zip(&self.attribute_records)
                .filter(|(a, _)| new.contains(&a.uuid))
                .map(|(_, record)| record)
                .eq(after
                    .attributes
                    .iter()
                    .zip(&after.attribute_records)
                    .filter(|(a, _)| old.contains(&a.uuid))
                    .map(|(_, record)| record)),
            "register surviving attributes changed or moved"
        );
        Ok(())
    }

    pub(crate) fn members(&self) -> impl Iterator<Item = (MemberKind, &AttributeFacts)> {
        self.dimensions
            .iter()
            .map(|a| (MemberKind::Dimension, a))
            .chain(self.resources.iter().map(|a| (MemberKind::Resource, a)))
            .chain(self.attributes.iter().map(|a| (MemberKind::Attribute, a)))
    }

    pub(crate) fn allocation(names: &DbNames, id: &str, kind: &str) -> Result<u64> {
        let bindings = names.entries_of(id).collect::<Vec<_>>();
        let [entry] = bindings.as_slice() else {
            bail!("register allocation is absent or ambiguous: {id}");
        };
        ensure!(
            entry.kind == kind
                && entry.number > 0
                && entry.number <= names.max
                && names
                    .entries
                    .iter()
                    .filter(|other| other.number == entry.number)
                    .count()
                    == 1,
            "register allocation kind or number differs: {id}"
        );
        Ok(entry.number)
    }

    pub(crate) fn entry(
        &self,
        names: &DbNames,
        types: impl Fn(&AttributeFacts) -> Result<Vec<TypeEntry>>,
    ) -> Result<Brace> {
        let mut dimensions = Vec::new();
        let mut values = Vec::new();
        for (kind, member) in self.members() {
            let number = Self::allocation(names, &member.uuid, ATTRIBUTE_FIELD_KIND)?;
            let field = FieldEntry::new(
                &format!("{ATTRIBUTE_FIELD_KIND}{number}"),
                false,
                types(member)?,
            );
            if kind == MemberKind::Dimension {
                verify_index_key(&field, &member.name, "information register dimension")?;
                dimensions.push(field);
            } else {
                values.push(field);
            }
        }
        let numbers = InformationRegisterRelations {
            main: Self::allocation(names, &self.uuid, l::TABLE_KIND)?,
            options: None,
            last: None,
            first: None,
        };
        let mut entries =
            schema::information_register_entries(&numbers, false, None, &dimensions, &values)?;
        ensure!(
            entries.len() == 1,
            "register typed projection contains a companion relation"
        );
        Ok(entries.remove(0))
    }

    /// Registry group order differs from physical field order. Compare all
    /// member records, including retained siblings, not just the deletion.
    pub(crate) fn require_registry(&self, text: &[u8], configuration: &str) -> Result<()> {
        let main = si::parse(text)?;
        let at = main
            .index_of(&self.uuid)
            .context("register registry owner absent")?;
        let check = |at: usize,
                     id: &str,
                     parent: &str,
                     class: &str,
                     name: &str,
                     synonyms: &[(String, String)],
                     flags|
         -> Result<()> {
            let kind = main
                .kind_of_class(class)
                .context("register registry class absent")?;
            let record = &main.records[at];
            let expected = NewRecord {
                uuid: id.into(),
                parent: parent.into(),
                kind,
                name: name.into(),
                synonyms: synonyms.to_vec(),
                flags,
            };
            ensure!(
                &text[record.start..record.end] == expected.render(main.eol).as_bytes(),
                "register registry record differs: {name}"
            );
            Ok(())
        };
        check(
            at,
            &self.uuid,
            configuration,
            l::CLASS,
            &self.name,
            &self.synonyms,
            self.flags,
        )?;
        let children = main.children(at);
        let members = l::REGISTRY_MEMBER_ORDER
            .iter()
            .flat_map(|kind| {
                self.members()
                    .filter(move |(member_kind, _)| member_kind == kind)
            })
            .collect::<Vec<_>>();
        ensure!(
            children.len() == members.len(),
            "register registry member census differs"
        );
        for (at, (kind, member)) in children.into_iter().zip(members) {
            ensure!(
                main.subtree_end(at) == at + 1,
                "register registry member is not a leaf"
            );
            check(
                at,
                &member.uuid,
                &self.uuid,
                kind.class(),
                &member.name,
                &member.synonyms,
                (0, 0),
            )?;
        }
        Ok(())
    }
}
