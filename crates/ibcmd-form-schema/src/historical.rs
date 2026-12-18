//! Historical managed forms retained unchanged by the supported targets.
//! Layout evidence lives with the three corpus-legacy recipes. The profiles
//! describe record families, independent of the XML dialect and build number.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HistoricalForm {
    Html37,
    Table42,
    Object46,
}

impl HistoricalForm {
    pub const CHOICE_PARAMETER_LINKS_PRIMARY_TAG: &str = "5006";
    pub const CHOICE_PARAMETER_LINKS_MIRROR_TAG: &str = "5007";
    pub const INPUT_FIELD_OPTIONS_PRIMARY_LINKS_SLOT: usize = 26;
    pub const INPUT_FIELD_OPTIONS_MIRROR_LINKS_SLOT: usize = 64;

    pub fn candidate(input: &str) -> bool {
        input
            .strip_prefix('{')
            .and_then(|value| value.split_once(','))
            .is_some_and(|(marker, _)| matches!(marker.trim(), "2" | "3"))
    }

    pub fn export_upgraded_root(container: &str, root: &str) -> bool {
        match container {
            "3" => matches!(root, "38" | "42" | "46" | "48"),
            "2" => matches!(root, "36" | "37" | "38"),
            _ => false,
        }
    }

    pub fn is_legacy_root_tag(root: &str) -> bool {
        matches!(root, "36" | "37" | "38" | "42" | "46" | "48")
    }

    pub fn uses_short_root_trailer(root: &str) -> bool {
        matches!(root, "36" | "37" | "38")
    }

    pub fn uses_legacy_attribute_markers(root: &str) -> bool {
        matches!(root, "36" | "37" | "38")
    }

    pub fn uses_html_field_32_upgrade(root: &str) -> bool {
        matches!(root, "36" | "37")
    }

    pub fn is_html_field_32_upgrade(old_tag: &str, new_tag: &str) -> bool {
        old_tag == "32" && new_tag == "37"
    }

