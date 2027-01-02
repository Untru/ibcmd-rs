//! Rows of a configuration *extension*: what they add to the ordinary
//! configuration row format, and how the platform prints it.
//!
//! An extension stores every adopted (borrowed) object in the ordinary
//! descriptor layout of its kind, but the object's md header carries the
//! adoption state after the comment:
//!
//! ```text
//! {3,{1,0,<uuid>},"Name",<synonym>,"Comment",
//!  <belonging>,<N>,(<property guid>,<state>) x N,<extended object uuid>,
//!  <M>,(<property guid>,<state>,<value>) x M}
//! ```
//!
//! An object of the extension itself, like every object of an ordinary
//! configuration, carries `0,0,<nil uuid>,0` there. `belonging` 1 is an adopted
//! object; the `N` pairs name the properties the extension can override (the
//! platform prints exactly those, beside `Name` and `Comment`), `state` 2 is
//! a property that only records its value and 3 one the extension overrides;
//! the extended object uuid is the base configuration's object when the
//! mapping is not by identity; the `M` triples carry the values of the
//! properties the extension adds to (`MultiState`, type lists).
//!
//! The export works in two steps that keep every ordinary converter blind to
//! extensions: [`normalize_descriptor`] rewrites the adopted tail to the
//! ordinary one and remembers it, the ordinary converters print the object,
//! and [`project_object_xml`] then reduces that print to what the platform
//! writes for an adopted object.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use anyhow::{Context, Result, anyhow, bail};
use ibcmd_cf::export::{
    StorageExportDisposition, StorageExportEntryReport, StorageExportPlan, StorageExportReport,
};
use ibcmd_core::storage::StorageImage;

pub(super) mod base_snapshot;
pub use base_snapshot::{
    file_active_extension_base_provider, file_active_extension_base_provider_for_write,
    mssql_active_extension_base_provider, object_extension_base_provider, verify_file_length_owner,
};
use sha1::{Digest, Sha1};

use super::{
    BinaryConfigRow, DirectStorageExportRecord, SourceOrigin, StorageImageSourceExportReport,
    config_row_from_binary, export_direct_storage_rows_to_source, inflate_raw_deflate,
};
use crate::legacy_version::InfobaseConfigSourceVersion;
use crate::sql::SqlExec;

mod defined_types;
pub(super) mod form;
mod project;
mod standalone;
#[doc(hidden)]
pub use defined_types::{BaseDefinedType, read_base_defined_type};
#[doc(hidden)]
pub use standalone::standalone_local_cfe_paths;
#[doc(hidden)]
pub mod properties;
pub(super) mod root;

pub(crate) use project::project_object_xml;

pub(crate) const NIL_UUID: &str = "00000000-0000-0000-0000-000000000000";

/// The white space a stored row puts between the elements of a list.
const WHITESPACE: [char; 4] = ['\r', '\n', '\t', ' '];

/// Stored property states. An uncontrolled value is inherited from the base.
const STATE_NOT_CONTROLLED: u8 = 0;
const STATE_RECORDED: u8 = 2;
const STATE_EXTENDED: u8 = 3;
const STATE_NOTIFY: u8 = 4;

pub(crate) use ibcmd_format_schema::extension_properties::EXTENDED_OBJECT_PROPERTY;
use ibcmd_format_schema::md_object::{
    ActionOnConfigurationExtensionChangeError, ActionOnConfigurationObjectMissing,
};

/// The adoption state of one md header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AdoptedHeader {
    /// The object's own uuid (the header's `{1,0,<uuid>}`).
    pub uuid: String,
    /// `(property guid, state)` in stored order.
    pub properties: Vec<(String, u8)>,
    /// The base object the adopted one is mapped to, when it is not the same
    /// uuid.
    pub extended_object: Option<String>,
    /// `(property guid, state, value as stored)` of the added values.
    pub added_values: Vec<(String, u8, String)>,
    /// 8.5.4 V4 action when the extended configuration object is missing.
    pub action_on_configuration_object_missing: ActionOnConfigurationObjectMissing,
    /// 8.5.4 V4 properties checked manually (`CheckedManual`).
    pub manual_check_properties: Vec<String>,
    /// 8.5.4 trailing body action of adopted forms and common templates.
    pub action_on_configuration_extension_change_error:
        Option<ActionOnConfigurationExtensionChangeError>,
}

impl Default for AdoptedHeader {
    fn default() -> Self {
        Self {
            uuid: String::new(),
            properties: Vec::new(),
            extended_object: None,
            added_values: Vec::new(),
            action_on_configuration_object_missing: ActionOnConfigurationObjectMissing::Auto,
            manual_check_properties: Vec::new(),
            action_on_configuration_extension_change_error: None,
        }
    }
}

impl AdoptedHeader {
    fn checks_manually(&self, guid: &str) -> bool {
        self.manual_check_properties
            .iter()
            .any(|manual| manual.eq_ignore_ascii_case(guid))
    }

    /// A declared CommonForm projects its Form block as Extended even
    /// when native storage checks it together with the base link.
    pub(super) fn common_form_block(&self, guid: &str, state: u8) -> Option<&'static str> {
        match state {
            STATE_EXTENDED => Some("Extended"),
            STATE_NOTIFY => Some("Notify"),
            STATE_RECORDED if self.checks_manually(guid) => {
                Some(ibcmd_format_schema::extension_properties::CHECKED_MANUAL_STATE)
            }
            _ => None,
        }
    }

    fn manual_checks_complete(&self, element: &str, states: &[(&str, &str)]) -> bool {
        use ibcmd_format_schema::extension_properties::{CHECKED_MANUAL_STATE, guid_for};
        // Each XML name must recover a distinct member of the stored K list.
        // Repeated entries cannot compensate for a missing property.
        let mut projected = std::collections::BTreeSet::new();
        for &(name, state) in states {
            if state != CHECKED_MANUAL_STATE {
                continue;
            }
            let Some(guid) = guid_for(element, name) else {
                return false;
            };
            if !self.checks_manually(guid) || !projected.insert(guid) {
                return false;
            }
        }
        projected.len() == self.manual_check_properties.len()
    }

    pub(super) fn controls(&self, guid: &str) -> bool {
        self.properties.iter().any(|(id, state)| {
            id.eq_ignore_ascii_case(guid) && matches!(*state, STATE_RECORDED | STATE_EXTENDED)
        })
    }
}

/// A descriptor row with its adoption headers normalized.
#[derive(Debug)]
pub(crate) struct NormalizedDescriptor {
    pub text: String,
    pub adopted: Vec<AdoptedHeader>,
}

