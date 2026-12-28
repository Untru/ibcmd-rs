//! Adopted descriptors whose controlled properties have direct XML projections.
use crate::{
    EdtError,
    borrowed_children::{Children, collection_kind},
    borrowed_compound::{self, Compound},
    borrowed_enum_values::EnumValues,
    borrowed_form,
    borrowed_form_calls::Calls,
    borrowed_languages::{
        attribute, child, insert_before, leaf_text, namespace, remove_child, replace_child,
        require_unqualified_element, required_text, serialize, value,
    },
    borrowed_nested_forms::Forms,
    borrowed_predefined::Predefined,
    borrowed_type, bounded,
};
use ibcmd_core::identity::ObjectUuid;
use ibcmd_xml::{AttributeKind, XmlElement, XmlNode, XmlReader};
use morph1c_core::{ir::FormBody, version::FormatVersion};
use rayon::prelude::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

const MDCLASS: &str = "http://g5.1c.ru/v8/dt/metadata/mdclass";
const EXTENSION: &str = "http://g5.1c.ru/v8/dt/metadata/mdclass/extension";
const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";
const CORE: &str = "http://g5.1c.ru/v8/dt/mcore";
const XR: &str = "http://v8.1c.ru/8.3/xcf/readable";

struct Shape {
    kind: &'static str,
    directory: &'static str,
    checked: Option<(&'static str, &'static str)>,
}

const SHAPES: [Shape; 14] = [
    Shape {
        kind: "ChartOfCharacteristicTypes",
        directory: "ChartsOfCharacteristicTypes",
        checked: None,
    },
    Shape {
        kind: "CommonAttribute",
        directory: "CommonAttributes",
        checked: None,
    },
    Shape {
        kind: "CommonCommand",
        directory: "CommonCommands",
        checked: Some(("group", "Group")),
    },
    Shape {
        kind: "Constant",
        directory: "Constants",
        checked: None,
    },
    Shape {
        kind: "CommandGroup",
        directory: "CommandGroups",
        checked: Some(("category", "Category")),
    },
    Shape {
        kind: "CommonForm",
        directory: "CommonForms",
        checked: None,
    },
    Shape {
        kind: "CommonPicture",
        directory: "CommonPictures",
        checked: None,
    },
    Shape {
        kind: "DefinedType",
        directory: "DefinedTypes",
        checked: None,
    },
    Shape {
        kind: "Enum",
        directory: "Enums",
        checked: None,
    },
    Shape {
        kind: "EventSubscription",
        directory: "EventSubscriptions",
        checked: None,
    },
    Shape {
        kind: "FunctionalOption",
        directory: "FunctionalOptions",
        checked: Some(("location", "Location")),
    },
    Shape {
        kind: "Role",
        directory: "Roles",
        checked: None,
    },
    Shape {
        kind: "StyleItem",
        directory: "StyleItems",
        checked: Some(("type", "Type")),
    },
    Shape {
        kind: "Subsystem",
        directory: "Subsystems",
        checked: None,
    },
];

struct ExtensionBlock {
    edt: &'static str,
    designer: &'static str,
    input: &'static str,
    output: &'static str,
}

const ROLE_BLOCKS: &[ExtensionBlock] = &[ExtensionBlock {
    edt: "rights",
    designer: "Rights",
    input: "Rights.rights",
    output: "Rights.xml",
}];
const OBJECT_MODULE: ExtensionBlock = ExtensionBlock {
    edt: "objectModule",
    designer: "ObjectModule",
    input: "ObjectModule.bsl",
    output: "ObjectModule.bsl",
};
const MANAGER_MODULE: ExtensionBlock = ExtensionBlock {
    edt: "managerModule",
    designer: "ManagerModule",
    input: "ManagerModule.bsl",
    output: "ManagerModule.bsl",
};
const MANAGER_BLOCKS: &[ExtensionBlock] = &[MANAGER_MODULE];
const CHART_BLOCKS: &[ExtensionBlock] = &[OBJECT_MODULE, MANAGER_MODULE];
const CHART_CHECKED: &[(&str, &str)] = &[
    ("codeLength", "CodeLength"),
    ("codeAllowedLength", "CodeAllowedLength"),
    ("descriptionLength", "DescriptionLength"),
];
const CONSTANT_BLOCKS: &[ExtensionBlock] = &[
    ExtensionBlock {
        edt: "valueManagerModule",
        designer: "ValueManagerModule",
        input: "ValueManagerModule.bsl",
        output: "ValueManagerModule.bsl",
    },
    MANAGER_MODULE,
];
const COMMON_COMMAND_BLOCKS: &[ExtensionBlock] = &[ExtensionBlock {
    edt: "commandModule",
    designer: "CommandModule",
    input: "CommandModule.bsl",
    output: "CommandModule.bsl",
}];
const PICTURE_BLOCKS: &[ExtensionBlock] = &[ExtensionBlock {
    edt: "picture",
    designer: "Picture",
    input: "Picture",
    output: "Picture.xml",
}];

fn known_blocks(kind: &str) -> &'static [ExtensionBlock] {
    match kind {
        "Role" => ROLE_BLOCKS,
        "ChartOfCharacteristicTypes" => CHART_BLOCKS,
        "Enum" => MANAGER_BLOCKS,
        "CommonCommand" => COMMON_COMMAND_BLOCKS,
        "CommonPicture" => PICTURE_BLOCKS,
        "Constant" => CONSTANT_BLOCKS,
        _ => &[],
    }
}

#[derive(Default)]
pub(crate) struct BorrowedDescriptors {
    pub(crate) child_folders: crate::child_folders::ChildFolders,
    descriptors: BTreeMap<String, Descriptor>,
    compounds: BTreeMap<String, (String, Compound)>,
    staged_inputs: BTreeMap<String, Vec<u8>>,
    adopted_compound_assets: BTreeSet<String>,
    ide_suppressions: BTreeSet<String>,
    base_forms: BTreeMap<String, FormBody>,
    common_form_calls: BTreeMap<String, Calls>,
    empty_command_interfaces: BTreeMap<String, ObjectUuid>,
}

struct Descriptor {
    shape: &'static Shape,
    name: String,
    own: ObjectUuid,
    base: Option<ObjectUuid>,
    input: Vec<u8>,
    controls: Controls,
    enum_values: Option<EnumValues>,
    predefined: Predefined,
    children: Children,
    forms: Forms,
}

#[derive(Default)]
struct Controls {
    extended_content: bool,
    extended_synonym: bool,
    extended_default_form: bool,
    extended_command_interface: bool,
    checked_predefined: bool,
    extended_predefined: bool,
    checked_properties: BTreeSet<&'static str>,
    // Keys are Extended properties. The value records whether EDT supplied the sidecar.
    extended_blocks: BTreeMap<&'static str, bool>,
}

fn has_type_extension(kind: &str) -> bool {
    matches!(
        kind,
        "ChartOfCharacteristicTypes" | "CommonAttribute" | "Constant" | "DefinedType"
    )
}

fn simple_reference(reference: &str, prefix: &str) -> bool {
    reference.strip_prefix(prefix).is_some_and(|name| {
        !name.is_empty()
            && !name.chars().any(|ch| ch == '.' || ch.is_whitespace())
            && bounded::component(name).is_ok()
    })
}

// Unlike the flat references of subsystems and functional options, each
// CommonAttribute item carries its own use mode. The ordinary codec writes
// these pairs in source order and checks their exact structure.
fn validate_attribute_content(root: &XmlElement) -> Result<(), EdtError> {
    let mut seen = BTreeSet::new();
    for node in root.children() {
        let XmlNode::Element(item) = node else {
            continue;
        };
        if item.name().raw() != "content" {
            continue;
        }
        for child in item.children() {
            if let XmlNode::Element(field) = child {
                require_unqualified_element(&[root, item], field)?;
            }
        }
        let reference = required_text(item, "metadata")?;
        let mode = required_text(item, "use")?;
        if !reference
            .split_once('.')
            .is_some_and(|(kind, name)| simple_reference(kind, "") && simple_reference(name, ""))
            || !seen.insert(reference)
        {
            return Err(EdtError::new(
                "invalid adopted common attribute content reference",
            ));
        }
        if ibcmd_format_schema::common_attribute::CONTENT_USE_VALUES
            .from_edt(Some(&mode))
            .is_none()
        {
            return Err(EdtError::new(
                "invalid adopted common attribute content use",
            ));
        }
    }
    if seen.is_empty() {
        return Err(EdtError::new("extended common attribute has no content"));
    }
    Ok(())
}

pub(crate) fn is_valid_command_group(group: &str) -> bool {
    (group.trim() == group
        && ibcmd_format_schema::form_commands::common_command_group_uuid(group).is_some())
        || simple_reference(group, "CommandGroup.")
}

