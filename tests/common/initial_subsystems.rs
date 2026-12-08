//! Compact generated subsystem metadata using pinned public descriptor layouts.
#![allow(dead_code)]

use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use uuid::Uuid;

pub const ROOT_BASE: u128 = 0x9100_0000_0000_4000_8000_0000_0000_0000;
pub const PICTURE_ID: u128 = 0x9100_0000_0000_4000_8000_0000_0000_00f0;
pub const CHILD_1_UUID: &str = "91000011-0000-4000-8000-000000000011";
pub const GRANDCHILD_UUID: &str = "91000012-0000-4000-8000-000000000012";
pub const CHILD_2_UUID: &str = "91000013-0000-4000-8000-000000000013";
pub const SHARED_LEAF_A_UUID: &str = "91000014-0000-4000-8000-000000000014";
pub const SHARED_LEAF_B_UUID: &str = "91000015-0000-4000-8000-000000000015";
pub const EXTRA_9_UUID: &str = "10000009-0000-4000-8000-000000000019";

/// Subsystem UUIDs for the 8 flag combinations (non-monotonic Data1 to exercise
/// both MsvcTable hashing and List-2 unsigned UUID sorting).
pub const FLAG_SUBSYSTEM_UUIDS: [&str; 8] = [
    "f1000001-0000-4000-8000-000000000001", // H0 CI0 OC0
    "80000002-0000-4000-8000-000000000002", // H0 CI0 OC1
    "7fffffff-0000-4000-8000-000000000003", // H0 CI1 OC0
    "c1000004-0000-4000-8000-000000000004", // H0 CI1 OC1
    "51000005-0000-4000-8000-000000000005", // H1 CI0 OC0
    "31000006-0000-4000-8000-000000000006", // H1 CI0 OC1
    "91000007-0000-4000-8000-000000000007", // H1 CI1 OC0
    "21000008-0000-4000-8000-000000000008", // H1 CI1 OC1 (has nested children)
];

pub const COMMAND_INTERFACE_PAYLOAD: &[u8] = b"\xef\xbb\xbf{7,0,0,0,0,0,0}";

#[allow(clippy::too_many_arguments)]
fn render_subsystem(
    template: &str,
    uuid: &str,
    name: &str,
    help_in: bool,
    in_ci: bool,
    one_cmd: bool,
    explanation: Option<&str>,
    picture: Option<(&str, bool)>,
    content: &[&str],
    children: &[&str],
) -> String {
    let doc = MetadataXml::parse(template.as_bytes()).unwrap();
    let mut xml = template
        .replace(doc.object().unwrap().attr("uuid").unwrap(), uuid)
        .replace("<Name>CovTemplate</Name>", &format!("<Name>{name}</Name>"))
        .replace(
            "<IncludeHelpInContents>true</IncludeHelpInContents>",
            &format!("<IncludeHelpInContents>{help_in}</IncludeHelpInContents>"),
        )
        .replace(
            "<IncludeInCommandInterface>true</IncludeInCommandInterface>",
            &format!("<IncludeInCommandInterface>{in_ci}</IncludeInCommandInterface>"),
        )
        .replace(
            "<UseOneCommand>false</UseOneCommand>",
            &format!("<UseOneCommand>{one_cmd}</UseOneCommand>"),
        );
    if let Some(text) = explanation {
        xml = xml.replace(
            "<Explanation/>",
            &format!(
                "<Explanation><v8:item><v8:lang>en</v8:lang><v8:content>{text}</v8:content></v8:item></Explanation>"
            ),
        );
    }
    if let Some((pic_ref, transparent)) = picture {
        xml = xml.replace(
            "<Picture/>",
            &format!(
                "<Picture><xr:Ref>{pic_ref}</xr:Ref><xr:LoadTransparent>{transparent}</xr:LoadTransparent></Picture>"
            ),
        );
    }
    if !content.is_empty() {
        let items = content
            .iter()
            .map(|item| format!("<xr:Item xsi:type=\"xr:MDObjectRef\">{item}</xr:Item>"))
            .collect::<String>();
        xml = xml.replace("<Content/>", &format!("<Content>{items}</Content>"));
    }
    if !children.is_empty() {
        let items = children
            .iter()
            .map(|child| format!("<Subsystem>{child}</Subsystem>"))
            .collect::<String>();
        xml = xml.replace(
            "<ChildObjects/>",
            &format!("<ChildObjects>{items}</ChildObjects>"),
        );
    }
    xml
}

