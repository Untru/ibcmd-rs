//! Bound existing Catalog structural decision. The File reader alone supplies
//! the physical facts. Name allocation stays with the shared S1 engine.
mod catalog_property;
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::root::export::configuration_service_facts;
use ibcmd_restructure::{
    brace::{Brace, NIL_UUID, parse_row_strict},
    configuration_service::{inflate_complete_row, parse_root_plain},
    names::{ATTRIBUTE_FIELD_KIND, DbNames, LINE_NUMBER_FIELD_KIND, NameEntry},
    schema::{DbSchema, SqlType, TableView, field_columns},
    service_cache::{
        CACHE_ORDER, CATALOG_KIND, DB_NAMES, DB_NAMES_EXTENSION_PREFIX,
        DB_NAMES_EXTENSION_VERSION_PREFIX, DB_NAMES_VERSION, SI_SUFFIX, SI_VERSIONS,
        configuration_rows as service, rows::NAMES_TABLES,
    },
};
use ibcmd_restructure_engine::si;
use uuid::Uuid;

use super::{
    CONFIG_ROW_PART_BYTES,
    check::{Rows, catalog_addition},
};
use crate::{
    mssql_config_apply::gate::{DESCRIPTOR_DIFFERS, GateVerdict},
    restructure::{
        bootstrap::BootstrapProfile,
        caches::{
            facts::ObjectFacts as CacheFacts,
            names_tables::{NamesTables, kind_names},
        },
        catalog::{CatalogFacts, direct_reference_type, retained_catalog_table},
        extensions::ExtensionInputs,
        object::ObjectKind,
        plan::{
            CacheUpdate, FileCatalogReference, Inputs, Method, NameAllocation, Plan, PlanOptions,
            StagedImage,
        },
        storage,
    },
    snapshot::{ConfigurationSnapshot, StoredRow, StoredTimestamp, repair::logical_stored_row},
};

#[derive(Clone, Debug)]
pub(crate) struct StructuralFacts {
    source: [u8; 32],
    binding: String,
    predefined_tables: BTreeSet<String>,
    names_version: Uuid,
}

impl StructuralFacts {
    /// Construct only after the backend has checked the ordinary empty
    /// extension environment under its held descriptor.
    pub(crate) fn verified(
        source: &ConfigurationSnapshot,
        binding: String,
        predefined_tables: BTreeSet<String>,
    ) -> Result<Self> {
        Ok(Self {
            source: source.fingerprint()?,
            binding,
            predefined_tables,
            names_version: Uuid::new_v4(),
        })
    }
}

fn compressed_descriptors(rows: &Rows<'_>) -> Result<BTreeMap<String, Vec<u8>>> {
    // The completed catalog_addition census already validated every full
    // descriptor frame under this immutable snapshot. The S1 engine uses
    // the exact held compressed bytes; no second inflation is necessary.
    rows.names()
        .filter(|name| crate::mssql_config_apply::model::is_uuid_text(name))
        .map(|name| {
            let bytes = rows
                .stored(name)
                .context("descriptor disappeared from held inventory")?;
            Ok((name.clone(), bytes))
        })
        .collect()
}

const CORE_NAMES: &str =
    include_str!("../../../../docs/apply/evidence/native-create-8.3.27/DBNames.txt");

// The held ledger can contain arbitrary names, even under a nil UUID.
fn diagnostic_table_name(owner: &NameEntry) -> &str {
    if owner.uuid == NIL_UUID
        && DbNames::parse_strict(CORE_NAMES.as_bytes())
            .is_ok_and(|core| core.number_of(NIL_UUID, &owner.kind).is_some())
    {
        &owner.kind
    } else {
        "redacted"
    }
}

