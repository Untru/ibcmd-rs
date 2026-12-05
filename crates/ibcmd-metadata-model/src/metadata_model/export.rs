//! The export direction of the descriptor model: a stored Config row ->
//! the object's model -> the exact XML file the native exporter writes.
//!
//! The model is the object's XML DOM (`xml::Element`): the same tree the
//! load direction compiles from. A kind's `decode` walks its row layout
//! backwards into that tree, `write_document` prints it with the platform's
//! layout (BOM, CRLF, tabs, self-closed empty elements), and compiling the
//! decoded tree again must give the stored row back -- the lossless check.
//!
//! References are resolved while decoding, through a [`NameIndex`] (uuid ->
//! full name, type id -> generated type name, predefined item -> name). For
//! now it is the reverse of the load direction's `ConfigIndex`, built from an
//! XML tree; each kind's [`object_names`] says what the object contributes to
//! such an index from its row alone, so the index can later be built from
//! the rows.

#[path = "export_audit.rs"]
pub mod audit;
#[path = "export_names.rs"]
pub mod names;
#[path = "export_values.rs"]
pub mod values;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail, ensure};
use ibcmd_schema::configuration_root::ConfigurationTextPropertiesLayout as ConfigurationLayout;

use super::brace::{Brace, NIL_UUID, parse_row};
use super::index::ConfigIndex;
use super::objects::parts::Compat;
use super::xml::{Element, parse_element_tree};

/// Names by uuid: what a decoder needs to spell references.
#[derive(Debug, Default, Clone)]
pub struct NameIndex {
    /// Objects and child objects: uuid -> full name (`Catalog.X`,
    /// `Catalog.X.Form.F`, `Catalog.X.TabularSection.T.Attribute.A`).
    names: HashMap<String, String>,
    /// Root-only readable metadata reference (uuid, qualified name). The
    /// ordinary name index keeps its stable `Configuration` key.
    root_reference: Option<(String, String)>,
    /// Generated types: type id -> name (`CatalogRef.X`, `DefinedType.Y`).
    types: HashMap<String, String>,
    /// Generated types of a defined type whose members include a string
    /// (`{"S",...}`): an attribute typed by such a set writes an empty string
    /// fill value as `xs:string`, not `xsi:nil`.
    string_types: HashSet<String>,
    /// Predefined items of catalogs and charts: item uuid -> (owner full
    /// name, item name). A copied object keeps its items' ids, so one id can
    /// name items of several owners.
    predefined: HashMap<String, Vec<(String, String)>>,
    type_definitions: HashMap<String, TypeDefinition>,
}

#[derive(Debug, Clone)]
enum TypeDefinition {
    Xml(Element),
    Pattern(Brace),
}

impl NameIndex {
    /// Reverse a closed, descriptor-only source index without opening any
    /// source paths. A closed descriptor inventory has no predefined-data
    /// sidecars: their names remain unbound instead of being looked up in
    /// an unrelated live tree.
    pub fn from_closed_config_index(index: &ConfigIndex) -> Self {
        use ibcmd_schema::defined_type::DefinedTypeLayout;

        let mut result = Self::from_index_bindings(index);
        for generated in index.generated_types.values() {
            if generated.category == DefinedTypeLayout::GENERATED_CATEGORY
                && index
                    .type_definitions
                    .get(&generated.name)
                    .is_some_and(|definition| {
                        definition.children_named("Type").any(|member| {
                            member.text.trim() == DefinedTypeLayout::STRING_MEMBER_TYPE
                        })
                    })
            {
                result.insert_string_type(&generated.type_id);
            }
        }
        result
    }

    /// Reverse the descriptor compiler's bindings and predefined sidecars
    /// using the same operation source. In particular a generated closed
    /// inventory does not admit uncaptured sidecars from the host path.
    pub fn from_descriptor_context(context: &super::DescriptorContext) -> Self {
        let mut result = Self::from_closed_config_index(&context.index);
        for entry in context.index.objects.values() {
            if super::bodies_predefined::predefined_suffix(&entry.kind).is_none() {
                continue;
            }
            let path = super::bodies_predefined::predefined_path(&entry.path);
            // Not every catalog/chart has a predefined-data sidecar. An
            // unresolved reference is refused by the descriptor compiler.
            if let Ok(items) = context.source.descriptor_predefined_names(&path) {
                for (uuid, name) in items.bindings() {
                    result
                        .predefined
                        .entry(uuid.clone())
                        .or_default()
                        .push((entry.full_name.clone(), name.clone()));
                }
            }
        }
        result
    }

    /// The reverse of the load direction's index, plus the predefined items
    /// of every `Ext/Predefined.xml` of the tree.
    pub fn from_config_index(index: &ConfigIndex) -> Self {
        let mut result = Self::from_index_bindings(index);
        // A defined type over a string is answered by its own XML: an
        // attribute typed by it writes an empty string fill value as
        // `xs:string`, and the name index has to know which types those are.
        for (full_name, entry) in &index.objects {
            if entry.kind.as_str() != "DefinedType" {
                continue;
            }
            let Ok(bytes) = fs::read(&entry.path) else {
                continue;
            };
            if !defined_type_xml_has_string(&bytes) {
                continue;
            }
            for generated in index.generated_types.values() {
                if generated.name == *full_name {
                    result.insert_string_type(&generated.type_id);
                }
            }
        }
        for entry in index.objects.values() {
            if !matches!(
                entry.kind.as_str(),
                "Catalog"
                    | "ChartOfCharacteristicTypes"
                    | "ChartOfAccounts"
                    | "ChartOfCalculationTypes"
            ) {
                continue;
            }
            let path = entry
                .path
                .with_extension("")
                .join("Ext")
                .join("Predefined.xml");
            if let Ok(bytes) = fs::read(&path)
                && let Ok(root) = parse_element_tree(&bytes)
            {
                let mut items = Vec::new();
                collect_predefined(&root, &mut items);
                for (uuid, name) in items {
                    result
                        .predefined
                        .entry(uuid)
                        .or_default()
                        .push((entry.full_name.clone(), name));
                }
            }
        }
        result
    }

    fn from_index_bindings(index: &ConfigIndex) -> Self {
        let mut names = HashMap::with_capacity(index.objects.len() + index.children.len());
        for (full_name, entry) in &index.objects {
            names.insert(entry.uuid.clone(), full_name.clone());
        }
        for (full_name, uuid) in &index.children {
            names
                .entry(uuid.clone())
                .or_insert_with(|| full_name.clone());
        }
        let mut types = HashMap::with_capacity(index.generated_types.len());
        for generated in index.generated_types.values() {
            types.insert(generated.type_id.clone(), generated.name.clone());
        }
        Self {
            names,
            root_reference: index.configuration_entry().map(|entry| {
                (
                    entry.uuid.clone(),
                    format!(
                        "{}{}",
                        ConfigurationLayout::READABLE_REFERENCE_PREFIX,
                        entry.name
                    ),
                )
            }),
            types,
            string_types: HashSet::new(),
            predefined: HashMap::new(),
            type_definitions: index
                .type_definitions
                .iter()
                .map(|(name, definition)| (name.clone(), TypeDefinition::Xml(definition.clone())))
                .collect(),
        }
    }

    /// Full name of an object or child object.
    pub fn name(&self, uuid: &str) -> Option<&str> {
        self.names.get(uuid).map(String::as_str)
    }

    /// Canonical spelling of a typed metadata-object reference, not an
    /// owned-object path or general name-index lookup.
    pub(crate) fn metadata_reference_name(&self, uuid: &str) -> Option<&str> {
        self.root_reference
            .as_ref()
            .filter(|(root, _)| root == uuid && self.name(uuid) == Some(ConfigurationLayout::KIND))
            .map(|(_, name)| name.as_str())
            .or_else(|| self.name(uuid))
    }

