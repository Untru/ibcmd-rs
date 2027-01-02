//! Schema-driven managed-form XML (`2.20` / `2.21` / `2.22`) <-> [`FormIr`] codec
//! and single-pass `2.20 -> 2.21` upgrade bridge powered by [`crate::migrate::migrate_form`].

use std::borrow::Cow;
use std::collections::BTreeMap;

use anyhow::{Result, anyhow, bail};
use ibcmd_format_schema::{FieldId, ObjectKind, ProfileId, ResolvedSchema, ValueKind};
use ibcmd_xml::XmlEdits;

use crate::ir::{FormIr, IrObject, IrValue};
use crate::migrate::migrate_form;

/// The base form wrapper of an adopted extension form; upgrade rules never
/// rewrite elements inside `<BaseForm>`.
const BASE_FORM_TAG: &str = "BaseForm";

/// All managed-form field XML tags served by the rev-37 / rev-48 field record.
pub const FORM_FIELD_TAGS: &[&str] = ibcmd_format_schema::form_v85_rules::FORM_FIELD_TAGS;

/// Maps a managed-form XML element `(tag, is_root, is_item)` to its canonical
/// [`ObjectKind`] when modeled by `ibcmd-format-schema`.
pub fn form_element_object_kind(tag: &str, is_root: bool, is_item: bool) -> Option<ObjectKind> {
    match tag {
        "Form" if is_root => Some(ObjectKind::Form),
        "Table" if is_item => Some(ObjectKind::FormTable),
        "Button" if is_item => Some(ObjectKind::FormButton),
        "Page" if is_item => Some(ObjectKind::FormPage),
        "UsualGroup" if is_item => Some(ObjectKind::FormUsualGroup),
        "PictureDecoration" if is_item => Some(ObjectKind::FormPictureDecoration),
        "InputField" if is_item => Some(ObjectKind::FormInputField),
        "CheckBoxField" if is_item => Some(ObjectKind::FormCheckBoxField),
        "PictureField" if is_item => Some(ObjectKind::FormPictureField),
        tag if is_item && FORM_FIELD_TAGS.contains(&tag) => Some(ObjectKind::FormField),
        _ => None,
    }
}

fn simple_text<'x>(edits: &XmlEdits<'x>, element: usize) -> Option<&'x str> {
    let element = &edits.elements[element];
    if element.self_closing {
        return Some("");
    }
    let line = &edits.xml[element.open_start..element.line_end];
    let open_end = line.find('>')? + 1;
    let close = line[open_end..].find("</")? + open_end;
    let value = &line[open_end..close];
    (!value.contains('<')).then_some(value)
}

fn child_text<'x>(
    edits: &XmlEdits<'x>,
    parent: usize,
    tag: &str,
) -> Result<Option<(usize, &'x str)>> {
    let children = edits.direct_children(parent, tag);
    match children.as_slice() {
        [] => Ok(None),
        [child] => {
            let value = simple_text(edits, *child).ok_or_else(|| {
                anyhow!(
                    "<{tag}> of <{}> is not a one-line element",
                    edits.elements[parent].tag
                )
            })?;
            Ok(Some((*child, value)))
        }
        _ => bail!("<{}> writes <{tag}> twice", edits.elements[parent].tag),
    }
}

