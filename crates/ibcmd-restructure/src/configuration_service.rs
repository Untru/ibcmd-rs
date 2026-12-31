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
use ibcmd_format_schema::ProfileId;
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
    let (format, identity, signature) = match fields.as_slice() {
        [format, identity] => (*format, *identity, ""),
        [format, identity, signature] => (*format, *identity, *signature),
        _ => bail!("configuration root has an unknown shape"),
    };
    ensure!(
        number::<u32>(&Brace::atom(format), "configuration root format")?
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
        configuration_uuid: uuid(&Brace::atom(identity), "root configuration identity")?,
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

/// Compatibility of a configuration on a current platform. This is not a
/// platform profile. Native ibcmd 8.5.4.2145 (#1649, modes-854.md) measured
/// all 27 8.3 modes, unlisted 8.3.28-30 and 8.4.1, and the 80502/80503
/// boundary. 80505 was imported but could not be applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompatibilityMode(u32);

impl CompatibilityMode {
    pub const ORDINARY_ONLY: Self = Self(1);
    pub const PLATFORM_854: Self = Self(80504);
    pub const OBJECT_FEATURE: &str = "3b294bed-fed0-4338-ba85-4a9e4d03f4ed";

    // XML exceptions and the release exported for each. Version8_2_14
    // and Version8_3_8 also pack by the ordinary rule.
    const EXCEPTIONS: [(&'static str, Self, (u32, u32)); 4] = [
        ("Version8_1", Self::ORDINARY_ONLY, (1, 0)),
        ("Version8_2_13", Self(2), (2, 13)),
        ("Version8_2_16", Self(80214), (2, 16)),
        ("DontUse", Self(80308), (3, 8)),
    ];

    pub fn from_xml(name: &str) -> Option<Self> {
        Self::from_xml_for(name, ProfileId::V8_5_4)
    }

    pub fn from_xml_for(name: &str, profile: ProfileId) -> Option<Self> {
        if let Some(&(_, mode, (minor, _))) = Self::EXCEPTIONS.iter().find(|entry| entry.0 == name)
            && (minor != 2 || profile == ProfileId::V8_5_4)
        {
            return Some(mode);
        }
        let (minor, patch) = name.strip_prefix("Version8_")?.split_once('_')?;
        let part = |text: &str| {
            if text.len() > 2 || !text.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            text.parse::<u32>().ok()
        };
        let value = 80000 + part(minor)? * 100 + part(patch)?;
        if profile == ProfileId::V8_5_4 {
            Self::from_packed(value).ok()
        } else {
            Self::from_stored(value).ok()
        }
    }

    /// Profile-independent descriptor and archive inspection.
    pub fn from_stored(value: u32) -> Result<Self> {
        if (80000..=89999).contains(&value) {
            Ok(Self(value))
        } else {
            Self::from_packed(value)
        }
    }

    pub fn stored_xml_name(value: u32, profile: ProfileId) -> Result<String> {
        if profile == ProfileId::V8_5_4 {
            return Self::from_packed(value).map(Self::xml_name);
        }
        // 8.3.27 and 8.5.1 retain ordinary release numbers for 8.2.
        if value == Self::ORDINARY_ONLY.packed() {
            return Ok(Self::ORDINARY_ONLY.xml_name());
        }
        ensure!(
            (80000..=89999).contains(&value),
            "unsupported packed compatibility mode {value} for {profile:?}"
        );
        Ok(format!("Version8_{}_{}", value / 100 % 100, value % 100))
    }

    pub fn from_packed(value: u32) -> Result<Self> {
        // The two three-part exceptional releases cannot also occur as
        // ordinary numeric encodings. The two-part sentinel has no patch.
        let exceptional = Self::EXCEPTIONS
            .iter()
            .any(|entry| entry.1.packed() == value);
        let reserved = Self::EXCEPTIONS.iter().any(|&(_, mode, (minor, patch))| {
            mode != Self::ORDINARY_ONLY && value == 80000 + minor * 100 + patch
        });
        ensure!(
            exceptional || ((80000..=89999).contains(&value) && !reserved),
            "unsupported packed compatibility mode {value}"
        );
        Ok(Self(value))
    }

    pub const fn packed(self) -> u32 {
        self.0
    }

    pub fn components(self) -> (u32, u32, u32) {
        let (minor, patch) = Self::EXCEPTIONS
            .iter()
            .find(|entry| entry.1 == self)
            .map_or((self.0 / 100 % 100, self.0 % 100), |entry| entry.2);
        (8, minor, patch)
    }

    pub fn xml_name(self) -> String {
        if self == Self::ORDINARY_ONLY {
            return "Version8_1".into();
        }
        let (_, minor, patch) = self.components();
        format!("Version8_{minor}_{patch}")
    }

    pub fn uses_objects(self) -> bool {
        self.0 >= 80503
    }

    pub fn is_future(self) -> bool {
        self.0 > Self::PLATFORM_854.0
    }

    /// The separate 7-create-load capture in #1649 has a CF at 8.3.27
    /// and a marker at the empty template's mode. The XML measurements
    /// do not establish which marker a different initial CF load creates.
    pub fn initial_cf_marker(self) -> Option<Self> {
        (self.0 == 80327).then_some(Self::PLATFORM_854)
    }

    /// Only these 8.5.4 transitions have a measured classic schema.
    /// Format 216 alone is insufficient: DontUse drops 21 service tables.
    pub fn can_apply_classic(self) -> bool {
        matches!(self.0, 80327 | 80501)
    }

    pub fn file_format(self) -> ConfigurationVersionFormat {
        self.file_layout(false).0
    }

    /// The 8.5.1 archive writer uses 217 even without palette features.
    pub fn archive_format(self) -> ConfigurationVersionFormat {
        if self.0 == 80501 {
            ConfigurationVersionFormat::V217
        } else {
            self.file_format()
        }
    }

    fn version_bytes(self, format: ConfigurationVersionFormat, features: &[&str]) -> Vec<u8> {
        use crate::brace::serialize_row;
        use crate::brace_list;

        let mut record = vec![
            Brace::num(i64::from(self.0)),
            Brace::num(features.len() as i64),
        ];
        record.extend(features.iter().map(|uuid| brace_list![Brace::uuid(uuid)]));
        serialize_row(&brace_list![brace_list![
            Brace::num(i64::from(format.code())),
            Brace::num(0),
            Brace::list(record),
        ]])
    }

    pub fn archive_version(self, features: &[&str]) -> Result<Vec<u8>> {
        let format = self.archive_format();
        ensure!(
            (format != ConfigurationVersionFormat::V216 || features.is_empty())
                && self.uses_objects() == features.contains(&Self::OBJECT_FEATURE),
            "unsupported archive features for compatibility {}",
            self.0
        );
        Ok(self.version_bytes(format, features))
    }

    fn file_layout(
        self,
        object_marker: bool,
    ) -> (ConfigurationVersionFormat, &'static [&'static str]) {
        if object_marker || self.uses_objects() {
            (ConfigurationVersionFormat::V217, &[Self::OBJECT_FEATURE])
        } else {
            (ConfigurationVersionFormat::V216, &[])
        }
    }

    /// The configuration blob and classic table row follow the mode.
    /// The separate object-store CONFIGSAVE marker always carries the feature.
    pub fn file_version(self, object_marker: bool) -> Vec<u8> {
        let (format, features) = self.file_layout(object_marker);
        self.version_bytes(format, features)
    }
}

impl ConfigurationVersion {
    fn validate_features(&self, platform: &ibcmd_platform::Platform) -> Result<()> {
        for feature in &self.features {
            ensure!(
                platform
                    .features()
                    .iter()
                    .any(|known| known.uuid().eq_ignore_ascii_case(feature)),
                "configuration version has an unknown platform feature {feature}"
            );
        }
        Ok(())
    }

    /// Shared by the archive checker and the 8.5.4 configuration blobs.
    pub fn validate_layout(&self, platform: &ibcmd_platform::Platform) -> Result<()> {
        self.validate_features(platform)?;
        let compatibility = self.compatibility;
        let mode = if platform.xml_format() == ibcmd_platform::XmlFormat::V2_22 {
            CompatibilityMode::from_packed(compatibility)?
        } else {
            CompatibilityMode::from_stored(compatibility)?
        };
        ensure!(
            self.format == mode.archive_format()
                || (self.format == mode.file_format() && self.features.is_empty()),
            "configuration version format differs from its compatibility {compatibility}"
        );
        ensure!(
            mode.uses_objects()
                == self
                    .features
                    .iter()
                    .any(|id| id == CompatibilityMode::OBJECT_FEATURE),
            "configuration object feature differs from compatibility {compatibility}"
        );
        Ok(())
    }

    /// A storage selector can predate both heads. Check its registry
    /// independently of the applied mode and the marker layout.
    pub fn validate_file_features(&self) -> Result<()> {
        self.validate_features(&ibcmd_platform::for_xml_format(
            ibcmd_platform::XmlFormat::V2_22,
        )?)
    }

    pub fn file_mode(&self, object_marker: bool) -> Result<CompatibilityMode> {
        let mode = CompatibilityMode::from_packed(self.compatibility)?;
        ensure!(
            self.compatibility <= 80505,
            "unmeasured file import mode {} on 8.5.4",
            self.compatibility
        );
        let platform = ibcmd_platform::for_xml_format(ibcmd_platform::XmlFormat::V2_22)?;
        if object_marker {
            self.validate_features(&platform)?;
            let (format, features) = mode.file_layout(true);
            ensure!(
                self.format == format
                    && self
                        .features
                        .iter()
                        .map(String::as_str)
                        .eq(features.iter().copied()),
                "unsupported marker format {} or features for mode {}",
                self.format.code(),
                self.compatibility
            );
        } else {
            self.validate_layout(&platform)?;
        }
        Ok(mode)
    }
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
    let (count, raw_pairs) = versions_layout(&tree)?;
    let actual_count = raw_pairs.len() / 2;
    match contract {
        VersionsCountContract::Exact => ensure!(
            count == actual_count,
            "configuration versions pair count differs from its payload"
        ),
        VersionsCountContract::NativeDatabase => ensure!(
            (1..=actual_count).contains(&count),
            "native database versions count does not cover a complete generation prefix"
        ),
    }
    let (generation, entries) =
        versions_entries_checked(raw_pairs, count, contract, &mut || Ok(()))?;
    Ok(ConfigurationVersions {
        generation,
        entries,
    })
}

fn versions_layout(tree: &Brace) -> Result<(usize, &[Brace])> {
    let [tag, count, raw_pairs @ ..] = tree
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
        raw_pairs.len() >= 2,
        "configuration versions has an unknown shape"
    );
    ensure!(
        raw_pairs.len().is_multiple_of(2),
        "configuration versions ends inside a pair"
    );
    Ok((number(count, "versions pair count")?, raw_pairs))
}

