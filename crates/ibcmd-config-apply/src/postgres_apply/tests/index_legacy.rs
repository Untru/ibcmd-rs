use super::super::*;
use crate::sql::postgres::PgTarget;
use anyhow::Context as _;
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;
use std::{
    fs,
    path::{Path, PathBuf},
};

fn environment() -> Result<(PgClient, Options)> {
    Ok((
        PgClient::new(PgTarget::new(
            &std::env::var("IBCMD_RS_PG_TEST_SERVER")?,
            &std::env::var("IBCMD_RS_PG_TEST_DATABASE")?,
            Some(&std::env::var("IBCMD_RS_PG_TEST_USER")?),
            None,
        )?),
        Options {
            bootstrap: BootstrapOptions {
                profile: match std::env::var("IBCMD_RS_PG_TEST_PROFILE")?.as_str() {
                    "83" => BootstrapProfile::Platform83,
                    "85" => BootstrapProfile::Platform85,
                    _ => anyhow::bail!("explicit profile required"),
                },
                ..Default::default()
            },
            recovery_root: std::env::var_os("IBCMD_RS_PG_TEST_RECOVERY")
                .unwrap()
                .into(),
            rehearse: false,
        },
    ))
}
fn strip(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(fields) => {
            fields.remove("index_types");
            fields.remove("catalog_facts");
            for value in fields.values_mut() {
                strip(value);
            }
        }
        serde_json::Value::Array(values) => {
            for value in values {
                strip(value);
            }
        }
        _ => {}
    }
}
fn legacy(original: &Path, source: &crate::snapshot::ConfigurationSnapshot) -> Result<PathBuf> {
    let dir = original
        .parent()
        .unwrap()
        .join(format!("legacy-{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir(&dir)?;
    for name in ["rows.pack", "postimage.json"] {
        fs::copy(original.join(name), dir.join(name))?;
    }
    let mut post: serde_json::Value =
        serde_json::from_reader(fs::File::open(dir.join("postimage.json"))?)?;
    strip(&mut post);
    serde_json::to_writer(fs::File::create(dir.join("postimage.json"))?, &post)?;
    let mut manifest: serde_json::Value =
        serde_json::from_reader(fs::File::open(original.join("manifest.json"))?)?;
    strip(&mut manifest);
    let context: PhysicalContext = serde_json::from_value(manifest["physical_context"].clone())?;
    manifest["physical_binding"] = context.binding(source)?.into();
    serde_json::to_writer(fs::File::create(dir.join("manifest.json"))?, &manifest)?;
    Ok(dir)
}
fn physical(client: &PgClient) -> Result<Vec<physical::TableState>> {
    client.with_session(|c| {
        let names = physical::relations(c)?;
        physical::preserved(c, &names)
    })
}

#[test]
#[ignore = "requires an explicitly selected disposable own-created first PostgreSQL stage"]
fn legacy_first_recovery_without_index_proof_refuses_destruction() -> Result<()> {
    let (client, options) = environment()?;
    let source = client.with_session(read)?;
    ensure!(source.validate()?.is_first_application());
    let report = apply(&client, &options)?;
    ensure!(report.executed && report.created_tables > 0);
    let artifact = legacy(report.recovery_dir.as_ref().unwrap(), &source)?;
    let before = client.with_session(read)?.fingerprint()?;
    let definitions = physical(&client)?;
    let error = recover(&client, &artifact).unwrap_err();
    ensure!(
        format!("{error:#}").contains("lacks index-owned type proof"),
        "wrong legacy refusal: {error:#}"
    );
    ensure!(
        client.with_session(read)?.fingerprint()? == before && physical(&client)? == definitions
    );
    Ok(())
}

#[test]
#[ignore = "requires an explicitly selected disposable genuine module-only PostgreSQL stage"]
fn legacy_body_recovery_preserves_unmodified_type_objects_without_drop() -> Result<()> {
    let (client, options) = environment()?;
    client.with_session(|c|c.query("CREATE TABLE public.ibcmd_legacy_type_control(id integer NOT NULL, second integer NOT NULL); INSERT INTO public.ibcmd_legacy_type_control VALUES(1,2); CREATE UNIQUE INDEX ibcmd_legacy_type_index ON public.ibcmd_legacy_type_control(id,second)",&mut |_|Ok(())))?;
    let source = client.with_session(read)?;
    ensure!(!source.validate()?.is_first_application() && !source.staged.is_empty());
    let report = apply(&client, &options)?;
    ensure!(report.executed && report.created_tables == 0 && report.rebuilt_tables == 0);
    let artifact = legacy(report.recovery_dir.as_ref().unwrap(), &source)?;
    client.with_session(|c| {
        c.query(
            "COMMENT ON TYPE public.ibcmd_legacy_type_index IS 'later body-only type annotation'",
            &mut |_| Ok(()),
        )
    })?;
    let definitions = physical(&client)?;
    recover(&client, &artifact)?;
    ensure!(client.with_session(read)?.fingerprint()? == source.fingerprint()?);
    ensure!(
        physical(&client)? == definitions,
        "nondestructive legacy recovery changed an index type object"
    );
    Ok(())
}

#[test]
#[ignore = "requires an explicitly selected disposable body publication and authentic old-binary recovery artifact"]
fn authentic_old_body_artifact_recovers_without_catalog_destruction() -> Result<()> {
    let (client, _) = environment()?;
    let artifact = PathBuf::from(
        std::env::var_os("IBCMD_RS_PG_LEGACY_ARTIFACT")
            .context("old-binary artifact path required")?,
    );
    // Loading verifies the original producer's physical binding hash without
    // rewriting its source, metadata, manifest or context serialization.
    let saved = recovery::load(&artifact)?;
    ensure!(saved.created.is_empty() && saved.structural.is_none());
    client.with_session(|c|c.query("COMMENT ON TYPE public.ibcmd_legacy_type_index IS 'authentic old body artifact later annotation'",&mut |_|Ok(())))?;
    let before = physical(&client)?;
    recover(&client, &artifact)?;
    ensure!(client.with_session(read)?.fingerprint()? == saved.source.fingerprint()?);
    ensure!(
        physical(&client)? == before,
        "old body artifact changed current persistent metadata"
    );
    Ok(())
}
