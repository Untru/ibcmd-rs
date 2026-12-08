//! Single-pass, schema-driven EDT `.mdo` codec (`EDT .mdo <-> IrObject`).
//!
//! Uses the exact same [`ibcmd_format_schema::FieldSpec`] tables as `BraceCodec`
//! and `DesignerXmlCodec`, honoring EDT's implicit defaults (omitted on write,
//! restored on read — e.g. `Automatic` for `dataLockControlMode`, `AutoFree` for
//! `objectAutonumerationMode`, `false` for boolean presence flags) and repeated
//! flat sibling lists (`<content>`, `<subsystems>`).

use anyhow::{Result, anyhow, bail};
use ibcmd_format_schema::{EdtListMode, ObjectKind, ProfileId, ResolvedSchema, ValueKind};

use crate::ir::{
    IrObject, IrValue, LocalizedText, PictureIr, check_profile_representability,
    validate_profile_compatibility,
};
use crate::xml_codec::{XmlNode, escape_xml, parse_xml_root};

/// Encodes [`IrObject`] into canonical EDT `.mdo` XML using `ResolvedSchema`
/// (LF line endings).
pub fn encode_edt_mdo(object: &IrObject, profile: ProfileId) -> Result<String> {
    encode_edt_mdo_with_eol(object, profile, "\n")
}

