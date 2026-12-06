//! Compact public Coverage resource descriptors with deterministic clean-room IDs.

use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use uuid::Uuid;

pub const RESOURCES: [(&str, &str, &str, u128); 5] = [
    ("CommonPictures", "CovTemplate", "InitialPicture", 0xd101),
    (
        "CommonTemplates",
        "CovTemplateType_TextDocument",
        "InitialText",
        0xd002,
    ),
    (
        "CommonTemplates",
        "CovTemplateType_BinaryData",
        "InitialBinary",
        0xd103,
    ),
    (
        "CommonPictures",
        "CovTemplate",
        "InitialPictureTransparent",
        0xd004,
    ),
    (
        "CommonPictures",
        "CovTemplate",
        "InitialPicturePixel",
        0xd105,
    ),
];

pub fn append(
    fixtures: &Path,
    source: &Path,
    modern: bool,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    let version = if modern { "8.5.1.1150" } else { "8.3.27.2342" };
    let coverage = fixtures.join("../1c-fixtures/coverage").join(version);
    let mut children = String::new();
    for (collection, template, name, identity) in RESOURCES {
        let bytes = std::fs::read(coverage.join(format!(
            "{}/native/{collection}/{template}.xml",
            collection.to_ascii_lowercase()
        )))
        .unwrap();
        let doc = MetadataXml::parse(&bytes).unwrap();
        let old_id = doc.object().unwrap().attr("uuid").unwrap();
        let mut xml = String::from_utf8(bytes.clone())
            .unwrap()
            .replace(old_id, &Uuid::from_u128(identity).to_string())
            .replace(
                &format!("<Name>{template}</Name>"),
                &format!("<Name>{name}</Name>"),
            );
        if name == "InitialPictureTransparent" {
            xml = xml.replace(
                "<AvailabilityForChoice>false",
                "<AvailabilityForChoice>true",
            );
        } else if name == "InitialPicturePixel" {
            xml = xml.replace(
                "<AvailabilityForAppearance>false",
                "<AvailabilityForAppearance>true",
            );
        }
        files.push((
            source.join(format!("{collection}/{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
        let kind = collection.strip_suffix('s').unwrap();
        children.push_str(&format!("<{kind}>{name}</{kind}>"));
    }
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace("</ChildObjects>", &(children + "</ChildObjects>"))
        .into_bytes();
    files
        .iter_mut()
        .find(|(path, _)| path == &source.join("Configuration.xml"))
        .unwrap()
        .1 = Arc::new(configuration.clone());
}
