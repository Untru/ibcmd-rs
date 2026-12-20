//! Portable export acceptance for absent native standard-attribute collections.
//! All records are authored from the declared layout, without a foreign CF.

use flate2::{Compression, write::DeflateEncoder};
use ibcmd_rs::{cli::InfobaseConfigSourceVersion, mssql_dump::export_packed_entries_to_source};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

fn uuid(seed: usize) -> String {
    format!("00000000-0000-4000-8000-{seed:012x}")
}

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "ibcmd-standard-presence-{}-{nonce}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn packed(text: &str) -> Vec<u8> {
    let mut writer = DeflateEncoder::new(Vec::new(), Compression::default());
    writer.write_all(text.as_bytes()).unwrap();
    writer.finish().unwrap()
}

fn task() -> String {
    task_with_standard_attributes("{0}")
}

fn task_with_standard_attributes(standard_attributes: &str) -> String {
    let nil = "00000000-0000-0000-0000-000000000000";
    let mut fields = vec!["0".to_owned(); 52];
    fields[0] = "33".into();
    fields[1] = format!(
        "{{3,{{1,0,{}}},\"PresenceTask\",{{0}},\"\",0,0,{nil},0}}",
        uuid(100)
    );
    fields[2] = "1".into();
    for (offset, field) in fields[3..13].iter_mut().enumerate() {
        *field = uuid(110 + offset);
    }
    for slot in [13, 14, 15, 16, 17, 25, 26, 29, 35, 36, 37] {
        fields[slot] = nil.into();
    }
    fields[18] = "1".into();
    fields[19] = "9".into();
    fields[20] = "1".into();
    fields[21] = "1".into();
    fields[22] = "100".into();
    fields[23] = "1".into();
    fields[27] = "1".into();
    fields[28] = "{1,{0,0}}".into();
    fields[30] = "{0,0}".into();
    fields[34] = standard_attributes.into();
    for field in &mut fields[38..43] {
        *field = "{0}".into();
    }
    fields[44] = "{0,{0}}".into();
    fields[45] = "1".into();
    fields[46] = "{1,{0,0}}".into();
    fields[47] = "{1,2,0}".into();
    let collections = ibcmd_restructure::descriptor::layout("Task")
        .unwrap()
        .collections
        .iter()
        .map(|(class, _)| format!("{{{class},0}}"))
        .collect::<Vec<_>>()
        .join(",");
    format!("{{1,{{{}}},6,{collections}}}", fields.join(","))
}

fn accounting(collection: &str) -> String {
    let nil = "00000000-0000-0000-0000-000000000000";
    let types = (210..224).map(uuid).collect::<Vec<_>>().join(",");
    let collections = [
        "35b63b9d-0adf-4625-a047-10ae874c19a3",
        "63405499-7491-4ce3-ac72-43433cbe4112",
        "7162da60-f7fe-4d78-ad5d-e31700f9af18",
        "9d28ee33-9c7e-4a1b-8f13-50aa9b36607b",
        "d3b5d6eb-4ea2-4610-a3e2-624d4e815934",
        "3daea016-69b7-4ed4-9453-127911372fe6",
    ]
    .map(|class| format!("{{{class},0}}"))
    .join(",");
    format!(
        "{{1,{{21,{types},{{0,{{3,{{1,0,{}}},\"Ledger\",{{0}},\"\",0,0,{nil},0}}}},1,1,{nil},{nil},0,0,0,1,{collection},{nil},{{0}},{{0}},{{0}},0}},6,{collections}}}",
        uuid(200)
    )
}

fn export(collection: &str, profile: InfobaseConfigSourceVersion) -> (Scratch, String, String) {
    let scratch = Scratch::new();
    let report = export_packed_entries_to_source(
        "platform-8.3.27.1989",
        vec![
            (uuid(100), packed(&task())),
            (uuid(200), packed(&accounting(collection))),
        ],
        &scratch.0,
        true,
        profile,
        None,
    )
    .expect("both complete cleanroom metadata records must export");
    let report = serde_json::to_value(report).unwrap();
    assert_eq!(report["storage"]["failed"], 0, "{report}");
    assert_eq!(report["storage"]["opaque"], 0, "{report}");
    let task = fs::read_to_string(scratch.0.join("Tasks/PresenceTask.xml")).unwrap();
    let register = fs::read_to_string(scratch.0.join("AccountingRegisters/Ledger.xml")).unwrap();
    (scratch, task, register)
}

