use super::{BslModelDiagnostic, BslModelError, ModelLookup, error, parser::Parsed};
use crate::bsl::TokenKind;
use std::{collections::BTreeMap, ops::Range};

struct QueryText {
    token: usize,
    receiver: usize,
    literal: bool,
}

type QueryId = (Option<usize>, String);
type QueryNames = BTreeMap<QueryId, BTreeMap<String, String>>;

pub(super) fn plan(
    lookup: &ModelLookup<'_, '_>,
    syntax: &Parsed<'_>,
    edits: &mut BTreeMap<usize, String>,
    diagnostics: &mut Vec<BslModelDiagnostic>,
) -> Result<(), BslModelError> {
    let mut texts = BTreeMap::<QueryId, Vec<QueryText>>::new();
    for i in 0..syntax.tokens.len() {
        if let Some(query) = query_access(syntax, i, &["text", "текст"])
            && syntax.is(i + 3, '=')
        {
            let token = i + 4;
            let literal = is_literal(syntax, token)
                && (token + 1 == syntax.tokens.len()
                    || syntax.is(token + 1, ';')
                    || matches!(
                        syntax.keyword(token + 1),
                        Some("EndProcedure" | "EndFunction" | "EndIf" | "Else" | "EndDo")
                    ));
            texts.entry(query).or_default().push(QueryText {
                token,
                receiver: i,
                literal,
            });
        }
        if syntax.keyword(i) == Some("New")
            && syntax
                .word(i + 1)
                .is_some_and(|word| matches!(word.to_lowercase().as_str(), "query" | "запрос"))
            && syntax.is(i + 2, '(')
            && !syntax.is(i + 3, ')')
        {
            diagnostics.push(unsupported(
                syntax.line(i),
                "query constructor text is outside the measured assignment profile",
            ));
        }
    }

    let mut parameters = QueryNames::new();
    for (id, assignments) in texts {
        let text = &assignments[0];
        let line = syntax.line(text.receiver);
        if assignments.len() != 1 || !text.literal {
            diagnostics.push(unsupported(line, "dynamic or multiply assigned query text"));
            continue;
        }
        let token = &syntax.tokens[text.token];
        let raw = &lookup.module.text[token.span.clone()];
        let method = id.0.map(|i| syntax.methods[i].name);
        let source_receiver = syntax.word(text.receiver).expect("query receiver");
        let prefix = method.map_or_else(
            || format!("Var.{source_receiver}.Lines"),
            |method| format!("Method.{method}.Var.{source_receiver}.Lines"),
        );
        let Some((replacement, names)) = translate_query(lookup, &prefix, raw, line, diagnostics)?
        else {
            diagnostics.push(unsupported(
                line,
                "query syntax is outside the supported single SELECT profile",
            ));
            continue;
        };
        edits.insert(text.token, replacement);
        parameters.insert(id, names);
    }

    for i in 0..syntax.tokens.len() {
        let Some(query) = query_access(syntax, i, &["setparameter", "установитьпараметр"])
        else {
            continue;
        };
        if !syntax.is(i + 3, '(') {
            continue;
        }
        let Some(names) = parameters.get(&query).filter(|names| !names.is_empty()) else {
            continue;
        };
        let argument = i + 4;
        let Some(TokenKind::String(current)) = syntax.tokens.get(argument).map(|token| &token.kind)
        else {
            return Err(error(
                lookup.module,
                syntax.line(i),
                "dynamic SetParameter name may refer to a renamed query parameter",
            ));
        };
        if !syntax.is(argument + 1, ',') {
            return Err(error(
                lookup.module,
                syntax.line(i),
                "computed SetParameter name may refer to a renamed query parameter",
            ));
        }
        if let Some(replacement) = names.get(&current.to_lowercase()) {
            edits.insert(argument, format!("\"{replacement}\""));
        }
    }
    Ok(())
}

