//! Schema-driven `.si` projections for `CommonCommand` and `CommandGroup`.

use ibcmd_format_schema::command_group as cg;
use ibcmd_format_schema::common_command as cmd;
use ibcmd_format_schema::{ObjectKind, ProfileId, ResolvedSchema, SiProjection};
use ibcmd_ir::ir::{IrObject, IrValue, MapResolver, PictureIr};
use ibcmd_ir::si_project::{project_command_group_si, project_common_command_si};
use ibcmd_restructure::brace::{Brace, parse_row};

const U: &str = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
const GROUP: &str = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb";

fn localized(pairs: &[(&str, &str)]) -> IrValue {
    IrValue::Localized(
        pairs
            .iter()
            .map(|(lang, text)| ((*lang).to_owned(), (*text).to_owned()))
            .collect(),
    )
}

#[test]
fn command_and_group_fields_are_annotated_in_the_schema() {
    let command = ResolvedSchema::resolve_cached(ObjectKind::CommonCommand, ProfileId::V8_3_27);
    let group = ResolvedSchema::resolve_cached(ObjectKind::CommandGroup, ProfileId::V8_3_27);
    for (schema, field, expected) in [
        (&command, cmd::F_GROUP, SiProjection::CommandGroupReference),
        (
            &command,
            cmd::F_REPRESENTATION,
            SiProjection::Representation,
        ),
        (&command, cmd::F_TOOLTIP, SiProjection::ToolTip),
        (&command, cmd::F_PICTURE, SiProjection::Picture),
        (&command, cmd::F_SHORTCUT, SiProjection::Shortcut),
        (
            &command,
            cmd::F_PARAMETER_USE_MODE,
            SiProjection::ParameterUseMode,
        ),
        (&command, cmd::F_MODIFIES_DATA, SiProjection::ModifiesData),
        (
            &command,
            cmd::F_INCLUDE_HELP_IN_CONTENTS,
            SiProjection::IncludeHelpInContents,
        ),
        (
            &command,
            cmd::F_COMMAND_PARAMETER_TYPE,
            SiProjection::ParameterType,
        ),
        (&group, cg::F_REPRESENTATION, SiProjection::Representation),
        (&group, cg::F_TOOLTIP, SiProjection::ToolTip),
        (&group, cg::F_PICTURE, SiProjection::Picture),
        (&group, cg::F_CATEGORY, SiProjection::Category),
    ] {
        assert_eq!(schema.field(field).and_then(|spec| spec.si), Some(expected));
    }
}

#[test]
fn common_command_projection_reads_facts_through_schema_annotations() {
    let mut object = IrObject::new(ObjectKind::CommonCommand, U);
    let reference = "CommandGroup.Группа";
    object.set(cmd::F_GROUP, IrValue::Ref(reference.to_owned()));
    object.set(
        cmd::F_REPRESENTATION,
        IrValue::Enum(Some("PictureAndText".to_owned())),
    );
    object.set(
        cmd::F_TOOLTIP,
        localized(&[("ru", "Подсказка"), ("en", "Hint")]),
    );
    object.set(
        cmd::F_PICTURE,
        IrValue::Picture(PictureIr::Ref {
            reference: "StdPicture.Print".to_owned(),
            load_transparent: true,
            pixel: Some((3, 4)),
        }),
    );
    object.set(cmd::F_SHORTCUT, IrValue::Str("Ctrl+Shift+P".to_owned()));
    object.set(
        cmd::F_PARAMETER_USE_MODE,
        IrValue::Enum(Some("Multiple".to_owned())),
    );
    object.set(cmd::F_MODIFIES_DATA, IrValue::Bool(true));
    object.set(cmd::F_INCLUDE_HELP_IN_CONTENTS, IrValue::Bool(true));
    let pattern = r#"{"Pattern",{"S",10,0}}"#;
    object.set(
        cmd::F_COMMAND_PARAMETER_TYPE,
        IrValue::TypePattern(parse_row(pattern.as_bytes()).unwrap()),
    );

    let mut resolver = MapResolver::default();
    resolver.insert(reference, GROUP);
    let projected =
        project_common_command_si(&object, ProfileId::V8_3_27, &resolver).expect("project");

    assert_eq!(projected.group, GROUP);
    assert_eq!(projected.representation, 2);
    assert_eq!(projected.parameter_use_mode, 1);
    assert_eq!(
        projected.tooltip,
        vec![
            ("ru".to_owned(), "Подсказка".to_owned()),
            ("en".to_owned(), "Hint".to_owned())
        ]
    );
    assert_eq!(
        projected.picture,
        PictureIr::Ref {
            reference: "StdPicture.Print".to_owned(),
            load_transparent: true,
            pixel: Some((3, 4)),
        }
    );
    assert_ne!(
        projected.shortcut,
        Brace::List(vec![Brace::num(0), Brace::num(0), Brace::num(0)])
    );
    assert_eq!(
        projected.parameter_type,
        parse_row(pattern.as_bytes()).unwrap()
    );
    assert!(projected.modifies_data);
    assert!(projected.include_help_in_contents);
}