    /// Name of a generated type (`CatalogRef.X`) by its type id.
    pub fn type_name(&self, type_id: &str) -> Option<&str> {
        self.types.get(type_id).map(String::as_str)
    }

    /// Whether the generated type of a defined type carries a string member.
    pub fn type_has_string(&self, type_id: &str) -> bool {
        self.string_types.contains(&type_id.to_ascii_lowercase())
    }

    /// Marks a defined type's generated type as carrying a string member.
    pub fn insert_string_type(&mut self, type_id: &str) {
        self.string_types.insert(type_id.to_ascii_lowercase());
    }

    pub(crate) fn type_definition(&self, name: &str) -> Option<Vec<Element>> {
        match self.type_definitions.get(name)? {
            TypeDefinition::Xml(definition) => Some(definition.children.clone()),
            TypeDefinition::Pattern(pattern) => {
                super::types::export::type_children(pattern, self).ok()
            }
        }
    }

    /// Name of a predefined item by its uuid; `None` when the uuid names
    /// items of several owners under different names (use
    /// [`Self::predefined_in`]).
    pub fn predefined(&self, uuid: &str) -> Option<&str> {
        let items = self.predefined.get(uuid)?;
        let (_, first) = items.first()?;
        items
            .iter()
            .all(|(_, name)| name == first)
            .then_some(first.as_str())
    }

    /// Name of a predefined item of `owner` (`Catalog.X`) by its uuid.
    pub fn predefined_in(&self, owner: &str, uuid: &str) -> Option<&str> {
        self.predefined
            .get(uuid)?
            .iter()
            .find(|(item_owner, _)| item_owner == owner)
            .map(|(_, name)| name.as_str())
    }

    /// Adds what one object contributes (for an index built from rows).
    pub fn add(&mut self, names: &ObjectNames) {
        self.names
            .insert(names.uuid.clone(), names.full_name.clone());
        if names.full_name == ConfigurationLayout::KIND
            && let Some(reference) = &names.root_reference_name
            && reference
                .strip_prefix(ConfigurationLayout::READABLE_REFERENCE_PREFIX)
                .is_some_and(|name| !name.is_empty())
        {
            self.root_reference = Some((names.uuid.clone(), reference.clone()));
        }
        for (full_name, uuid) in &names.children {
            self.names
                .entry(uuid.clone())
                .or_insert_with(|| full_name.clone());
        }
        for generated in &names.types {
            self.types
                .insert(generated.type_id.clone(), generated.name.clone());
            if matches!(
                generated.category.as_str(),
                "DefinedType" | "Characteristic"
            ) && let Some(pattern) = &names.type_definition
            {
                self.type_definitions.insert(
                    generated.name.clone(),
                    TypeDefinition::Pattern(pattern.clone()),
                );
            }
        }
        for type_id in &names.string_types {
            self.insert_string_type(type_id);
        }
    }

    /// A closed publication graph cannot choose an arbitrary metadata UUID
    /// for one logical full name. Literal punctuation may make a root name
    /// coincide with an inline or owned member's name. The tolerant dump
    /// index remains usable for inspection, not for ambiguous publication.
    pub fn validate_unique_logical_names(&self) -> Result<()> {
        let mut seen = HashMap::new();
        seen.try_reserve(self.names.len())?;
        for (id, name) in &self.names {
            anyhow::ensure!(
                seen.insert(name.to_lowercase(), id).is_none(),
                "ambiguous logical metadata name {name}"
            );
        }
        if let Some((id, reference)) = &self.root_reference {
            anyhow::ensure!(
                self.name(id) == Some(ConfigurationLayout::KIND)
                    && seen
                        .get(&reference.to_lowercase())
                        .is_none_or(|other| *other == id),
                "ambiguous logical metadata name {reference}"
            );
        }
        Ok(())
    }

    /// Adds one child object of an already named owner (`Catalog.X.Form.F`).
    /// A row whose collection names a child the platform writes as its own
    /// descriptor needs this without a second `ObjectNames`.
    pub fn add_named_child(&mut self, full_name: impl Into<String>, uuid: impl Into<String>) {
        self.names
            .entry(uuid.into())
            .or_insert_with(|| full_name.into());
    }
}

fn collect_predefined(element: &Element, out: &mut Vec<(String, String)>) {
    for item in &element.children {
        if item.name == "Item"
            && let (Some(id), Some(name)) = (item.attr("id"), item.child_text("Name"))
        {
            out.push((id.to_ascii_lowercase(), name.to_string()));
        }
        collect_predefined(item, out);
    }
}

/// What a decoder may read besides the row.
pub struct ExportContext {
    pub names: NameIndex,
    /// XML dialect to write: `2.20` (8.3.27) or `2.21` (8.5).
    pub version: String,
    /// The configuration's compatibility mode: it decides the record
    /// versions of the rows.
    #[doc(hidden)]
    pub compat: Compat,
}

impl ExportContext {
    /// Resolve stored descriptor references against the same complete source
    /// tree used by the descriptor compiler.
    pub fn from_source(root: &Path, version: &str) -> Result<Self> {
        let descriptors = super::DescriptorContext::new(root, version)?;
        Ok(Self::from_descriptors(&descriptors))
    }

    /// Use the exact same descriptor inventory as the compiler, including
    /// preloaded and closed source contexts.
    pub fn from_descriptors(descriptors: &super::DescriptorContext) -> Self {
        Self {
            names: NameIndex::from_config_index(&descriptors.index),
            version: descriptors.version.clone(),
            compat: super::objects::parts::compatibility(descriptors),
        }
    }

    /// The XML is written in dialect `2.21` rather than `2.20`.
    pub fn is_xml_2_21(&self) -> bool {
        self.version != "2.20"
    }

    /// The platform the XML is written for, as the platform registry maps
    /// its dialect: `2.20` -> 8.3.27, `2.21` -> 8.5.1.
    pub fn platform(&self) -> ibcmd_platform::Platform {
        ibcmd_platform::of_xml_dialect(&self.version)
    }
}

/// A generated type an object declares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratedTypeName {
    pub name: String,
    pub category: String,
    pub type_id: String,
    pub value_id: String,
}

/// What one object contributes to a name index, read from its row alone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObjectNames {
    pub uuid: String,
    pub full_name: String,
    /// Only the Configuration row contributes its qualified readable
    /// metadata-reference alias; `full_name` still uses `Configuration`.
    pub root_reference_name: Option<String>,
    /// Child objects inside the row (attributes, tabular sections and their
    /// attributes, commands, enum values...): (full name, uuid).
    pub children: Vec<(String, String)>,
    pub types: Vec<GeneratedTypeName>,
    /// Generated types of a defined type whose members include a string
    /// (`{"S",...}`): an attribute typed by such a set writes an empty string
    /// fill value as `xs:string`, not `xsi:nil`.
    pub string_types: Vec<String>,
    /// Declared pattern for a DefinedType or Characteristic generated type.
    pub type_definition: Option<Brace>,
}

