//! Shared exact ordinary base-reference capture for settled extension readers.
use super::{BaseIndexProvider, ResolvedIndexes, base_indexes_from_rows_checked};
use crate::mssql_dump::{
    BinaryConfigRow, config_check::descriptor_graph, config_dump_info, config_row_from_binary,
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::mssql_dump) struct PartHeader {
    pub total: u64,
    pub attributes: u32,
    // A File header does not expose the blob's bytes; SQL results report
    // their physical length even for rows not needed by the reference graph.
    pub octets: Option<u64>,
}

pub(in crate::mssql_dump) struct BaseCensus {
    expected: u64,
    observed: u64,
    folded: BTreeMap<String, String>,
    headers: BTreeMap<String, BTreeMap<u32, PartHeader>>,
    names: Option<BTreeSet<String>>,
    totals: BTreeMap<String, u64>,
    parts: BTreeMap<String, BTreeMap<u32, Vec<u8>>>,
}

impl BaseCensus {
    pub fn new(expected: u64) -> Self {
        Self {
            expected,
            observed: 0,
            folded: BTreeMap::new(),
            headers: BTreeMap::new(),
            names: None,
            totals: BTreeMap::new(),
            parts: BTreeMap::new(),
        }
    }
    pub fn add_header(&mut self, name: String, part: u32, header: PartHeader) -> Result<()> {
        crate::cancel::check()?;
        ensure!(
            self.names.is_none() && !name.is_empty() && !name.contains('\0'),
            "invalid base Config row name or census state"
        );
        let prior = self.folded.insert(name.to_lowercase(), name.clone());
        ensure!(
            prior.is_none_or(|prior| prior == name),
            "ambiguous base Config row spelling"
        );
        ensure!(
            self.headers
                .entry(name)
                .or_default()
                .insert(part, header)
                .is_none(),
            "duplicate base Config physical part"
        );
        self.observed = self
            .observed
            .checked_add(1)
            .context("base Config count overflow")?;
        ensure!(
            self.observed <= self.expected,
            "base Config header census exceeds count"
        );
        Ok(())
    }
    pub fn admit_headers(&mut self) -> Result<BTreeSet<String>> {
        ensure!(
            self.names.is_none() && self.observed == self.expected,
            "incomplete base Config physical census"
        );
        for (name, parts) in &self.headers {
            crate::cancel::check()?;
            let total = parts
                .first_key_value()
                .context("empty base Config part list")?
                .1
                .total;
            let mut known = Some(0u64);
            for (expected, (part, h)) in parts.iter().enumerate() {
                crate::cancel::check()?;
                ensure!(
                    u32::try_from(expected)? == *part && total == h.total,
                    "unclassified base Config physical parts for {name}"
                );
                known = match (known, h.octets) {
                    (Some(a), Some(b)) => {
                        Some(a.checked_add(b).context("base Config length overflow")?)
                    }
                    _ => None,
                };
            }
            ensure!(
                known.is_none_or(|received| received == total),
                "incomplete base Config physical total for {name}"
            );
            if !name.contains('.') {
                self.totals.insert(name.clone(), total);
            }
        }
        self.names = Some(self.headers.keys().cloned().collect());
        self.headers.retain(|name, _| !name.contains('.'));
        Ok(self.headers.keys().cloned().collect())
    }
    pub fn add_payload(
        &mut self,
        name: String,
        part: u32,
        header: PartHeader,
        bytes: Vec<u8>,
    ) -> Result<()> {
        crate::cancel::check()?;
        ensure!(
            self.names.is_some() && header.attributes == 0,
            "unclassified base descriptor attributes or census state"
        );
        let expected = self
            .headers
            .get_mut(&name)
            .and_then(|parts| parts.remove(&part))
            .context("base Config selected part is absent from census")?;
        let physical = u64::try_from(bytes.len())?;
        ensure!(
            expected.total == header.total
                && expected.attributes == header.attributes
                && expected.octets.is_none_or(|value| value == physical)
                && header.octets.is_some_and(|value| value == physical),
            "base Config selected part differs from physical census"
        );
        ensure!(
            self.parts
                .entry(name)
                .or_default()
                .insert(part, bytes)
                .is_none(),
            "duplicate base descriptor payload"
        );
        Ok(())
    }
    pub fn finish(self) -> Result<BaseIndexProvider> {
        let names = self.names.context("base Config census was not admitted")?;
        ensure!(
            self.headers.values().all(BTreeMap::is_empty)
                && self.headers.keys().eq(self.parts.keys()),
            "incomplete base Config selected census"
        );
        if names.is_empty() {
            return Ok(Arc::new(|| Some(ResolvedIndexes::default())));
        }
        let mut rows = BTreeMap::new();
        for (name, parts) in self.parts {
            let total = self.totals[&name];
            let mut body = Vec::new();
            for bytes in parts.into_values() {
                crate::cancel::check()?;
                ensure!(
                    u64::try_from(body.len())?
                        .checked_add(u64::try_from(bytes.len())?)
                        .is_some_and(|size| size <= total),
                    "base Config selected body exceeds declared total"
                );
                body.try_reserve(bytes.len())?;
                body.extend(bytes);
            }
            ensure!(
                u64::try_from(body.len())? == total,
                "incomplete base Config selected body"
            );
            rows.insert(name, body);
        }
        base_provider(rows, &names)
    }
}

