use super::*;
use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
use ibcmd_restructure::service_cache::rows;
use ibcmd_restructure_engine::restructure::caches::xdto_types::XdtoModel;

fn replace_type(source: &str, reference: &str) -> String {
    let mut source = source.to_owned();
    let start = source.find("<Type>").unwrap();
    let end = source[start..].find("</Type>").unwrap() + start + "</Type>".len();
    source.replace_range(
        start..end,
        &format!("<Type><v8:TypeSet>cfg:DefinedType.{reference}</v8:TypeSet></Type>"),
    );
    source
}

pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    let version = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    let public = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{version}/combined/native"
    ));
    let mut children = String::new();
    let mut add = |kind: &str, folder: &str, name: &str, xml: String| {
        children.push_str(&format!("<{kind}>{name}</{kind}>"));
        files.push((
            source.join(format!("{folder}/{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
    };
    for name in [
        "CovNetworkAlpha",
        "CovNetworkBeta",
        "CovNetworkGamma",
        "CovNetworkConsumer",
        "CovOwnedUnits",
        "CovOwnedProducts",
        "CovOwnedDefinedCatalog",
    ] {
        let mut xml = std::fs::read_to_string(public.join(format!("Catalogs/{name}.xml"))).unwrap();
        if name == "CovNetworkConsumer" {
            let mut attrs = String::new();
            for (ordinal, (name, defined)) in [
                ("RecursiveText", "CovNestedText"),
                ("RecursiveMixed", "CovNestedMixed"),
                ("RecursiveRef", "CovNestedRef"),
            ]
            .into_iter()
            .enumerate()
            {
                attrs.push_str(&replace_type(
                    &attribute_xml(
                        &Uuid::from_u128(0xd817100 + ordinal as u128).to_string(),
                        name,
                        true,
                    ),
                    defined,
                ));
            }
            xml = xml.replace("</ChildObjects>", &format!("{attrs}</ChildObjects>"));
        }
        if name == "CovOwnedDefinedCatalog" {
            // The type-domain control is intentionally independent of the
            // three separate managed-form bodies in the full Coverage tree.
            for form in ["DeepForm", "TableForm", "DeepInputForm"] {
                xml = xml.replace(&format!("<Form>{form}</Form>"), "");
            }
        }
        add("Catalog", "Catalogs", name, xml);
    }
    for name in ["CovNetworkMixed", "CovOwnedProductType", "CovTemplate"] {
        add(
            "DefinedType",
            "DefinedTypes",
            name,
            std::fs::read_to_string(public.join(format!("DefinedTypes/{name}.xml"))).unwrap(),
        );
    }
    let template = std::fs::read_to_string(public.join("DefinedTypes/CovTemplate.xml")).unwrap();
    let document = MetadataXml::parse(template.as_bytes()).unwrap();
    let object = document.object().unwrap();
    let generated = object
        .child("InternalInfo")
        .unwrap()
        .child("GeneratedType")
        .unwrap();
    for (ordinal, (name, parent)) in [
        ("CovNestedText", "CovTemplate"),
        ("CovNestedMixed", "CovNetworkMixed"),
        ("CovNestedRef", "CovOwnedProductType"),
    ]
    .into_iter()
    .enumerate()
    {
        let base = 0xd817200 + 4 * ordinal as u128;
        let xml = template
            .replace("CovTemplate", name)
            .replace(
                object.attr("uuid").unwrap(),
                &Uuid::from_u128(base).to_string(),
            )
            .replace(
                generated.child_text("TypeId").unwrap(),
                &Uuid::from_u128(base + 1).to_string(),
            )
            .replace(
                generated.child_text("ValueId").unwrap(),
                &Uuid::from_u128(base + 2).to_string(),
            );
        add(
            "DefinedType",
            "DefinedTypes",
            name,
            replace_type(&xml, parent),
        );
    }
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace("</ChildObjects>", &(children + "</ChildObjects>"))
        .into_bytes();
}

#[test]
fn initial_defined_types_expand_to_native_xdto_property_domains() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let input = member_source_input(
            profile,
            false,
            None,
            false,
            MemberSource {
                defined_xdto: true,
                ..Default::default()
            },
        );
        let result = plan(&input, &opts).expect("recursive defined type must lower to native XDTO");
        let xml = XdtoModel::parse(
            &inflate(
                &result
                    .params
                    .iter()
                    .find(|r| r.name == rows::XDTO)
                    .unwrap()
                    .bytes,
            )
            .unwrap(),
        )
        .unwrap()
        .xml;
        let consumer = xml
            .split("<objectType name=\"CatalogObject.CovNetworkConsumer\">")
            .nth(1)
            .unwrap()
            .split("</objectType>")
            .next()
            .unwrap();
        // Frozen complete Coverage native Mixed and Product domains;
        // recursive aliases use the same underlying primitive/ref domain.
        for property in [
            "<property name=\"Mixed\" nillable=\"true\"/>",
            "<property name=\"RecursiveMixed\" nillable=\"true\"/>",
            "name=\"RecursiveText\" type=\"xs:string\"",
            "name=\"RecursiveRef\" type=\"d4p1:CatalogRef.CovOwnedProducts\"",
        ] {
            assert!(
                consumer.contains(property),
                "missing {property}: {consumer}"
            );
        }
        let section = xml
            .split("<objectType name=\"CatalogTabularSectionRow.CovOwnedDefinedCatalog.Goods\">")
            .nth(1)
            .unwrap()
            .split("</objectType>")
            .next()
            .unwrap();
        assert!(section.contains("name=\"Product\" type=\"d4p1:CatalogRef.CovOwnedProducts\""));

        let mut cyclic = input.clone();
        let base = Uuid::from_u128(0xd817200).to_string();
        let self_type = Uuid::from_u128(0xd817201).to_string();
        let original = String::from_utf8(inflate(&cyclic.staged_rows[&base]).unwrap()).unwrap();
        let parent = "451f7b5a-dd97-5bf1-acb6-5cf2b7baa7d2";
        assert!(original.contains(parent));
        cyclic.staged_rows.insert(
            base,
            deflate(original.replace(parent, &self_type).as_bytes()).unwrap(),
        );
        regenerate_versions(&mut cyclic);
        assert!(format!("{:#}", plan(&cyclic, &opts).unwrap_err()).contains("cyclic defined type"));
    }
}
