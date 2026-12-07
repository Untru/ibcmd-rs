//! Admission of measured recovery states independently of the metadata graph.
//! A writer must still bind the actual physical catalog and source identity.

use super::*;
use crate::mssql_config_apply::sqlgen::UNFINISHED_NAMES;
use ibcmd_restructure::{
    brace::NIL_UUID,
    configuration_service::{
        parse_native_database_versions_plain, parse_root_plain, parse_version_plain,
    },
    schema::DbSchema,
    service_cache::{PROSPECTIVE_SERVICE_SUFFIX, configuration_rows as service},
};

pub(crate) enum Disposition {
    Settled,
    FirstCopies,
    RollbackCreated(DbSchema),
}

fn dynamic_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name == service::DYNAMIC_MARKER || name.contains(service::DYNAMIC_ALIAS_INFIX)
}

fn validate_names(table: &str, groups: &RowGroups<'_>, staged: bool) -> Result<()> {
    for (name, parts) in groups {
        crate::cancel::check()?;
        let first = parts.values().next().context("empty physical group")?;
        ensure!(
            parts.values().all(|part| part.name == first.name),
            "{table}: aliased part names"
        );
        ensure!(
            !dynamic_name(name)
                && !name.ends_with(service::STAGE_NEW_SUFFIX)
                && !UNFINISHED_NAMES
                    .iter()
                    .any(|marker| name.eq_ignore_ascii_case(marker)
                        && !(staged && name == service::DELETED)),
            "{table}: unclassified recovery marker {name}"
        );
    }
    Ok(())
}

/// Parse the complete measured ordinary deleted-list protocol before doing
/// anything with a prepared generation. Count comes from the actual pairs.
fn validate_deleted(packed: &[u8]) -> Result<()> {
    let plain = inflate_complete_row(packed)?;
    let text = std::str::from_utf8(&plain)?
        .trim_start_matches('\u{feff}')
        .trim();
    let mut tokens = text.split(',').map(str::trim);
    let count: usize = tokens.next().context("missing deletion count")?.parse()?;
    ensure!(
        count.checked_mul(2) == Some(tokens.clone().count()),
        "deletion count differs from its pairs"
    );
    let mut names = BTreeSet::new();
    for _ in 0..count {
        crate::cancel::check()?;
        let name = tokens
            .next()
            .and_then(|token| token.strip_prefix('"')?.strip_suffix('"'))
            .context("invalid deleted name")?;
        ensure!(
            !name.is_empty() && !name.contains(['"', '\0']) && names.insert(name.to_lowercase()),
            "invalid or duplicate deleted name"
        );
        let flag: u32 = tokens.next().context("missing deletion flag")?.parse()?;
        ensure!(flag <= 1, "unclassified deletion flag");
    }
    Ok(())
}

fn validate_services(groups: &RowGroups<'_>, complete_header: bool) -> Result<()> {
    if groups.is_empty() {
        return Ok(());
    }
    let versions =
        logical_row(groups, service::VERSIONS).context("configuration has no versions")?;
    let versions = parse_native_database_versions_plain(&inflate_complete_row(&versions)?)?;
    ensure!(
        versions.generation != NIL_UUID,
        "nil configuration generation"
    );
    match logical_row(groups, service::ROOT) {
        Some(root) => ensure!(
            parse_root_plain(&inflate_complete_row(&root)?)?.configuration_uuid != NIL_UUID,
            "nil configuration root"
        ),
        None => ensure!(!complete_header, "configuration has no root"),
    }
    match logical_row(groups, service::VERSION) {
        Some(version) => {
            parse_version_plain(&inflate_complete_row(&version)?)?;
        }
        None => ensure!(!complete_header, "configuration has no version"),
    }
    if let Some(deleted) = logical_row(groups, service::DELETED) {
        validate_deleted(&deleted)?;
    }
    // Do not run the metadata graph check here: measured settled repair is
    // not `config check` and leaves a missing application descriptor alone.
    Ok(())
}

