//! Admit only the complete measured EnumValue permutation/addition, never a generic
//! copy of changed metadata or an inferred data replacement.
use crate::snapshot::{ConfigurationSnapshot, logical_stored_row};
use anyhow::{Context, Result, ensure};
use ibcmd_apply_check::apply_check::{ChangeOp, ReasonClass, RuleId, Verdict};
use ibcmd_restructure::{
    schema::DbSchema,
    service_cache::{DB_NAMES, ENUM_KIND, rows},
};
use ibcmd_restructure_engine::restructure::bootstrap::{
    BootstrapProfile, ExistingEnumOrderInput, ExistingEnumOrderProjection,
    project_existing_enum_order,
};
use std::collections::{BTreeMap, BTreeSet};

/// Derive the immutable recovery proof again from the saved original stage.
pub(crate) fn replan_existing_enum_order(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
) -> Result<Option<ExistingEnumOrderProjection>> {
    let (verdict, lifecycle, changed_templates) =
        super::check::check_change_with_lifecycle(source, profile)?;
    let proof = prove(source, profile, &verdict)?;
    ensure!(
        proof.is_none() || (lifecycle.is_none() && !changed_templates),
        "Enum recovery mixes an independent lifecycle"
    );
    Ok(proof)
}

pub(super) fn prove(
    source: &ConfigurationSnapshot,
    profile: BootstrapProfile,
    verdict: &Verdict,
) -> Result<Option<ExistingEnumOrderProjection>> {
    if !verdict.reasons.iter().any(|reason| {
        matches!(
            reason.rule,
            RuleId::EnumValuesReordered | RuleId::EnumValueAddedOrDropped
        )
    }) {
        return Ok(None);
    }
    // Do not absorb unrelated structural/data refusal reasons into this route.
    let supported = verdict.reasons.iter().all(|reason| {
        (reason.rule == RuleId::EnumValuesReordered
            || (reason.rule == RuleId::EnumValueAddedOrDropped
                && matches!(reason.op, Some(ChangeOp::Added | ChangeOp::Removed))))
            && reason.class == ReasonClass::Data
            && reason.kind == ENUM_KIND
    });
    ensure!(
        supported,
        "Enum value-order transition mixes unrelated restructuring"
    );
    let inventory = super::root_registry::ordinary_stage_inventory(source)?;
    ensure!(
        inventory.added_rows.is_empty()
            && inventory.removed_rows.is_empty()
            && inventory.deleted_entries.is_empty(),
        "Enum permutation changes physical configuration membership"
    );
    let params = [DB_NAMES, rows::REGISTRY, rows::XDTO]
        .into_iter()
        .map(|name| {
            Ok((
                name.to_owned(),
                logical_stored_row("Params", &source.params, name)?
                    .with_context(|| format!("Enum service preimage {name} missing"))?,
            ))
        })
        .collect::<Result<BTreeMap<_, _>>>()?;
    let schema = DbSchema::parse(&source.published_schema)?;
    let projection = project_existing_enum_order(&ExistingEnumOrderInput {
        before: &inventory.before,
        effective: &inventory.after,
        params: &params,
        schema: &schema,
        profile,
    })?;
    let expected = verdict
        .reasons
        .iter()
        .map(|reason| reason.file_name.to_ascii_lowercase())
        .collect::<BTreeSet<_>>();
    ensure!(
        projection
            .tables
            .iter()
            .map(|change| change.owner.clone())
            .collect::<BTreeSet<_>>()
            == expected,
        "Enum raw and checker owner census differs"
    );
    Ok(Some(projection))
}
