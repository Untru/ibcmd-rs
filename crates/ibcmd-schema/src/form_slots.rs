//! Isolated 8.3.27 and 8.5 managed-form contrasts (tools/import_form_slots.py).
//! Coordinates describe the unshifted record. Consumers must first recognize
//! the layout and account for counted or conditional members.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct Property {
    pub slot_access: Vec<Vec<usize>>,
    pub bag_key: Option<usize>,
    pub number_probe: Option<String>,
    pub default_xml: Option<String>,
    #[serde(default)]
    pub control_wire: Vec<String>,
    #[serde(default)]
    pub wire_mappings: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub replacement: BTreeMap<String, Option<String>>,
}

impl Property {
    /// Single-code properties only. A missing optional bag has no child code.
    pub fn code(&self, xml: &str) -> Option<&str> {
        let [code] = self.wire_mappings.get(xml)?.as_slice() else {
            return None;
        };
        Some(code)
    }

    pub fn code_or_default(&self, xml: Option<&str>) -> Option<&str> {
        self.code(xml.or(self.default_xml.as_deref())?)
    }

    pub fn xml(&self, code: &str) -> Option<&str> {
        self.wire_mappings.iter().find_map(|(xml, codes)| {
            (matches!(codes.as_slice(), [value] if value == code)
                && self.default_xml.as_ref() != Some(xml)
                && !self.replacement.contains_key(xml))
            .then_some(xml.as_str())
        })
    }

    pub fn non_default(&self, value: &str) -> bool {
        self.default_xml.as_deref() != Some(value)
    }

    /// Address the whole appearance tuple, never just the colour-space flag.
    pub fn path(&self) -> Option<&[usize]> {
        if self.bag_key.is_some() {
            return None;
        }
        match self.slot_access.as_slice() {
            [path] => Some(path),
            [space, payload, mirror] => {
                let parent = space.strip_suffix(&[1])?;
                (payload.strip_suffix(&[2, 0])? == parent && mirror.strip_suffix(&[3])? == parent)
                    .then_some(parent)
            }
            [space, payload] => {
                let parent = space.strip_suffix(&[1])?;
                (payload.strip_suffix(&[2, 0])? == parent).then_some(parent)
            }
            _ => None,
        }
    }
}

#[derive(Deserialize)]
struct Oracle {
    build: String,
    controls: Controls,
}

fn oracle() -> &'static Oracle {
    static TABLE: OnceLock<Oracle> = OnceLock::new();
    TABLE.get_or_init(|| {
        let data: Oracle =
            serde_json::from_str(include_str!("../data/form-oracle-slots-8.3.27.2214.json"))
                .expect("generated form slots");
        assert_eq!(data.build, "8.3.27.2214");
        data
    })
}

/// A sweep contains only isolated properties, including explicit removals
/// when a later measurement could no longer separate two changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Build {
    V827,
    V851,
    V854,
}

type Controls = BTreeMap<String, BTreeMap<String, Property>>;

#[derive(Deserialize)]
struct Delta {
    build: String,
    base: String,
    controls: BTreeMap<String, BTreeMap<String, Option<Property>>>,
}

impl Build {
    fn oracle(self) -> &'static Oracle {
        static FIRST: OnceLock<Oracle> = OnceLock::new();
        static SECOND: OnceLock<Oracle> = OnceLock::new();
        let (cache, previous, build, json) = match self {
            Self::V827 => return oracle(),
            Self::V851 => (
                &FIRST,
                Self::V827,
                "8.5.1.1621",
                include_str!("../data/form-oracle-slots-8.5.1.1621.json"),
            ),
            Self::V854 => (
                &SECOND,
                Self::V851,
                "8.5.4.2145",
                include_str!("../data/form-oracle-slots-8.5.4.2145.json"),
            ),
        };
        cache.get_or_init(|| {
            let delta: Delta = serde_json::from_str(json).expect("generated form slot delta");
            let base = previous.oracle();
            assert_eq!(delta.build, build);
            assert_eq!(delta.base, base.build);
            let mut controls = base.controls.clone();
            for (tag, changes) in delta.controls {
                let entries = controls.entry(tag).or_default();
                for (name, change) in changes {
                    if let Some(spec) = change {
                        entries.insert(name, spec);
                    } else {
                        assert!(entries.remove(&name).is_some());
                    }
                }
            }
            Oracle {
                build: delta.build,
                controls,
            }
        })
    }

    pub fn controls(self) -> &'static Controls {
        &self.oracle().controls
    }

    pub fn property(self, tag: &str, name: &str) -> Option<&'static Property> {
        self.controls().get(tag)?.get(name)
    }
}

