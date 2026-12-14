use crate::{
    DictionaryProject, Domain, KeyCase, Lookup, Outcome, Storage, TranslationEntry, language_code,
    resolve,
};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;
use std::iter::Peekable;
use std::ops::Range;
use std::path::PathBuf;
use std::str::Chars;

pub struct NstrOptions<'a> {
    pub resource: &'a str,
    pub owners: &'a [&'a str],
    pub source_language: &'a str,
    pub target_languages: &'a [&'a str],
    pub storages: &'a [Storage],
    pub key_case: KeyCase,
    pub placeholder_policy: NstrPlaceholderPolicy,
    /// Fill missing or empty target variants from the source after context lookup.
    pub fill_from_source: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum NstrPlaceholderPolicy {
    #[default]
    Validate,
    LanguageTool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NstrStatus {
    Translated,
    Unchanged,
    Missing,
    MissingSource,
    Empty,
    Unsupported,
    Conflict,
    InvalidTranslation,
}

#[derive(Debug)]
pub struct NstrOrigin {
    pub path: PathBuf,
    pub line: usize,
    pub key: String,
}

impl From<&TranslationEntry> for NstrOrigin {
    fn from(entry: &TranslationEntry) -> Self {
        Self {
            path: entry.file.clone(),
            line: entry.line,
            key: entry.key.clone(),
        }
    }
}

#[derive(Debug)]
pub struct NstrFinding {
    pub line: usize,
    pub status: NstrStatus,
    pub key: Option<String>,
    pub target_language: Option<String>,
    pub source: Option<String>,
    pub previous: Option<String>,
    pub value: Option<String>,
    pub origins: Vec<NstrOrigin>,
    pub description: Option<String>,
}

#[derive(Debug)]
pub struct NstrTranslation {
    pub text: String,
    pub findings: Vec<NstrFinding>,
}

#[derive(Debug)]
pub struct NstrError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for NstrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BSL line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for NstrError {}

/// Translate addressed, literal NStr calls. The input module is borrowed and
/// only a successful complete plan yields edited text.
pub fn translate_nstr(
    module: &str,
    projects: &[DictionaryProject],
    options: &NstrOptions<'_>,
) -> Result<NstrTranslation, NstrError> {
    let NstrPlan { edits, findings } = plan_nstr(module, projects, options, true)?;
    let mut text = module.to_owned();
    for (span, replacement) in edits.into_iter().rev() {
        text.replace_range(span, &replacement);
    }
    Ok(NstrTranslation { text, findings })
}

/// Report decisions without producing replacement text. Conflicts and
/// placeholder mismatches remain visible alongside decisions for other calls.
pub fn preview_nstr(
    module: &str,
    projects: &[DictionaryProject],
    options: &NstrOptions<'_>,
) -> Result<Vec<NstrFinding>, NstrError> {
    Ok(plan_nstr(module, projects, options, false)?.findings)
}

struct NstrPlan {
    edits: Vec<(Range<usize>, String)>,
    findings: Vec<NstrFinding>,
}

fn plan_nstr(
    module: &str,
    projects: &[DictionaryProject],
    options: &NstrOptions<'_>,
    apply: bool,
) -> Result<NstrPlan, NstrError> {
    let source_language = options.source_language.to_ascii_lowercase();
    let mut targets = options
        .target_languages
        .iter()
        .map(|s| s.to_ascii_lowercase())
        .collect::<Vec<_>>();
    if options
        .owners
        .first()
        .is_none_or(|owner| owner.trim().is_empty())
        || options.resource.is_empty()
        || !language_code(&source_language)
        || targets.is_empty()
        || targets
            .iter()
            .any(|lang| !language_code(lang) || *lang == source_language)
    {
        return Err(at(1, "invalid resource, owner or language selection"));
    }
    targets.sort();
    targets.dedup();
    let line_starts = line_starts(module);
    let tokens = tokenize_for_domain(module, &line_starts, Domain::Interface)?;
    let shadows_nstr = tokens.windows(2).any(|pair| {
        matches!((&pair[0].kind, &pair[1].kind),
            (TokenKind::Identifier(keyword), TokenKind::Identifier(name))
                if is_method_start(keyword) && matches!(name.to_lowercase().as_str(), "nstr" | "нстр"))
    });
    let uses_context = options.storages.contains(&Storage::Context);
    let language_tool = matches!(
        options.key_case,
        KeyCase::LanguageToolContext { .. } | KeyCase::LanguageToolFolded
    );
    let fill_from_source = options.fill_from_source && uses_context;
    let mut method = None;
    let mut findings = Vec::new();
    let mut edits = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let (literal, line, inferred) = match &token.kind {
            TokenKind::Identifier(name) if index == 0 || !tokens[index - 1].is_punctuation('.') => {
                match name.to_lowercase().as_str() {
                    "procedure" | "function" | "процедура" | "функция" => {
                        method = match tokens.get(index + 1).map(|token| &token.kind) {
                            Some(TokenKind::Identifier(name)) => {
                                Some((*name, method_header(&tokens, index + 2)))
                            }
                            _ => None,
                        };
                        continue;
                    }
                    "endprocedure" | "endfunction" | "конецпроцедуры" | "конецфункции" =>
                    {
                        method = None;
                        continue;
                    }
                    "nstr" | "нстр"
                        if tokens
                            .get(index + 1)
                            .is_some_and(|token| token.is_punctuation('(')) => {}
                    _ => continue,
                }
                if index > 0
                    && matches!(tokens[index - 1].kind, TokenKind::Identifier(keyword) if is_method_start(keyword))
                {
                    continue;
                }
                let line = line_at(&line_starts, token.span.start);
                if shadows_nstr {
                    findings.push(unsupported(
                        line,
                        "a local method with this name prevents builtin resolution",
                    ));
                    continue;
                }
                let Some(literal) = tokens.get(index + 2) else {
                    findings.push(unsupported(line, "NStr has no literal first argument"));
                    continue;
                };
                if matches!(&literal.kind, TokenKind::PatchedString) {
                    findings.push(unsupported(
                        line,
                        "NStr literal contains extension directives",
                    ));
                    continue;
                }
                if !matches!(literal.kind, TokenKind::String(_)) {
                    findings.push(unsupported(
                        line,
                        "NStr has a computed or missing first argument",
                    ));
                    continue;
                }
                if !language_tool
                    && !tokens
                        .get(index + 3)
                        .is_some_and(|token| token.is_punctuation(',') || token.is_punctuation(')'))
                {
                    findings.push(unsupported(line, "NStr has a computed first argument"));
                    continue;
                }

                (literal, line, false)
            }
            TokenKind::String(value)
                if method.is_some()
                    && uses_context
                    && value.contains('=')
                    && contextual_literal(&tokens, index, language_tool) =>
            {
                (token, line_at(&line_starts, token.span.start), true)
            }
            _ => continue,
        };
        let TokenKind::String(value) = &literal.kind else {
            unreachable!("literal candidates are strings");
        };
        let literal_index = if inferred { index } else { index + 2 };
        if language_tool && has_other_content_type(module, &line_starts, &tokens, literal_index) {
            continue;
        }
        let mut variants = match parse_variants(value) {
            Ok(variants) => variants,
            Err(reason) => {
                // Language Tool leaves this literal intact and keeps processing the module.
                if !inferred {
                    findings.push(unsupported(line, reason));
                }
                continue;
            }
        };
        let Some(source) = variants
            .iter()
            .find(|variant| variant.language == source_language)
            .map(|variant| variant.text.clone())
        else {
            if !inferred {
                let mut finding = unsupported(line, &format!("no {source_language} variant"));
                finding.status = NstrStatus::MissingSource;
                findings.push(finding);
            }
            continue;
        };
        if fill_from_source && source.trim().is_empty() {
            continue;
        }
        // Language Tool replaces NBSP only in the context key's source segment.
        let source_key = if source.contains('\u{a0}') {
            Cow::Owned(source.replace('\u{a0}', " "))
        } else {
            Cow::Borrowed(source.as_str())
        };
        // A literal nested in another call can still have an assignment address.
        let assignment_key = method.as_ref().and_then(|(name, header)| {
            let header = header.as_ref()?;
            if !uses_context || header.body_start > literal_index {
                return None;
            }
            let receiver = literal_assignment(
                module,
                &tokens[header.body_start..literal_index],
                language_tool,
            )?;
            let kind = if header.parameters.iter().any(|parameter| {
                parameter
                    .chars()
                    .map(crate::fold_char)
                    .eq(receiver.chars().map(crate::fold_char))
            }) {
                "Param"
            } else {
                "Var"
            };
            Some(format!(
                "Method.{name}.{kind}.{receiver}.NStr.{source_key}.Lines"
            ))
        });
        let module_level = method.is_none();
        let method_key = match method.as_ref() {
            Some((name, _)) => format!("Method.{name}.NStr.{source_key}.Lines"),
            None => format!("NStr.{source_key}.Lines"),
        };
        let module_fallback = module_level
            && fill_from_source
            && targets.iter().any(|target| {
                !matches!(
                    resolve(
                        projects,
                        &Lookup {
                            domain: Domain::Interface,
                            language: target,
                            owners: options.owners,
                            storages: &[Storage::Context],
                            key_case: options.key_case,
                            context: Some((options.resource, &method_key)),
                            source: &source,
                        }
                    ),
                    Outcome::Missing,
                )
            });
        let expected = placeholders(&source);
        let mut changed = false;
        let mut has_module_address = false;
        for target in &targets {
            let mut request = Lookup {
                domain: Domain::Interface,
                language: target,
                owners: options.owners,
                storages: if module_level {
                    &[Storage::Context]
                } else {
                    options.storages
                },
                key_case: options.key_case,
                context: Some((options.resource, &method_key)),
                source: &source,
            };
            let mut key = &method_key;
            if let Some(assignment_key) = &assignment_key {
                let assignment = Lookup {
                    context: Some((options.resource, assignment_key)),
                    ..request
                };
                // EDT computes the address before looking up any language.
                if language_tool
                    || inferred
                    || !matches!(
                        resolve(
                            projects,
                            &Lookup {
                                storages: &[Storage::Context],
                                ..assignment
                            },
                        ),
                        Outcome::Missing
                    )
                {
                    request = assignment;
                    key = assignment_key;
                }
            }
            let outcome = resolve(projects, &request);
            if module_level
                && (!uses_context || !module_fallback && matches!(outcome, Outcome::Missing))
                || inferred
                    && !language_tool
                    && matches!(
                        resolve(
                            projects,
                            &Lookup {
                                storages: &[Storage::Context],
                                ..request
                            }
                        ),
                        Outcome::Missing,
                    )
            {
                continue;
            }
            has_module_address |= module_level;
            let mut previous = variants
                .iter_mut()
                .find(|variant| &variant.language == target);
            let mut finding = NstrFinding {
                line,
                status: NstrStatus::Missing,
                key: Some(key.clone()),
                target_language: Some(target.clone()),
                source: Some(source.clone()),
                previous: previous.as_ref().map(|variant| variant.text.clone()),
                value: None,
                origins: Vec::new(),
                description: None,
            };
            let translated = match outcome {
                Outcome::Missing => None,
                Outcome::Empty(entries) => {
                    finding.status = NstrStatus::Empty;
                    finding.origins = entries.into_iter().map(NstrOrigin::from).collect();
                    None
                }
                Outcome::Conflict(entries) => {
                    let origins = entries
                        .iter()
                        .map(|entry| format!("{}:{}", entry.file.display(), entry.line))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let message = format!("conflicting {target} translations in {origins}");
                    if apply {
                        return Err(at(line, message));
                    }
                    finding.description = Some(message);
                    finding.status = NstrStatus::Conflict;
                    finding.origins = entries.into_iter().map(NstrOrigin::from).collect();
                    None
                }
                Outcome::Translated(entry) => {
                    let value = normalized_line_breaks(&entry.value);
                    finding.origins.push(entry.into());
                    if let Some((reason, blocking)) =
                        placeholder_issue(&expected, &value, options.placeholder_policy)
                    {
                        let message = format!(
                            "{reason} {target} translation from {}:{}",
                            entry.file.display(),
                            entry.line
                        );
                        if blocking {
                            if apply {
                                return Err(at(line, message));
                            }
                            finding.description = Some(message);
                            finding.status = NstrStatus::InvalidTranslation;
                            finding.value = Some(value.into_owned());
                            findings.push(finding);
                            continue;
                        }
                        finding.description = Some(message);
                    }
                    Some(value)
                }
            };
            let translated = translated.or_else(|| {
                if !fill_from_source
                    || !matches!(finding.status, NstrStatus::Missing | NstrStatus::Empty)
                {
                    return None;
                }
                if let Some(inline) = finding.previous.as_deref().filter(|text| !text.is_empty()) {
                    Some(Cow::Owned(inline.to_owned()))
                } else {
                    finding.description = Some("filled from the source variant".to_owned());
                    Some(Cow::Borrowed(&source))
                }
            });
            if let Some(value) = translated {
                finding.value = Some(value.as_ref().to_owned());
                if finding.previous.as_deref() == Some(value.as_ref()) {
                    finding.status = NstrStatus::Unchanged;
                } else {
                    finding.status = NstrStatus::Translated;
                    if apply {
                        if let Some(previous) = previous.take() {
                            previous.text = value.into_owned();
                        } else {
                            variants.push(NstrVariant {
                                language: target.clone(),
                                text: value.into_owned(),
                                prefix_lines: 0..0,
                                text_lines: 0..0,
                            });
                        }
                        changed = true;
                    }
                }
            }
            findings.push(finding);
        }
        if module_level && !has_module_address {
            findings.push(unsupported(
                line,
                "NStr outside a named method has no verified address",
            ));
        }
        if changed {
            order_like_language_tool(&mut variants);
            let encoded = encode_literal(&variants, literal, module);
            edits.push((literal.span.clone(), encoded));
        }
    }
    Ok(NstrPlan { edits, findings })
}