/// Decodes all schema-declared simple-text direct children of `element` into an
/// [`IrObject`] alongside a map from [`FieldId`] to the child element index.
pub fn decode_form_xml_element(
    edits: &XmlEdits<'_>,
    element: usize,
    kind: ObjectKind,
    profile: ProfileId,
) -> Result<(IrObject, BTreeMap<FieldId, usize>)> {
    let schema = ResolvedSchema::resolve_cached(kind, profile);
    let mut object = IrObject::new(kind, "");
    let mut child_indices = BTreeMap::new();
    for spec in &schema.fields {
        let Some((child, raw)) = child_text(edits, element, spec.xml.tag)? else {
            continue;
        };
        let value = match spec.value_kind {
            ValueKind::Bool => match raw {
                "true" => IrValue::Bool(true),
                "false" => IrValue::Bool(false),
                other => IrValue::Str(other.to_owned()),
            },
            ValueKind::Enum(_) => IrValue::Enum(Some(raw.to_owned())),
            ValueKind::Str => IrValue::Str(raw.to_owned()),
            ValueKind::Int => match raw.trim().parse::<i64>() {
                Ok(n) => IrValue::Int(n),
                Err(_) => IrValue::Str(raw.to_owned()),
            },
            _ => IrValue::Str(raw.to_owned()),
        };
        object.set(spec.id, value);
        child_indices.insert(spec.id, child);
    }
    Ok((object, child_indices))
}

fn format_ir_simple_value(value: &IrValue) -> Result<Option<String>> {
    match value {
        IrValue::Bool(b) => Ok(Some(if *b { "true" } else { "false" }.to_owned())),
        IrValue::Int(n) => Ok(Some(n.to_string())),
        IrValue::Str(s) | IrValue::Uuid(s) | IrValue::Ref(s) => Ok(Some(s.clone())),
        IrValue::Enum(opt) => Ok(opt.clone()),
        other => bail!("cannot serialize structured IR value {other:?} as simple form XML text"),
    }
}

fn apply_ir_diff_to_xml(
    edits: &mut XmlEdits<'_>,
    element: usize,
    before: &IrObject,
    after: &IrObject,
    child_indices: &BTreeMap<FieldId, usize>,
    profile: ProfileId,
) -> Result<()> {
    let schema = ResolvedSchema::resolve_cached(after.kind, profile);

    // Removals and modifications of fields present before migration.
    for (field_id, before_val) in &before.fields {
        match after.fields.get(field_id) {
            None => {
                if let Some(&child) = child_indices.get(field_id) {
                    edits.remove(child);
                }
            }
            Some(after_val) if after_val != before_val => {
                if let Some(&child) = child_indices.get(field_id) {
                    edits.remove(child);
                }
                if let Some(spelled) = format_ir_simple_value(after_val)? {
                    let tag = schema
                        .field(*field_id)
                        .map(|spec| spec.xml.tag)
                        .unwrap_or(field_id.0);
                    edits.insert_child(element, tag, &format!("<{tag}>{spelled}</{tag}>\r\n"))?;
                }
            }
            Some(_) => {}
        }
    }

    // Additions synthesized by migration.
    for (field_id, after_val) in &after.fields {
        if before.fields.contains_key(field_id) {
            continue;
        }
        if let Some(spelled) = format_ir_simple_value(after_val)? {
            let tag = schema
                .field(*field_id)
                .map(|spec| spec.xml.tag)
                .unwrap_or(field_id.0);
            edits.insert_child(element, tag, &format!("<{tag}>{spelled}</{tag}>\r\n"))?;
        }
    }

    Ok(())
}

/// Upgrades a Designer XML `2.20` (8.3.27) managed-form document to XML `2.21`
/// (8.5.1) semantics by decoding modeled elements into [`FormIr`], executing
/// [`migrate_form`], and projecting only the migrated delta back onto the XML.
pub fn upgrade_form_xml_2_20_to_2_21<F>(xml: &str, child_order: F) -> Result<String>
where
    F: FnMut(&str) -> Option<Cow<'static, [&'static str]>>,
{
    migrate_form_xml(xml, ProfileId::V8_3_27, ProfileId::V8_5_1, child_order)
}

