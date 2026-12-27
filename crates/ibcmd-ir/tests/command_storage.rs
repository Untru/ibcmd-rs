use std::io::{Cursor, Read};
use std::path::Path;

use base64::Engine;
use flate2::read::DeflateDecoder;
use ibcmd_format_schema::{
    ObjectKind, ProfileId, ResolvedSchema, SlotAccounting, ValueKind, command_group,
    common_command, form_commands, pictures,
};
use ibcmd_ir::command_storage::{PictureSourceIr, StoredCommandGroup, StoredPicture};
use ibcmd_restructure::brace::{Brace, NIL_UUID, parse_row, serialize_row};
use ibcmd_v8::reader::StreamingReader;

const UNKNOWN: &str = "11111111-2222-4333-8444-5555555555AA";

fn parse(value: &str) -> Brace {
    parse_row(value.as_bytes()).unwrap()
}

fn round_trip_picture(wire: &Brace) -> StoredPicture {
    let value = StoredPicture::decode(wire, "Picture").unwrap();
    let encoded = value.encode();
    assert_eq!(&encoded, wire);
    let read = parse_row(&serialize_row(&encoded)).unwrap();
    assert_eq!(StoredPicture::decode(&read, "Picture").unwrap(), value);
    value
}

fn round_trip_group(wire: &Brace) -> StoredCommandGroup {
    let value = StoredCommandGroup::decode(wire, "Group").unwrap();
    let encoded = value.encode();
    assert_eq!(&encoded, wire);
    let read = parse_row(&serialize_row(&encoded)).unwrap();
    assert_eq!(StoredCommandGroup::decode(&read, "Group").unwrap(), value);
    value
}

