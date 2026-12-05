//! Retained distributed-plan registration scope. A real physical register
//! with no remote nodes and no rows is a measured no-op, not an absent
//! register. Remote-node mutation must be planned separately.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{
    initial::reference_storage_bytes,
    names::{CONFIG_CHANGE_REGISTER_KIND, DbNames, EXCHANGE_NODE_KIND},
    schema::{DbSchema, PhysicalTable, physical_tables},
    service_cache::DB_NAMES,
};
use ibcmd_restructure_engine::restructure::bootstrap::{
    BootstrapProfile, RegistrationOwner, retained_registration_owners,
};

use super::{
    check::Rows,
    root_registry::{NodeRelationCensus, node_namespace},
};
use crate::snapshot::{ConfigurationSnapshot, StoredRow};

mod live;
pub(crate) use live::{FileEntry, NodePlan, RegisterRows, Registration};

pub(crate) const REGISTER: &str = "_ConfigChngR";
pub(crate) const FILES: &str = "_ConfigChngR_ExtProps";
pub(crate) const NODE_ID: &str = "_IDRRef";
pub(crate) const NODE_PREDEFINED: &str = "_PredefinedID";
pub(crate) const NODE_MARKED: &str = "_Marked";
pub(crate) const REGISTER_NODE_TYPE: &str = "_NodeTRef";
pub(crate) const REGISTER_NODE: &str = "_NodeRRef";
pub(crate) const REGISTER_MESSAGE: &str = "_MessageNo";
pub(crate) const REGISTER_OBJECT: &str = "_MDObjID";
pub(crate) const FILE_REGISTER_ID: &str = "_ConfigChngR_IDRRef";
pub(crate) const FILE_KEY: &str = "_KeyField";
pub(crate) const FILE_NAME: &str = "_FileName";

pub(crate) fn is_registration_relation(name: &str) -> bool {
    name.to_ascii_lowercase()
        .starts_with(&REGISTER.to_ascii_lowercase())
}

fn retained_owners(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
) -> Result<BTreeMap<String, RegistrationOwner>> {
    let old = Rows::new(&source.active);
    let stage = Rows::new(&source.staged);
    let effective = old.overlay(&stage, &BTreeSet::new());
    retained_registration_owners(
        &old.packed_descriptor_inventory()?,
        &effective.packed_descriptor_inventory()?,
        profile,
    )
}

/// Bind a descriptor-only edit that preserves every declared ExchangePlan
/// to the registration-free logical and physical Node namespace. The SQL
/// executor must additionally prove and guard registration-table absence.
pub(crate) fn registrationless_descriptor_scope(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    relations: Option<&NodeRelationCensus>,
) -> Result<bool> {
    let owners = retained_owners(source, profile)?;
    if owners.values().any(|owner| owner.distributed) {
        return Ok(false);
    }
    node_namespace(source, &owners.into_keys().collect(), relations, false)
}

pub(crate) fn registrationless_structural_scope(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    relations: Option<&NodeRelationCensus>,
) -> Result<bool> {
    let old = Rows::new(&source.active);
    let stage = Rows::new(&source.staged);
    let effective = old.overlay(&stage, &BTreeSet::new());
    let owners = crate::restructure::bootstrap::retained_structural_registration_owners(
        &old.packed_descriptor_inventory()?,
        &effective.packed_descriptor_inventory()?,
        profile,
    )?;
    if owners.values().any(|owner| owner.distributed) {
        return Ok(false);
    }
    node_namespace(source, &owners.into_keys().collect(), relations, false)
}

