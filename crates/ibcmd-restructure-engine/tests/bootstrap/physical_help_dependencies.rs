//! Regenerate the mixed native control from public Coverage inputs. Every
//! dependency subject deliberately shares the same native hash bucket.
use super::*;
use ibcmd_restructure::service_cache::{
    TYPE_DEPENDANTS_PROPERTY, TYPE_DEPENDENCIES_PROPERTY, rows,
};
use ibcmd_restructure_engine::restructure::caches::help_props::HelpProps;

fn id(n: u32) -> String {
    format!("00000001-8175-5000-8000-{n:012x}")
}

fn replace_identity(xml: &str, kind: &str, n: u32) -> String {
    let mut xml = xml.to_owned();
    let prefix = format!("<{kind} uuid=\"");
    let start = xml.find(&prefix).unwrap() + prefix.len();
    let end = start + xml[start..].find('"').unwrap();
    xml.replace_range(start..end, &id(n));
    xml
}

fn replace_element(xml: &str, tag: &str, body: &str) -> String {
    let mut xml = xml.to_owned();
    let start_tag = format!("<{tag}>");
    let start = xml.find(&start_tag).unwrap() + start_tag.len();
    let end = start + xml[start..].find(&format!("</{tag}>")).unwrap();
    xml.replace_range(start..end, body);
    xml
}

fn rekey_generated(mut xml: String, base: u128) -> String {
    let mut count = 0;
    for tag in ["xr:TypeId", "xr:ValueId"] {
        let prefix = format!("<{tag}>");
        let mut offset = 0;
        while let Some(at) = xml[offset..].find(&prefix) {
            let start = offset + at + prefix.len();
            let end = start + xml[start..].find('<').unwrap();
            xml.replace_range(start..end, &Uuid::from_u128(base + count).to_string());
            count += 1;
            offset = start + 36;
        }
    }
    xml
}

fn type_set(n: u32) -> String {
    let name = if n == 1 { "CovAliasA" } else { "CovAliasB" };
    format!("<v8:TypeSet>cfg:DefinedType.{name}</v8:TypeSet>")
}