impl BorrowedDescriptors {
    pub(crate) fn read<'a>(
        paths: impl Iterator<Item = &'a str>,
        root: &Path,
        version: FormatVersion,
    ) -> Result<Self, EdtError> {
        let mut result = Self::default();
        let paths: BTreeSet<_> = paths.collect();
        let mut compound_errors = Vec::new();
        for &path in &paths {
            let Some((directory, entry)) = path.split_once('/') else {
                continue;
            };
            if let Some(target) = suppression_target(path, &paths) {
                let bytes = fs::read(root.join(path)).map_err(EdtError::source)?;
                validate_ide_check_suppression(&target, &bytes)
                    .map_err(|error| EdtError::new(format!("{path}: {error}")))?;
                result.ide_suppressions.insert(path.to_owned());
                continue;
            }
            if let Some(family) = borrowed_compound::family(directory) {
                if let Some((name, file)) = entry.split_once('/')
                    && file.strip_suffix(".mdo") == Some(name)
                {
                    let bytes = fs::read(root.join(path)).map_err(EdtError::source)?;
                    let profile = crate::ir_pipeline::profile_from_format_version(version)?;
                    let owner = format!("{directory}/{name}");
                    match Compound::read(
                        family,
                        &owner,
                        &bytes,
                        &paths,
                        root,
                        profile,
                        &mut result.child_folders,
                    ) {
                        Ok(Some(mut compound)) => {
                            result
                                .staged_inputs
                                .append(&mut compound.forms.staged_bodies);
                            result
                                .adopted_compound_assets
                                .append(&mut compound.forms.consumed);
                            result
                                .compounds
                                .insert(path.to_owned(), (directory.to_owned(), compound));
                        }
                        Ok(None) => {}
                        Err(error) => {
                            if compound_errors.len() < 64 {
                                compound_errors.push(format!("{path}: {error}"));
                            }
                        }
                    }
                }
                continue;
            }
            let Some(shape) = SHAPES.iter().find(|shape| shape.directory == directory) else {
                continue;
            };
            let Some((owner_path, file)) = path.rsplit_once('/') else {
                continue;
            };
            let Some((collection, folder)) = owner_path.rsplit_once('/') else {
                continue;
            };
            if file.strip_suffix(".mdo") != Some(folder)
                || (collection != directory && shape.kind != "Subsystem")
            {
                continue;
            }
            let subsystem_parent = if shape.kind == "Subsystem" {
                subsystem_parent(entry)?
            } else {
                None
            };
            let bytes = fs::read(root.join(path)).map_err(EdtError::source)?;
            if shape.kind == "Subsystem"
                && let Some(input) = owned_subsystem_input(&bytes)
                    .map_err(|error| EdtError::new(format!("{path}: {error}")))?
            {
                result.staged_inputs.insert(path.to_owned(), input);
                continue;
            }
            if let Some(mut descriptor) = Descriptor::read(
                shape,
                folder,
                subsystem_parent.as_deref(),
                &bytes,
                root,
                &paths,
                version,
            )
            .map_err(|error| EdtError::new(format!("{path}: {error}")))?
            {
                result
                    .staged_inputs
                    .append(&mut descriptor.forms.staged_bodies);
                result
                    .adopted_compound_assets
                    .append(&mut descriptor.forms.consumed);
                if descriptor.shape.kind == "CommonForm" {
                    let relative = format!("{directory}/{folder}/BaseForm/Form.form");
                    if !paths.contains(relative.as_str()) {
                        return Err(EdtError::new(format!(
                            "missing exact adopted base form path {relative}"
                        )));
                    }
                    let bytes = borrowed_form::read(&root.join(&relative), version)
                        .map_err(|error| EdtError::new(format!("{relative}: {error}")))?;
                    result.base_forms.insert(relative, bytes);
                    let form = format!("{directory}/{folder}/Form.form");
                    let bytes = fs::read(root.join(&form)).map_err(EdtError::source)?;
                    if [
                        b"EventHandlerExtension".as_slice(),
                        b"FormExtensionCommandHandlerContainer".as_slice(),
                    ]
                    .into_iter()
                    .any(|token| bytes.windows(token.len()).any(|word| word == token))
                    {
                        let (body, calls) = Calls::prepare(&bytes)
                            .map_err(|error| EdtError::new(format!("{form}: {error}")))?;
                        if calls.is_typed() {
                            result.common_form_calls.insert(form.clone(), calls);
                            result.staged_inputs.insert(form, body);
                        }
                    }
                }
                if shape.kind == "Subsystem" && descriptor.controls.extended_command_interface {
                    let sidecar = format!("{owner_path}/CommandInterface.cmi");
                    if paths.contains(sidecar.as_str()) {
                        let bytes = fs::read(root.join(&sidecar)).map_err(EdtError::source)?;
                        validate_empty_command_interface(&bytes)
                            .map_err(|error| EdtError::new(format!("{sidecar}: {error}")))?;
                        result
                            .empty_command_interfaces
                            .insert(sidecar, descriptor.own);
                    }
                }
                for block in known_blocks(shape.kind) {
                    let sidecar = format!("{directory}/{folder}/{}", block.input);
                    let present = if shape.kind == "CommonPicture" {
                        adopted_picture_present(
                            &root.join(directory).join(folder),
                            file,
                            block.input,
                        )?
                    } else {
                        paths.contains(sidecar.as_str())
                    };
                    let blocks = &mut descriptor.controls.extended_blocks;
                    // EDT synchronizes a chart's manager module as Extended even if empty,
                    // and stores an explicit state independently of the optional module.
                    if (shape.kind, block.designer)
                        != ("ChartOfCharacteristicTypes", "ManagerModule")
                        && present != blocks.contains_key(block.designer)
                    {
                        return Err(EdtError::new(format!(
                            "{path}: adopted {} state and sidecar disagree ({sidecar})",
                            block.designer
                        )));
                    }
                    if present {
                        blocks.insert(block.designer, true);
                    }
                }
                result.descriptors.insert(path.to_owned(), descriptor);
            }
        }
        if !compound_errors.is_empty() {
            return Err(EdtError::new(compound_errors.join("\n")));
        }
        for path in paths
            .iter()
            .copied()
            .filter(|path| path.starts_with("Roles/") && path.ends_with("/Rights.rights"))
        {
            let bytes = fs::read(root.join(path)).map_err(EdtError::source)?;
            if let Some(normalized) = normalize_role_rights(&bytes) {
                result.staged_inputs.insert(path.to_owned(), normalized);
            }
        }
        let form_paths: Vec<&str> = paths
            .into_iter()
            .filter(|path| path.ends_with("/Form.form") && !result.consumed_asset(path))
            .collect();
        let normalized_forms: Vec<Result<_, EdtError>> = form_paths
            .into_par_iter()
            .map(|path| {
                let bytes = match result.staged_inputs.get(path) {
                    Some(bytes) => std::borrow::Cow::Borrowed(bytes.as_slice()),
                    None => std::borrow::Cow::Owned(
                        fs::read(root.join(path)).map_err(EdtError::source)?,
                    ),
                };
                if let Some(normalized) = borrowed_form::normalize_edt_form(&bytes)
                    .map_err(|error| EdtError::new(format!("{path}: {error}")))?
                {
                    Ok(Some((path.to_owned(), normalized)))
                } else {
                    Ok(None)
                }
            })
            .collect();
        for item in normalized_forms {
            if let Some((path, normalized)) = item? {
                result.staged_inputs.insert(path, normalized);
            }
        }
        Ok(result)
    }

    /// Validate and account EDT `.suppress` check-suppression sidecars on owned
    /// metadata objects in non-extension configurations (extensions use `read`).
    pub(crate) fn read_ide_suppressions<'a>(
        paths: impl Iterator<Item = &'a str>,
        root: &Path,
    ) -> Result<Self, EdtError> {
        let mut result = Self::default();
        let paths: BTreeSet<_> = paths.collect();
        for &path in &paths {
            if let Some(target) = suppression_target(path, &paths) {
                let bytes = fs::read(root.join(path)).map_err(EdtError::source)?;
                validate_ide_check_suppression(&target, &bytes)
                    .map_err(|error| EdtError::new(format!("{path}: {error}")))?;
                result.ide_suppressions.insert(path.to_owned());
            }
        }
        Ok(result)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.descriptors.is_empty()
            && self.child_folders.is_empty()
            && self.compounds.is_empty()
            && self.staged_inputs.is_empty()
            && self.ide_suppressions.is_empty()
    }

    pub(crate) fn codec_input(&self, path: &str) -> Option<&[u8]> {
        self.descriptors
            .get(path)
            .map(|entry| entry.input.as_slice())
            .or_else(|| {
                self.compounds
                    .get(path)
                    .map(|(_, entry)| entry.input.as_slice())
            })
            .or_else(|| self.staged_inputs.get(path).map(Vec::as_slice))
    }

    pub(crate) fn consumed_asset_paths(&self) -> impl Iterator<Item = &str> {
        self.base_forms
            .keys()
            .chain(self.empty_command_interfaces.keys())
            .chain(&self.adopted_compound_assets)
            .chain(&self.ide_suppressions)
            .map(String::as_str)
    }

    pub(crate) fn consumed_asset(&self, path: &str) -> bool {
        self.base_forms.contains_key(path)
            || self.empty_command_interfaces.contains_key(path)
            || self.adopted_compound_assets.contains(path)
            || self.ide_suppressions.contains(path)
    }

    pub(crate) fn into_empty_command_interfaces(self) -> BTreeMap<String, ObjectUuid> {
        self.empty_command_interfaces
    }

    pub(crate) fn write_codec_input(&self, root: &Path) -> Result<(), EdtError> {
        for (path, entry) in &self.descriptors {
            fs::write(root.join(path), &entry.input).map_err(EdtError::source)?;
        }
        for (path, (_, entry)) in &self.compounds {
            fs::write(root.join(path), &entry.input).map_err(EdtError::source)?;
        }
        for (path, body) in &self.staged_inputs {
            fs::write(root.join(path), body).map_err(EdtError::source)?;
        }
        for path in self.consumed_asset_paths() {
            fs::remove_file(root.join(path)).map_err(EdtError::source)?;
        }
        self.child_folders.align_stage(root)
    }

    pub(crate) fn write_designer(
        &self,
        root: &Path,
        version: FormatVersion,
        base_source: Option<&Path>,
        translation_proof: Option<&crate::DetachedFormTranslationProof>,
    ) -> Result<(), EdtError> {
        let profile = crate::ir_pipeline::profile_from_format_version(version)?;
        let compounds: Vec<_> = self.compounds.values().collect();
        let compound_results: Vec<Result<(), EdtError>> = compounds
            .into_par_iter()
            .map(|(directory, entry)| {
                entry.write_designer(root, directory, profile, base_source, translation_proof)
            })
            .collect();
        for result in compound_results {
            result?;
        }
        let descriptors: Vec<_> = self.descriptors.iter().collect();
        let descriptor_results: Vec<Result<(), EdtError>> = descriptors
            .into_par_iter()
            .map(|(source, entry)| {
                let owner = Path::new(source)
                    .parent()
                    .and_then(Path::parent)
                    .ok_or_else(|| EdtError::new("missing generated descriptor collection"))?;
                let path = root.join(owner).join(format!("{}.xml", entry.name));
                let bytes = fs::read(&path).map_err(EdtError::source)?;
                fs::write(path, entry.designer(&bytes)?).map_err(EdtError::source)?;
                let owner_dir = root.join(owner).join(&entry.name);
                entry.predefined.write_designer(&owner_dir)?;
                let base_forms = base_source
                    .filter(|_| entry.base.is_some())
                    .map(|base| base.join(owner).join(&entry.name).join("Forms"));
                entry.forms.write_designer(
                    &owner_dir,
                    version,
                    base_forms.as_deref(),
                    translation_proof,
                )?;
                for block in known_blocks(entry.shape.kind) {
                    let file = root
                        .join(entry.shape.directory)
                        .join(&entry.name)
                        .join("Ext")
                        .join(block.output);
                    let supplied =
                        entry.controls.extended_blocks.get(block.designer) == Some(&true);
                    if file.is_file() != supplied {
                        return Err(EdtError::new(format!(
                            "generated adopted {} sidecar disagrees with the declared state",
                            block.designer
                        )));
                    }
                    if entry.shape.kind == "Role"
                        && block.designer == "Rights"
                        && version == FormatVersion::new(2, 20)
                        && file.is_file()
                    {
                        let rights = fs::read(&file).map_err(EdtError::source)?;
                        if let Some(projected) = adopted_role_rights(&rights)? {
                            fs::write(file, projected).map_err(EdtError::source)?;
                        }
                    }
                }
                if entry.shape.kind == "CommonForm" {
                    let base = format!("CommonForms/{}/BaseForm/Form.form", entry.name);
                    let output = root
                        .join("CommonForms")
                        .join(&entry.name)
                        .join("Ext/Form.xml");
                    let snapshot = &self.base_forms[&base];
                    let current = format!("CommonForms/{}/Form.form", entry.name);
                    if let Some(calls) = self.common_form_calls.get(&current) {
                        borrowed_form::attach_nested(
                            &output,
                            Some(snapshot),
                            entry.own,
                            version,
                            calls,
                        )
                    } else {
                        borrowed_form::attach(&output, snapshot, entry.own, version)
                    }
                    .map_err(|error| EdtError::new(format!("{base}: {error}")))?;
                }
                Ok(())
            })
            .collect();
        for result in descriptor_results {
            result?;
        }
        Ok(())
    }
}

