//! Explicit target-platform selection shared by the first File and PostgreSQL
//! publication routes. A source XML dialect or a compatibility mode cannot
//! determine the physical target, particularly for older-compatible 8.5 bases.

use anyhow::{Result, bail, ensure};
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;
use std::borrow::Cow;

use super::{Common, postgres_apply};
use crate::infobase::{ConnectionConfig, absolute_path, read_settings, settings_platform_build};
use crate::platform::PlatformSpec;
use crate::settings::{
    DatabaseTarget, PlatformHint, SettingSource, Settings, resolve_platform_with_source,
};

pub(crate) fn named_platform(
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
    crate::platform::require_apply_profile(platform)?;
    match platform.release() {
        [8, 3, 27] => Ok(BootstrapProfile::Platform83),
        [8, 5, 1] => Ok(BootstrapProfile::Platform85),
        [8, 5, 4] => Ok(BootstrapProfile::Platform854),
        _ => bail!("first-publication profile is not represented for {platform}"),
    }
}

fn windows_volume(name: &str) -> bool {
    matches!(name.as_bytes(), [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic())
}

fn ordinary_windows_component(component: &str) -> bool {
    // Verbatim paths can name entries that the conventional Win32 spelling
    // normalizes or interprets as devices. Do not infer an alias for them.
    let stem = component
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    !component.is_empty()
        && !component.ends_with(['.', ' '])
        && !component.contains(['/', ':', '<', '>', '"', '|', '?', '*'])
        && !component.chars().any(char::is_control)
        && !matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        && !stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|suffix| {
                matches!(suffix.as_bytes(), [b'1'..=b'9']) || matches!(suffix, "¹" | "²" | "³")
            })
}

fn ordinary_windows_absolute(name: &str) -> bool {
    let (tail, unc) = if windows_volume(name) {
        (&name[3..], false)
    } else if let Some(tail) = name.strip_prefix(r"\\") {
        (tail, true)
    } else {
        return false;
    };
    if tail.is_empty() {
        return !unc;
    }
    let mut parts = tail.strip_suffix('\\').unwrap_or(tail).split('\\');
    (!unc || parts.clone().count() >= 2) && parts.all(ordinary_windows_component)
}

