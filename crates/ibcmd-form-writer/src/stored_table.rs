//! Compare explicit table properties in the same revision 55 layout used by
//! export. Revision 54 is comparison-only. Revision 73 keeps its appended tail.

use super::*;
use ibcmd_form_body::form_body::{OverlayTableBindings, parse_form_child_item_event_fields};
use ibcmd_form_schema::{FormTableRootPropertyBagKey as RootKey, FormTableXmlProperty as P};

pub(super) struct Bindings<'a> {
    plain: &'a str,
    properties: &'a FormXmlBodyProperties,
    source: Option<&'a dyn MetadataSource>,
    attributes: &'a BTreeMap<String, String>,
    names_by_id: BTreeMap<&'a str, &'a str>,
    stored: std::cell::OnceCell<OverlayTableBindings>,
    uncertain: BTreeSet<String>,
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
            names_by_id: properties
                .attributes
                .iter()
                .map(|attribute| (attribute.id.as_str(), attribute.name.as_str()))
                .collect(),
            stored: std::cell::OnceCell::new(),
            uncertain: BTreeSet::new(),
        }
    }

    fn stored(&self) -> Result<&OverlayTableBindings> {
        if let Some(stored) = self.stored.get() {
            return Ok(stored);
        }
        let body = parse_form_body_plain(self.plain)?;
        Ok(self
            .stored
            .get_or_init(|| OverlayTableBindings::from_body(&body, &self.names_by_id)))
    }

    pub(super) fn warn(&mut self, item: &FormXmlChildItem, property: &str) {
        self.uncertain
            .insert(format!("{} {:?}.{}", item.tag, item.name, property));
    }

    pub(super) fn summary(self) -> Option<String> {
        (!self.uncertain.is_empty()).then(|| {
            let properties = self.uncertain.into_iter().collect::<Vec<_>>().join(", ");
            format!("warning: Form overlay could not verify {properties}")
        })
    }

    fn data_path(&self, values: &[&str]) -> Result<Option<String>> {
        let binding = values[FormTableSchema.data_path_slot()];
        if let Some(id) = ibcmd_form_body::form_body::parse_exact_form_attribute_binding_id(binding)
            && let Some(&name) = self.names_by_id.get(id.as_str())
        {
            return Ok(Some(name.to_owned()));
        }
        Ok(self.stored()?.data_path(values))
    }

    fn matches_data_path(&self, values: &[&str], name: &str) -> Result<Option<bool>> {
        let old = values[FormTableSchema.data_path_slot()];
        if one_c_values_equal_ignoring_ws(old, "{0}") {
            // No recorded binding to compare against an implicit main attribute.
            return Ok(None);
        }
        if let Some(id) = ibcmd_form_body::form_body::parse_exact_form_attribute_binding_id(old)
            && name.parse::<i64>().is_ok()
        {
            return Ok(Some(id == name));
        }
        let known = self.data_path(values)?;
        if known.as_deref() == Some(name) {
            return Ok(Some(true));
        }
        // A physical path or a fully resolved metadata path is comparable in
        // storage order even when the reverse index cannot name the UUID.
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
            return Ok(Some(one_c_values_equal_ignoring_ws(old, &value)));
        }
        if let Some((root, _)) = name.split_once('.')
            && let Some(id) = self.attributes.get(root)
            && let Some(old_id) = OverlayTableBindings::attribute_root(old)
            && old_id != id
        {
            return Ok(Some(false));
        }
        Ok(known.and_then(|path| {
            (path.trim_start_matches('~') != name.trim_start_matches('~')).then_some(false)
        }))
    }

    fn compare_row_picture(
        &mut self,
        item: &FormXmlChildItem,
        values: &[&str],
        path: &str,
    ) -> Result<()> {
        let tuple = values[FormTableSchema.row_picture_data_path_slot()];
        anyhow::ensure!(
            !one_c_values_equal_ignoring_ws(tuple, "{0}"),
            "unsupported change to Table RowPictureDataPath"
        );
        let old = match self.data_path(values)? {
            Some(table) => self.stored()?.row_picture_path(values, &table),
            None => None,
        };
        if let Some(old) = old {
            if old == path {
                return Ok(());
            }
            // An absent configuration index can change the leading list marker.
            anyhow::ensure!(
                old.strip_prefix('~').unwrap_or(&old) == path.strip_prefix('~').unwrap_or(path),
                "unsupported change to Table RowPictureDataPath"
            );
        }
        self.warn(item, "RowPictureDataPath");
        Ok(())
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

#[derive(Clone, Copy)]
pub(super) struct EmptyRestriction {
    pub(super) kind: FormTableUseRestrictions,
    pub(super) picture: bool,
}

/// Unknown layouts have no reliable bag offset. Only inspect direct typed
/// documents here. Nested tables are visited separately by the caller.
fn unknown_table_has_unverified_restrictions(text: &str, fields: &[Range<usize>]) -> bool {
    fields.iter().any(|range| {
        let value = text[range.clone()].trim();
        value
            .strip_prefix('{')
            .and_then(|rest| rest.trim_start().strip_prefix("\"#\""))
            .is_some_and(|rest| rest.trim_start().starts_with(','))
            && FormTableUseRestrictions::may_be_present(value)
            && [
                FormTableUseRestrictions::Fields,
                FormTableUseRestrictions::Parameters,
            ]
            .into_iter()
            .all(|kind| !one_c_values_equal_ignoring_ws(value, &empty_table_restrictions(kind).1))
    })
}

/// The document UUID alone cannot identify a restriction with a damaged value.
/// Follow the table kind as well, including tables inside other controls.
pub(super) fn empty_restrictions(root: &str) -> Result<BTreeMap<String, EmptyRestriction>> {
    use ibcmd_form_schema::FormControlFramingSchema as Frame;

    let mut result = BTreeMap::new();
    let table_kind =
        native_child_kind_uuid(FormTableSchema::XML_TAG).context("missing native Table kind")?;
    let mut pending = vec![(root, false)];
    while let Some((text, tagged)) = pending.pop() {
        let fields = scan_braced_fields(text, 0)
            .context(StoredFormRootAdmissionError("invalid stored table framing"))?;
        let mut follows_kind = false;
        for range in &fields {
            let value = text[range.clone()].trim();
            if value
                .strip_prefix('{')
                .is_some_and(|rest| !rest.starts_with('#'))
            {
                pending.push((value, follows_kind));
            }
            follows_kind = value.eq_ignore_ascii_case(table_kind);
        }
        if !tagged
            && !fields
                .first()
                .is_some_and(|range| FormTableSchema::is_table_wrapper(text[range.clone()].trim()))
        {
            continue;
        }
        // A nested identity or count can start with a table revision too.
        let Some(table) = layout(text, &fields) else {
            anyhow::ensure!(
                !unknown_table_has_unverified_restrictions(text, &fields),
                StoredFormRootAdmissionError("unsupported stored table layout for restrictions")
            );
            continue;
        };
        let values = &table.values;
        let (start, end) =
            FormTableSchema
                .patch_bag_bounds(values)
                .ok_or(StoredFormRootAdmissionError(
                    "invalid stored table property bag",
                ))?;
        // The counted pairs end immediately before the braced event block.
        anyhow::ensure!(
            values.get(end).is_some_and(|value| value.starts_with('{')),
            StoredFormRootAdmissionError("invalid stored table property count")
        );
        let (pairs, remainder) = values[start..end].as_chunks::<2>();
        anyhow::ensure!(
            remainder.is_empty(),
            StoredFormRootAdmissionError("incomplete stored table property pair")
        );
        for [key, value] in pairs {
            let Some(kind) = FormTableUseRestrictions::from_key(key) else {
                continue;
            };
            let (_, uuid, xml) = kind.empty_document();
            anyhow::ensure!(
                one_c_values_equal_ignoring_ws(value, &dynamic_list::document_field(uuid, &xml)),
                StoredFormRootAdmissionError("unsupported stored table restrictions")
            );
            let identity = values[Frame::IDENTITY_SLOT];
            let ids = scan_braced_fields(identity, 0).context(StoredFormRootAdmissionError(
                "invalid restricted table identity",
            ))?;
            let id = ids
                .get(Frame::IDENTITY_ID_SLOT)
                .ok_or(StoredFormRootAdmissionError("missing restricted table id"))?;
            let picture = pairs
                .iter()
                .find(|[k, _]| *k == TableBagKey::PicturePathString.key());
            anyhow::ensure!(
                picture.is_none_or(|[_, value]| one_c_values_equal_ignoring_ws(
                    value,
                    TableBagKey::EMPTY_STRING
                )),
                StoredFormRootAdmissionError("unsupported picture path beside stored restrictions")
            );
            let previous = result.insert(
                identity[id.clone()].trim().to_owned(),
                EmptyRestriction {
                    kind,
                    picture: picture.is_some(),
                },
            );
            anyhow::ensure!(
                previous.is_none(),
                StoredFormRootAdmissionError("ambiguous stored table restrictions")
            );
        }
    }
    Ok(result)
}

pub(crate) fn snapshot_bar_flag(
    text: &str,
    fields: &[Range<usize>],
    bar: &ibcmd_form_schema::TableCommandBar,
) -> Result<Option<Range<usize>>> {
    let table = layout(text, fields).context("unrecognized snapshot table")?;
    let slot = FormTableSchema
        .snapshot_bar_flag(&table.values, &table.tail, bar)
        .map_err(anyhow::Error::msg)?;
    Ok(slot.map(|slot| fields[fields.len() - table.tail.len() + slot].clone()))
}

pub(super) fn require_default_visibility(item: &FormXmlChildItem) -> Result<()> {
    if let Some(rights) = &item.user_visible {
        anyhow::ensure!(
            rights.common == Some(true) && rights.values.is_empty(),
            "unsupported Table UserVisible without a stored visibility record"
        );
    }
    Ok(())
}

fn table_visibility(
    item: &FormXmlChildItem,
    stored: &str,
    bindings: &mut Bindings<'_>,
) -> Result<Option<String>> {
    let Some(mut rights) = item.user_visible.clone() else {
        // Export omits the default, so an absent block may mean a removed
        // restriction. Keep the stored record and name it.
        if OverlayTableBindings::visibility_roles(stored, true).is_none_or(|old| !old.is_empty()) {
            bindings.warn(item, "UserVisible");
        }
        return Ok(None);
    };
    let common = rights.common.context("Table UserVisible lacks Common")?;
    let mut missing = Vec::new();
    for (name, _) in &mut rights.values {
        let Some(role) = name.strip_prefix("Role.") else {
            continue;
        };
        anyhow::ensure!(
            ibcmd_1c_text::is_source_path_segment(role),
            "invalid Table UserVisible role {name}"
        );
        if let Some(source) = bindings.source {
            match source.resolve_simple_metadata_uuid(name, "Role", "Roles", "Role.") {
                Ok(uuid) => {
                    anyhow::ensure!(
                        is_uuid_like_ascii(uuid.as_bytes()),
                        "invalid Table UserVisible UUID for {name}"
                    );
                    *name = uuid;
                    continue;
                }
                Err(error)
                    if error
                        .downcast_ref::<std::io::Error>()
                        .is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound) => {}
                Err(error) => return Err(error).context("cannot resolve Table UserVisible role"),
            }
        }
        missing.push(name.clone());
    }
    if missing.is_empty() {
        return native_rights(&rights, "Table UserVisible", None).map(Some);
    }

    // Only the UUID at an unresolved position is unknown. Never encode a
    // replacement using a stored UUID as a guess for the missing role.
    let matches = OverlayTableBindings::visibility_roles(stored, common).is_some_and(|old| {
        old.len() == rights.values.len()
            && old
                .iter()
                .zip(&rights.values)
                .all(|((uuid, before), (name, after))| {
                    Some(*before) == *after
                        && (missing.contains(name) || name.eq_ignore_ascii_case(uuid))
                })
    });
    anyhow::ensure!(
        matches,
        "unsupported change to Table UserVisible with unresolved roles: {}",
        missing.join(", ")
    );
    for name in missing {
        bindings.warn(item, &format!("UserVisible ({name})"));
    }
    Ok(None)
}

