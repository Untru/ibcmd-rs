//! `Configuration` V79 (`1C:Enterprise 8.5.4` / `XML 2.22`) four-slot tuple tail
//! (slots 77..81):
//! - slot 77: `DefaultExtensionPropertyCheckAction` (`0=Error, 1=Warning, 2=Ignore, 3=Auto`)
//! - slot 78: `ActionOnExtendedConfigurationObjectsMissing` map (`103..=100`)
//! - slot 79: `TypeReductionByConfigurationExtensionMode` (`0=TransformValues, 1=DeleteData, 2=Deny`)
//! - slot 80: `DynamicDataRestructuringUseMode` (`0=Use, 1=DontUse`)

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, anyhow, bail};
use ibcmd_format_schema::configuration::{
    DYNAMIC_DATA_RESTRUCTURING_USE_MODE_VALUES, EXTENDED_OBJECTS_MISSING_WIRE_SLOTS,
    EXTENDED_OBJECTS_MISSING_XML_ORDER, F_ACTION_ON_EXTENDED_OBJECTS_MISSING,
    F_DEFAULT_EXTENSION_PROPERTY_CHECK_ACTION, F_DYNAMIC_DATA_RESTRUCTURING_USE_MODE,
    F_TYPE_REDUCTION_BY_CONFIGURATION_EXTENSION_MODE,
    TYPE_REDUCTION_BY_CONFIGURATION_EXTENSION_MODE_VALUES, V79,
};
use ibcmd_format_schema::configuration_root::V79_OPTION_CLASS;
use ibcmd_format_schema::md_object::ACTION_ON_CONFIGURATION_OBJECT_MISSING_VALUES;
use ibcmd_restructure::brace::{Brace, parse_row_strict};
use ibcmd_restructure::brace_list;

/// Decoded values of the four 8.5.4 (`V79`) Configuration tuple tail slots (indices 77..81).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct V79Tail {
    /// Slot 77: `DefaultExtensionPropertyCheckAction` (`0=Error, 1=Warning, 2=Ignore, 3=Auto`).
    pub default_property_check_action: i64,
    /// Slot 78: `ActionOnExtendedConfigurationObjectsMissing` in wire key order `[103, 102, 101, 100]`
    /// (`ExtendedObject`, `CheckedObject`, `NotifiedObject`, `AdoptedObject`).
    pub missing_objects_actions: [i64; 4],
    /// Slot 79: `TypeReductionByConfigurationExtensionMode` (`0=TransformValues, 1=DeleteData, 2=Deny`).
    pub type_reduction_mode: i64,
    /// Slot 80: `DynamicDataRestructuringUseMode` (`0=Use, 1=DontUse`).
    pub dynamic_restructuring_use_mode: i64,
}

impl V79Tail {
    /// Measured 8.5.4 defaults for an ordinary configuration (`DynamicDataRestructuringUseMode=DontUse`).
    pub const fn default_for(extension: bool, compatibility: u32) -> Self {
        Self {
            default_property_check_action: 1,
            missing_objects_actions: [0, 0, 1, 1],
            type_reduction_mode: 0,
            dynamic_restructuring_use_mode: if extension && compatibility >= 80504 {
                0
            } else {
                1
            },
        }
    }

    pub fn encode(self) -> [Brace; 4] {
        let mut options = vec![Brace::num(EXTENDED_OBJECTS_MISSING_WIRE_SLOTS.len() as i64)];
        for ((key, _, _), value) in EXTENDED_OBJECTS_MISSING_WIRE_SLOTS
            .iter()
            .zip(self.missing_objects_actions)
        {
            options.push(brace_list![
                brace_list![Brace::str("N"), Brace::num(*key)],
                brace_list![
                    Brace::str("#"),
                    Brace::uuid(V79_OPTION_CLASS),
                    brace_list![Brace::uuid(V79_OPTION_CLASS), Brace::num(value)]
                ],
            ]);
        }
        [
            Brace::num(self.default_property_check_action),
            Brace::List(options),
            Brace::num(self.type_reduction_mode),
            Brace::num(self.dynamic_restructuring_use_mode),
        ]
    }

    pub fn dynamic_restructuring_xml(self) -> Option<&'static str> {
        let code = self.dynamic_restructuring_use_mode.to_string();
        let entry = DYNAMIC_DATA_RESTRUCTURING_USE_MODE_VALUES.from_brace(&code)?;
        (self.dynamic_restructuring_use_mode == 0)
            .then_some(entry.xml)
            .flatten()
    }
}

/// Property names that are only valid on `XML 2.22` (`V79`).
pub const V79_ONLY_PROPERTIES: &[&str] = &[
    F_DEFAULT_EXTENSION_PROPERTY_CHECK_ACTION.0,
    F_ACTION_ON_EXTENDED_OBJECTS_MISSING.0,
    F_TYPE_REDUCTION_BY_CONFIGURATION_EXTENSION_MODE.0,
    F_DYNAMIC_DATA_RESTRUCTURING_USE_MODE.0,
];

