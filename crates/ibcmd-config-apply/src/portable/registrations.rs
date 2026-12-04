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
    BootstrapProfile, retained_registration_owners,
};

use super::{
    check::Rows,
    root_registry::{NodeRelationCensus, node_namespace},
};
use crate::snapshot::ConfigurationSnapshot;

const REGISTER: &str = "_ConfigChngR";
const FILES: &str = "_ConfigChngR_ExtProps";
pub(crate) const NODE_ID: &str = "_IDRRef";
pub(crate) const NODE_PREDEFINED: &str = "_PredefinedID";
pub(crate) const NODE_MARKED: &str = "_Marked";

pub(crate) fn is_registration_relation(name: &str) -> bool {
    name.to_ascii_lowercase()
        .starts_with(&REGISTER.to_ascii_lowercase())
}

#[derive(Clone, Debug)]
pub(crate) struct Node {
    pub definition: PhysicalTable,
    pub own_marker: [u8; 16],
}

#[derive(Clone, Debug)]
pub(crate) struct Layout {
    source: [u8; 32],
    pub nodes: Vec<Node>,
    pub register: Vec<PhysicalTable>,
}

impl Layout {
    pub(crate) fn bind(
        source: &ConfigurationSnapshot,
        profile: BootstrapProfile,
        inventory: &[String],
    ) -> Result<Option<Self>> {
        let old = Rows::new(&source.active);
        let stage = Rows::new(&source.staged);
        let effective = old.overlay(&stage, &BTreeSet::new());
        let owners = retained_registration_owners(
            &old.packed_descriptor_inventory()?,
            &effective.packed_descriptor_inventory()?,
            profile,
        )?;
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
        for (id, owner) in owners.into_iter().filter(|(_, owner)| owner.distributed) {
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
            });
        }
        Ok(Some(Self {
            source: source.fingerprint()?,
            nodes,
            register,
        }))
    }
}

/// These three cells describe registration membership, independent of any
/// application columns on the Node relation. Physical readers also bind
/// table definitions and complete row censuses under their own locks.
#[derive(Clone, Debug, PartialEq, Eq)]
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
        for node in &layout.nodes {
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
