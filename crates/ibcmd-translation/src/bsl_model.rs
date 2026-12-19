mod parser;
mod query;

use self::parser::{Parsed, Scope, SymbolKind, directive, keyword};
use crate::{DictionaryProject, Domain, KeyCase, Lookup, Outcome, Storage, resolve};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// An owner-qualified set of BSL modules. Names and resources refer to the
/// source model and stay stable throughout dictionary lookup.
pub struct BslModelModule<'a> {
    pub resource: &'a str,
    pub owners: &'a [&'a str],
    pub common_module: Option<BslCommonModule<'a>>,
    pub text: &'a str,
}

pub struct BslCommonModule<'a> {
    pub name: &'a str,
    pub target_name: Option<&'a str>,
    pub global: bool,
}

/// A typed configuration reference with canonical BSL manager names.
pub struct BslModelReference<'a> {
    pub owner: Option<&'a str>,
    pub source: &'a [&'a str],
    pub target: &'a [&'a str],
}

pub struct BslModelOptions<'a> {
    pub storages: &'a [Storage],
    pub key_case: KeyCase,
    pub references: &'a [BslModelReference<'a>],
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BslModelChange {
    pub source: String,
    pub target: String,
    pub line: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BslModelVariableRename {
    /// Dictionary key prefix for this declaration's scope and kind.
    pub scope: String,
    pub binding: BslModelChange,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BslModelDiagnostic {
    pub line: usize,
    pub key: Option<String>,
    pub message: String,
}

#[derive(Debug, Eq, PartialEq)]
pub struct BslModelOutput {
    pub text: String,
    /// All resolved method declarations, including unchanged bindings.
    pub methods: Vec<BslModelChange>,
    /// Renamed module variables, local variables and parameters.
    pub variable_renames: Vec<BslModelVariableRename>,
    pub diagnostics: Vec<BslModelDiagnostic>,
}

#[derive(Debug, Eq, PartialEq)]
pub struct BslModelError {
    pub resource: String,
    pub line: usize,
    pub message: String,
}

impl fmt::Display for BslModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.resource, self.line, self.message)
    }
}

impl std::error::Error for BslModelError {}

type Names = BTreeMap<String, String>;

pub(crate) fn affected_bsl_member(
    text: &str,
    mut affected: impl FnMut(&str, &str, &str) -> Option<String>,
) -> Result<Option<(usize, String)>, (usize, String)> {
    let syntax = Parsed::new(text)?;
    let mut index_starts = Vec::new();
    let mut index_ends = BTreeMap::new();
    for index in 0..syntax.tokens.len() {
        if syntax.is(index, '[') {
            index_starts.push(index);
        } else if syntax.is(index, ']')
            && let Some(start) = index_starts.pop()
        {
            index_ends.insert(start, index + 1);
        }
    }
    for index in 0..syntax.tokens.len() {
        let Some(root) = syntax.word(index) else {
            continue;
        };
        if !syntax.is(index + 1, '.')
            || syntax.prefixed(index, '.')
            || syntax.prefixed(index, '~')
            || syntax.directive_at(index).is_some()
        {
            continue;
        }
        let folded = root.to_lowercase();
        if syntax.module.symbols.contains_key(&folded)
            || syntax
                .method_at(index)
                .is_some_and(|method| syntax.methods[method].scope.symbols.contains_key(&folded))
        {
            continue;
        }
        let (receiver, mut dot) = match folded.as_str() {
            "thisform" | "этаформа"
                if syntax.is(index + 3, '.')
                    && let Some(attribute) = syntax.word(index + 2) =>
            {
                (attribute, index + 3)
            }
            _ => (root, index + 1),
        };
        let mut members = Vec::new();
        while syntax.is(dot, '.')
            && let Some(word) = syntax.word(dot + 1)
            && !syntax.is(dot + 2, '(')
        {
            members.push(word);
            dot += 2;
            while let Some(after_index) = index_ends.get(&dot) {
                dot = *after_index;
            }
        }
        if members.is_empty() {
            continue;
        }
        let access = &text[syntax.tokens[index].span.start..syntax.tokens[dot - 1].span.end];
        if let Some(message) = affected(receiver, &members.join("."), access) {
            return Ok(Some((syntax.line(index), message)));
        }
    }
    Ok(None)
}

struct ModulePlan {
    methods: Names,
    variables: Names,
    locals: Vec<Names>,
    findings: ModelFindings,
}