/// Bind the complete declared relation/attribute census to the typed main
/// ledger. A retained historical allocation may be absent from DBSchema, but
/// a declared physical allocation may not be absent from its ledger or owned
/// by a different naming role. System names and nested unnumbered table
/// entries use the ledger's explicit name, not an inferred numeric suffix.
fn validate_declared_allocations(schema: &DbSchema, names: &DbNames) -> Result<()> {
    let ledger = names.structural_allocation_ledger()?;
    ensure!(
        names.max < i64::MAX as u64,
        "conflicting DBNames allocation ledger: no representable append allocation"
    );
    let mut by_name = BTreeMap::new();
    for (&number, entry) in &ledger {
        let name = if Uuid::parse_str(&entry.uuid)?.is_nil() {
            entry.kind.clone()
        } else {
            format!("{}{number}", entry.kind)
        };
        ensure!(
            by_name.insert(name, number).is_none(),
            "conflicting DBNames allocation ledger: ambiguous physical identity"
        );
    }
    fn require_table(
        view: TableView<'_>,
        by_name: &BTreeMap<String, u64>,
        ledger: &BTreeMap<u64, &NameEntry>,
        used: &mut BTreeSet<u64>,
    ) -> Result<()> {
        let name_number = by_name
            .get(view.name())
            .copied()
            .context("DBSchema relation has no matching DBNames identity")?;
        let owner = ledger
            .get(&name_number)
            .context("DBSchema relation allocation identity missing")?;
        ensure!(
            !owner.is_field_role(),
            "DBSchema relation uses a field allocation role"
        );
        let declared = view.number()?;
        ensure!(
            declared == name_number || view.is_subtable() && declared == 0,
            "DBSchema relation has a conflicting DBNames identity (table={}, DBSchema={declared}, DBNames={name_number})",
            diagnostic_table_name(owner)
        );
        ensure!(
            used.insert(name_number),
            "DBSchema relation has a conflicting DBNames identity (duplicate allocation {name_number})"
        );
        for field in view.fields()? {
            for kind in [ATTRIBUTE_FIELD_KIND, LINE_NUMBER_FIELD_KIND] {
                let Some(suffix) = field.name.strip_prefix(kind) else {
                    continue;
                };
                // The standard register LineNo does not allocate a number;
                // a tabular-section's numbered LineNo belongs to that section.
                if kind == LINE_NUMBER_FIELD_KIND && suffix.is_empty() {
                    continue;
                }
                let n = suffix
                    .parse::<u64>()
                    .context("invalid DBSchema attribute allocation")?;
                ensure!(
                    ledger.get(&n).is_some_and(|entry| entry.kind == kind
                        && Uuid::parse_str(&entry.uuid).is_ok_and(|id| !id.is_nil())
                        && (kind != LINE_NUMBER_FIELD_KIND
                            || view.is_subtable() && entry.uuid.eq_ignore_ascii_case(&owner.uuid))),
                    "DBSchema attribute has no matching DBNames identity"
                );
            }
        }
        for child in view.subtables()? {
            require_table(child, by_name, ledger, used)?;
        }
        Ok(())
    }
    let mut used = BTreeSet::new();
    for entry in schema.tables() {
        require_table(TableView::new(entry)?, &by_name, &ledger, &mut used)?;
    }
    Ok(())
}

fn catalog_descriptor(rows: &Rows<'_>, id: &str) -> Result<Brace> {
    let plain = rows
        .plain(id)?
        .context("missing held metadata descriptor")?;
    parse_row_strict(&plain)
}

fn bind_catalog_reference(
    active: &Rows<'_>,
    staged: &Rows<'_>,
    params: &Rows<'_>,
    names: &DbNames,
    schema: &DbSchema,
    owner: &str,
) -> Result<Option<FileCatalogReference>> {
    let old = CatalogFacts::parse(&catalog_descriptor(active, owner)?)?;
    let new = CatalogFacts::parse(&catalog_descriptor(staged, owner)?)?;
    let retained = old
        .attributes
        .iter()
        .map(|attribute| attribute.uuid.as_str())
        .collect::<BTreeSet<_>>();
    let added = new
        .attributes
        .iter()
        .filter(|attribute| !retained.contains(attribute.uuid.as_str()))
        .collect::<Vec<_>>();
    let [attribute] = added.as_slice() else {
        return Ok(None);
    };
    let Some(type_id) = direct_reference_type(&attribute.pattern_node) else {
        return Ok(None);
    };
    let cache = params
        .plain(NAMES_TABLES)?
        .context("missing held NamesTables")?;
    parse_row_strict(&cache)?;
    let cache = NamesTables::parse(&cache)?;
    let (entry, table) = retained_catalog_table(type_id, &cache, names, schema)?;
    let (russian, _) = kind_names(CATALOG_KIND).context("missing Catalog table kind")?;

    let root = active.plain(service::ROOT)?.context("missing held root")?;
    let root = parse_root_plain(&root)?;
    let configuration =
        configuration_service_facts(&catalog_descriptor(active, &root.configuration_uuid)?)?;
    ensure!(
        configuration
            .children
            .iter()
            .any(|(kind, ids)| kind == CATALOG_KIND && ids.contains(&entry.object)),
        "File Catalog reference target is not a declared retained Catalog"
    );
    let prior_descriptor = catalog_descriptor(active, &entry.object)?;
    let prior = CacheFacts::parse(CATALOG_KIND, &prior_descriptor)?;
    let effective_descriptor = if staged.contains(&entry.object) {
        catalog_descriptor(staged, &entry.object)?
    } else {
        prior_descriptor
    };
    let effective = CacheFacts::parse(CATALOG_KIND, &effective_descriptor)?;
    ensure!(
        prior.uuid == entry.object
            && effective.uuid == entry.object
            && prior.name == effective.name
            && entry.name == format!("{CATALOG_KIND}.{}", prior.name)
            && entry.russian_name == format!("{russian}.{}", prior.name)
            && Uuid::parse_str(&prior.generated_type("Ref")?.type_id)? == type_id
            && Uuid::parse_str(&effective.generated_type("Ref")?.type_id)? == type_id,
        "File Catalog reference differs from its retained descriptor"
    );
    Ok(Some(FileCatalogReference {
        attribute: attribute.uuid.clone(),
        table: table.sql.clone(),
    }))
}

