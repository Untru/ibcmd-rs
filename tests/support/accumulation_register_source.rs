//! Generated ordinary accumulation-register source controls from the pinned fixtures.
use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use uuid::Uuid;

pub const BASE: &str = "CovTemplate_Acc";
pub const TURNOVER: &str = "CovRegisterType_Turnovers_Acc";
pub const SPLIT: &str = "CovEnableTotalsSplitting_true_Acc";
pub const RECORDER: &str = "CovAccumulationRecorder";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    Plain,
    All,
    MembersBalance,
    MembersTurnover,
    SplitMembers,
    Indexed,
    IndexedPlain,
    TurnoverNoTotals,
    TurnoverReference,
    BalanceExcluded,
    BooleanResource,
    MultiRecorder,
    Collision,
    Composition,
    LobDimension,
    MissingRecorder,
}

/// Exhaustive compact source controls shared by the planner and executor tests.
pub const CONTROL_CASES: &[Case] = &[
    Case::Plain,
    Case::All,
    Case::MembersBalance,
    Case::MembersTurnover,
    Case::SplitMembers,
    Case::Indexed,
    Case::IndexedPlain,
    Case::TurnoverNoTotals,
    Case::TurnoverReference,
    Case::BalanceExcluded,
    Case::BooleanResource,
    Case::MultiRecorder,
    Case::Collision,
    Case::Composition,
    Case::LobDimension,
    Case::MissingRecorder,
];

pub fn names(mode: Case) -> Vec<&'static str> {
    match mode {
        Case::All => vec![
            BASE,
            "CovUseStandardCommands_false_Acc",
            TURNOVER,
            "CovIncludeHelpInContents_true_Acc",
            SPLIT,
        ],
        Case::MembersTurnover | Case::TurnoverNoTotals | Case::TurnoverReference => vec![TURNOVER],
        Case::SplitMembers => {
            vec![SPLIT]
        }
        Case::MultiRecorder | Case::Composition => vec![BASE, TURNOVER],
        _ => vec![BASE],
    }
}

fn member_mode(mode: Case) -> bool {
    matches!(
        mode,
        Case::MembersBalance
            | Case::MembersTurnover
            | Case::SplitMembers
            | Case::Indexed
            | Case::IndexedPlain
            | Case::TurnoverNoTotals
            | Case::TurnoverReference
            | Case::BalanceExcluded
            | Case::LobDimension
    )
}

pub const DIM_TEXT: u128 = 0xa817_1001;
pub const DIM_DATE: u128 = 0xa817_1002;
pub const AMOUNT: u128 = 0xa817_1003;
pub const DETAIL: u128 = 0xa817_1004;
pub const SECOND_RECORDER: u128 = 0xa817_2000;
const COLLISIONS: [u32; 10] = [1, 2, 9, 10, 65, 3, 4, 11, 12, 67];

fn replace_type(xml: &mut String, replacement: &str) {
    let begin = xml.find("<Type>").unwrap();
    let end = xml.find("</Type>").unwrap() + "</Type>".len();
    xml.replace_range(begin..end, replacement);
}

