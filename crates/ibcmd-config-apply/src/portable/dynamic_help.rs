//! Shared typed retained-owner Help semantics for backend apply planners.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::families::assets::validate_help_plaintext;
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    service_cache::{
        CACHE_ORDER, MOBILE_VERSIONS, SI_SUFFIX, SI_VERSIONS, configuration_rows, rows,
    },
};
use ibcmd_restructure_engine::{restructure::bootstrap::BootstrapProfile, si};
use uuid::Uuid;

use super::help_props;
use crate::{
    apply_check::roles::{DYNAMIC_MARKER, DYNAMIC_UPDATE_INFIX},
    mssql_config_apply::{
        model::{RowName, classify_name},
        versions::{DynamicHistory, VersionsRow, parse_dynamic_history, parse_versions_plain},
    },
    snapshot::{
        ActiveConfiguration, ConfigurationSnapshot, StoredRow, StoredTimestamp, logical_stored_row,
    },
};

/// Canonical alias grammar: exact known generation and typed logical name.
pub(crate) fn parse_alias(name: &str, history: &[String]) -> Result<(String, String)> {
    let lower = name.to_ascii_lowercase();
    let (head, tail) = lower
        .split_once(DYNAMIC_UPDATE_INFIX)
        .context("invalid dynamic alias name")?;
    let generation = tail.get(..36).context("invalid alias generation")?;
    ensure!(
        Uuid::parse_str(generation)?.hyphenated().to_string() == generation
            && history.iter().any(|g| g == generation),
        "unbound alias generation"
    );
    Ok((format!("{head}{}", &tail[36..]), generation.to_owned()))
}

fn alias_for(name: &str, generation: Uuid) -> String {
    let lower = name.to_ascii_lowercase();
    let (stem, tail) = lower
        .split_once('.')
        .map_or((lower.as_str(), String::new()), |(stem, suffix)| {
            (stem, format!(".{suffix}"))
        });
    format!("{stem}{DYNAMIC_UPDATE_INFIX}{generation}{tail}")
}

pub(crate) fn effective(active: &[StoredRow], staged: &[StoredRow]) -> Vec<StoredRow> {
    let replaced: BTreeSet<_> = staged.iter().map(|r| r.name.to_lowercase()).collect();
    active
        .iter()
        .filter(|r| !replaced.contains(&r.name.to_lowercase()))
        .chain(staged)
        .cloned()
        .collect()
}

pub(crate) fn require_changed_help_version(
    active: &VersionsRow,
    staged: &VersionsRow,
    name: &str,
) -> Result<()> {
    let version = |map: &VersionsRow| -> Result<uuid::Uuid> {
        let mut entries = map
            .entries
            .iter()
            .filter(|(row, _)| row.eq_ignore_ascii_case(name));
        let (_, value) = entries
            .next()
            .context("changed owner Help lacks its exact version entry")?;
        ensure!(
            entries.next().is_none() && !value.is_nil(),
            "changed owner Help has duplicate or nil version entries"
        );
        Ok(*value)
    };
    ensure!(
        version(active)? != version(staged)?,
        "changed owner Help must have a distinct staged version"
    );
    Ok(())
}

/// A retained Help generation may not introduce removed or unrelated versions.
pub(crate) fn require_history_version_delta(
    previous: &VersionsRow,
    next: &VersionsRow,
    owner: &str,
    body: &str,
    generation: uuid::Uuid,
) -> Result<()> {
    require_changed_help_version(previous, next, body)?;
    let previous_names: BTreeMap<_, _> = previous
        .entries
        .iter()
        .map(|(n, v)| (n.to_ascii_lowercase(), v))
        .collect();
    let next_names: BTreeMap<_, _> = next
        .entries
        .iter()
        .map(|(n, v)| (n.to_ascii_lowercase(), v))
        .collect();
    let allowed = BTreeSet::from([
        owner.to_ascii_lowercase(),
        body.to_ascii_lowercase(),
        configuration_rows::ROOT.to_owned(),
        configuration_rows::VERSION.to_owned(),
        configuration_rows::VERSIONS.to_owned(),
    ]);
    ensure!(
        !generation.is_nil()
            && previous.generation != generation
            && next.generation == generation
            && previous_names.len() == previous.entries.len()
            && next_names.len() == next.entries.len()
            && previous_names.keys().eq(next_names.keys())
            && previous_names.contains_key(&owner.to_ascii_lowercase())
            && next_names
                .iter()
                .all(|(name, version)| previous_names.get(name) == Some(version)
                    || allowed.contains(name)),
        "retained owner Help history changes unmeasured versions or generation identity"
    );
    Ok(())
}

