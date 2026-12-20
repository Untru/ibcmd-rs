//! Field decoders that require the completed name/type index. A pending
//! value belongs to the exact inline object and field which supplied it.
//! Neither UUID uniqueness nor a second walk of the source row is required.

use super::*;

/// Empty choices, absent links and undefined values are common in every
/// attribute. Validate them immediately with the normal field decoder, without
/// retaining a node or looking up a schema again after the index is complete.
pub(super) fn attribute_needs_index(kind: ValueKind, node: &Brace) -> bool {
    match kind {
        ValueKind::TypedValue => {
            !matches!(node.as_list(), Some([tag]) if tag.as_str() == Some("U"))
        }
        ValueKind::DesignTimeRef { .. } => node.as_atom() != Some(NIL_UUID),
        ValueKind::ChoiceParameterLinks | ValueKind::ChoiceParameters | ValueKind::LinkByType => {
            !matches!(node.as_list(), Some([_, count, ..]) if count.as_atom() == Some("0"))
        }
        _ => false,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct PendingField {
    source: Source,
    node: Brace,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Db(ProfileId),
    Attribute(ProfileId),
    Tuple(ProfileId),
    SectionAttributes,
}

impl Source {
    pub(crate) fn retain(self, node: &Brace) -> IrValue {
        IrValue::Pending(std::sync::Arc::new(PendingField {
            source: self,
            node: node.clone(),
        }))
    }
}

impl PendingField {
    fn resolve(
        &self,
        id: FieldId,
        object: &IrObject,
        owner: OwnerContext<'_>,
        resolver: &dyn RefResolver,
    ) -> Result<IrValue> {
        let field = |profile| {
            ResolvedSchema::resolve_cached(object.kind, profile)
                .field(id)
                .ok_or_else(|| anyhow!("missing FieldSpec {}", id.0))
        };
        match self.source {
            Source::Db(profile) => {
                let codes =
                    db_wire_spec(object.kind).map_or(&[][..], |spec| spec.standard_attributes);
                decode_db_field_value(&self.node, field(profile)?, profile, codes, owner, resolver)
            }
            Source::Tuple(profile) => crate::brace_codec::decode_field_value(
                &self.node,
                field(profile)?.value_kind,
                resolver,
                &format!("{:?}.{}", object.kind, id.0),
            ),
            Source::Attribute(profile) => {
                let Some(IrValue::TypePattern(pattern)) = object.get(F_TYPE) else {
                    bail!("missing attribute type for {}", id.0);
                };
                decode_attribute_field(&self.node, field(profile)?, owner, pattern, resolver)
            }
            Source::SectionAttributes => Ok(IrValue::StandardAttributes(
                decode_standard_attributes_brace(
                    &self.node,
                    &[("LineNumber", line_number_marker(owner.kind))],
                    owner,
                    resolver,
                )?,
            )),
        }
    }
}

/// Finish only the index-dependent slots. Use the same owner for a section
/// and its attributes as the direct database reader.
pub fn resolve_indexed_fields(object: &mut IrObject, resolver: &dyn RefResolver) -> Result<()> {
    let kind = object.kind.xml_name();
    let full_name = resolver
        .name_of(&object.uuid)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{kind}.{}", object.name()));
    let owner = OwnerContext {
        kind,
        full_name: &full_name,
    };
    resolve_object(object, owner, resolver)
}

fn resolve_object(
    object: &mut IrObject,
    owner: OwnerContext<'_>,
    resolver: &dyn RefResolver,
) -> Result<()> {
    let pending = object
        .fields
        .iter()
        .filter_map(|(&id, value)| match value {
            IrValue::Pending(field) => Some((id, field.clone())),
            _ => None,
        })
        .collect::<Vec<_>>();
    for (id, field) in pending {
        let value = field.resolve(id, object, owner, resolver)?;
        if id == F_TS_STANDARD_ATTRIBUTES
            && matches!(&value, IrValue::StandardAttributes(items) if items.is_empty())
        {
            object.fields.remove(&id);
        } else {
            object.set(id, value);
        }
    }
    for child in &mut object.children {
        resolve_object(child, owner, resolver)?;
    }
    for child in &mut object.owned_refs {
        child.short_name =
            owned_short_name(&child.xml_tag, &child.uuid, owner.full_name, resolver)?;
    }
    Ok(())
}
