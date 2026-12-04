//! Read-only diagnostics for a first-install proposal. A validated package or
//! registry observation is not a publication permit or a locked preimage.
use std::fs::File;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use clap::ValueEnum;
use ibcmd_cf::archive::decode_packed_archive;
use ibcmd_core::{
    artifact::{ProfileId, StorageProfileId},
    limits::ResourceLimits,
};
use ibcmd_mssql_extensions::first_install::{
    RegistryIdentity, validate_registry_inventory_identity,
};
use serde::Serialize;
use uuid::Uuid;

use crate::cli::{
    MssqlExtensionFirstInstallCheckArgs, MssqlExtensionListArgs, MssqlExtensionListFormat,
};
use crate::extension::first_install_package::{FirstInstallPackage, compile_source};
use crate::mssql_extensions::{MssqlExtensionPurpose, list_extensions};
use crate::mssql_platform_profile::{
    MssqlNativePlatformProfile, MssqlNativeProfileVerificationOptions,
    observe_mssql_bundled_profile_read_only,
};

#[derive(Debug, Serialize)]
pub struct FirstInstallCheckReport {
    pub schema_version: u32,
    pub read_only: bool,
    pub publication_supported: bool,
    pub publication_blocker: String,
    pub claimed_platform_profile: String,
    pub configuration_id: String,
    pub storage_format: u32,
    pub graph_rows: usize,
    pub packed_bytes: u64,
    pub strict_source_verified: bool,
    pub name: Option<String>,
    pub version: Option<String>,
    pub existing_write_sql_graph_compatible: bool,
    pub sql_graph_refusal: Option<String>,
    pub live: Option<LiveRegistryObservation>,
}

#[derive(Debug, Serialize)]
pub struct LiveRegistryObservation {
    pub database: String,
    pub verified_platform_profile: String,
    pub storage_schema_sha256: String,
    pub identity_source: &'static str,
    pub physical_database_binding_verified: bool,
    /// Rows visible to the caller; their count is not proof of full visibility.
    pub visible_registry_rows: usize,
    pub visible_proposed_identity_checked: bool,
    pub registry_visibility_verified: bool,
    /// A separate, unlocked read cannot prove stable idle generations.
    pub idle_generation_verified: bool,
    pub locked_preimage_verified: bool,
}

fn read_package(path: &Path) -> Result<FirstInstallPackage> {
    let file = File::open(path).context("open CFE for first-install check")?;
    let limits = ResourceLimits::for_input_bytes(file.metadata()?.len());
    let archive = decode_packed_archive(file, limits, StorageProfileId::parse("storage:cf-cli")?)
        .map_err(|error| anyhow!("read complete CFE: {error}"))?;
    FirstInstallPackage::from_cfe(archive)
}

pub fn check(args: &MssqlExtensionFirstInstallCheckArgs) -> Result<FirstInstallCheckReport> {
    let profile_id = ProfileId::parse(&args.platform_profile)?;
    let registry = crate::profile_registry::load_bundled_profile_registry()?;
    let profile = registry
        .get(&profile_id)
        .context("first-install check requires a bundled exact platform profile")?;
    let build = profile
        .platform_build
        .as_ref()
        .filter(|build| {
            build.declared_by == profile_id && build.value.as_version().components().len() == 4
        })
        .context("profile lacks its own exact build declaration")?;
    if args.platform_profile != format!("platform-{}", build.value) {
        bail!("profile id differs from its exact build declaration");
    }
    let xml_version = crate::platform::parse(&build.value.to_string())?.xml_version();
    // A wider offline graph reader must not alias an unadmitted exact SQL
    // build to an older write profile.
    let native_profile = MssqlNativePlatformProfile::from_str(&args.platform_profile, false).ok();
    let verified = match (&args.cfe, &args.source_dir) {
        (Some(cfe), Some(source)) => Some(read_package(cfe)?.verify_source(
            source,
            xml_version,
            args.base_source.as_deref(),
        )?),
        (None, Some(source)) => Some(compile_source(
            source,
            xml_version,
            args.base_source.as_deref(),
        )?),
        (Some(_), None) => None,
        (None, None) => bail!("first-install check needs --cfe or --source-dir"),
    };
    let graph_only;
    let (package, name, version) = if let Some(verified) = &verified {
        (
            verified.package(),
            Some(verified.name().to_owned()),
            Some(verified.version().to_owned()),
        )
    } else {
        graph_only = read_package(args.cfe.as_deref().context("CFE path")?)?;
        (&graph_only, None, None)
    };
    let sql_graph_refusal = match native_profile {
        Some(profile) => package
            .sql_graph(profile)
            .err()
            .map(|error| error.to_string()),
        None => Some(format!(
            "no admitted exact native SQL layout for {}",
            args.platform_profile
        )),
    };
    let publication_blocker = match package.require_publication_supported() {
        Err(error) => error.to_string(),
        Ok(()) => "this read-only diagnostic cannot authorize publication".to_owned(),
    };
    let live = args
        .database
        .as_deref()
        .map(|database| {
            observe_registry(
                args,
                &profile_id,
                database,
                package.configuration_id(),
                name.as_deref(),
            )
        })
        .transpose()?;
    Ok(FirstInstallCheckReport {
        schema_version: 1,
        read_only: true,
        publication_supported: false,
        publication_blocker,
        claimed_platform_profile: args.platform_profile.clone(),
        configuration_id: package.configuration_id().to_string(),
        storage_format: package.manifest().storage_format,
        graph_rows: package.rows().len(),
        packed_bytes: package.packed_bytes(),
        strict_source_verified: verified.is_some(),
        name,
        version,
        existing_write_sql_graph_compatible: sql_graph_refusal.is_none(),
        sql_graph_refusal,
        live,
    })
}

