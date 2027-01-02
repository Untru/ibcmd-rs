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

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use anyhow::{Result, anyhow, bail};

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
    /// Child names shadowed by another name in the UUID index.
    /// A copied enum can retain the original's child IDs.
    child_aliases: HashMap<String, Vec<String>>,
    /// Generated types: type id -> name (`CatalogRef.X`, `DefinedType.Y`).
    types: HashMap<String, String>,
    /// Explicit foreign TypeSet overrides (e.g., `AnyIBRef` -> `cfg:AnyRef`)
    /// that take precedence over built-in type spelling without shadowing
    /// other built-in namespace-qualified types.
    type_overrides: HashMap<String, String>,
    /// Generated types of a defined type whose members include a string
    /// (`{"S",...}`): an attribute typed by such a set writes an empty string
    /// fill value as `xs:string`, not `xsi:nil`.
    string_types: HashSet<String>,
    /// Predefined items of catalogs and charts: item uuid -> (owner full
    /// name, item name). A copied object keeps its items' ids, so one id can
    /// name items of several owners.
    predefined: HashMap<String, Vec<(String, String)>>,
    type_definitions: HashMap<String, TypeDefinition>,
    /// Extension exports keep unresolved object/form UUIDs as raw UUID text
    /// rather than failing when a referenced base object is absent from the
    /// extension.
    raw_unresolved_refs: bool,
    /// Sections whose original adopted header leaves line-number precision inherited.
    inherited_tabular_line_lengths: HashSet<String>,
    /// Extended configuration design-time reference owners (`type_id` or
    /// `object_uuid` -> `Catalog.X`, `Enum.Y`, etc.) used by `xr:DesignTimeRef`
    /// without altering `<v8:TypeId>` spelling in `<Type>` descriptions.
    base_design_time_owners: HashMap<String, String>,
    /// Extended configuration enum ref type id -> `Enum.<Name>` for extension
    /// design-time value resolution.
    base_enum_types: HashMap<String, String>,
    /// Extended configuration enum value uuid -> `(owner, Enum.<Name>.EnumValue.<Value>)`.
    base_enum_values: HashMap<String, Vec<(String, String)>>,
    /// Any object or type UUID known to the extended configuration, used to
    /// refuse cross-owner base enum values instead of printing raw pairs.
    base_known_ids: HashSet<String>,
    /// Declarations without a resolved name, including hidden inline fields.
    unnamed_objects: HashSet<String>,
    /// Stored descriptors and inline children excluded by verified ownership.
    detached_objects: HashSet<String>,
    /// Only type IDs read from those descriptors can prove a type absent.
    detached_types: HashSet<String>,
    /// Command identities supplied by the decoded owner schema.
    command_ids: HashSet<String>,
    /// Present only for a full main-configuration export.
    absent_targets: Option<std::sync::Arc<AbsentTargets>>,
}

#[derive(Debug)]
struct AbsentTargets {
    /// Stored filenames, including unreadable rows.
    inventory: HashSet<String>,
    pass: NamePass,
}

/// Evidence collected while decoding the full configuration's declared rows.
#[derive(Debug)]
pub enum NamePass {
    /// Each row supplied its own identity and generated types. The set
    /// contains owners whose lists were read in full or proven empty.
    Complete(HashSet<String>),
    Incomplete {
        first_kind: &'static str,
        first_uuid: String,
        count: usize,
    },
}

#[derive(Debug, Clone)]
enum TypeDefinition {
    Xml(Element),
    Pattern(Brace),
}

impl NameIndex {
    /// Closed publication cannot choose an arbitrary UUID for a logical
    /// name that is shared by differently owned descriptors or children.
    pub fn validate_unique_logical_names(&self) -> Result<()> {
        let mut seen = HashMap::new();
        seen.try_reserve(self.names.len())?;
        for (id, name) in &self.names {
            anyhow::ensure!(
                seen.insert(name.to_lowercase(), id).is_none(),
                "ambiguous logical metadata name {name}"
            );
        }
        Ok(())
    }
    /// Only use names and type identities held by this inventory. Descriptor
    /// verification must not open host files outside the supplied graph.
    pub(super) fn from_bindings(index: &ConfigIndex) -> Self {
        let mut result = Self {
            names: HashMap::with_capacity(index.objects.len() + index.children.len()),
            types: HashMap::with_capacity(index.generated_types.len()),
            type_definitions: index
                .type_definitions
                .iter()
                .map(|(name, definition)| (name.clone(), TypeDefinition::Xml(definition.clone())))
                .collect(),
            ..Self::default()
        };
        for (full_name, entry) in &index.objects {
            result.names.insert(entry.uuid.clone(), full_name.clone());
        }
        for (full_name, uuid) in &index.children {
            result.add_named_child(full_name, uuid);
        }
        for generated in index.generated_types.values() {
            result
                .types
                .insert(generated.type_id.clone(), generated.name.clone());
        }
        result
    }

