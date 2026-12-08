//! Platform 8.5.1 chart-record upgrade for MOXCEL spreadsheet templates.
//!
//! In 8.5.1, spreadsheet chart records inside `{{11},{74,...}}` upgrade from
//! revision `74` to revision `75` with eight automatic color tuples
//! `{4,4,{0},4}` appended.

const CHART_RECORD_LIMIT: usize = 16 * 1024 * 1024;
const CHART_FIXED_MEMBERS: usize = 97;
const AUTO_COLOR_V8_5_1: &str = "{4,4,{0},4}";

enum BraceNode<'a> {
    Leaf(&'a str),
    List(Vec<BraceNode<'a>>),
}

fn find_tuple_end(bytes: &[u8], start: usize, max_len: usize) -> Option<usize> {
    if *bytes.get(start)? != b'{' {
        return None;
    }
    let limit = start.saturating_add(max_len).min(bytes.len());
    let mut depth = 0usize;
    let mut index = start;
    while index < limit {
        match bytes[index] {
            b'"' => {
                index += 1;
                while index < limit {
                    if bytes[index] == b'"' {
                        if bytes.get(index + 1) == Some(&b'"') {
                            index += 2;
                            continue;
                        }
                        break;
                    }
                    index += 1;
                }
                if index >= limit {
                    return None;
                }
            }
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index + 1);
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

fn parse_list<'a>(
    text: &'a str,
    bytes: &[u8],
    start: usize,
) -> Result<(BraceNode<'a>, usize), String> {
    let mut items = Vec::new();
    let mut index = start + 1;
    let mut leaf_start = index;
    let mut pending_leaf = true;
    while index < bytes.len() {
        match bytes[index] {
            b'"' => {
                index += 1;
                loop {
                    match bytes.get(index) {
                        Some(b'"') if bytes.get(index + 1) == Some(&b'"') => index += 2,
                        Some(b'"') => {
                            index += 1;
                            break;
                        }
                        Some(_) => index += 1,
                        None => return Err("chart record has an unterminated string".to_owned()),
                    }
                }
            }
            b'{' => {
                let (node, end) = parse_list(text, bytes, index)?;
                items.push(node);
                pending_leaf = false;
                index = end;
                leaf_start = index;
            }
            b',' => {
                if pending_leaf {
                    items.push(BraceNode::Leaf(text[leaf_start..index].trim()));
                } else if !text[leaf_start..index].trim().is_empty() {
                    return Err(
                        "chart record has text between a tuple and its separator".to_owned()
                    );
                }
                index += 1;
                leaf_start = index;
                pending_leaf = true;
            }
            b'}' => {
                if pending_leaf {
                    let leaf = text[leaf_start..index].trim();
                    if !leaf.is_empty() || !items.is_empty() {
                        items.push(BraceNode::Leaf(leaf));
                    }
                } else if !text[leaf_start..index].trim().is_empty() {
                    return Err(
                        "chart record has text between a tuple and its closing brace".to_owned(),
                    );
                }
                return Ok((BraceNode::List(items), index + 1));
            }
            _ => index += 1,
        }
    }
    Err("chart record has an unterminated tuple".to_owned())
}

fn emit_node(node: &BraceNode<'_>, out: &mut String) {
    match node {
        BraceNode::Leaf(leaf) => out.push_str(leaf),
        BraceNode::List(items) => {
            out.push('{');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                emit_node(item, out);
            }
            out.push('}');
        }
    }
}

/// Upgrades 8.3.27 `{74,...}` chart records inside a MOXCEL spreadsheet body
/// (`{{11},{74,...}}`) to the 8.5.1 `{75,...}` layout with eight automatic
/// colours appended.
pub fn up_convert_chart_records_8_5_1(text: &str) -> Result<String, String> {
    let mut out = String::with_capacity(text.len() + 256);
    let mut cursor = 0;
    let mut search = 0;
    while let Some(relative) = text[search..].find("{11},") {
        let at = search + relative + "{11},".len();
        search = at;
        let start = at + (text[at..].len() - text[at..].trim_start().len());
        if !text[start..].starts_with("{74,") {
            continue;
        }
        let end = find_tuple_end(text.as_bytes(), start, CHART_RECORD_LIMIT)
            .ok_or_else(|| "a chart record does not close".to_owned())?;
        let slice = &text[start..end];
        let (BraceNode::List(mut members), parsed_end) = parse_list(slice, slice.as_bytes(), 0)?
        else {
            return Err("a chart record is not a tuple".to_owned());
        };
        if parsed_end != slice.len() {
            return Err("a chart record has trailing bytes".to_owned());
        }
        if members.len() < CHART_FIXED_MEMBERS {
            return Err(format!(
                "a chart record `{{74,...}}` carries {} members, fewer than {CHART_FIXED_MEMBERS}",
                members.len()
            ));
        }
        members[0] = BraceNode::Leaf("75");
        for _ in 0..8 {
            members.push(BraceNode::Leaf(AUTO_COLOR_V8_5_1));
        }
        out.push_str(&text[cursor..start]);
        emit_node(&BraceNode::List(members), &mut out);
        cursor = end;
        search = end;
    }
    out.push_str(&text[cursor..]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrades_v74_chart_record_to_v75_with_eight_auto_colors() {
        let mut fields = vec!["74"];
        fields.resize(97, "0");
        let input = format!("{{prefix,{{11}},{{{}}},suffix}}", fields.join(","));
        let upgraded = up_convert_chart_records_8_5_1(&input).expect("upgrade");
        assert!(upgraded.starts_with("{prefix,{11},{75,"));
        let expected_tail = format!(",{AUTO_COLOR_V8_5_1}").repeat(8);
        assert!(upgraded.ends_with(&format!("{expected_tail}}},suffix}}")));
    }

    #[test]
    fn refuses_short_v74_chart_record() {
        let input = "{{11},{74,1,2,3}}";
        let err = up_convert_chart_records_8_5_1(input).unwrap_err();
        assert!(err.contains("fewer than 97"), "{err}");
    }
}