/// Parses and validates the four-member `V79` tail (`tuple[77..81]`).
pub fn parse_v79_tail(slice: &[Brace]) -> Result<V79Tail> {
    if slice.len() != 4 {
        bail!("V79 tail requires 4 slots, found {}", slice.len());
    }
    let parse_code = |node: &Brace, max: i64, label: &str| -> Result<i64> {
        let code = node
            .as_atom()
            .and_then(|s| s.parse::<i64>().ok())
            .ok_or_else(|| anyhow!("invalid {label} in V79 tail"))?;
        if !(0..=max).contains(&code) {
            bail!("unsupported {label} code {code} in V79 tail");
        }
        Ok(code)
    };
    let default_property_check_action =
        parse_code(&slice[0], 3, F_DEFAULT_EXTENSION_PROPERTY_CHECK_ACTION.0)?;
    let options = slice[1]
        .as_list()
        .ok_or_else(|| anyhow!("V79 slot 78 is not a list"))?;
    if options.len() != 5 || options[0].as_atom() != Some("4") {
        bail!("V79 slot 78 must hold 4 entries");
    }
    let mut missing_objects_actions = [0i64; 4];
    for (idx, ((expected_key, _, _), entry)) in EXTENDED_OBJECTS_MISSING_WIRE_SLOTS
        .iter()
        .zip(&options[1..])
        .enumerate()
    {
        let pair = entry
            .as_list()
            .ok_or_else(|| anyhow!("V79 slot 78 entry is not a list"))?;
        if pair.len() != 2 {
            bail!("V79 slot 78 entry has wrong arity");
        }
        let key_pair = pair[0]
            .as_list()
            .ok_or_else(|| anyhow!("V79 slot 78 key is not a list"))?;
        if key_pair.len() != 2
            || key_pair[0].as_str() != Some("N")
            || key_pair[1].as_atom().and_then(|s| s.parse::<i64>().ok()) != Some(*expected_key)
        {
            bail!("V79 slot 78 key mismatch at entry {idx}");
        }
        let val_wrap = pair[1]
            .as_list()
            .ok_or_else(|| anyhow!("V79 slot 78 value wrapper is not a list"))?;
        if val_wrap.len() != 3
            || val_wrap[0].as_str() != Some("#")
            || val_wrap[1].as_atom() != Some(V79_OPTION_CLASS)
        {
            bail!("V79 slot 78 value wrapper mismatch at entry {idx}");
        }
        let inner = val_wrap[2]
            .as_list()
            .ok_or_else(|| anyhow!("V79 slot 78 inner value is not a list"))?;
        if inner.len() != 2 || inner[0].as_atom() != Some(V79_OPTION_CLASS) {
            bail!("V79 slot 78 inner class mismatch at entry {idx}");
        }
        missing_objects_actions[idx] =
            parse_code(&inner[1], 3, F_ACTION_ON_EXTENDED_OBJECTS_MISSING.0)?;
    }
    let type_reduction_mode = parse_code(
        &slice[2],
        2,
        F_TYPE_REDUCTION_BY_CONFIGURATION_EXTENSION_MODE.0,
    )?;
    let dynamic_restructuring_use_mode =
        parse_code(&slice[3], 1, F_DYNAMIC_DATA_RESTRUCTURING_USE_MODE.0)?;
    Ok(V79Tail {
        default_property_check_action,
        missing_objects_actions,
        type_reduction_mode,
        dynamic_restructuring_use_mode,
    })
}

