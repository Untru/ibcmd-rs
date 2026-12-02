use crate::language_code;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

/// One independently selectable part of interface translation.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum InterfacePart {
    Captions,
    Nstr,
}

impl InterfacePart {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Captions => "captions",
            Self::Nstr => "nstr",
        }
    }
}

impl FromStr for InterfacePart {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "captions" => Ok(Self::Captions),
            "nstr" => Ok(Self::Nstr),
            _ => Err(format!(
                "unknown interface part {value:?} (expected captions or nstr)"
            )),
        }
    }
}

const ALL_PARTS: &[InterfacePart] = &[InterfacePart::Captions, InterfacePart::Nstr];

/// A validated per-language selection. Unspecified languages use both parts.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct InterfaceSelection(BTreeMap<String, Vec<InterfacePart>>);

impl InterfaceSelection {
    pub fn new(
        target_languages: &[String],
        requested: BTreeMap<String, Vec<InterfacePart>>,
    ) -> Result<Self, String> {
        let targets = target_languages
            .iter()
            .map(|language| language.to_ascii_lowercase())
            .collect::<BTreeSet<_>>();
        let mut selection = BTreeMap::new();
        for (language, mut parts) in requested {
            let language = language.to_ascii_lowercase();
            if !language_code(&language) || !targets.contains(&language) {
                return Err(format!(
                    "interface parts language {language:?} is not a configured target"
                ));
            }
            if parts.is_empty() {
                return Err(format!("interface parts for {language:?} are empty"));
            }
            parts.sort_unstable();
            if parts.windows(2).any(|pair| pair[0] == pair[1]) {
                return Err(format!("duplicate interface part for {language:?}"));
            }
            if selection.insert(language.clone(), parts).is_some() {
                return Err(format!("duplicate interface parts for {language:?}"));
            }
        }
        Ok(Self(selection))
    }

    pub fn targets_for<'a>(&self, targets: &[&'a str], part: InterfacePart) -> Vec<&'a str> {
        targets
            .iter()
            .copied()
            .filter(|language| self.parts_for(language).contains(&part))
            .collect()
    }

    pub(crate) fn describe(&self, targets: &[&str]) -> BTreeMap<String, Vec<InterfacePart>> {
        targets
            .iter()
            .map(|language| (language.to_string(), self.parts_for(language).to_vec()))
            .collect()
    }

    fn parts_for(&self, language: &str) -> &[InterfacePart] {
        self.0
            .get(&language.to_ascii_lowercase())
            .map_or(ALL_PARTS, Vec::as_slice)
    }
}
