//! Independent read-only replay of the frozen compact File Table Field append.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    schema::external_data_source_layout as eds,
    service_cache::{DB_NAMES, configuration_rows, rows},
};
use ibcmd_restructure_engine::restructure::bootstrap::{
    BootstrapProfile, ExistingEdsFieldInput, ExistingEdsTableSource,
    prepare_existing_eds_table_source, project_existing_eds_field,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

#[derive(Deserialize)]
struct Snapshot {
    services: BTreeMap<String, Vec<Part>>,
}

#[derive(Deserialize)]
struct Part {
    name: String,
    part: usize,
    hex: String,
}

fn read(folder: &Path, state: &str, expected: &str) -> Result<Snapshot> {
    let bytes = std::fs::read(folder.join(format!("native-{state}.json")))?;
    ensure!(
        format!("{:x}", Sha256::digest(&bytes)) == expected,
        "frozen EDS {state} snapshot hash changed"
    );
    Ok(serde_json::from_slice(
        bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes),
    )?)
}

fn packed(snapshot: &Snapshot, table: &str) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut grouped = BTreeMap::<String, BTreeMap<usize, Vec<u8>>>::new();
    for part in snapshot
        .services
        .get(table)
        .context("snapshot service table absent")?
    {
        ensure!(
            part.hex.len().is_multiple_of(2),
            "invalid hexadecimal service part"
        );
        let bytes = part
            .hex
            .as_bytes()
            .chunks_exact(2)
            .map(|pair| Ok(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?))
            .collect::<Result<Vec<_>>>()?;
        ensure!(
            grouped
                .entry(part.name.to_ascii_lowercase())
                .or_default()
                .insert(part.part, bytes)
                .is_none(),
            "duplicate service part in frozen EDS witness"
        );
    }
    grouped
        .into_iter()
        .map(|(name, parts)| {
            let mut bytes = Vec::new();
            for (expected, (ordinal, value)) in parts.into_iter().enumerate() {
                ensure!(ordinal == expected, "incomplete service part sequence");
                bytes.extend(value);
            }
            Ok((name, bytes))
        })
        .collect()
}

