//! Admission of the first main publication in a real locked File environment.

use anyhow::{Context, Result, ensure};
use ibcmd_filedb::WriteSession;

use crate::{
    restructure::schema::{DbSchema, physical_tables},
    snapshot::ConfigurationSnapshot,
};

// The independently retained core schema used by own infobase creation. An
// untrusted target description cannot prove that an empty registry is native.
pub(super) const CORE_SCHEMA: &[u8] =
    include_bytes!("../../../../docs/apply/evidence/native-create-8.3.27/DBSchema.txt");

pub(super) fn require_environment(
    session: &mut WriteSession,
    source: &ConfigurationSnapshot,
) -> Result<()> {
    ensure!(
        source.schema_storage.iter().all(|row| row.id == 0),
        "first File publication has unresolved non-main schema state"
    );
    session.validate_table_layouts(&[
        "CONFIGCAS",
        "CONFIGCASSAVE",
        "_EXTENSIONSINFO",
        "_EXTENSIONSINFONGS",
        "_EXTENSIONSRESTRUCT",
        "_EXTENSIONSRESTRUCTNGS",
    ])?;
    for table in ["CONFIGCAS", "CONFIGCASSAVE"] {
        // config_rows checks the native CONFIG-family field layout and reads
        // actual records; a header count is not used as evidence of emptiness.
        ensure!(
            session.config_rows(table)?.is_empty(),
            "first File publication has unresolved {table} extension state"
        );
    }
    let schema = DbSchema::parse(CORE_SCHEMA)?;
    for name in [
        "ExtensionsInfo",
        "ExtensionsInfoNGS",
        "ExtensionsRestruct",
        "ExtensionsRestructNGS",
    ] {
        let view = schema.view(
            schema
                .position(name)
                .with_context(|| format!("initial schema has no {name}"))?,
        )?;
        let expected = super::tables::definitions(CORE_SCHEMA, &physical_tables(&view)?)?;
        for definition in expected {
            let native_name = definition.name.to_uppercase();
            let actual = session
                .table(&native_name)
                .with_context(|| format!("first File publication lacks {native_name}"))?;
            ensure!(
                actual.fields == definition.fields && actual.indexes == definition.indexes,
                "first File publication has an unsupported {native_name} registry layout"
            );
            ensure!(
                session.rows(&native_name)?.is_empty(),
                "first File publication has unresolved {native_name} extension state"
            );
        }
    }
    Ok(())
}