fn member(n: u32, name: &str, catalog: bool, alias: u32, table: bool) -> String {
    let xml = attribute_xml(&id(n), name, catalog && !table);
    let xml = if table {
        xml.replace("<FillFromFillingValue>false</FillFromFillingValue>", "")
            .replace(r#"<FillValue xsi:type="xs:string"/>"#, "")
    } else {
        xml
    };
    replace_element(&xml, "Type", &type_set(alias))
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
    let load = |folder: &str, name: &str| {
        std::fs::read_to_string(public.join(format!("{folder}/{name}.xml"))).unwrap()
    };
    let mut children = String::new();
    let mut add = |kind: &str, folder: &str, name: &str, xml: String| {
        children.push_str(&format!("<{kind}>{name}</{kind}>"));
        files.push((
            source.join(format!("{folder}/{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
    };
    for (n, name) in [(1, "CovAliasA"), (2, "CovAliasB")] {
        let xml = load("DefinedTypes", "CovTemplate").replace("CovTemplate", name);
        let xml = rekey_generated(xml, 0xab81700 + u128::from(n) * 0x10);
        let xml = replace_element(&xml, "xr:TypeId", &id(n));
        let uuid = replace_identity(&xml, "DefinedType", n + 100);
        add("DefinedType", "DefinedTypes", name, uuid);
    }
    let constant = replace_element(&load("Constants", "CovTemplate"), "Type", &type_set(1));
    add(
        "Constant",
        "Constants",
        "CovTemplate",
        replace_identity(&constant, "Constant", 3),
    );
    for (kind, folder, start) in [("Catalog", "Catalogs", 10), ("Document", "Documents", 20)] {
        let catalog = kind == "Catalog";
        let root = replace_identity(&load(folder, "CovTemplate"), kind, start);
        let mut body = String::new();
        for (i, alias) in [1, 1, 2].into_iter().enumerate() {
            body.push_str(&member(
                start + i as u32 + 1,
                &format!("Own{}", i + 1),
                catalog,
                alias,
                false,
            ));
        }
        let section = section_xml(
            folder,
            "CovTemplate",
            0xab81700 + u128::from(start) * 0x100,
            9,
            false,
        );
        let section = replace_identity(&section, "TabularSection", start + 4);
        let mut rows = String::new();
        for (i, alias) in [1, 1, 2].into_iter().enumerate() {
            rows.push_str(&member(
                start + i as u32 + 5,
                &format!("Row{i}"),
                catalog,
                alias,
                true,
            ));
        }
        body.push_str(&replace_element(&section, "ChildObjects", &rows));
        add(
            kind,
            folder,
            "CovTemplate",
            root.replace(
                "<ChildObjects/>",
                &format!("<ChildObjects>{body}</ChildObjects>"),
            ),
        );
    }
    let sequence = replace_identity(&load("Sequences", "CovTemplate"), "Sequence", 30)
        .replace("Document.CovRecorder", "Document.CovTemplate");
    let dimension = format!(
        "<Dimension uuid=\"{}\"><Properties><Name>CovSequenceDimension</Name><Synonym/><Comment/><Type>{}</Type><DocumentMap><xr:Item xsi:type=\"xr:MDObjectRef\">Document.CovTemplate.Attribute.Own1</xr:Item></DocumentMap><RegisterRecordsMap/></Properties></Dimension>",
        id(31),
        type_set(1)
    );
    add(
        "Sequence",
        "Sequences",
        "CovTemplate",
        sequence.replace(
            "<ChildObjects/>",
            &format!("<ChildObjects>{dimension}</ChildObjects>"),
        ),
    );
    let ir = replace_identity(
        &load("InformationRegisters", "CovDefinedResourceTemplate"),
        "InformationRegister",
        40,
    );
    let ir = replace_identity(&ir, "Attribute", 41)
        .replace("DefinedType.CovResourceType", "DefinedType.CovAliasA");
    add(
        "InformationRegister",
        "InformationRegisters",
        "CovDefinedResourceTemplate",
        ir,
    );

    for (kind, folder, start) in [
        ("Report", "Reports", 50),
        ("DataProcessor", "DataProcessors", 60),
    ] {
        let root = replace_identity(&load(folder, "CovTemplate"), kind, start);
        let strip = |xml: String| {
            [
                "FillFromFillingValue",
                "Indexing",
                "FullTextSearch",
                "DataHistory",
            ]
            .into_iter()
            .fold(
                xml.replace(r#"<FillValue xsi:type="xs:string"/>"#, ""),
                |mut xml, tag| {
                    let prefix = format!("<{tag}>");
                    if let Some(begin) = xml.find(&prefix) {
                        let suffix = format!("</{tag}>");
                        let end = begin + xml[begin..].find(&suffix).unwrap() + suffix.len();
                        xml.replace_range(begin..end, "");
                    }
                    xml
                },
            )
        };
        let own = strip(member(start + 1, "OwnText", false, 1, false));
        let line = strip(member(start + 3, "LineText", false, 1, true));
        let section = section_xml(
            "Documents",
            "CovTemplate",
            0xab81700 + u128::from(start) * 0x100,
            9,
            false,
        )
        .replace("DocumentTabularSection", &format!("{kind}TabularSection"))
        .replace("<LineNumberLength>9</LineNumberLength>", "");
        let section = replace_identity(&section, "TabularSection", start + 2);
        let section = replace_element(&section, "ChildObjects", &line);
        add(
            kind,
            folder,
            "CovTemplate",
            root.replace(
                "<ChildObjects/>",
                &format!("<ChildObjects>{own}{section}</ChildObjects>"),
            ),
        );
    }
    for (i, mode) in ["FromForm", "QuickChoice", "BothWays"]
        .into_iter()
        .enumerate()
    {
        for quick in [false, true] {
            let ordinal = 70 + 2 * i as u32 + u32::from(quick);
            let name = format!("CovChoice{mode}{quick}");
            let xml = load("Catalogs", "CovTemplate").replace("CovTemplate", &name);
            let xml = replace_identity(&xml, "Catalog", ordinal);
            let xml = rekey_generated(xml, 0xab81700 + u128::from(ordinal) * 0x100);
            let xml = replace_element(
                &replace_element(&xml, "ChoiceMode", mode),
                "QuickChoice",
                &quick.to_string(),
            );
            add("Catalog", "Catalogs", &name, xml);
        }
    }
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace("</ChildObjects>", &(children + "</ChildObjects>"))
        .into_bytes();
}

fn cache(profile: BootstrapProfile) -> HelpProps {
    let source = member_source_input(
        profile,
        false,
        None,
        false,
        MemberSource {
            physical_help_dependencies: true,
            ..Default::default()
        },
    );
    let result = plan(
        &source,
        &BootstrapOptions {
            profile,
            ..options()
        },
    )
    .expect("mixed native type-use/choice source must be planned");
    let row = result
        .params
        .iter()
        .find(|r| r.name == rows::HELP_PROPS)
        .unwrap();
    HelpProps::parse(&inflate(&row.bytes).unwrap()).unwrap()
}

#[test]
fn physical_declared_type_occurrences_and_cross_family_order_match_native() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let cache = cache(profile);
        let property = |key: &str, property: &str| {
            let entry = cache
                .entries
                .iter()
                .find(|entry| entry.key == key)
                .expect("native dependency key missing");
            let value = &entry
                .props
                .iter()
                .find(|(name, _)| name == property)
                .expect("native dependency property missing")
                .1;
            let items = value.as_list().unwrap()[2].as_list().unwrap();
            assert_eq!(
                items[1].as_atom().unwrap().parse::<usize>().unwrap(),
                items.len() - 2
            );
            items[2..]
                .iter()
                .map(|item| {
                    item.as_list().unwrap()[2].as_list().unwrap()[1]
                        .as_atom()
                        .unwrap()
                        .to_owned()
                })
                .collect::<Vec<_>>()
        };
        let check = |key: &str, prop: &str, expected: &[u32]| {
            assert_eq!(
                property(key, prop),
                expected.iter().copied().map(id).collect::<Vec<_>>(),
                "{key} property {prop}"
            );
        };
        let forward = TYPE_DEPENDENCIES_PROPERTY;
        let reverse = TYPE_DEPENDANTS_PROPERTY;
        for start in [10, 20] {
            check(&id(start), forward, &[1, 1, 2, 1, 1, 2]);
            check(&id(start + 4), forward, &[1, 1, 2]);
            for (offset, alias) in [(1, 1), (2, 1), (3, 2), (5, 1), (6, 1), (7, 2)] {
                check(&id(start + offset), forward, &[alias]);
            }
        }
        check(
            &id(1),
            reverse,
            &[
                3, 11, 10, 12, 10, 15, 14, 10, 16, 14, 10, 21, 20, 22, 20, 25, 24, 20, 26, 24, 20,
                31, 30, 51, 50, 53, 52, 50, 61, 60, 63, 62, 60, 41, 40,
            ],
        );
        check(&id(2), reverse, &[13, 10, 17, 14, 10, 23, 20, 27, 24, 20]);
        check(ibcmd_restructure::brace::NIL_UUID, reverse, &[2, 1]);
        check(
            ibcmd_restructure::brace::NIL_UUID,
            forward,
            &[
                40, 41, 62, 63, 60, 61, 52, 53, 50, 51, 30, 31, 27, 26, 24, 25, 23, 22, 20, 21, 3,
                11, 10, 12, 13, 15, 14, 16, 17,
            ],
        );
    }
}

#[test]
fn catalog_help_quick_choice_is_determined_by_mode_and_boolean() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let cache = cache(profile);
        for (n, expected) in [
            (70, false),
            (71, false),
            (72, true),
            (73, true),
            (74, false),
            (75, true),
        ] {
            let entry = cache
                .entries
                .iter()
                .find(|entry| entry.key == id(n))
                .unwrap();
            assert_eq!(
                entry.props.iter().any(|(key, _)| key == "10"),
                expected,
                "native QuickChoice property for control {n}"
            );
        }
    }
}
