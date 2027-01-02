//! A single packed Config row delta, using the CF overlay form writer.

use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use crate::adapters::mssql_legacy::LEGACY_MSSQL_STORAGE_PROFILE_ID;
use anyhow::{Context, Result, ensure};
use clap::Subcommand;
use flate2::{Compression, write::DeflateEncoder};
use ibcmd_cf::{
    archive::decode_packed_archive,
    payload::{PayloadDecodeError, PayloadDecoder, PayloadEncoding, decode_payload},
};
use ibcmd_core::artifact::StorageProfileId;
use ibcmd_core::limits::{ResourceLimitError, ResourceLimits};
use ibcmd_core::storage::{
    CompressionKind, MultipartIdentity, OpaqueStorageMetadata, StorageEntry, StorageKey,
    StorageName, StorageOrigin, StoragePayloads, StorageProvenance,
};
use ibcmd_form_schema::embedded_spreadsheet::FORM_NAMESPACE;
use ibcmd_xml::{
    AttributeKind, XmlNode, XmlReader,
    source_tree::{SourceEntry, SourcePath, SourceTree, publish_new},
};

#[derive(Debug, Subcommand)]
pub enum RowsCommand {
    /// Rebuild a changed managed form from complete XML. Omitted properties reset to defaults.
    Overlay {
        /// Directory containing the original packed Config rows.
        #[arg(long)]
        rows_dir: PathBuf,
        /// CF or CFE supplying metadata names, types and missing form pictures.
        #[arg(long, value_name = "FILE")]
        base_cf: Option<PathBuf>,
        /// Existing managed form body and its complete Designer XML.
        #[arg(long, value_name = "UUID.0=FILE")]
        form_xml: String,
        /// New directory for the replacement row only.
        #[arg(long)]
        rows_out: PathBuf,
        /// Platform release or build matching the Designer XML version.
        #[arg(long, value_parser=crate::platform::parse_flag)]
        platform: crate::platform::PlatformSpec,
    },
}

fn check_form(xml: &[u8], version: &str) -> Result<()> {
    let document = XmlReader::from_slice(xml)?;
    let root = document.root();
    ensure!(
        root.name().raw() == "Form"
            && root
                .attributes()
                .iter()
                .any(|a| matches!(a.kind(), AttributeKind::Namespace(None))
                    && a.value() == FORM_NAMESPACE),
        "expected managed Form.xml in the logform namespace"
    );
    ensure!(
        root.attributes().iter().any(
            |a| matches!(a.kind(), AttributeKind::Ordinary(name) if name.raw() == "version")
                && a.value() == version
        ),
        "Form.xml does not match platform XML version {version}"
    );
    // The writer matches path suffixes such as Form/AutoTitle. A second
    // Form at any depth could therefore overwrite the root properties.
    let mut pending = vec![root];
    while let Some(parent) = pending.pop() {
        for node in parent.children() {
            if let XmlNode::Element(child) = node {
                ensure!(child.name().local() != "Form", "nested Form property scope");
                pending.push(child);
            }
        }
    }
    // The overlay writer dispatches by local name. A foreign property
    // must not override a property in the managed form namespace.
    let mut auto_title_seen = false;
    for node in root.children() {
        let XmlNode::Element(child) = node else {
            continue;
        };
        ensure!(
            child.name().prefix().is_none()
                && !child.attributes().iter().any(|a| {
                    matches!(a.kind(), AttributeKind::Namespace(None))
                        && a.value() != FORM_NAMESPACE
                }),
            "expected unqualified Form property {} in the logform namespace",
            child.name().raw()
        );
        if child.name().local() == "AutoTitle" {
            ensure!(!auto_title_seen, "duplicate Form property AutoTitle");
            let mut content = child.children().iter().filter(|node| match node {
                XmlNode::Comment(_) => false,
                XmlNode::Text(value) => !value.value().trim().is_empty(),
                _ => true,
            });
            ensure!(
                matches!(content.next(), Some(XmlNode::Text(value)) if matches!(value.value().trim(), "true" | "false"))
                    && content.next().is_none(),
                "expected a boolean Form property AutoTitle"
            );
            auto_title_seen = true;
        }
    }
    Ok(())
}

