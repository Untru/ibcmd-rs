//! Owner layouts used for generated type name discovery. Revision tags
//! repeat across families, including several different layouts at tag 21.
use crate::{ObjectKind, ProducedTypeSpec, RevisionSpec, SlotAccounting};

pub struct Owner {
    pub kind: ObjectKind,
    pub revisions: &'static [RevisionSpec],
    pub types: &'static [ProducedTypeSpec],
}

macro_rules! owner {
    ($module:ident) => {
        owner!($module, crate::$module::OWNER_REVISIONS)
    };
    ($module:ident, $revisions:expr) => {
        Owner {
            kind: crate::$module::BASE.kind,
            revisions: $revisions,
            types: crate::$module::PRODUCED_TYPES,
        }
    };
}

pub const OWNERS: &[Owner] = &[
    owner!(accounting_register),
    owner!(accumulation_register),
    owner!(business_process),
    owner!(calculation_register),
    owner!(catalog),
    owner!(chart_of_accounts),
    owner!(chart_of_calculation_types),
    owner!(chart_of_characteristic_types),
    owner!(constant),
    owner!(data_processor),
    owner!(defined_type, &[crate::defined_type::BASE.revision]),
    owner!(document),
    owner!(enum_object),
    owner!(exchange_plan),
    owner!(information_register),
    owner!(queue),
    owner!(report),
    owner!(sequence),
    owner!(settings_storage, &[crate::settings_storage::BASE.revision]),
    owner!(task),
];

fn header_slot(slot: Option<&SlotAccounting>) -> bool {
    use SlotAccounting::{AttributeBody, Header, WrappedHeader};
    matches!(slot, Some(Header | WrappedHeader | AttributeBody))
}

impl Owner {
    /// Keep the established subset of categories used in reference lookup.
    pub fn indexes(&self, category: &str) -> bool {
        match self.kind {
            ObjectKind::Document => matches!(category, "Object" | "Ref" | "Manager"),
            ObjectKind::Enum => category == "Ref",
            ObjectKind::AccumulationRegister => category == "RecordSet",
            _ => true,
        }
    }

    fn slots(&self, tag: &str, arity: usize) -> Option<&'static [SlotAccounting]> {
        if self.kind == ObjectKind::ExchangePlan
            && let Some(slots) = crate::exchange_plan::identity_only_slots(tag, arity)
        {
            return Some(slots);
        }
        self.revisions
            .iter()
            .find(|r| r.revision_tag == tag && r.arity == arity)
            .map(|r| r.slots)
    }
}

pub type Layout = (&'static Owner, &'static [SlotAccounting]);

/// Exactly one revision must agree with the position of the owner's identity.
pub fn layout(tag: &str, arity: usize, header: usize) -> Option<Layout> {
    let mut candidates = OWNERS.iter().filter_map(|owner| {
        let slots = owner.slots(tag, arity)?;
        header_slot(slots.get(header)).then_some((owner, slots))
    });
    let found = candidates.next()?;
    candidates.next().is_none().then_some(found)
}

/// Name discovery also receives short projections. In a projection of
/// just Object and Ref the header takes the place of the Selection pair.
/// Counted rows require the full layout except for the existing Sequence
/// and Constant prefixes.
pub fn partial_layout(
    kind: &str,
    tag: &str,
    arity: usize,
    position: usize,
    short_root: bool,
) -> Option<Layout> {
    use ObjectKind::*;
    let owner = OWNERS.iter().find(|o| o.kind.xml_name() == kind)?;
    let revision = owner.revisions.iter().find(|r| r.revision_tag == tag)?;
    if arity >= revision.arity {
        return None;
    }
    let slots = revision.slots;
    let at_header = header_slot(slots.get(position));
    let allowed = match owner.kind {
        Sequence | Constant => at_header,
        InformationRegister | ChartOfCharacteristicTypes | BusinessProcess | Enum | Task => {
            short_root && at_header
        }
        Report => short_root && at_header && matches!(tag, "19" | "20"),
        Catalog | Document | ExchangePlan => {
            short_root
                && (at_header
                    || slots.get(position) == Some(&SlotAccounting::GeneratedTypeId("Selection")))
        }
        _ => false,
    };
    allowed.then_some((owner, slots))
}

/// A detached DataProcessor projection stores only the object type ID
/// inside the nested pair. Its revision and header are supplied separately.
pub fn detached_processor(
    kind: &str,
    root_tag: &str,
    code: u32,
    fields: &[&str],
) -> Option<Layout> {
    let revision = crate::data_processor::BASE.revision;
    let owner = OWNERS
        .iter()
        .find(|o| o.kind == ObjectKind::DataProcessor)?;
    (kind == owner.kind.xml_name()
        && root_tag == revision.revision_tag
        && root_tag.parse::<u32>().ok()? == code
        && matches!(fields, ["0", _]))
    .then_some((owner, revision.slots))
}