/// Every adopted header of `text` rewritten to the ordinary tail of its
/// revision using the parsed brace tree and the shared `MdObjectHeader` codec.
/// Text without an adopted header comes back unchanged.
pub(crate) fn normalize_descriptor(text: &str) -> Result<NormalizedDescriptor> {
    normalize_adopted_headers(text, HeaderTarget::Original)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HeaderTarget {
    Original,
    ReferenceDecoder,
}

fn normalize_adopted_headers(text: &str, target: HeaderTarget) -> Result<NormalizedDescriptor> {
    use ibcmd_restructure::brace::{parse_row, serialize};

    let had_bom = text.starts_with('\u{feff}');
    let root = parse_row(text.as_bytes()).context("descriptor row is not a brace record")?;
    let mut change_actions = std::collections::BTreeMap::new();
    collect_descriptor_change_actions(&root, &mut change_actions);
    let mut adopted = Vec::new();
    let normalized = normalize_brace_node(root, target, &mut adopted)?;
    for header in &mut adopted {
        header.action_on_configuration_extension_change_error = change_actions
            .get(&header.uuid.to_ascii_lowercase())
            .copied();
    }
    if adopted.is_empty() {
        return Ok(NormalizedDescriptor {
            text: text.to_owned(),
            adopted,
        });
    }
    let mut output = serialize(&normalized);
    if had_bom {
        output.insert(0, '\u{feff}');
    }
    Ok(NormalizedDescriptor {
        text: output,
        adopted,
    })
}

fn normalize_brace_node(
    node: ibcmd_restructure::brace::Brace,
    target: HeaderTarget,
    adopted: &mut Vec<AdoptedHeader>,
) -> Result<ibcmd_restructure::brace::Brace> {
    use ibcmd_restructure::brace::Brace;

    let Brace::List(items) = node else {
        return Ok(node);
    };
    if is_brace_header(&items) {
        let original = Brace::List(items);
        let (revision, header) =
            ibcmd_ir::md_header::MdObjectHeader::decode_with_revision(&original)
                .context("invalid md header in descriptor row")?;
        if header.belonging != ibcmd_ir::md_header::ObjectBelonging::Adopted {
            return Ok(original);
        }
        adopted.push(adopted_header_from_codec(&header)?);
        return Ok(normalized_ordinary_header(&original, revision, target));
    }
    let mut normalized = Vec::with_capacity(items.len());
    for item in items {
        normalized.push(normalize_brace_node(item, target, adopted)?);
    }
    Ok(Brace::List(normalized))
}

fn is_brace_header(items: &[ibcmd_restructure::brace::Brace]) -> bool {
    use ibcmd_restructure::brace::Brace;

    if items.len() < 5 {
        return false;
    }
    let Some(tag) = items[0].as_atom() else {
        return false;
    };
    use ibcmd_format_schema::md_object::MdHeaderRevision;
    if MdHeaderRevision::from_tag(tag).is_none_or(|revision| revision == MdHeaderRevision::V0) {
        return false;
    }
    matches!(items[1], Brace::List(ref identity) if identity.len() == 3)
        && matches!(items[2], Brace::Str(_))
        && matches!(items[3], Brace::List(_))
        && matches!(items[4], Brace::Str(_))
}

fn normalized_ordinary_header(
    original: &ibcmd_restructure::brace::Brace,
    revision: ibcmd_format_schema::md_object::MdHeaderRevision,
    target: HeaderTarget,
) -> ibcmd_restructure::brace::Brace {
    use ibcmd_format_schema::md_object::MdHeaderRevision;
    use ibcmd_restructure::brace::Brace;

    let items = original.as_list().expect("header list");
    let upgrade_v2 = target == HeaderTarget::ReferenceDecoder && revision == MdHeaderRevision::V2;
    let tag = if upgrade_v2 {
        MdHeaderRevision::V3.tag()
    } else {
        revision.tag()
    };
    let mut out = vec![
        Brace::atom(tag),
        items[1].clone(),
        items[2].clone(),
        items[3].clone(),
        items[4].clone(),
    ];
    if upgrade_v2 || revision == MdHeaderRevision::V3 {
        out.extend([
            Brace::num(0),
            Brace::num(0),
            Brace::nil_uuid(),
            Brace::num(0),
        ]);
    } else if revision == MdHeaderRevision::V4 {
        out.extend([
            Brace::num(0),
            Brace::num(0),
            Brace::nil_uuid(),
            Brace::num(0),
            Brace::num(0),
            Brace::num(3),
        ]);
    } else if revision == MdHeaderRevision::V2 {
        out.extend([Brace::num(0), Brace::num(0), Brace::nil_uuid()]);
    } else {
        // V1 ordinary layout: leading native belonging and zero legacy states.
        out.extend([Brace::num(0), Brace::num(0)]);
    }
    Brace::List(out)
}

fn collect_descriptor_change_actions(
    node: &ibcmd_restructure::brace::Brace,
    out: &mut std::collections::BTreeMap<String, ActionOnConfigurationExtensionChangeError>,
) {
    use ibcmd_format_schema::SlotAccounting;
    use ibcmd_format_schema::md_object::F_ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR;
    use ibcmd_restructure::brace::Brace;

    let Brace::List(items) = node else { return };
    if let Some(tag) = items.first().and_then(Brace::as_atom)
        && let Some(spec) =
            ibcmd_format_schema::basic_form::form_descriptor_revision(tag, items.len()).or_else(
                || {
                    ibcmd_format_schema::common_template::record_revision(tag)
                        .filter(|spec| spec.arity == items.len())
                },
            )
        && let Some(header_slot) = spec
            .slots
            .iter()
            .position(|slot| *slot == SlotAccounting::Header)
        && let Some(action_slot) = spec.slots.iter().position(|slot| {
            *slot == SlotAccounting::Field(F_ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR)
        })
        && let Some(header) = items.get(header_slot)
        && let Ok(header) = ibcmd_ir::md_header::MdObjectHeader::decode(header)
        && let Some(action) = items
            .get(action_slot)
            .and_then(Brace::as_atom)
            .and_then(ActionOnConfigurationExtensionChangeError::parse)
    {
        out.insert(header.uuid.to_ascii_lowercase(), action);
    }
    for item in items {
        collect_descriptor_change_actions(item, out);
    }
}

fn adopted_header_from_codec(
    header: &ibcmd_ir::md_header::MdObjectHeader,
) -> Result<AdoptedHeader> {
    let state_code = |state: ibcmd_ir::md_header::PropertyState| -> Result<u8> {
        state
            .brace_code()
            .parse::<u8>()
            .map_err(|_| anyhow!("unsupported property state code"))
    };
    let properties = header
        .property_states
        .iter()
        .map(|(guid, state)| Ok((guid.clone(), state_code(*state)?)))
        .collect::<Result<Vec<_>>>()?;
    let added_values = header
        .added_values
        .iter()
        .map(|(guid, state, value)| {
            Ok((guid.clone(), state_code(*state)?, brace_text_compact(value)))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(AdoptedHeader {
        uuid: header.uuid.clone(),
        properties,
        extended_object: header.extended_configuration_object.clone(),
        added_values,
        action_on_configuration_object_missing: header.action_on_configuration_object_missing,
        manual_check_properties: header.manual_check_properties.clone(),
        action_on_configuration_extension_change_error: None,
    })
}

fn brace_text_compact(node: &ibcmd_restructure::brace::Brace) -> String {
    use ibcmd_restructure::brace::Brace;

    fn write(out: &mut String, node: &Brace) {
        match node {
            Brace::Atom(value) => out.push_str(value),
            Brace::Str(value) => {
                out.push('"');
                for ch in value.chars() {
                    if ch == '"' {
                        out.push('"');
                    }
                    out.push(ch);
                }
                out.push('"');
            }
            Brace::List(items) => {
                out.push('{');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    write(out, item);
                }
                out.push('}');
            }
        }
    }

    let mut out = String::new();
    write(&mut out, node);
    out
}

#[cfg(test)]
pub(super) fn adopted_header_from_fields(
    uuid: &str,
    fields: &[&str],
    revision: ibcmd_format_schema::md_object::MdHeaderRevision,
) -> Result<AdoptedHeader> {
    use ibcmd_format_schema::md_object::MdHeaderRevision;

    let (tag, identity) = match revision {
        MdHeaderRevision::V1 => ("1", "0"),
        MdHeaderRevision::V2 => ("2", "1"),
        MdHeaderRevision::V3 => ("3", "1"),
        MdHeaderRevision::V4 => ("4", "1"),
        other => bail!("unsupported adopted header revision {}", other.tag()),
    };
    let text = format!(
        "{{{tag},{{{identity},0,{uuid}}},\"\",{{0}},\"\",{}}}",
        fields.join(",")
    );
    let node = ibcmd_restructure::brace::parse_row(text.as_bytes())?;
    let (decoded, header) = ibcmd_ir::md_header::MdObjectHeader::decode_with_revision(&node)?;
    if decoded != revision {
        bail!("adopted header revision mismatch");
    }
    if header.belonging != ibcmd_ir::md_header::ObjectBelonging::Adopted {
        bail!("header is not adopted");
    }
    adopted_header_from_codec(&header)
}

/// The index just past the `}` that closes the braced value opened at `open`.
fn scan_braced_end(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    if bytes.get(open) != Some(&b'{') {
        return None;
    }
    let mut depth = 0usize;
    let mut index = open;
    while index < bytes.len() {
        match bytes[index] {
            b'"' => index = skip_string(bytes, index + 1)?,
            b'{' => {
                depth += 1;
                index += 1;
            }
            b'}' => {
                depth = depth.checked_sub(1)?;
                index += 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => index += 1,
        }
    }
    None
}

/// The index just past the quote that closes a string whose body starts at
/// `from` (`""` is an escaped quote).
fn skip_string(bytes: &[u8], mut from: usize) -> Option<usize> {
    loop {
        let quote = from + bytes.get(from..)?.iter().position(|byte| *byte == b'"')?;
        if bytes.get(quote + 1) == Some(&b'"') {
            from = quote + 2;
        } else {
            return Some(quote + 1);
        }
    }
}

/// Reads the references of the configuration an extension extends, on the
/// first request (see [`ExtensionContext::base_indexes`]).
#[doc(hidden)]
pub type BaseIndexProvider = Arc<dyn Fn() -> Option<ResolvedIndexes> + Send + Sync>;

/// What an export of one extension knows about its adopted objects.
#[derive(Default)]
#[doc(hidden)]
pub struct ExtensionContext {
    adopted: BTreeMap<String, AdoptedHeader>,
    /// SHA-1 of every storage row's packed bytes, by row name: the digests the
    /// extension's CAS manifest holds and `ConfigDumpInfo.xml` prints.
    packed_sha1: Option<BTreeMap<String, [u8; 20]>>,
    /// The uuid of the md header of the extension's root object: the owner
    /// of the root's module and command-interface rows.
    root_header: Option<String>,
    /// Why the ordinary converters printed nothing for a row, by row name.
    diagnostics: Mutex<BTreeMap<String, String>>,
    /// Adopted forms whose stored events are missing from the written XML, by
    /// row name. Apart from `diagnostics`: every form body row has one there,
    /// because it carries no descriptor.
    form_event_errors: Mutex<BTreeMap<String, String>>,
    /// The references the export resolved: type id -> `cfg:` name, and
    /// object id -> metadata reference. The projection prints values that
    /// were stored as ids with them.
    indexes: OnceLock<ResolvedIndexes>,
    /// The extension's compatibility mode as a packed platform version
    /// (`80324` is 8.3.24): it decides the shape of the forms' XML.
    compatibility: OnceLock<u32>,
    /// Where the references of the configuration the extension extends come
    /// from, and what was read. The platform names the objects a *value* of
    /// the extension points at (an empty reference in a fill value, say)
    /// through the whole configuration, where the extension's own type lists
    /// know nothing of them and stay ids.
    base_provider: Option<BaseIndexProvider>,
    base_indexes: OnceLock<Option<ResolvedIndexes>>,
}

impl std::fmt::Debug for ExtensionContext {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ExtensionContext")
            .field("adopted", &self.adopted.len())
            .field("root_header", &self.root_header)
            .field("compatibility", &self.compatibility)
            .finish_non_exhaustive()
    }
}

/// See [`ExtensionContext::note_indexes`].
#[derive(Clone, Debug, Default)]
#[doc(hidden)]
pub struct ResolvedIndexes {
    pub type_index: BTreeMap<String, String>,
    pub object_refs: BTreeMap<String, String>,
    pub role_field_refs: BTreeMap<String, String>,
    /// Reused base attribute UUID -> qualified catalog -> field. These IDs
    /// cannot participate in the unqualified object or field indexes.
    pub scoped_role_fields: BTreeMap<String, BTreeMap<String, String>>,
    /// Managed-form XML bodies in the explicitly supplied main source, by
    /// their form descriptor UUID. This index never adds an extension entry.
    pub form_sources: BTreeMap<String, PathBuf>,
    /// FormType of each readable main CommonForm descriptor, indexed by UUID.
    pub common_form_types: BTreeMap<String, super::DeclaredFormType>,
    pub main_source_root: Option<PathBuf>,
    /// Standard table fields declared by the main configuration, keyed by
    /// the object UUID so an adopted table can have a different name.
    pub table_fields: BTreeMap<String, ibcmd_form_body::MetadataTableStandardAttributes>,
    /// The type patterns of main-configuration constants, by object UUID.
    /// Used only when compiling a constant adopted by an extension without
    /// a controlled Type element.
    pub constant_type_patterns: BTreeMap<String, ibcmd_restructure::brace::Brace>,
    /// The compatibility mode of the configuration the indexes were read from
    /// (`Version8_3_27`), when they were read from a whole configuration.
    pub compatibility_mode: Option<String>,
}

impl ExtensionContext {
    pub(crate) fn new(adopted: impl IntoIterator<Item = AdoptedHeader>) -> Self {
        Self {
            adopted: adopted
                .into_iter()
                .map(|header| (header.uuid.clone(), header))
                .collect(),
            packed_sha1: None,
            root_header: None,
            diagnostics: Mutex::default(),
            form_event_errors: Mutex::default(),
            indexes: OnceLock::new(),
            compatibility: OnceLock::new(),
            base_provider: None,
            base_indexes: OnceLock::new(),
        }
    }

    pub(crate) fn with_base_provider(mut self, provider: Option<BaseIndexProvider>) -> Self {
        self.base_provider = provider;
        self
    }

    /// The references of the extended configuration, read on the first call
    /// (an export that never points at one never reads them).
    pub(crate) fn base_indexes(&self) -> Option<&ResolvedIndexes> {
        self.base_indexes
            .get_or_init(|| self.base_provider.as_ref().and_then(|provider| provider()))
            .as_ref()
    }

    /// Remembers the extension's compatibility mode (once).
    pub(crate) fn note_compatibility(&self, packed_version: u32) {
        let _ = self.compatibility.set(packed_version);
    }

    pub(crate) fn compatibility(&self) -> Option<u32> {
        self.compatibility.get().copied()
    }

    /// Remembers the reference indexes of the export (once).
    pub(crate) fn note_indexes(
        &self,
        type_index: &BTreeMap<String, String>,
        object_refs: &BTreeMap<String, String>,
    ) {
        let _ = self.indexes.set(ResolvedIndexes {
            type_index: type_index.clone(),
            object_refs: object_refs.clone(),
            ..ResolvedIndexes::default()
        });
    }

    pub(crate) fn indexes(&self) -> Option<&ResolvedIndexes> {
        self.indexes.get()
    }

    /// The compatibility mode of the configuration the extension extends
    /// (`Version8_3_27`), read with the references of that configuration; none
    /// when they cannot be read. Read before the rows are converted in
    /// parallel (see `export_extension_image_to_source`).
    pub(crate) fn extended_compatibility_mode(&self) -> Option<&str> {
        self.base_indexes()?.compatibility_mode.as_deref()
    }

    /// Remembers why the converters printed nothing for `row`.
    pub(crate) fn note_diagnostic(&self, row: &str, text: String) {
        if let Ok(mut diagnostics) = self.diagnostics.lock() {
            diagnostics.entry(row.to_owned()).or_insert(text);
        }
    }

    /// Remembers that the form of `row` lost a stored event: the form pass
    /// fails the entry and removes its outputs.
    pub(crate) fn note_form_event_error(&self, row: &str, text: String) {
        if let Ok(mut errors) = self.form_event_errors.lock() {
            errors.insert(row.to_owned(), text);
        }
    }

    pub(super) fn form_event_error(&self, row: &str) -> Option<String> {
        self.form_event_errors.lock().ok()?.get(row).cloned()
    }

    fn diagnostic(&self, row: &str) -> Option<String> {
        self.diagnostics.lock().ok()?.get(row).cloned()
    }

    fn explain_omission(&self, entry: &mut StorageExportEntryReport) {
        let Some(reason) = self.diagnostic(&entry.logical_name) else {
            return;
        };
        match entry.disposition {
            StorageExportDisposition::Failed => match &mut entry.message {
                Some(message) if !message.contains(&reason) => {
                    message.push_str(": ");
                    message.push_str(&reason);
                }
                None => entry.message = Some(reason),
                Some(_) => {}
            },
            StorageExportDisposition::Opaque => {
                entry.message = Some(format!(
                    "no legacy family decoder recognized this storage entry: {reason}"
                ));
            }
            StorageExportDisposition::Supported => {}
        }
    }

    pub(crate) fn with_packed_sha1(mut self, packed_sha1: BTreeMap<String, [u8; 20]>) -> Self {
        self.packed_sha1 = Some(packed_sha1);
        self
    }

    pub(crate) fn with_root_header(mut self, root_header: Option<String>) -> Self {
        self.root_header = root_header;
        self
    }

    /// Whether `owner` is the md header uuid of the extension's root object.
    pub(crate) fn is_root_header(&self, owner: &str) -> bool {
        self.root_header
            .as_deref()
            .is_some_and(|root| root.eq_ignore_ascii_case(owner))
    }

    pub(crate) fn packed_sha1(&self) -> Option<&BTreeMap<String, [u8; 20]>> {
        self.packed_sha1.as_ref()
    }

    pub(crate) fn adopted(&self, uuid: &str) -> Option<&AdoptedHeader> {
        self.adopted.get(&uuid.to_ascii_lowercase())
    }

    pub(crate) fn adopted_reference_names<'a>(
        &self,
        names: &'a BTreeMap<String, String>,
    ) -> std::collections::BTreeSet<&'a str> {
        self.adopted
            .keys()
            .filter_map(|uuid| names.get(uuid).map(String::as_str))
            .collect()
    }

    pub(crate) fn inherited_common_form_type(&self, uuid: &str) -> Option<super::DeclaredFormType> {
        let form = self.adopted(uuid)?;
        if form.controls(properties::guid_for("CommonForm", "FormType")?) {
            return None;
        }
        let main_uuid = form
            .extended_object
            .as_deref()
            .unwrap_or(uuid)
            .to_ascii_lowercase();
        self.base_indexes()?
            .common_form_types
            .get(&main_uuid)
            .copied()
    }

    /// The ordinary descriptor decoder sees normalized headers. Carry the
    /// adoption state separately so that only inherited precision accepts zero.
    pub(super) fn inherited_tabular_line_lengths(&self) -> impl Iterator<Item = &str> {
        use ibcmd_format_schema::extension_properties::tabular_section_inherits_line_number_length;

        self.adopted.values().filter_map(|header| {
            let inherits_length = tabular_section_inherits_line_number_length(
                header
                    .properties
                    .iter()
                    .filter(|(_, state)| *state != STATE_NOT_CONTROLLED)
                    .map(|(guid, _)| guid.as_str()),
            );
            inherits_length.then_some(header.uuid.as_str())
        })
    }

    pub(crate) fn inherit_table_fields(
        &self,
        declarations: &mut ibcmd_form_body::MetadataFieldDeclarationIndex,
        object_refs: &BTreeMap<String, String>,
    ) -> Result<()> {
        use ibcmd_schema::GeneratedMetadataOwnerFamily::{Catalog, InformationRegister};

        let Some(base) = self.base_indexes() else {
            let needs_base = self.adopted.keys().any(|uuid| {
                object_refs.get(uuid).is_some_and(|name| {
                    is_catalog_reference(name) && declarations.tables.contains_key(name)
                })
            });
            if self.base_provider.is_some() && needs_base {
                bail!("cannot read main-configuration catalogue declarations");
            }
            return Ok(());
        };
        for (uuid, header) in &self.adopted {
            let Some(name) = object_refs.get(uuid) else {
                continue;
            };
            let Some(family @ (Catalog | InformationRegister)) =
                ibcmd_schema::form_metadata_owner_family(name)
            else {
                continue;
            };
            let Some(extended) = declarations.tables.get_mut(name) else {
                continue;
            };
            let base_uuid = header
                .extended_object
                .as_deref()
                .unwrap_or(uuid)
                .to_ascii_lowercase();
            let Some(base_name) = base.object_refs.get(&base_uuid) else {
                // Never guess the base object by name.
                continue;
            };
            if ibcmd_schema::form_metadata_owner_family(base_name) != Some(family) {
                bail!("adopted table {uuid} has a different base metadata kind");
            }
            let fields = base.table_fields.get(&base_uuid);
            if family == InformationRegister {
                extended.periodical = extended
                    .periodical
                    .or_else(|| fields.and_then(|f| f.periodical));
                continue;
            }
            let fields = fields.with_context(|| {
                format!("base catalogue {base_uuid} has no readable field declarations")
            })?;
            *extended = effective_catalog_fields(fields, extended, header)?;
        }
        Ok(())
    }

    /// Add base children to the form's reference universe by adopted object
    /// identity. Keep the extension's own references authoritative and refuse
    /// a child whose effective name cannot be established unambiguously.
    pub(crate) fn inherit_form_metadata_children(
        &self,
        form_refs: &mut BTreeMap<String, String>,
    ) -> Result<std::collections::BTreeSet<String>> {
        let mut tables = std::collections::BTreeSet::new();
        let Some(base) = self.base_indexes() else {
            return Ok(tables);
        };
        let mut inherited = BTreeMap::new();
        for (uuid, header) in &self.adopted {
            let Some(name) = form_refs.get(uuid) else {
                continue;
            };
            let Some(family) = ibcmd_schema::form_metadata_owner_family(name) else {
                continue;
            };
            let base_uuid = header.extended_object.as_deref().unwrap_or(uuid);
            let Some(base_name) = base.object_refs.get(&base_uuid.to_ascii_lowercase()) else {
                continue;
            };
            if ibcmd_schema::form_metadata_owner_family(base_name) != Some(family) {
                bail!("adopted form data owner {uuid} has a different base metadata kind");
            }
            if base.main_source_root.is_some()
                && matches!(
                    family,
                    ibcmd_schema::GeneratedMetadataOwnerFamily::Catalog
                        | ibcmd_schema::GeneratedMetadataOwnerFamily::Document
                        | ibcmd_schema::GeneratedMetadataOwnerFamily::InformationRegister
                )
            {
                tables.insert(name.clone());
            }
            let prefix = format!("{base_name}.");
            for (child_id, child_name) in &base.object_refs {
                let Some(suffix) = child_name.strip_prefix(&prefix) else {
                    continue;
                };
                let supported = ibcmd_schema::parse_metadata_data_path(child_name).is_some()
                    || ((family == ibcmd_schema::GeneratedMetadataOwnerFamily::Catalog || tables.contains(name))
                        && suffix.split_once('.').is_some_and(|(kind, child)| {
                            !child.is_empty()
                                && !child.contains('.')
                                && ibcmd_form_body::form_body::is_dynamic_list_main_table_child_kind(kind)
                        }));
                if !supported {
                    continue;
                }
                let effective = format!("{name}.{suffix}");
                if form_refs
                    .get(child_id)
                    .is_some_and(|existing| existing != &effective)
                {
                    bail!("conflicting effective form data owner child {child_id}");
                }
                for adopted_child in self.adopted.values().filter(|item| {
                    item.extended_object
                        .as_deref()
                        .is_some_and(|id| id.eq_ignore_ascii_case(child_id))
                }) {
                    if form_refs
                        .get(&adopted_child.uuid)
                        .is_none_or(|existing| existing != &effective)
                    {
                        bail!("unresolved adopted form data owner child {child_id}");
                    }
                }
                if let Some(previous) = inherited.insert(child_id.clone(), effective.clone())
                    && previous != effective
                {
                    bail!("conflicting adopted owners of form data child {child_id}");
                }
            }
        }
        form_refs.extend(inherited);
        for (uuid, name) in &base.object_refs {
            if name.split_once('.').is_some_and(|(kind, _)| {
                matches!(
                    kind,
                    ibcmd_schema::metadata_kind::COMMON_PICTURE_KIND
                        | ibcmd_schema::metadata_kind::STYLE_ITEM_KIND
                ) || (!tables.is_empty() && kind == ibcmd_schema::common_attribute::KIND)
            }) {
                form_refs
                    .entry(uuid.clone())
                    .or_insert_with(|| name.clone());
            }
        }
        Ok(tables)
    }

    #[expect(dead_code, reason = "moved verbatim in #559; cleanup later")]
    pub(crate) fn len(&self) -> usize {
        self.adopted.len()
    }
}

