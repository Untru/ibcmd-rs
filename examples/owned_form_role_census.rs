//! Read-only aggregate of assigned Forms and the historical File HelpProps
//! roles, joined against that exact frozen native export. No object names,
//! UUIDs, application paths or raw property values are emitted.
//!
//! `cargo run --example owned_form_role_census -- <frozen-db> <frozen-export>`

use anyhow::{Context, Result, ensure};
use ibcmd_filedb::FileDb;
use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
use ibcmd_restructure::{
    configuration_service::inflate_complete_row, service_cache::rows::HELP_PROPS,
};
use ibcmd_restructure_engine::restructure::caches::help_props::HelpProps;
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path},
};

const FOLDERS: &[&str] = &[
    "DocumentJournals",
    "SettingsStorages",
    "FilterCriteria",
    "InformationRegisters",
    "AccumulationRegisters",
    "AccountingRegisters",
    "CalculationRegisters",
    "BusinessProcesses",
    "Tasks",
];
const PROPERTIES: &[&str] = &[
    "DefaultForm",
    "AuxiliaryForm",
    "DefaultObjectForm",
    "AuxiliaryObjectForm",
    "DefaultListForm",
    "AuxiliaryListForm",
    "DefaultChoiceForm",
    "AuxiliaryChoiceForm",
    "DefaultFolderForm",
    "AuxiliaryFolderForm",
    "DefaultFolderChoiceForm",
    "AuxiliaryFolderChoiceForm",
    "DefaultRecordForm",
    "AuxiliaryRecordForm",
    "DefaultLoadForm",
    "AuxiliaryLoadForm",
    "DefaultSaveForm",
    "AuxiliarySaveForm",
];

fn local_component(value: &str) -> bool {
    let mut parts = Path::new(value).components();
    matches!(parts.next(), Some(Component::Normal(_))) && parts.next().is_none()
}

fn run(base: &Path, root: &Path) -> Result<()> {
    let mut database = FileDb::open(base)?;
    let mut rows = database
        .config_rows("PARAMS")?
        .into_iter()
        .filter(|row| row.file_name.eq_ignore_ascii_case(HELP_PROPS))
        .collect::<Vec<_>>();
    ensure!(!rows.is_empty(), "HelpProps missing");
    rows.sort_by_key(|row| row.part_no);
    let packed = rows
        .into_iter()
        .flat_map(|row| row.binary)
        .collect::<Vec<_>>();
    let help = HelpProps::parse(&inflate_complete_row(&packed)?)?;
    let mut census = BTreeMap::new();
    let mut total = 0usize;
    let mut foreign = 0usize;
    for &folder in FOLDERS {
        let collection = root.join(folder);
        if !collection.is_dir() {
            continue;
        }
        for file in fs::read_dir(&collection)? {
            let file = file?.path();
            if !file.is_file() || file.extension().and_then(|value| value.to_str()) != Some("xml") {
                continue;
            }
            let md = MetadataXml::parse(&fs::read(&file)?)?;
            let owner = md.object()?;
            let props = owner
                .child("Properties")
                .context("missing owner properties")?;
            let owner_name = props.child_text("Name").context("missing owner name")?;
            ensure!(local_component(owner_name), "invalid owner path component");
            let prefix = format!("{}.{owner_name}.Form.", owner.name);
            let mut assigned = BTreeMap::<String, Vec<&str>>::new();
            for &property in PROPERTIES {
                let Some(reference) = props.child_text(property).filter(|value| !value.is_empty())
                else {
                    continue;
                };
                let Some(name) = reference.strip_prefix(&prefix) else {
                    foreign += 1;
                    continue;
                };
                ensure!(local_component(name), "invalid Form path component");
                assigned.entry(name.into()).or_default().push(property);
            }
            for (name, mut properties) in assigned {
                total += 1;
                properties.sort();
                let form = collection
                    .join(owner_name)
                    .join("Forms")
                    .join(format!("{name}.xml"));
                let metadata = MetadataXml::parse(&fs::read(form)?)?;
                let id = &metadata
                    .object()?
                    .attrs
                    .iter()
                    .find(|(key, _)| key == "uuid")
                    .context("missing Form identity")?
                    .1;
                let entry = help.entries.iter().find(|entry| &entry.key == id);
                let summary = entry
                    .map(|entry| {
                        entry
                            .props
                            .iter()
                            .map(|(key, value)| {
                                // Only the schema-owned boolean and numeric role are
                                // emitted. The help URL and unrelated text remain private.
                                if key == "1" || key == "16" {
                                    let value = value
                                        .as_list()
                                        .and_then(|parts| {
                                            let [tag, num] = parts else { return None };
                                            let tag = tag.as_str()?;
                                            let num = num.as_atom()?.parse::<i64>().ok()?;
                                            matches!(tag, "B" | "N").then(|| format!("{tag}:{num}"))
                                        })
                                        .unwrap_or_else(|| "unexpected-shape".into());
                                    format!("{key}={value}")
                                } else if key.parse::<u32>().is_ok() {
                                    format!("{key}=other-value-not-emitted")
                                } else {
                                    "unrecognized-key=other-value-not-emitted".into()
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(",")
                    })
                    .unwrap_or_else(|| "ABSENT".into());
                *census
                    .entry((folder, properties.join("+"), summary))
                    .or_insert(0usize) += 1;
            }
        }
    }
    for ((family, properties, summary), count) in census {
        println!("{family}\t{properties}\t{summary}\t{count}");
    }
    println!("total={total} non-owner-references={foreign}");
    Ok(())
}

fn main() {
    let args = std::env::args_os().collect::<Vec<_>>();
    if args.len() != 3 || run(Path::new(&args[1]), Path::new(&args[2])).is_err() {
        eprintln!("read-only Form role census failed (private paths omitted)");
        std::process::exit(1);
    }
}
