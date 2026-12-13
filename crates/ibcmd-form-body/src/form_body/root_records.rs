//! Initial root records use complete typed grammars; braced framing alone
//! cannot authorize publication. The exporter keeps its tolerant readers.
use super::{parse_form_localized_strings_complete, parse_form_table_counted_uuid_list};
use crate::strict::fields;
use anyhow::{Context, Result, ensure};
use ibcmd_form_schema::{
    FormEventCollectionSchema, FormRootMobileDeviceCommandBarContentSchema, FormRootPrefixSchema,
    FormRootPropertyBagSchema, FormRootPropertyKind, FormRootTrailerRecords, FormRootTrailerRole,
    FormRootVariant,
};

pub(crate) fn validate_required_root_records<'a>(
    root: &[&'a str],
    prefix: &FormRootPrefixSchema,
    source: bool,
) -> Result<Vec<&'a str>> {
    let title = root[FormRootPrefixSchema::TITLE_SLOT];
    let title_fields = fields(title)?;
    ensure!(
        if source && FormRootVariant::source_empty_title(&title_fields) {
            true
        } else {
            parse_form_localized_strings_complete(title).is_some()
        },
        "form root title has an unknown localized-string layout"
    );
    let events = fields(root[prefix.events_slot()])?;
    let schema = FormEventCollectionSchema::root(&events, crate::CALL_TYPES.len(), source);
    ensure!(
        schema.is_some(),
        "form root events have an incomplete or unknown collection grammar"
    );
    let schema = schema.unwrap();
    for slot in schema.event_slots() {
        ensure!(
            uuid::Uuid::parse_str(events[slot].trim()).is_ok_and(|id| !id.is_nil()),
            "form root event identity is malformed"
        );
    }
    for binding in schema.bindings() {
        crate::record_text::parse_1c_quoted_string(events[binding.handler])?;
    }
    let commands = root[prefix.command_set_slot()];
    fields(commands)?;
    ensure!(
        parse_form_table_counted_uuid_list(commands).is_some(),
        "form root command set has an invalid count or identity"
    );
    let bag = FormRootPropertyBagSchema::from_raw_layout(
        root.get(FormRootPropertyBagSchema::COUNT_SLOT).copied(),
        root.len(),
    )
    .context("required root property bag is malformed")?;
    let mut keys = std::collections::BTreeSet::new();
    for entry in 0..bag.entry_count() {
        let key = root[bag.key_slot(entry)].trim();
        ensure!(keys.insert(key), "duplicate root property key");
        let kind = FormRootPropertyKind::from_key(key);
        ensure!(kind.is_some(), "unknown root property key");
        validate_property(kind.unwrap(), root[bag.value_slot(entry)])?;
    }
    if bag.entry_count() == FormRootPropertyBagSchema::SETTINGS_COMPOSER_KEYS.len()
        && FormRootPropertyBagSchema::SETTINGS_COMPOSER_KEYS
            .iter()
            .all(|key| keys.contains(key))
    {
        for (key, default) in FormRootPropertyBagSchema::SETTINGS_COMPOSER_STORED_DEFAULTS {
            let entry = (0..bag.entry_count())
                .find(|&i| root[bag.key_slot(i)].trim() == key)
                .context("missing settings composer key")?;
            let actual = fields(root[bag.value_slot(entry)])?;
            ensure!(
                actual.iter().map(|s| s.trim()).eq(fields(default)?),
                "settings composer storage default differs"
            );
        }
    }
    let trailer = &root[prefix.trailer_start()..];
    let schema = FormRootTrailerRecords::from_raw_layout(root.first().copied(), trailer)
        .context("required root trailer records are malformed")?;
    for (slot, role) in schema.members() {
        let value = trailer[*slot];
        match role {
            FormRootTrailerRole::Quoted => {
                crate::record_text::parse_1c_quoted_string(value)?;
            }
            FormRootTrailerRole::Number => ensure!(
                FormRootVariant::number_is_valid(value.trim()),
                "root trailer scalar is malformed"
            ),
            FormRootTrailerRole::Navigator => {
                fields(value)?;
            }
            FormRootTrailerRole::MobileContent => {
                validate_mobile(root.first().copied(), trailer, value)?
            }
        }
    }
    Ok(trailer[schema.navigators()].to_vec())
}