// EDT numbers string literals on the line containing the annotation.
// Read only the comment after the last token, never text inside a string.
fn has_other_content_type(
    module: &str,
    starts: &[usize],
    tokens: &[Token<'_>],
    index: usize,
) -> bool {
    let end = tokens[index].span.end;
    let line = line_at(starts, end - 1);
    let limit = starts.get(line).copied().unwrap_or(module.len());
    if !module[end..limit].contains('@') {
        return false;
    }
    let last = index + tokens[index..].partition_point(|t| t.span.start < limit) - 1;
    let Some(comment) = module
        .get(tokens[last].span.end..limit)
        .and_then(|tail| tail.trim_start().strip_prefix("//"))
    else {
        return false;
    };
    let ordinal = tokens[..index]
        .iter()
        .rev()
        .take_while(|t| t.span.end > starts[line - 1])
        .filter(|t| matches!(t.kind, TokenKind::String(_) | TokenKind::PatchedString))
        .count()
        + 1;
    comment
        .split(|c: char| c.is_whitespace() || c == ',')
        .any(|word| {
            let tag = word.to_ascii_lowercase();
            let (kind, number) = tag
                .rsplit_once('-')
                .and_then(|(k, n)| n.parse::<usize>().ok().map(|i| (k, i)))
                .unwrap_or((&tag, 1));
            matches!(kind, "@non-nls" | "@query-part") && number == ordinal
        })
}

fn contextual_literal(tokens: &[Token<'_>], index: usize, language_tool: bool) -> bool {
    let Some(previous) = index.checked_sub(1).and_then(|index| tokens.get(index)) else {
        return false;
    };
    let Some(next) = tokens.get(index + 1) else {
        return false;
    };
    let whole_expression = matches!(previous.kind, TokenKind::Punctuation('=' | '(' | ','))
        && matches!(next.kind, TokenKind::Punctuation(';' | ')' | ','));
    let builtin_argument = previous.is_punctuation('(')
        && index.checked_sub(2).is_some_and(|name| {
            matches!(tokens[name].kind, TokenKind::Identifier(name)
                if matches!(name.to_lowercase().as_str(), "nstr" | "нстр"))
        });
    (language_tool || whole_expression) && !builtin_argument
}

struct MethodHeader<'a> {
    body_start: usize,
    parameters: Vec<&'a str>,
}

fn method_header<'a>(tokens: &[Token<'a>], open: usize) -> Option<MethodHeader<'a>> {
    if !tokens.get(open)?.is_punctuation('(') {
        return None;
    }
    let mut parameters = Vec::new();
    let mut start = open + 1;
    let mut depth = 0usize;
    for (position, token) in tokens.iter().enumerate().skip(start) {
        match token.kind {
            TokenKind::Punctuation('(' | '[') => depth += 1,
            TokenKind::Punctuation(')') if depth == 0 => {
                parameters.extend(formal_parameter(&tokens[start..position]));
                let body = position + 1;
                let exported = tokens.get(body).is_some_and(|token| {
                    matches!(token.kind, TokenKind::Identifier(word)
                        if matches!(word.to_lowercase().as_str(), "export" | "экспорт"))
                });
                return Some(MethodHeader {
                    body_start: body + usize::from(exported),
                    parameters,
                });
            }
            TokenKind::Punctuation(')' | ']') => depth = depth.checked_sub(1)?,
            TokenKind::Punctuation(',') if depth == 0 => {
                parameters.extend(formal_parameter(&tokens[start..position]));
                start = position + 1;
            }
            _ => (),
        }
    }
    None
}

