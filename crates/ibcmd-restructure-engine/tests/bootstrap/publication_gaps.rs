//! Clean-room native controls with presentation hash collisions and first-use
//! common fields. Sources are derived from the pinned public fixture tree.
use super::*;
use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
use ibcmd_restructure::service_cache::rows;
use ibcmd_restructure_engine::restructure::caches::synonyms::Synonyms;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    RegisterPresentation,
    Collision,
    CalcDisplacement,
    CalcSingleton,
    BareCharts,
}
const COLLISION_FAMILIES: &[(&str, &str, &str)] = &[
    (
        "AccountingRegister",
        "AccountingRegisters",
        "CovTemplate_Bk",
    ),
    (
        "AccumulationRegister",
        "AccumulationRegisters",
        "CovTemplate_Acc",
    ),
    (
        "CalculationRegister",
        "CalculationRegisters",
        "CovTemplate_Calc",
    ),
    (
        "ChartOfCalculationTypes",
        "ChartsOfCalculationTypes",
        "CovCalculationTypes",
    ),
    ("ChartOfAccounts", "ChartsOfAccounts", "CovAccounts"),
    (
        "ChartOfCharacteristicTypes",
        "ChartsOfCharacteristicTypes",
        "CovTemplate",
    ),
    ("InformationRegister", "InformationRegisters", "CovTemplate"),
    ("BusinessProcess", "BusinessProcesses", "CovTemplate"),
];
fn collision_id(index: usize) -> String {
    format!("81700001-a001-4000-8000-{:012x}", index + 1)
}
fn shared_id(index: usize) -> String {
    Uuid::from_u128(0x817c00 + index as u128).to_string()
}
fn localized(text: &mut String, prop: &str, label: &str) {
    let marker = format!("<{prop}/>");
    assert_eq!(text.matches(&marker).count(), 1);
    *text = text.replacen(&marker, &format!("<{prop}><v8:item><v8:lang>en</v8:lang><v8:content>{label} EN\r\nsecond line</v8:content></v8:item><v8:item><v8:lang>ru</v8:lang><v8:content>{label} RU</v8:content></v8:item></{prop}>"), 1);
}
fn object_id(xml: &str) -> String {
    MetadataXml::parse(xml.as_bytes())
        .unwrap()
        .object()
        .unwrap()
        .attr("uuid")
        .unwrap()
        .into()
}
fn with_recorders(xml: &mut String, targets: &[&str]) {
    let body = targets
        .iter()
        .map(|name| format!("<xr:Item xsi:type=\"xr:MDObjectRef\">{name}</xr:Item>"))
        .collect::<String>();
    let a = xml.find("<RegisterRecords>").unwrap();
    let b = xml.find("</RegisterRecords>").unwrap() + "</RegisterRecords>".len();
    xml.replace_range(a..b, &format!("<RegisterRecords>{body}</RegisterRecords>"));
}
fn common(xml: &str, index: usize, name: &str, target: &str) -> String {
    xml.replace("CovAutoUse_Use", name)
        .replace(&object_id(xml), &shared_id(index))
        .replace("<AutoUse>Use</AutoUse>", "<AutoUse>DontUse</AutoUse>")
        .replace("<Content/>", &format!("<Content><xr:Item><xr:Metadata>{target}</xr:Metadata><xr:Use>Use</xr:Use><xr:ConditionalSeparation/></xr:Item></Content>"))
}
pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    mode: Mode,
) {
    let platform = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    let tree = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native"
    ));
    let load = |folder: &str, name: &str| {
        std::fs::read_to_string(tree.join(format!("{folder}/{name}.xml"))).unwrap()
    };
    let mut children = String::new();
    let mut add = |kind: &str, folder: &str, name: &str, xml: String| {
        files.push((
            source.join(format!("{folder}/{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
        children.push_str(&format!("<{kind}>{name}</{kind}>"));
    };
    let list = [
        "ListPresentation",
        "ExtendedListPresentation",
        "Explanation",
    ];
    if mode == Mode::RegisterPresentation {
        let present = [
            "ObjectPresentation",
            "ExtendedObjectPresentation",
            "ListPresentation",
            "ExtendedListPresentation",
            "Explanation",
        ];
        let mut catalog = load("Catalogs", "CovTemplate");
        for prop in present {
            localized(&mut catalog, prop, &format!("Catalog {prop}"));
        }
        add("Catalog", "Catalogs", "CovTemplate", catalog);
        for name in ["CovTemplate_Acc", "CovRegisterType_Turnovers_Acc"] {
            let mut xml = load("AccumulationRegisters", name);
            for prop in list {
                localized(&mut xml, prop, &format!("{name} {prop}"));
            }
            add("AccumulationRegister", "AccumulationRegisters", name, xml);
        }
        let mut doc = load("Documents", "CovAccumulationRecorder");
        with_recorders(
            &mut doc,
            &[
                "AccumulationRegister.CovTemplate_Acc",
                "AccumulationRegister.CovRegisterType_Turnovers_Acc",
            ],
        );
        for prop in present {
            localized(&mut doc, prop, &format!("Document {prop}"));
        }
        add("Document", "Documents", "CovAccumulationRecorder", doc);
    } else if mode == Mode::Collision {
        for (i, &(kind, folder, name)) in COLLISION_FAMILIES.iter().enumerate() {
            let mut xml = load(folder, name);
            xml = xml.replace(&object_id(&xml), &collision_id(i));
            for prop in list {
                localized(&mut xml, prop, &format!("{kind} {prop}"));
            }
            add(kind, folder, name, xml);
        }
        for (doc, target) in [
            ("CovAccountingRecorder", "AccountingRegister.CovTemplate_Bk"),
            (
                "CovAccumulationRecorder",
                "AccumulationRegister.CovTemplate_Acc",
            ),
            (
                "CovCalculationRecorder",
                "CalculationRegister.CovTemplate_Calc",
            ),
        ] {
            let mut xml = load("Documents", doc);
            with_recorders(&mut xml, &[target]);
            add("Document", "Documents", doc, xml);
        }
        add("Task", "Tasks", "CovTask", load("Tasks", "CovTask"));
        add(
            "Sequence",
            "Sequences",
            "CovTemplate",
            load("Sequences", "CovTemplate")
                .replace("Document.CovRecorder", "Document.CovAccumulationRecorder"),
        );
        add(
            "IntegrationService",
            "IntegrationServices",
            "CovTemplate",
            load("IntegrationServices", "CovTemplate"),
        );
        let shared = load("CommonAttributes", "CovAutoUse_Use");
        for (i, (name, target)) in [
            ("CovSharedChrc", "ChartOfCharacteristicTypes.CovTemplate"),
            (
                "CovSharedCalc",
                "ChartOfCalculationTypes.CovCalculationTypes",
            ),
            ("CovSharedAccount", "ChartOfAccounts.CovAccounts"),
        ]
        .into_iter()
        .enumerate()
        {
            add(
                "CommonAttribute",
                "CommonAttributes",
                name,
                common(&shared, i, name, target),
            );
        }
    } else if mode == Mode::CalcDisplacement {
        for name in ["CovActionPeriodUse_true", "CovTemplate"] {
            add(
                "ChartOfCalculationTypes",
                "ChartsOfCalculationTypes",
                name,
                load("ChartsOfCalculationTypes", name),
            );
        }
        let shared = load("CommonAttributes", "CovAutoUse_Use");
        for (i, (name, target)) in [
            (
                "CovSharedAction",
                "ChartOfCalculationTypes.CovActionPeriodUse_true",
            ),
            ("CovSharedPlain", "ChartOfCalculationTypes.CovTemplate"),
        ]
        .into_iter()
        .enumerate()
        {
            add(
                "CommonAttribute",
                "CommonAttributes",
                name,
                common(&shared, i, name, target),
            );
        }
    } else if mode == Mode::CalcSingleton {
        add(
            "ChartOfCalculationTypes",
            "ChartsOfCalculationTypes",
            "CovTemplate",
            load("ChartsOfCalculationTypes", "CovTemplate"),
        );
        add(
            "CommonAttribute",
            "CommonAttributes",
            "CovAutoUse_Use",
            load("CommonAttributes", "CovAutoUse_Use"),
        );
    } else {
        for (kind, folder, name) in [
            (
                "ChartOfCharacteristicTypes",
                "ChartsOfCharacteristicTypes",
                "CovTemplate",
            ),
            (
                "ChartOfCharacteristicTypes",
                "ChartsOfCharacteristicTypes",
                "CovDescriptionLength_100",
            ),
            ("ChartOfAccounts", "ChartsOfAccounts", "CovAccounts"),
            ("ChartOfAccounts", "ChartsOfAccounts", "CovTemplate"),
            (
                "ChartOfCalculationTypes",
                "ChartsOfCalculationTypes",
                "CovTemplate",
            ),
            (
                "ChartOfCalculationTypes",
                "ChartsOfCalculationTypes",
                "CovActionPeriodUse_true",
            ),
        ] {
            add(kind, folder, name, load(folder, name));
        }
    }
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace("</ChildObjects>", &(children + "</ChildObjects>"))
        .into_bytes();
}

fn staged(profile: BootstrapProfile, mode: Mode) -> BootstrapInput {
    member_source_input(
        profile,
        false,
        None,
        false,
        MemberSource {
            publication_gaps: Some(mode),
            ..Default::default()
        },
    )
}
fn cache(
    plan: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan,
    name: &str,
) -> Vec<u8> {
    inflate(
        &plan
            .params
            .iter()
            .find(|row| row.name == name)
            .unwrap()
            .bytes,
    )
    .unwrap()
}

#[test]
fn accumulation_presentations_match_native_complete_sections_and_raw_text() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let stage = staged(profile, Mode::RegisterPresentation);
        let result = plan(
            &stage,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let raw = cache(&result, rows::SYNONYMS);
        assert_eq!(
            format!("{:x}", Sha256::digest(&raw)),
            "e1d032c6b4f90748730009ec86a46f1f52e079e468ab987d73bf497d64916f4e"
        );
        let expected = Vec::from([
            "17af7d5b-d70f-5d41-b57b-9e0f4b0b05c4",
            "a6a64f89-f676-5f18-b48c-969f1f02c3c6",
            "c3deae26-e28b-5636-89dc-07cad440a279",
            "8e51ac96-db74-5dc0-a589-b32d60025d37",
        ]);
        let synonyms = Synonyms::parse(&raw).unwrap();
        for section in [1, 2, 7] {
            assert_eq!(
                synonyms.sections[section]
                    .entries
                    .iter()
                    .map(|e| e.0.as_str())
                    .collect::<Vec<_>>(),
                expected
            );
        }
        for section in [3, 4] {
            assert_eq!(
                synonyms.sections[section]
                    .entries
                    .iter()
                    .map(|e| e.0.as_str())
                    .collect::<Vec<_>>(),
                expected[..2]
            );
        }
        // The native text is CRCRLF for physical CRLF in the public source.
        assert!(
            String::from_utf8(raw)
                .unwrap()
                .contains("CovTemplate_Acc ListPresentation EN\r\r\nsecond line")
        );
    }
}

#[test]
fn colliding_mixed_presentations_and_chart_first_field_phases_match_native() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let stage = staged(profile, Mode::Collision);
        let result = plan(
            &stage,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let raw = cache(&result, rows::SYNONYMS);
        assert_eq!(
            format!("{:x}", Sha256::digest(&raw)),
            "228676873c20b0de5bef858f45c830e7389404d737afa246a2241586c8f9f817"
        );
        let synonyms = Synonyms::parse(&raw).unwrap();
        let expected = [7, 2, 3, 0, 4, 5, 1, 6]
            .into_iter()
            .map(collision_id)
            .collect::<Vec<_>>();
        for section in [1, 2, 7] {
            assert_eq!(
                synonyms.sections[section]
                    .entries
                    .iter()
                    .map(|e| e.0.clone())
                    .collect::<Vec<_>>(),
                expected
            );
        }
        // Absolute DBNames start is the native fresh counter 52. This is
        // deliberately not inferred from our own allocation implementation.
        for (index, kind, expected) in [
            (4, "Acc", 53),
            (5, "Chrc", 57),
            (3, "CKinds", 58),
            (7, "BPr", 59),
            (2, "CRg", 66),
            (0, "AccRg", 68),
            (6, "InfoRg", 75),
            (1, "AccumRg", 77),
        ] {
            assert_eq!(
                result.names.number_of(&collision_id(index), kind),
                Some(expected)
            );
        }
        for (index, expected) in [(0, 83), (1, 65), (2, 67)] {
            assert_eq!(
                result.names.number_of(&shared_id(index), "Fld"),
                Some(expected)
            );
        }
        assert_eq!(
            result
                .names
                .number_of("00000000-0000-0000-0000-000000000000", "Consts"),
            Some(85)
        );
        assert_eq!(result.names.max, 87);
        for (owner, table, field) in [(4, "Acc53", 67), (5, "Chrc57", 83), (3, "CKinds58", 65)] {
            let fields = result.schema.named(table).unwrap().fields().unwrap();
            assert!(
                fields.iter().any(|f| f.name == format!("Fld{field}")
                    && !f.nullable
                    && f.types.iter().any(|t| t.tag == "S")),
                "owner {owner}"
            );
        }
    }
}

#[test]
fn calculation_chart_first_shared_fields_precede_each_own_displacement_relation() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let stage = staged(profile, Mode::CalcDisplacement);
        let result = plan(
            &stage,
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let ids = descriptor_names(&stage, "ChartOfCalculationTypes");
        assert_eq!(ids.len(), 2);
        assert_eq!(result.names.number_of(&ids[0], "CKinds"), Some(53));
        assert_eq!(result.names.number_of(&ids[1], "CKinds"), Some(54));
        assert_eq!(result.names.number_of(&shared_id(0), "Fld"), Some(55));
        assert_eq!(result.names.number_of(&ids[0], "CKindsDN"), Some(56));
        assert_eq!(result.names.number_of(&shared_id(1), "Fld"), Some(57));
        assert_eq!(
            result
                .names
                .number_of("00000000-0000-0000-0000-000000000000", "Consts"),
            Some(60)
        );
        assert_eq!(result.names.max, 60);
        for (table, field) in [("CKinds53", "Fld55"), ("CKinds54", "Fld57")] {
            assert!(
                result
                    .schema
                    .named(table)
                    .unwrap()
                    .fields()
                    .unwrap()
                    .iter()
                    .any(|f| f.name == field && !f.nullable)
            );
        }
        assert_eq!(
            result.schema.position("CKinds53").unwrap() + 1,
            result.schema.position("CKindsDN56").unwrap()
        );
        assert_eq!(
            result.schema.position("CKindsDN56").unwrap() + 1,
            result.schema.position("CKinds54").unwrap()
        );
    }
}

