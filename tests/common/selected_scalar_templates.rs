//! Compact selected scalar CommonTemplate descriptors from the pinned corpus.
use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use uuid::Uuid;

pub const TEMPLATES: [(&str, &str, &str, u128); 3] = [
    (
        "SelectedText",
        "CovTemplateType_TextDocument",
        "txt",
        0xd91301,
    ),
    (
        "SelectedBinary",
        "CovTemplateType_BinaryData",
        "bin",
        0xd91302,
    ),
    (
        "SelectedEmpty",
        "CovTemplateType_BinaryData",
        "bin",
        0xd91303,
    ),
];
pub const INITIAL: [&[u8]; 3] = [b"\xef\xbb\xbfinitial text\r\n", b"\x00\xff\x03", b""];
pub const CHANGED: [&[u8]; 3] = [
    b"\xef\xbb\xbfchanged selected text\r\n",
    b"",
    b"\x01\xff\x00",
];

pub fn append(
    fixtures: &Path,
    source: &Path,
    modern: bool,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    let version = if modern { "8.5.1.1150" } else { "8.3.27.2342" };
    let native = fixtures
        .join("../1c-fixtures/coverage")
        .join(version)
        .join("commontemplates/native/CommonTemplates");
    let mut children = String::new();
    for (name, template, _, identity) in TEMPLATES {
        let bytes = std::fs::read(native.join(format!("{template}.xml"))).unwrap();
        let doc = MetadataXml::parse(&bytes).unwrap();
        let old = doc.object().unwrap().attr("uuid").unwrap();
        let xml = String::from_utf8(bytes)
            .unwrap()
            .replace(old, &Uuid::from_u128(identity).to_string())
            .replace(
                &format!("<Name>{template}</Name>"),
                &format!("<Name>{name}</Name>"),
            );
        files.push((
            source.join(format!("CommonTemplates/{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
        children.push_str(&format!("<CommonTemplate>{name}</CommonTemplate>"));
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
