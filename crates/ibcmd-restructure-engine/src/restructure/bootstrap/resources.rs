//! Strict resource descriptors and unchanged, owner-bound payloads.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, bail, ensure};
use ibcmd_compiler_families::compiler::bodies::{dcs_frame, mxl, template_kind::TemplateKind};
use ibcmd_compiler_families::compiler::families::{
    assets::{
        SourceAssetCodec, SourceAssetRegistry, SourceAssetRole, analyze_help_search_plaintext,
        decode_picture, validate_help_plaintext,
    },
    template_payload,
};
use ibcmd_metadata_model::metadata_model::{
    bodies_flowchart::validate_graphical_template,
    bodies_rows::body_row_suffix,
    brace::{NIL_UUID, parse_row_strict},
    common::{CommonResourceServiceFacts, common_resource_service_facts},
    export::ExportContext,
};
use ibcmd_restructure::{
    configuration_service::{ConfigurationVersions, inflate_complete_row},
    help_search::{self, HelpDocument},
    service_cache::{self as protocol, COMMON_PICTURE_KIND, COMMON_TEMPLATE_KIND, TEMPLATE_KIND},
};
use uuid::Uuid;

use super::ServiceRow;
use crate::restructure::{caches::facts::ObjectFacts, names::deflate};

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
                    template_payload::verify_text_source(blob, &mut || Ok(()))?;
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

/// Catalog and Document help is stored in its declared owner asset. The body
/// itself is preserved verbatim; the HelpProps entry is built from its presence.
pub(super) fn validate_help(blob: &[u8]) -> Result<()> {
    validate_help_plaintext(&inflate_complete_row(blob)?)?;
    Ok(())
}

pub(super) fn has_help(staged: &BTreeMap<String, &Vec<u8>>, kind: &str, owner: &str) -> bool {
    SourceAssetRegistry
        .route(kind, SourceAssetRole::Help)
        .is_some_and(|route| staged.contains_key(&format!("{owner}{}", route.suffix())))
}

/// Build the literal index from the same staged Help bodies and version IDs
/// that the transaction promotes to Config. Linguistic expansion is separate.
pub(super) fn plan_initial_help_search<'a>(
    staged: &BTreeMap<String, &Vec<u8>>,
    objects: impl IntoIterator<Item = &'a ObjectFacts>,
    language_codes: &BTreeMap<String, String>,
    default_language_uuid: &str,
    versions: &ConfigurationVersions,
) -> Result<Option<Vec<ServiceRow>>> {
    let default_language = language_codes.get(default_language_uuid);
    ensure!(
        default_language.is_some() || default_language_uuid == NIL_UUID,
        "default HelpSearch language has no descriptor"
    );
    let mut sources = Vec::new();
    let mut has_owner = false;
    for facts in objects {
        let Some(route) = SourceAssetRegistry.route(&facts.kind, SourceAssetRole::Help) else {
            continue;
        };
        let name = format!("{}{}", facts.uuid, route.suffix());
        let Some(body) = staged.get(&name) else {
            continue;
        };
        has_owner = true;
        let version = versions
            .entries
            .get(&name)
            .context("HelpSearch body has no version")?;
        let version = Uuid::parse_str(version)?;
        // Native CF load may leave an unversioned trailing Help asset. The
        // body remains in the configuration, but the initial master index
        // has no document until the asset obtains a real fingerprint.
        if version.is_nil() {
            continue;
        }
        let pages = analyze_help_search_plaintext(&inflate_complete_row(body)?)?;
        let Ok(pages) = pages
            .into_iter()
            .map(|(language, page)| page.map(|text| (language, text)))
            .collect::<Result<BTreeMap<_, _>, _>>()
        else {
            // Keep the complete stored Help body. A partially indexed page
            // would publish misleading positions for an unclassified HTML encoding.
            return Ok(None);
        };
        let version_le = version.to_bytes_le();
        let label = protocol::help_search_kind_label(&facts.kind)
            .context("HelpSearch owner kind has no measured display label")?;
        let synonym = facts.synonym.iter().find(|(language, text)| {
            default_language.is_some_and(|default| language == default) && !text.is_empty()
        });
        let name = synonym.map_or(facts.name.as_str(), |(_, text)| text.as_str());
        let fallback_title = format!("{label} {name}")
            .replace("\r\n", " ")
            .replace(['\r', '\n', '\t'], " ");
        sources.push((
            version_le,
            protocol::help_search_document_url(&facts.uuid),
            fallback_title,
            pages,
        ));
    }
    ensure!(has_owner, "HelpSearch body has no indexed owner");
    let mut rows = Vec::new();
    for language in language_codes.values().collect::<BTreeSet<_>>() {
        let mut documents = Vec::with_capacity(sources.len());
        for (at, (version_le, url, fallback_title, pages)) in sources.iter().enumerate() {
            let mut positions = BTreeMap::<String, Vec<u32>>::new();
            let page = pages.get(language);
            if let Some(page) = page {
                for (position, literal) in page.literals.iter().enumerate() {
                    positions
                        .entry(literal.clone())
                        .or_default()
                        .push(u32::try_from(position)?);
                }
            }
            documents.push(HelpDocument {
                id: u32::try_from(at + 1)?,
                version_le: *version_le,
                url: url.clone(),
                title: page
                    .and_then(|page| page.title.as_ref())
                    .unwrap_or(fallback_title)
                    .clone(),
                positions,
            });
        }
        let index = help_search::encode(&documents)?;
        for (name, payload) in protocol::help_search_file_names(language).zip([
            index.documents,
            index.postings,
            index.vocabulary,
        ]) {
            rows.push(ServiceRow {
                name,
                bytes: deflate(&payload)?,
            });
        }
    }
    Ok(Some(rows))
}
