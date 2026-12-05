//! First-publication ExchangePlan descriptor and native current-node seed.

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    brace::{Brace, parse_row_strict, serialize_row},
    export::{ExportContext, decode_object, object_names},
    xml_names::is_ncname,
};
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    descriptor::validate_complete_member_collections,
    initial::{InitialDateTime, InitialRelation, exchange_node_records},
    service_cache::{EXCHANGE_PLAN_KIND, TYPE_SET_ORDER},
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

use crate::restructure::caches::{
    facts::ObjectFacts,
    members::Members,
    plan::reference_type_slots,
    slots::{RecordMap, owner_record},
};

pub(super) const KIND: &str = EXCHANGE_PLAN_KIND;
pub(super) const NODE_KIND: &str = ibcmd_restructure::names::EXCHANGE_NODE_KIND;
pub(super) const DISTRIBUTED_REGISTER_KIND: &str =
    ibcmd_restructure::names::CONFIG_CHANGE_REGISTER_KIND;
/// Native ExchangePlan content row suffix (Ext/Content.xml), independent of
/// object and manager module routes.
pub(super) const CONTENT_SUFFIX: &str = "1";

pub(super) struct ExchangePlan {
    pub facts: ObjectFacts,
    pub members: Members,
    /// Both halves of every generated pair, including nested sections.
    pub generated_identities: std::collections::BTreeSet<Uuid>,
    pub this_node: Uuid,
    pub distributed: bool,
    pub content: Vec<(String, u8)>,
    code_length: u32,
    description_length: u32,
    code_variable: bool,
}

/// Check counted descriptor envelopes and the unsupported reference list
/// before any permissive export/name-index reader can consume them.
pub(super) fn validate_wire(tree: &Brace) -> Result<()> {
    validate_complete_member_collections(KIND, tree)?;
    let (record, tag) = owner_record(tree)?;
    let map = RecordMap::new(KIND, tag)?;
    ensure!(
        map.slot(record, "BasedOn")? == &Brace::List(vec![Brace::num(0), Brace::num(0)]),
        "unmeasured or malformed exchange plan BasedOn service consequences"
    );
    Ok(())
}

pub(super) fn is_distributed(facts: &ObjectFacts) -> Result<bool> {
    match facts.number("DistributedInfoBase")? {
        0 => Ok(false),
        1 => Ok(true),
        _ => anyhow::bail!("invalid DistributedInfoBase flag"),
    }
}

/// Ordinary ExchangePlans allocate Node relations even when there are no
/// configuration change registrations. A complete descriptor census is
/// required before a separate registry/cache transition may preserve them.
pub(super) fn registration_free_nodes(
    graph: &super::closed_descriptors::Graph,
    stored: &BTreeMap<String, &Vec<u8>>,
) -> Result<Option<BTreeSet<String>>> {
    let mut nodes = BTreeSet::new();
    let mut distributed = false;
    for (_, ids) in graph.facts.children.iter().filter(|(kind, _)| kind == KIND) {
        for id in ids {
            let tree = graph.exact_descriptor(stored, KIND, id)?;
            let facts = ObjectFacts::parse(KIND, &tree)?;
            ensure!(
                facts.uuid == *id && nodes.insert(id.clone()),
                "exchange plan identity census differs"
            );
            distributed |= is_distributed(&facts)?;
        }
    }
    Ok((!distributed).then_some(nodes))
}

/// Identity of a retained ExchangePlan whose registration relations are
/// derived from its own measured descriptor, not guessed from table names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegistrationOwner {
    pub this_node: Uuid,
    pub distributed: bool,
}

/// Both generations must carry precisely the same ExchangePlan ownership
/// and raw descriptor AST. Registration of a changing plan itself is a
/// different schema/runtime transition.
pub fn retained_registration_owners(
    active: &BTreeMap<String, Vec<u8>>,
    effective: &BTreeMap<String, Vec<u8>>,
    profile: super::BootstrapProfile,
) -> Result<BTreeMap<String, RegistrationOwner>> {
    retained_registration_owners_checked(active, effective, profile, false)
}

/// The structural consumer may change own field membership of an ordinary node; the
/// complete owner/registration identity and all other descriptor collections
/// still have to be exact. Other publication paths keep the strict proof.
pub fn retained_structural_registration_owners(
    active: &BTreeMap<String, Vec<u8>>,
    effective: &BTreeMap<String, Vec<u8>>,
    profile: super::BootstrapProfile,
) -> Result<BTreeMap<String, RegistrationOwner>> {
    retained_registration_owners_checked(active, effective, profile, true)
}