fn require_file_first_version_delta(
    previous: &VersionsRow,
    next: &VersionsRow,
    owner: &str,
    body: &str,
    generation: Uuid,
) -> Result<()> {
    // File's independently measured initial native map omits its three
    // physical embedded service rows. The first partial stage normalizes
    // exactly that roster. SQL and later generations keep exact inventory.
    let embedded = [
        configuration_rows::ROOT,
        configuration_rows::VERSION,
        configuration_rows::VERSIONS,
    ];
    let is_embedded = |name: &str| embedded.iter().any(|n| name.eq_ignore_ascii_case(n));
    let old_count = previous
        .entries
        .iter()
        .filter(|(n, _)| is_embedded(n))
        .count();
    let new_entries = next
        .entries
        .iter()
        .filter(|(n, _)| is_embedded(n))
        .collect::<Vec<_>>();
    ensure!(
        new_entries.len() == embedded.len()
            && embedded.iter().all(|name| new_entries
                .iter()
                .filter(|(n, v)| n.eq_ignore_ascii_case(name) && !v.is_nil())
                .count()
                == 1),
        "File first dynamic Help has an unmeasured embedded service inventory"
    );
    if old_count == embedded.len() {
        return require_history_version_delta(previous, next, owner, body, generation);
    }
    ensure!(
        old_count == 0,
        "File ordinary map has a partial embedded service inventory"
    );
    let mut normalized = next.clone();
    normalized.entries.retain(|(name, _)| !is_embedded(name));
    normalized.count = normalized.entries.len() + 1;
    require_history_version_delta(previous, &normalized, owner, body, generation)
}

/// Exact five-row retained pair. This semantic gate is shared by every
/// backend; only acquisition and publication of physical rows differ.
pub(crate) fn admit_pair(
    source: &ConfigurationSnapshot,
    previous: &VersionsRow,
    staged: &VersionsRow,
    assets: &BTreeSet<String>,
    file_first: bool,
) -> Result<String> {
    ensure!(
        source.staged.len() == 5 && source.staged.iter().all(singleton),
        "owner Help needs one complete retained five-row stage"
    );
    let bodies: Vec<_> = source
        .staged
        .iter()
        .filter(|row| assets.contains(&row.name.to_ascii_lowercase()))
        .collect();
    ensure!(
        bodies.len() == 1,
        "stage lacks one typed retained Catalog/Document Help body"
    );
    let body = bodies[0].name.to_ascii_lowercase();
    let RowName::Body { owner, .. } = classify_name(&body) else {
        anyhow::bail!("typed staged Help has no exact owner");
    };
    let owner = owner.to_ascii_lowercase();
    let names = source
        .staged
        .iter()
        .map(|row| row.name.to_ascii_lowercase())
        .collect::<BTreeSet<_>>();
    ensure!(
        names
            == BTreeSet::from([
                owner.clone(),
                body.clone(),
                configuration_rows::ROOT.to_owned(),
                configuration_rows::VERSION.to_owned(),
                configuration_rows::VERSIONS.to_owned()
            ]),
        "owner Help stage changes unrelated metadata or service rows"
    );
    if file_first {
        require_file_first_version_delta(previous, staged, &owner, &body, staged.generation)?;
    } else {
        require_history_version_delta(previous, staged, &owner, &body, staged.generation)?;
    }
    for row in &source.staged {
        let mut old = source
            .active
            .iter()
            .filter(|r| r.name.eq_ignore_ascii_case(&row.name));
        let prior = old
            .next()
            .context("retained Help stage has no active preimage")?;
        ensure!(
            old.next().is_none() && singleton(prior),
            "unmeasured retained Help physical preimage"
        );
        if row.name.eq_ignore_ascii_case(&body) {
            let old = inflate_complete_row(&prior.bytes)?;
            let next = inflate_complete_row(&row.bytes)?;
            validate_help_plaintext(&old)?;
            validate_help_plaintext(&next)?;
            ensure!(
                old != next,
                "paired Help stage has no genuine effective body change"
            );
        } else if row.name.eq_ignore_ascii_case(configuration_rows::ROOT)
            || row.name.eq_ignore_ascii_case(configuration_rows::VERSION)
        {
            ensure!(
                prior.bytes == row.bytes,
                "paired Help stage changes an ordinary service row"
            );
        } else if row.name.eq_ignore_ascii_case(&owner) {
            ensure!(
                inflate_complete_row(&prior.bytes)? == inflate_complete_row(&row.bytes)?,
                "paired Help stage changes owner descriptor semantics"
            );
        } else {
            ensure!(
                &parse_versions_plain(&inflate_complete_row(&prior.bytes)?)? == previous
                    && &parse_versions_plain(&inflate_complete_row(&row.bytes)?)? == staged,
                "paired Help versions differ from exact effective stage"
            );
        }
    }
    Ok(body)
}

