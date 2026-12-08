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
        let start = value.len() - field.len();
        let raw = &field[equals + 1..equals + 1 + end];
        let raw = raw.strip_suffix(';').unwrap_or(raw);
        let trimmed = raw.trim_start();
        let argument = trimmed.trim_end();
        if let Some((english_name, english_value)) = english_parameter(key, argument) {
            if english_name != key {
                output.push_str(&value[copied..start]);
                output.push_str(english_name);
                copied = start + key.len();
            }
            if let Some(replacement) = english_value {
                let offset = start + equals + 1 + raw.len() - trimmed.len();
                output.push_str(&value[copied..offset]);
                output.push_str(&replacement);
                copied = offset + argument.len();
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

enum ValueCodec {
    DateMask,
    Vocabulary(&'static [(&'static str, &'static str)]),
    Boolean,
}

fn english_parameter(key: &str, value: &str) -> Option<(&'static str, Option<String>)> {
    use ValueCodec::{Boolean, DateMask, Vocabulary};
    // FormatStringParameter supplies the core pairs. Language Tool's
    // FormatInternalizeTokenProvider adds the other names and value codecs.
    let (name, codec) = match key {
        "Л" => ("L", None),
        "ЧЦ" => ("ND", None),
        "ЧДЦ" => ("NFD", None),
        "ЧРД" => ("NDS", None),
        "ЧРГ" => ("NGS", None),
        "ЧН" => ("NZ", None),
        "ЧВН" => ("NLZ", None),
        "ЧГ" => ("NG", None),
        "ЧО" => ("NN", None),
        "БЛ" => ("BF", None),
        "БИ" => ("BT", None),
        "ЧФ" => ("NF", None),
        "ФП" => ("FP", None),
        "ДФ" | "DF" => ("DF", Some(DateMask)),
        "ДЛФ" | "DLF" => (
            "DLF",
            Some(Vocabulary(&[
                ("Д", "D"),
                ("ДД", "DD"),
                ("В", "T"),
                ("ДВ", "DT"),
                ("ДДВ", "DDT"),
            ])),
        ),
        "ПД" => (
            "CS",
            Some(Vocabulary(&[
                ("Именительный", "Nominative"),
                ("Родительный", "Genitive"),
                ("Дательный", "Dative"),
                ("Винительный", "Accusative"),
                ("Творительный", "Instrumental"),
                ("Предложный", "Prepositional"),
            ])),
        ),
        "ПЛ" => (
            "GN",
            Some(Vocabulary(&[
                ("Мужской", "Masculine"),
                ("Женский", "Feminine"),
            ])),
        ),
        "ПЧ" => (
            "NP",
            Some(Vocabulary(&[
                ("Число", "Number"),
                ("ЧислоПрописью", "NumberInWords"),
                ("ЧислоСОкончанием", "NumberWithEnding"),
                ("Авто", "Auto"),
            ])),
        ),
        "ИИ" => (
            "AU",
            Some(Vocabulary(&[
                ("НеИспользовать", "DontUse"),
                ("Использовать", "Use"),
            ])),
        ),
        "ЧС" => (
            "NS",
            Some(Vocabulary(&[
                ("Количественное", "Cardinal"),
                ("Порядковое", "Ordinal"),
            ])),
        ),
        "ДП" => ("DE", Some(Boolean)),
        "НП" => ("SN", Some(Boolean)),
        "НД" => ("FN", Some(Boolean)),
        _ => return None,
    };
    let translated = codec.and_then(|codec| english_format_value(value, codec));
    // These overloaded names only change meaning when the value is recognized.
    let name = match (key, translated.is_some()) {
        ("ЧС", true) => "NM",
        ("ДП", true) => "FS",
        _ => name,
    };
    Some((name, translated))
}

fn english_format_value(raw: &str, codec: ValueCodec) -> Option<String> {
    let quote = raw.chars().next().filter(|c| matches!(c, '\'' | '"'));
    let value = if let Some(quote) = quote {
        let doubled = format!("{quote}{quote}");
        Cow::Owned(raw[1..raw.len() - 1].replace(&doubled, &quote.to_string()))
    } else {
        Cow::Borrowed(raw)
    };
    let translated = match codec {
        ValueCodec::DateMask => english_date_mask(&value),
        ValueCodec::Vocabulary(words) => words
            .iter()
            .find_map(|&(source, target)| (value.as_ref() == source).then_some(target))?
            .to_owned(),
        ValueCodec::Boolean => match value.to_lowercase().as_str() {
            "истина" => "True".to_owned(),
            "ложь" => "False".to_owned(),
            _ => return None,
        },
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
/// semicolons and doubled quote escapes.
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

    #[test]
    fn internalizes_enumerated_format_values_only_for_their_parameter() {
        for (input, expected) in [
            ("ПД=Именительный; ПЛ=Мужской", "CS=Nominative; GN=Masculine"),
            ("ПД=Родительный; ПЛ='Женский'", "CS=Genitive; GN='Feminine'"),
            ("ПД=Дательный; ПЧ=Число", "CS=Dative; NP=Number"),
            (
                "ПД=Винительный; ПЧ=ЧислоПрописью",
                "CS=Accusative; NP=NumberInWords",
            ),
            (
                "ПД=Творительный; ПЧ=ЧислоСОкончанием",
                "CS=Instrumental; NP=NumberWithEnding",
            ),
            ("ПД=Предложный; ПЧ=Авто", "CS=Prepositional; NP=Auto"),
            ("ИИ=Использовать; ЧС=Количественное", "AU=Use; NM=Cardinal"),
            ("ИИ=НеИспользовать; ЧС=Порядковое", "AU=DontUse; NM=Ordinal"),
            ("ЧС=2; ДП=ИСТИНА", "NS=2; FS=True"),
            ("ДП=ложь", "FS=False"),
            ("ДП=—; НП=Истина; НД='ЛОЖЬ'", "DE=—; SN=True; FN='False'"),
            ("НП=????", "SN=????"),
            (
                "ЧФ=Порядковое; ФП='Формат'; БЛ=Истина",
                "NF=Порядковое; FP='Формат'; BF=Истина",
            ),
            (
                "ПД=родительный; ПЛ=Неизвестно; Unknown=ложь; NM=Порядковое; DE=истина; чдц=2",
                "CS=родительный; GN=Неизвестно; Unknown=ложь; NM=Порядковое; DE=истина; чдц=2",
            ),
        ] {
            assert_eq!(english_format_keys(input), expected, "{input}");
        }
    }
}
