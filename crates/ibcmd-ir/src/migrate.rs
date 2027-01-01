//! Explicit, isolated `IR -> IR` migrations between platform profiles.
//!
//! Keeping cross-version semantic projections separate from `BraceCodec`,
//! `DesignerXmlCodec`, and `EdtCodec` prevents version-upgrade rules from
//! leaking into serialization or requiring `2.22 -> 2.21 -> 2.20` chains.

use anyhow::{Result, bail};
use ibcmd_format_schema::{ObjectKind, ProfileId, form as form_schema};

use crate::ir::{
    FormIr, IrObject, IrValue, check_profile_representability, validate_profile_compatibility,
};

/// Migrates a metadata object `IR` from `from` to `to`, enforcing fail-closed
/// representability and profile compatibility rules.
pub fn migrate_object(object: &mut IrObject, from: ProfileId, to: ProfileId) -> Result<()> {
    let _ = from;
    check_profile_representability(object, to)?;
    validate_profile_compatibility(object, to)?;
    Ok(())
}

/// Migrates a managed form `IR` from `from` to `to`.
///
/// Proven native `8.3.27 -> 8.5.1` semantic upgrade rules (matching the
/// platform's in-memory 8.3.27 -> 8.5.1 upgrade pass):
/// - **Form root**:
///   - `Group`: unset -> `"Vertical"`.
///   - `WindowOpeningMode`: unset -> `"DontBlock"`, `"LockOwnerWindow"` -> `"LockOwner"`,
///     `"LockWholeInterface"` preserved, any other value fails closed.
///   - `ShowCommandBar`: unset & `CommandBarLocation` in `Top|Bottom` -> `"true"`,
///     `"None"` -> `"false"`, any other value fails closed.
/// - **Table**:
///   - `RowSelectionMode`: unset -> `"Cell"`.
///   - `UseAlternationRowColor`: unset -> `UseAlternationRowColorBWA="false"`,
///     `true` -> drop `UseAlternationRowColor`, `false` -> fails closed.
///   - `HorizontalLines` / `VerticalLines` -> renamed to `HorizontalLinesBWA` /
///     `VerticalLinesBWA` (`"true"`/`"false"`).
///   - `DataPath` ending with `.UserSettings` & unset `ComplexSettingsViewMode`
///     -> `ComplexSettingsViewMode="Show"`.
///   - `AutoMarkIncomplete` does **NOT** synthesize `MarkRequiredComplete` (#905).
/// - **Button**:
///   - `ButtonImportance` unset: `DefaultButton=true` -> `"Main"`;
///     `DefaultButton` unset & `ShapeRepresentation="None"` -> `"Supplementary"`.
///   - `BackColor="auto"` -> dropped.
/// - **Page**:
///   - `ScrollOnCompress`: unset -> `"false"`.
///   - `Group`: unset -> `"Vertical"`.
/// - **UsualGroup**:
///   - `Representation`: unset -> `"WeakSeparation"`.
///   - `Group`: unset -> `"HorizontalIfPossible"`.
///   - `ControlRepresentation`: `"Picture"` -> `"Button"`, any other value fails closed.
/// - **PictureDecoration / PictureField**:
///   - Preserve explicit `PictureColor`. Only 2.21 copies `TextColor` when unset.
/// - **Fields (`InputField`, `CheckBoxField`, `PictureField`, `Field`)**:
///   - `AutoEditMode` unset & `EditMode="EnterOnInput"` -> `"true"`;
///     `EditMode` unset/`"Directly"` kept; any other value fails closed.
///   - `FormInputField` ONLY: `MarkRequiredComplete` unset & explicit
///     `AutoMarkIncomplete` (`true`/`false`) -> `"true"`/`"false"` (#905).
///   - `CellHyperlink=true`: unset `CellHyperlinkRepresentation` -> `"Show"`,
///     unset `CellHyperlinkDisplayVariant` -> `"Always"`.
///   - `FormCheckBoxField`: `CheckBoxType="Auto"` -> dropped.
/// - **Downgrade (`8.5.x -> 8.3.27`)**: refuses fail-closed if any `8.5.1+`
///   property carries an explicit non-default value.
pub fn migrate_form(form: &mut FormIr, from: ProfileId, to: ProfileId) -> Result<()> {
    if from == ProfileId::V8_3_27 && to >= ProfileId::V8_5_1 {
        upgrade_form_root(&mut form.root)?;
        for control in &mut form.controls {
            match control.kind {
                ObjectKind::FormTable => upgrade_table(control)?,
                ObjectKind::FormButton => upgrade_button(control)?,
                ObjectKind::FormPage => upgrade_page(control),
                ObjectKind::FormUsualGroup => upgrade_usual_group(control)?,
                ObjectKind::FormInputField
                | ObjectKind::FormField
                | ObjectKind::FormCheckBoxField
                | ObjectKind::FormPictureField => upgrade_field(control)?,
                _ => {}
            }
        }
    }

    // Native 8.5.1.1621 adds a TextColor alias on both picture kinds.
    // A direct legacy upgrade to 2.22 never creates that alias. Any value
    // already present in the legacy projection is explicit.
    for control in &mut form.controls {
        if matches!(
            control.kind,
            ObjectKind::FormPictureDecoration | ObjectKind::FormPictureField
        ) {
            match to {
                ProfileId::V8_5_1 => upgrade_picture_color(control),
                ProfileId::V8_5_4 if from != ProfileId::V8_3_27 => {
                    control.fields.remove(&form_schema::F_ITEM_PICTURE_COLOR);
                }
                ProfileId::V8_3_27 | ProfileId::V8_5_4 => {}
            }
        }
    }
    check_profile_representability(&form.root, to)?;
    for control in &form.controls {
        check_profile_representability(control, to)?;
    }
    Ok(())
}

