//! Typed EDT tool-version axis.
//!
//! The EDT project model is an independent version axis (see `ARCHITECTURE.md`
//! §3): an EDT tool version is neither a platform build nor an XML dialect, and
//! one tool generation may target different Designer dialects. This module is
//! the single source of truth for the exact tool versions the repository
//! admits, the model generations those versions witness, and the profile
//! constants (`edt.tool-version`, `edt.runtime-version`, `edt.project-format`)
//! that describe an EDT endpoint.
//!
//! Codecs and profile validation consume these types instead of re-spelling
//! accepted strings: [`EdtToolVersion::WITNESSED`] is the only admission list,
//! and [`EdtProfileAxes::from_constants`] is the typed parser for the admission
//! path; raw constant reads remain in callers that only test presence.

use std::error::Error;
use std::fmt::{self, Display, Formatter};

/// Profile constant naming the EDT project format.
pub const EDT_PROJECT_FORMAT_CONSTANT: &str = "edt.project-format";
/// Profile constant naming the exact EDT tool version.
pub const EDT_TOOL_VERSION_CONSTANT: &str = "edt.tool-version";
/// Profile constant naming the runtime the EDT project is bound to.
pub const EDT_RUNTIME_VERSION_CONSTANT: &str = "edt.runtime-version";

/// A canonical EDT tool version: exactly `MAJOR.MINOR.PATCH`, optionally
/// suffixed with `+BUILD`.
///
/// Every component is a canonical decimal `u32`: digits only, no leading
/// zeroes (`0` itself is allowed). `latest`, version ranges, prefixes and
/// four-component spellings are not versions of this axis.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct EdtToolVersion {
    major: u32,
    minor: u32,
    patch: u32,
    build: Option<u32>,
}

impl EdtToolVersion {
    /// Every EDT tool version with evidenced project-model support.
    ///
    /// This is the single admission list: adding a generation means adding a
    /// profile with its own evidence and an entry here, never a string literal
    /// in a codec.
    pub const WITNESSED: &'static [EdtToolVersion] = &[
        EdtToolVersion {
            major: 2025,
            minor: 2,
            patch: 3,
            build: None,
        },
        EdtToolVersion {
            major: 2025,
            minor: 2,
            patch: 3,
            build: Some(30),
        },
        EdtToolVersion {
            major: 2026,
            minor: 2,
            patch: 2,
            build: None,
        },
    ];

    /// Parses a canonical `N.N.N` or `N.N.N+B` spelling.
    pub fn parse(input: &str) -> Result<Self, EdtToolVersionError> {
        let (version, build) = match input.split_once('+') {
            Some((version, build)) => (version, Some(build)),
            None => (input, None),
        };
        let mut components = version.split('.');
        let major = components.next().and_then(canonical_u32);
        let minor = components.next().and_then(canonical_u32);
        let patch = components.next().and_then(canonical_u32);
        let trailing = components.next();
        let (Some(major), Some(minor), Some(patch), None) = (major, minor, patch, trailing) else {
            return Err(EdtToolVersionError::new(input));
        };
        let build = match build {
            Some(build) => {
                Some(canonical_u32(build).ok_or_else(|| EdtToolVersionError::new(input))?)
            }
            None => None,
        };
        Ok(Self {
            major,
            minor,
            patch,
            build,
        })
    }

    /// Major component.
    pub const fn major(self) -> u32 {
        self.major
    }

    /// Minor component.
    pub const fn minor(self) -> u32 {
        self.minor
    }

    /// Patch component.
    pub const fn patch(self) -> u32 {
        self.patch
    }

    /// Build suffix of a `+BUILD` spelling, if any.
    pub const fn build(self) -> Option<u32> {
        self.build
    }

    /// Whether this exact spelling is evidenced by [`Self::WITNESSED`].
    pub fn is_witnessed(self) -> bool {
        Self::WITNESSED.contains(&self)
    }

    /// Project-model generation this tool version belongs to.
    ///
    /// A `+BUILD` suffix never changes the generation: `2025.2.3` and
    /// `2025.2.3+30` are the same model generation. A valid but unknown tool
    /// version has no generation.
    pub const fn model_generation(self) -> Option<EdtModelGeneration> {
        match (self.major, self.minor, self.patch) {
            (2025, 2, 3) => Some(EdtModelGeneration::V2025_2_3),
            (2026, 2, 2) => Some(EdtModelGeneration::V2026_2_2),
            _ => None,
        }
    }
}

