//! Strict resource descriptors and unchanged, owner-bound payloads.
use std::collections::BTreeMap;

use anyhow::{Context, Result, bail, ensure};
use ibcmd_compiler_families::compiler::bodies::{dcs_frame, mxl, template_kind::TemplateKind};
use ibcmd_compiler_families::compiler::families::{
    assets::{SourceAssetCodec, SourceAssetRegistry, SourceAssetRole, decode_picture},
    template_payload,
};
use ibcmd_metadata_model::metadata_model::{
    bodies_flowchart::validate_graphical_template,
    bodies_rows::body_row_suffix,
    brace::parse_row_strict,
    common::{CommonResourceServiceFacts, common_resource_service_facts},
    export::ExportContext,
};
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    service_cache::{COMMON_PICTURE_KIND, COMMON_TEMPLATE_KIND, TEMPLATE_KIND},
};

pub(super) fn decode(
    kind: &str,
    blob: &[u8],
    context: &ExportContext,
) -> Result<CommonResourceServiceFacts> {
    let tree = parse_row_strict(&inflate_complete_row(blob)?)?;
    let facts = common_resource_service_facts(kind, &tree, context)?;
    // Empty descriptors for every known template kind have the same registry
    // effect. A present body must additionally prove its exact storage codec.
    if let Some(kind) = facts.template_type {
        TemplateKind::parse(kind)?;
    }
    Ok(facts)
}

pub(super) fn validate(
    kind: &str,
    facts: &CommonResourceServiceFacts,
    suffix: &str,
    blob: &[u8],
    style_reference_types: &BTreeMap<String, String>,
) -> Result<()> {
    match kind {
        COMMON_PICTURE_KIND => {
            let route = SourceAssetRegistry
                .route_by_suffix(kind, suffix)
                .context("picture row is not a declared source-asset route")?;
            ensure!(
                route.role() == SourceAssetRole::Picture
                    && route.codec() == SourceAssetCodec::Picture,
                "initial picture asset role is unsupported"
            );
            decode_picture(blob)?;
        }
        COMMON_TEMPLATE_KIND | TEMPLATE_KIND => {
            ensure!(
                Some(suffix) == body_row_suffix(kind),
                "template row has an undeclared body suffix"
            );
            let template =
                TemplateKind::parse(facts.template_type.context("template type is missing")?)?;
            match template {
                TemplateKind::TextDocument => {
                    template_payload::decode_text(blob)?;
                }
                TemplateKind::BinaryData | TemplateKind::AddIn => {
                    template_payload::decode_binary(blob)?;
                }
                TemplateKind::SpreadsheetDocument => {
                    mxl::decode_evidenced_mxl(blob)?;
                }
                TemplateKind::DataCompositionSchema => {
                    dcs_frame::validate_native_schema(blob, style_reference_types)?;
                }
                TemplateKind::GraphicalSchema => {
                    validate_graphical_template(&inflate_complete_row(blob)?)?
                }
                other => bail!("initial template body codec for {other} is unsupported"),
            }
        }
        _ => bail!("not an admitted common resource"),
    }
    Ok(())
}
