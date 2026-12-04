//! Native exchange-plan content changed without removing or reconfiguring its members.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};

use crate::metadata_model::brace::parse_row;
use crate::restructure::caches::root::{class_of, collections, kind_of_class};
use crate::restructure::names::{DbNames, inflate};
use crate::restructure::plan::{Inputs, configuration_uuid, row_bytes};
use crate::restructure::reader::{RowSource, rows};
use crate::restructure::schema::DbSchema;
use crate::restructure::storage::EMPTY_GENERATION;
use crate::text::{hex_upper, is_uuid_text};

#[derive(Clone, Debug, Default)]
pub struct ContentChange {
    pub active: Vec<u8>,
    pub staged: Vec<u8>,
}

fn owner_of(file: &str) -> Result<&str> {
    file.strip_suffix(".1")
        .filter(|owner| is_uuid_text(owner))
        .context("exchange content must be the .1 row of a metadata object")
}

/// Read the original and staged physical rows. Multipart or absent bodies
/// cannot be assessed by this narrow storage proof.
pub fn read_content(source: &mut dyn RowSource, file: &str) -> Result<ContentChange> {
    Ok(ContentChange {
        active: read_payload(source, "Config", file)?,
        staged: read_payload(source, "ConfigSave", file)?,
    })
}

fn read_payload(source: &mut dyn RowSource, table: &str, file: &str) -> Result<Vec<u8>> {
    owner_of(file)?;
    let mut payload = Vec::new();
    let query = format!("SELECT PartNo, BinaryData FROM dbo.{table} WHERE FileName = N'{file}'");
    rows(source, &query, |mut row| {
        ensure!(
            payload.is_empty() && row.i64(0)? == 0,
            "{table}.{file} is multipart"
        );
        payload = row.take_binary(1)?;
        Ok(())
    })?;
    ensure!(!payload.is_empty(), "{table}.{file} is missing");
    Ok(payload)
}

/// A content row outside the admitted changes cannot refer to a fresh storage
/// object. This also checks that an active plan has no dangling reference
/// that would silently start referring to such an object after the update.
pub fn verify_new_storage_references(
    source: &mut dyn RowSource,
    inputs: &Inputs,
    fresh: &BTreeMap<String, bool>,
) -> Result<()> {
    let root = configuration_uuid(&inputs.root_row)?;
    let active = inputs
        .staged
        .old_descriptors
        .get(&root)
        .context("active configuration descriptor missing")?;
    let pending = inputs.staged.new_descriptors.get(&root).unwrap_or(active);
    let plan_ids = [active, pending]
        .into_iter()
        .map(|image| {
            let tree = parse_row(&row_bytes(image))?;
            Ok::<_, anyhow::Error>(
                collections(&tree)
                    .into_iter()
                    .filter(|group| kind_of_class(&group.class) == Some("ExchangePlan"))
                    .flat_map(|group| group.objects)
                    .collect::<Vec<_>>(),
            )
        })
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .flatten()
        .collect::<BTreeSet<_>>();
    for owner in plan_ids {
        let file = format!("{owner}.1");
        if let Some(change) = inputs.exchange_contents.get(&file) {
            verify_members(&change.active, &file, fresh, false)?;
            verify_members(&change.staged, &file, fresh, true)?;
        } else {
            for (table, files) in [
                ("Config", &inputs.staged.old_files),
                ("ConfigSave", &inputs.staged.new_files),
            ] {
                if files.contains(&file) {
                    verify_members(&read_payload(source, table, &file)?, &file, fresh, false)?;
                }
            }
        }
    }
    Ok(())
}

fn verify_members(
    payload: &[u8],
    file: &str,
    fresh: &BTreeMap<String, bool>,
    planned: bool,
) -> Result<()> {
    let members = members(payload).with_context(|| format!("exchange member graph of {file}"))?;
    for (uuid, flag) in members {
        if let Some(register) = fresh.get(&uuid) {
            ensure!(
                planned && *register && flag == 0,
                "unplanned reference to new storage {uuid} in {file}"
            );
        }
    }
    Ok(())
}