impl Display for EdtToolVersion {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some(build) = self.build {
            write!(formatter, "+{build}")?;
        }
        Ok(())
    }
}

/// Parses a canonical decimal `u32`: digits only, no leading zeroes.
fn canonical_u32(text: &str) -> Option<u32> {
    let canonical = !text.is_empty()
        && text.bytes().all(|byte| byte.is_ascii_digit())
        && (text.len() == 1 || !text.starts_with('0'));
    canonical.then(|| text.parse().ok()).flatten()
}

/// Rejection of a non-canonical [`EdtToolVersion`] spelling.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EdtToolVersionError {
    input: String,
}

impl EdtToolVersionError {
    fn new(input: &str) -> Self {
        Self {
            input: input.to_owned(),
        }
    }

    /// The rejected spelling.
    pub fn input(&self) -> &str {
        &self.input
    }
}

impl Display for EdtToolVersionError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "invalid EDT tool version `{}`: expected N.N.N or N.N.N+B with canonical decimal components without leading zeroes",
            self.input
        )
    }
}

impl Error for EdtToolVersionError {}

/// Project-model generation of the EDT tool versions with evidenced support.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum EdtModelGeneration {
    /// EDT 2025.2.x project model (tool versions `2025.2.3`, `2025.2.3+30`).
    V2025_2_3,
    /// EDT 2026.2.x project model (tool version `2026.2.2`).
    V2026_2_2,
}

impl EdtModelGeneration {
    /// Every declared generation in ascending order.
    pub const ALL: &'static [EdtModelGeneration] = &[Self::V2025_2_3, Self::V2026_2_2];

    /// Stable name of the generation's tool series.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::V2025_2_3 => "2025.2.3",
            Self::V2026_2_2 => "2026.2.2",
        }
    }
}

impl Display for EdtModelGeneration {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// The EDT project format written by the supported tool generation.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum EdtProjectFormat {
    /// The `.mdo`/`.form` project model.
    Mdo,
}

impl EdtProjectFormat {
    /// Every declared project format.
    pub const ALL: &'static [EdtProjectFormat] = &[Self::Mdo];

    /// Parses the exact profile-constant spelling (`mdo`).
    pub fn parse(input: &str) -> Result<Self, EdtProjectFormatError> {
        match input {
            "mdo" => Ok(Self::Mdo),
            _ => Err(EdtProjectFormatError {
                input: input.to_owned(),
            }),
        }
    }
}

impl Display for EdtProjectFormat {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Mdo => "mdo",
        })
    }
}

/// Rejection of an unsupported [`EdtProjectFormat`] spelling.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EdtProjectFormatError {
    input: String,
}

impl EdtProjectFormatError {
    /// The rejected spelling.
    pub fn input(&self) -> &str {
        &self.input
    }
}

impl Display for EdtProjectFormatError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "invalid EDT project format `{}`: expected `mdo`",
            self.input
        )
    }
}

impl Error for EdtProjectFormatError {}

/// The independent axes of one EDT endpoint, parsed from profile constants.
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct EdtProfileAxes {
    /// Exact tool version (`edt.tool-version`).
    pub tool_version: EdtToolVersion,
    /// Runtime series the project is bound to (`edt.runtime-version`), kept as
    /// its canonical text.
    pub runtime_version: String,
    /// Project format (`edt.project-format`).
    pub project_format: EdtProjectFormat,
}