fn formal_parameter<'a>(tokens: &[Token<'a>]) -> Option<&'a str> {
    let tokens = match tokens {
        [
            Token {
                kind: TokenKind::Identifier(word),
                ..
            },
            rest @ ..,
        ] if matches!(word.to_lowercase().as_str(), "val" | "знач") => rest,
        _ => tokens,
    };
    let (first, rest) = tokens.split_first()?;
    let TokenKind::Identifier(name) = first.kind else {
        return None;
    };
    (rest.is_empty() || rest[0].is_punctuation('=')).then_some(name)
}

fn literal_assignment<'a>(
    module: &str,
    tokens: &[Token<'a>],
    language_tool: bool,
) -> Option<&'a str> {
    let start = tokens
        .iter()
        .enumerate()
        .rfind(|(index, token)| {
            token.is_punctuation(';')
                || (index.checked_sub(1).is_none_or(|previous| {
                    !tokens[previous].is_punctuation('.')
                        || previous > 0
                            && matches!(
                                tokens[previous - 1].kind,
                                TokenKind::Punctuation('0'..='9')
                            )
                }) && matches!(token.kind, TokenKind::Identifier(word)
                        if matches!(word.to_lowercase().as_str(),
                            "then" | "else" | "do" | "try" | "except"
                            | "тогда" | "иначе" | "цикл" | "попытка" | "исключение")))
        })
        .map_or(0, |(position, _)| position + 1);
    let mut statement = &tokens[start..];
    while let Some(token) = statement.first().filter(|token| token.is_punctuation('#')) {
        let directive_end = token.span.start + module[token.span.start..].find(['\r', '\n'])?;
        statement =
            &statement[statement.partition_point(|token| token.span.start < directive_end)..];
    }
    let (first, mut rest) = statement.split_first()?;
    let TokenKind::Identifier(name) = first.kind else {
        return None;
    };
    // BslKeyComputer peels one field access from the assignment target.
    // The nesting of calls on the right does not affect this context.
    while let [dot, field, tail @ ..] = rest
        && dot.is_punctuation('.')
        && matches!(field.kind, TokenKind::Identifier(_))
    {
        rest = tail;
        if language_tool {
            break;
        }
    }
    rest.first()?.is_punctuation('=').then_some(name)
}

