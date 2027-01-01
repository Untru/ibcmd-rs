//! Compare explicit table properties in the same revision 55 layout used by
//! export. The measured head and tail are writable only on revision 55.

use super::*;
use ibcmd_form_body::form_body::{OverlayTableBindings, parse_form_child_item_event_fields};
use ibcmd_form_schema::{FormTableRootPropertyBagKey as RootKey, FormTableXmlProperty as P};

pub(super) struct Bindings<'a> {
    plain: &'a str,
    properties: &'a FormXmlBodyProperties,
    source: Option<&'a dyn MetadataSource>,
    attributes: &'a BTreeMap<String, String>,
    stored: std::cell::OnceCell<OverlayTableBindings>,
}

impl<'a> Bindings<'a> {
    pub(super) fn new(
        plain: &'a str,
        properties: &'a FormXmlBodyProperties,
        source: Option<&'a dyn MetadataSource>,
        attributes: &'a BTreeMap<String, String>,
    ) -> Self {
        Self {
            plain,
            properties,
            source,
            attributes,
            stored: std::cell::OnceCell::new(),
        }
    }

    fn stored(&self) -> Result<&OverlayTableBindings> {
        if let Some(stored) = self.stored.get() {
            return Ok(stored);
        }
        let body = parse_form_body_plain(self.plain)?;
        Ok(self
            .stored
            .get_or_init(|| OverlayTableBindings::from_body(&body)))
    }

