//! Schema-bound list identities. Keep the original empty and versioned wrappers
//! even when the normal writer would choose a different canonical form.
use crate::ir::{IrObject, IrValue, RefResolver};
use crate::typed_value::{content_target, resolve_name_or_raw};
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
        let name = |id: &str| -> Result<String> {
            if id.is_empty() {
                return Ok(String::new());
            }
            let name = resolve_name_or_raw(id, resolver)?;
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
        match self.identities() {
            IrValue::Ref(id) => Ok(IrValue::Ref(name(id)?)),
            IrValue::RefList(ids) => {
                let mut projected = Vec::with_capacity(ids.len());
                for id in ids {
                    if field == ibcmd_format_schema::subsystem::F_CONTENT {
                        projected.push(subsystem_member(id, resolver, None)?);
                    } else if self.wrapper == Wrapper::FunctionalOption {
                        if let Some(target) = content_target(id, resolver)? {
                            projected.push(target);
                        }
                    } else {
                        projected.push(name(id)?);
                    }
                }
                Ok(IrValue::RefList(projected))
            }
            IrValue::CommonAttributeContent(entries) => {
                let mut projected = Vec::with_capacity(entries.len());
                for entry in entries {
                    if let Some(metadata) = content_target(&entry.metadata, resolver)? {
                        projected.push(crate::ir::CommonAttributeContentItemIr {
                            metadata,
                            use_mode: entry.use_mode.clone(),
                            conditional_separation: name(&entry.conditional_separation)?,
                        });
                    }
                }
                Ok(IrValue::CommonAttributeContent(projected))
            }
            _ => unreachable!("only reference fields are retained"),
        }
    }
}

/// Direct inspection and retained lists have different historical defaults.
/// A full export applies the same inventory check to both.
pub(crate) fn subsystem_member(
    uuid: &str,
    resolver: &dyn RefResolver,
    direct_label: Option<&str>,
) -> Result<String> {
    if let Some(name) = resolver.name_of(uuid) {
        return Ok(name.to_owned());
    }
    match resolver.absent_object(uuid) {
        Some(true) if is_uuid(uuid) && uuid != NIL_UUID => Ok(uuid.to_owned()),
        None => match direct_label {
            Some(_) if resolver.allow_raw_unresolved_refs() => Ok(uuid.to_owned()),
            Some(label) => bail!("{label}: unresolved object uuid `{uuid}`"),
            None if resolver.allow_raw_unresolved_db_refs() => Ok(uuid.to_owned()),
            None => bail!("no name for uuid {uuid}"),
        },
        _ => bail!("no name for uuid {uuid}{}", resolver.name_pass_diagnostic()),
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
        fn absent_object(&self, uuid: &str) -> Option<bool> {
            Some(uuid == GONE)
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
    /// then. A kept entry preserves its absent separation by UUID.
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
        let projected = content(vec![separated]).project(common_attribute::F_CONTENT, &Absent)?;
        let IrValue::CommonAttributeContent(entries) = projected else {
            bail!("expected the content list");
        };
        assert_eq!(entries.first().unwrap().conditional_separation, GONE);
        Ok(())
    }
}
