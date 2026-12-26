//! File admission for a single storage property of a retained, flat Catalog.
//! The caller binds the stage, build, service inventory and locked File snapshot.

use anyhow::{Context, Result, bail, ensure};
use ibcmd_apply_check::apply_check::{ChangeOp, ObjectOp, ReasonClass, RuleId, Verdict};
use ibcmd_restructure::{
    brace::Brace,
    names::DbNames,
    schema::{DbSchema, FieldEntry, TableView, TypeEntry, replace_field, sql_type},
    service_cache::CATALOG_KIND,
};
use ibcmd_restructure_engine::restructure::{
    caches::{
        facts::ObjectFacts,
        members::Members,
        slots::{OwnerBranch, OwnerSlotRole, PositionConfidence, RecordMap},
    },
    catalog::type_entries,
    common::CommonAttributes,
    entry::{EntryInput, Kind, RefTables, main_entry},
};

const PROPERTIES: &str = "Properties";
const CODE_LENGTH: &str = "CodeLength";
const LEVEL_COUNT: &str = "LevelCount";

/// A semantic diff alone cannot account for opaque descriptor slots. Reconstruct
/// the sole permitted scalar edit using the owner layout and compare the whole row.
fn require_single_edit(
    before: &Brace,
    after: &Brace,
    property: &str,
    old: &str,
    new: &str,
) -> Result<()> {
    let mut expected = before.clone();
    let Some([_, Brace::List(record), ..]) = expected.as_list_mut().map(Vec::as_mut_slice) else {
        bail!("missing Catalog owner record");
    };
    let layout = RecordMap::inspect(CATALOG_KIND, record)?;
    ensure!(
        layout.position_confidence() == PositionConfidence::OwnerPositionsExact
            && layout
                .observations()
                .iter()
                .all(|o| o.branch() != OwnerBranch::Before8_3_27),
        "unmeasured Catalog owner layout"
    );
    let slot = layout
        .shared_present_slots()
        .find(|slot| matches!(slot.role(), OwnerSlotRole::Number(name) if name == property));
    let range = slot
        .and_then(|slot| slot.actual_range())
        .with_context(|| format!("missing numeric Catalog property {property}"))?;
    let Some([value]) = record.get_mut(range) else {
        bail!("unexpected Catalog property width");
    };
    ensure!(
        value.as_atom() == Some(old),
        "Catalog {property} differs from its checked value"
    );
    *value = Brace::atom(new);
    ensure!(
        &expected == after,
        "Catalog descriptor differs outside the checked {property} edit"
    );
    Ok(())
}

/// Use the same native Code replacement in the admission proof and publication.
pub(super) fn widen_code(entry: &mut Brace) -> Result<()> {
    let code = |length: u64| {
        FieldEntry::new(
            "Code",
            false,
            vec![TypeEntry::new("S", 0x8000_0000 | length, 0, "", 0)],
        )
    };
    ensure!(
        TableView::new(entry)?.fields()?.contains(&code(9)),
        "Catalog Code is not the measured variable string of length 9"
    );
    replace_field(entry, &code(11))
}

/// Return the native relation name and whether its Code field must grow.
/// Other property paths remain the responsibility of the existing S1 gate.
pub(super) fn classify(
    check: &Verdict,
    owner: &str,
    before: &Brace,
    after: &Brace,
    names: &DbNames,
    schema: &DbSchema,
) -> Result<Option<(String, bool)>> {
    let Some((reason, property)) = check.reasons.iter().find_map(|reason| {
        let [group, field] = reason.path.as_slice() else {
            return None;
        };
        (group.name == PROPERTIES && matches!(field.name.as_str(), CODE_LENGTH | LEVEL_COUNT))
            .then_some((reason, field.name.as_str()))
    }) else {
        return Ok(None);
    };
    let ([object], Some(ChangeOp::Modified { old, new })) = (check.objects.as_slice(), &reason.op)
    else {
        bail!("expected a single retained Catalog property change");
    };
    // ObjectChange counts even the harmless edits that only appear as notes.
    ensure!(
        check.reasons.len() == 1
            && reason.rule == RuleId::PropertyNotCovered
            && reason.class == ReasonClass::Structure
            && reason.kind == CATALOG_KIND
            && reason.file_name.eq_ignore_ascii_case(owner)
            && reason.path.iter().all(|part| part.label.is_none())
            && object.kind == CATALOG_KIND
            && object.op == ObjectOp::Changed
            && object.id.eq_ignore_ascii_case(owner)
            && object.changes == 1,
        "File requires an isolated property edit of the retained Catalog"
    );
    let widen = match (property, old.as_str(), new.as_str()) {
        (CODE_LENGTH, "9", "11") => true,
        (LEVEL_COUNT, "2", "3") => false,
        _ => bail!("unsupported File Catalog {property} transition"),
    };
    require_single_edit(before, after, property, old, new)?;

    let original = ObjectFacts::parse(CATALOG_KIND, before)?;
    let members = Members::parse(CATALOG_KIND, before)?;
    ensure!(
        original.uuid.eq_ignore_ascii_case(owner)
            && original.number("Hierarchical")? == 0
            && original.number("LimitLevelCount")? == 0
            && original.number(LEVEL_COUNT)? == 2
            && original.number("CodeType")? == 1
            && original.number("CodeAllowedLength")? == 1
            && original.number(CODE_LENGTH)? == 9
            && original.number("DescriptionLength")? == 25
            && original.number("DataHistory")? == 0
            && original.references("Owners")?.is_empty()
            && members.sections.is_empty()
            && members.others.is_empty(),
        "unmeasured File Catalog layout for {property}"
    );

    // Only unchanged, bounded scalar attributes can be carried by this copy.
    for attribute in &members.attributes {
        let types = type_entries(&attribute.pattern)?;
        let bounded = matches!(types.as_slice(), [scalar] if !sql_type(scalar)?.is_unbounded());
        ensure!(bounded, "unmeasured File Catalog attribute type");
    }
    // Matching the entire stored entry rules out extra shared fields, separators,
    // nested tables, legacy markers and unmodelled indexes.
    let common = CommonAttributes::default();
    let refs = RefTables::default();
    let entry = |facts: &ObjectFacts| {
        main_entry(&EntryInput {
            kind: Kind::Catalog,
            facts,
            members: &members,
            names,
            common: &common,
            refs: &refs,
        })
    };
    let mut expected = entry(&original)?;
    let table = TableView::new(&expected)?.name().to_owned();
    let position = schema
        .position(&table)
        .context("retained Catalog table missing from DBSchema")?;
    ensure!(
        schema.tables()[position] == expected,
        "retained File Catalog does not match the complete DBSchema entry"
    );
    if widen {
        widen_code(&mut expected)?;
    }
    let target = ObjectFacts::parse(CATALOG_KIND, after)?;
    ensure!(
        entry(&target)? == expected,
        "Catalog {property} changes unmeasured storage"
    );
    Ok(Some((table, widen)))
}