/// The marker is not sufficient evidence: every declared generation must
/// carry exactly one retained typed owner/Help pair and its versions map.
/// Aliases are physically immutable; the renamed copies are only a semantic
/// projection of the effective active configuration.
pub(crate) struct HistoryStep {
    pub(crate) generation: uuid::Uuid,
    pub(crate) owner: String,
    pub(crate) body: String,
    aliases: Vec<StoredRow>,
}

pub(crate) fn history_steps(
    history: &DynamicHistory,
    aliases: &[StoredRow],
    assets: &BTreeSet<String>,
) -> Result<Vec<HistoryStep>> {
    let generations: Vec<_> = history
        .generations
        .iter()
        .map(ToString::to_string)
        .collect();
    let mut seen = BTreeSet::new();
    let mut steps = BTreeMap::<String, Vec<StoredRow>>::new();
    for row in aliases {
        if row.name.eq_ignore_ascii_case(DYNAMIC_MARKER) {
            continue;
        }
        ensure!(
            row.part == 0
                && row.attributes == 0
                && row.data_size == row.bytes.len() as u64
                && seen.insert(row.name.to_ascii_lowercase()),
            "unmeasured or duplicate Help history alias"
        );
        let (ordinary, generation) = parse_alias(&row.name, &generations)?;
        let mut semantic = row.clone();
        semantic.name = ordinary;
        steps.entry(generation).or_default().push(semantic);
    }
    let mut output = Vec::new();
    for generation in &history.generations {
        let rows = steps
            .remove(&generation.to_string())
            .context("missing Help history generation")?;
        let bodies: Vec<_> = rows.iter().filter(|r| assets.contains(&r.name)).collect();
        ensure!(
            rows.len() == 3 && bodies.len() == 1,
            "history generation is not one retained typed Help pair"
        );
        let body = bodies[0].name.clone();
        let RowName::Body { owner, .. } = classify_name(&body) else {
            anyhow::bail!("typed Help history asset has no owner");
        };
        let owner = owner.to_ascii_lowercase();
        let names: BTreeSet<_> = rows.iter().map(|r| r.name.as_str()).collect();
        ensure!(
            names == BTreeSet::from([owner.as_str(), body.as_str(), configuration_rows::VERSIONS]),
            "history alias names differ from the complete owner/Help pair"
        );
        output.push(HistoryStep {
            generation: *generation,
            owner,
            body,
            aliases: rows,
        });
    }
    ensure!(
        steps.is_empty(),
        "unbound or duplicate Help history generation"
    );
    Ok(output)
}

pub(crate) fn help_props_alias(generation: uuid::Uuid) -> Result<String> {
    rows::HELP_PROPS
        .strip_suffix(ibcmd_restructure::service_cache::SI_SUFFIX)
        .context("HelpProps has no SI suffix")?;
    Ok(alias_for(rows::HELP_PROPS, generation))
}

pub(crate) fn project_history(
    source: &mut ConfigurationSnapshot,
    history: &DynamicHistory,
    history_rows: &[StoredRow],
    assets: &BTreeSet<String>,
    ordinary: &VersionsRow,
    profile: BootstrapProfile,
) -> Result<(VersionsRow, Vec<u8>)> {
    let ConfigSnapshotMarker { config, params } = bound_history_markers(source, history_rows)?;
    ensure!(
        &parse_dynamic_history(Some(&config.bytes), Some(&params.bytes))? == history
            && history.ordinary == Some(ordinary.generation)
            && !ordinary.generation.is_nil()
            && !history.generations.is_empty()
            && history
                .generations
                .iter()
                .all(|g| !g.is_nil() && *g != ordinary.generation)
            && history.generations.iter().collect::<BTreeSet<_>>().len()
                == history.generations.len(),
        "Help history marker/base generation identity differs"
    );
    let mut versions = ordinary.clone();
    let mut props = logical_stored_row("Params", &source.params, rows::HELP_PROPS)?
        .context("ordinary HelpProps missing")?;
    let file_storage = source
        .active
        .iter()
        .find(|r| r.name.eq_ignore_ascii_case(configuration_rows::VERSIONS))
        .is_some_and(|row| matches!(&row.creation, StoredTimestamp::File(_)));
    for (index, step) in history_steps(history, history_rows, assets)?
        .into_iter()
        .enumerate()
    {
        let old = |name| -> Result<Vec<u8>> {
            logical_stored_row("Config", &source.active, name)?.context("history preimage missing")
        };
        let new = |name| -> Result<Vec<u8>> {
            logical_stored_row("Config alias", &step.aliases, name)?
                .context("history alias missing")
        };
        let old_owner = inflate_complete_row(&old(&step.owner)?)?;
        let next_owner = inflate_complete_row(&new(&step.owner)?)?;
        ensure!(
            old_owner == next_owner,
            "Help history changes owner descriptor semantics"
        );
        let old_body = inflate_complete_row(&old(&step.body)?)?;
        let next_body = inflate_complete_row(&new(&step.body)?)?;
        validate_help_plaintext(&old_body)?;
        validate_help_plaintext(&next_body)?;
        ensure!(
            old_body != next_body,
            "Help history lacks a real body change"
        );
        let next_versions =
            parse_versions_plain(&inflate_complete_row(&new(configuration_rows::VERSIONS)?)?)?;
        if file_storage && index == 0 {
            require_file_first_version_delta(
                &versions,
                &next_versions,
                &step.owner,
                &step.body,
                step.generation,
            )?;
        } else {
            require_history_version_delta(
                &versions,
                &next_versions,
                &step.owner,
                &step.body,
                step.generation,
            )?;
        }
        let next = effective(&source.active, &step.aliases);
        let expected = help_props::reconcile(&next, &next_versions, profile, Some(props.clone()))?
            .unwrap_or(props);
        let actual = logical_stored_row(
            "Params",
            &source.params,
            &help_props_alias(step.generation)?,
        )?
        .context("Help history lacks effective HelpProps alias")?;
        ensure!(
            inflate_complete_row(&expected)? == inflate_complete_row(&actual)?,
            "Help history alias payload disagrees with typed source"
        );
        source.active = next;
        versions = next_versions;
        props = actual;
    }
    Ok((versions, props))
}

