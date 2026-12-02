//! Strict resource descriptors and unchanged, owner-bound scalar payloads.
use anyhow::{Context, Result, bail, ensure};
use ibcmd_compiler_families::compiler::families::{
    assets::{SourceAssetCodec, SourceAssetRegistry, SourceAssetRole, decode_picture},
    template_payload,
};
use ibcmd_metadata_model::metadata_model::{
    bodies_rows::body_row_suffix,
    brace::parse_row_strict,
    common::{CommonResourceServiceFacts, common_resource_service_facts},
    export::ExportContext,
};
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    service_cache::{COMMON_PICTURE_KIND, COMMON_TEMPLATE_KIND},
};

pub(super) fn decode(
    kind: &str,
    blob: &[u8],
    context: &ExportContext,
) -> Result<CommonResourceServiceFacts> {
    let tree = parse_row_strict(&inflate_complete_row(blob)?)?;
    let facts = common_resource_service_facts(kind, &tree, context)?;
    ensure!(
        matches!(
            facts.template_type,
            None | Some("TextDocument" | "BinaryData")
        ),
        "initial template body/service generation for {:?} is not implemented",
        facts.template_type
    );
    Ok(facts)
}

pub(super) fn validate(
    kind: &str,
    facts: &CommonResourceServiceFacts,
    suffix: &str,
    blob: &[u8],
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
        COMMON_TEMPLATE_KIND => {
            ensure!(
                Some(suffix) == body_row_suffix(kind),
                "template row has an undeclared body suffix"
            );
            match facts.template_type {
                Some("TextDocument") => {
                    template_payload::decode_text(blob)?;
                }
                Some("BinaryData") => {
                    template_payload::decode_binary(blob)?;
                }
                _ => bail!("initial template body codec is unsupported"),
            }
        }
        _ => bail!("not an admitted common resource"),
    }
    Ok(())
}
