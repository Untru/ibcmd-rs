use super::*;

#[test]
fn task_identity_markers_preserve_both_addressing_values() {
    let owner = "11111111-2222-4222-8222-111111111111";
    let role = "11111111-2222-4222-8222-222222222222";
    let probe = "11111111-2222-4222-8222-333333333333";
    let address = format!(r#"{{2,{{{role},{{"U"}}}},{{{probe},{{"S","filled"}}}}}}"#);
    let child = |tag, uuid, name| {
        let header = format!(r#"{{1,{{{tag},0,{uuid}}},"{name}",{{0}},"",0,0}}"#);
        format!("{{4,{{27,{{2,{header}}}}}}}")
    };
    let render = |first, second| {
        let task = MetadataTextRow {
            file_name: owner.into(),
            text: format!(
                "{{{},{}}}",
                child(first, role, "Role"),
                child(second, probe, "Probe")
            ),
            object_code: None,
            header: Some(MetadataHeader {
                uuid: owner.into(),
                name: "Example".into(),
                synonyms: Vec::new(),
                comment: String::new(),
                template_type_code: None,
            }),
            kind: Some("Task".into()),
            folder: Some("Tasks"),
        };
        let empty = BTreeMap::new();
        let refs = build_standalone_content_references_for_uuids(
            std::slice::from_ref(&task),
            &BTreeSet::from([role.into(), probe.into()]),
            &BTreeMap::from([(owner.into(), "Task.Example".into())]),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
        );
        let attributes = parse_flowchart_activity_addressing_attributes(
            &address,
            &refs.object_refs,
            &empty,
            &empty,
            &BTreeSet::new(),
        )
        .unwrap();
        let mut chart = platform_business_process_flowchart();
        let activity = chart
            .items
            .iter_mut()
            .find(|item| item.tag == "Activity")
            .unwrap();
        activity.properties.addressing_attributes = attributes;
        order_flowchart_addressing_attributes(
            &mut chart,
            &refs.object_refs,
            &BTreeMap::from([(owner, &task)]),
        );
        format_business_process_flowchart_xml(&chart)
    };
    let expected = render(1, 1);
    let role_pos = expected
        .find("Task.Example.AddressingAttribute.Role")
        .unwrap();
    let probe_pos = expected
        .find("Task.Example.AddressingAttribute.Probe")
        .unwrap();
    assert!(role_pos < probe_pos);
    assert!(expected.contains(">filled</Value>"));
    for actual in [render(1, 0), render(0, 0)] {
        let role_pos = actual
            .find("Task.Example.AddressingAttribute.Role")
            .unwrap();
        let probe_pos = actual
            .find("Task.Example.AddressingAttribute.Probe")
            .unwrap();
        assert!(role_pos < probe_pos, "unexpected addressing order");
        assert_eq!(actual, expected);
    }
}

#[test]
fn graphical_scheme_resolves_only_common_picture_objects() {
    let uuid = "11111111-2222-4222-8222-444444444444";
    let seed = include_str!(concat!(
        "../../../../../tests/fixtures/native-evidence/8.3.27.2214/",
        "graphical-scheme-do/raw/ШаблонЭлементаДекорация.scheme.txt"
    ));
    let text = seed
        .trim_start_matches('\u{feff}')
        .replace(['\r', '\n'], "")
        .replace(
            r#"{4,0,{0},"",-1,-1,1,0,""}"#,
            &format!(r#"{{4,1,{{0,{uuid}}},"",-1,-1,1,0,""}}"#),
        );
    assert!(text.contains(uuid));
    let refs = |name: &str| BTreeMap::from([(uuid.to_owned(), name.to_owned())]);
    assert!(parse_business_process_flowchart_text(&text, &BTreeMap::new()).is_none());
    assert!(parse_business_process_flowchart_text(&text, &refs("Catalog.Icon")).is_none());
    let chart = parse_business_process_flowchart_text(&text, &refs("CommonPicture.Icon")).unwrap();
    let xml = format_business_process_flowchart_xml(&chart);
    assert!(
        xml.contains(r#"<Ref xmlns="http://v8.1c.ru/8.3/xcf/readable">CommonPicture.Icon</Ref>"#)
    );
}
