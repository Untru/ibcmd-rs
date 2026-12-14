//! Compact authored common-attribute controls using pinned public metadata layouts.
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)] // Shared by suites which exercise different subsets of the controls.
pub enum Mode {
    Unused,
    Automatic,
    InactiveSeparation(&'static str),
    Indexed,
    Explicit,
    Exclude,
    PlainIndex,
    Reference,
    Composite,
    Separation,
    SeparationIndependent,
    SeparationSimultaneous,
    SeparationMissingUse,
    SeparationWrongValue,
    SeparationWrongUse,
    UnlimitedIndex,
    StorageIndex,
    EscapedName,
    ValidName,
    Collision,
}

pub fn append(
    source: &Path,
    coverage: &Path,
    modern: bool,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    mode: Mode,
) {
    let platform = if modern { "8.5.1.1529" } else { "8.3.27.2214" };
    let public = coverage
        .join(platform)
        .join("combined/native/CommonAttributes");
    let names: &[(&str, u128)] = match mode {
        Mode::Unused
        | Mode::Explicit
        | Mode::Exclude
        | Mode::PlainIndex
        | Mode::Reference
        | Mode::Composite
        | Mode::Separation
        | Mode::SeparationIndependent
        | Mode::SeparationSimultaneous
        | Mode::SeparationMissingUse
        | Mode::SeparationWrongValue
        | Mode::SeparationWrongUse
        | Mode::UnlimitedIndex
        | Mode::StorageIndex
        | Mode::EscapedName
        | Mode::ValidName
        | Mode::Collision => &[("CovTemplate", 0x820001)],
        Mode::Automatic | Mode::InactiveSeparation(_) => &[("CovAutoUse_Use", 0x820002)],
        Mode::Indexed => &[
            ("CovAutoUse_Use", 0x820002),
            ("CovIndexing_IndexWithAdditionalOrder", 0x820003),
        ],
    };
    let mut children = String::new();
    for &(name, id) in names {
        let bytes = std::fs::read(public.join(format!("{name}.xml"))).unwrap();
        let xml = ibcmd_metadata_model::metadata_model::xml::MetadataXml::parse(&bytes).unwrap();
        let old = xml.object().unwrap().attr("uuid").unwrap();
        let mut xml = String::from_utf8(bytes.clone())
            .unwrap()
            .replace(old, &Uuid::from_u128(id).to_string());
        if let Mode::InactiveSeparation(property) = mode {
            let before = format!("<{property}>DontUse</{property}>");
            assert!(xml.contains(&before));
            xml = xml.replace(&before, &format!("<{property}>Separate</{property}>"));
        }
        if id == 0x820003 {
            xml = xml.replace("<AutoUse>DontUse</AutoUse>", "<AutoUse>Use</AutoUse>");
        }
        if matches!(mode, Mode::Explicit | Mode::Exclude) {
            let usage = if matches!(mode, Mode::Explicit) {
                "Use"
            } else {
                "DontUse"
            };
            xml = xml.replace("<Content/>", &format!("<Content><xr:Item><xr:Metadata>Catalog.CovTemplate</xr:Metadata><xr:Use>{usage}</xr:Use><xr:ConditionalSeparation/></xr:Item></Content>"));
        }
        if matches!(
            mode,
            Mode::Exclude
                | Mode::PlainIndex
                | Mode::Reference
                | Mode::Composite
                | Mode::Separation
                | Mode::SeparationIndependent
                | Mode::SeparationSimultaneous
                | Mode::SeparationMissingUse
                | Mode::SeparationWrongValue
                | Mode::SeparationWrongUse
        ) {
            xml = xml.replace("<AutoUse>DontUse</AutoUse>", "<AutoUse>Use</AutoUse>");
        }
        if matches!(mode, Mode::PlainIndex) {
            xml = xml.replace(
                "<Indexing>DontIndex</Indexing>",
                "<Indexing>Index</Indexing>",
            );
        }
        if matches!(mode, Mode::Reference | Mode::Composite) {
            let start = xml.find("<Type>").unwrap();
            let end = start + xml[start..].find("</Type>").unwrap() + "</Type>".len();
            let extra = if matches!(mode, Mode::Composite) {
                "<v8:Type>xs:boolean</v8:Type>"
            } else {
                ""
            };
            xml.replace_range(
                start..end,
                &format!("<Type>{extra}<v8:Type>cfg:CatalogRef.CovTemplate</v8:Type></Type>"),
            );
            xml = xml.replace(
                "<FillValue xsi:type=\"xs:string\"/>",
                "<FillValue xsi:nil=\"true\"/>",
            );
        }
        if matches!(mode, Mode::Separation) {
            xml = xml.replace(
                "<DataSeparation>DontUse</DataSeparation>",
                "<DataSeparation>Separate</DataSeparation>",
            );
        }
        if matches!(
            mode,
            Mode::SeparationIndependent
                | Mode::SeparationSimultaneous
                | Mode::SeparationMissingUse
                | Mode::SeparationWrongValue
                | Mode::SeparationWrongUse
        ) {
            let value_name = "DeclaredSeparatorValue";
            let use_name = "DeclaredSeparatorUse";
            xml = xml
                .replace(
                    "<DataSeparation>DontUse</DataSeparation>",
                    "<DataSeparation>Separate</DataSeparation>",
                )
                .replace(
                    "<DataSeparationValue/>",
                    &format!(
                        "<DataSeparationValue>SessionParameter.{value_name}</DataSeparationValue>"
                    ),
                );
            if mode != Mode::SeparationMissingUse {
                xml = xml.replace(
                    "<DataSeparationUse/>",
                    &format!("<DataSeparationUse>SessionParameter.{use_name}</DataSeparationUse>"),
                );
            }
            if mode == Mode::SeparationSimultaneous {
                xml = xml.replace(
                    "<SeparatedDataUse>Independently</SeparatedDataUse>",
                    "<SeparatedDataUse>IndependentlyAndSimultaneously</SeparatedDataUse>",
                );
            }
            let start = xml.find("<Type>").unwrap();
            let end = start + xml[start..].find("</Type>").unwrap() + "</Type>".len();
            let value_type = xml[start..end].to_owned();
            const BOOLEAN_TYPE: &str = "<Type><v8:Type>xs:boolean</v8:Type></Type>";
            let parameter_template = std::fs::read_to_string(
                public
                    .parent()
                    .unwrap()
                    .join("SessionParameters/CovTemplate.xml"),
            )
            .unwrap();
            let doc = ibcmd_metadata_model::metadata_model::xml::MetadataXml::parse(
                parameter_template.as_bytes(),
            )
            .unwrap();
            let old_id = doc.object().unwrap().attr("uuid").unwrap();
            for (param, uid, typ) in [
                (
                    value_name,
                    0x820010,
                    if mode == Mode::SeparationWrongValue {
                        BOOLEAN_TYPE
                    } else {
                        value_type.as_str()
                    },
                ),
                (
                    use_name,
                    0x820011,
                    if mode == Mode::SeparationWrongUse {
                        value_type.as_str()
                    } else {
                        BOOLEAN_TYPE
                    },
                ),
            ] {
                if mode == Mode::SeparationMissingUse && param == use_name {
                    continue;
                }
                let mut parameter = parameter_template
                    .replace(old_id, &Uuid::from_u128(uid).to_string())
                    .replace("<Name>CovTemplate</Name>", &format!("<Name>{param}</Name>"));
                let start = parameter.find("<Type>").unwrap();
                let end = start + parameter[start..].find("</Type>").unwrap() + "</Type>".len();
                parameter.replace_range(start..end, typ);
                files.push((
                    source.join(format!("SessionParameters/{param}.xml")),
                    Arc::new(parameter.into_bytes()),
                ));
                children.push_str(&format!("<SessionParameter>{param}</SessionParameter>"));
            }
        }
        if matches!(mode, Mode::UnlimitedIndex | Mode::StorageIndex) {
            xml = xml
                .replace("<AutoUse>DontUse</AutoUse>", "<AutoUse>Use</AutoUse>")
                .replace(
                    "<Indexing>DontIndex</Indexing>",
                    "<Indexing>Index</Indexing>",
                );
            if matches!(mode, Mode::UnlimitedIndex) {
                xml = xml.replace("<v8:Length>10</v8:Length>", "<v8:Length>0</v8:Length>");
            } else {
                let start = xml.find("<Type>").unwrap();
                let end = start + xml[start..].find("</Type>").unwrap() + "</Type>".len();
                xml.replace_range(
                    start..end,
                    "<Type><v8:Type>v8:ValueStorage</v8:Type></Type>",
                );
                xml = xml.replace(
                    "<FillValue xsi:type=\"xs:string\"/>",
                    "<FillValue xsi:nil=\"true\"/>",
                );
            }
        }
        let (stored_name, xml_name) = if matches!(mode, Mode::EscapedName) {
            xml = xml
                .replace(
                    "<Name>CovTemplate</Name>",
                    "<Name>Sales &amp; Service</Name>",
                )
                .replace("<AutoUse>DontUse</AutoUse>", "<AutoUse>Use</AutoUse>");
            ("Sales & Service", "Sales &amp; Service")
        } else if matches!(mode, Mode::Collision) {
            xml = xml
                .replace("<Name>CovTemplate</Name>", "<Name>Ref</Name>")
                .replace("<AutoUse>DontUse</AutoUse>", "<AutoUse>Use</AutoUse>");
            ("Ref", "Ref")
        } else if matches!(mode, Mode::ValidName) {
            xml = xml
                .replace(
                    "<Name>CovTemplate</Name>",
                    "<Name>Продажи-Сервис.2026</Name>",
                )
                .replace("<AutoUse>DontUse</AutoUse>", "<AutoUse>Use</AutoUse>");
            ("Продажи-Сервис.2026", "Продажи-Сервис.2026")
        } else {
            (name, name)
        };
        files.push((
            source.join(format!("CommonAttributes/{stored_name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
        children.push_str(&format!("<CommonAttribute>{xml_name}</CommonAttribute>"));
    }
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace("</ChildObjects>", &(children + "</ChildObjects>"))
        .into_bytes();
}
