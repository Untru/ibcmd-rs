//! Compare explicit table properties in the same revision 55 layout used by
//! export. The measured head and tail are writable only on revision 55.

use super::*;
use ibcmd_form_schema::{FormTableRootPropertyBagKey as RootKey, FormTableXmlProperty as P};

pub(super) struct Layout<'a> {
    pub(super) values: Vec<&'a str>,
    pub(super) prefix: Option<FormConditionalTableSchema>,
    tail: Vec<&'a str>,
}

pub(super) fn layout<'a>(text: &'a str, fields: &[Range<usize>]) -> Option<Layout<'a>> {
    let mut raw = fields
        .iter()
        .map(|r| text[r.clone()].trim())
        .collect::<Vec<_>>();
    let wrapper = *raw.first()?;
    let mut tail = Vec::new();
    if let Some((revision, appended)) = ibcmd_form_body::layout_8_5_1::item_revision(wrapper) {
        tail = raw.split_off(raw.len().checked_sub(appended)?);
        *raw.first_mut()? = revision;
    } else if FormTableSchema::is_revision_54(wrapper, fields.len()) {
        raw = ibcmd_form_body::form_body::normalize_form_item_record_revision(&raw)?;
    }
    let (values, prefix) = normalize_table_fields(raw)?;
    Some(Layout {
        values,
        prefix,
        tail,
    })
}

