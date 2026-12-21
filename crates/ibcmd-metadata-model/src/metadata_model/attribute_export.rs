//! Native FillValue comparison projection.

use anyhow::{Result, anyhow, bail};

use crate::metadata_model::brace::Brace;
use crate::metadata_model::export::{NameIndex, list};
use crate::metadata_model::types::{
    empty_string_value, export::checked_pattern_excludes_string, undefined,
};
use ibcmd_schema::metadata_attribute_body as layout;

/// Private native-comparison projection, not an edit to the staged body.
/// Only the exactly framed dormant empty string of a known nonstring
/// domain with filling disabled has the measured nil XML projection.
pub(crate) fn project_native_fill_value(body: &mut Brace, names: &NameIndex) -> Result<()> {
    let fields = body
        .as_list_mut()
        .ok_or_else(|| anyhow!("not an attribute body"))?;
    if fields.len() != layout::FIELD_COUNT || fields.first() != Some(&Brace::num(layout::VERSION)) {
        bail!("not a supported attribute body");
    }
    let [version, _, pattern] = list(&fields[layout::TYPED_HEADER_SLOT])? else {
        bail!("not a typed attribute header");
    };
    if version != &Brace::num(layout::TYPED_HEADER_VERSION) {
        bail!("not a supported typed attribute header");
    }
    if fields[layout::FILL_VALUE_SLOT] == empty_string_value()
        && checked_pattern_excludes_string(pattern, names)? == Some(true)
    {
        if fields[layout::FILL_FROM_FILLING_VALUE_SLOT] != Brace::flag(false) {
            bail!("unmeasured active nonstring FillValue");
        }
        fields[layout::FILL_VALUE_SLOT] = undefined();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata_model::attribute::attribute_body;
    use crate::metadata_model::types::tests::{ATTRIBUTE, context, element};
    use crate::metadata_model::{ExportResolver, xml::MetadataXml};
    use ibcmd_format_schema::{ObjectKind, ProfileId};
    use ibcmd_ir::{
        db_object_codec::decode_attribute_item, typed_value::OwnerContext,
        xml_codec::encode_metadata_xml_with_resolver,
    };
    use ibcmd_restructure::brace_list;

    #[test]
    fn native_projection_rejects_active_filling_and_malformed_type_patterns() {
        let source = context();
        let names = NameIndex::from_config_index(&source.index);
        let properties = element(
            r#"<Properties><Name>Test</Name><Type><v8:Type>xs:decimal</v8:Type></Type><FillValue xsi:type="xs:string"/></Properties>"#,
        );
        let mut body = attribute_body(ATTRIBUTE, &properties, &source).unwrap();
        body.as_list_mut().unwrap()[layout::FILL_FROM_FILLING_VALUE_SLOT] = Brace::flag(true);
        let error = project_native_fill_value(&mut body, &names).unwrap_err();
        assert!(error.to_string().contains("active nonstring FillValue"));

        let fields = body.as_list_mut().unwrap();
        fields[layout::FILL_FROM_FILLING_VALUE_SLOT] = Brace::flag(false);
        let header = fields[layout::TYPED_HEADER_SLOT].as_list_mut().unwrap();
        *header.last_mut().unwrap() =
            brace_list![Brace::str("Pattern"), brace_list![Brace::str("?")]];
        let error = project_native_fill_value(&mut body, &names).unwrap_err();
        assert!(error.to_string().contains("unknown type pattern tag"));

        // Only the exact empty string enters type resolution.
        for fill in [
            brace_list![Brace::str("S"), Brace::str(""), Brace::num(99)],
            brace_list![Brace::str("S"), Brace::str("explicit")],
            undefined(),
        ] {
            body.as_list_mut().unwrap()[layout::FILL_VALUE_SLOT] = fill;
            let original = body.clone();
            project_native_fill_value(&mut body, &names).unwrap();
            assert_eq!(body, original);
        }
    }

    #[test]
    fn empty_string_fill_value_follows_the_declared_type_in_both_attribute_readers() {
        let source = context();
        let names = NameIndex::from_config_index(&source.index);
        let resolver = ExportResolver(&names);
        let owner = OwnerContext {
            kind: "Catalog",
            full_name: "Catalog.Test",
        };
        for (types, nil) in [
            ("<v8:Type>xs:decimal</v8:Type>", true),
            ("<v8:Type>xs:boolean</v8:Type>", true),
            ("<v8:Type>xs:dateTime</v8:Type>", true),
            ("<v8:Type>cfg:CatalogRef.Валюты</v8:Type>", true),
            ("<v8:Type>xs:string</v8:Type>", false),
            (
                "<v8:Type>xs:decimal</v8:Type><v8:Type>xs:string</v8:Type>",
                false,
            ),
            ("", false),
        ] {
            let properties = element(&format!(
                "<Properties><Name>Test</Name><Type>{types}</Type><FillValue xsi:type=\"xs:string\"/></Properties>"
            ));
            let body = attribute_body(ATTRIBUTE, &properties, &source).unwrap();
            assert_eq!(
                body.at(&[layout::FILL_VALUE_SLOT]),
                Some(&empty_string_value())
            );
            let mut projected = body.clone();
            project_native_fill_value(&mut projected, &names).unwrap();
            let expected = if nil {
                undefined()
            } else {
                empty_string_value()
            };
            assert_eq!(
                projected.at(&[layout::FILL_VALUE_SLOT]),
                Some(&expected),
                "{types}"
            );

            let record = brace_list![
                brace_list![
                    Brace::num(6),
                    body,
                    Brace::num(0),
                    Brace::num(1),
                    Brace::num(1),
                    Brace::num(1),
                    Brace::num(0),
                    brace_list![Brace::num(1), Brace::nil_uuid()]
                ],
                Brace::num(0)
            ];
            let profile = ProfileId::V8_3_27;
            let attribute = decode_attribute_item(
                &record,
                ObjectKind::CatalogAttribute,
                profile,
                owner,
                &resolver,
            )
            .unwrap();
            let xml = encode_metadata_xml_with_resolver(&attribute, profile, &resolver).unwrap();
            let document = MetadataXml::parse(xml.as_bytes()).unwrap();
            let ir = document
                .object()
                .unwrap()
                .path(&["Properties", "FillValue"])
                .unwrap();
            assert_eq!(ir.attr("nil"), nil.then_some("true"), "{types}");
            assert_eq!(ir.attr("type"), (!nil).then_some("xs:string"), "{types}");
        }
    }
}