/// Native import normalizes deprecated spellings. A lost variant
/// (UsualGroup.Line) writes the same code as the control.
pub fn canonical<'a>(tag: &str, name: &str, xml: &'a str) -> &'a str {
    let Some(spec) = property(tag, name) else {
        return xml;
    };
    match spec.replacement.get(xml) {
        Some(replacement) => replacement
            .as_deref()
            .or(spec.default_xml.as_deref())
            .unwrap_or(xml),
        None => xml,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    FooterBackColor,
    Title,
    ToolTip,
    HeaderFormat,
    Localized,
    Font,
    TitleFont,
    Color,
    Number,
    Code,
}

pub fn kind(name: &str) -> Kind {
    match name {
        "FooterBackColor" => Kind::FooterBackColor,
        "Title" => Kind::Title,
        "ToolTip" => Kind::ToolTip,
        "HeaderFormat" => Kind::HeaderFormat,
        "FooterText" | "WarningOnEdit" => Kind::Localized,
        "Font" | "FooterFont" => Kind::Font,
        "TitleFont" => Kind::TitleFont,
        "Width" | "Height" | "MinWidth" | "MaxWidth" | "MaxHeight" | "ImageScale"
        | "HeightInTableRows" => Kind::Number,
        _ if name.ends_with("Color") => Kind::Color,
        _ => Kind::Code,
    }
}

pub fn uses_nested_bar_codec(tag: &str, name: &str) -> bool {
    tag == "AutoCommandBar"
        && matches!(name, "Enabled" | "GroupVerticalAlign" | "Title" | "ToolTip")
}

/// Native service groups use nested language pairs even for the first
/// translation. Compact templates have separate, flat title slots.
pub fn uses_nested_service_text(tag: &str, fields: &[&str], path: &[usize]) -> bool {
    matches!(tag, "ContextMenu" | "AutoCommandBar")
        && matches!(path, [slot] if record_slot(tag, fields, *slot).is_some())
}

/// Only these direct Form children share the form item id space.
pub fn contains_controls(section: &[u8]) -> bool {
    matches!(section, b"ChildItems" | b"AutoCommandBar")
}

pub fn needs_layout_check(tag: &str) -> bool {
    tag.ends_with("Field") || tag == "Table"
}

pub fn property(tag: &str, name: &str) -> Option<&'static Property> {
    Build::V827.property(tag, name)
}

/// Properties still constant in the base record templates. The original
/// codecs retain their typed values and layout-specific omission rules.
/// Only these properties may overlay a template or extend its XML output.
pub fn supplements(tag: &str) -> &'static [(&'static str, &'static Property)] {
    bindings(tag, false)
}

/// The writer already fills the common field header, even for fields whose
/// options have their own codec. Those header slots also participate in
/// readback, independently of the options codec's historical admission list.
pub fn reader_bindings(tag: &str) -> &'static [(&'static str, &'static Property)] {
    bindings(tag, true)
}

/// Properties with one numeric baseline and one address. Multi-cell
/// replacements and context-dependent table templates have their own codecs.
pub fn scalar_checks(tag: &str) -> &'static [(&'static str, &'static Property)] {
    type Checks = BTreeMap<&'static str, Vec<(&'static str, &'static Property)>>;
    static CHECKS: OnceLock<Checks> = OnceLock::new();
    CHECKS
        .get_or_init(|| {
            let mut checks = Checks::new();
            for (control, properties) in &oracle().controls {
                for (name, spec) in properties {
                    // The modern table codec replaces the stored line and
                    // alternation flags with the separate BWA properties.
                    if control == "Table"
                        && matches!(
                            name.as_str(),
                            "HorizontalLines" | "VerticalLines" | "UseAlternationRowColor"
                        )
                    {
                        continue;
                    }
                    if matches!(spec.control_wire.as_slice(), [raw] if raw.parse::<i64>().is_ok())
                        && spec.replacement.is_empty()
                        && (spec.number_probe.is_some() || !spec.wire_mappings.is_empty())
                        && spec.path().is_some_and(|path| matches!(path, [_] | [_, _]))
                    {
                        checks.entry(control).or_default().push((name, spec));
                    }
                }
            }
            checks
        })
        .get(tag)
        .map_or(&[], Vec::as_slice)
}