#[derive(Clone, Debug)]
pub(crate) struct Node {
    pub definition: PhysicalTable,
    pub own_marker: [u8; 16],
    pub number: u32,
    pub distributed: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Layout {
    source: [u8; 32],
    profile: BootstrapProfile,
    pub nodes: Vec<Node>,
    pub register: Vec<PhysicalTable>,
}

impl Layout {
    pub(crate) fn bind(
        source: &ConfigurationSnapshot,
        profile: BootstrapProfile,
        inventory: &[String],
    ) -> Result<Option<Self>> {
        let owners = retained_owners(source, profile)?;
        if !owners.values().any(|owner| owner.distributed) {
            return Ok(None);
        }
        let relations = NodeRelationCensus::read(inventory.iter().map(String::as_str))?;
        let expected = owners.keys().cloned().collect();
        ensure!(
            node_namespace(source, &expected, Some(&relations), true)?,
            "distributed ExchangePlan allocation and node namespace differ"
        );
        let names = DbNames::parse_row(
            &Rows::new(&source.params)
                .stored(DB_NAMES)
                .context("distributed DBNames absent")?,
        )?;
        let schema = DbSchema::parse(&source.published_schema)?;
        let register = physical_tables(&schema.named(CONFIG_CHANGE_REGISTER_KIND)?)?;
        let expected_register = register
            .iter()
            .map(|table| table.name.to_ascii_lowercase())
            .collect::<BTreeSet<_>>();
        let actual_register = inventory
            .iter()
            .filter(|name| is_registration_relation(name))
            .map(|name| name.to_ascii_lowercase())
            .collect::<Vec<_>>();
        ensure!(
            expected_register
                == BTreeSet::from([REGISTER.to_ascii_lowercase(), FILES.to_ascii_lowercase()])
                && actual_register.len() == expected_register.len()
                && actual_register.iter().cloned().collect::<BTreeSet<_>>() == expected_register,
            "distributed registration physical relation inventory differs"
        );
        let mut nodes = Vec::new();
        for (id, owner) in owners {
            let number = names
                .number_of(&id, EXCHANGE_NODE_KIND)
                .context("distributed owner Node allocation missing")?;
            let view = schema.named(&format!("{EXCHANGE_NODE_KIND}{number}"))?;
            let mut physical = physical_tables(&view)?.into_iter();
            let definition = physical
                .next()
                .context("distributed Node definition missing")?;
            ensure!(
                definition.name == format!("_{EXCHANGE_NODE_KIND}{number}"),
                "distributed Node physical owner differs"
            );
            nodes.push(Node {
                definition,
                own_marker: reference_storage_bytes(owner.this_node.as_bytes()),
                number: u32::try_from(number)?,
                distributed: owner.distributed,
            });
        }
        Ok(Some(Self {
            source: source.fingerprint()?,
            profile,
            nodes,
            register,
        }))
    }
}

/// These three cells describe registration membership, independent of any
/// application columns on the Node relation. Physical readers also bind
/// table definitions and complete row censuses under their own locks.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct NodeRow {
    pub id: [u8; 16],
    pub predefined: [u8; 16],
    pub marked: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct EmptyScope {
    source: [u8; 32],
    pub own_nodes: BTreeMap<String, NodeRow>,
}

impl EmptyScope {
    pub(crate) fn read(
        layout: &Layout,
        mut node_rows: impl FnMut(&PhysicalTable) -> Result<Vec<NodeRow>>,
        mut count: impl FnMut(&PhysicalTable) -> Result<u64>,
    ) -> Result<Option<Self>> {
        let mut own_nodes = BTreeMap::new();
        for node in layout.nodes.iter().filter(|node| node.distributed) {
            let rows = node_rows(&node.definition)?;
            let mut ids = BTreeSet::new();
            ensure!(
                rows.iter()
                    .all(|row| row.id != [0; 16] && ids.insert(row.id)),
                "distributed node row identity is nil or duplicated"
            );
            let own = rows
                .iter()
                .filter(|row| row.predefined == node.own_marker)
                .collect::<Vec<_>>();
            let [own] = own.as_slice() else {
                anyhow::bail!("distributed owner lacks unique exact current node")
            };
            ensure!(
                !own.marked && own.id != own.predefined,
                "distributed current node is marked or aliases its predefined identity"
            );
            if rows.len() != 1 {
                return Ok(None);
            }
            own_nodes.insert(node.definition.name.clone(), (*own).clone());
        }
        for table in &layout.register {
            if count(table)? != 0 {
                return Ok(None);
            }
        }
        Ok(Some(Self {
            source: layout.source,
            own_nodes,
        }))
    }