fn is_catalog_reference(name: &str) -> bool {
    ibcmd_schema::form_metadata_owner_family(name)
        == Some(ibcmd_schema::GeneratedMetadataOwnerFamily::Catalog)
}

static ACTIVE: RwLock<Option<Arc<ExtensionContext>>> = RwLock::new(None);

fn effective_catalog_fields(
    base: &ibcmd_form_body::MetadataTableStandardAttributes,
    extension: &ibcmd_form_body::MetadataTableStandardAttributes,
    header: &AdoptedHeader,
) -> Result<ibcmd_form_body::MetadataTableStandardAttributes> {
    let controlled = |property: &str| -> Result<bool> {
        let guid = properties::guid_for("Catalog", property)
            .with_context(|| format!("unknown adopted catalogue property {property}"))?;
        Ok(header.controls(guid))
    };
    Ok(ibcmd_form_body::MetadataTableStandardAttributes {
        code_length: if controlled("CodeLength")? {
            extension.code_length
        } else {
            base.code_length
        },
        description_length: if controlled("DescriptionLength")? {
            extension.description_length
        } else {
            base.description_length
        },
        owned: if controlled("Owners")? {
            extension.owned
        } else {
            base.owned
        },
        hierarchical: if controlled("Hierarchical")? {
            extension.hierarchical
        } else {
            base.hierarchical
        },
        folder_hierarchy: if controlled("HierarchyType")? {
            extension.folder_hierarchy
        } else {
            base.folder_hierarchy
        },
        periodical: base.periodical,
    })
}

#[cfg(test)]
mod effective_catalog_fields_regression {
    use super::*;
    use ibcmd_form_body::MetadataTableStandardAttributes;

    #[test]
    fn only_top_level_catalog_references_are_classified_as_catalogues() {
        assert!(is_catalog_reference("Catalog.Items"));
        assert!(!is_catalog_reference("Catalog."));
        assert!(!is_catalog_reference("Catalog.Items.Attribute.Code"));
        assert!(!is_catalog_reference("Document.Items"));
        assert!(!is_catalog_reference("Items"));
    }

    #[test]
    fn dynamic_list_uses_base_catalog_children_by_adopted_identity() {
        let own = "10000000-0000-4000-8000-000000000001";
        let base_id = "10000000-0000-4000-8000-000000000002";
        let child = "10000000-0000-4000-8000-000000000003";
        let header = AdoptedHeader {
            uuid: own.to_owned(),
            properties: Vec::new(),
            extended_object: Some(base_id.to_owned()),
            added_values: Vec::new(),
            ..Default::default()
        };
        let base = ResolvedIndexes {
            object_refs: [
                (base_id.to_owned(), "Catalog.Original".to_owned()),
                (
                    child.to_owned(),
                    "Catalog.Original.Attribute.Field".to_owned(),
                ),
            ]
            .into(),
            ..Default::default()
        };
        let provider: BaseIndexProvider = Arc::new(move || Some(base.clone()));
        let context = ExtensionContext::new([header]).with_base_provider(Some(provider));
        let mut names = [(own.to_owned(), "Catalog.Renamed".to_owned())].into();

        let tables = context.inherit_form_metadata_children(&mut names).unwrap();
        assert!(tables.is_empty());
        assert_eq!(names[child], "Catalog.Renamed.Attribute.Field");
    }

    #[test]
    fn inherited_form_data_paths_resolve_exact_owners_and_index_list_tables() {
        let own = "10000000-0000-4000-8000-000000000001";
        let base_id = "10000000-0000-4000-8000-000000000002";
        let child_id = "10000000-0000-4000-8000-000000000003";
        let foreign_id = "10000000-0000-4000-8000-000000000004";
        for (family, suffix) in [
            ("Document", "TabularSection.Lines.Attribute.Product"),
            ("DataProcessor", "Attribute.Options"),
            ("InformationRegister", "Dimension.Product"),
            ("InformationRegister", "Resource.Amount"),
            ("InformationRegister", "Attribute.Tag"),
        ] {
            let header = AdoptedHeader {
                uuid: own.to_owned(),
                properties: Vec::new(),
                extended_object: Some(base_id.to_owned()),
                added_values: Vec::new(),
                ..Default::default()
            };
            let base = ResolvedIndexes {
                main_source_root: Some("base".into()),
                object_refs: [
                    (base_id.to_owned(), format!("{family}.Original")),
                    (child_id.to_owned(), format!("{family}.Original.{suffix}")),
                    (foreign_id.to_owned(), format!("{family}.Foreign.{suffix}")),
                ]
                .into(),
                ..Default::default()
            };
            let provider: BaseIndexProvider = Arc::new(move || Some(base.clone()));
            let context = ExtensionContext::new([header]).with_base_provider(Some(provider));
            let mut names = [(own.to_owned(), format!("{family}.Renamed"))].into();
            let tables = context.inherit_form_metadata_children(&mut names).unwrap();
            assert_eq!(
                tables.contains(&format!("{family}.Renamed")),
                matches!(family, "Document" | "InformationRegister")
            );
            assert!(!tables.contains(&format!("{family}.Original")));
            assert_eq!(names[child_id], format!("{family}.Renamed.{suffix}"));
            assert!(!names.contains_key(foreign_id));
        }
    }

    #[test]
    fn inherited_form_child_aliases_must_have_one_effective_owner() {
        let own_a = "10000000-0000-4000-8000-000000000001";
        let own_b = "10000000-0000-4000-8000-000000000002";
        let main_id = "10000000-0000-4000-8000-000000000003";
        let field_id = "10000000-0000-4000-8000-000000000004";
        let header = |id: &str| AdoptedHeader {
            uuid: id.to_owned(),
            properties: Vec::new(),
            extended_object: Some(main_id.to_owned()),
            added_values: Vec::new(),
            ..Default::default()
        };
        let base = ResolvedIndexes {
            object_refs: [
                (main_id.to_owned(), "Document.Main".to_owned()),
                (
                    field_id.to_owned(),
                    "Document.Main.Attribute.Code".to_owned(),
                ),
            ]
            .into(),
            ..Default::default()
        };
        let provider: BaseIndexProvider = Arc::new(move || Some(base.clone()));
        let context = ExtensionContext::new([header(own_a), header(own_b)])
            .with_base_provider(Some(provider));
        let mut names = [
            (own_a.to_owned(), "Document.First".to_owned()),
            (own_b.to_owned(), "Document.Second".to_owned()),
        ]
        .into();
        assert!(context.inherit_form_metadata_children(&mut names).is_err());
        assert!(!names.contains_key(field_id));
    }

    #[test]
    fn dynamic_list_rejects_a_conflicting_adopted_child() {
        let own = "10000000-0000-4000-8000-000000000001";
        let base_id = "10000000-0000-4000-8000-000000000002";
        let base_child = "10000000-0000-4000-8000-000000000003";
        let own_child = "10000000-0000-4000-8000-000000000004";
        let header = |id: &str, original: &str| AdoptedHeader {
            uuid: id.to_owned(),
            properties: Vec::new(),
            extended_object: Some(original.to_owned()),
            added_values: Vec::new(),
            ..Default::default()
        };
        let base = ResolvedIndexes {
            object_refs: [
                (base_id.to_owned(), "Catalog.Original".to_owned()),
                (
                    base_child.to_owned(),
                    "Catalog.Original.Attribute.Field".to_owned(),
                ),
            ]
            .into(),
            ..Default::default()
        };
        let provider: BaseIndexProvider = Arc::new(move || Some(base.clone()));
        let context = ExtensionContext::new([header(own, base_id), header(own_child, base_child)])
            .with_base_provider(Some(provider));
        let mut names: BTreeMap<String, String> = [
            (own.to_owned(), "Catalog.Renamed".to_owned()),
            (
                own_child.to_owned(),
                "Catalog.Renamed.Attribute.Other".to_owned(),
            ),
        ]
        .into();
        let original = names.clone();

        assert!(context.inherit_form_metadata_children(&mut names).is_err());
        assert_eq!(names, original);
    }

    #[test]
    fn inherited_forms_are_not_dynamic_list_fields() {
        let own = "10000000-0000-4000-8000-000000000001";
        let base_id = "10000000-0000-4000-8000-000000000002";
        let base_form = "10000000-0000-4000-8000-000000000003";
        let own_form = "10000000-0000-4000-8000-000000000004";
        let base_field = "10000000-0000-4000-8000-000000000005";
        let header = |id: &str, original: &str| AdoptedHeader {
            uuid: id.to_owned(),
            properties: Vec::new(),
            extended_object: Some(original.to_owned()),
            added_values: Vec::new(),
            ..Default::default()
        };
        let base = ResolvedIndexes {
            object_refs: [
                (base_id.to_owned(), "Catalog.Original".to_owned()),
                (
                    base_form.to_owned(),
                    "Catalog.Original.Form.Element".to_owned(),
                ),
                (
                    base_field.to_owned(),
                    "Catalog.Original.Attribute.Field".to_owned(),
                ),
            ]
            .into(),
            ..Default::default()
        };
        let provider: BaseIndexProvider = Arc::new(move || Some(base.clone()));
        let context = ExtensionContext::new([header(own, base_id), header(own_form, base_form)])
            .with_base_provider(Some(provider));
        // Forms live in their separate form-reference index, not object_refs.
        let mut names = [(own.to_owned(), "Catalog.Renamed".to_owned())].into();

        context.inherit_form_metadata_children(&mut names).unwrap();
        assert_eq!(names[base_field], "Catalog.Renamed.Attribute.Field");
        assert!(!names.contains_key(base_form));
    }

    #[test]
    fn uncontrolled_lengths_are_inherited_and_controlled_lengths_override() {
        let base = MetadataTableStandardAttributes {
            code_length: Some(36),
            description_length: Some(150),
            ..Default::default()
        };
        let placeholder = MetadataTableStandardAttributes {
            code_length: Some(0),
            description_length: Some(0),
            ..Default::default()
        };
        let mut adopted = AdoptedHeader {
            uuid: "10000000-0000-4000-8000-000000000001".into(),
            properties: Vec::new(),
            extended_object: Some("10000000-0000-4000-8000-000000000002".into()),
            added_values: Vec::new(),
            ..Default::default()
        };

        let inherited = effective_catalog_fields(&base, &placeholder, &adopted).unwrap();
        assert_eq!(inherited.code_length, Some(36));
        assert_eq!(inherited.description_length, Some(150));

        let code_property = properties::guid_for("Catalog", "CodeLength").unwrap();
        adopted
            .properties
            .push((code_property.to_owned(), STATE_RECORDED));
        let controlled = effective_catalog_fields(&base, &placeholder, &adopted).unwrap();
        assert_eq!(controlled.code_length, Some(0));
        assert_eq!(controlled.description_length, Some(150));

        // A reset CFE still stores 9. Only the header distinguishes it from an explicit 9.
        let mut reset = adopted.clone();
        reset.properties.clear();
        let mut stored = placeholder;
        stored.code_length = Some(9);
        let mut current = base;
        for length in [9, 11, 9] {
            current.code_length = Some(length);
            let inherited = effective_catalog_fields(&current, &stored, &reset).unwrap();
            let explicit = effective_catalog_fields(&current, &stored, &adopted).unwrap();
            assert_eq!(inherited.code_length, Some(length));
            assert_eq!(explicit.code_length, Some(9));
        }
    }

    #[test]
    fn base_catalogue_is_selected_by_identity_even_when_names_differ() {
        let own = "10000000-0000-4000-8000-000000000001";
        let base_id = "10000000-0000-4000-8000-000000000002";
        let header = AdoptedHeader {
            uuid: own.to_owned(),
            properties: Vec::new(),
            extended_object: Some(base_id.to_owned()),
            added_values: Vec::new(),
            ..Default::default()
        };
        let fields = MetadataTableStandardAttributes {
            code_length: Some(36),
            description_length: Some(150),
            ..Default::default()
        };
        let base = ResolvedIndexes {
            object_refs: [(base_id.to_owned(), "Catalog.Original".to_owned())].into(),
            table_fields: [(base_id.to_owned(), fields)].into(),
            ..Default::default()
        };
        let provider: BaseIndexProvider = Arc::new(move || Some(base.clone()));
        let context = ExtensionContext::new([header]).with_base_provider(Some(provider));
        let names = [(own.to_owned(), "Catalog.Renamed".to_owned())].into();
        let mut declarations = ibcmd_form_body::MetadataFieldDeclarationIndex::default();
        declarations.tables.insert(
            "Catalog.Renamed".to_owned(),
            MetadataTableStandardAttributes {
                code_length: Some(0),
                description_length: Some(0),
                ..Default::default()
            },
        );

        context
            .inherit_table_fields(&mut declarations, &names)
            .unwrap();
        assert_eq!(declarations.tables["Catalog.Renamed"].code_length, Some(36));
        assert_eq!(
            declarations.tables["Catalog.Renamed"].description_length,
            Some(150)
        );
    }

    #[test]
    fn unresolved_identity_does_not_fall_back_to_the_same_name() {
        let own = "10000000-0000-4000-8000-000000000001";
        let missing = "10000000-0000-4000-8000-000000000002";
        let other = "10000000-0000-4000-8000-000000000003";
        let header = AdoptedHeader {
            uuid: own.to_owned(),
            properties: Vec::new(),
            extended_object: Some(missing.to_owned()),
            added_values: Vec::new(),
            ..Default::default()
        };
        let base = ResolvedIndexes {
            object_refs: [(other.to_owned(), "Catalog.Renamed".to_owned())].into(),
            table_fields: [(other.to_owned(), MetadataTableStandardAttributes::default())].into(),
            ..Default::default()
        };
        let provider: BaseIndexProvider = Arc::new(move || Some(base.clone()));
        let context = ExtensionContext::new([header]).with_base_provider(Some(provider));
        let names = [(own.to_owned(), "Catalog.Renamed".to_owned())].into();
        let mut declarations = ibcmd_form_body::MetadataFieldDeclarationIndex::default();
        declarations.tables.insert(
            "Catalog.Renamed".to_owned(),
            MetadataTableStandardAttributes::default(),
        );
        let original = declarations.clone();

        context
            .inherit_table_fields(&mut declarations, &names)
            .unwrap();
        assert_eq!(declarations, original);
    }

    #[test]
    fn adopted_catalog_and_form_owner_without_base_object_keep_own_declarations() {
        let own_by_uuid = "10000000-0000-4000-8000-000000000011";
        let missing_base = "10000000-0000-4000-8000-000000000012";
        let own_by_name = "10000000-0000-4000-8000-000000000013";
        let headers = [
            AdoptedHeader {
                uuid: own_by_uuid.to_owned(),
                properties: Vec::new(),
                extended_object: Some(missing_base.to_owned()),
                added_values: Vec::new(),
                ..Default::default()
            },
            AdoptedHeader {
                uuid: own_by_name.to_owned(),
                properties: Vec::new(),
                extended_object: None,
                added_values: Vec::new(),
                ..Default::default()
            },
        ];
        let base = ResolvedIndexes::default();
        let provider: BaseIndexProvider = Arc::new(move || Some(base.clone()));
        let context = ExtensionContext::new(headers).with_base_provider(Some(provider));

        let mut names = BTreeMap::from([
            (own_by_uuid.to_owned(), "Catalog.OrphanByUuid".to_owned()),
            (own_by_name.to_owned(), "Catalog.OrphanNoUuid".to_owned()),
        ]);
        let mut declarations = ibcmd_form_body::MetadataFieldDeclarationIndex::default();
        declarations.tables.insert(
            "Catalog.OrphanByUuid".to_owned(),
            MetadataTableStandardAttributes {
                code_length: Some(9),
                ..Default::default()
            },
        );
        declarations.tables.insert(
            "Catalog.OrphanNoUuid".to_owned(),
            MetadataTableStandardAttributes {
                description_length: Some(25),
                ..Default::default()
            },
        );
        let original_declarations = declarations.clone();
        let original_names = names.clone();

        context
            .inherit_table_fields(&mut declarations, &names)
            .unwrap();
        assert_eq!(declarations, original_declarations);

        let tables = context.inherit_form_metadata_children(&mut names).unwrap();
        assert!(tables.is_empty());
        assert_eq!(names, original_names);
    }

