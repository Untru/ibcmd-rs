//! Strict control traversal uses declared edges, never the tolerant exporter's
//! search/skip loop. Every control class and embedded role is accounted for.
use super::fields;
use crate::{form_body, record_text::parse_1c_quoted_string};
use anyhow::{Context, Result, ensure};
use ibcmd_form_schema::{
    FormButtonCommonSchema, FormControlFramingSchema, FormControlKind, FormControlMemberKind,
    FormEmbeddedControlKind, FormFieldSchema, FormRootPrefixSchema,
};

#[derive(Clone, Copy)]
enum Expected<'a> {
    Class(&'a str),
    Embedded(FormEmbeddedControlKind),
}

pub(super) fn validate(
    root: &[&str],
    prefix: &FormRootPrefixSchema,
    source_controls: bool,
    navigators: &[&str],
) -> Result<()> {
    let mut pending = Vec::new();
    for pair in root[prefix.child_pairs()].chunks_exact(2) {
        let [class, record] = pair else {
            unreachable!("schema owns pair bounds")
        };
        pending.push((*record, Expected::Class(class)));
    }
    for record in &root[prefix.command_bars()] {
        pending.push((
            *record,
            Expected::Embedded(FormEmbeddedControlKind::AutoCommandBar),
        ));
    }
    for navigator in navigators {
        pending.push((
            *navigator,
            Expected::Embedded(FormEmbeddedControlKind::Navigator),
        ));
    }
    while let Some((record, expected)) = pending.pop() {
        let raw = fields(record).with_context(|| match expected {
            Expected::Class(_) => "declared control has invalid record framing".to_owned(),
            Expected::Embedded(role) => format!("embedded {role:?} has invalid record framing"),
        })?;
        ensure!(
            !raw.contains(&ibcmd_form_schema::FORM_ABSENT_MEMBER),
            "raw control contains an internal absent sentinel"
        );
        let raw_identity = fields(
            raw.get(FormControlFramingSchema::IDENTITY_SLOT)
                .context("control has no identity")?,
        )
        .context("raw control identity framing")?;
        let local_identity = raw_identity
            .get(FormControlFramingSchema::IDENTITY_NAMESPACE_SLOT)
            .copied();
        let is_local = source_controls
            && local_identity.is_some_and(|id| {
                !id.trim()
                    .eq_ignore_ascii_case(ibcmd_form_native::FORM_ITEM_NAMESPACE_UUID)
            });
        let revision = form_body::normalize_form_item_record_revision(&raw);
        let view = revision.as_deref().unwrap_or(&raw);
        let schema = if is_local {
            FormControlFramingSchema::from_source_layout(view, |slot| {
                classify(view.get(slot).copied())
            })
        } else {
            FormControlFramingSchema::from_raw_layout(view, |slot| {
                classify(view.get(slot).copied())
            })
        };
        let schema = schema.with_context(|| {
            format!("managed-form control has an unknown or incomplete record frame (revision {}, fields {})", view.first().copied().unwrap_or_default(),view.len())
        })?;
        let wrapper = view.first().context("control has no revision")?.trim();
        let conditional = schema.conditional_prefix_slot();
        if let Some(slot) = conditional {
            ensure!(
                form_body::form_command_interface_visibility_schema(view[slot]).is_some(),
                "control functional-options prefix is malformed"
            );
        }
        let without_prefix = conditional.map(|slot| {
            view.iter()
                .enumerate()
                .filter_map(|(i, v)| (i != slot).then_some(*v))
                .collect::<Vec<_>>()
        });
        let properties = without_prefix.as_deref().unwrap_or(view);
        let is_tooltip = matches!(
            expected,
            Expected::Embedded(FormEmbeddedControlKind::ExtendedTooltip)
        );
        let is_navigator = matches!(
            expected,
            Expected::Embedded(FormEmbeddedControlKind::Navigator)
        );
        ensure!(
            schema.is_navigator() == is_navigator,
            "navigator framing must match its declared root service role"
        );
        let kind = if is_navigator {
            FormControlKind::UsualGroup
        } else if is_tooltip {
            FormControlKind::ExtendedTooltip
        } else {
            FormControlKind::from_xml_tag(
                form_body::form_child_item_tag(wrapper, properties)
                    .context("unknown managed-form control type")?,
            )
            .context("unclassified managed-form control type")?
        };
        if let Some(members) = schema.group_localized_members() {
            for (slot, role) in members {
                ensure!(
                    form_body::parse_form_localized_strings_complete(view[slot]).is_some(),
                    "group {role:?} localized record is malformed"
                );
            }
        }
        let tag = kind.xml_tag();
        match expected {
            Expected::Class(class) => ensure!(
                if is_local {
                    local_identity.is_some_and(|id| {
                        uuid::Uuid::parse_str(id.trim()).is_ok_and(|id| !id.is_nil())
                            && id.trim().eq_ignore_ascii_case(class.trim())
                    })
                } else {
                    ibcmd_form_native::child_kind_uuid(schema.family())
                        .is_some_and(|known| known.eq_ignore_ascii_case(class.trim()))
                },
                "control record does not match its declared class"
            ),
            Expected::Embedded(role) => ensure!(
                kind.matches_embedded(role),
                "embedded control does not match its declared role"
            ),
        }
        let identity = fields(
            view.get(FormControlFramingSchema::IDENTITY_SLOT)
                .context("control has no identity")?,
        )
        .context("control identity framing")?;
        ensure!(
            (matches!(expected, Expected::Embedded(_))
                && FormControlFramingSchema::is_null_auxiliary_identity(&identity))
                || (identity.len() == FormControlFramingSchema::IDENTITY_ARITY
                    && identity
                        .get(FormControlFramingSchema::IDENTITY_ID_SLOT)
                        .is_some_and(|v| super::is_integer(v.trim()))
                    && identity
                        .get(FormControlFramingSchema::IDENTITY_NAMESPACE_SLOT)
                        .is_some_and(|v| if is_local {
                            uuid::Uuid::parse_str(v.trim()).is_ok_and(|id| !id.is_nil())
                        } else {
                            v.trim()
                                .eq_ignore_ascii_case(ibcmd_form_native::FORM_ITEM_NAMESPACE_UUID)
                        })),
            "control identity is malformed"
        );
        parse_1c_quoted_string(
            view.get(schema.name_slot())
                .context("control has no name")?,
        )
        .context("control name is malformed")?;
        if is_tooltip {
            let options = fields(
                properties
                    .get(ibcmd_form_schema::FormExtendedTooltipSchema::OPTIONS_SLOT)
                    .context("tooltip options absent")?,
            )
            .context("tooltip options framing")?;
            let title = fields(
                properties
                    .get(ibcmd_form_schema::FormExtendedTooltipSchema::TITLE_SLOT)
                    .context("tooltip title absent")?,
            )
            .context("tooltip title framing")?;
            let events = fields(
                options
                    .get(ibcmd_form_schema::FormExtendedTooltipSchema::EVENT_OPTION_SLOT)
                    .context("tooltip events absent")?,
            )
            .context("tooltip events framing")?;
            ensure!(
                ibcmd_form_schema::FormExtendedTooltipSchema::from_raw_layout(
                    wrapper,
                    properties.len(),
                    view.get(schema.discriminator_slot()).copied(),
                    &options,
                    &title,
                    &events
                )
                .is_some(),
                "tooltip record/options are unknown"
            );
        } else if schema.is_source() {
            if let Some(slot) = schema.options_slot() {
                let options = fields(view[slot]).context("source control options framing")?;
                ensure!(
                    FormControlFramingSchema::source_options_are_known(kind, &options),
                    "source control property-bag revision is unknown"
                );
            }
        } else if kind.is_standard_field() {
            let options = fields(
                view.get(schema.options_slot().context("field options are absent")?)
                    .context("field has no options")?,
            )
            .context("field options framing")?;
            let canonical = form_body::normalize_form_property_bag_revision(&options);
            let options = canonical.as_deref().unwrap_or(&options);
            ensure!(
                FormFieldSchema::from_raw_layout(
                    wrapper,
                    view.len(),
                    tag,
                    schema.offset(),
                    view.get(schema.discriminator_slot()).copied(),
                    options
                )
                .is_some(),
                "field options or record revision are unknown"
            );
        } else if kind == FormControlKind::GeographicalSchemaField {
            let options = fields(
                view.get(
                    schema
                        .options_slot()
                        .context("geographical field options absent")?,
                )
                .context("geographical field options absent")?,
            )?;
            // Modern roots reach this traversal through the classic view.
            // Its primitive converter removes the modern colour-kind tail
            // from the measured default bag. Compare that same schema-owned
            // bag in both representations, not two different property sets.
            let native_default = ibcmd_form_schema::GEOGRAPHICAL_SCHEMA_DEFAULT_OPTIONS;
            let classic_default =
                crate::layout_8_5_1::down_convert_primitives_8_5_1_text(native_default)?;
            ensure!(
                options == fields(native_default)? || options == fields(&classic_default)?,
                "geographical field options are not yet classified"
            );
        } else if kind == FormControlKind::Button {
            ensure!(
                FormButtonCommonSchema::from_raw_layout(wrapper, view.len(), tag, schema.offset())
                    .is_some(),
                "button record revision is unknown"
            );
        } else if kind.is_special_field() {
            ensure!(
                form_body::parse_form_special_field_layout(wrapper, properties).is_some(),
                "special field record revision is unknown"
            );
        } else if is_navigator {
            ensure!(
                schema.options_slot().is_none(),
                "root navigator has unknown options"
            );
        } else if !schema.is_source() && kind == FormControlKind::AutoCommandBar {
            ensure!(
                ibcmd_form_schema::FormRootAutoCommandBarSchema::from_raw_layout(
                    wrapper,
                    identity[FormControlFramingSchema::IDENTITY_ID_SLOT],
                    properties
                )
                .is_some(),
                "auto command bar options are unknown"
            );
        } else if !schema.is_source() && kind == FormControlKind::Table {
            ensure!(
                form_body::initial_table_properties(wrapper, tag, properties),
                "unrecognized native table properties"
            );
        } else if !schema.is_source() {
            let options = fields(
                view.get(
                    schema
                        .options_slot()
                        .context("control options are absent")?,
                )
                .context("control options are absent")?,
            )
            .context("control options framing")?;
            ensure!(
                FormControlFramingSchema::options_are_known(kind, &options),
                "control property-bag revision is unknown ({tag})"
            );
        }
        for pair in view[schema.child_pairs()].chunks_exact(2) {
            let [class, record] = pair else {
                unreachable!("schema owns pair bounds")
            };
            pending.push((*record, Expected::Class(class)));
        }
        for (slot, role) in schema.embedded_controls() {
            pending.push((view[*slot], Expected::Embedded(*role)));
        }
    }
    Ok(())
}

fn classify(value: Option<&str>) -> FormControlMemberKind {
    use FormControlMemberKind::*;
    let Some(value) = value else {
        return Other;
    };
    let value = value.trim();
    if value == ibcmd_form_schema::FORM_ABSENT_MEMBER {
        Absent
    } else if value.starts_with('{') && fields(value).is_ok() {
        Record
    } else if parse_1c_quoted_string(value).is_ok() {
        Quoted
    } else if value.parse::<f64>().is_ok_and(f64::is_finite) {
        Number
    } else {
        Other
    }
}
