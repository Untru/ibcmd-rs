//! Compact first-publication DefinedType controls from the pinned public fixtures.
use super::owner_members;
use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    Standalone,
    MixedControl,
    MixedDefined,
    DirectConsumers,
    AliasConsumers,
}

fn append_root(configuration: &mut Vec<u8>, children: &str) {
    let xml = String::from_utf8(std::mem::take(configuration)).unwrap();
    *configuration = xml
        .replace("</ChildObjects>", &format!("{children}</ChildObjects>"))
        .into_bytes();
}

fn replace_type(xml: &str, replacement: &str) -> String {
    let start = xml.find("<Type>").unwrap();
    let end = start + xml[start..].find("</Type>").unwrap() + "</Type>".len();
    let mut result = xml.to_owned();
    result.replace_range(start..end, replacement);
    result
}

/// Append the same tiny physical graph in both mixed cases, with all four
/// measured declarations only in the DefinedType case. The two consumer
/// variants differ only by alias syntax rather than their resolved domains.
pub fn append(
    source: &Path,
    coverage: &Path,
    modern: bool,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    case: Case,
) {
    let platform = if modern { "8.5.1.1529" } else { "8.3.27.2214" };
    let native = coverage.join(platform).join("combined/native");
    if case != Case::Standalone {
        let template = if modern {
            native.join("Catalogs/CovTemplate.xml")
        } else {
            coverage.join("8.3.27.2342/catalogs/native/Catalogs/CovTemplate.xml")
        };
        let template = std::fs::read_to_string(template).unwrap();
        let model = MetadataXml::parse(template.as_bytes()).unwrap();
        let object = model.object().unwrap();
        for name in [
            "CovNetworkAlpha",
            "CovNetworkBeta",
            "CovNetworkGamma",
            "CovOwnedProducts",
        ] {
            // Keep each public reference identity: the native mixed pattern's
            // Type order depends on them. Re-keying arbitrary synthetic type
            // IDs would invalidate the pinned source's canonical order.
            let native_row = std::fs::read(native.join(format!("Catalogs/{name}.xml"))).unwrap();
            let native_object = MetadataXml::parse(&native_row).unwrap();
            let native_object = native_object.object().unwrap();
            let mut xml = template.replace("CovTemplate", name).replace(
                object.attr("uuid").unwrap(),
                native_object.attr("uuid").unwrap(),
            );
            for generated in &object.child("InternalInfo").unwrap().children {
                let exact = native_object
                    .child("InternalInfo")
                    .unwrap()
                    .children
                    .iter()
                    .find(|candidate| candidate.attr("category") == generated.attr("category"))
                    .unwrap();
                for child in &generated.children {
                    xml = xml.replace(&child.text, exact.child_text(&child.name).unwrap());
                }
            }
            append_root(configuration, &format!("<Catalog>{name}</Catalog>"));
            files.push((
                source.join(format!("Catalogs/{name}.xml")),
                Arc::new(xml.into_bytes()),
            ));
        }
    }
    if case == Case::MixedControl {
        return;
    }
    let mut definitions = std::collections::BTreeMap::new();
    for name in [
        "CovNetworkMixed",
        "CovOwnedProductType",
        "CovResourceType",
        "CovTemplate",
    ] {
        let bytes = std::fs::read(native.join(format!("DefinedTypes/{name}.xml"))).unwrap();
        let xml = String::from_utf8(bytes.clone()).unwrap();
        if case == Case::Standalone && xml.contains("<v8:Type>cfg:") {
            continue;
        }
        let start = xml.find("<Type>").unwrap();
        let end = start + xml[start..].find("</Type>").unwrap() + "</Type>".len();
        definitions.insert(name, xml[start..end].to_owned());
        append_root(configuration, &format!("<DefinedType>{name}</DefinedType>"));
        files.push((
            source.join(format!("DefinedTypes/{name}.xml")),
            Arc::new(bytes),
        ));
    }
    if matches!(case, Case::DirectConsumers | Case::AliasConsumers) {
        for (ordinal, family) in ["Catalogs", "Documents"].into_iter().enumerate() {
            let path = source.join(format!("{family}/CovTemplate.xml"));
            let (_, descriptor) = files.iter_mut().find(|(file, _)| *file == path).unwrap();
            let source_xml = String::from_utf8(descriptor.as_ref().clone()).unwrap();
            let base = 0xda81700 + ordinal as u128 * 128;
            let mut members = String::new();
            let pattern = |name: &str| {
                if case == Case::AliasConsumers {
                    format!("<Type><v8:TypeSet>cfg:DefinedType.{name}</v8:TypeSet></Type>")
                } else {
                    definitions[name].clone()
                }
            };
            for (i, (name, defined)) in [
                ("DefinedText", "CovTemplate"),
                ("DefinedMixed", "CovNetworkMixed"),
                ("DefinedRef", "CovOwnedProductType"),
            ]
            .into_iter()
            .enumerate()
            {
                let attribute = owner_members::attribute_xml(
                    &Uuid::from_u128(base + i as u128).to_string(),
                    name,
                    family == "Catalogs",
                );
                members.push_str(&replace_type(&attribute, &pattern(defined)).replace(
                    r#"<FillValue xsi:type="xs:string"/>"#,
                    if matches!(name, "DefinedText" | "DefinedMixed") {
                        r#"<FillValue xsi:type="xs:string"/>"#
                    } else {
                        r#"<FillValue xsi:nil="true"/>"#
                    },
                ));
            }
            let section = owner_members::section_xml(family, "CovTemplate", base + 32, 9, false);
            members.push_str(&replace_type(&section, &pattern("CovOwnedProductType")));
            *descriptor =
                Arc::new(owner_members::append_children(&source_xml, &members).into_bytes());
        }
    }
}
