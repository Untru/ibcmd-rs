//! External fixture driver stages two strictly verified CFs with the own loader.
use super::*;
use std::path::PathBuf;

fn artifact(options: &Options, name: &str) -> Result<PathBuf> {
    Ok(serde_json::from_reader::<_, String>(std::fs::File::open(
        options.recovery_root.join(format!("probe-{name}.json")),
    )?)?
    .into())
}

fn remember(options: &Options, name: &str, report: &postgres_apply::Report) -> Result<()> {
    serde_json::to_writer(
        std::fs::File::create(options.recovery_root.join(format!("probe-{name}.json")))?,
        report.recovery_dir.as_ref().unwrap(),
    )?;
    Ok(())
}

#[test]
#[ignore = "requires a disposable own-loaded width20 to40 stage; external driver stages width80 afterward"]
fn publish_first_generation_for_successor_case() -> Result<()> {
    let (client, options) = negative::environment()?;
    seed(&client)?;
    let first = postgres_apply::apply(&client, &options)?;
    ensure!(first.executed && first.retained_generation.is_some());
    remember(&options, "A", &first)
}

#[test]
#[ignore = "requires first-generation probe artifact and a strictly own-loaded width40 to80 stage"]
fn next_structural_publication_requires_resolving_conflicting_owned_generation() -> Result<()> {
    let (client, options) = negative::environment()?;
    let before = identity(&client)?;
    let definitions = negative::catalogs(&client)?;
    let source = negative::fingerprint(&client)?;
    let attempt = postgres_apply::apply(&client, &options);
    if let Ok(report) = &attempt {
        remember(&options, "B", report)?;
    }
    ensure!(
        attempt.is_err(),
        "second structural publication silently invalidated pending owned generation lifecycle"
    );
    let error = format!("{:#}", attempt.unwrap_err());
    ensure!(
        error.contains("retained") && error.contains("finalize"),
        "wrong successor refusal: {error}"
    );
    ensure!(
        identity(&client)? == before
            && negative::catalogs(&client)? == definitions
            && negative::fingerprint(&client)? == source,
        "successor refusal changed source or a retained generation"
    );
    Ok(())
}

#[test]
#[ignore = "historical red probe only: both successive public generations were actually committed"]
fn stale_predecessor_finalize_refuses_after_actual_successor() -> Result<()> {
    let (client, options) = negative::environment()?;
    let before = identity(&client)?;
    let definitions = negative::catalogs(&client)?;
    let source = negative::fingerprint(&client)?;
    ensure!(postgres_apply::recover(&client, &artifact(&options, "A")?).is_err());
    ensure!(postgres_apply::finalize(&client, &artifact(&options, "A")?).is_err());
    ensure!(
        identity(&client)? == before
            && negative::catalogs(&client)? == definitions
            && negative::fingerprint(&client)? == source
    );
    Ok(())
}

#[test]
#[ignore = "requires guarded successor refusal with pending A and own-loaded width80 stage"]
fn resolve_pending_generation_then_publish_and_recover_successor() -> Result<()> {
    let (client, options) = negative::environment()?;
    let before = identity(&client)?;
    let source = negative::fingerprint(&client)?;
    postgres_apply::finalize(&client, &artifact(&options, "A")?)?;
    ensure!(identity(&client)? == before && negative::fingerprint(&client)? == source);
    let second = postgres_apply::apply(&client, &options)?;
    ensure!(second.executed && second.retained_generation.is_some());
    postgres_apply::recover(&client, second.recovery_dir.as_ref().unwrap())?;
    ensure!(
        identity(&client)? == before && negative::fingerprint(&client)? == source,
        "successor recovery changed original generation identity/source"
    );
    let accepted = postgres_apply::apply(&client, &options)?;
    let committed = identity(&client)?;
    postgres_apply::finalize(&client, accepted.recovery_dir.as_ref().unwrap())?;
    ensure!(identity(&client)? == committed);
    Ok(())
}