fn validate_property(kind: FormRootPropertyKind, value: &str) -> Result<()> {
    use FormRootPropertyKind::*;
    let tuple = fields(value)?;
    let typed = FormRootVariant::from_fields(&tuple);
    ensure!(
        typed.is_some(),
        "root property has an unknown serialized variant"
    );
    let typed = typed.unwrap();
    let valid = match kind {
        Boolean => matches!(typed, FormRootVariant::Boolean(_)),
        Undefined => typed == FormRootVariant::Undefined,
        ItemReference => matches!(typed,FormRootVariant::Number(id) if id.parse::<u64>().is_ok()),
        SerializedString => {
            matches!(typed,FormRootVariant::String(text) if crate::record_text::parse_1c_quoted_string(text).is_ok())
        }
        FoldersAndItems => {
            typed == FormRootVariant::Nil
                || super::parse_form_choice_folders_and_items_value(value).is_some()
        }
        AutoTime | PostingMode | ReportFormType | AutoShowState | ReportResultViewMode
        | ViewModeApplication => match typed {
            FormRootVariant::Reference { type_uuid, payload } => {
                kind.accepts_enum_code(payload)
                    && enum_type(kind).is_some_and(|id| id.eq_ignore_ascii_case(type_uuid))
            }
            _ => false,
        },
        ReportValue | ReportAttributeReference => match typed {
            FormRootVariant::Number(_) => kind == ReportValue,
            FormRootVariant::Reference { type_uuid, payload }
                if type_uuid.eq_ignore_ascii_case(super::FORM_REPORT_ATTRIBUTE_REF_UUID) =>
            {
                let body = fields(payload)?;
                match FormRootVariant::report_reference(&body) {
                    Some(None) => true,
                    Some(Some(identity)) => {
                        let id = fields(identity)?;
                        matches!(id.as_slice(),[value] if value.trim().parse::<u64>().is_ok())
                    }
                    None => false,
                }
            }
            _ => false,
        },
        ReportVariants => match typed {
            FormRootVariant::Reference { type_uuid, payload }
                if type_uuid.eq_ignore_ascii_case(super::FORM_VALUE_LIST_TYPE_UUID) =>
            {
                let items =
                    ibcmd_schema::spreadsheet_value_list::parse_report_variant_items(payload);
                if let Some(items) = items {
                    for item in items {
                        crate::record_text::parse_1c_quoted_string(item.presentation)?;
                        let value = fields(item.value)?;
                        ensure!(
                            matches!(FormRootVariant::from_fields(&value),Some(FormRootVariant::String(text)) if crate::record_text::parse_1c_quoted_string(text).is_ok()),
                            "report variant value has an unknown serialized type"
                        );
                        validate_picture(item.picture)?;
                    }
                    true
                } else {
                    false
                }
            }
            _ => false,
        },
    };
    ensure!(
        valid,
        "root property variant does not match its declared key ({kind:?})"
    );
    Ok(())
}
fn validate_mobile(revision: Option<&str>, trailer: &[&str], raw: &str) -> Result<()> {
    let content = fields(raw)?;
    let count = content
        .get(FormRootMobileDeviceCommandBarContentSchema::COUNT_SLOT)
        .and_then(|s| s.trim().parse::<usize>().ok());
    ensure!(
        count.is_some(),
        "root mobile command content count is malformed"
    );
    let entries = content
        .get(FormRootMobileDeviceCommandBarContentSchema::FIRST_ITEM_SLOT..)
        .unwrap_or_default();
    let mut typed = 0;
    for pair in entries.chunks_exact(2) {
        let [presentation, value] = pair else {
            unreachable!("exact pairs")
        };
        let value = fields(value)?;
        ensure!(
            FormRootMobileDeviceCommandBarContentSchema::item_id(presentation, &value).is_some(),
            "root mobile command content value is malformed"
        );
        typed += 1;
    }
    let schema = FormRootMobileDeviceCommandBarContentSchema::from_raw_layout(
        revision,
        trailer,
        content.first().copied(),
        content.len(),
        count.unwrap(),
        typed,
    );
    ensure!(
        schema.is_some(),
        "root mobile command content has an unknown revision or count"
    );
    Ok(())
}

fn enum_type(kind: FormRootPropertyKind) -> Option<&'static str> {
    use FormRootPropertyKind::*;
    Some(match kind {
        AutoTime => super::FORM_AUTO_TIME_UUID,
        PostingMode => super::FORM_USE_POSTING_MODE_UUID,
        ReportFormType => super::FORM_REPORT_FORM_TYPE_UUID,
        AutoShowState => super::FORM_AUTO_SHOW_STATE_UUID,
        ReportResultViewMode => super::FORM_REPORT_RESULT_VIEW_MODE_UUID,
        ViewModeApplication => super::FORM_VIEW_MODE_APPLICATION_ON_SET_REPORT_RESULT_UUID,
        _ => return None,
    })
}

/// Conversion retains the classic view but must not discard unchecked modern
/// root records. Panel payloads are checked by the existing physical schema.
pub(crate) fn validate_modern_root_records(layout: &str) -> Result<()> {
    use ibcmd_form_schema::FormRootV85AppendedRole;
    let root = fields(layout)?;
    let schema =
        crate::layout_8_5_1::root_trailer_schema(layout).context("unknown modern root trailer")?;
    for (slot, role) in schema.appended_members() {
        let raw = root[slot];
        match role {
            FormRootV85AppendedRole::ChildItemsTitleLocation => ensure!(
                ibcmd_form_schema::FormRootChildItemsTitleLocationSchema::VALUES
                    .iter()
                    .any(|(value, _)| *value == raw.trim()),
                "modern child title location is unknown"
            ),
            FormRootV85AppendedRole::LocalizedText => ensure!(
                parse_form_localized_strings_complete(raw).is_some(),
                "modern root localized title is malformed"
            ),
            FormRootV85AppendedRole::Picture => {
                validate_picture(raw)?;
            }
            FormRootV85AppendedRole::Scalar => ensure!(
                crate::strict::is_integer(raw.trim()),
                "modern root scalar is malformed"
            ),
        }
    }
    Ok(())
}

fn validate_picture(raw: &str) -> Result<()> {
    use ibcmd_form_schema::{FormPictureValueKind, FormPictureValueSchema};
    let value = fields(raw)?;
    let picture = FormPictureValueSchema::from_raw_layout(&value)
        .context("root picture has unknown framing")?;
    ensure!(
        picture.kind() == FormPictureValueKind::Empty
            || super::parse_form_owned_picture(
                raw,
                &value,
                picture,
                "",
                &std::collections::BTreeMap::new()
            )
            .is_some(),
        "root picture has an unknown payload"
    );
    Ok(())
}