pub(crate) struct ConfigSnapshotMarker<'a> {
    pub(crate) config: &'a StoredRow,
    pub(crate) params: &'a StoredRow,
}

pub(crate) fn bound_history_markers<'a>(
    source: &'a ConfigurationSnapshot,
    history_rows: &'a [StoredRow],
) -> Result<ConfigSnapshotMarker<'a>> {
    fn marker(source: &[StoredRow]) -> Result<&StoredRow> {
        let mut matches = source
            .iter()
            .filter(|row| row.name.eq_ignore_ascii_case(DYNAMIC_MARKER));
        let row = matches
            .next()
            .context("missing bound Help history marker")?;
        ensure!(
            matches.next().is_none()
                && row.part == 0
                && row.attributes == 0
                && row.data_size == row.bytes.len() as u64,
            "unmeasured Help history marker metadata"
        );
        Ok(row)
    }
    Ok(ConfigSnapshotMarker {
        config: marker(history_rows)?,
        params: marker(&source.params)?,
    })
}

/// Publish only the already admitted paired stage's configuration rows and
/// the ordered generation markers. The service planner publishes SI/Files
/// separately from the very same source snapshot.
pub(crate) fn publish_config_generation(
    output: &mut ConfigurationSnapshot,
    ordinary: Uuid,
    generation: Uuid,
    history: &[Uuid],
    now: &StoredTimestamp,
) -> Result<()> {
    let existing_config = logical_stored_row("Config", &output.active, DYNAMIC_MARKER)?;
    let existing_params = logical_stored_row("Params", &output.params, DYNAMIC_MARKER)?;
    let parsed = parse_dynamic_history(existing_config.as_deref(), existing_params.as_deref())?;
    ensure!(
        parsed.generations == history
            && if history.is_empty() {
                parsed.ordinary.is_none()
            } else {
                parsed.ordinary == Some(ordinary)
            },
        "dynamic marker history differs from admitted generation"
    );
    ensure!(
        !ordinary.is_nil()
            && !generation.is_nil()
            && ordinary != generation
            && !history.contains(&generation)
            && history.iter().all(|g| !g.is_nil() && *g != ordinary)
            && history.iter().collect::<BTreeSet<_>>().len() == history.len(),
        "invalid new dynamic generation identity"
    );
    ensure!(
        output.staged.len() == 5 && output.staged.iter().all(singleton),
        "dynamic publication needs the complete five-row stage"
    );
    let in_place = |name: &str| {
        name.eq_ignore_ascii_case(configuration_rows::ROOT)
            || name.eq_ignore_ascii_case(configuration_rows::VERSION)
    };
    let mut stage = std::mem::take(&mut output.staged);
    for row in &mut stage {
        if in_place(&row.name) {
            output
                .active
                .retain(|old| !old.name.eq_ignore_ascii_case(&row.name));
        } else {
            row.name = alias_for(&row.name, generation);
            ensure!(
                !output
                    .active
                    .iter()
                    .any(|old| old.name.eq_ignore_ascii_case(&row.name)),
                "dynamic alias already exists"
            );
        }
    }
    output.active.append(&mut stage);
    let mut current = history.to_vec();
    current.push(generation);
    let names = current
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",");
    upsert_marker(
        &mut output.active,
        format!("\u{feff}{{1,{},{names}}}", current.len()).into_bytes(),
        now,
    )?;
    upsert_marker(
        &mut output.params,
        format!("\u{feff}{{0,{},{ordinary},{names}}}", current.len() + 1).into_bytes(),
        now,
    )?;
    Ok(())
}