fn upgrade_form_root(root: &mut IrObject) -> Result<()> {
    if root.get(form_schema::F_FORM_GROUP).is_none() {
        root.set(
            form_schema::F_FORM_GROUP,
            IrValue::Enum(Some("Vertical".to_owned())),
        );
    }
    match root
        .get(form_schema::F_FORM_WINDOW_OPENING_MODE)
        .and_then(IrValue::as_str)
    {
        None => {
            root.set(
                form_schema::F_FORM_WINDOW_OPENING_MODE,
                IrValue::Enum(Some("DontBlock".to_owned())),
            );
        }
        Some("LockOwnerWindow") => {
            root.set(
                form_schema::F_FORM_WINDOW_OPENING_MODE,
                IrValue::Enum(Some("LockOwner".to_owned())),
            );
        }
        Some("LockWholeInterface") => {}
        Some(other) => bail!("Form.WindowOpeningMode `{other}` has no 8.5.1 upgrade"),
    }
    if root.get(form_schema::F_FORM_SHOW_COMMAND_BAR).is_none() {
        match root
            .get(form_schema::F_FORM_COMMAND_BAR_LOCATION)
            .and_then(IrValue::as_str)
        {
            None => {}
            Some("Top" | "Bottom") => {
                root.set(
                    form_schema::F_FORM_SHOW_COMMAND_BAR,
                    IrValue::Enum(Some("true".to_owned())),
                );
            }
            Some("None") => {
                root.set(
                    form_schema::F_FORM_SHOW_COMMAND_BAR,
                    IrValue::Enum(Some("false".to_owned())),
                );
            }
            Some(other) => bail!("Form.CommandBarLocation `{other}` has no 8.5.1 upgrade"),
        }
    }
    Ok(())
}

