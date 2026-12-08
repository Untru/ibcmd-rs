//! Explicit, isolated `IR -> IR` migrations between platform profiles.
//!
//! Keeping cross-version semantic projections separate from `BraceCodec`,
//! `DesignerXmlCodec`, and `EdtCodec` prevents version-upgrade rules from
//! leaking into serialization or requiring `2.22 -> 2.21 -> 2.20` chains.

use anyhow::Result;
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
/// Proven native 8.3.27 -> 8.5.1 behavior (#905):
/// - `FormInputField`: an explicit `AutoMarkIncomplete` (`true`/`false`) projects
///   to `MarkRequiredComplete` (`true`/`false`) when `MarkRequiredComplete` is unset.
/// - `FormTable`: `AutoMarkIncomplete` does **NOT** synthesize `MarkRequiredComplete`.
/// - Downgrade (`8.5.x -> 8.3.27`): refuses fail-closed if `ChildItemsTitleLocation`,
///   `Table.MarkRequiredComplete`, `Table.HierarchyPanelLocation`, or
///   `InputField.MarkRequiredComplete` has an explicit non-default value.
pub fn migrate_form(form: &mut FormIr, from: ProfileId, to: ProfileId) -> Result<()> {
    if from == ProfileId::V8_3_27 && to >= ProfileId::V8_5_1 {
        for control in &mut form.controls {
            if control.kind == ObjectKind::FormInputField
                && control
                    .get(form_schema::F_INPUT_MARK_REQUIRED_COMPLETE)
                    .is_none()
                && let Some(IrValue::Bool(auto_mark)) = control
                    .get(form_schema::F_INPUT_AUTO_MARK_INCOMPLETE)
                    .cloned()
            {
                control.set(
                    form_schema::F_INPUT_MARK_REQUIRED_COMPLETE,
                    IrValue::Enum(Some(if auto_mark { "true" } else { "false" }.to_owned())),
                );
            }
        }
    }

    check_profile_representability(&form.root, to)?;
    for control in &form.controls {
        check_profile_representability(control, to)?;
    }
    Ok(())
}
