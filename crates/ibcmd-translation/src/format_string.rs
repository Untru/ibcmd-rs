use std::borrow::Cow;

/// Internalize format parameters recognized by Language Tool's FormatUtils.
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
        let parameter = key.to_uppercase();
        let replacement = match parameter.as_str() {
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
            "ДФ" => Some("DF"),
            "ДЛФ" => Some("DLF"),
            _ => None,
        };
        let start = value.len() - field.len();
        if let Some(replacement) = replacement {
            output.push_str(&value[copied..start]);
            output.push_str(replacement);
            copied = start + key.len();
        }
        if matches!(parameter.as_str(), "ДФ" | "DF" | "ДЛФ" | "DLF") {
            let raw = &field[equals + 1..equals + 1 + end];
            let raw = raw.strip_suffix(';').unwrap_or(raw);
            let trimmed = raw.trim_start();
            let offset = start + equals + 1 + raw.len() - trimmed.len();
            let mask = trimmed.trim_end();
            let local_date = matches!(parameter.as_str(), "ДЛФ" | "DLF");
            if let Some(replacement) = english_date_value(mask, local_date) {
                output.push_str(&value[copied..offset]);
                output.push_str(&replacement);
                copied = offset + mask.len();
            }
        }
        remaining = &field[equals + 1 + end..];
    }
    if copied == 0 {
        return Cow::Borrowed(value);
    }
    output.push_str(&value[copied..]);
    Cow::Owned(output)
}

fn english_date_value(raw: &str, local_date: bool) -> Option<String> {
    let quote = raw.chars().next().filter(|c| matches!(c, '\'' | '"'));
    let value = if let Some(quote) = quote {
        let doubled = format!("{quote}{quote}");
        Cow::Owned(raw[1..raw.len() - 1].replace(&doubled, &quote.to_string()))
    } else {
        Cow::Borrowed(raw)
    };
    let translated = if local_date {
        match value.as_ref() {
            "Д" => "D",
            "ДД" => "DD",
            "В" => "T",
            "ДВ" => "DT",
            "ДДВ" => "DDT",
            _ => return None,
        }
        .to_owned()
    } else {
        english_date_mask(&value)
    };
    if translated == value.as_ref() {
        return None;
    }
    Some(match quote {
        Some(quote) => {
            let doubled = format!("{quote}{quote}");
            format!("{quote}{}{quote}", translated.replace(quote, &doubled))
        }
        None => translated,
    })
}

fn english_date_mask(value: &str) -> String {
    let mut single_quote = false;
    let mut double_quote = false;
    let mut adjacent_double = false;
    value
        .chars()
        .map(|character| {
            if character == '\'' && !double_quote {
                single_quote = !single_quote;
                return character;
            }
            if character == '"' && !single_quote {
                if !adjacent_double {
                    double_quote = !double_quote;
                }
                adjacent_double = !adjacent_double;
                return character;
            }
            adjacent_double = false;
            if single_quote || double_quote {
                return character;
            }
            match character {
                'д' => 'd',
                'М' => 'M',
                'к' => 'q',
                'г' => 'y',
                'ч' => 'h',
                'Ч' => 'H',
                'м' => 'm',
                'с' => 's',
                'в' => 't',
                _ => character,
            }
        })
        .collect()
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
    fn malformed_payloads_are_unmodified() {
        for value in ["ЧДЦ=2; ЧН='unclosed", "ЧДЦ=2; invalid", "ДФ='"] {
            assert_eq!(english_format_keys(value), value);
        }
    }

    #[test]
    fn internalizes_date_parameters_and_preserves_mask_literals() {
        for (input, expected) in [
            ("ДФ=ЧЧ:мм; ДЛФ=ДДВ", "DF=HH:mm; DLF=DDT"),
            ("ДФ=dd.MM.yyyy", "DF=dd.MM.yyyy"),
            ("ДЛФ=D", "DLF=D"),
            ("ДФ='дд; мм'", "DF='dd; mm'"),
            ("ДФ='дд ''день'' ММ'", "DF='dd ''день'' MM'"),
            (r#"ДФ="дд ""мм"" ММ""#, r#"DF="dd ""мм"" MM""#),
            ("DF=д/М/к/г ч:м:с в", "DF=d/M/q/y h:m:s t"),
            ("  ДЛФ = 'ДВ' ; ЧДЦ=2", "  DLF = 'DT' ; NFD=2"),
        ] {
            assert_eq!(english_format_keys(input), expected, "{input}");
        }
    }
}
