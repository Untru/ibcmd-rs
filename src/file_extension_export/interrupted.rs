//! 8.3.27 can publish an installed extension during an additive main apply.

use super::{
    BaseIndexProvider, ConfigRow, FileDb, InfobaseConfigSourceVersion, read_rows, validate_part,
};
use crate::restructure::storage::{EMPTY_GENERATION, STATUS_CREATED};
use anyhow::{Context, Result, bail, ensure};
use ibcmd_filedb::{Cell, Row};
use ibcmd_restructure::{
    brace::{Brace, parse_row},
    configuration_service::{inflate_complete_row, parse_root_plain},
    schema::{DbSchema, TableView},
    service_cache::configuration_rows as service,
};
use std::collections::{BTreeMap, BTreeSet};

fn applied_rows(config: Vec<ConfigRow>, saved: &[ConfigRow]) -> Result<Vec<ConfigRow>> {
    let mut expected = BTreeMap::new();
    for row in saved {
        validate_part(row)?;
        ensure!(
            expected
                .insert(row.file_name.as_str(), &row.binary)
                .is_none(),
            "duplicate CONFIGSAVE row"
        );
    }
    let mut applied = Vec::new();
    for row in config {
        validate_part(&row)?;
        if let Some(name) = row.file_name.strip_suffix(service::STAGE_NEW_SUFFIX) {
            ensure!(
                expected.remove(name) == Some(&row.binary),
                "unmatched main apply marker"
            );
        } else {
            applied.push(row);
        }
    }
    ensure!(expected.is_empty(), "missing main apply markers");
    Ok(applied)
}

fn created_count(state: &[Row], published: &[u8]) -> Result<usize> {
    let [main] = state else {
        bail!("expected a single main schema")
    };
    let [
        Cell::Number(id),
        Cell::Number(status),
        Cell::Binary(current),
        Cell::Binary(created),
        Cell::Binary(dropped),
    ] = main.as_slice()
    else {
        bail!("unknown main apply schema")
    };
    ensure!(
        id == "0"
            && status.parse::<i64>()? == STATUS_CREATED
            && current.as_slice() == published
            && dropped.as_slice() == EMPTY_GENERATION,
        "not an additive main apply"
    );
    let old = DbSchema::parse_strict(current)?;
    let new = DbSchema::parse_strict(created)?;
    ensure!(
        old.generation().is_none() && new.generation().is_none() && !new.is_empty(),
        "unexpected main generation"
    );
    let mut numbers = BTreeSet::new();
    for entry in new.tables() {
        let table = TableView::new(entry)?;
        let number = table.number()?;
        ensure!(
            table.kind() == "N"
                && table.name() == format!("Reference{number}")
                && number > 0
                && numbers.insert(number)
                && old.position(table.name()).is_none(),
            "expected only new main catalog tables"
        );
    }
    Ok(new.len())
}

type Rows = BTreeMap<String, Vec<u8>>;

// A full native reimport can refresh the final signed stamp even when the
// rest of the configuration outside the added declarations is unchanged.
fn comparable_root(text: &str) -> Result<Brace> {
    let mut root = parse_row(text.as_bytes())?;
    let Some([_, Brace::List(stamp)]) = root
        .as_list_mut()
        .and_then(|fields| fields.last_mut())
        .and_then(Brace::as_list_mut)
        .map(Vec::as_mut_slice)
    else {
        bail!("unclassified configuration trailer")
    };
    let [value] = stamp.as_mut_slice() else {
        bail!("unclassified configuration stamp")
    };
    value
        .as_atom()
        .context("invalid configuration stamp")?
        .parse::<i32>()?;
    *value = Brace::num(0);
    Ok(root)
}

