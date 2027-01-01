//! Scalar omission rules measured by the 8.3.27.2214 form slot oracle.
//! The table is a projection of form-oracle-slots-8.3.27.2214.json, controls
//! grouped by tag, property=default_xml. Numeric probes with a single zero
//! control_wire contribute property=0. No inferred boolean or enum defaults.
use std::collections::BTreeMap;
use std::sync::OnceLock;

pub fn form_overlay_default(tag: &str, property: &str) -> Option<&'static str> {
    type Defaults = BTreeMap<&'static str, BTreeMap<&'static str, &'static str>>;
    static TABLE: OnceLock<Defaults> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            include_str!("overlay-defaults.txt")
                .lines()
                .map(|line| {
                    let mut fields = line.split_ascii_whitespace();
                    let owner = fields.next().expect("control tag");
                    (
                        owner,
                        fields
                            .map(|field| field.split_once('=').expect("scalar default"))
                            .collect(),
                    )
                })
                .collect()
        })
        .get(tag)?
        .get(property)
        .copied()
}
