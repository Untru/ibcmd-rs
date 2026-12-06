//! Offline research harness for immutable File native snapshots. No writes to
//! infobases or input trees; print only digests and aggregate counts.
use anyhow::{Context, Result, ensure};
use ibcmd_restructure::schema::external_data_source_layout as eds;
use ibcmd_restructure::service_cache::rows;
use ibcmd_restructure_engine::restructure::bootstrap::{
    BootstrapProfile, ExistingEdsCacheInput, project_existing_eds_fields,
};
use ibcmd_restructure_engine::restructure::names::inflate;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

fn read(path: &str) -> Result<Value> {
    let bytes = std::fs::read(path)?;
    println!("snapshot SHA-256 {:x}", Sha256::digest(&bytes));
    Ok(serde_json::from_slice(
        bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes),
    )?)
}
fn rows_map(snapshot: &Value, table: &str) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut rows = BTreeMap::<String, BTreeMap<u64, Vec<u8>>>::new();
    for record in snapshot["services"][table]
        .as_array()
        .context("missing table")?
    {
        let name = record["name"].as_str().context("row name missing")?;
        let part = record["part"].as_u64().context("part missing")?;
        let hex = record["hex"].as_str().context("hex missing")?;
        ensure!(hex.len() % 2 == 0, "odd hex digit count");
        let bytes = (0..hex.len())
            .step_by(2)
            .map(|offset| u8::from_str_radix(&hex[offset..offset + 2], 16))
            .collect::<Result<Vec<_>, _>>()?;
        ensure!(
            rows.entry(name.to_owned())
                .or_default()
                .insert(part, bytes)
                .is_none(),
            "duplicate row part"
        );
    }
    rows.into_iter()
        .map(|(name, parts)| {
            let mut data = Vec::new();
            for (expected, (ordinal, bytes)) in parts.into_iter().enumerate() {
                ensure!(ordinal == expected as u64, "incomplete parts");
                data.extend(bytes);
            }
            Ok((name, data))
        })
        .collect()
}
fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    ensure!(
        args.len() >= 5,
        "profile before.json staged.json applied.json owner(s)"
    );
    let profile = match args[0].as_str() {
        "27" => BootstrapProfile::Platform83,
        "85" => BootstrapProfile::Platform85,
        _ => anyhow::bail!("unknown profile"),
    };
    let before = read(&args[1])?;
    let stage = read(&args[2])?;
    let applied = read(&args[3])?;
    let owners = args[4..].iter().cloned().collect::<BTreeSet<_>>();
    let active = rows_map(&before, "CONFIG")?;
    let stage_active = rows_map(&stage, "CONFIG")?;
    ensure!(active == stage_active, "native stage changed active Config");
    let mut effective = active.clone();
    for (name, bytes) in rows_map(&stage, "CONFIGSAVE")? {
        if name != "deleted" {
            effective.insert(name, bytes);
        }
    }
    let final_config = rows_map(&applied, "CONFIG")?;
    let old_params = rows_map(&before, "PARAMS")?;
    let old_files = rows_map(&before, "FILES")?;
    let final_params = rows_map(&applied, "PARAMS")?;
    let final_files = rows_map(&applied, "FILES")?;
    for (label, post) in [("staged-effective", &effective), ("applied", &final_config)] {
        let projected = project_existing_eds_fields(&ExistingEdsCacheInput {
            before: &active,
            effective: post,
            params: &old_params,
            files: &old_files,
            owners: &owners,
            profile,
        })?;
        ensure!(
            projected.added_fields.values().map(Vec::len).sum::<usize>() == 1,
            "one field addition expected"
        );
        ensure!(projected.params.len() == 2, "two changed caches expected");
        for row in projected.params {
            ensure!(
                [rows::REGISTRY, rows::XDTO].contains(&row.name.as_str()),
                "unexpected cache row"
            );
            let plain = inflate(&row.bytes)?;
            ensure!(
                plain == inflate(&final_params[&row.name])?,
                "{} cache differs",
                row.name
            );
            println!(
                "{} {} exact SHA-256 {:x}",
                label,
                row.name,
                Sha256::digest(&plain)
            );
        }
        ensure!(
            projected.owner_states.len() == owners.len(),
            "owner census mismatch"
        );
        let mut changed = 0;
        for (owner, state) in projected.owner_states {
            let name = format!("{}{owner}_{}", eds::FILE_OWNER_PREFIX, uuid::Uuid::nil());
            ensure!(
                state.before == inflate(&old_files[&name])?,
                "wrong owner preimage"
            );
            ensure!(
                state.after == inflate(&final_files[&name])?,
                "wrong owner postimage"
            );
            changed += usize::from(state.before != state.after);
        }
        ensure!(changed == 1, "exactly one changed owner");
        println!(
            "{label}: cache payloads 2/2, owner payloads {0}/{0}, changed owners {changed}",
            owners.len()
        );
    }
    let repeat = project_existing_eds_fields(&ExistingEdsCacheInput {
        before: &final_config,
        effective: &final_config,
        params: &final_params,
        files: &final_files,
        owners: &owners,
        profile,
    })?;
    ensure!(
        repeat.added_fields.is_empty()
            && repeat.params.is_empty()
            && repeat.owner_states.values().all(|s| s.before == s.after),
        "repeat did not settle"
    );
    println!("repeat: no cache or EDB owner changes");
    Ok(())
}