fn members(payload: &[u8]) -> Result<BTreeMap<String, u8>> {
    let tree = parse_row(&inflate(payload).context("invalid stored exchange content")?)?;
    let Some([marker, count, body @ .., end]) = tree.as_list() else {
        anyhow::bail!("exchange content does not have a version, count and trailer");
    };
    ensure!(
        marker.as_atom() == Some("2") && end.as_atom() == Some("0"),
        "unknown exchange-content envelope"
    );
    let pairs = body.chunks_exact(2);
    ensure!(
        pairs.remainder().is_empty()
            && count.as_atom().and_then(|count| count.parse().ok()) == Some(pairs.len()),
        "exchange-content count differs"
    );
    let mut items = BTreeMap::new();
    for pair in pairs {
        let owner = pair[0]
            .as_atom()
            .filter(|id| is_uuid_text(id))
            .context("invalid member id")?;
        let Some(flag @ 0..=2) = pair[1].as_atom().and_then(|flag| flag.parse().ok()) else {
            anyhow::bail!("unknown automatic registration flag");
        };
        ensure!(
            items.insert(owner.to_ascii_lowercase(), flag).is_none(),
            "duplicate exchange member"
        );
    }
    Ok(items)
}

impl ContentChange {
    /// Additive membership whose new members have automatic registration denied.
    pub fn added_without_auto_registration(&self) -> Result<Vec<String>> {
        let active = members(&self.active)?;
        let staged = members(&self.staged)?;
        ensure!(
            active
                .iter()
                .all(|(uuid, flag)| staged.get(uuid) == Some(flag)),
            "existing members or their registration flags changed"
        );
        let added = staged
            .iter()
            .filter(|(uuid, _)| !active.contains_key(*uuid));
        let mut ids = Vec::new();
        for (uuid, flag) in added {
            ensure!(
                *flag == 0,
                "an added exchange member enables automatic registration"
            );
            ids.push(uuid.clone());
        }
        ensure!(!ids.is_empty(), "the exchange plan did not gain members");
        Ok(ids)
    }
}

pub struct Memberships {
    rows: Vec<String>,
    tables: BTreeSet<String>,
    descriptions: Vec<String>,
    pub new_members: BTreeSet<String>,
}

impl Memberships {
    pub fn plan(
        inputs: &Inputs,
        operations: &[(&str, &str)],
        new_registers: &BTreeSet<&str>,
    ) -> Result<Self> {
        let configuration = configuration_uuid(&inputs.root_row)?;
        let active = inputs
            .staged
            .old_descriptors
            .get(&configuration)
            .context("active configuration descriptor missing")?;
        let staged = inputs
            .staged
            .new_descriptors
            .get(&configuration)
            .unwrap_or(active);
        let active = collections(&parse_row(&row_bytes(active))?);
        let staged = collections(&parse_row(&row_bytes(staged))?);
        let old_kinds = class_of(&active);
        let new_kinds = class_of(&staged);
        let names = DbNames::parse_row(&inputs.main_names)?;
        let schema = DbSchema::parse(&inputs.schema)?;
        let has_kind = |id: &str, expected: &str| {
            [&old_kinds, &new_kinds]
                .into_iter()
                .all(|kinds| kinds.get(id).and_then(|class| kind_of_class(class)) == Some(expected))
        };
        let mut result = Self {
            rows: Vec::new(),
            tables: BTreeSet::new(),
            descriptions: Vec::new(),
            new_members: BTreeSet::new(),
        };
        for (file, label) in operations {
            let owner = owner_of(file)?;
            ensure!(
                has_kind(owner, "ExchangePlan"),
                "exchange plan is absent from a configuration root"
            );
            let added = inputs
                .exchange_contents
                .get(*file)
                .context("exchange content was not read")?
                .added_without_auto_registration()
                .with_context(|| format!("ExchangePlan.{label}"))?;
            for member in &added {
                if new_registers.contains(member.as_str())
                    && !old_kinds.contains_key(member.as_str())
                    && new_kinds
                        .get(member.as_str())
                        .and_then(|class| kind_of_class(class))
                        == Some("InformationRegister")
                {
                    result.new_members.insert(member.to_owned());
                    continue;
                }
                ensure!(
                    has_kind(member, "InformationRegister"),
                    "exchange plan {label} adds an object outside the existing information registers"
                );
                let register = names
                    .number_of(member, "InfoRg")
                    .context("missing main register name")?;
                schema.named(&format!("InfoRg{register}"))?;
                let number = names.number_of(member, "InfoRgChngR").with_context(|| {
                    format!("exchange plan {label} requires a new registration table")
                })?;
                let table = format!("InfoRgChngR{number}");
                schema.named(&table)?;
                result.tables.insert(table);
            }
            result.rows.push((*file).to_owned());
            result.descriptions.push(format!(
                "ExchangePlan.{label}: added {} member(s) with automatic registration disabled",
                added.len()
            ));
        }
        Ok(result)
    }