/// Encodes the `V79` tail from optional XML property texts and `ActionOnExtendedConfigurationObjectsMissing`
/// child `(local_name, text)` pairs.
pub fn encode_v79_tail_from_xml<'a>(
    default_check: Option<&str>,
    missing_children: Option<&[(&'a str, &'a str)]>,
    type_reduction: Option<&str>,
    dynamic_restructuring: Option<&str>,
    extension: bool,
    compatibility: u32,
) -> Result<[Brace; 4]> {
    let parse_action = |value: &str, property: &str| -> Result<i64> {
        ACTION_ON_CONFIGURATION_OBJECT_MISSING_VALUES
            .from_xml(Some(value.trim()))
            .and_then(|entry| entry.brace.parse::<i64>().ok())
            .ok_or_else(|| anyhow!("Configuration.{property} has unsupported value `{value}`"))
    };

    let mut tail = V79Tail::default_for(extension, compatibility);

    if let Some(text) = default_check
        && !text.trim().is_empty()
    {
        tail.default_property_check_action =
            parse_action(text, F_DEFAULT_EXTENSION_PROPERTY_CHECK_ACTION.0)?;
    }

    if let Some(children) = missing_children {
        let mut seen = BTreeSet::new();
        for &(tag, text) in children {
            let Some(pos) = EXTENDED_OBJECTS_MISSING_WIRE_SLOTS
                .iter()
                .position(|(_, known, _)| *known == tag)
            else {
                bail!(
                    "Configuration.{} has unknown child <{tag}>",
                    F_ACTION_ON_EXTENDED_OBJECTS_MISSING.0
                );
            };
            if !seen.insert(pos) {
                bail!(
                    "Configuration.{} duplicates <{tag}>",
                    F_ACTION_ON_EXTENDED_OBJECTS_MISSING.0
                );
            }
            tail.missing_objects_actions[pos] =
                parse_action(text, F_ACTION_ON_EXTENDED_OBJECTS_MISSING.0)?;
        }
    }

    if let Some(text) = type_reduction
        && !text.trim().is_empty()
    {
        tail.type_reduction_mode = TYPE_REDUCTION_BY_CONFIGURATION_EXTENSION_MODE_VALUES
            .from_xml(Some(text.trim()))
            .and_then(|entry| entry.brace.parse::<i64>().ok())
            .ok_or_else(|| {
                anyhow!(
                    "Configuration.{} has unsupported value `{text}`",
                    F_TYPE_REDUCTION_BY_CONFIGURATION_EXTENSION_MODE.0
                )
            })?;
    }

    if let Some(text) = dynamic_restructuring
        && !text.trim().is_empty()
    {
        tail.dynamic_restructuring_use_mode = DYNAMIC_DATA_RESTRUCTURING_USE_MODE_VALUES
            .from_xml(Some(text.trim()))
            .and_then(|entry| entry.brace.parse::<i64>().ok())
            .ok_or_else(|| {
                anyhow!(
                    "Configuration.{} has unsupported value `{text}`",
                    F_DYNAMIC_DATA_RESTRUCTURING_USE_MODE.0
                )
            })?;
    }

    Ok(tail.encode())
}

/// Renders the three 8.5.4 (`XML 2.22`) extension-root resilience properties from a raw
/// Configuration tuple's serialized brace fields (or their measured 8.5.4 defaults for pre-V79 tuples).
pub fn extension_v79_resilience_xml(fields: &[String]) -> Result<String> {
    let tail = if fields.len() == V79.arity {
        let joined = format!("{{{}}}", fields[77..81].join(","));
        let node = parse_row_strict(joined.as_bytes())?;
        let slice = node
            .as_list()
            .ok_or_else(|| anyhow!("invalid V79 tail tuple"))?;
        parse_v79_tail(slice)?
    } else {
        V79Tail::default_for(true, 80504)
    };

    let action_name = |code: i64, label: &str| -> Result<&'static str> {
        let code_str = code.to_string();
        ACTION_ON_CONFIGURATION_OBJECT_MISSING_VALUES
            .from_brace(&code_str)
            .and_then(|entry| entry.xml)
            .ok_or_else(|| anyhow!("unsupported {label} `{code}`"))
    };
    let check_xml = action_name(
        tail.default_property_check_action,
        F_DEFAULT_EXTENSION_PROPERTY_CHECK_ACTION.0,
    )?;
    let reduction_str = tail.type_reduction_mode.to_string();
    let reduction_xml = TYPE_REDUCTION_BY_CONFIGURATION_EXTENSION_MODE_VALUES
        .from_brace(&reduction_str)
        .and_then(|entry| entry.xml)
        .ok_or_else(|| {
            anyhow!(
                "unsupported {} `{}`",
                F_TYPE_REDUCTION_BY_CONFIGURATION_EXTENSION_MODE.0,
                tail.type_reduction_mode
            )
        })?;

    let mut missing_by_key = BTreeMap::new();
    for (&(key, _, _), &code) in EXTENDED_OBJECTS_MISSING_WIRE_SLOTS
        .iter()
        .zip(&tail.missing_objects_actions)
    {
        missing_by_key.insert(
            key,
            action_name(code, F_ACTION_ON_EXTENDED_OBJECTS_MISSING.0)?,
        );
    }

    let mut xml = String::new();
    xml.push_str(&format!(
        "\t\t\t<{tag}>{check_xml}</{tag}>\r\n",
        tag = F_DEFAULT_EXTENSION_PROPERTY_CHECK_ACTION.0
    ));
    xml.push_str(&format!(
        "\t\t\t<{tag}>{reduction_xml}</{tag}>\r\n",
        tag = F_TYPE_REDUCTION_BY_CONFIGURATION_EXTENSION_MODE.0
    ));
    xml.push_str(&format!(
        "\t\t\t<{tag}>\r\n",
        tag = F_ACTION_ON_EXTENDED_OBJECTS_MISSING.0
    ));
    for &(key, tag) in EXTENDED_OBJECTS_MISSING_XML_ORDER {
        let value = missing_by_key.get(&key).ok_or_else(|| {
            anyhow!(
                "missing key {key} in {}",
                F_ACTION_ON_EXTENDED_OBJECTS_MISSING.0
            )
        })?;
        xml.push_str(&format!("\t\t\t\t<xr:{tag}>{value}</xr:{tag}>\r\n"));
    }
    xml.push_str(&format!(
        "\t\t\t</{tag}>\r\n",
        tag = F_ACTION_ON_EXTENDED_OBJECTS_MISSING.0
    ));
    Ok(xml)
}