// The image codec owns the format and bytes. Only one Picture.<ext>
// can back this descriptor's state.
fn adopted_picture_present(dir: &Path, descriptor: &str, stem: &str) -> Result<bool, EdtError> {
    let mut found = false;
    for entry in fs::read_dir(dir).map_err(EdtError::source)? {
        let entry = entry.map_err(EdtError::source)?;
        if entry.file_name() == descriptor {
            continue;
        }
        let path = entry.path();
        if found
            || !entry.file_type().map_err(EdtError::source)?.is_file()
            || path.file_stem().and_then(|s| s.to_str()) != Some(stem)
            // The image writer inserts the name verbatim into xr:Abs.
            || path.extension().and_then(|ext| ext.to_str()).is_none_or(|ext| {
                ext.is_empty() || !ext.bytes().all(|b| b.is_ascii_alphanumeric())
            })
        {
            return Err(EdtError::new(format!(
                "{descriptor}: unsupported adopted picture body"
            )));
        }
        found = true;
    }
    Ok(found)
}

fn adopted_role_rights(xml: &[u8]) -> Result<Option<Vec<u8>>, EdtError> {
    let document = XmlReader::from_slice(xml).map_err(EdtError::source)?;
    let root = document.root();
    if root.name().raw() != "Rights"
        || namespace(&[root], None) != Some("http://v8.1c.ru/8.2/roles")
    {
        return Ok(None);
    }
    let flag = "setForAttributesByDefault";
    if child(root, flag)?.map(leaf_text).transpose()?.as_deref() != Some("true") {
        return Ok(None);
    }
    // The EDT editor only exposes this property for roles owned by the
    // extension. The native writer uses its unset value for adopted roles.
    serialize(&document.with_root(replace_child(root, value(flag, "false")?))).map(Some)
}

#[cfg(test)]
#[test]
fn adopted_edt_role_replaces_only_the_hidden_attribute_default() {
    let xml = br#"<Rights xmlns="http://v8.1c.ru/8.2/roles">
      <setForNewObjects>true</setForNewObjects>
      <setForAttributesByDefault>true</setForAttributesByDefault>
      <object><name>Catalog.A</name><right><name>Read</name><value>true</value></right></object>
    </Rights>"#;
    let projected = adopted_role_rights(xml).unwrap().unwrap();
    assert_eq!(
        String::from_utf8(projected.clone()).unwrap(),
        String::from_utf8_lossy(xml).replace(
            "<setForAttributesByDefault>true",
            "<setForAttributesByDefault>false",
        ),
    );
    assert!(adopted_role_rights(&projected).unwrap().is_none());
}