fn upgrade_table(table: &mut IrObject) -> Result<()> {
    if table.get(form_schema::F_TABLE_ROW_SELECTION_MODE).is_none() {
        table.set(
            form_schema::F_TABLE_ROW_SELECTION_MODE,
            IrValue::Enum(Some("Cell".to_owned())),
        );
    }
    match table
        .fields
        .remove(&form_schema::F_TABLE_USE_ALTERNATION_ROW_COLOR)
    {
        None => {
            if table
                .get(form_schema::F_TABLE_USE_ALTERNATION_ROW_COLOR_BWA)
                .is_none()
            {
                table.set(
                    form_schema::F_TABLE_USE_ALTERNATION_ROW_COLOR_BWA,
                    IrValue::Enum(Some("false".to_owned())),
                );
            }
        }
        Some(IrValue::Bool(true)) => {}
        Some(other) => {
            bail!("Table.UseAlternationRowColor `{other:?}` has no 8.5.1 upgrade");
        }
    }
    for (old, new) in [
        (
            form_schema::F_TABLE_HORIZONTAL_LINES,
            form_schema::F_TABLE_HORIZONTAL_LINES_BWA,
        ),
        (
            form_schema::F_TABLE_VERTICAL_LINES,
            form_schema::F_TABLE_VERTICAL_LINES_BWA,
        ),
    ] {
        if let Some(value) = table.fields.remove(&old) {
            let spelled = match value {
                IrValue::Bool(b) => if b { "true" } else { "false" }.to_owned(),
                other => bail!("Table.{} `{other:?}` has no 8.5.1 upgrade", old.0),
            };
            table.set(new, IrValue::Enum(Some(spelled)));
        }
    }
    let user_settings = table
        .get(form_schema::F_TABLE_DATA_PATH)
        .and_then(IrValue::as_str)
        .is_some_and(|path| path.ends_with(".UserSettings"));
    if user_settings
        && table
            .get(form_schema::F_TABLE_COMPLEX_SETTINGS_VIEW_MODE)
            .is_none()
    {
        table.set(
            form_schema::F_TABLE_COMPLEX_SETTINGS_VIEW_MODE,
            IrValue::Enum(Some("Show".to_owned())),
        );
    }
    Ok(())
}

fn upgrade_button(button: &mut IrObject) -> Result<()> {
    if button.get(form_schema::F_BUTTON_IMPORTANCE).is_none() {
        let default = button.get(form_schema::F_BUTTON_DEFAULT_BUTTON);
        let shape = button
            .get(form_schema::F_BUTTON_SHAPE_REPRESENTATION)
            .and_then(IrValue::as_str);
        match (default, shape) {
            (Some(IrValue::Bool(true)), _) => {
                button.set(
                    form_schema::F_BUTTON_IMPORTANCE,
                    IrValue::Enum(Some("Main".to_owned())),
                );
            }
            (None, Some("None")) => {
                button.set(
                    form_schema::F_BUTTON_IMPORTANCE,
                    IrValue::Enum(Some("Supplementary".to_owned())),
                );
            }
            (None, _) => {}
            (Some(other), _) => bail!("Button.DefaultButton `{other:?}` has no 8.5.1 upgrade"),
        }
    }
    if button
        .get(form_schema::F_ITEM_BACK_COLOR)
        .and_then(IrValue::as_str)
        == Some("auto")
    {
        button.fields.remove(&form_schema::F_ITEM_BACK_COLOR);
    }
    Ok(())
}

fn upgrade_page(page: &mut IrObject) {
    if page.get(form_schema::F_PAGE_SCROLL_ON_COMPRESS).is_none() {
        page.set(
            form_schema::F_PAGE_SCROLL_ON_COMPRESS,
            IrValue::Enum(Some("false".to_owned())),
        );
    }
    if page.get(form_schema::F_PAGE_GROUP).is_none() {
        page.set(
            form_schema::F_PAGE_GROUP,
            IrValue::Enum(Some("Vertical".to_owned())),
        );
    }
}

fn upgrade_usual_group(group: &mut IrObject) -> Result<()> {
    if group
        .get(form_schema::F_USUAL_GROUP_REPRESENTATION)
        .is_none()
    {
        group.set(
            form_schema::F_USUAL_GROUP_REPRESENTATION,
            IrValue::Enum(Some("WeakSeparation".to_owned())),
        );
    }
    if group.get(form_schema::F_USUAL_GROUP_GROUP).is_none() {
        group.set(
            form_schema::F_USUAL_GROUP_GROUP,
            IrValue::Enum(Some("HorizontalIfPossible".to_owned())),
        );
    }
    match group
        .get(form_schema::F_USUAL_GROUP_CONTROL_REPRESENTATION)
        .and_then(IrValue::as_str)
    {
        None => {}
        Some("Picture") => {
            group.set(
                form_schema::F_USUAL_GROUP_CONTROL_REPRESENTATION,
                IrValue::Enum(Some("Button".to_owned())),
            );
        }
        Some(other) => {
            bail!("UsualGroup.ControlRepresentation `{other}` has no 8.5.1 upgrade");
        }
    }
    Ok(())
}

