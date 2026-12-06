//! Explicit target-platform selection shared by the first File and PostgreSQL
//! publication routes. A source XML dialect or a compatibility mode cannot
//! determine the physical target, particularly for older-compatible 8.5 bases.

use anyhow::{Result, bail, ensure};
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;

use super::{Common, postgres_apply};
use crate::infobase::{ConnectionConfig, absolute_path, read_settings, settings_platform_build};
use crate::platform::PlatformSpec;
use crate::settings::{
    DatabaseTarget, PlatformHint, SettingSource, Settings, resolve_platform_with_source,
};

fn named_platform(
    flag: Option<PlatformSpec>,
    legacy: Option<PlatformSpec>,
    target: Option<DatabaseTarget<'_>>,
    load: impl FnOnce() -> Result<Settings>,
) -> Result<Option<PlatformSpec>> {
    if let Some(platform) = flag.or(legacy) {
        return Ok(Some(platform));
    }
    let selected = resolve_platform_with_source(None, &load()?, target, PlatformHint::None)?;
    // Only declarations of the target count. In particular, the resolver's
    // default and executable-folder heuristics cannot identify a database.
    Ok(match selected.source {
        SettingSource::Database { .. }
        | SettingSource::Environment { .. }
        | SettingSource::File { .. } => Some(selected.value),
        _ => None,
    })
}

fn as_profile(platform: PlatformSpec) -> Result<BootstrapProfile> {
    match platform.release() {
        [8, 3, 27] => Ok(BootstrapProfile::Platform83),
        [8, 5, 1] => Ok(BootstrapProfile::Platform85),
        _ => bail!("first-publication profile is not represented for {platform}"),
    }
}

fn conventional_file_name(name: &str) -> std::borrow::Cow<'_, str> {
    // Windows canonicalize uses verbatim volume/UNC prefixes. They are the
    // same physical path as the conventional spelling used in TOML. Only
    // settings matching is normalized; never change the path used for IO.
    if let Some(unc) = name.strip_prefix(r"\\?\UNC\") {
        return std::borrow::Cow::Owned(format!(r"\\{unc}"));
    }
    if let Some(volume) = name.strip_prefix(r"\\?\")
        && volume.as_bytes().get(1) == Some(&b':')
    {
        return std::borrow::Cow::Borrowed(volume);
    }
    std::borrow::Cow::Borrowed(name)
}

fn named_file_platform(
    flag: Option<PlatformSpec>,
    legacy: Option<PlatformSpec>,
    name: &str,
    load: impl FnOnce() -> Result<Settings>,
) -> Result<Option<PlatformSpec>> {
    if let Some(platform) = flag.or(legacy) {
        return Ok(Some(platform));
    }
    let settings = load()?;
    let plain = conventional_file_name(name);
    let direct = DatabaseTarget::new(None, name).and_then(|t| settings.database_binding(t));
    let normalized =
        DatabaseTarget::new(None, plain.as_ref()).and_then(|t| settings.database_binding(t));
    if let (Some(direct), Some(normalized)) = (&direct, &normalized) {
        ensure!(
            direct.value == normalized.value,
            "conflicting target platform bindings for equivalent File paths"
        );
    }
    if let Some(bound) = normalized.or(direct) {
        return Ok(Some(bound.value));
    }
    named_platform(None, None, None, || Ok(settings))
}

fn existing_platform_with(
    common: &Common,
    config: &ConnectionConfig,
    load: impl FnOnce() -> Result<Settings>,
) -> Result<Option<PlatformSpec>> {
    let legacy = config
        .legacy_adapter
        .version_axes()
        .platform_build()
        .map(|build| crate::platform::parse(&build.to_string()))
        .transpose()?;
    if config.file_infobase.is_some() {
        return named_file_platform(common.platform, legacy, &config.db_name, load);
    }
    named_platform(
        common.platform,
        legacy,
        DatabaseTarget::new(Some(&config.db_server), &config.db_name),
        load,
    )
}

fn existing_platform(common: &Common, config: &ConnectionConfig) -> Result<Option<PlatformSpec>> {
    existing_platform_with(common, config, || {
        Settings::load(common.native_config.as_deref())
    })
}

pub(super) fn for_existing(
    common: &Common,
    config: &ConnectionConfig,
) -> Result<Option<BootstrapProfile>> {
    existing_platform(common, config)?
        .map(as_profile)
        .transpose()
}

