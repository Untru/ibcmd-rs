//! Compact generated Enum descriptors derived from the pinned public Coverage template.

use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use uuid::Uuid;

pub const OWNER_IDS: [u128; 2] = [0xa000, 0xa001];
pub const VALUE_IDS: [u128; 3] = [0xc003, 0xc001, 0xc002];

pub fn append(
    fixtures: &Path,
    source: &Path,
    modern: bool,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    let corpus = if modern {
        "8.5.1.1529/combined"
    } else {
        "8.3.27.2342/enums"
    };
    let template = std::fs::read_to_string(fixtures.join(format!(
        "../1c-fixtures/coverage/{corpus}/native/Enums/CovTemplate.xml"
    )))
    .unwrap();
    let doc = MetadataXml::parse(template.as_bytes()).unwrap();
    let object = doc.object().unwrap();
    let original = object.attr("uuid").unwrap();
    for (index, name) in ["GeneratedEmpty", "GeneratedValues"].iter().enumerate() {
        let mut xml = template
            .replace(original, &Uuid::from_u128(OWNER_IDS[index]).to_string())
            .replace("CovTemplate", name);
        for (offset, node) in object
            .child("InternalInfo")
            .unwrap()
            .children
            .iter()
            .flat_map(|generated| &generated.children)
            .enumerate()
        {
            xml = xml.replace(
                &node.text,
                &Uuid::from_u128(0xb000 + index as u128 * 0x100 + offset as u128).to_string(),
            );
        }
        if index == 1 {
            let values = ["Третий", "Первый", "Второй"].iter().zip(VALUE_IDS).map(|(name, id)| format!(
                "<EnumValue uuid=\"{}\"><Properties><Name>{name}</Name><Synonym/><Comment/>{}</Properties></EnumValue>",
                Uuid::from_u128(id), if modern { "<Color>pal:Red</Color>" } else { "" }
            )).collect::<String>();
            xml = xml.replace(
                "<ChildObjects/>",
                &format!("<ChildObjects>{values}</ChildObjects>"),
            );
            xml = xml.replace("<QuickChoice>true", "<QuickChoice>false")
                .replace("<UseStandardCommands>false", "<UseStandardCommands>true")
                .replace("<Explanation/>", "<Explanation><v8:item><v8:lang>en</v8:lang><v8:content>Generated explanation</v8:content></v8:item></Explanation>");
        }
        files.push((
            source.join(format!("Enums/{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
    }
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace(
            "</ChildObjects>",
            "<Enum>GeneratedEmpty</Enum><Enum>GeneratedValues</Enum></ChildObjects>",
        )
        .into_bytes();
    let root = files
        .iter_mut()
        .find(|(path, _)| path == &source.join("Configuration.xml"))
        .unwrap();
    root.1 = Arc::new(configuration.clone());
}