fn unchanged_task(old: &[u8], new: &[u8]) -> Result<bool> {
    use crate::metadata_model::objects::{matches_native_task_projection, task_reserved_uuids};
    let stored = parse_row(&inflate_complete_row(old)?)?;
    let mut projected = parse_row(&inflate_complete_row(new)?)?;
    task_reserved_uuids(&projected)?;
    let Some([_, Brace::List(owner), ..]) = projected.as_list_mut().map(Vec::as_mut_slice) else {
        bail!("invalid Task descriptor")
    };
    for slot in ibcmd_schema::business_task::TASK_RESERVED_UUID_SLOTS {
        owner[slot] = Brace::nil_uuid();
    }
    matches_native_task_projection(&stored, &projected)
}

fn inventory(rows: Vec<ConfigRow>) -> Result<Rows> {
    let data = crate::mssql_dump::file_infobase_config(rows)?.published;
    crate::mssql_dump::validate_ordinary_inventory(
        data.get(service::VERSIONS)
            .context("missing main inventory")?,
        &data.keys().cloned().collect(),
    )?;
    Ok(data)
}

pub(super) fn base(
    db: &mut FileDb,
    mut saved: Vec<ConfigRow>,
    image: &ibcmd_core::storage::StorageImage,
) -> Result<BaseIndexProvider> {
    for table in [
        "_EXTENSIONSINFONGS",
        "_EXTENSIONSRESTRUCT",
        "_EXTENSIONSRESTRUCTNGS",
    ] {
        ensure!(db.rows(table)?.is_empty(), "mixed extension and main apply");
    }
    let schema = db.rows("DBSCHEMA")?;
    let [published] = schema.as_slice() else {
        bail!("missing main schema")
    };
    let [Cell::Binary(bytes)] = published.as_slice() else {
        bail!("unexpected DBSchema")
    };
    let count = created_count(&db.rows("SCHEMASTORAGE")?, bytes)?;
    let applied = inventory(applied_rows(read_rows(db, "CONFIG")?, &saved)?)?;
    let index = saved
        .iter()
        .position(|r| r.file_name == service::DELETED)
        .context("missing main deletion marker")?;
    ensure!(
        inflate_complete_row(&saved.swap_remove(index).binary)? == b"\xEF\xBB\xBF0",
        "main deletions during extension export"
    );
    let prepared = inventory(saved)?;
    for name in [service::ROOT, service::VERSION] {
        ensure!(
            applied.contains_key(name) && applied.get(name) == prepared.get(name),
            "main root or version changed"
        );
    }
    let root = parse_root_plain(&inflate_complete_row(&applied[service::ROOT])?)?;
    let descriptor = |rows: &Rows| -> Result<Brace> {
        let packed = rows
            .get(&root.configuration_uuid)
            .context("missing main configuration")?;
        comparable_root(std::str::from_utf8(&inflate_complete_row(packed)?)?)
    };
    let original = descriptor(&applied)?;
    let mut updated = descriptor(&prepared)?;
    let before = crate::metadata_model::export::names::root_kinds(&original);
    let additions = prepared
        .keys()
        .filter(|id| !applied.contains_key(*id))
        .cloned()
        .collect::<std::collections::HashSet<_>>();
    ensure!(
        additions.len() == count
            && additions
                .iter()
                .all(|id| !before.contains_key(id) && uuid::Uuid::parse_str(id).is_ok())
            && crate::metadata_model::root::export::remove_root_collection_members(
                &mut updated,
                &additions,
                &["Catalog"]
            ) == count
            && updated == original,
        "main catalog additions disagree with created tables"
    );
    for (id, old) in &applied {
        let new = prepared.get(id).context("missing applied main member")?;
        ensure!(
            old == new
                || id == service::VERSIONS
                || id == &root.configuration_uuid
                || (before.get(id) == Some(&"Task") && unchanged_task(old, new)?),
            "unclassified main change during extension export"
        );
    }
    let adopted = crate::mssql_dump::extension::adopted_objects(image)?;
    let [catalog] = adopted.as_slice() else {
        bail!("expected one adopted catalog during main apply")
    };
    let id = catalog
        .extends
        .as_ref()
        .context("missing adopted catalog identity")?;
    ensure!(
        before.get(id) == Some(&"Catalog")
            && applied.contains_key(id)
            && applied.get(id) == prepared.get(id),
        "adopted base changed during main apply"
    );
    crate::mssql_dump::file_extension_base_from_rows(applied, InfobaseConfigSourceVersion::V2_20)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupted_apply_needs_an_exact_copy_of_every_saved_row() -> Result<()> {
        let row = |name: &str| ConfigRow {
            file_name: name.into(),
            creation: ibcmd_filedb::Timestamp([0; 7]),
            modified: ibcmd_filedb::Timestamp([0; 7]),
            attributes: 0,
            part_no: 0,
            data_size: 1,
            binary: vec![1],
        };
        let saved = [row("root"), row("versions")];
        let config = vec![row("root"), row("versions.new"), row("root.new")];
        assert!(crate::mssql_dump::file_infobase_config(config.clone()).is_err());
        assert_eq!(applied_rows(config.clone(), &saved)?, vec![row("root")]);
        assert!(applied_rows(config[..2].to_vec(), &saved).is_err());
        assert!(applied_rows(config.clone(), &saved[..1]).is_err());
        for name in ["root.new", "extra.new"] {
            let mut extra = config.clone();
            extra.push(row(name));
            assert!(applied_rows(extra, &saved).is_err());
        }
        let mut damaged = config;
        damaged[1].attributes = 1;
        assert!(applied_rows(damaged.clone(), &saved).is_err());
        damaged[1].attributes = 0;
        damaged[1].binary[0] = 2;
        assert!(applied_rows(damaged, &saved).is_err());
        Ok(())
    }

    #[test]
    fn created_generation_only_accepts_new_catalog_tables() -> Result<()> {
        let empty = EMPTY_GENERATION.to_vec();
        let schema = |name: &str| {
            format!(r#"{{0,{{1,{{"{name}","N",59,"",{{1,{{"Code",0,{{1,{{"S",2147483660,0,"",0}}}},"",0}}}},{{0}},{{0}},1,"R",{{0}},{{0}},"",0,0}}}}}}"#).into_bytes()
        };
        let catalog = schema("Reference59");
        let state = |status: &str, current: &[u8], additions: &[u8]| {
            vec![vec![
                Cell::Number("0".into()),
                Cell::Number(status.into()),
                Cell::Binary(current.to_vec()),
                Cell::Binary(additions.to_vec()),
                Cell::Binary(empty.clone()),
            ]]
        };
        assert_eq!(created_count(&state("200", &empty, &catalog), &empty)?, 1);
        assert!(created_count(&state("100", &empty, &catalog), &empty).is_err());
        assert!(created_count(&state("200", &empty, &catalog), &catalog).is_err());
        assert!(created_count(&state("200", &catalog, &catalog), &catalog).is_err());
        assert!(created_count(&state("200", &empty, &empty), &empty).is_err());
        assert!(created_count(&state("200", &empty, &schema("Document59")), &empty).is_err());
        Ok(())
    }

    #[test]
    fn root_accepts_only_catalog_additions_and_a_changed_integer_stamp() -> Result<()> {
        use ibcmd_format_schema::configuration_root::CATALOG_CLASS_ID;
        let root = |members: &str, stamp: &str| {
            let text = r#"{2,{root},1,{section,{1,{0},1,{class,members}}},{{1,"",""},{stamp}}}"#
                .replace("class", CATALOG_CLASS_ID)
                .replace("members", members)
                .replace("stamp", stamp);
            comparable_root(&text)
        };
        let old = root("1,old", "-10")?;
        let mut new = root("2,old,new", "-20")?;
        let added = std::collections::HashSet::from(["new".to_owned()]);
        assert_eq!(
            crate::metadata_model::root::export::remove_root_collection_members(
                &mut new,
                &added,
                &["Catalog"]
            ),
            1
        );
        assert_eq!(old, new);
        assert_ne!(old, root("1,other", "-10")?);
        assert!(root("1,old", "invalid").is_err());
        Ok(())
    }
}