#[test]
fn chart_coordinate_reservations_depend_on_owner_count_not_shared_fields() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let result = plan(
            &staged(profile, Mode::BareCharts),
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        assert_eq!(
            result
                .names
                .number_of("00000000-0000-0000-0000-000000000000", "Consts"),
            Some(62)
        );
        assert_eq!(result.names.max, 66);
        assert_eq!(
            result
                .names
                .entries
                .iter()
                .filter(|n| n.kind == "Fld")
                .count(),
            0
        );
    }
}

#[test]
fn calculation_chart_singleton_leading_types_have_native_reference_domain() {
    use ibcmd_restructure_engine::restructure::caches::xdto_types::XdtoModel;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let result = plan(
            &staged(profile, Mode::CalcSingleton),
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap();
        let xml = XdtoModel::parse(&cache(&result, rows::XDTO)).unwrap().xml;
        let row = xml
            .split("<objectType name=\"LeadingCalculationTypesRow.CovTemplate\">")
            .nth(1)
            .unwrap()
            .split("</objectType>")
            .next()
            .unwrap();
        assert!(row.contains(
            "name=\"CalculationType\" type=\"d4p1:ChartOfCalculationTypesRef.CovTemplate\""
        ));
        assert_eq!(
            result
                .names
                .number_of("00000000-0000-0000-0000-000000000000", "Consts"),
            Some(56)
        );
        assert_eq!(result.names.max, 56);
    }
}