fn query_access(syntax: &Parsed<'_>, i: usize, members: &[&str]) -> Option<QueryId> {
    let receiver = syntax.word(i)?.to_lowercase();
    if syntax.prefixed(i, '.')
        || !syntax.is(i + 1, '.')
        || !members.contains(&syntax.word(i + 2)?.to_lowercase().as_str())
    {
        return None;
    }
    let method = syntax.method_at(i);
    if let Some(index) = method
        && syntax.methods[index].scope.symbols.contains_key(&receiver)
    {
        return syntax.methods[index]
            .scope
            .queries
            .contains(&receiver)
            .then_some((method, receiver));
    }
    syntax
        .module
        .queries
        .contains(&receiver)
        .then_some((None, receiver))
}

fn is_literal(syntax: &Parsed<'_>, i: usize) -> bool {
    matches!(
        syntax.tokens.get(i).map(|token| &token.kind),
        Some(TokenKind::String(_))
    )
}

fn unsupported(line: usize, message: &str) -> BslModelDiagnostic {
    BslModelDiagnostic {
        line,
        key: None,
        message: message.to_owned(),
    }
}

struct QueryWord<'a> {
    span: Range<usize>,
    text: &'a str,
}

type QueryTranslation = (String, BTreeMap<String, String>);

fn translate_query(
    lookup: &ModelLookup<'_, '_>,
    prefix: &str,
    raw: &str,
    line: usize,
    diagnostics: &mut Vec<BslModelDiagnostic>,
) -> Result<Option<QueryTranslation>, BslModelError> {
    let Some(words) = query_words(raw) else {
        return Ok(None);
    };
    if words.first().and_then(|word| query_keyword(word.text)) != Some("SELECT")
        || words
            .iter()
            .skip(1)
            .any(|word| matches!(query_keyword(word.text), Some("SELECT" | "UNION" | "INTO")))
    {
        return Ok(None);
    }
    let mut edits = Vec::new();
    let mut parameters = BTreeMap::<String, String>::new();
    let mut aliases = BTreeMap::<String, String>::new();
    let mut effective_aliases = BTreeMap::new();
    let mut from = false;
    let mut ordering = false;
    let mut order_item = false;
    for (i, word) in words.iter().enumerate() {
        let previous = i.checked_sub(1).map(|i| &words[i]);
        let previous_keyword = previous.and_then(|prev| query_keyword(prev.text));
        let folded = word.text.to_lowercase();
        let keyword = if folded == "по" && matches!(previous_keyword, Some("ORDER" | "GROUP")) {
            Some("BY")
        } else {
            query_keyword(word.text)
        };
        let ends_order = matches!(
            folded.as_str(),
            "totals" | "итоги" | "autoorder" | "автоупорядочивание"
        );
        let parameter = previous.is_some_and(|prev| prev.text == "&");
        let alias = !from && previous_keyword == Some("AS");
        let replacement = if parameter || alias {
            let selected = if parameter {
                &mut parameters
            } else {
                &mut aliases
            };
            if let Some(existing) = selected.get(&folded) {
                Some(existing.clone())
            } else {
                let path = if parameter {
                    format!("{prefix}.Param.{}.Name", word.text)
                } else {
                    format!("{prefix}.Expr.{}.Alias", word.text)
                };
                let target = lookup.name(&path, word.text, line, diagnostics)?;
                if alias
                    && effective_aliases
                        .insert(target.to_lowercase(), folded.clone())
                        .is_some()
                {
                    return Err(error(
                        lookup.module,
                        line,
                        format!("query alias {target:?} collides"),
                    ));
                }
                selected.insert(folded, target.clone());
                Some(target)
            }
        } else if previous.is_some_and(|prev| prev.text == ".") {
            i.checked_sub(2).and_then(|at| {
                let category = query_category(words[at].text)?;
                lookup
                    .options
                    .references
                    .iter()
                    .find(|reference| {
                        reference.source.len() == 2
                            && reference.target.len() == 2
                            && reference.source[0] == category
                            && reference.source[1].to_lowercase() == word.text.to_lowercase()
                    })
                    .map(|reference| reference.target[1].to_owned())
            })
        } else if words.get(i + 1).is_some_and(|word| word.text == ".") {
            query_category(word.text).map(|category| category.trim_end_matches('s').to_owned())
        } else if order_item && let Some(target) = aliases.get(&folded) {
            Some(target.clone())
        } else {
            from |= matches!(keyword, Some("FROM" | "WHERE" | "ORDER" | "GROUP"));
            keyword.map(str::to_owned)
        };
        if let Some(replacement) = replacement.filter(|replacement| replacement != word.text) {
            edits.push((word.span.clone(), replacement));
        }
        let starts_order = keyword == Some("BY") && previous_keyword == Some("ORDER");
        if starts_order {
            ordering = true;
        } else if ends_order {
            ordering = false;
        }
        order_item = starts_order || ordering && word.text == ",";
    }
    lookup.check_collision(&parameters, line, "query parameters")?;
    parameters.retain(|source, target| source != &target.to_lowercase());
    let mut translated = raw.to_owned();
    for (span, replacement) in edits.into_iter().rev() {
        translated.replace_range(span, &replacement);
    }
    Ok(Some((translated, parameters)))
}

