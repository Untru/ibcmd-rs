//! The export of an infobase whose `Config` table holds no row (#469): one
//! right after `ibcmd infobase create`. The platform exports the default
//! configuration it makes up for it -- `Configuration.xml`, one language and
//! an empty `ConfigDumpInfo.xml` -- with uuids it draws anew at each export
//! (two exports of one empty infobase differ in them alone).
//!
//! The templates are those exports with the uuids and the language taken
//! out: 8.3.27.2214 (Designer `/DumpConfigToFiles`) and 8.5.1.1529 (`ibcmd
//! infobase config export`), interface language Russian; the English
//! variant is 8.5.1.1150's on Linux (`tests/fixtures/file-infobase`).
//! Neither the locale of the infobase nor anything stored in it picks the
//! language: `--locale=en_US` and `--locale=de_DE` infobases exported from a
//! Russian interface give `Русский` as well.

use std::{env, fs, path::Path};

use anyhow::{Context, Result, bail};

use super::output_writer::OutputWriter;
use crate::legacy_version::InfobaseConfigSourceVersion;

struct Templates {
    configuration: &'static str,
    language: &'static str,
    config_dump_info: &'static str,
}

const V2_17: Templates = Templates {
    configuration: include_str!("empty_configuration/Configuration_8_3_24.xml"),
    language: include_str!("empty_configuration/Language_8_3_24.xml"),
    config_dump_info: include_str!(
        "../../../../tests/fixtures/native-export-commands/empty-info-2.17.xml"
    ),
};

const V2_18: Templates = Templates {
    configuration: include_str!("empty_configuration/Configuration_8_3_25.xml"),
    language: include_str!("empty_configuration/Language_8_3_25.xml"),
    config_dump_info: include_str!(
        "../../../../tests/fixtures/native-export-commands/empty-info-2.18.xml"
    ),
};

const V2_19: Templates = Templates {
    configuration: include_str!("empty_configuration/Configuration_8_3_26.xml"),
    language: include_str!("empty_configuration/Language_8_3_26.xml"),
    config_dump_info: include_str!(
        "../../../../tests/fixtures/native-export-commands/empty-info-2.19.xml"
    ),
};

const V2_20: Templates = Templates {
    configuration: include_str!("empty_configuration/Configuration_8_3_27.xml"),
    language: include_str!("empty_configuration/Language_8_3_27.xml"),
    config_dump_info: include_str!("empty_configuration/ConfigDumpInfo_8_3_27.xml"),
};

const V2_21: Templates = Templates {
    configuration: include_str!("empty_configuration/Configuration_8_5_1.xml"),
    language: include_str!("empty_configuration/Language_8_5_1.xml"),
    config_dump_info: include_str!("empty_configuration/ConfigDumpInfo_8_5_1.xml"),
};

/// The default configuration's words in one interface language.
pub(super) struct Language {
    configuration_name: &'static str,
    script_variant: &'static str,
    name: &'static str,
    code: &'static str,
}

const RUSSIAN: Language = Language {
    configuration_name: "Конфигурация",
    script_variant: "Russian",
    name: "Русский",
    code: "ru",
};

const ENGLISH: Language = Language {
    configuration_name: "Configuration",
    script_variant: "English",
    name: "English",
    code: "en",
};

/// Writes the default configuration into `output_dir`.
pub(super) fn write(
    output: &OutputWriter,
    output_dir: &Path,
    source_version: InfobaseConfigSourceVersion,
    language: &Language,
) -> Result<()> {
    let templates = match source_version {
        InfobaseConfigSourceVersion::V2_17 => &V2_17,
        InfobaseConfigSourceVersion::V2_18 => &V2_18,
        InfobaseConfigSourceVersion::V2_19 => &V2_19,
        InfobaseConfigSourceVersion::V2_20 => &V2_20,
        InfobaseConfigSourceVersion::V2_21 => &V2_21,
    };
    let mut configuration = templates
        .configuration
        .replace("@CONFIGURATION@", &fresh_uuid())
        .replace("@NAME@", language.configuration_name)
        .replace("@SCRIPT@", language.script_variant)
        .replace("@LANGUAGE@", language.name);
    // Seven contained objects (the configuration's own modules and
    // interfaces), each with an object id of its own.
    for index in 1..=7 {
        configuration = configuration.replace(&format!("@OBJECT{index}@"), &fresh_uuid());
    }
    let language_xml = templates
        .language
        .replace("@UUID@", &fresh_uuid())
        .replace("@LANGUAGE@", language.name)
        .replace("@CODE@", language.code);
    output.write(
        output_dir.join("Configuration.xml"),
        configuration.into_bytes(),
    )?;
    output.write(
        output_dir
            .join("Languages")
            .join(format!("{}.xml", language.name)),
        language_xml.into_bytes(),
    )?;
    output.write(
        output_dir.join("ConfigDumpInfo.xml"),
        templates.config_dump_info.as_bytes().to_vec(),
    )?;
    Ok(())
}

fn fresh_uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Resolve the portable override, the selected 1C context, then the OS language.
pub(super) fn interface_language() -> Result<&'static Language> {
    if let Ok(value) = env::var("IBCMD_RS_LANGUAGE") {
        let value = value.trim();
        if !value.is_empty() {
            return Ok(if value.to_ascii_lowercase().starts_with(RUSSIAN.code) {
                &RUSSIAN
            } else {
                &ENGLISH
            });
        }
    }

    if let Some(path) = env::var_os("IBCMD_RS_1C_CONF").filter(|path| !path.is_empty()) {
        let path = Path::new(&path);
        let settings = fs::read_to_string(path)
            .with_context(|| format!("reading IBCMD_RS_1C_CONF ({})", path.display()))?;
        if let Some(language) = configured_language(&settings)
            .with_context(|| format!("invalid IBCMD_RS_1C_CONF ({})", path.display()))?
        {
            return Ok(language);
        }
    }

    Ok(if system_language_is_russian() {
        &RUSSIAN
    } else {
        &ENGLISH
    })
}

fn configured_language(settings: &str) -> Result<Option<&'static Language>> {
    let mut language = None;
    for (key, value) in settings
        .trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|line| line.split_once('='))
    {
        if key.trim().eq_ignore_ascii_case("SystemLanguage")
            && language.replace(value.trim()).is_some()
        {
            bail!("duplicate SystemLanguage");
        }
    }

    match language {
        Some(value) if value.eq_ignore_ascii_case(RUSSIAN.code) => Ok(Some(&RUSSIAN)),
        Some(value) if value.eq_ignore_ascii_case(ENGLISH.code) => Ok(Some(&ENGLISH)),
        Some(value) if value.eq_ignore_ascii_case("System") => Ok(None),
        None => Ok(None),
        Some(_) => bail!("SystemLanguage must be RU, EN, or System"),
    }
}

#[cfg(windows)]
fn system_language_is_russian() -> bool {
    // LANG_RUSSIAN, the primary language of the LANGID.
    const LANG_RUSSIAN: u16 = 0x19;
    let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    id & 0x3ff == LANG_RUSSIAN
}

#[cfg(not(windows))]
fn system_language_is_russian() -> bool {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
        .is_some_and(|value| value.to_ascii_lowercase().starts_with(RUSSIAN.code))
}