/// Decodes one stored row into the object's model (its XML element).
pub fn decode_object(kind: &str, row: &Brace, context: &ExportContext) -> Result<Element> {
    match kind {
        "Catalog"
        | "Document"
        | "ExchangePlan"
        | "ChartOfCharacteristicTypes"
        | "ChartOfAccounts"
        | "ChartOfCalculationTypes"
        | "BusinessProcess"
        | "Task"
        | "Report"
        | "DataProcessor"
        | "Enum" => super::objects::export::decode(kind, row, context),
        "InformationRegister"
        | "AccumulationRegister"
        | "AccountingRegister"
        | "CalculationRegister"
        | "Recalculation"
        | "DocumentJournal"
        | "Sequence"
        | "DocumentNumerator" => super::registers::export::decode(kind, row, context),
        "Configuration" => super::root::export::decode(row, context),
        "Constant"
        | "DefinedType"
        | "SessionParameter"
        | "CommonAttribute"
        | "FunctionalOption"
        | "FunctionalOptionsParameter"
        | "EventSubscription"
        | "ScheduledJob"
        | "SettingsStorage"
        | "FilterCriterion"
        | "Language" => super::simple::export::decode(kind, row, context),
        "CommonModule" | "CommonPicture" | "CommonTemplate" | "CommonCommand" | "CommandGroup"
        | "Role" | "XDTOPackage" | "StyleItem" | "Style" | "PaletteColor" | "WebService"
        | "HTTPService" | "WSReference" | "WebSocketClient" | "IntegrationService" | "Bot"
        | "ExternalDataSource" | "Interface" => super::common::export::decode(kind, row, context),
        "Subsystem" | "Form" | "Template" | "CommonForm" => {
            super::common::forms_export::decode(kind, row, context)
        }
        "Cube" | "Table" | "DimensionTable" => {
            super::external_data_source_children::decode_row(kind, row, context)
        }
        other => bail!("not yet: no row decoder for {other}"),
    }
}

/// What one stored row contributes to a name index.
pub fn object_names(kind: &str, row: &Brace) -> Result<ObjectNames> {
    match kind {
        "Catalog"
        | "Document"
        | "ExchangePlan"
        | "ChartOfCharacteristicTypes"
        | "ChartOfAccounts"
        | "ChartOfCalculationTypes"
        | "BusinessProcess"
        | "Task"
        | "Report"
        | "DataProcessor"
        | "Enum" => super::objects::export::names(kind, row),
        "InformationRegister"
        | "AccumulationRegister"
        | "AccountingRegister"
        | "CalculationRegister"
        | "Recalculation"
        | "DocumentJournal"
        | "Sequence"
        | "DocumentNumerator" => super::registers::export::names(kind, row),
        "Configuration" => super::root::export::names(row),
        "Constant"
        | "DefinedType"
        | "SessionParameter"
        | "CommonAttribute"
        | "FunctionalOption"
        | "FunctionalOptionsParameter"
        | "EventSubscription"
        | "ScheduledJob"
        | "SettingsStorage"
        | "FilterCriterion"
        | "Language" => super::simple::export::names(kind, row),
        "CommonModule" | "CommonPicture" | "CommonTemplate" | "CommonCommand" | "CommandGroup"
        | "Role" | "XDTOPackage" | "StyleItem" | "Style" | "PaletteColor" | "WebService"
        | "HTTPService" | "WSReference" | "WebSocketClient" | "IntegrationService" | "Bot"
        | "ExternalDataSource" | "Interface" => super::common::export::names(kind, row),
        "Subsystem" | "Form" | "Template" | "CommonForm" => {
            super::common::forms_export::names(kind, row)
        }
        other => bail!("not yet: no row decoder for {other}"),
    }
}

/// (kind, uuid) of every object the configuration lists, read from its
/// `Configuration` row (the row `root` names): the rows a name index built
/// from rows reads next.
pub fn configuration_objects(row: &Brace) -> Result<Vec<(String, String)>> {
    super::root::export::top_level_objects(row)
}

fn canonical_member_id(id: &str) -> Result<String> {
    let uuid = uuid::Uuid::parse_str(id).context("invalid metadata identity")?;
    ensure!(!uuid.is_nil(), "nil metadata identity");
    Ok(uuid.to_string())
}

/// Read the complete direct Attribute collection of a retained owner, not
/// nested tabular-section fields or independently stored child descriptors.
/// The apply planner still proves whether the physical transition is supported.
pub fn retained_direct_attribute_ids(
    kind: &str,
    owner_uuid: &str,
    stored: &[u8],
) -> Result<BTreeSet<String>> {
    use ibcmd_restructure::descriptor::{Coll, layout};
    use ibcmd_schema::metadata_kind::{ATTRIBUTE_KIND, retained_own_attribute_kind};
    ensure!(
        retained_own_attribute_kind(kind),
        "not a retained attribute owner: {kind}"
    );
    let plain = ibcmd_restructure::configuration_service::inflate_complete_row(stored)?;
    let row = parse_row(&plain)?;
    // Inspect the schema-owned direct collection only. Unrelated legacy or
    // opaque collections are not a new admission gate for preparation.
    let attribute_class = if kind == ibcmd_schema::information_register::KIND {
        ibcmd_schema::information_register::ATTRIBUTE_CLASS
    } else {
        layout(kind)
            .context("retained owner has no reference schema")?
            .collections
            .iter()
            .find_map(|(class, content)| {
                matches!(content, Coll::Children(tag, _) if *tag == ATTRIBUTE_KIND)
                    .then_some(*class)
            })
            .context("owner has no direct Attribute collection")?
    };
    let [version, owner, n, collections @ ..] = row.as_list().context("owner envelope")? else {
        bail!("incomplete owner envelope");
    };
    ensure!(
        version.as_atom() == Some("1")
            && owner.as_list().is_some()
            && n.as_atom().and_then(|v| v.parse::<usize>().ok()) == Some(collections.len()),
        "invalid owner collections envelope"
    );
    let mut count = None;
    for collection in collections {
        let values = collection.as_list().context("owner collection envelope")?;
        let class = values
            .first()
            .and_then(Brace::as_atom)
            .context("owner collection class")?;
        if class.eq_ignore_ascii_case(attribute_class) {
            let [_, n, entries @ ..] = values else {
                bail!("incomplete direct Attribute collection");
            };
            ensure!(
                count.is_none()
                    && n.as_atom().and_then(|v| v.parse::<usize>().ok()) == Some(entries.len()),
                "duplicate or incomplete direct Attribute collection"
            );
            count = Some(entries.len());
        }
    }
    let count = count.unwrap_or_default();
    let names = object_names(kind, &row)?;
    let owner_uuid = canonical_member_id(owner_uuid)?;
    ensure!(
        canonical_member_id(&names.uuid)? == owner_uuid,
        "descriptor owner identity differs from root collection"
    );
    let prefix = format!("{}.{ATTRIBUTE_KIND}.", names.full_name);
    let mut ids = BTreeSet::new();
    let mut fields = BTreeSet::new();
    for (path, id) in names.children {
        if let Some(name) = path.strip_prefix(&prefix) {
            ensure!(
                !name.is_empty() && !name.contains('.') && fields.insert(name.to_owned()),
                "ambiguous direct Attribute name {path}"
            );
            let id = canonical_member_id(&id)?;
            ensure!(
                id != owner_uuid && ids.insert(id),
                "duplicate or aliased direct Attribute identity in {owner_uuid}"
            );
        }
    }
    ensure!(
        ids.len() == count,
        "direct Attribute census differs from its collection in {owner_uuid}"
    );
    Ok(ids)
}

fn retained_configuration_uuid(rows: &BTreeMap<String, Vec<u8>>) -> Result<Option<String>> {
    rows.get("root")
        .map(|stored| {
            let plain = ibcmd_restructure::configuration_service::inflate_complete_row(stored)?;
            Ok(
                ibcmd_restructure::configuration_service::parse_root_plain(&plain)?
                    .configuration_uuid,
            )
        })
        .transpose()
}