#[derive(Clone, Debug)]
pub(super) enum Transition {
    Addition(Box<Plan>),
    Property {
        owner: String,
        table: String,
        widen: bool,
    },
}

pub(super) fn decide(
    source: &ConfigurationSnapshot,
    binding: &str,
    profile: BootstrapProfile,
    facts: &StructuralFacts,
    name_allocation: Option<NameAllocation>,
    file_property: bool,
) -> Result<Transition> {
    ensure!(
        facts.source == source.fingerprint()? && facts.binding == binding,
        "structural facts belong to a different publication snapshot"
    );
    let (check, owner) = catalog_addition(source, profile)?;
    let active = Rows::new(&source.active)?;
    let staged = Rows::new(&source.staged)?;
    let params = Rows::new(&source.params)?;
    let main_names = params.stored(DB_NAMES).context("missing DBNames")?;
    let names = DbNames::parse_strict(&inflate_complete_row(&main_names)?)?;
    let schema = DbSchema::parse_strict(&source.published_schema)?;
    validate_declared_allocations(&schema, &names)?;
    ensure!(
        !params.names().any(|name| name
            .starts_with(&DB_NAMES_EXTENSION_PREFIX.to_ascii_lowercase())
            || name.starts_with(&DB_NAMES_EXTENSION_VERSION_PREFIX.to_ascii_lowercase())),
        "existing Catalog route requires ordinary main DBNames namespace"
    );
    let main = source
        .schema_storage
        .iter()
        .find(|state| state.id == 0)
        .context("main SchemaStorage missing")?;
    ensure!(
        main.current_schema == source.published_schema,
        "main SchemaStorage and published DBSchema differ"
    );
    let mut input = Inputs {
        schema: main.current_schema.clone(),
        main_names,
        predefined_tables: facts.predefined_tables.clone(),
        root_row: active.stored(service::ROOT).context("missing held root")?,
        staged: StagedImage {
            old_files: active.names().cloned().collect(),
            new_files: staged.names().cloned().collect(),
            old_descriptors: compressed_descriptors(&active)?,
            new_descriptors: compressed_descriptors(&staged)?,
            deleted: staged.stored(service::DELETED),
        },
        extensions: ExtensionInputs {
            adoptions_read: true,
            ..Default::default()
        },
        ..Default::default()
    };
    input.objects = input.staged.old_descriptors.clone();
    let expected = CACHE_ORDER
        .iter()
        .map(|name| name.to_ascii_lowercase())
        .chain([SI_VERSIONS.to_ascii_lowercase()])
        .collect::<BTreeSet<_>>();
    let actual = params
        .names()
        .filter(|name| name.ends_with(SI_SUFFIX) || name.eq_ignore_ascii_case(SI_VERSIONS))
        .cloned()
        .collect::<BTreeSet<_>>();
    ensure!(
        actual == expected,
        "unclassified or missing structural service cache inventory"
    );
    if file_property
        && let Some((table, widen)) = catalog_property::classify(
            &check,
            &owner,
            &catalog_descriptor(&active, &owner)?,
            &catalog_descriptor(&staged, &owner)?,
            &names,
            &schema,
        )?
    {
        ensure!(
            staged.contains(service::DELETED) && active.names().all(|name| staged.contains(name)),
            "File Catalog property change requires a complete stage"
        );
        ensure!(
            facts.predefined_tables.is_empty(),
            "File Catalog property change requires empty predefined state"
        );
        return Ok(Transition::Property {
            owner,
            table,
            widen,
        });
    }
    let name_allocation = name_allocation.context(
        "existing File structural publication requires an explicit exact supported build (8.3.27.2214 or 8.5.1.1529) for name allocation"
    )?;
    let reference = bind_catalog_reference(&active, &staged, &params, &names, &schema, &owner)?;
    for row in source
        .params
        .iter()
        .filter(|r| r.part == 0 && actual.contains(&r.name.to_ascii_lowercase()))
    {
        input.cache_rows.push((
            row.name.clone(),
            params
                .stored(&row.name)
                .context("held service disappeared")?,
        ));
        input
            .cache_sizes
            .insert(row.name.clone(), i64::try_from(row.data_size)?);
    }
    // All other physical stage differences were already accounted for by
    // catalog_addition. Preserve the gate's S1 reason/decoder cross-check.
    let mut conservative = GateVerdict::default();
    conservative.block(&owner, DESCRIPTOR_DIFFERS);
    let (verdict, plan) = crate::restructure::s1::decide_plan(
        conservative,
        &check,
        &input,
        &PlanOptions {
            names_version: Some(facts.names_version.to_string()),
            name_allocation,
            file_catalog_reference: reference.clone(),
            ..Default::default()
        },
    );
    ensure!(
        !verdict.restructuring_required,
        "shared S1 admission refused: {:?}",
        verdict.blockers
    );
    let plan = plan.context("shared S1 returned no complete typed structure plan")?;
    let [object] = plan.objects.as_slice() else {
        anyhow::bail!("existing File route requires one Catalog plan");
    };
    let [addition] = object.additions.as_slice() else {
        anyhow::bail!("existing File route requires one additive Catalog attribute");
    };
    ensure!(
        object.kind == ObjectKind::Catalog
            && object.object_uuid.eq_ignore_ascii_case(&owner)
            && !object.created
            && object.removals.is_empty()
            && object.widenings.is_empty()
            && object.switches.is_empty()
            && object.sections.is_empty()
            && object.alter.is_empty()
            && plan.method == Method::Rebuild,
        "existing File route is not the measured additive Catalog lifecycle"
    );
    let [typ] = addition.field.types.as_slice() else {
        anyhow::bail!("existing File route requires a scalar Catalog attribute");
    };
    let columns = field_columns(&addition.field)?;
    let [column] = columns.as_slice() else {
        anyhow::bail!("existing File route requires one measured physical column");
    };
    let measured = matches!(column.sql_type, SqlType::NVarChar(n) if n > 0)
        || (column.sql_type == SqlType::Reference
            && reference.is_some_and(|reference| {
                reference.attribute == addition.uuid && reference.table == typ.reference
            }));
    ensure!(
        !addition.field.nullable && addition.indexing == 0 && measured,
        "existing File route requires a measured ordinary unindexed Catalog field"
    );
    ensure!(
        object.tables.len() == 1 && !object.tables[0].create,
        "unmeasured Catalog companion-table transition"
    );
    Ok(Transition::Addition(Box::new(plan)))
}