fn retained_registration_owners_checked(
    active: &BTreeMap<String, Vec<u8>>,
    effective: &BTreeMap<String, Vec<u8>>,
    profile: super::BootstrapProfile,
    own_attributes: bool,
) -> Result<BTreeMap<String, RegistrationOwner>> {
    let read = |packed: &BTreeMap<String, Vec<u8>>| {
        let graph = super::closed_descriptors::Graph::bind(packed, profile)?;
        let rows = super::normalized("exchange registration descriptor census", packed)?;
        let mut result = BTreeMap::new();
        let mut exact = BTreeMap::new();
        let mut own_nodes = BTreeSet::new();
        for (_, ids) in graph.facts.children.iter().filter(|(kind, _)| kind == KIND) {
            for id in ids {
                let tree = graph.exact_descriptor(&rows, KIND, id)?;
                let facts = ObjectFacts::parse(KIND, &tree)?;
                let this_node = Uuid::parse_str(
                    facts
                        .slot("ThisNode")?
                        .as_atom()
                        .context("missing ExchangePlan ThisNode identity")?,
                )?;
                ensure!(
                    facts.uuid == *id && !this_node.is_nil() && own_nodes.insert(this_node),
                    "invalid or aliased ExchangePlan registration identity"
                );
                let owner = RegistrationOwner {
                    this_node,
                    distributed: is_distributed(&facts)?,
                };
                ensure!(
                    result.insert(id.clone(), owner).is_none(),
                    "duplicate ExchangePlan registration owner"
                );
                exact.insert(id.clone(), tree);
            }
        }
        Ok::<_, anyhow::Error>((result, exact))
    };
    let (old, old_raw) = read(active)?;
    let (new, new_raw) = read(effective)?;
    ensure!(
        old == new,
        "retained ExchangePlan registration owners changed"
    );
    if own_attributes {
        for (id, prior) in &old_raw {
            let after = new_raw
                .get(id)
                .context("retained ExchangePlan owner absent")?;
            if prior != after {
                crate::restructure::object::retained_exchange_attribute_membership(prior, after)?;
            }
        }
    } else {
        ensure!(
            old_raw == new_raw,
            "retained ExchangePlan registration owners changed"
        );
    }
    Ok(old)
}

pub(super) fn decode(
    blob: &[u8],
    content: Option<&[u8]>,
    context: &ExportContext,
    templates: &super::resources::PhysicalTemplates,
    owned: &super::owned_forms::InitialOwnedForms,
) -> Result<ExchangePlan> {
    let tree = parse_row_strict(&inflate_complete_row(blob)?)?;
    validate_wire(&tree)?;
    decode_object(KIND, &tree, context)?;
    let facts = ObjectFacts::parse(KIND, &tree)?;
    let mut members = Members::parse(KIND, &tree)?;
    templates.account_for_members(KIND, &facts.uuid, &tree, &mut members)?;
    owned.account_for_members(KIND, &facts.uuid, &tree, &mut members)?;
    ensure!(
        members.others.is_empty(),
        "initial exchange plan owned descriptors require their service contract"
    );
    let slots = reference_type_slots(&facts)?;
    ensure!(
        slots.len() == 5
            && slots
                .iter()
                .enumerate()
                .all(|(index, slot)| usize::try_from(slot.index).ok() == Some(index)),
        "exchange plan generated types differ from measured descriptor layout"
    );
    // The schema-owned name reader includes both generated pairs of every
    // tabular section, unlike the owner-only facts. A same-owner alias is
    // not a distinct type even when the global owner map sees one owner.
    let names = object_names(KIND, &tree)?;
    ensure!(
        members
            .sections
            .len()
            .checked_mul(2)
            .and_then(|count| count.checked_add(slots.len()))
            == Some(names.types.len()),
        "exchange plan generated type count differs from owned section layout"
    );
    let mut generated_identities = std::collections::BTreeSet::new();
    for generated in &names.types {
        // Generated XDTO types have qualified names with a fixed family
        // prefix. The section property itself uses the unqualified NCName.
        ensure!(
            is_ncname(&generated.name),
            "exchange plan generated XDTO type name is not an XML NCName"
        );
        for value in [&generated.type_id, &generated.value_id] {
            ensure!(
                crate::text::is_uuid_text(value),
                "invalid exchange plan generated identity spelling"
            );
            let id = Uuid::parse_str(value)?;
            ensure!(
                !id.is_nil()
                    && generated_identities.insert(id)
                    && TYPE_SET_ORDER
                        .iter()
                        .all(|reserved| !reserved.eq_ignore_ascii_case(value)),
                "exchange plan generated identity is nil, aliased or reserved"
            );
        }
    }
    ensure!(
        members
            .sections
            .iter()
            .all(|section| is_ncname(&section.name)),
        "exchange plan section XDTO property name is not an XML NCName"
    );
    let this_node = Uuid::parse_str(
        facts
            .slot("ThisNode")?
            .as_atom()
            .context("missing ExchangePlan ThisNode identity")?,
    )?;
    ensure!(!this_node.is_nil(), "nil ExchangePlan ThisNode identity");
    let distributed = is_distributed(&facts)?;
    ensure!(
        facts.number("DataHistory")? == 0 && facts.number("IncludeConfigurationExtensions")? == 0,
        "unmeasured exchange plan history or extension service consequences"
    );
    let code_length = u32::try_from(facts.number("CodeLength")?)?;
    let description_length = u32::try_from(facts.number("DescriptionLength")?)?;
    let code_variable = match facts.number("CodeAllowedLength")? {
        0 => false,
        1 => true,
        _ => anyhow::bail!("invalid exchange plan code allowed length"),
    };
    Ok(ExchangePlan {
        facts,
        members,
        generated_identities,
        this_node,
        distributed,
        content: content.map(content_items).transpose()?.unwrap_or_default(),
        code_length,
        description_length,
        code_variable,
    })
}

