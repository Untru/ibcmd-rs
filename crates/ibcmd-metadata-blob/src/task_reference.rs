//! Bind a business process's Task against a complete configuration source.
//! Partial SQL overlays may carry the process without its task, so this runs
//! only in the full offline compiler, after the normal descriptor edits.
use anyhow::{Context, Result, bail, ensure};
use ibcmd_format_schema::{
    ObjectKind, ProfileId, ResolvedSchema, SlotAccounting, business_process,
};
use ibcmd_ir::{
    ir::IrValue,
    md_header::{MdObjectHeader, ObjectBelonging},
};
use ibcmd_module_blob::{deflate_raw, inflate_raw};
use ibcmd_restructure::brace::parse_row_strict;
use uuid::Uuid;

use crate::{MetadataSourceContext, scan_braced_fields, xml::MetadataXml};

pub fn patch_business_process_task(
    doc: &MetadataXml,
    blob: &mut Vec<u8>,
    source: &MetadataSourceContext,
) -> Result<()> {
    let object = doc.object()?;
    if object.name != business_process::KIND {
        return Ok(());
    }
    let props = object
        .child("Properties")
        .context("BusinessProcess.Properties missing")?;
    let profile = doc
        .root
        .attr("version")
        .and_then(ProfileId::from_xml_version)
        .context("unsupported BusinessProcess XML version")?;
    let schema = ResolvedSchema::resolve_cached(ObjectKind::BusinessProcess, profile);
    let spec = schema
        .field(business_process::F_TASK)
        .context("BusinessProcess.Task schema")?;
    let mut nodes = props.children_named(spec.xml.tag);
    let Some(node) = nodes.next() else {
        return Ok(());
    };
    ensure!(
        nodes.next().is_none() && node.children.is_empty() && !node.is_nil(),
        "expected one BusinessProcess.Task reference"
    );
    let IrValue::Ref(reference) = IrValue::parse_text(spec.value_kind, Some(&node.text))? else {
        bail!("expected BusinessProcess.Task reference")
    };
    let (_, name) = reference
        .split_once('.')
        .context("empty BusinessProcess.Task")?;
    ensure!(
        !name.is_empty() && !name.contains(['.', '/', '\\', ':']),
        "invalid BusinessProcess.Task name"
    );
    let target = Uuid::parse_str(
        &source
            .resolve_metadata_reference_uuid(&reference)
            .context("cannot resolve BusinessProcess.Task")?,
    )?;
    ensure!(!target.is_nil(), "missing BusinessProcess.Task UUID");

    // Replace exactly one atom. Re-encoding the complete object from XML
    // could change opaque fields, child collections or the stored revision.
    let mut text = String::from_utf8(inflate_raw(blob)?)?;
    let start = text.len() - text.trim_start_matches('\u{feff}').trim_start().len();
    let root = scan_braced_fields(&text, start)?;
    let [tag, owner, count, children @ ..] = root.as_slice() else {
        bail!("invalid BusinessProcess row")
    };
    ensure!(
        &text[tag.clone()] == ibcmd_format_schema::catalog::ROW_TAG
            && text[count.clone()].parse::<usize>().ok() == Some(children.len()),
        "invalid BusinessProcess envelope"
    );
    let slots = scan_braced_fields(&text, owner.start)?;
    let layout = business_process::OWNER_REVISIONS
        .iter()
        .find(|r| {
            r.arity == slots.len()
                && slots
                    .first()
                    .is_some_and(|tag| &text[tag.clone()] == r.revision_tag)
        })
        .context("unsupported BusinessProcess owner revision or arity")?;
    let header = layout
        .slot(&slots, SlotAccounting::Header)
        .context("missing BusinessProcess header")?;
    let header = MdObjectHeader::decode(&parse_row_strict(&text.as_bytes()[header.clone()])?)?;
    ensure!(
        header.belonging != ObjectBelonging::Adopted
            && object
                .attr("uuid")
                .is_some_and(|id| header.uuid.eq_ignore_ascii_case(id)),
        "unexpected BusinessProcess owner"
    );
    let slot = layout
        .slot(&slots, SlotAccounting::Field(spec.id))
        .context("missing BusinessProcess.Task slot")?;
    let stored =
        Uuid::parse_str(&text[slot.clone()]).context("invalid stored BusinessProcess.Task")?;
    if stored != target {
        text.replace_range(slot.clone(), &target.to_string());
        *blob = deflate_raw(text.as_bytes())?;
    }
    Ok(())
}
