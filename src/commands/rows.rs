//! A single packed Config row delta, using the CF overlay form writer.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use clap::Subcommand;
use flate2::{Compression, write::DeflateEncoder};
use ibcmd_cf::payload::{PayloadDecodeError, PayloadEncoding, decode_payload};
use ibcmd_core::limits::{ResourceLimitError, ResourceLimits};
use ibcmd_form_schema::embedded_spreadsheet::FORM_NAMESPACE;
use ibcmd_form_writer::validate_stored_form_xml_document;
use ibcmd_metadata_blob::pack_form_body_blob_from_form_xml;
use ibcmd_xml::{
    AttributeKind, XmlNode, XmlReader,
    source_tree::{SourceEntry, SourcePath, SourceTree, publish_new},
};

#[derive(Debug, Subcommand)]
pub enum RowsCommand {
    /// Write one patched managed form row, preserving its stored native layout.
    Overlay {
        /// Directory containing the original packed Config rows.
        #[arg(long)]
        rows_dir: PathBuf,
        /// Existing managed form body and its edited Designer XML.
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
    validate_stored_form_xml_document(xml)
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

pub fn run(command: RowsCommand) -> Result<()> {
    let RowsCommand::Overlay {
        rows_dir,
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

    let unpack = |bytes: &[u8]| {
        decode_payload(
            PayloadEncoding::RawDeflate,
            bytes,
            ResourceLimits::default(),
        )
    };
    let before = unpack(&original).context("invalid packed form row")?;
    let validate = |plain: &[u8]| -> Result<()> {
        ibcmd_form_body::validate_overlay_body(std::str::from_utf8(plain)?)
    };
    validate(before.bytes()).context("unsupported original managed form")?;
    let patched = pack_form_body_blob_from_form_xml(&original, &xml, None)
        .context("cannot patch the stored managed form")?;
    let (after, store_blocks) = match unpack(&patched.blob) {
        Ok(after) => (after, false),
        Err(PayloadDecodeError::Limit(ResourceLimitError::CompressionRatioExceeded { .. })) => {
            // Only the writer's own temporary stream can exceed the input ratio.
            // Bound it by the writer's exact length and the normal byte budget.
            let limits = ResourceLimits::default();
            let size = u64::try_from(patched.plain_bytes)?;
            let encoded = u64::try_from(patched.blob.len())?;
            ensure!(encoded > 0, "empty patched stream");
            let internal = ResourceLimits::new(
                limits.max_depth(),
                limits.max_entries(),
                limits.max_encoded_bytes(),
                size.min(limits.max_decoded_bytes()),
                size.div_ceil(encoded),
            )?;
            let plain = decode_payload(PayloadEncoding::RawDeflate, &patched.blob, internal)?;
            ensure!(
                plain.bytes().len() == patched.plain_bytes,
                "patched size mismatch"
            );
            (plain, true)
        }
        Err(error) => return Err(error.into()),
    };
    let bytes = if before.bytes() == after.bytes() {
        original
    } else {
        validate(after.bytes()).context("unsupported patched managed form")?;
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
            patched.blob
        }
    };
    let entry = SourceEntry::from_bytes(SourcePath::new(&filename)?, bytes)?;
    publish_new(&SourceTree::new(vec![entry])?, rows_out)?;
    Ok(())
}