    /// The reverse of the load direction's index, plus the predefined items
    /// of every `Ext/Predefined.xml` of the tree.
    pub fn from_config_index(index: &ConfigIndex) -> Self {
        // A defined type over a string is answered by its own XML: an
        // attribute typed by it writes an empty string fill value as
        // `xs:string`, and the name index has to know which types those are.
        let mut string_types = HashSet::new();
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
                    string_types.insert(generated.type_id.to_ascii_lowercase());
                }
            }
        }
        let mut predefined = HashMap::<String, Vec<(String, String)>>::new();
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
                    predefined
                        .entry(uuid)
                        .or_default()
                        .push((entry.full_name.clone(), name));
                }
            }
        }
        Self {
            string_types,
            predefined,
            ..Self::from_bindings(index)
        }
    }

    /// Enables raw-UUID fallback for unresolved object/form references (used
    /// when exporting a configuration extension whose references point into the
    /// extended configuration).
    pub fn set_raw_unresolved_refs(&mut self, allow: bool) {
        self.raw_unresolved_refs = allow;
    }

    pub fn raw_unresolved_refs(&self) -> bool {
        self.raw_unresolved_refs
    }

    /// Take ownership of the full export's lowercase filename inventory.
    /// Missing owners can hide both child identities and generated types.
    pub fn set_absent_targets(&mut self, inventory: HashSet<String>, pass: NamePass) {
        self.absent_targets = Some(std::sync::Arc::new(AbsentTargets { inventory, pass }));
    }

    /// A positive observation is useful even when the inventory is partial.
    pub fn note_object(&mut self, uuid: &str) {
        if !self.has_name(uuid) {
            self.unnamed_objects.insert(uuid.to_ascii_lowercase());
        }
    }

    /// A merged ConfigSave roster can disprove membership of a specific
    /// stored descriptor without proving anything about other missing IDs.
    pub fn note_detached_object(&mut self, uuid: &str) {
        self.detached_objects.insert(uuid.to_ascii_lowercase());
    }

    /// Record declarations only, never the targets of outgoing references.
    /// The caller has checked the live name pass and the detached row identity.
    pub fn note_detached_members(&mut self, names: &ObjectNames) {
        for (_, id) in &names.children {
            self.note_detached_object(id);
        }
        for ty in &names.types {
            self.detached_types.insert(ty.type_id.to_ascii_lowercase());
        }
    }

    /// A declared or stored object, or a child read from its owner. Unlike
    /// absence, this does not require a complete pass over all descriptors.
    pub fn known_object(&self, uuid: &str) -> bool {
        !is_nil(uuid) && self.contains_object(&uuid.to_ascii_lowercase())
    }

    fn contains_object(&self, id: &str) -> bool {
        self.has_name(id)
            || self.unnamed_objects.contains(id)
            || self
                .absent_targets
                .as_ref()
                .is_some_and(|targets| targets.inventory.contains(id))
    }

    pub fn name_pass_diagnostic(&self) -> String {
        if let Some(NamePass::Incomplete {
            first_kind,
            first_uuid,
            count,
        }) = self.absent_targets.as_ref().map(|targets| &targets.pass)
        {
            let rows = if *count == 1 { "row" } else { "rows" };
            return format!(
                " (incomplete name pass, failed to decode {count} declared {rows}, first {first_kind} {first_uuid})"
            );
        }
        String::new()
    }

    pub(super) fn full_reference_export(&self) -> bool {
        self.absent_targets.is_some()
    }

    /// Outside a full inventory only explicitly detached descriptors
    /// have evidence of absence. A live identity always takes precedence.
    pub fn absent_object(&self, uuid: &str) -> Option<bool> {
        let id = uuid.to_ascii_lowercase();
        let proven = match &self.absent_targets {
            Some(targets) => matches!(targets.pass, NamePass::Complete(_)),
            None if self.detached_objects.contains(&id) => true,
            None => return None,
        };
        Some(proven && self.unclaimed_id(&id))
    }

    fn unclaimed_id(&self, id: &str) -> bool {
        super::types::is_uuid(id)
            && !is_nil(id)
            && !self.contains_object(id)
            && !self.known_reference_id(id)
    }

    pub fn absent_type(&self, type_id: &str) -> bool {
        if self.absent_targets.is_some() {
            return self.absent_object(type_id) == Some(true);
        }
        let id = type_id.to_ascii_lowercase();
        self.detached_types.contains(&id) && self.unclaimed_id(&id)
    }

    pub(crate) fn absent_value(&self, owner: &str) -> bool {
        matches!(
            self.absent_targets.as_ref().map(|targets| &targets.pass),
            Some(NamePass::Complete(owners)) if owners.contains(owner)
        )
    }

    pub(crate) fn value_diagnostic(&self, owner: &str) -> String {
        if let Some(NamePass::Complete(owners)) =
            self.absent_targets.as_ref().map(|targets| &targets.pass)
            && !owners.contains(owner)
        {
            return " (owner's value list is missing or was not read in full)".into();
        }
        self.name_pass_diagnostic()
    }

    fn known_reference_id(&self, id: &str) -> bool {
        self.has_type(id)
            || self.type_overrides.contains_key(id)
            || self.string_types.contains(id)
            || self.predefined.contains_key(id)
            || self.base_known_ids.contains(id)
            || self.base_design_time_owners.contains_key(id)
            || self.base_enum_types.contains_key(id)
            || self.base_enum_values.contains_key(id)
    }

    #[doc(hidden)]
    pub fn insert_inherited_tabular_line_length(&mut self, uuid: &str) {
        self.inherited_tabular_line_lengths
            .insert(uuid.to_ascii_lowercase());
    }

    pub(crate) fn inherits_tabular_line_length(&self, uuid: &str) -> bool {
        !self.inherited_tabular_line_lengths.is_empty()
            && self
                .inherited_tabular_line_lengths
                .contains(&uuid.to_ascii_lowercase())
    }

    /// Registers an extended-configuration design-time reference owner
    /// (`Catalog.X`, `Enum.Y`, ...) by its generated ref type id or object uuid.
    pub fn insert_base_design_time_owner(&mut self, uuid: &str, owner: &str) {
        self.base_design_time_owners
            .entry(uuid.to_ascii_lowercase())
            .or_insert_with(|| owner.to_owned());
    }

    pub(crate) fn base_design_time_owner(&self, uuid: &str) -> Option<&str> {
        self.base_design_time_owners.get(uuid).map(String::as_str)
    }

    /// Registers an extended-configuration enum ref type id (`Enum.<Name>`).
    pub fn insert_base_enum_owner(&mut self, type_id: &str, owner: &str) {
        self.base_enum_types
            .insert(type_id.to_ascii_lowercase(), owner.to_owned());
    }

    /// Registers an extended-configuration enum value under its owner.
    pub fn insert_base_enum_value(&mut self, value_uuid: &str, owner: &str, full_name: &str) {
        self.base_enum_values
            .entry(value_uuid.to_ascii_lowercase())
            .or_default()
            .push((owner.to_owned(), full_name.to_owned()));
    }

    /// Records any UUID known to the extended configuration's object or type
    /// indexes so cross-owner enum value mismatches fail closed.
    pub fn insert_base_known_id(&mut self, uuid: &str) {
        self.base_known_ids.insert(uuid.to_ascii_lowercase());
    }

    /// Resolves a base-configuration enum value for an extension design-time
    /// reference, failing closed if the value UUID is known to the extended
    /// configuration under a different owner or kind.
    pub(crate) fn resolve_base_enum_value(
        &self,
        type_id: &str,
        owner: &str,
        value_uuid: &str,
    ) -> Result<Option<String>> {
        let value_key = value_uuid.to_ascii_lowercase();
        if self
            .base_enum_types
            .get(&type_id.to_ascii_lowercase())
            .is_some_and(|base_owner| base_owner == owner)
            && !self.names.contains_key(&value_key)
            && !self.types.contains_key(&value_key)
            && let Some(entries) = self.base_enum_values.get(&value_key)
        {
            let matching = entries
                .iter()
                .filter(|(candidate_owner, _)| candidate_owner == owner)
                .map(|(_, full)| full.as_str())
                .collect::<Vec<_>>();
            let has_other_owner = entries
                .iter()
                .any(|(candidate_owner, _)| candidate_owner != owner);
            if !has_other_owner
                && let Some(first) = matching.first()
                && matching.iter().all(|candidate| candidate == first)
            {
                return Ok(Some((*first).to_owned()));
            }
        }
        if self.base_known_ids.contains(&value_key) {
            bail!("base configuration value {value_uuid} does not belong to {owner}");
        }
        Ok(None)
    }

    /// Full name of an object or child object.
    pub fn name(&self, uuid: &str) -> Option<&str> {
        self.names.get(uuid).map(String::as_str)
    }

    /// A command's path includes the entire chain of owners. A logical
    /// name may contain dots, so the display path cannot establish the kind.
    pub fn command_name(&self, uuid: &str) -> Option<&str> {
        if self.command_ids.contains(uuid) {
            return self.name(uuid);
        }
        if uuid.bytes().any(|b| b.is_ascii_uppercase()) {
            let key = uuid.to_ascii_lowercase();
            if self.command_ids.contains(&key) {
                return self.name(&key);
            }
        }
        None
    }

    pub(super) fn design_time_value_name(&self, owner: &str, uuid: &str) -> Option<&str> {
        let first = self.name(uuid);
        let Some(aliases) = self.child_aliases.get(uuid) else {
            return first;
        };
        let prefix = format!("{owner}.EnumValue.");
        first
            .into_iter()
            .chain(aliases.iter().map(String::as_str))
            .find(|name| name.starts_with(&prefix))
            .or(first)
    }

    /// Name of a generated type (`CatalogRef.X`) by its type id.
    pub fn type_name(&self, type_id: &str) -> Option<&str> {
        self.types.get(type_id).map(String::as_str)
    }

    /// Registers an explicit full QName override (such as `cfg:AnyRef`) for a
    /// type id, taking precedence over built-in type spelling.
    pub fn insert_type_override(&mut self, type_id: &str, qname: &str) {
        self.type_overrides
            .insert(type_id.to_ascii_lowercase(), qname.to_owned());
    }

    pub(crate) fn type_override(&self, type_id: &str) -> Option<&str> {
        self.type_overrides
            .get(&type_id.to_ascii_lowercase())
            .map(String::as_str)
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
        for (full_name, uuid) in &names.children {
            self.add_named_child(full_name, uuid);
        }
        self.command_ids.extend(names.command_ids.iter().cloned());
        for id in &names.unnamed_children {
            self.note_object(id);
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

    /// Adds one child object of an already named owner (`Catalog.X.Form.F`).
    /// A row whose collection names a child the platform writes as its own
    /// descriptor needs this without a second `ObjectNames`.
    pub fn add_named_child(&mut self, full_name: impl Into<String>, uuid: impl Into<String>) {
        use std::collections::hash_map::Entry;
        let full_name = full_name.into();
        match self.names.entry(uuid.into()) {
            Entry::Vacant(entry) => {
                entry.insert(full_name);
            }
            Entry::Occupied(entry) if entry.get() != &full_name => {
                let aliases = self.child_aliases.entry(entry.key().clone()).or_default();
                if !aliases.contains(&full_name) {
                    aliases.push(full_name);
                }
            }
            Entry::Occupied(_) => {}
        }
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
    /// Child objects inside the row (attributes, tabular sections and their
    /// attributes, commands, enum values...): (full name, uuid).
    pub children: Vec<(String, String)>,
    /// Stored child identities with no public XML name.
    pub unnamed_children: Vec<String>,
    /// The row itself for a common command, or its inline commands.
    pub command_ids: Vec<String>,
    pub types: Vec<GeneratedTypeName>,
    /// Generated types of a defined type whose members include a string
    /// (`{"S",...}`): an attribute typed by such a set writes an empty string
    /// fill value as `xs:string`, not `xsi:nil`.
    pub string_types: Vec<String>,
    /// Declared pattern for a DefinedType or Characteristic generated type.
    pub type_definition: Option<Brace>,
}

impl ObjectNames {
    pub(super) fn command_ids(object: &ibcmd_ir::ir::IrObject) -> Vec<String> {
        use ibcmd_schema::metadata_kind::{COMMAND_KIND, COMMON_COMMAND_KIND};
        std::iter::once(object)
            .chain(&object.children)
            .filter(|item| matches!(item.kind.xml_name(), COMMAND_KIND | COMMON_COMMAND_KIND))
            .filter(|item| !item.name().is_empty())
            .map(|item| item.uuid.clone())
            .collect()
    }

    /// IR name extraction can return a partial set of generated types.
    /// Other readers (configuration, forms and external source members)
    /// either produce no types or require every type during decoding.
    pub fn has_generated_types_for(&self, kind: &str) -> bool {
        if !self
            .types
            .iter()
            .all(|ty| ty.type_id != NIL_UUID && ibcmd_ir::typed_value::is_uuid(&ty.type_id))
        {
            return false;
        }
        let Some(codec) = super::ir_codec::for_kind(kind) else {
            return true;
        };
        // Use the same schema as ModelNames::names.
        let schema = ibcmd_format_schema::ResolvedSchema::resolve_cached(
            codec.object_kind(),
            ibcmd_format_schema::ProfileId::V8_3_27,
        );
        schema
            .produced_types
            .iter()
            .all(|expected| self.types.iter().any(|ty| ty.category == expected.category))
    }
}

/// Names a canonical model contributes to a [`NameIndex`].
pub trait ModelNames {
    fn names(&self) -> Result<ObjectNames>;
}

fn collect_inline_names(
    parent_full_name: &str,
    parent_type_path: &str,
    child: &ibcmd_ir::ir::IrObject,
    children: &mut Vec<(String, String)>,
    types: &mut Vec<GeneratedTypeName>,
) {
    let child_kind = child.kind.xml_name();
    let child_full = format!("{parent_full_name}.{child_kind}.{}", child.name());
    let child_type_path = format!("{parent_type_path}.{}", child.name());
    let schema = ibcmd_format_schema::ResolvedSchema::resolve_cached(
        child.kind,
        ibcmd_format_schema::ProfileId::V8_3_27,
    );
    for produced in schema.produced_types {
        if let Some(gt) = child.generated_type(produced.category) {
            types.push(GeneratedTypeName {
                name: format!("{}.{child_type_path}", produced.designer_type_prefix),
                category: produced.category.to_owned(),
                type_id: gt.type_id.clone(),
                value_id: gt.value_id.clone(),
            });
        }
    }
    for grandchild in &child.children {
        collect_inline_names(&child_full, &child_type_path, grandchild, children, types);
    }
    children.push((child_full, child.uuid.clone()));
}

impl ModelNames for ibcmd_ir::ir::IrObject {
    fn names(&self) -> Result<ObjectNames> {
        let kind = self.kind.xml_name();
        let full_name = format!("{kind}.{}", self.name());
        let mut children = Vec::new();
        let mut types = Vec::new();
        let schema = ibcmd_format_schema::ResolvedSchema::resolve_cached(
            self.kind,
            ibcmd_format_schema::ProfileId::V8_3_27,
        );
        for produced in schema.produced_types {
            if let Some(gt) = self.generated_type(produced.category) {
                types.push(GeneratedTypeName {
                    name: format!("{}.{}", produced.designer_type_prefix, self.name()),
                    category: produced.category.to_owned(),
                    type_id: gt.type_id.clone(),
                    value_id: gt.value_id.clone(),
                });
            }
        }
        for child in &self.children {
            collect_inline_names(&full_name, self.name(), child, &mut children, &mut types);
        }
        if self.kind != ibcmd_format_schema::ObjectKind::Subsystem
            && self.child_names.len() == self.child_uuids.len()
        {
            for (name, uuid) in self.child_names.iter().zip(&self.child_uuids) {
                children.push((format!("{full_name}.{name}"), uuid.clone()));
            }
        }
        // A rev-14 Constant omits ValueKey. Only complete type sets enter the index.
        if self.kind == ibcmd_format_schema::ObjectKind::Constant
            && types.len() != schema.produced_types.len()
        {
            types.clear();
        }

        let mut string_types = Vec::new();
        let mut type_definition = None;
        if self.kind == ibcmd_format_schema::ObjectKind::DefinedType
            && let Some(pattern) = self
                .get(ibcmd_format_schema::defined_type::F_TYPE)
                .and_then(ibcmd_ir::IrValue::as_type_pattern)
        {
            if pattern.as_list().is_some_and(|entries| {
                entries.iter().skip(1).any(|entry| {
                    entry
                        .as_list()
                        .and_then(|fields| fields.first().and_then(Brace::as_str))
                        == Some("S")
                })
            }) {
                string_types.extend(types.iter().map(|g| g.type_id.clone()));
            }
            type_definition = Some(pattern.clone());
        }

        if self.kind == ibcmd_format_schema::ObjectKind::ChartOfCharacteristicTypes {
            type_definition = self
                .get(ibcmd_format_schema::chart_of_characteristic_types::F_TYPE)
                .and_then(ibcmd_ir::IrValue::as_type_pattern)
                .cloned();
        }

        Ok(ObjectNames {
            uuid: self.uuid.clone(),
            full_name,
            children,
            unnamed_children: Vec::new(),
            command_ids: ObjectNames::command_ids(self),
            types,
            string_types,
            type_definition,
        })
    }
}

/// Decodes one stored row into the object's model (its XML element).
pub fn decode_object(kind: &str, row: &Brace, context: &ExportContext) -> Result<Element> {
    if let Some(codec) = super::ir_codec::for_kind(kind) {
        return super::ir_codec::export_element(codec, row, context);
    }
    use ibcmd_format_schema::metadata_kind::MetadataDecoderGroup as Group;
    match ibcmd_format_schema::metadata_kind::decoder_group_for_kind(kind) {
        Some(Group::Objects) => bail!("unregistered descriptor {kind}"),
        Some(Group::Registers) => bail!("missing IR codec for {kind}"),
        Some(Group::Configuration) => super::root::export::decode(row, context),
        Some(Group::Simple) => super::simple::export::decode(kind, row, context),
        Some(Group::Common) => super::common::export::decode(kind, row, context),
        Some(Group::CommonForms) => super::common::forms_export::decode(kind, row, context),
        Some(Group::ExternalDataSourceChild) => {
            super::external_data_source_children::decode_row(kind, row, context)
        }
        None => bail!("not yet: no row decoder for {kind}"),
    }
}

/// Decodes a standalone `Form` or `CommonForm` descriptor row without requiring
/// a full configuration index, verifying the decoded descriptor UUID matches
/// `expected_uuid`.
pub fn export_standalone_form_descriptor(
    kind: &str,
    expected_uuid: &str,
    inflated_row: &[u8],
    version: &str,
    compat: Compat,
) -> Result<Vec<u8>> {
    let tree = super::brace::parse_row(inflated_row)?;
    let (decoded_uuid, _) =
        names::own_header(&tree).ok_or_else(|| anyhow!("{kind} descriptor missing header"))?;
    if !decoded_uuid.eq_ignore_ascii_case(expected_uuid) {
        bail!("{kind} descriptor uuid mismatch: expected {expected_uuid}, got {decoded_uuid}");
    }
    let context = ExportContext {
        names: NameIndex::default(),
        version: version.to_owned(),
        compat,
    };
    let object = super::common::forms_export::decode(kind, &tree, &context)?;
    Ok(write_document(&object, version).into_bytes())
}

/// What one stored row contributes to a name index.
pub fn object_names(kind: &str, row: &Brace) -> Result<ObjectNames> {
    if let Some(codec) = super::ir_codec::for_kind(kind) {
        return super::ir_codec::names(codec, row);
    }
    use ibcmd_format_schema::metadata_kind::MetadataDecoderGroup as Group;
    match ibcmd_format_schema::metadata_kind::decoder_group_for_kind(kind) {
        Some(Group::Objects) => bail!("unregistered descriptor {kind}"),
        Some(Group::Registers) => bail!("missing IR codec for {kind}"),
        Some(Group::Configuration) => super::root::export::names(row),
        Some(Group::Simple) => super::simple::export::names(kind, row),
        Some(Group::Common) => super::common::export::names(kind, row),
        Some(Group::CommonForms) => super::common::forms_export::names(kind, row),
        Some(Group::ExternalDataSourceChild) | None => {
            bail!("not yet: no row decoder for {kind}")
        }
    }
}

/// (kind, uuid) of every object the configuration lists, read from its
/// `Configuration` row (the row `root` names): the rows a name index built
/// from rows reads next.
pub fn configuration_objects(row: &Brace) -> Result<Vec<(String, String)>> {
    super::root::export::top_level_objects(row)
}

/// The same roster through the export-admitted Configuration reader, including
/// six-section historical roots.
pub fn configuration_objects_for_export(row: &Brace) -> Result<Vec<(String, String)>> {
    super::root::export::export_top_level_objects(row)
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

/// Attach the owner after parallel decoding. A recalculation also owns
/// dimensions and produces register-specific types.
pub fn qualify_prepared_names(
    kind: &str,
    mut names: ObjectNames,
    owner: &str,
) -> Result<ObjectNames> {
    if kind == ibcmd_schema::metadata_kind::RECALCULATION_KIND {
        return super::registers::export::qualify_recalculation(names, owner);
    }
    names.full_name = format!("{owner}.{}", names.full_name);
    Ok(names)
}

/// What the row of an owned object (a recalculation, a nested subsystem)
/// contributes to a name index. Its names start with its owner's full name
/// (`owner`, `CalculationRegister.X`), which its own row does not hold: the
/// owner's row lists it by uuid, and the index names the owners first.
/// Owned forms and templates need no arm: their full name is the owner's
/// and their own name, and they carry no child objects or generated types.
pub fn owned_object_names(kind: &str, row: &Brace, owner: &str) -> Result<ObjectNames> {
    match kind {
        ibcmd_schema::metadata_kind::RECALCULATION_KIND => {
            let names = super::ir_codec::names(
                super::ir_codec::IrCodec::Db(ibcmd_format_schema::ObjectKind::Recalculation),
                row,
            )?;
            qualify_prepared_names(kind, names, owner)
        }
        "Cube" | "Table" | "DimensionTable" => {
            super::external_data_source_children::owned_names(kind, row, owner)
        }
        // A nested subsystem names itself like a top-level one; the owner
        // goes in front.
        "Subsystem" => {
            let mut names = super::ir_codec::names(super::ir_codec::IrCodec::Subsystem, row)?;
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
                full_name: format!("{owner}.{kind}.{}", head.1),
                uuid: head.0,
                ..ObjectNames::default()
            })
        }
        other => bail!("not yet: no owned-row names for {other}"),
    }
}

pub use super::ir_codec::{
    CommonCommandDescriptor, DeferredDescriptor, IndexedDescriptor, ServiceDescriptor,
    StyleDescriptor,
};
pub use super::root::export::PreparedConfiguration;

/// Whether a kind exports through the schema-driven IR codec rather than the
/// legacy DOM model path.
pub fn has_ir_codec(kind: &str) -> bool {
    super::ir_codec::for_kind(kind).is_some()
}

/// An independent leaf has no owned descriptor lists and no outgoing
/// metadata references. Its own name is still needed by other objects.
pub fn is_independent_leaf(kind: &str) -> bool {
    use super::ir_codec::IrCodec;
    use ibcmd_schema::metadata_kind::{COMMON_FORM_KIND, FORM_KIND, TEMPLATE_KIND};
    // HTTP templates, methods and integration channels are inline children.
    // Their names and generated types come from this same descriptor.
    matches!(
        super::ir_codec::for_kind(kind),
        Some(
            IrCodec::CommonModule
                | IrCodec::DocumentNumerator
                | IrCodec::HTTPService
                | IrCodec::IntegrationService
                | IrCodec::WebSocketClient
                | IrCodec::XDTOPackage
                | IrCodec::WSReference
                | IrCodec::CommonPicture
                | IrCodec::CommonTemplate
                | IrCodec::Style
                | IrCodec::Role
                | IrCodec::Language
                | IrCodec::Interface
        )
    ) || matches!(kind, COMMON_FORM_KIND | FORM_KIND | TEMPLATE_KIND)
}

/// Prepare a leaf without the global name index. If the original row cannot
/// be rendered, the normal decoder still owns upgrades and diagnostics.
pub fn prepare_independent_xml(
    kind: &str,
    tree: &Brace,
    version: &str,
) -> Option<(ObjectNames, String)> {
    if !is_independent_leaf(kind) {
        return None;
    }
    let profile = super::profile_for_version(version).ok()?;
    let Some(codec) = super::ir_codec::for_kind(kind) else {
        let [major, minor, patch] = ibcmd_platform::of_xml_dialect(version).release();
        let context = ExportContext {
            names: NameIndex::default(),
            version: version.to_owned(),
            compat: Compat(major, minor, patch),
        };
        let object = decode_object(kind, tree, &context).ok()?;
        let names = ObjectNames {
            uuid: Element::attr(&object, "uuid")?.to_owned(),
            full_name: format!("{kind}.{}", object.path(&["Properties", "Name"])?.text),
            ..ObjectNames::default()
        };
        return Some((names, write_document(&object, version)));
    };
    let object =
        super::ir_codec::decode_row_ir(codec, tree, profile, &ibcmd_ir::ir::MapResolver::default())
            .ok()?;
    let xml = ibcmd_ir::xml_codec::encode_metadata_xml(&object, profile).ok()?;
    Some((object.names().ok()?, xml))
}

/// Decodes a parsed descriptor row directly into canonical IR for kinds with
/// a schema-driven IR codec. Non-IR kinds return `None`.
pub fn try_decode_descriptor_ir(
    kind: &str,
    tree: &Brace,
    context: &ExportContext,
) -> Result<Option<ibcmd_ir::IrObject>> {
    let Some(codec) = super::ir_codec::for_kind(kind) else {
        return Ok(None);
    };
    let profile = super::profile_for_version(&context.version)?;
    let resolver = super::ExportResolver(&context.names);
    Ok(Some(super::ir_codec::decode_row_ir(
        codec, tree, profile, &resolver,
    )?))
}

/// Exports a parsed descriptor row of an IR-backed kind directly to Designer
/// XML, without building or re-parsing a DOM.
pub fn try_export_descriptor_xml(
    kind: &str,
    tree: &Brace,
    context: &ExportContext,
) -> Result<Option<String>> {
    let Some(codec) = super::ir_codec::for_kind(kind) else {
        return Ok(None);
    };
    let profile = super::profile_for_version(&context.version)?;
    let resolver = super::ExportResolver(&context.names);
    let object = super::ir_codec::decode_row_ir(codec, tree, profile, &resolver)?;
    Ok(Some(
        ibcmd_ir::xml_codec::encode_metadata_xml_with_resolver(&object, profile, &resolver)?,
    ))
}

/// A stored row (inflated, BOM optional) -> the XML file text.
pub fn export_descriptor(kind: &str, row: &[u8], context: &ExportContext) -> Result<String> {
    export_parsed_descriptor(kind, &parse_row(row)?, context)
}

/// Render the same row that a caller has already parsed for identity checks.
pub fn export_parsed_descriptor(
    kind: &str,
    tree: &Brace,
    context: &ExportContext,
) -> Result<String> {
    if let Some(xml) = try_export_descriptor_xml(kind, tree, context)? {
        return Ok(xml);
    }
    let object = decode_object(kind, tree, context)?;
    Ok(write_document(&object, &context.version))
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
/// them; 2.21+ adds the palette.
fn root_namespaces(version: &str) -> &'static str {
    ibcmd_format_schema::standard_attribute_bag::meta_xml_namespaces_for_version(version)
}

const ROOT_PREFIXES: &[&str] = &[
    "app", "cfg", "cmi", "ent", "lf", "pal", "style", "sys", "v8", "v8ui", "web", "win", "xen",
    "xpr", "xr", "xs", "xsi",
];

/// The namespace a type value's prefix stands for when the root does not
/// declare it: the platform declares it on the element itself.
fn value_namespace(prefix: &str, local: &str) -> Option<&'static str> {
    if let Some(uri) =
        ibcmd_schema::metadata_storage_facts::data_processor_builtin_type_namespace_uri_ignoring_prefix(
            &format!("{prefix}:{local}"),
        )
    {
        return Some(uri);
    }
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
    use super::*;
    use ibcmd_restructure::brace_list;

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
        use ibcmd_ir::typed_value::{OwnerContext, decode_data_path};
        let resolver = super::super::ExportResolver(&names);
        let owner = OwnerContext {
            kind: "Catalog",
            full_name: "Catalog.X",
        };
        let segment = |uuid: String| brace_list![Brace::num(0), Brace::atom(uuid)];
        let inside = decode_data_path(&[segment("a".repeat(36))], owner, &resolver).unwrap();
        assert_eq!(inside, "Catalog.X.Attribute.A");
        let outside = decode_data_path(&[segment("b".repeat(36))], owner, &resolver).unwrap();
        assert_eq!(outside, format!("0:{}", "b".repeat(36)));
        let standard = decode_data_path(&[brace_list![Brace::num(-5)]], owner, &resolver).unwrap();
        assert_eq!(standard, "Catalog.X.StandardAttribute.Owner");
        let foreign = decode_data_path(&[brace_list![Brace::num(-99)]], owner, &resolver).unwrap();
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
