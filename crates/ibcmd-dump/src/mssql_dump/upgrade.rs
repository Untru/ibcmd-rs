//! Compatibility spelling of stored Configuration section identities.
//! Metadata descriptor revisions are read as stored by their schema codecs.

fn is_uuid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

/// The configuration root record `uuid` with its sections' object identities
/// `{0,0,<id>}` in the current spelling `{1,0,<id>}`, or `None`.
///
/// A root saved by an older platform (compatibility 8.3.9, container
/// version 216) spells them `{0,0,…}`; the platform's own dump of it names
/// the same ids as `<xr:ObjectId>` (and every root 8.3.27 writes spells them
/// `{1,0,…}`).
pub(super) fn upgrade_record_by_shape(text: &str, uuid: &str) -> Option<String> {
    let body = text.trim_start_matches('\u{feff}').trim_start();
    let rest = body.strip_prefix("{2,")?.trim_start();
    let rest = rest.strip_prefix('{')?.trim_start();
    if !rest.starts_with(uuid) || !rest[uuid.len()..].trim_start().starts_with('}') {
        return None;
    }
    const OLD: &str = "{0,0,";
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    let mut from = 0;
    while let Some(found) = text[from..].find(OLD) {
        let at = from + found;
        from = at + OLD.len();
        let id_end = from + 36;
        if text.get(from..id_end).is_some_and(is_uuid) && text.as_bytes().get(id_end) == Some(&b'}')
        {
            out.push_str(&text[done..at]);
            out.push_str("{1,0,");
            done = from;
        }
    }
    if done == 0 {
        return None;
    }
    out.push_str(&text[done..]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_attribute_wrappers_inside_comments_stay_unchanged() {
        let body = "{888744e1-b616-11d4-9436-004095e12fc7,1,{{6,{27,c},0,1},0}}";
        let comment = format!(r#"{{1,"prefix ""quoted"" {body}"}}"#);
        assert_eq!(upgrade_record_by_shape(&comment, U), None);
        let actual = format!("{{x,{comment},{body}}}");
        assert_eq!(upgrade_record_by_shape(&actual, U), None);
    }

    fn plan(tag: &str, count: usize) -> String {
        let owner = std::iter::once(tag.to_string())
            .chain((1..count).map(|index| format!("{{\"a,}}\",{index}}}")))
            .collect::<Vec<_>>()
            .join(",\r\n");
        format!("{{1,\r\n{{{owner}}},5,{{a}},{{b}},{{c}},{{d}},{{e}}}}")
    }

    const U: &str = "0133535f-082a-4e61-a891-4b939fd004a0";

    #[test]
    fn application_owners_are_left_as_stored_for_schema_decoding() {
        for (kind, tag, size) in [
            ("Subsystem", "20", 8),
            ("Subsystem", "21", 8),
            ("Subsystem", "21", 9),
            ("Subsystem", "22", 9),
            ("ExchangePlan", "35", 48),
            ("ExchangePlan", "35", 49),
            ("ExchangePlan", "36", 50),
            ("ExchangePlan", "37", 51),
            ("DocumentJournal", "25", 17),
            ("Enum", "19", 20),
            ("Enum", "18", 19),
            ("ChartOfCharacteristicTypes", "32", 56),
            ("BusinessProcess", "29", 47),
            ("DataProcessor", "16", 12),
        ] {
            let row = plan(tag, size);
            assert_eq!(upgrade_record_by_shape(&row, U), None, "{kind} rev {tag}");
        }
    }
}