    pub(crate) fn require_source(&self, source: &ConfigurationSnapshot) -> Result<()> {
        ensure!(
            self.source == source.fingerprint()? && !self.own_nodes.is_empty(),
            "distributed registration scope source changed"
        );
        Ok(())
    }
}

/// Complete row facts tied to the exact active/staged configuration and the
/// measured allocation/definition census. The backend observes them under
/// its own locked physical preimage.
#[derive(Clone, Debug)]
pub(crate) struct LiveScope {
    source: [u8; 32],
    pub(crate) profile: BootstrapProfile,
    pub(crate) definitions: Vec<PhysicalTable>,
    pub(crate) nodes: Vec<NodePlan>,
    pub(crate) before: RegisterRows,
}

#[derive(Clone, Debug)]
pub(crate) enum ObservedScope {
    Empty(EmptyScope),
    Live(LiveScope),
}

impl ObservedScope {
    pub(crate) fn read(
        layout: &Layout,
        mut nodes: BTreeMap<String, Vec<NodeRow>>,
        mut before: RegisterRows,
    ) -> Result<Self> {
        let empty = EmptyScope::read(
            layout,
            |table| {
                nodes
                    .get(&table.name)
                    .cloned()
                    .context("registration node census missing")
            },
            |table| {
                Ok(if table.name.eq_ignore_ascii_case(REGISTER) {
                    before.registrations.len()
                } else {
                    before.files.len()
                } as u64)
            },
        )?;
        if let Some(empty) = empty {
            return Ok(Self::Empty(empty));
        }
        let plans = layout
            .nodes
            .iter()
            .map(|node| {
                let mut rows = nodes
                    .remove(&node.definition.name)
                    .context("registration node census missing")?;
                rows.sort_by_key(|row| row.id);
                Ok(NodePlan {
                    node_type: node.number.to_be_bytes(),
                    own_marker: node.own_marker,
                    distributed: node.distributed,
                    nodes: rows,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        ensure!(nodes.is_empty(), "unbound extra registration Node census");
        live::eligible_nodes(&plans, &before)?;
        before.registrations.sort();
        before.files.sort();
        Ok(Self::Live(LiveScope {
            source: layout.source,
            profile: layout.profile,
            definitions: layout.register.clone(),
            nodes: plans,
            before,
        }))
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Transition {
    pub(crate) preimage: LiveScope,
    pub(crate) after: RegisterRows,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RecoveryRows {
    nodes: Vec<NodePlan>,
    before: RegisterRows,
    after: RegisterRows,
}

impl RecoveryRows {
    pub(crate) fn from_transition(transition: &Transition) -> Self {
        Self {
            nodes: transition.preimage.nodes.clone(),
            before: transition.preimage.before.clone(),
            after: transition.after.clone(),
        }
    }

    pub(crate) fn bind(
        self,
        source: &ConfigurationSnapshot,
        profile: BootstrapProfile,
        inventory: &[String],
    ) -> Result<Transition> {
        let layout = Layout::bind(source, profile, inventory)?
            .context("registration recovery has no retained distributed layout")?;
        let mut nodes = BTreeMap::new();
        for node in &layout.nodes {
            let matches = self
                .nodes
                .iter()
                .filter(|plan| plan.node_type == node.number.to_be_bytes())
                .collect::<Vec<_>>();
            let [plan] = matches.as_slice() else {
                anyhow::bail!("registration recovery Node plan is missing or ambiguous")
            };
            ensure!(
                plan.distributed == node.distributed && plan.own_marker == node.own_marker,
                "registration recovery Node allocation or own marker differs"
            );
            nodes.insert(node.definition.name.clone(), plan.nodes.clone());
        }
        ensure!(
            nodes.len() == self.nodes.len(),
            "registration recovery has an extra Node plan"
        );
        let ObservedScope::Live(preimage) = ObservedScope::read(&layout, nodes, self.before)?
        else {
            anyhow::bail!("registration recovery is not a live registration transition")
        };
        ensure!(
            preimage.nodes == self.nodes,
            "registration recovery Node census is not canonical"
        );
        live::eligible_nodes(&preimage.nodes, &self.after)?;
        let mut after = self.after;
        after.registrations.sort();
        after.files.sort();
        let transition = Transition { preimage, after };
        ensure!(
            transition.changed(),
            "registration recovery transition has no rows changed"
        );
        Ok(transition)
    }
}

impl LiveScope {
    pub(crate) fn require_source(&self, source: &ConfigurationSnapshot) -> Result<()> {
        ensure!(
            self.source == source.fingerprint()?,
            "distributed registration scope source changed"
        );
        Ok(())
    }

    pub(crate) fn plan(
        &self,
        source: &ConfigurationSnapshot,
        output: &ConfigurationSnapshot,
        generation: uuid::Uuid,
    ) -> Result<Transition> {
        self.require_source(source)?;
        ensure!(
            source.published_schema == output.published_schema && output.staged.is_empty(),
            "registration decision has unbound schema or stage transition"
        );
        let delta = delta_from_publication(source, output)?;
        let after = live::plan_rows(&self.nodes, &self.before, &delta, *generation.as_bytes())?;
        Ok(Transition {
            preimage: self.clone(),
            after,
        })
    }

    pub(crate) fn require_same(&self, other: &Self) -> Result<()> {
        ensure!(
            self.source == other.source
                && self.profile == other.profile
                && self.definitions == other.definitions
                && self.nodes == other.nodes
                && self.before == other.before,
            "distributed registration preimage changed"
        );
        Ok(())
    }

    /// The SQL Server registry binder already proves the complete admitted
    /// descriptor, body and removed-row inventory. Use that same projection
    /// without independently manufacturing a second configuration plan.
    pub(crate) fn plan_registry_edit(
        &self,
        source: &ConfigurationSnapshot,
        removed: &[String],
        new_registry: &[u8],
    ) -> Result<Transition> {
        self.require_source(source)?;
        let active = row_names(&source.active);
        let staged = row_names(&source.staged);
        let mut applied = active.clone();
        applied.extend(staged.clone());
        applied.remove(ibcmd_restructure::service_cache::configuration_rows::DELETED);
        for name in removed {
            ensure!(
                applied.remove(&name.to_ascii_lowercase()).is_some(),
                "SQL Server registration removed row is not in the admitted image"
            );
        }
        let delta = delta_from_census(
            &active,
            &staged,
            &applied,
            changed_staged_names(&source.active, &source.staged),
            registry_ids(source)?,
            registry_ids_bytes(new_registry)?,
        )?;
        let generation = source
            .validate()?
            .staged
            .context("registration edit has no staged generation")?
            .generation;
        let after = live::plan_rows(&self.nodes, &self.before, &delta, *generation.as_bytes())?;
        Ok(Transition {
            preimage: self.clone(),
            after,
        })
    }
}

impl Transition {
    pub(crate) fn changed(&self) -> bool {
        self.preimage.before != self.after
    }
}

fn registry_ids(source: &ConfigurationSnapshot) -> Result<BTreeSet<String>> {
    use ibcmd_restructure::service_cache::rows::REGISTRY;
    let stored = Rows::new(&source.params)
        .stored(REGISTRY)
        .context("registration requires complete registry service preimage")?;
    registry_ids_bytes(&stored)
}

fn registry_ids_bytes(stored: &[u8]) -> Result<BTreeSet<String>> {
    let registry = ibcmd_restructure_engine::si::parse(
        &ibcmd_restructure::configuration_service::inflate_complete_row(stored)?,
    )?;
    registry
        .records
        .iter()
        .map(|record| {
            let id = uuid::Uuid::parse_str(&record.uuid)?;
            ensure!(!id.is_nil(), "registration registry contains a nil object");
            Ok(id.to_string())
        })
        .collect()
}

fn row_names(rows: &[crate::snapshot::StoredRow]) -> BTreeMap<String, String> {
    rows.iter()
        .filter(|row| row.part == 0)
        .map(|row| (row.name.to_ascii_lowercase(), row.name.clone()))
        .collect()
}

/// PostgreSQL and File may stage a complete authored source tree, whereas
/// an ordinary MSSQL patch often stages only changed rows. A row merely
/// present in ConfigSave is not a changed configuration registration.
/// Compare the complete stored payload (all parts, attributes and length),
/// ignoring only the staging timestamps.
fn changed_staged_names(active: &[StoredRow], staged: &[StoredRow]) -> BTreeSet<String> {
    let before = Rows::new(active);
    let pending = Rows::new(staged);
    row_names(staged)
        .into_values()
        .filter(|name| !before.same_payload(&pending, name))
        .collect()
}

fn delta_from_publication(
    source: &ConfigurationSnapshot,
    output: &ConfigurationSnapshot,
) -> Result<live::Delta> {
    delta_from_census(
        &row_names(&source.active),
        &row_names(&source.staged),
        &row_names(&output.active),
        changed_staged_names(&source.active, &source.staged),
        registry_ids(source)?,
        registry_ids(output)?,
    )
}

fn delta_from_census(
    active: &BTreeMap<String, String>,
    staged: &BTreeMap<String, String>,
    applied: &BTreeMap<String, String>,
    mut touched: BTreeSet<String>,
    before: BTreeSet<String>,
    after: BTreeSet<String>,
) -> Result<live::Delta> {
    let mut appended = BTreeSet::new();
    for (name, original) in active {
        if !applied.contains_key(name) {
            touched.insert(original.clone());
            if live::body(original) {
                appended.insert(original.clone());
            }
        }
    }
    for (name, original) in applied {
        if !active.contains_key(name) && live::body(original) {
            ensure!(
                staged.contains_key(name),
                "introduced registration body is not staged"
            );
            appended.insert(original.clone());
        }
    }
    let mut new_objects = BTreeMap::new();
    for id in after.difference(&before) {
        // Inline registry records have no separate Config storage identity.
        // New standalone descriptors are proved by the publication planner.
        if !applied.contains_key(id) {
            continue;
        }
        ensure!(
            !active.contains_key(id) && staged.contains_key(id),
            "introduced registration descriptor is not staged"
        );
        let object = uuid::Uuid::parse_str(id)?.to_bytes_le();
        let bodies = applied
            .values()
            .filter(|name| live::body(name) && live::owner_of(name) == Some(object))
            .cloned()
            .collect();
        new_objects.insert(object, bodies);
    }
    Ok(live::Delta {
        touched,
        appended,
        new_objects,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::StoredTimestamp;

    fn stored(name: &str, bytes: &[u8], stamp: &str) -> StoredRow {
        StoredRow {
            name: name.to_owned(),
            part: 0,
            creation: StoredTimestamp::PostgreSql(stamp.to_owned()),
            modified: StoredTimestamp::PostgreSql(stamp.to_owned()),
            attributes: 0,
            data_size: bytes.len() as u64,
            bytes: bytes.to_vec(),
        }
    }

    #[test]
    fn full_stage_unchanged_owner_does_not_reset_unrelated_registration() {
        let catalog = "17af7d5b-d70f-5d41-b57b-9e0f4b0b05c4";
        let form = "d23a8c5c-da7d-514c-8c6c-dd9394f8f3f7";
        let body = format!("{form}.0");
        let active = vec![
            stored(catalog, b"catalog", "previous"),
            stored(&format!("{catalog}.0"), b"catalog body", "previous"),
        ];
        let staged = vec![
            stored(catalog, b"catalog", "pending"),
            stored(&format!("{catalog}.0"), b"catalog body", "pending"),
            stored(form, b"new form", "pending"),
            stored(&body, b"new form body", "pending"),
        ];
        let delta = delta_from_census(
            &row_names(&active),
            &row_names(&staged),
            &row_names(&staged),
            changed_staged_names(&active, &staged),
            BTreeSet::from([catalog.to_owned()]),
            BTreeSet::from([catalog.to_owned(), form.to_owned()]),
        )
        .unwrap();
        assert_eq!(
            delta.touched,
            BTreeSet::from([form.to_owned(), body.clone()])
        );
        assert_eq!(delta.appended, BTreeSet::from([body]));
        assert_eq!(delta.new_objects.len(), 1);
        assert!(
            !delta
                .new_objects
                .contains_key(&uuid::Uuid::parse_str(catalog).unwrap().to_bytes_le())
        );
        let catalog_id = uuid::Uuid::parse_str(catalog).unwrap().to_bytes_le();
        let before_rows = RegisterRows {
            registrations: vec![Registration {
                id: [0x7a; 16],
                node_type: 53u32.to_be_bytes(),
                node: [0x71; 16],
                object: catalog_id,
                message: Some(71),
            }],
            files: vec![FileEntry {
                registration: [0x7a; 16],
                key: [0; 4],
                file: format!("{catalog}.0"),
            }],
        };
        let nodes = [NodePlan {
            node_type: 53u32.to_be_bytes(),
            own_marker: [0x33; 16],
            distributed: true,
            nodes: vec![
                NodeRow {
                    id: [0x70; 16],
                    predefined: [0x33; 16],
                    marked: false,
                },
                NodeRow {
                    id: [0x71; 16],
                    predefined: [0; 16],
                    marked: false,
                },
                NodeRow {
                    id: [0x72; 16],
                    predefined: [0; 16],
                    marked: false,
                },
            ],
        }];
        let result = live::plan_rows(&nodes, &before_rows, &delta, [0x45; 16]).unwrap();
        assert_eq!(result.registrations.len(), 3);
        assert_eq!(result.files.len(), 3);
        assert!(result.registrations.contains(&before_rows.registrations[0]));
        assert!(result.files.contains(&before_rows.files[0]));
        let mut changed = staged.clone();
        changed[1] = stored(&format!("{catalog}.0"), b"edited catalog body", "pending");
        assert!(changed_staged_names(&active, &changed).contains(&format!("{catalog}.0")));
    }
}