pub fn append(
    fixtures: &Path,
    source: &Path,
    modern: bool,
    mixed: bool,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    let corpus = fixtures.join(format!(
        "../1c-fixtures/coverage/{}/combined/native",
        if modern { "8.5.1.1529" } else { "8.3.27.2214" }
    ));
    let template = std::fs::read_to_string(corpus.join("Subsystems/CovTemplate.xml")).unwrap();
    let picture_template = std::fs::read_to_string(fixtures.join(format!(
        "../1c-fixtures/coverage/{}/commonpictures/native/CommonPictures/CovTemplate.xml",
        if modern { "8.5.1.1150" } else { "8.3.27.2342" }
    )))
    .unwrap();
    let pic_doc = MetadataXml::parse(picture_template.as_bytes()).unwrap();
    let picture_xml = picture_template
        .replace(
            pic_doc.object().unwrap().attr("uuid").unwrap(),
            &Uuid::from_u128(PICTURE_ID).to_string(),
        )
        .replace(
            "<Name>CovTemplate</Name>",
            "<Name>InitialSubsystemPicture</Name>",
        );
    let mut root_tags = "<CommonPicture>InitialSubsystemPicture</CommonPicture>".to_owned();
    files.push((
        source.join("CommonPictures/InitialSubsystemPicture.xml"),
        Arc::new(picture_xml.into_bytes()),
    ));

    let content_module = "CommonModule.ФайловаяБазаПроверка";
    let content_picture = "CommonPicture.InitialSubsystemPicture";
    let multi_content: Vec<&str> = if mixed {
        vec![
            "Document.CovTemplate",
            content_module,
            "Catalog.CovTemplate",
            content_picture,
        ]
    } else {
        vec![content_picture, content_module]
    };

    let mut idx = 0usize;
    for help_in in [false, true] {
        for in_ci in [false, true] {
            for one_cmd in [false, true] {
                let name = format!(
                    "InitialSub_H{}_CI{}_OC{}",
                    u8::from(help_in),
                    u8::from(in_ci),
                    u8::from(one_cmd)
                );
                let uuid = FLAG_SUBSYSTEM_UUIDS[idx];
                let explanation = match idx {
                    0 => Some("Flat explanation"),
                    7 => Some("Parent line 1\nParent line 2"),
                    _ => None,
                };
                let picture = match idx {
                    2 => Some(("StdPicture.BusinessProcess", false)),
                    7 => Some(("CommonPicture.InitialSubsystemPicture", true)),
                    _ => None,
                };
                let content: &[&str] = match idx {
                    0 | 1 => &[],
                    7 => &multi_content,
                    _ => &[content_module],
                };
                let children: &[&str] = match idx {
                    6 => &["SharedLeaf"],
                    7 => &["ChildOne", "ChildTwo"],
                    _ => &[],
                };
                let xml = render_subsystem(
                    &template,
                    uuid,
                    &name,
                    help_in,
                    in_ci,
                    one_cmd,
                    explanation,
                    picture,
                    content,
                    children,
                );
                root_tags.push_str(&format!("<Subsystem>{name}</Subsystem>"));
                files.push((
                    source.join(format!("Subsystems/{name}.xml")),
                    Arc::new(xml.into_bytes()),
                ));
                if idx == 6 {
                    let shared_a = render_subsystem(
                        &template,
                        SHARED_LEAF_A_UUID,
                        "SharedLeaf",
                        true,
                        true,
                        false,
                        Some("Shared leaf A"),
                        None,
                        &[content_picture],
                        &[],
                    );
                    files.push((
                        source.join(format!("Subsystems/{name}/Subsystems/SharedLeaf.xml")),
                        Arc::new(shared_a.into_bytes()),
                    ));
                }
                if idx == 7 {
                    let child1 = render_subsystem(
                        &template,
                        CHILD_1_UUID,
                        "ChildOne",
                        true,
                        true,
                        true,
                        Some("Nested child 1"),
                        Some(("StdPicture.Catalog", false)),
                        &[content_module, content_picture],
                        &["GrandChild", "SharedLeaf"],
                    );
                    files.push((
                        source.join(format!("Subsystems/{name}/Subsystems/ChildOne.xml")),
                        Arc::new(child1.into_bytes()),
                    ));
                    let grandchild = render_subsystem(
                        &template,
                        GRANDCHILD_UUID,
                        "GrandChild",
                        false,
                        false,
                        false,
                        Some("Deep line 1\nDeep line 2"),
                        None,
                        &[content_picture],
                        &[],
                    );
                    files.push((
                        source.join(format!(
                            "Subsystems/{name}/Subsystems/ChildOne/Subsystems/GrandChild.xml"
                        )),
                        Arc::new(grandchild.into_bytes()),
                    ));
                    let shared_b = render_subsystem(
                        &template,
                        SHARED_LEAF_B_UUID,
                        "SharedLeaf",
                        false,
                        true,
                        true,
                        None,
                        None,
                        &[content_module],
                        &[],
                    );
                    files.push((
                        source.join(format!(
                            "Subsystems/{name}/Subsystems/ChildOne/Subsystems/SharedLeaf.xml"
                        )),
                        Arc::new(shared_b.into_bytes()),
                    ));
                    let child2 = render_subsystem(
                        &template,
                        CHILD_2_UUID,
                        "ChildTwo",
                        false,
                        true,
                        false,
                        None,
                        None,
                        &[],
                        &[],
                    );
                    files.push((
                        source.join(format!("Subsystems/{name}/Subsystems/ChildTwo.xml")),
                        Arc::new(child2.into_bytes()),
                    ));
                }
                idx += 1;
            }
        }
    }

    // 10th subsystem with non-empty content (total 10 content-bearing subsystems
    // -> exceeds 8-bucket threshold in c40aafd6, proving MsvcTable rehash).
    let extra9 = render_subsystem(
        &template,
        EXTRA_9_UUID,
        "InitialSubRehash",
        true,
        false,
        true,
        None,
        None,
        &[content_module],
        &[],
    );
    root_tags.push_str("<Subsystem>InitialSubRehash</Subsystem>");
    files.push((
        source.join("Subsystems/InitialSubRehash.xml"),
        Arc::new(extra9.into_bytes()),
    ));

    *configuration = String::from_utf8(std::mem::take(configuration))
        .unwrap()
        .replace("</ChildObjects>", &format!("{root_tags}</ChildObjects>"))
        .into_bytes();
    if let Some((_, bytes)) = files
        .iter_mut()
        .find(|(path, _)| path == &source.join("Configuration.xml"))
    {
        *bytes = Arc::new(configuration.clone());
    }
}
