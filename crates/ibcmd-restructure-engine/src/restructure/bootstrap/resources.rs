//! Complete common resource descriptors and owner-bound scalar payloads.

use anyhow::{Context, Result, bail, ensure};
use ibcmd_compiler_families::compiler::families::{
    assets::{SourceAssetCodec, SourceAssetRegistry, SourceAssetRole, verify_picture_source},
    template_payload,
};
use ibcmd_metadata_model::metadata_model::{
    ObjectXml,
    bodies_rows::body_row_suffix,
    brace::parse_row_strict,
    common::{CommonPicture, Header, Template, validate_registry_identity},
    export::{ExportContext, decode_object, write_document},
    xml::MetadataXml,
};
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    service_cache::{COMMON_PICTURE_KIND, COMMON_TEMPLATE_KIND, ScalarTemplateKind},
};
use std::path::Path;

#[derive(Clone, Copy, Debug)]
pub(super) enum Body {
    Picture,
    Template(ScalarTemplateKind),
}

/// Require complete AST identity via the typed descriptor's inverse writer.
/// This refuses all unknown envelopes, fields and malformed reserved values,
/// even if the older exporter could project them into a valid XML document.
pub(super) fn decode(kind: &str, blob: &[u8], context: &ExportContext) -> Result<(Header, Body)> {
    let tree = parse_row_strict(&inflate_complete_row(blob)?)?;
    let xml = write_document(&decode_object(kind, &tree, context)?, &context.version);
    let document = MetadataXml::parse(xml.as_bytes())?;
    let element = document.object()?;
    let properties = element
        .child("Properties")
        .context("common resource properties")?;
    let object = ObjectXml {
        element,
        kind,
        uuid: element
            .attr("uuid")
            .context("common resource UUID")?
            .to_owned(),
        name: properties
            .child_text("Name")
            .context("common resource name")?
            .to_owned(),
        path: Path::new(""),
    };
    let (header, body) = match kind {
        COMMON_PICTURE_KIND => {
            let picture = CommonPicture::from_xml(&object)?;
            ensure!(
                picture.to_brace() == tree,
                "common picture has an unrepresented descriptor field"
            );
            (picture.header, Body::Picture)
        }
        COMMON_TEMPLATE_KIND => {
            let template = Template::from_xml(&object)?;
            ensure!(
                template.to_common_brace() == tree,
                "common template has an unrepresented descriptor field"
            );
            let body = ScalarTemplateKind::from_native_code(template.template_type).context(
                "initial common template body/service generation for this kind is not implemented",
            )?;
            (template.header, Body::Template(body))
        }
        _ => bail!("not an admitted common resource"),
    };
    validate_registry_identity(&header.name, &header.synonym)?;
    ensure!(
        ibcmd_1c_text::is_source_path_segment(&header.name),
        "common resource name is not representable"
    );
    Ok((header, body))
}

pub(super) fn validate(kind: &str, body: Body, suffix: &str, blob: &[u8]) -> Result<()> {
    match body {
        Body::Picture => {
            let route = SourceAssetRegistry
                .route_by_suffix(kind, suffix)
                .context("picture row is not a declared source-asset route")?;
            ensure!(
                route.role() == SourceAssetRole::Picture
                    && route.codec() == SourceAssetCodec::Picture,
                "initial picture asset role is unsupported"
            );
            verify_picture_source(blob)?;
        }
        Body::Template(template) => {
            ensure!(
                Some(suffix) == body_row_suffix(kind),
                "template row has an undeclared body suffix"
            );
            match template {
                ScalarTemplateKind::Text => {
                    template_payload::verify_text_source(blob)?;
                }
                ScalarTemplateKind::Binary => {
                    template_payload::verify_binary_source(blob)?;
                }
            }
        }
    }
    Ok(())
}