fn configuration_owner_index(
    rows: &BTreeMap<String, Vec<u8>>,
    configuration: &str,
) -> Result<BTreeMap<String, String>> {
    let stored = rows
        .get(configuration)
        .context("root names a missing Configuration descriptor")?;
    let plain = ibcmd_restructure::configuration_service::inflate_complete_row(stored)?;
    let row = parse_row(&plain)?;
    let names = object_names(ibcmd_schema::metadata_kind::CONFIGURATION_KIND, &row)?;
    ensure!(
        canonical_member_id(&names.uuid)? == configuration,
        "Configuration descriptor identity differs from root"
    );
    let mut owners = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for (kind, id) in configuration_objects(&row)? {
        let id = canonical_member_id(&id)?;
        ensure!(
            id != configuration && seen.insert(id.clone()),
            "duplicate or aliased root child identity {id}"
        );
        owners.insert(id, kind);
    }
    Ok(owners)
}

/// Keep only the small descriptor subset needed for comparing a source stage
/// after the original packed rows have been consumed by the archive writer.
pub fn retained_attribute_source_rows(
    rows: &BTreeMap<String, Vec<u8>>,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let Some(configuration) = retained_configuration_uuid(rows)? else {
        return Ok(BTreeMap::new());
    };
    let owners = configuration_owner_index(rows, &configuration)?;
    let mut result = BTreeMap::new();
    for id in ["root".to_owned(), configuration]
        .into_iter()
        .chain(owners.into_iter().filter_map(|(id, kind)| {
            ibcmd_schema::metadata_kind::retained_own_attribute_kind(&kind).then_some(id)
        }))
    {
        let stored = rows
            .get(&id)
            .with_context(|| format!("missing retained descriptor {id}"))?;
        result.insert(id, stored.clone());
    }
    Ok(result)
}

/// Preliminary candidate discovery using just root, Configuration and the
/// supported descriptors. Do not encode these IDs without verifying them
/// against the complete effective top-level descriptor inventory below.
pub fn candidate_removed_retained_direct_attribute_ids(
    old: &BTreeMap<String, Vec<u8>>,
    new: &BTreeMap<String, Vec<u8>>,
) -> Result<BTreeSet<String>> {
    let Some(configuration) = retained_configuration_uuid(old)? else {
        return Ok(BTreeSet::new());
    };
    if retained_configuration_uuid(new)?.as_deref() != Some(&configuration) {
        return Ok(BTreeSet::new());
    }
    let old_owners = configuration_owner_index(old, &configuration)?;
    let new_owners = configuration_owner_index(new, &configuration)?;
    let mut removed = BTreeSet::new();
    for (id, kind) in &new_owners {
        if !ibcmd_schema::metadata_kind::retained_own_attribute_kind(kind) {
            continue;
        }
        let Some(old_kind) = old_owners.get(id) else {
            continue;
        };
        ensure!(
            kind == old_kind,
            "retained owner {id} changed metadata kind"
        );
        let after = new
            .get(id)
            .with_context(|| format!("missing staged retained descriptor {id}"))?;
        let before = old
            .get(id)
            .with_context(|| format!("missing published retained descriptor {id}"))?;
        if before == after {
            continue;
        }
        let after_ids = retained_direct_attribute_ids(kind, id, after)?;
        let before_ids = retained_direct_attribute_ids(kind, id, before)?;
        for attribute in before_ids.difference(&after_ids) {
            ensure!(
                removed.insert(attribute.clone()),
                "duplicate retired direct Attribute identity {attribute}"
            );
        }
    }
    Ok(removed)
}

// A bare UUID is a typed descriptor token, not a textual comment. Even an
// unknown/case-variant collection must not silently retain a retired identity.
// A remaining UUID reference also makes this stage's retirement ambiguous.
fn require_absent_retired_tokens(row: &Brace, removed: &BTreeSet<String>) -> Result<()> {
    let mut pending = vec![row];
    while let Some(value) = pending.pop() {
        match value {
            Brace::List(children) => pending.extend(children),
            Brace::Atom(atom) => {
                if let Ok(uuid) = uuid::Uuid::parse_str(atom) {
                    ensure!(
                        !removed.contains(&uuid.to_string()),
                        "retired direct Attribute {atom} remains a descriptor identity/reference token"
                    );
                }
            }
            Brace::Str(_) => {}
        }
    }
    Ok(())
}

/// Compare the actual preimage and effective postimage. Deleting an entire
/// owner is a physical row deletion, not inline retirement. Before emitting a
/// flag-1 identity, prove it is not still a child or generated type elsewhere.
pub fn removed_retained_direct_attribute_ids(
    old: &BTreeMap<String, Vec<u8>>,
    new: &BTreeMap<String, Vec<u8>>,
) -> Result<BTreeSet<String>> {
    let removed = candidate_removed_retained_direct_attribute_ids(old, new)?;
    if removed.is_empty() {
        return Ok(removed);
    }
    let configuration = retained_configuration_uuid(new)?.context("missing postimage root")?;
    let owners = configuration_owner_index(new, &configuration)?;
    for name in new.keys() {
        let physical_id = name.split('.').next().unwrap_or(name);
        if let Ok(uuid) = uuid::Uuid::parse_str(physical_id) {
            ensure!(
                !removed.contains(&uuid.to_string()),
                "retired direct Attribute aliases a surviving stored row {name}"
            );
        }
    }
    let configuration_row = parse_row(
        &ibcmd_restructure::configuration_service::inflate_complete_row(&new[&configuration])?,
    )?;
    require_absent_retired_tokens(&configuration_row, &removed)?;
    let facts = super::root::export::configuration_service_facts(&configuration_row)?;
    ensure!(
        !removed.contains(&facts.module_group_uuid),
        "retired direct Attribute aliases the configuration module group"
    );
    let mut pending = owners
        .into_iter()
        .map(|(id, kind)| (id, kind, None::<String>))
        .collect::<Vec<_>>();
    let mut seen = BTreeSet::from([configuration]);
    while let Some((id, kind, owner)) = pending.pop() {
        ensure!(
            seen.insert(id.clone()),
            "duplicate postimage descriptor identity {id}"
        );
        ensure!(
            !removed.contains(&id),
            "retired direct Attribute aliases a root child {id}"
        );
        let stored = new.get(&id).with_context(|| {
            format!("missing postimage descriptor {id} for inline retirement census")
        })?;
        let plain = ibcmd_restructure::configuration_service::inflate_complete_row(stored)?;
        let row = parse_row(&plain)?;
        require_absent_retired_tokens(&row, &removed)?;
        let names = if let Some(owner) = owner {
            owned_object_names(&kind, &row, &owner)?
        } else {
            object_names(&kind, &row)?
        };
        ensure!(
            canonical_member_id(&names.uuid)? == id,
            "postimage descriptor identity differs from root"
        );
        for identity in names.children.iter().map(|(_, id)| id).chain(
            names
                .types
                .iter()
                .flat_map(|ty| [&ty.type_id, &ty.value_id]),
        ) {
            let identity = uuid::Uuid::parse_str(identity)
                .context("invalid postimage child/type identity")?
                .to_string();
            ensure!(
                !removed.contains(&identity),
                "retired direct Attribute {identity} remains a declared child or type"
            );
        }
        for (child_kind, child_id) in names::owned_objects_strict(&row)? {
            pending.push((
                child_id,
                child_kind.to_owned(),
                Some(names.full_name.clone()),
            ));
        }
    }
    Ok(removed)
}