fn with_members(mut xml: String, mode: Case) -> String {
    let begin = xml.find("<Resource ").unwrap();
    let end = xml.find("</Resource>").unwrap() + "</Resource>".len();
    let resource = xml[begin..end].to_owned();
    let original_id = MetadataXml::parse(xml.as_bytes())
        .unwrap()
        .object()
        .unwrap()
        .child("ChildObjects")
        .unwrap()
        .child("Resource")
        .unwrap()
        .attr("uuid")
        .unwrap()
        .to_owned();
    let new_member = |kind: &str, name: &str, id: u128, typ: &str, properties: &str| {
        let mut text = resource
            .replace(&original_id, &Uuid::from_u128(id).to_string())
            .replace("<Resource ", &format!("<{kind} "))
            .replace("</Resource>", &format!("</{kind}>"))
            .replace("<Name>CovResource</Name>", &format!("<Name>{name}</Name>"));
        replace_type(&mut text, typ);
        text.replace("<FullTextSearch>Use</FullTextSearch>", properties)
    };
    let number = |digits, fraction| {
        format!(
            "<Type><v8:Type>xs:decimal</v8:Type><v8:NumberQualifiers><v8:Digits>{digits}</v8:Digits><v8:FractionDigits>{fraction}</v8:FractionDigits><v8:AllowedSign>Any</v8:AllowedSign></v8:NumberQualifiers></Type>"
        )
    };
    let string = |length| {
        format!(
            "<Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>{length}</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers></Type>"
        )
    };
    let dimension = |index: &str, in_totals| {
        format!(
            "<DenyIncompleteValues>false</DenyIncompleteValues><Indexing>{index}</Indexing><FullTextSearch>Use</FullTextSearch><UseInTotals>{in_totals}</UseInTotals>"
        )
    };
    let indexed = matches!(mode, Case::Indexed | Case::IndexedPlain);
    let first_type = if mode == Case::TurnoverReference {
        "<Type><v8:Type>cfg:CatalogRef.CovTemplate</v8:Type></Type>".to_owned()
    } else {
        string(if mode == Case::LobDimension { 0 } else { 12 })
    };
    let second_type = if mode == Case::TurnoverReference {
        string(12).replace(
            "<v8:Type>xs:string</v8:Type>",
            "<v8:Type>xs:boolean</v8:Type><v8:Type>xs:string</v8:Type>",
        )
    } else {
        "<Type><v8:Type>xs:dateTime</v8:Type><v8:DateQualifiers><v8:DateFractions>Date</v8:DateFractions></v8:DateQualifiers></Type>".into()
    };
    let first = new_member(
        "Dimension",
        "DimText",
        DIM_TEXT,
        &first_type,
        &dimension(
            if indexed { "Index" } else { "DontIndex" },
            mode != Case::TurnoverNoTotals,
        ),
    );
    let second_index = if mode == Case::IndexedPlain {
        "Index"
    } else if indexed {
        "IndexWithAdditionalOrder"
    } else {
        "DontIndex"
    };
    let second = new_member(
        "Dimension",
        "DimDate",
        DIM_DATE,
        &second_type,
        &dimension(
            second_index,
            !matches!(
                mode,
                Case::MembersTurnover
                    | Case::TurnoverNoTotals
                    | Case::TurnoverReference
                    | Case::BalanceExcluded
            ),
        ),
    );
    let attribute = new_member(
        "Attribute",
        "Detail",
        DETAIL,
        &string(20),
        &format!("<Indexing>{second_index}</Indexing><FullTextSearch>Use</FullTextSearch>"),
    );
    let amount = new_member(
        "Resource",
        "Amount",
        AMOUNT,
        &number(7, 2),
        "<FullTextSearch>Use</FullTextSearch>",
    );
    let mut primary = resource.clone();
    replace_type(&mut primary, &number(15, 3));
    xml.replace_range(
        begin..end,
        &(primary + &amount + &attribute + &first + &second),
    );
    xml
}

fn clone_descriptor(xml: &str, name: &str, id: Uuid, seed: u128) -> String {
    let doc = MetadataXml::parse(xml.as_bytes()).unwrap();
    let object = doc.object().unwrap();
    let old = object
        .child("Properties")
        .unwrap()
        .child_text("Name")
        .unwrap();
    let mut result = xml
        .replace(old, name)
        .replace(object.attr("uuid").unwrap(), &id.to_string());
    let mut offset = 1;
    for generated in &object.child("InternalInfo").unwrap().children {
        for value in &generated.children {
            result = result.replace(&value.text, &Uuid::from_u128(seed + offset).to_string());
            offset += 1;
        }
    }
    if let Some(children) = object.child("ChildObjects") {
        for child in &children.children {
            if let Some(old) = child.attr("uuid") {
                result = result.replace(old, &Uuid::from_u128(seed + offset).to_string());
                offset += 1;
            }
        }
    }
    result
}

