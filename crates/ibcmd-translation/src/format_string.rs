use std::borrow::Cow;

/// Internalize keys whose values pass through Language Tool's FormatUtils.
/// Date masks and enumerated value codecs have separate conversion rules.
pub(crate) fn english_format_keys(value: &str) -> Cow<'_, str> {
    let mut remaining = value;
    let mut output = String::new();
    let mut copied = 0;

    while !remaining.trim_start().is_empty() {
        let field = remaining.trim_start();
        let Some(equals) = field.find('=') else {
            return Cow::Borrowed(value);
        };
        let key = field[..equals].trim_end();
        if key.is_empty() || !key.chars().all(|c| c.is_alphanumeric() || c == '_') {
            return Cow::Borrowed(value);
        }
        let Some(end) = format_value_end(&field[equals + 1..]) else {
            return Cow::Borrowed(value);
        };
        // These pairs are FormatStringParameter locale names, as used by
        // FormatInternalizeTokenProvider. The values are 1C format syntax.
        let replacement = match key.to_uppercase().as_str() {
            "Л" => Some("L"),
            "ЧЦ" => Some("ND"),
            "ЧДЦ" => Some("NFD"),
            "ЧС" => Some("NS"),
            "ЧРД" => Some("NDS"),
            "ЧРГ" => Some("NGS"),
            "ЧН" => Some("NZ"),
            "ЧВН" => Some("NLZ"),
            "ЧГ" => Some("NG"),
            "ЧО" => Some("NN"),
            "БЛ" => Some("BF"),
            "БИ" => Some("BT"),
            _ => None,
        };
        if let Some(replacement) = replacement {
            let start = value.len() - field.len();
            output.push_str(&value[copied..start]);
            output.push_str(replacement);
            copied = start + key.len();
        }
        remaining = &field[equals + 1 + end..];
    }
    if copied == 0 {
        return Cow::Borrowed(value);
    }
    output.push_str(&value[copied..]);
    Cow::Owned(output)
}

/// Include the separator in the consumed range. Quoted values can contain
/// semicolons and doubled quote escapes, and are copied byte for byte.
fn format_value_end(value: &str) -> Option<usize> {
    let trimmed = value.trim_start();
    let Some(quote @ (b'\'' | b'"')) = trimmed.as_bytes().first().copied() else {
        return Some(value.find(';').map_or(value.len(), |index| index + 1));
    };
    let mut bytes = trimmed.bytes().enumerate().skip(1).peekable();
    while let Some((index, byte)) = bytes.next() {
        if byte != quote {
            continue;
        }
        if bytes
            .peek()
            .is_some_and(|(_, following)| *following == quote)
        {
            bytes.next();
            continue;
        }
        let suffix = trimmed[index + 1..].trim_start();
        if suffix.is_empty() {
            return Some(value.len());
        }
        return suffix
            .starts_with(';')
            .then_some(value.len() - suffix.len() + 1);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_and_separate_date_payloads_are_unmodified() {
        for value in ["ЧДЦ=2; ЧН='unclosed", "ЧДЦ=2; invalid", "ДФ='дд; мм'"] {
            assert_eq!(english_format_keys(value), value);
        }
    }
}