fn singleton(row: &StoredRow) -> bool {
    row.part == 0 && row.attributes == 0 && row.data_size == row.bytes.len() as u64
}

fn upsert_marker(rows: &mut Vec<StoredRow>, bytes: Vec<u8>, now: &StoredTimestamp) -> Result<()> {
    let previous: Vec<_> = rows
        .iter()
        .filter(|r| r.name.eq_ignore_ascii_case(DYNAMIC_MARKER))
        .collect();
    ensure!(
        previous.len() <= 1 && previous.iter().all(|row| singleton(row)),
        "unmeasured dynamic marker preimage"
    );
    let creation = previous
        .first()
        .map_or_else(|| now.clone(), |row| row.creation.clone());
    rows.retain(|r| !r.name.eq_ignore_ascii_case(DYNAMIC_MARKER));
    rows.push(StoredRow {
        name: DYNAMIC_MARKER.into(),
        part: 0,
        creation,
        modified: now.clone(),
        attributes: 0,
        data_size: bytes.len() as u64,
        bytes,
    });
    Ok(())
}

fn special(name: &str) -> bool {
    name.eq_ignore_ascii_case(DYNAMIC_MARKER)
        || name.to_ascii_lowercase().contains(DYNAMIC_UPDATE_INFIX)
}

pub(super) fn has_dynamic_state(source: &ConfigurationSnapshot) -> bool {
    source
        .active
        .iter()
        .chain(&source.params)
        .any(|r| special(&r.name))
}

/// Physical inventory adapter for File and PostgreSQL. The SQL Server
/// reader applies the same typed roster to its independently bound metas.
fn service_collection<'a>(
    params: &'a [StoredRow],
    history: &DynamicHistory,
) -> Result<BTreeMap<String, &'a StoredRow>> {
    let expected: BTreeSet<String> = CACHE_ORDER.iter().map(|n| n.to_ascii_lowercase()).collect();
    let mut ordinary = BTreeMap::new();
    let names: Vec<_> = history
        .generations
        .iter()
        .map(ToString::to_string)
        .collect();
    let mut by_generation = BTreeMap::<String, BTreeSet<String>>::new();
    let mut aliases = Vec::new();
    for row in params {
        let name = row.name.to_ascii_lowercase();
        if name.contains(DYNAMIC_UPDATE_INFIX) {
            ensure!(singleton(row), "unmeasured physical SI history alias");
            let (base, generation) = parse_alias(&name, &names)?;
            ensure!(
                expected.contains(&base)
                    && by_generation
                        .entry(generation)
                        .or_default()
                        .insert(base.clone()),
                "unmeasured or duplicate SI history alias"
            );
            aliases.push((base, row));
        } else if name.ends_with(SI_SUFFIX) {
            ensure!(
                singleton(row) && expected.contains(&name) && ordinary.insert(name, row).is_none(),
                "unmeasured or duplicate ordinary service cache"
            );
        }
    }
    ensure!(
        ordinary.keys().cloned().collect::<BTreeSet<_>>() == expected
            && names
                .iter()
                .all(|g| by_generation.get(g) == Some(&expected)),
        "dynamic Help requires the complete ordinary and historical SI collections"
    );
    for (name, row) in aliases {
        let prior = ordinary[&name];
        ensure!(
            name.eq_ignore_ascii_case(rows::HELP_PROPS)
                || (row.data_size == prior.data_size && row.bytes == prior.bytes),
            "historical SI alias payload differs outside typed HelpProps"
        );
    }
    let versions: Vec<_> = params
        .iter()
        .filter(|r| r.name.eq_ignore_ascii_case(SI_VERSIONS))
        .collect();
    ensure!(
        versions.len() == 1 && singleton(versions[0]),
        "dynamic Help needs the native singleton SI version map"
    );
    si::validate_cache_versions(&versions[0].bytes)?;
    Ok(ordinary)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HelpMode {
    Force,
    Fold,
}