#[test]
fn common_command_projection_accepts_builtin_and_explicit_group_references() {
    let mut builtin = IrObject::new(ObjectKind::CommonCommand, U);
    builtin.set(
        cmd::F_GROUP,
        IrValue::Ref("FormCommandBarImportant".to_owned()),
    );
    builtin.set(
        cmd::F_REPRESENTATION,
        IrValue::Enum(Some("Text".to_owned())),
    );
    builtin.set(
        cmd::F_PARAMETER_USE_MODE,
        IrValue::Enum(Some("Single".to_owned())),
    );
    let projected =
        project_common_command_si(&builtin, ProfileId::V8_3_27, &MapResolver::default())
            .expect("builtin group");
    assert_eq!(
        projected.group,
        ibcmd_format_schema::form_commands::common_command_group_uuid("FormCommandBarImportant")
            .unwrap()
    );
    assert_eq!(projected.tooltip, Vec::new());
    assert_eq!(projected.picture, PictureIr::Empty);
    assert_eq!(projected.shortcut, parse_row(b"{0,0,0}").unwrap());
    assert_eq!(
        projected.parameter_type,
        Brace::List(vec![Brace::str("Pattern")])
    );

    let explicit = format!("{}{GROUP}", cmd::EXPLICIT_UUID_REFERENCE_PREFIX);
    let mut explicit_object = builtin.clone();
    explicit_object.set(cmd::F_GROUP, IrValue::Ref(explicit));
    assert_eq!(
        project_common_command_si(
            &explicit_object,
            ProfileId::V8_3_27,
            &MapResolver::default(),
        )
        .unwrap()
        .group,
        GROUP
    );
}

#[test]
fn command_group_projection_reads_category_picture_and_tooltip() {
    let mut object = IrObject::new(ObjectKind::CommandGroup, U);
    object.set(cg::F_REPRESENTATION, IrValue::Enum(Some("Auto".to_owned())));
    object.set(
        cg::F_CATEGORY,
        IrValue::Enum(Some("ActionsPanel".to_owned())),
    );
    object.set(cg::F_TOOLTIP, localized(&[("ru", "Группа")]));
    object.set(
        cg::F_PICTURE,
        IrValue::Picture(PictureIr::Ref {
            reference: "StdPicture.InformationRegister".to_owned(),
            load_transparent: true,
            pixel: None,
        }),
    );
    let projected = project_command_group_si(&object, ProfileId::V8_5_1, &MapResolver::default())
        .expect("project");
    assert_eq!(projected.category, 4);
    assert_eq!(projected.representation, 3);
    assert_eq!(
        projected.tooltip,
        vec![("ru".to_owned(), "Группа".to_owned())]
    );
    assert_eq!(
        projected.picture,
        PictureIr::Ref {
            reference: "StdPicture.InformationRegister".to_owned(),
            load_transparent: true,
            pixel: None,
        }
    );
}

#[test]
fn common_command_si_rejects_nil_in_both_representations() {
    use ibcmd_ir::command_storage::StoredCommandGroup;
    use ibcmd_restructure::brace::NIL_UUID;

    let mut command = IrObject::new(ObjectKind::CommonCommand, U);
    command.set(cmd::F_REPRESENTATION, IrValue::Enum(Some("Text".into())));
    command.set(
        cmd::F_PARAMETER_USE_MODE,
        IrValue::Enum(Some("Single".into())),
    );
    let stored = |id| {
        let wire = parse_row(format!("{{1,{id}}}").as_bytes()).unwrap();
        IrValue::StoredCommandGroup(StoredCommandGroup::decode(&wire, "Group").unwrap())
    };
    let resolver = MapResolver::default();
    for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
        command.set(cmd::F_GROUP, stored(GROUP));
        assert_eq!(
            project_common_command_si(&command, profile, &resolver)
                .unwrap()
                .group,
            GROUP
        );
        for value in [
            IrValue::Ref(String::new()),
            stored(NIL_UUID),
            IrValue::Ref(format!("{}{NIL_UUID}", cmd::EXPLICIT_UUID_REFERENCE_PREFIX)),
        ] {
            command.set(cmd::F_GROUP, value);
            let error = project_common_command_si(&command, profile, &resolver).unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("common command group is missing")
            );
        }
    }
}
