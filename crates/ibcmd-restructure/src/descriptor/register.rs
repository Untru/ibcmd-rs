//! Native information-register descriptor collections shared by the apply planners.

use crate::brace::Brace;

pub const RESOURCES: &str = "13134202-f60b-11d5-a3c7-0050bae0a776";
pub const DIMENSIONS: &str = "13134203-f60b-11d5-a3c7-0050bae0a776";
pub const ATTRIBUTES: &str = "a2207540-1400-11d6-a3c7-0050bae0a776";
const FORMS: &str = "13134204-f60b-11d5-a3c7-0050bae0a776";
const TEMPLATES: &str = "3daea016-69b7-4ed4-9453-127911372fe6";
const COMMANDS: &str = "b44ba719-945c-445c-8aab-1088fa4df16e";

const OWNER_HEADER: usize = 15;
const PERIODICITY: usize = 18;
const WRITE_MODE: usize = 19;
const MAIN_FILTER_ON_PERIOD: usize = 23;
const TOTALS_SLICE_LAST: usize = 34;
const TOTALS_SLICE_FIRST: usize = 35;
const DATA_HISTORY: usize = 36;
const UPDATE_HISTORY_ON_WRITE: usize = 37;
const PROCESS_HISTORY_ON_WRITE: usize = 38;

pub struct InformationRegister<'a> {
    owner: &'a [Brace],
    pub resources: &'a [Brace],
    pub dimensions: &'a [Brace],
    pub attributes: &'a [Brace],
}

fn collection<'a>(item: &'a Brace, class: &str) -> Option<&'a [Brace]> {
    let [id, count, items @ ..] = item.as_list()? else {
        return None;
    };
    (id.as_atom() == Some(class) && count.as_atom()?.parse().ok() == Some(items.len()))
        .then_some(items)
}

impl<'a> InformationRegister<'a> {
    pub fn parse(row: &'a Brace) -> Option<Self> {
        let [
            revision,
            owner,
            collection_count,
            resources,
            dimensions,
            forms,
            templates,
            attributes,
            commands,
        ] = row.as_list()?
        else {
            return None;
        };
        let owner = owner.as_list()?;
        if revision.as_atom() != Some("1")
            || collection_count.as_atom() != Some("6")
            || owner.len() != 39
            || owner[0].as_atom() != Some("33")
        {
            return None;
        }
        collection(forms, FORMS)?;
        collection(templates, TEMPLATES)?;
        collection(commands, COMMANDS)?;
        Some(Self {
            owner,
            resources: collection(resources, RESOURCES)?,
            dimensions: collection(dimensions, DIMENSIONS)?,
            attributes: collection(attributes, ATTRIBUTES)?,
        })
    }

    pub fn owner_header(&self) -> Option<&'a Brace> {
        self.owner[OWNER_HEADER].at(&[1])
    }

    /// Presentation translations do not change the native register owner layout.
    pub fn same_owner_layout(&self, other: &Self) -> bool {
        self.owner
            .iter()
            .zip(other.owner)
            .enumerate()
            .all(|(index, (old, new))| {
                match index {
                    OWNER_HEADER => {
                        old.at(&[0]) == new.at(&[0])
                            && match (self.owner_header(), other.owner_header()) {
                                (Some(old), Some(new)) => same_member_header(old, new),
                                _ => false,
                            }
                    }
                    29..=33 => true, // Record/list presentations and explanation.
                    _ => old == new,
                }
            })
    }

    pub fn independent_mode(&self) -> bool {
        [PERIODICITY, WRITE_MODE]
            .into_iter()
            .all(|slot| self.owner[slot].as_atom() == Some("0"))
    }

    pub fn simple_independent(&self) -> bool {
        self.independent_mode()
            && [
                MAIN_FILTER_ON_PERIOD,
                TOTALS_SLICE_LAST,
                TOTALS_SLICE_FIRST,
                DATA_HISTORY,
                UPDATE_HISTORY_ON_WRITE,
                PROCESS_HISTORY_ON_WRITE,
            ]
            .into_iter()
            .all(|slot| self.owner[slot].as_atom() == Some("0"))
    }
}

pub fn member_header(item: &Brace) -> Option<&Brace> {
    let body = item.at(&[0, 1])?;
    (body.at(&[0])?.as_atom() == Some("27") && body.at(&[1, 0])?.as_atom() == Some("2"))
        .then_some(body.at(&[1, 1])?)
}

fn same_member_header(old: &Brace, new: &Brace) -> bool {
    let (Some(old), Some(new)) = (old.as_list(), new.as_list()) else {
        return false;
    };
    old.len() == new.len()
        && old.iter().zip(new).enumerate().all(|(index, (old, new))| {
            matches!(index, 3 | 4) || old == new // Synonym and comment.
        })
}

/// The complete native member wrapper and type must stay the same, apart
/// from the synonym and comment of the already identified member.
pub fn same_member_layout(old: &Brace, new: &Brace) -> bool {
    fn equivalent(old: &Brace, new: &Brace, path: &[usize]) -> bool {
        let Some((&slot, rest)) = path.split_first() else {
            return same_member_header(old, new);
        };
        let (Some(old), Some(new)) = (old.as_list(), new.as_list()) else {
            return false;
        };
        slot < old.len()
            && old.len() == new.len()
            && old.iter().zip(new).enumerate().all(|(index, (old, new))| {
                if index == slot {
                    equivalent(old, new, rest)
                } else {
                    old == new
                }
            })
    }
    equivalent(old, new, &[0, 1, 1, 1])
}

/// The measured modern wrapper of an ordinary, unindexed resource.
pub fn simple_new_resource(item: &Brace) -> bool {
    let Some([record, flag]) = item.as_list() else {
        return false;
    };
    let Some(
        [
            revision,
            _,
            indexing,
            search,
            history,
            storage,
            storage_tail,
        ],
    ) = record.as_list()
    else {
        return false;
    };
    revision.as_atom() == Some("8")
        && [flag, indexing, search, history, storage]
            .iter()
            .all(|slot| slot.as_atom() == Some("0"))
        && storage_tail.as_list().is_some_and(|items| {
            matches!(items, [flag, id]
            if flag.as_atom() == Some("1") && id.as_atom() == Some(crate::brace::NIL_UUID))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brace::parse_row;

    fn resource(synonym: &str, indexing: u8) -> Brace {
        parse_row(
            format!(
                r#"{{{{8,{{27,{{2,{{3,{{1,0,00000000-0000-0000-0000-000000000011}},"Attempts",{{1,"en","{synonym}"}},"",0,0,0,0}},{{"Pattern",{{"N",15,0,0}}}}}}}},{indexing},0,0,0,{{1,{}}}}},0}}"#,
                crate::brace::NIL_UUID
            )
            .as_bytes(),
        )
        .unwrap()
    }

    #[test]
    fn translated_members_match_but_storage_changes_do_not() {
        let before = resource("Attempts", 0);
        let translated = resource("Attempt count", 0);
        let indexed = resource("Attempts", 1);
        assert!(same_member_layout(&before, &translated));
        assert!(!same_member_layout(&before, &indexed));
        assert!(simple_new_resource(&translated));
        assert!(!simple_new_resource(&indexed));
    }
}