fn base_provider(
    mut rows: BTreeMap<String, Vec<u8>>,
    names: &BTreeSet<String>,
) -> Result<BaseIndexProvider> {
    let versions = rows
        .get(service::VERSIONS)
        .context("base Config has no versions row")?;
    config_dump_info::validate_ordinary_inventory(versions, names)?;
    ensure!(
        !config_dump_info::read_effective_generation(versions, names)?.is_nil(),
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

/// Applied base from the object generation captured under the CAS read lock.
#[doc(hidden)]
pub fn object_extension_base_provider(
    config: ibcmd_filedb::ObjectConfiguration,
) -> Result<BaseIndexProvider> {
    if config.names.is_empty() {
        return Ok(Arc::new(|| Some(ResolvedIndexes::default())));
    }
    base_provider(config.rows, &config.names)
}

/// Source descriptor graph from the same locked file used for registry/CAS.
#[doc(hidden)]
pub fn file_active_extension_base_provider(
    db: &mut ibcmd_filedb::FileDb,
) -> Result<BaseIndexProvider> {
    if let Some(config) = db.object_base_descriptors()? {
        return object_extension_base_provider(config);
    }
    file_active_base_from_headers(db.config_headers("CONFIG")?, |names| {
        Ok(db.config_rows_named("CONFIG", names)?)
    })
}

/// Complete base descriptor graph from the existing File writer lock.
#[doc(hidden)]
pub fn file_active_extension_base_provider_for_write(
    db: &mut ibcmd_filedb::WriteSession,
) -> Result<BaseIndexProvider> {
    db.require_main_config()?;
    file_active_base_from_headers(db.config_headers("CONFIG")?, |names| {
        Ok(db.config_rows_named("CONFIG", names)?)
    })
}

fn file_active_base_from_headers(
    headers: Vec<ibcmd_filedb::ConfigRow>,
    read: impl FnOnce(&BTreeSet<String>) -> Result<Vec<ibcmd_filedb::ConfigRow>>,
) -> Result<BaseIndexProvider> {
    let mut census = BaseCensus::new(u64::try_from(headers.len())?);
    for row in headers {
        census.add_header(
            row.file_name,
            row.part_no,
            PartHeader {
                total: row.data_size,
                attributes: row.attributes,
                octets: None,
            },
        )?;
    }
    let selected = census.admit_headers()?;
    for row in read(&selected)? {
        let octets = u64::try_from(row.binary.len())?;
        census.add_payload(
            row.file_name,
            row.part_no,
            PartHeader {
                total: row.data_size,
                attributes: row.attributes,
                octets: Some(octets),
            },
            row.binary,
        )?;
    }
    census.finish()
}

/// Source descriptor graph from the same already-certified read-only MSSQL
/// session; the independent row count comes from the held Config table.
#[doc(hidden)]
pub fn mssql_active_extension_base_provider(
    sql: &crate::sql::SqlExec,
    expected: u64,
) -> Result<BaseIndexProvider> {
    let client = sql
        .client()
        .context("extension base needs a held own MSSQL reader")?;
    let mut census = BaseCensus::new(expected);
    client.read_rows("SELECT CONVERT(nvarchar(max),FileName),CONVERT(bigint,PartNo),CONVERT(bigint,DataSize),CONVERT(bigint,Attributes),CONVERT(bigint,DATALENGTH(BinaryData)) FROM dbo.Config OPTION (EXPAND VIEWS)",&[],&mut |row| {
        ensure!(row.values.len()==5,"invalid MSSQL base Config header");
        census.add_header(row.text(0)?.to_owned(),u32::try_from(row.i64(1)?)?,PartHeader {total:u64::try_from(row.i64(2)?)?,attributes:u32::try_from(row.i64(3)?)?,octets:Some(u64::try_from(row.i64(4)?)?)})
    })?;
    let selected = census.admit_headers()?;
    if !selected.is_empty() {
        client.read_rows("SELECT CONVERT(nvarchar(max),FileName),CONVERT(bigint,PartNo),CONVERT(bigint,DataSize),CONVERT(bigint,Attributes),CONVERT(bigint,DATALENGTH(BinaryData)),CONVERT(varbinary(max),BinaryData) FROM dbo.Config WHERE CHARINDEX(N'.',FileName)=0 OPTION (EXPAND VIEWS)",&[],&mut |row| {
            ensure!(row.values.len()==6,"invalid MSSQL base Config selected payload");
            let source=row.binary(5)?;
            let mut bytes=Vec::new();bytes.try_reserve_exact(source.len())?;
            for chunk in source.chunks(8192){crate::cancel::check()?;bytes.extend_from_slice(chunk);}
            census.add_payload(row.text(0)?.to_owned(),u32::try_from(row.i64(1)?)?,PartHeader {total:u64::try_from(row.i64(2)?)?,attributes:u32::try_from(row.i64(3)?)?,octets:Some(u64::try_from(row.i64(4)?)?)},bytes)
        })?;
    }
    census.finish()
}

fn verify_length_class(plain: &[u8], id: &str, expected: &str) -> Result<()> {
    use ibcmd_metadata_model::metadata_model::export::names::visit_root_members;
    let root = ibcmd_restructure::brace::parse_row(plain)?;
    let mut declarations = Vec::new();
    visit_root_members(&root, &mut |kind, uuid| {
        if uuid.eq_ignore_ascii_case(id) {
            declarations.push(kind);
        }
    });
    ensure!(
        declarations == [expected],
        "ambiguous or wrong File length contributor class"
    );
    Ok(())
}

/// A forward-only identity in the length service belongs to the adopted
/// catalog's predefined data. Never infer this from equal UUIDs alone.
#[doc(hidden)]
pub fn verify_file_length_owner(
    rows: &BTreeMap<String, Vec<u8>>,
    owner: &ibcmd_restructure::extension_routing::FileLengthOwner,
    base_predefined: Option<&[u8]>,
) -> Result<()> {
    use ibcmd_metadata_model::metadata_model::export::names::predefined_suffix;
    let adopted = owner.adopted.to_string();
    let info = rows.get("configinfo").context("missing File manifest")?;
    let manifest = crate::mssql_dump::cas::CasManifest::decode_source(info)?;
    let configuration = rows
        .get(&manifest.identity().configuration_id.to_string())
        .context("missing File extension root")?;
    verify_length_class(&inflate_complete_row(configuration)?, &adopted, owner.class)?;
    let descriptor = rows
        .get(&adopted)
        .context("missing File length contributor")?;
    let plain = inflate_complete_row(descriptor)?;
    let normalized = super::normalize_descriptor(std::str::from_utf8(&plain)?)?;
    let header = normalized
        .adopted
        .first()
        .context("length contributor is not adopted")?;
    ensure!(
        header.uuid == adopted
            && header.extended_object.as_deref() == Some(owner.base.to_string().as_str()),
        "length service disagrees with adopted descriptor"
    );
    let Some(suffix) = predefined_suffix(owner.class) else {
        ensure!(
            owner.predefined.is_empty() && owner.predefined_delta.is_none(),
            "unexpected File predefined mapping"
        );
        return Ok(());
    };
    let Some(packed) = rows.get(&format!("{adopted}.{suffix}")) else {
        ensure!(
            owner.predefined.is_empty() && owner.predefined_delta.is_none(),
            "missing File predefined body"
        );
        return Ok(());
    };
    let require_control = |name: &str, expected: u8| -> Result<()> {
        let property =
            super::properties::guid_for(owner.class, name).context("unknown predefined control")?;
        let mut controls = header.properties.iter().filter(|(id, _)| id == property);
        ensure!(
            controls.next().is_some_and(|(_, state)| *state == expected)
                && controls.next().is_none(),
            "missing or inconsistent adopted {name} control"
        );
        Ok(())
    };
    require_control("Predefined", super::STATE_EXTENDED)?;
    let plain = inflate_complete_row(packed)?;
    if let Some(delta) = &owner.predefined_delta {
        use ibcmd_metadata_model::metadata_model::bodies_predefined::verify_file_predefined;
        require_control("CodeLength", super::STATE_RECORDED)?;
        require_control(
            "DescriptionLength",
            if delta.description_extended {
                super::STATE_EXTENDED
            } else {
                super::STATE_RECORDED
            },
        )?;
        let base = inflate_complete_row(base_predefined.context("missing main predefined body")?)?;
        return verify_file_predefined(&base, &plain, delta, &owner.predefined);
    }
    verify_predefined_identities(std::str::from_utf8(&plain)?, &owner.predefined)
}

fn verify_predefined_identities(text: &str, expected: &BTreeSet<uuid::Uuid>) -> Result<()> {
    use ibcmd_metadata_model::metadata_model::export::names::predefined_names_from_row;
    let names = predefined_names_from_row("Catalog", text.as_bytes())?;
    let states = ibcmd_dump_readers::extension::predefined::states(text)?;
    let mut found = BTreeSet::new();
    ensure!(
        names.complete && names.items.len() == states.len(),
        "incomplete predefined identities"
    );
    for (id, _) in names.items {
        ensure!(
            states.get(&id) == Some(&"AdoptedCheck") && found.insert(uuid::Uuid::parse_str(&id)?),
            "unclassified File predefined item"
        );
    }
    ensure!(&found == expected, "File predefined identity map mismatch");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length_contributor_must_appear_once_in_its_metadata_class() -> Result<()> {
        use ibcmd_format_schema::configuration_root::{CATALOG_CLASS_ID, DOCUMENT_CLASS_ID};
        let id = uuid::Uuid::from_u128(17).to_string();
        let root = format!("{{{CATALOG_CLASS_ID},1,{id}}}");
        verify_length_class(root.as_bytes(), &id, "Catalog")?;
        assert!(verify_length_class(root.as_bytes(), &id, "Document").is_err());
        let mixed = format!("{{{root},{{{DOCUMENT_CLASS_ID},1,{id}}}}}");
        assert!(verify_length_class(mixed.as_bytes(), &id, "Catalog").is_err());
        Ok(())
    }

    #[test]
    fn forward_only_identity_requires_the_catalogs_adopted_predefined_item() -> Result<()> {
        let item = uuid::Uuid::from_u128(7);
        let text = concat!(
            r#"{0,{1,{7,{0,"",{0},"",0},{1,"",{0},"",0},{2,"",{0},"",0},{3,"",{0},"",0},{4,"",{0},"",0},{5,"",{0},"",0},{6,"",{0},"",0}},"#,
            r#"{2,7,0,0,1,1,2,2,3,3,4,4,5,5,6,6,{1,1,{2,0,4,"#,
            r##"{"#",ae135932-4f94-44df-92c1-c91f15a92848,{1,00000000-0000-0000-0000-000000000000}},0,0,{"S","Root"},1,"##,
            r##"{1,1,{2,1,7,{"#",ae135932-4f94-44df-92c1-c91f15a92848,{1,00000000-0000-0000-0000-000000000007}},0,0,{"S","Item"},0,0,{"N",2},0}}}},-1,1}}}"##
        );
        let expected = BTreeSet::from([item]);
        verify_predefined_identities(text, &expected)?;
        assert!(verify_predefined_identities(text, &BTreeSet::new()).is_err());
        assert!(
            verify_predefined_identities(&text.replace("000007", "000008"), &expected).is_err()
        );
        assert!(
            verify_predefined_identities(&text.replace(r#"{"N",2}"#, r#"{"N",0}"#), &expected)
                .is_err()
        );
        Ok(())
    }
}
