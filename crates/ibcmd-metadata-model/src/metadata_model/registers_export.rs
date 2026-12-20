//! Projection checks for staged register rows and names of owned recalculations.
use super::{
    INFORMATION_REGISTER_PERIODICITY, IR_ATTRIBUTES, IR_DIMENSIONS, IR_RESOURCES, WRITE_MODE,
};
use crate::metadata_model::brace::Brace;
use crate::metadata_model::export::values::{bool_text, code_text};
use crate::metadata_model::export::{ExportContext, ObjectNames, atom, item};
use anyhow::{Result, anyhow, bail};
use ibcmd_schema::information_register_policy as ir_policy;

fn effective_main_filter_on_period(owner: &[Brace]) -> Result<bool> {
    let stored_filter =
        bool_text(item(owner, ir_policy::MAIN_FILTER_ON_PERIOD_SLOT)?)?.parse::<bool>()?;
    let periodicity = code_text(
        item(owner, ir_policy::PERIODICITY_SLOT)?,
        INFORMATION_REGISTER_PERIODICITY,
    )?;
    let write_mode = code_text(item(owner, ir_policy::WRITE_MODE_SLOT)?, WRITE_MODE)?;
    ir_policy::main_filter_on_period(stored_filter, periodicity, write_mode)
        .ok_or_else(|| anyhow!("unsupported information-register filter policy"))
}

/// Compare the complete rebuilt descriptor against only the measured native
/// dormant projection on a private copy. Callers still promote original
/// ConfigSave bytes. Unknown framing or any unrelated changed field refuses.
pub fn matches_native_information_register_projection(
    stored: &Brace,
    rebuilt: &Brace,
    context: &ExportContext,
) -> Result<bool> {
    if stored == rebuilt {
        return Ok(true);
    }
    let mut projected = stored.clone();
    let root = projected
        .as_list_mut()
        .ok_or_else(|| anyhow!("not a register descriptor"))?;
    let [_, Brace::List(owner), _, collections @ ..] = root.as_mut_slice() else {
        bail!("not a register descriptor");
    };
    let filter = effective_main_filter_on_period(owner)?;
    owner[ir_policy::MAIN_FILTER_ON_PERIOD_SLOT] = Brace::flag(filter);
    for collection in collections {
        let fields = collection
            .as_list_mut()
            .ok_or_else(|| anyhow!("not a register collection"))?;
        let [class, _, members @ ..] = fields.as_mut_slice() else {
            bail!("not a register collection");
        };
        if ![IR_RESOURCES, IR_ATTRIBUTES, IR_DIMENSIONS].contains(&atom(class)?) {
            continue;
        }
        for member in members {
            let wrapper = member
                .as_list_mut()
                .ok_or_else(|| anyhow!("not a register member"))?;
            let [Brace::List(record), _] = wrapper.as_mut_slice() else {
                bail!("not a register member");
            };
            let [_, body, ..] = record.as_mut_slice() else {
                bail!("not a register member record");
            };
            crate::metadata_model::attribute::export::project_native_fill_value(
                body,
                &context.names,
            )?;
        }
    }
    Ok(projected == *rebuilt)
}

pub(crate) fn owned_names(kind: &str, row: &Brace, owner: &str) -> Result<ObjectNames> {
    if kind != "Recalculation" {
        bail!("{kind} is not an owned register kind");
    }
    let register = owner
        .strip_prefix("CalculationRegister.")
        .filter(|name| !name.contains('.'))
        .ok_or_else(|| anyhow!("a recalculation's owner is a calculation register, not {owner}"))?;
    let mut out = super::super::ir_codec::names(
        super::super::ir_codec::IrCodec::Db(ibcmd_format_schema::ObjectKind::Recalculation),
        row,
    )?;
    out.full_name = format!("{owner}.{}", out.full_name);
    for (name, _) in &mut out.children {
        *name = format!("{owner}.{name}");
    }
    for typ in &mut out.types {
        if let Some((prefix, tail)) = typ.name.split_once('.') {
            typ.name = format!("{prefix}.{register}.{tail}");
        }
    }
    Ok(out)
}