    #[test]
    fn failed_base_provider_does_not_fall_back_to_placeholders() {
        let own = "10000000-0000-4000-8000-000000000001";
        let header = AdoptedHeader {
            uuid: own.to_owned(),
            properties: Vec::new(),
            extended_object: None,
            added_values: Vec::new(),
            ..Default::default()
        };
        let provider: BaseIndexProvider = Arc::new(|| None);
        let context = ExtensionContext::new([header]).with_base_provider(Some(provider));
        let names = [(own.to_owned(), "Catalog.Sample".to_owned())].into();
        let mut declarations = ibcmd_form_body::MetadataFieldDeclarationIndex::default();
        declarations.tables.insert(
            "Catalog.Sample".to_owned(),
            MetadataTableStandardAttributes {
                code_length: Some(0),
                ..Default::default()
            },
        );

        assert!(
            context
                .inherit_table_fields(&mut declarations, &names)
                .is_err()
        );
    }
}

/// Keeps a context active for the process; the export is ordinary again once
/// it is dropped.
#[doc(hidden)]
pub struct ExtensionGuard {
    _private: (),
}

impl Drop for ExtensionGuard {
    fn drop(&mut self) {
        if let Ok(mut active) = ACTIVE.write() {
            *active = None;
        }
    }
}

#[doc(hidden)]
pub fn activate(context: ExtensionContext) -> Result<ExtensionGuard> {
    let mut active = ACTIVE
        .write()
        .map_err(|_| anyhow!("the extension export context is poisoned"))?;
    if active.is_some() {
        bail!("an extension export is already running in this process");
    }
    *active = Some(Arc::new(context));
    Ok(ExtensionGuard { _private: () })
}

/// The context of the extension export running now, if any.
#[doc(hidden)]
pub fn active() -> Option<Arc<ExtensionContext>> {
    ACTIVE.read().ok()?.clone()
}