/// The admitted group frame contains a counted list of child pairs.
/// Read its fixed prefix and shifted suffix without widening overlay writes.
pub fn scalar_check_slot(tag: &str, fields: &[&str], index: usize) -> Option<usize> {
    if fields.first()?.trim() == "22"
        && matches!(
            tag,
            "CommandBar"
                | "Popup"
                | "ColumnGroup"
                | "Pages"
                | "Page"
                | "UsualGroup"
                | "ButtonGroup"
        )
    {
        const CHILD_COUNT: usize = 21;
        const EMPTY_LEN: usize = 30;
        let extra = fields
            .get(CHILD_COUNT)?
            .trim()
            .parse::<usize>()
            .ok()?
            .checked_mul(2)?;
        if EMPTY_LEN.checked_add(extra)? != fields.len() || index >= EMPTY_LEN {
            return None;
        }
        return Some(if index > CHILD_COUNT {
            index + extra
        } else {
            index
        });
    }
    record_slot(tag, fields, index)
}

fn bindings(tag: &str, reader: bool) -> &'static [(&'static str, &'static Property)] {
    type Bindings = BTreeMap<&'static str, Vec<(&'static str, &'static Property)>>;
    static WRITER: OnceLock<Bindings> = OnceLock::new();
    static READER: OnceLock<Bindings> = OnceLock::new();
    let cache = if reader { &READER } else { &WRITER };
    cache
        .get_or_init(|| {
            let mut table = Bindings::new();
            for (control, properties) in &oracle().controls {
                for (name, spec) in properties {
                    if supplemental(control, name) || (reader && shared_property(control, name)) {
                        table.entry(control).or_default().push((name, spec));
                    }
                }
            }
            table
        })
        .get(tag)
        .map_or(&[], Vec::as_slice)
}

/// A local scalar or generated object declaration rules out an inherited
/// DynamicList. Type sets, opaque ids and unknown aliases cannot establish it.
pub fn plain_table_attribute(types: &[String]) -> bool {
    matches!(types, [ty] if ty.starts_with("xs:") || crate::parse_generated_metadata_owner(ty).is_some())
}

/// Typed XML properties outside the original template patchers.
fn additional_patch_property(tag: &str, name: &str) -> bool {
    if binding_path(tag, name).is_some() {
        return true;
    }
    matches!(
        (tag, name),
        ("ContextMenu", "Autofill")
            | ("ButtonGroup", "TitleTextColor")
            | ("Popup", "GroupHorizontalAlign" | "GroupVerticalAlign")
            | (
                "InputField",
                "AutoShowClearButtonMode"
                    | "AutoShowOpenButtonMode"
                    | "AutoCorrectionOnTextInput"
                    | "SpellCheckingOnTextInput"
                    | "AutoCapitalizationOnTextInput"
                    | "SpecialTextInputMode"
                    | "OnScreenKeyboardReturnKeyText"
                    | "AutofillHint",
            )
    )
}

/// Include the common header even when the typed reader already writes
/// the property. The overlay may skip an entire field inside a container.
pub fn overlay_property(tag: &str, name: &str, skipped: bool) -> bool {
    if additional_patch_property(tag, name) || (name == "FixingInTable" && tag != "ColumnGroup") {
        return true;
    }
    property(tag, name).is_some()
        && ((skipped && tag.ends_with("Field"))
            || supplemental(tag, name)
            || shared_property(tag, name)
            || (tag == "Table" && matches!(name, "RefreshRequest" | "AllowGettingCurrentRowURL"))
            || (tag.ends_with("Field")
                && matches!(
                    name,
                    "FooterText"
                        | "FooterPicture"
                        | "HeaderPicture"
                        | "FooterTextColor"
                        | "FooterFont"
                        | "FooterHorizontalAlign"
                        | "TitleBackColor"
                        | "TitleFont"
                        | "TitleTextColor"
                        | "WarningOnEdit"
                        | "WarningOnEditRepresentation"
                        | "SkipOnInput"
                )))
}

