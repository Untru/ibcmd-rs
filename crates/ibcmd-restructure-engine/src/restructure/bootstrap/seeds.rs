//! Serialize the portable, independently measured empty SI protocol model.

use std::collections::BTreeMap;

use ibcmd_restructure::service_cache::{
    CACHE_59274B8D, EMPTY_CACHE_LAYOUTS, EMPTY_XDTO_XML, GLOBAL_PROPERTY_IDS, TYPE_PATTERN_CLASS,
    TYPE_SET_ORDER,
};
pub use ibcmd_restructure::service_cache::{CACHE_ORDER, CONFIGURATION_CLASS};

use crate::metadata_model::brace::{Brace, NIL_UUID, serialize_row};
use crate::restructure::caches::plan::rows;
use crate::restructure::caches::type_sets::TypeSets;
use crate::restructure::caches::xdto_types::XdtoModel;

pub const REGISTRY: &str = rows::REGISTRY;

fn empty(version: i64, lists: usize) -> Vec<u8> {
    let mut fields = vec![Brace::num(version)];
    fields.extend((0..lists).map(|_| Brace::List(vec![Brace::num(0)])));
    serialize_row(&Brace::List(fields))
}

pub fn cache_rows() -> BTreeMap<&'static str, Vec<u8>> {
    let mut rows = EMPTY_CACHE_LAYOUTS
        .iter()
        .map(|layout| {
            (
                layout.file_name,
                empty(layout.format_tag, layout.empty_lists),
            )
        })
        .collect::<BTreeMap<_, _>>();
    rows.insert(
        CACHE_59274B8D,
        serialize_row(&Brace::List(vec![Brace::num(0), Brace::num(0)])),
    );
    let mut props = vec![
        Brace::num(1),
        Brace::atom(NIL_UUID),
        Brace::num(GLOBAL_PROPERTY_IDS.len() as i64),
    ];
    for property in GLOBAL_PROPERTY_IDS {
        props.push(Brace::atom(property));
        props.push(Brace::List(vec![
            Brace::str("#"),
            Brace::atom(TYPE_PATTERN_CLASS),
            Brace::List(vec![Brace::num(0), Brace::num(0)]),
        ]));
    }
    rows.insert(
        rows::HELP_PROPS,
        serialize_row(&Brace::List(vec![Brace::num(0), Brace::List(props)])),
    );
    rows.insert(
        rows::TYPE_SETS,
        TypeSets {
            sets: TYPE_SET_ORDER
                .iter()
                .map(|key| ((*key).into(), vec![]))
                .collect(),
        }
        .render(),
    );
    rows.insert(rows::XDTO, XdtoModel::from_xml(EMPTY_XDTO_XML).render());
    rows
}
