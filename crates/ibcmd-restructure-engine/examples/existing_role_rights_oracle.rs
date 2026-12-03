//! Read-only proof of the native Role Rights grammar against two captured
//! first-publication generations with the same declared Role/target graph.
//! This is not an existing database apply witness.
use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::bodies::rights::initial::Layout;
use ibcmd_restructure::service_cache::{CACHE_ORDER, DB_NAMES};
use ibcmd_restructure_engine::restructure::{
    bootstrap::{BootstrapProfile, ExistingRoleRightsInventory},
    names::inflate,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

fn snapshot(path: &str) -> Result<Value> {
    let bytes = std::fs::read(path)?;
    println!("snapshot SHA-256 {:x}", Sha256::digest(&bytes));
    Ok(serde_json::from_slice(
        bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes),
    )?)
}
fn rows(snapshot: &Value, table: &str) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut parts = BTreeMap::<String, BTreeMap<u64, Vec<u8>>>::new();
    for row in snapshot["services"][table]
        .as_array()
        .context("missing table")?
    {
        let name = row["name"].as_str().context("missing row name")?;
        let part = row["part"].as_u64().context("missing part")?;
        let hex = row["hex"].as_str().context("missing row payload")?;
        ensure!(hex.len() % 2 == 0, "odd hex length");
        let raw = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
            .collect::<Result<Vec<_>, _>>()?;
        ensure!(
            parts
                .entry(name.to_ascii_lowercase())
                .or_default()
                .insert(part, raw)
                .is_none(),
            "duplicate row part"
        );
    }
    parts
        .into_iter()
        .map(|(name, parts)| {
            let mut data = Vec::new();
            for (i, (part, bytes)) in parts.into_iter().enumerate() {
                ensure!(part == i as u64, "incomplete parts");
                data.extend(bytes);
            }
            Ok((name, data))
        })
        .collect()
}
fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    ensure!(
        args.len() == 4,
        "profile ordinary.json restrictions.json role-id"
    );
    let profile = match args[0].as_str() {
        "27" => BootstrapProfile::Platform83,
        "85" => BootstrapProfile::Platform85,
        _ => anyhow::bail!("unknown profile"),
    };
    let owner = uuid::Uuid::parse_str(&args[3])?.to_string();
    let body_name = format!("{owner}.{}", Layout::BODY_SUFFIX);
    let old = snapshot(&args[1])?;
    let new = snapshot(&args[2])?;
    let configs = [rows(&old, "CONFIG")?, rows(&new, "CONFIG")?];
    let params = [rows(&old, "PARAMS")?, rows(&new, "PARAMS")?];
    let bodies = [
        configs[0]
            .get(&body_name)
            .context("ordinary Rights body missing")?,
        configs[1]
            .get(&body_name)
            .context("restriction Rights body missing")?,
    ];
    ensure!(
        inflate(bodies[0])? != inflate(bodies[1])?,
        "native controls do not vary Rights"
    );
    for config in &configs {
        let inventory = ExistingRoleRightsInventory::from_effective(config, profile)?;
        for body in bodies {
            inventory.validate_stored(&owner, body)?;
        }
        let mut trailing = bodies[1].clone();
        trailing.extend_from_slice(b"trailing");
        ensure!(
            inventory.validate_stored(&owner, &trailing).is_err(),
            "trailing compressed data admitted"
        );
        ensure!(
            inventory
                .validate_stored(&uuid::Uuid::nil().to_string(), bodies[1])
                .is_err(),
            "non-role owner admitted"
        );
    }
    for name in CACHE_ORDER.iter().copied().chain([DB_NAMES]) {
        let key = name.to_ascii_lowercase();
        ensure!(
            inflate(params[0].get(&key).context("old service missing")?)?
                == inflate(params[1].get(&key).context("new service missing")?)?,
            "native service {name} varies between rights controls"
        );
    }
    println!(
        "4/4 native Rights payload/graph combinations validated; 4/4 negative binding/frame controls refused; 16 SI and DBNames exact across native controls"
    );
    for body in bodies {
        println!(
            "Rights inflated SHA-256 {:x}",
            Sha256::digest(inflate(body)?)
        );
    }
    Ok(())
}
