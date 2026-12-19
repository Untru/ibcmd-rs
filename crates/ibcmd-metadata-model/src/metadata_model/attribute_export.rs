//! Attribute identity and the native FillValue comparison projection.

use anyhow::{Result, anyhow, bail};

use crate::metadata_model::brace::Brace;
use crate::metadata_model::export::values::{Header, header};
use crate::metadata_model::export::{NameIndex, atom, item, list, short};
use crate::metadata_model::types::export::fill_value_element;

/// Private native-comparison projection, not an edit to the staged body.
/// Only the exactly framed dormant empty string of a known nonstring
/// domain with filling disabled has the measured nil XML projection.
pub(crate) fn project_native_fill_value(body: &mut Brace, names: &NameIndex) -> Result<()> {
    use crate::metadata_model::types::{empty_string_value, undefined};
    use ibcmd_schema::metadata_attribute_body as layout;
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
    let fill = &fields[layout::FILL_VALUE_SLOT];
    if *fill == empty_string_value() && fill_value_element(fill, pattern, names)?.is_nil() {
        if fields[layout::FILL_FROM_FILLING_VALUE_SLOT] != Brace::flag(false) {
            bail!("unmeasured active nonstring FillValue");
        }
        fields[layout::FILL_VALUE_SLOT] = undefined();
    }
    Ok(())
}

/// The uuid of an attribute body `{27,{2,<md base>,<pattern>},...}`.
pub(crate) fn attribute_header(body: &Brace) -> Result<Header> {
    let slots = list(body)?;
    if atom(item(slots, 0)?)? != "27" {
        bail!("not an attribute body: {}", short(body));
    }
    let typed = list(item(slots, 1)?)?;
    header(item(typed, 1)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata_model::attribute::attribute_body;
    use crate::metadata_model::types::tests::{context, element};
    use crate::metadata_model::{
        ExportResolver,
        xml::{Element, MetadataXml},
    };
    use ibcmd_format_schema::{ObjectKind, ProfileId};
    use ibcmd_ir::{
        db_object_codec::decode_attribute_item, typed_value::OwnerContext,
        xml_codec::encode_metadata_xml_with_resolver,
    };
    use ibcmd_restructure::brace_list;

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
            let body = attribute_body("a3ac4b22-1387-4c02-b605-2ff9b5776314", &properties, &source)
                .unwrap();
            assert_eq!(
                body.at(&[19]),
                Some(&ibcmd_restructure::brace_list![
                    Brace::str("S"),
                    Brace::str("")
                ])
            );
            let direct =
                fill_value_element(body.at(&[19]).unwrap(), body.at(&[1, 2]).unwrap(), &names)
                    .unwrap();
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
            for fill in [&direct, ir] {
                assert_eq!(Element::attr(fill, "nil"), nil.then_some("true"), "{types}");
                assert_eq!(
                    Element::attr(fill, "type"),
                    (!nil).then_some("xs:string"),
                    "{types}"
                );
            }
        }
    }
}