/// Exports one configuration extension's storage image to a source tree.
///
/// The rows go through the ordinary family decoders with their adoption
/// headers normalized ([`normalize_descriptor`]); the objects they print are
/// then reduced to what the platform writes for an adopted object
/// ([`project_object_xml`]) and `ConfigDumpInfo.xml` is written from the CAS
/// digests.
pub fn export_extension_image_to_source(
    image: &StorageImage,
    output_dir: &Path,
    source_version: InfobaseConfigSourceVersion,
    base_provider: Option<BaseIndexProvider>,
) -> Result<StorageImageSourceExportReport> {
    let plan = StorageExportPlan::from_image(image);
    let records = plan
        .records()
        .iter()
        .map(|record| {
            let payload = record.packed_payload()?.into_owned();
            Ok((
                DirectStorageExportRecord {
                    logical_name: record.logical_name().to_owned(),
                    logical_key: record.logical_key().to_owned(),
                    part_count: record.part_count(),
                    packed_bytes: payload.len(),
                },
                payload,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    export_extension_records_to_source(
        records,
        SourceOrigin::Infobase,
        image.source_profile().map(|p| p.as_str().to_owned()),
        plan.physical_entries(),
        output_dir,
        false,
        source_version,
        base_provider,
        true,
    )
}

/// Database-style extension export from the exact assembled active CAS
/// archive. Retain Source accounting rather than constructing a second,
/// compatibility-bounded in-memory StorageImage of the same payloads.
#[doc(hidden)]
pub fn export_active_extension_rows_to_source(
    mut rows: BTreeMap<String, Vec<u8>>,
    output_dir: &Path,
    source_version: InfobaseConfigSourceVersion,
    base: BaseIndexProvider,
    source_profile: &'static str,
) -> Result<StorageImageSourceExportReport> {
    use super::cas::CasManifest;
    use ibcmd_cf::payload::{PayloadDecoder, PayloadEncoding};
    use ibcmd_core::{
        limits::ResourceLimits, source_policy::SourceOperationPolicy, storage::StorageBuildError,
    };
    let packed_manifest = rows
        .remove("configinfo")
        .context("active CAS archive has no manifest")?;
    let manifest = CasManifest::decode_source(&packed_manifest)?;
    let identity = manifest.identity();
    let observed = match identity.storage_format {
        80_327 => InfobaseConfigSourceVersion::V2_20,
        80_501 => InfobaseConfigSourceVersion::V2_21,
        80_504 => InfobaseConfigSourceVersion::V2_22,
        _ => bail!("unclassified active CAS archive profile"),
    };
    anyhow::ensure!(
        observed == source_version && !identity.configuration_id.is_nil(),
        "active CAS archive identity or profile differs"
    );
    let root = identity.configuration_id.hyphenated().to_string();
    let mut decoder =
        PayloadDecoder::with_policy(ResourceLimits::default(), SourceOperationPolicy::Source);
    let mut records = Vec::new();
    records.try_reserve_exact(manifest.entries().len())?;
    for entry in manifest.entries() {
        crate::cancel::check()?;
        let packed = rows
            .remove(&entry.logical_name)
            .context("active CAS archive is missing a manifest body")?;
        entry.content_hash.verify_source_bytes(&packed)?;
        decoder.verify_with_check(PayloadEncoding::RawDeflate, &packed, &mut || {
            crate::cancel::check()
                .map_err(|error| StorageBuildError::Interrupted(error.to_string()))
        })?;
        if entry.logical_name == root {
            validate_cfe_root_descriptor(&packed, &root)?;
        }
        records.push((
            DirectStorageExportRecord {
                logical_name: entry.logical_name.clone(),
                logical_key: entry.logical_name.clone(),
                part_count: 1,
                packed_bytes: packed.len(),
            },
            packed,
        ));
    }
    anyhow::ensure!(
        rows.is_empty()
            && records
                .iter()
                .any(|(record, _)| record.logical_name == root),
        "active CAS archive contains an incomplete or unclassified manifest inventory"
    );
    let physical_entries = records.len();
    export_extension_records_to_source(
        records,
        SourceOrigin::Infobase,
        Some(source_profile.to_owned()),
        physical_entries,
        output_dir,
        false,
        source_version,
        Some(base),
        true,
    )
}

/// File and database extensions share the same adoption normalization and XML
/// projection. A CFE's manifest is checked against the exact packed payloads
/// before it is accepted; it is a container index, not an XML source asset.
#[doc(hidden)]
pub fn export_extension_entries_to_source(
    source_profile: &str,
    entries: Vec<(String, Vec<u8>)>,
    output_dir: &Path,
    overwrite: bool,
    source_version: InfobaseConfigSourceVersion,
) -> Result<StorageImageSourceExportReport> {
    export_extension_entries_with_base_to_source(
        source_profile,
        entries,
        output_dir,
        overwrite,
        source_version,
        None,
    )
}

/// File export with the main-configuration reference index supplied by the
/// caller, using the same reference-value path as SQL export.
#[doc(hidden)]
pub fn export_extension_entries_with_base_to_source(
    source_profile: &str,
    entries: Vec<(String, Vec<u8>)>,
    output_dir: &Path,
    overwrite: bool,
    source_version: InfobaseConfigSourceVersion,
    base_provider: Option<BaseIndexProvider>,
) -> Result<StorageImageSourceExportReport> {
    export_extension_entries_after_validation(
        source_profile,
        entries,
        output_dir,
        overwrite,
        source_version,
        base_provider,
        || Ok(()),
    )
}

/// Let the caller create and lock a new destination only after the complete
/// manifest passes, without hashing the packed payloads a second time.
#[doc(hidden)]
pub fn export_extension_entries_after_validation(
    source_profile: &str,
    entries: Vec<(String, Vec<u8>)>,
    output_dir: &Path,
    overwrite: bool,
    source_version: InfobaseConfigSourceVersion,
    base_provider: Option<BaseIndexProvider>,
    prepare_output: impl FnOnce() -> Result<()>,
) -> Result<StorageImageSourceExportReport> {
    use std::collections::BTreeSet;
    let physical_entries = entries.len();
    let mut names = BTreeMap::new();
    for (name, payload) in &entries {
        if names.insert(name.as_str(), payload.as_slice()).is_some() {
            bail!("duplicate CFE storage entry {name}");
        }
    }
    let configinfo = names
        .get("configinfo")
        .context("CFE configinfo is missing")?;
    let configinfo_bytes = configinfo.len();
    let manifest = crate::mssql_extension_stage::validate_container_configinfo_manifest(
        &ibcmd_module_blob::inflate_raw(configinfo)?,
    )
    .context("CFE configinfo manifest")?;
    let root_name = manifest.identity.configuration_id.hyphenated().to_string();
    let root_payload = names.get(root_name.as_str()).with_context(|| {
        format!("CFE manifest maps missing row {root_name} (configuration root)")
    })?;
    validate_cfe_root_descriptor(root_payload, &root_name)?;
    let mut mapped = BTreeSet::new();
    for entry in &manifest.entries {
        let payload = names
            .get(entry.logical_name.as_str())
            .with_context(|| format!("CFE manifest maps missing row {}", entry.logical_name))?;
        if <[u8; 20]>::from(Sha1::digest(payload)) != entry.packed_sha1 {
            bail!("CFE manifest SHA-1 differs for {}", entry.logical_name);
        }
        mapped.insert(entry.logical_name.as_str());
    }
    for name in names.keys() {
        if *name != "configinfo" && !mapped.contains(name) {
            bail!("CFE storage row {name} is absent from configinfo");
        }
    }
    drop(names);
    prepare_output()?;
    let records = entries
        .into_iter()
        .filter(|(name, _)| name != "configinfo")
        .map(|(name, payload)| {
            (
                DirectStorageExportRecord {
                    logical_name: name.clone(),
                    logical_key: name,
                    part_count: 1,
                    packed_bytes: payload.len(),
                },
                payload,
            )
        })
        .collect();
    let mut report = export_extension_records_to_source(
        records,
        SourceOrigin::Standalone,
        Some(source_profile.to_owned()),
        physical_entries,
        output_dir,
        overwrite,
        source_version,
        base_provider,
        false,
    )?;
    report.configuration_id = Some(root_name);
    report
        .storage
        .entries
        .push(StorageExportEntryReport::supported_packed(
            "configinfo",
            "configinfo",
            1,
            configinfo_bytes,
            Vec::new(),
        ));
    // The index has been consumed and its full graph and packed digests checked.
    let index = report.storage.entries.last_mut().expect("manifest report");
    index.no_file_kind = Some("ExtensionManifest");
    index.message =
        Some("validated CFE configuration identity and packed SHA-1 manifest".to_owned());
    report.storage = StorageExportReport::from_parts(
        report.storage.source_profile.clone(),
        physical_entries,
        physical_entries,
        report.storage.entries,
    );
    Ok(report)
}

#[allow(clippy::too_many_arguments)]
fn export_extension_records_to_source(
    source_records: Vec<(DirectStorageExportRecord, Vec<u8>)>,
    origin: SourceOrigin<'_>,
    source_profile: Option<String>,
    physical_entries: usize,
    output_dir: &Path,
    overwrite: bool,
    source_version: InfobaseConfigSourceVersion,
    base_provider: Option<BaseIndexProvider>,
    write_dump_info: bool,
) -> Result<StorageImageSourceExportReport> {
    let mut rows = Vec::with_capacity(source_records.len());
    let mut records = Vec::with_capacity(source_records.len());
    let mut adopted = Vec::new();
    let mut adopted_rows = BTreeMap::<String, usize>::new();
    let mut packed_sha1 = BTreeMap::new();
    let mut refused = Vec::<StorageExportEntryReport>::new();
    let mut root_header = None::<String>;
    // Managed forms and predefined-item state columns are read after conversion.
    // Keeping metadata and large template/module payloads again would double
    // the image. Predefined rows use the same state reader as the file adapter.
    let original_payloads = source_records
        .iter()
        .filter(|(record, _)| {
            ibcmd_schema::metadata_record_upgrades::LegacyMetadataRecordLayout::is_extension_cached_body_row(
                &record.logical_name,
            )
        })
        .map(|(record, payload)| (record.logical_name.clone(), payload.clone()))
        .collect::<BTreeMap<_, _>>();
    for (record, payload) in source_records {
        packed_sha1.insert(
            record.logical_name.to_owned(),
            <[u8; 20]>::from(Sha1::digest(&payload)),
        );
        let packed_bytes = payload.len();
        let mut bytes = payload;
        if !record.logical_name.contains('.') {
            match normalize_row(&bytes) {
                Ok(Some(normalized)) => {
                    adopted_rows.insert(record.logical_name.to_owned(), normalized.adopted.len());
                    if normalized.is_root {
                        root_header = normalized.adopted.first().map(|header| header.uuid.clone());
                    }
                    adopted.extend(normalized.adopted);
                    bytes = normalized.packed;
                }
                Ok(None) => {}
                Err(error) => {
                    refused.push(StorageExportEntryReport::failed_packed(
                        record.logical_name,
                        record.logical_key,
                        record.part_count,
                        packed_bytes,
                        format!("{error:#}"),
                    ));
                    continue;
                }
            }
        }
        let data_size = i64::try_from(bytes.len()).with_context(|| {
            format!(
                "storage record `{}` is too large for the row boundary",
                record.logical_key
            )
        })?;
        rows.push(config_row_from_binary(BinaryConfigRow {
            file_name: record.logical_name.to_owned(),
            part_no: 0,
            data_size,
            binary: bytes,
        }));
        records.push(DirectStorageExportRecord {
            logical_name: record.logical_name.to_owned(),
            logical_key: record.logical_key.to_owned(),
            part_count: record.part_count,
            packed_bytes,
        });
    }
    // A refused row is neither exported nor versioned.
    for entry in &refused {
        packed_sha1.remove(&entry.logical_name);
    }
    write_lab_normalized_rows(&rows)?;

    let guard = activate(
        ExtensionContext::new(adopted)
            .with_packed_sha1(packed_sha1)
            .with_root_header(root_header)
            .with_base_provider(base_provider),
    )?;
    // The forms follow the compatibility mode of the configuration the
    // extension extends. Read it here: the read converts rows on the export's
    // own thread pool, so a worker asking for it first would wait on itself.
    if let Some(context) = active() {
        let _ = context.extended_compatibility_mode();
        // The normal decoder can preserve opaque rows. A known ambiguous
        // reference must fail before even preparing an overwrite destination.
        if let Some(base) = context.base_indexes()
            && !base.scoped_role_fields.is_empty()
        {
            use ibcmd_compiler_families::compiler::families::assets::{
                SourceAssetRegistry, SourceAssetRole,
            };
            let route = SourceAssetRegistry
                .route("Role", SourceAssetRole::Rights)
                .ok_or_else(|| anyhow!("missing role rights route"))?;
            for (name, bytes) in &original_payloads {
                if name.ends_with(route.suffix())
                    && let Some(uuid) = super::role_rights::ambiguous_adopted_field(bytes, base)
                {
                    anyhow::bail!(
                        "ambiguous main-configuration reference UUID {uuid} in role rights without an owner"
                    );
                }
            }
        }
    }
    let logical_records = records.len() + refused.len();
    let exported = export_direct_storage_rows_to_source(
        rows,
        records,
        source_profile,
        physical_entries,
        output_dir,
        overwrite,
        source_version,
        // The extended configuration is resolved through this module's
        // ExtensionContext base provider, not through the .cfe export's
        // foreign references.
        origin,
        write_dump_info,
    );
    let context = active();
    drop(guard);
    let mut report = exported?;
    let context = context.ok_or_else(|| anyhow!("the extension export context vanished"))?;
    let mut entries = std::mem::take(&mut report.storage.entries);
    for entry in &mut entries {
        if entry.disposition == StorageExportDisposition::Supported
            && entry
                .outputs
                .iter()
                .any(|output| output == "Configuration.xml")
            && let Some(reason) = context.diagnostic(&entry.logical_name)
        {
            // A known extension root may retain its known fields while an
            // unsupported controlled property makes the whole row fail.
            // Preserve that diagnostic XML, unlike an approximate body.
            entry.disposition = StorageExportDisposition::Failed;
            entry.message = Some(reason);
            continue;
        }
        if entry.disposition != StorageExportDisposition::Supported {
            context.explain_omission(entry);
            continue;
        }
        if let Err(error) = adjust_form_files(output_dir, entry, &context)
            .and_then(|()| adjust_predefined_files(output_dir, entry, &context, &original_payloads))
        {
            fail_outputs(output_dir, entry, error);
            continue;
        }
        if !adopted_rows.contains_key(&entry.logical_name) {
            continue;
        }
        if let Err(error) = project_outputs(output_dir, entry, &context) {
            fail_outputs(output_dir, entry, error);
        }
    }
    entries.extend(refused);
    // Successful projection only rewrites paths already in the writer's
    // receipt. Removal on a projection error is paired with a failed row;
    // a strict source caller cannot authorize that incomplete receipt.
    report.storage = StorageExportReport::from_parts(
        report.storage.source_profile.clone(),
        report.storage.physical_entries,
        logical_records,
        entries,
    );
    Ok(report)
}

fn fail_outputs(output_dir: &Path, entry: &mut StorageExportEntryReport, error: anyhow::Error) {
    entry.disposition = StorageExportDisposition::Failed;
    entry.message = Some(format!("{error:#}"));
    for output in std::mem::take(&mut entry.outputs) {
        // An approximate form or projection is never left as a successful output.
        let _ = std::fs::remove_file(output_dir.join(output));
    }
}

/// The reference indexes of the configuration the extensions of `database`
/// extend: the type ids and object ids of its metadata rows (the `Config`
/// table, one read of every row without a dot in its name).
pub(crate) fn fetch_base_indexes(
    sql: &SqlExec,
    database: &str,
    source_version: InfobaseConfigSourceVersion,
) -> Result<ResolvedIndexes> {
    let rows = super::fetch::fetch_metadata_rows(sql, database, "Config")
        .with_context(|| format!("failed to read the metadata rows of {database}"))?;
    Ok(base_indexes_from_rows(&rows, source_version))
}

/// The provider of [`fetch_base_indexes`] for an export to hand over: it reads
/// the rows when the export first asks and answers nothing when they cannot be
/// read (a reference to the extended configuration then stays an id).
#[doc(hidden)]
pub fn base_index_provider(
    sql: &SqlExec,
    database: &str,
    source_version: InfobaseConfigSourceVersion,
) -> BaseIndexProvider {
    let sql = sql.clone();
    let database = database.to_owned();
    Arc::new(move || fetch_base_indexes(&sql, &database, source_version).ok())
}

#[doc(hidden)]
pub struct BaseDescriptorSources {
    pub references: BTreeMap<String, String>,
    pub descriptors: BTreeMap<String, (PathBuf, Vec<u8>)>,
}

/// Read selected base descriptors using the same catalogue owner and type
/// indexes as the main-configuration exporter.
#[doc(hidden)]
pub fn read_base_descriptor_sources(
    sql: &SqlExec,
    database: &str,
    ids: &std::collections::BTreeSet<String>,
    version: InfobaseConfigSourceVersion,
) -> Result<BaseDescriptorSources> {
    let rows = super::fetch::fetch_metadata_rows(sql, database, "Config")?;
    let (audit, mut inputs) = super::audit_for_model(&rows, !ids.is_empty());
    let texts = audit.rows;
    let objects = super::refs::build_metadata_object_reference_indexes_with_inputs(&texts, &inputs);
    if ids.is_empty() {
        return Ok(BaseDescriptorSources {
            references: objects.references,
            descriptors: BTreeMap::new(),
        });
    }
    let types = super::build_extension_type_indexes(&texts);
    let forms = super::build_complete_form_source_reference_index(&texts);
    let templates = super::refs::build_template_source_reference_index_from_texts(&rows, &texts);
    // The base reader deliberately renders upgraded text. Only unchanged
    // text can use the prepared descriptor of the stored bytes.
    for input in inputs.values_mut() {
        input.selected = false;
    }
    let stored_by_name = rows
        .iter()
        .map(|row| (row.file_name.as_str(), row))
        .collect::<BTreeMap<_, _>>();
    let mut unchanged = BTreeMap::new();
    for row in texts.iter().filter(|row| ids.contains(&row.file_name)) {
        if let Some(input) = inputs.get_mut(&row.file_name)
            && input.select_text(&row.text)
            && let Some(source) = stored_by_name.get(row.file_name.as_str())
        {
            unchanged.insert(row.file_name.as_str(), source.binary_bytes()?);
        }
    }
    let plan = super::model_export::ModelPlan::from_inputs(&rows, &texts, version, false, inputs);
    let model = if plan.has_root() {
        let predefined_names = plan.predefined_body_file_names();
        let predefined_rows = if predefined_names.is_empty() {
            Vec::new()
        } else {
            super::fetch::fetch_config_rows(sql, database, "Config", &predefined_names)?
        };
        let legacy = super::model_export::LegacyNames {
            include_config_save: false,
            orphans: &super::OrphanDescriptors::default(),
            object_refs: &objects.references,
            type_index: &types.references,
            form_refs: &forms,
            template_refs: &templates,
        };
        let complete = plan.names_from_rows_alone(&texts);
        Some(super::model_export::ModelExport::build(
            plan,
            &rows,
            &texts,
            &predefined_rows,
            (!complete).then_some(&legacy),
            None,
            None,
        )?)
    } else {
        None
    };
    let descriptors = render_base_descriptors(model.as_ref(), &texts, ids, &unchanged)?;
    Ok(BaseDescriptorSources {
        references: objects.references,
        descriptors,
    })
}

pub(super) fn render_base_descriptors(
    model: Option<&super::model_export::ModelExport>,
    texts: &[super::MetadataTextRow],
    ids: &std::collections::BTreeSet<String>,
    unchanged: &BTreeMap<&str, std::borrow::Cow<'_, [u8]>>,
) -> Result<BTreeMap<String, (PathBuf, Vec<u8>)>> {
    use rayon::prelude::*;

    // Resolve against the complete index in parallel, but report a duplicate
    // or a failed conversion in exactly the order the storage supplied.
    let rendered = ibcmd_parallel::install_memory_bound_or_inline(|| {
        texts
            .par_iter()
            .filter(|row| ids.contains(&row.file_name))
            .map(|row| {
                let source =
                    model.and_then(|exporter| match unchanged.get(row.file_name.as_str()) {
                        Some(bytes) => exporter.export_row(row, bytes),
                        None => exporter.export_text_row(row),
                    });
                (row, source)
            })
            .collect::<Vec<_>>()
    });
    let mut descriptors = BTreeMap::new();
    for (row, source) in rendered {
        let source = source.transpose()?.with_context(|| {
            format!("cannot export the active base descriptor {}", row.file_name)
        })?;
        anyhow::ensure!(
            descriptors
                .insert(row.file_name.clone(), (source.relative_path, source.xml))
                .is_none(),
            "active base descriptor {} is ambiguous",
            row.file_name,
        );
    }
    anyhow::ensure!(
        ids.iter().all(|id| descriptors.contains_key(id)),
        "an active base descriptor is absent"
    );
    Ok(descriptors)
}

/// The indexes of [`fetch_base_indexes`] over metadata rows already read.
#[expect(private_interfaces, reason = "moved verbatim in #559; cleanup later")]
pub(crate) fn base_indexes_from_rows(
    rows: &[super::ConfigRow],
    source_version: InfobaseConfigSourceVersion,
) -> ResolvedIndexes {
    let texts = super::build_metadata_text_rows(rows);
    base_indexes_from_texts(&texts, source_version)
}

/// A closed declared base graph cannot silently lose a descriptor while it
/// is converted to the indexes used by the extension renderer.
pub(super) fn base_indexes_from_rows_checked(
    rows: &[super::ConfigRow],
    source_version: InfobaseConfigSourceVersion,
) -> Result<ResolvedIndexes> {
    let audit = super::build_metadata_text_rows_audited(rows);
    anyhow::ensure!(
        audit.rows.len() == rows.len() && audit.misses.is_empty(),
        "incomplete extension base metadata index"
    );
    Ok(base_indexes_from_texts(&audit.rows, source_version))
}

fn base_indexes_from_texts(
    texts: &[super::MetadataTextRow],
    source_version: InfobaseConfigSourceVersion,
) -> ResolvedIndexes {
    let types = super::build_extension_type_indexes(texts);
    let objects = super::refs::build_metadata_object_reference_indexes_from_texts(texts);
    let declarations = super::refs::build_metadata_field_declaration_index_from_texts(
        texts,
        &objects.references,
        &types.references,
        // Base rows are independent of the active extension, even for a shared UUID.
        None,
    );
    let table_fields = objects
        .references
        .iter()
        .filter_map(|(uuid, name)| {
            declarations
                .tables
                .get(name)
                .map(|fields| (uuid.to_ascii_lowercase(), fields.clone()))
        })
        .collect();
    let constant_type_patterns = texts
        .iter()
        .filter_map(|row| {
            if row.kind.as_deref() != Some("Constant") {
                return None;
            }
            let header = row.header.as_ref()?;
            let marker = format!("{{1,0,{}}}", header.uuid);
            let marker_start = row.text.find(&marker)?;
            let pattern = super::typed_metadata_value_pattern_before(&row.text, marker_start)?;
            let leaves = super::parse_metadata_type_pattern(pattern, &types.references)?;
            if leaves.is_empty() {
                return None;
            }
            Some((
                header.uuid.to_ascii_lowercase(),
                ibcmd_restructure::brace::parse_row(pattern.as_bytes()).ok()?,
            ))
        })
        .collect();
    let common_form_types = texts
        .iter()
        .filter(|row| row.kind.as_deref() == Some(ibcmd_schema::metadata_kind::COMMON_FORM_KIND))
        .filter_map(|row| {
            let uuid = &row.header.as_ref()?.uuid;
            let form_type = super::forms::parse_declared_form_type(&row.text, uuid)?;
            Some((uuid.to_ascii_lowercase(), form_type))
        })
        .collect();
    ResolvedIndexes {
        type_index: types.references,
        object_refs: objects.references,
        role_field_refs: super::refs::build_metadata_field_reference_index_from_texts(texts),
        table_fields,
        constant_type_patterns,
        common_form_types,
        compatibility_mode: super::refs::configuration_compatibility_mode_from_texts(
            texts,
            source_version,
        ),
        ..ResolvedIndexes::default()
    }
}

/// Lab aid: `IBCMD_RS_EXTENSION_NORMALIZED_ROWS_OUT=<dir>` writes the rows the
/// converters receive (adoption headers normalized) in the `--rows-dir` layout.
fn write_lab_normalized_rows(rows: &[super::ConfigRow]) -> Result<()> {
    let Some(dir) = std::env::var_os("IBCMD_RS_EXTENSION_NORMALIZED_ROWS_OUT")
        .filter(|value| !value.is_empty())
        .map(std::path::PathBuf::from)
    else {
        return Ok(());
    };
    std::fs::create_dir_all(&dir).with_context(|| format!("failed to create {}", dir.display()))?;
    for row in rows {
        let bytes = row.binary_bytes()?;
        let path = dir.join(format!("{}__part0.bin", row.file_name));
        std::fs::write(&path, bytes.as_ref())
            .with_context(|| format!("failed to write {}", path.display()))?;
    }
    Ok(())
}

/// A one-line account of a converter diagnostic (tokens only, no payload).
pub(crate) fn describe_diagnostic(
    diagnostic: &super::MetadataSourceExtractionDiagnostic,
) -> String {
    let mut text = format!(
        "{} (family {}, stage {}, signature {}",
        diagnostic.code,
        diagnostic.family,
        diagnostic.parser_stage,
        diagnostic.structural_signature
    );
    for (name, value) in [
        ("field", diagnostic.field_index),
        ("collection", diagnostic.collection_index),
        ("item", diagnostic.item_index),
    ] {
        if let Some(value) = value {
            text.push_str(&format!(", {name} {value}"));
        }
    }
    if let Some(role) = &diagnostic.collection_role {
        text.push_str(&format!(", role {role}"));
    }
    text.push(')');
    text
}

/// The normalized packed row of a descriptor that holds an adopted header.
struct NormalizedRow {
    packed: Vec<u8>,
    adopted: Vec<AdoptedHeader>,
    /// The row is the root `Configuration` record (`{2,...}`).
    is_root: bool,
    /// The outer Configuration UUID rather than its inner module-group UUID.
    root_identity: Option<String>,
}

/// Project adopted headers for the name index of a reference `.cfe`.
#[doc(hidden)]
pub fn normalize_adopted_descriptor_text(text: &str) -> Result<String> {
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    Ok(normalize_adopted_headers(body, HeaderTarget::ReferenceDecoder)?.text)
}

/// The parts of an adoption header that have no XML representation.
#[doc(hidden)]
#[derive(Clone, Debug)]
pub struct InheritedHeader {
    pub implicit_base: Option<String>,
    pub uncontrolled: Vec<String>,
}

/// Decode a reference row once. Never restore printed controls, since the
/// author may have deliberately removed them from the XML.
#[doc(hidden)]
pub fn normalize_reference_descriptor(
    text: &str,
) -> Result<(String, BTreeMap<String, InheritedHeader>)> {
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let normalized = normalize_adopted_headers(body, HeaderTarget::ReferenceDecoder)?;
    let mut inherited = BTreeMap::new();
    for header in normalized.adopted {
        let mut implicit_base = header.extended_object;
        let mut uncontrolled = Vec::new();
        for (guid, state) in header.properties {
            if state == STATE_NOT_CONTROLLED {
                uncontrolled.push(guid);
            } else if guid.eq_ignore_ascii_case(EXTENDED_OBJECT_PROPERTY) {
                implicit_base = None;
            }
        }
        if implicit_base.is_none() && uncontrolled.is_empty() {
            continue;
        }
        let entry = InheritedHeader {
            implicit_base,
            uncontrolled,
        };
        if inherited.insert(header.uuid, entry).is_some() {
            bail!("duplicate inherited header in reference descriptor");
        }
    }
    Ok((normalized.text, inherited))
}

/// Check the standalone CFE configuration root before using its manifest.
pub fn validate_cfe_root_descriptor(packed: &[u8], root_name: &str) -> Result<()> {
    let root = normalize_row(packed)
        .with_context(|| format!("CFE configuration root descriptor {root_name}"))?
        .context("CFE configuration root has no adopted header")?;
    if !root.is_root {
        bail!("CFE manifest identity {root_name} does not name a configuration root");
    }
    let identity = root
        .root_identity
        .context("CFE configuration root has no valid outer UUID")?;
    if !identity.eq_ignore_ascii_case(root_name) {
        bail!(
            "CFE manifest identity {root_name} does not match the root descriptor UUID {identity}"
        );
    }
    Ok(())
}

/// The same descriptor normalization as a full extension export, without
/// retaining unrequested bodies or producing an extension source tree.
pub(super) fn overlay_descriptors(
    rows: &mut BTreeMap<String, Vec<u8>>,
    batch: &super::form_overlay::Batch<'_>,
) -> Result<ExtensionGuard> {
    let mut headers = Vec::new();
    let mut root = None;
    for (name, bytes) in rows {
        let row = match batch.plain(name, bytes) {
            Some(plain) => normalize_plain(plain)?,
            None => normalize_row(bytes)?,
        };
        if let Some(row) = row {
            if row.is_root {
                root = row.adopted.first().map(|header| header.uuid.clone());
            }
            headers.extend(row.adopted);
            *bytes = row.packed;
        }
    }
    activate(ExtensionContext::new(headers).with_root_header(root))
}

fn normalize_row(packed: &[u8]) -> Result<Option<NormalizedRow>> {
    let Ok(plain) = inflate_raw_deflate(packed) else {
        return Ok(None);
    };
    normalize_plain(&plain)
}

fn normalize_plain(plain: &[u8]) -> Result<Option<NormalizedRow>> {
    let Ok(text) = std::str::from_utf8(plain) else {
        return Ok(None);
    };
    let (bom, body) = match text.strip_prefix('\u{feff}') {
        Some(rest) => ("\u{feff}", rest),
        None => ("", text),
    };
    let normalized = normalize_descriptor(body)?;
    if normalized.adopted.is_empty() {
        return Ok(None);
    }
    let is_root = normalized.text.trim_start().starts_with("{2,");
    let root_identity = if is_root {
        let text = normalized.text.trim();
        if scan_braced_end(text, 0) == Some(text.len()) {
            super::refs::configuration_root_envelope_identity(text)
        } else {
            None
        }
    } else {
        None
    };
    let packed = ibcmd_module_blob::deflate_raw(format!("{bom}{}", normalized.text).as_bytes())?;
    Ok(Some(NormalizedRow {
        packed,
        adopted: normalized.adopted,
        is_root,
        root_identity,
    }))
}

pub use ibcmd_restructure::descriptor::AdoptedObject;

/// The objects an extension image adopts: for every descriptor row named by the
/// uuid of its own first header, that header, when it is an adopted one.
/// Children (attributes, sections) sit in the same rows and are not listed.
pub fn adopted_objects(image: &StorageImage) -> Result<Vec<AdoptedObject>> {
    let plan = StorageExportPlan::from_image(image);
    let mut objects = Vec::new();
    for record in plan.records() {
        if record.logical_name().contains('.') {
            continue;
        }
        let payload = record.packed_payload().with_context(|| {
            format!(
                "failed to materialize storage record `{}`",
                record.logical_key()
            )
        })?;
        let Ok(plain) = inflate_raw_deflate(&payload) else {
            continue;
        };
        let Ok(text) = String::from_utf8(plain) else {
            continue;
        };
        let body = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let normalized = normalize_descriptor(body)
            .with_context(|| format!("descriptor row {}", record.logical_name()))?;
        let Some(first) = normalized.adopted.first() else {
            continue;
        };
        if !first.uuid.eq_ignore_ascii_case(record.logical_name()) {
            continue;
        }
        // A header no reader of ours can name is listed without a name: it is
        // still found by its uuids.
        let name = header_name(body, &first.uuid).unwrap_or_default();
        objects.push(AdoptedObject {
            row: record.logical_name().to_owned(),
            uuid: first.uuid.clone(),
            name,
            extends: first.extended_object.clone(),
        });
    }
    Ok(objects)
}

/// The quoted name that follows the identity `{1,0,<uuid>}` of a header.
fn header_name(text: &str, uuid: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let uuid = uuid.to_ascii_lowercase();
    let at = ["{1,0,", "{0,0,"].iter().find_map(|opening| {
        let identity = format!("{opening}{uuid}}}");
        lower.find(&identity).map(|at| at + identity.len())
    })?;
    let rest = text[at..].trim_start_matches(|c| c == ',' || WHITESPACE.contains(&c));
    let rest = rest.strip_prefix('"')?;
    let mut name = String::new();
    let mut chars = rest.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            if chars.peek() == Some(&'"') {
                chars.next();
                name.push('"');
                continue;
            }
            return Some(name);
        }
        name.push(c);
    }
    None
}

/// The first packed platform version whose forms declare the
/// data-composition-schema namespace at the root (`dcssch`). Evidence brackets
/// it: an extension in the 8.3.14 compatibility mode writes none, the modes
/// 8.3.21 and 8.3.24 write it. Where between the two the boundary lies is not
/// on record; 8.3.15 is assumed.
const FIRST_COMPATIBILITY_WITH_SCHEMA_NAMESPACE: u32 = 80315;

const SCHEMA_NAMESPACE_DECLARATION: &str =
    r#" xmlns:dcssch="http://v8.1c.ru/8.1/data-composition-system/schema""#;

/// The state column of an adopted owner's predefined items is not an ordinary
/// predefined-data property. Restore its XML after the shared body converter.
fn adjust_predefined_files(
    output_dir: &Path,
    entry: &StorageExportEntryReport,
    context: &ExtensionContext,
    packed_rows: &BTreeMap<String, Vec<u8>>,
) -> Result<()> {
    if entry.outputs.is_empty() {
        return Ok(());
    }
    let Some(uuid) =
        ibcmd_schema::metadata_record_upgrades::LegacyMetadataRecordLayout::predefined_row_owner(
            &entry.logical_name,
        )
    else {
        return Ok(());
    };
    if context.adopted(uuid).is_none()
        || !entry.outputs.iter().any(|output| {
            ibcmd_schema::metadata_record_upgrades::LegacyMetadataRecordLayout::is_predefined_output_path(output)
        })
    {
        return Ok(());
    }
    let packed = packed_rows
        .get(&entry.logical_name)
        .context("the adopted predefined items row is missing")?;
    let plain = inflate_raw_deflate(packed)?;
    let text = String::from_utf8(plain).context("predefined items row is not UTF-8")?;
    let states = ibcmd_dump_readers::extension::predefined::states(&text)?;
    for output in &entry.outputs {
        if !output.replace('\\', "/").ends_with("/Ext/Predefined.xml") {
            continue;
        }
        let path = output_dir.join(output);
        let xml =
            std::fs::read_to_string(&path).with_context(|| format!("failed to read {output}"))?;
        let projected = ibcmd_dump_readers::extension::predefined::rewrite(&xml, &states)?;
        std::fs::write(&path, projected.as_bytes())
            .with_context(|| format!("failed to write {output}"))?;
    }
    Ok(())
}

/// What the platform does to the form XML of an extension beyond what the
/// stored body states: the older shape of a form in an old compatibility mode
/// (no schema namespace on the root of `Ext/Form.xml`) and the completion of
/// items saved by an older platform (see [`form`]). The call types of an
/// adopted form and its base form are written with the form itself
/// and checked before the source asset is written.
fn adjust_form_files(
    output_dir: &Path,
    entry: &StorageExportEntryReport,
    context: &ExtensionContext,
) -> Result<()> {
    let adopted = entry
        .logical_name
        .strip_suffix(".0")
        .and_then(|uuid| context.adopted(uuid));
    let inherited_tables = adopted
        .and_then(|header| {
            let base = context.base_indexes()?;
            let uuid = header.extended_object.as_ref().unwrap_or(&header.uuid);
            base.form_sources.get(uuid)
        })
        .map(|source| {
            let bytes = std::fs::read(source).with_context(|| {
                format!("failed to read main form tables from {}", source.display())
            })?;
            ibcmd_form_writer::inherited_form_table_bindings(&bytes)
        })
        .transpose()?;
    let old_root = context
        .compatibility()
        .is_some_and(|compatibility| compatibility < FIRST_COMPATIBILITY_WITH_SCHEMA_NAMESPACE);
    for output in &entry.outputs {
        let normalized = output.replace('\\', "/");
        if !normalized.ends_with("/Ext/Form.xml") {
            continue;
        }
        if adopted.is_some()
            && let Some(reason) = context.form_event_error(&entry.logical_name)
        {
            bail!("{reason}");
        }
        let path = output_dir.join(output);
        let bytes = std::fs::read(&path).with_context(|| format!("failed to read {output}"))?;
        let text = String::from_utf8(bytes).with_context(|| format!("{output} is not UTF-8"))?;
        let mut adjusted = text.clone();
        if let Some(upgraded) = form::upgrade_items(&adjusted, inherited_tables.as_ref()) {
            adjusted = upgraded;
        }
        if old_root && !adjusted.contains("dcssch:") {
            adjusted = without_schema_namespace(&adjusted);
        }
        if adjusted != text {
            std::fs::write(&path, adjusted.as_bytes())
                .with_context(|| format!("failed to write {output}"))?;
        }
    }
    Ok(())
}

/// `text` without the schema namespace declaration on the `<Form>` root.
fn without_schema_namespace(text: &str) -> String {
    let Some(root_start) = text.find("<Form ") else {
        return text.to_owned();
    };
    let Some(root_length) = text[root_start..].find('>') else {
        return text.to_owned();
    };
    let root_end = root_start + root_length;
    let root = &text[root_start..root_end];
    format!(
        "{}{}{}",
        &text[..root_start],
        root.replacen(SCHEMA_NAMESPACE_DECLARATION, "", 1),
        &text[root_end..]
    )
}

/// Rewrites the object XML files one storage row produced.
fn project_outputs(
    output_dir: &Path,
    entry: &StorageExportEntryReport,
    context: &ExtensionContext,
) -> Result<()> {
    for output in &entry.outputs {
        if !output.ends_with(".xml") {
            continue;
        }
        let path = output_dir.join(output);
        let bytes = std::fs::read(&path).with_context(|| format!("failed to read {output}"))?;
        let text = String::from_utf8(bytes).with_context(|| format!("{output} is not UTF-8"))?;
        if !text.contains("<MetaDataObject") {
            continue;
        }
        let projected = project_object_xml(&text, context)
            .with_context(|| format!("failed to project {output}"))?;
        if projected != text {
            std::fs::write(&path, projected.as_bytes())
                .with_context(|| format!("failed to write {output}"))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_extension_rows_keep_the_output_and_decoder_diagnostics() {
        let context = ExtensionContext::new([]);
        let id = "10000000-0000-4000-8000-000000000001";
        context.note_diagnostic(id, "unsupported controlled property".to_owned());
        let mut entry = StorageExportEntryReport::failed_packed(
            id,
            id,
            1,
            16,
            format!("required source file not written [id={id}]"),
        );
        context.explain_omission(&mut entry);
        assert_eq!(entry.disposition, StorageExportDisposition::Failed);
        let message = entry.message.unwrap();
        assert!(message.contains(id) && message.contains("required source file not written"));
        assert!(message.contains("unsupported controlled property"));
    }

    #[test]
    fn controlled_common_form_type_does_not_inherit_the_base_declaration() {
        use super::super::DeclaredFormType::Ordinary;
        use ibcmd_format_schema::md_object::MdHeaderRevision;

        let form = "10000000-0000-4000-8000-000000000001";
        let base = "10000000-0000-4000-8000-000000000002";
        let guid = "e3331ed0-3854-478d-b6b5-4f14acdd6edb";
        let indexes = ResolvedIndexes {
            common_form_types: [(base.to_owned(), Ordinary)].into(),
            ..Default::default()
        };
        for (state, expected) in [("0", Some(Ordinary)), ("2", None), ("3", None)] {
            let header = adopted_header_from_fields(
                form,
                &["1", "1", guid, state, base, "0"],
                MdHeaderRevision::V3,
            )
            .unwrap();
            let indexes = indexes.clone();
            let provider: BaseIndexProvider = Arc::new(move || Some(indexes.clone()));
            let context = ExtensionContext::new([header]).with_base_provider(Some(provider));
            assert_eq!(
                context.inherited_common_form_type(form),
                expected,
                "{state}"
            );
        }
    }

    #[test]
    fn conflicting_uncontrolled_properties_are_rejected_before_root_projection() {
        let guid = properties::guid_for("Configuration", "DefaultRunMode").unwrap();
        let parse = |fields: &[&str]| {
            adopted_header_from_fields(
                NIL_UUID,
                fields,
                ibcmd_format_schema::md_object::MdHeaderRevision::V3,
            )
        };
        assert!(parse(&["1", "1", guid, "0", NIL_UUID, "0"]).is_ok());
        assert!(parse(&["1", "1", guid, "2", NIL_UUID, "0"]).is_ok());
        for (first, second) in [("0", "2"), ("3", "0")] {
            assert!(parse(&["1", "2", guid, first, guid, second, NIL_UUID, "0"]).is_err());
        }
        assert!(parse(&["1", "1", guid, "0", NIL_UUID, "1", guid, "3", "1"]).is_err());
        assert!(
            adopted_header_from_fields(
                NIL_UUID,
                &["1", "2", guid, "0", guid, "2"],
                ibcmd_format_schema::md_object::MdHeaderRevision::V1
            )
            .is_err()
        );
    }

    const ADOPTED_MODULE: &str = "{1,\r\n{12,\r\n{3,\r\n{1,0,eb50ccde-ac43-46b8-a693-56b559ca323a},\"Name\",\r\n{0},\"\",1,3,9595ddd6-e72c-47ad-a156-672db811628c,2,d5963243-262e-4398-b4d7-fb16d06484f6,3,c474bab9-d13a-4fbd-bfb0-9214d6dc2fde,2,640d7486-8abd-40aa-a244-2ed899b7225a,0},1,1,1,0,0,0,0,0},0}";

    #[test]
    fn the_schema_namespace_leaves_only_the_root() {
        let text = concat!(
            "<?xml version=\"1.0\"?>\r\n<Form xmlns=\"a\" xmlns:dcssch=\"http://v8.1c.ru/8.1/data-composition-system/schema\" version=\"2.20\">\r\n",
            "\t<Item xmlns:dcssch=\"http://v8.1c.ru/8.1/data-composition-system/schema\"/>\r\n</Form>"
        );
        let stripped = without_schema_namespace(text);
        assert!(stripped.contains("<Form xmlns=\"a\" version=\"2.20\">"));
        assert!(stripped.contains("<Item xmlns:dcssch="));
    }

    #[test]
    fn a_v4_adopted_descriptor_preserves_manual_checks_and_change_action() {
        const UUID: &str = "10000000-0000-4000-8000-0000000000a1";
        const PROP: &str = "5f0bd9b1-0000-4000-8000-0000000000a2";
        const BASE: &str = "10000000-0000-4000-8000-0000000000a3";
        let text = format!(
            "{{1,{{5,{{4,{{1,0,{UUID}}},\"Template\",{{0}},\"\",1,2,{PROP},2,{EXTENDED_OBJECT_PROPERTY},2,{BASE},1,{PROP},3,{{\"Pattern\"}},1,{PROP},1}},0,2}},0}}"
        );
        let normalized = normalize_descriptor(&text).unwrap();
        assert_eq!(normalized.adopted.len(), 1);
        let header = &normalized.adopted[0];
        assert_eq!(
            header.action_on_configuration_object_missing.xml_name(),
            "Warning"
        );
        assert_eq!(header.manual_check_properties, vec![PROP.to_owned()]);
        assert_eq!(
            header.action_on_configuration_extension_change_error,
            Some(ActionOnConfigurationExtensionChangeError::Ignore)
        );
        assert_eq!(
            header.properties,
            vec![
                (PROP.to_owned(), 2),
                (EXTENDED_OBJECT_PROPERTY.to_owned(), 2),
            ]
        );
        assert_eq!(header.added_values.len(), 1);
        let tree = ibcmd_restructure::brace::parse_row(normalized.text.as_bytes()).unwrap();
        let expected_header = ibcmd_restructure::brace::parse_row(
            format!("{{4,{{1,0,{UUID}}},\"Template\",{{0}},\"\",0,0,{NIL_UUID},0,0,3}}").as_bytes(),
        )
        .unwrap();
        assert_eq!(tree.at(&[1, 1]), Some(&expected_header));
        assert_eq!(
            tree.at(&[1, 3])
                .and_then(ibcmd_restructure::brace::Brace::as_atom),
            Some("2")
        );
        assert_eq!(
            normalize_reference_descriptor(&text).unwrap().0,
            normalized.text
        );
    }

    #[test]
    fn an_adopted_tail_becomes_the_ordinary_one() {
        let normalized = normalize_descriptor(ADOPTED_MODULE).unwrap();
        assert_eq!(normalized.adopted.len(), 1);
        let header = &normalized.adopted[0];
        assert_eq!(header.uuid, "eb50ccde-ac43-46b8-a693-56b559ca323a");
        assert_eq!(
            header.properties,
            vec![
                (EXTENDED_OBJECT_PROPERTY.to_owned(), 2),
                ("d5963243-262e-4398-b4d7-fb16d06484f6".to_owned(), 3),
                ("c474bab9-d13a-4fbd-bfb0-9214d6dc2fde".to_owned(), 2),
            ]
        );
        assert_eq!(
            header.extended_object.as_deref(),
            Some("640d7486-8abd-40aa-a244-2ed899b7225a")
        );
        assert!(header.added_values.is_empty());
        assert_eq!(
            normalized.text,
            "{1,\r\n{12,\r\n{3,\r\n{1,0,eb50ccde-ac43-46b8-a693-56b559ca323a},\"Name\",\r\n{0},\"\",0,0,00000000-0000-0000-0000-000000000000,0},1,1,1,0,0,0,0,0},0}"
        );
    }

    #[test]
    fn marker_two_ends_at_the_base_uuid_and_keeps_the_adoption() {
        let marker_two = ADOPTED_MODULE.replacen("{3,", "{2,", 1);
        let text = marker_two.replacen("7225a,0}", "7225a}", 1);
        let normalized = normalize_descriptor(&text).unwrap();
        assert_eq!(
            normalized.adopted,
            normalize_descriptor(ADOPTED_MODULE).unwrap().adopted
        );
        assert!(normalized.text.contains(&format!(",0,0,{NIL_UUID}}}")));
        let current = normalize_descriptor(ADOPTED_MODULE).unwrap().text;
        assert_eq!(normalize_adopted_descriptor_text(&text).unwrap(), current);
        assert_eq!(normalize_reference_descriptor(&text).unwrap().0, current);
        assert!(
            normalize_descriptor(&normalized.text)
                .unwrap()
                .adopted
                .is_empty()
        );

        for malformed in [
            marker_two,
            text.replacen("{2,", "{3,", 1),
            text.replacen("7225a}", "bad-id}", 1),
            text.replacen(",1,3,9595", ",1,4,9595", 1),
            text.replacen(",1,3,9595", &format!(",1,{},9595", usize::MAX), 1),
            ADOPTED_MODULE.replacen("7225a,0}", &format!("7225a,{}}}", usize::MAX), 1),
        ] {
            assert!(normalize_descriptor(&malformed).is_err(), "{malformed}");
            assert!(normalize_reference_descriptor(&malformed).is_err());
        }
    }

    #[test]
    fn an_ordinary_header_is_left_alone() {
        let text = "{1,{12,{3,{1,0,eb50ccde-ac43-46b8-a693-56b559ca323a},\"N\",{0},\"\",0,0,00000000-0000-0000-0000-000000000000,0},1}}";
        let normalized = normalize_descriptor(text).unwrap();
        assert!(normalized.adopted.is_empty());
        assert_eq!(normalized.text, text);
    }

    #[test]
    fn added_values_and_nested_headers_are_read() {
        let text = concat!(
            "{1,{2,{3,{1,0,98b71d7d-a47a-4538-aa66-3201fccbf890},\"C, \"\"q\"\"\",{0},\"a,b\",",
            "1,2,9595ddd6-e72c-47ad-a156-672db811628c,2,7d14f63a-87e8-4188-a28b-02da93f6bcbd,3,",
            "41f87891-ddd5-4e0f-a4f2-8039fb71981b,1,7d14f63a-87e8-4188-a28b-02da93f6bcbd,3,{\"#\",f5c65050-3bbb-11d5-b988-0050bae0a95d,{\"Pattern\",{\"#\",2064b508-2456-409c-b230-603228757b20}}}},",
            "{3,{1,0,523d19b5-0dd0-4377-9e32-3b28b327d814},\"A\",{0},\"\",1,1,b1053250-abe6-11d4-9434-004095e12fc7,2,00000000-0000-0000-0000-000000000000,0}}}"
        );
        let normalized = normalize_descriptor(text).unwrap();
        assert_eq!(normalized.adopted.len(), 2);
        assert_eq!(normalized.adopted[0].added_values.len(), 1);
        assert_eq!(
            normalized.adopted[0].added_values[0].2,
            "{\"#\",f5c65050-3bbb-11d5-b988-0050bae0a95d,{\"Pattern\",{\"#\",2064b508-2456-409c-b230-603228757b20}}}"
        );
        assert_eq!(normalized.adopted[1].extended_object, None);
        assert!(!normalized.text.contains("b1053250"));
        assert_eq!(
            normalized
                .text
                .matches(",0,0,00000000-0000-0000-0000-000000000000,0}")
                .count(),
            2
        );
    }

    #[test]
    fn notify_state_is_accepted_only_for_the_extended_object() {
        let text = ADOPTED_MODULE.replacen(
            &format!("{EXTENDED_OBJECT_PROPERTY},{STATE_RECORDED}"),
            &format!("{EXTENDED_OBJECT_PROPERTY},{STATE_NOTIFY}"),
            1,
        );
        let header = normalize_descriptor(&text).unwrap().adopted.remove(0);
        assert!(
            header
                .properties
                .contains(&(EXTENDED_OBJECT_PROPERTY.to_owned(), STATE_NOTIFY))
        );

        let baseline = normalize_descriptor(ADOPTED_MODULE)
            .unwrap()
            .adopted
            .remove(0);
        let other = baseline
            .properties
            .iter()
            .find(|(id, state)| id != EXTENDED_OBJECT_PROPERTY && *state == STATE_RECORDED)
            .unwrap()
            .0
            .as_str();
        let invalid = ADOPTED_MODULE.replacen(
            &format!("{other},{STATE_RECORDED}"),
            &format!("{other},{STATE_NOTIFY}"),
            1,
        );
        assert!(normalize_descriptor(&invalid).is_err());
    }

    #[test]
    fn an_unknown_belonging_is_refused() {
        let text = "{1,{3,{1,0,eb50ccde-ac43-46b8-a693-56b559ca323a},\"N\",{0},\"\",5,0,00000000-0000-0000-0000-000000000000,0}}";
        assert!(normalize_descriptor(text).is_err());
        let id = "eb50ccde-ac43-46b8-a693-56b559ca323a";
        let packed = ibcmd_module_blob::deflate_raw(text.as_bytes()).unwrap();
        let error = validate_cfe_root_descriptor(&packed, id).unwrap_err();
        assert!(error.to_string().contains(id), "{error:#}");
        assert!(format!("{error:#}").contains("invalid md header in descriptor row"));
    }

    #[test]
    fn cfe_root_descriptor_must_match_manifest_configuration_identity() {
        let packed = include_bytes!(
            "../../../../../tests/fixtures/native-evidence/extension-empty/rows/6a5f6dac-3040-4142-b853-482f745e1e4b.bin"
        );
        assert!(
            validate_cfe_root_descriptor(packed, "6a5f6dac-3040-4142-b853-482f745e1e4b").is_ok()
        );
        assert!(
            validate_cfe_root_descriptor(packed, "6A5F6DAC-3040-4142-B853-482F745E1E4B").is_ok()
        );
        for wrong in [
            "efc14f05-e4ab-4235-8c63-9082143c3ca9",
            "3bb3cd0d-9a33-4347-a696-a171c77bee19",
        ] {
            assert!(
                validate_cfe_root_descriptor(packed, wrong)
                    .unwrap_err()
                    .to_string()
                    .contains("does not match the root descriptor UUID")
            );
        }
        let mut trailing = ibcmd_module_blob::inflate_raw(packed).unwrap();
        trailing.extend_from_slice(b"{}");
        let packed = ibcmd_module_blob::deflate_raw(&trailing).unwrap();
        assert!(
            validate_cfe_root_descriptor(&packed, "6a5f6dac-3040-4142-b853-482f745e1e4b").is_err()
        );
    }

    /// The extension context is process-wide, and the ordinary converters read
    /// it: a test that runs an extension export beside the other tests of this
    /// process would turn some of them into extension conversions. Such a test
    /// runs again alone in a child process (`test` is its name in the crate);
    /// this returns `false` in the parent, whose verdict is the child's, and
    /// `true` where the body is to run.
    fn alone(test: &str) -> bool {
        const CHILD: &str = "IBCMD_RS_ISOLATED_EXTENSION_TEST";
        if std::env::var_os(CHILD).is_some() {
            return true;
        }
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test, "--test-threads=1", "--nocapture"])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{test} failed alone:
{stdout}
{}",
            String::from_utf8_lossy(&output.stderr)
        );
        false
    }

    #[test]
    fn a_2_20_dump_checks_the_down_converted_events() -> Result<()> {
        if !alone("mssql_dump::extension::tests::a_2_20_dump_checks_the_down_converted_events") {
            return Ok(());
        }
        let _engine = ibcmd_cancel::engine();
        let out =
            std::env::temp_dir().join(format!("ibcmd-adopted-events-{}", uuid::Uuid::new_v4()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&out);
        use ibcmd_form_writer::form::load_8_5_1::{
            down_convert_xml_2_21_form, up_convert_form_body_8_5_1,
        };

        let source = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.21">
    <AutoCommandBar name="FormCommandBar" id="-1"/>
    <Events><Event name="OnOpen">Keep</Event></Events>
    <ChildItems>
        <UsualGroup name="Clickable" id="1">
            <ExtendedTooltip name="ClickableExtendedTooltip" id="2"/>
            <Events>
                <Event name="Click">GroupClick</Event>
            </Events>
        </UsualGroup>
    </ChildItems>
    <Attributes/>
</Form>"#;
        let (source, facts) = down_convert_xml_2_21_form(source, None, None)?;
        let raw = ibcmd_form_writer::compile_native_form_body_through(
            source.as_bytes(),
            None,
            None,
            None,
        )?;
        let body = up_convert_form_body_8_5_1(&raw, &facts)?;
        let original = ibcmd_form_body::parse_form_body_plain(&body)?;
        assert!(
            ibcmd_form_body::adoption_without_base_form(&original.layout)?
                .stored_events
                .iter()
                .any(|event| event.handler == "GroupClick")
        );

        let bad = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
        let good = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
        let mut records = Vec::new();
        // A well-framed stored handler with whitespace is dropped by the XML reader.
        for (uuid, name, body) in [
            (bad, "Broken", body.replace("Keep", "Bad Handler")),
            (good, "Good", body),
        ] {
            let descriptor = format!(
                r##"{{1,{{4,{{14,{{3,{{1,0,{uuid}}},"{name}",{{1,"en","{name}"}},"",1,0,{NIL_UUID},0}},0,1,{{2,{{"#",1708fdaa-cbce-4289-b373-07a5a74bee91,1}},{{"#",1708fdaa-cbce-4289-b373-07a5a74bee91,2}}}},0}},{{0}},{{0}},0}},0}}"##
            );
            for (key, plain) in [(uuid.to_owned(), descriptor), (format!("{uuid}.0"), body)] {
                let packed = ibcmd_module_blob::deflate_raw(plain.as_bytes())?;
                records.push((
                    DirectStorageExportRecord {
                        logical_name: key.clone(),
                        logical_key: key,
                        part_count: 1,
                        packed_bytes: packed.len(),
                    },
                    packed,
                ));
            }
        }
        let report = export_extension_records_to_source(
            records,
            SourceOrigin::Standalone,
            None,
            4,
            &out,
            false,
            InfobaseConfigSourceVersion::V2_20,
            None,
            false,
        )?;
        assert_eq!(report.storage.failed, 1, "{:?}", report.storage.entries);
        let failed = report
            .storage
            .entries
            .iter()
            .find(|e| e.logical_name == format!("{bad}.0"))
            .unwrap();
        assert_eq!(failed.disposition, StorageExportDisposition::Failed);
        assert!(failed.outputs.is_empty());
        let message = failed.message.as_deref().unwrap();
        assert!(
            message.contains("missing stored event") && message.contains("Bad Handler"),
            "{message}"
        );
        let removed = Path::new("CommonForms/Broken/Ext/Form.xml");
        assert!(
            report
                .source_receipt
                .as_ref()
                .unwrap()
                .paths
                .contains(removed)
        );
        assert!(!out.join(removed).exists());
        let xml = std::fs::read_to_string(out.join("CommonForms/Good/Ext/Form.xml"))?;
        assert!(
            xml.contains(r#"<Event name="OnOpen" callType="Before">Keep</Event>"#)
                && !xml.contains("GroupClick"),
            "{xml}"
        );
        Ok(())
    }

    #[test]
    fn active_unrelated_context_keeps_ordinary_v76_addressed_refusals() {
        if !alone(
            "mssql_dump::extension::tests::active_unrelated_context_keeps_ordinary_v76_addressed_refusals",
        ) {
            return;
        }
        let _engine = ibcmd_cancel::engine();

        use crate::mssql_dump::configuration_interface_pair_tests::{fixture, physical, tuple_mut};
        use ibcmd_metadata_model::metadata_model::brace::Brace;

        let (original, context) = fixture("2.21", "Taxi", true);
        assert!(physical(&original, &context, InfobaseConfigSourceVersion::V2_21).is_ok());
        let active = activate(ExtensionContext::new(std::iter::empty())).unwrap();
        assert!(super::active().is_some());
        assert!(physical(&original, &context, InfobaseConfigSourceVersion::V2_20).is_err());
        let mut malformed = original.clone();
        tuple_mut(&mut malformed)[38] = Brace::num(0);
        tuple_mut(&mut malformed)[62] = Brace::num(6);
        for version in [
            InfobaseConfigSourceVersion::V2_20,
            InfobaseConfigSourceVersion::V2_21,
        ] {
            assert!(physical(&malformed, &context, version).is_err());
        }
        drop(active);
        assert!(super::active().is_none());
        assert!(physical(&original, &context, InfobaseConfigSourceVersion::V2_21).is_ok());
    }

    /// The extension `_ДемоПустоеРасширение` of the БСП 8.3.27 and the БСП 8.5
    /// demonstration bases: the same two rows in both, and the tree each
    /// platform's own `config export --extension` wrote for them
    /// (`tests/fixtures/native-evidence/extension-empty/`). 8.5 prints two
    /// empty captions after the version; the tree is otherwise the same.
    #[test]
    fn the_empty_extension_exports_to_the_native_tree_of_both_platforms() {
        if !alone(
            "mssql_dump::extension::tests::the_empty_extension_exports_to_the_native_tree_of_both_platforms",
        ) {
            return;
        }
        use crate::mssql_dump::cas::{CasHash, CasStorageRow, resolve_cas_storage_image};
        use crate::mssql_extension_stage::{
            ConfigInfoIdentity, ExtensionStageRow, generate_configinfo_manifest,
        };
        use flate2::{Compression, write::DeflateEncoder};
        use std::io::Write as _;

        // The isolated child still uses the engine's shared global-state lock.
        let _engine = ibcmd_cancel::engine();

        const ROOT: &str = "6a5f6dac-3040-4142-b853-482f745e1e4b";
        const LANGUAGE: &str = "efc14f05-e4ab-4235-8c63-9082143c3ca9";
        let rows: [(&str, &[u8]); 2] = [
            (
                ROOT,
                include_bytes!(
                    "../../../../../tests/fixtures/native-evidence/extension-empty/rows/6a5f6dac-3040-4142-b853-482f745e1e4b.bin"
                ),
            ),
            (
                LANGUAGE,
                include_bytes!(
                    "../../../../../tests/fixtures/native-evidence/extension-empty/rows/efc14f05-e4ab-4235-8c63-9082143c3ca9.bin"
                ),
            ),
        ];
        let identity = ConfigInfoIdentity {
            storage_format: 80_324,
            configuration_id: uuid::Uuid::parse_str(ROOT).unwrap(),
            descriptor: Vec::new(),
            features: Vec::new(),
        };
        let stage = rows
            .iter()
            .map(|(name, packed)| ExtensionStageRow::new(*name, packed.to_vec()))
            .collect::<Vec<_>>();
        let manifest = generate_configinfo_manifest(&identity, &stage).unwrap();
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&manifest).unwrap();
        let packed_manifest = encoder.finish().unwrap();
        let root_hash = CasHash::for_packed_bytes(&packed_manifest);
        let mut cas = vec![CasStorageRow::new(root_hash, packed_manifest)];
        cas.extend(rows.iter().map(|(_, packed)| {
            CasStorageRow::new(CasHash::for_packed_bytes(packed), packed.to_vec())
        }));
        let image = resolve_cas_storage_image(root_hash, cas).unwrap();

        let native_8_3_27: [(&str, &[u8]); 3] = [
            (
                "Configuration.xml",
                include_bytes!(
                    "../../../../../tests/fixtures/native-evidence/extension-empty/native-8.3.27/Configuration.xml"
                ),
            ),
            (
                "ConfigDumpInfo.xml",
                include_bytes!(
                    "../../../../../tests/fixtures/native-evidence/extension-empty/native-8.3.27/ConfigDumpInfo.xml"
                ),
            ),
            (
                "Languages/Русский.xml",
                include_bytes!(
                    "../../../../../tests/fixtures/native-evidence/extension-empty/native-8.3.27/Language.xml"
                ),
            ),
        ];
        let native_8_5_1: [(&str, &[u8]); 3] = [
            (
                "Configuration.xml",
                include_bytes!(
                    "../../../../../tests/fixtures/native-evidence/extension-empty/native-8.5.1/Configuration.xml"
                ),
            ),
            (
                "ConfigDumpInfo.xml",
                include_bytes!(
                    "../../../../../tests/fixtures/native-evidence/extension-empty/native-8.5.1/ConfigDumpInfo.xml"
                ),
            ),
            (
                "Languages/Русский.xml",
                include_bytes!(
                    "../../../../../tests/fixtures/native-evidence/extension-empty/native-8.5.1/Language.xml"
                ),
            ),
        ];
        for (version, native) in [
            (InfobaseConfigSourceVersion::V2_20, native_8_3_27),
            (InfobaseConfigSourceVersion::V2_21, native_8_5_1),
        ] {
            let out = std::env::temp_dir().join(format!(
                "ibcmd-extension-empty-{}-{}",
                std::process::id(),
                version.as_str()
            ));
            let _scratch = crate::test_scratch::TestScratch::adopt(&out);
            let _ = std::fs::remove_dir_all(&out);
            let report = export_extension_image_to_source(&image, &out, version, None).unwrap();
            assert_eq!((report.storage.failed, report.storage.opaque), (0, 0));
            for (path, expected) in native {
                let written = std::fs::read(out.join(path)).unwrap_or_default();
                assert!(
                    written == expected,
                    "{path} of the {} tree differs from the native one",
                    version.as_str()
                );
            }
            let _ = std::fs::remove_dir_all(&out);

            // A file export consumes the same rows, but validates configinfo
            // and does not invent the database export's ConfigDumpInfo.xml.
            let entries = || {
                let mut entries = rows
                    .iter()
                    .map(|(name, bytes)| (name.to_string(), bytes.to_vec()))
                    .collect::<Vec<_>>();
                entries.push((
                    "configinfo".to_owned(),
                    ibcmd_module_blob::deflate_raw(&manifest).unwrap(),
                ));
                entries
            };
            let report = super::export_extension_entries_to_source(
                "storage:cfe-test",
                entries(),
                &out,
                false,
                version,
            )
            .unwrap();
            assert_eq!((report.storage.failed, report.storage.opaque), (0, 0));
            assert_eq!(report.files_written, 2);
            assert!(!out.join("ConfigDumpInfo.xml").exists());
            for (path, expected) in native {
                if path == "ConfigDumpInfo.xml" {
                    continue;
                }
                assert_eq!(std::fs::read(out.join(path)).unwrap(), expected);
            }
            let _ = std::fs::remove_dir_all(&out);
            let mut changed = entries();
            changed[0].1.push(0);
            let error = super::export_extension_entries_to_source(
                "storage:cfe-test",
                changed,
                &out,
                false,
                version,
            )
            .unwrap_err();
            assert!(error.to_string().contains("SHA-1 differs"), "{error:#}");
            assert!(
                !out.exists(),
                "invalid manifests must fail before publishing a tree"
            );
            let mut missing = entries();
            missing.remove(0);
            assert!(
                super::export_extension_entries_to_source(
                    "storage:cfe-test",
                    missing,
                    &out,
                    false,
                    version,
                )
                .unwrap_err()
                .to_string()
                .contains("maps missing row")
            );
            let mut extra = entries();
            extra.push(("unmapped".to_owned(), Vec::new()));
            assert!(
                super::export_extension_entries_to_source(
                    "storage:cfe-test",
                    extra,
                    &out,
                    false,
                    version,
                )
                .unwrap_err()
                .to_string()
                .contains("absent from configinfo")
            );
            let wrong_identity = ConfigInfoIdentity {
                configuration_id: uuid::Uuid::parse_str(LANGUAGE).unwrap(),
                ..identity.clone()
            };
            let wrong_manifest = generate_configinfo_manifest(&wrong_identity, &stage).unwrap();
            let mut wrong_root = entries();
            wrong_root.last_mut().unwrap().1 =
                ibcmd_module_blob::deflate_raw(&wrong_manifest).unwrap();
            assert!(
                super::export_extension_entries_to_source(
                    "storage:cfe-test",
                    wrong_root,
                    &out,
                    false,
                    version,
                )
                .unwrap_err()
                .to_string()
                .contains("does not name a configuration root")
            );
            assert!(!out.exists());
        }
    }

    /// The objects an extension adopts are read off the descriptor rows without
    /// an export: the upstream case `adopted/catalog_modules` adopts one
    /// catalog, mapped to the configuration's by uuid; the empty extension
    /// adopts nothing.
    #[test]
    fn the_objects_an_extension_adopts_are_listed_off_its_rows() {
        let root = std::env::var_os("IBCMD_UPSTREAM_FIXTURES")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("..")
                    .join("..")
                    .join("tests/fixtures/external")
            });
        let dir = root.join("adopted/catalog_modules");
        if !dir.is_dir() {
            eprintln!(
                "upstream extension fixtures are not present at {}",
                root.display()
            );
            return;
        }
        let image = upstream_image(&dir).unwrap();
        let objects = adopted_objects(&image).unwrap();
        let catalog = objects
            .iter()
            .find(|object| object.name == "Справочник")
            .unwrap_or_else(|| panic!("the catalog is not listed: {objects:?}"));
        assert_eq!(catalog.uuid, "e0000000-0000-4000-8000-000000000002");
        assert_eq!(
            catalog.extends.as_deref(),
            Some("b0000000-0000-4000-8000-000000000002")
        );
        assert_eq!(catalog.row, catalog.uuid);
    }

    #[test]
    fn a_header_name_is_read_with_its_quotes() {
        let text =
            "{3, {1,0,0B3FA0EF-9968-11F1-8F4F-00E04C680093}, \"Имя \"\"в кавычках\"\"\", {0}";
        assert_eq!(
            header_name(text, "0b3fa0ef-9968-11f1-8f4f-00e04c680093").as_deref(),
            Some("Имя \"в кавычках\"")
        );
        assert_eq!(
            header_name(text, "00000000-0000-0000-0000-000000000000"),
            None
        );
        // the older spelling of a language
        let older = "{1, {0,0,0b3fa0ef-9968-11f1-8f4f-00e04c680093},\"Русский\",{0}";
        assert_eq!(
            header_name(older, "0b3fa0ef-9968-11f1-8f4f-00e04c680093").as_deref(),
            Some("Русский")
        );
    }

    /// Platform-made fixtures of upstream PR 387 (`tests/fixtures/external`,
    /// present once that PR is merged, or named by `IBCMD_UPSTREAM_FIXTURES`):
    /// an extension as a `.cfe` container beside the tree the 8.3.27.2214
    /// platform dumped for it. These are the cases the extension export equals
    /// byte for byte. Each was set apart by a probe that changes one value, so
    /// they tell apart what the two BSP extensions of the first corpus could
    /// not (the code type and length ids of a catalog, the write mode and
    /// periodicity of a register, the default roles and the managed
    /// application module of the root, the members 3, 21 and 49 of the root
    /// tuple).
    const UPSTREAM_MATCHING_CASES: [&str; 22] = [
        "extension_roots/values",
        "extension_roots/spellings",
        "extension_roots/modules",
        "extension_roots/roles",
        "extension_roots/values_v85",
        "adopted/props_all",
        "adopted/props_b0",
        "adopted/props_b1",
        "adopted/props_b2",
        "adopted/module_all",
        "adopted/module_b0",
        "adopted/module_b1",
        "adopted/module_b2",
        "adopted/catalog_modules",
        "adopted/catalog_object_module",
        "adopted/document_children",
        "adopted/form_events",
        "adopted/form_events_shared",
        "adopted/role",
        "adopted/subscription",
        "adopted/kinds",
        "adopted/foreign_links",
    ];

    /// The other upstream cases: each fails closed or differs, and is listed in
    /// `docs/extensions/parity.md` (predefined items and exchange plan content
    /// of an adopted object, widened types with a check value, and a container
    /// whose CAS content is missing).
    const UPSTREAM_OPEN_CASES: [&str; 4] = [
        "adopted/predefined",
        "adopted/exchange_plan",
        "adopted/widened",
        "extension_roots/unknown_property",
    ];

    /// The storage image of the `.cfe` container of an upstream case.
    fn upstream_image(dir: &std::path::Path) -> Result<StorageImage, String> {
        use crate::mssql_dump::cas::{CasHash, CasStorageRow, resolve_cas_storage_image};
        use ibcmd_core::artifact::StorageProfileId;
        use ibcmd_core::limits::ResourceLimits;

        let cfe = std::fs::read(dir.join("input.cfe")).map_err(|error| error.to_string())?;
        let archive = ibcmd_cf::archive::decode_packed_archive(
            std::io::Cursor::new(cfe),
            ResourceLimits::default(),
            StorageProfileId::parse("storage:cfe").unwrap(),
        )
        .map_err(|error| error.to_string())?;
        let mut root_hash = None;
        let mut rows = Vec::new();
        for entry in archive.entries() {
            let packed = entry.payload().to_vec();
            let hash = CasHash::for_packed_bytes(&packed);
            if entry.name() == "configinfo" {
                root_hash = Some(hash);
            }
            rows.push(CasStorageRow::new(hash, packed));
        }
        let root_hash = root_hash.ok_or("the container has no configinfo")?;
        resolve_cas_storage_image(root_hash, rows).map_err(|error| error.to_string())
    }

    /// The files of the case that our export does not reproduce (an empty list
    /// when the case matches), or a reason the case could not be run.
    fn upstream_case_differences(
        root: &std::path::Path,
        case: &str,
    ) -> Result<Vec<String>, String> {
        let dir = root.join(case);
        let image = upstream_image(&dir)?;

        let _engine = ibcmd_cancel::engine();
        let out = std::env::temp_dir().join(format!(
            "ibcmd-upstream-{}-{}",
            std::process::id(),
            case.replace('/', "-")
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&out);
        let _ = std::fs::remove_dir_all(&out);
        export_extension_image_to_source(&image, &out, InfobaseConfigSourceVersion::V2_20, None)
            .map_err(|error| format!("{error:#}"))?;

        // The dump info compares with its version stamps blanked, as elsewhere.
        fn blanked(bytes: &[u8]) -> String {
            let text = String::from_utf8_lossy(bytes);
            let mut result = String::new();
            let mut rest: &str = &text;
            while let Some(at) = rest.find("configVersion=\"") {
                result.push_str(&rest[..at + 15]);
                rest = &rest[at + 15..];
                rest = &rest[rest.find('"').unwrap_or(0)..];
            }
            result.push_str(rest);
            result
        }
        let mut differing = Vec::new();
        let mut stack = vec![dir.clone()];
        while let Some(current) = stack.pop() {
            for entry in std::fs::read_dir(&current).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let relative = path.strip_prefix(&dir).unwrap().to_owned();
                if relative == std::path::Path::new("input.cfe") {
                    continue;
                }
                let expected = std::fs::read(&path).unwrap();
                let ours = std::fs::read(out.join(&relative)).ok();
                let same = match &ours {
                    Some(ours) if relative.ends_with("ConfigDumpInfo.xml") => {
                        blanked(ours) == blanked(&expected)
                    }
                    Some(ours) => *ours == expected,
                    None => false,
                };
                if !same {
                    differing.push(relative.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        let _ = std::fs::remove_dir_all(&out);
        differing.sort();
        Ok(differing)
    }

    #[test]
    fn the_export_equals_the_platform_dumps_of_the_upstream_fixtures() {
        if !alone(
            "mssql_dump::extension::tests::the_export_equals_the_platform_dumps_of_the_upstream_fixtures",
        ) {
            return;
        }
        let root = std::env::var_os("IBCMD_UPSTREAM_FIXTURES")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("..")
                    .join("..")
                    .join("tests/fixtures/external")
            });
        if !root.join("adopted").is_dir() {
            eprintln!(
                "upstream extension fixtures are not present at {}",
                root.display()
            );
            return;
        }
        let mut failures = Vec::new();
        for case in UPSTREAM_MATCHING_CASES {
            match upstream_case_differences(&root, case) {
                Ok(differing) if differing.is_empty() => {}
                Ok(differing) => failures.push(format!("{case}: {differing:?}")),
                Err(reason) => failures.push(format!("{case}: {reason}")),
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
        for case in UPSTREAM_OPEN_CASES {
            eprintln!(
                "open upstream case {case}: {:?}",
                upstream_case_differences(&root, case)
            );
        }
    }

    #[test]
    fn reference_descriptor_treats_state_0_extended_object_as_implicit_base() {
        let uuid = "00000000-0000-4000-8000-00000000001e";
        let base = "00000000-0000-4000-8000-000000000028";
        let state_0 = format!(
            "{{1,{{3,{{1,0,{uuid}}},\"Item\",{{0}},\"\",1,1,{EXTENDED_OBJECT_PROPERTY},0,{base},0}},0}}"
        );
        let (_, implicit_0) = normalize_reference_descriptor(&state_0).unwrap();
        assert_eq!(implicit_0[uuid].implicit_base.as_deref(), Some(base));
        assert_eq!(implicit_0[uuid].uncontrolled, [EXTENDED_OBJECT_PROPERTY]);

        let state_2 = format!(
            "{{1,{{3,{{1,0,{uuid}}},\"Item\",{{0}},\"\",1,1,{EXTENDED_OBJECT_PROPERTY},2,{base},0}},0}}"
        );
        let (_, implicit_2) = normalize_reference_descriptor(&state_2).unwrap();
        assert!(implicit_2.is_empty());

        // An explicit base and a hidden property can coexist in the same header.
        let aux = "98388ad1-7b6f-4049-bfdb-02b3e3789cdc";
        let mixed = state_2.replace(
            &format!(",1,{EXTENDED_OBJECT_PROPERTY},2,"),
            &format!(",2,{EXTENDED_OBJECT_PROPERTY},2,{aux},0,"),
        );
        let (_, inherited) = normalize_reference_descriptor(&mixed).unwrap();
        assert_eq!(inherited[uuid].implicit_base, None);
        assert_eq!(inherited[uuid].uncontrolled, [aux]);
    }
}
