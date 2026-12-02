use crate::bsl::{Token, TokenKind, line_at, line_starts, tokenize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy)]
pub(super) enum SymbolKind {
    Parameter,
    Variable,
}

pub(super) struct Symbol<'a> {
    pub name: &'a str,
    pub at: usize,
    pub kind: SymbolKind,
}

#[derive(Default)]
pub(super) struct Scope<'a> {
    pub symbols: BTreeMap<String, Symbol<'a>>,
    pub queries: BTreeSet<String>,
    other_assignments: BTreeSet<String>,
}

pub(super) struct Method<'a> {
    pub name: &'a str,
    pub at: usize,
    pub end: usize,
    pub body: usize,
    pub exported: bool,
    pub scope: Scope<'a>,
}

pub(super) struct Parsed<'a> {
    pub lines: Vec<usize>,
    pub tokens: Vec<Token<'a>>,
    pub methods: Vec<Method<'a>>,
    pub module: Scope<'a>,
    directives: Vec<Option<usize>>,
}

pub(super) type SyntaxError = (usize, String);

impl<'a> Parsed<'a> {
    pub fn new(text: &'a str) -> Result<Self, SyntaxError> {
        let lines = line_starts(text);
        let tokens = tokenize(text, &lines).map_err(|error| (error.line, error.message))?;
        let directives = directive_positions(&tokens, &lines);
        let mut parsed = Self {
            tokens,
            lines,
            methods: Vec::new(),
            module: Scope::default(),
            directives,
        };
        parsed.check_delimiters()?;
        parsed.check_blocks()?;
        parsed.collect_declarations()?;
        parsed.collect_implicit_variables();
        Ok(parsed)
    }

    pub fn line(&self, index: usize) -> usize {
        line_at(&self.lines, self.tokens[index].span.start)
    }