    pub fn learned_rule_roots(root: &str) -> &'static [&'static str] {
        match root {
            "36" => &["36", "37", "42"],
            "37" => &["37", "42"],
            "38" => &["38", "42"],
            "42" => &["42"],
            "46" => &["46", "42"],
            "48" => &["48", "42"],
            _ => &["42"],
        }
    }

    pub fn is_upgraded_input_field_options(new_tag: &str, len: usize, tail: &[&str]) -> bool {
        new_tag == "36" && len == 66 && tail.contains(&"{5007,0}")
    }

    pub fn is_choice_parameter_links_primary_tag(tag: &str) -> bool {
        matches!(tag, "5004" | "5006")
    }

    pub fn choice_parameter_link_path_segments(mode: &str) -> Option<usize> {
        match mode {
            "1" => Some(1),
            "2" => Some(2),
            _ => None,
        }
    }

    pub fn is_choice_parameter_link_value_change(code: &str) -> bool {
        matches!(code, "0" | "1")
    }

    pub fn is_attributes_container_tag(tag: &str) -> bool {
        tag == "4"
    }

    pub fn is_attribute_record_tag(tag: &str) -> bool {
        tag == "9"
    }

    pub fn is_upgraded_root_tag(tag: &str) -> bool {
        tag == "50"
    }

    pub fn additive_item_options(revision: &str) -> bool {
        revision == "1"
    }

    pub fn valid_navigator_service(nav: &[&str], tooltip: &[&str]) -> bool {
        tooltip.len() == 32 && matches!(tooltip, ["10", "{0}", ..]) && matches!(nav, [_, "{0}", ..])
    }

    pub fn from_storage(container: &str, count: usize, root: &str) -> Option<Self> {
        match (container, count, root) {
            ("2", 8, "37") => Some(Self::Html37),
            ("3", 10, "42") => Some(Self::Table42),
            ("3", 10, "46") => Some(Self::Object46),
            _ => None,
        }
    }

    /// The two quoted trailer members and optional navigator precede a
    /// revision-specific prefix of the modern trailer. No suffix search.
    pub fn trailer<'a>(self, tail: &'a [&'a str]) -> Option<(Option<&'a str>, &'a [&'a str])> {
        match (self, tail) {
            (Self::Html37, ["\"\"", "\"\"", "0", rest @ ..]) if rest.len() == 4 => {
                Some((None, rest))
            }
            (Self::Table42, ["\"\"", "\"\"", "1", nav, rest @ ..]) if rest.len() == 13 => {
                Some((Some(nav), rest))
            }
            (Self::Object46, ["\"\"", "\"\"", "1", nav, rest @ ..]) if rest.len() == 17 => {
                Some((Some(nav), rest))
            }
            _ => None,
        }
    }

    pub fn events(self) -> &'static [&'static str] {
        match self {
            Self::Html37 => &["0"],
            Self::Table42 => &["0", "0", "0"],
            Self::Object46 => &["0", "1", "0"],
        }
    }

    pub fn command_set(self, members: &[&str]) -> bool {
        if self == Self::Table42 {
            matches!(members, ["1", "00000000-0000-0000-0000-000000000000"])
        } else {
            members == ["0"]
        }
    }

    /// The class before the single implicit command button is nil in this
    /// generation. The button itself and its tooltip still have identities.
    pub const BUTTON_CLASS: usize = 22;
    pub fn command_button(bar: &[&str]) -> Option<usize> {
        let [
            ..,
            "1",
            "00000000-0000-0000-0000-000000000000",
            _,
            "1",
            "0",
            "0",
        ] = bar
        else {
            return None;
        };
        if bar.len() == 27 && matches!(bar, ["19", _, "0", "0", "0", "9", ..]) {
            Some(Self::BUTTON_CLASS + 1)
        } else {
            None
        }
    }

    pub fn implicit_button(bar: &[&str], button: &[&str]) -> bool {
        bar.len() == 27
            && bar[18..=20] == ["{0,0,0}", "1", "{0,2,0}"]
            && button.len() == 34
            && button[0] == "22"
            && button[8..=9] == ["{0,00000000-0000-0000-0000-000000000000}", "{0}"]
            && button[23] == "{0,0,0}"
    }

    pub fn navigator_tooltip(nav: &[&str]) -> Option<usize> {
        if nav.len() == 28
            && matches!(
                nav,
                [
                    "21",
                    _,
                    "0",
                    "0",
                    "0",
                    "7",
                    ..,
                    "0",
                    "0",
                    "1",
                    "0",
                    "1",
                    _,
                    "0",
                    "3",
                    "3"
                ]
            )
        {
            Some(24)
        } else {
            None
        }
    }

    /// Old fields have two event lists, one in the control and one in
    /// type-specific options. The table stores its event and command lists
    /// immediately after the counted property bag. None of these measured
    /// collections carries a handler.
    pub fn binding<'a>(
        self,
        record: &[&'a str],
        split: impl Fn(&'a str) -> Option<Vec<&'a str>>,
    ) -> Option<&'a str> {
        match (self, record) {
            (Self::Html37, ["32", _, _, _, "0", "15", ..]) if record.len() == 53 => {
                let options = split(record[39])?;
                if !matches!(options.as_slice(), ["2", _, _, _, _, "{0}"])
                    || split(record[40])? != self.events()
                {
                    return None;
                }
                record.get(11).copied()
            }
            (Self::Table42, ["49", _, _, _, "1", ..]) if record.len() == 116 => {
                // Wrapper 49 has an extra visibility tuple before the bag.
                let (_, end) = crate::form_table_counted_property_bag_bounds(&record[1..])?;
                let [events, commands, ..] = record.get(end.checked_add(1)?..)? else {
                    return None;
                };
                if split(events)? != self.events() || !self.command_set(&split(commands)?) {
                    return None;
                }
                record.get(12).copied()
            }
            (Self::Object46, ["33", _, _, _, "1", _, kind @ ("1" | "2"), ..])
                if record.len() == 56 =>
            {
                let options = split(record[40])?;
                let slot = match (*kind, options.first().copied(), options.len()) {
                    ("1", Some("11"), 20) => 12,
                    ("2", Some("32"), 62) => 36,
                    _ => return None,
                };
                if split(options[slot])? != self.events() || split(record[41])? != self.events() {
                    return None;
                }
                record.get(12).copied()
            }
            _ => None,
        }
    }
}
