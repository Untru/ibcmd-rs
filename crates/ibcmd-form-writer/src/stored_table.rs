//! Edits of a complete table, addressed in the same normalized record as
//! the export reader. Short records have a separate, partial vocabulary.

use super::*;
use ibcmd_form_schema::FormTableRootPropertyBagKey as RootKey;

type Edit = (Range<usize>, String);

pub(super) fn edits(
    item: &FormXmlChildItem,
    values: &[&str],
    fields: &[Range<usize>],
    prefix: Option<FormConditionalTableSchema>,
    group_id: Option<&str>,
    attributes: &BTreeMap<String, String>,
) -> Result<Vec<Edit>> {
    let schema = FormTableSchema;
    let range = |slot| {
        let raw = prefix.map_or(slot, |p| p.raw_slot_for_normalized(slot));
        fields[raw].clone()
    };
    let mut edits = Vec::new();
    let mut put = |slot: usize, value: &str| {
        if values[slot].trim() != value {
            edits.push((range(slot), value.to_owned()));
        }
    };
    let location = item.table_command_bar_location.as_deref().unwrap_or("Auto");
    put(
        schema
            .command_bar_location_slot(values)
            .context("unsupported Table CommandBarLocation layout")?,
        encode_form_table_command_bar_location(location)
            .context("unsupported CommandBarLocation")?,
    );
    put(
        schema.change_row_order_slot(),
        flag(native_scalar_tristate(item, FormTableSchema::CHANGE_ROW_ORDER)?.unwrap_or(true)),
    );
    if let Some(value) = item.table_representation.as_deref() {
        let (slot, code) = schema
            .representation(value)
            .ok_or_else(|| anyhow!("unsupported Table Representation {value}"))?;
        put(slot, code);
    } else {
        put(schema.representation_slot(), "1");
    }
    put(
        schema
            .skip_on_input_slot(values)
            .context("unsupported SkipOnInput")?,
        item.skip_on_input.map_or("2", flag),
    );
    put(
        schema.enable_start_drag_slot(),
        flag(item.enable_start_drag.unwrap_or(false)),
    );
    put(
        schema.enable_drag_slot(),
        flag(item.enable_drag.unwrap_or(false)),
    );
    put(
        schema.row_selection_mode_slot(),
        schema
            .row_selection_mode_code(item.row_selection_mode.as_deref())
            .context("unsupported Table RowSelectionMode")?,
    );
    put(
        schema.default_item_slot(),
        flag(item.default_item.unwrap_or(false)),
    );
    put(
        schema.use_alternation_row_color_slot(),
        flag(item.use_alternation_row_color.unwrap_or(false)),
    );
    put(
        schema.height_in_table_rows_slot(),
        item.height_in_table_rows.as_deref().unwrap_or("0"),
    );
    put(
        schema.horizontal_scroll_bar_slot(),
        item.table_horizontal_scroll_bar
            .map_or("2", |v| v.raw_code()),
    );
    put(
        schema
            .multiple_choice_slot(values)
            .context("unsupported MultipleChoice")?,
        flag(item.table_multiple_choice.unwrap_or(false)),
    );
    put(
        schema
            .current_row_use_slot(values)
            .context("unsupported CurrentRowUse")?,
        item.table_current_row_use.map_or("0", |v| v.raw_code()),
    );
    put(
        schema
            .search_on_input_slot(values)
            .context("unsupported SearchOnInput")?,
        item.table_search_on_input.map_or("2", |v| v.raw_code()),
    );
    put(
        schema
            .initial_list_view_slot(values)
            .context("unsupported InitialListView")?,
        item.table_initial_list_view.map_or("2", |v| v.raw_code()),
    );
    put(
        schema
            .initial_tree_view_slot(values)
            .context("unsupported InitialTreeView")?,
        item.initial_tree_view
            .as_deref()
            .and_then(form_table_initial_tree_view_code)
            .unwrap_or("0"),
    );
    let drag = match item.file_drag_mode.as_deref() {
        None => "1",
        Some(mode) => schema
            .file_drag_mode_raw_code(mode)
            .ok_or_else(|| anyhow!("unsupported FileDragMode {mode}"))?,
    };
    put(
        schema
            .file_drag_mode_slot(values)
            .context("unsupported FileDragMode")?,
        drag,
    );
    if let Some(slot) = schema.tooltip_representation_slot(values) {
        put(
            slot,
            item.tooltip_representation.map_or("0", |v| v.raw_code()),
        );
    }
    for (slot, strings) in [
        (schema.title_slot(), &item.title),
        (schema.tooltip_slot(), &item.tooltip),
    ] {
        let existing = values[slot];
        if existing.trim_start().starts_with('{') {
            let value = format_form_title_value(strings);
            if !one_c_values_equal_ignoring_ws(existing, &value) {
                put(slot, &value);
            }
        }
    }
    let path = schema.data_path_slot();
    if let Some(name) = &item.data_path {
        if let Some(value) = form_attribute_data_path_replacement(values[path], name, attributes) {
            put(path, &value);
        }
    } else if values[path].trim_start().starts_with('{') {
        put(path, "{0}");
    }
    if item.row_picture_data_path.is_none() {
        let slot = schema.row_picture_data_path_slot();
        if values[slot].trim_start().starts_with('{') {
            put(slot, "{0}");
        }
    }
    patch_bag(item, values, range, group_id, &mut edits)?;
    edits.sort_by_key(|(range, _)| range.start);
    anyhow::ensure!(
        edits
            .windows(2)
            .all(|pair| pair[0].0.end <= pair[1].0.start),
        "overlapping Table property ranges"
    );
    Ok(edits)
}

