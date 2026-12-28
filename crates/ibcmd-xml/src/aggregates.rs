//! Designer XML serializer for `AccumulationRegister` `Ext/Aggregates.xml`.

use std::collections::BTreeMap;

/// Resolved aggregate definition ready for Designer XML emission.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AccumulationRegisterAggregateSpec<'a> {
    pub id: &'a str,
    pub use_code: i64,
    pub periodicity_code: i64,
    pub dimensions: &'a [(String, bool)],
}

fn aggregate_use_token(code: i64) -> Option<&'static str> {
    match code {
        0 => Some("Auto"),
        1 => Some("Always"),
        _ => None,
    }
}

fn aggregate_periodicity_token(code: i64) -> Option<&'static str> {
    match code {
        0 => Some("Nonperiodical"),
        1 => Some("Auto"),
        2 => Some("Day"),
        3 => Some("Month"),
        4 => Some("Quarter"),
        5 => Some("HalfYear"),
        6 => Some("Year"),
        _ => None,
    }
}

fn escape_xml_attr(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

/// Formats `Ext/Aggregates.xml` using canonical 1C Designer XML layout
/// (including self-closing `<Dimensions/>` when an aggregate lists no dimensions).
pub fn format_accumulation_register_aggregates_xml(
    aggregates: &[AccumulationRegisterAggregateSpec<'_>],
    register_name: &str,
    field_refs: &BTreeMap<String, String>,
) -> Result<String, String> {
    let mut xml = String::from(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<AccumulationRegisterAggregates xmlns=\"http://v8.1c.ru/8.3/xcf/extrnprops\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\r\n",
    );
    for aggregate in aggregates {
        let use_token = aggregate_use_token(aggregate.use_code).ok_or_else(|| {
            format!(
                "unsupported accumulation register aggregate Use code {}",
                aggregate.use_code
            )
        })?;
        let periodicity_token = aggregate_periodicity_token(aggregate.periodicity_code)
            .ok_or_else(|| {
                format!(
                    "unsupported accumulation register aggregate Periodicity code {}",
                    aggregate.periodicity_code
                )
            })?;
        xml.push_str(&format!(
            "\t<Aggregate id=\"{}\">\r\n\
\t\t<Use>{}</Use>\r\n\
\t\t<Periodicity>{}</Periodicity>\r\n",
            aggregate.id, use_token, periodicity_token
        ));
        if aggregate.dimensions.is_empty() {
            xml.push_str("\t\t<Dimensions/>\r\n\t</Aggregate>\r\n");
        } else {
            xml.push_str("\t\t<Dimensions>\r\n");
            for (dimension_uuid, included) in aggregate.dimensions {
                let dimension_name = field_refs.get(dimension_uuid).ok_or_else(|| {
                    format!("unknown accumulation register aggregate dimension {dimension_uuid}")
                })?;
                xml.push_str(&format!(
                    "\t\t\t<Dimension ref=\"AccumulationRegister.{}.Dimension.{}\">{}</Dimension>\r\n",
                    escape_xml_attr(register_name),
                    escape_xml_attr(dimension_name),
                    included
                ));
            }
            xml.push_str("\t\t</Dimensions>\r\n\t</Aggregate>\r\n");
        }
    }
    xml.push_str("</AccumulationRegisterAggregates>");
    Ok(xml)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_aggregate_dimensions_use_self_closing_tag() {
        let specs = [AccumulationRegisterAggregateSpec {
            id: "11111111-1111-4111-8111-111111111111",
            use_code: 0,
            periodicity_code: 1,
            dimensions: &[],
        }];
        let xml =
            format_accumulation_register_aggregates_xml(&specs, "Sales", &BTreeMap::new()).unwrap();
        assert!(xml.contains("\t\t<Dimensions/>\r\n\t</Aggregate>\r\n"));
        assert!(!xml.contains("<Dimensions>\r\n\t\t</Dimensions>"));
    }
}
