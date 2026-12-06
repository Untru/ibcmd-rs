//! Compact generated singleton and option descriptors based on pinned public XML.
use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use uuid::Uuid;

pub const OWNER_BASE: u128 = 0x894000;
pub const TYPE_ID: u128 = 0x894f01;
pub const OPTION_BASE: u128 = 0x894e00;
pub const SCALARS: &[(&str, &str)] = &[
    (
        "Flag",
        "<v8:TypeSet>cfg:DefinedType.GeneratedBool</v8:TypeSet>",
    ),
    (
        "Text",
        "<v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>10</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers>",
    ),
    (
        "Decimal",
        "<v8:Type>xs:decimal</v8:Type><v8:NumberQualifiers><v8:Digits>12</v8:Digits><v8:FractionDigits>2</v8:FractionDigits><v8:AllowedSign>Any</v8:AllowedSign></v8:NumberQualifiers>",
    ),
    (
        "Date",
        "<v8:Type>xs:dateTime</v8:Type><v8:DateQualifiers><v8:DateFractions>DateTime</v8:DateFractions></v8:DateQualifiers>",
    ),
    (
        "Fixed",
        "<v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>5</v8:Length><v8:AllowedLength>Fixed</v8:AllowedLength></v8:StringQualifiers>",
    ),
    (
        "Long",
        "<v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>0</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers>",
    ),
    ("Uuid", "<v8:Type>v8:UUID</v8:Type>"),
    ("Storage", "<v8:Type>v8:ValueStorage</v8:Type>"),
];
pub const REFS: &[(&str, &str)] = &[
    ("Reference", "<v8:Type>cfg:CatalogRef.CovTemplate</v8:Type>"),
    (
        "Multiple",
        "<v8:Type>cfg:CatalogRef.CovTemplate</v8:Type><v8:Type>cfg:DocumentRef.CovTemplate</v8:Type>",
    ),
    (
        "Composite",
        "<v8:Type>cfg:CatalogRef.CovTemplate</v8:Type><v8:Type>xs:boolean</v8:Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>10</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers>",
    ),
];

pub fn owner_id(index: usize) -> String {
    Uuid::from_u128(OWNER_BASE + index as u128 * 16).to_string()
}

fn replace_type(xml: &mut String, type_pattern: &str) {
    let start = xml.find("<Type>").unwrap();
    let end = start + xml[start..].find("</Type>").unwrap() + "</Type>".len();
    xml.replace_range(start..end, &format!("<Type>{type_pattern}</Type>"));
}

fn rekey(xml: &str, old_name: &str, name: &str, base: u128) -> String {
    let document = MetadataXml::parse(xml.as_bytes()).unwrap();
    let object = document.object().unwrap();
    let mut result = xml.replace(old_name, name).replace(
        object.attr("uuid").unwrap(),
        &Uuid::from_u128(base).to_string(),
    );
    if let Some(info) = object.child("InternalInfo") {
        for (offset, node) in info
            .children
            .iter()
            .flat_map(|generated| &generated.children)
            .enumerate()
        {
            result = result.replace(
                &node.text,
                &Uuid::from_u128(base + offset as u128 + 1).to_string(),
            );
        }
    }
    result
}

/// Emit all measured scalar defaults, plus reference/composite controls when
/// the source already has the ordinary CovTemplate Catalog and Document.
pub fn append(
    fixtures: &Path,
    source: &Path,
    modern: bool,
    mixed: bool,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    let public = fixtures.join(format!(
        "../1c-fixtures/coverage/{}/combined/native",
        if modern { "8.5.1.1529" } else { "8.3.27.2214" }
    ));
    let template = std::fs::read_to_string(public.join("Constants/CovTemplate.xml")).unwrap();
    let definition = std::fs::read_to_string(public.join("DefinedTypes/CovTemplate.xml")).unwrap();
    let mut definition = rekey(&definition, "CovTemplate", "GeneratedBool", TYPE_ID - 1);
    replace_type(&mut definition, "<v8:Type>xs:boolean</v8:Type>");
    files.push((
        source.join("DefinedTypes/GeneratedBool.xml"),
        Arc::new(definition.into_bytes()),
    ));
    let mut children = "<DefinedType>GeneratedBool</DefinedType>".to_owned();
    for (index, (suffix, pattern)) in SCALARS
        .iter()
        .chain(if mixed { REFS } else { &[] })
        .enumerate()
    {
        let name = format!("Generated{suffix}");
        let mut xml = rekey(
            &template,
            "CovTemplate",
            &name,
            OWNER_BASE + index as u128 * 16,
        );
        // Stored pattern order uses the reference type identity, which is
        // 0795... on 8.3 and 90e7... on the 8.5 public template.
        let modern_composite = "<v8:Type>xs:boolean</v8:Type><v8:Type>cfg:CatalogRef.CovTemplate</v8:Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>10</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers>";
        replace_type(
            &mut xml,
            if modern && *suffix == "Composite" {
                modern_composite
            } else {
                pattern
            },
        );
        if index == 0 {
            xml=xml.replace("<ExtendedPresentation/>","<ExtendedPresentation><v8:item><v8:lang>en</v8:lang><v8:content>Flag view</v8:content></v8:item></ExtendedPresentation>");
        }
        children.push_str(&format!("<Constant>{name}</Constant>"));
        files.push((
            source.join(format!("Constants/{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
    }
    let template =
        std::fs::read_to_string(public.join("FunctionalOptions/CovTemplate_FO.xml")).unwrap();
    for (index, name) in ["GeneratedOptionA", "GeneratedOptionB"].iter().enumerate() {
        let mut xml = rekey(
            &template,
            "CovTemplate_FO",
            name,
            OPTION_BASE + index as u128,
        );
        xml = xml.replace("Constant.CovFlag", "Constant.GeneratedFlag");
        let common = "<xr:Object>Constant.GeneratedText</xr:Object><xr:Object>DefinedType.GeneratedBool</xr:Object><xr:Object>Constant.GeneratedFlag</xr:Object>";
        let content = if mixed {
            format!("{common}<xr:Object>Catalog.CovTemplate</xr:Object>")
        } else {
            common.into()
        };
        let content = if index == 1 {
            "<xr:Object>Constant.GeneratedFlag</xr:Object>".to_owned()
        } else {
            content
        };
        xml = xml.replace("<Content/>", &format!("<Content>{content}</Content>"));
        children.push_str(&format!("<FunctionalOption>{name}</FunctionalOption>"));
        files.push((
            source.join(format!("FunctionalOptions/{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
    }
    *configuration = String::from_utf8(std::mem::take(configuration))
        .unwrap()
        .replace("</ChildObjects>", &format!("{children}</ChildObjects>"))
        .into_bytes();
    if let Some((_, bytes)) = files
        .iter_mut()
        .find(|(path, _)| path == &source.join("Configuration.xml"))
    {
        *bytes = Arc::new(configuration.clone());
    }
}
