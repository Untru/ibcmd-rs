//! Complete EnumValues framing from the shared reference descriptor writer.
//!
//! `ObjectParts::enum_values` writes `{{0,Header},0}` before compatibility
//! 8.5.1 and `{{1,Header,Color},0}` thereafter. The semantic color decoder
//! remains in the metadata model; this owner checks every frame boundary.

use anyhow::{Context, Result, ensure};

use super::{
    Coll,
    owned_form::{owner_collections, validate_header},
};
use crate::{brace::Brace, service_cache::ENUM_KIND};

pub fn enumeration_values(
    row: &Brace,
    with_color: bool,
    bound_templates: usize,
    bound_forms: usize,
) -> Result<&'static str> {
    const RECORD: usize = 0;
    const TAIL: usize = 1;
    const REVISION: usize = 0;
    const HEADER: usize = 1;
    const COLOR: usize = 2;
    const COLOR_VERSION: usize = 0;
    const COLOR_FORMAT: usize = 1;
    const COLOR_INDEX: usize = 2;
    const COLOR_KIND: usize = 3;
    let mut value_class = None;
    let collections = owner_collections(ENUM_KIND, row)?;
    ensure!(
        collections.len()
            == super::layout(ENUM_KIND)
                .context("enum schema is absent")?
                .collections
                .len(),
        "enumeration schema collections are incomplete"
    );
    for (class, content, values) in collections {
        if !matches!(content, Coll::EnumValues) {
            ensure!(
                match content {
                    Coll::Templates => values.len() == bound_templates,
                    Coll::Forms => values.len() == bound_forms,
                    _ => values.is_empty(),
                },
                "initial enumeration owned children are not implemented"
            );
            continue;
        }
        value_class = Some(class);
        for value in values {
            let fields = value
                .as_list()
                .context("enumeration value is not a record")?;
            ensure!(
                fields.len() == 2 && fields[TAIL].as_atom() == Some("0"),
                "enumeration value envelope differs"
            );
            let record = fields[RECORD]
                .as_list()
                .context("enumeration value payload is not a record")?;
            let expected = match record.first().and_then(Brace::as_atom) {
                Some("0") => 2,
                Some("1") => 3,
                _ => anyhow::bail!("unknown enumeration value revision"),
            };
            ensure!(
                record.len() == expected,
                "enumeration value record length differs"
            );
            ensure!(
                record[REVISION].as_atom() == Some(if with_color { "1" } else { "0" }),
                "enumeration value revision differs from configuration compatibility"
            );
            validate_header(&record[HEADER])?;
            if record[REVISION].as_atom() == Some("1") {
                let color = record[COLOR]
                    .as_list()
                    .context("enumeration color is not a record")?;
                ensure!(
                    color.len() == 4
                        && color[COLOR_VERSION].as_atom() == Some("4")
                        && color[COLOR_FORMAT].as_atom() == Some("4"),
                    "enumeration color framing differs"
                );
                let index = color[COLOR_INDEX]
                    .as_list()
                    .context("enumeration color index is not a record")?;
                ensure!(
                    index.len() == 1
                        && index[0]
                            .as_atom()
                            .and_then(|n| n.parse::<u8>().ok())
                            .is_some(),
                    "enumeration color index differs"
                );
                ensure!(
                    matches!(color[COLOR_KIND].as_atom(), Some("4" | "5")),
                    "enumeration color kind differs"
                );
            }
        }
    }
    value_class.context("enumeration schema has no values collection")
}