/// Bind explicitly configured targets before create writes an infobase. When
/// nothing names the target, keep create's own actual result authoritative.
pub(super) fn for_create(common: &Common) -> Result<Option<PlatformSpec>> {
    let chosen = if let Some(path) = &common.db_path {
        if common.platform.is_some() {
            common.platform
        } else {
            let settings = common.settings.as_deref().map(read_settings).transpose()?;
            let legacy = settings_platform_build(&settings)?
                .map(|build| crate::platform::parse(&build.to_string()))
                .transpose()?;
            let data = ibcmd_filedb::data_file(&absolute_path(path)?);
            let directory = data.parent().unwrap_or(&data).display().to_string();
            named_file_platform(None, legacy, &directory, || {
                Settings::load(common.native_config.as_deref())
            })?
        }
    } else {
        let config = postgres_apply::resolve(common)?;
        if !crate::infobase::is_postgres(&config.dbms) {
            crate::infobase::ensure_mssql(&config.dbms)?;
        }
        existing_platform(common, &config)?
    };
    if let Some(platform) = chosen {
        as_profile(platform)?;
    }
    Ok(chosen)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::InfobaseConfigSourceVersion;
    use crate::settings::{ENV_PLATFORM, SettingsSources};
    use std::path::PathBuf;

    fn synthetic_settings(env_platform: Option<&str>, executable: Option<PathBuf>) -> Settings {
        let env = |name: &str| {
            if name == ENV_PLATFORM {
                env_platform.map(str::to_owned)
            } else {
                None
            }
        };
        Settings::from_sources(&SettingsSources {
            env: &env,
            executable,
            current_dir: None,
            app_data: None,
            native_config: None,
        })
        .unwrap()
    }

    #[test]
    fn defaults_and_executable_hints_do_not_name_the_target() {
        for executable in [
            None,
            Some(PathBuf::from(
                "C:/Program Files/1cv8/8.5.1.1529/bin/ibcmd-rs.exe",
            )),
        ] {
            assert_eq!(
                named_platform(None, None, None, || Ok(synthetic_settings(
                    None, executable
                )))
                .unwrap(),
                None
            );
        }
    }

    #[test]
    fn explicit_cli_and_legacy_precede_environment() {
        let old = crate::platform::parse("8.3.27.2214").unwrap();
        let modern = crate::platform::parse("8.5.1.1529").unwrap();
        assert_eq!(
            named_platform(Some(old), Some(modern), None, || panic!(
                "must not load lower settings"
            ))
            .unwrap(),
            Some(old)
        );
        assert_eq!(
            named_platform(None, Some(modern), None, || panic!(
                "must not load lower settings"
            ))
            .unwrap(),
            Some(modern)
        );
        let selected = named_platform(None, None, None, || {
            Ok(synthetic_settings(Some("8.5.1.1529"), None))
        })
        .unwrap();
        assert_eq!(selected, Some(modern));
        assert_eq!(
            as_profile(selected.unwrap()).unwrap(),
            BootstrapProfile::Platform85
        );
    }

    #[test]
    fn xml_only_settings_do_not_select_postgres_physical_target() {
        let mut common = Common {
            dbms: Some("PostgreSQL".into()),
            db_server: Some("127.0.0.1:1".into()),
            db_name: Some("synthetic".into()),
            db_user: Some("synthetic".into()),
            db_pwd: Some("synthetic".into()),
            ..Default::default()
        };
        for version in [
            None,
            Some(InfobaseConfigSourceVersion::V2_20),
            Some(InfobaseConfigSourceVersion::V2_21),
        ] {
            common.source_version = version;
            let config = postgres_apply::resolve(&common).unwrap();
            assert_eq!(
                existing_platform_with(&common, &config, || Ok(synthetic_settings(None, None)))
                    .unwrap(),
                None
            );
        }
        for (build, profile) in [
            ("8.3.27.2214", BootstrapProfile::Platform83),
            ("8.5.1.1529", BootstrapProfile::Platform85),
        ] {
            common.platform = Some(crate::platform::parse(build).unwrap());
            let config = postgres_apply::resolve(&common).unwrap();
            assert_eq!(
                existing_platform_with(&common, &config, || panic!("explicit flag"))
                    .unwrap()
                    .map(as_profile)
                    .transpose()
                    .unwrap(),
                Some(profile)
            );
        }
    }

    #[test]
    fn matching_database_bindings_precede_environment_and_global_file() {
        struct Scratch(PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(self.0.join("ibcmd-rs.toml"));
                let _ = std::fs::remove_dir(&self.0);
            }
        }
        let dir = Scratch(std::env::temp_dir().join(format!(
            "ibcmd-first-profile-settings-{}",
            uuid::Uuid::new_v4()
        )));
        std::fs::create_dir(&dir.0).unwrap();
        std::fs::write(dir.0.join("ibcmd-rs.toml"), "platform = \"8.3.27.2214\"\n[[database]]\nserver = \"pg-lab\"\nname = \"app\"\nplatform = \"8.5.1.1529\"\n").unwrap();
        let env = |name: &str| (name == ENV_PLATFORM).then(|| "8.3.27.2214".to_owned());
        let settings = Settings::from_sources(&SettingsSources {
            env: &env,
            executable: None,
            current_dir: Some(dir.0.clone()),
            app_data: None,
            native_config: None,
        })
        .unwrap();
        let selected = named_platform(
            None,
            None,
            DatabaseTarget::new(Some("pg-lab"), "app"),
            || Ok(settings.clone()),
        )
        .unwrap();
        assert_eq!(
            selected.map(as_profile).transpose().unwrap(),
            Some(BootstrapProfile::Platform85)
        );
        let selected = named_platform(
            None,
            None,
            DatabaseTarget::new(Some("other"), "app"),
            || Ok(settings),
        )
        .unwrap();
        assert_eq!(
            selected.map(as_profile).transpose().unwrap(),
            Some(BootstrapProfile::Platform83)
        );

        let normal = r"F:\first-profile-fixture";
        let canonical = r"\\?\F:\first-profile-fixture";
        std::fs::write(dir.0.join("ibcmd-rs.toml"), format!(
            "[[database]]\nname = {}\nplatform = \"8.5.1.1529\"\n[[database]]\nname = {}\nplatform = \"8.3.27.2214\"\n",
            serde_json::to_string(normal).unwrap(), serde_json::to_string(canonical).unwrap()
        )).unwrap();
        let settings = Settings::from_sources(&SettingsSources {
            env: &env,
            executable: None,
            current_dir: Some(dir.0.clone()),
            app_data: None,
            native_config: None,
        })
        .unwrap();
        assert!(named_file_platform(None, None, canonical, || Ok(settings)).is_err());
    }
}
