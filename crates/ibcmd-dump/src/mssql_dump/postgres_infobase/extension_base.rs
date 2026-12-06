//! Main reference-index input captured by the active extension snapshot.
use super::{PostgresMetadataReader, decode_bytea, text};
use crate::mssql_dump::{
    BinaryConfigRow,
    config_check::descriptor_graph,
    config_dump_info, config_row_from_binary,
    extension::{BaseIndexProvider, ResolvedIndexes, base_indexes_from_rows_checked},
};
use anyhow::{Context, Result, ensure};
use ibcmd_restructure::{
    configuration_service::{inflate_complete_row, parse_native_database_versions_plain},
    service_cache::configuration_rows as service,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(PartialEq, Eq)]
struct Header {
    total: u64,
    attributes: u32,
    physical: u64,
}

fn header(row: &[Option<Vec<u8>>]) -> Result<(String, u32, Header)> {
    let name = text(row, 0)?;
    ensure!(
        !name.is_empty() && !name.contains('\0'),
        "invalid base Config row name"
    );
    Ok((
        name,
        text(row, 1)?.parse()?,
        Header {
            total: text(row, 2)?.parse()?,
            attributes: text(row, 3)?.parse()?,
            physical: text(row, 4)?.parse()?,
        },
    ))
}

/// Hold a full physical header receipt, but read only the base's descriptor
/// and service bodies. Module, form-body and other asset payloads do not
/// participate in the reference index; their physical inventory still does.
pub(super) fn capture(reader: &mut PostgresMetadataReader<'_>) -> Result<BaseIndexProvider> {
    let mut count = None;
    reader.select("SELECT count(*) FROM ONLY public.config", &mut |row| {
        ensure!(
            row.len() == 1 && count.is_none(),
            "invalid base Config count receipt"
        );
        count = Some(text(&row, 0)?.parse::<u64>()?);
        Ok(())
    })?;
    let count = count.context("missing base Config count receipt")?;
    let mut headers = BTreeMap::<String, BTreeMap<u32, Header>>::new();
    let mut folded = BTreeMap::new();
    let mut observed = 0u64;
    reader.select("SELECT filename::text,partno::bigint,datasize::bigint,attributes::bigint,octet_length(binarydata)::bigint FROM ONLY public.config", &mut |row| {
        ensure!(row.len() == 5, "invalid base Config physical header");
        let (name, part, h) = header(&row)?;
        let prior = folded.insert(name.to_lowercase(), name.clone());
        ensure!(prior.is_none_or(|prior| prior == name), "ambiguous base Config row spelling");
        ensure!(headers.entry(name).or_default().insert(part, h).is_none(), "duplicate base Config physical part");
        observed = observed.checked_add(1).context("base Config count overflow")?;
        ensure!(observed <= count, "base Config header census exceeds count");
        Ok(())
    })?;
    ensure!(observed == count, "incomplete base Config physical census");
    if headers.is_empty() {
        return Ok(Arc::new(|| Some(ResolvedIndexes::default())));
    }
    for (name, parts) in &headers {
        crate::cancel::check()?;
        let total = parts
            .first_key_value()
            .context("empty base Config part list")?
            .1
            .total;
        let mut received = 0u64;
        for (expected, (part, h)) in parts.iter().enumerate() {
            crate::cancel::check()?;
            ensure!(
                u32::try_from(expected)? == *part && total == h.total,
                "unclassified base Config physical parts for {name}"
            );
            received = received
                .checked_add(h.physical)
                .context("base Config length overflow")?;
        }
        ensure!(
            received == total,
            "incomplete base Config physical total for {name}"
        );
    }
    let names = headers.keys().cloned().collect::<BTreeSet<_>>();
    headers.retain(|name, _| !name.contains('.'));
    let mut parts = BTreeMap::<String, BTreeMap<u32, Vec<u8>>>::new();
    reader.select("SELECT filename::text,partno::bigint,datasize::bigint,attributes::bigint,octet_length(binarydata)::bigint,encode(binarydata,'hex') FROM ONLY public.config WHERE position('.' IN filename::text)=0", &mut |row| {
        ensure!(row.len() == 6, "invalid base Config selected part receipt");
        let (name, part, h) = header(&row)?;
        ensure!(h.attributes == 0, "unclassified base descriptor attributes");
        let expected = headers.get_mut(&name).and_then(|parts| parts.remove(&part));
        ensure!(expected == Some(h), "base Config selected part differs from physical census");
        let bytes = decode_bytea(row[5].as_deref().context("NULL base descriptor payload")?)?;
        ensure!(u64::try_from(bytes.len())? == text(&row, 4)?.parse::<u64>()?, "truncated base descriptor payload");
        ensure!(parts.entry(name).or_default().insert(part, bytes).is_none(), "duplicate base descriptor payload");
        Ok(())
    })?;
    ensure!(
        headers.values().all(BTreeMap::is_empty) && headers.keys().eq(parts.keys()),
        "incomplete base Config selected census"
    );
    let mut rows = BTreeMap::new();
    for (name, parts) in parts {
        let mut body = Vec::new();
        for bytes in parts.into_values() {
            crate::cancel::check()?;
            body.try_reserve(bytes.len())?;
            body.extend(bytes);
        }
        rows.insert(name, body);
    }
    let versions = rows
        .get(service::VERSIONS)
        .context("base Config has no versions row")?;
    config_dump_info::validate_ordinary_inventory(versions, &names)?;
    ensure!(
        !config_dump_info::read_effective_generation(versions, &names)?.is_nil(),
        "nil base Config generation"
    );
    parse_native_database_versions_plain(&inflate_complete_row(versions)?)?;
    let (base_version, ids) = descriptor_graph(&rows)?;
    let mut descriptors = Vec::new();
    descriptors.try_reserve_exact(ids.len())?;
    for id in ids {
        let body = rows
            .remove(&id)
            .context("missing base descriptor from complete graph")?;
        descriptors.push(config_row_from_binary(BinaryConfigRow {
            file_name: id,
            part_no: 0,
            data_size: i64::try_from(body.len())?,
            binary: body,
        }));
    }
    ensure!(
        !rows.keys().any(|name| uuid::Uuid::parse_str(name).is_ok()),
        "base Config contains an unclassified standalone descriptor"
    );
    let indexes = base_indexes_from_rows_checked(&descriptors, base_version)?;
    Ok(Arc::new(move || Some(indexes.clone())))
}