/// The separately stored child descriptors needed for the final retirement
/// proof. SQL callers can fetch only this graph, not unrelated asset bodies.
pub fn retirement_postimage_owned_descriptors(
    _kind: &str,
    stored: &[u8],
) -> Result<Vec<(String, String)>> {
    let plain = ibcmd_restructure::configuration_service::inflate_complete_row(stored)?;
    Ok(names::owned_objects_strict(&parse_row(&plain)?)?
        .into_iter()
        .map(|(kind, id)| (kind.to_owned(), id))
        .collect())
}

/// Whether a `DefinedType` row's pattern lists a string member: an attribute
/// typed by such a set writes an empty string fill value as `xs:string`, not
/// `xsi:nil`. The row is `{1,{0,<type id>,<value id>,<header>,<pattern>}}`.
pub fn defined_type_pattern_has_string(row: &Brace) -> bool {
    let Ok(root) = list(row) else {
        return false;
    };
    let Ok(payload) = item(root, 1) else {
        return false;
    };
    let Ok(fields) = list(payload) else {
        return false;
    };
    let Ok(pattern) = item(fields, 4) else {
        return false;
    };
    let Ok(entries) = list(pattern) else {
        return false;
    };
    entries.iter().skip(1).any(|entry| {
        list(entry)
            .ok()
            .and_then(|fields| fields.first().and_then(Brace::as_str))
            .is_some_and(|marker| marker == "S")
    })
}

/// Whether a `DefinedType`'s XML declares a string member (`<v8:Type>xs:string
/// </v8:Type>`): the source-tree route names those types the same way the row
/// route does, so a fill value keeps its `xs:string` spelling there too.
fn defined_type_xml_has_string(bytes: &[u8]) -> bool {
    fn walk(element: &Element) -> bool {
        if element.name == "v8:Type" && element.text.trim() == "xs:string" {
            return true;
        }
        element.children.iter().any(walk)
    }
    parse_element_tree(bytes).is_ok_and(|root| walk(&root))
}

/// What the row of an owned object (a recalculation, a nested subsystem)
/// contributes to a name index. Its names start with its owner's full name
/// (`owner`, `CalculationRegister.X`), which its own row does not hold: the
/// owner's row lists it by uuid, and the index names the owners first.
/// Owned forms and templates need no arm: their full name is the owner's
/// and their own name, and they carry no child objects or generated types.
pub fn owned_object_names(kind: &str, row: &Brace, owner: &str) -> Result<ObjectNames> {
    match kind {
        "Recalculation" => super::registers::export::owned_names(kind, row, owner),
        "Cube" | "Table" | "DimensionTable" => {
            super::external_data_source_children::owned_names(kind, row, owner)
        }
        // A nested subsystem names itself like a top-level one; the owner
        // goes in front.
        "Subsystem" => {
            let mut names = super::common::forms_export::names(kind, row)?;
            let short = names
                .full_name
                .strip_prefix("Subsystem.")
                .ok_or_else(|| anyhow!("{} is not a subsystem", names.full_name))?
                .to_string();
            names.full_name = format!("{owner}.Subsystem.{short}");
            Ok(names)
        }
        // An owned form or template: its own header, under its owner.
        "Form" | "Template" => {
            let head =
                names::own_header(row).ok_or_else(|| anyhow!("no header in the {kind} row"))?;
            Ok(ObjectNames {
                type_definition: None,
                root_reference_name: None,
                full_name: format!("{owner}.{kind}.{}", head.1),
                uuid: head.0,
                children: Vec::new(),
                types: Vec::new(),
                string_types: Vec::new(),
            })
        }
        other => bail!("not yet: no owned-row names for {other}"),
    }
}

/// A stored row (inflated, BOM optional) -> the XML file text.
pub fn export_descriptor(kind: &str, row: &[u8], context: &ExportContext) -> Result<String> {
    let tree = parse_row(row)?;
    let object = decode_object(kind, &tree, context)?;
    Ok(write_document(&object, &context.version))
}

/// Whether the existing header-only patch can preserve the child collection.
/// Names, synonyms and comments have a separate lossless patch; every other
/// child property, including nested members and their order, must agree.
pub fn same_child_properties(left: &Element, right: &Element) -> bool {
    fn without_headers(node: &mut Element) {
        let owner = Element::attr(node, "uuid").is_some();
        for child in &mut node.children {
            if owner && child.name == "Properties" {
                child.children.retain(|property| {
                    !matches!(property.name.as_str(), "Name" | "Synonym" | "Comment")
                });
            }
            without_headers(child);
        }
    }
    let project = |object: &Element| {
        let mut children = object
            .child("ChildObjects")
            .cloned()
            .unwrap_or_else(|| Element {
                name: "ChildObjects".to_owned(),
                ..Element::default()
            });
        without_headers(&mut children);
        write_document(&children, "2.21")
    };
    project(left) == project(right)
}

// ---------------------------------------------------------------------------
// The DOM builder the decoders use.

/// An empty element by qualified name (`Properties`, `xr:Field`).
pub(crate) fn el(qname: &str) -> Element {
    let (prefix, name) = match qname.split_once(':') {
        Some((prefix, name)) => (prefix, name),
        None => ("", qname),
    };
    Element {
        name: name.to_string(),
        prefix: prefix.to_string(),
        ..Element::default()
    }
}

/// An element holding text.
pub(crate) fn leaf(qname: &str, text: impl Into<String>) -> Element {
    let mut element = el(qname);
    element.text = text.into();
    element
}

/// Builder methods on the DOM element.
pub(crate) trait Build: Sized {
    fn attr(self, key: &str, value: impl Into<String>) -> Self;
    fn child(self, child: Element) -> Self;
    fn children(self, children: impl IntoIterator<Item = Element>) -> Self;
}

impl Build for Element {
    fn attr(mut self, key: &str, value: impl Into<String>) -> Self {
        self.attrs.push((key.to_string(), value.into()));
        self
    }
    fn child(mut self, child: Element) -> Self {
        self.children.push(child);
        self
    }
    fn children(mut self, children: impl IntoIterator<Item = Element>) -> Self {
        self.children.extend(children);
        self
    }
}

// ---------------------------------------------------------------------------
// Row access with errors instead of panics.

pub(crate) fn list(node: &Brace) -> Result<&[Brace]> {
    node.as_list()
        .ok_or_else(|| anyhow!("expected a list, got {}", short(node)))
}

pub(crate) fn atom(node: &Brace) -> Result<&str> {
    node.as_atom()
        .ok_or_else(|| anyhow!("expected a value, got {}", short(node)))
}

pub(crate) fn string(node: &Brace) -> Result<&str> {
    node.as_str()
        .ok_or_else(|| anyhow!("expected a string, got {}", short(node)))
}

pub(crate) fn number(node: &Brace) -> Result<i64> {
    let text = atom(node)?;
    text.parse()
        .map_err(|_| anyhow!("expected a number, got {text}"))
}

pub(crate) fn item(items: &[Brace], index: usize) -> Result<&Brace> {
    items
        .get(index)
        .ok_or_else(|| anyhow!("list too short: no member {index} of {}", items.len()))
}

pub(crate) fn is_nil(uuid: &str) -> bool {
    uuid == NIL_UUID
}

/// A short printable excerpt of a node, for errors.
pub(crate) fn short(node: &Brace) -> String {
    let text = super::brace::serialize(node).replace("\r\n", "");
    if text.chars().count() > 80 {
        format!("{}...", text.chars().take(80).collect::<String>())
    } else {
        text
    }
}

/// Stored text -> XML text: the rows keep CRLF, the XML writes LF.
pub(crate) fn xml_text(text: &str) -> String {
    if text.contains('\r') {
        text.replace("\r\n", "\n")
    } else {
        text.to_string()
    }
}