pub(crate) fn has_clones(source: &ConfigurationSnapshot) -> bool {
    source
        .active
        .iter()
        .any(|row| row.name.to_lowercase().ends_with(service::STAGE_NEW_SUFFIX))
}

/// Compare every physical part, including flags, clocks and exact spelling.
/// A logical export's alias projection is not evidence for a recovery write.
fn require_complete_clones(
    source: &ConfigurationSnapshot,
    active: &RowGroups<'_>,
    staged: &RowGroups<'_>,
) -> Result<()> {
    ensure!(
        !staged.is_empty()
            && source.active.len() == source.staged.len()
            && active.len() == staged.len(),
        "incomplete first prepublication copies"
    );
    for (name, parts) in active {
        crate::cancel::check()?;
        let original_name = name
            .strip_suffix(service::STAGE_NEW_SUFFIX)
            .context("mixed active and prepublication rows")?;
        let originals = staged
            .get(original_name)
            .context("prepublication copy has no origin")?;
        ensure!(
            parts.len() == originals.len(),
            "prepublication part count differs"
        );
        for (part_no, copy) in parts {
            let original = originals
                .get(part_no)
                .context("prepublication part has no origin")?;
            ensure!(
                copy.name.strip_suffix(service::STAGE_NEW_SUFFIX) == Some(original.name.as_str())
                    && copy.creation == original.creation
                    && copy.modified == original.modified
                    && copy.part == original.part
                    && copy.attributes == original.attributes
                    && copy.data_size == original.data_size
                    && copy.bytes == original.bytes,
                "prepublication physical copy differs: {name} part {part_no}"
            );
        }
    }
    Ok(())
}

pub(crate) fn classify(source: &ConfigurationSnapshot) -> Result<Disposition> {
    crate::cancel::check()?;
    source.fingerprint()?;
    let active = group_rows("Config", &source.active)?;
    let staged = group_rows("ConfigSave", &source.staged)?;
    validate_names("ConfigSave", &staged, true)?;
    ensure!(
        !source
            .params
            .iter()
            .chain(&source.files)
            .any(|row| dynamic_name(&row.name)),
        "unclassified dynamic service state"
    );
    let first_copies = has_clones(source);
    if first_copies {
        require_complete_clones(source, &active, &staged)?;
    } else {
        validate_names("Config", &active, false)?;
        validate_services(&active, true)?;
    }
    validate_services(&staged, active.is_empty() || first_copies)?;
    DbSchema::parse_strict(&source.published_schema)?;
    if source
        .schema_storage
        .iter()
        .all(|state| state.status == storage::STATUS_IDLE)
    {
        source.validate_schema()?;
        for state in &source.schema_storage {
            DbSchema::parse_strict(&state.current_schema)?;
        }
        if first_copies {
            return Ok(Disposition::FirstCopies);
        }
        ensure!(
            !source.params.iter().chain(&source.files).any(|row| row
                .name
                .to_ascii_lowercase()
                .ends_with(&PROSPECTIVE_SERVICE_SUFFIX.to_ascii_lowercase())),
            "unclassified prospective repair service row"
        );
        return Ok(Disposition::Settled);
    }
    let [main] = source.schema_storage.as_slice() else {
        bail!("unclassified non-main schema recovery state");
    };
    ensure!(
        main.id == 0 && main.status == storage::STATUS_CREATED,
        "unclassified recovery status {}",
        main.status
    );
    ensure!(
        first_copies
            && main.current_schema == source.published_schema
            && main.new_generation_dropped == storage::EMPTY_GENERATION,
        "unclassified interrupted first publication"
    );
    let pending = DbSchema::parse_strict(&main.new_generation_created)?;
    ensure!(
        !pending.is_empty(),
        "created generation has no pending declarations"
    );
    Ok(Disposition::RollbackCreated(pending))
}

