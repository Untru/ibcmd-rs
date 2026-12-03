//! Registry projection from complete, source-bound stored generations.
use std::collections::BTreeMap;

use anyhow::{Result, bail};

use super::{BootstrapProfile, ServiceRow};

/// A registry edit is not evidence that associated state may be changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RootLeafService {
    RegistryOnly,
    RoleSecurity { has_body: bool },
    WebSocketRuntime { predefined: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootLeafChange {
    pub uuid: String,
    pub kind: String,
    pub service: RootLeafService,
}

pub struct ExistingRootRegistryInput<'a> {
    /// Complete packed logical row inventories, not just changed descriptors.
    pub before: &'a BTreeMap<String, Vec<u8>>,
    pub effective: &'a BTreeMap<String, Vec<u8>>,
    /// Exact packed active registry, never the expected postimage.
    pub registry: &'a [u8],
    pub profile: BootstrapProfile,
}

#[derive(Debug)]
pub struct ExistingRootRegistryProjection {
    pub registry: ServiceRow,
    pub added: Vec<RootLeafChange>,
    pub removed: Vec<RootLeafChange>,
}

pub fn project_existing_root_registry(
    _input: &ExistingRootRegistryInput<'_>,
) -> Result<ExistingRootRegistryProjection> {
    bail!("existing root registry needs closed descriptor binding")
}