pub(super) fn edits(
    item: &FormXmlChildItem,
    wrapper: &str,
    text: &str,
    fields: &[Range<usize>],
    bindings: &mut Bindings<'_>,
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
    let compare = FormTableSchema::is_revision_54(wrapper, fields.len());
    let mut edits = Vec::new();
    if let Some(prefix) = prefix {
        // The prefix itself is absent from the normalized slot map.
        let raw = fields[prefix.prefix_slot()].clone();
        let stored = &text[raw.clone()];
        if let Some(rights) = table_visibility(item, stored, bindings)?
            && !one_c_values_equal_ignoring_ws(stored, &rights)
        {
            anyhow::ensure!(
                !compare,
                "unsupported change to Table UserVisible on revision 54"
            );
            edits.push((raw, rights));
        }
    } else {
        require_default_visibility(item)?;
    }
    let mut put = |property: P, slot: usize, value: &str| -> Result<()> {
        let old = values[slot];
        if old != value && !one_c_values_equal_ignoring_ws(old, value) {
            // Both revisions use the normalized slot and the same prefix mapping.
            let writable_85 = !tail.is_empty()
                && matches!(
                    property,
                    P::DataPath | P::HeightInTableRows | P::RowPictureDataPath
                );
            anyhow::ensure!(
                wrapper == FormTableSchema::REVISION || writable_85,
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
    if let Some(height) = &item.height_in_table_rows {
        scalar(P::HeightInTableRows, height)?;
    }
    if wrapper == FormTableSchema::REVISION || compare {
        for (property, strings) in [(P::Title, &item.title), (P::ToolTip, &item.tooltip)] {
            let old = values[slot(property)?];
            if !strings.is_empty()
                && (compare || old.starts_with('{'))
                && parse_1c_localized_strings(old).ok().as_ref() != Some(strings)
            {
                scalar(property, &format_form_title_value(strings))?;
            }
        }
    }

    // Slot 43 names a member relative to the binding after the overlay.
    // Revision 54 can follow an attribute rename without changing its id.
    let mut effective = values.clone();
    let index = schema.data_path_slot();
    let replacement = item.data_path.as_deref().and_then(|name| {
        form_attribute_data_path_replacement(values[index], name, bindings.attributes)
    });
    if let Some(name) = &item.data_path {
        if !compare && let Some(value) = &replacement {
            scalar(P::DataPath, value)?;
            effective[index] = value;
        } else {
            match bindings.matches_data_path(&values, name)? {
                Some(true) => {}
                Some(false) => {
                    anyhow::bail!("unsupported change to Table DataPath on revision {wrapper}")
                }
                None => bindings.warn(item, "DataPath"),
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
    for (key, property, value) in [
        (
            RootKey::RestoreCurrentRow,
            P::RestoreCurrentRow,
            item.restore_current_row,
        ),
        (RootKey::ShowRoot, P::ShowRoot, show),
        (RootKey::AllowRootChoice, P::AllowRootChoice, allow),
    ] {
        let Some(value) = value else { continue };
        if let Some(&slot) = keys.get(&key.key()) {
            anyhow::ensure!(
                is_complete_stored_form_property_bag_bool(values[slot]),
                "invalid Table {property:?}"
            );
            put(property, slot, &format!(r#"{{"B",{}}}"#, flag(value)))?;
        } else if let Some(default) = bindings.stored()?.root_default(&effective, key) {
            anyhow::ensure!(
                value == default,
                "unsupported Table {property:?} without a stored pair"
            );
        } else {
            bindings.warn(item, &format!("{property:?}"));
        }
    }
    if let Some(path) = &item.row_picture_data_path {
        let pair = schema.counted_property_bag_value_slot(&values, TableBagKey::PicturePathString);
        // Export reads the string only when the fixed binding is empty.
        if FormTableSchema::empty_picture_binding(values[schema.row_picture_data_path_slot()])
            && let Some(slot) = pair
            && FormTableSchema::populated_picture_string(&compact_1c_value(values[slot]))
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
            bindings.compare_row_picture(item, &effective, path)?;
        }
    }
    compare_bag(item, &effective, bindings, compare)?;
    if let Some(group) = &item.user_settings_group {
        // An unresolved item may be spelled physically as id:class. A
        // renamed group with the same id still points at the same record.
        let id = group_id.or_else(|| {
            let (id, class) = group.split_once(':')?;
            (class.eq_ignore_ascii_case(ibcmd_format_schema::form::FORM_ITEM_CLASS_UUID)
                && id.parse::<u32>().is_ok())
            .then_some(id)
        });
        if let Some(id) = id
            && let Some(slot) =
                schema.counted_property_bag_value_slot(&values, TableBagKey::UserSettingsGroup)
            && is_form_property_bag_number_value(values[slot])
        {
            let value = format!(r#"{{"N",{id}}}"#);
            if !one_c_values_equal_ignoring_ws(values[slot], &value) {
                anyhow::ensure!(
                    !compare,
                    "unsupported change to Table UserSettingsGroup on revision 54"
                );
                edits.push((range(slot), value));
            }
        } else {
            bindings.warn(item, "UserSettingsGroup");
        }
    }
    if compare {
        compare_revision_54(item, &values)?;
    }
    edits.sort_by_key(|(range, _)| range.start);
    Ok(edits)
}

fn compare_bag(
    item: &FormXmlChildItem,
    values: &[&str],
    bindings: &mut Bindings<'_>,
    read_only: bool,
) -> Result<()> {
    use ibcmd_form_schema::FormTablePropertyBagKey as K;
    const DEFAULT_REFRESH_PERIOD: &str = "60";
    let mut check = |key, expected: String, default: bool| -> Result<()> {
        let stored = FormTableSchema
            .counted_property_bag_value_slot(values, key)
            .map(|slot| values[slot]);
        if stored.is_some() && !read_only {
            // A present pair is handled by the ordinary bag editor.
            return Ok(());
        }
        let name = match key {
            K::AllowGettingCurrentRowUrl => "AllowGettingCurrentRowURL".to_owned(),
            _ => format!("{key:?}"),
        };
        if let Some(old) = stored {
            anyhow::ensure!(
                one_c_values_equal_ignoring_ws(old, &expected),
                "unsupported change to Table {name} on revision 54"
            );
        } else {
            let record = bindings.stored()?;
            if record.has_list_defaults(values)
                && (key != K::Period || OverlayTableBindings::has_period_default(values))
            {
                anyhow::ensure!(
                    default,
                    "unsupported change to Table {name} without a stored pair"
                );
            } else {
                bindings.warn(item, &name);
            }
        }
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
    if let Some(period) = &item.period {
        if let Some(value) = format_form_table_period_value(period) {
            let default = period.start_date.as_deref() == Some("00010101000000")
                && period.end_date == period.start_date;
            check(K::Period, value, default)?;
        } else {
            bindings.warn(item, "Period");
        }
    }
    Ok(())
}

fn compare_revision_54(item: &FormXmlChildItem, values: &[&str]) -> Result<()> {
    anyhow::ensure!(
        item.row_filter_nil != Some(false)
            && item.empty_table_value != TableBagKey::empty_key("RowFilter"),
        "unsupported Table RowFilter"
    );
    anyhow::ensure!(
        item.top_level_parent_nil != Some(false)
            && item.empty_table_value != TableBagKey::empty_key("TopLevelParent"),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_table_checks_only_direct_documents() -> Result<()> {
        let kind = native_child_kind_uuid(FormTableSchema::XML_TAG).unwrap();
        let (_, uuid, xml) = ibcmd_form_schema::FormTableUseRestrictions::Fields.empty_document();
        let value = dynamic_list::document_field(uuid, &xml);
        let mut fields = vec!["0"; 99];
        fields[0] = FormTableSchema::REVISION;
        fields[1] = "{1,bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb}";
        fields[5] = r#""Outer""#;
        fields[23] = "unknown";
        fields[55..61].copy_from_slice(&["{0}", "{0}", "1", "{0}", "1", "{0}"]);
        let wrap = |fields: &[&str]| format!("{{1,{kind},{{{}}}}}", fields.join(","));
        assert!(empty_restrictions(&wrap(&fields))?.is_empty());

        let event = format!("{{1,{uuid},\"Handler\"}}");
        let mut prefixed = fields.clone();
        prefixed[4] = "1";
        prefixed[55] = &event;
        prefixed.insert(5, r#"{0,{0,{"B",1},0}}"#);
        assert!(empty_restrictions(&wrap(&prefixed))?.is_empty());
        prefixed[55] = "1";
        prefixed.splice(56..56, ["0", value.as_str()]);
        assert!(empty_restrictions(&wrap(&prefixed))?.is_empty());
        let nonempty = dynamic_list::document_field(uuid, "<Restrictions><Field/></Restrictions>");
        prefixed[57] = &nonempty;
        assert!(matches!(
            empty_restrictions(&wrap(&prefixed)),
            Err(error) if error.is::<StoredFormRootAdmissionError>()
        ));

        let mut nested = fields.clone();
        nested[1] = "{2,bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb}";
        nested[5] = r#""Inner""#;
        nested[23] = "0";
        nested[54] = "1";
        nested.splice(55..55, ["0", value.as_str()]);
        let mut shorter = nested.clone();
        shorter.remove(23);
        let mut longer = nested.clone();
        longer.insert(23, "0");
        for (mut shifted, document) in [(shorter, 55), (longer, 57)] {
            assert!(empty_restrictions(&wrap(&shifted))?.is_empty());
            shifted[document] = &nonempty;
            assert!(matches!(
                empty_restrictions(&wrap(&shifted)),
                Err(error) if error.is::<StoredFormRootAdmissionError>()
                    && error.to_string().contains("unsupported stored table layout for restrictions")
            ));
        }
        let child = format!("{{{}}}", nested.join(","));
        fields[61] = "1";
        fields.splice(62..62, [kind, child.as_str()]);
        let found = empty_restrictions(&wrap(&fields))?;
        assert_eq!(found.len(), 1);
        assert!(found.contains_key("2"));

        fields[54] = "1";
        fields.splice(55..55, ["0", nonempty.as_str()]);
        assert!(matches!(
            empty_restrictions(&wrap(&fields)),
            Err(error) if error.is::<StoredFormRootAdmissionError>()
        ));
        Ok(())
    }

    fn stored_table(visibility: Option<&str>) -> String {
        let mut fields = vec!["0"; 99];
        fields[0] = FormTableSchema::REVISION;
        fields[1] = "{1,bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb}";
        fields[5] = r#""Rows""#;
        fields[55..61].copy_from_slice(&["{0}", "{0}", "1", "{0}", "1", "{0}"]);
        if let Some(record) = visibility {
            fields[4] = "1";
            fields.insert(5, record);
        }
        format!("{{{}}}", fields.join(","))
    }

    fn patch_visibility(
        original: &str,
        common: bool,
        roles: &[(&str, bool)],
    ) -> Result<(String, Option<String>)> {
        use std::fmt::Write;
        let mut values = String::new();
        for (name, value) in roles {
            write!(values, r#"<xr:Value name="{name}">{value}</xr:Value>"#)?;
        }
        patch_table(
            original,
            &format!("<UserVisible><xr:Common>{common}</xr:Common>{values}</UserVisible>"),
        )
    }

    fn patch_table(original: &str, block: &str) -> Result<(String, Option<String>)> {
        let xml = format!(
            r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="2.20">
                <ChildItems><Table name="Rows" id="1">
                    {block}
                </Table></ChildItems>
            </Form>"#
        );
        let properties =
            adopted_form::parse_template_form_for(xml.as_bytes(), FormReadMode::Stored)?;
        let attributes = BTreeMap::new();
        let mut bindings = Bindings::new(original, &properties, None, &attributes);
        let mut table = original.to_owned();
        assert!(patch_form_layout_table(
            LayoutTarget::Stored,
            &mut table,
            &properties.child_items[0],
            None,
            Some(&mut bindings),
        )?);
        Ok((table, bindings.summary()))
    }

    #[test]
    fn stored_table_patches_only_changed_role_visibility() -> Result<()> {
        let role = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
        let old = format!(r#"{{0, {{0,{{"B",1}},1,{role},{{"B",0}}}}}}"#);
        let original = stored_table(Some(&old));
        assert_eq!(
            patch_visibility(&original, true, &[(role, false)])?.0,
            original
        );
        let changed = format!(r#"{{0,{{0,{{"B",1}},1,{role},{{"B",1}}}}}}"#);
        assert_eq!(
            patch_visibility(&original, true, &[(role, true)])?.0,
            original.replace(&old, &changed)
        );
        Ok(())
    }

    #[test]
    fn unresolved_role_keeps_only_matching_stored_visibility() -> Result<()> {
        let first = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
        let second = "cccccccc-cccc-4ccc-accc-cccccccccccc";
        let old = format!(r#"{{0, {{0,{{"B",1}},2,{first},{{"B",0}},{second},{{"B",1}}}}}}"#);
        let original = stored_table(Some(&old));
        let missing = ("Role.Missing", false);
        let known = (second, true);
        let (table, warning) = patch_visibility(&original, true, &[missing, known])?;
        assert_eq!(table, original);
        let warning = warning.context("missing visibility warning")?;
        assert!(warning.contains("UserVisible") && warning.contains("Role.Missing"));

        for (common, roles) in [
            (false, vec![missing, known]),
            (true, vec![missing]),
            (true, vec![("Role.Missing", true), known]),
            (true, vec![missing, (second, false)]),
            (true, vec![missing, (first, true)]),
        ] {
            let error = patch_visibility(&original, common, &roles).unwrap_err();
            assert!(error.to_string().contains("UserVisible"));
        }
        Ok(())
    }

    #[test]
    fn omitted_visibility_keeps_and_names_a_stored_restriction() -> Result<()> {
        for (record, named) in [
            (r#"{0,{0,{"B",1},0}}"#, false),
            (r#"{0,{0,{"B",0},0}}"#, true),
            (
                r#"{0,{0,{"B",1},1,aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa,{"B",0}}}"#,
                true,
            ),
        ] {
            let original = stored_table(Some(record));
            let (table, warning) = patch_table(&original, "")?;
            assert_eq!(table, original);
            assert_eq!(
                warning.is_some_and(|text| text.contains("UserVisible")),
                named
            );
        }
        Ok(())
    }

    #[test]
    fn stored_table_without_visibility_accepts_only_the_default() -> Result<()> {
        let full = stored_table(None);
        let short = r#"{55,{1,bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb},0,0,0,"Rows"}"#;
        for original in [full.as_str(), short] {
            let (table, warning) = patch_visibility(original, true, &[])?;
            assert_eq!(table, original);
            assert_eq!(warning, None);
            for result in [
                patch_visibility(original, false, &[]),
                patch_visibility(original, true, &[("Role.Missing", false)]),
            ] {
                assert!(result.unwrap_err().to_string().contains("UserVisible"));
            }
        }
        Ok(())
    }

    #[test]
    fn revision_54_refuses_explicit_empty_strings_by_property() -> Result<()> {
        for name in ["RowFilter", "TopLevelParent"] {
            let xml = format!(
                r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><ChildItems><Table name="Rows" id="1"><{name}/></Table></ChildItems></Form>"#
            );
            let properties =
                adopted_form::parse_template_form_for(xml.as_bytes(), FormReadMode::Stored)?;
            let item = &properties.child_items[0];
            assert_eq!(item.empty_table_value, TableBagKey::empty_key(name));
            let mut stored = ["0"; 99];
            stored[0] = FormTableSchema::REVISION;
            stored[5] = r#""Rows""#;
            let error = compare_revision_54(item, &stored).unwrap_err();
            assert_eq!(error.to_string(), format!("unsupported Table {name}"));
        }
        Ok(())
    }

    #[test]
    fn unresolved_bindings_and_defaults_share_one_form_warning() -> Result<()> {
        let mut fields = ["0"; 99];
        fields[0] = "54";
        fields[1] = "{1,bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb}";
        fields[3] = "1";
        fields[5] = r#""First""#;
        fields[8] = "1";
        fields[11] = "{2,{7},{0,cccccccc-cccc-4ccc-8ccc-cccccccccccc}}";
        fields[18] = "1";
        fields[43] = "{1,{0,dddddddd-dddd-4ddd-8ddd-dddddddddddd}}";
        fields[97] = "1";
        for slot in [30, 38, 69, 70] {
            fields[slot] = "2";
        }
        let first = fields[..98].join(",");
        fields[0] = "55";
        fields[1] = "{2,bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb}";
        fields[5] = r#""Second""#;
        fields[11] = "{0}";
        let second = fields.join(",");
        let kind = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
        let mut layout = format!("{{59,2,{kind},{{{first}}},{kind},{{{second}}}}}");
        let original = layout.clone();
        let plain = format!(r#"{{4,{layout},"",{{4,1,{{9,{{7}},0,"Root"}}}}}}"#);
        let xml = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">
            <ChildItems>
                <Table name="First" id="1">
                    <DataPath>Root.Lines</DataPath>
                    <RowPictureDataPath>Root.Lines.Icon</RowPictureDataPath>
                    <AutoRefresh>true</AutoRefresh>
                </Table>
                <Table name="Second" id="2">
                    <DataPath>Объект</DataPath>
                    <ShowRoot>false</ShowRoot>
                </Table>
            </ChildItems>
        </Form>"#;
        let properties =
            adopted_form::parse_template_form_for(xml.as_bytes(), FormReadMode::Stored)?;
        let warning = patch_form_layout_child_items(
            LayoutTarget::Stored,
            &mut layout,
            &properties,
            &plain,
            &BTreeMap::new(),
            None,
        )?
        .expect("one summary");
        assert_eq!(layout, original);
        assert_eq!(
            warning,
            concat!(
                r#"warning: Form overlay could not verify Table "First".AutoRefresh, "#,
                r#"Table "First".DataPath, Table "First".RowPictureDataPath, "#,
                r#"Table "Second".DataPath, Table "Second".ShowRoot"#,
            )
        );
        Ok(())
    }
}
