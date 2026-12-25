use super::*;
use crate::metadata_model::brace::parse_row;
use ibcmd_format_schema::pictures::STANDARD_PICTURES;
use rayon::prelude::*;

const GROUP: &str = "11111111-2222-4333-8444-5555555555aa";
const PICTURE: &str = "11111111-2222-4333-8444-5555555555bb";
const OWNER: &str = "4b8b246f-f1fb-511e-a4b6-f1271a08219a";

fn group(uuid: &str) -> StoredCommandGroup {
    StoredCommandGroup::decode(
        &parse_row(format!("{{1,{uuid}}}").as_bytes()).unwrap(),
        "Group",
    )
    .unwrap()
}

fn picture(uuid: &str) -> StoredPicture {
    let text = format!(r#"{{4,1,{{0,{uuid}}},"",-1,-1,1,0,""}}"#);
    StoredPicture::decode(&parse_row(text.as_bytes()).unwrap(), "Picture").unwrap()
}

#[test]
fn forward_references_and_system_values() {
    let g = group(&GROUP.to_ascii_uppercase());
    let p = picture(PICTURE);
    let command = CommandReferences {
        row: 2,
        owner: OWNER,
        group: &g,
        picture: &p,
    };
    let mut index = NameIndex::default();
    index.insert_name(GROUP, "CommandGroup.Tools");
    index.insert_name(PICTURE, "CommonPicture.Button");
    validate(&index, [command]).unwrap();

    let empty = NameIndex::default();
    for uuid in [NIL_UUID, COMMON_COMMAND_GROUPS[0].0] {
        validate(
            &empty,
            [CommandReferences {
                group: &group(uuid),
                picture: &picture(STANDARD_PICTURES[0].0),
                ..command
            }],
        )
        .unwrap();
    }
}

#[test]
fn errors_follow_source_order_and_preserve_storage() {
    let mut index = NameIndex::default();
    index.set_raw_unresolved_refs(true);
    index.insert_name(GROUP, "CommandGroup.Tools");
    index.insert_name(PICTURE, "CommonPicture.Button");
    let g = group(PICTURE);
    let p = picture(&GROUP.to_ascii_uppercase());
    let before = (g.encode(), p.encode());
    let swapped = CommandReferences {
        row: 9,
        owner: OWNER,
        group: &g,
        picture: &p,
    };
    let missing = group(OWNER);
    let valid_picture = picture(PICTURE);
    let early = CommandReferences {
        row: 3,
        owner: GROUP,
        group: &missing,
        picture: &valid_picture,
    };
    let run = |threads, batch: [CommandReferences; 2]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                let prepared: Vec<_> = batch.into_par_iter().collect();
                validate(&index, prepared)
                    .unwrap_err()
                    .downcast::<InvalidReferences>()
                    .unwrap()
            })
    };
    let errors = run(1, [swapped, early]);
    assert_eq!(errors, run(4, [early, swapped]));
    assert_eq!(
        errors.0,
        vec![
            Diagnostic {
                row: 3,
                field: F_GROUP,
                owner: GROUP.into(),
                target: OWNER.into(),
                expected: "CommandGroup",
                code: ReferenceCode::MissingTarget
            },
            Diagnostic {
                row: 9,
                field: F_GROUP,
                owner: OWNER.into(),
                target: PICTURE.into(),
                expected: "CommandGroup",
                code: ReferenceCode::WrongKind
            },
            Diagnostic {
                row: 9,
                field: F_PICTURE,
                owner: OWNER.into(),
                target: GROUP.to_ascii_uppercase(),
                expected: "CommonPicture",
                code: ReferenceCode::WrongKind
            },
        ]
    );
    assert_eq!(errors.to_string().lines().count(), 3);
    assert_eq!((g.encode(), p.encode()), before);
}

#[test]
fn validate_first_combined_command_before_projection() {
    use crate::metadata_model::{DescriptorContext, compile_descriptor};
    use ibcmd_format_schema::common_command as cmd;
    use std::{path::Path, sync::Arc};
    for (platform, version) in [("8.3.27.2214", "2.20"), ("8.5.1.1529", "2.21")] {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/1c-fixtures/coverage")
            .join(platform)
            .join("combined/native");
        let path = root
            .join(cmd::SOURCE_FOLDER)
            .join("CovGroup_ActionsPanelCreate.xml");
        let xml = Arc::new(std::fs::read(&path).unwrap());
        let context =
            DescriptorContext::with_files(&root, version, &[(path.clone(), xml.clone())]).unwrap();
        let bytes = compile_descriptor(cmd::KIND, &path, &xml, &context).unwrap();
        let row = parse_row(&bytes).unwrap();
        let fields = row.at(&[1, 1, 2]).unwrap().as_list().unwrap();
        let group = StoredCommandGroup::decode(&fields[cmd::DETAILS_GROUP_SLOT], "Group").unwrap();
        let picture = StoredPicture::decode(&fields[cmd::DETAILS_PICTURE_SLOT], "Picture").unwrap();
        assert_eq!(
            ibcmd_format_schema::form_commands::common_command_group_uuid("ActionsPanelCreate"),
            Some(group.uuid())
        );
        let index = NameIndex::from_config_index(&context.index);
        validate(
            &index,
            [CommandReferences {
                row: 0,
                owner: OWNER,
                group: &group,
                picture: &picture,
            }],
        )
        .unwrap();
    }
}

#[test]
fn system_targets_are_typed_and_children_are_not_top_level() {
    let mut index = NameIndex::default();
    index.insert_name(GROUP, "CommandGroup.Tools.Child.X");
    let g = group(STANDARD_PICTURES[0].0);
    let p = picture(COMMON_COMMAND_GROUPS[0].0);
    for value in [&g, &group(GROUP)] {
        let errors = validate(
            &index,
            [CommandReferences {
                row: 0,
                owner: OWNER,
                group: value,
                picture: &p,
            }],
        )
        .unwrap_err()
        .downcast::<InvalidReferences>()
        .unwrap();
        assert_eq!(errors.0.len(), 2);
        assert!(errors.0.iter().all(|d| d.code == ReferenceCode::WrongKind));
    }
}

#[test]
fn picture_requires_an_object_even_if_the_uuid_names_a_generated_type() {
    let g = group(NIL_UUID);
    let p = picture(PICTURE);
    let command = CommandReferences {
        row: 4,
        owner: OWNER,
        group: &g,
        picture: &p,
    };
    let mut index = NameIndex::default();
    for code in [ReferenceCode::MissingTarget, ReferenceCode::WrongKind] {
        let errors = validate(&index, [command])
            .unwrap_err()
            .downcast::<InvalidReferences>()
            .unwrap();
        assert_eq!(errors.0.len(), 1);
        assert_eq!(errors.0[0].field, F_PICTURE);
        assert_eq!(errors.0[0].code, code);
        index.insert_type(PICTURE, "CatalogRef.Products");
    }
}