fn flag(value: bool) -> &'static str {
    if value { "1" } else { "0" }
}

// The dynamic-list bag uses keys 9, 11 and 12 for RestoreCurrentRow,
// ShowRoot and AllowRootChoice. DefaultItem and UseAlternationRowColor
// belong to the fixed head. The short-record aliases overlap these keys.
fn patch_bag(
    item: &FormXmlChildItem,
    values: &[&str],
    range: impl Fn(usize) -> Range<usize>,
    group_id: Option<&str>,
    edits: &mut Vec<Edit>,
) -> Result<()> {
    let schema = FormTableSchema;
    let (start, end) = schema
        .counted_property_bag_bounds(values)
        .context("invalid Table property count")?;
    anyhow::ensure!(
        schema.bag_fits_before_tail(values, end),
        "Table property list overlaps the fixed tail"
    );
    let dynamic = schema
        .counted_property_bag_value_slot(values, TableBagKey::AutoRefresh)
        .is_some();
    let mut count = (end - start) / 2;
    let mut keys = BTreeSet::new();
    for slot in (start..end).step_by(2) {
        let key = values[slot].trim();
        let number = key.parse::<usize>().context("invalid Table property key")?;
        anyhow::ensure!(
            number.to_string() == key && keys.insert(number),
            "invalid or duplicate Table property key {key}"
        );
        let old = values[slot + 1].trim();
        let boolean = |value| -> Result<String> {
            anyhow::ensure!(
                is_form_property_bag_bool_value(old),
                "invalid Table flag {key}"
            );
            Ok(format!(r#"{{"B",{}}}"#, flag(value)))
        };
        let replacement = if key == TableBagKey::AutoRefresh.key() {
            Some(boolean(item.auto_refresh.unwrap_or(false))?)
        } else if key == TableBagKey::AutoRefreshPeriod.key()
            && is_form_property_bag_number_value(old)
        {
            Some(format!(
                r#"{{"N",{}}}"#,
                item.auto_refresh_period.as_deref().unwrap_or("60")
            ))
        } else if key == TableBagKey::Period.key() && is_form_table_period_value(old) {
            item.period
                .as_ref()
                .map(|period| format_form_table_period_value(period).context("unsupported Period"))
                .transpose()?
        } else if key == TableBagKey::ChoiceFoldersAndItems.key()
            && is_form_use_for_folders_and_items_value(old)
        {
            item.choice_folders_and_items
                .or(dynamic.then_some(FormXmlUseForFoldersAndItems::Items))
                .map(|choice| {
                    format!(
                        r##"{{"#",{FORM_USE_FOR_FOLDERS_AND_ITEMS_UUID},{}}}"##,
                        form_use_for_folders_and_items_code(choice)
                    )
                })
        } else if number == RootKey::RestoreCurrentRow.key() {
            Some(boolean(item.restore_current_row.unwrap_or(false))?)
        } else if number == RootKey::TopLevelParent.key()
            && is_form_property_bag_undefined_value(old)
        {
            anyhow::ensure!(
                item.top_level_parent_nil != Some(false),
                "unsupported Table TopLevelParent"
            );
            item.top_level_parent_nil.map(|_| old.to_owned())
        } else if number == RootKey::ShowRoot.key() && dynamic {
            Some(boolean(
                native_scalar_tristate(item, FormTableSchema::SHOW_ROOT)?.unwrap_or(true),
            )?)
        } else if number == RootKey::AllowRootChoice.key() {
            native_scalar_tristate(item, FormTableSchema::ALLOW_ROOT_CHOICE)?
                .or(dynamic.then_some(false))
                .map(boolean)
                .transpose()?
        } else if key == TableBagKey::RowFilter.key() && is_form_property_bag_undefined_value(old) {
            anyhow::ensure!(
                item.row_filter_nil != Some(false),
                "unsupported Table RowFilter"
            );
            item.row_filter_nil.map(|_| old.to_owned())
        } else if key == TableBagKey::UpdateOnDataChange.key()
            && is_form_update_on_data_change_value(old)
        {
            let code = form_update_on_data_change_code(
                item.update_on_data_change
                    .unwrap_or(FormXmlUpdateOnDataChange::Auto),
            );
            Some(format!(
                r##"{{"#",{FORM_UPDATE_ON_DATA_CHANGE_UUID},{code}}}"##
            ))
        } else if key == TableBagKey::UserSettingsGroup.key()
            && is_form_property_bag_number_value(old)
        {
            match (&item.user_settings_group, group_id) {
                (None, _) => None,
                (_, Some(id)) => Some(format!(r#"{{"N",{id}}}"#)),
                _ => continue,
            }
        } else if key == TableBagKey::RowPictureDataPath.key()
            && is_form_property_bag_string_value(old)
        {
            // An empty string delegates to the separate path tuple.
            if complete_root_value_fields(old)
                .and_then(|parts| parts.last().copied())
                .and_then(|s| parse_1c_quoted_string(s).ok())
                .is_some_and(|s| s.is_empty())
            {
                continue;
            }
            Some(format!(
                r#"{{"S",{}}}"#,
                format_1c_string(item.row_picture_data_path.as_deref().unwrap_or_default())
            ))
        } else if key == TableBagKey::AllowGettingCurrentRowUrl.key() {
            Some(boolean(item.allow_getting_current_row_url.unwrap_or(true))?)
        } else {
            continue;
        };
        if let Some(value) = replacement {
            if old != value && !one_c_values_equal_ignoring_ws(old, &value) {
                edits.push((range(slot + 1), value));
            }
        } else {
            // Optional members are absent from the counted list. Remove
            // the leading comma with the pair, preserving the next separator.
            edits.push((range(slot - 1).end..range(slot + 1).end, String::new()));
            count -= 1;
        }
    }
    if count != (end - start) / 2 {
        edits.push((
            range(schema.counted_property_bag_pair_count_slot()),
            count.to_string(),
        ));
    }
    Ok(())
}
