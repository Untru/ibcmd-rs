mod xml;

use crate::xml_apply::registered_languages;
use crate::{
    BslCommonModule, BslModelChange, BslModelModule, BslModelOptions, BslModelReference,
    DictionaryProject, Domain, KeyCase, Lookup, Outcome, Storage, resolve, translate_bsl_model,
};
use ibcmd_edt::{TranslationResourceKind, TranslationSourceFormat, translation_resource};
use ibcmd_xml::{
    XmlReader,
    source_tree::{SourceEntry, SourcePath, SourceTree},
};
use std::collections::{BTreeMap, BTreeSet};

/// One input in a base/extension bundle. Each extension identifies the owner
/// of its supplied base configuration explicitly.
pub struct ModelTreeInput<'a> {
    pub owner: &'a str,
    pub base_owner: Option<&'a str>,
    pub format: TranslationSourceFormat,
    pub source: &'a SourceTree,
}

pub struct ModelTreeOptions<'a> {
    pub storages: &'a [Storage],
    pub key_case: KeyCase,
}

#[derive(Debug, Eq, PartialEq)]
pub struct ModelTreeChange {
    pub owner: String,
    pub source: String,
    pub target: String,
    pub line: Option<usize>,
    pub source_path: SourcePath,
    pub dictionary_key: String,
}

#[derive(Debug, Eq, PartialEq)]
pub struct ModelTreeDiagnostic {
    pub owner: String,
    pub source_path: SourcePath,
    pub line: Option<usize>,
    pub dictionary_key: Option<String>,
    pub message: String,
}

#[derive(Debug)]
pub struct ModelTreeOutput {
    /// Output order is identical to the input order.
    pub trees: Vec<SourceTree>,
    pub changes: Vec<ModelTreeChange>,
    pub diagnostics: Vec<ModelTreeDiagnostic>,
}

struct Declaration {
    owner: usize,
    path: SourcePath,
    source: String,
    target: String,
    uuid: Option<String>,
    borrowed: Option<String>,
    dictionary_key: String,
    explicit: bool,
    global: bool,
}

struct SourceModule<'a> {
    owner: usize,
    file: &'a SourceEntry,
    resource: String,
    common: Option<usize>,
    form: Option<String>,
}