/// Migrates a managed-form Designer XML document between arbitrary [`ProfileId`]
/// profiles (e.g. `V8_3_27 -> V8_5_1`, `V8_3_27 -> V8_5_4`, `V8_5_1 -> V8_5_4`,
/// or fail-closed downgrade checks) through a single canonical [`FormIr`] pass.
pub fn migrate_form_xml<F>(
    xml: &str,
    from: ProfileId,
    to: ProfileId,
    child_order: F,
) -> Result<String>
where
    F: FnMut(&str) -> Option<Cow<'static, [&'static str]>>,
{
    let mut edits = XmlEdits::new(xml)?;

    let mut root_entry: Option<(usize, IrObject, BTreeMap<FieldId, usize>)> = None;
    let mut control_entries: Vec<(usize, IrObject, BTreeMap<FieldId, usize>)> = Vec::new();
    let decode_profile = if from >= to { from } else { to };

    for index in 0..edits.elements.len() {
        if edits.within(index, BASE_FORM_TAG) {
            continue;
        }
        let element = &edits.elements[index];
        let is_root = element.parent.is_none();
        let is_item = element.id.is_some();
        let Some(kind) = form_element_object_kind(&element.tag, is_root, is_item) else {
            continue;
        };
        let (ir, child_indices) = decode_form_xml_element(&edits, index, kind, decode_profile)?;
        if kind == ObjectKind::Form {
            root_entry = Some((index, ir, child_indices));
        } else {
            control_entries.push((index, ir, child_indices));
        }
    }

    let before_root = root_entry.as_ref().map(|(_, ir, _)| ir.clone());
    let before_controls: Vec<IrObject> = control_entries
        .iter()
        .map(|(_, ir, _)| ir.clone())
        .collect();

    let mut form_ir = FormIr {
        root: before_root
            .clone()
            .unwrap_or_else(|| IrObject::new(ObjectKind::Form, "")),
        controls: before_controls.clone(),
    };

    migrate_form(&mut form_ir, from, to)?;

    if let (Some((root_idx, _, root_children)), Some(before)) = (&root_entry, &before_root) {
        apply_ir_diff_to_xml(
            &mut edits,
            *root_idx,
            before,
            &form_ir.root,
            root_children,
            to,
        )?;
    }

    for ((ctrl_idx, _, ctrl_children), (before, after)) in control_entries
        .iter()
        .zip(before_controls.iter().zip(form_ir.controls.iter()))
    {
        apply_ir_diff_to_xml(&mut edits, *ctrl_idx, before, after, ctrl_children, to)?;
    }

    edits.finish_with_order(child_order).map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_format_schema::form_xml_order::child_order_2_21;

    #[test]
    fn child_items_width_is_preserved_and_checked_on_each_owner() {
        for target in [ProfileId::V8_5_1, ProfileId::V8_5_4] {
            for owner in ["Form", "Page", "UsualGroup"] {
                let upgrade = |width: &str| {
                    let property = format!("<ChildItemsWidth>{width}</ChildItemsWidth>");
                    let content = if owner == "Form" {
                        format!("\t{property}\r\n")
                    } else {
                        format!(
                            "\t<ChildItems>\r\n\t\t<{owner} name=\"Item\" id=\"1\">\r\n\
                             \t\t\t{property}\r\n\t\t</{owner}>\r\n\t</ChildItems>\r\n"
                        )
                    };
                    migrate_form_xml(
                        &format!("<Form>\r\n{content}</Form>\r\n"),
                        ProfileId::V8_3_27,
                        target,
                        child_order_2_21,
                    )
                };
                for width in [
                    "Equal",
                    "LeftWide",
                    "LeftWidest",
                    "LeftNarrow",
                    "LeftNarrowest",
                ] {
                    let xml = upgrade(width).unwrap();
                    assert_eq!(xml.matches("<ChildItemsWidth>").count(), 1);
                    assert!(xml.contains(&format!("<ChildItemsWidth>{width}</ChildItemsWidth>")));
                }
                let error = upgrade("UnknownWidth").unwrap_err().to_string();
                assert!(error.contains("ChildItemsWidth") && error.contains("UnknownWidth"));
            }
        }
    }

    #[test]
    fn upgrades_all_seven_managed_form_families_via_form_ir_migration() {
        let input = concat!(
            "<Form>\r\n",
            "\t<WindowOpeningMode>LockOwnerWindow</WindowOpeningMode>\r\n",
            "\t<CommandBarLocation>Top</CommandBarLocation>\r\n",
            "\t<ChildItems>\r\n",
            "\t\t<Table name=\"Rows\" id=\"1\">\r\n",
            "\t\t\t<DataPath>Composer.UserSettings</DataPath>\r\n",
            "\t\t\t<HorizontalLines>false</HorizontalLines>\r\n",
            "\t\t\t<AutoMarkIncomplete>true</AutoMarkIncomplete>\r\n",
            "\t\t</Table>\r\n",
            "\t\t<Button name=\"Ok\" id=\"2\">\r\n",
            "\t\t\t<DefaultButton>true</DefaultButton>\r\n",
            "\t\t\t<BackColor>auto</BackColor>\r\n",
            "\t\t</Button>\r\n",
            "\t\t<Page name=\"P1\" id=\"3\">\r\n",
            "\t\t</Page>\r\n",
            "\t\t<UsualGroup name=\"G1\" id=\"4\">\r\n",
            "\t\t\t<ControlRepresentation>Picture</ControlRepresentation>\r\n",
            "\t\t</UsualGroup>\r\n",
            "\t\t<PictureDecoration name=\"Pic\" id=\"5\">\r\n",
            "\t\t\t<TextColor>#112233</TextColor>\r\n",
            "\t\t</PictureDecoration>\r\n",
            "\t\t<InputField name=\"F1\" id=\"6\">\r\n",
            "\t\t\t<EditMode>EnterOnInput</EditMode>\r\n",
            "\t\t\t<AutoMarkIncomplete>true</AutoMarkIncomplete>\r\n",
            "\t\t\t<CellHyperlink>true</CellHyperlink>\r\n",
            "\t\t</InputField>\r\n",
            "\t\t<CheckBoxField name=\"CB\" id=\"7\">\r\n",
            "\t\t\t<CheckBoxType>Auto</CheckBoxType>\r\n",
            "\t\t</CheckBoxField>\r\n",
            "\t\t<PictureField name=\"PF\" id=\"8\">\r\n",
            "\t\t\t<TextColor>style:AccentColor</TextColor>\r\n",
            "\t\t</PictureField>\r\n",
            "\t\t<Table name=\"Alternating\" id=\"9\">\r\n",
            "\t\t\t<UseAlternationRowColor>true</UseAlternationRowColor>\r\n",
            "\t\t</Table>\r\n",
            "\t</ChildItems>\r\n",
            "</Form>\r\n",
        );

        let actual = upgrade_form_xml_2_20_to_2_21(input, child_order_2_21).expect("upgrade");

        assert!(actual.contains("<Group>Vertical</Group>"));
        assert!(actual.contains("<WindowOpeningMode>LockOwner</WindowOpeningMode>"));
        assert!(!actual.contains("LockOwnerWindow"));
        assert!(actual.contains("<ShowCommandBar>true</ShowCommandBar>"));
        assert!(actual.contains("<RowSelectionMode>Cell</RowSelectionMode>"));
        assert!(!actual.contains("<UseAlternationRowColor>"));
        assert_eq!(actual.matches("<UseAlternationRowColorBWA>").count(), 1);
        assert!(actual.contains("<UseAlternationRowColorBWA>false</UseAlternationRowColorBWA>"));
        assert!(actual.contains("<HorizontalLinesBWA>false</HorizontalLinesBWA>"));
        assert!(!actual.contains("<HorizontalLines>"));
        assert!(actual.contains("<ComplexSettingsViewMode>Show</ComplexSettingsViewMode>"));
        assert!(actual.contains("<ButtonImportance>Main</ButtonImportance>"));
        assert!(!actual.contains("<BackColor>auto</BackColor>"));
        assert!(actual.contains("<ScrollOnCompress>false</ScrollOnCompress>"));
        assert!(actual.contains("<Representation>WeakSeparation</Representation>"));
        assert!(actual.contains("<Group>HorizontalIfPossible</Group>"));
        assert!(actual.contains("<ControlRepresentation>Button</ControlRepresentation>"));
        assert!(actual.contains("<PictureColor>#112233</PictureColor>"));
        assert!(actual.contains("<AutoEditMode>true</AutoEditMode>"));
        assert!(actual.contains("<MarkRequiredComplete>true</MarkRequiredComplete>"));
        assert!(actual.contains("<CellHyperlinkRepresentation>Show</CellHyperlinkRepresentation>"));
        assert!(
            actual.contains("<CellHyperlinkDisplayVariant>Always</CellHyperlinkDisplayVariant>")
        );
        assert!(!actual.contains("<CheckBoxType>Auto</CheckBoxType>"));
        assert!(actual.contains("<PictureColor>style:AccentColor</PictureColor>"));
        let expected_222: String = actual
            .split_inclusive('\n')
            .filter(|line| !line.contains("<PictureColor>"))
            .collect();
        for (xml, from) in [
            (input, ProfileId::V8_3_27),
            (actual.as_str(), ProfileId::V8_5_1),
        ] {
            let modern = migrate_form_xml(xml, from, ProfileId::V8_5_4, child_order_2_21).unwrap();
            assert!(!modern.contains("PictureColor"));
            assert_eq!(modern, expected_222, "{from:?}");
        }

        // Table must NOT synthesize MarkRequiredComplete from AutoMarkIncomplete (#905).
        let table_start = actual.find("<Table").unwrap();
        let table_end = actual.find("</Table>").unwrap();
        assert!(!actual[table_start..table_end].contains("MarkRequiredComplete"));
    }

    #[test]
    fn legacy_upgrade_keeps_explicit_picture_colors_only_in_2_21() {
        let controls = concat!(
            "\t<ChildItems>\r\n",
            "\t\t<PictureDecoration name=\"Icon\" id=\"1\">\r\n",
            "\t\t\t<TextColor>#112233</TextColor>\r\n",
            "\t\t\t<PictureColor>#445566</PictureColor>\r\n",
            "\t\t</PictureDecoration>\r\n",
            "\t\t<PictureField name=\"Image\" id=\"2\">\r\n",
            "\t\t\t<PictureColor>style:AccentColor</PictureColor>\r\n",
            "\t\t</PictureField>\r\n",
            "\t</ChildItems>\r\n",
        );
        let input = format!("<Form>\r\n{controls}</Form>\r\n");
        for target in [ProfileId::V8_5_1, ProfileId::V8_5_4] {
            let xml =
                migrate_form_xml(&input, ProfileId::V8_3_27, target, child_order_2_21).unwrap();
            assert!(xml.contains("<WindowOpeningMode>DontBlock</WindowOpeningMode>"));
            let expected: String = controls
                .split_inclusive('\n')
                .filter(|line| target == ProfileId::V8_5_1 || !line.contains("<PictureColor>"))
                .collect();
            assert!(xml.contains(&expected), "{target:?}");
        }
    }

    #[test]
    fn leaves_base_form_elements_untouched() {
        let input = concat!(
            "<Form>\r\n",
            "\t<BaseForm>\r\n",
            "\t\t<Button name=\"Inherited\" id=\"1\">\r\n",
            "\t\t\t<DefaultButton>true</DefaultButton>\r\n",
            "\t\t</Button>\r\n",
            "\t</BaseForm>\r\n",
            "</Form>\r\n",
        );
        let actual = upgrade_form_xml_2_20_to_2_21(input, child_order_2_21).expect("upgrade");
        let base_start = actual.find("<BaseForm>").unwrap();
        let base_end = actual.find("</BaseForm>").unwrap();
        assert!(!actual[base_start..base_end].contains("ButtonImportance"));
    }
}
