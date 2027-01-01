//! The platform registry: the `ibcmd-platform-spec` crate's `platform`, at
//! its old path. The process-wide export platform
//! (`note_export_platform`, `export_writes_default_button_importance`)
//! keeps its one owner there.
//!
//! The public names are listed, not globbed: the crate made three of its
//! crate-visible functions `#[doc(hidden)] pub` for the root, one of them
//! only under its `test-fixtures` feature, which the root's dev-dependency
//! turns on for every test build (the integration tests' too). A glob would
//! re-export that one publicly in those builds, where a crate-visible
//! `#[cfg(test)]` re-export, active only in the root's unit tests, cannot
//! shadow it. The three are re-exported crate-visibly instead.

pub use ibcmd_platform_spec::platform::{
    CONSTANT_DEFAULT_BUTTON_IMPORTANCE, CONSTANT_FEATURE_PREFIX, CONSTANT_FORM_LAYOUT,
    CONSTANT_XML_FORMAT, FEATURE_PALETTE_COLORS, FormLayout, PLATFORM_FLAG_HELP, Platform,
    PlatformFeature, PlatformSpec, XmlFormat, export_writes_default_button_importance,
    feature_uuid, for_native_profile, for_xml_version, known, note_export_platform, parse,
    parse_flag,
};

pub(crate) fn require_apply_profile(platform: PlatformSpec) -> anyhow::Result<()> {
    if platform.has_only_format_evidence() {
        let advice = if platform.release() == [8, 5, 4] {
            "Для применения подготовленной конфигурации из хранилища объектов или классической базы используйте штатный config apply. \
             В новой файловой базе штатный config apply не увидит конфигурацию из CONFIGSAVE. \
             Создайте базу отдельно и выполните полный импорт XML."
        } else {
            "Для конфигурации, подготовленной штатными средствами, используйте штатный config apply."
        };
        anyhow::bail!(
            "Для сборки {platform} подтверждена только работа с XML и .cf. ibcmd-rs не применяет конфигурацию на этой сборке. {advice}"
        );
    }
    Ok(())
}

pub(crate) use ibcmd_platform_spec::platform::{clear_export_platform, of_xml_dialect};
// The tests' per-thread override of the export platform (the crate's
// `test-fixtures` feature).
#[cfg(test)]
#[expect(
    unused_imports,
    reason = "the root keeps the path; its one reader, the exporter, names the crate"
)]
pub(crate) use ibcmd_platform_spec::platform::with_export_default_button_importance;