/// The field's binding owns the relative multiple-value paths.
pub const INPUT_DATA_PATH_SLOT: usize = 11;
/// The optional block in the 8.5 input bag also carries a picture.
pub const INACTIVE_BLOCK: &str = "0";
pub const MULTIPLE_VALUES_BLOCK: usize = 62;
pub const MULTIPLE_VALUES_PICTURE: usize = 8;
pub const MULTIPLE_VALUE_MEMBER: usize = 9;
pub const MULTIPLE_VALUE_PICTURE_MEMBER: usize = 12;
pub const MULTIPLE_VALUE_PRESENT_MEMBER: usize = 15;

/// A menu's two-member marker must not be mistaken for a command bar's
/// alignment and autofill tuple at the same group position.
pub fn valid_service_payload(tag: &str, name: &str, values: &[&str]) -> bool {
    match (tag, name) {
        ("ContextMenu", "Autofill") => matches!(values, ["1", "0" | "1"]),
        _ => true,
    }
}

/// These bindings are measured by the typed readers, outside the scalar sweep.
pub fn binding_path(tag: &str, name: &str) -> Option<&'static [usize]> {
    match (tag, name) {
        ("ColumnGroup", "HeaderDataPath") => Some(&[20, 7]),
        ("PeriodField", "FooterDataPath") => Some(&[12]),
        ("InputField", "MultipleValueDataPath") => Some(&[39, 62, MULTIPLE_VALUE_MEMBER]),
        ("InputField", "MultipleValuePictureDataPath") => {
            Some(&[39, 62, MULTIPLE_VALUE_PICTURE_MEMBER])
        }
        ("InputField", "MultipleValuePresentDataPath") => {
            Some(&[39, 62, MULTIPLE_VALUE_PRESENT_MEMBER])
        }
        _ => None,
    }
}

/// A short template lacks these suffix properties. Revision 54 lacks
/// only the final one. Accept the XML omission value without assigning
/// any coordinates to the missing members.
pub fn absent_table_default(wrapper: &str, short: bool, name: &str, xml: &str) -> bool {
    let absent = if short {
        matches!(
            name,
            "RefreshRequest" | "OnMainServerUnavalableBehavior" | "MinWidth"
        )
    } else {
        wrapper == "54" && name == "OnMainServerUnavalableBehavior"
    };
    absent
        && property("Table", name).is_some_and(|spec| {
            !spec.non_default(xml)
                || (spec.wire_mappings.is_empty()
                    && matches!(spec.control_wire.as_slice(), [default] if default == xml))
        })
}

/// The picture marker and reference occupy a single structured member.
pub fn picture_path(spec: &Property) -> Option<&[usize]> {
    let [marker, reference] = spec.slot_access.as_slice() else {
        return None;
    };
    let parent = marker.strip_suffix(&[1])?;
    (reference.strip_suffix(&[2])? == parent).then_some(parent)
}

pub fn overlay_slot(tag: &str, fields: &[&str], name: &str, index: usize) -> Option<usize> {
    let wrapper = fields.first()?.trim();
    match (wrapper, tag, name) {
        // Only the header positions already used by the extended template
        // writer are established for 48. Its options are a different revision.
        ("48", "InputField", "EditMode" | "SkipOnInput" | "AutoCellHeight")
        | ("48", "InputField" | "TextDocumentField", "ReadOnly")
        | ("48", "InputField" | "LabelField" | "CheckBoxField", "ShowInHeader")
            if fields.len() > 20 =>
        {
            let offset = usize::from(fields.get(5)?.trim().starts_with('{'));
            index
                .checked_add(offset)
                .filter(|slot| *slot < fields.len())
        }
        // The compact service template stores its title as flat synonyms.
        // A braced tooltip is present only on the 12-member variant.
        ("22", "ContextMenu" | "AutoCommandBar", "Title" | "ToolTip")
            if matches!(fields.len(), 11 | 12)
                && fields.get(6)?.trim().starts_with('"')
                && fields.get(index)?.trim().starts_with('{') =>
        {
            Some(index)
        }
        ("22", "ButtonGroup", "TitleTextColor") => {
            let offset = usize::from(fields.get(5)?.trim().starts_with('{'));
            (fields.len() >= 29 + offset).then_some(index + offset)
        }
        _ => record_slot(tag, fields, index),
    }
}