fn upgrade_picture_color(item: &mut IrObject) {
    if item.get(form_schema::F_ITEM_PICTURE_COLOR).is_none()
        && let Some(color) = item
            .get(form_schema::F_ITEM_TEXT_COLOR)
            .and_then(IrValue::as_str)
            .map(str::to_owned)
    {
        item.set(form_schema::F_ITEM_PICTURE_COLOR, IrValue::Str(color));
    }
}

fn upgrade_field(field: &mut IrObject) -> Result<()> {
    if field.get(form_schema::F_INPUT_AUTO_EDIT_MODE).is_none() {
        match field
            .get(form_schema::F_FIELD_EDIT_MODE)
            .and_then(IrValue::as_str)
        {
            Some("EnterOnInput") => {
                field.set(
                    form_schema::F_INPUT_AUTO_EDIT_MODE,
                    IrValue::Enum(Some("true".to_owned())),
                );
            }
            None | Some("Directly") => {}
            Some(other) => {
                bail!("{:?}.EditMode `{other}` has no 8.5.1 upgrade", field.kind);
            }
        }
    }
    if field.kind == ObjectKind::FormInputField
        && field
            .get(form_schema::F_INPUT_MARK_REQUIRED_COMPLETE)
            .is_none()
    {
        match field.get(form_schema::F_INPUT_AUTO_MARK_INCOMPLETE) {
            None => {}
            Some(IrValue::Bool(auto_mark)) => {
                field.set(
                    form_schema::F_INPUT_MARK_REQUIRED_COMPLETE,
                    IrValue::Enum(Some(if *auto_mark { "true" } else { "false" }.to_owned())),
                );
            }
            Some(other) => {
                bail!("FormInputField.AutoMarkIncomplete `{other:?}` has no 8.5.1 upgrade");
            }
        }
    }
    match field.get(form_schema::F_FIELD_CELL_HYPERLINK) {
        None => {}
        Some(IrValue::Bool(true)) => {
            if field
                .get(form_schema::F_INPUT_CELL_HYPERLINK_REPRESENTATION)
                .is_none()
            {
                field.set(
                    form_schema::F_INPUT_CELL_HYPERLINK_REPRESENTATION,
                    IrValue::Enum(Some("Show".to_owned())),
                );
            }
            if field
                .get(form_schema::F_INPUT_CELL_HYPERLINK_DISPLAY_VARIANT)
                .is_none()
            {
                field.set(
                    form_schema::F_INPUT_CELL_HYPERLINK_DISPLAY_VARIANT,
                    IrValue::Enum(Some("Always".to_owned())),
                );
            }
        }
        Some(other) => {
            bail!(
                "{:?}.CellHyperlink `{other:?}` has no 8.5.1 upgrade",
                field.kind
            );
        }
    }
    if field.kind == ObjectKind::FormCheckBoxField
        && field
            .get(form_schema::F_FIELD_CHECK_BOX_TYPE)
            .and_then(IrValue::as_str)
            == Some("Auto")
    {
        field.fields.remove(&form_schema::F_FIELD_CHECK_BOX_TYPE);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrate_form_applies_all_proven_8_3_27_to_8_5_1_upgrade_rules() {
        let mut root = IrObject::new(ObjectKind::Form, "");
        root.set(
            form_schema::F_FORM_WINDOW_OPENING_MODE,
            IrValue::Enum(Some("LockOwnerWindow".to_owned())),
        );
        root.set(
            form_schema::F_FORM_COMMAND_BAR_LOCATION,
            IrValue::Enum(Some("Top".to_owned())),
        );

        let mut table = IrObject::new(ObjectKind::FormTable, "");
        table.set(
            form_schema::F_TABLE_DATA_PATH,
            IrValue::Str("КомпоновщикНастроек.UserSettings".to_owned()),
        );
        table.set(form_schema::F_TABLE_HORIZONTAL_LINES, IrValue::Bool(false));
        table.set(form_schema::F_TABLE_VERTICAL_LINES, IrValue::Bool(true));
        table.set(
            form_schema::F_TABLE_AUTO_MARK_INCOMPLETE,
            IrValue::Bool(true),
        );

        let mut button_main = IrObject::new(ObjectKind::FormButton, "");
        button_main.set(form_schema::F_BUTTON_DEFAULT_BUTTON, IrValue::Bool(true));
        button_main.set(
            form_schema::F_ITEM_BACK_COLOR,
            IrValue::Str("auto".to_owned()),
        );

        let mut button_supp = IrObject::new(ObjectKind::FormButton, "");
        button_supp.set(
            form_schema::F_BUTTON_SHAPE_REPRESENTATION,
            IrValue::Str("None".to_owned()),
        );

        let page = IrObject::new(ObjectKind::FormPage, "");

        let mut usual_group = IrObject::new(ObjectKind::FormUsualGroup, "");
        usual_group.set(
            form_schema::F_USUAL_GROUP_CONTROL_REPRESENTATION,
            IrValue::Enum(Some("Picture".to_owned())),
        );

        let mut pic_dec = IrObject::new(ObjectKind::FormPictureDecoration, "");
        pic_dec.set(
            form_schema::F_ITEM_TEXT_COLOR,
            IrValue::Str("style:AccentColor".to_owned()),
        );

        let mut input = IrObject::new(ObjectKind::FormInputField, "");
        input.set(
            form_schema::F_FIELD_EDIT_MODE,
            IrValue::Enum(Some("EnterOnInput".to_owned())),
        );
        input.set(
            form_schema::F_INPUT_AUTO_MARK_INCOMPLETE,
            IrValue::Bool(true),
        );
        input.set(form_schema::F_FIELD_CELL_HYPERLINK, IrValue::Bool(true));

        let mut checkbox = IrObject::new(ObjectKind::FormCheckBoxField, "");
        checkbox.set(
            form_schema::F_FIELD_CHECK_BOX_TYPE,
            IrValue::Enum(Some("Auto".to_owned())),
        );

        let mut pic_field = IrObject::new(ObjectKind::FormPictureField, "");
        pic_field.set(
            form_schema::F_ITEM_TEXT_COLOR,
            IrValue::Str("#112233".to_owned()),
        );

        let mut form = FormIr {
            root,
            controls: vec![
                table,
                button_main,
                button_supp,
                page,
                usual_group,
                pic_dec,
                input,
                checkbox,
                pic_field,
            ],
        };

        migrate_form(&mut form, ProfileId::V8_3_27, ProfileId::V8_5_1)
            .expect("upgrade form 8.3.27 -> 8.5.1");

        // Root
        assert_eq!(
            form.root
                .get(form_schema::F_FORM_GROUP)
                .and_then(IrValue::as_str),
            Some("Vertical")
        );
        assert_eq!(
            form.root
                .get(form_schema::F_FORM_WINDOW_OPENING_MODE)
                .and_then(IrValue::as_str),
            Some("LockOwner")
        );
        assert_eq!(
            form.root
                .get(form_schema::F_FORM_SHOW_COMMAND_BAR)
                .and_then(IrValue::as_str),
            Some("true")
        );

        // Table
        let t = &form.controls[0];
        assert_eq!(
            t.get(form_schema::F_TABLE_ROW_SELECTION_MODE)
                .and_then(IrValue::as_str),
            Some("Cell")
        );
        assert_eq!(
            t.get(form_schema::F_TABLE_USE_ALTERNATION_ROW_COLOR_BWA)
                .and_then(IrValue::as_str),
            Some("false")
        );
        assert_eq!(t.get(form_schema::F_TABLE_HORIZONTAL_LINES), None);
        assert_eq!(
            t.get(form_schema::F_TABLE_HORIZONTAL_LINES_BWA)
                .and_then(IrValue::as_str),
            Some("false")
        );
        assert_eq!(
            t.get(form_schema::F_TABLE_VERTICAL_LINES_BWA)
                .and_then(IrValue::as_str),
            Some("true")
        );
        assert_eq!(
            t.get(form_schema::F_TABLE_COMPLEX_SETTINGS_VIEW_MODE)
                .and_then(IrValue::as_str),
            Some("Show")
        );
        assert_eq!(t.get(form_schema::F_TABLE_MARK_REQUIRED_COMPLETE), None);

        // Buttons
        let b1 = &form.controls[1];
        assert_eq!(
            b1.get(form_schema::F_BUTTON_IMPORTANCE)
                .and_then(IrValue::as_str),
            Some("Main")
        );
        assert_eq!(b1.get(form_schema::F_ITEM_BACK_COLOR), None);
        let b2 = &form.controls[2];
        assert_eq!(
            b2.get(form_schema::F_BUTTON_IMPORTANCE)
                .and_then(IrValue::as_str),
            Some("Supplementary")
        );

        // Page
        let p = &form.controls[3];
        assert_eq!(
            p.get(form_schema::F_PAGE_SCROLL_ON_COMPRESS)
                .and_then(IrValue::as_str),
            Some("false")
        );
        assert_eq!(
            p.get(form_schema::F_PAGE_GROUP).and_then(IrValue::as_str),
            Some("Vertical")
        );

        // UsualGroup
        let g = &form.controls[4];
        assert_eq!(
            g.get(form_schema::F_USUAL_GROUP_REPRESENTATION)
                .and_then(IrValue::as_str),
            Some("WeakSeparation")
        );
        assert_eq!(
            g.get(form_schema::F_USUAL_GROUP_GROUP)
                .and_then(IrValue::as_str),
            Some("HorizontalIfPossible")
        );
        assert_eq!(
            g.get(form_schema::F_USUAL_GROUP_CONTROL_REPRESENTATION)
                .and_then(IrValue::as_str),
            Some("Button")
        );

        // PictureDecoration
        let pd = &form.controls[5];
        assert_eq!(
            pd.get(form_schema::F_ITEM_PICTURE_COLOR)
                .and_then(IrValue::as_str),
            Some("style:AccentColor")
        );

        // InputField
        let inp = &form.controls[6];
        assert_eq!(
            inp.get(form_schema::F_INPUT_AUTO_EDIT_MODE)
                .and_then(IrValue::as_str),
            Some("true")
        );
        assert_eq!(
            inp.get(form_schema::F_INPUT_MARK_REQUIRED_COMPLETE)
                .and_then(IrValue::as_str),
            Some("true")
        );
        assert_eq!(
            inp.get(form_schema::F_INPUT_CELL_HYPERLINK_REPRESENTATION)
                .and_then(IrValue::as_str),
            Some("Show")
        );
        assert_eq!(
            inp.get(form_schema::F_INPUT_CELL_HYPERLINK_DISPLAY_VARIANT)
                .and_then(IrValue::as_str),
            Some("Always")
        );

        // CheckBoxField
        let cb = &form.controls[7];
        assert_eq!(cb.get(form_schema::F_FIELD_CHECK_BOX_TYPE), None);

        // PictureField
        let pf = &form.controls[8];
        assert_eq!(
            pf.get(form_schema::F_ITEM_PICTURE_COLOR)
                .and_then(IrValue::as_str),
            Some("#112233")
        );
    }

    #[test]
    fn migrate_form_fails_closed_on_unknown_upgrade_values_and_lossy_downgrade() {
        let mut bad_root = IrObject::new(ObjectKind::Form, "");
        bad_root.set(
            form_schema::F_FORM_WINDOW_OPENING_MODE,
            IrValue::Enum(Some("UnexpectedMode".to_owned())),
        );
        let mut form = FormIr::new(bad_root);
        let err = migrate_form(&mut form, ProfileId::V8_3_27, ProfileId::V8_5_1).unwrap_err();
        assert!(err.to_string().contains("WindowOpeningMode"), "{err}");

        let mut v85_button = IrObject::new(ObjectKind::FormButton, "");
        v85_button.set(
            form_schema::F_BUTTON_IMPORTANCE,
            IrValue::Enum(Some("Main".to_owned())),
        );
        let mut v85_form = FormIr {
            root: IrObject::new(ObjectKind::Form, ""),
            controls: vec![v85_button],
        };
        let err = migrate_form(&mut v85_form, ProfileId::V8_5_1, ProfileId::V8_3_27).unwrap_err();
        assert!(err.to_string().contains("ButtonImportance"), "{err}");
    }
}