fn unsupported(line: usize, reason: &str) -> NstrFinding {
    NstrFinding {
        line,
        status: NstrStatus::Unsupported,
        key: None,
        target_language: None,
        source: None,
        previous: None,
        value: None,
        origins: Vec::new(),
        description: Some(reason.to_owned()),
    }
}

fn is_method_start(word: &str) -> bool {
    matches!(
        word.to_lowercase().as_str(),
        "procedure" | "function" | "процедура" | "функция"
    )
}

fn at(line: usize, message: impl Into<String>) -> NstrError {
    NstrError {
        line,
        message: message.into(),
    }
}

pub(crate) fn line_starts(module: &str) -> Vec<usize> {
    let bytes = module.as_bytes();
    let mut starts = vec![0];
    for (index, byte) in bytes.iter().enumerate() {
        if *byte == b'\n' || *byte == b'\r' && bytes.get(index + 1) != Some(&b'\n') {
            starts.push(index + 1);
        }
    }
    starts
}

pub(crate) fn line_at(starts: &[usize], offset: usize) -> usize {
    starts.partition_point(|start| *start <= offset)
}

pub(crate) struct Token<'a> {
    pub(crate) kind: TokenKind<'a>,
    pub(crate) span: Range<usize>,
    string_comments: Box<[(usize, &'a str)]>,
}

impl Token<'_> {
    pub(crate) fn is_punctuation(&self, value: char) -> bool {
        matches!(self.kind, TokenKind::Punctuation(actual) if actual == value)
    }
}

