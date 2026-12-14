//! Descriptor-owned service facts and strict admission of managed bodies.
use crate::restructure::caches::{
    root::{Collection, kind_of_class},
    synonyms::Synonyms,
};
use anyhow::{Context, Result};
use ibcmd_metadata_model::metadata_model::{
    common::{CommonFormServiceFacts, common_form_service_facts},
    export::ExportContext,
    xml::MetadataXml,
};
use ibcmd_restructure::configuration_service::inflate_complete_row;

/// The closed registry verifier proves exact stored descriptor reconstruction.
pub(super) fn decode(xml: &[u8]) -> Result<CommonFormServiceFacts> {
    let xml = MetadataXml::parse(xml)?;
    let object = xml.object()?;
    let properties = object
        .child("Properties")
        .context("CommonForm has no properties")?;
    let mut facts = common_form_service_facts(
        object.attr("uuid").context("CommonForm has no identity")?,
        properties,
    )?;
    for (_, text) in facts
        .extended_presentation
        .iter_mut()
        .chain(&mut facts.explanation)
    {
        *text = ibcmd_metadata_model::metadata_model::native_text(text);
    }
    Ok(facts)
}

pub(super) fn validate_body(blob: &[u8], context: &ExportContext) -> Result<()> {
    let plain = inflate_complete_row(blob)?;
    let text = std::str::from_utf8(&plain).context("managed-form bundle is not UTF-8")?;
    // Existing measured container reader; publication retains the exact bytes.
    let refs = ibcmd_1c_text::uuid_like_values(text)
        .into_iter()
        .filter_map(|uuid| {
            context
                .names
                .type_name(&uuid)
                .or_else(|| context.names.name(&uuid))
                .map(|name| (uuid, name.to_owned()))
        })
        .collect();
    ibcmd_form_body::FormBodyContainer::validate_retained(text, &refs)?;
    Ok(())
}

pub(super) fn add_presentations(
    forms: &[CommonFormServiceFacts],
    synonyms: &mut Synonyms,
    collections: &[Collection],
) -> Result<()> {
    for form in forms {
        for (property, values) in [
            ("ExtendedPresentation", &form.extended_presentation),
            ("Explanation", &form.explanation),
        ] {
            if !values.is_empty() {
                synonyms.add_initial_object(
                    property,
                    &form.header.uuid,
                    values,
                    collections,
                    &kind_of_class,
                )?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_presentations_keep_native_line_breaks() {
        let xml =
            br#"<MetaDataObject><CommonForm uuid="843b4c43-352f-4dda-87ae-78f14dad83a6"><Properties>
        <Name>Form</Name><FormType>Managed</FormType>
        <Explanation><item><lang>en</lang><content>First
Second</content></item></Explanation>
        <ExtendedPresentation><item><lang>en</lang><content>Long
Name</content></item></ExtendedPresentation>
        </Properties></CommonForm></MetaDataObject>"#;
        let facts = decode(xml).unwrap();
        assert_eq!(facts.explanation, [("en".into(), "First\r\nSecond".into())]);
        assert_eq!(
            facts.extended_presentation,
            [("en".into(), "Long\r\nName".into())]
        );
    }
}
