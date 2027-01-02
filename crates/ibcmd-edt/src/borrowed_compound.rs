//! Borrowed owners with inline child metadata.
use crate::{
    EdtError,
    borrowed_children::{
        Children, adopted_properties, binding_uuids, collection_kind,
        ensure_declared_child_objects, field, parse_owner_binding,
    },
    borrowed_descriptors::{append_staged_properties, attach_states},
    borrowed_languages::{
        attribute, child, leaf_text, namespace, remove_child, replace_child,
        require_unqualified_element, required_text, serialize,
    },
    borrowed_nested_forms::Forms,
    borrowed_predefined::Predefined,
    borrowed_templates::Templates,
};
use ibcmd_core::identity::ObjectUuid;
use ibcmd_format_schema::ProfileId;
use ibcmd_xml::{AttributeKind, XmlElement, XmlNode, XmlReader};
use std::{collections::BTreeSet, fs, path::Path};

const MDCLASS: &str = "http://g5.1c.ru/v8/dt/metadata/mdclass";
const EXTENSION: &str = "http://g5.1c.ru/v8/dt/metadata/mdclass/extension";

struct Rule {
    edt: &'static str,
    designer: &'static str,
    extended: bool,
}

const fn checked(edt: &'static str, designer: &'static str) -> Rule {
    Rule {
        edt,
        designer,
        extended: false,
    }
}

const fn extended(edt: &'static str, designer: &'static str) -> Rule {
    Rule {
        edt,
        designer,
        extended: true,
    }
}

const OBJECT_MODULE: Rule = extended("objectModule", "ObjectModule");
const MANAGER_MODULE: Rule = extended("managerModule", "ManagerModule");
const RECORD_SET_MODULE: Rule = extended("recordSetModule", "RecordSetModule");
const OBJECT_FORM: Rule = extended("defaultObjectForm", "DefaultObjectForm");
const LIST_FORM: Rule = extended("defaultListForm", "DefaultListForm");
const CHOICE_FORM: Rule = extended("defaultChoiceForm", "DefaultChoiceForm");
const RECORD_FORM: Rule = extended("defaultRecordForm", "DefaultRecordForm");
const SYNONYM: Rule = extended("synonym", "Synonym");

const ACCUMULATION: &[Rule] = &[
    checked("registerType", "RegisterType"),
    RECORD_SET_MODULE,
    MANAGER_MODULE,
];
const INFORMATION: &[Rule] = &[
    checked(
        "informationRegisterPeriodicity",
        "InformationRegisterPeriodicity",
    ),
    checked("writeMode", "WriteMode"),
    SYNONYM,
    RECORD_SET_MODULE,
    MANAGER_MODULE,
    RECORD_FORM,
    LIST_FORM,
];
const DOCUMENT: &[Rule] = &[
    checked("numberType", "NumberType"),
    checked("numberLength", "NumberLength"),
    checked("numberAllowedLength", "NumberAllowedLength"),
    SYNONYM,
    OBJECT_MODULE,
    MANAGER_MODULE,
    OBJECT_FORM,
    LIST_FORM,
];
const CATALOG: &[Rule] = &[
    checked("hierarchical", "Hierarchical"),
    checked("hierarchyType", "HierarchyType"),
    checked("codeLength", "CodeLength"),
    checked("descriptionLength", "DescriptionLength"),
    checked("codeType", "CodeType"),
    checked("codeAllowedLength", "CodeAllowedLength"),
    extended("predefined", "Predefined"),
    OBJECT_MODULE,
    MANAGER_MODULE,
    OBJECT_FORM,
    LIST_FORM,
    CHOICE_FORM,
];
const EXCHANGE: &[Rule] = &[
    checked("codeLength", "CodeLength"),
    checked("descriptionLength", "DescriptionLength"),
    SYNONYM,
    OBJECT_MODULE,
    MANAGER_MODULE,
    OBJECT_FORM,
    LIST_FORM,
];
const PROCESSOR: &[Rule] = &[OBJECT_MODULE, MANAGER_MODULE];
const REPORT: &[Rule] = &[OBJECT_MODULE, MANAGER_MODULE];
const CHART_OF_ACCOUNTS: &[Rule] = &[
    checked("codeLength", "CodeLength"),
    checked("descriptionLength", "DescriptionLength"),
    OBJECT_MODULE,
    MANAGER_MODULE,
    OBJECT_FORM,
    LIST_FORM,
    CHOICE_FORM,
];

pub(crate) fn family(directory: &str) -> Option<&'static str> {
    Some(match directory {
        "AccumulationRegisters" => "AccumulationRegister",
        "InformationRegisters" => "InformationRegister",
        "Catalogs" => "Catalog",
        "ChartsOfAccounts" => "ChartOfAccounts",
        "Documents" => "Document",
        "DataProcessors" => "DataProcessor",
        "DocumentJournals" => "DocumentJournal",
        "ExchangePlans" => "ExchangePlan",
        "Reports" => "Report",
        _ => return None,
    })
}