pub(super) fn replace(
    rows: &mut Vec<StoredRow>,
    name: &str,
    bytes: &[u8],
    set_creation: bool,
    now: &StoredTimestamp,
) -> Result<()> {
    let original = rows
        .iter()
        .filter(|row| row.name.eq_ignore_ascii_case(name))
        .cloned()
        .collect::<Vec<_>>();
    let first = original
        .iter()
        .find(|r| r.part == 0)
        .with_context(|| format!("planned service row {name} missing"))?;
    rows.retain(|row| !row.name.eq_ignore_ascii_case(name));
    let chunks = if bytes.is_empty() {
        vec![&[][..]]
    } else {
        bytes.chunks(CONFIG_ROW_PART_BYTES).collect()
    };
    for (part, chunk) in chunks.into_iter().enumerate() {
        let part = u32::try_from(part)?;
        let header = original
            .iter()
            .find(|row| row.part == part)
            .unwrap_or(first);
        rows.push(StoredRow {
            name: first.name.clone(),
            part,
            creation: if set_creation {
                now.clone()
            } else {
                header.creation.clone()
            },
            modified: now.clone(),
            attributes: header.attributes,
            data_size: u64::try_from(bytes.len())?,
            bytes: chunk.to_vec(),
        });
    }
    Ok(())
}