pub(crate) enum TokenKind<'a> {
    Identifier(&'a str),
    String(String),
    PatchedString,
    Punctuation(char),
}

struct BslString<'a> {
    value: String,
    comments: Vec<(usize, &'a str)>,
    patched: bool,
}

pub(crate) fn tokenize<'a>(module: &'a str, lines: &[usize]) -> Result<Vec<Token<'a>>, NstrError> {
    tokenize_for_domain(module, lines, Domain::Model)
}

fn tokenize_for_domain<'a>(
    module: &'a str,
    lines: &[usize],
    domain: Domain,
) -> Result<Vec<Token<'a>>, NstrError> {
    let mut tokens = Vec::new();
    let mut offset = 0;
    while offset < module.len() {
        let remaining = &module[offset..];
        let c = remaining.chars().next().expect("nonempty remainder");
        if c.is_whitespace() || offset == 0 && c == '\u{feff}' {
            offset += c.len_utf8();
            continue;
        }
        if remaining.starts_with("//") {
            offset += remaining.find(['\r', '\n']).unwrap_or(remaining.len());
            continue;
        }
        let start = offset;
        let mut string_comments = Vec::new();
        let kind = if c == '"' {
            let (len, string) =
                bsl_string(remaining).map_err(|reason| at(line_at(lines, start), reason))?;
            offset += len;
            string_comments = string.comments;
            if string.patched {
                if domain == Domain::Model {
                    return Err(at(
                        line_at(lines, start),
                        "model translation cannot resolve references in patched BSL strings",
                    ));
                }
                // The text of the effective literal depends on extension edits.
                TokenKind::PatchedString
            } else {
                TokenKind::String(string.value)
            }
        } else if c.is_alphabetic() || c == '_' {
            let length = remaining
                .char_indices()
                .find(|(_, c)| !c.is_alphanumeric() && *c != '_')
                .map_or(remaining.len(), |(offset, _)| offset);
            offset += length;
            TokenKind::Identifier(&module[start..offset])
        } else {
            offset += c.len_utf8();
            TokenKind::Punctuation(c)
        };
        tokens.push(Token {
            kind,
            span: start..offset,
            string_comments: string_comments.into_boxed_slice(),
        });
    }
    Ok(tokens)
}