/// Build the complete logical postimage over an already locked backend
/// snapshot. This does not implement live platform session coordination:
/// File/PG executors retain their existing exclusive publication locks.
pub(super) fn plan_transition(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    now: &StoredTimestamp,
    mobile_generation: Uuid,
    mode: HelpMode,
) -> Result<(ConfigurationSnapshot, Uuid)> {
    use super::{help_search, structural};
    let state = source.validate()?;
    let ActiveConfiguration::Applied(ordinary) = state.active else {
        anyhow::bail!("dynamic owner Help needs an already applied configuration");
    };
    let staged = state.staged.context("dynamic owner Help needs a stage")?;
    ensure!(source.active.iter().chain(&source.staged).chain(&source.params).chain(&source.files)
        .all(|r|super::same_backend(&r.creation,now) && super::same_backend(&r.modified,now)),
        "dynamic publication clock belongs to another storage backend");
    let c_marker = logical_stored_row("Config", &source.active, DYNAMIC_MARKER)?;
    let p_marker = logical_stored_row("Params", &source.params, DYNAMIC_MARKER)?;
    let history = parse_dynamic_history(c_marker.as_deref(), p_marker.as_deref())?;
    let ordinary_cache = service_collection(&source.params, &history)?;
    let mut projected = source.clone();
    let aliases = projected
        .active
        .iter()
        .filter(|r| special(&r.name))
        .cloned()
        .collect::<Vec<_>>();
    projected.active.retain(|r| !special(&r.name));
    let assets = help_props::asset_names(&projected.active)?
        .into_iter()
        .map(|n| n.to_ascii_lowercase())
        .collect();
    let (previous, initial_props) = if history.generations.is_empty() {
        ensure!(
            mode == HelpMode::Force
                && history.ordinary.is_none()
                && aliases.is_empty()
                && p_marker.is_none(),
            "exclusive Help folding needs a complete typed history; first force needs no pending state"
        );
        (
            ordinary.clone(),
            ordinary_cache[rows::HELP_PROPS].bytes.clone(),
        )
    } else {
        project_history(
            &mut projected,
            &history,
            &aliases,
            &assets,
            &ordinary,
            profile,
        )?
    };
    let file_first = history.generations.is_empty() && matches!(now, StoredTimestamp::File(_));
    admit_pair(&projected, &previous, &staged, &assets, file_first)?;
    // The exact File-first embedded normalization above is not a metadata
    // lifecycle change, but the shared checker counts its inventory entries.
    let expected_added = if file_first {
        staged
            .entries
            .len()
            .checked_sub(previous.entries.len())
            .context("File embedded inventory shrank")?
    } else {
        0
    };
    // The structural checker sees the actual effective metadata, not the
    // stale ordinary map or the physical history marker of the base.
    projected.params.retain(|row| !special(&row.name));
    let verdict = super::check_change(&projected, profile)?;
    ensure!(
        !verdict.needs_restructuring
            && verdict.is_conclusive()
            && verdict.stats.unreadable == 0
            && verdict.stats.body_files_not_compared == 0
            && verdict.stats.added_files == expected_added
            && verdict.stats.removed_files == 0
            && verdict.stats.format_upgrades == 0,
        "dynamic owner Help needs a conclusive in-place metadata comparison"
    );
    let props = help_props::reconcile(
        &effective(&projected.active, &projected.staged),
        &staged,
        profile,
        Some(initial_props.clone()),
    )?
    .unwrap_or(initial_props);
    let mut output = source.clone();
    let new_map = si::renew_cache_versions(
        &logical_stored_row("Params", &source.params, SI_VERSIONS)?
            .context("SI version map missing")?,
    )?;
    if mode == HelpMode::Force {
        publish_config_generation(
            &mut output,
            ordinary.generation,
            staged.generation,
            &history.generations,
            now,
        )?;
        for name in CACHE_ORDER {
            let ordinary = ordinary_cache[*name];
            let mut alias = (*ordinary).clone();
            alias.name = alias_for(name, staged.generation);
            ensure!(
                !output
                    .params
                    .iter()
                    .any(|r| r.name.eq_ignore_ascii_case(&alias.name)),
                "new SI alias already exists"
            );
            alias.creation = now.clone();
            alias.modified = now.clone();
            if name.eq_ignore_ascii_case(rows::HELP_PROPS) {
                alias.bytes = props.clone();
                alias.data_size = alias.bytes.len() as u64;
            }
            output.params.push(alias);
        }
    } else {
        output.active = effective(&projected.active, &projected.staged);
        output.staged.clear();
        output.params.retain(|r| !special(&r.name));
        structural::replace(&mut output.params, rows::HELP_PROPS, &props, true, now)?;
        for row in output
            .params
            .iter_mut()
            .filter(|row| CACHE_ORDER.iter().any(|n| row.name.eq_ignore_ascii_case(n)))
        {
            row.creation = now.clone();
            row.modified = now.clone();
        }
    }
    structural::replace(&mut output.params, SI_VERSIONS, &new_map, false, now)?;
    let mut master =
        help_search::plan_master_invalidation(&projected, &previous, &staged, profile)?
            .into_iter()
            .map(|service| (service.name, service.bytes))
            .collect::<BTreeMap<_, _>>();
    let master_names = help_search::master_file_names(&projected.active, profile)?;
    ensure!(
        !master_names.is_empty(),
        "dynamic owner Help lacks native master stream closure"
    );
    let first = history.generations.is_empty();
    ensure!(
        !first || master.keys().cloned().collect::<BTreeSet<_>>() == master_names,
        "first dynamic Help requires full measured master-stream invalidation"
    );
    for name in master_names {
        let original = logical_stored_row("Files", &source.files, &name)?
            .context("native master stream preimage missing")?;
        let bytes = master.remove(&name).unwrap_or(original);
        structural::replace(&mut output.files, &name, &bytes, first, now)?;
    }
    ensure!(master.is_empty(), "unmeasured dynamic master-stream write");
    let mobile: Vec<_> = source
        .files
        .iter()
        .filter(|r| r.name.eq_ignore_ascii_case(MOBILE_VERSIONS))
        .collect();
    ensure!(
        mobile.len() == 1 && singleton(mobile[0]),
        "typed Help needs the measured MobileVersions singleton"
    );
    let next = crate::mssql_config_apply::versions::mobile_versions_prepend(
        &mobile[0].bytes,
        mobile_generation,
    )?;
    structural::replace(&mut output.files, MOBILE_VERSIONS, &next, true, now)?;
    output.validate()?;
    output.fingerprint()?;
    Ok((output, staged.generation))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_first_version_inventory_adds_only_the_three_embedded_service_entries() {
        let owner = Uuid::from_u128(100).to_string();
        let body = format!("{owner}.1");
        let previous = VersionsRow {
            generation: Uuid::from_u128(1),
            count: 3,
            entries: vec![
                (owner.clone(), Uuid::from_u128(2)),
                (body.clone(), Uuid::from_u128(3)),
            ],
        };
        let generation = Uuid::from_u128(4);
        let mut next = previous.clone();
        next.generation = generation;
        next.entries[1].1 = Uuid::from_u128(5);
        for (i, name) in [
            configuration_rows::ROOT,
            configuration_rows::VERSION,
            configuration_rows::VERSIONS,
        ]
        .into_iter()
        .enumerate()
        {
            next.entries
                .push((name.into(), Uuid::from_u128(10 + i as u128)));
            next.count += 1;
        }
        assert!(
            require_history_version_delta(&previous, &next, &owner, &body, generation).is_err()
        );
        assert!(
            require_file_first_version_delta(&previous, &next, &owner, &body, generation).is_ok(),
            "File initial native map adds exactly root/version/versions"
        );
        let mut wrong = next.clone();
        wrong.entries.pop();
        wrong.count -= 1;
        assert!(
            require_file_first_version_delta(&previous, &wrong, &owner, &body, generation).is_err()
        );
        wrong = next.clone();
        wrong
            .entries
            .push((Uuid::from_u128(99).to_string(), Uuid::from_u128(19)));
        wrong.count += 1;
        assert!(
            require_file_first_version_delta(&previous, &wrong, &owner, &body, generation).is_err()
        );
        wrong = next.clone();
        wrong.entries.remove(0);
        wrong.count -= 1;
        assert!(
            require_file_first_version_delta(&previous, &wrong, &owner, &body, generation).is_err()
        );
    }

    #[test]
    fn portable_si_history_requires_all_sixteen_exact_aliases_per_generation() {
        let stamp = StoredTimestamp::File([1; 7]);
        let row = |name: &str, bytes: Vec<u8>| StoredRow {
            name: name.into(),
            part: 0,
            creation: stamp.clone(),
            modified: stamp.clone(),
            attributes: 0,
            data_size: bytes.len() as u64,
            bytes,
        };
        let history = DynamicHistory {
            ordinary: Some(Uuid::from_u128(10)),
            generations: vec![Uuid::from_u128(11), Uuid::from_u128(12)],
        };
        let mut params = CACHE_ORDER
            .iter()
            .map(|name| row(name, vec![1]))
            .collect::<Vec<_>>();
        let values = CACHE_ORDER
            .iter()
            .enumerate()
            .map(|(i, name)| format!("\"{name}\",{}", Uuid::from_u128(100 + i as u128)))
            .collect::<Vec<_>>()
            .join(",");
        params.push(row(
            SI_VERSIONS,
            format!("\u{feff}{{0,16,{values}}}").into_bytes(),
        ));
        for generation in &history.generations {
            for name in CACHE_ORDER {
                params.push(row(
                    &alias_for(name, *generation),
                    if *name == rows::HELP_PROPS {
                        vec![2]
                    } else {
                        vec![1]
                    },
                ));
            }
        }
        assert!(service_collection(&params, &history).is_ok());
        let mut partial = params.clone();
        partial.pop();
        assert!(service_collection(&partial, &history).is_err());
        let mut changed = params.clone();
        let name = alias_for(
            CACHE_ORDER
                .iter()
                .copied()
                .find(|n| *n != rows::HELP_PROPS)
                .unwrap(),
            history.generations[1],
        );
        changed.iter_mut().find(|r| r.name == name).unwrap().bytes = vec![3];
        assert!(service_collection(&changed, &history).is_err());
        let mut duplicate = params.clone();
        duplicate.push(params.last().unwrap().clone());
        assert!(service_collection(&duplicate, &history).is_err());
        let mut orphan = params.clone();
        orphan.push(row(
            &alias_for(rows::HELP_PROPS, Uuid::from_u128(999)),
            vec![2],
        ));
        assert!(service_collection(&orphan, &history).is_err());
    }

    #[test]
    fn retained_config_generation_publishes_exact_stage_headers_and_preserves_prior_aliases() {
        let old = StoredTimestamp::File([1; 7]);
        let staged_at = StoredTimestamp::File([2; 7]);
        let now = StoredTimestamp::File([3; 7]);
        let ordinary = Uuid::from_u128(1);
        let previous = Uuid::from_u128(2);
        let generation = Uuid::from_u128(3);
        let owner = Uuid::from_u128(4).to_string();
        let body = format!("{owner}.1");
        let row = |name: &str, value: &[u8], ts: &StoredTimestamp| StoredRow {
            name: name.into(),
            part: 0,
            creation: ts.clone(),
            modified: ts.clone(),
            attributes: 0,
            data_size: value.len() as u64,
            bytes: value.to_vec(),
        };
        let marker = |config: bool| {
            if config {
                format!("\u{feff}{{1,1,{previous}}}")
            } else {
                format!("\u{feff}{{0,2,{ordinary},{previous}}}")
            }
        };
        let base_versions = row(configuration_rows::VERSIONS, b"base", &old);
        let prior = row(
            &format!("{owner}{DYNAMIC_UPDATE_INFIX}{previous}.1"),
            b"prior",
            &old,
        );
        let staged = vec![
            row(configuration_rows::ROOT, b"root", &staged_at),
            row(configuration_rows::VERSION, b"version", &staged_at),
            row(configuration_rows::VERSIONS, b"next", &staged_at),
            row(&owner, b"owner", &staged_at),
            row(&body, b"body", &staged_at),
        ];
        let mut output = ConfigurationSnapshot {
            active: vec![
                row(configuration_rows::ROOT, b"root", &old),
                row(configuration_rows::VERSION, b"version", &old),
                base_versions.clone(),
                prior.clone(),
                row(DYNAMIC_MARKER, marker(true).as_bytes(), &old),
            ],
            staged: staged.clone(),
            params: vec![row(DYNAMIC_MARKER, marker(false).as_bytes(), &old)],
            files: Vec::new(),
            published_schema: Vec::new(),
            schema_storage: Vec::new(),
        };
        publish_config_generation(&mut output, ordinary, generation, &[previous], &now).unwrap();
        assert!(
            output.staged.is_empty(),
            "dynamic publication must consume the exact stage"
        );
        assert!(output.active.contains(&base_versions) && output.active.contains(&prior));
        for mut expected in staged {
            if expected.name != configuration_rows::ROOT
                && expected.name != configuration_rows::VERSION
            {
                let (head, tail) = expected
                    .name
                    .split_once('.')
                    .map(|(a, b)| (a, format!(".{b}")))
                    .unwrap_or((&expected.name, String::new()));
                expected.name = format!("{head}{DYNAMIC_UPDATE_INFIX}{generation}{tail}");
            }
            assert!(output.active.contains(&expected));
        }
        let c = output
            .active
            .iter()
            .find(|r| r.name == DYNAMIC_MARKER)
            .unwrap();
        let p = output
            .params
            .iter()
            .find(|r| r.name == DYNAMIC_MARKER)
            .unwrap();
        assert_eq!(
            c.bytes,
            format!("\u{feff}{{1,2,{previous},{generation}}}").as_bytes()
        );
        assert_eq!(
            p.bytes,
            format!("\u{feff}{{0,3,{ordinary},{previous},{generation}}}").as_bytes()
        );
        for marker in [c, p] {
            assert_eq!(marker.creation, old);
            assert_eq!(marker.modified, now);
        }
    }
}