pub(super) fn publish(
    source: &ConfigurationSnapshot,
    output: &mut ConfigurationSnapshot,
    transition: &mut Transition,
    now: &StoredTimestamp,
) -> Result<()> {
    let plan = match transition {
        Transition::Addition(plan) => plan,
        Transition::Property { table, widen, .. } => {
            // Code remains a string. Neither the width nor the inactive
            // level limit changes SI contents or allocates a DBNames entry.
            if *widen {
                let mut schema = DbSchema::parse_strict(&source.published_schema)?;
                let mut entry = schema.remove(table)?;
                catalog_property::widen_code(&mut entry)?;
                schema.insert_rebuilt(entry);
                publish_schema(output, schema.to_text())?;
            }
            return renew_epoch(source, output, now);
        }
    };
    replace(
        &mut output.params,
        DB_NAMES,
        &plan.new_names_row,
        false,
        now,
    )?;
    replace(
        &mut output.params,
        DB_NAMES_VERSION,
        &plan.names_version_row,
        false,
        now,
    )?;
    for cache in &plan.caches {
        replace(
            &mut output.params,
            &cache.row_name,
            &cache.row,
            cache.set_creation,
            now,
        )?;
    }
    renew_epoch(source, output, now)?;
    let mut seen = BTreeSet::new();
    ensure!(
        plan.caches
            .iter()
            .all(|cache| seen.insert(cache.row_name.to_ascii_lowercase())),
        "duplicate structural cache update"
    );
    // The retained typed plan and actual publication output describe the
    // same complete new cache epoch, not just the changed opaque payloads.
    for name in CACHE_ORDER.iter().copied().chain([SI_VERSIONS]) {
        let bytes = logical_stored_row("Params", &output.params, name)?
            .context("missing final structural cache")?;
        let set_creation = name != SI_VERSIONS;
        if let Some(cache) = plan
            .caches
            .iter_mut()
            .find(|c| c.row_name.eq_ignore_ascii_case(name))
        {
            cache.row = bytes;
            cache.set_creation = set_creation;
        } else {
            plan.caches.push(CacheUpdate {
                row_name: name.to_owned(),
                row: bytes,
                what: "renew native service epoch".into(),
                set_creation,
            });
        }
    }
    publish_schema(output, plan.new_schema.clone())
}

fn renew_epoch(
    source: &ConfigurationSnapshot,
    output: &mut ConfigurationSnapshot,
    now: &StoredTimestamp,
) -> Result<()> {
    let prior = logical_stored_row("Params", &source.params, SI_VERSIONS)?
        .context("missing prior SI epoch")?;
    let composed = logical_stored_row("Params", &output.params, SI_VERSIONS)?
        .context("missing planned SI epoch")?;
    si::validate_cache_versions(&composed)?;
    let next = si::renew_cache_versions(&prior)?;
    replace(&mut output.params, SI_VERSIONS, &next, false, now)?;
    for row in &mut output.params {
        if CACHE_ORDER
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&row.name))
        {
            row.creation = now.clone();
            row.modified = now.clone();
        }
    }
    Ok(())
}

fn publish_schema(output: &mut ConfigurationSnapshot, bytes: Vec<u8>) -> Result<()> {
    output.published_schema = bytes;
    let main = output
        .schema_storage
        .iter_mut()
        .find(|state| state.id == 0)
        .context("main SchemaStorage missing")?;
    main.status = storage::STATUS_IDLE;
    main.current_schema = output.published_schema.clone();
    main.new_generation_created = storage::EMPTY_GENERATION.to_vec();
    main.new_generation_dropped = storage::EMPTY_GENERATION.to_vec();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conflicting_system_identity_reports_numbers_without_disclosing_unknown_names() -> Result<()>
    {
        let schema =
            include_str!("../../../../docs/apply/evidence/native-create-8.3.27/DBSchema.txt");
        // ru-empty declares STTSettings as 1, while the shared creation ledger assigns 45.
        let mismatched = schema.replace(r#""STTSettings","N",45,"#, r#""STTSettings","N",1,"#);
        for kind in ["STTSettings", "PrivateRelation"] {
            let schema =
                DbSchema::parse_strict(mismatched.replace("STTSettings", kind).as_bytes())?;
            let names = DbNames::parse_strict(CORE_NAMES.replace("STTSettings", kind).as_bytes())?;
            let error = validate_declared_allocations(&schema, &names)
                .unwrap_err()
                .to_string();
            assert!(error.contains("conflicting DBNames identity"), "{error}");
            assert!(
                error.contains("DBSchema=1") && error.contains("DBNames=45"),
                "{error}"
            );
            assert_eq!(error.contains(kind), kind == "STTSettings", "{error}");
        }
        Ok(())
    }
}
