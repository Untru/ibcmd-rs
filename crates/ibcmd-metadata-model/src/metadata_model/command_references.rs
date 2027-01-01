//! Check command UUID edges after building the complete name index and before
//! projecting any command for publication. The storage codec owns syntax.
use super::{brace::NIL_UUID, export::NameIndex};
use ibcmd_format_schema::{
    FieldId, command_group,
    common_command::{F_GROUP, F_PICTURE},
    common_picture,
    form_commands::COMMON_COMMAND_GROUPS,
    pictures::standard_picture_name,
};
use ibcmd_ir::command_storage::{PictureSourceIr, StoredCommandGroup, StoredPicture};
use std::fmt;

/// One command, tagged before parallel preparation with its original row position.
#[derive(Clone, Copy)]
pub struct CommandReferences<'a> {
    pub row: usize,
    pub owner: &'a str,
    pub group: &'a StoredCommandGroup,
    pub picture: &'a StoredPicture,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReferenceCode {
    MissingTarget,
    WrongKind,
}

/// Keep the stored spelling of the UUID even when lookup normalizes its case.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Diagnostic {
    pub row: usize,
    pub field: FieldId,
    pub owner: String,
    pub target: String,
    pub expected: &'static str,
    pub code: ReferenceCode,
}

#[derive(Debug, PartialEq, Eq)]
pub struct InvalidReferences(pub Vec<Diagnostic>);

impl fmt::Display for InvalidReferences {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, d) in self.0.iter().enumerate() {
            if i != 0 {
                writeln!(f)?;
            }
            write!(
                f,
                "row {} owner {} {}: {:?} {} (expected {})",
                d.row, d.owner, d.field.0, d.code, d.target, d.expected
            )?;
        }
        Ok(())
    }
}

impl std::error::Error for InvalidReferences {}

/// Validate the whole batch before emitting any output. Propagate the
/// aggregate with `?` or downcast the error to inspect individual diagnostics.
pub fn validate<'a>(
    index: &NameIndex,
    commands: impl IntoIterator<Item = CommandReferences<'a>>,
) -> anyhow::Result<()> {
    finish(
        commands
            .into_iter()
            .flat_map(|command| diagnostics(index, command))
            .collect(),
    )
}

pub(crate) fn diagnostics(index: &NameIndex, command: CommandReferences<'_>) -> Vec<Diagnostic> {
    let mut failures = Vec::new();

    let mut check = |field, target: &str, expected| {
        failures.extend(check_target(
            index,
            command.row,
            command.owner,
            field,
            target,
            expected,
        ));
    };
    if command.group.uuid() != NIL_UUID {
        check(F_GROUP, command.group.uuid(), command_group::KIND);
    }
    if let PictureSourceIr::Uuid(uuid) = command.picture.source() {
        check(F_PICTURE, uuid, common_picture::KIND);
    }
    failures
}

pub fn finish(mut failures: Vec<Diagnostic>) -> anyhow::Result<()> {
    if failures.is_empty() {
        return Ok(());
    }
    // Diagnostic's leading keys are source position and schema field ID.
    failures.sort_unstable();
    Err(InvalidReferences(failures).into())
}

/// Check one stored top-level reference against the completed name index.
pub fn check_target(
    index: &NameIndex,
    row: usize,
    owner: &str,
    field: FieldId,
    target: &str,
    expected: &'static str,
) -> Option<Diagnostic> {
    problem(index, field, target, expected).map(|code| Diagnostic {
        row,
        owner: owner.to_owned(),
        field,
        target: target.to_owned(),
        expected,
        code,
    })
}

fn problem(
    index: &NameIndex,
    field: FieldId,
    target: &str,
    expected: &str,
) -> Option<ReferenceCode> {
    let uuid = target.to_ascii_lowercase();
    let actual = if COMMON_COMMAND_GROUPS.iter().any(|(id, _)| *id == uuid) {
        command_group::KIND
    } else if standard_picture_name(&uuid).is_some() {
        common_picture::KIND
    } else if let Some(name) = index.name(&uuid) {
        // A child such as CommandGroup.X.Child.Y cannot satisfy a top-level edge.
        let Some((kind, object)) = name.split_once('.') else {
            return Some(ReferenceCode::WrongKind);
        };
        if object.is_empty() || object.contains('.') {
            return Some(ReferenceCode::WrongKind);
        }
        kind
    } else if index.type_name(&uuid).is_some() {
        return Some(ReferenceCode::WrongKind);
    } else if (matches!(
        expected,
        command_group::KIND | ibcmd_format_schema::common_module::KIND
    ) || field == F_PICTURE)
        && index.absent_object(&uuid) == Some(true)
    {
        return None;
    } else {
        return Some(ReferenceCode::MissingTarget);
    };
    (actual != expected).then_some(ReferenceCode::WrongKind)
}

#[cfg(test)]
mod tests;