fn suppression_object_kind(directory: &str) -> Option<&'static str> {
    Some(match directory {
        "AccountingRegisters" => "AccountingRegister",
        "AccumulationRegisters" => "AccumulationRegister",
        "Bots" => "Bot",
        "BusinessProcesses" => "BusinessProcess",
        "CalculationRegisters" => "CalculationRegister",
        "Catalogs" => "Catalog",
        "ChartsOfAccounts" => "ChartOfAccounts",
        "ChartsOfCalculationTypes" => "ChartOfCalculationTypes",
        "ChartsOfCharacteristicTypes" => "ChartOfCharacteristicTypes",
        "CommandGroups" => "CommandGroup",
        "CommonAttributes" => "CommonAttribute",
        "CommonCommands" => "CommonCommand",
        "CommonForms" => "CommonForm",
        "CommonModules" => "CommonModule",
        "CommonPictures" => "CommonPicture",
        "CommonTemplates" => "CommonTemplate",
        "Constants" => "Constant",
        "DataProcessors" => "DataProcessor",
        "DefinedTypes" => "DefinedType",
        "DocumentJournals" => "DocumentJournal",
        "DocumentNumerators" => "DocumentNumerator",
        "Documents" => "Document",
        "Enums" => "Enum",
        "EventSubscriptions" => "EventSubscription",
        "ExchangePlans" => "ExchangePlan",
        "ExternalDataSources" => "ExternalDataSource",
        "FilterCriteria" => "FilterCriterion",
        "FunctionalOptions" => "FunctionalOption",
        "FunctionalOptionsParameters" => "FunctionalOptionsParameter",
        "HTTPServices" => "HTTPService",
        "InformationRegisters" => "InformationRegister",
        "IntegrationServices" => "IntegrationService",
        "Languages" => "Language",
        "Reports" => "Report",
        "Roles" => "Role",
        "ScheduledJobs" => "ScheduledJob",
        "Sequences" => "Sequence",
        "SessionParameters" => "SessionParameter",
        "SettingsStorages" => "SettingsStorage",
        "StyleItems" => "StyleItem",
        "Styles" => "Style",
        "Subsystems" => "Subsystem",
        "Tasks" => "Task",
        "WSReferences" => "WSReference",
        "WebServices" => "WebService",
        "WebSocketClients" => "WebSocketClient",
        "XDTOPackages" => "XDTOPackage",
        _ => return None,
    })
}

struct SuppressionTarget {
    is_subsystem: bool,
    expected_fqns: Vec<String>,
}

fn suppression_target(path: &str, paths: &BTreeSet<&str>) -> Option<SuppressionTarget> {
    let stem_path = path.strip_suffix(".suppress")?;
    let parts: Vec<&str> = path.split('/').collect();
    if parts.len() == 3 {
        let (directory, name, file) = (parts[0], parts[1], parts[2]);
        if bounded::component(name).is_err() {
            return None;
        }
        if directory == "CommonForms" && file == "Form.suppress" {
            let sibling_form = format!("{directory}/{name}/Form.form");
            let sibling_mdo = format!("{directory}/{name}/{name}.mdo");
            if paths.contains(sibling_form.as_str()) && paths.contains(sibling_mdo.as_str()) {
                return Some(SuppressionTarget {
                    is_subsystem: false,
                    expected_fqns: vec![
                        format!("CommonForm.{name}"),
                        format!("CommonForm.{name}.Form"),
                    ],
                });
            }
            return None;
        }
        let sibling_mdo = format!("{stem_path}.mdo");
        if paths.contains(sibling_mdo.as_str())
            && file.strip_suffix(".suppress") == Some(name)
            && let Some(kind) = suppression_object_kind(directory)
        {
            return Some(SuppressionTarget {
                is_subsystem: kind == "Subsystem",
                expected_fqns: vec![format!("{kind}.{name}")],
            });
        }
        return None;
    }
    if parts.len() == 5
        && parts[2] == "Forms"
        && parts[4] == "Form.suppress"
        && bounded::component(parts[1]).is_ok()
        && bounded::component(parts[3]).is_ok()
        && let Some(kind) = suppression_object_kind(parts[0])
    {
        let (directory, owner, form_name) = (parts[0], parts[1], parts[3]);
        let sibling_form = format!("{directory}/{owner}/Forms/{form_name}/Form.form");
        let owner_mdo = format!("{directory}/{owner}/{owner}.mdo");
        if paths.contains(sibling_form.as_str()) && paths.contains(owner_mdo.as_str()) {
            return Some(SuppressionTarget {
                is_subsystem: false,
                expected_fqns: vec![
                    format!("{kind}.{owner}.Form.{form_name}"),
                    format!("{kind}.{owner}.Form.{form_name}.Form"),
                ],
            });
        }
        return None;
    }
    if parts.first() == Some(&"Subsystems") && parts.len() >= 5 && parts.len() % 2 == 1 {
        let sibling_mdo = format!("{stem_path}.mdo");
        if !paths.contains(sibling_mdo.as_str()) {
            return None;
        }
        let file = *parts.last()?;
        let mut names = Vec::with_capacity(parts.len() / 2);
        for pair in parts[..parts.len() - 1].chunks_exact(2) {
            if pair[0] != "Subsystems" || bounded::component(pair[1]).is_err() {
                return None;
            }
            names.push(pair[1]);
        }
        if file.strip_suffix(".suppress") == names.last().copied() {
            return Some(SuppressionTarget {
                is_subsystem: true,
                expected_fqns: vec![format!("Subsystem.{}", names.join(".Subsystem."))],
            });
        }
    }
    None
}

const SUPPRESS_NS: &str = "http://g5.1c.ru/v8/dt/check/suppress/model";
const MAX_SUPPRESS_CONTAINMENT_DEPTH: usize = 8;

fn validate_ide_check_suppression(
    target: &SuppressionTarget,
    bytes: &[u8],
) -> Result<(), EdtError> {
    let document = XmlReader::from_slice(bytes).map_err(EdtError::source)?;
    let root = document.root();
    let root_kind_ok = if target.is_subsystem {
        matches!(
            root.name().local(),
            "SuppressSubsystem" | "SuppressGenericObject"
        )
    } else {
        root.name().local() == "SuppressGenericObject"
    };
    if !root_kind_ok
        || namespace(&[root], root.name().prefix()) != Some(SUPPRESS_NS)
        || document
            .before_root()
            .iter()
            .chain(document.after_root())
            .any(|node| !matches!(node, XmlNode::Text(text) if text.value().trim().is_empty()))
    {
        return Err(EdtError::new("invalid EDT check suppression"));
    }
    let mut saw_fqn = false;
    let mut saw_suppressed = false;
    let mut saw_ns = false;
    for attr in root.attributes() {
        match attr.kind() {
            AttributeKind::Namespace(_) => {
                if saw_ns || attr.value() != SUPPRESS_NS {
                    return Err(EdtError::new("invalid EDT check suppression"));
                }
                saw_ns = true;
            }
            AttributeKind::Ordinary(name) => match name.raw() {
                "fqn" if !saw_fqn && target.expected_fqns.iter().any(|fqn| fqn == attr.value()) => {
                    saw_fqn = true;
                }
                "suppressed" if !saw_suppressed && matches!(attr.value(), "true" | "false") => {
                    saw_suppressed = true;
                }
                _ => return Err(EdtError::new("invalid EDT check suppression")),
            },
        }
    }
    if !saw_fqn {
        return Err(EdtError::new("invalid EDT check suppression"));
    }
    let entries = validate_suppression_children(&[root], root, 0)?;
    if entries == 0 {
        return Err(EdtError::new("EDT check suppression is missing its entry"));
    }
    Ok(())
}

fn validate_suppression_children(
    ancestors: &[&XmlElement],
    parent: &XmlElement,
    depth: usize,
) -> Result<usize, EdtError> {
    let mut keys = BTreeSet::new();
    let mut containments = BTreeSet::new();
    let mut total_entries = 0usize;
    for node in parent.children() {
        let child = match node {
            XmlNode::Text(text) if text.value().trim().is_empty() => continue,
            XmlNode::Element(child) => child,
            _ => return Err(EdtError::new("unsupported EDT check suppression")),
        };
        require_unqualified_element(ancestors, child)?;
        match child.name().raw() {
            "suppressions" => {
                let key = validate_suppression_entry(child)?;
                if !keys.insert(key) {
                    return Err(EdtError::new("unsupported EDT check suppression"));
                }
                total_entries += 1;
            }
            "containments" => {
                if depth >= MAX_SUPPRESS_CONTAINMENT_DEPTH {
                    return Err(EdtError::new("unsupported EDT check suppression"));
                }
                let fqn = validate_containment_attributes(child)?;
                if !containments.insert(fqn) {
                    return Err(EdtError::new("unsupported EDT check suppression"));
                }
                let mut next_ancestors = ancestors.to_vec();
                next_ancestors.push(child);
                let nested = validate_suppression_children(&next_ancestors, child, depth + 1)?;
                if nested == 0 {
                    return Err(EdtError::new("unsupported EDT check suppression"));
                }
                total_entries += nested;
            }
            _ => return Err(EdtError::new("unsupported EDT check suppression")),
        }
    }
    Ok(total_entries)
}

fn validate_suppression_entry(entry: &XmlElement) -> Result<&str, EdtError> {
    if !entry.children().is_empty() {
        return Err(EdtError::new("unsupported EDT check suppression"));
    }
    let mut key = None;
    let mut value = None;
    for attr in entry.attributes() {
        match attr.kind() {
            AttributeKind::Ordinary(name) => match name.raw() {
                "key" if key.is_none() => key = Some(attr.value()),
                "value" if value.is_none() => value = Some(attr.value()),
                _ => return Err(EdtError::new("unsupported EDT check suppression")),
            },
            AttributeKind::Namespace(_) => {
                return Err(EdtError::new("unsupported EDT check suppression"));
            }
        }
    }
    let Some(key) = key else {
        return Err(EdtError::new("unsupported EDT check suppression"));
    };
    if key.is_empty()
        || !key.bytes().all(|b| b > 0x20 && b < 0x7F)
        || !matches!(value, Some("true" | "false"))
    {
        return Err(EdtError::new("unsupported EDT check suppression"));
    }
    Ok(key)
}