fn content_items(bytes: &[u8]) -> Result<Vec<(String, u8)>> {
    let tree = parse_row_strict(&inflate_complete_row(bytes)?)?;
    let fields = tree
        .as_list()
        .context("exchange plan content is not a list")?;
    let [marker, count, tail @ ..] = fields else {
        anyhow::bail!("exchange plan content header is incomplete");
    };
    let marker = marker
        .as_atom()
        .context("missing content layout marker")?
        .parse::<u8>()?;
    let count = count
        .as_atom()
        .context("missing content count")?
        .parse::<usize>()?;
    let item_fields = count
        .checked_mul(2)
        .context("exchange plan content count overflow")?;
    let (items, extension) = tail
        .split_at_checked(item_fields)
        .context("exchange plan content count exceeds its payload")?;
    let extension_empty = match extension {
        [zero] => zero.as_atom().and_then(|atom| atom.parse::<u8>().ok()) == Some(0),
        _ => false,
    };
    ensure!(
        (marker == 1 && extension.is_empty()) || (marker == 2 && extension_empty),
        "unmeasured exchange plan content layout or extension list"
    );
    let mut seen = std::collections::BTreeSet::new();
    let mut result = Vec::new();
    result.try_reserve_exact(count)?;
    for pair in items.chunks_exact(2) {
        let id = Uuid::parse_str(
            pair[0]
                .as_atom()
                .context("missing content member identity")?,
        )?;
        let mode = pair[1]
            .as_atom()
            .context("missing AutoRecord flag")?
            .parse::<u8>()?;
        ensure!(
            !id.is_nil() && seen.insert(id) && mode <= 1,
            "invalid or duplicate ExchangePlan content member"
        );
        result.push((id.to_string(), mode));
    }
    Ok(result)
}

/// C77BC206 stores the complete content run of each plan with members.
pub(super) fn content_cache(exchange_plans: &[ExchangePlan]) -> Result<Vec<u8>> {
    use crate::restructure::caches::order::iteration_order;
    let populated = exchange_plans
        .iter()
        .filter(|plan| !plan.content.is_empty())
        .collect::<Vec<_>>();
    let order = iteration_order(populated.iter().map(|plan| plan.facts.uuid.as_str()))?;
    let mut inner = vec![Brace::atom(populated.len())];
    for id in order {
        let plan = populated
            .iter()
            .find(|plan| plan.facts.uuid == id)
            .context("missing content cache owner")?;
        inner.push(Brace::atom(id));
        inner.push(Brace::atom(plan.content.len()));
        for (member, mode) in &plan.content {
            inner.push(Brace::atom(member));
            inner.push(Brace::num(i64::from(*mode)));
        }
    }
    Ok(serialize_row(&Brace::List(vec![
        Brace::num(0),
        Brace::List(inner),
    ])))
}

impl ExchangePlan {
    pub fn node(
        &self,
        number: u64,
        publication_identity: Uuid,
        clock: InitialDateTime,
        names: &crate::restructure::names::DbNames,
        context: &crate::restructure::create::Context,
    ) -> Result<InitialRelation> {
        ensure!(
            !publication_identity.is_nil(),
            "exchange node requires a fresh publication identity"
        );
        // A new publication has a fresh mobile generation. Derive a separate
        // stable per-node UUID from it and the declared ThisNode identity so
        // recovery can replan the exact generated record, without generating
        // another ID or copying the native oracle's instance identity.
        let mut hash = Sha256::new();
        hash.update(b"ibcmd-rs/initial-exchange-current-node/v1");
        hash.update(publication_identity.as_bytes());
        hash.update(self.this_node.as_bytes());
        let digest = hash.finalize();
        let bytes: [u8; 16] = digest[..16].try_into().expect("SHA-256 prefix");
        let generated = uuid::Builder::from_random_bytes(bytes).into_uuid();
        let base = ibcmd_restructure::schema::node_main_entry_with_shape(
            number,
            self.code_length,
            self.description_length,
            self.code_variable,
        )?;
        let schema_entry = crate::restructure::entry::node_entry(
            &base,
            &self.facts,
            &self.members,
            names,
            &context.common,
            &context.refs,
        )?;
        let records = exchange_node_records(
            &base,
            &schema_entry,
            generated.as_bytes(),
            self.this_node.as_bytes(),
            clock,
        )?;
        Ok(InitialRelation {
            schema_entry,
            records,
        })
    }
}
