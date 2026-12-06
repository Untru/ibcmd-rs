//! Checked native configuration `version` and ordinary `versions` models.
//!
//! These are configuration-service protocols, not metadata-object slot offsets.
//! The version formats come from the existing metadata-model service writer;
//! readers and that writer share the format identity. A versions map may be
//! checked against a complete initial physical inventory by its caller; this
//! is not an assumption about incremental/dynamic or nested metadata maps.

use crate::brace::{Brace, parse_row, parse_row_strict};
use anyhow::{Context, Result, bail, ensure};
use flate2::{Decompress, FlushDecompress, Status};
use std::collections::{BTreeMap, BTreeSet};

/// Native configuration root-v2 envelope. Its supplier signature is opaque
/// data in a known field; readers retain it rather than interpreting or forging it.
pub const CONFIGURATION_ROOT_FORMAT: u32 = 2;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigurationRoot {
    pub configuration_uuid: String,
    pub signature: Brace,
}
impl ConfigurationRoot {
    /// Only the measured unsigned root envelope is in the ordinary first
    /// publication scope. The signature field is never regenerated.
    pub fn is_unsigned(&self) -> bool {
        self.signature.as_atom().is_some_and(str::is_empty)
    }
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
    let tree = parse_row_strict(bytes).context("configuration version")?;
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
    parse_versions_with_count_contract(bytes, VersionsCountContract::Exact)
}

/// Read every complete pair in an ordinary native database Config/ConfigSave
/// versions row. Native imports and applied generations can declare a counted
/// prefix instead of the full pair count (measured in #390, `25fa4b0e7`;
/// see the native database origin in the existing export manifest reader).
/// The first pair remains the counted generation header. Measured lagged
/// maps omit embedded service pairs; the database export reader treats the
/// count as a prefix independently of embedded names. Retain those names too
/// when present, so the caller checks them against the physical service rows.
///
/// The caller must bind *all* returned entries and mandatory service/owner
/// rows to its complete held physical inventory before using the result for
/// a database write. This is not admission of dynamic or interrupted state.
/// Own generated maps still use [`parse_versions_plain`] with exact counts.
pub fn parse_native_database_versions_plain(bytes: &[u8]) -> Result<ConfigurationVersions> {
    parse_versions_with_count_contract(bytes, VersionsCountContract::NativeDatabase)
}

#[derive(Clone, Copy)]
enum VersionsCountContract {
    Exact,
    NativeDatabase,
}

fn parse_versions_with_count_contract(
    bytes: &[u8],
    contract: VersionsCountContract,
) -> Result<ConfigurationVersions> {
    let tree = parse_row_strict(bytes).context("configuration versions")?;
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
    let declared_count = number::<usize>(count, "versions pair count")?;
    let actual_count = pairs.len() / 2 + 1;
    match contract {
        VersionsCountContract::Exact => ensure!(
            declared_count == actual_count,
            "configuration versions pair count differs from its payload"
        ),
        VersionsCountContract::NativeDatabase => ensure!(
            (1..=actual_count).contains(&declared_count),
            "native database versions count does not cover a complete generation prefix"
        ),
    }
    let generation = uuid(generation, "configuration generation")?;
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
        let normalized_name = match contract {
            VersionsCountContract::Exact => name.to_ascii_lowercase(),
            VersionsCountContract::NativeDatabase => name.to_lowercase(),
        };
        ensure!(
            entries.insert(normalized_name, value).is_none(),
            "configuration versions contains duplicate name {name}"
        );
    }
    Ok(ConfigurationVersions {
        generation,
        entries,
    })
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
    fn native_counted_prefix_keeps_all_pairs_and_exact_contract_stays_exact() {
        let exact = format!(r#"{{1,3,"",{ID},"root",{ID},"body",{ID}}}"#);
        assert_eq!(
            parse_versions_plain(exact.as_bytes()).unwrap(),
            parse_native_database_versions_plain(exact.as_bytes()).unwrap()
        );
        let lagged_with_service = format!(r#"{{1,1,"",{ID},"root",{ID},"body",{ID}}}"#);
        assert!(parse_versions_plain(lagged_with_service.as_bytes()).is_err());
        assert_eq!(
            parse_native_database_versions_plain(lagged_with_service.as_bytes()).unwrap(),
            parse_versions_plain(exact.as_bytes()).unwrap()
        );
        let exact_native = format!(r#"{{1,3,"",{ID},"body",{ID},"tail",{ID}}}"#);
        let expected = parse_versions_plain(exact_native.as_bytes()).unwrap();
        for count in [1, 2] {
            let lagged = format!(r#"{{1,{count},"",{ID},"body",{ID},"tail",{ID}}}"#);
            assert!(parse_versions_plain(lagged.as_bytes()).is_err());
            assert_eq!(
                parse_native_database_versions_plain(lagged.as_bytes()).unwrap(),
                expected
            );
        }
        for bad in [
            format!(r#"{{1,0,"",{ID},"body",{ID}}}"#),
            format!(r#"{{1,3,"",{ID},"body",{ID}}}"#),
            format!(r#"{{1,1,"",{ID},"body"}}"#),
            format!(r#"{{1,1,"",{ID},"body",bad}}"#),
            format!(r#"{{1,1,"",{ID},"body",{ID},"BODY",{ID}}}"#),
            format!(r#"{{1,1,"",{ID},"body",{ID}}} extra"#),
            format!(r#"{{1,1,"",{ID},"body",{ID},}}"#),
            format!(r#"{{1,1,"",{ID},"body",{ID}"#),
            format!(r#"{{1,1,"",{ID},"body",{ID},"",{ID}}}"#),
        ] {
            assert!(
                parse_native_database_versions_plain(bad.as_bytes()).is_err(),
                "accepted {bad}"
            );
        }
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