#[derive(Default)]
struct ModelFindings {
    variable_renames: Vec<BslModelVariableRename>,
    diagnostics: Vec<BslModelDiagnostic>,
}

struct ModelLookup<'a, 'm> {
    module: &'m BslModelModule<'a>,
    projects: &'m [DictionaryProject],
    options: &'m BslModelOptions<'a>,
}

/// Translates supported RU→EN syntax and applies a joint rename plan. An error
/// returns no translated module, including modules that preceded the error.
pub fn translate_bsl_model(
    modules: &[BslModelModule<'_>],
    projects: &[DictionaryProject],
    options: &BslModelOptions<'_>,
) -> Result<Vec<BslModelOutput>, BslModelError> {
    let mut parsed = Vec::new();
    let mut plans = Vec::new();
    let mut common = BTreeMap::new();
    let mut common_targets = BTreeMap::new();
    for (index, module) in modules.iter().enumerate() {
        let Some(owner) = module.owners.first().filter(|owner| !owner.is_empty()) else {
            return Err(error(module, 1, "a module owner is required"));
        };
        if module.resource.is_empty() {
            return Err(error(module, 1, "a module resource is required"));
        }
        if let Some(external) = &module.common_module {
            let source_name = external.name.to_lowercase();
            let target = external.target_name.unwrap_or(external.name);
            if !valid_identifier(target) {
                return Err(error(
                    module,
                    1,
                    format!("invalid target module name {target:?}"),
                ));
            }
            if common.insert((*owner, source_name), index).is_some()
                || common_targets
                    .insert((*owner, target.to_lowercase()), index)
                    .is_some()
            {
                return Err(error(
                    module,
                    1,
                    format!("common module name collision for {target:?}"),
                ));
            }
        }
        let syntax =
            Parsed::new(module.text).map_err(|(line, message)| error(module, line, message))?;
        let lookup = ModelLookup {
            module,
            projects,
            options,
        };
        plans.push(lookup.plan(&syntax)?);
        parsed.push(syntax);
    }
    check_global_export_collisions(modules, &parsed, &plans)?;

    let renamed = !options.references.is_empty()
        || modules.iter().any(|module| {
            module.common_module.as_ref().is_some_and(|common| {
                common
                    .target_name
                    .is_some_and(|target| target != common.name)
            })
        })
        || plans.iter().any(|plan| renames_identifiers(&plan.methods));
    modules
        .iter()
        .zip(&parsed)
        .zip(&plans)
        .map(|((module, syntax), plan)| {
            let lookup = ModelLookup {
                module,
                projects,
                options,
            };
            let renamed = renamed || renames_identifiers(&plan.variables);
            let mut edits = BTreeMap::new();
            let mut diagnostics = plan.findings.diagnostics.clone();
            query::plan(&lookup, syntax, &mut edits, &mut diagnostics)?;
            for index in 0..syntax.tokens.len() {
                if let Some(replacement) = rewrite_token(
                    &lookup,
                    syntax,
                    plan,
                    index,
                    &common,
                    &common_targets,
                    modules,
                    &parsed,
                    &plans,
                    renamed,
                )? {
                    edits.insert(index, replacement);
                }
            }
            let mut text = module.text.to_owned();
            for (index, value) in edits.into_iter().rev() {
                text.replace_range(syntax.tokens[index].span.clone(), &value);
            }
            Ok(BslModelOutput {
                text,
                methods: syntax
                    .methods
                    .iter()
                    .map(|method| BslModelChange {
                        source: method.name.to_owned(),
                        target: plan.methods[&method.name.to_lowercase()].clone(),
                        line: syntax.line(method.at),
                    })
                    .collect(),
                variable_renames: plan.findings.variable_renames.clone(),
                diagnostics,
            })
        })
        .collect()
}

fn check_global_export_collisions(
    modules: &[BslModelModule<'_>],
    parsed: &[Parsed<'_>],
    plans: &[ModulePlan],
) -> Result<(), BslModelError> {
    struct Export<'a> {
        source: String,
        target: &'a str,
        target_key: String,
        module: usize,
        line: usize,
    }

    let mut exports = BTreeMap::<&str, Vec<Export<'_>>>::new();
    for (index, module) in modules.iter().enumerate() {
        if !module
            .common_module
            .as_ref()
            .is_some_and(|common| common.global)
        {
            continue;
        }
        for method in parsed[index]
            .methods
            .iter()
            .filter(|method| method.exported)
        {
            let source = method.name.to_lowercase();
            let target = &plans[index].methods[&source];
            exports.entry(module.owners[0]).or_default().push(Export {
                source,
                target,
                target_key: target.to_lowercase(),
                module: index,
                line: parsed[index].line(method.at),
            });
        }
    }
    let scopes = modules
        .iter()
        .map(|module| module.owners)
        .collect::<BTreeSet<_>>();
    for scope in scopes {
        let mut sources = BTreeSet::new();
        let mut targets = BTreeMap::<&str, &Export<'_>>::new();
        for owner in scope {
            let Some(owned) = exports.get(owner) else {
                continue;
            };
            for export in owned
                .iter()
                .filter(|export| !sources.contains(export.source.as_str()))
            {
                if let Some(previous) = targets.insert(&export.target_key, export)
                    && previous.source != export.source
                {
                    return Err(error(
                        &modules[export.module],
                        export.line,
                        format!(
                            "global method name collision for {:?} with {}:{}",
                            export.target, modules[previous.module].resource, previous.line,
                        ),
                    ));
                }
            }
            // Calls resolve an original name in the nearest owner first.
            sources.extend(owned.iter().map(|export| export.source.as_str()));
        }
    }
    Ok(())
}

impl ModelLookup<'_, '_> {
    fn reference(
        &self,
        matches: impl Fn(&BslModelReference<'_>) -> bool,
    ) -> Option<&BslModelReference<'_>> {
        self.module
            .owners
            .iter()
            .find_map(|owner| {
                self.options
                    .references
                    .iter()
                    .find(|reference| reference.owner == Some(owner) && matches(reference))
            })
            .or_else(|| {
                self.options
                    .references
                    .iter()
                    .find(|reference| reference.owner.is_none() && matches(reference))
            })
    }

    fn plan(&self, syntax: &Parsed<'_>) -> Result<ModulePlan, BslModelError> {
        let mut findings = ModelFindings::default();
        let mut methods = Names::new();
        for method in &syntax.methods {
            let key = format!("Method.{}.Name", method.name);
            let value = self.name(
                &key,
                method.name,
                syntax.line(method.at),
                &mut findings.diagnostics,
            )?;
            methods.insert(method.name.to_lowercase(), value);
        }
        self.check_collision(&methods, 1, "methods")?;
        let variables = self.scope_names(syntax, &syntax.module, None, &mut findings)?;
        let mut locals = Vec::new();
        for method in &syntax.methods {
            let names =
                self.scope_names(syntax, &method.scope, Some(method.name), &mut findings)?;
            locals.push(names);
        }
        Ok(ModulePlan {
            methods,
            variables,
            locals,
            findings,
        })
    }

    fn scope_names(
        &self,
        syntax: &Parsed<'_>,
        scope: &Scope<'_>,
        method: Option<&str>,
        findings: &mut ModelFindings,
    ) -> Result<Names, BslModelError> {
        let mut names = Names::new();
        for (folded, symbol) in &scope.symbols {
            let class = match symbol.kind {
                SymbolKind::Parameter => "Param",
                SymbolKind::Variable => "Var",
            };
            let prefix = method.map_or_else(
                || class.to_owned(),
                |method| format!("Method.{method}.{class}"),
            );
            let key = format!("{prefix}.{}.Name", symbol.name);
            let line = syntax.line(symbol.at);
            let target = self.name(&key, symbol.name, line, &mut findings.diagnostics)?;
            if target != symbol.name {
                findings.variable_renames.push(BslModelVariableRename {
                    scope: prefix,
                    binding: BslModelChange {
                        source: symbol.name.to_owned(),
                        target: target.clone(),
                        line,
                    },
                });
            }
            names.insert(folded.clone(), target);
        }
        self.check_collision(&names, 1, method.unwrap_or("module variables"))?;
        Ok(names)
    }

    fn name(
        &self,
        key: &str,
        source: &str,
        line: usize,
        diagnostics: &mut Vec<BslModelDiagnostic>,
    ) -> Result<String, BslModelError> {
        let lookup = Lookup {
            domain: Domain::Model,
            language: "en",
            owners: self.module.owners,
            storages: self.options.storages,
            key_case: self.options.key_case,
            context: Some((self.module.resource, key)),
            source,
        };
        let message = match resolve(self.projects, &lookup) {
            Outcome::Translated(entry) if valid_identifier(&entry.value) => {
                return Ok(entry.value.clone());
            }
            Outcome::Translated(entry) => {
                return Err(error(
                    self.module,
                    line,
                    format!(
                        "invalid target name {:?} at {}:{}",
                        entry.value,
                        entry.file.display(),
                        entry.line
                    ),
                ));
            }
            Outcome::Conflict(entries) => {
                let origins = entries
                    .iter()
                    .map(|entry| format!("{}:{}", entry.file.display(), entry.line))
                    .collect::<Vec<_>>()
                    .join(", ");
                return Err(error(
                    self.module,
                    line,
                    format!("conflicting dictionary entries for {key}: {origins}"),
                ));
            }
            Outcome::Missing => "model dictionary entry missing",
            Outcome::Empty(_) => "empty model dictionary entry",
        };
        diagnostics.push(BslModelDiagnostic {
            line,
            key: Some(key.to_owned()),
            message: message.to_owned(),
        });
        Ok(source.to_owned())
    }

    fn check_collision(
        &self,
        names: &Names,
        line: usize,
        scope: &str,
    ) -> Result<(), BslModelError> {
        let mut targets = BTreeMap::new();
        for (before, target) in names {
            if let Some(previous) = targets.insert(target.to_lowercase(), before) {
                return Err(error(
                    self.module,
                    line,
                    format!("target name {target:?} collides in {scope}: {previous} and {before}"),
                ));
            }
        }
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
fn rewrite_token(
    lookup: &ModelLookup<'_, '_>,
    syntax: &Parsed<'_>,
    plan: &ModulePlan,
    index: usize,
    common: &BTreeMap<(&str, String), usize>,
    common_targets: &BTreeMap<(&str, String), usize>,
    modules: &[BslModelModule<'_>],
    parsed: &[Parsed<'_>],
    plans: &[ModulePlan],
    renamed: bool,
) -> Result<Option<String>, BslModelError> {
    let Some(word) = syntax.word(index) else {
        return Ok(None);
    };
    let folded = word.to_lowercase();
    let previous = index.checked_sub(1);
    let method_index = syntax.method_at(index);
    let locals = method_index.map(|i| &plan.locals[i]);
    let local = |folded: &str| {
        locals
            .and_then(|locals| locals.get(folded))
            .or_else(|| plan.variables.get(folded))
    };
    let target_variable = |name: &str| {
        locals.is_some_and(|names| has_target_name(names, name))
            || has_target_name(&plan.variables, name)
    };
    let call = syntax.is(index + 1, '(');
    let failure = |message| error(lookup.module, syntax.line(index), message);
    let changes_dynamic_bindings = || renamed || locals.is_some_and(renames_identifiers);
    let dynamic_failure =
        || failure("dynamic BSL reference cannot be verified under this rename plan".to_owned());
    if let Some(at) = syntax.directive_at(index) {
        let region = syntax.word(at + 1).is_some_and(|directive| {
            matches!(directive.to_lowercase().as_str(), "область" | "region")
        });
        return Ok((index == at + 1 || !region)
            .then(|| directive(word).or_else(|| keyword(word)))
            .flatten()
            .filter(|alias| word != *alias)
            .map(str::to_owned));
    }
    if syntax.prefixed(index, '~') {
        return Ok(None);
    }
    if !syntax.prefixed(index, '.') {
        if syntax.keyword(index) == Some("Execute") && changes_dynamic_bindings() {
            return Err(dynamic_failure());
        }
        if let Some(alias) = keyword(word) {
            return Ok((word != alias).then(|| alias.to_owned()));
        }
        if previous.is_some_and(|i| syntax.keyword(i) == Some("New"))
            && let Some(alias) = constructor(&folded)
        {
            return Ok(Some(alias.to_owned()));
        }
        if call || method_index.is_some_and(|i| syntax.methods[i].at == index) {
            if let Some(value) = plan.methods.get(&folded) {
                return Ok((word != value).then(|| value.clone()));
            }
            let global_exports = |owner| {
                modules
                    .iter()
                    .enumerate()
                    .filter(move |(_, module)| {
                        module.owners.first() == Some(owner)
                            && module
                                .common_module
                                .as_ref()
                                .is_some_and(|common| common.global)
                    })
                    .flat_map(move |(i, _)| {
                        parsed[i]
                            .methods
                            .iter()
                            .filter(|method| method.exported)
                            .map(move |method| (i, method))
                    })
            };
            for owner in lookup.module.owners {
                let mut matches = global_exports(owner)
                    .filter(|(_, method)| method.name.to_lowercase() == folded);
                if let Some((i, method)) = matches.next() {
                    if matches.next().is_some() {
                        return Err(failure(format!("ambiguous global method {word}")));
                    }
                    let value = &plans[i].methods[&folded];
                    if has_target_name(&plan.methods, value) {
                        return Err(failure(format!(
                            "global method {word:?} would be shadowed by local method {value:?}"
                        )));
                    }
                    let target_key = value.to_lowercase();
                    let target_binding = lookup.module.owners.iter().find_map(|owner| {
                        let mut candidates = global_exports(owner).filter(|(module, method)| {
                            plans[*module].methods[&method.name.to_lowercase()].to_lowercase()
                                == target_key
                        });
                        let (module, method) = candidates.next()?;
                        Some((module, method.at, candidates.next().is_some()))
                    });
                    if let Some((module, at, ambiguous)) = target_binding {
                        if ambiguous {
                            return Err(failure(format!(
                                "global method {word:?} would be ambiguous as {value:?}"
                            )));
                        }
                        if module != i || at != method.at {
                            return Err(failure(format!(
                                "global method {word:?} would resolve to {} as {value:?}",
                                modules[module].resource
                            )));
                        }
                    }
                    return Ok((word != value).then(|| value.clone()));
                }
            }
            let Some(target) = global_function(&folded) else {
                return Ok(None);
            };
            if target == "Eval" && changes_dynamic_bindings() {
                return Err(dynamic_failure());
            }
            if has_target_name(&plan.methods, target) {
                return Err(failure(format!(
                    "platform function {word:?} would be shadowed by local method {target:?}"
                )));
            }
            if lookup.module.owners.iter().any(|owner| {
                global_exports(owner).any(|(i, method)| {
                    plans[i].methods[&method.name.to_lowercase()].eq_ignore_ascii_case(target)
                })
            }) {
                return Err(failure(format!(
                    "platform function {word:?} would be shadowed by global method {target:?}"
                )));
            }
            return Ok((!word.eq_ignore_ascii_case(target)).then(|| target.to_owned()));
        }
        if let Some(value) = local(&folded) {
            if locals
                .is_some_and(|names| !names.contains_key(&folded) && has_target_name(names, value))
            {
                return Err(failure(format!(
                    "module variable {word:?} would be shadowed by local name {value:?}"
                )));
            }
            return Ok((word != value).then(|| value.clone()));
        }
        if syntax.is(index + 1, '.') {
            if let Some(i) = common_module_target(lookup, common, &folded) {
                let common = modules[i]
                    .common_module
                    .as_ref()
                    .expect("common module index");
                let target = common.target_name.unwrap_or(common.name);
                if target_variable(target) {
                    return Err(failure(format!(
                        "common module {word:?} would be shadowed by variable {target:?}"
                    )));
                }
                if let Some(other) =
                    common_module_target(lookup, common_targets, &target.to_lowercase())
                    && other != i
                {
                    return Err(failure(format!(
                        "common module {word:?} would resolve to {} as {target:?}",
                        modules[other].resource
                    )));
                }
                return Ok(common
                    .target_name
                    .filter(|target| word != *target)
                    .map(str::to_owned));
            }
            let Some(alias) = manager_alias(&folded) else {
                return Ok(None);
            };
            if target_variable(alias) {
                return Err(failure(format!(
                    "metadata manager {word:?} would be shadowed by variable {alias:?}"
                )));
            }
            if let Some(other) = common_module_target(lookup, common_targets, &alias.to_lowercase())
            {
                return Err(failure(format!(
                    "metadata manager {word:?} would resolve to {} as {alias:?}",
                    modules[other].resource
                )));
            }
            return Ok((word != alias).then(|| alias.to_owned()));
        }
    } else if let Some(receiver) = index.checked_sub(2).and_then(|i| syntax.word(i)) {
        let receiver_fold = receiver.to_lowercase();
        let receiver_at = index - 2;
        if !syntax.prefixed(receiver_at, '.') && local(&receiver_fold).is_none() {
            if let Some(i) = common_module_target(lookup, common, &receiver_fold) {
                if !call {
                    return Ok(None);
                }
                if let Some(found) = parsed[i]
                    .methods
                    .iter()
                    .find(|m| m.name.to_lowercase() == folded && m.exported)
                {
                    let target = &plans[i].methods[&found.name.to_lowercase()];
                    return Ok((word != target).then(|| target.clone()));
                }
                return Err(failure(format!(
                    "cannot resolve exported method {receiver}.{word}"
                )));
            }
            if let Some(reference) = lookup.reference(|reference| {
                reference.source.len() == reference.target.len()
                    && reference.source.len() >= 2
                    && reference.source[0].to_lowercase()
                        == manager_alias(&receiver_fold)
                            .unwrap_or(receiver)
                            .to_lowercase()
                    && reference.source[1].to_lowercase() == folded
            }) {
                return Ok((word != reference.target[1]).then(|| reference.target[1].to_owned()));
            }
        }
        if receiver_at >= 2 && syntax.is(receiver_at - 1, '.') {
            let root_at = receiver_at - 2;
            if let Some(root) = syntax.word(root_at).map(str::to_lowercase)
                && !syntax.prefixed(root_at, '.')
                && local(&root).is_none()
                && common_module_target(lookup, common, &root).is_none()
                && manager_alias(&root).is_some()
                && call
                && folded == "пустаяссылка"
            {
                return Ok(Some("EmptyRef".to_owned()));
            }
        }
        let query = method_index
            .is_some_and(|m| syntax.methods[m].scope.queries.contains(&receiver_fold))
            || locals.is_none_or(|locals| !locals.contains_key(&receiver_fold))
                && syntax.module.queries.contains(&receiver_fold);
        if !syntax.prefixed(receiver_at, '.') && query {
            return Ok(match folded.as_str() {
                "текст" => Some("Text"),
                "установитьпараметр" if call => Some("SetParameter"),
                "выполнить" if call => Some("Execute"),
                _ => None,
            }
            .map(str::to_owned));
        }
    }
    Ok(None)
}

fn has_target_name(names: &Names, name: &str) -> bool {
    let folded = name.to_lowercase();
    names.values().any(|target| target.to_lowercase() == folded)
}

fn renames_identifiers(names: &Names) -> bool {
    names
        .iter()
        .any(|(source, target)| source != &target.to_lowercase())
}

fn common_module_target(
    lookup: &ModelLookup<'_, '_>,
    common: &BTreeMap<(&str, String), usize>,
    folded: &str,
) -> Option<usize> {
    lookup
        .module
        .owners
        .iter()
        .find_map(|owner| common.get(&(*owner, folded.to_owned())).copied())
}

fn valid_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|first| first == '_' || first.is_alphabetic())
        && chars.all(|c| c == '_' || c.is_alphanumeric())
        && keyword(name).is_none()
}

fn global_function(word: &str) -> Option<&'static str> {
    Some(match word {
        "нстр" | "nstr" => "NStr",
        "значениезаполнено" | "valueisfilled" => "ValueIsFilled",
        "сообщить" | "message" => "Message",
        "стрдлина" | "strlen" => "StrLen",
        "стрзаменить" | "strreplace" => "StrReplace",
        "сокрлп" | "trimall" => "TrimAll",
        "тип" | "type" => "Type",
        "типзнч" | "typeof" => "TypeOf",
        "вычислить" | "eval" => "Eval",
        _ => return None,
    })
}

fn constructor(word: &str) -> Option<&'static str> {
    Some(match word {
        "запрос" => "Query",
        "массив" => "Array",
        "структура" => "Structure",
        "соответствие" => "Map",
        "списокзначений" => "ValueList",
        "таблицазначений" => "ValueTable",
        "описаниеоповещения" => "NotifyDescription",
        _ => return None,
    })
}

fn manager_alias(word: &str) -> Option<&'static str> {
    Some(match word {
        "справочники" | "catalogs" => "Catalogs",
        "документы" | "documents" => "Documents",
        "перечисления" | "enums" => "Enums",
        "обработки" | "dataprocessors" => "DataProcessors",
        "отчеты" | "отчёты" | "reports" => "Reports",
        "константы" | "constants" => "Constants",
        "регистрысведений" | "informationregisters" => "InformationRegisters",
        "регистрынакопления" | "accumulationregisters" => "AccumulationRegisters",
        _ => return None,
    })
}

fn error(module: &BslModelModule<'_>, line: usize, message: impl Into<String>) -> BslModelError {
    BslModelError {
        resource: module.resource.to_owned(),
        line,
        message: message.into(),
    }
}