fn packed_row(dir: &Path, key: &str, filename: &str) -> Result<Vec<u8>> {
    let prefix = format!("{key}__part").to_ascii_lowercase();
    for entry in fs::read_dir(dir).context("cannot list --rows-dir")? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.to_ascii_lowercase().starts_with(&prefix) {
            ensure!(
                name == filename && entry.file_type()?.is_file(),
                "expected a single packed row {filename}, found conflicting entry {name}"
            );
        }
    }
    fs::read(dir.join(filename))
        .with_context(|| format!("cannot read original form row {filename}"))
}

// Preserve text, CDATA and character references when removing comments.
fn without_comments(xml: Vec<u8>) -> Result<Vec<u8>> {
    use quick_xml::{Reader, Writer, events::Event};
    if !xml.windows(4).any(|part| part == b"<!--") {
        return Ok(xml);
    }
    let mut reader = Reader::from_reader(xml.as_slice());
    let mut writer = Writer::new(Vec::with_capacity(xml.len()));
    loop {
        match reader.read_event()? {
            Event::Comment(_) => {}
            Event::Eof => return Ok(writer.into_inner()),
            event => writer.write_event(event)?,
        }
    }
}

fn entry(name: &str, packed: Vec<u8>, plain: Vec<u8>) -> Result<StorageEntry> {
    Ok(StorageEntry::new(
        StorageName::new(name)?,
        StorageKey::new(name)?,
        MultipartIdentity::single(),
        OpaqueStorageMetadata::empty(),
        StoragePayloads::new(packed, plain)?,
        CompressionKind::raw_deflate(),
        StorageOrigin::new(
            StorageProfileId::parse(LEGACY_MSSQL_STORAGE_PROFILE_ID)?,
            StorageProvenance::new("offline managed form overlay")?,
        ),
    )?)
}

fn rebuild(
    selected: &StorageEntry,
    xml: &[u8],
    platform: crate::platform::PlatformSpec,
    base: Option<&Path>,
) -> Result<crate::mssql_dump::OverlayForms> {
    use crate::mssql_dump::{is_overlay_form_reference, rebuild_overlay_form_row};

    let Some(path) = base else {
        return rebuild_overlay_form_row(selected, xml, platform, &[], &BTreeMap::new(), false)
            .context("cannot rebuild standalone form. For external references or pictures supply --base-cf FILE");
    };
    let limits = super::cf::input_limits(path).map_err(anyhow::Error::msg)?;
    let archive = decode_packed_archive(
        fs::File::open(path)?,
        limits,
        StorageProfileId::parse(LEGACY_MSSQL_STORAGE_PROFILE_ID)?,
    )
    .context("cannot read --base-cf")?;
    let mut decoder = PayloadDecoder::new(limits);
    let mut entries = Vec::new();
    let mut packed = BTreeMap::new();
    let key = selected.logical_key().as_str();
    for row in archive.entries() {
        let name = row.name();
        if is_overlay_form_reference(name)
            || matches!(name, "root" | "version" | "configinfo")
            || name == key
        {
            let plain = decoder
                .decode(PayloadEncoding::RawDeflate, row.payload())
                .with_context(|| format!("cannot decode --base-cf row {name}"))?;
            entries.push(entry(name, row.payload().to_vec(), plain.into_bytes())?);
        } else {
            packed.insert(name, row.payload());
        }
    }
    let has = |key: &str| entries.iter().any(|row| row.logical_key().as_str() == key);
    let extension = has("configinfo") && !has("root") && !packed.contains_key("versions");
    ensure!(
        extension || (has("root") && has("version") && !has("configinfo")),
        "expected a CF or CFE for --base-cf"
    );
    rebuild_overlay_form_row(selected, xml, platform, &entries, &packed, extension)
        .context("cannot rebuild form with --base-cf")
}

