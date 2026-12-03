//! Checked native configuration `version` and ordinary `versions` models.
//!
//! These are configuration-service protocols, not metadata-object slot offsets.
//! The version formats come from the existing metadata-model service writer;
//! readers and that writer share the format identity. A versions map may be
//! checked against a complete initial physical inventory by its caller; this
//! is not an assumption about incremental/dynamic or nested metadata maps.

use crate::brace::{Brace, parse_row};
use anyhow::{Context, Result, bail, ensure};
use flate2::{Decompress, FlushDecompress, Status};
use std::collections::{BTreeMap, BTreeSet};

/// The measured native prepublication aliases are exact copies of the
/// corresponding prepared rows, with the temporary suffix appended. The
/// caller still validates the completed stage and any other operation marker.
/// A read may omit these aliases from its effective metadata view; a writer
/// must separately prove the physical state and actual row preimages.
pub fn prepublication_clone_names(
    active: &BTreeMap<String, Vec<u8>>,
    staged: &BTreeMap<String, Vec<u8>>,
) -> Result<BTreeSet<String>> {
    use crate::service_cache::configuration_rows as rows;
    let mut clones = BTreeSet::new();
    for (name, bytes) in active {
        let Some(prepared_name) = name.strip_suffix(rows::PREPUBLICATION_SUFFIX) else {
            continue;
        };
        ensure!(
            !prepared_name.is_empty() && staged.get(prepared_name) == Some(bytes),
            "unclassified prepublication row {name}"
        );
        clones.insert(name.clone());
    }
    if !clones.is_empty() {
        ensure!(
            staged.contains_key(rows::VERSIONS),
            "prepublication copies have no prepared versions"
        );
    }
    Ok(clones)
}