fn validate_containment_attributes(containment: &XmlElement) -> Result<&str, EdtError> {
    let mut fqn = None;
    let mut saw_suppressed = false;
    for attr in containment.attributes() {
        match attr.kind() {
            AttributeKind::Ordinary(name) => match name.raw() {
                "fqn" if fqn.is_none() => fqn = Some(attr.value()),
                "suppressed" if !saw_suppressed && matches!(attr.value(), "true" | "false") => {
                    saw_suppressed = true;
                }
                _ => return Err(EdtError::new("unsupported EDT check suppression")),
            },
            AttributeKind::Namespace(_) => {
                return Err(EdtError::new("unsupported EDT check suppression"));
            }
        }
    }
    let Some(fqn) = fqn else {
        return Err(EdtError::new("unsupported EDT check suppression"));
    };
    if fqn.is_empty() || fqn.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
        return Err(EdtError::new("unsupported EDT check suppression"));
    }
    Ok(fqn)
}

fn normalize_role_rights(bytes: &[u8]) -> Option<Vec<u8>> {
    let source = std::str::from_utf8(bytes).ok()?;
    if let Some(expanded) = expand_compact_role_rights(source) {
        return Some(expanded.into_bytes());
    }
    if source.matches("\r\n").count() != source.matches('\n').count() {
        return None;
    }
    let needs_final_crlf = source.ends_with("</Rights>");
    let mut changed = needs_final_crlf;
    let mut output = String::with_capacity(source.len());
    for line in source.split_inclusive('\n') {
        if let Some(block) = expand_compact_rights_object(line) {
            output.push_str(&block);
            changed = true;
        } else {
            output.push_str(line);
        }
    }
    if needs_final_crlf {
        output.push_str("\r\n");
    }
    changed.then(|| output.into_bytes())
}

fn expand_compact_role_rights(source: &str) -> Option<String> {
    const DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n";
    const COMPACT_ROOT: &str = "<Rights xmlns=\"http://v8.1c.ru/8.2/roles\">";
    let body = source
        .strip_prefix(DECLARATION)?
        .strip_prefix(COMPACT_ROOT)?;
    let mut body = body
        .strip_suffix("\r\n")
        .unwrap_or(body)
        .strip_suffix("</Rights>")?;
    if body.contains(['\r', '\n']) {
        return None;
    }
    let mut result = format!(
        "{DECLARATION}<Rights xmlns:xsi=\"{XSI}\" xmlns=\"http://v8.1c.ru/8.2/roles\" xsi:type=\"Rights\">\r\n"
    );
    for flag in [
        "setForNewObjects",
        "setForAttributesByDefault",
        "independentRightsOfChildObjects",
    ] {
        let (value, remainder) = body
            .strip_prefix(&format!("<{flag}>"))?
            .split_once(&format!("</{flag}>"))?;
        if !matches!(value, "true" | "false") {
            return None;
        }
        result.push_str(&format!("\t<{flag}>{value}</{flag}>\r\n"));
        body = remainder;
    }
    while !body.is_empty() {
        let (object, remainder) = body.split_once("</object>")?;
        result.push_str(&expand_compact_rights_object(&format!(
            "\t{object}</object>\r\n"
        ))?);
        body = remainder;
    }
    result.push_str("</Rights>\r\n");
    Some(result)
}

// Rights.rights can mix multiline objects with compact objects containing
// simple boolean rights. Keep order and literal values, and let the main
// reader validate the whole rights file, including restrictions.
fn expand_compact_rights_object(line: &str) -> Option<String> {
    let object = line
        .strip_prefix("\t<object><name>")?
        .strip_suffix("</object>\r\n")?;
    let (name, mut rights) = object.split_once("</name>")?;
    if name.is_empty() || name.contains(['<', '\r']) {
        return None;
    }
    let mut result = format!("\t<object>\r\n\t\t<name>{name}</name>\r\n");
    while !rights.is_empty() {
        let (name, value) = rights
            .strip_prefix("<right><name>")?
            .split_once("</name><value>")?;
        let (value, tail) = value.split_once("</value></right>")?;
        if name.is_empty() || name.contains(['<', '\r']) || !matches!(value, "true" | "false") {
            return None;
        }
        result.push_str(&format!("\t\t<right>\r\n\t\t\t<name>{name}</name>\r\n\t\t\t<value>{value}</value>\r\n\t\t</right>\r\n"));
        rights = tail;
    }
    result.push_str("\t</object>\r\n");
    Some(result)
}