fn versions_entries_checked(
    raw_pairs: &[Brace],
    counted_pairs: usize,
    contract: VersionsCountContract,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<(String, BTreeMap<String, String>)> {
    let mut generation = None;
    let mut entries = BTreeMap::new();
    for (pair_index, pair) in raw_pairs.chunks_exact(2).enumerate() {
        check()?;
        let [name, value] = pair else {
            unreachable!("exact pairs")
        };
        let name = name
            .as_str()
            .context("configuration versions name is not a string")?;
        if name.is_empty() {
            ensure!(
                pair_index < counted_pairs,
                "configuration versions generation header is outside the counted prefix"
            );
            ensure!(
                generation.is_none(),
                "configuration versions contains a second generation header"
            );
            generation = Some(uuid(value, "configuration generation")?);
            continue;
        }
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
    let generation = generation.context("configuration versions has no generation header")?;
    Ok((generation, entries))
}

/// Four frozen native archives have a counted prefix ending at the owner
/// of a single trailing body. These are ordered non-service inventories
/// consisting solely of descriptors and their adjacent primary bodies.
fn single_uncounted_body(
    raw_pairs: &[Brace],
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<bool> {
    use crate::brace::NIL_UUID;

    let mut pairs = raw_pairs.chunks_exact(2);
    let Some([name, generation]) = pairs.next() else {
        return Ok(false);
    };
    if name.as_str() != Some("") {
        return Ok(false);
    }
    let mut versions = BTreeSet::from([uuid(generation, "configuration generation")?]);
    let mut previous = "";
    let mut is_body = false;
    for pair in pairs {
        check()?;
        let [key, value] = pair else {
            unreachable!("exact pairs")
        };
        let key = key.as_str().context("validated CF inventory name")?;
        if key <= previous || key.bytes().any(|byte| byte.is_ascii_uppercase()) {
            return Ok(false);
        }
        is_body = if let Some(owner) = key.strip_suffix(".0") {
            if owner.is_empty() || owner != previous || is_body {
                return Ok(false);
            }
            true
        } else {
            if !ibcmd_1c_text::is_uuid_like_ascii(key.as_bytes()) || key == NIL_UUID {
                return Ok(false);
            }
            false
        };
        let identity = uuid(value, "file generation")?;
        if identity == NIL_UUID || !versions.insert(identity) {
            return Ok(false);
        }
        previous = key;
    }
    Ok(is_body)
}

/// Convert only the measured complete ordinary archive inventory to the
/// database's version map. Correctly counted native/own envelopes may include
/// embedded service versions; counted-prefix archives may not. Preserve
/// counted identities, supply the measured zero identities and regenerate
/// only the versions-row identity. Own generated map parsing remains exact.
pub fn convert_cf_versions_for_database(
    bytes: &[u8],
    archive_names: &BTreeSet<String>,
    new_service_version: &str,
) -> Result<Vec<u8>> {
    convert_cf_versions_for_database_with_check(
        bytes,
        archive_names,
        new_service_version,
        &mut || Ok(()),
    )
}

pub fn convert_cf_versions_for_database_with_check(
    bytes: &[u8],
    archive_names: &BTreeSet<String>,
    new_service_version: &str,
    check: &mut dyn FnMut() -> Result<()>,
) -> Result<Vec<u8>> {
    use crate::{
        brace::{NIL_UUID, serialize_row_checked},
        service_cache::configuration_rows::{ROOT, VERSION, VERSIONS},
    };
    const EMBEDDED: [&str; 3] = [ROOT, VERSION, VERSIONS];
    check()?;
    let tree = parse_row_strict(bytes).context("CF versions")?;
    let (count, raw_pairs) = versions_layout(&tree)?;
    let (generation, entries) =
        versions_entries_checked(raw_pairs, count, VersionsCountContract::Exact, check)?;
    let mut map = ConfigurationVersions {
        generation,
        entries,
    };
    ensure!(
        map.generation != NIL_UUID,
        "CF versions generation identity is nil"
    );
    let complete_count = raw_pairs.len() / 2;
    let incomplete = count != complete_count;
    ensure!(
        !incomplete
            || (count > 0 && count.checked_add(2) == Some(complete_count))
            || (count.checked_add(1) == Some(complete_count)
                && single_uncounted_body(raw_pairs, check)?),
        "CF versions has an unclassified pair count"
    );
    ensure!(
        !incomplete || EMBEDDED.iter().all(|name| !map.entries.contains_key(*name)),
        "incomplete CF versions requires omitted embedded service entries"
    );
    // Reuse the exact initial inventory rule: only the three measured
    // service entries may be absent, and listed entries must bind to rows.
    map.validate_initial_inventory(archive_names)
        .context("CF versions inventory differs from archived rows")?;
    let mut physical = BTreeMap::new();
    for name in archive_names {
        check()?;
        ensure!(
            physical
                .insert(name.to_ascii_lowercase(), name.as_str())
                .is_none(),
            "CF contains case-colliding row names"
        );
    }
    let new_service_version = uuid(
        &Brace::atom(new_service_version),
        "CF versions row identity",
    )?;
    ensure!(
        new_service_version != NIL_UUID
            && new_service_version != map.generation
            && map.entries.values().all(|old| old != &new_service_version),
        "CF versions row identity must be fresh"
    );
    // The archive's serialized order, not sorted map order, determines the
    // uncounted identities at the end of a native archive prefix.
    for pair in raw_pairs.rchunks_exact(2).take(complete_count - count) {
        check()?;
        let name = pair[0].as_str().context("validated CF versions entry")?;
        ensure!(
            !name.is_empty(),
            "CF versions generation header falls inside the uncounted trailing suffix"
        );
        *map.entries
            .get_mut(&name.to_ascii_lowercase())
            .context("validated CF versions name")? = NIL_UUID.to_owned();
    }
    map.entries
        .entry(ROOT.to_owned())
        .or_insert_with(|| NIL_UUID.to_owned());
    map.entries
        .entry(VERSION.to_owned())
        .or_insert_with(|| NIL_UUID.to_owned());
    map.entries.insert(VERSIONS.to_owned(), new_service_version);
    map.validate_exact_inventory(archive_names)?;
    let pair_count = map
        .entries
        .len()
        .checked_add(1)
        .context("CF versions count overflow")?;
    let field_count = pair_count
        .checked_mul(2)
        .and_then(|n| n.checked_add(2))
        .context("CF versions field count overflow")?;
    let mut fields = Vec::new();
    fields
        .try_reserve_exact(field_count)
        .context("allocate CF versions fields")?;
    fields.extend([
        Brace::num(1),
        Brace::atom(pair_count),
        Brace::str(""),
        Brace::atom(map.generation),
    ]);
    for (name, value) in map.entries {
        check()?;
        // Preserve the exact physical spelling so the shared case-sensitive
        // exporter and database row inventory observe the same names.
        fields.extend([
            Brace::str(*physical.get(&name).context("validated CF physical row")?),
            Brace::atom(value),
        ]);
    }
    serialize_row_checked(&Brace::list(fields), check)
}

/// Inflate exactly one complete raw-DEFLATE stream. Truncated streams and
/// trailing bytes are refused; no arbitrary document-size limit is imposed.
pub fn inflate_complete_row(bytes: &[u8]) -> Result<Vec<u8>> {
    inflate_complete_row_bounded(bytes, usize::MAX)
}

/// Decode a retained row up to the size of its independently planned payload.
/// The stream must still terminate exactly at the stored compressed extent.
pub fn inflate_complete_row_bounded(bytes: &[u8], planned_len: usize) -> Result<Vec<u8>> {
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
        ensure!(
            produced <= planned_len.saturating_sub(output.len()),
            "configuration service row exceeds its planned length"
        );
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
    fn file_modes_match_native_854_rows() {
        for (name, expected, exported) in [
            ("Version8_1", 1, "Version8_1"),
            ("Version8_2_13", 2, "Version8_2_13"),
            ("Version8_2_14", 80214, "Version8_2_16"),
            ("Version8_2_16", 80214, "Version8_2_16"),
            ("DontUse", 80308, "Version8_3_8"),
            ("Version8_3_24", 80324, "Version8_3_24"),
            ("Version8_3_27", 80327, "Version8_3_27"),
            ("Version8_5_1", 80501, "Version8_5_1"),
            ("Version8_3_30", 80330, "Version8_3_30"),
            ("Version8_4_1", 80401, "Version8_4_1"),
            ("Version8_5_2", 80502, "Version8_5_2"),
            ("Version8_5_3", 80503, "Version8_5_3"),
            ("Version8_5_4", 80504, "Version8_5_4"),
            ("Version8_5_5", 80505, "Version8_5_5"),
        ] {
            let mode = CompatibilityMode::from_xml(name).unwrap();
            assert_eq!(mode.packed(), expected);
            assert_eq!(mode.xml_name(), exported);
            let classic = "\u{feff}{\r\n{216,0,\r\n{80324,0}\r\n}\r\n}"
                .replace("80324", &expected.to_string());
            let marker = "\u{feff}{\r\n{217,0,\r\n{80324,1,\r\n{3b294bed-fed0-4338-ba85-4a9e4d03f4ed}\r\n}\r\n}\r\n}"
                .replace("80324", &expected.to_string());
            let blob = if expected < 80503 { &classic } else { &marker };
            for (saved, text) in [(true, &marker), (false, blob)] {
                assert_eq!(mode.file_version(saved), text.as_bytes());
                let row = parse_version_plain(text.as_bytes()).unwrap();
                assert_eq!(row.file_mode(saved).unwrap(), mode);
            }
            assert_eq!(mode.can_apply_classic(), matches!(expected, 80327 | 80501));
        }
        for patch in 1..=27 {
            let name = format!("Version8_3_{patch}");
            assert_eq!(
                CompatibilityMode::from_xml(&name).unwrap().packed(),
                80300 + patch
            );
        }
        for name in [
            "Version8_2",
            "Garbage",
            "Version8_3_100",
            "Version9_3_1",
            "Version8_3_+1",
        ] {
            assert!(CompatibilityMode::from_xml(name).is_none(), "{name}");
        }
        for number in [0, 3, 79999, 80213, 80216, 90000, u32::MAX] {
            let err = CompatibilityMode::from_packed(number).unwrap_err();
            assert!(err.to_string().contains(&number.to_string()));
        }
    }

    #[test]
    fn root_envelope_is_complete_and_keeps_its_signature_field() {
        let row = format!("{{2,{ID},}}");
        let parsed = parse_root_plain(row.as_bytes()).unwrap();
        assert_eq!(parsed.configuration_uuid, ID);
        assert_eq!(parsed.signature, Brace::atom(""));
        assert!(parsed.is_unsigned());
        // Legacy 8.1/8.2 CF archives store a 2-tuple unsigned root `{2,<uuid>}`
        // without the trailing empty signature slot.
        let legacy_two_tuple = format!("{{2,{ID}}}");
        let parsed_legacy = parse_root_plain(legacy_two_tuple.as_bytes()).unwrap();
        assert_eq!(parsed_legacy.configuration_uuid, ID);
        assert_eq!(parsed_legacy.signature, Brace::atom(""));
        assert!(parsed_legacy.is_unsigned());
        let opaque = format!("{{2,{ID},{{1,opaque}}}}");
        assert_eq!(
            parse_root_plain(opaque.as_bytes()).unwrap().signature,
            Brace::List(vec![Brace::num(1), Brace::atom("opaque")])
        );
        for bad in [
            format!("{{999,{ID},}}"),
            format!("{{2,{ID},,extra}}"),
            "{2}".into(),
            "{2,bad,}".into(),
            "{2,bad}".into(),
        ] {
            assert!(parse_root_plain(bad.as_bytes()).is_err(), "{bad}");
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
        // Historical configurations can place the single `""` generation header
        // after one or more named pairs (not necessarily at pair index 0).
        const GEN: &str = "44444444-4444-4444-8444-444444444444";
        let nonfirst = format!(r#"{{1,3,"a",{ID},"",{GEN},"b",{ID}}}"#);
        let parsed_nonfirst = parse_versions_plain(nonfirst.as_bytes()).unwrap();
        assert_eq!(parsed_nonfirst.generation, GEN);
        assert_eq!(parsed_nonfirst.entries.len(), 2);
        assert_eq!(parsed_nonfirst.entries["a"], ID);
        assert_eq!(parsed_nonfirst.entries["b"], ID);
        let dup_nonfirst = format!(r#"{{1,4,"a",{ID},"",{GEN},"b",{ID},"",{GEN}}}"#);
        assert!(parse_versions_plain(dup_nonfirst.as_bytes()).is_err());
        let uncounted_gen = format!(r#"{{1,1,"a",{ID},"",{GEN},"b",{ID}}}"#);
        assert!(parse_native_database_versions_plain(uncounted_gen.as_bytes()).is_err());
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
    fn archive_conversion_counts_serialized_pairs_and_expands_service_identities() {
        use crate::brace::NIL_UUID;
        const FRESH: &str = "22222222-2222-4222-8222-222222222222";
        const OLD: &str = "33333333-3333-4333-8333-333333333333";
        let names =
            BTreeSet::from(["root", "version", "versions", "A", "b", "c"].map(str::to_owned));
        let row = |count| format!(r#"{{1,{count},"",{ID},"c",{ID},"a",{OLD},"b",{ID}}}"#);
        // Native count includes the generation pair. The two trailing pairs
        // are unconsumed by measured native archive load, not by sorted map order.
        let incomplete = row(2);
        assert!(parse_versions_plain(incomplete.as_bytes()).is_err());
        let converted =
            convert_cf_versions_for_database(incomplete.as_bytes(), &names, FRESH).unwrap();
        let decoded = parse_versions_plain(&converted).unwrap();
        decoded.validate_exact_inventory(&names).unwrap();
        assert_eq!(decoded.generation, ID);
        assert_eq!(decoded.entries["c"], ID);
        assert_eq!(decoded.entries["a"], NIL_UUID);
        assert_eq!(decoded.entries["b"], NIL_UUID);
        assert_eq!(decoded.entries["root"], NIL_UUID);
        assert_eq!(decoded.entries["version"], NIL_UUID);
        assert_eq!(decoded.entries["versions"], FRESH);
        assert!(
            std::str::from_utf8(&converted).unwrap().contains("\"A\""),
            "retain physical spelling"
        );

        let complete = convert_cf_versions_for_database(row(4).as_bytes(), &names, FRESH).unwrap();
        let complete = parse_versions_plain(&complete).unwrap();
        complete.validate_exact_inventory(&names).unwrap();
        assert_eq!(complete.entries["a"], OLD);
        assert_eq!(complete.entries["b"], ID);
        assert_eq!(complete.entries["c"], ID);
        assert_eq!(complete.entries["root"], NIL_UUID);
        assert_eq!(complete.entries["version"], NIL_UUID);
        assert_eq!(complete.entries["versions"], FRESH);

        let expanded = format!(
            r#"{{1,7,"",{ID},"c",{ID},"a",{OLD},"b",{ID},"root",{ID},"version",{OLD},"versions",{OLD}}}"#
        );
        let converted =
            convert_cf_versions_for_database(expanded.as_bytes(), &names, FRESH).unwrap();
        let converted = parse_versions_plain(&converted).unwrap();
        converted.validate_exact_inventory(&names).unwrap();
        assert_eq!(converted.entries["root"], ID);
        assert_eq!(converted.entries["version"], OLD);
        assert_eq!(converted.entries["versions"], FRESH);
        assert!(convert_cf_versions_for_database(expanded.as_bytes(), &names, OLD).is_err());

        for bad in [
            row(0),
            row(1),
            row(3),
            row(5),
            expanded.replace("{1,7,", "{1,5,"),
            row(4).replace("\"b\"", "\"A\""),
            row(4).replace("\"b\"", "\"absent\""),
            format!("{}junk", row(4)),
            row(4).replacen(ID, NIL_UUID, 1),
        ] {
            assert!(
                convert_cf_versions_for_database(bad.as_bytes(), &names, FRESH).is_err(),
                "{bad}"
            );
        }
        for changed_names in [
            names.iter().cloned().chain(["a".into()]).collect(),
            names.iter().cloned().chain(["extra".into()]).collect(),
            names.iter().filter(|name| *name != "b").cloned().collect(),
            names
                .iter()
                .filter(|name| *name != "versions")
                .cloned()
                .collect(),
        ] {
            assert!(
                convert_cf_versions_for_database(row(4).as_bytes(), &changed_names, FRESH).is_err()
            );
        }
    }

    #[test]
    fn single_uncounted_cf_body_requires_a_complete_native_owner_inventory() {
        use crate::brace::NIL_UUID;

        const OWNER: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
        const OTHER: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
        const OLD: &str = "33333333-3333-4333-8333-333333333333";
        const NEW: &str = "44444444-4444-4444-8444-444444444444";
        let names = |a: &str, b: &str| {
            BTreeSet::from(["root", "version", "versions", a, b].map(str::to_owned))
        };
        let convert = |a: &str, b: &str, last: &str| {
            let row = format!(r#"{{1,2,"",{ID},"{a}",{OWNER},"{b}",{last}}}"#);
            assert!(parse_versions_plain(row.as_bytes()).is_err());
            convert_cf_versions_for_database(row.as_bytes(), &names(a, b), NEW)
        };
        let body = format!("{OWNER}.0");
        let converted = convert(OWNER, &body, OLD).unwrap();
        let decoded = parse_versions_plain(&converted).unwrap();
        decoded
            .validate_exact_inventory(&names(OWNER, &body))
            .unwrap();
        assert_eq!(decoded.generation, ID);
        assert_eq!(decoded.entries[OWNER], OWNER);
        assert_eq!(decoded.entries[&body], NIL_UUID);
        assert_eq!(decoded.entries["versions"], NEW);
        assert!(convert(OWNER, OTHER, OLD).is_err());
        assert!(convert(OTHER, &body, OLD).is_err());
        assert!(convert(&body, OWNER, OLD).is_err());
        assert!(convert(OWNER, &format!("{OWNER}.1"), OLD).is_err());
        assert!(convert(OWNER, &body, NIL_UUID).is_err());
        assert!(convert(OWNER, &body, ID).is_err());
        assert!(convert(OWNER, &body, OWNER).is_err());
        assert!(convert("not-a-uuid", "not-a-uuid.0", OLD).is_err());
    }

    #[test]
    fn archive_conversion_is_cooperatively_checked_and_uses_exact_brace_formatting() {
        use crate::brace::{serialize_row, serialize_row_checked};
        let tree = Brace::list(vec![
            Brace::str("\"ц"),
            Brace::list(vec![Brace::num(2), Brace::list(vec![Brace::str("a")])]),
        ]);
        assert_eq!(
            serialize_row_checked(&tree, &mut || Ok(())).unwrap(),
            serialize_row(&tree)
        );
        let names = BTreeSet::from(["root", "version", "versions", "a"].map(str::to_owned));
        let row = format!(r#"{{1,2,"",{ID},"a",{ID}}}"#);
        let fresh = "22222222-2222-4222-8222-222222222222";
        let mut calls = 0;
        convert_cf_versions_for_database_with_check(row.as_bytes(), &names, fresh, &mut || {
            calls += 1;
            Ok(())
        })
        .unwrap();
        for fail_at in [1, calls / 2, calls] {
            let mut current = 0;
            let error = convert_cf_versions_for_database_with_check(
                row.as_bytes(),
                &names,
                fresh,
                &mut || {
                    current += 1;
                    ensure!(current != fail_at, "controlled interruption");
                    Ok(())
                },
            )
            .unwrap_err();
            assert_eq!(current, fail_at);
            assert!(error.to_string().contains("controlled interruption"));
        }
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
        assert_eq!(
            inflate_complete_row_bounded(&compressed, plain.len()).unwrap(),
            plain
        );
        assert!(inflate_complete_row_bounded(&compressed, plain.len() - 1).is_err());
        for length in 0..compressed.len() {
            assert!(
                inflate_complete_row(&compressed[..length]).is_err(),
                "accepted truncated {length}"
            );
        }
        let mut trailing = compressed;
        trailing.push(42);
        assert!(inflate_complete_row(&trailing).is_err());
        assert!(inflate_complete_row_bounded(&trailing, plain.len()).is_err());
        assert!(inflate_complete_row(&[42]).is_err());
    }
}
