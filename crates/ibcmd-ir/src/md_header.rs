//! Canonical `MdObject` metadata header and revision-aware codec.
//!
//! The reader accepts header wire revisions V0 through V4 directly and maps
//! them into one canonical representation with defaults filled in. The writer
//! emits the requested target revision (canonical output is V3); sections
//! absent from the target revision are simply dropped.

mod indexed;

use anyhow::{Result, anyhow, bail};
use ibcmd_format_schema::extension_properties::EXTENDED_OBJECT_PROPERTY;
pub use ibcmd_format_schema::md_object::{
    ActionOnConfigurationExtensionChangeError, ActionOnConfigurationObjectMissing,
};
use ibcmd_format_schema::md_object::{HeaderSection, MD_HEADER_REVISIONS, MdHeaderRevision};
use ibcmd_restructure::brace::{Brace, NIL_UUID};
pub use indexed::IndexedHeaders;

use crate::wire::{decode_localized_pairs, encode_localized, is_uuid};

/// `ObjectBelonging` values from EDT `MdObject`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectBelonging {
    Native,
    Adopted,
}

impl ObjectBelonging {
    pub const fn brace_code(self) -> &'static str {
        match self {
            Self::Native => "0",
            Self::Adopted => "1",
        }
    }

    pub fn parse(code: &str) -> Result<Self> {
        match code {
            "0" => Ok(Self::Native),
            "1" => Ok(Self::Adopted),
            other => bail!("unknown ObjectBelonging {other:?}"),
        }
    }
}

/// Stored property state of an adopted object's header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropertyState {
    NotControlled, // 0
    Recorded,      // 2
    Extended,      // 3
    Notify,        // 4
}

impl PropertyState {
    pub const fn brace_code(self) -> &'static str {
        match self {
            Self::NotControlled => "0",
            Self::Recorded => "2",
            Self::Extended => "3",
            Self::Notify => "4",
        }
    }

    pub fn parse(code: &str) -> Result<Self> {
        match code {
            "0" => Ok(Self::NotControlled),
            "2" => Ok(Self::Recorded),
            "3" => Ok(Self::Extended),
            "4" => Ok(Self::Notify),
            other => bail!("unknown property state {other:?}"),
        }
    }
}

const EVENT_SUBSCRIPTION_SOURCE: &str = "41721fe8-6dcb-4585-9ec2-5577d430cf6b";

/// One canonical metadata header (`MdObject` in EDT xcore).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MdObjectHeader {
    pub uuid: String,
    pub name: String,
    pub synonym: Vec<(String, String)>,
    pub comment: String,
    pub belonging: ObjectBelonging,
    /// Base configuration object UUID; `None` is the nil UUID (identity mapping).
    pub extended_configuration_object: Option<String>,
    pub property_states: Vec<(String, PropertyState)>,
    pub added_values: Vec<(String, PropertyState, Brace)>,
    /// Properties checked manually (`CheckedManual`) in the V4 header.
    pub manual_check_properties: Vec<String>,
    /// Action when the extended configuration object is missing (V4 header).
    pub action_on_configuration_object_missing: ActionOnConfigurationObjectMissing,
}

impl MdObjectHeader {
    pub fn native(
        uuid: impl Into<String>,
        name: impl Into<String>,
        synonym: Vec<(String, String)>,
        comment: impl Into<String>,
    ) -> Self {
        Self {
            uuid: uuid.into().to_ascii_lowercase(),
            name: name.into(),
            // Callers of native() supply plain text. Decoded IR may instead
            // contain a literal CR before LF, which must survive re-encoding.
            synonym: synonym
                .into_iter()
                .map(|(lang, text)| (lang, text.replace("\r\n", "\n")))
                .collect(),
            comment: comment.into().replace("\r\n", "\n"),
            belonging: ObjectBelonging::Native,
            extended_configuration_object: None,
            property_states: Vec::new(),
            added_values: Vec::new(),
            manual_check_properties: Vec::new(),
            action_on_configuration_object_missing: ActionOnConfigurationObjectMissing::Auto,
        }
    }

    /// Decodes an md-header from a raw header node or the Configuration
    /// wrapper `{0,{header}}`.
    pub fn decode(node: &Brace) -> Result<Self> {
        Ok(Self::decode_with_revision(node)?.1)
    }