#[test]
#[ignore = "requires the locally retained SHA-bound Table XML and File snapshots on both profiles"]
fn selected_eds_table_source_matches_independent_retained_table_row() -> Result<()> {
    const SOURCE: &str = "ExternalDataSources/CovNestedEDS_Full/Tables/CovTable.xml";
    let path = std::env::var_os("IBCMD_TEST_RETAINED_EDS_FIELD_ORACLES")
        .context("missing retained EDS oracle directory")?;
    let owner = Uuid::parse_str("aec490cd-e283-58f4-817b-202c949beef1")?;
    let other_owner = Uuid::parse_str("499a2129-4d7a-51d5-81cf-b3f35b2384f6")?;
    let table = Uuid::parse_str("2f441b89-e78b-5f9b-9082-d752312c92bb")?;
    let field = Uuid::parse_str("56908d43-12c1-500a-9880-d9a9c61ed429")?;
    for (profile, build, before_hash, staged_hash, source_hash) in [
        (
            BootstrapProfile::Platform83,
            "8.3.27.2214",
            "ef5cf6af4f334a21db18252d99bf4edff294175f0015e73d453b3cf2f48b7b5e",
            "080dd82fdbe5c9260c662aaef9328b70d70165474ea936adb60109b69aa86be8",
            "ad1387d898164ea085ba105cf93b7938505b9bc70b5363cbba7ac94f1204275a",
        ),
        (
            BootstrapProfile::Platform85,
            "8.5.1.1529",
            "2fa204e8c4810a685de63d7ab7160b0758ae489dafdb70763ae53dec4590a1a6",
            "19bee63ce28f1443689d0a5a3814e1639df92536c643ff33c86b986d614a2f25",
            "59a1edd6d5238a83a7ec459d8030cc57cc16283c7da4012a12bdb9faa9d0c0da",
        ),
    ] {
        let folder = Path::new(&path).join(build).join("extra-field");
        let active = packed(&read(&folder, "before", before_hash)?, "CONFIG")?;
        let staged = packed(&read(&folder, "staged", staged_hash)?, "CONFIGSAVE")?;
        let xml = std::fs::read(folder.join("source").join(SOURCE))?;
        assert_eq!(format!("{:x}", Sha256::digest(&xml)), source_hash);
        let prepare = |active: &BTreeMap<String, Vec<u8>>, owner, path: &str, xml: &[u8]| {
            prepare_existing_eds_table_source(&ExistingEdsTableSource {
                active,
                owner,
                profile,
                path,
                xml,
            })
        };
        let edit = prepare(&active, owner, SOURCE, &xml)
            .with_context(|| format!("{build} selected retained Table from XML"))?
            .context("independent source append yielded no row replacement")?;
        assert_eq!((edit.table, edit.field), (table, field));
        assert_eq!(
            inflate_complete_row(&edit.packed)?,
            inflate_complete_row(&staged[&table.to_string()])?
        );

        let mut retained = active.clone();
        retained.insert(table.to_string(), edit.packed);
        assert!(prepare(&retained, owner, SOURCE, &xml)?.is_none());
        assert!(prepare(&active, other_owner, SOURCE, &xml).is_err());
        assert!(prepare(&active, owner, &SOURCE.to_lowercase(), &xml).is_err());
        assert!(prepare(&active, owner, &SOURCE.replace('/', "\\"), &xml).is_err());

        let text = std::str::from_utf8(&xml)?;
        let field_start = text
            .find(&format!("<Field uuid=\"{field}\">"))
            .context("independent XML has no authored extra field")?;
        let (old, added) = text.split_at(field_start);
        for (case, xml) in [
            (
                "wrong dialect",
                old.replace("version=\"2.", "version=\"9.") + added,
            ),
            (
                "another row identity",
                old.replace(&table.to_string(), &other_owner.to_string()) + added,
            ),
            (
                "changed Table property",
                old.replacen("<Comment/>", "<Comment>Changed parent</Comment>", 1) + added,
            ),
            (
                "changed old field",
                old.replace(
                    "<AllowNull>true</AllowNull>",
                    "<AllowNull>false</AllowNull>",
                ) + added,
            ),
            (
                "unrepresented required field",
                old.to_owned()
                    + &added.replace(
                        "<AllowNull>true</AllowNull>",
                        "<AllowNull>false</AllowNull>",
                    ),
            ),
            (
                "aliased identity in a retained sibling owner",
                old.to_owned() + &added.replace(&field.to_string(), &other_owner.to_string()),
            ),
        ] {
            assert_ne!(xml, text, "{build} {case} control did not change XML");
            assert!(
                prepare(&active, owner, SOURCE, xml.as_bytes()).is_err(),
                "{build} accepted {case}"
            );
        }
        println!("{build}: selected Table matches entire independent row, repeat and 9 refusals");
    }
    Ok(())
}

