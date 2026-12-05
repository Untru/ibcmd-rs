//! Read-only equality check for two disposable File controls. In contrast to
//! a physical snapshot, it emits counts only: no user data, identifiers,
//! authentication fields, service payloads or row-level hashes.
use anyhow::{Context, Result, ensure};
use ibcmd_filedb::FileDb;
use std::{collections::BTreeMap, path::PathBuf};

fn index_error(error: &ibcmd_filedb::Error) -> &'static str {
    // The low-level collation diagnostic may include a cell value. Never
    // forward that text when checking user-security or application tables.
    let detail = error.to_string();
    if detail.contains("nullable index encoding") {
        "unmeasured nullable index encoding"
    } else if detail.contains("unsupported index field")
        || detail.contains("unsupported index component")
    {
        "unmeasured index component"
    } else if detail.contains("коллации") || detail.contains("Коллация") {
        "unmeasured collation"
    } else if detail.contains("differs from live records") {
        "stored-key mismatch"
    } else {
        "unclassified index verification error"
    }
}

fn definitions(db: &FileDb) -> BTreeMap<String, (String, String)> {
    db.tables()
        .filter(|table| {
            !["CONFIG", "CONFIGSAVE", "FILES", "PARAMS"]
                .iter()
                .any(|name| table.name.eq_ignore_ascii_case(name))
        })
        .map(|table| {
            (
                table.name.to_ascii_lowercase(),
                (table.name.clone(), format!("{table:?}")),
            )
        })
        .collect()
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let before = PathBuf::from(args.next().context("before .1CD required")?);
    let after = PathBuf::from(args.next().context("after .1CD required")?);
    let assigned = match args.next() {
        None => false,
        Some(flag) if flag == "--require-assigned-users" => true,
        Some(_) => anyhow::bail!("unexpected comparison option"),
    };
    ensure!(args.next().is_none(), "unexpected comparison argument");
    let mut before = FileDb::open(&before)?;
    let mut after = FileDb::open(&after)?;
    let catalog = definitions(&before);
    ensure!(
        catalog == definitions(&after),
        "nonservice table definitions changed"
    );
    let mut counts = BTreeMap::new();
    let mut keys = 0;
    for (key, (name, _)) in &catalog {
        let old = before
            .rows(name)
            .map_err(|_| anyhow::anyhow!("before relation {name} unreadable"))?;
        let next = after
            .rows(name)
            .map_err(|_| anyhow::anyhow!("after relation {name} unreadable"))?;
        ensure!(old == next, "nonservice relation {name} changed");
        let old_keys = before.verify_table_indexes(name).map_err(|error| {
            if let Some(table) = before.table(name) {
                for index in &table.indexes {
                    for component in &index.fields {
                        if let Some(field) = table.fields.iter().find(|field| field.name == component.name && field.nullable) {
                            eprintln!("nullable index component: {:?}, length={}, precision={}, insensitive={}, declared component length={}", field.kind, field.length, field.precision, field.case_insensitive, component.length);
                        }
                    }
                }
            }
            anyhow::anyhow!("before indexes of {name}: {}", index_error(&error))
        })?;
        let next_keys = after
            .verify_table_indexes(name)
            .map_err(|error| anyhow::anyhow!("after indexes of {name}: {}", index_error(&error)))?;
        ensure!(
            old_keys == next_keys,
            "index entry census changed for {name}"
        );
        keys += old_keys;
        counts.insert(key.as_str(), old.len());
    }
    if assigned {
        for relation in [
            "v8users",
            "v8userpwdplcs",
            "v8usersmatkeys",
            "_usersworkhistory",
        ] {
            ensure!(
                counts.contains_key(relation),
                "required user-security relation missing"
            );
        }
        ensure!(counts["v8users"] > 0, "fixture has no assigned-user state");
        println!("user-security relations: 4; users: {}", counts["v8users"]);
    }
    println!(
        "unchanged relations: {}; rows: {}; verified index entries: {}",
        counts.len(),
        counts.values().sum::<usize>(),
        keys
    );
    Ok(())
}