    /// Decodes an md-header and reports the wire revision it was read from.
    pub fn decode_with_revision(node: &Brace) -> Result<(MdHeaderRevision, Self)> {
        let outer = node
            .as_list()
            .ok_or_else(|| anyhow!("md header: expected brace list"))?;
        // Configuration wraps the header in `{0,{header}}`. A raw V0 header is
        // `{0,{0,0,uuid},Name,...}` and has more than two members.
        let items = if outer.len() == 2
            && outer.first().and_then(Brace::as_atom) == Some("0")
            && outer.get(1).and_then(Brace::as_list).is_some()
        {
            outer[1]
                .as_list()
                .ok_or_else(|| anyhow!("md header wrapper: expected inner list"))?
        } else {
            outer
        };

        let tag = items
            .first()
            .and_then(Brace::as_atom)
            .ok_or_else(|| anyhow!("md header: missing revision tag"))?;
        let revision = MdHeaderRevision::from_tag(tag)
            .ok_or_else(|| anyhow!("md header: unsupported revision {tag:?}"))?;
        let spec = revision
            .spec()
            .ok_or_else(|| anyhow!("md header: missing revision spec for {tag:?}"))?;

        let identity = items
            .get(1)
            .and_then(Brace::as_list)
            .ok_or_else(|| anyhow!("md header: missing identity tuple"))?;
        if identity.len() != 3 || atom(&identity[1])? != "0" {
            bail!("md header: identity must be {{<0|1>,0,<uuid>}}");
        }
        let identity_tag = atom(&identity[0])?;
        if !spec.identity.allows(identity_tag) {
            bail!(
                "md header revision {}: identity {{{identity_tag},0,...}} is not allowed",
                revision.tag()
            );
        }
        let raw_uuid = atom(&identity[2])?;
        if let Some(decoded) = indexed::lookup(raw_uuid, items) {
            return Ok(decoded);
        }
        let uuid = parse_uuid(raw_uuid)?;

        let name = string(
            items
                .get(2)
                .ok_or_else(|| anyhow!("md header: missing Name"))?,
        )?;
        let synonym = decode_synonym(
            items
                .get(3)
                .ok_or_else(|| anyhow!("md header: missing Synonym"))?,
        )?;
        let comment = string(
            items
                .get(4)
                .ok_or_else(|| anyhow!("md header: missing Comment"))?,
        )?
        .replace("\r\n", "\n");

        let mut header = Self {
            uuid,
            name: name.to_owned(),
            synonym,
            comment,
            belonging: ObjectBelonging::Native,
            extended_configuration_object: None,
            property_states: Vec::new(),
            added_values: Vec::new(),
            manual_check_properties: Vec::new(),
            action_on_configuration_object_missing: ActionOnConfigurationObjectMissing::Auto,
        };

        let mut cursor = TailCursor::new(items.get(5..).unwrap_or(&[]));
        for &section in spec.tail {
            match section {
                HeaderSection::Const(expected) => cursor.expect_atom(expected)?,
                HeaderSection::ObjectBelonging => {
                    header.belonging = ObjectBelonging::parse(cursor.field()?)?;
                }
                HeaderSection::PropertyStates => {
                    let states = cursor.read_property_states()?;
                    if header.belonging == ObjectBelonging::Adopted {
                        header.property_states = states;
                    }
                    // An ordinary V2 header may still list legacy property
                    // states (`0,N,(guid,state)*N,<nil>`). They are validated
                    // above and dropped: the platform prints none of them and
                    // canonical V3 writes `0,0,<nil>[,0]`.
                }

                HeaderSection::ExtendedObject => {
                    let uuid = parse_uuid(cursor.field()?)?;
                    header.extended_configuration_object = (uuid != NIL_UUID).then_some(uuid);
                }
                HeaderSection::AddedValues => {
                    header.added_values = cursor.read_added_values()?;
                }
                HeaderSection::ManualCheckProperties => {
                    header.manual_check_properties = cursor.read_uuid_list()?;
                }
                HeaderSection::ActionOnConfigurationObjectMissing => {
                    let code = cursor.field()?;
                    header.action_on_configuration_object_missing =
                        ActionOnConfigurationObjectMissing::parse(code).ok_or_else(|| {
                            anyhow!(
                                "md header: unknown ActionOnConfigurationObjectMissing {code:?}"
                            )
                        })?;
                }
            }
        }
        cursor.finish()?;
        header.validate()?;
        indexed::remember(raw_uuid, items, revision, &header);
        Ok((revision, header))
    }