    pub fn word(&self, index: usize) -> Option<&'a str> {
        match &self.tokens.get(index)?.kind {
            TokenKind::Identifier(word) => Some(*word),
            _ => None,
        }
    }

    pub fn is(&self, index: usize, value: char) -> bool {
        self.tokens
            .get(index)
            .is_some_and(|token| token.is_punctuation(value))
    }

    pub fn keyword(&self, index: usize) -> Option<&'static str> {
        keyword(self.word(index)?)
    }

    pub fn method_at(&self, index: usize) -> Option<usize> {
        self.methods
            .partition_point(|method| method.at <= index)
            .checked_sub(1)
            .filter(|last| index <= self.methods[*last].end)
    }

    pub fn prefixed(&self, index: usize, value: char) -> bool {
        index
            .checked_sub(1)
            .is_some_and(|prev| self.is(prev, value))
    }

    pub fn directive_at(&self, index: usize) -> Option<usize> {
        self.directives[index]
    }

    fn error(&self, index: usize, message: impl Into<String>) -> SyntaxError {
        (self.line(index), message.into())
    }

    fn check_delimiters(&self) -> Result<(), SyntaxError> {
        let mut stack = Vec::new();
        for (index, token) in self.tokens.iter().enumerate() {
            match token.kind {
                TokenKind::Punctuation(open @ ('(' | '[')) => stack.push((open, index)),
                TokenKind::Punctuation(close @ (')' | ']')) => {
                    let expected = if close == ')' { '(' } else { '[' };
                    if stack.pop().is_none_or(|(open, _)| open != expected) {
                        return Err(self.error(index, "unmatched closing delimiter"));
                    }
                }
                _ => (),
            }
        }
        if let Some((_, index)) = stack.pop() {
            return Err(self.error(index, "unclosed expression delimiter"));
        }
        Ok(())
    }

    fn check_blocks(&self) -> Result<(), SyntaxError> {
        let mut blocks = Vec::new();
        for index in 0..self.tokens.len() {
            if self.directive_at(index).is_some() || self.prefixed(index, '.') {
                continue;
            }
            match self.keyword(index) {
                Some("If") => blocks.push(("EndIf", index)),
                Some("Do") => blocks.push(("EndDo", index)),
                Some("Try") => blocks.push(("EndTry", index)),
                Some(close @ ("EndIf" | "EndDo" | "EndTry"))
                    if blocks.pop().is_none_or(|(expected, _)| close != expected) =>
                {
                    return Err(self.error(index, "closing keyword does not match its BSL block"));
                }
                Some("EndFunction" | "EndProcedure") => {
                    if let Some((_, opened_at)) = blocks.last() {
                        return Err(
                            self.error(*opened_at, "unclosed block before end of BSL method")
                        );
                    }
                }
                _ => (),
            }
        }
        if let Some((_, opened_at)) = blocks.last() {
            return Err(self.error(*opened_at, "unclosed BSL block"));
        }
        Ok(())
    }

    fn collect_declarations(&mut self) -> Result<(), SyntaxError> {
        let mut cursor = 0;
        let mut current = None::<Method<'a>>;
        let mut method_names = BTreeSet::new();
        let mut expected_end = "";
        while cursor < self.tokens.len() {
            if self.prefixed(cursor, '.') || self.directive_at(cursor).is_some() {
                cursor += 1;
                continue;
            }
            match self.keyword(cursor) {
                Some(kind @ ("Procedure" | "Function")) => {
                    if current.is_some() {
                        return Err(self.error(cursor, "nested method declaration"));
                    }
                    let (method, next) = self.parse_header(cursor)?;
                    if !method_names.insert(method.name.to_lowercase()) {
                        return Err(
                            self.error(method.at, format!("duplicate method {}", method.name))
                        );
                    }
                    current = Some(method);
                    expected_end = if kind == "Procedure" {
                        "EndProcedure"
                    } else {
                        "EndFunction"
                    };
                    cursor = next;
                }
                Some(kind @ ("EndProcedure" | "EndFunction")) => {
                    let Some(mut method) = current.take().filter(|_| kind == expected_end) else {
                        return Err(self.error(
                            cursor,
                            "method closing keyword does not match its declaration",
                        ));
                    };
                    method.end = cursor;
                    self.methods.push(method);
                    cursor += 1;
                }
                Some("Var") => {
                    let mut next = cursor + 1;
                    loop {
                        let name = self.identifier(next)?;
                        let value = Symbol {
                            name,
                            at: next,
                            kind: SymbolKind::Variable,
                        };
                        let scope = current
                            .as_mut()
                            .map_or(&mut self.module, |method| &mut method.scope);
                        if scope.symbols.insert(name.to_lowercase(), value).is_some() {
                            return Err(self.error(next, format!("duplicate variable {name}")));
                        }
                        next += 1;
                        if self.keyword(next) == Some("Export") {
                            next += 1;
                        }
                        if !self.is(next, ',') {
                            break;
                        }
                        next += 1;
                    }
                    cursor = next;
                }
                _ => cursor += 1,
            }
        }
        if let Some(method) = current {
            return Err(self.error(method.at, "method has no closing keyword"));
        }
        Ok(())
    }

    fn parse_header(&self, declaration: usize) -> Result<(Method<'a>, usize), SyntaxError> {
        let at = declaration + 1;
        let name = self.identifier(at)?;
        if !self.is(at + 1, '(') {
            return Err(self.error(at, "method declaration has no parameter list"));
        }
        let mut cursor = at + 2;
        let mut scope = Scope::default();
        while !self.is(cursor, ')') {
            if self.keyword(cursor) == Some("Val") {
                cursor += 1;
            }
            let parameter = self.identifier(cursor)?;
            let symbol = Symbol {
                name: parameter,
                at: cursor,
                kind: SymbolKind::Parameter,
            };
            if scope
                .symbols
                .insert(parameter.to_lowercase(), symbol)
                .is_some()
            {
                return Err(self.error(cursor, format!("duplicate parameter {parameter}")));
            }
            cursor += 1;
            if self.is(cursor, '=') {
                cursor += 1;
                let mut nested = 0;
                while cursor < self.tokens.len() {
                    if nested == 0 && (self.is(cursor, ')') || self.is(cursor, ',')) {
                        break;
                    }
                    if self.is(cursor, '(') || self.is(cursor, '[') {
                        nested += 1;
                    } else if self.is(cursor, ')') || self.is(cursor, ']') {
                        nested -= 1;
                    }
                    cursor += 1;
                }
            }
            if self.is(cursor, ',') {
                cursor += 1;
            } else if !self.is(cursor, ')') {
                return Err(self.error(
                    cursor.min(self.tokens.len() - 1),
                    "unsupported method parameter declaration",
                ));
            }
        }
        cursor += 1;
        let exported = self.keyword(cursor) == Some("Export");
        cursor += usize::from(exported);
        Ok((
            Method {
                name,
                at,
                end: 0,
                body: cursor,
                exported,
                scope,
            },
            cursor,
        ))
    }

    fn identifier(&self, index: usize) -> Result<&'a str, SyntaxError> {
        self.word(index)
            .filter(|name| keyword(name).is_none())
            .ok_or_else(|| self.error(index.min(self.tokens.len() - 1), "expected an identifier"))
    }

    fn collect_implicit_variables(&mut self) {
        for i in 0..self.tokens.len() {
            let Some(name) = self.word(i).filter(|word| keyword(word).is_none()) else {
                continue;
            };
            let method = self.method_at(i);
            if method.is_some_and(|method| {
                i < self.methods[method].body || i == self.methods[method].end
            }) {
                continue;
            }
            let assignment = self.is(i + 1, '=') && self.statement_start(i, method);
            let loop_var = i > 0 && matches!(self.keyword(i - 1), Some("For" | "Each"));
            if !assignment && !loop_var {
                continue;
            }
            let query = assignment
                && self.keyword(i + 2) == Some("New")
                && self
                    .word(i + 3)
                    .is_some_and(|word| matches!(word.to_lowercase().as_str(), "query" | "запрос"));
            let name_key = name.to_lowercase();
            let scope = match method {
                Some(method)
                    if self.methods[method].scope.symbols.contains_key(&name_key)
                        || !self.module.symbols.contains_key(&name_key) =>
                {
                    &mut self.methods[method].scope
                }
                _ => &mut self.module,
            };
            scope.symbols.entry(name_key.clone()).or_insert(Symbol {
                name,
                at: i,
                kind: SymbolKind::Variable,
            });
            if query && !scope.other_assignments.contains(&name_key) {
                scope.queries.insert(name_key);
            } else {
                scope.queries.remove(&name_key);
                scope.other_assignments.insert(name_key);
            }
        }
    }

    pub(super) fn statement_start(&self, index: usize, method: Option<usize>) -> bool {
        if index == 0 || method.is_some_and(|method| self.methods[method].body == index) {
            return true;
        }
        self.is(index - 1, ';')
            || self.is(index - 1, ':')
            || matches!(
                self.keyword(index - 1),
                Some("Then" | "Else" | "Do" | "Try" | "Except" | "EndFunction" | "EndProcedure"),
            )
    }
}

