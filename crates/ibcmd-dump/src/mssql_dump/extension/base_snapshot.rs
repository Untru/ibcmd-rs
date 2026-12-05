//! Base descriptor indexes from a caller-held settled SQL generation.
use super::{BaseIndexProvider, ResolvedIndexes, base_indexes_from_rows_checked};
use crate::mssql_dump::{
    BinaryConfigRow,
    config_check::{Part, assemble, descriptor_graph},
    config_dump_info, config_row_from_binary, config_save, dynamic_generation,
};
use crate::sql::SqlSession;
use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{
    configuration_service::{inflate_complete_row, parse_version_plain, parse_versions_plain},
    service_cache::configuration_rows as service,
};
use std::{collections::BTreeSet, sync::Arc};

/// Both SQL adapters acquire their exact name census and physical parts
/// through the already protected session; no lazy provider opens another
/// connection. Share all graph/identity/framing admission after the read.
#[derive(Default)]
pub(in crate::mssql_dump) struct BaseSnapshot {
    names: BTreeSet<String>,
    folded: BTreeSet<String>,
    parts: Vec<Part>,
}

impl BaseSnapshot {
    pub(in crate::mssql_dump) fn add_name(&mut self, name: String) -> Result<()> {
        crate::cancel::check()?;
        ensure!(
            !name.is_empty() && self.folded.insert(name.to_lowercase()),
            "ambiguous base Config names"
        );
        // Retained history aliases are not the ordinary active graph.
        if !dynamic_generation::is_dynamic_generation_alias(&name) {
            self.names.insert(name);
        }
        Ok(())
    }

    pub(in crate::mssql_dump) fn needs_parts(&self) -> Result<bool> {
        config_save::validate_reset_inventory(&self.folded, &BTreeSet::new(), None)?;
        if self.names.is_empty() {
            ensure!(
                self.folded.is_empty(),
                "base Config contains only historical aliases"
            );
            return Ok(false);
        }
        Ok(true)
    }

    pub(in crate::mssql_dump) fn wants_part(&self, name: &str) -> Result<bool> {
        crate::cancel::check()?;
        if !self.names.contains(name) {
            ensure!(
                dynamic_generation::is_dynamic_generation_alias(name),
                "base Config part has no exact census entry"
            );
            return Ok(false);
        }
        Ok(true)
    }

    pub(in crate::mssql_dump) fn add_part(&mut self, part: Part, attributes: u32) -> Result<()> {
        ensure!(
            self.wants_part(&part.name)?,
            "unexpected historical base Config part"
        );
        ensure!(
            attributes == 0,
            "unclassified base Config descriptor attributes"
        );
        self.parts.try_reserve(1)?;
        self.parts.push(part);
        Ok(())
    }

    pub(in crate::mssql_dump) fn finish(self) -> Result<BaseIndexProvider> {
        if !self.needs_parts()? {
            ensure!(
                self.parts.is_empty(),
                "unexpected base Config parts for empty census"
            );
            return Ok(Arc::new(|| Some(ResolvedIndexes::default())));
        }
        let mut rows = assemble(self.parts)?;
        ensure!(
            rows.keys()
                .eq(self.names.iter().filter(|name| !name.contains('.'))),
            "incomplete base Config row census"
        );
        let versions = rows
            .get(service::VERSIONS)
            .context("base Config has no versions row")?;
        config_dump_info::validate_effective_inventory(versions, &self.names)?;
        parse_versions_plain(&inflate_complete_row(versions)?)?;
        parse_version_plain(&inflate_complete_row(
            rows.get(service::VERSION)
                .context("base Config has no version row")?,
        )?)?;
        let (base_version, ids) = descriptor_graph(&rows)?;
        let mut descriptors = Vec::new();
        descriptors.try_reserve_exact(ids.len())?;
        for id in ids {
            let bytes = rows.remove(&id).context("base descriptor is missing")?;
            descriptors.push(config_row_from_binary(BinaryConfigRow {
                file_name: id,
                part_no: 0,
                data_size: i64::try_from(bytes.len())?,
                binary: bytes,
            }));
        }
        ensure!(
            !rows.keys().any(|name| uuid::Uuid::parse_str(name).is_ok()),
            "base Config contains an unclassified standalone descriptor"
        );
        let indexes = base_indexes_from_rows_checked(&descriptors, base_version)?;
        Ok(Arc::new(move || Some(indexes.clone())))
    }
}

fn exact_name(bytes: &[u8]) -> Result<String> {
    // FileName is the measured nvarchar(128) column. DISTINCT on its
    // ordinary case-insensitive collation would hide a physical alias;
    // read the exact UTF-16 bytes instead, and reject malformed UTF-16.
    ensure!(
        bytes.len().is_multiple_of(2),
        "invalid base Config FileName UTF-16 width"
    );
    let mut units = Vec::new();
    units.try_reserve_exact(bytes.len() / 2)?;
    for unit in bytes.chunks_exact(2) {
        units.push(u16::from_le_bytes([unit[0], unit[1]]));
    }
    Ok(String::from_utf16(&units)?)
}

/// SQL Server base indexes from the same already-locked transaction as the
/// registry and CAS, using its verified ordinary storage table shape.
#[doc(hidden)]
pub fn mssql_extension_base_provider(session: &mut dyn SqlSession) -> Result<BaseIndexProvider> {
    let mut snapshot = BaseSnapshot::default();
    session.read_rows(
        "SELECT DISTINCT CONVERT(varbinary(256),FileName) FROM dbo.Config",
        &[],
        &mut |row| {
            ensure!(row.values.len() == 1, "invalid base Config name census");
            snapshot.add_name(exact_name(row.binary(0)?)?)
        },
    )?;
    if snapshot.needs_parts()? {
        session.read_rows("SELECT CONVERT(varbinary(256),FileName),CONVERT(bigint,PartNo),CONVERT(bigint,DataSize),CONVERT(varbinary(max),BinaryData),CONVERT(bigint,Attributes) FROM dbo.Config WHERE CHARINDEX(N'.',FileName)=0", &[], &mut |row| {
            ensure!(row.values.len()==5, "invalid base Config part row");
            let name = exact_name(row.binary(0)?)?;
            if !snapshot.wants_part(&name)? { return Ok(()); }
            let source = row.binary(3)?;
            let mut bytes = Vec::new();
            bytes.try_reserve_exact(source.len())?;
            bytes.extend_from_slice(source);
            snapshot.add_part(Part {
                name, number: u32::try_from(row.i64(1)?)?,
                total: u64::try_from(row.i64(2)?)?, bytes,
            }, u32::try_from(row.i64(4)?)?)
        })?;
    }
    snapshot.finish()
}