    /// Encodes the header into `target` revision. Sections absent from the
    /// target layout are dropped (downgrade by dropping properties).
    pub fn encode_to(&self, target: MdHeaderRevision) -> Result<Brace> {
        let spec = target
            .spec()
            .ok_or_else(|| anyhow!("md header: unsupported target revision {}", target.tag()))?;
        if !spec.writable {
            bail!("md header: revision {} is decode-only", target.tag());
        }
        self.validate()?;

        let mut out = vec![
            Brace::atom(target.tag()),
            Brace::List(vec![
                Brace::atom("1"),
                Brace::atom("0"),
                Brace::uuid(&self.uuid),
            ]),
            Brace::str(&self.name),
            encode_localized(&self.synonym),
            Brace::str(self.comment.replace('\n', "\r\n")),
        ];

        for &section in spec.tail {
            match section {
                HeaderSection::Const(value) => out.push(Brace::atom(value)),
                HeaderSection::ObjectBelonging => {
                    out.push(Brace::atom(self.belonging.brace_code()));
                }
                HeaderSection::PropertyStates => {
                    out.push(Brace::num(self.property_states.len() as i64));
                    for (guid, state) in &self.property_states {
                        out.push(Brace::uuid(guid));
                        out.push(Brace::atom(state.brace_code()));
                    }
                }

                HeaderSection::ExtendedObject => {
                    out.push(match &self.extended_configuration_object {
                        Some(uuid) => Brace::uuid(uuid),
                        None => Brace::nil_uuid(),
                    });
                }
                HeaderSection::AddedValues => {
                    out.push(Brace::num(self.added_values.len() as i64));
                    for (guid, state, value) in &self.added_values {
                        out.push(Brace::uuid(guid));
                        out.push(Brace::atom(state.brace_code()));
                        out.push(value.clone());
                    }
                }
                HeaderSection::ManualCheckProperties => {
                    out.push(Brace::num(self.manual_check_properties.len() as i64));
                    for guid in &self.manual_check_properties {
                        out.push(Brace::uuid(guid));
                    }
                }
                HeaderSection::ActionOnConfigurationObjectMissing => {
                    out.push(Brace::atom(
                        self.action_on_configuration_object_missing.brace_code(),
                    ));
                }
            }
        }
        Ok(Brace::List(out))
    }

    /// Canonical output: always header revision V3 with explicit defaults.
    pub fn encode(&self) -> Result<Brace> {
        self.encode_to(MdHeaderRevision::V3)
    }

    fn validate(&self) -> Result<()> {
        parse_uuid(&self.uuid)?;
        if let Some(base) = &self.extended_configuration_object {
            parse_uuid(base)?;
        }
        for (guid, state) in &self.property_states {
            parse_uuid(guid)?;
            validate_state_allowed(guid, *state)?;
        }
        for (guid, state, _) in &self.added_values {
            parse_uuid(guid)?;
            validate_state_allowed(guid, *state)?;
        }
        for guid in &self.manual_check_properties {
            parse_uuid(guid)?;
        }

        match self.belonging {
            ObjectBelonging::Native => {
                if self.extended_configuration_object.is_some()
                    || !self.property_states.is_empty()
                    || !self.added_values.is_empty()
                    || !self.manual_check_properties.is_empty()
                    || self.action_on_configuration_object_missing
                        != ActionOnConfigurationObjectMissing::Auto
                {
                    bail!("native md object cannot carry adoption tail fields");
                }
            }
            ObjectBelonging::Adopted => {
                let mut uncontrolled = std::collections::BTreeSet::new();
                for (guid, state) in &self.property_states {
                    if *state == PropertyState::NotControlled {
                        uncontrolled.insert(guid.as_str());
                    }
                }
                if let Some((guid, _)) = self.property_states.iter().find(|(guid, state)| {
                    *state != PropertyState::NotControlled && uncontrolled.contains(guid.as_str())
                }) {
                    bail!("adopted header has conflicting states for property {guid}");
                }
                if let Some((guid, _, _)) = self
                    .added_values
                    .iter()
                    .find(|(guid, _, _)| uncontrolled.contains(guid.as_str()))
                {
                    bail!("adopted header adds a value for uncontrolled property {guid}");
                }
            }
        }
        Ok(())
    }
}