pub const EDIT_MODE: &str = "EditMode";

fn shared_property(tag: &str, name: &str) -> bool {
    if tag == "Popup" {
        return matches!(name, "GroupHorizontalAlign" | "GroupVerticalAlign");
    }
    if !tag.ends_with("Field") {
        return false;
    }
    match name {
        EDIT_MODE
        | "HeaderHorizontalAlign"
        | "ShowInHeader"
        | "ShowInFooter"
        | "AutoCellHeight"
        | "CellHyperlink"
        | "FixingInTable"
        | "HorizontalAlign"
        | "TitleHeight"
        | "ReadOnly"
        | "Enabled"
        | "Visible"
        | "DefaultItem"
        | "VerticalAlign"
        | "GroupHorizontalAlign"
        | "GroupVerticalAlign"
        | "ToolTipRepresentation" => true,
        "SkipOnInput"
        | "FooterHorizontalAlign"
        | "FooterText"
        | "FooterTextColor"
        | "FooterFont"
        | "TitleBackColor"
        | "WarningOnEdit"
        | "WarningOnEditRepresentation" => {
            matches!(
                tag,
                "ChartField"
                    | "DendrogramField"
                    | "GanttChartField"
                    | "ProgressBarField"
                    | "TrackBarField"
            )
        }
        "TitleTextColor" => tag == "DendrogramField",
        "TitleFont" => matches!(
            tag,
            "DendrogramField"
                | "GanttChartField"
                | "GeographicalSchemaField"
                | "PDFDocumentField"
                | "PlannerField"
        ),
        "Font" => matches!(tag, "CalendarField" | "CheckBoxField"),
        "EnableDrag" => tag == "PlannerField",
        _ => false,
    }
}

fn supplemental(tag: &str, name: &str) -> bool {
    match name {
        "MinWidth" => tag != "ProgressBarField",
        "OnMainServerUnavalableBehavior" | "PlacementArea" | "FooterBackColor" => true,
        _ => match tag {
            "InputField" => matches!(
                name,
                "MultipleValuesTextColor"
                    | "MultipleValuePictureSize"
                    | "MultipleValuePictureShape"
            ),
            "PlannerField" => matches!(
                name,
                "HorizontalStretch"
                    | "VerticalStretch"
                    | "TimeScaleItemHyperlink"
                    | "DimensionItemHyperlink"
                    | "WrappedTimeScaleHeaderHyperlink"
            ),
            "CalendarField" => matches!(name, "MaxWidth" | "BorderColor"),
            "TrackBarField" => matches!(name, "MaxHeight" | "BorderColor"),
            "TextDocumentField" => name == "TextColor",
            "FormattedDocumentField" => name == "MaxWidth",
            "PictureField" => matches!(name, "EnableStartDrag" | "ImageScale"),
            "SpreadSheetDocumentField" => name == "BlackAndWhiteView",
            "ColumnGroup" => name == "HeaderFormat",
            "ContextMenu" | "AutoCommandBar" => matches!(
                name,
                "EnableContentChange"
                    | "Enabled"
                    | "ReadOnly"
                    | "Visible"
                    | "Title"
                    | "TitleFont"
                    | "TitleTextColor"
                    | "ToolTip"
                    | "ToolTipRepresentation"
                    | "Width"
                    | "Height"
                    | "HorizontalStretch"
                    | "VerticalStretch"
                    | "GroupHorizontalAlign"
                    | "GroupVerticalAlign"
            ),
            "SearchControlAddition" | "SearchStringAddition" | "ViewStatusAddition" => {
                name.ends_with("Color")
                    || name.ends_with("Font")
                    || name == "GroupVerticalAlign"
                    || (tag != "SearchStringAddition"
                        && matches!(name, "MaxWidth" | "GroupHorizontalAlign"))
                    || (tag == "SearchControlAddition" && name == "HorizontalStretch")
                    || (tag == "ViewStatusAddition" && name == "Width")
            }
            _ => false,
        },
    }
}