    fn matches_data_path(&self, values: &[&str], name: &str) -> Result<bool> {
        let old = values[FormTableSchema.data_path_slot()];
        if one_c_values_equal_ignoring_ws(old, "{0}") {
            return Ok(false);
        }
        if let Some(path) = self.stored()?.data_path(values) {
            return Ok(path == name);
        }
        // Physical paths and metadata chains can also be compared in storage order.
        let form = native_data_path_form(self.properties, &BTreeMap::new());
        let objects = self.source.map(SourceConfigurationObjects);
        let encoded = ibcmd_form_native::resolve_form_data_path(
            &form,
            objects
                .as_ref()
                .map(|source| source as &dyn ConfigurationObjects),
            name,
        );
        if let Some(value) = encoded {
            return Ok(one_c_values_equal_ignoring_ws(old, &value));
        }
        Ok(
            ibcmd_form_body::form_body::parse_form_attribute_binding_id(old)
                .is_some_and(|id| id == name),
        )
    }
}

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
    bindings: &Bindings<'_>,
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
    let compare = FormTableSchema::is_revision_54(wrapper, fields.len());
    if wrapper == FormTableSchema::REVISION || compare {
        if let Some(height) = &item.height_in_table_rows {
            scalar(P::HeightInTableRows, height)?;
        }
        for (property, strings) in [(P::Title, &item.title), (P::ToolTip, &item.tooltip)] {
            let old = values[slot(property)?];
            if !strings.is_empty()
                && (compare || old.starts_with('{'))
                && parse_1c_localized_strings(old).ok().as_ref() != Some(strings)
            {
                scalar(property, &format_form_title_value(strings))?;
            }
        }
        if let Some(name) = &item.data_path {
            let old = values[slot(P::DataPath)?];
            if compare {
                anyhow::ensure!(
                    bindings.matches_data_path(&values, name)?,
                    "unsupported change to Table DataPath on revision 54"
                );
            } else if let Some(value) =
                form_attribute_data_path_replacement(old, name, bindings.attributes)
            {
                scalar(P::DataPath, &value)?;
            }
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
    // Defaults from apply_dynamic_list_defaults, in the full record's key space.
    for (key, property, value, default) in [
        (
            RootKey::RestoreCurrentRow,
            P::RestoreCurrentRow,
            item.restore_current_row,
            false,
        ),
        (RootKey::ShowRoot, P::ShowRoot, show, true),
        (RootKey::AllowRootChoice, P::AllowRootChoice, allow, false),
    ] {
        let Some(value) = value else { continue };
        if let Some(&slot) = keys.get(&key.key()) {
            anyhow::ensure!(
                is_form_property_bag_bool_value(values[slot]),
                "invalid Table {property:?}"
            );
            put(property, slot, &format!(r#"{{"B",{}}}"#, flag(value)))?;
        } else {
            anyhow::ensure!(
                value == default,
                "unsupported Table {property:?} without a stored pair"
            );
        }
    }
    if (compare || wrapper == FormTableSchema::REVISION)
        && let Some(path) = &item.row_picture_data_path
    {
        let pair = schema.counted_property_bag_value_slot(&values, TableBagKey::RowPictureDataPath);
        if let Some(slot) = pair
            && !one_c_values_equal_ignoring_ws(values[slot], r#"{"S",""}"#)
        {
            anyhow::ensure!(
                is_form_property_bag_string_value(values[slot]),
                "invalid Table RowPictureDataPath"
            );
            put(
                P::RowPictureDataPath,
                slot,
                &format!(r#"{{"S",{}}}"#, format_1c_string(path)),
            )?;
        } else {
            let tuple = values[schema.row_picture_data_path_slot()];
            let stored = bindings.stored()?;
            let bound = stored.data_path(&values);
            // Without a table binding only the member can be compared.
            let table = bound
                .as_deref()
                .or(item.data_path.as_deref())
                .or_else(|| path.rsplit_once('.').map(|(prefix, _)| prefix))
                .unwrap_or_default();
            // Without the configuration index the exporter cannot determine
            // the dynamic list's leading '~' or resolve every metadata UUID.
            // An explicit empty tuple, however, proves absence.
            anyhow::ensure!(
                !one_c_values_equal_ignoring_ws(tuple, "{0}")
                    && stored
                        .row_picture_path(&values, table)
                        .is_none_or(|old| old.strip_prefix('~').unwrap_or(&old)
                            == path.strip_prefix('~').unwrap_or(path)),
                "unsupported change to Table RowPictureDataPath"
            );
        }
    }
    if compare {
        compare_revision_54(item, &values, bindings)?;
    } else if let Some(id) = group_id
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

fn compare_revision_54(
    item: &FormXmlChildItem,
    values: &[&str],
    bindings: &Bindings<'_>,
) -> Result<()> {
    use ibcmd_form_schema::FormTablePropertyBagKey as K;
    const DEFAULT_REFRESH_PERIOD: &str = "60";
    let check = |key, expected: String, default: bool| -> Result<()> {
        let stored = FormTableSchema
            .counted_property_bag_value_slot(values, key)
            .map(|slot| values[slot]);
        anyhow::ensure!(
            stored.map_or(default, |old| one_c_values_equal_ignoring_ws(
                old, &expected
            )),
            "unsupported change to Table {key:?} on revision 54"
        );
        Ok(())
    };
    if let Some(value) = item.auto_refresh {
        let expected = format!(r#"{{"B",{}}}"#, flag(value));
        check(K::AutoRefresh, expected, !value)?;
    }
    if let Some(value) = &item.auto_refresh_period {
        let expected = format!(r#"{{"N",{value}}}"#);
        check(
            K::AutoRefreshPeriod,
            expected,
            value == DEFAULT_REFRESH_PERIOD,
        )?;
    }
    if let Some(period) = &item.period {
        let value = format_form_table_period_value(period).context("unsupported Table Period")?;
        let default = period.start_date.as_deref() == Some("00010101000000")
            && period.end_date == period.start_date;
        check(K::Period, value, default)?;
    }
    if let Some(choice) = item.choice_folders_and_items {
        check(
            K::ChoiceFoldersAndItems,
            RootFolderUsage::Value(choice).storage(),
            choice == FormXmlUseForFoldersAndItems::Items,
        )?;
    }
    if let Some(value) = item.update_on_data_change {
        check(
            K::UpdateOnDataChange,
            format!(
                r##"{{"#",{FORM_UPDATE_ON_DATA_CHANGE_UUID},{}}}"##,
                form_update_on_data_change_code(value)
            ),
            value == FormXmlUpdateOnDataChange::Auto,
        )?;
    }
    if let Some(value) = item.allow_getting_current_row_url {
        let expected = format!(r#"{{"B",{}}}"#, flag(value));
        check(K::AllowGettingCurrentRowUrl, expected, value)
            .context("Table AllowGettingCurrentRowURL")?;
    }
    if let Some(group) = &item.user_settings_group {
        anyhow::ensure!(
            bindings.stored()?.user_settings_group(values) == Some(group.as_str()),
            "unsupported change to Table UserSettingsGroup on revision 54"
        );
    }
    anyhow::ensure!(
        item.row_filter_nil != Some(false),
        "unsupported Table RowFilter"
    );
    anyhow::ensure!(
        item.top_level_parent_nil != Some(false),
        "unsupported Table TopLevelParent"
    );
    let name =
        ibcmd_form_body::form_body::parse_form_child_item_name(FormTableSchema::REVISION, values);
    anyhow::ensure!(
        name.as_ref() == Some(&item.name),
        "unsupported change to Table name on revision 54"
    );
    if !item.events.is_empty() {
        let events = parse_form_child_item_event_fields(values, true);
        let raw = parse_form_child_item_event_fields(values, false);
        let mut occurrences = BTreeMap::new();
        for event in &item.events {
            let index = occurrences.entry(&event.name).or_insert(0);
            anyhow::ensure!(
                [&events, &raw].into_iter().any(|list| list
                    .iter()
                    .filter(|old| old.name == event.name)
                    .nth(*index)
                    .is_some_and(|old| old.handler == event.handler)),
                "unsupported change to Table Events ({}) on revision 54",
                event.name
            );
            *index += 1;
        }
    }
    Ok(())
}

fn flag(value: bool) -> &'static str {
    if value { "1" } else { "0" }
}