#[cfg(test)]
#[test]
fn retained_catalog_refuses_narrowing_and_a_wrong_stored_width() -> Result<()> {
    use super::{
        BootstrapProfile, Rows, catalog_addition, catalog_descriptor, configuration_service_facts,
        parse_root_plain, service,
    };
    use crate::mssql_config_apply::first_route_tests::repair_stage;
    use ibcmd_metadata_model::metadata_model::root::versions_row;
    use ibcmd_restructure::names::{NameEntry, deflate};

    // The existing in-memory fixture compiles the 8.5.1 Catalog and its root.
    let mut source = repair_stage(true);
    source.active = source.staged.clone();
    let active = Rows::new(&source.active)?;
    let root = parse_root_plain(&active.plain(service::ROOT)?.unwrap())?;
    let config = catalog_descriptor(&active, &root.configuration_uuid)?;
    let owner = configuration_service_facts(&config)?
        .children
        .into_iter()
        .find(|(kind, _)| kind == CATALOG_KIND)
        .unwrap()
        .1
        .pop()
        .unwrap();
    let before = catalog_descriptor(&active, &owner)?;
    let facts = ObjectFacts::parse(CATALOG_KIND, &before)?;
    let xml = format!(
        r#"<MetaDataObject version="2.21"><Catalog uuid="{owner}"><Properties><Name>{}</Name><CodeLength>11</CodeLength></Properties></Catalog></MetaDataObject>"#,
        facts.name
    );
    let inventory = active.names().cloned().collect::<Vec<_>>();
    for row in &mut source.staged {
        row.bytes = if row.name == owner {
            ibcmd_metadata_blob::patch_metadata_header_blob(&row.bytes, xml.as_bytes())?.blob
        } else if row.name == service::VERSIONS {
            deflate(&versions_row(&inventory, || {
                uuid::Uuid::new_v4().to_string()
            }))?
        } else {
            continue;
        };
        row.data_size = row.bytes.len() as u64;
    }
    let after = catalog_descriptor(&Rows::new(&source.staged)?, &owner)?;
    let names = DbNames {
        max: 53,
        entries: vec![NameEntry {
            uuid: owner.clone(),
            kind: Kind::Catalog.table_kind().into(),
            number: 53,
        }],
    };
    let wide = main_entry(&EntryInput {
        kind: Kind::Catalog,
        facts: &ObjectFacts::parse(CATALOG_KIND, &after)?,
        members: &Members::parse(CATALOG_KIND, &after)?,
        names: &names,
        common: &CommonAttributes::default(),
        refs: &RefTables::default(),
    })?;
    let schema = DbSchema::from_tables(vec![wide]);
    let (check, id) = catalog_addition(&source, BootstrapProfile::Platform85)?;
    let error = classify(&check, &id, &before, &after, &names, &schema).unwrap_err();
    assert!(
        error.to_string().contains("complete DBSchema entry"),
        "{error:#}"
    );

    std::mem::swap(&mut source.active, &mut source.staged);
    let (check, id) = catalog_addition(&source, BootstrapProfile::Platform85)?;
    let error = classify(&check, &id, &after, &before, &names, &schema).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("unsupported File Catalog CodeLength transition"),
        "{error:#}"
    );
    Ok(())
}