pub fn run(command: RowsCommand) -> Result<()> {
    let RowsCommand::Overlay {
        rows_dir,
        base_cf,
        form_xml,
        rows_out,
        platform,
    } = command;
    let (key, path) = form_xml
        .split_once('=')
        .context("expected --form-xml UUID.0=FILE")?;
    let id = key
        .strip_suffix(".0")
        .context("expected a UUID.0 form body key")?;
    let uuid = uuid::Uuid::parse_str(id).context("invalid form body UUID")?;
    ensure!(
        !uuid.is_nil() && uuid.to_string().eq_ignore_ascii_case(id),
        "expected a nonzero hyphenated form UUID"
    );
    let filename = format!("{key}__part0.bin");
    let original = packed_row(&rows_dir, key, &filename)?;
    let xml = fs::read(path).context("cannot read Form.xml")?;
    check_form(&xml, platform.xml_version().as_str())?;
    let xml = without_comments(xml)?;

    let unpack = |bytes: &[u8]| {
        decode_payload(
            PayloadEncoding::RawDeflate,
            bytes,
            ResourceLimits::default(),
        )
    };
    let before = unpack(&original).context("invalid packed form row")?;
    let validate = |plain: &[u8]| -> Result<()> {
        let text = std::str::from_utf8(plain)?;
        if base_cf.is_some() {
            ibcmd_form_body::validate_overlay_envelope(text)
        } else {
            ibcmd_form_body::validate_overlay_body(text).context(
                "cannot verify standalone form. For external references supply --base-cf FILE",
            )
        }
    };
    validate(before.bytes()).context("unsupported original managed form")?;
    let selected = entry(key, original, before.bytes().to_vec())?;
    let mut result = rebuild(&selected, &xml, platform, base_cf.as_deref())?;
    let blob = result.rows.remove(key).context("missing rebuilt row")?;
    let plain_bytes = result
        .plain_sizes
        .remove(key)
        .context("missing rebuilt size")?;
    let (after, store_blocks) = match unpack(&blob) {
        Ok(after) => (after, false),
        Err(PayloadDecodeError::Limit(ResourceLimitError::CompressionRatioExceeded { .. })) => {
            // Only the writer's own temporary stream can exceed the input ratio.
            // Bound it by the writer's exact length and the normal byte budget.
            let limits = ResourceLimits::default();
            let size = u64::try_from(plain_bytes)?;
            let encoded = u64::try_from(blob.len())?;
            ensure!(encoded > 0, "empty rebuilt stream");
            let internal = ResourceLimits::new(
                limits.max_depth(),
                limits.max_entries(),
                limits.max_encoded_bytes(),
                size.min(limits.max_decoded_bytes()),
                size.div_ceil(encoded),
            )?;
            let plain = decode_payload(PayloadEncoding::RawDeflate, &blob, internal)?;
            ensure!(plain.bytes().len() == plain_bytes, "rebuilt size mismatch");
            (plain, true)
        }
        Err(error) => return Err(error.into()),
    };
    let bytes = if before.bytes() == after.bytes() {
        selected.packed_payload().to_vec()
    } else {
        validate(after.bytes()).context("unsupported rebuilt managed form")?;
        if store_blocks {
            let mut encoder = DeflateEncoder::new(Vec::new(), Compression::none());
            encoder.write_all(after.bytes())?;
            let stored = encoder.finish()?;
            ensure!(
                unpack(&stored)?.bytes() == after.bytes(),
                "stored form differs after encoding"
            );
            stored
        } else {
            blob
        }
    };
    let entry = SourceEntry::from_bytes(SourcePath::new(&filename)?, bytes)?;
    publish_new(&SourceTree::new(vec![entry])?, rows_out)?;
    for warning in result.warnings {
        eprintln!("warning: {warning}");
    }
    Ok(())
}