fn rules(kind: &str) -> &'static [Rule] {
    match kind {
        "AccumulationRegister" => ACCUMULATION,
        "InformationRegister" => INFORMATION,
        "Catalog" => CATALOG,
        "ChartOfAccounts" => CHART_OF_ACCOUNTS,
        "Document" => DOCUMENT,
        "ExchangePlan" => EXCHANGE,
        "DataProcessor" => PROCESSOR,
        "Report" => REPORT,
        _ => &[],
    }
}

fn module_file(name: &str) -> bool {
    matches!(name, "ObjectModule" | "ManagerModule" | "RecordSetModule")
}

fn validate_checked_enum(name: &str, element: &XmlElement) -> Result<(), EdtError> {
    let allowed: &[&str] = match name {
        "registerType" => &["Balance", "Turnovers"],
        "informationRegisterPeriodicity" => &[
            "Nonperiodical",
            "Second",
            "Day",
            "Month",
            "Quarter",
            "Year",
            "RecorderPosition",
        ],
        "writeMode" => &["Independent", "RecorderSubordinate"],
        "hierarchical" => &["true", "false"],
        "hierarchyType" => &["HierarchyFoldersAndItems", "HierarchyOfItems"],
        "codeType" | "numberType" => &["String", "Number"],
        "codeAllowedLength" | "numberAllowedLength" => &["Fixed", "Variable"],
        _ => return Ok(()),
    };
    if !allowed.contains(&leaf_text(element)?.as_str()) {
        return Err(EdtError::new(format!("unsupported adopted enum {name}")));
    }
    Ok(())
}

pub(crate) struct Compound {
    pub(crate) input: Vec<u8>,
    kind: &'static str,
    base: Option<ObjectUuid>,
    this_node: Option<ObjectUuid>,
    own: ObjectUuid,
    name: String,
    flags: BTreeSet<&'static str>,
    children: Children,
    predefined: Predefined,
    templates: Templates,
    pub(crate) forms: Forms,
}