    pub fn rows(&self) -> &[String] {
        &self.rows
    }

    pub fn descriptions(&self) -> &[String] {
        &self.descriptions
    }

    /// The table is already shared across plans. Its stored identity and
    /// physical presence must stay intact when the content row is published.
    pub fn guard_sql(&self, inputs: &Inputs) -> String {
        let mut sql = String::new();
        let schema_hash = hex_upper(&Sha256::digest(&inputs.schema));
        let names_hash = hex_upper(&Sha256::digest(&inputs.main_names));
        let length = EMPTY_GENERATION.len();
        writeln!(sql, "IF NOT EXISTS (SELECT 1 FROM dbo.SchemaStorage WITH (UPDLOCK,HOLDLOCK) WHERE SchemaID=0 AND Status=100 AND DATALENGTH(NewGenCreated)={length} AND DATALENGTH(NewGenDropped)={length} AND CONVERT(varchar(64),HASHBYTES('SHA2_256',CurrentSchema),2)='{schema_hash}') THROW 57509, N'SchemaStorage changed before publishing exchange membership', 1;").unwrap();
        writeln!(sql, "IF NOT EXISTS (SELECT 1 FROM dbo.Params WHERE FileName=N'DBNames' AND PartNo=0 AND CONVERT(varchar(64),HASHBYTES('SHA2_256',BinaryData),2)='{names_hash}') THROW 57509, N'DBNames changed before publishing exchange membership', 1;").unwrap();
        for table in &self.tables {
            writeln!(sql, "IF OBJECT_ID(N'dbo._{table}', N'U') IS NULL THROW 57509, N'An existing registration table is missing before publishing exchange membership', 1;").unwrap();
        }
        sql
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::restructure::names::deflate;

    const FIRST: &str = "1e62d67c-aeeb-4b3c-99af-3515c70f1236";
    const EXTRA: &str = "a9f79f3b-794f-48b7-b95a-8ad3b93253f4";

    #[test]
    fn accepts_only_new_denied_members_and_preserves_all_old_pairs() {
        let active = deflate(format!("{{2,1,{FIRST},1,0}}").as_bytes()).unwrap();
        let admissible = format!("{{2,2,{EXTRA},0,{FIRST},1,0}}");
        let body = |staged: String| ContentChange {
            active: active.clone(),
            staged: deflate(staged.as_bytes()).unwrap(),
        };
        assert_eq!(
            body(admissible).added_without_auto_registration().unwrap(),
            [EXTRA]
        );
        for staged in [
            format!("{{2,2,{EXTRA},1,{FIRST},1,0}}"),
            format!("{{2,2,{EXTRA},0,{FIRST},0,0}}"),
            format!("{{2,1,{EXTRA},0,0}}"),
            format!("{{2,2,{FIRST},1,{FIRST},1,0}}"),
            format!("{{2,1,{FIRST},1,0}}"),
            format!("{{2,2,{EXTRA},0,{FIRST},1,1}}"),
        ] {
            assert!(body(staged).added_without_auto_registration().is_err());
        }
    }
}
