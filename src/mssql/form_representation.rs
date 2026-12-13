use super::MetadataSourceContext;
use crate::metadata_model::xml::MetadataXml;
use anyhow::{Context, Result, bail, ensure};

// The ordinary and managed layouts occupy the same row. Export chooses
// the file name from FormType. Picking either input by precedence would
// lose the other one, even if the compiler could encode it.
pub(super) fn validate(
    descriptor: &[u8],
    source: Option<&MetadataSourceContext>,
    managed: bool,
    binary: bool,
) -> Result<()> {
    ensure!(
        !(binary && managed),
        "Form.bin conflicts with Form.xml or Form/Module.bsl"
    );
    let metadata = MetadataXml::parse(descriptor)?;
    let object = metadata.object()?;
    let mut declarations = object.children_named("Properties");
    let fields = declarations.next().context("form lacks Properties")?;
    ensure!(declarations.next().is_none(), "duplicate form Properties");
    let mut types = fields.children_named("FormType");
    let declared = types.next();
    ensure!(types.next().is_none(), "duplicate FormType");
    let form_type = if let Some(field) = declared {
        ensure!(
            field.children.is_empty() && !field.is_nil(),
            "invalid FormType"
        );
        Some(field.text.as_str())
    } else if object.name == "CommonForm"
        && let Some(id) = crate::extension::inherited_form_body::adopted_form_base_uuid(descriptor)?
    {
        source.and_then(|ctx| ctx.external_common_form_type(&id))
    } else {
        None
    };
    match form_type {
        Some("Ordinary") if managed => {
            bail!("FormType Ordinary requires Form.bin instead of Form.xml or Form/Module.bsl")
        }
        Some("Managed") if binary => bail!("FormType Managed conflicts with Form.bin"),
        // An adopted form can inherit the declaration from a CFE reference.
        // Only the descriptor compiler knows whether an omission is allowed.
        Some("Ordinary" | "Managed") | None => Ok(()),
        Some(_) => bail!("unsupported FormType"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_the_declaration_on_the_owner_only() {
        for kind in ["Form", "CommonForm"] {
            for (declaration, valid) in [
                ("<FormType>Managed</FormType>", true),
                ("<FormType>Ordinary</FormType>", false),
                (
                    "<FormType>Managed</FormType><FormType>Ordinary</FormType>",
                    false,
                ),
                ("<FormType>Managed<Child/></FormType>", false),
                ("<FormType>private-value</FormType>", false),
            ] {
                let xml = format!(
                    "<MetaDataObject><{kind}><Properties><Comment>private-value</Comment>\
                       {declaration}</Properties><InternalInfo><FormType>Ordinary</FormType>\
                       </InternalInfo></{kind}></MetaDataObject>"
                );
                let result = validate(xml.as_bytes(), None, true, false);
                assert_eq!(result.is_ok(), valid);
                if let Err(error) = result {
                    let message = format!("{error:#}");
                    assert!(message.contains("FormType") && !message.contains("private-value"));
                }
            }
        }
    }

    #[test]
    fn adopted_common_form_uses_the_resolved_main_type() {
        let base = "aaaaaaaa-0000-4000-8000-000000000002";
        let descriptor = format!(
            r#"<MetaDataObject><CommonForm uuid="aaaaaaaa-0000-4000-8000-000000000001">
            <Properties><ObjectBelonging>Adopted</ObjectBelonging>
            <ExtendedConfigurationObject>{base}</ExtendedConfigurationObject>
            </Properties></CommonForm></MetaDataObject>"#
        );
        for (kind, managed) in [("Ordinary", false), ("Managed", true)] {
            let mut context = MetadataSourceContext::new(Default::default());
            context.set_external_common_form_types([(base.to_owned(), kind)].into());
            let xml = descriptor.as_bytes();
            validate(xml, Some(&context), managed, !managed).unwrap();
            let error = validate(xml, Some(&context), !managed, managed).unwrap_err();
            assert!(error.to_string().contains("FormType"));
        }
    }
}