fn query_words(raw: &str) -> Option<Vec<QueryWord<'_>>> {
    let query = raw.strip_prefix('"')?.strip_suffix('"')?;
    let mut words = Vec::new();
    let mut offset = 0;
    let mut quoted = false;
    while offset < query.len() {
        let remaining = &query[offset..];
        if remaining.starts_with("\"\"") {
            quoted = !quoted;
            offset += 2;
            continue;
        }
        let first = remaining.chars().next()?;
        if quoted || first.is_whitespace() || first == '|' {
            offset += first.len_utf8();
            continue;
        }
        if remaining.starts_with("//") {
            offset += remaining.find(['\r', '\n']).unwrap_or(remaining.len());
            continue;
        }
        if first.is_alphabetic() || first == '_' {
            let length = remaining
                .char_indices()
                .find(|(_, c)| !c.is_alphanumeric() && *c != '_')
                .map_or(remaining.len(), |(index, _)| index);
            words.push(QueryWord {
                span: offset + 1..offset + length + 1,
                text: &remaining[..length],
            });
            offset += length;
        } else if matches!(first, '&' | '.' | ',') {
            words.push(QueryWord {
                span: offset + 1..offset + 2,
                text: &remaining[..1],
            });
            offset += 1;
        } else if matches!(first, '(' | ')' | '{' | '}' | ';' | '"') {
            return None;
        } else {
            offset += first.len_utf8();
        }
    }
    (!quoted).then_some(words)
}

fn query_keyword(word: &str) -> Option<&'static str> {
    Some(match word.to_lowercase().as_str() {
        "select" | "выбрать" => "SELECT",
        "distinct" | "различные" => "DISTINCT",
        "top" | "первые" => "TOP",
        "as" | "как" => "AS",
        "from" | "из" => "FROM",
        "where" | "где" => "WHERE",
        "left" | "левое" => "LEFT",
        "right" | "правое" => "RIGHT",
        "inner" | "внутреннее" => "INNER",
        "join" | "соединение" => "JOIN",
        "on" | "по" => "ON",
        "and" | "и" => "AND",
        "or" | "или" => "OR",
        "not" | "не" => "NOT",
        "order" | "упорядочить" => "ORDER",
        "group" | "сгруппировать" => "GROUP",
        "by" => "BY",
        "asc" | "возр" => "ASC",
        "desc" | "убыв" => "DESC",
        "union" | "объединить" => "UNION",
        "into" | "поместить" => "INTO",
        _ => return None,
    })
}

fn query_category(name: &str) -> Option<&'static str> {
    Some(match name.to_lowercase().as_str() {
        "справочник" | "catalog" => "Catalogs",
        "документ" | "document" => "Documents",
        "регистрсведений" | "informationregister" => "InformationRegisters",
        "регистрнакопления" | "accumulationregister" => "AccumulationRegisters",
        _ => return None,
    })
}