/// Native configuration root-v2 envelope. Its supplier signature is opaque
/// data in a known field; readers retain it rather than interpreting or forging it.
pub const CONFIGURATION_ROOT_FORMAT: u32 = 2;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigurationRoot {
    pub configuration_uuid: String,
    pub signature: Brace,
}
pub fn parse_root_plain(bytes: &[u8]) -> Result<ConfigurationRoot> {
    // parse_row proves complete framing but intentionally discards a trailing
    // empty atom. The shared splitter retains the root's empty signature field.
    parse_row(bytes).context("configuration root")?;
    let text = std::str::from_utf8(bytes).context("configuration root is not UTF-8")?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text).trim();
    let fields = ibcmd_1c_text::split_1c_braced_fields(text, 0)
        .context("configuration root fields are malformed")?;
    let [format, identity, signature] = fields.as_slice() else {
        bail!("configuration root has an unknown shape")
    };
    ensure!(
        number::<u32>(&Brace::atom(*format), "configuration root format")?
            == CONFIGURATION_ROOT_FORMAT,
        "unsupported configuration root format"
    );
    let signature = if signature.is_empty() {
        Brace::atom("")
    } else {
        let wrapped = parse_row(format!("{{{signature}}}").as_bytes())
            .context("configuration root signature framing")?;
        let [value] = wrapped
            .as_list()
            .context("configuration root signature is not structured")?
        else {
            bail!("configuration root signature has an unknown shape")
        };
        value.clone()
    };
    Ok(ConfigurationRoot {
        configuration_uuid: uuid(&Brace::atom(*identity), "root configuration identity")?,
        signature,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigurationVersionFormat {
    V216,
    V217,
}
impl ConfigurationVersionFormat {
    pub const fn code(self) -> u32 {
        match self {
            Self::V216 => 216,
            Self::V217 => 217,
        }
    }
    fn parse(value: u32) -> Result<Self> {
        match value {
            216 => Ok(Self::V216),
            217 => Ok(Self::V217),
            _ => bail!("unsupported configuration version format {value}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigurationVersion {
    pub format: ConfigurationVersionFormat,
    pub compatibility: u32,
    pub features: Vec<String>,
}

fn number<T: std::str::FromStr>(node: &Brace, label: &str) -> Result<T> {
    node.as_atom()
        .and_then(|value| value.parse().ok())
        .with_context(|| format!("{label} is not an unsigned integer"))
}
fn uuid(node: &Brace, label: &str) -> Result<String> {
    let value = node
        .as_atom()
        .context("configuration service UUID is not an atom")?;
    ensure!(
        ibcmd_1c_text::is_uuid_like_ascii(value.as_bytes()),
        "{label} is not a UUID"
    );
    Ok(value.to_ascii_lowercase())
}

pub fn parse_version_plain(bytes: &[u8]) -> Result<ConfigurationVersion> {
    let tree = parse_row(bytes).context("configuration version")?;
    let [record] = tree
        .as_list()
        .context("configuration version is not a list")?
    else {
        bail!("configuration version must contain exactly one record")
    };
    let [format, reserved, payload] = record
        .as_list()
        .context("configuration version record is not a list")?
    else {
        bail!("configuration version record has an unknown shape")
    };
    let format =
        ConfigurationVersionFormat::parse(number::<u32>(format, "configuration version format")?)?;
    ensure!(
        number::<u32>(reserved, "configuration version reserved flag")? == 0,
        "unsupported configuration version reserved flag"
    );
    let [compatibility, count, features @ ..] = payload
        .as_list()
        .context("configuration version payload is not a list")?
    else {
        bail!("configuration version payload has an unknown shape")
    };
    let compatibility = number::<u32>(compatibility, "configuration compatibility")?;
    ensure!(compatibility > 0, "configuration compatibility is zero");
    ensure!(
        number::<usize>(count, "configuration feature count")? == features.len(),
        "configuration version feature count differs from its payload"
    );
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for feature in features {
        let [id] = feature
            .as_list()
            .context("configuration feature is not a list")?
        else {
            bail!("configuration feature has an unknown shape")
        };
        let id = uuid(id, "configuration feature")?;
        ensure!(seen.insert(id.clone()), "duplicate configuration feature");
        result.push(id);
    }
    Ok(ConfigurationVersion {
        format,
        compatibility,
        features: result,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigurationVersions {
    pub generation: String,
    pub entries: BTreeMap<String, String>,
}
impl ConfigurationVersions {
    /// Exact coverage for a complete ordinary initial map. Callers handling
    /// virtual nested entries or dynamic updates must classify those first.
    pub fn validate_exact_inventory(&self, names: &BTreeSet<String>) -> Result<()> {
        self.validate_inventory(names, &[])
    }

    /// Native initial maps may omit the three embedded service entries;
    /// writer-expanded maps may list them. Descriptor and body coverage stays
    /// exact, and listed optional names must still bind to physical rows.
    pub fn validate_initial_inventory(&self, names: &BTreeSet<String>) -> Result<()> {
        use crate::service_cache::configuration_rows;
        let embedded = [
            configuration_rows::ROOT,
            configuration_rows::VERSION,
            configuration_rows::VERSIONS,
        ];
        ensure!(
            embedded
                .iter()
                .all(|service| names.iter().any(|name| name.eq_ignore_ascii_case(service))),
            "initial inventory lacks required service rows"
        );
        self.validate_inventory(names, &embedded)
    }

    fn validate_inventory(&self, names: &BTreeSet<String>, optional: &[&str]) -> Result<()> {
        let listed = self.entries.keys().cloned().collect::<BTreeSet<_>>();
        let physical = names
            .iter()
            .map(|name| name.to_ascii_lowercase())
            .collect::<BTreeSet<_>>();
        let missing = physical
            .difference(&listed)
            .filter(|name| !optional.contains(&name.as_str()))
            .collect::<Vec<_>>();
        let unbound = listed.difference(&physical).collect::<Vec<_>>();
        ensure!(
            missing.is_empty() && unbound.is_empty(),
            "initial versions inventory differs: missing {missing:?}; unbound {unbound:?}"
        );
        Ok(())
    }
}

pub fn parse_versions_plain(bytes: &[u8]) -> Result<ConfigurationVersions> {
    let tree = parse_row(bytes).context("configuration versions")?;
    let (count, generation, pairs) = versions_layout(&tree)?;
    ensure!(
        count == pairs.len() / 2 + 1,
        "configuration versions pair count differs from its payload"
    );
    Ok(ConfigurationVersions {
        generation: uuid(generation, "configuration generation")?,
        entries: versions_entries(pairs)?,
    })
}

fn versions_layout(tree: &Brace) -> Result<(usize, &Brace, &[Brace])> {
    let [tag, count, header, generation, pairs @ ..] = tree
        .as_list()
        .context("configuration versions is not a list")?
    else {
        bail!("configuration versions has an unknown shape")
    };
    ensure!(
        number::<u32>(tag, "versions format")? == 1,
        "unsupported versions format"
    );
    ensure!(
        header.as_str() == Some(""),
        "configuration versions has no generation header"
    );
    ensure!(
        pairs.len().is_multiple_of(2),
        "configuration versions ends inside a pair"
    );
    Ok((number(count, "versions pair count")?, generation, pairs))
}

fn versions_entries(pairs: &[Brace]) -> Result<BTreeMap<String, String>> {
    let mut entries = BTreeMap::new();
    for pair in pairs.chunks_exact(2) {
        let [name, value] = pair else {
            unreachable!("exact pairs")
        };
        let name = name
            .as_str()
            .context("configuration versions name is not a string")?;
        ensure!(
            !name.is_empty(),
            "configuration versions contains a second generation header"
        );
        let value = uuid(value, "file generation")?;
        ensure!(
            entries.insert(name.to_ascii_lowercase(), value).is_none(),
            "configuration versions contains duplicate name {name}"
        );
    }
    Ok(entries)
}

struct CfVersionsLayout<'a> {
    generation: String,
    entries: BTreeMap<String, String>,
    pairs: &'a [Brace],
    unconsumed_count: usize,
    complete_inventory: bool,
}

fn read_cf_versions_layout<'a, 'b>(
    tree: &'a Brace,
    archive_names: impl IntoIterator<Item = &'b str>,
) -> Result<CfVersionsLayout<'a>> {
    use crate::service_cache::configuration_rows::{ROOT, VERSION, VERSIONS};
    const EMBEDDED: [&str; 3] = [ROOT, VERSION, VERSIONS];
    let (count, generation, pairs) = versions_layout(tree)?;
    let generation = uuid(generation, "configuration generation")?;
    let entries = versions_entries(pairs)?;
    let complete_count = pairs.len() / 2 + 1;
    let incomplete = count != complete_count;
    ensure!(
        !incomplete || (count > 0 && count.checked_add(2) == Some(complete_count)),
        "CF versions has an unclassified pair count"
    );
    let mut physical = BTreeSet::new();
    for name in archive_names {
        ensure!(
            physical.insert(name.to_ascii_lowercase()),
            "CF contains case-colliding row names"
        );
    }
    ensure!(
        !incomplete || EMBEDDED.iter().all(|name| !entries.contains_key(*name)),
        "incomplete CF versions requires omitted embedded service entries"
    );
    let complete_inventory = EMBEDDED.iter().all(|name| physical.contains(*name))
        && entries.keys().all(|name| physical.contains(name))
        && entries
            .keys()
            .map(String::as_str)
            .filter(|name| !EMBEDDED.contains(name))
            .eq(physical
                .iter()
                .map(String::as_str)
                .filter(|name| !EMBEDDED.contains(name)));
    ensure!(
        complete_inventory || !incomplete,
        "incomplete CF versions inventory differs from archived rows"
    );
    Ok(CfVersionsLayout {
        generation,
        entries,
        pairs,
        unconsumed_count: complete_count - count,
        complete_inventory,
    })
}

/// Read-only admission of the standard CF versions row, including native's
/// measured two-unexpanded-pair layout. The exact same structural checks used
/// by CF-to-database conversion apply; no replacement generation is fabricated.
/// Correctly counted maps need not list every physical data row (ordinary CFs
/// may also contain ancillary service records).
pub fn validate_cf_versions_plain<'a>(
    bytes: &[u8],
    archive_names: impl IntoIterator<Item = &'a str>,
) -> Result<()> {
    let tree = parse_row(bytes).context("CF versions")?;
    read_cf_versions_layout(&tree, archive_names)?;
    Ok(())
}

/// Native CF load converts a complete ordinary archive inventory into the
/// database's version map, preserving counted identities, defaulting absent
/// root/version identities to zero, and generating a fresh versions identity.
/// The measured unexpanded archive can declare two fewer pairs than its
/// serialized list; native load then assigns zero to those two trailing rows.
///
/// For a correctly counted but unclassified inventory, retain the archive map
/// for the existing apply validation (`None`). Other inconsistent counts and
/// malformed pairs are errors. Ordinary database parsing remains strict.
pub fn convert_cf_versions_for_database(
    bytes: &[u8],
    archive_names: &BTreeSet<String>,
    new_service_version: &str,
) -> Result<Option<Vec<u8>>> {
    use crate::{
        brace::{NIL_UUID, serialize_row},
        service_cache::configuration_rows::{ROOT, VERSION, VERSIONS},
    };
    let tree = parse_row(bytes).context("CF versions")?;
    let CfVersionsLayout {
        generation,
        mut entries,
        pairs,
        unconsumed_count,
        complete_inventory,
    } = read_cf_versions_layout(&tree, archive_names.iter().map(String::as_str))?;
    if !complete_inventory {
        return Ok(None);
    }
    // The archive's serialized order, not sorted map iteration, determines
    // which version identities native load has consumed at its count boundary.
    for pair in pairs.rchunks_exact(2).take(unconsumed_count) {
        let name = pair[0].as_str().context("validated CF versions name")?;
        *entries
            .get_mut(&name.to_ascii_lowercase())
            .context("validated CF versions entry")? = NIL_UUID.to_owned();
    }
    let new_service_version = uuid(
        &Brace::atom(new_service_version),
        "CF versions row generation",
    )?;
    ensure!(
        new_service_version != NIL_UUID
            && new_service_version != generation
            && entries.get(VERSIONS) != Some(&new_service_version),
        "CF versions row identity must be fresh"
    );
    entries
        .entry(ROOT.to_owned())
        .or_insert_with(|| NIL_UUID.to_owned());
    entries
        .entry(VERSION.to_owned())
        .or_insert_with(|| NIL_UUID.to_owned());
    entries.insert(VERSIONS.to_owned(), new_service_version);
    let mut fields = vec![
        Brace::num(1),
        Brace::atom(entries.len() + 1),
        Brace::str(""),
        Brace::atom(generation),
    ];
    for (name, value) in entries {
        fields.extend([Brace::str(name), Brace::atom(value)]);
    }
    Ok(Some(serialize_row(&Brace::list(fields))))
}

/// Inflate exactly one complete raw-DEFLATE stream. Truncated streams and
/// trailing bytes are refused; no arbitrary document-size limit is imposed.
pub fn inflate_complete_row(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut decoder = Decompress::new(false);
    let mut output = Vec::new();
    let mut buffer = [0; 8192];
    loop {
        let before_in = decoder.total_in();
        let before_out = decoder.total_out();
        let consumed = usize::try_from(before_in).context("compressed row offset overflow")?;
        let status = decoder
            .decompress(&bytes[consumed..], &mut buffer, FlushDecompress::None)
            .context("configuration service row is not raw DEFLATE")?;
        let produced = usize::try_from(decoder.total_out() - before_out)
            .context("decompressed row length overflow")?;
        output.extend_from_slice(&buffer[..produced]);
        if status == Status::StreamEnd {
            ensure!(
                decoder.total_in() == bytes.len() as u64,
                "configuration service row has trailing compressed bytes"
            );
            return Ok(output);
        }
        ensure!(
            decoder.total_in() > before_in || decoder.total_out() > before_out,
            "configuration service row is a truncated DEFLATE stream"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::names::deflate;
    const ID: &str = "11111111-1111-4111-8111-111111111111";
    #[test]
    fn only_exact_prepublication_copies_with_a_prepared_generation_are_projected() {
        let staged = BTreeMap::from([
            ("root".to_owned(), b"root".to_vec()),
            ("versions".to_owned(), b"versions".to_vec()),
        ]);
        let mut active = BTreeMap::from([
            ("active".to_owned(), b"old".to_vec()),
            ("root.new".to_owned(), b"root".to_vec()),
            ("versions.new".to_owned(), b"versions".to_vec()),
        ]);
        assert_eq!(
            prepublication_clone_names(&active, &staged).unwrap(),
            BTreeSet::from(["root.new".to_owned(), "versions.new".to_owned()])
        );
        active.insert("root.new".to_owned(), b"wrong".to_vec());
        assert!(prepublication_clone_names(&active, &staged).is_err());
        active.insert("root.new".to_owned(), b"root".to_vec());
        let mut incomplete = staged.clone();
        incomplete.remove("root");
        assert!(prepublication_clone_names(&active, &incomplete).is_err());
        active.remove("versions.new");
        incomplete = staged;
        incomplete.remove("versions");
        assert!(prepublication_clone_names(&active, &incomplete).is_err());
        active.remove("root.new");
        assert!(
            prepublication_clone_names(&active, &incomplete)
                .unwrap()
                .is_empty()
        );
    }
    #[test]
    fn root_envelope_is_complete_and_keeps_its_signature_field() {
        let row = format!("{{2,{ID},}}");
        let parsed = parse_root_plain(row.as_bytes()).unwrap();
        assert_eq!(parsed.configuration_uuid, ID);
        assert_eq!(parsed.signature, Brace::atom(""));
        let opaque = format!("{{2,{ID},{{1,opaque}}}}");
        assert_eq!(
            parse_root_plain(opaque.as_bytes()).unwrap().signature,
            Brace::List(vec![Brace::num(1), Brace::atom("opaque")])
        );
        for bad in [
            format!("{{999,{ID},}}"),
            format!("{{2,{ID}}}"),
            format!("{{2,{ID},,extra}}"),
            "{2,bad,}".into(),
        ] {
            assert!(parse_root_plain(bad.as_bytes()).is_err());
        }
    }
    #[test]
    fn strict_version_shape_and_features() {
        assert_eq!(
            parse_version_plain(b"{{216,0,{80327,0}}}").unwrap().format,
            ConfigurationVersionFormat::V216
        );
        let valid = format!("{{{{217,0,{{80501,1,{{{ID}}}}}}}}}");
        assert_eq!(
            parse_version_plain(valid.as_bytes()).unwrap().features,
            [ID]
        );
        for bad in [
            "*",
            "{216,0,{80327,0}}",
            "{{999,0,{80327,0}}}",
            "{{216,1,{80327,0}}}",
            "{{216,0,{0,0}}}",
            "{{216,0,{80327,1}}}",
            "{{216,0,{80327,0,{bad}}}}",
            "{{216,0,{80327,1,{bad}}}}",
            "{{216,0,{80327,0}}}junk",
        ] {
            assert!(parse_version_plain(bad.as_bytes()).is_err(), "{bad}");
        }
        let duplicate = format!("{{{{217,0,{{80501,2,{{{ID}}},{{{ID}}}}}}}}}");
        assert!(parse_version_plain(duplicate.as_bytes()).is_err());
    }
    #[test]
    fn complete_version_inventory_rejects_count_duplicates_and_uuid_errors() {
        let row = format!(r#"{{1,2,"",{ID},"root",{ID}}}"#);
        let parsed = parse_versions_plain(row.as_bytes()).unwrap();
        assert!(
            parsed
                .validate_exact_inventory(&BTreeSet::from(["ROOT".into()]))
                .is_ok()
        );
        assert!(
            parsed
                .validate_exact_inventory(&BTreeSet::from(["version".into()]))
                .is_err()
        );
        for bad in [
            format!(r#"{{1,1,"",{ID},"root",{ID}}}"#),
            format!(r#"{{1,3,"",{ID},"root",{ID}}}"#),
            format!(r#"{{1,3,"",{ID},"root",{ID},"ROOT",{ID}}}"#),
            format!(r#"{{1,2,"",{ID},"root",bad}}"#),
            format!(r#"{{1,2,"",bad,"root",{ID}}}"#),
            format!(r#"{{2,2,"",{ID},"root",{ID}}}"#),
            format!(r#"{{1,2,"x",{ID},"root",{ID}}}"#),
            format!(r#"{{1,3,"",{ID},"",{ID}}}"#),
            format!(r#"{{1,2,"",{ID},"root"}}"#),
        ] {
            assert!(parse_versions_plain(bad.as_bytes()).is_err(), "{bad}");
        }
    }

    #[test]
    fn native_readback_counter_truncation_cannot_be_admitted_as_another_dialect() {
        // Native27 count16 with16 file pairs exports all files but truncates
        // ConfigDumpInfo to15 entries; count99 fails. The generation is counted.
        let names = (0..16)
            .map(|index| format!("item-{index:02}"))
            .collect::<Vec<_>>();
        let pairs = names
            .iter()
            .map(|name| format!(",\"{name}\",{ID}"))
            .collect::<String>();
        let valid = format!("{{1,17,\"\",{ID}{pairs}}}");
        let parsed = parse_versions_plain(valid.as_bytes()).unwrap();
        assert_eq!(parsed.entries.len(), 16);
        parsed
            .validate_exact_inventory(&names.into_iter().collect())
            .unwrap();
        for count in [16, 99] {
            let bad = format!("{{1,{count},\"\",{ID}{pairs}}}");
            assert!(
                parse_versions_plain(bad.as_bytes())
                    .unwrap_err()
                    .to_string()
                    .contains("pair count differs")
            );
        }
    }

    #[test]
    fn incomplete_archive_versions_conversion_requires_complete_exact_inventory() {
        use crate::brace::NIL_UUID;
        const FRESH: &str = "22222222-2222-4222-8222-222222222222";
        let names = ["root", "version", "versions", "a", "b", "c"]
            .into_iter()
            .map(str::to_owned)
            .collect::<BTreeSet<_>>();
        // The input order is intentional: native consumes c first even
        // though the published map sorts a first.
        let row = |count| format!("{{1,{count},\"\",{ID},\"c\",{ID},\"a\",{ID},\"b\",{ID}}}");
        assert!(parse_versions_plain(row(2).as_bytes()).is_err());
        let plain = convert_cf_versions_for_database(row(2).as_bytes(), &names, FRESH)
            .unwrap()
            .unwrap();
        let parsed = parse_versions_plain(&plain).unwrap();
        parsed.validate_exact_inventory(&names).unwrap();
        assert_eq!(parsed.generation, ID);
        assert_eq!(
            parsed.entries,
            BTreeMap::from([
                ("a".into(), NIL_UUID.into()),
                ("b".into(), NIL_UUID.into()),
                ("c".into(), ID.into()),
                ("root".into(), NIL_UUID.into()),
                ("version".into(), NIL_UUID.into()),
                ("versions".into(), FRESH.into()),
            ])
        );
        // Both File and PostgreSQL native loads also expand a complete
        // correctly counted archive when all embedded entries are omitted.
        let complete = convert_cf_versions_for_database(row(4).as_bytes(), &names, FRESH)
            .unwrap()
            .expect("native load must expand the complete archive");
        let complete = parse_versions_plain(&complete).unwrap();
        complete.validate_exact_inventory(&names).unwrap();
        assert_eq!(complete.entries["a"], ID);
        assert_eq!(complete.entries["b"], ID);
        assert_eq!(complete.entries["c"], ID);
        assert_eq!(complete.entries["root"], NIL_UUID);
        assert_eq!(complete.entries["version"], NIL_UUID);
        assert_eq!(complete.entries["versions"], FRESH);
        // Native live load of a base-free compiled CF retains the two
        // existing embedded versions and regenerates its versions identity.
        const OLD_VERSIONS: &str = "33333333-3333-4333-8333-333333333333";
        let expanded = format!(
            "{{1,7,\"\",{ID},\"c\",{ID},\"a\",{ID},\"b\",{ID},\"root\",{ID},\"version\",{OLD_VERSIONS},\"versions\",{OLD_VERSIONS}}}"
        );
        let expanded_plain = convert_cf_versions_for_database(expanded.as_bytes(), &names, FRESH)
            .unwrap()
            .unwrap();
        let expanded_map = parse_versions_plain(&expanded_plain).unwrap();
        expanded_map.validate_exact_inventory(&names).unwrap();
        assert_eq!(expanded_map.entries["root"], ID);
        assert_eq!(expanded_map.entries["version"], OLD_VERSIONS);
        assert_eq!(expanded_map.entries["versions"], FRESH);
        assert!(
            convert_cf_versions_for_database(expanded.as_bytes(), &names, OLD_VERSIONS).is_err()
        );
        // The ordinary fixed-shape conversion does not interpret other
        // correctly counted maps, which keep their previous validation.
        let unclassified = names.iter().cloned().chain(["extra".into()]).collect();
        assert!(
            convert_cf_versions_for_database(row(4).as_bytes(), &unclassified, FRESH)
                .unwrap()
                .is_none()
        );
        for good in [row(2), row(4)] {
            validate_cf_versions_plain(good.as_bytes(), names.iter().map(String::as_str)).unwrap();
        }
        validate_cf_versions_plain(row(4).as_bytes(), unclassified.iter().map(String::as_str))
            .unwrap();
        for bad in [
            row(0),
            row(1),
            row(3),
            row(5),
            row(usize::MAX),
            row(2).replace("\"b\"", "\"B\"").replace("\"a\"", "\"b\""),
            row(2).replace("\"b\"", "\"root\""),
            row(2).replace(&format!("\"b\",{ID}"), "\"b\",bad"),
        ] {
            assert!(
                convert_cf_versions_for_database(bad.as_bytes(), &names, FRESH).is_err(),
                "{bad}"
            );
            assert!(
                validate_cf_versions_plain(bad.as_bytes(), names.iter().map(String::as_str))
                    .is_err(),
                "{bad}"
            );
        }
        for altered in [
            names.iter().filter(|name| *name != "b").cloned().collect(),
            names
                .iter()
                .filter(|name| *name != "root")
                .cloned()
                .collect(),
            names.iter().cloned().chain(["d".into()]).collect(),
            names.iter().cloned().chain(["B".into()]).collect(),
        ] {
            assert!(convert_cf_versions_for_database(row(2).as_bytes(), &altered, FRESH).is_err());
            assert!(
                validate_cf_versions_plain(row(2).as_bytes(), altered.iter().map(String::as_str))
                    .is_err()
            );
        }
        for invalid_version in [NIL_UUID, ID, "invalid"] {
            assert!(
                convert_cf_versions_for_database(row(2).as_bytes(), &names, invalid_version)
                    .is_err()
            );
        }
    }
    #[test]
    fn native_initial_maps_omit_only_embedded_service_versions() {
        let row = format!(r#"{{1,2,"",{ID},"body",{ID}}}"#);
        let parsed = parse_versions_plain(row.as_bytes()).unwrap();
        let names = BTreeSet::from([
            "root".into(),
            "version".into(),
            "versions".into(),
            "body".into(),
        ]);
        assert!(parsed.validate_initial_inventory(&names).is_ok());
        assert!(parsed.validate_exact_inventory(&names).is_err());
        let mut missing_body = names.clone();
        missing_body.insert("missing-body".into());
        assert!(parsed.validate_initial_inventory(&missing_body).is_err());
        let mut unbound_body = names.clone();
        unbound_body.remove("body");
        assert!(parsed.validate_initial_inventory(&unbound_body).is_err());
        let mut missing_service = names;
        missing_service.remove("root");
        assert!(parsed.validate_initial_inventory(&missing_service).is_err());
    }
    #[test]
    fn complete_deflate_framing_and_large_payload() {
        let plain = vec![42; 100_000];
        let compressed = deflate(&plain).unwrap();
        assert_eq!(inflate_complete_row(&compressed).unwrap(), plain);
        for length in 0..compressed.len() {
            assert!(
                inflate_complete_row(&compressed[..length]).is_err(),
                "accepted truncated {length}"
            );
        }
        let mut trailing = compressed;
        trailing.push(42);
        assert!(inflate_complete_row(&trailing).is_err());
        assert!(inflate_complete_row(&[42]).is_err());
    }
}