#[test]
fn cf_export_preserves_absent_task_and_accounting_standard_attributes_both_profiles() {
    for profile in [
        InfobaseConfigSourceVersion::V2_20,
        InfobaseConfigSourceVersion::V2_21,
    ] {
        let (_scratch, task, register) = export("{0}", profile);
        for xml in [&task, &register] {
            assert!(!xml.contains("<StandardAttributes>"), "{xml}");
            assert!(!xml.contains("<xr:StandardAttribute "), "{xml}");
        }
        assert!(task.contains("<NumberLength>9</NumberLength>"));
        assert!(register.contains("<Name>Ledger</Name>"));
    }
}

#[test]
fn empty_accounting_defaults_require_the_measured_record_shape() {
    use ibcmd_metadata_model::metadata_model::{
        export::{ExportContext, NameIndex, export_descriptor},
        objects::parts::Compat,
    };
    let context = ExportContext {
        names: NameIndex::default(),
        version: "2.20".to_owned(),
        compat: Compat(8, 3, 27),
    };
    let export = |row: &str| export_descriptor("AccountingRegister", row.as_bytes(), &context);
    let empty = accounting("{1,{1,0}}");
    assert!(export(&empty).unwrap().contains("<StandardAttributes>"));
    let adjustment = empty
        .replacen("{21,", "{22,22,", 1)
        .replacen(",0},6,", ",1},6,", 1);
    let absent = adjustment.replacen(",{1,{1,0}},", ",{0},", 1);
    assert!(
        export(&absent)
            .unwrap()
            .contains("<PeriodAdjustmentLength>1</PeriodAdjustmentLength>")
    );
    assert!(export(&adjustment).is_err());
    assert!(export(&accounting("{1,{1,0,{99}}}")).is_err());
    for count in ["00", "+0", "-0"] {
        let envelope = format!("{{1,{{1,{count}}}}}");
        for original in [&empty, &adjustment] {
            let invalid = original.replacen("{1,{1,0}}", &envelope, 1);
            assert_ne!(&invalid, original);
            assert!(export(&invalid).is_err(), "{count}");
        }
    }
    let correspondence = empty.replacen(",0,0,0,1,{1,{1,0}}", ",1,0,0,1,{1,{1,0}}", 1);
    assert_ne!(empty, correspondence);
    assert!(export(&correspondence).is_err());
}

#[test]
fn cf_export_does_not_conflate_present_empty_accounting_collection_with_absence() {
    for profile in [
        InfobaseConfigSourceVersion::V2_20,
        InfobaseConfigSourceVersion::V2_21,
    ] {
        let (_scratch, task, register) = export("{1,{1,0}}", profile);
        assert!(!task.contains("<StandardAttributes>"));
        assert_eq!(register.matches("<StandardAttributes>").count(), 1);
        assert_eq!(register.matches("<xr:StandardAttribute name=").count(), 11);
        assert!(register.contains("name=\"Account\""));
        assert!(!register.contains("name=\"RecordType\""));
        assert_eq!(
            register
                .matches(
                    "<xr:DataPath>AccountingRegister.Ledger.StandardAttribute.Account</xr:DataPath>"
                )
                .count(),
            3
        );
        for index in 1..=3 {
            assert!(register.contains(&format!("<xr:LinkItem>{index}</xr:LinkItem>")));
        }
    }
}

