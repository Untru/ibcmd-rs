//! Existing ExternalDataSource Files publication. Native import regenerates
//! hidden DimensionTable field identities; exclusive apply then refreshes
//! only the affected root's EDB header and its generation-local owner vector.
//! A root Comment by itself does neither. Stored Config descriptors retain
//! the actual new identities, not a normalized projection.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    brace::parse_row_strict,
    external_data_source_children::{
        BoundChild, appended_table_fields, bound_children, dimension_builtin_regeneration,
        dimension_table_builtin_field_ids, owned_form_members, removed_table_fields,
        without_owned_forms,
    },
    root::export::configuration_service_facts,
};
use ibcmd_restructure::{
    configuration_service::{inflate_complete_row, parse_root_plain},
    names::deflate,
    schema::{external_data_source_child_layout as child, external_data_source_layout as layout},
    service_cache::{DB_NAMES, configuration_rows, rows},
};
use ibcmd_restructure_engine::restructure::{
    bootstrap::{
        BootstrapProfile, ExistingEdsCacheInput, ExistingEdsCachePlan, ExistingRoleRightsInventory,
        ServiceRow, project_existing_eds_fields,
    },
    external_source_vector::{decode_owner_vector, encode_owner_vector},
};
use uuid::Uuid;

use super::check::Rows;
use crate::{
    mssql_config_apply::versions::VersionsRow,
    snapshot::{StoredRow, StoredTimestamp, logical_stored_row},
};

fn read_descriptor(rows: &Rows<'_>, id: &str) -> Result<Vec<u8>> {
    rows.complete_content(id)?
        .with_context(|| format!("missing stored EDS descriptor {id}"))
}

fn root_ids(rows: &Rows<'_>) -> Result<Vec<String>> {
    let root = parse_root_plain(&read_descriptor(rows, configuration_rows::ROOT)?)?;
    let descriptor = parse_row_strict(&read_descriptor(rows, &root.configuration_uuid)?)?;
    let facts = configuration_service_facts(&descriptor)?;
    ensure!(
        facts.uuid == root.configuration_uuid,
        "EDS configuration root identity differs"
    );
    let mut roots = Vec::new();
    for (kind, ids) in facts.children {
        if kind == layout::KIND {
            roots.extend(ids);
        }
    }
    roots.sort();
    Ok(roots)
}

fn owner_file(owner: Uuid) -> String {
    format!("{}{owner}_{}", layout::FILE_OWNER_PREFIX, Uuid::nil())
}

/// Selected service names for SQL readers. Even absent expected rows are
/// bound under the executor's publication lock.
pub(crate) fn owner_file_names(
    active: &[StoredRow],
    effective: &[StoredRow],
) -> Result<BTreeSet<String>> {
    let mut roots = root_ids(&Rows::new(active))?;
    roots.extend(root_ids(&Rows::new(effective))?);
    let mut result = BTreeSet::new();
    if !roots.is_empty() {
        result.insert(layout::FILE_OWNER_VECTOR.to_owned());
    }
    for root in roots {
        result.insert(owner_file(Uuid::parse_str(&root)?));
    }
    Ok(result)
}

fn graph(rows: &Rows<'_>, roots: &[String]) -> Result<BTreeMap<String, BoundChild>> {
    Ok(bound_children(roots, |id| read_descriptor(rows, id))?
        .into_iter()
        .map(|node| (node.id.clone(), node))
        .collect())
}

fn hidden_identities(
    rows: &Rows<'_>,
    graph: &BTreeMap<String, BoundChild>,
) -> Result<BTreeSet<Uuid>> {
    let descriptor_ids: BTreeSet<_> = rows
        .names()
        .filter_map(|name| Uuid::parse_str(name).ok())
        .collect();
    let mut all = BTreeSet::new();
    for node in graph
        .values()
        .filter(|node| node.kind == child::DIMENSION_TABLE_KIND)
    {
        let bytes = read_descriptor(rows, &node.id)?;
        for id in dimension_table_builtin_field_ids(std::str::from_utf8(&bytes)?)? {
            let id = Uuid::parse_str(&id)?;
            ensure!(
                id.get_version_num() == 4 && !descriptor_ids.contains(&id) && all.insert(id),
                "EDS hidden field identity is duplicated or collides with a descriptor"
            );
        }
    }
    Ok(all)
}