impl Compound {
    pub(crate) fn read(
        kind: &'static str,
        owner: &str,
        bytes: &[u8],
        paths: &BTreeSet<&str>,
        source: &Path,
        profile: ProfileId,
        folders: &mut crate::child_folders::ChildFolders,
    ) -> Result<Option<Self>, EdtError> {
        let document = XmlReader::from_slice(bytes).map_err(EdtError::source)?;
        let root = document.root();
        folders.observe(owner, root, paths)?;
        if child(root, "extension")?.is_none()
            && child(root, "objectBelonging")?.is_none()
            && attribute(root, "extendedConfigurationObject").is_none()
        {
            return Ok(None);
        }
        if root.name().local() != kind || namespace(&[root], root.name().prefix()) != Some(MDCLASS)
        {
            return Err(EdtError::new("invalid adopted owner kind"));
        }
        for (prefix, expected) in [
            ("core", "http://g5.1c.ru/v8/dt/mcore"),
            ("xsi", "http://www.w3.org/2001/XMLSchema-instance"),
        ] {
            if namespace(&[root], Some(prefix)).is_some_and(|uri| uri != expected) {
                return Err(EdtError::new(format!(
                    "unexpected {prefix} namespace on adopted {kind}"
                )));
            }
        }
        let name = required_text(root, "name")?;
        if name.is_empty() || owner.rsplit('/').next() != Some(name.as_str()) {
            return Err(EdtError::new(
                "adopted owner name differs from its source path",
            ));
        }
        let (own, base, controls) = if kind == "Catalog" && child(root, "extension")?.is_none() {
            // The compact representation carries the base UUID directly
            // and has no controls for local changes.
            let prefix = format!("{owner}/");
            let descriptor = format!("{prefix}{name}.mdo");
            if required_text(root, "objectBelonging")? != "Adopted"
                || child(root, "producedTypes")?.is_none()
                || paths
                    .range(prefix.as_str()..)
                    .take_while(|path| path.starts_with(&prefix))
                    .any(|path| *path != descriptor)
            {
                return Err(EdtError::new("invalid binding-only adopted catalog"));
            }
            let (own, base) = binding_uuids(root, true)?;
            (own, base, None)
        } else {
            let (own, base, controls) =
                parse_owner_binding(&[], root, &format!("{kind}Extension"))?;
            (own, base, Some(controls))
        };
        let this_node = match (kind, attribute(root, "thisNode")) {
            ("ExchangePlan", Some(id)) => Some(ObjectUuid::parse(id).map_err(EdtError::source)?),
            ("ExchangePlan", None) => {
                return Err(EdtError::new("adopted exchange plan is missing thisNode"));
            }
            (_, Some(_)) => return Err(EdtError::new("unexpected thisNode on adopted owner")),
            _ => None,
        };
        let mut flags = BTreeSet::new();
        let mut checked_predefined = false;
        if let Some(controls) = controls {
            for node in controls.children() {
                let Some(control) = field(node)? else {
                    continue;
                };
                require_unqualified_element(&[root, controls], control)?;
                let field_name = control.name().raw();
                if field_name == "extendedConfigurationObject" {
                    continue;
                }
                let rule = rules(kind)
                    .iter()
                    .find(|rule| rule.edt == field_name)
                    .ok_or_else(|| {
                        EdtError::new(format!("unsupported adopted {kind} control {field_name}"))
                    })?;
                let expected = if rule.extended { "Extended" } else { "Checked" };
                let state = leaf_text(control)?;
                if kind == "Catalog" && field_name == "predefined" && state == "Checked" {
                    checked_predefined = true;
                } else if state != expected {
                    return Err(EdtError::new(format!(
                        "invalid adopted {kind} control {field_name}"
                    )));
                }
                if !flags.insert(rule.designer) {
                    return Err(EdtError::new(format!(
                        "invalid adopted {kind} control {field_name}"
                    )));
                }
            }
        }
        if kind == "AccumulationRegister" && !flags.contains("RegisterType")
            || kind == "InformationRegister"
                && flags.contains("WriteMode") != flags.contains("InformationRegisterPeriodicity")
        {
            return Err(EdtError::new("inconsistent adopted register controls"));
        }
        for rule in rules(kind) {
            if module_file(rule.designer) {
                let sidecar = format!("{owner}/{}.bsl", rule.designer);
                // EDT synchronizes an existing module as Extended even if its BSL is empty.
                if paths.contains(sidecar.as_str()) {
                    flags.insert(rule.designer);
                }
            } else if rule.edt == "synonym"
                && flags.contains(rule.designer)
                    != root.children().iter().any(|node| {
                        matches!(node,
                    XmlNode::Element(value) if value.name().raw()==rule.edt)
                    })
            {
                return Err(EdtError::new(format!(
                    "adopted {} flag and value disagree",
                    rule.designer
                )));
            }
        }
        for node in root.children() {
            let Some(property) = field(node)? else {
                continue;
            };
            require_unqualified_element(&[root], property)?;
            let prop = property.name().raw();
            if controls.is_none()
                && !matches!(
                    prop,
                    "name" | "objectBelonging" | "producedTypes" | "useStandardCommands"
                )
            {
                return Err(EdtError::new(format!(
                    "unexpected {prop} on binding-only catalog"
                )));
            }
            validate_checked_enum(prop, property)?;
            if matches!(
                prop,
                "name"
                    | "comment"
                    | "objectBelonging"
                    | "extension"
                    | "producedTypes"
                    | "forms"
                    | "templates"
                    | "commands"
            ) || collection_kind(prop).is_some()
                || rules(kind)
                    .iter()
                    .any(|rule| rule.edt == prop && flags.contains(rule.designer))
            {
                continue;
            }
            if (prop == "useStandardCommands" || kind == "Catalog" && prop == "checkUnique")
                && leaf_text(property)? == "true"
            {
                continue;
            }
            return Err(EdtError::new(format!(
                "unsupported property {prop} on adopted {kind}"
            )));
        }
        let version = crate::ir_pipeline::format_version_from_profile(profile);
        let (staged, forms) = Forms::prepare(root, owner, source, paths, version, folders)?;
        let (staged, templates) = Templates::prepare(&staged, owner, paths, folders)?;
        let (staged, children) = Children::prepare(&staged, kind)?;
        let (staged, predefined) = Predefined::prepare(&staged, flags.contains("Predefined"))?;
        if checked_predefined {
            predefined.require_checked_items()?;
            // Checked items carry their own ExtensionState, not an Extended
            // property state on the owner.
            flags.remove("Predefined");
        }
        for (command, extended) in children.command_modules() {
            let path = format!("{owner}/Commands/{command}/CommandModule.bsl");
            if paths.contains(path.as_str()) != extended {
                return Err(EdtError::new(format!(
                    "adopted child command flag and sidecar disagree for {command}"
                )));
            }
        }
        let staged = remove_child(&remove_child(&staged, "extension"), "objectBelonging");
        let mut attrs = staged
            .attributes()
            .iter()
            .filter(|attr| match attr.kind() {
                AttributeKind::Ordinary(name) => {
                    !matches!(name.raw(), "extendedConfigurationObject" | "thisNode")
                }
                AttributeKind::Namespace(_) => attr.value() != EXTENSION,
            })
            .cloned()
            .collect();
        let mut nodes = staged.children().to_vec();
        if kind == "Catalog" {
            // The full catalog codec requires LevelCount. An inherited
            // level limit is outside this adopted descriptor's controls.
            nodes.push(XmlNode::Element(crate::borrowed_languages::value(
                "levelCount",
                "0",
            )?));
        }
        append_staged_properties(&mut attrs, &mut nodes, "")?;
        let staged = XmlElement::with_parts(root.name().clone(), attrs, nodes);
        let input = serialize(&document.with_root(staged))?;
        Ok(Some(Self {
            input,
            kind,
            base,
            this_node,
            own,
            name,
            flags,
            children,
            predefined,
            templates,
            forms,
        }))
    }

