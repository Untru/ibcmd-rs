//! Registry-independent inputs for a first SQL extension installation.
//!
//! A complete CFE graph is not an authorized installation. Keep validation of
//! its own bytes, strict source proof and exact-platform publication separate.
use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, bail};
use ibcmd_cf::archive::PackedCfArchive;
use uuid::Uuid;

use crate::legacy_version::InfobaseConfigSourceVersion;
use crate::metadata_model::xml::MetadataXml;
use crate::mssql_extension_stage::{
    ConfigInfoManifest, ExtensionGraphFormat, ExtensionStageRow, ValidatedExtensionGraph,
    validate_complete_extension_graph,
};
use crate::mssql_platform_profile::MssqlNativePlatformProfile;

/// The exact, unmodified packed rows of one extension artifact.
/// No database registry identifier or SQL write plan is derived here.
#[derive(Debug)]
pub struct FirstInstallPackage {
    rows: Vec<ExtensionStageRow>,
    manifest: ConfigInfoManifest,
    root_sha1: [u8; 20],
    packed_bytes: u64,
}

/// A package whose source has been reproduced byte for byte by the own
/// compiler/exporter. Still not proof of initial SQL publication semantics.
#[derive(Debug)]
pub struct VerifiedFirstInstallPackage {
    package: FirstInstallPackage,
    name: String,
    version: String,
    xml_version: InfobaseConfigSourceVersion,
}

impl FirstInstallPackage {
    /// Validate a decoded standalone CFE. Preserve any opaque descriptor
    /// already contained in this artifact; never synthesize one for SQL.
    pub fn from_cfe(archive: PackedCfArchive) -> Result<Self> {
        if !super::is_extension(&archive) {
            bail!("first-install package requires a CFE, not a configuration or external object");
        }
        let (_, _, entries) = archive.into_parts();
        Self::from_rows(
            entries
                .into_iter()
                .map(|entry| {
                    let (name, payload) = entry.into_parts();
                    ExtensionStageRow::new(name, payload)
                })
                .collect(),
        )
    }

    fn from_rows(rows: Vec<ExtensionStageRow>) -> Result<Self> {
        if rows.iter().any(|row| row.logical_name == "root") {
            bail!("a CFE cannot contain a configuration/external-object root entry");
        }
        let graph = validate_complete_extension_graph(&rows, ExtensionGraphFormat::Container)?;
        let manifest = graph.manifest().clone();
        let root_name = manifest.identity.configuration_id.hyphenated().to_string();
        let root = rows
            .iter()
            .find(|row| row.logical_name == root_name)
            .context("manifest configuration root missing")?;
        crate::mssql_dump::extension::validate_cfe_root_descriptor(&root.binary_data, &root_name)?;
        let root_sha1 = graph.root_sha1();
        let packed_bytes = graph.packed_bytes();
        Ok(Self {
            rows,
            manifest,
            root_sha1,
            packed_bytes,
        })
    }

    pub fn manifest(&self) -> &ConfigInfoManifest {
        &self.manifest
    }
    pub fn configuration_id(&self) -> Uuid {
        self.manifest.identity.configuration_id
    }
    pub fn root_sha1(&self) -> [u8; 20] {
        self.root_sha1
    }
    pub fn packed_bytes(&self) -> u64 {
        self.packed_bytes
    }
    pub fn rows(&self) -> &[ExtensionStageRow] {
        &self.rows
    }