// ---------------------------------------------------------------------------
// The writer.

/// Namespaces the root element declares, in the order the platform writes
/// them; 2.21 adds the palette.
fn root_namespaces(version: &str) -> &'static str {
    if version == "2.20" {
        r#"xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:app="http://v8.1c.ru/8.2/managed-application/core" xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" xmlns:cmi="http://v8.1c.ru/8.2/managed-application/cmi" xmlns:ent="http://v8.1c.ru/8.1/data/enterprise" xmlns:lf="http://v8.1c.ru/8.2/managed-application/logform" xmlns:style="http://v8.1c.ru/8.1/data/ui/style" xmlns:sys="http://v8.1c.ru/8.1/data/ui/fonts/system" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:v8ui="http://v8.1c.ru/8.1/data/ui" xmlns:web="http://v8.1c.ru/8.1/data/ui/colors/web" xmlns:win="http://v8.1c.ru/8.1/data/ui/colors/windows" xmlns:xen="http://v8.1c.ru/8.3/xcf/enums" xmlns:xpr="http://v8.1c.ru/8.3/xcf/predef" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance""#
    } else {
        r#"xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:app="http://v8.1c.ru/8.2/managed-application/core" xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" xmlns:cmi="http://v8.1c.ru/8.2/managed-application/cmi" xmlns:ent="http://v8.1c.ru/8.1/data/enterprise" xmlns:lf="http://v8.1c.ru/8.2/managed-application/logform" xmlns:pal="http://v8.1c.ru/8.1/data/ui/colors/palette" xmlns:style="http://v8.1c.ru/8.1/data/ui/style" xmlns:sys="http://v8.1c.ru/8.1/data/ui/fonts/system" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:v8ui="http://v8.1c.ru/8.1/data/ui" xmlns:web="http://v8.1c.ru/8.1/data/ui/colors/web" xmlns:win="http://v8.1c.ru/8.1/data/ui/colors/windows" xmlns:xen="http://v8.1c.ru/8.3/xcf/enums" xmlns:xpr="http://v8.1c.ru/8.3/xcf/predef" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance""#
    }
}

const ROOT_PREFIXES: &[&str] = &[
    "app", "cfg", "cmi", "ent", "lf", "pal", "style", "sys", "v8", "v8ui", "web", "win", "xen",
    "xpr", "xr", "xs", "xsi",
];

/// The namespace a type value's prefix stands for when the root does not
/// declare it: the platform declares it on the element itself.
fn value_namespace(prefix: &str, local: &str) -> Option<&'static str> {
    Some(match prefix {
        "mxl" => "http://v8.1c.ru/8.2/data/spreadsheet",
        "dcsset" => "http://v8.1c.ru/8.1/data-composition-system/settings",
        "dcscor" => "http://v8.1c.ru/8.1/data-composition-system/core",
        "dcssch" => "http://v8.1c.ru/8.1/data-composition-system/schema",
        "fd" => "http://v8.1c.ru/8.2/data/formatted-document",
        "pdfdoc" => "http://v8.1c.ru/8.3/data/pdf",
        "pl" => "http://v8.1c.ru/8.3/data/planner",
        // Generated prefixes (`d<depth>p1`) name the namespace of the type.
        _ if prefix.starts_with('d') && prefix.ends_with("p1") => match local {
            "Chart" | "GanttChart" => "http://v8.1c.ru/8.2/data/chart",
            "TextDocument" => "http://v8.1c.ru/8.1/data/txtedt",
            "GeographicalSchema" => "http://v8.1c.ru/8.2/data/geo",
            "FlowchartContextType" => "http://v8.1c.ru/8.2/data/graphscheme",
            "Filter" => "http://v8.1c.ru/8.2/misc",
            "DataAnalysisTimeIntervalUnitType" => "http://v8.1c.ru/8.2/data/data-analysis",
            "ConditionalAppearance" => "http://v8.1c.ru/8.3/data/entext",
            _ => "http://v8.1c.ru/8.1/data/enterprise/current-config",
        },
        _ => return None,
    })
}

/// The whole file: BOM, declaration, root element, the object, no newline
/// after the root's end tag.
pub fn write_document(object: &Element, version: &str) -> String {
    let mut out = String::with_capacity(16 * 1024);
    out.push('\u{feff}');
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<MetaDataObject ");
    out.push_str(root_namespaces(version));
    out.push_str(" version=\"");
    out.push_str(version);
    out.push_str("\">\r\n");
    // Native Interface headers preserve a CRLF represented by a stored
    // CR-CR-LF; their source reader/compiler keeps that distinction.
    let raw_text_crlf = object.name == ibcmd_schema::interface::InterfaceLayout::KIND;
    write_element(&mut out, object, 1, raw_text_crlf);
    out.push_str("</MetaDataObject>");
    out
}

fn push_qname(out: &mut String, element: &Element) {
    if !element.prefix.is_empty() {
        out.push_str(&element.prefix);
        out.push(':');
    }
    out.push_str(&element.name);
}

fn write_element(out: &mut String, element: &Element, depth: usize, raw_text_crlf: bool) {
    for _ in 0..depth {
        out.push('\t');
    }
    out.push('<');
    push_qname(out, element);
    for (key, value) in &element.attrs {
        out.push(' ');
        match key.as_str() {
            "type" | "nil" => out.push_str("xsi:"),
            _ => {}
        }
        out.push_str(key);
        out.push_str("=\"");
        escape(out, value, true);
        out.push('"');
    }
    for (prefix, uri) in &element.namespaces {
        out.push_str(" xmlns");
        if !prefix.is_empty() {
            out.push(':');
            out.push_str(prefix);
        }
        out.push_str("=\"");
        escape(out, uri, true);
        out.push('"');
    }
    let leaf = element.children.is_empty();
    // A decoded type value whose prefix the root does not declare
    // (`mxl:...`, `d0p1:Chart`) gets its own declaration; a generated prefix
    // is the element's depth.
    let mut text: &str = &element.text;
    let rewritten;
    if leaf
        && element.namespaces.is_empty()
        && element.prefix == "v8"
        && matches!(element.name.as_str(), "Type" | "TypeSet")
        && let Some((prefix, local)) = text.split_once(':')
        && !ROOT_PREFIXES.contains(&prefix)
        && let Some(uri) = value_namespace(prefix, local)
    {
        let prefix = if prefix.starts_with('d') && prefix.ends_with("p1") {
            format!("d{}p1", depth + 1)
        } else {
            prefix.to_string()
        };
        out.push_str(" xmlns:");
        out.push_str(&prefix);
        out.push_str("=\"");
        out.push_str(uri);
        out.push('"');
        rewritten = format!("{prefix}:{local}");
        text = &rewritten;
    }
    if leaf {
        if text.is_empty() {
            out.push_str("/>\r\n");
        } else {
            out.push('>');
            if raw_text_crlf {
                for part in text.split_inclusive("\r\n") {
                    if let Some(text) = part.strip_suffix("\r\n") {
                        escape(out, text, false);
                        out.push_str("\r\n");
                    } else {
                        escape(out, part, false);
                    }
                }
            } else {
                escape(out, text, false);
            }
            out.push_str("</");
            push_qname(out, element);
            out.push_str(">\r\n");
        }
        return;
    }
    out.push_str(">\r\n");
    for child in &element.children {
        write_element(out, child, depth + 1, raw_text_crlf);
    }
    for _ in 0..depth {
        out.push('\t');
    }
    out.push_str("</");
    push_qname(out, element);
    out.push_str(">\r\n");
}

