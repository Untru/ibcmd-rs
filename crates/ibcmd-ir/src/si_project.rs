//! Schema-driven `.si` service-cache projection from [`IrObject`].
//!
//! Reads [`SiProjection`] annotations directly off [`ResolvedSchema`] so
//! `ibcmd-restructure-engine` does not duplicate per-field knowledge.

use anyhow::{Result, anyhow};
use ibcmd_format_schema::{ObjectKind, ProfileId, ResolvedSchema, SiProjection};

use crate::ir::{IrObject, IrValue, PictureIr, RefResolver};

/// Service-cache projection derived from one `Subsystem` [`IrObject`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubsystemSiProjection {
    /// `(flag0, flag1)` for `1a621f0f-5568-4183-bd9f-f6ef670e7090.si`.
    pub registry_flags: (u8, u8),
    /// Property ID + class UUID + Picture for `c4629235-4823-4320-b8b5-1d08f4c6d612.si`.
    pub help_picture: (&'static str, &'static str, PictureIr),
    /// Reversed content UUIDs for `c40aafd6-c889-4229-807a-851d0bc5bc97.si` list 1.
    pub content_uuids_reversed: Vec<String>,
    /// Whether this subsystem enters `c40aafd6` list 2 (`UseOneCommand=true`).
    pub use_one_command: bool,
    /// Localized explanation pairs for `facbfffe-feb2-4d30-8930-a557b185e5c4.si` section 7.
    pub explanation: Vec<(String, String)>,
}

/// Projects `Subsystem` `.si` service-cache inputs purely from `FieldSpec.si` metadata.
pub fn project_subsystem_si(
    object: &IrObject,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<SubsystemSiProjection> {
    let schema = ResolvedSchema::resolve(ObjectKind::Subsystem, profile);
    let mut flags = [0u8; 2];
    let mut help_picture = None;
    let mut content_uuids_reversed = Vec::new();
    let mut use_one_command = false;
    let mut explanation = Vec::new();

    for spec in &schema.fields {
        let Some(projection) = spec.si else {
            continue;
        };
        match projection {
            SiProjection::RegistryFlag { bit } => {
                let flag = object
                    .get(spec.id)
                    .and_then(IrValue::as_bool)
                    .unwrap_or(false);
                if let Some(slot) = flags.get_mut(bit as usize) {
                    *slot = u8::from(flag);
                }
            }
            SiProjection::HelpProperty { id, class_uuid } => {
                let pic = object
                    .get(spec.id)
                    .and_then(IrValue::as_picture)
                    .cloned()
                    .unwrap_or_default();
                help_picture = Some((id, class_uuid, pic));
            }
            SiProjection::SubsystemContentReversed => {
                if let Some(refs) = object.get(spec.id).and_then(IrValue::as_ref_list) {
                    content_uuids_reversed.reserve(refs.len());
                    for name in refs.iter().rev() {
                        let uuid = resolver
                            .uuid_of(name)
                            .ok_or_else(|| anyhow!("Subsystem Content ref `{name}` unresolved"))?;
                        content_uuids_reversed.push(uuid.to_owned());
                    }
                }
            }
            SiProjection::SubsystemUseOneCommand => {
                use_one_command = object
                    .get(spec.id)
                    .and_then(IrValue::as_bool)
                    .unwrap_or(false);
            }
            SiProjection::SynonymsExplanation => {
                if let Some(pairs) = object.get(spec.id).and_then(IrValue::as_localized) {
                    explanation = pairs.to_vec();
                }
            }
        }
    }

    let help_picture =
        help_picture.ok_or_else(|| anyhow!("Subsystem schema missing HelpProperty projection"))?;

    Ok(SubsystemSiProjection {
        registry_flags: (flags[0], flags[1]),
        help_picture,
        content_uuids_reversed,
        use_one_command,
        explanation,
    })
}