impl Descriptor {
    fn read(
        shape: &'static Shape,
        folder: &str,
        subsystem_parent: Option<&str>,
        bytes: &[u8],
        source: &Path,
        paths: &BTreeSet<&str>,
        version: FormatVersion,
    ) -> Result<Option<Self>, EdtError> {
        let document = XmlReader::from_slice(bytes).map_err(EdtError::source)?;
        let root = document.root();
        let base = attribute(root, "extendedConfigurationObject");
        let belonging = child(root, "objectBelonging")?;
        let controls = child(root, "extension")?;
        if base.is_none() && belonging.is_none() && controls.is_none() {
            return Ok(None);
        }
        if root.name().local() != shape.kind
            || namespace(&[root], root.name().prefix()) != Some(MDCLASS)
            || belonging.map(leaf_text).transpose()?.as_deref() != Some("Adopted")
        {
            return Err(EdtError::new("invalid EDT descriptor adoption"));
        }
        let name = required_text(root, "name")?;
        bounded::component(&name)?;
        if name != folder {
            return Err(EdtError::new(
                "adopted descriptor name does not match its path",
            ));
        }
        let uuid = |text: Option<&str>| {
            ObjectUuid::parse(
                text.ok_or_else(|| EdtError::new("adopted descriptor is missing a UUID"))?,
            )
            .map_err(EdtError::source)
        };
        let own = uuid(attribute(root, "uuid"))?;
        let base = base.map(|text| uuid(Some(text))).transpose()?;
        if Some(own) == base {
            return Err(EdtError::new("self-referential adopted descriptor UUID"));
        }
        let states = match controls {
            Some(controls) => Self::validate_controls(shape, root, controls, base.is_some())?,
            // EDT can borrow the base picture by UUID alone. The sidecar
            // check below still rejects an image without a Picture state.
            None if shape.kind == "CommonPicture"
                && base.is_some()
                && !root.children().iter().any(|node| {
                    matches!(node, XmlNode::Element(prop)
                    if !matches!(prop.name().raw(), "name" | "objectBelonging"))
                }) =>
            {
                Controls::default()
            }
            None => {
                return Err(EdtError::new(
                    "adopted descriptor is missing extension controls",
                ));
            }
        };
        let extended_content = states.extended_content;
        let extended_synonym = states.extended_synonym;
        let extended_default_form = states.extended_default_form;
        // In the witnessed adopted forms, constants, enumerations, and charts
        // of characteristic types, EDT can spell the true default explicitly,
        // while Designer omits it. A local override needs a different
        // property-state projection.
        if matches!(
            shape.kind,
            "ChartOfCharacteristicTypes" | "CommonForm" | "Constant" | "Enum"
        ) && let Some(commands) = child(root, "useStandardCommands")?
            && leaf_text(commands)? != "true"
        {
            return Err(EdtError::new(
                "unsupported adopted standard command override",
            ));
        }
        let checked_type = if has_type_extension(shape.kind) {
            let controls = controls.ok_or_else(|| EdtError::new("missing type controls"))?;
            let extension = child(controls, "typeExtension")?
                .ok_or_else(|| EdtError::new("adopted descriptor lacks typeExtension"))?;
            Some(borrowed_type::checked_type(root, controls, extension)?)
        } else {
            None
        };
        if shape.kind == "CommandGroup" {
            let category = child(root, "category")?.map(leaf_text).transpose()?;
            match category.as_deref() {
                // EDT omits the default NavigationPanel. Leave it to the same
                // category projection as an owned group, retaining Checked.
                None => (),
                Some(
                    "NavigationPanel" | "FormNavigationPanel" | "ActionsPanel" | "FormCommandBar",
                ) => (),
                Some(value) if !value.trim().is_empty() => {
                    return Err(EdtError::new(format!(
                        "unsupported adopted command group category {value}"
                    )));
                }
                Some(_) => {
                    return Err(EdtError::new("adopted command group has no category value"));
                }
            }
        }
        if shape.kind == "CommonCommand" {
            let group = required_text(root, "group")?;
            if !is_valid_command_group(&group) {
                return Err(EdtError::new("unsupported adopted common command group"));
            }
        }
        if shape.kind == "CommonAttribute" {
            for tag in ["autoUse", "dataSeparation"] {
                if let Some(element) = child(root, tag)?
                    && leaf_text(element)? != "DontUse"
                {
                    return Err(EdtError::new(
                        "unsupported adopted common attribute usage setting",
                    ));
                }
            }
        }
        if shape.kind == "Constant" {
            let form = child(root, "defaultForm")?.map(leaf_text).transpose()?;
            if extended_default_form != form.is_some()
                || form
                    .as_deref()
                    .is_some_and(|form| !simple_reference(form, "CommonForm."))
            {
                return Err(EdtError::new(
                    "adopted constant default form and extension state disagree",
                ));
            }
        }
        if shape.kind == "Subsystem" {
            validate_subsystem_properties(root, subsystem_parent, extended_content)?;
        }
        let prepared_enum = (shape.kind == "Enum")
            .then(|| EnumValues::prepare(root))
            .transpose()?;
        let codec_root = prepared_enum.as_ref().map_or(root, |(root, _)| root);
        let (codec_root, forms) = if shape.kind == "ChartOfCharacteristicTypes" {
            Forms::prepare(
                codec_root,
                &format!("{}/{}", shape.directory, folder),
                source,
                paths,
                version,
                &crate::child_folders::ChildFolders::default(),
            )?
        } else {
            (codec_root.clone(), Forms::default())
        };
        let mut sparse = remove_child(&remove_child(&codec_root, "extension"), "objectBelonging");
        let (staged, predefined) = Predefined::prepare(
            &sparse,
            states.checked_predefined || states.extended_predefined,
        )?;
        if states.checked_predefined && !predefined.is_empty() {
            predefined.require_checked_items()?;
        }
        let (staged, children) = if shape.kind == "ChartOfCharacteristicTypes" {
            Children::prepare(&staged, shape.kind)?
        } else {
            (staged, Children::default())
        };
        sparse = staged;
        if checked_type.is_some() {
            sparse = remove_child(&sparse, "type");
        }
        if shape.kind == "EventSubscription" {
            let source = child(root, "source")?.ok_or_else(|| {
                EdtError::new("adopted event subscription lacks its source marker")
            })?;
            require_unqualified_element(&[root], source)?;
            if !leaf_text(source)?.is_empty() {
                return Err(EdtError::new(
                    "unsupported nonempty source in adopted event subscription",
                ));
            }
            sparse = remove_child(&sparse, "source");
        }
        let retained = if extended_content {
            Some("content")
        } else {
            shape.checked.map(|(edt, _)| edt)
        };
        for node in sparse.children() {
            if let XmlNode::Element(field) = node {
                require_unqualified_element(&[root], field)?;
                let name = field.name().raw();
                let documented = matches!(name, "name" | "comment")
                    || matches!(
                        (shape.kind, name),
                        (
                            "ChartOfCharacteristicTypes" | "Constant" | "DefinedType" | "Enum",
                            "producedTypes"
                        ) | (
                            "ChartOfCharacteristicTypes" | "CommonForm" | "Constant" | "Enum",
                            "useStandardCommands"
                        ) | ("CommonAttribute", "autoUse" | "dataSeparation")
                            | ("Enum", "enumValues")
                            | (
                                "Subsystem",
                                "includeInCommandInterface" | "parentSubsystem" | "subsystems"
                            )
                    )
                    || (shape.kind == "ChartOfCharacteristicTypes"
                        && (name == "forms"
                            || collection_kind(name).is_some()
                            || (name == "predefined"
                                && (states.checked_predefined || states.extended_predefined))
                            || CHART_CHECKED.iter().any(|(edt, designer)| {
                                *edt == name && states.checked_properties.contains(designer)
                            })))
                    || extended_synonym && name == "synonym"
                    || extended_default_form && name == "defaultForm"
                    || Some(name) == retained;
                if !documented {
                    return Err(EdtError::new(format!(
                        "unsupported adopted descriptor property {}",
                        field.name().raw()
                    )));
                }
                if shape.kind == "ChartOfCharacteristicTypes" {
                    if name == "codeAllowedLength"
                        && !matches!(leaf_text(field)?.as_str(), "Fixed" | "Variable")
                    {
                        return Err(EdtError::new("unsupported adopted codeAllowedLength value"));
                    }
                    if matches!(name, "codeLength" | "descriptionLength")
                        && (leaf_text(field)?.is_empty()
                            || !leaf_text(field)?.chars().all(|ch| ch.is_ascii_digit()))
                    {
                        return Err(EdtError::new(format!("invalid adopted {name} value")));
                    }
                }
            }
        }
        if shape.kind == "Enum"
            && sparse.children().iter().any(
                |node| matches!(node, XmlNode::Element(field) if field.name().raw() == "synonym"),
            ) != extended_synonym
        {
            return Err(EdtError::new(
                "adopted enum synonym and extension state disagree",
            ));
        }
        let mut attrs: Vec<_> = sparse
            .attributes()
            .iter()
            .filter(|attr| match attr.kind() {
                AttributeKind::Ordinary(name) => name.raw() != "extendedConfigurationObject",
                AttributeKind::Namespace(_) => attr.value() != EXTENSION && attr.value() != XSI,
            })
            .cloned()
            .collect();
        let mut nodes = sparse.children().to_vec();
        if shape.kind == "EventSubscription" {
            // Notify preserves notification of the inherited source, not an
            // owned source or handler. The ordinary codec requires all three.
            for tag in ["source", "event", "handler"] {
                nodes.push(XmlNode::Element(value(tag, "")?));
            }
        }
        if let Some(checked_type) = checked_type {
            nodes.push(XmlNode::Element(checked_type));
        }
        if extended_content && shape.kind == "CommonAttribute" {
            validate_attribute_content(&sparse)?;
        } else if extended_content {
            let mut content = BTreeSet::new();
            for node in sparse.children() {
                if let XmlNode::Element(field) = node
                    && field.name().raw() == "content"
                {
                    let reference = leaf_text(field)?;
                    let valid = if shape.kind == "Subsystem" {
                        [
                            "CommonCommand.",
                            "DataProcessor.",
                            "Document.",
                            "ExchangePlan.",
                            "InformationRegister.",
                            "Report.",
                        ]
                        .into_iter()
                        .any(|prefix| simple_reference(&reference, prefix))
                    } else {
                        !reference.trim().is_empty() && reference.trim() == reference
                    };
                    if !valid || !content.insert(reference) {
                        return Err(EdtError::new(if shape.kind == "Subsystem" {
                            "invalid adopted subsystem content reference"
                        } else {
                            "invalid adopted functional option content reference"
                        }));
                    }
                }
            }
            if shape.kind == "FunctionalOption" {
                if content.is_empty() {
                    return Err(EdtError::new("extended functional option has no content"));
                }
                // The ordinary codec requires a location, which can be
                // inherited in an adopted functional option.
                nodes.push(XmlNode::Element(value("location", "")?));
            }
        } else if shape.kind == "FunctionalOption" {
            let location = required_text(root, "location")?;
            if location.trim().is_empty() || location.trim() != location {
                return Err(EdtError::new(
                    "adopted functional option has an invalid location",
                ));
            }
        }
        if matches!(shape.kind, "CommonAttribute" | "Constant") {
            // The ordinary codec requires these slots. In the adopted
            // descriptor they are inherited and are omitted after encoding.
            let mut source = String::new();
            for tag in ["minValue", "maxValue"]
                .into_iter()
                .chain((shape.kind == "CommonAttribute").then_some("fillValue"))
            {
                source.push_str(&format!(r#"<{tag} xsi:type="core:UndefinedValue"/>"#));
            }
            append_staged_properties(&mut attrs, &mut nodes, &source)?;
        }
        if shape.kind == "StyleItem" {
            // The ordinary codec requires a value even when an adopted style
            // controls only its type. Value is removed from the Designer projection.
            let kind = child(&sparse, "type")?.map(leaf_text).transpose()?;
            let placeholder = match kind.as_deref() {
                Some("Font") => {
                    r#"<value xsi:type="core:FontValue"><value xsi:type="core:FontDef"><faceName>Arial</faceName><height>10.0</height></value></value>"#
                }
                Some("Color") | None => {
                    r#"<value xsi:type="core:ColorValue"><value xsi:type="core:ColorRef"><color>Palette.Blue</color></value></value>"#
                }
                _ => return Err(EdtError::new("unsupported adopted style type")),
            };
            append_staged_properties(&mut attrs, &mut nodes, placeholder)?;
        }
        let sparse = XmlElement::with_parts(sparse.name().clone(), attrs, nodes);
        let input = serialize(&document.with_root(sparse))?;
        Ok(Some(Self {
            shape,
            name,
            own,
            base,
            input,
            controls: states,
            enum_values: prepared_enum.map(|(_, values)| values),
            predefined,
            children,
            forms,
        }))
    }

    fn validate_controls(
        shape: &Shape,
        root: &XmlElement,
        controls: &XmlElement,
        has_base: bool,
    ) -> Result<Controls, EdtError> {
        require_unqualified_element(&[root], controls)?;
        let frames = [root, controls];
        let mut attrs = controls
            .attributes()
            .iter()
            .filter(|attr| matches!(attr.kind(), AttributeKind::Ordinary(_)));
        let valid_type = attrs.next().is_some_and(|attr| {
            matches!(attr.kind(), AttributeKind::Ordinary(name) if name.local() == "type"
                && name.prefix().is_some()
                && namespace(&frames, name.prefix()) == Some(XSI))
                && attr.value().split_once(':').is_some_and(|(prefix, name)| {
                    name.strip_suffix("Extension")
                        == Some(if shape.kind == "CommonCommand" {
                            "BasicCommand"
                        } else {
                            shape.kind
                        })
                        && namespace(&frames, Some(prefix)) == Some(EXTENSION)
                })
        });
        if !valid_type || attrs.next().is_some() {
            return Err(EdtError::new("invalid adopted descriptor extension type"));
        }
        let mut binding_checked = false;
        let mut property_checked = false;
        let mut states = Controls::default();
        let mut extended_form = false;
        let mut source_notify = false;
        let mut parameter_control = false;
        for node in controls.children() {
            let field = match node {
                XmlNode::Element(field) => field,
                XmlNode::Text(text) if text.value().trim().is_empty() => continue,
                _ => {
                    return Err(EdtError::new(
                        "invalid adopted descriptor extension content",
                    ));
                }
            };
            require_unqualified_element(&frames, field)?;
            let name = field.name().raw();
            if has_type_extension(shape.kind) && name == "typeExtension" {
                // The typed control is validated separately, including duplicates.
                continue;
            }
            if shape.kind == "CommonCommand" && name == "commandParameterTypeExtension" {
                if parameter_control || !leaf_text(field)?.is_empty() {
                    return Err(EdtError::new(
                        "unsupported adopted common command parameter type",
                    ));
                }
                parameter_control = true;
                continue;
            }
            if shape.kind == "Constant" && name == "defaultForm" {
                if states.extended_default_form || leaf_text(field)? != "Extended" {
                    return Err(EdtError::new("invalid adopted constant default form state"));
                }
                states.extended_default_form = true;
                continue;
            }
            if let Some(block) = known_blocks(shape.kind)
                .iter()
                .find(|block| block.edt == name)
            {
                if leaf_text(field)? != "Extended"
                    || states
                        .extended_blocks
                        .insert(block.designer, false)
                        .is_some()
                {
                    return Err(EdtError::new(format!(
                        "invalid adopted descriptor state for {name}"
                    )));
                }
                continue;
            }
            if shape.kind == "Enum" && name == "synonym" {
                if states.extended_synonym || leaf_text(field)? != "Extended" {
                    return Err(EdtError::new("invalid adopted enum synonym state"));
                }
                states.extended_synonym = true;
                continue;
            }
            if shape.kind == "EventSubscription" && name == "source" {
                if source_notify || leaf_text(field)? != "Notify" {
                    return Err(EdtError::new(
                        "invalid adopted event subscription source state",
                    ));
                }
                source_notify = true;
                continue;
            }
            if shape.kind == "CommonForm" && name == "form" {
                if extended_form || leaf_text(field)? != "Extended" {
                    return Err(EdtError::new("invalid adopted common form state"));
                }
                extended_form = true;
                continue;
            }
            if shape.kind == "Subsystem" && name == "commandInterface" {
                if states.extended_command_interface || leaf_text(field)? != "Extended" {
                    return Err(EdtError::new(
                        "invalid adopted subsystem command interface state",
                    ));
                }
                states.extended_command_interface = true;
                continue;
            }
            if matches!(
                shape.kind,
                "CommonAttribute" | "FunctionalOption" | "Subsystem"
            ) && name == "content"
            {
                if states.extended_content || leaf_text(field)? != "Extended" {
                    return Err(EdtError::new("invalid adopted descriptor content state"));
                }
                states.extended_content = true;
                continue;
            }
            if shape.kind == "ChartOfCharacteristicTypes" {
                if let Some((_, designer)) = CHART_CHECKED.iter().find(|(edt, _)| *edt == name) {
                    if leaf_text(field)? != "Checked" || !states.checked_properties.insert(designer)
                    {
                        return Err(EdtError::new(format!(
                            "invalid adopted descriptor state for {name}"
                        )));
                    }
                    continue;
                }
                if name == "predefined" {
                    if states.checked_predefined || states.extended_predefined {
                        return Err(EdtError::new(
                            "invalid adopted descriptor state for predefined",
                        ));
                    }
                    match leaf_text(field)?.as_str() {
                        "Checked" => states.checked_predefined = true,
                        "Extended" => states.extended_predefined = true,
                        _ => {
                            return Err(EdtError::new(
                                "invalid adopted descriptor state for predefined",
                            ));
                        }
                    }
                    continue;
                }
            }
            let checked = if name == "extendedConfigurationObject" {
                &mut binding_checked
            } else if shape.checked.is_some_and(|(edt, _)| name == edt) {
                &mut property_checked
            } else {
                return Err(EdtError::new(format!(
                    "unsupported adopted descriptor flag {name}"
                )));
            };
            if *checked || leaf_text(field)? != "Checked" {
                return Err(EdtError::new(format!(
                    "invalid adopted descriptor state for {name}"
                )));
            }
            *checked = true;
        }
        if binding_checked != has_base
            || shape.kind == "Subsystem"
                && (!states.extended_command_interface || (!has_base && !states.extended_content))
            || property_checked != (shape.checked.is_some() && !states.extended_content)
            || shape.kind == "CommonForm" && !extended_form
            || shape.kind == "Role" && !states.extended_blocks.contains_key("Rights")
            || shape.kind == "EventSubscription" && !source_notify
            || shape.kind == "CommonCommand" && !parameter_control
        {
            return Err(EdtError::new(
                "adopted descriptor is missing a checked property",
            ));
        }
        Ok(states)
    }

    fn designer(&self, bytes: &[u8]) -> Result<Vec<u8>, EdtError> {
        let document = XmlReader::from_slice(bytes).map_err(EdtError::source)?;
        let root = document.root();
        let object = child(root, self.shape.kind)?
            .ok_or_else(|| EdtError::new("generated adopted descriptor is missing"))?;
        let properties = child(object, "Properties")?
            .ok_or_else(|| EdtError::new("generated adopted descriptor has no Properties"))?;
        if attribute(object, "uuid") != Some(self.own.to_string().as_str())
            || required_text(properties, "Name")? != self.name
            || child(properties, "ObjectBelonging")?.is_some()
            || child(properties, "ExtendedConfigurationObject")?.is_some()
        {
            return Err(EdtError::new(
                "generated adopted descriptor identity differs from EDT",
            ));
        }
        let mut sparse = properties.clone();
        let retained = if has_type_extension(self.shape.kind) {
            Some("Type")
        } else if self.controls.extended_content || self.shape.kind == "Subsystem" {
            Some("Content")
        } else if self.shape.kind == "CommonForm" {
            Some("FormType")
        } else {
            self.shape.checked.map(|(_, xml)| xml)
        };
        for node in properties.children() {
            if let XmlNode::Element(field) = node {
                let name = field.name().raw();
                let preserve = matches!(name, "Name" | "Comment")
                    || Some(name) == retained
                    || self.controls.extended_content && name == "Content"
                    || self.controls.checked_properties.contains(name)
                    || self.controls.extended_synonym && name == "Synonym"
                    || self.controls.extended_default_form && name == "DefaultForm"
                    || self.shape.kind == "CommonCommand" && name == "CommandParameterType";
                if !preserve {
                    sparse = remove_child(&sparse, name);
                }
            }
        }
        sparse = insert_before(&sparse, "Name", value("ObjectBelonging", "Adopted")?)?;
        if let Some(base) = self.base {
            let binding = value("ExtendedConfigurationObject", &base.to_string())?;
            if let Some(following) = retained {
                sparse = insert_before(&sparse, following, binding)?;
            } else {
                let mut nodes = sparse.children().to_vec();
                let indent = nodes.len().checked_sub(1)
                    .filter(|index| matches!(&nodes[*index], XmlNode::Text(text) if text.value().trim().is_empty()))
                    .ok_or_else(|| EdtError::new("missing generated descriptor indentation"))?;
                nodes.insert(indent, XmlNode::Element(binding));
                nodes.insert(indent, XmlNode::Text(ibcmd_xml::XmlText::new("\r\n\t\t\t")));
                sparse = sparse.with_children(nodes);
            }
        }
        let mut object = replace_child(object, sparse);
        if let Some(values) = &self.enum_values {
            object = values.restore(&object)?;
        }
        object = self.children.restore(root, &object)?;
        let mut states: Vec<_> = known_blocks(self.shape.kind)
            .iter()
            .filter(|block| self.controls.extended_blocks.contains_key(block.designer))
            .map(|block| (block.designer, "Extended"))
            .collect();
        if self.controls.extended_default_form {
            states.insert(0, ("DefaultForm", "Extended"));
        }
        if self.controls.extended_predefined {
            states.push(("Predefined", "Extended"));
        }
        if self.shape.kind == "Subsystem" {
            states.push(("CommandInterface", "Extended"));
        } else if self.controls.extended_content {
            states.push(("Content", "Extended"));
        } else if self.shape.kind == "CommonForm" {
            states.push(("Form", "Extended"));
        } else if self.shape.kind == "EventSubscription" {
            states.push(("Source", "Notify"));
        }
        let object = attach_states(root, object, &states)?;
        serialize(&document.with_root(replace_child(root, object)))
    }
}

// EDT also writes SubsystemExtension on a subsystem owned by the
// extension. Its interface is carried by the regular optional CMI body.
// Designer does not mark this subsystem as adopted or emit property states.
fn owned_subsystem_input(bytes: &[u8]) -> Result<Option<Vec<u8>>, EdtError> {
    let doc = XmlReader::from_slice(bytes).map_err(EdtError::source)?;
    let root = doc.root();
    if attribute(root, "extendedConfigurationObject").is_some()
        || child(root, "objectBelonging")?.is_some()
        || root.name().local() != "Subsystem"
        || namespace(&[root], root.name().prefix()) != Some(MDCLASS)
    {
        return Ok(None);
    }
    let controls = child(root, "extension")?;
    if let Some(ext) = controls {
        require_unqualified_element(&[root], ext)?;
        crate::borrowed_children::check_binding_class(&[root, ext], ext, "SubsystemExtension")?;
        for node in ext.children() {
            if let Some(field) = crate::borrowed_children::field(node)? {
                require_unqualified_element(&[root, ext], field)?;
                if field.name().raw() != "commandInterface" {
                    return Err(EdtError::new("unsupported owned subsystem control"));
                }
            }
        }
        if required_text(ext, "commandInterface")? != "Extended" {
            return Err(EdtError::new(
                "invalid owned subsystem commandInterface state",
            ));
        }
    } else if namespace(&[root], Some("mdclassExtension")) != Some(EXTENSION) {
        return Ok(None);
    }
    let staged = remove_child(root, "extension");
    let attrs=staged.attributes().iter().filter(|attr| !matches!(attr.kind(), AttributeKind::Namespace(Some(prefix)) if prefix=="mdclassExtension" && attr.value()==EXTENSION)).cloned().collect();
    let staged = XmlElement::with_parts(staged.name().clone(), attrs, staged.children().to_vec());
    serialize(&doc.with_root(staged)).map(Some)
}

fn subsystem_parent(path: &str) -> Result<Option<String>, EdtError> {
    let parts: Vec<_> = path.split('/').collect();
    let owners = &parts[..parts.len() - 1];
    let mut levels = owners.chunks_exact(2);
    let names = levels
        .by_ref()
        .map(|level| {
            bounded::component(level[0])?;
            if level[1] != "Subsystems" {
                return Err(EdtError::new("invalid adopted subsystem owner path"));
            }
            Ok(level[0])
        })
        .collect::<Result<Vec<_>, EdtError>>()?;
    if levels.remainder().len() != 1 {
        return Err(EdtError::new("invalid adopted subsystem path"));
    }
    Ok((!names.is_empty()).then(|| format!("Subsystem.{}", names.join(".Subsystem."))))
}

fn validate_subsystem_properties(
    root: &XmlElement,
    parent: Option<&str>,
    extended_content: bool,
) -> Result<(), EdtError> {
    let local_parent = child(root, "parentSubsystem")?.map(leaf_text).transpose()?;
    if local_parent.as_deref() != parent {
        return Err(EdtError::new(
            "adopted subsystem parent differs from its source path",
        ));
    }
    if !extended_content
        && root.children().iter().any(|node| {
            matches!(node,
        XmlNode::Element(element) if element.name().local() == "content")
        })
    {
        return Err(EdtError::new(
            "adopted subsystem has content without an Extended control",
        ));
    }
    if let Some(element) = child(root, "includeInCommandInterface")?
        && leaf_text(element)? != "true"
    {
        return Err(EdtError::new(
            "unsupported adopted subsystem command inclusion setting",
        ));
    }
    Ok(())
}

fn validate_empty_command_interface(bytes: &[u8]) -> Result<(), EdtError> {
    let doc = XmlReader::from_slice(bytes).map_err(EdtError::source)?;
    let root = doc.root();
    if root.name().local() != "CommandInterface"
        || namespace(&[root], root.name().prefix()) != Some("http://g5.1c.ru/v8/dt/cmi")
        || root
            .attributes()
            .iter()
            .any(|attr| matches!(attr.kind(), AttributeKind::Ordinary(_)))
        || root
            .children()
            .iter()
            .any(|node| !matches!(node, XmlNode::Text(text) if text.value().trim().is_empty()))
    {
        return Err(EdtError::new(
            "unsupported nonempty adopted subsystem command interface",
        ));
    }
    Ok(())
}

pub(crate) fn append_staged_properties(
    attrs: &mut Vec<ibcmd_xml::Attribute>,
    nodes: &mut Vec<XmlNode>,
    source: &str,
) -> Result<(), EdtError> {
    let typed = format!(r#"<stage xmlns:core="{CORE}" xmlns:xsi="{XSI}">{source}</stage>"#);
    let typed = XmlReader::from_slice(typed.as_bytes()).map_err(EdtError::source)?;
    let typed = typed.root();
    attrs.retain(|attr| !matches!(attr.kind(), AttributeKind::Namespace(Some(prefix)) if prefix == "core" || prefix == "xsi"));
    attrs.extend(typed.attributes().iter().cloned());
    nodes.extend_from_slice(typed.children());
    Ok(())
}

pub(crate) fn attach_states(
    root: &XmlElement,
    object: XmlElement,
    states: &[(&str, &str)],
) -> Result<XmlElement, EdtError> {
    let current = child(&object, "InternalInfo")?;
    if states.is_empty() {
        if current.is_some() {
            return Ok(object);
        }
        let empty = XmlReader::from_slice(b"<InternalInfo/>").map_err(EdtError::source)?;
        return insert_before(&object, "Properties", empty.root().clone());
    }
    if namespace(&[root, &object], Some("xr")) != Some(XR)
        || current.is_some_and(|info| {
            info.children().iter().any(|node| {
            matches!(node, XmlNode::Element(field) if field.name().local() == "PropertyState")
        })
        })
    {
        return Err(EdtError::new(
            "unexpected generated adopted descriptor states",
        ));
    }
    let depth = object
        .children()
        .iter()
        .find_map(|node| match node {
            XmlNode::Text(text) if text.value().trim().is_empty() => {
                Some(text.value().rsplit('\n').next().unwrap_or_default().len())
            }
            _ => None,
        })
        .unwrap_or(2);
    let inner = "\t".repeat(depth + 1);
    let outer = "\t".repeat(depth);
    let mut source = format!(r#"<InternalInfo xmlns:xr="{XR}">"#);
    for (property, state) in states {
        source.push_str(&format!("\r\n{inner}<xr:PropertyState>\r\n{inner}\t<xr:Property>{property}</xr:Property>\r\n{inner}\t<xr:State>{state}</xr:State>\r\n{inner}</xr:PropertyState>"));
    }
    source.push_str(&format!("\r\n{outer}</InternalInfo>"));
    let appended = XmlReader::from_slice(source.as_bytes()).map_err(EdtError::source)?;
    let generated = appended.root();
    if let Some(info) = current {
        let mut nodes = info.children().to_vec();
        if matches!(nodes.last(), Some(XmlNode::Text(text)) if text.value().trim().is_empty()) {
            nodes.pop();
        }
        nodes.extend_from_slice(generated.children());
        Ok(replace_child(&object, info.with_children(nodes)))
    } else {
        let info =
            XmlElement::new(generated.name().clone()).with_children(generated.children().to_vec());
        insert_before(&object, "Properties", info)
    }
}