/// `&`, `<`, `>` everywhere; `"` in attribute values.
fn escape(out: &mut String, text: &str, attribute: bool) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            '\r' => out.push_str("&#xD;"),
            _ => out.push(ch),
        }
    }
}

/// A parsed file's object element written back: the writer's own check.
pub fn rewrite_file(bytes: &[u8]) -> Result<String> {
    let doc = super::xml::MetadataXml::parse(bytes)?;
    let version = doc.version().unwrap_or("2.20").to_string();
    Ok(write_document(doc.object()?, &version))
}

/// The version a tree's files are written in, from its `Configuration.xml`.
pub fn tree_version(root: &Path) -> Option<String> {
    let bytes = fs::read(root.join("Configuration.xml")).ok()?;
    let doc = super::xml::MetadataXml::parse(&bytes).ok()?;
    doc.version().map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::super::brace::{Brace, parse_row};
    use super::super::objects::parts::compatibility;
    use super::super::{DescriptorContext, compile_descriptor};
    use super::values::{Owner, data_path_text};
    use super::*;
    use ibcmd_restructure::brace_list;

    #[test]
    fn closed_name_index_uses_captured_types_and_never_reopens_paths() {
        use std::{path::PathBuf, sync::Arc};

        struct TestTree(PathBuf);
        impl Drop for TestTree {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        let tree = TestTree(
            std::env::temp_dir().join(format!("ibcmd-closed-name-index-{}", uuid::Uuid::new_v4())),
        );
        let string_id = "451f7b5a-dd97-5bf1-acb6-5cf2b7baa7d2";
        let number_id = "8b386d34-d09b-463a-89f7-d167d01e06be";
        let defined = |name: &str, id: &str, value_id: &str, object_id: &str, ty: &str| {
            format!(
                r#"<MetaDataObject xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="2.20"><DefinedType uuid="{object_id}"><InternalInfo><xr:GeneratedType name="DefinedType.{name}" category="DefinedType"><xr:TypeId>{id}</xr:TypeId><xr:ValueId>{value_id}</xr:ValueId></xr:GeneratedType></InternalInfo><Properties><Name>{name}</Name><Type><v8:Type>{ty}</v8:Type></Type></Properties></DefinedType></MetaDataObject>"#
            )
        };
        let string = defined(
            "Text",
            string_id,
            "552ac0e6-68ef-55e0-b28e-b8843672ae6d",
            "887e8d77-f363-5688-9fa1-d8338d900323",
            "xs:string",
        );
        let number = defined(
            "Number",
            number_id,
            "cb706c74-85c8-4d38-a23c-76dc360022e8",
            "1bc10a8c-f5b1-487c-92a5-b4c2f6b5601c",
            "xs:decimal",
        );
        let catalog_id = "b21704f3-6453-4e2f-a5ce-961efab26764";
        let item_id = "7702bc18-0fab-4bc6-a0ea-a88854186f39";
        let catalog = format!(
            r#"<MetaDataObject><Catalog uuid="{catalog_id}"><Properties><Name>Items</Name></Properties></Catalog></MetaDataObject>"#
        );
        let text_path = tree.0.join("DefinedTypes/Text.xml");
        let number_path = tree.0.join("DefinedTypes/Number.xml");
        let catalog_path = tree.0.join("Catalogs/Items.xml");
        let files = [
            (text_path.clone(), Arc::new(string.into_bytes())),
            (number_path, Arc::new(number.into_bytes())),
            (catalog_path.clone(), Arc::new(catalog.into_bytes())),
        ];
        let context = DescriptorContext::with_closed_files(
            &tree.0,
            "2.20",
            &files,
            super::super::root::ConfigurationShape::V68,
        )
        .unwrap();

        // A conflicting live file and an uncaptured predefined sidecar must
        // not alter what a closed descriptor reconstruction knows.
        fs::create_dir_all(text_path.parent().unwrap()).unwrap();
        fs::write(&text_path, b"<not-the-captured-descriptor/>").unwrap();
        let sidecar = catalog_path.with_extension("").join("Ext/Predefined.xml");
        fs::create_dir_all(sidecar.parent().unwrap()).unwrap();
        fs::write(
            &sidecar,
            format!(r#"<PredefinedData><Item id="{item_id}"><Name>FromDisk</Name></Item></PredefinedData>"#),
        )
        .unwrap();

        let names = NameIndex::from_closed_config_index(&context.index);
        assert!(
            names.type_has_string(string_id),
            "captured string type lost"
        );
        assert!(!names.type_has_string(number_id));
        assert_eq!(names.type_name(string_id), Some("DefinedType.Text"));
        assert_eq!(names.name(catalog_id), Some("Catalog.Items"));
        assert_eq!(
            names.type_definition("DefinedType.Text").unwrap()[0].text,
            "xs:string"
        );
        assert_eq!(names.predefined(item_id), None, "uncaptured sidecar leaked");
        assert_eq!(
            NameIndex::from_config_index(&context.index).predefined(item_id),
            Some("FromDisk"),
            "the legacy tree-based constructor still reads its sidecars"
        );
    }

    #[test]
    fn child_projection_ignores_only_the_separate_header_patch() {
        let read = |text: &str| {
            super::super::xml::MetadataXml::parse(text.as_bytes())
                .unwrap()
                .object()
                .unwrap()
                .clone()
        };
        let source = concat!(
            "<MetaDataObject><Catalog><ChildObjects><TabularSection uuid=\"section\">",
            "<Properties><Name>Lines</Name><LineNumberLength>5</LineNumberLength></Properties>",
            "<ChildObjects><Attribute uuid=\"field\"><Properties><Name>Field</Name>",
            "<Synonym/><Comment>old</Comment><Type><Length>20</Length></Type>",
            "<Indexing>DontIndex</Indexing></Properties></Attribute></ChildObjects>",
            "</TabularSection></ChildObjects></Catalog></MetaDataObject>"
        );
        let base = read(source);
        let headers = source
            .replace("<Name>Field</Name>", "<Name>Renamed</Name>")
            .replace("<Comment>old</Comment>", "<Comment>new</Comment>")
            .replace("<Synonym/>", "<Synonym><item>title</item></Synonym>");
        assert!(same_child_properties(&base, &read(&headers)));
        for (from, to) in [
            ("<Length>20</Length>", "<Length>40</Length>"),
            (
                "<Indexing>DontIndex</Indexing>",
                "<Indexing>Index</Indexing>",
            ),
            (
                "<LineNumberLength>5</LineNumberLength>",
                "<LineNumberLength>9</LineNumberLength>",
            ),
            ("uuid=\"field\"", "uuid=\"other\""),
        ] {
            assert!(
                !same_child_properties(&base, &read(&source.replace(from, to))),
                "{from}"
            );
        }
        let empty = read("<MetaDataObject><Catalog><ChildObjects/></Catalog></MetaDataObject>");
        let absent = read("<MetaDataObject><Catalog/></MetaDataObject>");
        assert!(same_child_properties(&empty, &absent));
        assert!(!same_child_properties(&base, &absent));
    }

    /// Lines as the platform writes them: tabs, CRLF, no final newline.
    fn native(version: &str, lines: &[&str]) -> String {
        let mut text = format!(
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<MetaDataObject {} version=\"{version}\">\r\n",
            root_namespaces(version)
        );
        for line in lines {
            text.push_str(line);
            text.push_str("\r\n");
        }
        text.push_str("</MetaDataObject>");
        text
    }

    #[test]
    fn the_writer_self_closes_escapes_and_declares_type_namespaces() {
        let object = el("Enum")
            .attr("uuid", "u")
            .child(
                el("Properties")
                    .child(leaf("Comment", "a < b & \"c\""))
                    .child(el("Explanation")),
            )
            .child(
                el("Type")
                    .child(leaf("v8:Type", "mxl:SpreadsheetDocument"))
                    .child(leaf("v8:Type", "d0p1:Chart")),
            )
            .child(el("MinValue").attr("nil", "true"));
        let written = write_document(&object, "2.20");
        let expected = native(
            "2.20",
            &[
                "\t<Enum uuid=\"u\">",
                "\t\t<Properties>",
                "\t\t\t<Comment>a &lt; b &amp; \"c\"</Comment>",
                "\t\t\t<Explanation/>",
                "\t\t</Properties>",
                "\t\t<Type>",
                "\t\t\t<v8:Type xmlns:mxl=\"http://v8.1c.ru/8.2/data/spreadsheet\">mxl:SpreadsheetDocument</v8:Type>",
                "\t\t\t<v8:Type xmlns:d4p1=\"http://v8.1c.ru/8.2/data/chart\">d4p1:Chart</v8:Type>",
                "\t\t</Type>",
                "\t\t<MinValue xsi:nil=\"true\"/>",
                "\t</Enum>",
            ],
        );
        assert_eq!(written, expected);
        // A parsed file writes back unchanged, 2.21 root included.
        let file = native(
            "2.21",
            &["\t<Enum uuid=\"u\">", "\t\t<Properties/>", "\t</Enum>"],
        );
        assert_eq!(rewrite_file(file.as_bytes()).unwrap(), file);
    }

    #[test]
    fn a_data_path_outside_its_owner_is_written_raw() {
        let mut names = NameIndex::default();
        names
            .names
            .insert("a".repeat(36), "Catalog.X.Attribute.A".to_string());
        names
            .names
            .insert("b".repeat(36), "Document.Y.Attribute.B".to_string());
        let owner = Owner {
            kind: "Catalog",
            full_name: "Catalog.X",
        };
        let segment = |uuid: String| brace_list![Brace::num(0), Brace::atom(uuid)];
        let inside = data_path_text(&[segment("a".repeat(36))], owner, &names).unwrap();
        assert_eq!(inside, "Catalog.X.Attribute.A");
        let outside = data_path_text(&[segment("b".repeat(36))], owner, &names).unwrap();
        assert_eq!(outside, format!("0:{}", "b".repeat(36)));
        let standard = data_path_text(&[brace_list![Brace::num(-5)]], owner, &names).unwrap();
        assert_eq!(standard, "Catalog.X.StandardAttribute.Owner");
        let foreign = data_path_text(&[brace_list![Brace::num(-99)]], owner, &names).unwrap();
        assert_eq!(foreign, "-99");
    }

    /// An enum goes XML -> row -> XML and comes back byte for byte.
    #[test]
    fn an_enum_round_trips_through_its_row() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-export-enum-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        fs::create_dir_all(root.join("Enums")).unwrap();
        fs::write(
            root.join("Configuration.xml"),
            native(
                "2.20",
                &[
                    "\t<Configuration uuid=\"11111111-1111-1111-1111-111111111111\">",
                    "\t\t<Properties>",
                    "\t\t\t<Name>C</Name>",
                    "\t\t\t<CompatibilityMode>Version8_3_27</CompatibilityMode>",
                    "\t\t</Properties>",
                    "\t</Configuration>",
                ],
            ),
        )
        .unwrap();
        let xml = native(
            "2.20",
            &[
                "\t<Enum uuid=\"0d2189f1-306c-4236-836a-1a4bfc0cff13\">",
                "\t\t<InternalInfo>",
                "\t\t\t<xr:GeneratedType name=\"EnumRef.E\" category=\"Ref\">",
                "\t\t\t\t<xr:TypeId>e4253022-3bfb-430b-bd60-e507622d28c9</xr:TypeId>",
                "\t\t\t\t<xr:ValueId>2b90a755-c5f0-4075-b543-5eaf9c0f9b54</xr:ValueId>",
                "\t\t\t</xr:GeneratedType>",
                "\t\t\t<xr:GeneratedType name=\"EnumManager.E\" category=\"Manager\">",
                "\t\t\t\t<xr:TypeId>6a120ac5-26bf-4c49-b7e5-37917a0c787e</xr:TypeId>",
                "\t\t\t\t<xr:ValueId>e8eb2b7a-fbde-45c9-9e8a-1a2a0a0832bf</xr:ValueId>",
                "\t\t\t</xr:GeneratedType>",
                "\t\t\t<xr:GeneratedType name=\"EnumList.E\" category=\"List\">",
                "\t\t\t\t<xr:TypeId>3a7ddce0-9165-4ff2-ab59-f91506e04201</xr:TypeId>",
                "\t\t\t\t<xr:ValueId>6d76ebe3-a08e-4c5e-ad5d-c9f739008a98</xr:ValueId>",
                "\t\t\t</xr:GeneratedType>",
                "\t\t</InternalInfo>",
                "\t\t<Properties>",
                "\t\t\t<Name>E</Name>",
                "\t\t\t<Synonym>",
                "\t\t\t\t<v8:item>",
                "\t\t\t\t\t<v8:lang>ru</v8:lang>",
                "\t\t\t\t\t<v8:content>Две\nстроки &amp; знак</v8:content>",
                "\t\t\t\t</v8:item>",
                "\t\t\t</Synonym>",
                "\t\t\t<Comment/>",
                "\t\t\t<UseStandardCommands>false</UseStandardCommands>",
                "\t\t\t<Characteristics/>",
                "\t\t\t<QuickChoice>true</QuickChoice>",
                "\t\t\t<ChoiceMode>BothWays</ChoiceMode>",
                "\t\t\t<DefaultListForm/>",
                "\t\t\t<DefaultChoiceForm/>",
                "\t\t\t<AuxiliaryListForm/>",
                "\t\t\t<AuxiliaryChoiceForm/>",
                "\t\t\t<ListPresentation/>",
                "\t\t\t<ExtendedListPresentation/>",
                "\t\t\t<Explanation/>",
                "\t\t\t<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>",
                "\t\t</Properties>",
                "\t\t<ChildObjects>",
                "\t\t\t<EnumValue uuid=\"a03d3535-090a-46f5-a411-3567c8c12bc1\">",
                "\t\t\t\t<Properties>",
                "\t\t\t\t\t<Name>V</Name>",
                "\t\t\t\t\t<Synonym/>",
                "\t\t\t\t\t<Comment>Одна</Comment>",
                "\t\t\t\t</Properties>",
                "\t\t\t</EnumValue>",
                "\t\t</ChildObjects>",
                "\t</Enum>",
            ],
        );
        let path = root.join("Enums").join("E.xml");
        fs::write(&path, &xml).unwrap();
        let descriptor_context = DescriptorContext::new(&root, "2.20").unwrap();
        let row = compile_descriptor("Enum", &path, xml.as_bytes(), &descriptor_context).unwrap();
        let context = ExportContext {
            names: NameIndex::from_config_index(&descriptor_context.index),
            version: "2.20".to_string(),
            compat: compatibility(&descriptor_context),
        };
        assert_eq!(export_descriptor("Enum", &row, &context).unwrap(), xml);
        // The names a row gives match the tree's.
        let names = object_names("Enum", &parse_row(&row).unwrap()).unwrap();
        assert_eq!(names.full_name, "Enum.E");
        assert_eq!(
            names.children,
            vec![(
                "Enum.E.EnumValue.V".to_string(),
                "a03d3535-090a-46f5-a411-3567c8c12bc1".to_string()
            )]
        );
        assert_eq!(names.types.len(), 3);
        assert_eq!(names.types[2].name, "EnumList.E");
    }
}