/// A functional-option prefix shifts the long button's type and its suffix together.
pub fn long_button_offset(tag: &str, wrapper: &str, len: usize) -> Option<usize> {
    match (tag, wrapper, len) {
        ("Button", "31", 52) => Some(0),
        ("Button", "31", 53) => Some(1),
        _ => None,
    }
}

/// Resolve only the record families covered by the sweep. The table tail
/// follows both the bag and the column pairs. Service groups have no tooltip
/// record, unlike ordinary groups. Their suffix follows the child pairs.
pub fn record_slot(tag: &str, fields: &[&str], index: usize) -> Option<usize> {
    let len = fields.len();
    let wrapper = fields.first()?.trim();
    let after_children = |count: usize, base: usize| {
        let extra = fields
            .get(count)?
            .trim()
            .parse::<usize>()
            .ok()?
            .checked_mul(2)?;
        (base.checked_add(extra)? == len).then_some(if index > count { extra } else { 0 })
    };
    let offset = match (wrapper, tag) {
        ("37", field) if field.ends_with("Field") => {
            let offset = usize::from(fields.get(5)?.trim().starts_with('{'));
            let size = len.checked_sub(offset)?;
            let extra_service = match field {
                "PDFDocumentField" => fields.get(57 + offset)?.trim() == "1",
                "GanttChartField" => fields.get(58 + offset)?.trim() == "1",
                _ => false,
            };
            if size != 59 + usize::from(extra_service) {
                return None;
            }
            offset
        }
        ("31", "Button") => long_button_offset(tag, wrapper, len)?,
        ("12", "LabelDecoration" | "PictureDecoration") if matches!(len, 36 | 37) => len - 36,
        ("55", "Table") if len >= 99 && index < 54 => 0,
        ("55", "Table") if index >= 62 => len.checked_sub(99)?,
        ("22", "Popup") if index > 21 => after_children(21, 30)?,
        ("22", "ContextMenu" | "AutoCommandBar") => after_children(21, 29)?,
        ("22", "ColumnGroup" | "ButtonGroup" | "Popup") if index == 20 => {
            usize::from(fields.get(5)?.trim().starts_with('{'))
        }
        ("5", addition) if addition.ends_with("Addition") => after_children(20, 24)?,
        _ => return None,
    };
    index.checked_add(offset).filter(|slot| *slot < len)
}

pub fn is_multiple_values_tuple(values: &[&str]) -> bool {
    values.len() == 20 && values.first().map(|field| field.trim()) == Some("1")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supplemental_properties_have_reversible_scalar_codes_or_typed_slots() {
        let mut errors = Vec::new();
        let mut bindings = 0;
        for tag in oracle().controls.keys() {
            for &(name, spec) in supplements(tag) {
                bindings += 1;
                if spec.path().is_none() {
                    errors.push(format!("{tag}.{name} unresolved {:?}", spec.slot_access));
                }
                match kind(name) {
                    Kind::Number if spec.control_wire.len() != 1 => {
                        errors.push(format!("{tag}.{name} missing numerical control"));
                    }
                    Kind::Code => {
                        if spec.wire_mappings.is_empty() {
                            errors.push(format!("{tag}.{name} missing codes"));
                        }
                        for xml in spec.wire_mappings.keys() {
                            let expected = canonical(tag, name, xml);
                            let expected = spec.non_default(expected).then_some(expected);
                            let code = spec.code(xml);
                            if code.is_none() || code.and_then(|value| spec.xml(value)) != expected
                            {
                                errors.push(format!(
                                    "{tag}.{name}={xml} code {code:?} expected {expected:?}"
                                ));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        assert!(errors.is_empty(), "{}", errors.join("\n"));
        // 146 reported constants, except the unisolated header path and
        // two typed command-bar settings. Two additions also need alignment.
        assert_eq!(bindings, 145);
    }
}