fn bsl_string(input: &str) -> Result<(usize, BslString<'_>), &'static str> {
    let mut chars = input.char_indices().skip(1).peekable();
    let mut value = String::new();
    let mut comments = Vec::new();
    let mut patched = false;
    let mut continuation = 0;
    while let Some((offset, c)) = chars.next() {
        match c {
            '"' if chars.peek().is_some_and(|(_, next)| *next == '"') => {
                chars.next();
                value.push('"');
            }
            '"' => {
                return Ok((
                    offset + 1,
                    BslString {
                        value,
                        comments,
                        patched,
                    },
                ));
            }
            '\r' | '\n' => {
                let (pipe, has_comment, has_directive) = bsl_continuation(input, &mut chars)?;
                if has_comment {
                    comments.push((continuation, &input[offset..pipe]));
                }
                patched |= has_directive;
                continuation += 1;
                value.push('\n');
            }
            _ => value.push(c),
        }
    }
    Err("unterminated BSL string")
}

fn bsl_continuation(
    input: &str,
    chars: &mut Peekable<impl Iterator<Item = (usize, char)>>,
) -> Result<(usize, bool, bool), &'static str> {
    let mut has_comment = false;
    let mut has_directive = false;
    loop {
        while chars
            .peek()
            .is_some_and(|(_, next)| matches!(next, ' ' | '\t' | '\r' | '\n'))
        {
            chars.next();
        }
        match chars.next() {
            Some((pipe, '|')) => return Ok((pipe, has_comment, has_directive)),
            Some((_, '/')) if chars.peek().is_some_and(|(_, next)| *next == '/') => {
                has_comment = true;
                chars.find(|(_, next)| matches!(next, '\r' | '\n'));
            }
            Some((hash, '#')) if is_extension_directive_line(&input[hash + 1..]) => {
                has_directive = true;
                chars.find(|(_, next)| matches!(next, '\r' | '\n'));
            }
            _ => return Err("missing continuation in multiline string"),
        }
    }
}

fn is_extension_directive_line(input: &str) -> bool {
    let text = input.split(['\r', '\n']).next().expect("first line");
    let directive = text.split("//").next().expect("directive before comment");
    matches!(
        directive.trim().to_lowercase().as_str(),
        "insert"
            | "endinsert"
            | "delete"
            | "enddelete"
            | "вставка"
            | "конецвставки"
            | "удаление"
            | "конецудаления"
    )
}

struct NstrVariant {
    language: String,
    text: String,
    prefix_lines: Range<usize>,
    text_lines: Range<usize>,
}

pub(crate) struct ExpressionLiteral {
    pub key: String,
    pub span: Range<usize>,
    pub variants: BTreeMap<String, String>,
}