/// Encodes [`IrObject`] into canonical EDT `.mdo` XML with explicit line
/// endings (`"\n"` or `"\r\n"`).
pub fn encode_edt_mdo_with_eol(object: &IrObject, profile: ProfileId, eol: &str) -> Result<String> {
    check_profile_representability(object, profile)?;
    validate_profile_compatibility(object, profile)?;
    let schema = ResolvedSchema::resolve(object.kind, profile);
    let root_tag = object
        .kind
        .edt_mdo_root()
        .ok_or_else(|| anyhow!("{:?} has no EDT .mdo root element", object.kind))?;

    let needs_picture_ns = schema.edt_fields_in_order().iter().any(|spec| {
        spec.value_kind == ValueKind::Picture
            && object
                .get(spec.id)
                .and_then(IrValue::as_picture)
                .is_some_and(|p| !p.is_empty())
    });

    let mut out = String::with_capacity(1024);
    out.push_str(&format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>{eol}"));
    if needs_picture_ns {
        out.push_str(&format!(
            "<{root_tag} xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:core=\"http://g5.1c.ru/v8/dt/mcore\" xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"{}\">{eol}",
            object.uuid
        ));
    } else {
        out.push_str(&format!(
            "<{root_tag} xmlns:mdclass=\"http://g5.1c.ru/v8/dt/metadata/mdclass\" uuid=\"{}\">{eol}",
            object.uuid
        ));
    }

    for spec in schema.edt_fields_in_order() {
        let Some(edt) = spec.edt else {
            continue;
        };
        let Some(value) = object.get(spec.id) else {
            continue;
        };
        if edt.implicit_default.is_some() && value.matches_default(edt.implicit_default) {
            continue;
        }
        match (value, edt.list_mode) {
            (IrValue::Bool(b), _) => {
                out.push_str(&format!(
                    "  <{}>{}</{}>{eol}",
                    edt.tag,
                    if *b { "true" } else { "false" },
                    edt.tag
                ));
            }
            (IrValue::Int(n), _) => {
                out.push_str(&format!("  <{}>{n}</{}>{eol}", edt.tag, edt.tag));
            }
            (IrValue::Str(s) | IrValue::Uuid(s) | IrValue::Ref(s), _) => {
                if !s.is_empty() {
                    out.push_str(&format!(
                        "  <{}>{}</{}>{eol}",
                        edt.tag,
                        escape_xml(s),
                        edt.tag
                    ));
                }
            }
            (IrValue::Enum(Some(s)), _) => {
                out.push_str(&format!(
                    "  <{}>{}</{}>{eol}",
                    edt.tag,
                    escape_xml(s),
                    edt.tag
                ));
            }
            (IrValue::Enum(None), _) => {}
            (IrValue::Localized(pairs), _) => {
                for (lang, text) in pairs {
                    out.push_str(&format!("  <{}>{eol}", edt.tag));
                    out.push_str(&format!("    <key>{}</key>{eol}", escape_xml(lang)));
                    out.push_str(&format!("    <value>{}</value>{eol}", escape_xml(text)));
                    out.push_str(&format!("  </{}>{eol}", edt.tag));
                }
            }
            (IrValue::RefList(refs), EdtListMode::RepeatedSibling) => {
                for r in refs {
                    out.push_str(&format!(
                        "  <{}>{}</{}>{eol}",
                        edt.tag,
                        escape_xml(r),
                        edt.tag
                    ));
                }
            }
            (IrValue::RefList(_), EdtListMode::None) => {
                bail!(
                    "field {} is RefList without RepeatedSibling mode",
                    spec.id.0
                );
            }
            (IrValue::Picture(picture), _) => match picture {
                PictureIr::Empty => {}
                PictureIr::Ref {
                    reference,
                    load_transparent,
                } => {
                    let derived = reference.starts_with("StdPicture.");
                    if *load_transparent != derived {
                        bail!(
                            "picture `{reference}` has LoadTransparent={load_transparent}, which EDT cannot represent (expected {derived})"
                        );
                    }
                    out.push_str(&format!(
                        "  <{} xsi:type=\"core:PictureRef\">{eol}    <picture>{}</picture>{eol}  </{}>{eol}",
                        edt.tag,
                        escape_xml(reference),
                        edt.tag
                    ));
                }
            },
        }
    }

    if let Some(child_tag) = schema.child_edt_tag {
        for child in &object.child_names {
            out.push_str(&format!(
                "  <{child_tag}>{}</{child_tag}>{eol}",
                escape_xml(child)
            ));
        }
    }

    out.push_str(&format!("</{root_tag}>{eol}"));
    Ok(out)
}

/// Encodes an inline EDT child entity (such as `<languages uuid="...">` inside
/// `Configuration.mdo`) with a custom element tag and indentation prefix (LF).
pub fn encode_edt_inline_entity(
    object: &IrObject,
    profile: ProfileId,
    element_tag: &str,
    indent: &str,
) -> Result<String> {
    encode_edt_inline_entity_with_eol(object, profile, element_tag, indent, "\n")
}

/// Encodes an inline EDT child entity with explicit line endings.
pub fn encode_edt_inline_entity_with_eol(
    object: &IrObject,
    profile: ProfileId,
    element_tag: &str,
    indent: &str,
    eol: &str,
) -> Result<String> {
    check_profile_representability(object, profile)?;
    validate_profile_compatibility(object, profile)?;
    let schema = ResolvedSchema::resolve(object.kind, profile);
    let mut out = String::with_capacity(256);
    out.push_str(&format!(
        "{indent}<{element_tag} uuid=\"{}\">{eol}",
        object.uuid
    ));
    let field_indent = format!("{indent}  ");
    let nested_indent = format!("{indent}    ");
    for spec in schema.edt_fields_in_order() {
        let Some(edt) = spec.edt else {
            continue;
        };
        let Some(value) = object.get(spec.id) else {
            continue;
        };
        if edt.implicit_default.is_some() && value.matches_default(edt.implicit_default) {
            continue;
        }
        match (value, edt.list_mode) {
            (IrValue::Bool(b), _) => {
                out.push_str(&format!(
                    "{field_indent}<{}>{}</{}>{eol}",
                    edt.tag,
                    if *b { "true" } else { "false" },
                    edt.tag
                ));
            }
            (IrValue::Int(n), _) => {
                out.push_str(&format!(
                    "{field_indent}<{}>{n}</{}>{eol}",
                    edt.tag, edt.tag
                ));
            }
            (IrValue::Str(s) | IrValue::Uuid(s) | IrValue::Ref(s), _) => {
                if !s.is_empty() {
                    out.push_str(&format!(
                        "{field_indent}<{}>{}</{}>{eol}",
                        edt.tag,
                        escape_xml(s),
                        edt.tag
                    ));
                }
            }
            (IrValue::Enum(Some(s)), _) => {
                out.push_str(&format!(
                    "{field_indent}<{}>{}</{}>{eol}",
                    edt.tag,
                    escape_xml(s),
                    edt.tag
                ));
            }
            (IrValue::Enum(None), _) => {}
            (IrValue::Localized(pairs), _) => {
                for (lang, text) in pairs {
                    out.push_str(&format!("{field_indent}<{}>{eol}", edt.tag));
                    out.push_str(&format!(
                        "{nested_indent}<key>{}</key>{eol}",
                        escape_xml(lang)
                    ));
                    out.push_str(&format!(
                        "{nested_indent}<value>{}</value>{eol}",
                        escape_xml(text)
                    ));
                    out.push_str(&format!("{field_indent}</{}>{eol}", edt.tag));
                }
            }
            (IrValue::RefList(refs), EdtListMode::RepeatedSibling) => {
                for r in refs {
                    out.push_str(&format!(
                        "{field_indent}<{}>{}</{}>{eol}",
                        edt.tag,
                        escape_xml(r),
                        edt.tag
                    ));
                }
            }
            (IrValue::RefList(_), EdtListMode::None) => {
                bail!(
                    "field {} is RefList without RepeatedSibling mode",
                    spec.id.0
                );
            }
            (IrValue::Picture(_), _) => {
                bail!(
                    "inline EDT entity `{element_tag}` does not support picture field `{}`",
                    spec.id.0
                );
            }
        }
    }
    out.push_str(&format!("{indent}</{element_tag}>{eol}"));
    Ok(out)
}

/// Decodes a standalone XML fragment for an inline EDT entity (such as
/// `<languages uuid="...">...</languages>`) into [`IrObject`].
pub fn decode_edt_inline_entity(
    bytes: &[u8],
    kind: ObjectKind,
    profile: ProfileId,
) -> Result<IrObject> {
    decode_edt_mdo(bytes, kind, profile)
}

/// Decodes an EDT `.mdo` document into [`IrObject`] using `ResolvedSchema`,
/// automatically restoring EDT's declared implicit defaults for omitted fields.
pub fn decode_edt_mdo(bytes: &[u8], kind: ObjectKind, profile: ProfileId) -> Result<IrObject> {
    let schema = ResolvedSchema::resolve(kind, profile);
    let doc = parse_xml_root(bytes)?;
    let uuid = doc
        .attr("uuid")
        .ok_or_else(|| anyhow!("EDT .mdo <{}> missing uuid attribute", doc.local))?;
    let mut object = IrObject::new(kind, uuid);

    // Pre-populate repeated/localized accumulators.
    let mut localized_acc: std::collections::BTreeMap<ibcmd_format_schema::FieldId, LocalizedText> =
        std::collections::BTreeMap::new();
    let mut list_acc: std::collections::BTreeMap<ibcmd_format_schema::FieldId, Vec<String>> =
        std::collections::BTreeMap::new();

    for child in &doc.children {
        if schema.child_edt_tag == Some(child.local.as_str()) {
            object.child_names.push(child.text.trim().to_owned());
            continue;
        }
        let Some(spec) = schema.field_by_edt(&child.local) else {
            bail!(
                "{kind:?}@{profile:?}: unrecognized EDT .mdo element <{}>",
                child.local
            );
        };
        match spec.value_kind {
            ValueKind::Localized => {
                let (key, value) = decode_edt_localized_entry(child)?;
                localized_acc.entry(spec.id).or_default().push((key, value));
            }
            ValueKind::DesignTimeRefList { expected_kind } => {
                let text = child.text.trim();
                if let Some(expected) = expected_kind
                    && !text.starts_with(&format!("{expected}."))
                {
                    bail!(
                        "EDT <{}> expected `{expected}.*`, got `{text}`",
                        child.local
                    );
                }
                list_acc.entry(spec.id).or_default().push(text.to_owned());
            }
            ValueKind::Picture => {
                let reference = child
                    .child("picture")
                    .ok_or_else(|| anyhow!("EDT <picture> missing <picture> child"))?
                    .text
                    .trim()
                    .to_owned();
                let load_transparent = reference.starts_with("StdPicture.");
                object.set(
                    spec.id,
                    IrValue::Picture(PictureIr::Ref {
                        reference,
                        load_transparent,
                    }),
                );
            }
            other => {
                let value = IrValue::parse_text(other, Some(&child.text))?;
                object.set(spec.id, value);
            }
        }
    }

    for (id, pairs) in localized_acc {
        object.set(id, IrValue::Localized(pairs));
    }
    for (id, items) in list_acc {
        object.set(id, IrValue::RefList(items));
    }

    // Restore EDT implicit defaults for omitted fields declared in the schema.
    for spec in schema.edt_fields_in_order() {
        if object.get(spec.id).is_some() {
            continue;
        }
        let Some(edt) = spec.edt else {
            continue;
        };
        match spec.value_kind {
            ValueKind::Localized => {
                object.set(spec.id, IrValue::Localized(Vec::new()));
            }
            ValueKind::DesignTimeRefList { .. } => {
                object.set(spec.id, IrValue::RefList(Vec::new()));
            }
            ValueKind::Picture => {
                object.set(spec.id, IrValue::Picture(PictureIr::Empty));
            }
            ValueKind::DesignTimeRef { .. } => {
                object.set(spec.id, IrValue::Ref(String::new()));
            }
            other => {
                if let Some(default_val) = edt.implicit_default {
                    object.set(spec.id, IrValue::parse_text(other, Some(default_val))?);
                }
            }
        }
    }

    validate_profile_compatibility(&object, profile)?;
    Ok(object)
}

fn decode_edt_localized_entry(node: &XmlNode) -> Result<(String, String)> {
    let key = node
        .child("key")
        .ok_or_else(|| anyhow!("EDT localized element <{}> missing <key>", node.local))?
        .text
        .clone();
    let value = node
        .child("value")
        .map(|v| v.text.clone())
        .unwrap_or_default();
    Ok((key, value))
}