fn directive_positions(tokens: &[Token<'_>], lines: &[usize]) -> Vec<Option<usize>> {
    let mut previous_line = 0;
    let mut directive_at = None;
    tokens
        .iter()
        .enumerate()
        .map(|(index, token)| {
            let line = line_at(lines, token.span.start);
            if line != previous_line {
                previous_line = line;
                directive_at = if token.is_punctuation('#') || token.is_punctuation('&') {
                    Some(index)
                } else {
                    None
                };
            }
            directive_at
        })
        .collect()
}

pub(super) fn keyword(word: &str) -> Option<&'static str> {
    Some(match word.to_lowercase().as_str() {
        "если" | "if" => "If",
        "тогда" | "then" => "Then",
        "иначеесли" | "elsif" => "ElsIf",
        "иначе" | "else" => "Else",
        "конецесли" | "endif" => "EndIf",
        "для" | "for" => "For",
        "каждого" | "each" => "Each",
        "из" | "in" => "In",
        "по" | "to" => "To",
        "пока" | "while" => "While",
        "цикл" | "do" => "Do",
        "конеццикла" | "enddo" => "EndDo",
        "процедура" | "procedure" => "Procedure",
        "функция" | "function" => "Function",
        "конецпроцедуры" | "endprocedure" => "EndProcedure",
        "конецфункции" | "endfunction" => "EndFunction",
        "перем" | "var" => "Var",
        "перейти" | "goto" => "Goto",
        "возврат" | "return" => "Return",
        "продолжить" | "continue" => "Continue",
        "прервать" | "break" => "Break",
        "и" | "and" => "And",
        "или" | "or" => "Or",
        "не" | "not" => "Not",
        "попытка" | "try" => "Try",
        "исключение" | "except" => "Except",
        "вызватьисключение" | "raise" => "Raise",
        "конецпопытки" | "endtry" => "EndTry",
        "новый" | "new" => "New",
        "знач" | "val" => "Val",
        "экспорт" | "export" => "Export",
        "истина" | "true" => "True",
        "ложь" | "false" => "False",
        "неопределено" | "undefined" => "Undefined",
        "null" => "Null",
        "асинх" | "async" => "Async",
        "ждать" | "await" => "Await",
        "выполнить" | "execute" => "Execute",
        "добавитьобработчик" | "addhandler" => "AddHandler",
        "удалитьобработчик" | "removehandler" => "RemoveHandler",
        _ => return None,
    })
}

pub(super) fn directive(word: &str) -> Option<&'static str> {
    Some(match word.to_lowercase().as_str() {
        "наклиенте" => "AtClient",
        "насервере" => "AtServer",
        "насерверебезконтекста" => "AtServerNoContext",
        "наклиентенасервере" => "AtClientAtServer",
        "наклиентенасерверебезконтекста" => {
            "AtClientAtServerNoContext"
        }
        "перед" => "Before",
        "после" => "After",
        "вместо" => "Instead",
        "изменениеиконтроль" => "ChangeAndValidate",
        "область" => "Region",
        "конецобласти" => "EndRegion",
        "клиент" => "Client",
        "сервер" => "Server",
        "тонкийклиент" => "ThinClient",
        "вебклиент" => "WebClient",
        "внешнеесоединение" => "ExternalConnection",
        "толстыйклиентобычноеприложение" => {
            "ThickClientOrdinaryApplication"
        }
        "толстыйклиентуправляемоеприложение" => {
            "ThickClientManagedApplication"
        }
        "мобильныйклиент" => "MobileClient",
        "мобильноеавтономноеприложение" => "MobileStandaloneServer",
        _ => return None,
    })
}
