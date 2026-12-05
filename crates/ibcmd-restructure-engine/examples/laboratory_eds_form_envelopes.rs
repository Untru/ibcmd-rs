//! Read-only census of EDS Form descriptor envelopes in an immutable CF.
//! Consume CF bytes on stdin, never write extracted application material.
use anyhow::{Context, Result, ensure};
use ibcmd_cf::archive::decode_packed_archive;
use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
use ibcmd_metadata_model::metadata_model::{
    brace::parse_row_strict, external_data_source_children::owned_source_members,
};
use ibcmd_restructure::{
    configuration_service::{inflate_complete_row, parse_version_plain},
    descriptor::{OwnedFormEnvelope, owned_form_record_with_envelope},
    schema::external_data_source_child_layout as eds,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{Cursor, Read},
};

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let expected_size: usize = args.next().context("expected input size")?.parse()?;
    let expected_hash = args.next().context("expected SHA-256")?;
    ensure!(args.next().is_none(), "unexpected argument");
    let mut input = Vec::new();
    std::io::stdin()
        .take(
            u64::try_from(expected_size)?
                .checked_add(1)
                .context("input size overflow")?,
        )
        .read_to_end(&mut input)?;
    ensure!(
        input.len() == expected_size && digest(&input) == expected_hash,
        "input identity differs"
    );
    let archive = decode_packed_archive(
        Cursor::new(&input),
        ResourceLimits::for_input_bytes(input.len() as u64),
        StorageProfileId::parse("storage:cf-cli")?,
    )?;
    let entries = archive
        .entries()
        .iter()
        .map(|entry| (entry.name(), entry.payload()))
        .collect::<BTreeMap<_, _>>();
    let compatibility = entries
        .get("version")
        .and_then(|bytes| inflate_complete_row(bytes).ok())
        .and_then(|bytes| parse_version_plain(&bytes).ok())
        .map(|version| version.compatibility);
    let classes = [
        (eds::TABLE_KIND, eds::TABLE_FORMS_COLLECTION),
        (eds::CUBE_KIND, eds::CUBE_FORMS_COLLECTION),
        (
            eds::DIMENSION_TABLE_KIND,
            eds::DIMENSION_TABLE_FORMS_COLLECTION,
        ),
    ];
    let mut families = classes
        .into_iter()
        .map(|(kind, _)| (kind, (0, 0, Vec::new())))
        .collect::<BTreeMap<_, _>>();
    let mut scanned = 0;
    let mut undecodable = 0;
    for (&entry, &packed) in &entries {
        if uuid::Uuid::parse_str(entry).is_err() {
            continue;
        }
        let Ok(plain) = inflate_complete_row(packed) else {
            undecodable += 1;
            continue;
        };
        scanned += 1;
        for (kind, class) in classes {
            if !plain
                .windows(class.len())
                .any(|window| window == class.as_bytes())
            {
                continue;
            }
            let (owner_count, unrecognized_owner_count, records) =
                families.get_mut(kind).expect("known census family");
            let Some(members) = std::str::from_utf8(&plain)
                .ok()
                .and_then(|text| owned_source_members(kind, text).ok())
            else {
                *unrecognized_owner_count += 1;
                continue;
            };
            *owner_count += 1;
            for (member_kind, id) in members {
                if member_kind != eds::FORM_KIND {
                    continue;
                }
                let packed_form = entries
                    .get(id.as_str())
                    .context("declared Form is missing from archive")?;
                let form = inflate_complete_row(packed_form)?;
                let row = parse_row_strict(&form)?;
                let envelopes = [("direct", OwnedFormEnvelope::Direct), ("versioned", OwnedFormEnvelope::Versioned), ("presentation", OwnedFormEnvelope::Presentation)].into_iter().filter_map(|(label, envelope)| owned_form_record_with_envelope(&row, envelope).ok().map(|record| json!({"envelope": label, "revision_14":record.interface_compatibility_mode.is_some()}))).collect::<Vec<_>>();
                records.push(json!({"owner_sha256":digest(&plain),"form_sha256":digest(&form),"envelopes":envelopes}));
            }
        }
    }
    let families = families
        .into_iter()
        .map(|(kind, (owners, unrecognized_owners, forms))| {
            (
                kind,
                json!({"owners":owners,"unrecognized_owners":unrecognized_owners,"forms":forms}),
            )
        })
        .collect::<BTreeMap<_, _>>();
    println!(
        "{}",
        serde_json::to_string_pretty(
            &json!({"input_sha256":expected_hash,"input_bytes":expected_size,"compatibility":compatibility,"archive_entries":entries.len(),"decoded_uuid_rows":scanned,"undecodable_uuid_rows":undecodable,"families":families})
        )?
    );
    Ok(())
}