    pub(crate) fn write_designer(
        &self,
        root: &Path,
        directory: &str,
        profile: ProfileId,
        base_source: Option<&Path>,
        translation_proof: Option<&crate::DetachedFormTranslationProof>,
    ) -> Result<(), EdtError> {
        let path = root.join(directory).join(format!("{}.xml", self.name));
        let bytes = fs::read(&path).map_err(EdtError::source)?;
        let document = XmlReader::from_slice(&bytes).map_err(EdtError::source)?;
        let root_node = document.root();
        let object = child(root_node, self.kind)?
            .ok_or_else(|| EdtError::new("generated adopted owner is missing"))?;
        let properties = child(object, "Properties")?
            .ok_or_else(|| EdtError::new("generated adopted owner lacks Properties"))?;
        let uid = attribute(object, "uuid").and_then(|id| ObjectUuid::parse(id).ok());
        if uid != Some(self.own) || self.name != required_text(properties, "Name")? {
            return Err(EdtError::new("generated adopted owner differs from EDT"));
        }
        let mut retained: Vec<_> = rules(self.kind)
            .iter()
            .filter(|rule| {
                self.flags.contains(rule.designer)
                    && (!rule.extended
                        || rule.edt.starts_with("default")
                        || rule.designer == "Synonym")
            })
            .map(|rule| rule.designer)
            .collect();
        if self.kind == "Document" {
            retained.push("RegisterRecords");
        }
        let properties = adopted_properties(properties, self.base, &retained)?;
        let object = self
            .children
            .restore(root_node, &replace_child(object, properties))?;
        let mut states: Vec<_> = rules(self.kind)
            .iter()
            .filter(|rule| {
                rule.extended && rule.designer != "Synonym" && self.flags.contains(rule.designer)
            })
            .map(|rule| (rule.designer, "Extended"))
            .collect();
        states.sort_by_key(|(name, state)| {
            ibcmd_format_schema::extension_properties::state_order_key(self.kind, name, state)
        });
        let mut object = attach_states(root_node, object, &states)?;
        if matches!(self.kind, "InformationRegister" | "AccumulationRegister") {
            object = ensure_declared_child_objects(object)?;
        }
        if let Some(this_node) = self.this_node {
            let internal = child(&object, "InternalInfo")?
                .ok_or_else(|| EdtError::new("generated ExchangePlan is missing InternalInfo"))?;
            if child(internal, "xr:ThisNode")?.is_some() {
                return Err(EdtError::new("generated ExchangePlan already has ThisNode"));
            }
            let native = crate::borrowed_languages::value("xr:ThisNode", &this_node.to_string())?;
            let internal =
                crate::borrowed_languages::insert_before(internal, "xr:GeneratedType", native)?;
            object = replace_child(&object, internal);
        }
        let written = serialize(&document.with_root(replace_child(root_node, object)))?;
        fs::write(path, written).map_err(EdtError::source)?;
        let owner = root.join(directory).join(&self.name);
        // A matching name alone does not identify the borrowed base object.
        let base_source = base_source.filter(|_| self.base.is_some());
        if let (Some(base_source), Some(base)) = (base_source, self.base) {
            crate::borrowed_list_paths::write(base_source, &owner, self.kind, &self.name, base)?;
        }
        self.predefined.write_designer(&owner)?;
        self.templates.write_designer(&owner)?;
        let version = crate::ir_pipeline::format_version_from_profile(profile);
        let base_forms =
            base_source.map(|base| base.join(directory).join(&self.name).join("Forms"));
        self.forms
            .write_designer(&owner, version, base_forms.as_deref(), translation_proof)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checked_enums_accept_the_native_tokens() {
        for (name, token) in [
            ("hierarchyType", "HierarchyOfItems"),
            ("informationRegisterPeriodicity", "RecorderPosition"),
        ] {
            let xml = format!("<{name}>{token}</{name}>");
            let doc = XmlReader::from_slice(xml.as_bytes()).unwrap();
            validate_checked_enum(name, doc.root()).unwrap();
        }
    }
}
