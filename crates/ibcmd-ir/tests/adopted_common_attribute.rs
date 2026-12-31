//! Only Constant uses a base type lookup in the shared attribute body.

use anyhow::Result;
use ibcmd_format_schema::{ObjectKind, ProfileId, ResolvedSchema, basic_feature::F_TYPE};
use ibcmd_ir::db_object_codec::encode_attribute_body;
use ibcmd_ir::ir::BaseValidation;
use ibcmd_ir::xml_codec::decode_metadata_xml_with_resolver;
use ibcmd_ir::{IrValue, MdObjectHeader, ObjectBelonging, RefResolver};
use ibcmd_restructure::brace::Brace;
use ibcmd_schema::common_attribute as layout;

struct Base;

impl RefResolver for Base {
    fn uuid_of(&self, _: &str) -> Option<&str> {
        None
    }

    fn name_of(&self, _: &str) -> Option<&str> {
        None
    }

    fn base_validation(&self) -> Option<&dyn BaseValidation> {
        Some(self)
    }
}

impl BaseValidation for Base {
    fn external_constant_pattern(&self, _: &str) -> Option<Brace> {
        panic!("CommonAttribute must never consult the base Constant index")
    }
}

#[test]
fn adopted_common_attribute_preserves_binding_and_type_presence() -> Result<()> {
    const ID: &str = "11111111-1111-4111-8111-000000000001";
    const BASE: &str = "11111111-1111-4111-8111-000000000002";
    const STRING: &str = "<Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers>\
        <v8:Length>25</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength>\
        </v8:StringQualifiers></Type>";
    let kind = ObjectKind::CommonAttribute;
    let empty = Brace::List(vec![Brace::str("Pattern")]);
    for &profile in ProfileId::ALL {
        let schema = ResolvedSchema::resolve_cached(kind, profile);
        for field in ["", STRING] {
            let xml = format!(
                r#"<MetaDataObject xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xs="http://www.w3.org/2001/XMLSchema">
                    <CommonAttribute uuid="{ID}"><Properties>
                    <ObjectBelonging>Adopted</ObjectBelonging><Name>InheritedAttribute</Name>
                    <ExtendedConfigurationObject>{BASE}</ExtendedConfigurationObject>
                    {field}<FullTextSearch>DontUse</FullTextSearch>
                    </Properties></CommonAttribute></MetaDataObject>"#
            );
            let object =
                decode_metadata_xml_with_resolver(xml.as_bytes(), kind, profile, true, &Base)?;
            let body = encode_attribute_body(&object, schema, &Base)?;
            let typed = body.at(&[layout::TYPED_HEADER_SLOT]).unwrap();
            let header =
                MdObjectHeader::decode(typed.at(&[layout::TYPED_HEADER_IDENTITY]).unwrap())?;
            assert_eq!(header.uuid, ID);
            assert_eq!(header.belonging, ObjectBelonging::Adopted);
            assert_eq!(header.extended_configuration_object.as_deref(), Some(BASE));

            let stored = typed.at(&[layout::TYPED_HEADER_PATTERN]).unwrap();
            if field.is_empty() {
                assert!(object.get(F_TYPE).is_none());
                assert_eq!(stored, &empty);
            } else {
                assert_ne!(stored, &empty);
                assert_eq!(
                    object.get(F_TYPE).and_then(IrValue::as_type_pattern),
                    Some(stored)
                );
            }
        }
    }
    Ok(())
}