pub(super) fn edits(
    item: &FormXmlChildItem,
    wrapper: &str,
    text: &str,
    fields: &[Range<usize>],
    attributes: &BTreeMap<String, String>,
    group_id: Option<&str>,
) -> Result<Vec<(Range<usize>, String)>> {
    let schema = FormTableSchema;
    let Layout {
        values,
        prefix,
        tail,
    } = layout(text, fields).with_context(|| {
        format!(
            "unsupported Table layout (revision {wrapper}) for {:?}",
            item.scalars.keys()
        )
    })?;
    let (start, end) = schema
        .counted_property_bag_bounds(&values)
        .context("invalid Table property count")?;
    anyhow::ensure!(
        schema.bag_fits_before_tail(&values, end),
        "Table property list overlaps the fixed tail"
    );
    let range = |slot| {
        let raw = prefix.map_or(slot, |p| p.raw_slot_for_normalized(slot));
        fields[raw].clone()
    };
    let mut edits = Vec::new();
    let mut put = |property: P, slot: usize, value: &str| -> Result<()> {
        let old = values[slot];
        if old != value && !one_c_values_equal_ignoring_ws(old, value) {
            anyhow::ensure!(
                wrapper == FormTableSchema::REVISION,
                "unsupported change to Table {property:?} on revision {wrapper}"
            );
            edits.push((range(slot), value.to_owned()));
        }
        Ok(())
    };
    let slot = |property| {
        schema
            .overlay_slot(&values, property)
            .with_context(|| format!("unsupported Table {property:?} layout"))
    };
    let mut scalar = |property, value: &str| put(property, slot(property)?, value);

    if let Some(value) = &item.table_command_bar_location {
        let code = encode_form_table_command_bar_location(value)
            .context("unsupported Table CommandBarLocation")?;
        scalar(P::CommandBarLocation, code)?;
    }
    if let Some(value) = &item.table_representation {
        let code = schema
            .representation_code(value)
            .ok_or_else(|| anyhow!("unsupported Table Representation {value}"))?;
        scalar(P::Representation, code)?;
    }
    if let Some(mode) = item.row_selection_mode.as_deref() {
        if item.row_selection_2_21 && !tail.is_empty() {
            anyhow::ensure!(
                schema.v85_row_selection_matches(wrapper, &tail, mode),
                "unsupported change to 8.5 Table RowSelectionMode"
            );
        } else {
            let code = schema
                .row_selection_mode_code(mode)
                .context("unsupported Table RowSelectionMode")?;
            scalar(P::RowSelectionMode, code)?;
        }
    }
    let order = native_scalar_tristate(item, FormTableSchema::CHANGE_ROW_ORDER)?;
    for (property, value) in [
        (P::ChangeRowOrder, order),
        (P::DefaultItem, item.default_item),
        (P::UseAlternationRowColor, item.use_alternation_row_color),
        (P::EnableStartDrag, item.enable_start_drag),
        (P::EnableDrag, item.enable_drag),
        (P::SkipOnInput, item.skip_on_input),
        (P::MultipleChoice, item.table_multiple_choice),
    ] {
        if let Some(value) = value {
            scalar(property, flag(value))?;
        }
    }
    if let Some(value) = item.table_horizontal_scroll_bar {
        scalar(P::HorizontalScrollBar, value.raw_code())?;
    }
    if let Some(value) = item.table_current_row_use {
        scalar(P::CurrentRowUse, value.raw_code())?;
    }
    if let Some(value) = item.table_search_on_input {
        scalar(P::SearchOnInput, value.raw_code())?;
    }
    if let Some(value) = item.table_initial_list_view {
        scalar(P::InitialListView, value.raw_code())?;
    }
    if let Some(value) = &item.initial_tree_view {
        let code = form_table_initial_tree_view_code(value)
            .context("unsupported Table InitialTreeView")?;
        scalar(P::InitialTreeView, code)?;
    }
    if let Some(mode) = &item.file_drag_mode {
        let code = schema
            .file_drag_mode_raw_code(mode)
            .ok_or_else(|| anyhow!("unsupported Table FileDragMode {mode}"))?;
        scalar(P::FileDragMode, code)?;
    }
    if wrapper == FormTableSchema::REVISION {
        if let Some(height) = &item.height_in_table_rows {
            scalar(P::HeightInTableRows, height)?;
        }
        for (property, strings) in [(P::Title, &item.title), (P::ToolTip, &item.tooltip)] {
            let old = values[slot(property)?];
            if !strings.is_empty()
                && old.starts_with('{')
                && parse_1c_localized_strings(old).ok().as_ref() != Some(strings)
            {
                scalar(property, &format_form_title_value(strings))?;
            }
        }
        if let Some(name) = &item.data_path
            && let Some(value) =
                form_attribute_data_path_replacement(values[slot(P::DataPath)?], name, attributes)
        {
            scalar(P::DataPath, &value)?;
        }
    }

    // Short records use unrelated aliases for these three keys. A sparse
    // list may export root options for which there is no stored pair.
    let mut keys = BTreeMap::new();
    for slot in (start..end).step_by(2) {
        let key = values[slot];
        let number = key.parse::<usize>().context("invalid Table property key")?;
        anyhow::ensure!(
            number.to_string() == key && keys.insert(number, slot + 1).is_none(),
            "invalid or duplicate Table property key {key}"
        );
    }
    let show = native_scalar_tristate(item, FormTableSchema::SHOW_ROOT)?;
    let allow = native_scalar_tristate(item, FormTableSchema::ALLOW_ROOT_CHOICE)?;
    for (key, property, value) in [
        (
            RootKey::RestoreCurrentRow,
            P::RestoreCurrentRow,
            item.restore_current_row,
        ),
        (RootKey::ShowRoot, P::ShowRoot, show),
        (RootKey::AllowRootChoice, P::AllowRootChoice, allow),
    ] {
        if let Some(value) = value
            && let Some(&slot) = keys.get(&key.key())
        {
            anyhow::ensure!(
                is_complete_stored_form_property_bag_bool(values[slot]),
                "invalid Table {property:?}"
            );
            put(property, slot, &format!(r#"{{"B",{}}}"#, flag(value)))?;
        }
    }
    if let Some(id) = group_id
        && !FormTableSchema::is_revision_54(wrapper, fields.len())
        && let Some(slot) =
            schema.counted_property_bag_value_slot(&values, TableBagKey::UserSettingsGroup)
        && is_form_property_bag_number_value(values[slot])
    {
        let value = format!(r#"{{"N",{id}}}"#);
        if !one_c_values_equal_ignoring_ws(values[slot], &value) {
            edits.push((range(slot), value));
        }
    }
    edits.sort_by_key(|(range, _)| range.start);
    Ok(edits)
}

fn flag(value: bool) -> &'static str {
    if value { "1" } else { "0" }
}