#[test]
#[ignore = "requires the locally retained SHA-bound independent File snapshots on both profiles"]
fn retained_eds_field_matches_frozen_file_cache_transition() -> Result<()> {
    let path = std::env::var_os("IBCMD_TEST_RETAINED_EDS_FIELD_ORACLES")
        .context("missing retained EDS oracle directory")?;
    let owner = Uuid::parse_str("aec490cd-e283-58f4-817b-202c949beef1")?;
    let field = Uuid::parse_str("56908d43-12c1-500a-9880-d9a9c61ed429")?;
    let other = Uuid::parse_str("499a2129-4d7a-51d5-81cf-b3f35b2384f6")?;
    let owner_file =
        |id: Uuid| format!("{}{id}_{}", eds::FILE_OWNER_PREFIX, Uuid::nil()).to_ascii_lowercase();
    let changed_name = owner_file(owner);
    for (profile, build, hashes) in [
        (
            BootstrapProfile::Platform83,
            "8.3.27.2214",
            [
                "ef5cf6af4f334a21db18252d99bf4edff294175f0015e73d453b3cf2f48b7b5e",
                "080dd82fdbe5c9260c662aaef9328b70d70165474ea936adb60109b69aa86be8",
                "bfb154d8a9dab5fb11bfd82f14236fefd310ce6fba17434afab86b698d6f9731",
            ],
        ),
        (
            BootstrapProfile::Platform85,
            "8.5.1.1529",
            [
                "2fa204e8c4810a685de63d7ab7160b0758ae489dafdb70763ae53dec4590a1a6",
                "19bee63ce28f1443689d0a5a3814e1639df92536c643ff33c86b986d614a2f25",
                "22d22caad85673f00937c768d480b964c6b2381b842b4986f5483c3a943b4f8c",
            ],
        ),
    ] {
        let folder = Path::new(&path).join(build).join("extra-field");
        let before = read(&folder, "before", hashes[0])?;
        let staged = read(&folder, "staged", hashes[1])?;
        let applied = read(&folder, "applied", hashes[2])?;
        read(&folder, "repeated", hashes[2])?;
        let active = packed(&before, "CONFIG")?;
        let mut effective = packed(&staged, "CONFIG")?;
        ensure!(active == effective, "stage altered active descriptor bytes");
        for (name, bytes) in packed(&staged, "CONFIGSAVE")? {
            if name != configuration_rows::DELETED {
                effective.insert(name, bytes);
            }
        }
        let final_config = packed(&applied, "CONFIG")?;
        let old_params = packed(&before, "PARAMS")?;
        let old_files = packed(&before, "FILES")?;
        let final_params = packed(&applied, "PARAMS")?;
        let final_files = packed(&applied, "FILES")?;
        assert_eq!(
            old_params[&DB_NAMES.to_ascii_lowercase()],
            final_params[&DB_NAMES.to_ascii_lowercase()]
        );

        let settled_owners =
            |files: &BTreeMap<String, Vec<u8>>| -> Result<BTreeMap<String, Vec<u8>>> {
                files
                    .iter()
                    .filter(|(name, _)| {
                        name.starts_with(&eds::FILE_OWNER_PREFIX.to_ascii_lowercase())
                            && name.ends_with(&Uuid::nil().to_string())
                    })
                    .map(|(name, bytes)| Ok((name.clone(), inflate_complete_row(bytes)?)))
                    .collect()
            };
        let old_owners = settled_owners(&old_files)?;
        let final_owners = settled_owners(&final_files)?;
        assert_eq!(old_owners.len(), 12);
        assert!(old_owners.keys().eq(final_owners.keys()));
        assert_eq!(
            old_owners
                .keys()
                .filter(|name| old_owners[*name] != final_owners[*name])
                .collect::<Vec<_>>(),
            vec![&changed_name],
        );
        for descriptors in [&effective, &final_config] {
            let projection = project_existing_eds_field(&ExistingEdsFieldInput {
                before: &active,
                effective: descriptors,
                params: &old_params,
                files: &old_files,
                owner,
                profile,
            })
            .with_context(|| format!("{build} retained Field archive projection"))?;
            assert_eq!(projection.field, Some(field));
            let names: BTreeSet<_> = projection
                .params
                .iter()
                .map(|row| row.name.as_str())
                .collect();
            assert_eq!(names, BTreeSet::from([rows::REGISTRY, rows::XDTO]));
            for cache in &projection.params {
                ensure!(
                    inflate_complete_row(&cache.bytes)?
                        == inflate_complete_row(&final_params[&cache.name.to_ascii_lowercase()])?,
                    "{build} cache {} differs from the independent full payload",
                    cache.name,
                );
            }
            assert_eq!(projection.owner_before, old_owners[&changed_name]);
            assert_eq!(projection.owner_after, final_owners[&changed_name]);
        }
        let mut stale = old_files.clone();
        stale.insert(changed_name.clone(), old_files[&owner_file(other)].clone());
        let error = project_existing_eds_field(&ExistingEdsFieldInput {
            before: &active,
            effective: &effective,
            params: &old_params,
            files: &stale,
            owner,
            profile,
        })
        .expect_err("another valid owner payload cannot authorize this update");
        assert!(
            error
                .to_string()
                .contains("held EDB owner preimage differs"),
            "{error:#}"
        );

        let repeat = project_existing_eds_field(&ExistingEdsFieldInput {
            before: &final_config,
            effective: &final_config,
            params: &final_params,
            files: &final_files,
            owner,
            profile,
        })?;
        assert_eq!(repeat.field, None);
        assert!(repeat.params.is_empty());
        assert_eq!(repeat.owner_before, repeat.owner_after);
        println!("{build} Registry/XDTO and 12-owner EDB replay verified");
    }
    Ok(())
}