pub fn append(
    source: &Path,
    coverage: &Path,
    modern: bool,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    mode: Case,
) {
    let public = coverage
        .join(if modern { "8.5.1.1529" } else { "8.3.27.2214" })
        .join("combined/native");
    let mut children = String::new();
    let mut register_xml = Vec::new();
    if mode == Case::Collision {
        let template =
            std::fs::read_to_string(public.join(format!("AccumulationRegisters/{BASE}.xml")))
                .unwrap();
        for (i, prefix) in COLLISIONS.into_iter().enumerate() {
            let name = format!("CovCollision{:02}", i + 1);
            let id =
                Uuid::parse_str(&format!("{prefix:08x}-8170-4000-8000-{:012x}", i + 1)).unwrap();
            register_xml.push((
                name.clone(),
                clone_descriptor(&template, &name, id, 0xa817_3000 + i as u128 * 100),
            ));
        }
    } else {
        for name in names(mode) {
            let mut xml =
                std::fs::read_to_string(public.join(format!("AccumulationRegisters/{name}.xml")))
                    .unwrap();
            if member_mode(mode) {
                xml = with_members(xml, mode);
            } else if mode == Case::BooleanResource {
                replace_type(&mut xml, "<Type><v8:Type>xs:boolean</v8:Type></Type>");
            }
            register_xml.push((name.to_owned(), xml));
        }
    }
    let selected = register_xml
        .iter()
        .map(|(name, _)| name.clone())
        .collect::<Vec<_>>();
    // Native RegisterRecords XML is a set in UUID order (objects_export),
    // independent of root collection order. Keep authored XML canonical so
    // ordinary import verifies the exact readback, without --no-verify.
    let identities = register_xml
        .iter()
        .map(|(name, xml)| {
            let document = MetadataXml::parse(xml.as_bytes()).unwrap();
            (
                name.clone(),
                document.object().unwrap().attr("uuid").unwrap().to_owned(),
            )
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    for (name, xml) in register_xml {
        children.push_str(&format!(
            "<AccumulationRegister>{name}</AccumulationRegister>"
        ));
        let relative = format!("AccumulationRegisters/{name}.xml");
        files.push((source.join(&relative), Arc::new(xml.into_bytes())));
    }
    let mut add_recorder = |name: &str, selected: &[String]| {
        children.push_str(&format!("<Document>{name}</Document>"));
        let relative = format!("Documents/{name}.xml");
        let mut original =
            std::fs::read_to_string(public.join(format!("Documents/{RECORDER}.xml"))).unwrap();
        if name != RECORDER {
            original = clone_descriptor(
                &original,
                name,
                Uuid::from_u128(SECOND_RECORDER),
                SECOND_RECORDER + 16,
            );
        }
        let begin = original.find("<RegisterRecords>").unwrap();
        let end = original.find("</RegisterRecords>").unwrap() + "</RegisterRecords>".len();
        let mut ordered = selected.iter().collect::<Vec<_>>();
        ordered.sort_by_key(|name| &identities[*name]);
        let refs = ordered
            .into_iter()
            .map(|name| {
                format!(
                    "<xr:Item xsi:type=\"xr:MDObjectRef\">AccumulationRegister.{name}</xr:Item>"
                )
            })
            .collect::<String>();
        let mut xml = original;
        xml.replace_range(
            begin..end,
            &format!("<RegisterRecords>{refs}</RegisterRecords>"),
        );
        files.push((source.join(relative), Arc::new(xml.into_bytes())));
    };
    if mode == Case::Collision {
        add_recorder(RECORDER, &selected[..5]);
        let mut second = vec![selected[0].clone()];
        second.extend_from_slice(&selected[5..]);
        add_recorder("CovAccumulationRecorderSecond", &second);
    } else if mode == Case::MultiRecorder {
        add_recorder(RECORDER, &selected[..1]);
        add_recorder("CovAccumulationRecorderSecond", &selected);
    } else if mode != Case::MissingRecorder {
        add_recorder(RECORDER, &selected);
    }
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace("</ChildObjects>", &format!("{children}</ChildObjects>"))
        .into_bytes();
}