pub fn translate_model_trees(
    inputs: &[ModelTreeInput<'_>],
    projects: &[DictionaryProject],
    options: &ModelTreeOptions<'_>,
) -> Result<ModelTreeOutput, String> {
    let dependencies = dependencies(inputs)?;
    let owners = dependencies
        .iter()
        .map(|chain| {
            chain
                .iter()
                .map(|index| inputs[*index].owner)
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let mut diagnostics = Vec::new();
    let mut declarations = Vec::new();
    let mut modules = Vec::new();
    let mut forms = BTreeMap::new();
    let languages = inputs
        .iter()
        .map(|input| {
            registered_languages(input.source, input.format)
                .map(|mut languages| languages.remove("en"))
                .map_err(|error| format!("{}: {error}", input.owner))
        })
        .collect::<Result<Vec<_>, _>>()?;
    for (owner, input) in inputs.iter().enumerate() {
        for file in input.source.entries() {
            let path = file.path();
            if path.as_str().starts_with(".ibcmd-provenance/") {
                continue;
            }
            let resource = translation_resource(input.format, input.owner, path)
                .map_err(|error| error.to_string())?;
            let Some(resource) = resource else {
                if file.kind() == ibcmd_xml::source_tree::SourceKind::Module {
                    return Err(located(input, path, "unrecognized BSL module layout"));
                }
                continue;
            };
            match resource.kind {
                TranslationResourceKind::Metadata => {
                    if resource.dictionary_path.as_str() == "Configuration/Configuration" {
                        continue;
                    }
                    let document = XmlReader::from_slice(file.bytes())
                        .map_err(|error| located(input, path, error))?;
                    let found = xml::declarations(document.root(), input.format, &resource)
                        .map_err(|reason| located(input, path, reason))?;
                    for node in found {
                        let mut declaration = Declaration {
                            owner,
                            path: path.clone(),
                            source: node.qualified.clone(),
                            target: node.name.to_owned(),
                            uuid: node.uuid,
                            borrowed: node.borrowed,
                            dictionary_key: node.dictionary_key,
                            explicit: false,
                            global: node.global,
                        };
                        if !node.qualified.starts_with("Language.") {
                            let lookup = Lookup {
                                domain: Domain::Model,
                                language: "en",
                                owners: &owners[owner],
                                storages: options.storages,
                                key_case: options.key_case,
                                context: Some((
                                    resource.dictionary_path.as_str(),
                                    &declaration.dictionary_key,
                                )),
                                source: node.name,
                            };
                            match resolve(projects, &lookup) {
                                Outcome::Translated(entry) => {
                                    if !valid_name(&entry.value) {
                                        return Err(located(
                                            input,
                                            path,
                                            format!(
                                                "invalid target name {:?} from {}:{}",
                                                entry.value,
                                                entry.file.display(),
                                                entry.line
                                            ),
                                        ));
                                    }
                                    declaration.target = entry.value.clone();
                                    declaration.explicit =
                                        !entry.value.eq_ignore_ascii_case(node.name);
                                }
                                Outcome::Conflict(entries) => {
                                    let locations = entries
                                        .iter()
                                        .map(|entry| {
                                            format!("{}:{}", entry.file.display(), entry.line)
                                        })
                                        .collect::<Vec<_>>()
                                        .join(", ");
                                    return Err(located(
                                        input,
                                        path,
                                        format!(
                                            "conflicting dictionary entries for {}: {locations}",
                                            declaration.dictionary_key
                                        ),
                                    ));
                                }
                                outcome => diagnostics.push(ModelTreeDiagnostic {
                                    owner: input.owner.to_owned(),
                                    source_path: path.clone(),
                                    line: None,
                                    dictionary_key: Some(declaration.dictionary_key.clone()),
                                    message: if matches!(outcome, Outcome::Missing) {
                                        "model dictionary entry missing"
                                    } else {
                                        "empty model dictionary entry"
                                    }
                                    .to_owned(),
                                }),
                            }
                        }
                        declarations.push(declaration);
                    }
                }
                TranslationResourceKind::Module => modules.push(SourceModule {
                    owner,
                    file,
                    resource: resource.dictionary_path.to_string(),
                    common: None,
                    form: xml::owner_form(&resource),
                }),
                TranslationResourceKind::Form => {
                    if let Some(form) = xml::owner_form(&resource) {
                        forms.insert((owner, form), file);
                    }
                }
                TranslationResourceKind::Template | TranslationResourceKind::Flowchart => {}
            }
        }
    }

    let adoptions = bind_adoption(inputs, &dependencies, &mut declarations)?;
    let mut changes = plan_names(inputs, &dependencies, &declarations)?;
    for module in &mut modules {
        if let Some(name) = module
            .resource
            .strip_prefix("CommonModules/")
            .and_then(|path| path.split_once('/'))
            .map(|(name, _)| name)
        {
            module.common = declarations.iter().position(|item| {
                item.owner == module.owner && item.source == format!("CommonModule.{name}")
            });
        }
    }
    let form_declarations = declarations
        .iter()
        .enumerate()
        .filter(|(_, declaration)| {
            matches!(
                declaration_shape(&declaration.source).0,
                "Form" | "CommonForm"
            )
        })
        .map(|(index, declaration)| ((declaration.owner, declaration.source.as_str()), index))
        .collect::<BTreeMap<_, _>>();
    let adopted_forms = |owner: usize, form: &str| {
        let declaration = form_declarations.get(&(owner, form)).copied();
        std::iter::successors(declaration.and_then(|index| adoptions[index]), |index| {
            adoptions[*index]
        })
        .map(|index| {
            let base = &declarations[index];
            (base.owner, base.source.as_str())
        })
    };
    if changes.iter().any(|change| {
        matches!(
            declaration_shape(&change.source).0,
            "Attribute" | "TabularSection"
        ) && change.source.rsplit('.').next().map(str::to_lowercase)
            != change.target.rsplit('.').next().map(str::to_lowercase)
    }) {
        let bindings = forms
            .iter()
            .map(|((owner, form), file)| {
                let input = &inputs[*owner];
                let bindings = xml::form_object_bindings(file, input.format)
                    .map_err(|error| located(input, file.path(), error))?;
                Ok(((*owner, form.as_str()), bindings))
            })
            .collect::<Result<BTreeMap<_, _>, String>>()?;
        let renames = owners
            .iter()
            .map(|owners| xml::FileRenames::new(owners, &changes))
            .collect::<Vec<_>>();
        for module in &modules {
            let Some(form) = module.form.as_deref() else {
                continue;
            };
            let mut scope = BTreeMap::new();
            for bindings in std::iter::once((module.owner, form))
                .chain(adopted_forms(module.owner, form))
                .filter_map(|key| bindings.get(&key))
            {
                for (name, value) in bindings {
                    scope.entry(name.as_str()).or_insert(value.as_deref());
                }
            }
            if !scope.values().any(Option::is_some) {
                continue;
            }
            let input = &inputs[module.owner];
            let path = module.file.path();
            let text = std::str::from_utf8(module.file.bytes())
                .map_err(|error| located(input, path, error))?;
            match crate::bsl_model::affected_bsl_member(text, |receiver, members, access| {
                let owner = scope.get(receiver.to_lowercase().as_str()).copied()??;
                let original = format!("{receiver}.{members}");
                let updated =
                    xml::rename_data_member(receiver, members, owner, &renames[module.owner])?;
                (updated.to_lowercase() != original.to_lowercase()).then(|| {
                    format!("cannot verify BSL form member {access:?} of {owner} after rename to {updated:?}")
                })
            }) {
                Ok(None) => {}
                Ok(Some((line, message))) | Err((line, message)) => {
                    return Err(format!("{}:{path}:{line}: {message}", input.owner));
                }
            }
        }
    }
    let statements = modules
        .iter()
        .map(|module| {
            let input = &inputs[module.owner];
            let text = std::str::from_utf8(module.file.bytes())
                .map_err(|error| located(input, module.file.path(), error))?;
            Ok(BslModelModule {
                resource: &module.resource,
                owners: &owners[module.owner],
                text,
                common_module: module.common.map(|index| {
                    let common = &declarations[index];
                    let name = common
                        .source
                        .strip_prefix("CommonModule.")
                        .expect("common module namespace");
                    BslCommonModule {
                        name,
                        target_name: (common.target != name).then_some(common.target.as_str()),
                        global: common.global,
                    }
                }),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let paths = bsl_references(&changes);
    let paths = paths
        .iter()
        .map(|(owner, source, target)| BslModelReference {
            owner: Some(owner),
            source,
            target,
        })
        .collect::<Vec<_>>();
    let bsl = translate_bsl_model(
        &statements,
        projects,
        &BslModelOptions {
            storages: options.storages,
            key_case: options.key_case,
            references: &paths,
        },
    )
    .map_err(|error| error.to_string())?;
    let mut modules_by_path = BTreeMap::new();
    let mut handlers = BTreeMap::<_, &[BslModelChange]>::new();
    for (index, module) in modules.iter().enumerate() {
        modules_by_path.insert((module.owner, module.file.path()), index);
        if let Some(form) = module.form.as_deref() {
            handlers.insert((module.owner, form), &bsl[index].methods);
        }
        changes.extend(
            bsl[index]
                .methods
                .iter()
                .filter(|binding| binding.source != binding.target)
                .map(|binding| ModelTreeChange {
                    owner: inputs[module.owner].owner.to_owned(),
                    source: format!("{}.Method.{}", module.resource, binding.source),
                    target: format!("{}.Method.{}", module.resource, binding.target),
                    line: Some(binding.line),
                    source_path: module.file.path().clone(),
                    dictionary_key: format!("Method.{}.Name", binding.source),
                }),
        );
        diagnostics.extend(
            bsl[index]
                .diagnostics
                .iter()
                .map(|diagnostic| ModelTreeDiagnostic {
                    owner: inputs[module.owner].owner.to_owned(),
                    source_path: module.file.path().clone(),
                    line: Some(diagnostic.line),
                    dictionary_key: diagnostic.key.clone(),
                    message: diagnostic.message.clone(),
                }),
        );
    }
    let mut trees = Vec::new();
    for (owner, input) in inputs.iter().enumerate() {
        let english = dependencies[owner]
            .iter()
            .find_map(|i| languages[*i].as_deref())
            .ok_or_else(|| {
                format!(
                    "{}: configuration has no registered English language",
                    input.owner
                )
            })?;
        let scope = dependencies[owner]
            .iter()
            .map(|i| inputs[*i].owner)
            .collect::<Vec<_>>();
        let renames = xml::FileRenames::new(&scope, &changes);
        let mut entries = Vec::with_capacity(input.source.entries().len());
        for file in input.source.entries() {
            let path = renames
                .output_path(file.path(), input.format)
                .map_err(|error| located(input, file.path(), error))?;
            let bytes = if let Some(index) = modules_by_path.get(&(owner, file.path())) {
                let module = &modules[*index];
                let mut text = bsl[*index].text.clone();
                if input.base_owner.is_some() {
                    let base = module_declaration(module, &declarations)
                        .and_then(|declaration| adoptions[declaration])
                        .and_then(|base| {
                            modules.iter().position(|module| {
                                module_declaration(module, &declarations) == Some(base)
                            })
                        });
                    text = xml::interceptors(
                        input,
                        file.path(),
                        &text,
                        base.map(|i| bsl[i].methods.as_slice()),
                    )?;
                }
                (text.as_bytes() != file.bytes()).then(|| text.into_bytes())
            } else if xml::is_source_xml(file.path()) {
                let form = xml::form_from_path(file.path(), input.format);
                let method_bindings = form
                    .as_deref()
                    .and_then(|form| handlers.get(&(owner, form)))
                    .copied()
                    .unwrap_or_default();
                let base_methods = form
                    .as_deref()
                    .into_iter()
                    .flat_map(|form| adopted_forms(owner, form))
                    .filter_map(|base| handlers.get(&base).copied())
                    .collect::<Vec<_>>();
                xml::rewrite_file(
                    input,
                    file,
                    english,
                    &renames,
                    method_bindings,
                    &base_methods,
                )
                .map_err(|error| located(input, file.path(), error))?
            } else {
                None
            };
            let entry = if let Some(bytes) = bytes {
                SourceEntry::from_bytes(path, bytes)
            } else {
                file.with_path(path)
            }
            .map_err(|error| located(input, file.path(), error))?;
            entries.push(entry);
        }
        trees.push(SourceTree::new(entries).map_err(|error| format!("{}: {error}", input.owner))?);
    }
    // Variables and parameters are local to BSL and cannot rename XML references.
    for (module, output) in modules.iter().zip(bsl) {
        changes.extend(output.variable_renames.into_iter().map(|rename| {
            let source = format!("{}.{}", rename.scope, rename.binding.source);
            let target = format!("{}.{}", rename.scope, rename.binding.target);
            ModelTreeChange {
                owner: inputs[module.owner].owner.to_owned(),
                source: format!("{}.{source}", module.resource),
                target: format!("{}.{target}", module.resource),
                line: Some(rename.binding.line),
                source_path: module.file.path().clone(),
                dictionary_key: format!("{source}.Name"),
            }
        }));
    }
    Ok(ModelTreeOutput {
        trees,
        changes,
        diagnostics,
    })
}

fn module_declaration(module: &SourceModule<'_>, declarations: &[Declaration]) -> Option<usize> {
    module.common.or_else(|| {
        let form = module.form.as_deref()?;
        declarations
            .iter()
            .position(|declaration| declaration.owner == module.owner && declaration.source == form)
    })
}

fn dependencies(inputs: &[ModelTreeInput<'_>]) -> Result<Vec<Vec<usize>>, String> {
    let mut ids = BTreeMap::new();
    if inputs.is_empty() {
        return Err("model translation requires a source configuration".into());
    }
    for (index, input) in inputs.iter().enumerate() {
        if input.owner.trim().is_empty() || ids.insert(input.owner, index).is_some() {
            return Err(format!(
                "empty or duplicate model tree owner {:?}",
                input.owner
            ));
        }
    }
    inputs
        .iter()
        .enumerate()
        .map(|(index, input)| {
            let mut visited = BTreeSet::new();
            let mut chain = Vec::new();
            let mut next = Some(index);
            while let Some(current) = next {
                if !visited.insert(current) {
                    return Err(format!("cyclic base configuration for {}", input.owner));
                }
                chain.push(current);
                next = inputs[current]
                    .base_owner
                    .map(|owner| {
                        ids.get(owner)
                            .copied()
                            .ok_or_else(|| format!("base configuration {owner:?} was not supplied"))
                    })
                    .transpose()?;
            }
            Ok(chain)
        })
        .collect()
}

fn bind_adoption(
    inputs: &[ModelTreeInput<'_>],
    dependencies: &[Vec<usize>],
    declarations: &mut [Declaration],
) -> Result<Vec<Option<usize>>, String> {
    let mut ordered = (0..declarations.len()).collect::<Vec<_>>();
    ordered.sort_by_key(|i| dependencies[declarations[*i].owner].len());
    let mut adoptions = vec![None; declarations.len()];
    for (i, declaration) in declarations.iter().enumerate() {
        let Some(uuid) = declaration.borrowed.as_deref() else {
            continue;
        };
        let path = &declaration.path;
        let input = &inputs[declaration.owner];
        let base = dependencies[declaration.owner]
            .iter()
            .skip(1)
            .find_map(|base| {
                declarations
                    .iter()
                    .position(|other| other.owner == *base && other.uuid.as_deref() == Some(uuid))
            })
            .ok_or_else(|| {
                located(
                    input,
                    path,
                    format!("unresolved adopted object UUID {uuid}"),
                )
            })?;
        adoptions[i] = Some(base);
    }
    let origin = |mut declaration: usize| {
        while let Some(base) = adoptions[declaration] {
            declaration = base;
        }
        declaration
    };
    for i in ordered {
        let Some(base) = adoptions[i] else {
            continue;
        };
        let declaration = &declarations[i];
        let base = &declarations[base];
        let input = &inputs[declaration.owner];
        let path = &declaration.path;
        let (family, parent) = declaration_shape(&declaration.source);
        let (base_family, base_parent) = declaration_shape(&base.source);
        if family != base_family || parent.is_some() != base_parent.is_some() {
            return Err(located(
                input,
                path,
                format!(
                    "adopted metadata family mismatch: {} refers to {}",
                    declaration.source, base.source
                ),
            ));
        }
        if let (Some(parent), Some(base_parent)) = (parent, base_parent) {
            let parent_index = |owner, name: &str| {
                let folded = name.to_lowercase();
                declarations
                    .iter()
                    .position(|item| item.owner == owner && item.source.to_lowercase() == folded)
            };
            let same_parent = parent_index(declaration.owner, parent)
                .zip(parent_index(base.owner, base_parent))
                .is_some_and(|(parent, base_parent)| {
                    adoptions[parent].is_some() && origin(parent) == origin(base_parent)
                });
            if !same_parent {
                return Err(located(
                    input,
                    path,
                    format!(
                        "adopted metadata parent mismatch: {} refers to {}",
                        declaration.source, base.source
                    ),
                ));
            }
        }
        if declaration.explicit && declaration.target != base.target {
            return Err(located(
                input,
                path,
                format!(
                    "adopted target {:?} conflicts with base name {:?}",
                    declaration.target, base.target
                ),
            ));
        }
        declarations[i].target = base.target.clone();
    }
    Ok(adoptions)
}

fn declaration_shape(source: &str) -> (&str, Option<&str>) {
    let (prefix, _) = source.rsplit_once('.').expect("qualified declaration");
    prefix
        .rsplit_once('.')
        .map_or((prefix, None), |(parent, family)| (family, Some(parent)))
}

fn plan_names(
    inputs: &[ModelTreeInput<'_>],
    dependencies: &[Vec<usize>],
    declarations: &[Declaration],
) -> Result<Vec<ModelTreeChange>, String> {
    let original = declarations
        .iter()
        .map(|item| {
            (
                (item.owner, item.source.to_lowercase()),
                item.target.as_str(),
            )
        })
        .collect::<BTreeMap<_, _>>();
    if original.len() != declarations.len() {
        return Err("duplicate source metadata identity in a model owner".into());
    }
    let mut names = BTreeMap::new();
    let mut changes = Vec::new();
    for declaration in declarations {
        let mut parts = declaration.source.split('.').collect::<Vec<_>>();
        let mut prefix = String::new();
        for (i, part) in parts.iter_mut().enumerate() {
            if i > 0 {
                prefix.push('.');
            }
            prefix.push_str(part);
            if i % 2 == 1
                && let Some(name) = original.get(&(declaration.owner, prefix.to_lowercase()))
            {
                *part = name;
            }
        }
        let target = parts.join(".");
        if names
            .insert((declaration.owner, target.to_lowercase()), declaration)
            .is_some()
        {
            return Err(located(
                &inputs[declaration.owner],
                &declaration.path,
                format!("target metadata name collides: {target}"),
            ));
        }
        if declaration.source != target {
            changes.push(ModelTreeChange {
                owner: inputs[declaration.owner].owner.to_owned(),
                source: declaration.source.clone(),
                target,
                line: None,
                source_path: declaration.path.clone(),
                dictionary_key: declaration.dictionary_key.clone(),
            });
        }
    }
    for ((owner, target), declaration) in &names {
        for base in dependencies[*owner].iter().skip(1) {
            if let Some(other) = names.get(&(*base, target.clone()))
                && declaration.source.to_lowercase() != other.source.to_lowercase()
            {
                return Err(located(
                    &inputs[*owner],
                    &declaration.path,
                    format!(
                        "target metadata name collides with base {}: {target}",
                        inputs[*base].owner
                    ),
                ));
            }
        }
    }
    Ok(changes)
}

type ReferenceParts<'a> = (&'a str, Vec<&'a str>, Vec<&'a str>);

fn bsl_references(changes: &[ModelTreeChange]) -> Vec<ReferenceParts<'_>> {
    changes
        .iter()
        .filter_map(|change| {
            let mut source = change.source.split('.').collect::<Vec<_>>();
            let mut target = change.target.split('.').collect::<Vec<_>>();
            let manager = match source.first().copied()? {
                "Catalog" => "Catalogs",
                "Document" => "Documents",
                "Enum" => "Enums",
                "DataProcessor" => "DataProcessors",
                "Report" => "Reports",
                "Constant" => "Constants",
                "InformationRegister" => "InformationRegisters",
                "AccumulationRegister" => "AccumulationRegisters",
                _ => return None,
            };
            if source.len() != 2 {
                return None;
            }
            source[0] = manager;
            target[0] = manager;
            Some((change.owner.as_str(), source, target))
        })
        .collect()
}

fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && chars.all(|c| c.is_alphanumeric() || c == '_')
}

fn located(input: &ModelTreeInput<'_>, path: &SourcePath, error: impl std::fmt::Display) -> String {
    format!("{}:{}: {error}", input.owner, path.as_str())
}