#[test]
fn picture_keeps_revision_and_source() {
    let v3 = round_trip_picture(&parse(r#"{3,1,{-13},"",3,4,1,0}"#));
    assert_eq!(v3.source(), &PictureSourceIr::Code(-13));
    assert_eq!(v3.pixel, (3, 4));
    assert!(v3.load_transparent);
    for (_, code) in pictures::PICTURE_CODES {
        let wire = parse(&format!(r#"{{4,1,{{{code}}},"",-1,-1,0,0,""}}"#));
        assert_eq!(
            round_trip_picture(&wire).source(),
            &PictureSourceIr::Code(*code)
        );
    }
    for flag in [0, 1] {
        let wire = parse(&format!(r#"{{4,{flag},{{0}},"",-1,-1,1,0,""}}"#));
        let stored = round_trip_picture(&wire);
        assert_eq!(stored.source(), &PictureSourceIr::Zero);
        assert_eq!(stored.present, flag == 1);
    }
    let literal = round_trip_picture(&parse(r#"{3,1,{0},"StdPicture.Print",-1,-1,0,0}"#));
    assert_eq!(
        literal.source(),
        &PictureSourceIr::Literal("StdPicture.Print".into())
    );
}

#[test]
fn preserve_uuid_before_link_validation() {
    for uuid in [UNKNOWN, pictures::STANDARD_PICTURES[0].0] {
        let wire = parse(&format!(r#"{{4,1,{{0,{uuid}}},"",-1,-1,1,0,""}}"#));
        let picture = round_trip_picture(&wire);
        assert_eq!(picture.source(), &PictureSourceIr::Uuid(uuid.to_owned()));
    }
    for uuid in [NIL_UUID, form_commands::COMMON_COMMAND_GROUPS[0].0, UNKNOWN] {
        let wire = parse(&format!("{{1,{uuid}}}"));
        assert_eq!(round_trip_group(&wire).uuid(), uuid);
    }
}

#[test]
fn renaming_a_target_changes_only_its_header() {
    use ibcmd_ir::MdObjectHeader;

    let mut target = MdObjectHeader::native(UNKNOWN, "First", vec![], "");
    let group = parse(&format!("{{1,{}}}", target.uuid));
    let picture = parse(&format!(r#"{{3,1,{{0,{}}},"",-1,-1,1,0}}"#, target.uuid));
    let group_value = StoredCommandGroup::decode(&group, "Group").unwrap();
    let picture_value = StoredPicture::decode(&picture, "Picture").unwrap();

    target.name = "Second".into();
    let renamed = MdObjectHeader::decode(&target.encode().unwrap()).unwrap();
    assert_eq!(renamed.name, "Second");
    assert_eq!(group_value.uuid(), renamed.uuid);
    assert_eq!(picture_value.source(), &PictureSourceIr::Uuid(renamed.uuid));
    assert_eq!(group_value.encode(), group);
    assert_eq!(picture_value.encode(), picture);
}

#[test]
fn malformed_sources_and_wrappers_are_structural_errors() {
    for text in [
        "{1}",
        "{2,00000000-0000-0000-0000-000000000000}",
        "{1,bad}",
        "{1,0,1}",
    ] {
        assert!(
            StoredCommandGroup::decode(&parse(text), "Group").is_err(),
            "{text}"
        );
    }
    for text in [
        "{}",
        r#"{4,1,{0},"",-1,-1,1,0}"#,
        r#"{3,1,{0},"",-1,-1,1,0,""}"#,
        r#"{3,1,{-013},"",-1,-1,1,0}"#,
        r#"{3,1,{0},"",+1,-1,1,0}"#,
        r#"{3,1,{-99999},"",-1,-1,1,0}"#,
        r#"{3,1,{-13},"conflict",-1,-1,1,0}"#,
        r#"{3,1,{0,bad},"",-1,-1,1,0}"#,
        r#"{3,1,{0,0,0},"",-1,-1,1,0}"#,
        r#"{3,2,{0},"",-1,-1,1,0}"#,
        r#"{4,1,{0},"",-1,-1,1,0,"unexpected"}"#,
    ] {
        assert!(
            StoredPicture::decode(&parse(text), "Picture").is_err(),
            "{text}"
        );
    }
}

/// Native XML identifies only the rows. No target index or projection is built.
#[test]
fn stored_fields_in_both_combined_archives() {
    for (platform, profile) in [
        ("8.3.27.2214", ProfileId::V8_3_27),
        ("8.5.1.1529", ProfileId::V8_5_1),
    ] {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/1c-fixtures/coverage")
            .join(platform)
            .join("combined");
        let text = std::fs::read_to_string(root.join("configuration.cf.b64")).unwrap();
        let data = base64::engine::general_purpose::STANDARD
            .decode(text.split_whitespace().collect::<String>())
            .unwrap();
        let mut reader = StreamingReader::open_default(Cursor::new(data)).unwrap();
        let (mut pictures, mut groups) = (0, 0);
        for (kind, folder) in [
            (ObjectKind::CommonCommand, common_command::SOURCE_FOLDER),
            (ObjectKind::CommandGroup, command_group::SOURCE_FOLDER),
        ] {
            let schema = ResolvedSchema::resolve_cached(kind, profile);
            for entry in std::fs::read_dir(root.join("native").join(folder)).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().and_then(|e| e.to_str()) != Some("xml") {
                    continue;
                }
                let xml = std::fs::read_to_string(path).unwrap();
                let uuid = xml
                    .split_once("uuid=\"")
                    .unwrap()
                    .1
                    .split('"')
                    .next()
                    .unwrap();
                let packed = reader.read_named_data(uuid).unwrap().unwrap();
                let mut row = Vec::new();
                DeflateDecoder::new(&packed[..])
                    .read_to_end(&mut row)
                    .unwrap();
                let row = parse_row(&row).unwrap();
                let fields = if kind == ObjectKind::CommonCommand {
                    row.at(&[1, 1, 2])
                } else {
                    row.at(&[1])
                }
                .unwrap()
                .as_list()
                .unwrap();
                assert_eq!(fields.len(), schema.revision.arity);
                for (slot, field) in schema.revision.slots.iter().zip(fields) {
                    let SlotAccounting::Field(id) = slot else {
                        continue;
                    };
                    match schema.field(*id).unwrap().value_kind {
                        ValueKind::Picture => {
                            round_trip_picture(field);
                            pictures += 1;
                        }
                        ValueKind::CommandGroup => {
                            round_trip_group(field);
                            groups += 1;
                        }
                        _ => {}
                    }
                }
            }
        }
        println!("{platform}: {pictures} pictures and {groups} groups");
        assert!(pictures > groups && groups > 0);
    }
}