pub(crate) fn project_idle(source: &ConfigurationSnapshot) -> Result<ConfigurationSnapshot> {
    let mut projected = source.clone();
    projected.active.clear();
    projected.validate()?;
    Ok(projected)
}

pub(crate) fn logical_stored_row(
    table: &str,
    rows: &[StoredRow],
    name: &str,
) -> Result<Option<Vec<u8>>> {
    Ok(logical_row(&group_rows(table, rows)?, &name.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mssql_config_apply::versions::deflate_row;
    const OWNER: &str = "aaaaaaaa-1111-4111-8111-111111111111";
    const GEN: &str = "bbbbbbbb-2222-4222-8222-222222222222";

    fn row(name: &str, text: &str) -> StoredRow {
        let bytes = deflate_row(text.as_bytes()).unwrap();
        StoredRow {
            name: name.into(),
            part: 0,
            creation: StoredTimestamp::File([0; 7]),
            modified: StoredTimestamp::File([0; 7]),
            attributes: 0,
            data_size: bytes.len() as u64,
            bytes,
        }
    }

    fn source() -> ConfigurationSnapshot {
        let schema = storage::EMPTY_GENERATION.to_vec();
        ConfigurationSnapshot {
            active: vec![],
            staged: vec![
                row(service::ROOT, &format!("{{2,{OWNER},}}")),
                row(service::VERSION, "{{216,0,{80327,0}}}"),
                row(
                    service::VERSIONS,
                    &format!("{{1,2,\"\",{GEN},\"{OWNER}\",{GEN}}}"),
                ),
            ],
            params: vec![],
            files: vec![],
            published_schema: schema.clone(),
            schema_storage: vec![SchemaState {
                id: 0,
                status: storage::STATUS_IDLE,
                current_schema: schema.clone(),
                new_generation_created: schema.clone(),
                new_generation_dropped: schema,
            }],
        }
    }

    #[test]
    fn repair_settled_graph_is_not_apply_but_service_protocols_are_checked() {
        let base = source();
        // The native no-op is not a graph checker: the owner descriptor is
        // missing, but the persisted service grammar and schema are intact.
        assert!(base.validate().is_err());
        assert!(matches!(classify(&base).unwrap(), Disposition::Settled));
        for (name, text) in [
            ("deleted", "1"),
            ("deleted", "1,\"x\",99"),
            ("deleted", "2,\"x\",0,\"X\",0"),
            ("commit", "0"),
            ("DynamicallyUpdated", "0"),
            ("object_dynupdate_x", "0"),
            ("object.new", "0"),
        ] {
            let mut bad = base.clone();
            bad.staged.push(row(name, text));
            assert!(classify(&bad).is_err(), "accepted {name} {text}");
        }
        let mut bad = base.clone();
        bad.params.push(row("DynamicallyUpdated", "0"));
        assert!(classify(&bad).is_err());
        let mut bad = base.clone();
        bad.staged[0] = row(service::ROOT, "{malformed}");
        assert!(classify(&bad).is_err());
    }

    #[test]
    fn repair_classifies_only_complete_physical_first_copies_and_refuses_later_status() {
        let mut base = source();
        base.staged.push(row(OWNER, "{descriptor}"));
        base.active = base
            .staged
            .iter()
            .cloned()
            .map(|mut row| {
                row.name.push_str(service::STAGE_NEW_SUFFIX);
                row
            })
            .collect();
        assert!(matches!(classify(&base).unwrap(), Disposition::FirstCopies));
        let mut bad = base.clone();
        bad.active.pop();
        assert!(classify(&bad).is_err());
        let mut bad = base.clone();
        bad.active[0].attributes ^= 1;
        assert!(classify(&bad).is_err());
        let mut bad = base.clone();
        bad.active[0].modified = StoredTimestamp::File([1; 7]);
        assert!(classify(&bad).is_err());
        let mut bad = base;
        bad.schema_storage[0].status = storage::STATUS_LOADED;
        assert!(classify(&bad).is_err());
    }
}