    /// Existing-write profile admission plus strict SQL graph dialect checks.
    /// This is necessary, but not sufficient, for first installation.
    pub fn sql_graph(
        &self,
        profile: MssqlNativePlatformProfile,
    ) -> Result<ValidatedExtensionGraph<'_>> {
        profile.require_extension_write_supported()?;
        profile.require_extension_storage_format(self.manifest.storage_format)?;
        Ok(validate_complete_extension_graph(
            &self.rows,
            ExtensionGraphFormat::Sql,
        )?)
    }

    /// Require the complete own exporter to reproduce every source file. If
    /// adopted/base references cannot be resolved this returns an error, not
    /// a verified package. The caller may retain the graph-only candidate.
    pub fn verify_source(
        self,
        root: &Path,
        version: InfobaseConfigSourceVersion,
        base_source: Option<&Path>,
    ) -> Result<VerifiedFirstInstallPackage> {
        let entries = self
            .rows
            .iter()
            .map(|row| (row.logical_name.clone(), row.binary_data.clone()))
            .collect::<BTreeMap<_, _>>();
        let base = base_source
            .map(|root| super::base_context::read(root, version))
            .transpose()?;
        let (descriptors, projected_forms) =
            crate::mssql::empty_stage::prepare_empty_stage_verification_context(
                root,
                Some(version.as_str()),
                base.as_ref(),
            )?;
        let verified_configuration = super::build::verify_source(
            root,
            &entries,
            version,
            base.as_ref(),
            &descriptors,
            &super::adopted_type_witness::DescriptorOverrides::new(),
            &projected_forms,
        )?;
        self.bind_verified_source(&verified_configuration, version)
    }

    /// First SQL publication has no measured registry/service lifecycle yet.
    /// Never present an existing-write profile or an unsigned graph as such proof.
    pub fn require_publication_supported(&self) -> Result<()> {
        if !self.manifest.identity.descriptor.is_empty() {
            bail!("initial SQL publication of an opaque CFE identity descriptor is not evidenced");
        }
        bail!("initial SQL registry and service publication lifecycle is not evidenced");
    }

    fn bind_verified_source(
        self,
        verified_configuration: &[u8],
        xml_version: InfobaseConfigSourceVersion,
    ) -> Result<VerifiedFirstInstallPackage> {
        // The strict byte comparison runs before this step, so these values
        // are bound to the exporter output, not merely an asserted label.
        let xml = MetadataXml::parse(verified_configuration)?;
        let object = xml.object()?;
        if object.name != "Configuration"
            || Uuid::parse_str(object.attr("uuid").context("missing configuration UUID")?)?
                != self.configuration_id()
        {
            bail!("verified source root identity differs from the CFE manifest");
        }
        let props = object
            .child("Properties")
            .context("missing configuration properties")?;
        let name = props
            .child_text("Name")
            .context("missing configuration Name")?;
        let version = props
            .child_text("Version")
            .context("missing configuration Version")?;
        if props.child("ConfigurationExtensionPurpose").is_none()
            || name.trim().is_empty()
            || version.trim().is_empty()
            || name.chars().any(char::is_control)
            || version.chars().any(char::is_control)
        {
            bail!("first install requires extension purpose and maintained name/version");
        }
        Ok(VerifiedFirstInstallPackage {
            package: self,
            name: name.to_owned(),
            version: version.to_owned(),
            xml_version,
        })
    }
}

impl VerifiedFirstInstallPackage {
    pub fn package(&self) -> &FirstInstallPackage {
        &self.package
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn version(&self) -> &str {
        &self.version
    }
    pub fn xml_version(&self) -> InfobaseConfigSourceVersion {
        self.xml_version
    }
}

/// Compile an extension's own source with the existing CFE bootstrap and its
/// mandatory strict source equivalence gate, then bind the resulting graph.
pub fn compile_source(
    root: &Path,
    version: InfobaseConfigSourceVersion,
    base_source: Option<&Path>,
) -> Result<VerifiedFirstInstallPackage> {
    let compilation = super::build::patch_with_context(root, version, base_source, None)?;
    let rows = compilation
        .patch
        .into_compiled()?
        .into_iter()
        .map(|entry| {
            let (target, payload) = entry.into_parts();
            if target.multipart().part_index() != 0 || target.multipart().part_count() != 1 {
                bail!("first-install package cannot contain multipart packed rows");
            }
            Ok(ExtensionStageRow::new(
                target.key().as_str(),
                payload.bytes().to_vec(),
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    FirstInstallPackage::from_rows(rows)?
        .bind_verified_source(&compilation.verified_configuration, version)
}