const LEGACY_MISSING_HISTORY_BAG: &str = r####"{12,23,1183c14f-f814-49c6-9233-a3c26b3f64cf,
{"#",9ad557b1-249e-48dc-824b-3e149ecf10a6,
{3,0,0}
},2723eb98-b4c1-498a-a6f3-70444757902f,
{"#",98ea8e5a-b586-442b-b944-6e3447734aa7,0},2bbba66b-fabf-4863-8ba3-54b3c64c896e,
{"B",0},2c8143d5-4248-4c43-8bfb-307c0be2e415,
{"B",0},33c74a4d-561f-4bc0-9eaa-8d21c893c0a9,
{"#",ad3615c5-aae6-4725-89be-91827523abd9,
{ad3615c5-aae6-4725-89be-91827523abd9,0}
},3eaf5a8b-06d6-47b0-ac7d-a9698247f499,
{"U"},4690ff70-e3fa-4914-9127-6a9acc5fc949,
{"#",87024738-fc2a-4436-ada1-df79d395c424,
{0}
},4de03908-56f4-4396-a61e-17253afca9ac,
{"B",0},580c29e2-8af4-4258-882a-7cf8073e61c8,
{"#",87024738-fc2a-4436-ada1-df79d395c424,
{0}
},6c4f7074-e7d4-48eb-b31b-132873666262,
{"#",157fa490-4ce9-11d4-9415-008048da11f9,
{1,00000000-0000-0000-0000-000000000000}
},6e3a1131-37a3-4da5-8895-572d9d0c9db6,
{"#",ace3fd07-11b2-477e-ab7f-36f0ea37c8dd,
{ace3fd07-11b2-477e-ab7f-36f0ea37c8dd,2}
},7ba608f2-e654-42a3-8885-334fe88ca910,
{"#",12ca4003-ac70-450e-b897-37faf86bd313,0},88149a78-9448-4767-867b-0e650d165d2e,
{"#",87024738-fc2a-4436-ada1-df79d395c424,
{0}
},90ae4b5d-e0fd-49ef-a008-d67c1e75038c,
{"B",0},b02800e9-a8d1-42ab-9a12-f673e92be968,
{"B",0},c65a541f-0b91-4f33-bc88-fbaaa57f9992,
{"U"},cf4abea3-37b2-11d4-940f-008048da11f9,
{"#",87024738-fc2a-4436-ada1-df79d395c424,
{0}
},cf4abea4-37b2-11d4-940f-008048da11f9,
{"S",""},d4232326-022b-421e-b6d3-88e418f74327,
{"#",3b8e6bdd-d648-49d5-af2f-d46d84f87dd5,
{3b8e6bdd-d648-49d5-af2f-d46d84f87dd5,1}
},e3da683b-c54a-457a-a243-b9b4f9bf76dd,
{"#",b76a58b9-2a56-4e46-bb31-8e04ad9f31ae,
{5004,0}
},e6b3f5f3-bdf3-4ad0-bc60-7323b3feb208,
{"U"},f49e4ced-4033-4e6c-8755-9fbaaccd6078,
{"S",""},fcf503b8-1c06-454a-970c-06413e64aee5,
{"#",f2eaae14-91a7-47b9-9d69-097877f41580,
{0,0}
}
}"####;
const MODERN_STANDARD_ATTRIBUTE_BAG: &str = r####"{13,24,1183c14f-f814-49c6-9233-a3c26b3f64cf,
{"#",9ad557b1-249e-48dc-824b-3e149ecf10a6,
{3,0,0}
},2723eb98-b4c1-498a-a6f3-70444757902f,
{"#",98ea8e5a-b586-442b-b944-6e3447734aa7,0},2bbba66b-fabf-4863-8ba3-54b3c64c896e,
{"B",0},2c8143d5-4248-4c43-8bfb-307c0be2e415,
{"B",0},33c74a4d-561f-4bc0-9eaa-8d21c893c0a9,
{"#",ad3615c5-aae6-4725-89be-91827523abd9,
{ad3615c5-aae6-4725-89be-91827523abd9,0}
},3eaf5a8b-06d6-47b0-ac7d-a9698247f499,
{"U"},4690ff70-e3fa-4914-9127-6a9acc5fc949,
{"#",87024738-fc2a-4436-ada1-df79d395c424,
{0}
},4de03908-56f4-4396-a61e-17253afca9ac,
{"B",0},580c29e2-8af4-4258-882a-7cf8073e61c8,
{"#",87024738-fc2a-4436-ada1-df79d395c424,
{0}
},6c4f7074-e7d4-48eb-b31b-132873666262,
{"#",157fa490-4ce9-11d4-9415-008048da11f9,
{1,00000000-0000-0000-0000-000000000000}
},6e3a1131-37a3-4da5-8895-572d9d0c9db6,
{"#",ace3fd07-11b2-477e-ab7f-36f0ea37c8dd,
{ace3fd07-11b2-477e-ab7f-36f0ea37c8dd,2}
},7ba608f2-e654-42a3-8885-334fe88ca910,
{"#",12ca4003-ac70-450e-b897-37faf86bd313,0},88149a78-9448-4767-867b-0e650d165d2e,
{"#",87024738-fc2a-4436-ada1-df79d395c424,
{0}
},90ae4b5d-e0fd-49ef-a008-d67c1e75038c,
{"B",0},9288a8ed-b259-46d0-a8e3-70d87956ff2d,
{"#",d46ea122-3201-4e5e-bed4-e669c6e463c8,
{d46ea122-3201-4e5e-bed4-e669c6e463c8,0}
},b02800e9-a8d1-42ab-9a12-f673e92be968,
{"B",0},c65a541f-0b91-4f33-bc88-fbaaa57f9992,
{"U"},cf4abea3-37b2-11d4-940f-008048da11f9,
{"#",87024738-fc2a-4436-ada1-df79d395c424,
{0}
},cf4abea4-37b2-11d4-940f-008048da11f9,
{"S",""},d4232326-022b-421e-b6d3-88e418f74327,
{"#",3b8e6bdd-d648-49d5-af2f-d46d84f87dd5,
{3b8e6bdd-d648-49d5-af2f-d46d84f87dd5,1}
},e3da683b-c54a-457a-a243-b9b4f9bf76dd,
{"#",b76a58b9-2a56-4e46-bb31-8e04ad9f31ae,
{5004,0}
},e6b3f5f3-bdf3-4ad0-bc60-7323b3feb208,
{"U"},f49e4ced-4033-4e6c-8755-9fbaaccd6078,
{"S",""},fcf503b8-1c06-454a-970c-06413e64aee5,
{"#",f2eaae14-91a7-47b9-9d69-097877f41580,
{0,0}
}
}"####;