fn require_changed_version(active: &VersionsRow, staged: &VersionsRow, id: &str) -> Result<()> {
    let version = |versions: &VersionsRow| -> Result<Uuid> {
        let found = versions
            .entries
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case(id))
            .map(|(_, version)| *version)
            .collect::<Vec<_>>();
        ensure!(
            found.len() == 1 && !found[0].is_nil(),
            "EDS changed descriptor has no unique nonnil version"
        );
        Ok(found[0])
    };
    ensure!(
        version(active)? != version(staged)?,
        "EDS changed descriptor reuses its old version"
    );
    Ok(())
}

#[derive(Default)]
struct Changes {
    owners: BTreeSet<Uuid>,
    affected: BTreeSet<Uuid>,
    exact_scope_rows: BTreeSet<String>,
    outside_exact_scope: bool,
    appended_fields: BTreeMap<String, Vec<String>>,
    removed_fields: BTreeMap<String, Vec<String>>,
}

/// The measured comment-only control changes the root's own header, not an
/// arbitrary inline attribute/function display header.
fn root_comment_only(
    before: &ibcmd_restructure::brace::Brace,
    after: &ibcmd_restructure::brace::Brace,
) -> bool {
    use ibcmd_restructure::{brace::Brace, descriptor::MetadataHeaderLayout as Header};
    fn header(row: &mut Brace) -> Option<&mut Vec<Brace>> {
        let mut node = row;
        for slot in layout::HEADER_PATH {
            node = node.as_list_mut()?.get_mut(slot)?;
        }
        node.as_list_mut()
    }
    let mut old = before.clone();
    let mut new = after.clone();
    let (Some(old_comment), Some(new_comment)) = (
        header(&mut old).and_then(|h| h.get_mut(Header::COMMENT)),
        header(&mut new).and_then(|h| h.get_mut(Header::COMMENT)),
    ) else {
        return false;
    };
    if old_comment.as_str().is_none()
        || new_comment.as_str().is_none()
        || old_comment == new_comment
    {
        return false;
    }
    *new_comment = old_comment.clone();
    old == new
}

fn changes(
    active: &Rows<'_>,
    effective: &Rows<'_>,
    old: &VersionsRow,
    new: &VersionsRow,
    form_owners: Option<&BTreeSet<String>>,
) -> Result<Changes> {
    let roots = root_ids(active)?;
    let next_roots = root_ids(effective)?;
    ensure!(
        roots == next_roots,
        "EDS root lifecycle requires its typed service transition"
    );
    if roots.is_empty() {
        return Ok(Changes::default());
    }
    let before_graph = graph(active, &roots)?;
    let after_graph = graph(effective, &next_roots)?;
    ensure!(
        before_graph == after_graph,
        "EDS nested descriptor lifecycle requires its typed service transition"
    );
    let old_hidden = hidden_identities(active, &before_graph)?;
    hidden_identities(effective, &after_graph)?;
    let owners = roots
        .iter()
        .map(|id| Uuid::parse_str(id))
        .collect::<std::result::Result<BTreeSet<_>, _>>()?;
    let mut result = Changes {
        owners,
        ..Changes::default()
    };
    for (id, kind, root) in roots.iter().map(|id| (id, layout::KIND, id)).chain(
        before_graph
            .values()
            .map(|node| (&node.id, node.kind, &node.root)),
    ) {
        let before = read_descriptor(active, id)?;
        let after = read_descriptor(effective, id)?;
        if before == after {
            continue;
        }
        let before = parse_row_strict(&before)?;
        let after = parse_row_strict(&after)?;
        if before == after {
            continue;
        }
        if kind == child::DIMENSION_TABLE_KIND
            && dimension_builtin_regeneration(&before, &after, id)?
        {
            require_changed_version(old, new, id)?;
            let raw = read_descriptor(effective, id)?;
            for hidden in dimension_table_builtin_field_ids(std::str::from_utf8(&raw)?)? {
                ensure!(
                    !old_hidden.contains(&Uuid::parse_str(&hidden)?),
                    "regenerated EDS hidden field reuses a different old identity"
                );
            }
            result.affected.insert(Uuid::parse_str(root)?);
            result.exact_scope_rows.insert(id.clone());
        } else if kind == child::TABLE_KIND
            && let Some(fields) = appended_table_fields(&before, &after, id)?
        {
            require_changed_version(old, new, id)?;
            result.affected.insert(Uuid::parse_str(root)?);
            result.exact_scope_rows.insert(id.clone());
            result.appended_fields.insert(id.clone(), fields);
        } else if kind == child::TABLE_KIND
            && let Some(fields) = removed_table_fields(&before, &after, id)?
        {
            require_changed_version(old, new, id)?;
            result.affected.insert(Uuid::parse_str(root)?);
            result.removed_fields.insert(id.clone(), fields);
            // The narrower MSSQL exact-profile capability still requires an
            // independent SQL witness for the inverse.
            result.outside_exact_scope = true;
        } else if form_owners.is_some_and(|owners| owners.contains(id))
            && [child::TABLE_KIND, child::CUBE_KIND].contains(&kind)
        {
            // Only an already source-bound retained Form projection may
            // select this route. Independently require the exact collection
            // transition; EDB/XDTO do not describe these separate leaves.
            ensure!(
                without_owned_forms(kind, &before)? == without_owned_forms(kind, &after)?
                    && owned_form_members(kind, &before)?.identities
                        != owned_form_members(kind, &after)?.identities,
                "EDS Form registry projection changes more than its declaring collection"
            );
            require_changed_version(old, new, id)?;
            result.outside_exact_scope = true;
        } else {
            // A retained descriptor's exact display-only changes are already
            // covered by the generic registry transition. Do not rewrite EDB
            // for comment-only stages, and refuse unclassified EDS fields.
            let mut display = BTreeMap::new();
            ensure!(
                super::display::compare(&before, &after, &mut display)?,
                "EDS descriptor {id} needs its typed owner/registry/XDTO transition"
            );
            if kind == layout::KIND && display.is_empty() && root_comment_only(&before, &after) {
                require_changed_version(old, new, id)?;
                result.exact_scope_rows.insert(id.clone());
            } else {
                result.outside_exact_scope = true;
            }
        }
    }
    Ok(result)
}