/// DcsNStrUtil handles calls with a single literal argument. Each occurrence
/// has its own span, but repeated text at the same address shares a key.
pub(crate) fn expression_literals(
    expression: &str,
    prefix: &str,
    source_language: &str,
) -> Vec<ExpressionLiteral> {
    let Ok(tokens) = tokenize(expression, &line_starts(expression)) else {
        return Vec::new();
    };
    let mut result = Vec::new();
    for call in tokens.windows(4) {
        let TokenKind::Identifier(name) = call[0].kind else {
            continue;
        };
        if !(name.eq_ignore_ascii_case("NStr") || name.to_lowercase() == "нстр")
            || !call[1].is_punctuation('(')
            || !call[3].is_punctuation(')')
        {
            continue;
        }
        let TokenKind::String(value) = &call[2].kind else {
            continue;
        };
        let Ok(parsed) = parse_variants(value) else {
            continue;
        };
        let variants: BTreeMap<_, _> = parsed.into_iter().map(|v| (v.language, v.text)).collect();
        if let Some(source) = variants
            .get(&source_language.to_ascii_lowercase())
            .filter(|v| !v.is_empty())
        {
            result.push(ExpressionLiteral {
                key: format!("{prefix}.NStr.{source}.Value"),
                span: call[2].span.clone(),
                variants,
            });
        }
    }
    result
}

fn parse_variants(input: &str) -> Result<Vec<NstrVariant>, &'static str> {
    let mut chars = input.chars().peekable();
    let mut result: Vec<NstrVariant> = Vec::new();
    let mut line = 0;
    let mut previous_end = 0;
    loop {
        line += skip_space(&mut chars);
        if chars.peek().is_none() {
            break;
        }
        let mut code = String::new();
        while chars
            .peek()
            .is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        {
            code.push(chars.next().expect("peeked"));
        }
        if !language_code(&code) {
            return Err("invalid NStr language code");
        }
        line += skip_space(&mut chars);
        if chars.next() != Some('=') {
            return Err("expected = after NStr language code");
        }
        line += skip_space(&mut chars);
        if chars.next() != Some('\'') {
            return Err("expected a quoted NStr value");
        }
        let text = variant_text(&mut chars)?;
        let language = code.to_ascii_lowercase();
        if result.iter().any(|variant| variant.language == language) {
            return Err("repeated NStr language code");
        }
        let text_end = line + text.bytes().filter(|&b| b == b'\n').count();
        result.push(NstrVariant {
            language,
            text,
            prefix_lines: previous_end..line,
            text_lines: line..text_end,
        });
        previous_end = text_end;
        line = text_end + skip_space(&mut chars);
        match chars.next() {
            None => break,
            Some(';') => (),
            _ => return Err("expected ; between NStr variants"),
        }
    }
    if result.is_empty() {
        Err("NStr has no language variants")
    } else {
        Ok(result)
    }
}

fn skip_space(chars: &mut Peekable<Chars<'_>>) -> usize {
    let mut lines = 0;
    while chars.peek().is_some_and(|c| c.is_whitespace()) {
        lines += usize::from(chars.next() == Some('\n'));
    }
    lines
}