fn file_binding_names(name: &str) -> Vec<Cow<'_, str>> {
    // Windows canonicalize uses verbatim volume/UNC prefixes on existing
    // paths; before create a missing path still has its conventional name.
    // Look up both spellings in either direction, never changing the IO path.
    let mut names = vec![Cow::Borrowed(name)];
    let verbatim = name.strip_prefix(r"\\?\");
    let conventional = match verbatim {
        Some(path)
            if path
                .get(..4)
                .is_some_and(|p| p.eq_ignore_ascii_case(r"UNC\")) =>
        {
            Cow::Owned(format!(r"\\{}", &path[4..]))
        }
        Some(path) if windows_volume(path) => Cow::Borrowed(path),
        Some(_) => return names,
        // A POSIX-rooted spelling (including //) is never a Windows alias
        // on a non-Windows host. Ordinary Windows drive paths may use '/'.
        None if name.contains('/') && (cfg!(windows) || !name.starts_with('/')) => {
            Cow::Owned(name.replace('/', "\\"))
        }
        None => Cow::Borrowed(name),
    };
    if !ordinary_windows_absolute(&conventional) {
        return names;
    }
    if conventional.as_ref() != name {
        names.push(conventional.clone());
    }
    if verbatim.is_none() {
        let alias = if let Some(unc) = conventional.strip_prefix(r"\\") {
            format!(r"\\?\UNC\{unc}")
        } else {
            format!(r"\\?\{conventional}")
        };
        names.push(Cow::Owned(alias));
    }
    names
}

pub(crate) fn named_file_platform(
    flag: Option<PlatformSpec>,
    legacy: Option<PlatformSpec>,
    name: &str,
    load: impl FnOnce() -> Result<Settings>,
) -> Result<Option<PlatformSpec>> {
    if let Some(platform) = flag.or(legacy) {
        return Ok(Some(platform));
    }
    let settings = load()?;
    let mut bound = None;
    for name in file_binding_names(name) {
        if let Some(candidate) =
            DatabaseTarget::new(None, &name).and_then(|target| settings.database_binding(target))
        {
            ensure!(
                bound.is_none_or(|platform| platform == candidate.value),
                "conflicting target platform bindings for equivalent File paths"
            );
            bound = Some(candidate.value);
        }
    }
    if bound.is_some() {
        return Ok(bound);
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

pub(super) fn existing_platform(
    common: &Common,
    config: &ConnectionConfig,
) -> Result<Option<PlatformSpec>> {
    let target = existing_platform_with(common, config, || {
        Settings::load(common.native_config.as_deref())
    })?;
    if let Some(platform) = target {
        crate::platform::require_apply_profile(platform)?;
    }
    ensure!(
        config.file_infobase.is_some() || !target.is_some_and(|p| p.release() == [8, 5, 4]),
        "8.5.4 first publication requires a file database"
    );
    Ok(target)
}

pub(super) fn for_existing(
    common: &Common,
    config: &ConnectionConfig,
) -> Result<Option<BootstrapProfile>> {
    let target = existing_platform(common, config)?;
    target.map(as_profile).transpose()
}

/// Resolve the declared target once; retain exact structural build separately
/// from its coarse XML/physical family, including explicit settings bindings.
pub(super) fn for_existing_file(
    common: &Common,
    config: &ConnectionConfig,
) -> Result<(
    Option<BootstrapProfile>,
    Option<ibcmd_config_apply::portable::ExistingStructuralBuild>,
    Option<PlatformSpec>,
)> {
    let target = existing_platform(common, config)?;
    Ok((
        target.map(as_profile).transpose()?,
        structural_build_for(target),
        target,
    ))
}

fn structural_build_for(
    target: Option<PlatformSpec>,
) -> Option<ibcmd_config_apply::portable::ExistingStructuralBuild> {
    use crate::mssql_platform_profile::MssqlNativePlatformProfile as Native;
    use ibcmd_config_apply::portable::ExistingStructuralBuild as Build;
    match target?.native_profile()? {
        Native::Platform8_3_27_2214 => Some(Build::Platform83_2214),
        Native::Platform8_5_1_1529 => Some(Build::Platform85_1529),
        _ => None,
    }
}

/// Use the same path aliases and precedence for plain create, CF load and apply.
pub(crate) fn configured_file_platform(
    path: &std::path::Path,
    settings_path: Option<&std::path::Path>,
    native_config: Option<&std::path::Path>,
) -> Result<Option<PlatformSpec>> {
    let settings = settings_path.map(read_settings).transpose()?;
    let legacy = settings_platform_build(&settings)?
        .map(|build| crate::platform::parse(&build.to_string()))
        .transpose()?;
    let data = ibcmd_filedb::data_file(&absolute_path(path)?);
    let directory = data.parent().unwrap_or(&data).display().to_string();
    named_file_platform(None, legacy, &directory, || Settings::load(native_config))
}

/// Bind explicitly configured targets before create writes an infobase. When
/// nothing names the target, keep create's own actual result authoritative.
pub(super) fn for_create(common: &Common) -> Result<Option<PlatformSpec>> {
    let chosen = if let Some(path) = &common.db_path {
        if common.platform.is_some() {
            common.platform
        } else {
            configured_file_platform(
                path,
                common.settings.as_deref(),
                common.native_config.as_deref(),
            )?
        }
    } else {
        let config = postgres_apply::resolve(common)?;
        if !crate::infobase::is_postgres(&config.dbms) {
            crate::infobase::ensure_mssql(&config.dbms)?;
            // create_args normalizes named instances. Check the binding under
            // that spelling too, without changing the existing selection order.
            if common.platform.is_none()
                && config
                    .legacy_adapter
                    .version_axes()
                    .platform_build()
                    .is_none()
                && config.db_server.contains('/')
            {
                let server = super::sql_server_name(&config.db_server);
                let settings = Settings::load(common.native_config.as_deref())?;
                if let Some(bound) = DatabaseTarget::new(Some(&server), &config.db_name)
                    .and_then(|target| settings.database_binding(target))
                {
                    crate::platform::require_apply_profile(bound.value)?;
                }
            }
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
    fn file_structural_name_policy_preserves_exact_build_selection() {
        use ibcmd_config_apply::portable::ExistingStructuralBuild as Build;
        assert_eq!(
            structural_build_for(Some(crate::platform::parse("8.5.1.1529").unwrap())),
            Some(Build::Platform85_1529)
        );
        assert_eq!(
            structural_build_for(Some(crate::platform::parse("8.3.27.2214").unwrap())),
            Some(Build::Platform83_2214)
        );
        for value in ["8.3.27", "8.5.1.1150", "8.5.1"] {
            assert_eq!(
                structural_build_for(Some(crate::platform::parse(value).unwrap())),
                None
            );
        }
        assert_eq!(structural_build_for(None), None);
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
    fn first_publication_requires_more_than_format_evidence() {
        for (release, build) in [("8.5.1", "8.5.1.1621"), ("8.5.4", "8.5.4.2145")] {
            let selected = named_platform(None, None, None, || {
                Ok(synthetic_settings(Some(build), None))
            })
            .unwrap()
            .unwrap();
            let error = as_profile(selected).unwrap_err();
            assert!(error.to_string().contains(build));
            let common = Common {
                db_path: Some("synthetic".into()),
                platform: Some(selected),
                ..Default::default()
            };
            let error = for_create(&common).unwrap_err();
            assert!(error.to_string().contains(build));
            let release = crate::platform::parse(release).unwrap();
            as_profile(release).unwrap();
            let common = Common {
                platform: Some(release),
                ..common
            };
            assert_eq!(for_create(&common).unwrap(), Some(release));
        }
        as_profile(crate::platform::parse("8.5.4.2072").unwrap()).unwrap();
    }

    #[test]
    fn postgres_cannot_use_the_file_only_854_profile() {
        let common = Common {
            dbms: Some("PostgreSQL".into()),
            db_server: Some("127.0.0.1:1".into()),
            db_name: Some("synthetic".into()),
            platform: Some(crate::platform::parse("8.5.4.2072").unwrap()),
            ..Default::default()
        };
        let config = postgres_apply::resolve(&common).unwrap();
        let error = for_existing_file(&common, &config).unwrap_err();
        assert!(error.to_string().contains("requires a file database"));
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
    fn file_binding_names_are_symmetric_for_windows_volume_and_unc_paths() {
        for (normal, verbatim) in [
            (r"F:\first-profile-fixture", r"\\?\F:\first-profile-fixture"),
            (
                r"\\server\share\first-profile-fixture",
                r"\\?\UNC\server\share\first-profile-fixture",
            ),
        ] {
            assert_eq!(file_binding_names(normal), vec![normal, verbatim]);
            assert_eq!(file_binding_names(verbatim), vec![verbatim, normal]);
        }
        assert_eq!(
            file_binding_names("F:/first-profile-fixture"),
            vec![
                "F:/first-profile-fixture",
                r"F:\first-profile-fixture",
                r"\\?\F:\first-profile-fixture"
            ]
        );
        // These are not conventional/extended aliases of the same ordinary
        // absolute path. Match the original name only.
        for name in [
            "/var/ib/first-profile-fixture",
            r"F:first-profile-fixture",
            r"\\.\F:\first-profile-fixture",
            r"\\?\Volume{custom}\first-profile-fixture",
            r"\\?\UNC\server",
            r"\\?\F:\first-profile-fixture.",
            r"\\?\F:\first-profile-fixture ",
            r"\\?\F:\first-profile-fixture\..\other",
            r"\\?\F:\NUL",
            r"\\?\F:\COM1.foo",
        ] {
            assert_eq!(file_binding_names(name), vec![name]);
        }
        #[cfg(not(windows))]
        assert_eq!(file_binding_names("//server/share"), vec!["//server/share"]);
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

        let load = || {
            Settings::from_sources(&SettingsSources {
                env: &env,
                executable: None,
                current_dir: Some(dir.0.clone()),
                app_data: None,
                native_config: None,
            })
        };
        let modern = crate::platform::parse("8.5.1.1529").unwrap();
        for (normal, verbatim) in [
            (r"F:\first-profile-fixture", r"\\?\F:\first-profile-fixture"),
            (
                r"\\server\share\first-profile-fixture",
                r"\\?\UNC\server\share\first-profile-fixture",
            ),
        ] {
            for (target, binding) in [(normal, verbatim), (verbatim, normal)] {
                std::fs::write(dir.0.join("ibcmd-rs.toml"), format!(
                    "platform = \"8.3.27.2214\"\n[[database]]\nname = {}\nplatform = \"8.5.1.1529\"\n",
                    serde_json::to_string(binding).unwrap()
                )).unwrap();
                assert_eq!(
                    named_file_platform(None, None, target, load).unwrap(),
                    Some(modern)
                );
            }
            std::fs::write(dir.0.join("ibcmd-rs.toml"), format!(
                "[[database]]\nname = {}\nplatform = \"8.5.1.1529\"\n[[database]]\nname = {}\nplatform = \"8.3.27.2214\"\n",
                serde_json::to_string(normal).unwrap(), serde_json::to_string(verbatim).unwrap()
            )).unwrap();
            for target in [normal, verbatim] {
                assert!(named_file_platform(None, None, target, load).is_err());
                assert_eq!(
                    named_file_platform(Some(modern), None, target, || panic!("explicit flag"))
                        .unwrap(),
                    Some(modern)
                );
            }
        }
    }
}