/// Selected SQL readers must capture *all* retained Role bodies when an EDS
/// field may be removed. A hint only: publication independently validates the
/// full transition, source references and actual stored Rights inventory.
pub(crate) fn table_field_removal_hint(
    active: &[StoredRow],
    effective: &[StoredRow],
) -> Result<bool> {
    let before = Rows::new(active);
    let after = Rows::new(effective);
    let roots = root_ids(&before)?;
    for node in graph(&before, &roots)?.values() {
        if node.kind != child::TABLE_KIND
            || !after.contains(&node.id)
            || before.same_payload(&after, &node.id)
        {
            continue;
        }
        let old = parse_row_strict(&read_descriptor(&before, &node.id)?)?;
        let new = parse_row_strict(&read_descriptor(&after, &node.id)?)?;
        if removed_table_fields(&old, &new, &node.id)?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

fn require_retained_role_references(
    effective: &[StoredRow],
    versions: &VersionsRow,
    profile: BootstrapProfile,
) -> Result<()> {
    use ibcmd_compiler_families::compiler::bodies::rights::initial::Layout;
    let rows = Rows::new(effective);
    let facts = super::help_props::configuration_facts(&rows)?;
    let roles = facts
        .children
        .iter()
        .filter(|(kind, _)| kind == Layout::KIND)
        .flat_map(|(_, ids)| ids)
        .collect::<Vec<_>>();
    if roles.is_empty() {
        return Ok(());
    }
    let entries = super::check::version_entries(versions)?;
    let mut bodies = Vec::new();
    for owner in roles {
        let name = format!("{}.{}", owner.to_ascii_lowercase(), Layout::BODY_SUFFIX);
        ensure!(
            entries.contains_key(&name) == rows.contains(&name),
            "retained Role Rights physical/version census differs: {name}"
        );
        if let Some(body) = rows.stored(&name) {
            bodies.push((owner, body));
        }
    }
    if !bodies.is_empty() {
        let inventory = ExistingRoleRightsInventory::from_effective(
            &rows.packed_descriptor_inventory()?,
            profile,
        )?;
        for (owner, body) in bodies {
            inventory.validate_stored(owner, &body).with_context(|| {
                format!("retained Role Rights cannot bind EDS field removal: {owner}")
            })?;
        }
    }
    Ok(())
}

/// Additional exact-build MSSQL admission is intentionally narrower than the
/// shared semantic service planner: only the measured retained EDS root
/// Comment, coherent hidden-field regeneration and an exact appended Table
/// Field whose cache transition must be proved by the common planner.
pub(crate) fn exact_scope_rows(
    active: &[StoredRow],
    effective: &[StoredRow],
    old: &VersionsRow,
    new: &VersionsRow,
) -> Result<BTreeSet<String>> {
    let changes = changes(&Rows::new(active), &Rows::new(effective), old, new, None)?;
    ensure!(
        !changes.outside_exact_scope && !changes.exact_scope_rows.is_empty(),
        "existing EDS exact-build scope requires a measured root Comment, hidden identity regeneration or appended Table Field"
    );
    Ok(changes.exact_scope_rows)
}

pub(crate) struct Rewrite {
    pub(crate) before: Vec<StoredRow>,
    pub(crate) bytes: Vec<u8>,
    pub(crate) set_creation: bool,
}

#[derive(Default)]
pub(crate) struct Publication {
    pub(crate) files: Vec<Rewrite>,
    pub(crate) params: Vec<ServiceRow>,
}

fn complete_preimage(files: &[StoredRow], name: &str) -> Result<(Vec<StoredRow>, Vec<u8>)> {
    let mut parts: Vec<_> = files
        .iter()
        .filter(|row| row.name.eq_ignore_ascii_case(name))
        .cloned()
        .collect();
    parts.sort_by_key(|row| row.part);
    let bytes = logical_stored_row("Files", &parts, name)?
        .with_context(|| format!("missing EDS Files record {name}"))?;
    let first = parts.first().context("empty EDS Files parts")?;
    ensure!(
        parts.iter().all(|part| part.name == first.name
            && part.creation == first.creation
            && part.modified == first.modified
            && part.attributes == 0),
        "unmeasured EDS Files part headers"
    );
    Ok((parts, bytes))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn plan(
    active: &[StoredRow],
    effective: &[StoredRow],
    files: &[StoredRow],
    params: &[StoredRow],
    old: &VersionsRow,
    new: &VersionsRow,
    profile: BootstrapProfile,
    form_owners: Option<&BTreeSet<String>>,
) -> Result<Publication> {
    let changes = changes(
        &Rows::new(active),
        &Rows::new(effective),
        old,
        new,
        form_owners,
    )?;
    if changes.affected.is_empty() {
        return Ok(Publication::default());
    }
    if !changes.removed_fields.is_empty() {
        require_retained_role_references(effective, new, profile)?;
    }
    let descriptors = |stored: &[StoredRow]| -> Result<BTreeMap<String, Vec<u8>>> {
        let rows = Rows::new(stored);
        rows.names()
            .filter(|name| {
                Uuid::parse_str(name).is_ok()
                    || [
                        configuration_rows::ROOT,
                        configuration_rows::VERSION,
                        configuration_rows::VERSIONS,
                    ]
                    .contains(&name.as_str())
            })
            .map(|name| {
                Ok((
                    name.clone(),
                    rows.stored(name)
                        .context("selected EDS descriptor vanished")?,
                ))
            })
            .collect()
    };
    let selected =
        |stored: &[StoredRow], names: &BTreeSet<String>| -> Result<BTreeMap<String, Vec<u8>>> {
            let rows = Rows::new(stored);
            names
                .iter()
                .map(|name| {
                    Ok((
                        name.clone(),
                        rows.stored(name)
                            .with_context(|| format!("missing EDS service {name}"))?,
                    ))
                })
                .collect()
        };
    let owners = changes
        .affected
        .iter()
        .map(Uuid::to_string)
        .collect::<BTreeSet<_>>();
    let cache = project_existing_eds_fields(&ExistingEdsCacheInput {
        before: &descriptors(active)?,
        effective: &descriptors(effective)?,
        params: &selected(
            params,
            &BTreeSet::from([DB_NAMES.into(), rows::REGISTRY.into(), rows::XDTO.into()]),
        )?,
        files: &selected(
            files,
            &changes.affected.iter().copied().map(owner_file).collect(),
        )?,
        owners: &owners,
        profile,
    })?;
    materialize(files, old, new, changes, cache)
}

fn materialize(
    files: &[StoredRow],
    old: &VersionsRow,
    new: &VersionsRow,
    changes: Changes,
    cache: ExistingEdsCachePlan,
) -> Result<Publication> {
    let Changes {
        owners,
        affected: changed,
        appended_fields,
        removed_fields,
        ..
    } = changes;
    if changed.is_empty() {
        return Ok(Publication::default());
    }
    ensure!(
        cache.added_fields == appended_fields && cache.removed_fields == removed_fields,
        "EDS raw field membership identities differ from typed cache projection"
    );
    let expected_params = if appended_fields.is_empty() && removed_fields.is_empty() {
        BTreeSet::new()
    } else {
        BTreeSet::from([rows::REGISTRY, rows::XDTO])
    };
    let actual_params = cache
        .params
        .iter()
        .map(|row| row.name.as_str())
        .collect::<BTreeSet<_>>();
    ensure!(
        actual_params.len() == cache.params.len() && actual_params == expected_params,
        "EDS typed cache update inventory differs"
    );
    let mut owner_states = cache.owner_states;
    ensure!(
        owner_states.len() == changed.len(),
        "EDS typed owner state census differs"
    );
    let generation = new.generation;
    ensure!(
        generation != old.generation,
        "EDS changed owners reuse the active generation"
    );
    let (vector, old_bytes) = complete_preimage(files, layout::FILE_OWNER_VECTOR)?;
    let previous = decode_owner_vector(&old_bytes)?;
    ensure!(
        previous.owners.is_subset(&owners),
        "EDS previous vector contains an unbound owner"
    );
    let mut result = Vec::new();
    for root in changed.iter().copied() {
        let (before, mut bytes) = complete_preimage(files, &owner_file(root))?;
        // Preserve the exact existing EDB payload and part boundaries: the
        // native hidden-identity-only update changes neither its virtual
        // table mapping nor serialized field values.
        let state = owner_states
            .remove(&root.to_string())
            .context("EDS owner projection missing")?;
        ensure!(
            inflate_complete_row(&bytes)? == state.before,
            "EDS owner preimage differs from the typed source projection"
        );
        if state.before != state.after {
            bytes = deflate(&state.after)?;
        }
        result.push(Rewrite {
            before,
            bytes,
            set_creation: true,
        });
    }
    result.push(Rewrite {
        before: vector,
        bytes: encode_owner_vector(&changed, generation)?,
        set_creation: false,
    });
    Ok(Publication {
        files: result,
        params: cache.params,
    })
}

pub(super) fn publish(
    files: &mut Vec<StoredRow>,
    rewrites: Vec<Rewrite>,
    now: &StoredTimestamp,
) -> Result<()> {
    for rewrite in rewrites {
        let first = rewrite
            .before
            .first()
            .context("EDS service preimage missing")?;
        let name = &first.name;
        let unchanged = rewrite
            .before
            .iter()
            .flat_map(|row| &row.bytes)
            .eq(rewrite.bytes.iter());
        files.retain(|row| !row.name.eq_ignore_ascii_case(name));
        if unchanged {
            for mut row in rewrite.before {
                if rewrite.set_creation {
                    row.creation = now.clone();
                }
                row.modified = now.clone();
                files.push(row);
            }
        } else {
            let total = u64::try_from(rewrite.bytes.len())?;
            for (part, bytes) in rewrite
                .bytes
                .chunks(super::CONFIG_ROW_PART_BYTES)
                .enumerate()
            {
                let prior = rewrite.before.get(part).unwrap_or(first);
                files.push(StoredRow {
                    name: name.clone(),
                    part: u32::try_from(part)?,
                    creation: if rewrite.set_creation {
                        now.clone()
                    } else {
                        prior.creation.clone()
                    },
                    modified: now.clone(),
                    attributes: prior.attributes,
                    data_size: total,
                    bytes: bytes.to_vec(),
                });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ibcmd_metadata_model::metadata_model::{
        DescriptorContext, compile_descriptor,
        external_data_source_children::dimension_table_builtin_field_ids, xml::MetadataXml,
    };
    use ibcmd_restructure::names::deflate;
    use std::{path::PathBuf, sync::Arc};

    pub(crate) fn row(name: &str, bytes: Vec<u8>) -> StoredRow {
        StoredRow {
            name: name.into(),
            part: 0,
            creation: StoredTimestamp::File([1; 7]),
            modified: StoredTimestamp::File([1; 7]),
            attributes: 0,
            data_size: bytes.len() as u64,
            bytes,
        }
    }

    pub(crate) fn fixture() -> (Vec<StoredRow>, String, String) {
        let matrix =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/eds-matrix");
        let anchor = PathBuf::from("eds-existing-clean-room");
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/native-evidence/8.3.27.2214/dcs-form-list-settings-server-state/seed");
        let root_xml = std::fs::read_to_string(fixture.join("Configuration.xml"))
            .unwrap()
            .replace(
                "<Catalog>CorpusList</Catalog>",
                "<ExternalDataSource>ВнешнийИсточникДанных1</ExternalDataSource>",
            )
            .replace("<Catalog>FilterProbe</Catalog>", "")
            .replace("<Report>FilterProbeReport</Report>", "");
        let configuration = anchor.join("Configuration.xml");
        let names = [
            ("root", "ExternalDataSources/ВнешнийИсточникДанных1.xml"),
            (
                "table",
                "ExternalDataSources/ВнешнийИсточникДанных1/Tables/Таблица1.xml",
            ),
            (
                "cube",
                "ExternalDataSources/ВнешнийИсточникДанных1/Cubes/Куб1.xml",
            ),
            (
                "dimension",
                "ExternalDataSources/ВнешнийИсточникДанных1/Cubes/Куб1/DimensionTables/ТаблицаИзмерения1.xml",
            ),
        ];
        let mut source = vec![(configuration.clone(), Arc::new(root_xml.into_bytes()))];
        for (stem, path) in names {
            source.push((
                anchor.join(path),
                Arc::new(std::fs::read(matrix.join(format!("{stem}.xml"))).unwrap()),
            ));
        }
        source.push((
            anchor.join("Languages/Русский.xml"),
            Arc::new(std::fs::read(fixture.join("Languages/Русский.xml")).unwrap()),
        ));
        let context = DescriptorContext::with_files(&anchor, "2.20", &source).unwrap();
        let config =
            compile_descriptor("Configuration", &configuration, &source[0].1, &context).unwrap();
        let facts = configuration_service_facts(&parse_row_strict(&config).unwrap()).unwrap();
        let mut active = vec![
            row(&facts.uuid, deflate(&config).unwrap()),
            row(
                configuration_rows::ROOT,
                deflate(format!("{{2,{},}}", facts.uuid).as_bytes()).unwrap(),
            ),
        ];
        let mut root = String::new();
        let mut dimension_id = String::new();
        for (i, (stem, _)) in names.iter().enumerate() {
            let xml = MetadataXml::parse(&source[i + 1].1).unwrap();
            let id = xml.object().unwrap().attr("uuid").unwrap().to_owned();
            if *stem == "root" {
                root = id.clone();
            }
            if *stem == "dimension" {
                dimension_id = id.clone();
            }
            let bytes = std::fs::read(matrix.join(format!("{stem}.txt"))).unwrap();
            active.push(row(&id, deflate(&bytes).unwrap()));
        }
        active.push(row(
            configuration_rows::VERSION,
            deflate(b"{106,0}").unwrap(),
        ));
        (active, root, dimension_id)
    }

    pub(crate) fn regenerate_hidden(dimension: &mut StoredRow) {
        let plain = inflate_complete_row(&dimension.bytes).unwrap();
        let mut text = String::from_utf8(plain).unwrap();
        for id in dimension_table_builtin_field_ids(&text).unwrap() {
            text = text.replace(&id, &Uuid::new_v4().to_string());
        }
        dimension.bytes = deflate(text.as_bytes()).unwrap();
        dimension.data_size = dimension.bytes.len() as u64;
    }

    pub(crate) fn append_test_table_field(active: &[StoredRow], root: &str) -> (StoredRow, String) {
        use ibcmd_restructure::{
            brace::{Brace, serialize_row},
            descriptor::MetadataHeaderLayout as Header,
        };
        let graph =
            bound_children(&[root.into()], |id| read_descriptor(&Rows::new(active), id)).unwrap();
        let table = graph
            .iter()
            .find(|node| node.kind == child::TABLE_KIND)
            .unwrap();
        let mut row = active.iter().find(|r| r.name == table.id).unwrap().clone();
        let mut tree = parse_row_strict(&inflate_complete_row(&row.bytes).unwrap()).unwrap();
        let items = tree.as_list_mut().unwrap();
        let fields = items
            .iter_mut()
            .skip(child::ROW_COLLECTIONS_START)
            .find(|node| {
                node.as_list().is_some_and(|list| {
                    list.first().and_then(Brace::as_atom) == Some(child::FIELDS_COLLECTION)
                })
            })
            .unwrap()
            .as_list_mut()
            .unwrap();
        let mut added = fields[child::COLLECTION_ITEMS_START].clone();
        let mut header = &mut added;
        for slot in [0, 1, 1, 1] {
            header = &mut header.as_list_mut().unwrap()[slot];
        }
        let header = header.as_list_mut().unwrap();
        let id = Uuid::new_v4().to_string();
        header[Header::IDENTITY].as_list_mut().unwrap()[Header::IDENTITY_UUID] = Brace::uuid(&id);
        header[Header::NAME] = Brace::str("FreshAppendedField");
        fields.push(added);
        fields[child::COLLECTION_COUNT_SLOT] =
            Brace::atom(fields.len() - child::COLLECTION_ITEMS_START);
        row.bytes = deflate(&serialize_row(&tree)).unwrap();
        row.data_size = row.bytes.len() as u64;
        (row, id)
    }

    #[test]
    fn retained_table_field_removal_has_a_separate_raw_and_profile_proof() {
        let (initial, root, _) = fixture();
        let (table, field) = append_test_table_field(&initial, &root);
        let mut expanded = initial.clone();
        *expanded
            .iter_mut()
            .find(|row| row.name == table.name)
            .unwrap() = table.clone();
        let old = VersionsRow {
            generation: Uuid::new_v4(),
            count: expanded.len() + 1,
            entries: expanded
                .iter()
                .map(|row| (row.name.clone(), Uuid::new_v4()))
                .collect(),
        };
        let mut next = old.clone();
        next.generation = Uuid::new_v4();
        next.entries
            .iter_mut()
            .find(|(name, _)| name == &table.name)
            .unwrap()
            .1 = Uuid::new_v4();
        assert!(table_field_removal_hint(&expanded, &initial).unwrap());
        assert!(!table_field_removal_hint(&initial, &expanded).unwrap());
        let change = changes(
            &Rows::new(&expanded),
            &Rows::new(&initial),
            &old,
            &next,
            None,
        )
        .unwrap();
        assert_eq!(
            change.removed_fields,
            BTreeMap::from([(table.name, vec![field])])
        );
        assert!(change.appended_fields.is_empty());
        assert_eq!(
            change.affected,
            BTreeSet::from([Uuid::parse_str(&root).unwrap()])
        );
        assert!(
            exact_scope_rows(&expanded, &initial, &old, &next).is_err(),
            "unqualified exact SQL profile must not acquire a removal capability"
        );
    }

    #[test]
    fn eds_removal_rejects_missing_or_stale_retained_rights_bodies() {
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let fixture = crate::role_fixture::role_stage(profile);
            let mut rows: Vec<_> = fixture
                .packed
                .iter()
                .map(|(name, bytes)| row(name, bytes.clone()))
                .collect();
            let versions = VersionsRow {
                generation: Uuid::new_v4(),
                count: rows.len() + 1,
                entries: rows
                    .iter()
                    .map(|row| (row.name.clone(), Uuid::new_v4()))
                    .collect(),
            };
            require_retained_role_references(&rows, &versions, profile).unwrap();
            let rights = rows.iter_mut().find(|row| row.name == fixture.row).unwrap();
            let plain = String::from_utf8(inflate_complete_row(&rights.bytes).unwrap()).unwrap();
            assert!(plain.contains(&fixture.catalog));
            rights.bytes = deflate(
                plain
                    .replace(&fixture.catalog, &Uuid::new_v4().to_string())
                    .as_bytes(),
            )
            .unwrap();
            rights.data_size = rights.bytes.len() as u64;
            let error = require_retained_role_references(&rows, &versions, profile).unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("retained Role Rights cannot bind"),
                "{error:#}"
            );
            rows.retain(|row| row.name != fixture.row);
            let error = require_retained_role_references(&rows, &versions, profile).unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("physical/version census differs"),
                "{error:#}"
            );
        }
    }

    #[test]
    fn only_regenerated_dimension_owners_refresh_the_vector() {
        let (active, root, dimension_id) = fixture();
        let owner = Uuid::parse_str(&root).unwrap();
        let generation = Uuid::new_v4();
        let old = VersionsRow {
            generation,
            count: active.len() + 1,
            entries: active
                .iter()
                .map(|r| (r.name.clone(), Uuid::new_v4()))
                .collect(),
        };
        let mut next = old.clone();
        next.generation = Uuid::new_v4();
        let old_vector = encode_owner_vector(&BTreeSet::from([owner]), generation).unwrap();
        let owner_bytes = deflate(layout::INITIAL_OWNER_STATE.as_bytes()).unwrap();
        let files = vec![
            row(layout::FILE_OWNER_VECTOR, old_vector),
            row(&owner_file(owner), owner_bytes.clone()),
            row("unrelated-service", vec![9, 8, 7]),
        ];
        let unchanged = plan(
            &active,
            &active,
            &files,
            &[],
            &old,
            &next,
            BootstrapProfile::Platform83,
            None,
        )
        .unwrap();
        assert!(unchanged.files.is_empty() && unchanged.params.is_empty());

        let mut effective = active.clone();
        let dimension = effective
            .iter_mut()
            .find(|r| r.name == dimension_id)
            .unwrap();
        regenerate_hidden(dimension);
        assert!(
            changes(
                &Rows::new(&active),
                &Rows::new(&effective),
                &old,
                &next,
                None
            )
            .is_err(),
            "changed stored descriptor needs a fresh bound version"
        );
        next.entries
            .iter_mut()
            .find(|(name, _)| name == &dimension_id)
            .unwrap()
            .1 = Uuid::new_v4();
        let classified = || {
            changes(
                &Rows::new(&active),
                &Rows::new(&effective),
                &old,
                &next,
                None,
            )
            .unwrap()
        };
        let cache = || ExistingEdsCachePlan {
            // Exercise materialization independently of the engine's separate
            // complete typed service projection tests and raw native replay.
            owner_states: BTreeMap::from([(
                root.clone(),
                ibcmd_restructure_engine::restructure::bootstrap::EdsOwnerState {
                    before: layout::INITIAL_OWNER_STATE.as_bytes().to_vec(),
                    after: layout::INITIAL_OWNER_STATE.as_bytes().to_vec(),
                },
            )]),
            params: Vec::new(),
            added_fields: BTreeMap::new(),
            removed_fields: BTreeMap::new(),
        };
        let updates = materialize(&files, &old, &next, classified(), cache()).unwrap();
        assert_eq!(updates.files.len(), 2);
        assert!(updates.params.is_empty());
        let mut after = files.clone();
        let now = StoredTimestamp::File([2; 7]);
        publish(&mut after, updates.files, &now).unwrap();
        let state = after.iter().find(|r| r.name == owner_file(owner)).unwrap();
        assert_eq!(state.bytes, owner_bytes);
        assert_eq!(state.creation, now);
        assert_eq!(state.modified, now);
        let vector = after
            .iter()
            .find(|r| r.name == layout::FILE_OWNER_VECTOR)
            .unwrap();
        assert_eq!(
            decode_owner_vector(&vector.bytes).unwrap().generation,
            next.generation
        );
        assert_eq!(vector.creation, StoredTimestamp::File([1; 7]));
        assert_eq!(vector.modified, now);
        assert!(after.contains(&files[2]));
        let mut corrupted = files.clone();
        corrupted[0].bytes.pop();
        corrupted[0].data_size -= 1;
        assert!(materialize(&corrupted, &old, &next, classified(), cache()).is_err());
        assert!(materialize(&files[0..1], &old, &next, classified(), cache()).is_err());
        // Even an otherwise valid vector cannot authorize an EDB payload
        // which differs from the complete typed source projection.
        let mut drift = files.clone();
        drift[1].bytes = deflate(b"{unexpected}").unwrap();
        drift[1].data_size = drift[1].bytes.len() as u64;
        assert!(materialize(&drift, &old, &next, classified(), cache()).is_err());
    }
}