impl EdtProfileAxes {
    /// Parses and validates the three EDT axes out of profile constants.
    ///
    /// Missing keys and non-canonical values are distinct errors so callers can
    /// emit an explicit diagnostic. The runtime version is a strict `N.N.N` or
    /// `N.N.N.N` spelling with canonical decimal components; it is kept as text
    /// because it is not a version of this axis.
    pub fn from_constants<K, V>(
        constants: impl IntoIterator<Item = (K, V)>,
    ) -> Result<Self, EdtProfileAxesError>
    where
        K: AsRef<str>,
        V: AsRef<str>,
    {
        let mut project_format = None;
        let mut tool_version = None;
        let mut runtime_version = None;
        for (key, value) in constants {
            let (key, value) = (key.as_ref(), value.as_ref());
            match key {
                EDT_PROJECT_FORMAT_CONSTANT => project_format = Some(value.to_owned()),
                EDT_TOOL_VERSION_CONSTANT => tool_version = Some(value.to_owned()),
                EDT_RUNTIME_VERSION_CONSTANT => runtime_version = Some(value.to_owned()),
                _ => {}
            }
        }
        let project_format = project_format.ok_or(EdtProfileAxesError::MissingProjectFormat)?;
        let project_format = EdtProjectFormat::parse(&project_format).map_err(|error| {
            EdtProfileAxesError::UnsupportedProjectFormat(error.input().to_owned())
        })?;
        let tool_version = tool_version.ok_or(EdtProfileAxesError::MissingToolVersion)?;
        let tool_version = EdtToolVersion::parse(&tool_version)
            .map_err(|error| EdtProfileAxesError::InvalidToolVersion(error.input().to_owned()))?;
        let runtime_version = runtime_version.ok_or(EdtProfileAxesError::MissingRuntimeVersion)?;
        if !is_canonical_dotted(&runtime_version, 3) && !is_canonical_dotted(&runtime_version, 4) {
            return Err(EdtProfileAxesError::InvalidRuntimeVersion(runtime_version));
        }
        Ok(Self {
            tool_version,
            runtime_version,
            project_format,
        })
    }
}

/// Whether `value` has exactly `components` canonical decimal components.
fn is_canonical_dotted(value: &str, components: usize) -> bool {
    let parts = value.split('.').collect::<Vec<_>>();
    parts.len() == components && parts.iter().all(|part| canonical_u32(part).is_some())
}

/// Rejection of the EDT profile constants as a set of independent axes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EdtProfileAxesError {
    /// `edt.project-format` is absent.
    MissingProjectFormat,
    /// `edt.project-format` names an unsupported format.
    UnsupportedProjectFormat(String),
    /// `edt.tool-version` is absent.
    MissingToolVersion,
    /// `edt.tool-version` is not a canonical `N.N.N`/`N.N.N+B` spelling.
    InvalidToolVersion(String),
    /// `edt.runtime-version` is absent.
    MissingRuntimeVersion,
    /// `edt.runtime-version` is not a canonical `N.N.N`/`N.N.N.N` spelling.
    InvalidRuntimeVersion(String),
}

impl Display for EdtProfileAxesError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingProjectFormat => {
                write!(
                    formatter,
                    "missing `{EDT_PROJECT_FORMAT_CONSTANT}` constant"
                )
            }
            Self::UnsupportedProjectFormat(value) => write!(
                formatter,
                "invalid `{EDT_PROJECT_FORMAT_CONSTANT}` constant `{value}`: expected `mdo`"
            ),
            Self::MissingToolVersion => {
                write!(formatter, "missing `{EDT_TOOL_VERSION_CONSTANT}` constant")
            }
            Self::InvalidToolVersion(value) => write!(
                formatter,
                "invalid `{EDT_TOOL_VERSION_CONSTANT}` constant `{value}`: expected N.N.N or N.N.N+B with canonical decimal components without leading zeroes"
            ),
            Self::MissingRuntimeVersion => {
                write!(
                    formatter,
                    "missing `{EDT_RUNTIME_VERSION_CONSTANT}` constant"
                )
            }
            Self::InvalidRuntimeVersion(value) => write!(
                formatter,
                "invalid `{EDT_RUNTIME_VERSION_CONSTANT}` constant `{value}`: expected N.N.N or N.N.N.N with canonical decimal components without leading zeroes"
            ),
        }
    }
}