fn observe_registry(
    args: &MssqlExtensionFirstInstallCheckArgs,
    profile_id: &ProfileId,
    database: &str,
    configuration_id: Uuid,
    name: Option<&str>,
) -> Result<LiveRegistryObservation> {
    let profile = observe_mssql_bundled_profile_read_only(
        profile_id,
        MssqlNativeProfileVerificationOptions {
            sqlcmd: args.sqlcmd.as_deref(),
            rac: &args.rac,
            ras_endpoint: &args.ras_endpoint,
            server: &args.server,
            database,
            cluster_id: Some(
                args.cluster_id
                    .context("live check requires --cluster-id")?,
            ),
            infobase_id: Some(
                args.infobase_id
                    .context("live check requires --infobase-id")?,
            ),
            infobase_user: None,
            infobase_pwd: None,
            sql_user: args.sql_user.as_deref(),
            sql_pwd: args.sql_pwd.as_deref(),
            sql_pwd_env: &args.sql_pwd_env,
            sqlcmd_trust_cert: args.sqlcmd_trust_cert,
        },
    )?;
    // list_extensions checks a visible-row census and transport bounds
    // independently before decoding the visible rows (including inactive
    // entries). It does not establish full visibility under the SQL login.
    let registry = list_extensions(&MssqlExtensionListArgs {
        sqlcmd: args.sqlcmd.clone(),
        server: args.server.clone(),
        sql_user: args.sql_user.clone(),
        sql_pwd: args.sql_pwd.clone(),
        sql_pwd_env: args.sql_pwd_env.clone(),
        sqlcmd_trust_cert: args.sqlcmd_trust_cert,
        database: database.to_owned(),
        format: MssqlExtensionListFormat::Json,
    })?;
    let visible_registry_rows = registry.extensions.len();
    if let Some(id) = &args.proposed_registry_id {
        let name = name.context("registry identity check requires verified source name")?;
        if Uuid::parse_str(id)? == configuration_id {
            bail!("proposed registry identity must differ from the configuration identity");
        }
        let identities = registry
            .extensions
            .iter()
            .map(|entry| {
                let sha1 = crate::mssql_extensions::decode_hex(&entry.active_cas_root)?;
                let active_manifest_sha1 = sha1
                    .try_into()
                    .map_err(|_| anyhow!("invalid active manifest digest width"))?;
                Ok(RegistryIdentity {
                    id: Uuid::parse_str(&entry.registry_id)?,
                    name: &entry.name,
                    purpose_code: match entry.purpose {
                        MssqlExtensionPurpose::Patch => 0,
                        MssqlExtensionPurpose::Customization => 1,
                        MssqlExtensionPurpose::AddOn => 2,
                    },
                    order: u32::try_from(entry.order)?,
                    active_manifest_sha1,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        validate_registry_inventory_identity(
            &identities,
            Some(visible_registry_rows as u64),
            id,
            name,
        )?;
    }
    Ok(LiveRegistryObservation {
        database: database.to_owned(),
        verified_platform_profile: profile.verified_platform_profile,
        storage_schema_sha256: profile.storage_schema_sha256,
        identity_source: profile.identity_source,
        physical_database_binding_verified: profile.physical_database_binding_verified,
        visible_registry_rows,
        visible_proposed_identity_checked: args.proposed_registry_id.is_some(),
        registry_visibility_verified: false,
        idle_generation_verified: false,
        locked_preimage_verified: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{Cli, Commands};
    use clap::Parser;

    struct SourceScratch(std::path::PathBuf);
    impl Drop for SourceScratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn first_install_check_strict_source_never_certifies_publication() {
        let _serial = crate::extension::TEST_EXPORT_LOCK.lock().unwrap();
        let source = SourceScratch(
            std::env::temp_dir().join(format!("ibcmd-first-install-check-{}", Uuid::new_v4())),
        );
        std::fs::create_dir_all(source.0.join("Languages")).unwrap();
        std::fs::write(
            source.0.join("Configuration.xml"),
            include_bytes!(
                "../tests/fixtures/native-evidence/extension-empty/native-8.5.1/Configuration.xml"
            ),
        )
        .unwrap();
        std::fs::write(
            source.0.join("Languages/Русский.xml"),
            include_bytes!(
                "../tests/fixtures/native-evidence/extension-empty/native-8.5.1/Language.xml"
            ),
        )
        .unwrap();
        for platform in ["platform-8.5.1.1150", "platform-8.5.1.1529"] {
            let args = Cli::parse_from([
                "ibcmd-rs",
                "mssql-extension-first-install-check",
                "--platform-profile",
                platform,
                "--source-dir",
                source.0.to_str().unwrap(),
            ]);
            let Commands::MssqlExtensionFirstInstallCheck(args) = args.command else {
                panic!("expected diagnostic")
            };
            let report = check(&args).unwrap();
            assert!(report.read_only);
            assert!(report.strict_source_verified);
            assert!(!report.publication_supported);
            assert!(report.live.is_none());
            assert_eq!(report.claimed_platform_profile, platform);
            assert_eq!(report.name.as_deref(), Some("_ДемоПустоеРасширение"));
            assert_eq!(report.version.as_deref(), Some("1.0.1.1"));
            // The compiled source graph is verified, but its manifest storage
            // format is not admitted by the measured 8.5.1.1150 SQL profile.
            // 1529 is an exact offline target only, never aliased to 1150.
            assert!(!report.existing_write_sql_graph_compatible);
            assert!(report.sql_graph_refusal.is_some());
        }
    }
}