fn variant_text(chars: &mut Peekable<Chars<'_>>) -> Result<String, &'static str> {
    let mut text = String::new();
    while let Some(c) = chars.next() {
        if c != '\'' {
            text.push(c);
        } else if chars.peek() == Some(&'\'') {
            chars.next();
            text.push('\'');
        } else {
            return Ok(text);
        }
    }
    Err("unterminated NStr value")
}

fn normalized_line_breaks(text: &str) -> Cow<'_, str> {
    // The BSL decoder reads one LF for each continuation, whatever line ending the module uses.
    if text.contains('\r') {
        Cow::Owned(text.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(text)
    }
}

fn order_like_language_tool(variants: &mut [NstrVariant]) {
    // V8ParametersStringParser uses Java HashMap by default. Its bucket order
    // gives ru/en/ro, while entries in the same bucket keep insertion order.
    let capacity = (variants.len() * 4).div_ceil(3).max(16).next_power_of_two();
    variants.sort_by_key(|variant| {
        let hash = variant.language.bytes().fold(0_u32, |hash, byte| {
            hash.wrapping_mul(31).wrapping_add(u32::from(byte))
        });
        (hash ^ (hash >> 16)) as usize & (capacity - 1)
    });
}

fn encode_literal(variants: &[NstrVariant], literal: &Token<'_>, module: &str) -> String {
    let line_break = if module.contains("\r\n") {
        "\r\n"
    } else if module.contains('\r') && !module.contains('\n') {
        "\r"
    } else {
        "\n"
    };
    let original = &module[literal.span.clone()];
    let mut indents = original.split(['\r', '\n']).skip(1).filter_map(|line| {
        let (indent, _) = line.split_once('|')?;
        indent
            .chars()
            .all(|c| matches!(c, ' ' | '\t'))
            .then_some(indent)
    });
    // EDT measures the prefix up to the opening quote in UTF-16 units. A
    // source tab counts as four positions and the result rounds to whole tabs.
    let line_prefix = module[..literal.span.start]
        .rsplit(['\r', '\n'])
        .next()
        .unwrap_or_default();
    let columns = line_prefix.encode_utf16().count() + 3 * line_prefix.matches('\t').count();
    let tabs = (columns + 2) / 4;
    let initial_indent = "\t".repeat(if tabs == 0 { 2 } else { tabs });
    let mut indent = initial_indent.as_str();
    let mut continue_line = |encoded: &mut String, comment_prefix: Option<&str>| {
        indent = indents.next().unwrap_or(indent);
        if let Some(comment_prefix) = comment_prefix {
            encoded.push_str(comment_prefix);
        } else {
            encoded.push_str(line_break);
            encoded.push_str(indent);
        }
        encoded.push('|');
    };
    let mut encoded = String::from("\"");
    let mut comments: BTreeMap<_, _> = literal.string_comments.iter().copied().collect();
    for (index, variant) in variants.iter().enumerate() {
        if index > 0 {
            encoded.push(';');
            let comment_at = comments
                .range(variant.prefix_lines.clone())
                .next()
                .map(|(&line, _)| line);
            let prefix = comment_at.and_then(|line| comments.remove(&line));
            continue_line(&mut encoded, prefix);
        }
        encoded.push_str(&variant.language);
        encoded.push_str(" = '");
        let mut text_lines = variant.text_lines.clone();
        for c in variant.text.chars() {
            match c {
                '\'' => encoded.push_str("''"),
                '"' => encoded.push_str("\"\""),
                '\n' => {
                    let prefix = text_lines.next().and_then(|line| comments.remove(&line));
                    continue_line(&mut encoded, prefix);
                }
                _ => encoded.push(c),
            }
        }
        encoded.push('\'');
    }
    encoded.push('"');
    if comments.is_empty() {
        return encoded;
    }

    // Keep comments from removed continuation lines in order before the call punctuation.
    for (_, prefix) in comments {
        let end = prefix.rfind(['\r', '\n']).expect("continuation line break");
        encoded.push_str(&prefix[..=end]);
    }
    encoded.push_str(indent);
    encoded
}

/// Shared by BSL modules and embedded NStr calls in data composition expressions.
pub(crate) fn placeholder_issue(
    expected: &Option<BTreeMap<&str, usize>>,
    value: &str,
    policy: NstrPlaceholderPolicy,
) -> Option<(&'static str, bool)> {
    match (expected, placeholders(value)) {
        (None, _) => Some(("malformed source placeholder blocks", true)),
        (_, None) => Some(("malformed placeholder in", true)),
        (Some(expected), Some(actual)) if *expected != actual => Some((
            "changed placeholders in",
            policy != NstrPlaceholderPolicy::LanguageTool,
        )),
        _ => None,
    }
}

pub(crate) fn placeholders(text: &str) -> Option<BTreeMap<&str, usize>> {
    let mut result = BTreeMap::new();
    let bytes = text.as_bytes();
    let mut offset = 0;
    while offset < bytes.len() {
        let start = offset;
        let marker = bytes[offset];
        offset += 1;
        if marker == b'%' && bytes.get(offset) == Some(&b'%') {
            offset += 1;
            continue;
        }
        let close = match marker {
            b'%' => Some(b'%'),
            b'[' => Some(b']'),
            _ => None,
        };
        if let Some(length) = close.and_then(|close| named_placeholder(&text[offset..], close)) {
            offset += length + 1;
            *result.entry(&text[start..offset]).or_insert(0) += 1;
            continue;
        }
        if marker != b'%' {
            continue;
        }

        let parenthesized = bytes.get(offset) == Some(&b'(');
        let first = offset + usize::from(parenthesized);
        // Only a digit after "%(" indicates parenthesized placeholder syntax.
        match bytes.get(first) {
            Some(b'1'..=b'9') => (),
            Some(b'0') if parenthesized => return None,
            _ => continue,
        }
        let mut end = first + 1;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        if parenthesized && bytes.get(end) != Some(&b')') {
            return None;
        }

        *result.entry(&text[first..end]).or_insert(0) += 1;
        offset = end + usize::from(parenthesized);
    }
    Some(result)
}

fn named_placeholder(text: &str, close: u8) -> Option<usize> {
    let mut chars = text.char_indices();
    let (_, first) = chars.next()?;
    if !first.is_alphabetic() && first != '_' {
        return None;
    }
    let (end, next) = chars.find(|(_, c)| !c.is_alphanumeric() && *c != '_')?;
    (next == char::from(close)).then_some(end)
}