fn task_with_standard_attribute_bag(bag: &str) -> String {
    task_with_standard_attributes(&format!(
        "{{1,{{1,1,{{-5}},510405d3-2a0c-4fea-960a-7fee59b32f9b,{bag}}}}}"
    ))
}

#[test]
fn cf_export_emits_descriptor_and_supported_disposition_for_legacy_bag() {
    for profile in [
        InfobaseConfigSourceVersion::V2_20,
        InfobaseConfigSourceVersion::V2_21,
    ] {
        for (label, bag) in [
            ("legacy", LEGACY_MISSING_HISTORY_BAG),
            ("modern", MODERN_STANDARD_ATTRIBUTE_BAG),
        ] {
            let scratch = Scratch::new();
            let object = uuid(100);
            let report = export_packed_entries_to_source(
                "platform-8.3.27.1989",
                vec![(
                    object.clone(),
                    packed(&task_with_standard_attribute_bag(bag)),
                )],
                &scratch.0,
                true,
                profile,
                None,
            )
            .unwrap_or_else(|error| panic!("{label}/{profile:?}: {error}"));
            let report = serde_json::to_value(report).unwrap();
            assert_eq!(report["storage"]["failed"], 0, "{label}: {report}");
            assert_eq!(report["storage"]["opaque"], 0, "{label}: {report}");
            let entry = report["storage"]["entries"]
                .as_array()
                .unwrap()
                .iter()
                .find(|entry| entry["logical_name"] == object.as_str())
                .unwrap_or_else(|| panic!("{label}: entry missing: {report}"));
            assert_eq!(entry["disposition"], "supported", "{label}: {entry}");
            assert!(
                entry["outputs"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|output| output == "Tasks/PresenceTask.xml"),
                "{label}: {entry}"
            );
            let xml = fs::read_to_string(scratch.0.join("Tasks/PresenceTask.xml")).unwrap();
            assert!(xml.contains("<StandardAttributes>"), "{label}: {xml}");
            assert!(
                xml.contains("<xr:StandardAttribute name=\"Ref\">"),
                "{label}: {xml}"
            );
            assert!(
                xml.contains("<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>"),
                "{label}: {xml}"
            );
            if label == "legacy" {
                assert!(
                    xml.contains("<xr:DataHistory>Use</xr:DataHistory>"),
                    "{xml}"
                );
            } else {
                assert!(
                    xml.contains("<xr:DataHistory>DontUse</xr:DataHistory>"),
                    "{xml}"
                );
            }
        }
    }
}
