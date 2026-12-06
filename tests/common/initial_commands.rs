//! Compact generated command metadata using pinned public descriptor layouts.
use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use uuid::Uuid;

pub const GROUP_BASE: u128 = 0x901100;
pub const COMMAND_BASE: u128 = 0x901200;
pub const PICTURE_ID: u128 = 0x901300;
pub const OPAQUE_PICTURE: &str = "00000000-0000-0000-0000-000000a90101";
pub const OPAQUE_TYPE: &str = "00000000-0000-0000-0000-000000a90102";
pub const MODULE:&[u8]=b"\xef\xbb\xbf&AtClient\r\nProcedure CommandProcessing(CommandParameter, CommandExecuteParameters)\r\nEndProcedure\r\n";
pub const PNG_BASE64: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a3YQAAAAASUVORK5CYII=";

fn variant(template: &str, name: &str, id: u128) -> String {
    let doc = MetadataXml::parse(template.as_bytes()).unwrap();
    template
        .replace(
            doc.object().unwrap().attr("uuid").unwrap(),
            &Uuid::from_u128(id).to_string(),
        )
        .replace("<Name>CovTemplate</Name>", &format!("<Name>{name}</Name>"))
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
    let groups = std::fs::read_to_string(corpus.join("CommandGroups/CovTemplate.xml")).unwrap();
    let commands = std::fs::read_to_string(corpus.join("CommonCommands/CovTemplate.xml")).unwrap();
    let picture = std::fs::read_to_string(fixtures.join(format!(
        "../1c-fixtures/coverage/{}/commonpictures/native/CommonPictures/CovTemplate.xml",
        if modern { "8.5.1.1150" } else { "8.3.27.2342" }
    )))
    .unwrap();
    let mut children = "<CommonPicture>InitialCommandPicture</CommonPicture>".to_owned();
    files.push((
        source.join("CommonPictures/InitialCommandPicture.xml"),
        Arc::new(variant(&picture, "InitialCommandPicture", PICTURE_ID).into_bytes()),
    ));
    for (i, name) in [
        "InitialGroupDefault",
        "InitialGroupNamed",
        "InitialGroupOpaque",
    ]
    .iter()
    .enumerate()
    {
        let mut xml = variant(&groups, name, GROUP_BASE + i as u128);
        if i == 1 {
            xml=xml.replace("<Representation>Auto</Representation>","<Representation>Text</Representation>")
                .replace("<Category>NavigationPanel</Category>","<Category>FormNavigationPanel</Category>")
                .replace("<Picture/>","<Picture><xr:Ref>CommonPicture.InitialCommandPicture</xr:Ref><xr:LoadTransparent>true</xr:LoadTransparent></Picture>")
                .replace("<ToolTip/>","<ToolTip><v8:item><v8:lang>en</v8:lang><v8:content>Group tip</v8:content></v8:item><v8:item><v8:lang>ru</v8:lang><v8:content>Подсказка</v8:content></v8:item></ToolTip>");
        } else if i == 2 {
            xml=xml.replace("<Representation>Auto</Representation>","<Representation>PictureAndText</Representation>")
                .replace("<Picture/>",&format!("<Picture><xr:Ref>0:{OPAQUE_PICTURE}</xr:Ref><xr:LoadTransparent>false</xr:LoadTransparent></Picture>"));
        }
        children.push_str(&format!("<CommandGroup>{name}</CommandGroup>"));
        files.push((
            source.join(format!("CommandGroups/{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
    }
    for (i, name) in [
        "InitialCommandNative",
        "InitialCommandNamed",
        "InitialCommandOpaque",
    ]
    .iter()
    .enumerate()
    {
        let mut xml = variant(&commands, name, COMMAND_BASE + i as u128);
        if i == 1 {
            xml=xml.replace("<Group>ActionsPanelTools</Group>","<Group>CommandGroup.InitialGroupNamed</Group>")
                .replace("<Representation>Auto</Representation>","<Representation>Text</Representation>")
                .replace("<Picture/>","<Picture><xr:Ref>StdPicture.Print</xr:Ref><xr:LoadTransparent>false</xr:LoadTransparent></Picture>")
                .replace("<Shortcut/>","<Shortcut>Ctrl+Shift+F5</Shortcut>")
                .replace("<ToolTip/>","<ToolTip><v8:item><v8:lang>en</v8:lang><v8:content>Command tip</v8:content></v8:item></ToolTip>")
                .replace("<ParameterUseMode>Single</ParameterUseMode>","<ParameterUseMode>Multiple</ParameterUseMode>")
                .replace("<ModifiesData>false</ModifiesData>","<ModifiesData>true</ModifiesData>")
                .replace("<CommandParameterType/>",if mixed {"<CommandParameterType><v8:Type>cfg:DocumentRef.CovTemplate</v8:Type></CommandParameterType>"}else{"<CommandParameterType><v8:Type>xs:boolean</v8:Type></CommandParameterType>"});
        } else if i == 2 {
            xml=xml.replace("<Group>ActionsPanelTools</Group>","<Group>CommandGroup.InitialGroupOpaque</Group>")
                .replace("<Picture/>","<Picture><xr:Ref>CommonPicture.InitialCommandPicture</xr:Ref><xr:LoadTransparent>true</xr:LoadTransparent></Picture>")
                .replace("<IncludeHelpInContents>false</IncludeHelpInContents>","<IncludeHelpInContents>true</IncludeHelpInContents>")
                .replace("<CommandParameterType/>",&format!("<CommandParameterType><v8:TypeId>{OPAQUE_TYPE}</v8:TypeId></CommandParameterType>"))
                .replace("<OnMainServerUnavalableBehavior>Auto</OnMainServerUnavalableBehavior>","<OnMainServerUnavalableBehavior>MakeDisable</OnMainServerUnavalableBehavior>");
        }
        children.push_str(&format!("<CommonCommand>{name}</CommonCommand>"));
        files.push((
            source.join(format!("CommonCommands/{name}.xml")),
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
