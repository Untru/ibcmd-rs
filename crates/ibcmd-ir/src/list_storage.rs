//! Schema-bound list identities. Keep the original empty and versioned wrappers
//! even when the normal writer would choose a different canonical form.
use crate::ir::{IrObject, IrValue, RefResolver};
use crate::typed_value::resolve_name_or_raw_when;
use crate::wire::{as_i64, as_list, is_uuid};
use anyhow::{Result, bail};
use ibcmd_format_schema::{FieldId, ObjectKind, ValueKind, common_attribute};
use ibcmd_restructure::brace::{Brace, NIL_UUID};
use std::borrow::Cow;

/// Read physical identities before the descriptor name index exists.
pub struct StoredIds;

impl RefResolver for StoredIds {
    fn name_of(&self, _: &str) -> Option<&str> {
        None
    }
    fn uuid_of(&self, _: &str) -> Option<&str> {
        None
    }
    fn allow_raw_unresolved_refs(&self) -> bool {
        true
    }
    fn retain_reference_lists(&self) -> bool {
        true
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Wrapper {
    DesignTime { counted: bool },
    Compact { counted: bool },
    Wrapped,
    FunctionalOption,
    CommonAttribute(i64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredList {
    value: Box<IrValue>,
    wrapper: Wrapper,
}

pub(crate) fn supports(owner: ObjectKind, kind: ValueKind) -> bool {
    matches!(
        (owner, kind),
        (ObjectKind::Subsystem, ValueKind::DesignTimeRefList { .. })
            | (
                ObjectKind::FunctionalOptionsParameter,
                ValueKind::CompactDesignTimeRefList { .. }
            )
            | (
                ObjectKind::CommonAttribute,
                ValueKind::WrappedDesignTimeRef { .. } | ValueKind::CommonAttributeContent
            )
            | (
                ObjectKind::FunctionalOption,
                ValueKind::FunctionalOptionContent
            )
    )
}

pub(crate) fn retain(
    value: IrValue,
    node: &Brace,
    kind: ValueKind,
    label: &str,
) -> Result<IrValue> {
    let fields = as_list(node, label)?;
    let wrapper = match kind {
        ValueKind::DesignTimeRefList { .. } => Wrapper::DesignTime {
            counted: fields.len() > 1,
        },
        ValueKind::CompactDesignTimeRefList { .. } => Wrapper::Compact {
            counted: fields.len() > 1,
        },
        ValueKind::WrappedDesignTimeRef { .. } => Wrapper::Wrapped,
        ValueKind::FunctionalOptionContent => Wrapper::FunctionalOption,
        ValueKind::CommonAttributeContent => {
            let [version, ..] = fields else {
                bail!("{label}: missing content version")
            };
            Wrapper::CommonAttribute(as_i64(version, label)?)
        }
        _ => bail!("{label}: invalid list wrapper"),
    };
    let required = |id: &str| is_uuid(id) && id != NIL_UUID;
    let optional = |id: &str| id.is_empty() || required(id);
    let valid = match &value {
        IrValue::Ref(id) => optional(id),
        IrValue::RefList(ids) => ids.iter().all(|id| required(id)),
        IrValue::CommonAttributeContent(entries) => entries
            .iter()
            .all(|item| required(&item.metadata) && optional(&item.conditional_separation)),
        _ => false,
    };
    if !valid {
        bail!("{label}: invalid metadata identity");
    }
    Ok(IrValue::StoredList(StoredList {
        value: Box::new(value),
        wrapper,
    }))
}

impl StoredList {
    pub fn identities(&self) -> &IrValue {
        &self.value
    }

    pub(crate) fn restore_wrapper(
        &self,
        node: &mut Brace,
        kind: ValueKind,
        label: &str,
    ) -> Result<()> {
        match (&self.wrapper, kind) {
            (Wrapper::CommonAttribute(version), ValueKind::CommonAttributeContent) => {
                let Some(tag) = node.as_list_mut().and_then(|fields| fields.first_mut()) else {
                    bail!("{label}: missing content version");
                };
                *tag = Brace::num(*version);
            }
            (Wrapper::DesignTime { counted }, ValueKind::DesignTimeRefList { .. })
            | (Wrapper::Compact { counted }, ValueKind::CompactDesignTimeRefList { .. }) => {
                // The two encoders use different defaults for empty lists.
                if let Brace::List(fields) = node {
                    match (*counted, fields.len()) {
                        (true, 1) => fields.push(Brace::num(0)),
                        (false, 2) => fields.truncate(1),
                        _ => {}
                    }
                }
            }
            (Wrapper::Wrapped, ValueKind::WrappedDesignTimeRef { .. })
            | (Wrapper::FunctionalOption, ValueKind::FunctionalOptionContent) => {}
            _ => bail!("{label}: incompatible stored list wrapper"),
        }
        Ok(())
    }

    pub(crate) fn project(&self, field: FieldId, resolver: &dyn RefResolver) -> Result<IrValue> {
        // `Subsystem.Content` keeps the identity of an object the configuration
        // no longer has; an absent `CommonAttribute.Content` entry is dropped.
        // Every other retained list keeps the database reference policy.
        let subsystem_content = field == ibcmd_format_schema::subsystem::F_CONTENT;
        // A nil identity names nothing and is never "absent".
        let absent = |id: &str| !id.is_empty() && id != NIL_UUID && resolver.absent_object(id);
        let name = |id: &str| -> Result<String> {
            if id.is_empty() {
                return Ok(String::new());
            }
            let raw_allowed = subsystem_content && absent(id);
            let name = resolve_name_or_raw_when(id, resolver, raw_allowed)?;
            if matches!(
                field,
                common_attribute::F_DATA_SEPARATION_USE | common_attribute::F_DATA_SEPARATION_VALUE
            ) && !is_uuid(&name)
                && name.split_once('.').map(|(kind, _)| kind)
                    != Some(ibcmd_schema::common_attribute::SessionParameterLayout::KIND)
            {
                bail!("{}: expected SessionParameter, got {name}", field.0);
            }
            Ok(name)
        };
        let mut value = self.identities().clone();
        match &mut value {
            IrValue::Ref(id) => *id = name(id)?,
            IrValue::RefList(ids) => {
                for id in ids {
                    *id = name(id)?;
                }
            }
            IrValue::CommonAttributeContent(entries) => {
                // The platform drops an entry whose metadata object is absent
                // and keeps every other one, so only the metadata decides.
                entries.retain(|entry| !absent(&entry.metadata));
                for entry in entries.iter_mut() {
                    entry.metadata = name(&entry.metadata)?;
                    entry.conditional_separation = name(&entry.conditional_separation)?;
                }
            }
            _ => unreachable!("only reference fields are retained"),
        }
        Ok(value)
    }
}

pub(crate) fn child_names<'a>(
    object: &'a IrObject,
    resolver: &dyn RefResolver,
) -> Result<Cow<'a, [String]>> {
    if object.kind == ObjectKind::Subsystem
        && object.child_names.is_empty()
        && !object.child_uuids.is_empty()
    {
        return crate::brace_codec::subsystem_child_names(object, resolver).map(Cow::Owned);
    }
    Ok(Cow::Borrowed(&object.child_names))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::CommonAttributeContentItemIr;

    const KEPT: &str = "11111111-1111-4111-8111-111111111111";
    const GONE: &str = "22222222-2222-4222-8222-222222222222";

    /// An index that knows `KEPT` and proves `GONE` absent.
    struct Absent;

    impl RefResolver for Absent {
        fn name_of(&self, uuid: &str) -> Option<&str> {
            (uuid == KEPT).then_some("Catalog.Kept")
        }
        fn uuid_of(&self, _: &str) -> Option<&str> {
            None
        }
        fn absent_object(&self, uuid: &str) -> bool {
            uuid == GONE
        }
    }

    fn content(entries: Vec<CommonAttributeContentItemIr>) -> StoredList {
        StoredList {
            value: Box::new(IrValue::CommonAttributeContent(entries)),
            wrapper: Wrapper::CommonAttribute(0),
        }
    }

    fn item(metadata: &str) -> CommonAttributeContentItemIr {
        CommonAttributeContentItemIr {
            metadata: metadata.to_owned(),
            use_mode: "Use".to_owned(),
            conditional_separation: String::new(),
        }
    }

    /// The platform drops an entry whose metadata object is absent and keeps
    /// every other one; the entry's own conditional separation is not read
    /// then. A kept entry whose separation is absent still refuses (#1646).
    #[test]
    fn common_attribute_content_drops_an_absent_entry() -> Result<()> {
        let projected =
            content(vec![item(KEPT), item(GONE)]).project(common_attribute::F_CONTENT, &Absent)?;
        let IrValue::CommonAttributeContent(entries) = projected else {
            bail!("expected the content list, got {projected:?}");
        };
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].metadata, "Catalog.Kept");

        let mut separated = item(KEPT);
        separated.conditional_separation = GONE.to_owned();
        let error = content(vec![separated])
            .project(common_attribute::F_CONTENT, &Absent)
            .unwrap_err();
        assert!(error.to_string().contains(GONE), "{error}");
        Ok(())
    }
}