fn validate_state_allowed(guid: &str, state: PropertyState) -> Result<()> {
    if state == PropertyState::Notify
        && !guid.eq_ignore_ascii_case(EVENT_SUBSCRIPTION_SOURCE)
        && !guid.eq_ignore_ascii_case(EXTENDED_OBJECT_PROPERTY)
    {
        bail!("property {guid} cannot carry state 4 (Notify)");
    }
    Ok(())
}

fn atom(node: &Brace) -> Result<&str> {
    node.as_atom()
        .ok_or_else(|| anyhow!("md header: expected atom"))
}

fn string(node: &Brace) -> Result<&str> {
    node.as_str()
        .ok_or_else(|| anyhow!("md header: expected string"))
}

fn parse_uuid(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if !is_uuid(trimmed) {
        bail!("md header: bad UUID {raw:?}");
    }
    Ok(trimmed.to_ascii_lowercase())
}

fn decode_synonym(node: &Brace) -> Result<Vec<(String, String)>> {
    let items = node
        .as_list()
        .ok_or_else(|| anyhow!("md header synonym: expected list"))?;
    let count: usize = atom(
        items
            .first()
            .ok_or_else(|| anyhow!("md header synonym: missing count"))?,
    )?
    .parse()
    .map_err(|_| anyhow!("md header synonym: bad count"))?;
    if count.checked_mul(2).and_then(|n| n.checked_add(1)) != Some(items.len()) {
        bail!("md header synonym: count {count} disagrees with fields");
    }
    decode_localized_pairs(&items[1..], string)
}

struct TailCursor<'a> {
    fields: &'a [Brace],
    at: usize,
}

impl<'a> TailCursor<'a> {
    fn new(fields: &'a [Brace]) -> Self {
        Self { fields, at: 0 }
    }

    fn field(&mut self) -> Result<&'a str> {
        let node = self
            .fields
            .get(self.at)
            .ok_or_else(|| anyhow!("md header: unexpected end of tail"))?;
        self.at += 1;
        atom(node)
    }

    fn expect_atom(&mut self, expected: &str) -> Result<()> {
        let actual = self.field()?;
        if actual != expected {
            bail!("md header: expected `{expected}`, got `{actual}`");
        }
        Ok(())
    }

    fn count(&mut self) -> Result<usize> {
        self.field()?
            .parse()
            .map_err(|_| anyhow!("md header: bad list count"))
    }

    fn read_property_states(&mut self) -> Result<Vec<(String, PropertyState)>> {
        let count = self.count()?;
        if count > self.fields.len().saturating_sub(self.at) / 2 {
            bail!("md header: property list ends early");
        }
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            let guid = parse_uuid(self.field()?)?;
            let state = PropertyState::parse(self.field()?)?;
            validate_state_allowed(&guid, state)?;
            out.push((guid, state));
        }
        Ok(out)
    }

    fn read_added_values(&mut self) -> Result<Vec<(String, PropertyState, Brace)>> {
        let count = self.count()?;
        if count > self.fields.len().saturating_sub(self.at) / 3 {
            bail!("md header: added-value list ends early");
        }
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            let guid = parse_uuid(self.field()?)?;
            let state = PropertyState::parse(self.field()?)?;
            validate_state_allowed(&guid, state)?;
            let value = self
                .fields
                .get(self.at)
                .ok_or_else(|| anyhow!("md header: added-value payload ends early"))?
                .clone();
            self.at += 1;
            out.push((guid, state, value));
        }
        Ok(out)
    }

    fn read_uuid_list(&mut self) -> Result<Vec<String>> {
        let count = self.count()?;
        if count > self.fields.len().saturating_sub(self.at) {
            bail!("md header: manual-check list ends early");
        }
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            out.push(parse_uuid(self.field()?)?);
        }
        Ok(out)
    }

    fn finish(self) -> Result<()> {
        if self.at != self.fields.len() {
            bail!("md header: trailing fields after tail");
        }
        Ok(())
    }
}

/// Returns whether `revision` is declared in the shared revision table.
pub fn is_known_revision(revision: MdHeaderRevision) -> bool {
    MD_HEADER_REVISIONS
        .iter()
        .any(|spec| spec.revision == revision)
}