impl Error for EdtProfileAxesError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(spelling: &str) -> EdtToolVersion {
        EdtToolVersion::parse(spelling).unwrap()
    }

    const VALID_AXES: [(&str, &str); 3] = [
        (EDT_PROJECT_FORMAT_CONSTANT, "mdo"),
        (EDT_TOOL_VERSION_CONSTANT, "2026.2.2"),
        (EDT_RUNTIME_VERSION_CONSTANT, "8.3.27"),
    ];

    #[test]
    fn every_witnessed_version_parses_display_and_maps_to_a_generation() {
        assert_eq!(
            EdtToolVersion::WITNESSED,
            [
                version("2025.2.3"),
                version("2025.2.3+30"),
                version("2026.2.2"),
            ]
        );
        for witnessed in EdtToolVersion::WITNESSED {
            assert!(witnessed.is_witnessed());
            assert_eq!(version(&witnessed.to_string()), *witnessed);
        }
        assert_eq!(
            version("2025.2.3").model_generation(),
            Some(EdtModelGeneration::V2025_2_3)
        );
        assert_eq!(
            version("2025.2.3+30").model_generation(),
            Some(EdtModelGeneration::V2025_2_3)
        );
        assert_eq!(
            version("2026.2.2").model_generation(),
            Some(EdtModelGeneration::V2026_2_2)
        );
        assert_eq!(version("2026.9.1").model_generation(), None);
        assert!(!version("2026.9.1").is_witnessed());
        assert_eq!(EdtModelGeneration::ALL.len(), 2);
        assert_eq!(EdtModelGeneration::V2025_2_3.to_string(), "2025.2.3");
        assert_eq!(EdtModelGeneration::V2026_2_2.to_string(), "2026.2.2");
    }

    #[test]
    fn build_suffix_is_preserved_and_ordered_after_the_base_version() {
        let build = version("2025.2.3+30");
        assert_eq!((build.major(), build.minor(), build.patch()), (2025, 2, 3));
        assert_eq!(build.build(), Some(30));
        assert_eq!(build.to_string(), "2025.2.3+30");
        assert_eq!(version("2025.2.3").build(), None);
        assert!(version("2025.2.3") < build);
        assert!(version("2025.2.3+30") < version("2026.2.2"));
    }

    #[test]
    fn rejects_non_canonical_tool_version_spellings() {
        for spelling in [
            "",
            "latest",
            "2026.2",
            "2026.2.2.x",
            "2026.2.2.1",
            "01.2.3",
            "2026.02.2",
            "2026.2.02",
            "2026.2.2+",
            "2026.2.2+01",
            "2026.2.2+30+1",
            "2026..2",
            "v2026.2.2",
            "2026.2.2 ",
            " 2026.2.2",
            "4294967296.2.2",
        ] {
            let error = EdtToolVersion::parse(spelling).unwrap_err();
            assert_eq!(error.input(), spelling);
            assert!(
                error.to_string().contains(spelling),
                "{spelling:?}: {error}"
            );
        }
        assert!(EdtToolVersion::parse("2026.2.2+0").is_ok());
        assert!(EdtToolVersion::parse("0.0.0").is_ok());
    }

    #[test]
    fn project_format_round_trips_and_rejects_other_spellings() {
        assert_eq!(EdtProjectFormat::ALL, [EdtProjectFormat::Mdo]);
        for format in EdtProjectFormat::ALL {
            assert_eq!(
                EdtProjectFormat::parse(&format.to_string()).unwrap(),
                *format
            );
        }
        for spelling in ["", "MDO", "Mdo", "mdo ", "xml", "edt"] {
            let error = EdtProjectFormat::parse(spelling).unwrap_err();
            assert_eq!(error.input(), spelling);
        }
    }

    #[test]
    fn profile_axes_are_parsed_from_independent_constants() {
        let axes = EdtProfileAxes::from_constants(VALID_AXES).unwrap();
        assert_eq!(axes.tool_version, version("2026.2.2"));
        assert_eq!(axes.runtime_version, "8.3.27");
        assert_eq!(axes.project_format, EdtProjectFormat::Mdo);
        assert!(axes.tool_version.is_witnessed());

        let axes = EdtProfileAxes::from_constants([
            (EDT_PROJECT_FORMAT_CONSTANT, "mdo"),
            (EDT_TOOL_VERSION_CONSTANT, "2025.2.3+30"),
            (EDT_RUNTIME_VERSION_CONSTANT, "8.5.1"),
            ("other.constant", "ignored"),
        ])
        .unwrap();
        assert_eq!(axes.tool_version, version("2025.2.3+30"));
        assert_eq!(axes.runtime_version, "8.5.1");
    }

    #[test]
    fn profile_axes_report_missing_constants() {
        for (missing, expected) in [
            (
                EDT_PROJECT_FORMAT_CONSTANT,
                EdtProfileAxesError::MissingProjectFormat,
            ),
            (
                EDT_TOOL_VERSION_CONSTANT,
                EdtProfileAxesError::MissingToolVersion,
            ),
            (
                EDT_RUNTIME_VERSION_CONSTANT,
                EdtProfileAxesError::MissingRuntimeVersion,
            ),
        ] {
            let constants = VALID_AXES
                .into_iter()
                .filter(|(key, _)| *key != missing)
                .collect::<Vec<_>>();
            assert_eq!(
                EdtProfileAxes::from_constants(constants).unwrap_err(),
                expected
            );
        }
        assert_eq!(
            EdtProfileAxes::from_constants(std::iter::empty::<(&str, &str)>()).unwrap_err(),
            EdtProfileAxesError::MissingProjectFormat
        );
    }

    #[test]
    fn profile_axes_report_invalid_constants() {
        for (key, value, expected) in [
            (
                EDT_PROJECT_FORMAT_CONSTANT,
                "xml",
                EdtProfileAxesError::UnsupportedProjectFormat("xml".to_owned()),
            ),
            (
                EDT_TOOL_VERSION_CONSTANT,
                "latest",
                EdtProfileAxesError::InvalidToolVersion("latest".to_owned()),
            ),
            (
                EDT_RUNTIME_VERSION_CONSTANT,
                "8.3",
                EdtProfileAxesError::InvalidRuntimeVersion("8.3".to_owned()),
            ),
        ] {
            let constants = VALID_AXES
                .into_iter()
                .map(|(constant, declared)| {
                    if constant == key {
                        (constant, value)
                    } else {
                        (constant, declared)
                    }
                })
                .collect::<Vec<_>>();
            assert_eq!(
                EdtProfileAxes::from_constants(constants).unwrap_err(),
                expected
            );
        }
    }

    #[test]
    fn runtime_version_requires_three_or_four_canonical_components() {
        for accepted in ["8.3.27", "8.5.1", "8.3.27.1", "0.0.0"] {
            let constants = [
                (EDT_PROJECT_FORMAT_CONSTANT, "mdo"),
                (EDT_TOOL_VERSION_CONSTANT, "2026.2.2"),
                (EDT_RUNTIME_VERSION_CONSTANT, accepted),
            ];
            let axes = EdtProfileAxes::from_constants(constants).unwrap();
            assert_eq!(axes.runtime_version, accepted);
        }
        for rejected in [
            "",
            "8",
            "8.3",
            "8.3.27.1.2",
            "08.3.27",
            "8.03.27",
            "8.3.027",
            "8.3.27.x",
            "8.3.27+1",
            "8.3.27 ",
        ] {
            let constants = [
                (EDT_PROJECT_FORMAT_CONSTANT, "mdo"),
                (EDT_TOOL_VERSION_CONSTANT, "2026.2.2"),
                (EDT_RUNTIME_VERSION_CONSTANT, rejected),
            ];
            assert_eq!(
                EdtProfileAxes::from_constants(constants).unwrap_err(),
                EdtProfileAxesError::InvalidRuntimeVersion(rejected.to_owned())
            );
        }
    }
}
