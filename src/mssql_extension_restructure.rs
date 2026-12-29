//! SQL adapter for measured additive extension schema updates (#582).
//!
//! The exported metadata is the semantic boundary: catalog/document records
//! use the existing typed S1 adapters, while register properties are read by
//! their XML names. No new native metadata slot numbers are introduced here.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use ibcmd_core::storage::StorageImage;
use ibcmd_restructure::extension::{
    NameRequest, NameStep, SchemaPlan, TableChange, allocate_extension_names,
    allocate_new_extension_names,
};
use ibcmd_restructure::extension_routing::{
    CatalogRegistrationService, IdentityMap, ObjectDeltaContext,
};
use ibcmd_restructure::scheduled_jobs::{Job as ScheduledJob, Service as JobService};
use ibcmd_schema::extension_schema::{
    ExtensionCatalogRegistrationLayout as RegistrationLayout,
    ExtensionScheduledJobsLayout as JobsLayout, ExtensionServiceScopeLayout as ScopeLayout,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::metadata_model::DescriptorContext;
use crate::metadata_model::brace::{Brace, parse_row};
use crate::metadata_model::xml::{Element, MetadataXml, parse_element_tree};
use crate::mssql_config_apply::model::{hex_upper, quote_ident, quote_string};
use crate::mssql_extension_stage::{
    ExtensionRegistrySnapshot, ExtensionStagePlan, extension_namespace_prefix,
};
use crate::mssql_platform_profile::MssqlNativePlatformProfile;
use crate::restructure::caches::facts::ObjectFacts;
use crate::restructure::caches::members::{Member, Members};
use crate::restructure::caches::names_tables::NamesTables;
use crate::restructure::common::CommonAttributes;
use crate::restructure::entry::{EntryInput, Kind, RefTables, attribute_types, main_entry};
use crate::restructure::names::{DbNames, inflate, version_row};
use crate::restructure::schema::{DbSchema, FieldEntry, IndexEntry, TableView};
use crate::restructure::storage::EMPTY_GENERATION;
use crate::sql::SqlExec;

mod adopted_fields;
mod adopted_register;
pub(crate) mod first;
mod owned_types;

const DATA: &[&str] = &[
    "Catalogs",
    "Constants",
    "Documents",
    "Enums",
    "InformationRegisters",
    "ScheduledJobs",
];

#[derive(Clone, Debug)]
pub struct ExtensionRestructurePlan {
    sql: String,
    admission_sql: Option<String>,
    objects: Vec<String>,
    tables: Vec<String>,
    pub after_schema: Vec<u8>,
    pub after_names: Vec<u8>,
    pub after_system_names: Vec<u8>,
    pub after_scheduled_jobs: Option<Vec<u8>>,
}
impl ExtensionRestructurePlan {
    pub fn phase_sql(&self) -> &str {
        &self.sql
    }
    pub fn touched_tables(&self) -> Vec<String> {
        self.tables.clone()
    }
    pub fn objects(&self) -> Vec<String> {
        self.objects.clone()
    }
}

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Result<Self> {
        let root = std::env::temp_dir().join(format!("ibcmd-ext-schema-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root)?;
        Ok(Self(root))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone)]
struct Object {
    family: String,
    kind: String,
    uuid: String,
    name: String,
    element: Element,
    row: Brace,
}
impl Object {
    fn properties(&self) -> Result<&Element> {
        self.element
            .child("Properties")
            .context("metadata has no Properties")
    }
    fn children(&self) -> &[Element] {
        self.element
            .child("ChildObjects")
            .map(|c| c.children.as_slice())
            .unwrap_or_default()
    }
    fn fields(&self) -> Vec<&Element> {
        let roles = if self.kind == "InformationRegister" {
            &["Dimension", "Resource", "Attribute"][..]
        } else {
            &["Attribute"][..]
        };
        roles
            .iter()
            .flat_map(|role| self.children().iter().filter(move |c| c.name == *role))
            .collect()
    }
    fn field_ids(&self) -> Result<Vec<String>> {
        self.fields().into_iter().map(|e| id(e)).collect()
    }
    fn adopted(&self) -> Result<bool> {
        Ok(self.properties()?.child_text("ObjectBelonging") == Some("Adopted"))
    }
    fn table_kind(&self) -> &str {
        match self.kind.as_str() {
            "Catalog" => "Reference",
            "Constant" => "Const",
            "Document" => "Document",
            "Enum" => "Enum",
            "ScheduledJob" => JobsLayout::TABLE_KIND,
            _ => "InfoRg",
        }
    }
    fn label(&self) -> String {
        format!("{}.{}", self.kind, self.name)
    }
}

fn id(e: &Element) -> Result<String> {
    let s = e.attr("uuid").context("metadata child has no uuid")?;
    uuid::Uuid::parse_str(s).context("metadata uuid is invalid")?;
    Ok(s.to_ascii_lowercase())
}
fn equal(a: &Element, b: &Element) -> bool {
    a.name == b.name
        && a.prefix == b.prefix
        && a.attrs == b.attrs
        && a.namespaces == b.namespaces
        && a.text.trim() == b.text.trim()
        && a.children.len() == b.children.len()
        && a.children.iter().zip(&b.children).all(|(a, b)| equal(a, b))
}
fn without(e: &Element, names: &[&str]) -> Element {
    let mut e = e.clone();
    e.children.retain(|c| !names.contains(&c.name.as_str()));
    e
}
fn bytes(image: &StorageImage) -> BTreeMap<String, Vec<u8>> {
    image
        .entries()
        .iter()
        .map(|e| {
            (
                e.logical_key().as_str().to_ascii_lowercase(),
                e.packed_payload().to_vec(),
            )
        })
        .collect()
}

fn objects(root: &Path, image: &StorageImage) -> Result<Vec<Object>> {
    let rows = bytes(image);
    let cfg = MetadataXml::parse(&std::fs::read(root.join("Configuration.xml"))?)?;
    let children = cfg
        .object()?
        .child("ChildObjects")
        .context("configuration has no ChildObjects")?;
    let mut out = Vec::new();
    for (family, kind) in [
        ("Catalogs", "Catalog"),
        ("Constants", "Constant"),
        ("Documents", "Document"),
        ("Enums", "Enum"),
        ("InformationRegisters", "InformationRegister"),
        ("ScheduledJobs", "ScheduledJob"),
    ] {
        for c in children.children_named(kind) {
            let doc = MetadataXml::parse(&std::fs::read(
                root.join(family).join(format!("{}.xml", c.text.trim())),
            )?)?;
            let e = doc.object()?.clone();
            let uuid = id(&e)?;
            let row = rows
                .get(&uuid)
                .with_context(|| format!("{} {} has no descriptor row", kind, c.text))?;
            let plain = inflate(row).unwrap_or_else(|_| row.clone());
            out.push(Object {
                family: family.into(),
                kind: kind.into(),
                uuid,
                name: c.text.trim().into(),
                element: e,
                row: parse_row(&plain)?,
            });
        }
    }
    Ok(out)
}

fn validate_identities(old: &[Object], new: &[Object]) -> Result<()> {
    for before in old {
        if !new.iter().any(|after| {
            after.uuid == before.uuid
                && after.kind == before.kind
                && after.family == before.family
                && after.name == before.name
        }) {
            bail!(
                "extension update removes, renames or replaces the identity of {}",
                before.label()
            );
        }
    }
    Ok(())
}

// The schema planner proves data descriptors. Every skipped source asset still
// has to satisfy the source compiler's existing transition policy.
fn require_source_asset_transition(path: &str, added: bool, removed: bool) -> Result<()> {
    let diff = crate::load::TreeDiff {
        changed: if !added && !removed {
            vec![path.to_owned()]
        } else {
            vec![]
        },
        added: if added { vec![path.to_owned()] } else { vec![] },
        removed: if removed {
            vec![path.to_owned()]
        } else {
            vec![]
        },
    };
    let refused = crate::mssql_extension_tree_load::structural_refusals(&diff, true);
    if !refused.is_empty() {
        bail!(
            "extension schema update cannot override source-transition refusal: {}",
            refused.join(", ")
        );
    }
    Ok(())
}

fn adopted_defined_type(element: &Element) -> Result<(uuid::Uuid, BTreeSet<String>)> {
    let properties = element
        .child("Properties")
        .context("missing defined type properties")?;
    anyhow::ensure!(
        element.name == "DefinedType"
            && properties.child_text("ObjectBelonging") == Some("Adopted"),
        "defined type is not adopted from the main configuration"
    );
    let base_id = uuid::Uuid::parse_str(
        properties
            .child_text("ExtendedConfigurationObject")
            .context("missing base type identity")?,
    )?;
    anyhow::ensure!(!base_id.is_nil(), "base type identity is nil");
    let declared = properties
        .child("Type")
        .context("missing type declaration")?;
    let mut members = BTreeSet::new();
    if declared.children.is_empty() && declared.attrs.is_empty() && declared.text.trim().is_empty()
    {
        return Ok((base_id, members));
    }
    let states: Vec<_> = element
        .child("InternalInfo")
        .context("missing type internal info")?
        .children_named("PropertyState")
        .filter(|state| state.child_text("Property") == Some("Type"))
        .collect();
    anyhow::ensure!(
        states.len() == 1
            && states[0].child_text("State") == Some("MultiState")
            && declared.attr("type") == Some("xr:ExtendedProperty"),
        "expected a multistate defined type extension"
    );
    let extension = match declared.children.as_slice() {
        [extension] if extension.name == "ExtendValue" => extension,
        [check, extension]
            if check.name == "CheckValue"
                && check.attr("type") == Some("v8:TypeDescription")
                && check.children.is_empty()
                && check.text.trim().is_empty()
                && extension.name == "ExtendValue" =>
        {
            extension
        }
        _ => bail!("unmodeled checked value or ambiguous defined type extension"),
    };
    anyhow::ensure!(
        extension.attr("type") == Some("v8:TypeDescription") && !extension.children.is_empty(),
        "empty or unsupported defined type extension"
    );
    for member in &extension.children {
        anyhow::ensure!(
            member.name == "Type"
                && member.children.is_empty()
                && member.attrs.is_empty()
                && member.type_name_namespace.as_deref()
                    == Some("http://v8.1c.ru/8.1/data/enterprise/current-config"),
            "defined type extension must list explicit configuration references"
        );
        let (_, qualified) = member
            .text
            .trim()
            .split_once(':')
            .context("unqualified type member")?;
        let (family, name) = qualified
            .split_once('.')
            .context("missing reference metadata name")?;
        anyhow::ensure!(
            family == "CatalogRef"
                && !name.is_empty()
                && name.chars().all(|c| c == '_' || c.is_alphanumeric()),
            "unmodeled added defined type member: {qualified}"
        );
        anyhow::ensure!(
            members.insert(qualified.to_owned()),
            "duplicate defined type member: {qualified}"
        );
    }
    Ok((base_id, members))
}

fn added_defined_type_members(
    before: Option<&[u8]>,
    after: Option<&[u8]>,
) -> Result<BTreeSet<String>> {
    let after =
        MetadataXml::parse(after.context("removing an adopted defined type is unsupported")?)?;
    let next = after.object()?;
    let (base_id, members) = adopted_defined_type(next)?;
    let Some(before) = before else {
        return Ok(members);
    };
    let before = MetadataXml::parse(before)?;
    let prev = before.object()?;
    let (old_base_id, old_members) = adopted_defined_type(prev)?;
    anyhow::ensure!(
        id(prev)? == id(next)?
            && old_base_id == base_id
            && prev.path(&["Properties", "Name"]).map(|n| &n.text)
                == next.path(&["Properties", "Name"]).map(|n| &n.text),
        "defined type expansion changes metadata identity"
    );
    anyhow::ensure!(
        old_members.is_subset(&members),
        "defined type expansion removes an existing member"
    );
    let (old_generated, _) = defined_type_generated_descriptor(prev)?;
    let (new_generated, _) = defined_type_generated_descriptor(next)?;
    anyhow::ensure!(
        equal(old_generated, new_generated),
        "defined type expansion changes the generated identity of a retained descriptor"
    );
    Ok(members.difference(&old_members).cloned().collect())
}

fn defined_type_generated_descriptor(owner: &Element) -> Result<(&Element, Uuid)> {
    let info = owner
        .child("InternalInfo")
        .context("defined type has no generated identity")?;
    let generated: Vec<_> = info.children_named("GeneratedType").collect();
    let [generated] = generated.as_slice() else {
        bail!("expected a single generated identity for the defined type");
    };
    let type_id = Uuid::parse_str(
        generated
            .child_text("TypeId")
            .context("generated defined-type ID is absent")?,
    )?;
    let value_id = Uuid::parse_str(
        generated
            .child_text("ValueId")
            .context("generated value ID is absent")?,
    )?;
    anyhow::ensure!(
        !type_id.is_nil() && !value_id.is_nil(),
        "generated defined-type identity is nil"
    );
    Ok((*generated, type_id))
}

struct DefinedTypeChange {
    adopted: Uuid,
    adopted_generated_type: Uuid,
    base: Uuid,
    catalog: String,
    path: String,
}

struct RegistrationChange {
    plan: String,
    added: String,
    existing_catalogues: Vec<String>,
    path: String,
}

fn registration_content(content: &Element) -> Result<BTreeMap<String, String>> {
    anyhow::ensure!(
        content.name == "ExchangePlanContent" && content.text.trim().is_empty(),
        "invalid exchange plan content"
    );
    let mut members = BTreeMap::new();
    for item in &content.children {
        let [metadata, auto_record] = item.children.as_slice() else {
            bail!("invalid exchange plan member");
        };
        anyhow::ensure!(
            item.name == "Item"
                && item.attrs.is_empty()
                && item.text.trim().is_empty()
                && metadata.name == "Metadata"
                && metadata.children.is_empty()
                && metadata.attrs.is_empty()
                && auto_record.name == "AutoRecord"
                && auto_record.children.is_empty()
                && auto_record.attrs.is_empty()
                && matches!(auto_record.text.trim(), "Allow" | "Deny"),
            "unsupported properties of an exchange plan member"
        );
        anyhow::ensure!(
            members
                .insert(
                    metadata.text.trim().to_owned(),
                    auto_record.text.trim().to_owned()
                )
                .is_none(),
            "duplicate exchange plan member {}",
            metadata.text.trim()
        );
    }
    Ok(members)
}

fn catalogue_registration_change(
    base: &Path,
    next: &Path,
    plan_name: &str,
    before: &[u8],
    after: &[u8],
    path: &str,
) -> Result<RegistrationChange> {
    let descriptor = Path::new("ExchangePlans").join(format!("{plan_name}.xml"));
    let left_plan = MetadataXml::parse(&std::fs::read(base.join(&descriptor))?)?;
    let next_plan = MetadataXml::parse(&std::fs::read(next.join(&descriptor))?)?;
    let plan = next_plan.object()?;
    let properties = plan
        .child("Properties")
        .context("missing exchange plan properties")?;
    anyhow::ensure!(
        equal(left_plan.object()?, plan)
            && plan.name == "ExchangePlan"
            && !matches!(properties.child_text("ObjectBelonging"), Some("Adopted"))
            && properties.child_text("DistributedInfoBase") == Some("false"),
        "expected a retained, non-distributed exchange plan owned by the extension"
    );
    let before = parse_element_tree(before)?;
    let after = parse_element_tree(after)?;
    anyhow::ensure!(
        equal(&without(&before, &["Item"]), &without(&after, &["Item"])),
        "exchange plan content header changed"
    );
    let existing = registration_content(&before)?;
    let extra = registration_content(&after)?;
    anyhow::ensure!(
        existing
            .iter()
            .all(|(name, record)| extra.get(name) == Some(record)),
        "exchange plan content removes an existing member or changes its registration"
    );
    let additions = extra
        .iter()
        .filter(|(name, _)| !existing.contains_key(*name))
        .collect::<Vec<_>>();
    let [(added, flag)] = additions.as_slice() else {
        bail!("expected a single new catalogue membership");
    };
    let name = added
        .strip_prefix("Catalog.")
        .context("new member is not a catalogue")?;
    anyhow::ensure!(
        flag.as_str() == "Deny"
            && !name.is_empty()
            && name
                .chars()
                .all(|character| character == '_' || character.is_alphanumeric()),
        "expected an explicit catalogue registration with AutoRecord=Deny"
    );
    Ok(RegistrationChange {
        plan: id(plan)?,
        added: added.to_string(),
        existing_catalogues: existing
            .into_keys()
            .filter(|key| key.starts_with("Catalog."))
            .collect(),
        path: path.to_owned(),
    })
}

#[derive(Default)]
struct Transition {
    objects: Vec<String>,
    defined_type: Option<DefinedTypeChange>,
    owned_types: Vec<owned_types::Change>,
    catalogue_registration: Option<RegistrationChange>,
    identity_adoptions: Vec<IdentityAdoption>,
    adopted_fields: Vec<adopted_fields::Change>,
}

impl Transition {
    fn is_empty(&self) -> bool {
        self.objects.is_empty()
            && self.defined_type.is_none()
            && self.owned_types.is_empty()
            && self.catalogue_registration.is_none()
            && self.identity_adoptions.is_empty()
            && self.adopted_fields.is_empty()
    }
}

fn require_ws_definition(bytes: &[u8]) -> Result<()> {
    use quick_xml::{NsReader, events::Event, name::ResolveResult};
    let mut reader = NsReader::from_reader(bytes);
    let mut depth = 0usize;
    let mut seen = false;
    loop {
        let (namespace, event) = reader.read_resolved_event()?;
        match &event {
            Event::Start(tag) | Event::Empty(tag) => {
                if depth == 0 {
                    anyhow::ensure!(
                        !seen
                            && tag.local_name().as_ref() == b"definitions"
                            && matches!(namespace, ResolveResult::Bound(ns) if ns.as_ref() == b"http://schemas.xmlsoap.org/wsdl/"),
                        "expected a single WSDL definitions root"
                    );
                    seen = true;
                }
                if matches!(event, Event::Start(_)) {
                    depth += 1;
                }
            }
            Event::End(_) => {
                depth = depth
                    .checked_sub(1)
                    .context("unexpected WSDL closing tag")?
            }
            Event::Eof => {
                anyhow::ensure!(seen && depth == 0, "missing or incomplete WSDL root");
                return Ok(());
            }
            Event::DocType(_) => bail!("unsupported WSDL document type"),
            Event::Text(t) if depth == 0 && !t.iter().all(u8::is_ascii_whitespace) => {
                bail!("text outside WSDL root")
            }
            Event::CData(_) | Event::GeneralRef(_) if depth == 0 => {
                bail!("content outside WSDL root")
            }
            _ => {}
        }
    }
}

/// Inspect every changed path: a schema planner never turns ignored families
/// into an accidental permission to publish an unmodeled metadata change.
fn classify(base: &Path, next: &Path, old: &[Object], new: &[Object]) -> Result<Transition> {
    validate_identities(old, new)?;
    let a = crate::load::relative_files(base)?;
    let b = crate::load::relative_files(next)?;
    let mut changed = Transition::default();
    for path in a.union(&b) {
        if path == "ConfigDumpInfo.xml" {
            continue;
        }
        let left = a
            .contains(path)
            .then(|| std::fs::read(base.join(path)))
            .transpose()
            .with_context(|| format!("could not read active descriptor {path}"))?;
        let right = b
            .contains(path)
            .then(|| std::fs::read(next.join(path)))
            .transpose()
            .with_context(|| format!("could not read proposed descriptor {path}"))?;
        if left == right {
            continue;
        }
        if path == "Configuration.xml" {
            let x = MetadataXml::parse(left.as_deref().context("configuration root removed")?)?;
            let y = MetadataXml::parse(right.as_deref().context("configuration root missing")?)?;
            let x = x.object()?;
            let y = y.object()?;
            ibcmd_xml::extension_root::extension_root_edit(
                left.as_deref().context("configuration root removed")?,
                right.as_deref().context("configuration root missing")?,
                |tag| crate::mssql_dump::root_family_folder(tag).is_some(),
            )
            .map_err(|changed| {
                anyhow::anyhow!(
                    "unsupported extension root transition: {}",
                    changed.join(", ")
                )
            })?;
            let xp = x.child("ChildObjects").context("root child list missing")?;
            let yp = y.child("ChildObjects").context("root child list missing")?;
            for c in &xp.children {
                if !yp.children.iter().any(|n| equal(c, n)) {
                    bail!(
                        "extension update removes a root child {} {}",
                        c.name,
                        c.text
                    );
                }
            }
            continue;
        }
        let parts: Vec<_> = path.split('/').collect();
        let family = parts.first().copied().unwrap_or_default();
        if path.contains("/Ext/Predefined") {
            bail!("predefined-data edits require a separate data migration: {path}");
        }
        if let ["ExchangePlans", plan, "Ext", "Content.xml"] = parts.as_slice() {
            anyhow::ensure!(
                changed.catalogue_registration.is_none(),
                "multiple exchange plans changed their catalogue registrations"
            );
            changed.catalogue_registration = Some(catalogue_registration_change(
                base,
                next,
                plan,
                left.as_deref().context("exchange plan content appeared")?,
                right
                    .as_deref()
                    .context("exchange plan content was removed")?,
                path,
            )?);
            continue;
        }
        if family == "DefinedTypes" && parts.len() == 2 && path.ends_with(".xml") {
            let xml = MetadataXml::parse(right.as_deref().context("defined type is absent")?)?;
            let defined_type = xml.object()?;
            if defined_type
                .path(&["Properties", "ObjectBelonging"])
                .is_none_or(|property| property.text.trim() != "Adopted")
            {
                let before = MetadataXml::parse(left.as_deref().context(
                    "creating a new extension-owned defined type has no measured route",
                )?)?;
                changed.owned_types.push(
                    owned_types::classify(before.object()?, defined_type, path).with_context(
                        || format!("unsupported owned defined type transition in {path}"),
                    )?,
                );
                continue;
            }
            let members = added_defined_type_members(left.as_deref(), right.as_deref())
                .with_context(|| format!("unsupported defined type transition in {path}"))?;
            let (base, proposed_members) = adopted_defined_type(defined_type)?;
            anyhow::ensure!(
                members.len() == 1 && proposed_members.len() == 1 && changed.defined_type.is_none(),
                "expected the first addition of one reference to one defined type, in {path}"
            );
            let catalog = members
                .iter()
                .next()
                .and_then(|member| member.strip_prefix("CatalogRef."))
                .context("defined type addition is not a catalog reference")?;
            let (_, adopted_generated_type) = defined_type_generated_descriptor(defined_type)?;
            changed.defined_type = Some(DefinedTypeChange {
                adopted: Uuid::parse_str(&id(defined_type)?)?,
                adopted_generated_type,
                base,
                catalog: catalog.to_owned(),
                path: path.to_owned(),
            });
            continue;
        }
        if DATA.contains(&family) {
            // A separate schema delta does not prove the lifecycle of a
            // retained object's assets. Reuse the source gate, including its
            // explicit form-module exception, rather than another path policy.
            if (left.is_none() || right.is_none())
                && (path.contains("/Ext/")
                    || parts
                        .iter()
                        .any(|part| matches!(*part, "Forms" | "Templates")))
            {
                let is_new_owner = new.iter().any(|object| {
                    object.family == family
                        && Some(object.name.as_str()) == parts.get(1).copied()
                        && !old.iter().any(|before| before.uuid == object.uuid)
                });
                if !is_new_owner {
                    require_source_asset_transition(path, left.is_none(), right.is_none())?;
                }
            }
            if parts.len() == 2 && path.ends_with(".xml") {
                let n = new
                    .iter()
                    .find(|o| format!("{}/{}.xml", o.family, o.name) == *path)
                    .with_context(|| format!("extension update removes data object {path}"))?;
                if let Some(o) = old.iter().find(|o| o.uuid == n.uuid) {
                    if n.kind == "Catalog" && n.adopted()? && !equal(&o.element, &n.element) {
                        changed
                            .adopted_fields
                            .push(adopted_fields::Change::classify(o, n)?);
                        continue;
                    }
                    validate_object_update(o, n)?;
                } else {
                    if n.adopted()? {
                        match IdentityAdoption::added(n, path) {
                            Ok(adoption) => changed.identity_adoptions.push(adoption),
                            Err(_) if n.kind == "Catalog" && !n.children().is_empty() => changed
                                .adopted_fields
                                .push(adopted_fields::Change::classify_new(next, n)?),
                            Err(_) if n.kind == "Document" && !n.children().is_empty() => changed
                                .adopted_fields
                                .push(adopted_fields::Change::classify_document(n)?),
                            Err(error) => return Err(error),
                        }
                        continue;
                    }
                    if !matches!(
                        n.kind.as_str(),
                        "Catalog" | "Constant" | "Enum" | "InformationRegister" | "ScheduledJob"
                    ) {
                        bail!("new {} is not a measured own data object", n.label());
                    }
                    validate_new(n)?;
                    if n.kind == "Enum" {
                        validate_new_enumeration(n)?;
                    }
                }
                changed.objects.push(n.uuid.clone());
                continue;
            }
            if path.contains("/Ext/") {
                if family == "ScheduledJobs" {
                    let owner = new
                        .iter()
                        .find(|o| {
                            o.kind == "ScheduledJob"
                                && Some(o.name.as_str()) == parts.get(1).copied()
                        })
                        .context("scheduled-job resource has no owner")?;
                    validate_new(owner)?;
                }
                continue;
            }
            if parts.iter().any(|p| matches!(*p, "Forms" | "Templates")) {
                continue;
            }
            bail!("extension schema update has an unsupported data-object path: {path}");
        }
        // A retained WSDL changes the source body only. Keep the descriptor
        // under the ordinary path checks and let the source gate reject
        // either direction of a body addition or removal.
        let ws_definition = matches!(parts.as_slice(),
            ["WSReferences", owner, "Ext", "WSDefinition.xml"]
                if !owner.is_empty() && a.contains(&format!("WSReferences/{owner}.xml"))
                    && b.contains(&format!("WSReferences/{owner}.xml"))
        );
        if ws_definition {
            for body in [left.as_deref(), right.as_deref()] {
                require_ws_definition(body.context("WS reference body added or removed")?)
                    .context("unrecognized WS definition in extension update")?;
            }
        }
        if ws_definition
            || crate::mssql_extension_tree_load::is_tableless_family(family)
            || (family == "Ext" && path.ends_with(".bsl"))
        {
            require_source_asset_transition(path, left.is_none(), right.is_none())?;
            continue;
        }
        bail!("extension schema update has an unmodeled changed path: {path}");
    }
    Ok(changed)
}

struct IdentityAdoption {
    adopted: Uuid,
    base: Uuid,
    logical_name: String,
    table_kind: String,
    path: String,
    register: Option<adopted_register::CheckedRegister>,
}

struct IdentityAdoptionProof {
    metadata_fingerprint: Vec<u8>,
}

fn prove_identity_adoptions(
    changes: &[IdentityAdoption],
    sql: &SqlExec,
    database: &str,
    version: crate::cli::InfobaseConfigSourceVersion,
) -> Result<IdentityAdoptionProof> {
    let metadata_fingerprint = main_metadata_fingerprint(sql, database)?;
    let ids = changes
        .iter()
        .filter(|c| c.register.is_some())
        .map(|c| c.base.to_string())
        .collect();
    let sources =
        crate::mssql_dump::extension::read_base_descriptor_sources(sql, database, &ids, version)
            .context("cannot read base identities for adopted metadata")?;
    for change in changes {
        anyhow::ensure!(
            sources.references.get(&change.base.to_string()) == Some(&change.logical_name),
            "{}: active base metadata does not match identity {}",
            change.path,
            change.base
        );
        if let Some(register) = &change.register {
            let (path, xml) = sources
                .descriptors
                .get(&change.base.to_string())
                .context("active register descriptor is absent")?;
            anyhow::ensure!(
                path == Path::new(&change.path),
                "active register exports to a different path"
            );
            register.verify(xml)?;
        }
    }
    anyhow::ensure!(
        main_metadata_fingerprint(sql, database)? == metadata_fingerprint,
        "main metadata changed during adoption resolution"
    );
    Ok(IdentityAdoptionProof {
        metadata_fingerprint,
    })
}

impl IdentityAdoption {
    fn added(object: &Object, path: &str) -> Result<Self> {
        if object.kind == "InformationRegister" {
            let register = adopted_register::CheckedRegister::classify(object)?;
            let mut change = Self::identity(object, path)?;
            change.register = Some(register);
            return Ok(change);
        }
        Self::classify(object, path)
    }

    fn classify(object: &Object, path: &str) -> Result<Self> {
        let props = object.properties()?;
        anyhow::ensure!(
            matches!(object.kind.as_str(), "Catalog" | "Enum")
                && object.children().is_empty()
                && props.children.iter().all(|child| matches!(
                    child.name.as_str(),
                    "ObjectBelonging" | "ExtendedConfigurationObject" | "Name" | "Comment"
                )),
            "{path}: adoption with fields, forms or overridden properties has no measured route"
        );
        Self::identity(object, path)
    }

    fn identity(object: &Object, path: &str) -> Result<Self> {
        anyhow::ensure!(
            matches!(
                object.kind.as_str(),
                "Catalog" | "Enum" | "InformationRegister"
            ) && object.adopted()?,
            "{path}: unsupported borrowed identity family"
        );
        let adopted = Uuid::parse_str(&object.uuid)?;
        let props = object.properties()?;
        let base = props
            .child_text("ExtendedConfigurationObject")
            .context("adopted object has no base metadata identity")
            .and_then(|id| Uuid::parse_str(id).context("invalid base metadata identity"))?;
        anyhow::ensure!(
            !adopted.is_nil() && !base.is_nil() && adopted != base,
            "{path}: adoption requires two distinct non-empty identities"
        );
        Ok(Self {
            adopted,
            base,
            logical_name: object.label(),
            table_kind: object.table_kind().into(),
            path: path.into(),
            register: None,
        })
    }
}

/// A numbered ByDims key belongs to the dimension, not to the register.
/// Dimension order is independent of the order of XML member families.
fn indexed_dimension(register: &Object) -> Result<Option<String>> {
    let mut leading = true;
    let mut indexed = None;
    for field in register.fields() {
        let properties = field
            .child("Properties")
            .context("register field has no properties")?;
        let mut options = properties.children.iter().filter(|p| p.name == "Indexing");
        let mode = options.next();
        anyhow::ensure!(
            options.next().is_none() && mode.is_none_or(|value| value.children.is_empty()),
            "{} has ambiguous field indexing",
            register.label()
        );
        match mode.map(|value| value.text.trim()) {
            None | Some("DontIndex") => {}
            Some("Index") if field.name == "Dimension" && !leading && indexed.is_none() => {
                indexed = Some(id(field)?);
            }
            _ => bail!("{} has unmeasured field indexing", register.label()),
        }
        if field.name == "Dimension" {
            leading = false;
        }
    }
    Ok(indexed)
}

fn validate_new(n: &Object) -> Result<()> {
    let p = n.properties()?;
    let fields = n.field_ids()?;
    if fields.iter().collect::<BTreeSet<_>>().len() != fields.len() {
        bail!("{} repeats a field identity", n.label());
    }
    if n.kind == "ScheduledJob" && p.child_text("Predefined") != Some("false") {
        bail!(
            "{}: predefined scheduled-job instances require an unmodeled native ActivationCondition writer; nothing was staged or published",
            n.label()
        );
    }
    if p.child_text("DataHistory") == Some("Use") {
        bail!("{} enables unmeasured data history", n.label());
    }
    if n.kind == "Constant" {
        anyhow::ensure!(
            p.child_text("DataHistory") == Some("DontUse") && n.children().is_empty(),
            "{} has unmeasured constant history or child objects",
            n.label()
        );
    }
    if n.kind == "InformationRegister" {
        for (prop, value) in [
            ("InformationRegisterPeriodicity", "Nonperiodical"),
            ("WriteMode", "Independent"),
            ("EnableTotalsSliceFirst", "false"),
            ("EnableTotalsSliceLast", "false"),
        ] {
            if p.child_text(prop) != Some(value) {
                bail!("{} has unmeasured {prop}", n.label());
            }
        }
        if !n.fields().iter().any(|c| c.name == "Dimension") {
            bail!("{} has no dimension key", n.label());
        }
        indexed_dimension(n)?;
    }
    for c in n.children() {
        if !matches!(
            c.name.as_str(),
            "Attribute" | "Dimension" | "Resource" | "Form" | "Template" | "Command" | "EnumValue"
        ) {
            bail!("{} has an unmeasured child {}", n.label(), c.name);
        }
    }
    Ok(())
}

fn validate_new_enumeration(object: &Object) -> Result<()> {
    anyhow::ensure!(
        object
            .properties()?
            .child("Characteristics")
            .is_none_or(|node| node.children.is_empty() && node.text.trim().is_empty()),
        "{} declares unmeasured characteristics",
        object.label()
    );
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    for value in object.children() {
        let identity = Uuid::parse_str(&id(value)?)?;
        let name = value
            .path(&["Properties", "Name"])
            .map(|name| name.text.trim())
            .filter(|name| !name.is_empty())
            .context("enumeration value has no name")?;
        anyhow::ensure!(
            value.name == "EnumValue"
                && !identity.is_nil()
                && identity.to_string() != object.uuid
                && ids.insert(identity)
                && names.insert(name.to_lowercase()),
            "{} has an unsupported or duplicate enumeration value",
            object.label()
        );
    }
    Ok(())
}

// Information registers use XML for all their fields, unlike the catalog
// and document adapters which also read a native descriptor row.
fn owned_register(element: &Element) -> Result<Object> {
    anyhow::ensure!(
        element.name == "InformationRegister",
        "expected an information register"
    );
    let register = Object {
        family: "InformationRegisters".into(),
        kind: element.name.clone(),
        uuid: id(element)?,
        name: element
            .path(&["Properties", "Name"])
            .context("missing register name")?
            .text
            .clone(),
        element: element.clone(),
        row: Brace::List(Vec::new()),
    };
    anyhow::ensure!(
        !register.adopted()?,
        "expected an owned information register"
    );
    validate_new(&register)?;
    anyhow::ensure!(
        indexed_dimension(&register)?.is_none(),
        "indexed register updates are not measured"
    );
    Ok(register)
}

/// File and SQL use the same typed register model. Without base references,
/// fail closed on unsupported field types rather than guessing table numbers.
pub(crate) fn register_schema(
    element: &Element,
    names: &DbNames,
    context: &DescriptorContext,
) -> Result<Brace> {
    information_register_entry(
        &owned_register(element)?,
        names,
        &RefTables::default(),
        context,
    )
}

/// The source can supply just Name and Type. The register codec requires
/// these enums even for a new field. Use XML defaults, not EDT defaults.
pub(crate) fn resource_defaults(register: &mut Element, resource: &str) -> Result<()> {
    use ibcmd_format_schema::{
        basic_db_object::DATA_HISTORY_FIELD,
        basic_feature::{FULL_TEXT_SEARCH_FIELD, INDEXING_FIELD},
    };
    let properties = register
        .child_mut("ChildObjects")
        .and_then(|c| {
            c.children
                .iter_mut()
                .find(|r| r.name == "Resource" && r.attr("uuid") == Some(resource))
        })
        .filter(|r| r.children.len() == 1 && r.attrs.len() == 1 && r.text.trim().is_empty())
        .and_then(|r| r.child_mut("Properties"))
        .filter(|p| p.attrs.is_empty() && p.text.trim().is_empty())
        .context("new resource missing")?;
    for field in [INDEXING_FIELD, FULL_TEXT_SEARCH_FIELD, DATA_HISTORY_FIELD] {
        if properties.child(field.xml.tag).is_none() {
            properties.children.push(Element {
                name: field.xml.tag.to_owned(),
                text: field
                    .xml
                    .default_xml
                    .context("missing register XML default")?
                    .to_owned(),
                ..Element::default()
            });
        }
    }
    // An omitted FillValue would otherwise encode the string sentinel
    // instead of the undefined value emitted by register XML on replay.
    if properties.child("FillValue").is_none() {
        properties.children.push(Element {
            name: "FillValue".into(),
            attrs: vec![("nil".into(), "true".into())],
            ..Element::default()
        });
    }
    Ok(())
}

pub(crate) fn verify_register_envelope(
    before: &MetadataXml,
    after: &MetadataXml,
    path: &str,
) -> Result<()> {
    anyhow::ensure!(
        after.root.name == before.root.name
            && after.root.prefix == before.root.prefix
            && after.root.attrs == before.root.attrs
            && after.root.children.len() == 1
            && after.root.namespaces == before.root.namespaces
            && after.root.text.trim().is_empty(),
        "unexpected register XML envelope in {path}"
    );
    Ok(())
}

pub(crate) fn encode_register(
    path: &Path,
    element: &Element,
    context: &DescriptorContext,
) -> Result<Vec<u8>> {
    use crate::metadata_model::{
        ObjectXml, brace::serialize_row, compile_object, descriptor_for_dialect,
    };
    let object = ObjectXml {
        kind: "InformationRegister",
        path,
        element,
        uuid: element
            .attr("uuid")
            .context("register identity missing")?
            .to_owned(),
        name: element
            .path(&["Properties", "Name"])
            .context("register name missing")?
            .text
            .clone(),
    };
    let row = compile_object(&object, context)?;
    Ok(serialize_row(&descriptor_for_dialect(row, "2.20")))
}

pub(crate) fn verify_register_export(
    old: &Element,
    new: &Element,
    resource: &str,
    exported: &Element,
) -> Result<()> {
    anyhow::ensure!(
        boolean_register_update(old, exported)? == resource,
        "compiled register changed its new resource identity"
    );
    let properties = |register: &Element| -> Result<Element> {
        Ok(register
            .child("ChildObjects")
            .and_then(|c| {
                c.children_named("Resource")
                    .find(|r| r.attr("uuid") == Some(resource))
            })
            .and_then(|r| r.child("Properties"))
            .context("missing Boolean resource")?
            .clone())
    };
    let requested = properties(new)?;
    let observed = properties(exported)?;
    let mut names = BTreeSet::new();
    for property in &requested.children {
        anyhow::ensure!(
            names.insert(&property.name)
                && observed
                    .child(&property.name)
                    .is_some_and(|other| { equal(property, other) }),
            "register resource did not retain {}",
            property.name
        );
    }
    Ok(())
}

/// Return the sole new storage identity. Native export groups resources
/// before dimensions even when the input appends a resource at the end.
pub(crate) fn boolean_register_update(old: &Element, new: &Element) -> Result<String> {
    let register = owned_register(new)?;
    let index = register
        .children()
        .iter()
        .rposition(|c| c.name == "Resource")
        .context("missing register resource")?;
    let bonus = &register.children()[index];
    let properties = bonus
        .child("Properties")
        .context("missing resource properties")?;
    let name = properties
        .explicit_scalar("Name")?
        .context("missing resource name")?;
    let uuid = id(bonus)?;
    let types = properties.child("Type").context("missing resource type")?;
    anyhow::ensure!(
        matches!(types.children.as_slice(), [ty] if ty.name == "Type" && ty.text.trim() == "xs:boolean")
            && properties.child_text("ObjectBelonging") != Some("Adopted")
            && !Uuid::parse_str(&uuid)?.is_nil()
            && uuid != register.uuid,
        "{} requires one new owned Boolean resource",
        register.label()
    );
    let mut retained = new.clone();
    let children = &mut retained
        .child_mut("ChildObjects")
        .context("missing register members")?
        .children;
    children.remove(index);
    let duplicate_name = children.iter().any(|field| {
        matches!(field.name.as_str(), "Dimension" | "Resource" | "Attribute")
            && field
                .path(&["Properties", "Name"])
                .is_some_and(|old| old.text.to_lowercase() == name.to_lowercase())
    });
    anyhow::ensure!(
        equal(&retained, old) && !duplicate_name,
        "{} may only append one Boolean resource without changing existing members",
        register.label()
    );
    Ok(uuid)
}

fn validate_object_update(o: &Object, n: &Object) -> Result<()> {
    if equal(&o.element, &n.element) {
        return Ok(());
    }
    if o.adopted()? || n.adopted()? {
        bail!("structural edits of adopted {} are not measured", n.label());
    }
    if !equal(
        &without(&o.element, &["ChildObjects"]),
        &without(&n.element, &["ChildObjects"]),
    ) {
        bail!(
            "{} changes existing object properties or generated types",
            n.label()
        );
    }
    for c in o.children() {
        if !n.children().iter().any(|next| equal(c, next)) {
            bail!("{} changes or removes an existing {}", n.label(), c.name);
        }
    }
    for c in n.children() {
        if o.children().iter().any(|old| equal(c, old)) {
            continue;
        }
        match (n.kind.as_str(), c.name.as_str()) {
            ("InformationRegister", "Resource") => {
                boolean_register_update(&o.element, &n.element)?;
            }
            ("Catalog" | "Document", "Attribute")
            | ("Enum", "EnumValue")
            | (_, "Form" | "Template" | "Command") => {}
            _ => bail!("{} adds an unmeasured child {}", n.label(), c.name),
        }
    }
    if n.kind == "Enum" {
        let a: Vec<_> = o
            .children()
            .iter()
            .filter(|e| e.name == "EnumValue")
            .collect();
        let b: Vec<_> = n
            .children()
            .iter()
            .filter(|e| e.name == "EnumValue")
            .collect();
        if b.len() < a.len() || a.iter().zip(&b).any(|(a, b)| !equal(a, b)) {
            bail!("enum values must retain their existing order and identity");
        }
    }
    validate_new(n)
}

#[derive(Clone)]
pub struct Param {
    pub name: String,
    pub size: i64,
    pub part: i32,
    pub data: Vec<u8>,
}
#[derive(Clone)]
pub struct Schema {
    pub id: i64,
    pub status: i64,
    pub current: Vec<u8>,
    pub created: Vec<u8>,
    pub dropped: Vec<u8>,
}
pub struct ExtensionRestructureState {
    pub params: Vec<Param>,
    pub schemas: Vec<Schema>,
    pub services: Vec<(Vec<u8>, Vec<u8>, i64, i64)>,
}
/// The native global service context is copied from the selected registry
/// row. Nullable separator values are not replaced with guessed defaults.
struct ServiceScope {
    columns: Vec<String>,
    use_columns: Vec<String>,
    extension_id: [u8; 16],
}
impl ServiceScope {
    fn from_schemas(schemas: &[Schema], extension_id: [u8; 16]) -> Result<Self> {
        let main = schemas
            .iter()
            .find(|s| s.id == 0)
            .context("main SchemaStorage row 0 is required for extension service context")?;
        let schema = DbSchema::parse(&main.current)?;
        let service = schema.named(ScopeLayout::SERVICE_TABLE)?.fields()?;
        let registry = schema.named(ScopeLayout::REGISTRY_TABLE)?.fields()?;
        for required in [
            "ExtDataID",
            "RestructData",
            "RestructDataInt",
            "RestructDataType",
        ] {
            if service.iter().filter(|f| f.name == required).count() != 1 {
                bail!("extension service schema lacks {required}");
            }
        }
        for required in ["ID", "ExtensionScope"] {
            if registry.iter().filter(|f| f.name == required).count() != 1 {
                bail!("extension registry schema lacks {required}");
            }
        }
        let mut columns = Vec::new();
        let mut use_columns = Vec::new();
        for field in &service {
            if [
                "ExtDataID",
                "RestructData",
                "RestructDataInt",
                "RestructDataType",
            ]
            .contains(&field.name.as_str())
            {
                continue;
            }
            if !ScopeLayout::is_context_field(&field.name) {
                bail!("unmodeled extension service field {}", field.name);
            }
            let corresponding = registry
                .iter()
                .find(|r| r.name == field.name)
                .context("extension registry lacks a service context field")?;
            if corresponding != field {
                bail!("extension registry and service context field types disagree");
            }
            let physical = crate::restructure::schema::field_columns(field)?;
            if field.name.starts_with(ScopeLayout::USE_PREFIX) {
                if physical.len() != 1
                    || physical[0].sql_type.mssql_storage_type()
                        != crate::restructure::schema::SqlType::Binary(1)
                    || physical[0].nullable
                {
                    bail!("unmodeled extension data-separation use flag");
                }
                use_columns.push(quote_ident(&physical[0].name)?);
            }
            for column in physical {
                columns.push(quote_ident(&column.name)?);
            }
        }
        Ok(Self {
            columns,
            use_columns,
            extension_id,
        })
    }
    fn registry_predicate(&self) -> String {
        format!(
            "ctx._IDRRef=0x{} AND {}",
            hex_upper(&self.extension_id),
            self.registry_context_predicate()
        )
    }
    fn registry_context_predicate(&self) -> String {
        let mut value = String::from("ctx._ExtensionScope=1");
        for col in &self.use_columns {
            write!(value, " AND ctx.{col}=0x00").unwrap();
        }
        value
    }
    fn predicate(&self, alias: &str) -> String {
        let mut value = format!(
            "EXISTS(SELECT 1 FROM dbo._ExtensionsInfo ctx WITH(UPDLOCK,HOLDLOCK) WHERE {}",
            self.registry_predicate()
        );
        for col in &self.columns {
            write!(
                value,
                " AND (ctx.{col}={alias}.{col} OR (ctx.{col} IS NULL AND {alias}.{col} IS NULL))"
            )
            .unwrap();
        }
        value.push(')');
        value
    }
    fn insert_columns(&self) -> String {
        self.columns.iter().map(|c| format!(",{c}")).collect()
    }
    fn insert_values(&self) -> String {
        self.columns.iter().map(|c| format!(",ctx.{c}")).collect()
    }
}

fn state(
    sql: &SqlExec,
    database: &str,
    extension_id: [u8; 16],
) -> Result<ExtensionRestructureState> {
    let client = sql
        .client()
        .context("extension restructuring requires the built-in SQL client")?;
    let db = quote_ident(database)?;
    let (params, schemas) = names_and_schemas(client, &db)?;
    let scope = ServiceScope::from_schemas(&schemas, extension_id)?;
    let mut registry_count = 0;
    client.read_rows(
        &format!(
            "USE {db}; SELECT COUNT_BIG(*) FROM dbo._ExtensionsInfo ctx WHERE {}",
            scope.registry_predicate()
        ),
        &[],
        &mut |r| {
            registry_count = r.i64(0)?;
            Ok(())
        },
    )?;
    if registry_count != 1 {
        bail!("extension restructuring requires exactly one global Infobase registry context");
    }
    let mut services = Vec::new();
    client.read_rows(&format!("USE {db}; SELECT _ExtDataID,_RestructData,_RestructDataInt,_RestructDataType FROM dbo._ExtensionsRestruct r WHERE {} ORDER BY _ExtDataID",scope.predicate("r")),&[],&mut|mut r|{services.push((r.take_binary(0)?,r.take_binary(1)?,r.i64(2)?,r.i64(3)?));Ok(())})?;
    if services.len() > 4096 {
        bail!("extension schema state exceeds bounded row counts");
    }
    Ok(ExtensionRestructureState {
        params,
        schemas,
        services,
    })
}

fn names_and_schemas(
    client: &dyn crate::sql::SqlClient,
    db: &str,
) -> Result<(Vec<Param>, Vec<Schema>)> {
    let mut params = Vec::new();
    client.read_rows(&format!("USE {db}; SELECT FileName,DataSize,PartNo,BinaryData FROM dbo.Params WHERE FileName LIKE N'DBNames%' OR FileName=N'a07b62f0-1f01-484a-93d9-d42764cedac0.si' ORDER BY FileName,PartNo"),&[],&mut|mut r|{params.push(Param{name:r.take_text(0)?,size:r.i64(1)?,part:r.i64(2)?.try_into()?,data:r.take_binary(3)?});Ok(())})?;
    let mut schemas = Vec::new();
    client.read_rows(&format!("USE {db}; SELECT SchemaID,Status,CurrentSchema,NewGenCreated,NewGenDropped FROM dbo.SchemaStorage ORDER BY SchemaID"),&[],&mut|mut r|{schemas.push(Schema{id:r.i64(0)?,status:r.i64(1)?,current:r.take_binary(2)?,created:r.take_binary(3)?,dropped:r.take_binary(4)?});Ok(())})?;
    if params.len() > 4096 || schemas.len() > 16 {
        bail!("extension schema state exceeds bounded row counts");
    }
    Ok((params, schemas))
}

struct MainTypeContext {
    defined_type: crate::mssql_dump::extension::BaseDefinedType,
    metadata_fingerprint: Vec<u8>,
    other_extensions: Vec<ExtensionRegistrySnapshot>,
}

struct RegistrationContext {
    catalogue: Uuid,
    peers: BTreeSet<Uuid>,
    metadata_fingerprint: Vec<u8>,
}

fn read_registration_context(
    change: &RegistrationChange,
    sql: &SqlExec,
    database: &str,
    version: crate::cli::InfobaseConfigSourceVersion,
) -> Result<RegistrationContext> {
    let metadata_fingerprint = main_metadata_fingerprint(sql, database)?;
    let index = crate::mssql_dump::extension::base_index_provider(sql, database, version)()
        .context("cannot read base catalogue identities for exchange registration")?;
    let resolve = |name: &str| -> Result<Option<Uuid>> {
        let mut matches = index.object_refs.iter().filter(|(_, value)| *value == name);
        let first = matches.next();
        anyhow::ensure!(matches.next().is_none(), "ambiguous base catalogue {name}");
        first
            .map(|(id, _)| Uuid::parse_str(id).context("invalid base catalogue identity"))
            .transpose()
    };
    let catalogue = resolve(&change.added)?.context("new member is not a base catalogue")?;
    let peers = change
        .existing_catalogues
        .iter()
        .filter_map(|name| resolve(name).transpose())
        .collect::<Result<_>>()?;
    anyhow::ensure!(
        main_metadata_fingerprint(sql, database)? == metadata_fingerprint,
        "main metadata changed while resolving exchange registration"
    );
    Ok(RegistrationContext {
        catalogue,
        peers,
        metadata_fingerprint,
    })
}

fn reject_unmodeled_type_uses<'a>(
    label: &str,
    entries: impl IntoIterator<Item = (&'a str, &'a [u8])>,
    references: &[String],
    exempt_descriptors: &[Uuid],
) -> Result<()> {
    use ibcmd_dump::mssql_dump::{DeclaredFormType, declared_form_type_for_dependency_scan};

    let entries: BTreeMap<_, _> = entries.into_iter().collect();
    for (&name, &payload) in &entries {
        let Ok(id) = Uuid::parse_str(name) else {
            continue;
        };
        let descriptor = String::from_utf8(inflate(payload)?)?;
        if !exempt_descriptors.contains(&id) {
            let text = descriptor.to_ascii_lowercase();
            anyhow::ensure!(
                references.iter().all(|reference| !text.contains(reference)),
                "{label} uses the defined type in unmodeled descriptor {name}"
            );
        }

        let body_name = format!("{name}.0");
        if let Some(body) = entries.get(body_name.as_str())
            && let Some(kind) = declared_form_type_for_dependency_scan(&descriptor, name)
                .with_context(|| format!("{label} cannot classify form body {body_name}"))?
        {
            let plain = inflate(body)?;
            let uses_type = match kind {
                DeclaredFormType::Managed => ibcmd_form_body::managed_form_uses_type(
                    std::str::from_utf8(&plain)?,
                    references,
                ),
                DeclaredFormType::Ordinary => ordinary_form_uses_type(&plain, references),
            }
            .with_context(|| format!("{label} cannot scan form body {body_name}"))?;
            anyhow::ensure!(
                !uses_type,
                "{label} uses the defined type in unmodeled form body {body_name}"
            );
        }
    }
    Ok(())
}

fn ordinary_form_uses_type(bytes: &[u8], references: &[String]) -> Result<bool> {
    let form = ibcmd_v8::format15::parse(bytes).context("invalid ordinary form container")?;
    anyhow::ensure!(
        form.file_header.storage_version == 2 && form.elements.len() == 2,
        "unmodeled ordinary form container layout"
    );
    let module = form
        .element("module")
        .and_then(|entry| entry.data.as_deref())
        .context("ordinary form container has no module element")?;
    std::str::from_utf8(module).context("ordinary form module is not UTF-8")?;
    let layout = form
        .element("form")
        .and_then(|entry| entry.data.as_deref())
        .context("ordinary form container has no layout")?;
    ibcmd_form_body::ordinary_form_records_use_type(std::str::from_utf8(layout)?, references)
}

fn extension_descriptor_payloads(image: &StorageImage) -> impl Iterator<Item = (&str, &[u8])> {
    image
        .entries()
        .iter()
        .map(|entry| (entry.logical_key().as_str(), entry.packed_payload()))
}

fn check_other_extensions_for(
    sql: &SqlExec,
    database: &str,
    selected: [u8; 16],
    references: &[String],
) -> Result<Vec<ExtensionRegistrySnapshot>> {
    use ibcmd_dump::mssql_dump::cas::{CasHash, fetch_sql_cas_dependency_image};

    let mut snapshots = Vec::new();
    for extension in crate::mssql_extensions::list_extensions_on(sql, database)?.extensions {
        if extension.physical_registry_id == selected {
            continue;
        }
        let root = CasHash::parse_hex(&extension.active_cas_root)?;
        // A registry entry can be enabled before its first CAS publication.
        // Keep it in the snapshot guard even when there is no graph to read.
        if extension.active && root.as_bytes().iter().any(|byte| *byte != 0) {
            let image = fetch_sql_cas_dependency_image(sql, database, root).with_context(|| {
                format!(
                    "cannot check type dependencies in active extension {:?}",
                    extension.name
                )
            })?;
            reject_unmodeled_type_uses(
                &format!("active extension {:?}", extension.name),
                extension_descriptor_payloads(&image),
                references,
                &[],
            )?;
        }
        snapshots.push(ExtensionRegistrySnapshot {
            extension_id: extension.physical_registry_id,
            version: extension.registry_version,
            zipped_info: extension.zipped_info,
        });
    }
    Ok(snapshots)
}

fn main_metadata_fingerprint_sql(locked: bool) -> String {
    let lock = if locked {
        " WITH(UPDLOCK,HOLDLOCK)"
    } else {
        " WITH(HOLDLOCK)"
    };
    format!(
        "SELECT HASHBYTES('SHA2_256', STRING_AGG(CONVERT(varchar(max), CONCAT(\
        FileName, '|', PartNo, '|', DataSize, '|', CONVERT(varchar(64), HASHBYTES('SHA2_256', BinaryData), 2))), ',')\
        WITHIN GROUP(ORDER BY FileName COLLATE Latin1_General_100_BIN2, PartNo))\
        FROM dbo.Config{lock} WHERE CHARINDEX(N'.',FileName)=0"
    )
}

fn main_metadata_fingerprint(sql: &SqlExec, database: &str) -> Result<Vec<u8>> {
    let client = sql
        .client()
        .context("defined-type update requires the built-in SQL client")?;
    let mut rows = client.query_rows(
        &format!(
            "USE {}; {}",
            quote_ident(database)?,
            main_metadata_fingerprint_sql(false)
        ),
        &[],
    )?;
    let [row] = rows.as_mut_slice() else {
        bail!("expected a single main metadata fingerprint");
    };
    let fingerprint = row.take_binary(0)?;
    anyhow::ensure!(fingerprint.len() == 32, "invalid main metadata fingerprint");
    Ok(fingerprint)
}
fn param<'a>(s: &'a ExtensionRestructureState, name: &str) -> Result<&'a Param> {
    let v: Vec<_> = s.params.iter().filter(|p| p.name == name).collect();
    if v.len() != 1 || v[0].part != 0 || v[0].size != v[0].data.len() as i64 {
        bail!("missing, multipart or malformed Params {name}");
    }
    Ok(v[0])
}

/// A first physical namespace requires the full retained ledger, rather than
/// trusting the high-water marks of names whose mappings were not admitted.
fn allocate_fresh_namespace(
    state: &ExtensionRestructureState,
    steps: &[NameStep],
) -> Result<(DbNames, DbNames)> {
    let parse = |name: &str| -> Result<DbNames> {
        let row = param(state, name)?;
        let plain = ibcmd_restructure::configuration_service::inflate_complete_row(&row.data)?;
        DbNames::parse_strict(&plain)
    };
    let main = parse("DBNames")?;
    let system = parse("DBNames-Ext-1")?;
    let mut seen = BTreeSet::new();
    let mut other = Vec::new();
    for row in &state.params {
        let name = row.name.as_str();
        let folded = name.trim_end_matches(' ').to_ascii_lowercase();
        if folded != "dbnames" && !folded.starts_with("dbnames-ext-") {
            continue;
        }
        anyhow::ensure!(
            name.trim_end_matches(' ') == name
                && seen.insert(folded)
                && (name == "DBNames" || name.starts_with("DBNames-Ext-")),
            "ambiguous DBNames census row: {name}"
        );
        if name != "DBNames" && name != "DBNames-Ext-1" {
            let suffix = name
                .strip_prefix("DBNames-Ext-")
                .context("invalid retained extension namespace prefix")?;
            let id =
                Uuid::parse_str(suffix).context("invalid retained extension namespace UUID")?;
            anyhow::ensure!(
                !id.is_nil() && id.to_string().eq_ignore_ascii_case(suffix),
                "invalid retained extension namespace identity"
            );
            other.try_reserve(1)?;
            other.push(parse(name)?);
        }
    }
    allocate_new_extension_names(&main, &system, &other, steps)
}
fn digest(b: &[u8]) -> String {
    hex_upper(&Sha256::digest(b))
}
fn assert_hash(
    sql: &mut String,
    table: &str,
    predicate: &str,
    column: &str,
    data: &[u8],
    extra: &str,
) {
    writeln!(sql,"IF (SELECT COUNT_BIG(*) FROM dbo.{table} WITH(UPDLOCK,HOLDLOCK) WHERE {predicate} AND DATALENGTH({column})={} AND HASHBYTES('SHA2_256',{column})=0x{} {extra})<>1 THROW 57500,N'Extension schema optimistic state changed',1;",data.len(),digest(data)).unwrap();
}

fn target_namespace_rows<'a>(
    state: &'a ExtensionRestructureState,
    name: &str,
) -> Result<Option<(&'a Param, &'a Param)>> {
    let version_name = format!("DBNamesVersion-{name}");
    let has_names = state.params.iter().any(|row| row.name == name);
    let has_version = state.params.iter().any(|row| row.name == version_name);
    match (has_names, has_version) {
        (false, false) => Ok(None),
        (true, true) => Ok(Some((param(state, name)?, param(state, &version_name)?))),
        _ => bail!("incomplete DBNames namespace for {name}"),
    }
}

fn guard_type_dependencies(
    phase: &mut String,
    fingerprint_name: &str,
    fingerprint: &[u8],
    extension_id: [u8; 16],
    other_extensions: &[ExtensionRegistrySnapshot],
) {
    writeln!(phase, "DECLARE @{fingerprint_name} varbinary(32)=({}); IF @{fingerprint_name} IS NULL OR @{fingerprint_name}<>0x{} THROW 57500,N'Main metadata changed before defined-type publication',1;",
        main_metadata_fingerprint_sql(true), hex_upper(fingerprint)).unwrap();
    writeln!(phase, "IF (SELECT COUNT_BIG(*) FROM dbo._ExtensionsInfo WITH(UPDLOCK,HOLDLOCK) WHERE _IDRRef<>0x{})<>{} THROW 57500,N'Other extension registry rows changed before defined-type publication',1;",
        hex_upper(&extension_id), other_extensions.len()).unwrap();
    for snapshot in other_extensions {
        assert_hash(
            phase,
            "_ExtensionsInfo",
            &format!(
                "_IDRRef=0x{} AND _Version=0x{}",
                hex_upper(&snapshot.extension_id),
                hex_upper(&snapshot.version)
            ),
            "_ExtensionZippedInfo",
            &snapshot.zipped_info,
            "",
        );
    }
}

fn guard_state(s: &ExtensionRestructureState, scope: &ServiceScope) -> String {
    let mut sql = String::from(
        "DECLARE @ExtSchemaLock int; EXEC @ExtSchemaLock=sys.sp_getapplock @Resource=N'ibcmd-rs:extension-schema',@LockMode='Exclusive',@LockOwner='Transaction',@LockTimeout=0; IF @ExtSchemaLock<0 THROW 57500,N'Extension schema lock unavailable',1;\n",
    );
    writeln!(sql,"IF (SELECT COUNT_BIG(*) FROM dbo.Params WITH(UPDLOCK,HOLDLOCK) WHERE FileName LIKE N'DBNames%' OR FileName=N'a07b62f0-1f01-484a-93d9-d42764cedac0.si')<>{} THROW 57500,N'Extension names row set changed',1;",s.params.len()).unwrap();
    for p in &s.params {
        assert_hash(
            &mut sql,
            "Params",
            &format!(
                "FileName=N'{}' AND PartNo={} AND DataSize={}",
                quote_string(&p.name),
                p.part,
                p.size
            ),
            "BinaryData",
            &p.data,
            "",
        );
    }
    writeln!(sql,"IF (SELECT COUNT_BIG(*) FROM dbo.SchemaStorage WITH(UPDLOCK,HOLDLOCK))<>{} THROW 57500,N'Extension schema row set changed',1;",s.schemas.len()).unwrap();
    for r in &s.schemas {
        assert_hash(
            &mut sql,
            "SchemaStorage",
            &format!("SchemaID={} AND Status={}", r.id, r.status),
            "CurrentSchema",
            &r.current,
            &format!(
                "AND NewGenCreated=0x{} AND NewGenDropped=0x{}",
                hex_upper(&r.created),
                hex_upper(&r.dropped)
            ),
        );
    }
    writeln!(sql,"IF (SELECT COUNT_BIG(*) FROM dbo._ExtensionsInfo ctx WITH(UPDLOCK,HOLDLOCK) WHERE {})<>1 THROW 57500,N'Extension global registry context changed',1;",scope.registry_predicate()).unwrap();
    writeln!(sql,"IF (SELECT COUNT_BIG(*) FROM dbo._ExtensionsRestruct WITH(UPDLOCK,HOLDLOCK) WHERE {})<>{} THROW 57500,N'Extension scoped service row set changed',1;",scope.predicate("_ExtensionsRestruct"),s.services.len()).unwrap();
    for (id, data, int, kind) in &s.services {
        assert_hash(
            &mut sql,
            "_ExtensionsRestruct",
            &format!(
                "_ExtDataID=0x{} AND _RestructDataInt={int} AND _RestructDataType={kind} AND {}",
                hex_upper(id),
                scope.predicate("_ExtensionsRestruct")
            ),
            "_RestructData",
            data,
            "",
        );
    }
    sql
}
fn replace_param(sql: &mut String, p: &Param, after: &[u8]) {
    if p.data == after {
        return;
    }
    writeln!(sql,"UPDATE dbo.Params SET BinaryData=0x{},DataSize={},Creation=DATEADD(year,2000,SYSUTCDATETIME()),Modified=DATEADD(year,2000,SYSUTCDATETIME()) WHERE FileName=N'{}' AND PartNo=0 AND DataSize={} AND HASHBYTES('SHA2_256',BinaryData)=0x{}; IF @@ROWCOUNT<>1 THROW 57505,N'Extension names publication lost race',1;",hex_upper(after),after.len(),quote_string(&p.name),p.size,digest(&p.data)).unwrap();
}

fn insert_extension_names_param(sql: &mut String, name: &str, payload: &[u8]) {
    let label = quote_string(name);
    writeln!(sql,
        "IF EXISTS(SELECT 1 FROM dbo.Params WITH(UPDLOCK,HOLDLOCK) WHERE FileName=N'{label}') THROW 57505,N'Extension names appeared after planning',1; INSERT dbo.Params(FileName,Creation,Modified,Attributes,DataSize,BinaryData,PartNo) VALUES(N'{label}',@FirstExtensionNamesStamp,@FirstExtensionNamesStamp,0,{},0x{},0); IF @@ROWCOUNT<>1 THROW 57505,N'Initial extension names publication lost race',1;",
        payload.len(), hex_upper(payload)
    ).unwrap();
    assert_hash(
        sql,
        "Params",
        &format!("FileName=N'{label}' AND PartNo=0"),
        "BinaryData",
        payload,
        "",
    );
}

struct TypeRouting {
    tables: Vec<String>,
    publication: String,
}

fn type_routing(
    change: &DefinedTypeChange,
    main: &MainTypeContext,
    objects: &[Object],
    names: &DbNames,
    s: &ExtensionRestructureState,
    scope: &ServiceScope,
) -> Result<TypeRouting> {
    let qualified = format!("cfg:CatalogRef.{}", change.catalog);
    anyhow::ensure!(
        !main.defined_type.members.contains(&qualified),
        "catalog reference already belongs to the base type: {qualified}"
    );
    let [catalog] = objects
        .iter()
        .filter(|object| object.kind == "Catalog" && object.name == change.catalog)
        .collect::<Vec<_>>()[..]
    else {
        bail!("expected a single catalog referenced by {qualified} in the extension");
    };
    anyhow::ensure!(
        !catalog.adopted()? && names.number_of(&catalog.uuid, "Reference").is_some(),
        "new defined-type reference requires a storage mapping for its own catalog"
    );
    let reference_type = Uuid::parse_str(
        &ObjectFacts::parse(&catalog.kind, &catalog.row)?
            .generated_type("Ref")?
            .type_id,
    )?;
    let main_schema = &s
        .schemas
        .iter()
        .find(|schema| schema.id == 0)
        .context("main schema is absent")?
        .current;
    let schema = DbSchema::parse(main_schema)?;
    let base_names = DbNames::parse_row(&param(s, "DBNames")?.data)?;
    let registry = Uuid::parse_str(&extension_namespace_prefix(scope.extension_id))?;
    let identity_id = registry.to_bytes_le();
    let [(.., identity, 0, 0)] = s
        .services
        .iter()
        .filter(|(key, ..)| key.as_slice() == identity_id)
        .collect::<Vec<_>>()[..]
    else {
        bail!("expected a single native service identity map for the extension");
    };
    let mut mapping = IdentityMap::parse(identity)?;
    mapping.add_expansion(
        change.adopted,
        change.base,
        main.defined_type.generated_type,
    )?;
    let context = ObjectDeltaContext::from_register_services(
        registry,
        s.services
            .iter()
            .filter(|(_, _, int, kind)| *int == 0 && *kind == 0)
            .map(|(_, data, _, _)| data.as_slice()),
    )?;
    let mut destinations = BTreeMap::from([(change.base, context.defined_type(reference_type)?)]);
    let mut tables = BTreeMap::new();
    for &(register, dimension) in &main.defined_type.dimensions {
        let table_number = base_names
            .number_of(&register.to_string(), "InfoRg")
            .context("dependent register lacks a DBNames table")?;
        let field_number = base_names
            .number_of(&dimension.to_string(), "Fld")
            .context("dependent dimension lacks a DBNames field")?;
        let logical = format!("InfoRg{table_number}");
        let field_name = format!("Fld{field_number}");
        let table = schema.named(&logical)?;
        let fields = table.fields()?;
        let [field] = fields
            .iter()
            .filter(|field| field.name == field_name)
            .collect::<Vec<_>>()[..]
        else {
            bail!("dependent dimension {field_name} is absent or ambiguous in {logical}");
        };
        let [tag, reference] = field.types.as_slice() else {
            bail!("{logical}/{field_name} does not have composite reference storage");
        };
        anyhow::ensure!(
            tag.tag == "E"
                && reference.tag == "R"
                && reference.reference.is_empty()
                && reference.k == 4
                && !field.nullable
                && table
                    .indexes()?
                    .iter()
                    .any(|index| index.unique && index.fields.contains(&field_name)),
            "{logical}/{field_name} is outside the measured composite dimension layout"
        );
        anyhow::ensure!(
            tables.insert(table_number, logical).is_none()
                && destinations
                    .insert(register, context.register(dimension, reference_type)?)
                    .is_none(),
            "two dependencies resolve to the same register or service identity"
        );
    }
    let mut publication = String::new();
    publish_service(
        &mut publication,
        scope,
        identity_id,
        0,
        Some(identity),
        &mapping.to_bytes(),
    );
    for (id, data) in destinations {
        let id = id.to_bytes_le();
        anyhow::ensure!(
            !s.services.iter().any(|(key, ..)| key.as_slice() == id),
            "defined-type service identity is already routed by an installed extension"
        );
        publish_service(&mut publication, scope, id, 0, None, &data);
    }
    Ok(TypeRouting {
        tables: tables.into_values().collect(),
        publication,
    })
}

struct RegistrationRouting {
    id: [u8; 16],
    table: String,
    payload: Vec<u8>,
}

fn catalogue_registration_routing(
    change: &RegistrationChange,
    main: &RegistrationContext,
    s: &ExtensionRestructureState,
    registry_id: Uuid,
    target_names: &DbNames,
    before_schema: &DbSchema,
) -> Result<RegistrationRouting> {
    anyhow::ensure!(
        target_names.number_of(&change.plan, "Node").is_some(),
        "the retained exchange plan has no extension node storage mapping"
    );
    let base_names = DbNames::parse_row(&param(s, "DBNames")?.data)?;
    let main_schema = DbSchema::parse(
        &s.schemas
            .iter()
            .find(|schema| schema.id == 0)
            .context("main schema is absent")?
            .current,
    )?;
    let catalogue = main.catalogue.to_string();
    let base_owner_number = base_names
        .number_of(&catalogue, "Reference")
        .context("exchange member lacks base catalogue storage")?;
    let number = base_names
        .number_of(&catalogue, RegistrationLayout::TABLE_KIND)
        .context("the catalogue has no existing base change-registration table")?;
    let table = format!("{}{number}", RegistrationLayout::TABLE_KIND);
    let expected_owner = format!("Reference{base_owner_number}");
    let queue_fields = main_schema.named(&table)?.fields()?;
    anyhow::ensure!(
        queue_fields.iter().any(|field| field.name == "ID"
            && field.types.len() == 1
            && field.types[0].reference == expected_owner),
        "change-registration table does not refer to the selected base catalogue"
    );
    let id = main.catalogue.to_bytes_le();
    anyhow::ensure!(
        !s.services.iter().any(|(key, ..)| key.as_slice() == id),
        "catalogue already has extension service rows in the selected scope"
    );
    let mut proof = None;
    for (key, body, data_int, data_type) in &s.services {
        if *data_int != RegistrationLayout::SERVICE_DATA_INT
            || *data_type != RegistrationLayout::SERVICE_DATA_TYPE
        {
            continue;
        }
        let peer = Uuid::from_bytes_le(key.as_slice().try_into().context("invalid service key")?);
        if !main.peers.contains(&peer) {
            continue;
        }
        let donor = CatalogRegistrationService::parse(body)
            .context("cannot read an existing catalogue registration in this exchange plan")?;
        if donor.registry_id() != registry_id {
            continue;
        }
        let peer_number = base_names
            .number_of(&peer.to_string(), RegistrationLayout::TABLE_KIND)
            .context("existing catalogue registration lacks its base storage mapping")?;
        let peer_table = format!("{}{peer_number}", RegistrationLayout::TABLE_KIND);
        let peer_base = main_schema
            .position(&peer_table)
            .context("peer queue is missing from main schema")?;
        let peer_ext = before_schema
            .position(&peer_table)
            .context("peer queue is missing from extension schema")?;
        anyhow::ensure!(
            donor.table_number() == peer_number
                && main_schema.tables()[peer_base] == before_schema.tables()[peer_ext],
            "existing catalogue registration disagrees with its extension schema"
        );
        let candidate = donor.for_table(number)?;
        anyhow::ensure!(
            proof.is_none_or(|previous| previous == candidate),
            "catalogue registration has ambiguous correlation identities"
        );
        proof = Some(candidate);
    }
    let payload = proof
        .context("no matching catalogue registration in the current exchange plan")?
        .to_bytes();
    Ok(RegistrationRouting { id, table, payload })
}

fn publish_service(
    sql: &mut String,
    scope: &ServiceScope,
    id: [u8; 16],
    data_type: i64,
    before: Option<&[u8]>,
    data: &[u8],
) {
    let key = hex_upper(&id);
    let payload = hex_upper(data);
    let predicate = scope.predicate("_ExtensionsRestruct");
    if let Some(before) = before {
        writeln!(sql,"UPDATE dbo._ExtensionsRestruct SET _RestructData=0x{payload} WHERE _ExtDataID=0x{key} AND _RestructDataInt=0 AND _RestructDataType={data_type} AND DATALENGTH(_RestructData)={} AND HASHBYTES('SHA2_256',_RestructData)=0x{} AND {predicate}; IF @@ROWCOUNT<>1 THROW 57505,N'Extension service row changed before publication',1;",before.len(),digest(before)).unwrap();
    } else {
        writeln!(sql,"IF EXISTS(SELECT 1 FROM dbo._ExtensionsRestruct WITH(UPDLOCK,HOLDLOCK) WHERE _ExtDataID=0x{key} AND {predicate}) THROW 57505,N'Extension service row appeared after planning',1; INSERT dbo._ExtensionsRestruct(_ExtDataID,_RestructData,_RestructDataInt,_RestructDataType{}) SELECT 0x{key},0x{payload},0,{data_type}{} FROM dbo._ExtensionsInfo ctx WITH(UPDLOCK,HOLDLOCK) WHERE {}; IF @@ROWCOUNT<>1 THROW 57505,N'Extension service row context copy lost race',1;",scope.insert_columns(),scope.insert_values(),scope.registry_predicate()).unwrap();
    }
    assert_hash(
        sql,
        "_ExtensionsRestruct",
        &format!(
            "_ExtDataID=0x{key} AND _RestructDataInt=0 AND _RestructDataType={data_type} AND {predicate}"
        ),
        "_RestructData",
        data,
        "",
    );
}

fn identity_service_row(
    state: &ExtensionRestructureState,
    extension_id: [u8; 16],
) -> Result<Option<&[u8]>> {
    let registry = Uuid::parse_str(&extension_namespace_prefix(extension_id))?;
    let identity_id = registry.to_bytes_le();
    let mut rows = state
        .services
        .iter()
        .filter(|(key, ..)| key.as_slice() == identity_id);
    match (rows.next(), rows.next()) {
        (None, None) => Ok(None),
        (Some((_, payload, 0, 0)), None) => Ok(Some(payload.as_slice())),
        _ => bail!("ambiguous registry identity service row"),
    }
}

fn reference_tables(
    s: &ExtensionRestructureState,
    objects: &[Object],
    names: &DbNames,
    extension_id: [u8; 16],
    proposed_identities: Option<&IdentityMap>,
    field_changes: &[adopted_fields::Change],
) -> Result<RefTables> {
    let p = param(s, "a07b62f0-1f01-484a-93d9-d42764cedac0.si")?;
    let text = inflate(&p.data).unwrap_or_else(|_| p.data.clone());
    let cached = NamesTables::parse(&text)?;
    let mut refs = RefTables::build(&cached);
    let mut aliases = Vec::new();
    for o in objects
        .iter()
        .filter(|o| matches!(o.kind.as_str(), "Catalog" | "Document" | "Enum"))
    {
        let facts = ObjectFacts::parse(&o.kind, &o.row)?;
        if let Some(n) = names.number_of(&o.uuid, o.table_kind()) {
            refs = refs.with_table(
                &o.uuid,
                &facts.generated_type("Ref")?.type_id,
                &format!("{}{n}", o.table_kind()),
            );
        } else if o.adopted()? {
            let label = o.label();
            let id = Uuid::parse_str(&o.uuid)?;
            // Only opt into the richer alias when its field route proved the
            // same base object. Retained adoptions can carry unrelated controls.
            let adoption = if field_changes
                .iter()
                .any(|field| field.proves_catalogue_reference(id))
            {
                Some(IdentityAdoption::identity(o, &label)?)
            } else {
                IdentityAdoption::classify(o, &label).ok()
            };
            if let Some(adoption) = adoption {
                aliases.push((adoption, facts.generated_type("Ref")?.type_id.clone()));
            }
        }
    }
    let mut active_identities = None;
    if proposed_identities.is_none()
        && !aliases.is_empty()
        && let Some(payload) = identity_service_row(s, extension_id)?
    {
        // An unmodeled native map cannot prove an alias. An object using that
        // type will still fail the ordinary field admission check.
        active_identities = IdentityMap::parse(payload).ok();
    }
    if !aliases.is_empty()
        && let Some(identities) = proposed_identities.or(active_identities.as_ref())
    {
        let base_names = DbNames::parse_row(&param(s, "DBNames")?.data)?;
        for (adoption, reference) in aliases {
            if !identities.contains_adoption(adoption.adopted, adoption.base) {
                continue;
            }
            let base_id = adoption.base.to_string();
            let allocation = allocated_adoption_table(&base_names, &adoption)?;
            let table = format!("{}{allocation}", adoption.table_kind);
            let mut cached_entries = cached
                .entries
                .iter()
                .filter(|entry| entry.object.eq_ignore_ascii_case(&base_id));
            anyhow::ensure!(
                cached_entries
                    .next()
                    .and_then(|entry| entry.table.as_ref())
                    .is_some_and(|entry| entry.sql == table && entry.number == allocation)
                    && cached_entries.next().is_none()
                    && refs
                        .get(&reference)
                        .is_none_or(|existing| existing == table),
                "{}: published adoption conflicts with its base reference table",
                adoption.path
            );
            refs = refs.with_table(&adoption.adopted.to_string(), &reference, &table);
        }
    }
    Ok(refs)
}

fn allocated_adoption_table(names: &DbNames, adoption: &IdentityAdoption) -> Result<u64> {
    allocated_base_table(names, adoption.base, &adoption.table_kind, &adoption.path)
}

fn allocated_base_table(names: &DbNames, base: Uuid, kind: &str, path: &str) -> Result<u64> {
    let base_id = base.to_string();
    let mut matching = names
        .entries_of(&base_id)
        .filter(|entry| entry.kind == kind);
    let entry = matching
        .next()
        .with_context(|| format!("{path}: base metadata has no allocated table"))?;
    anyhow::ensure!(
        entry.number > 0
            && entry.number <= names.max
            && matching.next().is_none()
            && names
                .entries
                .iter()
                .filter(|candidate| {
                    candidate.kind == entry.kind && candidate.number == entry.number
                })
                .count()
                == 1,
        "{path}: base table allocation is ambiguous"
    );
    Ok(entry.number)
}

fn require_code_only_active_extension(
    base: &Path,
    objects: &[Object],
    s: &ExtensionRestructureState,
    extension_id: [u8; 16],
) -> Result<()> {
    let cfg = MetadataXml::parse(&std::fs::read(base.join("Configuration.xml"))?)?;
    let children = cfg
        .object()?
        .child("ChildObjects")
        .context("active configuration child list is absent")?;
    for child in &children.children {
        anyhow::ensure!(
            matches!(child.name.as_str(), "Language" | "Catalog" | "Enum")
                || crate::mssql_extension_tree_load::is_tableless_root_child(&child.name),
            "active extension descriptor {} has unproven storage; refusing to create a fresh DBNames namespace",
            child.name
        );
    }
    let mut expected_adoptions = Vec::new();
    for object in objects {
        anyhow::ensure!(
            object.adopted()?,
            "active extension object {} owns storage; refusing to create a fresh DBNames namespace",
            object.label()
        );
        let adoption = IdentityAdoption::classify(object, &object.label()).context(
            "active extension adoption has unproven storage; refusing to create a fresh DBNames namespace",
        )?;
        expected_adoptions.push((adoption.adopted, adoption.base));
    }
    let installed = identity_service_row(s, extension_id)?
        .map(IdentityMap::parse)
        .transpose()?
        .unwrap_or_else(IdentityMap::empty);
    anyhow::ensure!(
        installed.matches_childless_adoptions(&expected_adoptions),
        "active extension service identities do not prove a code-only DBNames namespace"
    );
    Ok(())
}
fn common(root: &Path, image: &StorageImage) -> Result<CommonAttributes> {
    let doc = MetadataXml::parse(&std::fs::read(root.join("Configuration.xml"))?)?;
    let children = doc
        .object()?
        .child("ChildObjects")
        .context("configuration child list missing")?;
    let mut order = Vec::new();
    let mut descriptors = BTreeMap::new();
    let rows = bytes(image);
    for c in children.children_named("CommonAttribute") {
        let d = MetadataXml::parse(&std::fs::read(
            root.join("CommonAttributes")
                .join(format!("{}.xml", c.text.trim())),
        )?)?;
        let uuid = id(d.object()?)?;
        let packed = rows
            .get(&uuid)
            .context("common attribute descriptor missing")?;
        let raw = inflate(packed).unwrap_or_else(|_| packed.clone());
        descriptors.insert(uuid.clone(), parse_row(&raw)?);
        order.push(uuid);
    }
    CommonAttributes::from_rows(&order, &|uuid| descriptors.get(uuid).cloned())
}
fn table_entry(
    o: &Object,
    names: &DbNames,
    refs: &RefTables,
    context: &DescriptorContext,
    common: &CommonAttributes,
) -> Result<Brace> {
    if o.kind == "Constant" {
        anyhow::ensure!(
            common.applying(&o.uuid).is_empty(),
            "{} applies extension common attributes to a constant",
            o.label()
        );
        let table = names
            .number_of(&o.uuid, "Const")
            .context("constant has no table allocation")?;
        let field = names
            .number_of(&o.uuid, "Fld")
            .context("constant has no value field allocation")?;
        let value = Member {
            uuid: o.uuid.clone(),
            name: o.name.clone(),
            synonyms: vec![],
            pattern: crate::metadata_model::types::type_pattern(
                o.properties()?.child("Type"),
                context,
            )?,
            usage: None,
            indexing: None,
        };
        let fields = attribute_types(&value, refs)?;
        let [ty] = fields.as_slice() else {
            bail!("{} has an unmeasured compound constant type", o.label());
        };
        anyhow::ensure!(
            matches!(ty.tag.as_str(), "L" | "N" | "S")
                || (ty.tag == "R"
                    && ty.k == 3
                    && (ty.reference.starts_with("Reference") || ty.reference.starts_with("Enum"))),
            "{} has an unmeasured constant value type",
            o.label()
        );
        return Ok(ibcmd_restructure::schema::constant_entry(
            table,
            field,
            ty.clone(),
        ));
    }
    if o.kind == "ScheduledJob" {
        return Ok(ibcmd_restructure::scheduled_jobs::table_entry(
            names
                .number_of(&o.uuid, JobsLayout::TABLE_KIND)
                .context("scheduled job has no DBNames entry")?,
        ));
    }
    if o.kind == "InformationRegister" {
        if !common.applying(&o.uuid).is_empty() {
            bail!(
                "{} has unmodeled extension common-attribute contributions",
                o.label()
            );
        }
        return information_register_entry(o, names, refs, context);
    }
    let facts = ObjectFacts::parse(&o.kind, &o.row)?;
    let members = Members::parse(&o.kind, &o.row)?;
    main_entry(&EntryInput {
        kind: Kind::parse(&o.kind)?,
        facts: &facts,
        members: &members,
        names,
        refs,
        common,
    })
}
fn list(items: Vec<Brace>) -> Brace {
    let mut v = vec![Brace::atom(items.len())];
    v.extend(items);
    Brace::List(v)
}
fn information_register_entry(
    o: &Object,
    names: &DbNames,
    refs: &RefTables,
    context: &DescriptorContext,
) -> Result<Brace> {
    validate_new(o)?;
    let number = names
        .number_of(&o.uuid, "InfoRg")
        .context("register has no DBNames entry")?;
    let mut fields = Vec::new();
    let mut dims = Vec::new();
    for child in o.fields() {
        let p = child
            .child("Properties")
            .context("register member has no properties")?;
        let uuid = id(child)?;
        let field = format!(
            "Fld{}",
            names
                .number_of(&uuid, "Fld")
                .context("register field has no DBNames entry")?
        );
        let member = Member {
            uuid,
            name: p.child_text("Name").unwrap_or_default().into(),
            synonyms: vec![],
            pattern: crate::metadata_model::types::type_pattern(p.child("Type"), context)?,
            usage: None,
            indexing: Some(0),
        };
        fields.push(FieldEntry::new(&field, false, attribute_types(&member, refs)?).to_brace());
        if child.name == "Dimension" {
            dims.push(field);
        }
    }
    let mut indexes = vec![
        IndexEntry {
            name: "ByDims".into(),
            unique: true,
            fields: dims.clone(),
            clustered: true,
        }
        .to_brace(),
    ];
    if let Some(dimension) = indexed_dimension(o)? {
        let field = names
            .number_of(&dimension, "Fld")
            .context("indexed dimension lacks its field number")?;
        let index = names
            .number_of(&dimension, "ByDims")
            .context("indexed dimension lacks its ByDims number")?;
        let leading = format!("Fld{field}");
        let position = dims
            .iter()
            .position(|f| f == &leading)
            .context("indexed field is outside the dimension key")?;
        dims[..=position].rotate_right(1);
        indexes.push(
            IndexEntry {
                name: format!("ByDims{index}"),
                unique: true,
                fields: dims,
                clustered: false,
            }
            .to_brace(),
        );
    }
    register_table(number, fields, indexes)
}

fn register_table(number: u64, fields: Vec<Brace>, indexes: Vec<Brace>) -> Result<Brace> {
    use ibcmd_restructure::schema::{declared_indexes, declared_indexes_lossless, table_columns};
    let entry = Brace::List(vec![
        Brace::str(format!("InfoRg{number}")),
        Brace::str("N"),
        Brace::atom(number),
        Brace::str(""),
        list(fields),
        list(vec![]),
        list(indexes),
        Brace::num(1),
        Brace::str("S"),
        list(vec![]),
        list(vec![]),
        Brace::str(""),
        Brace::num(0),
        Brace::num(0),
    ]);
    let view = TableView::new(&entry)?;
    let keys = declared_indexes_lossless(&view, None)?;
    // The general physical adapter can shorten a wide key and drop its
    // uniqueness. A register must retain the complete dimension identity.
    anyhow::ensure!(
        declared_indexes(&view, None)? == keys,
        "extension register would lose a physical key column or uniqueness"
    );
    for column in table_columns(&view, None)? {
        if column.sql_type.is_unbounded()
            && keys.iter().any(|key| key.columns.contains(&column.name))
        {
            bail!("extension register key contains an unbounded column");
        }
    }
    Ok(entry)
}

fn allocation_steps(
    old: &[Object],
    new: &[Object],
    changed: &BTreeSet<String>,
) -> Result<Vec<NameStep>> {
    let old_ids: BTreeSet<_> = old.iter().map(|o| o.uuid.as_str()).collect();
    let created: Vec<_> = new
        .iter()
        .filter(|o| !old_ids.contains(o.uuid.as_str()) && changed.contains(&o.uuid))
        .collect();
    let mut steps = Vec::new();
    let alloc = |o: &Object, kind: &str| {
        NameStep::Allocate(NameRequest {
            uuid: o.uuid.clone(),
            kind: kind.into(),
        })
    };
    for o in created.iter().filter(|o| o.kind == "Constant") {
        steps.extend([alloc(o, "Const"), alloc(o, "Fld")]);
    }
    for o in created.iter().filter(|o| o.kind == "Catalog") {
        steps.push(alloc(o, "Reference"));
    }
    for o in created.iter().filter(|o| o.kind == "Catalog") {
        for uuid in o.field_ids()? {
            steps.push(NameStep::Allocate(NameRequest {
                uuid,
                kind: "Fld".into(),
            }));
        }
    }
    for o in created.iter().filter(|o| o.kind == "InformationRegister") {
        steps.push(alloc(o, "InfoRg"));
        for uuid in o.field_ids()? {
            steps.push(NameStep::Allocate(NameRequest {
                uuid,
                kind: "Fld".into(),
            }));
        }
        if let Some(uuid) = indexed_dimension(o)? {
            steps.push(NameStep::Allocate(NameRequest {
                uuid,
                kind: "ByDims".into(),
            }));
        }
    }
    for o in created.iter().filter(|o| o.kind == "Enum") {
        steps.push(alloc(o, "Enum"));
    }
    for kind in ["Catalog", "ScheduledJob", "Document", "InformationRegister"] {
        for o in new
            .iter()
            .filter(|o| o.kind == kind && changed.contains(&o.uuid))
        {
            if !old_ids.contains(o.uuid.as_str()) {
                match kind {
                    "Catalog" => steps.push(NameStep::ReserveCatalog),
                    "ScheduledJob" => steps.push(alloc(o, JobsLayout::TABLE_KIND)),
                    "InformationRegister" => {} // Allocated with its dimensions above.
                    _ => bail!("new documents are not a measured extension transition"),
                }
                continue;
            }
            let before = old
                .iter()
                .find(|n| n.uuid == o.uuid)
                .context("changed object missing before")?;
            let before: BTreeSet<_> = before.field_ids()?.into_iter().collect();
            for uuid in o
                .field_ids()?
                .into_iter()
                .filter(|uuid| !before.contains(uuid))
            {
                steps.push(NameStep::Allocate(NameRequest {
                    uuid,
                    kind: "Fld".into(),
                }));
            }
        }
    }
    Ok(steps)
}

// This is a separate request, not an IF around modern syntax in the same
// batch: old servers must return a precise refusal before parsing STRING_AGG
// or SQL2016 catalog columns. ProductVersion is readable on older servers.
fn with_structural_sql_capability<T>(
    database: &str,
    mut query: impl FnMut(&str) -> Result<Vec<crate::sql::SqlRow>>,
    next: impl FnOnce() -> Result<T>,
) -> Result<T> {
    fn scalar(rows: Vec<crate::sql::SqlRow>, label: &str) -> Result<crate::sql::SqlValue> {
        let [row] = rows.as_slice() else {
            bail!("extension restructuring requires one unambiguous {label} result");
        };
        if row.result_set != 0 || row.values.len() != 1 || row.value(0)?.is_null() {
            bail!("extension restructuring requires known {label}");
        }
        Ok(row.value(0)?.clone())
    }
    let version = scalar(
        query("SELECT CONVERT(nvarchar(128), SERVERPROPERTY(N'ProductVersion'))")?,
        "SQL ProductVersion",
    )?;
    let text = version
        .as_str()
        .context("extension restructuring requires a textual SQL ProductVersion")?;
    let parts = text
        .trim()
        .split('.')
        .map(str::parse::<u32>)
        .collect::<std::result::Result<Vec<_>, _>>()
        .context("extension restructuring cannot parse SQL ProductVersion")?;
    if parts.len() != 4 || parts[0] < 14 {
        bail!(
            "extension restructuring requires SQL Server 2017 (major14) or later for ordered STRING_AGG and catalog checks; observed {text:?}"
        );
    }
    let compatibility = scalar(
        query(&format!(
            "SELECT CONVERT(int, compatibility_level) FROM sys.databases WHERE name=N'{}'",
            quote_string(database)
        ))?,
        "target database compatibility_level",
    )?;
    let compatibility = compatibility.as_i64().context(
        "extension restructuring requires an integer target database compatibility_level",
    )?;
    if compatibility < 110 {
        bail!(
            "extension restructuring requires target database compatibility_level >=110 for STRING_AGG WITHIN GROUP; observed {compatibility}"
        );
    }
    next()
}

/// The configinfo format measured for structural writes on this exact build.
pub(crate) fn measured_storage_format(profile: MssqlNativePlatformProfile) -> Result<u32> {
    match profile {
        MssqlNativePlatformProfile::Platform8_3_27_2214 => Ok(80_327),
        MssqlNativePlatformProfile::Platform8_5_1_1150 => Ok(80_501),
        _ => bail!(
            "extension restructuring is not measured for {}",
            profile.id()
        ),
    }
}

/// Classify a stage before data/schema writes. `None` proves only that no
/// SQL schema/data update was planned, not that a prior source refusal is safe.
pub(crate) fn prepare(
    sql: &SqlExec,
    database: &str,
    profile: MssqlNativePlatformProfile,
    extension_id: [u8; 16],
    active: &StorageImage,
    stage: &ExtensionStagePlan,
) -> Result<Option<ExtensionRestructurePlan>> {
    measured_storage_format(profile)?;
    let version = crate::platform::for_native_profile(profile)?.xml_version();
    let proposed = crate::mssql_extension_tree_load::stage_image(active, stage)?;
    let scratch = Scratch::new()?;
    let base = scratch.0.join("before");
    let next = scratch.0.join("after");
    for (image, dir) in [(active, &base), (&proposed, &next)] {
        let r = crate::mssql_dump::extension::export_extension_image_to_source(
            image,
            dir,
            version,
            Some(crate::mssql_dump::extension::base_index_provider(
                sql, database, version,
            )),
        )?;
        if r.storage.failed != 0 || r.storage.opaque != 0 {
            bail!("extension schema update cannot classify an incomplete source export");
        }
    }
    crate::mssql_extension_tree_load::require_structural_root_correspondence(&base, &next)?;
    let old = objects(&base, active)?;
    let new = objects(&next, &proposed)?;
    let transition = classify(&base, &next, &old, &new)?;
    if transition.is_empty() {
        return Ok(None);
    }
    with_structural_sql_capability(
        database,
        |query| {
            sql.client()
                .context("extension restructuring requires the built-in SQL client")?
                .query_rows(query, &[])
        },
        || {
            let s = state(sql, database, extension_id)?;
            let main = if let Some(change) = &transition.defined_type {
                anyhow::ensure!(
                    profile == MssqlNativePlatformProfile::Platform8_3_27_2214,
                    "defined-type expansion is measured only on platform 8.3.27.2214"
                );
                let metadata_fingerprint = main_metadata_fingerprint(sql, database)?;
                let defined_type = crate::mssql_dump::extension::read_base_defined_type(
                    sql,
                    database,
                    change.base,
                )?;
                anyhow::ensure!(
                    main_metadata_fingerprint(sql, database)? == metadata_fingerprint,
                    "main metadata changed during the defined-type dependency scan"
                );
                let references = [
                    change.base.to_string(),
                    defined_type.generated_type.to_string(),
                    change.adopted_generated_type.to_string(),
                ];
                for (label, image) in [
                    ("active selected extension", active),
                    ("proposed selected extension", &proposed),
                ] {
                    reject_unmodeled_type_uses(
                        label,
                        extension_descriptor_payloads(image),
                        &references,
                        &[change.adopted],
                    )?;
                }
                let other_extensions =
                    check_other_extensions_for(sql, database, extension_id, &references[..2])?;
                Some(MainTypeContext {
                    defined_type,
                    metadata_fingerprint,
                    other_extensions,
                })
            } else {
                None
            };
            let owned = if transition.owned_types.is_empty() {
                None
            } else {
                anyhow::ensure!(
                    profile == MssqlNativePlatformProfile::Platform8_3_27_2214,
                    "owned defined-type expansion is measured only on platform 8.3.27.2214"
                );
                Some(owned_types::read_proof(
                    sql,
                    database,
                    owned_types::ProofInput {
                        changes: &transition.owned_types,
                        source: &base,
                        proposed_source: &next,
                        active,
                        proposed: &proposed,
                        objects: &old,
                        state: &s,
                        extension_id,
                        version,
                    },
                )?)
            };
            let registration = transition
                .catalogue_registration
                .as_ref()
                .map(|change| {
                    anyhow::ensure!(
                        profile == MssqlNativePlatformProfile::Platform8_3_27_2214,
                        "catalogue registration relocation is measured only on platform 8.3.27.2214"
                    );
                    read_registration_context(change, sql, database, version)
                })
                .transpose()?;
            let identity_adoptions = if transition.identity_adoptions.is_empty() {
                None
            } else {
                anyhow::ensure!(
                    profile == MssqlNativePlatformProfile::Platform8_3_27_2214
                        || (profile == MssqlNativePlatformProfile::Platform8_5_1_1150
                            && transition
                                .identity_adoptions
                                .iter()
                                .all(|a| a.register.is_some())),
                    "initial childless adoption is measured only on platform 8.3.27.2214"
                );
                Some(prove_identity_adoptions(
                    &transition.identity_adoptions,
                    sql,
                    database,
                    version,
                )?)
            };
            let adopted_fields = if transition.adopted_fields.is_empty() {
                None
            } else {
                anyhow::ensure!(
                    profile == MssqlNativePlatformProfile::Platform8_3_27_2214,
                    "adopted field storage is measured only on platform 8.3.27.2214"
                );
                Some(adopted_fields::prove(
                    &transition.adopted_fields,
                    sql,
                    database,
                    version,
                    &ServiceScope::from_schemas(&s.schemas, extension_id)?,
                )?)
            };
            let plan = plan_with_main_context(
                &base,
                &next,
                active,
                &proposed,
                extension_id,
                &s,
                PlanningContext {
                    adopted_type: main.as_ref(),
                    owned_types: owned.as_ref(),
                    registration: registration.as_ref(),
                    identity_adoptions: identity_adoptions.as_ref(),
                    adopted_fields: adopted_fields.as_ref(),
                    measured_8_3_27_storage: profile
                        == MssqlNativePlatformProfile::Platform8_3_27_2214,
                },
            )?;
            if let Some(admission) = plan.as_ref().and_then(|plan| plan.admission_sql.as_ref()) {
                sql.client()
                    .context("extension schema preflight requires the built-in SQL client")?
                    .query_rows(
                        &format!(
                            "USE {}; SET NOCOUNT ON;\n{admission}",
                            quote_ident(database)?
                        ),
                        &[],
                    )
                    .context("extension schema physical preflight failed before staging")?;
            }
            Ok(plan)
        },
    )
}

/// Plan an already exported and fully validated pair without database access.
/// This boundary is also consumed by platform-proven Coverage regressions.
pub fn plan_from_source_trees(
    base: &Path,
    next: &Path,
    active: &StorageImage,
    proposed: &StorageImage,
    extension_id: [u8; 16],
    s: &ExtensionRestructureState,
) -> Result<Option<ExtensionRestructurePlan>> {
    plan_with_main_context(
        base,
        next,
        active,
        proposed,
        extension_id,
        s,
        PlanningContext::default(),
    )
}

/// Offline counterpart of the exact-build MSSQL planner for paired fixtures.
/// This computes a plan only. Live callers must still validate the registered
/// platform, storage and extension state before staging anything.
pub fn plan_from_source_trees_for_profile(
    base: &Path,
    next: &Path,
    active: &StorageImage,
    proposed: &StorageImage,
    extension_id: [u8; 16],
    s: &ExtensionRestructureState,
    profile: MssqlNativePlatformProfile,
) -> Result<Option<ExtensionRestructurePlan>> {
    plan_with_main_context(
        base,
        next,
        active,
        proposed,
        extension_id,
        s,
        PlanningContext {
            measured_8_3_27_storage: profile == MssqlNativePlatformProfile::Platform8_3_27_2214,
            ..PlanningContext::default()
        },
    )
}

#[derive(Default)]
struct PlanningContext<'a> {
    adopted_type: Option<&'a MainTypeContext>,
    owned_types: Option<&'a owned_types::Proof>,
    registration: Option<&'a RegistrationContext>,
    identity_adoptions: Option<&'a IdentityAdoptionProof>,
    adopted_fields: Option<&'a adopted_fields::Proof>,
    measured_8_3_27_storage: bool,
}

fn plan_with_main_context(
    base: &Path,
    next: &Path,
    active: &StorageImage,
    proposed: &StorageImage,
    extension_id: [u8; 16],
    s: &ExtensionRestructureState,
    context: PlanningContext<'_>,
) -> Result<Option<ExtensionRestructurePlan>> {
    crate::mssql_extension_tree_load::require_structural_root_correspondence(base, next)?;
    let old = objects(base, active)?;
    let new = objects(next, proposed)?;
    let transition = classify(base, next, &old, &new)?;
    if transition.is_empty() {
        return Ok(None);
    }
    let adds_adopted_object = transition
        .adopted_fields
        .iter()
        .any(adopted_fields::Change::adds_adoption);
    if !transition.adopted_fields.is_empty() {
        anyhow::ensure!(
            transition.defined_type.is_none()
                && transition.owned_types.is_empty()
                && transition.catalogue_registration.is_none(),
            "adopted fields combined with another structural transition has no measured route"
        );
    }
    let adoptions = if transition.identity_adoptions.is_empty() && !adds_adopted_object {
        None
    } else {
        anyhow::ensure!(
            transition.defined_type.is_none()
                && transition.owned_types.is_empty()
                && transition.catalogue_registration.is_none(),
            "publishing identity adoptions with type changes or queue relocation has no measured route"
        );
        if !transition.identity_adoptions.is_empty() {
            context
                .identity_adoptions
                .context("identity adoption requires matching active base metadata")?;
        }
        if transition.objects.is_empty() && transition.adopted_fields.is_empty() {
            return plan_identity_adoptions(
                &transition.identity_adoptions,
                extension_id,
                s,
                context
                    .identity_adoptions
                    .expect("verified identity adoption"),
            )
            .map(Some);
        }
        let mut publication =
            prepare_adoption_publication(&transition.identity_adoptions, extension_id, s)?;
        for field in &transition.adopted_fields {
            field.add_adoptions(&mut publication.identities)?;
        }
        Some(publication)
    };
    let changed: BTreeSet<_> = transition.objects.into_iter().collect();
    for register in new
        .iter()
        .filter(|n| n.kind == "InformationRegister" && changed.contains(&n.uuid))
    {
        if indexed_dimension(register)?.is_some() {
            anyhow::ensure!(
                context.measured_8_3_27_storage && !old.iter().any(|o| o.uuid == register.uuid),
                "{} has unmeasured field indexing for this platform or update",
                register.label()
            );
        }
    }
    if s.schemas
        .iter()
        .any(|r| r.status != 100 || r.created != EMPTY_GENERATION || r.dropped != EMPTY_GENERATION)
    {
        bail!("extension schema update requires idle schema generations");
    }
    let schema = s
        .schemas
        .iter()
        .find(|r| r.id == 1)
        .context("extension schema row 1 is absent")?;
    let before_schema = DbSchema::parse(&schema.current)?;
    let target_name = format!("DBNames-Ext-{}", extension_namespace_prefix(extension_id));
    let system_name = "DBNames-Ext-1";
    let target = target_namespace_rows(s, &target_name)?;
    let system = param(s, system_name)?;
    let mut steps = allocation_steps(&old, &new, &changed)?;
    steps.extend(
        transition
            .adopted_fields
            .iter()
            .map(adopted_fields::Change::allocate),
    );
    let names = if let Some((row, _)) = target {
        DbNames::parse_row(&row.data)?
    } else {
        anyhow::ensure!(
            context.measured_8_3_27_storage && !steps.is_empty(),
            "initial physical extension storage requires a measured profile and a new allocation"
        );
        require_code_only_active_extension(base, &old, s, extension_id)?;
        DbNames {
            max: 0,
            entries: vec![],
        }
    };
    let system_names = DbNames::parse_row(&system.data)?;
    let (new_names, new_system) = if target.is_some() {
        let all = s
            .params
            .iter()
            .filter(|p| p.name == "DBNames" || p.name.starts_with("DBNames-Ext-"))
            .map(|p| DbNames::parse_row(&p.data).map(|n| n.max))
            .collect::<Result<Vec<_>>>()?;
        allocate_extension_names(&names, &system_names, &all, &steps)?
    } else {
        allocate_fresh_namespace(s, &steps)?
    };
    let field_routes = if transition.adopted_fields.is_empty() {
        Vec::new()
    } else {
        let proof = context
            .adopted_fields
            .context("adopted fields require verified active base metadata")?;
        adopted_fields::route(
            &transition.adopted_fields,
            &old,
            &new,
            &changed,
            s,
            extension_id,
            adoptions
                .as_ref()
                .map(|publication| &publication.identities),
            &names,
            &new_names,
            &before_schema,
            proof,
        )?
    };
    let refs = reference_tables(
        s,
        &new,
        &new_names,
        extension_id,
        adoptions
            .as_ref()
            .map(|publication| &publication.identities),
        &transition.adopted_fields,
    )?;
    let old_context = DescriptorContext::new(
        base,
        MetadataXml::parse(&std::fs::read(base.join("Configuration.xml"))?)?
            .version()
            .unwrap_or("2.20"),
    )?;
    let new_context = DescriptorContext::new(
        next,
        MetadataXml::parse(&std::fs::read(next.join("Configuration.xml"))?)?
            .version()
            .unwrap_or("2.20"),
    )?;
    let common = common(base, active)?;
    let mut changes = Vec::new();
    let mut deferred = Vec::new();
    let mut job_changes = Vec::new();
    let mut enums = Vec::new();
    let mut new_constants = BTreeSet::new();
    let mut updates_register = false;
    let mut labels = Vec::new();
    for n in new.iter().filter(|n| changed.contains(&n.uuid)) {
        labels.push(n.label());
        let o = old.iter().find(|o| o.uuid == n.uuid);
        if n.kind == "Constant" && o.is_none() {
            anyhow::ensure!(
                context.measured_8_3_27_storage,
                "new constant storage is measured only on platform 8.3.27.2214"
            );
            let number = new_names
                .number_of(&n.uuid, "Const")
                .context("new constant has no allocated table")?;
            new_constants.insert(format!("_Const{number}"));
        }
        if n.kind == "ScheduledJob" {
            if o.is_none() {
                job_changes.push(TableChange {
                    before: None,
                    after: table_entry(n, &new_names, &refs, &new_context, &common)?,
                });
            }
            continue;
        }
        if n.kind == "Enum" {
            if o.is_none() {
                anyhow::ensure!(
                    context.measured_8_3_27_storage,
                    "new enumeration storage is measured only on platform 8.3.27.2214"
                );
                let number = new_names
                    .number_of(&n.uuid, "Enum")
                    .context("new enumeration has no allocated table")?;
                changes.push(TableChange {
                    before: None,
                    after: ibcmd_restructure::schema::enumeration_entry(number),
                });
            }
            enums.push((o, n));
            continue;
        }
        if let Some(o) = o {
            if o.field_ids()? == n.field_ids()? {
                continue;
            }
            if n.kind == "InformationRegister" {
                anyhow::ensure!(
                    context.measured_8_3_27_storage,
                    "register resource updates are measured only on platform 8.3.27.2214"
                );
                updates_register = true;
            }
            let before = table_entry(o, &names, &refs, &old_context, &common)?;
            let name = TableView::new(&before)?.name().to_owned();
            let stored = before_schema.tables()[before_schema
                .position(&name)
                .with_context(|| format!("stored extension table {name} missing"))?]
            .clone();
            if stored != before {
                bail!(
                    "stored {} schema does not match the typed metadata model",
                    o.label()
                );
            }
            deferred.push(TableChange {
                before: Some(stored),
                after: table_entry(n, &new_names, &refs, &new_context, &common)?,
            });
        } else {
            changes.push(TableChange {
                before: None,
                after: table_entry(n, &new_names, &refs, &new_context, &common)?,
            });
        }
    }
    let has_own_schema_changes =
        !(changes.is_empty() && deferred.is_empty() && enums.is_empty() && job_changes.is_empty());
    if !has_own_schema_changes
        && field_routes.is_empty()
        && adoptions.is_none()
        && transition.defined_type.is_none()
        && transition.owned_types.is_empty()
        && transition.catalogue_registration.is_none()
    {
        return Ok(None);
    }
    // The platform moves this unchanged system definition before rebuilt own
    // objects; preserving its rows avoids changing unrelated history data.
    if has_own_schema_changes && let Some(i) = before_schema.position("DataHistoryMetadataExt") {
        let entry = before_schema.tables()[i].clone();
        changes.push(TableChange {
            before: Some(entry.clone()),
            after: entry,
        });
    }
    changes.extend(deferred);
    changes.extend(job_changes);
    for (_, n) in enums.iter().filter(|(before, _)| before.is_some()) {
        let name = format!(
            "Enum{}",
            names
                .number_of(&n.uuid, "Enum")
                .context("enum table missing")?
        );
        let i = before_schema
            .position(&name)
            .context("enum schema entry missing")?;
        let e = before_schema.tables()[i].clone();
        changes.push(TableChange {
            before: Some(e.clone()),
            after: e,
        });
    }
    let scope = ServiceScope::from_schemas(&s.schemas, extension_id)?;
    anyhow::ensure!(
        new_constants.is_empty() || scope.use_columns.is_empty(),
        "new constant storage with data separation is not measured"
    );
    anyhow::ensure!(
        !updates_register || scope.use_columns.is_empty(),
        "register resource updates with data separation are not measured"
    );
    let mut phase = guard_state(&s, &scope);
    if let Some(publication) = &adoptions {
        if let Some(proof) = context.identity_adoptions {
            guard_adoption_fingerprint(&mut phase, proof)?;
        }
        labels.extend(
            transition
                .identity_adoptions
                .iter()
                .map(|change| change.path.clone()),
        );
        publish_service(
            &mut phase,
            &scope,
            publication.key,
            0,
            publication.before,
            &publication.identities.to_bytes(),
        );
    }
    let routing = if let Some(change) = &transition.defined_type {
        let main = context
            .adopted_type
            .context("defined type expansion requires the active main metadata")?;
        let plan = type_routing(change, main, &new, &new_names, s, &scope)?;
        labels.push(change.path.clone());
        guard_type_dependencies(
            &mut phase,
            "AdoptedTypeMainFingerprint",
            &main.metadata_fingerprint,
            extension_id,
            &main.other_extensions,
        );
        Some(plan)
    } else {
        None
    };
    let owned_preflight = if transition.owned_types.is_empty() {
        None
    } else {
        let owned = context
            .owned_types
            .context("owned defined-type expansion requires dependency and storage proof")?;
        labels.extend(
            transition
                .owned_types
                .iter()
                .map(|change| change.path.clone()),
        );
        guard_type_dependencies(
            &mut phase,
            "OwnedTypeMainFingerprint",
            &owned.metadata_fingerprint,
            extension_id,
            &owned.other_extensions,
        );
        phase.push_str(&owned.preflight);
        Some(owned.preflight.as_str())
    };
    let registration = if let Some(change) = &transition.catalogue_registration {
        let context = context
            .registration
            .context("catalogue registration requires active base metadata")?;
        let registry_id = Uuid::parse_str(&extension_namespace_prefix(extension_id))?;
        let registration = catalogue_registration_routing(
            change,
            context,
            s,
            registry_id,
            &names,
            &before_schema,
        )?;
        labels.push(change.path.clone());
        writeln!(phase, "DECLARE @RegistrationMainFingerprint varbinary(32)=({}); IF @RegistrationMainFingerprint IS NULL OR @RegistrationMainFingerprint<>0x{} THROW 57500,N'Main metadata changed before exchange registration publication',1;",
            main_metadata_fingerprint_sql(true), hex_upper(&context.metadata_fingerprint)).unwrap();
        Some(registration)
    } else {
        None
    };
    if let Some(proof) = context.adopted_fields {
        writeln!(phase, "DECLARE @AdoptedFieldMainFingerprint varbinary(32)=({}); IF @AdoptedFieldMainFingerprint IS NULL OR @AdoptedFieldMainFingerprint<>0x{} THROW 57500,N'Main metadata changed before adopted field publication',1;",
            main_metadata_fingerprint_sql(true), hex_upper(&proof.metadata_fingerprint)).unwrap();
        proof.guard_registry(&mut phase, &scope);
    }
    labels.extend(field_routes.iter().map(|route| route.label.clone()));
    changes.extend(field_routes.iter().map(|route| route.schema.clone()));
    let tables_to_relocate: Vec<_> = routing
        .iter()
        .flat_map(|group| group.tables.iter().map(String::as_str))
        .chain(
            registration
                .iter()
                .map(|registration| registration.table.as_str()),
        )
        .chain(
            field_routes
                .iter()
                .filter(|route| route.relocate)
                .map(|route| route.table.as_str()),
        )
        .collect();
    let mut plan = if tables_to_relocate.is_empty() {
        SchemaPlan::build(&schema.current, &changes)?
    } else {
        let main_schema = &s
            .schemas
            .iter()
            .find(|schema| schema.id == 0)
            .context("main schema is absent")?
            .current;
        SchemaPlan::build_with_base_relocations(
            &schema.current,
            &changes,
            main_schema,
            &tables_to_relocate,
        )?
    };
    let owned_only =
        owned_preflight.is_some() && !has_own_schema_changes && tables_to_relocate.is_empty();
    if owned_only {
        plan.after.clone_from(&schema.current);
    }
    for (_, n) in enums.iter().filter(|(before, _)| before.is_some()) {
        let logical = format!(
            "Enum{}",
            names
                .number_of(&n.uuid, "Enum")
                .context("enum table missing")?
        );
        for physical in
            crate::restructure::schema::physical_tables(&before_schema.named(&logical)?)?
        {
            ibcmd_restructure::extension::assert_structure(&mut phase, &physical, "X1");
            writeln!(phase,"IF EXISTS(SELECT 1 FROM sys.triggers WHERE parent_id=OBJECT_ID(N'dbo.{}X1')) THROW 57507,N'Unmodeled trigger on extension enum table',1;",physical.name).unwrap();
        }
    }
    phase.push_str(&plan.ddl()?);
    for table in plan
        .tables
        .iter()
        .filter(|table| new_constants.contains(&table.after.name))
    {
        phase.push_str(&table.initialize_constant()?);
    }
    for route in &field_routes {
        publish_service(
            &mut phase,
            &scope,
            route.service_key,
            0,
            route.original_service.as_deref(),
            &route.service,
        );
    }
    if let Some(routing) = &routing {
        phase.push_str(&routing.publication);
    }
    if let Some(registration) = &registration {
        publish_service(
            &mut phase,
            &scope,
            registration.id,
            RegistrationLayout::SERVICE_DATA_TYPE,
            None,
            &registration.payload,
        );
    }
    let mut tables = plan
        .tables
        .iter()
        .flat_map(ibcmd_restructure::extension::TablePlan::touched_table_names)
        .collect::<Vec<_>>();
    if adoptions.is_some() {
        tables.push("_ExtensionsRestruct".to_owned());
    }
    for (o, n) in enums {
        let table = format!(
            "_Enum{}X1",
            new_names
                .number_of(&n.uuid, "Enum")
                .context("enum table missing")?
        );
        let old_value_count = o.map_or(0, |object| {
            object
                .children()
                .iter()
                .filter(|c| c.name == "EnumValue")
                .count()
        });
        let new_values: Vec<_> = n
            .children()
            .iter()
            .filter(|c| c.name == "EnumValue")
            .collect();
        for (order, c) in new_values.iter().enumerate().skip(old_value_count) {
            let uuid = uuid::Uuid::parse_str(&id(c)?)?;
            let physical = ibcmd_restructure::initial::reference_storage_bytes(uuid.as_bytes());
            writeln!(phase,"IF EXISTS(SELECT 1 FROM dbo.{table} WITH(UPDLOCK,HOLDLOCK) WHERE _IDRRef=0x{} OR _EnumOrder={order}) THROW 57506,N'Enum value identity already exists',1; INSERT dbo.{table}(_IDRRef,_EnumOrder) VALUES(0x{},{order});",hex_upper(&physical),hex_upper(&physical)).unwrap();
        }
        if o.is_none() {
            writeln!(phase, "IF (SELECT COUNT_BIG(*) FROM dbo.{table})<>{} THROW 57506,N'New enumeration values did not match the descriptor',1;", new_values.len()).unwrap();
        }
        if !tables.contains(&table) {
            tables.push(table);
        }
    }
    let mut after_scheduled_jobs = None;
    if new
        .iter()
        .any(|o| o.kind == "ScheduledJob" && changed.contains(&o.uuid))
    {
        let id = uuid::Uuid::parse_str(JobsLayout::SERVICE_ID)?.to_bytes_le();
        let existing = s
            .services
            .iter()
            .find(|(key, _, _, _)| key.as_slice() == id);
        let before = if let Some((_, data, int, kind)) = existing {
            if *int != 0 || *kind != 0 {
                bail!("unmodeled scheduled-job service numeric flags");
            }
            JobService::parse(data)?
        } else {
            JobService::default()
        };
        let old_jobs = old
            .iter()
            .filter(|o| o.kind == "ScheduledJob")
            .map(|o| {
                Ok((
                    o.uuid.clone(),
                    format!(
                        "{}{}",
                        JobsLayout::TABLE_KIND,
                        names
                            .number_of(&o.uuid, JobsLayout::TABLE_KIND)
                            .context("old scheduled job has no DBNames entry")?
                    ),
                ))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;
        let mapped = before
            .groups
            .iter()
            .find(|g| {
                g.extension
                    .eq_ignore_ascii_case(&extension_namespace_prefix(extension_id))
            })
            .map(|g| {
                g.jobs
                    .iter()
                    .map(|j| (j.uuid.clone(), j.table.clone()))
                    .collect::<BTreeMap<_, _>>()
            })
            .unwrap_or_default();
        if old_jobs != mapped {
            bail!(
                "active scheduled-job service mapping disagrees with extension metadata and names"
            );
        }
        let jobs = new
            .iter()
            .filter(|o| o.kind == "ScheduledJob")
            .map(|o| {
                Ok(ScheduledJob {
                    uuid: o.uuid.clone(),
                    table: format!(
                        "{}{}",
                        JobsLayout::TABLE_KIND,
                        new_names
                            .number_of(&o.uuid, JobsLayout::TABLE_KIND)
                            .context("scheduled job has no DBNames entry")?
                    ),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let row = before
            .with_group(&extension_namespace_prefix(extension_id), jobs)?
            .to_bytes();
        after_scheduled_jobs = Some(row.clone());
        if let Some((_, old, _, _)) = existing {
            writeln!(phase,"UPDATE dbo._ExtensionsRestruct SET _RestructData=0x{} WHERE _ExtDataID=0x{} AND _RestructDataInt=0 AND _RestructDataType=0 AND DATALENGTH(_RestructData)={} AND HASHBYTES('SHA2_256',_RestructData)=0x{} AND {}; IF @@ROWCOUNT<>1 THROW 57505,N'Scheduled-job mapping changed before publication',1;",hex_upper(&row),hex_upper(&id),old.len(),digest(old),scope.predicate("_ExtensionsRestruct")).unwrap();
        } else {
            writeln!(phase,"IF EXISTS(SELECT 1 FROM dbo._ExtensionsRestruct WITH(UPDLOCK,HOLDLOCK) WHERE _ExtDataID=0x{} AND {}) THROW 57505,N'Scheduled-job mapping appeared after planning',1; INSERT dbo._ExtensionsRestruct(_ExtDataID,_RestructData,_RestructDataInt,_RestructDataType{}) SELECT 0x{},0x{},0,0{} FROM dbo._ExtensionsInfo ctx WITH(UPDLOCK,HOLDLOCK) WHERE {}; IF @@ROWCOUNT<>1 THROW 57505,N'Scheduled-job context copy lost race',1;",hex_upper(&id),scope.predicate("_ExtensionsRestruct"),scope.insert_columns(),hex_upper(&id),hex_upper(&row),scope.insert_values(),scope.registry_predicate()).unwrap();
        }
    }
    let after_names = if let Some((row, _)) = target
        && new_names == names
    {
        row.data.clone()
    } else {
        new_names.to_row()?
    };
    let after_system_names = if new_system == system_names {
        system.data.clone()
    } else {
        new_system.to_row()?
    };
    if target.is_none() || new_names != names || system.data != after_system_names {
        tables.push("Params".to_owned());
    }
    replace_param(&mut phase, system, &after_system_names);
    let system_version = param(s, &format!("DBNamesVersion-{system_name}"))?;
    if new_system != system_names {
        replace_param(
            &mut phase,
            system_version,
            &version_row(&Uuid::new_v4().to_string()),
        );
    }
    if let Some((row, version)) = target {
        replace_param(&mut phase, row, &after_names);
        if new_names != names {
            replace_param(
                &mut phase,
                version,
                &version_row(&Uuid::new_v4().to_string()),
            );
        }
    } else {
        anyhow::ensure!(
            !new_names.entries.is_empty(),
            "initial extension namespace has no physical names"
        );
        phase.push_str("DECLARE @FirstExtensionNamesStamp datetime2(0)=SYSUTCDATETIME();\n");
        insert_extension_names_param(&mut phase, &target_name, &after_names);
        insert_extension_names_param(
            &mut phase,
            &format!("DBNamesVersion-{target_name}"),
            &version_row(&Uuid::new_v4().to_string()),
        );
    }
    if !owned_only {
        writeln!(phase,"UPDATE dbo.SchemaStorage SET CurrentSchema=0x{},Status=100,NewGenCreated=0x{},NewGenDropped=0x{} WHERE SchemaID=1 AND Status=100 AND HASHBYTES('SHA2_256',CurrentSchema)=0x{}; IF @@ROWCOUNT<>1 THROW 57505,N'Extension schema publication lost race',1;",hex_upper(&plan.after),hex_upper(EMPTY_GENERATION),hex_upper(EMPTY_GENERATION),digest(&schema.current)).unwrap();
        tables.push("SchemaStorage".to_owned());
    }
    assert_hash(
        &mut phase,
        "SchemaStorage",
        "SchemaID=1 AND Status=100",
        "CurrentSchema",
        &plan.after,
        "",
    );
    if after_scheduled_jobs.is_some()
        || routing.is_some()
        || registration.is_some()
        || !field_routes.is_empty()
    {
        tables.push("_ExtensionsRestruct".to_owned());
    }
    Ok(Some(ExtensionRestructurePlan {
        sql: phase,
        admission_sql: (target.is_none()
            || updates_register
            || adoptions.is_some()
            || owned_preflight.is_some()
            || !tables_to_relocate.is_empty()
            || !field_routes.is_empty()
            || !new_constants.is_empty())
        .then(|| {
            let mut sql = owned_preflight.unwrap_or_default().to_owned();
            sql.push_str(&plan.preflight_sql());
            sql
        }),
        objects: labels,
        tables,
        after_schema: plan.after,
        after_names,
        after_system_names,
        after_scheduled_jobs,
    }))
}

struct AdoptionPublication<'a> {
    key: [u8; 16],
    before: Option<&'a [u8]>,
    identities: IdentityMap,
}

fn prepare_adoption_publication<'a>(
    changes: &[IdentityAdoption],
    extension_id: [u8; 16],
    state: &'a ExtensionRestructureState,
) -> Result<AdoptionPublication<'a>> {
    anyhow::ensure!(
        state.schemas.iter().all(|row| {
            row.status == 100 && row.created == EMPTY_GENERATION && row.dropped == EMPTY_GENERATION
        }),
        "identity adoption requires idle schema generations"
    );
    let main = state
        .schemas
        .iter()
        .find(|row| row.id == 0)
        .context("main schema is absent")?;
    let base_names = DbNames::parse_row(&param(state, "DBNames")?.data)?;
    let base_schema = DbSchema::parse(&main.current)?;
    let registry = Uuid::parse_str(&extension_namespace_prefix(extension_id))?;
    let identity_id = registry.to_bytes_le();
    let existing = identity_service_row(state, extension_id)?;
    let mut identity = match existing {
        Some(payload) => IdentityMap::parse(payload)?,
        None => IdentityMap::empty(),
    };
    for change in changes {
        let table = allocated_adoption_table(&base_names, change)?;
        base_schema.named(&format!("{}{table}", change.table_kind))?;
        identity
            .add_adoption(change.adopted, change.base)
            .with_context(|| format!("{}: cannot add adoption", change.path))?;
        if let Some(register) = &change.register {
            register.add_dimensions(&base_names, &mut identity)?;
        }
    }
    Ok(AdoptionPublication {
        key: identity_id,
        before: existing,
        identities: identity,
    })
}

fn guard_adoption_fingerprint(sql: &mut String, proof: &IdentityAdoptionProof) -> Result<()> {
    writeln!(
        sql,
        "DECLARE @AdoptionsMainFingerprint varbinary(32)=({}); IF @AdoptionsMainFingerprint IS NULL OR @AdoptionsMainFingerprint<>0x{} THROW 57500,N'Main metadata changed before adoption publication',1;",
        main_metadata_fingerprint_sql(true),
        hex_upper(&proof.metadata_fingerprint)
    )?;
    Ok(())
}

fn plan_identity_adoptions(
    changes: &[IdentityAdoption],
    extension_id: [u8; 16],
    state: &ExtensionRestructureState,
    proof: &IdentityAdoptionProof,
) -> Result<ExtensionRestructurePlan> {
    let publication = prepare_adoption_publication(changes, extension_id, state)?;
    let extension = state
        .schemas
        .iter()
        .find(|row| row.id == 1)
        .context("extension schema is absent")?;
    let scope = ServiceScope::from_schemas(&state.schemas, extension_id)?;
    let mut sql = guard_state(state, &scope);
    guard_adoption_fingerprint(&mut sql, proof)?;
    publish_service(
        &mut sql,
        &scope,
        publication.key,
        0,
        publication.before,
        &publication.identities.to_bytes(),
    );
    assert_hash(
        &mut sql,
        "SchemaStorage",
        "SchemaID=1 AND Status=100",
        "CurrentSchema",
        &extension.current,
        "",
    );
    // A code-only extension can have no DBNames row. This transition never
    // writes a namespace or a version row for it.
    let target_name = format!("DBNames-Ext-{}", extension_namespace_prefix(extension_id));
    let after_names = state
        .params
        .iter()
        .find(|p| p.name == target_name)
        .map(|p| p.data.clone())
        .unwrap_or_default();
    let after_system_names = param(state, "DBNames-Ext-1")?.data.clone();
    Ok(ExtensionRestructurePlan {
        sql,
        admission_sql: None,
        objects: changes.iter().map(|change| change.path.clone()).collect(),
        tables: vec!["_ExtensionsRestruct".to_owned()],
        after_schema: extension.current.clone(),
        after_names,
        after_system_names,
        after_scheduled_jobs: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const WIDENED_ADOPTED_TYPE: &[u8] =
        include_bytes!("../tests/fixtures/external/adopted/widened/DefinedTypes/Владелец.xml");

    #[test]
    fn resolves_published_adoption_reference_to_the_base_table() {
        use ibcmd_cf::{archive::decode_archive_uniform, payload::PayloadEncoding};
        use ibcmd_core::{
            artifact::StorageProfileId, limits::ResourceLimits, storage::StorageProvenance,
        };

        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/external/adopted/catalog_object_module");
        let archive = std::fs::read(fixture.join("input.cfe")).unwrap();
        let image = decode_archive_uniform(
            std::io::Cursor::new(&archive),
            ResourceLimits::for_input_bytes(archive.len() as u64),
            StorageProfileId::parse("mssql-extension-8.3.27").unwrap(),
            StorageProvenance::new("public adopted catalog regression").unwrap(),
            PayloadEncoding::RawDeflate,
        )
        .unwrap();
        let source = std::fs::read(fixture.join("Catalogs/Справочник.xml")).unwrap();
        let xml = MetadataXml::parse(&source).unwrap();
        let element = xml.object().unwrap().clone();
        let uuid = id(&element).unwrap();
        let row = &bytes(image.image())[&uuid];
        let row = parse_row(&inflate(row).unwrap()).unwrap();
        let object = Object {
            family: "Catalogs".into(),
            kind: "Catalog".into(),
            uuid,
            name: "Справочник".into(),
            element,
            row,
        };
        let adoption = IdentityAdoption::classify(&object, "Catalogs/Справочник.xml").unwrap();
        let catalog = ObjectFacts::parse(&object.kind, &object.row).unwrap();
        let type_id = &catalog.generated_type("Ref").unwrap().type_id;
        let extension_id = Uuid::from_u128(45).to_bytes_le();
        let registry = Uuid::parse_str(&extension_namespace_prefix(extension_id)).unwrap();
        let base_type = Uuid::from_u128(46).to_string();
        let mut native_cache = NamesTables {
            entries: vec![crate::restructure::caches::names_tables::Entry {
                name: adoption.logical_name.clone(),
                russian_name: "Справочник.Справочник".into(),
                object: adoption.base.to_string(),
                a: 1,
                b: 0,
                table: Some(crate::restructure::caches::names_tables::TableRef {
                    sql: "Reference70".into(),
                    number: 70,
                    type_id: base_type.clone(),
                }),
            }],
            rest: vec![],
        };
        let cache = native_cache.render();
        let mut base_names = DbNames {
            max: 0,
            entries: vec![],
        };
        base_names
            .append(&adoption.base.to_string(), "Reference", 70)
            .unwrap();
        let base_data = base_names.to_row().unwrap();
        let mut map = IdentityMap::empty();
        map.add_adoption(adoption.adopted, adoption.base).unwrap();
        let mut state = ExtensionRestructureState {
            params: vec![
                Param {
                    name: "a07b62f0-1f01-484a-93d9-d42764cedac0.si".into(),
                    size: cache.len() as i64,
                    data: cache.clone(),
                    part: 0,
                },
                Param {
                    name: "DBNames".into(),
                    size: base_data.len() as i64,
                    data: base_data,
                    part: 0,
                },
            ],
            schemas: vec![],
            services: vec![(registry.to_bytes_le().to_vec(), map.to_bytes(), 0, 0)],
        };
        let names = DbNames {
            max: 0,
            entries: vec![],
        };
        let refs = reference_tables(
            &state,
            std::slice::from_ref(&object),
            &names,
            extension_id,
            None,
            &[],
        )
        .unwrap();
        assert_eq!(refs.get(&base_type), Some("Reference70"));
        assert_eq!(refs.get(type_id), Some("Reference70"));

        let stale = native_cache.entries[0].table.as_mut().unwrap();
        stale.number = 71;
        stale.sql = "Reference71".into();
        state.params[0].data = native_cache.render();
        let mismatch = reference_tables(
            &state,
            std::slice::from_ref(&object),
            &names,
            extension_id,
            None,
            &[],
        );
        assert!(
            mismatch.is_err(),
            "stale cache mapped a different physical table"
        );
        state.params[0].data = cache;

        let mut different = IdentityMap::empty();
        different
            .add_adoption(adoption.adopted, Uuid::from_u128(47))
            .unwrap();
        state.services[0].1 = different.to_bytes();
        let refs = reference_tables(
            &state,
            std::slice::from_ref(&object),
            &names,
            extension_id,
            None,
            &[],
        )
        .unwrap();
        assert_eq!(refs.get(type_id), None);

        state.services.clear();
        let refs = reference_tables(&state, &[object], &names, extension_id, None, &[]).unwrap();
        assert_eq!(refs.get(type_id), None);
    }

    #[test]
    fn register_keys_must_preserve_all_physical_columns_and_uniqueness() {
        use ibcmd_restructure::schema::TypeEntry;
        let flag = TypeEntry::new("L", 0, 0, "", 0);
        let check = |count: usize, replacement: usize, special: Vec<TypeEntry>| {
            let names: Vec<_> = (1..=count).map(|i| format!("Fld{i}")).collect();
            let mut fields = names
                .iter()
                .enumerate()
                .map(|(i, name)| {
                    let types = if i == replacement {
                        special.clone()
                    } else {
                        vec![flag.clone()]
                    };
                    FieldEntry::new(name, false, types).to_brace()
                })
                .collect::<Vec<_>>();
            // An unlimited value column is fine outside the dimension keys.
            fields.push(
                FieldEntry::new("Fld99", false, vec![TypeEntry::new("S", 0, 0, "", 0)]).to_brace(),
            );
            let mut alternate = names.clone();
            alternate.swap(0, 1);
            let indexes = vec![
                IndexEntry {
                    name: "ByDims".into(),
                    unique: true,
                    clustered: true,
                    fields: names,
                }
                .to_brace(),
                IndexEntry {
                    name: "ByDims80".into(),
                    unique: true,
                    clustered: false,
                    fields: alternate,
                }
                .to_brace(),
            ];
            register_table(77, fields, indexes)
        };
        check(16, 1, vec![flag.clone()]).unwrap();
        assert!(
            check(17, 1, vec![flag.clone()])
                .unwrap_err()
                .to_string()
                .contains("uniqueness")
        );
        let compound = vec![
            TypeEntry::new("E", 0, 0, "", 0),
            flag.clone(),
            TypeEntry::new("T", 0, 0, "", 0),
        ];
        check(14, 1, compound.clone()).unwrap();
        assert!(
            check(15, 1, compound)
                .unwrap_err()
                .to_string()
                .contains("uniqueness")
        );
        for position in [0, 1] {
            for t in ["S", "B"] {
                assert!(
                    check(2, position, vec![TypeEntry::new(t, 0x80000000, 0, "", 0)])
                        .unwrap_err()
                        .to_string()
                        .contains("unbounded")
                );
            }
        }
    }

    #[test]
    fn schema_transition_only_accepts_an_existing_ws_definition_with_its_owner() {
        let active = Scratch::new().unwrap();
        let proposed = Scratch::new().unwrap();
        let descriptor = "WSReferences/Cov_Ws.xml";
        let body = "WSReferences/Cov_Ws/Ext/WSDefinition.xml";
        for (root, name) in [(&active.0, "A"), (&proposed.0, "B")] {
            std::fs::create_dir_all(root.join(body).parent().unwrap()).unwrap();
            std::fs::write(
                root.join(body),
                format!(r#"<definitions xmlns="http://schemas.xmlsoap.org/wsdl/" name="{name}"/>"#),
            )
            .unwrap();
        }
        let accepted = || classify(&active.0, &proposed.0, &[], &[]).is_ok();
        assert!(!accepted(), "orphan definition");
        for root in [&active.0, &proposed.0] {
            std::fs::write(root.join(descriptor), r#"<MetaDataObject><WSReference uuid="00000000-0000-4000-8000-000000000001"><Properties><Name>Cov_Ws</Name></Properties></WSReference></MetaDataObject>"#).unwrap();
        }
        assert!(accepted(), "retained WS reference");
        std::fs::remove_file(proposed.0.join(body)).unwrap();
        assert!(!accepted(), "removal");
        assert!(
            classify(&proposed.0, &active.0, &[], &[]).is_err(),
            "addition"
        );
        let valid = r#"<w:definitions xmlns:w="http://schemas.xmlsoap.org/wsdl/"><w:service/></w:definitions>"#;
        std::fs::write(proposed.0.join(body), valid).unwrap();
        assert!(accepted(), "prefixed WSDL");
        for invalid in [
            "<other/>",
            r#"<definitions xmlns="urn:other"/>"#,
            r#"<w:definitions xmlns:w="http://schemas.xmlsoap.org/wsdl/">"#,
            &format!("{valid}{valid}"),
        ] {
            std::fs::write(proposed.0.join(body), invalid).unwrap();
            assert!(!accepted(), "invalid proposed WSDL");
            assert!(
                classify(&proposed.0, &active.0, &[], &[]).is_err(),
                "invalid active WSDL"
            );
        }
        std::fs::write(proposed.0.join(body), valid).unwrap();
        for root in [&active.0, &proposed.0] {
            std::fs::rename(
                root.join(body),
                root.join("WSReferences/Cov_Ws/Ext/Other.xml"),
            )
            .unwrap();
        }
        assert!(!accepted(), "unknown asset");
    }

    #[test]
    fn classifies_the_first_owned_enum_field_on_a_retained_adopted_catalogue() {
        let active = Scratch::new().unwrap();
        let proposed = Scratch::new().unwrap();
        let catalog = |children: &str| {
            format!(
                r#"<MetaDataObject version="2.20" xmlns:cfg="urn:cfg" xmlns:v8="urn:v8" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><Catalog uuid="00000000-0000-4000-8000-000000000001">
                <Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>Stock</Name>
                <ExtendedConfigurationObject>00000000-0000-4000-8000-000000000002</ExtendedConfigurationObject></Properties>
                <ChildObjects>{children}</ChildObjects></Catalog></MetaDataObject>"#
            )
        };
        let field = r#"<Attribute uuid="00000000-0000-4000-8000-000000000003"><Properties>
            <Name>State</Name><Type><v8:Type>cfg:EnumRef.StockState</v8:Type></Type>
            <FillFromFillingValue>false</FillFromFillingValue><FillValue xsi:nil="true"/><FillChecking>DontCheck</FillChecking>
            <Use>ForItem</Use><Indexing>DontIndex</Indexing><FullTextSearch>Use</FullTextSearch><DataHistory>Use</DataHistory>
            </Properties></Attribute>"#;
        let object = |xml: &str| {
            let metadata = MetadataXml::parse(xml.as_bytes()).unwrap();
            let element = metadata.object().unwrap().clone();
            Object {
                family: "Catalogs".into(),
                kind: "Catalog".into(),
                uuid: id(&element).unwrap(),
                name: "Stock".into(),
                element,
                row: Brace::num(0),
            }
        };
        let before = catalog("");
        let after = catalog(field);
        for (directory, xml) in [(&active.0, &before), (&proposed.0, &after)] {
            std::fs::create_dir(directory.join("Catalogs")).unwrap();
            std::fs::write(directory.join("Catalogs/Stock.xml"), xml).unwrap();
        }
        let old = [object(&before)];
        let new = [object(&after)];
        assert!(
            !classify(&active.0, &proposed.0, &old, &new)
                .unwrap()
                .is_empty()
        );

        let unsupported = after.replace(
            "<Indexing>DontIndex</Indexing>",
            "<Indexing>Index</Indexing>",
        );
        std::fs::write(proposed.0.join("Catalogs/Stock.xml"), &unsupported).unwrap();
        assert!(classify(&active.0, &proposed.0, &old, &[object(&unsupported)]).is_err());

        let boolean = after
            .replace("cfg:EnumRef.StockState", "xs:boolean")
            .replace(
                "<FillValue xsi:nil=\"true\"/>",
                "<FillValue xsi:type=\"xs:boolean\">false</FillValue>",
            );
        std::fs::write(proposed.0.join("Catalogs/Stock.xml"), &boolean).unwrap();
        assert!(classify(&active.0, &proposed.0, &old, &[object(&boolean)]).is_ok());
        let changed_default = boolean.replace(">false</FillValue>", ">true</FillValue>");
        std::fs::write(proposed.0.join("Catalogs/Stock.xml"), &changed_default).unwrap();
        assert!(classify(&active.0, &proposed.0, &old, &[object(&changed_default)]).is_err());

        let indexed_date = after
            .replace(
                "<v8:Type>cfg:EnumRef.StockState</v8:Type>",
                "<v8:Type>xs:dateTime</v8:Type><v8:DateQualifiers><v8:DateFractions>DateTime</v8:DateFractions></v8:DateQualifiers>",
            )
            .replace("<Indexing>DontIndex</Indexing>", "<Indexing>Index</Indexing>");
        std::fs::write(proposed.0.join("Catalogs/Stock.xml"), &indexed_date).unwrap();
        assert!(
            !classify(&active.0, &proposed.0, &old, &[object(&indexed_date)])
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn classifies_a_new_adopted_catalogue_with_borrowed_members_and_an_owned_field() {
        let active = Scratch::new().unwrap();
        let proposed = Scratch::new().unwrap();
        let xml = r#"<MetaDataObject version="2.20" xmlns:cfg="urn:cfg" xmlns:v8="urn:v8" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
            <Catalog uuid="00000000-0000-4000-8000-000000000001">
              <Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>Stock</Name>
                <ExtendedConfigurationObject>00000000-0000-4000-8000-000000000002</ExtendedConfigurationObject>
              </Properties>
              <ChildObjects>
                <Attribute uuid="00000000-0000-4000-8000-000000000003"><Properties>
                  <Name>State</Name><Type><v8:Type>cfg:EnumRef.StockState</v8:Type></Type>
                  <FillFromFillingValue>false</FillFromFillingValue><FillValue xsi:nil="true"/><FillChecking>DontCheck</FillChecking>
                  <Use>ForItem</Use><Indexing>DontIndex</Indexing><FullTextSearch>Use</FullTextSearch><DataHistory>Use</DataHistory>
                </Properties></Attribute>
                <TabularSection uuid="00000000-0000-4000-8000-000000000004"><Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>Lines</Name>
                  <ExtendedConfigurationObject>00000000-0000-4000-8000-000000000005</ExtendedConfigurationObject>
                </Properties><ChildObjects>
                  <Attribute uuid="00000000-0000-4000-8000-000000000006"><Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>Quantity</Name>
                    <ExtendedConfigurationObject>00000000-0000-4000-8000-000000000007</ExtendedConfigurationObject>
                  </Properties></Attribute>
                </ChildObjects></TabularSection>
                <Form>Item</Form>
              </ChildObjects>
            </Catalog></MetaDataObject>"#;
        let form = r#"<MetaDataObject version="2.20"><Form uuid="00000000-0000-4000-8000-000000000008"><Properties>
            <Name>Item</Name><ObjectBelonging>Adopted</ObjectBelonging><ExtendedConfigurationObject>00000000-0000-4000-8000-000000000009</ExtendedConfigurationObject>
            <FormType>Managed</FormType></Properties></Form></MetaDataObject>"#;
        let catalogue = proposed.0.join("Catalogs");
        std::fs::create_dir_all(catalogue.join("Stock/Forms")).unwrap();
        std::fs::write(catalogue.join("Stock.xml"), xml).unwrap();
        std::fs::write(catalogue.join("Stock/Forms/Item.xml"), form).unwrap();
        let document = MetadataXml::parse(xml.as_bytes()).unwrap();
        let element = document.object().unwrap().clone();
        let object = Object {
            family: "Catalogs".into(),
            kind: "Catalog".into(),
            uuid: id(&element).unwrap(),
            name: "Stock".into(),
            element,
            row: Brace::num(0),
        };
        let change = classify(&active.0, &proposed.0, &[], &[object]).unwrap();
        let [field] = change.adopted_fields.as_slice() else {
            panic!("the borrowed catalogue must have one physical field change");
        };
        let mut mapping = IdentityMap::empty();
        field.add_adoptions(&mut mapping).unwrap();
        let fixture_id =
            |part: u128| Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_0000 | part);
        assert!(
            mapping.matches_childless_adoptions(
                &[(1, 2), (4, 5), (6, 7), (8, 9)]
                    .map(|(left, right)| (fixture_id(left), fixture_id(right))),
            )
        );
        assert!(field.add_adoptions(&mut mapping).is_err());
    }

    #[test]
    fn classifies_sparse_register_with_checked_dimension() -> Result<()> {
        check_sparse_register("8.3.27.2214", "2.20")?;
        check_sparse_register("8.5.1.1150", "2.21")
    }

    fn check_sparse_register(platform: &str, dialect: &str) -> Result<()> {
        let work = Scratch::new()?;
        let empty = Scratch::new()?;
        let base = Scratch::new()?;
        let status = std::process::Command::new(if cfg!(windows) { "python" } else { "python3" })
            .args([
                "-B",
                "-c",
                r#"
import sys
from pathlib import Path
sys.path.insert(0, "tests/fixtures/1c-fixtures/tools/coverage")
import report_trials as trials
runtime = sys.argv[3].rsplit(".", 1)[0].encode()
if runtime == b"8.5.1":
    trials.DONOR = trials.ROOT / sys.argv[3]
for path, content in dict(trials.extension_cases())["1116-sparse"].items():
    if path in (trials.CONFIG, "DT-INF/PROJECT.PMF"):
        content = content.replace(b"8.3.27", runtime)
    target = Path(sys.argv[1]) / path
    target.parent.mkdir(exist_ok=True, parents=True)
    target.write_bytes(content)
for path, content in trials.register_base().items():
    target = Path(sys.argv[2]) / path
    target.parent.mkdir(exist_ok=True, parents=True)
    target.write_bytes(content)
"#,
            ])
            .arg(&work.0)
            .arg(&base.0)
            .arg(platform)
            .status()?;
        anyhow::ensure!(status.success(), "sparse register input generation failed");
        let source = ibcmd_edt::read_directory_project(&work.0)?.edt_to_xml(
            &ibcmd_edt::ConversionOptions {
                edt_version: "2026.1".into(),
                xml_dialect: dialect.into(),
                runtime_version: None,
            },
        )?;
        let path = "InformationRegisters/ProbeSparseHistory.xml";
        let xml = std::fs::read(source.stage_root().join(path))?;
        let metadata = MetadataXml::parse(&xml)?;
        let element = metadata.object()?.clone();
        let mut object = Object {
            family: "InformationRegisters".into(),
            kind: element.name.clone(),
            uuid: id(&element)?,
            name: "ProbeSparseHistory".into(),
            element,
            row: Brace::num(0),
        };
        let proposed = Scratch::new()?;
        std::fs::create_dir(proposed.0.join(&object.family))?;
        std::fs::write(proposed.0.join(path), &xml)?;
        let transition = classify(&empty.0, &proposed.0, &[], std::slice::from_ref(&object))?;
        assert!(transition.objects.is_empty());
        let [change] = transition.identity_adoptions.as_slice() else {
            bail!("expected one register adoption");
        };
        let checked = change.register.as_ref().context("checked register")?;
        let main = std::fs::read_to_string(base.0.join(path))?;
        checked.verify(main.as_bytes())?;
        for (from, to) in [
            ("0000000000e1", "0000000000e3"),
            ("0000000000e2", "0000000000e4"),
            ("<Name>Key</Name>", "<Name>Different</Name>"),
            ("<v8:Length>50</v8:Length>", "<v8:Length>25</v8:Length>"),
        ] {
            let altered = main.replace(from, to);
            assert_ne!(altered, main);
            assert!(checked.verify(altered.as_bytes()).is_err(), "{to}");
        }
        let dimension = &object.children()[0];
        let dimension_id = Uuid::parse_str(&id(dimension)?)?;
        let dimension_base = Uuid::parse_str(
            dimension
                .child("Properties")
                .unwrap()
                .child_text("ExtendedConfigurationObject")
                .unwrap(),
        )?;
        assert_identity_plan(change, &[(dimension_id, dimension_base)]);
        let xml = std::str::from_utf8(&xml)?;
        let changed = xml.replacen(
            "<InternalInfo/>",
            "<InternalInfo><PropertyState><Property>WriteMode</Property><State>Extended</State></PropertyState></InternalInfo>",
            1,
        );
        object.element = MetadataXml::parse(changed.as_bytes())?.object()?.clone();
        assert!(IdentityAdoption::added(&object, path).is_err());
        for (from, to) in [
            (
                "<InternalInfo/>",
                "<InternalInfo><PropertyState><Property>Type</Property><State>MultiState</State></PropertyState></InternalInfo>",
            ),
            ("Dimension", "Resource"),
            (
                "<ObjectBelonging>Adopted</ObjectBelonging>",
                "<ObjectBelonging>Own</ObjectBelonging>",
            ),
        ] {
            let index = xml.find("<Dimension ").unwrap();
            let changed = format!("{}{}", &xml[..index], xml[index..].replace(from, to));
            assert_ne!(xml, changed);
            object.element = MetadataXml::parse(changed.as_bytes())?.object()?.clone();
            assert!(IdentityAdoption::added(&object, path).is_err(), "{to}");
        }
        Ok(())
    }

    #[test]
    fn classifies_childless_adoptions_as_identity_changes_without_data_objects() {
        for (family, kind) in [("Catalogs", "Catalog"), ("Enums", "Enum")] {
            let active = Scratch::new().unwrap();
            let proposed = Scratch::new().unwrap();
            let adopted = Uuid::from_u128(1).to_string();
            let base = Uuid::from_u128(2);
            let xml = format!(
                r#"<MetaDataObject version="2.20"><{kind} uuid="{adopted}"><Properties>
                    <ObjectBelonging>Adopted</ObjectBelonging><Name>Commodity</Name><Comment/>
                    <ExtendedConfigurationObject>{base}</ExtendedConfigurationObject>
                    </Properties><ChildObjects/></{kind}></MetaDataObject>"#
            );
            let metadata = MetadataXml::parse(xml.as_bytes()).unwrap();
            let object = Object {
                family: family.into(),
                kind: kind.into(),
                uuid: adopted,
                name: "Commodity".into(),
                element: metadata.object().unwrap().clone(),
                row: Brace::num(0),
            };
            std::fs::create_dir(proposed.0.join(family)).unwrap();
            std::fs::write(proposed.0.join(family).join("Commodity.xml"), xml).unwrap();

            let transition = classify(&active.0, &proposed.0, &[], &[object]).unwrap();
            assert!(!transition.is_empty());
            assert!(transition.objects.is_empty());
        }
    }

    #[test]
    fn first_extension_namespace_accepts_only_absence_of_both_rows() {
        let name = "DBNames-Ext-fixture";
        let version = format!("DBNamesVersion-{name}");
        let mut state = ExtensionRestructureState {
            params: vec![],
            schemas: vec![],
            services: vec![],
        };
        assert!(target_namespace_rows(&state, name).unwrap().is_none());
        let row = |name: &str, part: i32| Param {
            name: name.into(),
            size: 1,
            data: vec![1],
            part,
        };
        state.params.push(row(name, 0));
        assert!(target_namespace_rows(&state, name).is_err());
        state.params.push(row(&version, 0));
        assert!(target_namespace_rows(&state, name).unwrap().is_some());
        state.params[0].part = 1;
        assert!(target_namespace_rows(&state, name).is_err());
        state.params.remove(0);
        assert!(target_namespace_rows(&state, name).is_err());
    }

    #[test]
    fn first_extension_namespace_requires_active_metadata_without_storage() {
        let active = Scratch::new().unwrap();
        let path = active.0.join("Configuration.xml");
        let source = |children| {
            format!(
                r#"<MetaDataObject version="2.20"><Configuration>
                <ChildObjects>{children}</ChildObjects>
                </Configuration></MetaDataObject>"#
            )
        };
        let state = ExtensionRestructureState {
            params: vec![],
            schemas: vec![],
            services: vec![],
        };
        std::fs::write(
            &path,
            source("<Language>Russian</Language><CommonModule>API</CommonModule>"),
        )
        .unwrap();
        require_code_only_active_extension(&active.0, &[], &state, [0; 16]).unwrap();

        std::fs::write(&path, source("<Constant>FeatureEnabled</Constant>")).unwrap();
        let result = require_code_only_active_extension(&active.0, &[], &state, [0; 16]);
        assert!(format!("{:#}", result.unwrap_err()).contains("unproven storage"));

        std::fs::write(&path, source("<Catalog>OwnedCatalog</Catalog>")).unwrap();
        let xml = MetadataXml::parse(
            b"<MetaDataObject><Catalog><Properties><Name>OwnedCatalog</Name></Properties></Catalog></MetaDataObject>",
        )
        .unwrap();
        let owned = Object {
            family: "Catalogs".into(),
            kind: "Catalog".into(),
            uuid: Uuid::from_u128(67).to_string(),
            name: "OwnedCatalog".into(),
            element: xml.object().unwrap().clone(),
            row: Brace::num(0),
        };
        let result = require_code_only_active_extension(&active.0, &[owned], &state, [0; 16]);
        assert!(format!("{:#}", result.unwrap_err()).contains("owns storage"));
    }

    #[test]
    fn mixed_publication_allocates_names_only_for_new_owned_objects() {
        let catalogue = |object_id, name: &str, properties: &str| {
            let uuid = Uuid::from_u128(object_id).to_string();
            let source = format!(
                r#"<MetaDataObject version="2.20"><Catalog uuid="{uuid}">
                    <Properties><Name>{name}</Name>{properties}</Properties>
                    <ChildObjects/></Catalog></MetaDataObject>"#
            );
            let metadata = MetadataXml::parse(source.as_bytes()).unwrap();
            Object {
                family: "Catalogs".into(),
                kind: "Catalog".into(),
                uuid,
                name: name.into(),
                element: metadata.object().unwrap().clone(),
                row: Brace::num(0),
            }
        };
        let adopted = catalogue(
            23,
            "AdoptedCatalog",
            &format!(
                "<ObjectBelonging>Adopted</ObjectBelonging><ExtendedConfigurationObject>{}</ExtendedConfigurationObject>",
                Uuid::from_u128(24)
            ),
        );
        let owned = catalogue(25, "OwnedCatalog", "<ObjectBelonging>Own</ObjectBelonging>");
        let own_id = owned.uuid.clone();
        let changed = BTreeSet::from([own_id.clone()]);
        let steps = allocation_steps(&[], &[adopted, owned], &changed).unwrap();
        assert!(
            matches!(&steps[..], [NameStep::Allocate(request), NameStep::ReserveCatalog]
                if request.uuid == own_id && request.kind == "Reference"),
            "unexpected namespace allocation: {steps:?}"
        );
    }

    #[test]
    fn first_extension_namespace_uses_the_shared_counter_and_guards_both_inserts() {
        let id = Uuid::from_u128(4).to_string();
        let (allocated, system) = allocate_fresh_namespace(
            &first_namespace_state(),
            &[NameStep::Allocate(NameRequest {
                uuid: id.clone(),
                kind: "Reference".into(),
            })],
        )
        .unwrap();
        assert_eq!(allocated.number_of(&id, "Reference"), Some(81));
        assert_eq!(system.max, 70);
        let payload = allocated.to_row().unwrap();
        let version = version_row(&Uuid::from_u128(5).to_string());
        let mut sql = String::new();
        insert_extension_names_param(&mut sql, "DBNames-Ext-fixture", &payload);
        insert_extension_names_param(&mut sql, "DBNamesVersion-DBNames-Ext-fixture", &version);
        assert_eq!(sql.matches("INSERT dbo.Params").count(), 2);
        assert_eq!(
            sql.matches(
                "IF EXISTS(SELECT 1 FROM dbo.Params WITH(UPDLOCK,HOLDLOCK) WHERE FileName="
            )
            .count(),
            2
        );
        assert!(sql.contains(&hex_upper(&payload)));
        assert!(sql.contains(&hex_upper(&version)));
    }

    fn first_namespace_state() -> ExtensionRestructureState {
        let names_param = |name: &str, max| {
            let data = DbNames {
                max,
                entries: vec![],
            }
            .to_row()
            .unwrap();
            Param {
                name: name.into(),
                size: data.len() as i64,
                part: 0,
                data,
            }
        };
        ExtensionRestructureState {
            params: vec![
                names_param("DBNames", 50),
                names_param("DBNames-Ext-1", 70),
                names_param("DBNames-Ext-11111111-0000-4000-8000-000000000001", 80),
            ],
            schemas: vec![],
            services: vec![],
        }
    }

    #[test]
    fn first_extension_namespace_refuses_incomplete_or_corrupt_census() {
        let steps = [NameStep::Allocate(NameRequest {
            uuid: Uuid::from_u128(4).to_string(),
            kind: "Reference".into(),
        })];
        for index in 0..3 {
            let mut state = first_namespace_state();
            state.params.push(state.params[index].clone());
            assert!(allocate_fresh_namespace(&state, &steps).is_err());
            let mut state = first_namespace_state();
            state.params[index].part = 1;
            assert!(allocate_fresh_namespace(&state, &steps).is_err());
            let mut state = first_namespace_state();
            state.params[index].size += 1;
            assert!(allocate_fresh_namespace(&state, &steps).is_err());
            let mut state = first_namespace_state();
            state.params[index].name.make_ascii_lowercase();
            assert!(allocate_fresh_namespace(&state, &steps).is_err());
            let mut state = first_namespace_state();
            state.params[index].data.push(0);
            state.params[index].size += 1;
            assert!(allocate_fresh_namespace(&state, &steps).is_err());
            let mut state = first_namespace_state();
            state.params[index].data = ibcmd_restructure::names::deflate(b"{50,{0}").unwrap();
            state.params[index].size = state.params[index].data.len() as i64;
            assert!(allocate_fresh_namespace(&state, &steps).is_err());
        }
        for missing in [0, 1] {
            let mut state = first_namespace_state();
            state.params.remove(missing);
            assert!(allocate_fresh_namespace(&state, &steps).is_err());
        }
    }

    #[test]
    fn first_extension_namespace_refuses_unclassified_ledger_identity() {
        let steps = [NameStep::Allocate(NameRequest {
            uuid: Uuid::from_u128(4).to_string(),
            kind: "Reference".into(),
        })];
        for name in [
            "DBNames-Ext-",
            "DBNames-Ext-NamedLedger",
            "DBNames-Ext-00000000-0000-0000-0000-000000000000",
        ] {
            let mut state = first_namespace_state();
            state.params[2].name = name.into();
            assert!(allocate_fresh_namespace(&state, &steps).is_err());
        }
    }

    #[test]
    fn childless_adoption_publishes_only_the_identity_map_without_allocating_names() {
        let change = IdentityAdoption {
            adopted: Uuid::from_u128(1),
            base: Uuid::from_u128(2),
            logical_name: "Catalog.Commodity".into(),
            table_kind: "Reference".into(),
            path: "Catalogs/Commodity.xml".into(),
            register: None,
        };
        assert_identity_plan(&change, &[]);
    }

    fn assert_identity_plan(change: &IdentityAdoption, fields: &[(Uuid, Uuid)]) {
        let registry = Uuid::from_u128(3);
        let extension_id = registry.to_bytes_le();
        let mut schemas = context_schema(vec![]);
        let mut tables = DbSchema::parse(&schemas[0].current)
            .unwrap()
            .tables()
            .to_vec();
        tables.push(Brace::List(vec![
            Brace::str(format!("{}70", change.table_kind)),
            Brace::str("N"),
            Brace::num(70),
            Brace::str(""),
            list(vec![]),
            list(vec![]),
            list(vec![]),
            Brace::num(1),
            Brace::str("R"),
            list(vec![]),
            list(vec![]),
            Brace::str(""),
            Brace::num(0),
            Brace::num(0),
        ]));
        schemas[0].current = DbSchema::from_tables(tables).to_text();
        let unchanged = DbSchema::empty().to_text();
        schemas.push(Schema {
            id: 1,
            status: 100,
            current: unchanged.clone(),
            created: EMPTY_GENERATION.to_vec(),
            dropped: EMPTY_GENERATION.to_vec(),
        });
        let mut names = DbNames {
            max: 0,
            entries: vec![],
        };
        let system = names.to_row().unwrap();
        names
            .append(&change.base.to_string(), &change.table_kind, 70)
            .unwrap();
        for (idx, (_, base)) in fields.iter().enumerate() {
            names
                .append(&base.to_string(), "Fld", 71 + idx as u64)
                .unwrap();
        }
        let param = |name: &str, data: Vec<u8>| Param {
            name: name.into(),
            size: data.len() as i64,
            part: 0,
            data,
        };
        let state = ExtensionRestructureState {
            schemas,
            params: vec![
                param("DBNames", names.to_row().unwrap()),
                param("DBNames-Ext-1", system.clone()),
            ],
            services: vec![],
        };
        let mut expected_map = IdentityMap::empty();
        expected_map
            .add_adoption(change.adopted, change.base)
            .unwrap();
        for &(adopted, base) in fields {
            expected_map.add_adoption(adopted, base).unwrap();
        }
        let plan = plan_identity_adoptions(
            std::slice::from_ref(change),
            extension_id,
            &state,
            &IdentityAdoptionProof {
                metadata_fingerprint: vec![7; 32],
            },
        )
        .unwrap();

        assert_eq!(plan.touched_tables(), ["_ExtensionsRestruct"]);
        assert_eq!(plan.after_schema, unchanged);
        assert_eq!(plan.after_system_names, system);
        assert!(plan.after_names.is_empty());
        assert!(plan.phase_sql().contains("INSERT dbo._ExtensionsRestruct"));
        assert!(
            plan.phase_sql()
                .contains(&hex_upper(&expected_map.to_bytes()))
        );
        assert!(!plan.phase_sql().contains("UPDATE dbo.SchemaStorage"));
        assert!(!plan.phase_sql().contains("UPDATE dbo.Params"));
    }

    #[test]
    fn retained_owned_defined_type_admits_one_inserted_external_member() {
        let base = Scratch::new().unwrap();
        let next = Scratch::new().unwrap();
        let path = "DefinedTypes/StoredValue.xml";
        let date = "<v8:Type>xs:dateTime</v8:Type>";
        let kept = "<v8:Type>cfg:CatalogRef.Merchant</v8:Type>";
        let added = "<v8:TypeId>44444444-3333-4000-8000-000000000001</v8:TypeId>";
        let qualifier =
            "<v8:DateQualifiers><v8:DateFractions>Date</v8:DateFractions></v8:DateQualifiers>";
        let xml = |types: &str| {
            format!(
                r#"<MetaDataObject xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="2.20">
            <DefinedType uuid="11111111-3333-4000-8000-000000000001"><InternalInfo>
            <xr:GeneratedType name="DefinedType.StoredValue" category="DefinedType"><xr:TypeId>22222222-3333-4000-8000-000000000001</xr:TypeId><xr:ValueId>33333333-3333-4000-8000-000000000001</xr:ValueId></xr:GeneratedType>
            </InternalInfo><Properties><Name>StoredValue</Name><Type>{types}</Type></Properties></DefinedType></MetaDataObject>"#
            )
        };
        for root in [&base.0, &next.0] {
            std::fs::create_dir(root.join("DefinedTypes")).unwrap();
        }
        std::fs::write(base.0.join(path), xml(&format!("{date}{kept}{qualifier}"))).unwrap();
        let proposed = xml(&format!("{date}{added}{kept}{qualifier}"));
        std::fs::write(next.0.join(path), &proposed).unwrap();
        let change = classify(&base.0, &next.0, &[], &[]).unwrap();
        assert!(!change.is_empty());
        assert!(change.defined_type.is_none());

        for invalid in [
            xml(&format!("{kept}{added}{date}{qualifier}")),
            xml(&format!("{date}{added}{qualifier}")),
            xml(&format!("{date}{added}{added}{kept}{qualifier}")),
            proposed.replace("Date</v8:DateFractions>", "DateTime</v8:DateFractions>"),
            proposed.replace(
                "33333333-3333-4000-8000-000000000001",
                "55555555-3333-4000-8000-000000000001",
            ),
        ] {
            std::fs::write(next.0.join(path), invalid).unwrap();
            assert!(classify(&base.0, &next.0, &[], &[]).is_err());
        }
    }

    #[test]
    fn retained_exchange_plan_admits_only_first_explicit_catalogue_membership() {
        let base = Scratch::new().unwrap();
        let next = Scratch::new().unwrap();
        let path = "ExchangePlans/Exchange/Ext/Content.xml";
        let descriptor = br#"<MetaDataObject version="2.20"><ExchangePlan uuid="db4a58ee-8db8-4524-9818-d949053b0256"><Properties><Name>Exchange</Name><DistributedInfoBase>false</DistributedInfoBase></Properties></ExchangePlan></MetaDataObject>"#;
        let content = |items: &str| {
            format!("<ExchangePlanContent version=\"2.20\">{items}</ExchangePlanContent>")
        };
        let item = |name, mode| {
            format!(
                "<Item><Metadata>Catalog.{name}</Metadata><AutoRecord>{mode}</AutoRecord></Item>"
            )
        };
        let existing = item("Merchant", "Deny");
        let added = item("Purpose", "Deny");
        for scratch in [&base.0, &next.0] {
            std::fs::create_dir_all(scratch.join(path).parent().unwrap()).unwrap();
            std::fs::write(scratch.join("ExchangePlans/Exchange.xml"), descriptor).unwrap();
        }
        std::fs::write(base.0.join(path), content(&existing)).unwrap();
        std::fs::write(next.0.join(path), content(&format!("{existing}{added}"))).unwrap();
        let transition = classify(&base.0, &next.0, &[], &[]).unwrap();
        let registration = transition.catalogue_registration.unwrap();
        assert_eq!(registration.added, "Catalog.Purpose");
        assert_eq!(registration.existing_catalogues, ["Catalog.Merchant"]);
        assert_eq!(registration.path, path);

        for proposal in [
            content(&added),
            content(&format!("{existing}{existing}{added}")),
            content(&format!("{existing}{}", item("Purpose", "Allow"))),
        ] {
            std::fs::write(next.0.join(path), proposal).unwrap();
            assert!(classify(&base.0, &next.0, &[], &[]).is_err());
        }
    }

    #[test]
    fn identifies_catalog_reference_in_native_adopted_defined_type() {
        let members = added_defined_type_members(None, Some(WIDENED_ADOPTED_TYPE)).unwrap();
        assert_eq!(
            members,
            BTreeSet::from(["CatalogRef.ТестРасширение_Свой".into()])
        );
        let aliased = std::str::from_utf8(WIDENED_ADOPTED_TYPE)
            .unwrap()
            .replace("xmlns:cfg", "xmlns:catalogs")
            .replace("cfg:CatalogRef.", "catalogs:CatalogRef.");
        assert_eq!(
            added_defined_type_members(None, Some(aliased.as_bytes())).unwrap(),
            members
        );
    }

    #[test]
    fn a_new_adopted_type_requires_a_schema_plan() {
        let base = Scratch::new().unwrap();
        let next = Scratch::new().unwrap();
        let path = "DefinedTypes/Владелец.xml";
        std::fs::create_dir(next.0.join("DefinedTypes")).unwrap();
        std::fs::write(next.0.join(path), WIDENED_ADOPTED_TYPE).unwrap();
        let change = classify(&base.0, &next.0, &[], &[]).unwrap();
        assert!(!change.is_empty());
        let defined_type = change.defined_type.unwrap();
        assert_eq!(defined_type.path, path);
        assert_eq!(defined_type.catalog, "ТестРасширение_Свой");
        assert_ne!(defined_type.base, defined_type.adopted);
    }

    #[test]
    fn selected_extension_cannot_hide_a_register_using_the_base_defined_type() {
        let type_id = Uuid::from_u128(1);
        let adoption_id = Uuid::from_u128(2);
        let register_id = Uuid::from_u128(3);
        let references = [type_id.to_string()];
        let adoption = adoption_id.to_string();
        let register = register_id.to_string();
        let descriptor = crate::restructure::names::deflate(
            format!(r##"{{"Pattern",{{"#",{type_id}}}}}"##).as_bytes(),
        )
        .unwrap();
        assert!(
            reject_unmodeled_type_uses(
                "selected extension",
                [(adoption.as_str(), descriptor.as_slice())],
                &references,
                &[adoption_id],
            )
            .is_ok()
        );
        let error = reject_unmodeled_type_uses(
            "selected extension",
            [(register.as_str(), descriptor.as_slice())],
            &references,
            &[adoption_id],
        )
        .unwrap_err();
        assert!(error.to_string().contains(&register));
    }

    #[test]
    fn retained_register_cannot_hide_a_managed_form_using_the_same_defined_type() {
        let type_id = Uuid::from_u128(1);
        let register_id = Uuid::from_u128(3);
        let form_id = Uuid::from_u128(4);
        let register = register_id.to_string();
        let form = form_id.to_string();
        let body = format!("{form}.0");
        let template = format!("{}.0", Uuid::from_u128(5));
        let stored_register = format!(r##"{{"Pattern",{{"#",{type_id}}}}}"##);
        let form_descriptor = format!(
            r##"{{1,{{12,{{3,{{1,0,{form_id}}},"ExampleForm",{{0}},"",0,0,00000000-0000-0000-0000-000000000000,0}},0,1,{{2,{{"#",1708fdaa-cbce-4289-b373-07a5a74bee91,1}},{{"#",1708fdaa-cbce-4289-b373-07a5a74bee91,2}}}}}},0}}"##
        );
        let form_body = format!(r##"{{4,{{49,{{"Pattern",{{"#",{type_id}}}}}}},""}}"##);
        let stored_register =
            crate::restructure::names::deflate(stored_register.as_bytes()).unwrap();
        let form_descriptor =
            crate::restructure::names::deflate(form_descriptor.as_bytes()).unwrap();
        let form_body = crate::restructure::names::deflate(form_body.as_bytes()).unwrap();
        let template_body = crate::restructure::names::deflate(&[0xfe, 0x98]).unwrap();
        let references = [type_id.to_string()];
        let unrelated = [
            (template.as_str(), template_body.as_slice()),
            (register.as_str(), stored_register.as_slice()),
        ];
        reject_unmodeled_type_uses("selected extension", unrelated, &references, &[register_id])
            .unwrap();
        let error = reject_unmodeled_type_uses(
            "selected extension",
            unrelated.into_iter().chain([
                (body.as_str(), form_body.as_slice()),
                (form.as_str(), form_descriptor.as_slice()),
            ]),
            &references,
            &[register_id],
        )
        .unwrap_err();
        assert!(error.to_string().contains(&body));
    }

    #[test]
    fn reads_type_dependencies_in_an_ordinary_form_alongside_a_planned_change() {
        use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15};

        let type_id = Uuid::from_u128(1);
        let references = [type_id.to_string()];
        let form_id = Uuid::from_u128(4);
        let form = form_id.to_string();
        let body_name = format!("{form}.0");
        let descriptor = format!(
            r##"{{1,{{12,{{3,{{1,0,{form_id}}},"ExampleForm",{{0}},"",0,0,00000000-0000-0000-0000-000000000000,0}},0,0,{{2,{{"#",1708fdaa-cbce-4289-b373-07a5a74bee91,1}},{{"#",1708fdaa-cbce-4289-b373-07a5a74bee91,2}}}}}},0}}"##
        );
        let packed = crate::restructure::names::deflate(descriptor.as_bytes()).unwrap();
        let make_body = |text: &str| {
            let source = Format15Document::new(
                2,
                vec![
                    Format15Element::named("form", Some(text.as_bytes().to_vec())),
                    Format15Element::named("module", Some(b"// Module".to_vec())),
                ],
            );
            let mut body = Vec::new();
            write_format15(&mut body, &source).unwrap();
            crate::restructure::names::deflate(&body).unwrap()
        };
        let safe = make_body("{27,{0}}");
        let dependency = make_body(&format!(r##"{{27,{{"Pattern",{{"#",{type_id}}}}}}}"##));
        let check = |body: &[u8]| {
            reject_unmodeled_type_uses(
                "active extension",
                [
                    (form.as_str(), packed.as_slice()),
                    (body_name.as_str(), body),
                ],
                &references,
                &[],
            )
        };

        check(&safe).unwrap();
        assert!(
            check(&dependency)
                .unwrap_err()
                .to_string()
                .contains("uses the defined type")
        );
    }

    #[test]
    fn rejects_replacement_of_retained_defined_type_reference() {
        let replacement = std::str::from_utf8(WIDENED_ADOPTED_TYPE)
            .unwrap()
            .replace("CatalogRef.ТестРасширение_Свой", "CatalogRef.Other");
        let error =
            added_defined_type_members(Some(WIDENED_ADOPTED_TYPE), Some(replacement.as_bytes()))
                .unwrap_err();
        assert!(error.to_string().contains("removes an existing member"));
    }

    #[test]
    fn rejects_new_generated_ids_when_widening_an_existing_empty_adoption() {
        let widened = std::str::from_utf8(WIDENED_ADOPTED_TYPE).unwrap();
        let open = widened.find("<Type xsi:type=").unwrap();
        let end = widened[open..].find("</Type>").unwrap() + open + "</Type>".len();
        let empty = format!("{}<Type/>{}", &widened[..open], &widened[end..]);
        assert_eq!(
            added_defined_type_members(Some(empty.as_bytes()), Some(WIDENED_ADOPTED_TYPE))
                .unwrap()
                .len(),
            1
        );
        for id in [
            "d4000002-0000-4000-8000-000000000001",
            "d4000002-0000-4000-8000-000000000002",
        ] {
            let changed = widened.replace(id, "d4000002-0000-4000-8000-000000000003");
            let error =
                added_defined_type_members(Some(empty.as_bytes()), Some(changed.as_bytes()))
                    .unwrap_err();
            assert!(error.to_string().contains("changes the generated identity"));
        }
    }

    #[test]
    fn classifies_new_document_adoption_with_one_owned_variable_string() {
        let active = Scratch::new().unwrap();
        let proposed = Scratch::new().unwrap();
        std::fs::create_dir(proposed.0.join("Documents")).unwrap();
        let xml = r#"<MetaDataObject xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><Document uuid="aaaaaaaa-0000-4000-8000-000000000001"><Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>ReceiptLine</Name><ExtendedConfigurationObject>aaaaaaaa-0000-4000-8000-000000000002</ExtendedConfigurationObject><RegisterRecords/></Properties><ChildObjects><Attribute uuid="aaaaaaaa-0000-4000-8000-000000000003"><Properties><Name>ItemCode</Name><Type><Type>xs:string</Type><StringQualifiers><Length>50</Length><AllowedLength>Variable</AllowedLength></StringQualifiers></Type><FillFromFillingValue>false</FillFromFillingValue><FillValue xsi:type="xs:string"/><FillChecking>DontCheck</FillChecking><Indexing>DontIndex</Indexing><FullTextSearch>Use</FullTextSearch><DataHistory>Use</DataHistory></Properties></Attribute></ChildObjects></Document></MetaDataObject>"#;
        let object = |source: &str| {
            let doc = MetadataXml::parse(source.as_bytes()).unwrap();
            Object {
                family: "Documents".into(),
                kind: "Document".into(),
                uuid: id(doc.object().unwrap()).unwrap(),
                name: "ReceiptLine".into(),
                element: doc.object().unwrap().clone(),
                row: Brace::List(vec![]),
            }
        };
        let path = proposed.0.join("Documents/ReceiptLine.xml");
        std::fs::write(&path, xml).unwrap();
        let transition = classify(&active.0, &proposed.0, &[], &[object(xml)]).unwrap();
        assert!(!transition.is_empty());
        let fixed_length = xml.replace(">Variable<", ">Fixed<");
        std::fs::write(path, &fixed_length).unwrap();
        assert!(classify(&active.0, &proposed.0, &[], &[object(&fixed_length)]).is_err());
    }

    #[test]
    fn allocates_new_owned_constant_table_and_field_for_one_identity() {
        let active = Scratch::new().unwrap();
        let proposed = Scratch::new().unwrap();
        std::fs::create_dir(proposed.0.join("Constants")).unwrap();
        let xml = br#"<MetaDataObject><Constant uuid="aaaaaaaa-0000-4000-8000-000000000001"><Properties><Name>Flag</Name><Type><Type>xs:boolean</Type></Type><DataHistory>DontUse</DataHistory></Properties></Constant></MetaDataObject>"#;
        std::fs::write(proposed.0.join("Constants/Flag.xml"), xml).unwrap();
        let parsed = MetadataXml::parse(xml).unwrap();
        let new = [Object {
            family: "Constants".into(),
            kind: "Constant".into(),
            uuid: id(parsed.object().unwrap()).unwrap(),
            name: "Flag".into(),
            element: parsed.object().unwrap().clone(),
            row: Brace::List(vec![]),
        }];
        let transition = classify(&active.0, &proposed.0, &[], &new).unwrap();
        let steps = allocation_steps(&[], &new, &transition.objects.into_iter().collect()).unwrap();
        let [NameStep::Allocate(table), NameStep::Allocate(field)] = steps.as_slice() else {
            panic!("a new constant needs its table and value field");
        };
        assert_eq!((&table.uuid, &field.uuid), (&new[0].uuid, &new[0].uuid));
        assert_eq!((table.kind.as_str(), field.kind.as_str()), ("Const", "Fld"));
        let (names, _) = allocate_extension_names(
            &DbNames {
                max: 0,
                entries: vec![],
            },
            &DbNames {
                max: 0,
                entries: vec![],
            },
            &[70],
            &steps,
        )
        .unwrap();
        assert_eq!(names.number_of(&new[0].uuid, "Const"), Some(71));
        assert_eq!(names.number_of(&new[0].uuid, "Fld"), Some(72));
    }

    #[test]
    fn allocates_a_table_for_a_new_owned_enumeration() {
        let active = Scratch::new().unwrap();
        let proposed = Scratch::new().unwrap();
        std::fs::create_dir(proposed.0.join("Enums")).unwrap();
        std::fs::write(
            proposed.0.join("Enums/E.xml"),
            enumeration_source(&["A", "B"]),
        )
        .unwrap();
        let new = [enumeration(&["A", "B"])];
        let transition = classify(&active.0, &proposed.0, &[], &new).unwrap();
        let changed = transition.objects.into_iter().collect();
        let steps = allocation_steps(&[], &new, &changed).unwrap();
        let [NameStep::Allocate(request)] = steps.as_slice() else {
            panic!("new enumeration requires one physical table allocation")
        };
        assert_eq!(request.uuid, new[0].uuid);
        assert_eq!(request.kind, "Enum");
        let expected = parse_row(
            br#"{"Enum71","N",71,"",{2,{"ID",0,{1,{"R",0,0,"Enum71",2}},"",0},{"EnumOrder",0,{1,{"N",10,0,"",0}},"",0}},{0},{1,{"ByOrder",1,{2,"EnumOrder","ID"},0,0,0,{0},0,0}},1,"R",{0},{0},"",0,0}"#,
        )
        .unwrap();
        assert_eq!(ibcmd_restructure::schema::enumeration_entry(71), expected);

        let duplicate = [enumeration(&["A", "A"])];
        assert!(classify(&active.0, &proposed.0, &[], &duplicate).is_err());
    }

    fn scores_register(bonus: &str) -> Result<Object> {
        let xml = format!(
            r#"<MetaDataObject xmlns:v8="http://v8.1c.ru/8.1/data/core">
          <InformationRegister uuid="aaaaaaaa-0000-4000-8000-000000000001">
            <Properties>
              <Name>Scores</Name>
              <InformationRegisterPeriodicity>Nonperiodical</InformationRegisterPeriodicity>
              <WriteMode>Independent</WriteMode>
              <EnableTotalsSliceFirst>false</EnableTotalsSliceFirst>
              <EnableTotalsSliceLast>false</EnableTotalsSliceLast>
            </Properties>
            <ChildObjects>
              <Dimension uuid="aaaaaaaa-0000-4000-8000-000000000002">
                <Properties><Name>Code</Name><Type><v8:Type>xs:string</v8:Type>
                <v8:StringQualifiers><v8:Length>10</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers></Type></Properties>
              </Dimension>
              <Resource uuid="aaaaaaaa-0000-4000-8000-000000000003">
                <Properties><Name>Score</Name><Type><v8:Type>xs:decimal</v8:Type>
                <v8:NumberQualifiers><v8:Digits>5</v8:Digits><v8:FractionDigits>0</v8:FractionDigits><v8:AllowedSign>Any</v8:AllowedSign></v8:NumberQualifiers></Type></Properties>
              </Resource>
              {bonus}
            </ChildObjects>
          </InformationRegister>
        </MetaDataObject>"#
        );
        let element = MetadataXml::parse(xml.as_bytes())?.object()?.clone();
        Ok(Object {
            family: "InformationRegisters".into(),
            kind: element.name.clone(),
            uuid: id(&element)?,
            name: "Scores".into(),
            element,
            row: Brace::num(0),
        })
    }

    const BONUS: &str = r#"<Resource uuid="aaaaaaaa-0000-4000-8000-000000000004"><Properties>
        <Name>Bonus</Name><Type><v8:Type>xs:boolean</v8:Type></Type>
    </Properties></Resource>"#;

    #[test]
    fn retained_register_accepts_one_boolean_resource() -> Result<()> {
        let old = scores_register("")?;
        let new = scores_register(BONUS)?;
        validate_object_update(&old, &old)?;
        validate_object_update(&old, &new)?;
        assert!(validate_object_update(&new, &old).is_err());
        Ok(())
    }

    #[test]
    fn retained_register_refuses_unmeasured_field_changes() -> Result<()> {
        let old = scores_register("")?;
        for bonus in [
            BONUS.replace("xs:boolean", "xs:string"),
            BONUS.replace("xs:boolean", "xs:boolean</v8:Type><v8:Type>xs:string"),
            BONUS.replace("Bonus", "sCoRe"),
            BONUS.replace("000000000004", "000000000003"),
            BONUS.replace("Resource", "Dimension"),
            BONUS.replace("Resource", "Attribute"),
            format!(
                "{BONUS}{}",
                BONUS
                    .replace("Bonus", "Extra")
                    .replace("000000000004", "000000000005")
            ),
        ] {
            assert!(
                validate_object_update(&old, &scores_register(&bonus)?).is_err(),
                "{bonus}"
            );
        }
        let mut new = scores_register(BONUS)?;
        new.element
            .child_mut("ChildObjects")
            .unwrap()
            .children
            .swap(1, 2);
        assert!(validate_object_update(&old, &new).is_err());
        let mut retyped = scores_register(BONUS)?;
        let score = &mut retyped.element.child_mut("ChildObjects").unwrap().children[1];
        score
            .child_mut("Properties")
            .unwrap()
            .child_mut("Type")
            .unwrap()
            .children[0]
            .text = "xs:string".into();
        let refusal = validate_object_update(&old, &retyped).unwrap_err();
        assert!(
            refusal
                .to_string()
                .contains("changes or removes an existing Resource")
        );
        Ok(())
    }

    #[test]
    fn retained_register_reserves_one_field_and_copies_existing_values() -> Result<()> {
        let old = scores_register("")?;
        let new = scores_register(BONUS)?;
        let changed = BTreeSet::from([old.uuid.clone()]);
        let steps = allocation_steps(
            std::slice::from_ref(&old),
            std::slice::from_ref(&new),
            &changed,
        )?;
        let fields = old.field_ids()?;
        let mut names = DbNames {
            max: 0,
            entries: vec![],
        };
        names.append(&old.uuid, "InfoRg", 10)?;
        names.append(&fields[0], "Fld", 11)?;
        names.append(&fields[1], "Fld", 12)?;
        let (after, _) = allocate_extension_names(&names, &names, &[30], &steps)?;
        assert_eq!(after.entries.len(), names.entries.len() + 1);
        let bonus = boolean_register_update(&old.element, &new.element)?;
        assert_eq!(after.number_of(&bonus, "Fld"), Some(31));
        let context = DescriptorContext::standalone("2.20");
        let before = register_schema(&old.element, &names, &context)?;
        let next = register_schema(&new.element, &after, &context)?;
        let schema = DbSchema::from_tables(vec![before.clone()]).to_text();
        let plan = SchemaPlan::build(
            &schema,
            &[TableChange {
                before: Some(before),
                after: next,
            }],
        )?;
        let sql = plan.ddl()?;
        assert!(sql.contains("INSERT dbo._InfoRg10X1NG ([_Fld11],[_Fld12],[_Fld31]) SELECT [_Fld11],[_Fld12],CONVERT(binary(1),0x) FROM dbo._InfoRg10X1 WITH(TABLOCKX,HOLDLOCK)"));
        assert!(sql.contains(
            "FROM dbo._InfoRg10X1NG EXCEPT SELECT [_Fld11],[_Fld12] FROM dbo._InfoRg10X1"
        ));
        let after = DbSchema::parse(&plan.after)?;
        let table = after.named("InfoRg10")?;
        assert_eq!(table.indexes()?[0].fields, ["Fld11"]);
        assert_eq!(table.fields()?[2].types[0].tag, "L");
        Ok(())
    }

    fn enumeration_source(values: &[&str]) -> String {
        let mut xml = String::from(
            r#"<MetaDataObject><Enum uuid="aaaaaaaa-0000-4000-8000-000000000001"><Properties><Name>E</Name><DataHistory>DontUse</DataHistory></Properties><ChildObjects>"#,
        );
        for name in values {
            let guid = match *name {
                "A" => "aaaaaaaa-0000-4000-8000-000000000002",
                "B" => "aaaaaaaa-0000-4000-8000-000000000003",
                _ => "aaaaaaaa-0000-4000-8000-000000000004",
            };
            write!(xml,r#"<EnumValue uuid="{guid}"><Properties><Name>{name}</Name></Properties></EnumValue>"#).unwrap();
        }
        xml.push_str("</ChildObjects></Enum></MetaDataObject>");
        xml
    }

    fn enumeration(values: &[&str]) -> Object {
        let xml = enumeration_source(values);
        let parsed = MetadataXml::parse(xml.as_bytes()).unwrap();
        Object {
            family: "Enums".into(),
            kind: "Enum".into(),
            uuid: "aaaaaaaa-0000-4000-8000-000000000001".into(),
            name: "E".into(),
            element: parsed.object().unwrap().clone(),
            row: Brace::List(vec![]),
        }
    }
    fn context_schema(extra: Vec<FieldEntry>) -> Vec<Schema> {
        let f = |name: &str, tag: &str, a: u64| {
            FieldEntry::new(
                name,
                false,
                vec![crate::restructure::schema::TypeEntry::new(tag, a, 0, "", 0)],
            )
        };
        let table = |name: &str, mut fields: Vec<FieldEntry>| {
            fields.extend(extra.clone());
            Brace::List(vec![
                Brace::str(name),
                Brace::str("N"),
                Brace::num(1),
                Brace::str(""),
                list(fields.into_iter().map(|f| f.to_brace()).collect()),
                list(vec![]),
                list(vec![]),
                Brace::num(1),
                Brace::str("S"),
                list(vec![]),
                list(vec![]),
                Brace::str(""),
                Brace::num(0),
                Brace::num(0),
            ])
        };
        let service = table(
            "ExtensionsRestruct",
            vec![
                f("ExtDataID", "B", 16),
                f("RestructData", "B", 0x80000000),
                f("RestructDataInt", "N", 9),
                f("RestructDataType", "N", 9),
            ],
        );
        let registry = table(
            "ExtensionsInfo",
            vec![f("ID", "B", 16), f("ExtensionScope", "N", 2)],
        );
        vec![Schema {
            id: 0,
            status: 100,
            current: DbSchema::from_tables(vec![service, registry]).to_text(),
            created: EMPTY_GENERATION.to_vec(),
            dropped: EMPTY_GENERATION.to_vec(),
        }]
    }
    #[test]
    fn final_admission_sql_capability_accepts_evidenced_floor_and_denies_ambiguous_rows() {
        use crate::sql::{SqlRow, SqlValue};
        for (version, level) in [
            ("14.0.1000.169", 110),
            ("17.0.1135.8", 170),
            ("18.0.1.2", 110),
        ] {
            let mut queries = Vec::new();
            let result = with_structural_sql_capability(
                "target'quoted",
                |query| {
                    queries.push(query.to_owned());
                    let value = if queries.len() == 1 {
                        assert_eq!(
                            query,
                            "SELECT CONVERT(nvarchar(128), SERVERPROPERTY(N'ProductVersion'))"
                        );
                        SqlValue::Text(version.into())
                    } else {
                        assert!(query.contains("name=N'target''quoted'"));
                        SqlValue::Int(level)
                    };
                    Ok(vec![SqlRow {
                        result_set: 0,
                        values: vec![value],
                    }])
                },
                || Ok("planned"),
            )
            .unwrap();
            assert_eq!(result, "planned");
            assert_eq!(queries.len(), 2);
        }
        for rows in [
            vec![],
            vec![SqlRow {
                result_set: 0,
                values: vec![SqlValue::Int(17)],
            }],
            vec![
                SqlRow {
                    result_set: 0,
                    values: vec![SqlValue::Text("17.0.1.2".into())]
                };
                2
            ],
            vec![SqlRow {
                result_set: 0,
                values: vec![SqlValue::Text("17.0.1.2".into()), SqlValue::Int(1)],
            }],
        ] {
            assert!(
                with_structural_sql_capability::<()>(
                    "db",
                    |_| Ok(rows.clone()),
                    || panic!("ambiguous capability reached state/plan")
                )
                .is_err()
            );
        }
        for rows in [
            vec![],
            vec![SqlRow {
                result_set: 0,
                values: vec![SqlValue::Text("110".into())],
            }],
            vec![
                SqlRow {
                    result_set: 0,
                    values: vec![SqlValue::Int(110)]
                };
                2
            ],
        ] {
            let mut reads = 0;
            assert!(
                with_structural_sql_capability::<()>(
                    "db",
                    |_| {
                        reads += 1;
                        if reads == 1 {
                            Ok(vec![SqlRow {
                                result_set: 0,
                                values: vec![SqlValue::Text("17.0.1135.8".into())],
                            }])
                        } else {
                            Ok(rows.clone())
                        }
                    },
                    || panic!("missing/ambiguous/wrong-type compatibility reached state/plan")
                )
                .is_err()
            );
            assert_eq!(reads, 2);
        }
    }

    #[test]
    fn final_admission_sql_capability_refuses_before_catalog_or_plan_queries() {
        use crate::sql::{SqlRow, SqlValue};
        for (version, compatibility) in [
            (Some("13.0.6300.2"), Some(130)),
            (Some("10.50.6000.34"), Some(100)),
            (None, Some(150)),
            (Some("unknown"), Some(150)),
            (Some("14.0.1000.169"), Some(100)),
            (Some("17.0.1135.8"), None),
        ] {
            let entered = std::cell::Cell::new(false);
            let mut queries = Vec::new();
            let result = with_structural_sql_capability(
                "target",
                |query| {
                    queries.push(query.to_owned());
                    assert!(
                        !query.contains("TRY_CONVERT")
                            && !query.contains("STRING_AGG")
                            && !query.contains("sys.columns")
                    );
                    let value = if query.contains("ProductVersion") {
                        version
                            .map(|v| SqlValue::Text(v.into()))
                            .unwrap_or(SqlValue::Null)
                    } else {
                        compatibility.map(SqlValue::Int).unwrap_or(SqlValue::Null)
                    };
                    Ok(vec![SqlRow {
                        result_set: 0,
                        values: vec![value],
                    }])
                },
                || {
                    entered.set(true);
                    Ok(())
                },
            );
            assert!(
                result.is_err(),
                "unsupported/unknown capability must refuse: {version:?}/{compatibility:?}"
            );
            assert!(
                !entered.get(),
                "no state, catalog, DDL plan or publication may follow refusal"
            );
        }
    }

    #[test]
    fn final_admission_structural_plan_preserves_retained_tableless_identity() {
        use ibcmd_cf::{archive::decode_archive_uniform, payload::PayloadEncoding};
        use ibcmd_core::{
            artifact::StorageProfileId, limits::ResourceLimits, storage::StorageProvenance,
        };
        let set = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/1c-fixtures/coverage/8.5.1.1150/extensions/restructuring");
        let base = set.join("native/CovRestructureBaseline");
        let native_update = set.join("native/CovRestructureUpdate");
        let scratch = Scratch::new().unwrap();
        let next = scratch.0.join("after");
        for relative in crate::load::relative_files(&native_update).unwrap() {
            let target = next.join(&relative);
            std::fs::create_dir_all(target.parent().unwrap()).unwrap();
            std::fs::copy(native_update.join(&relative), target).unwrap();
        }
        let decode = |name: &str| {
            let packed = crate::module_blob::decode_base64_mime(
                &std::fs::read_to_string(set.join(format!("variants/{name}.cfe.b64"))).unwrap(),
            )
            .unwrap();
            decode_archive_uniform(
                std::io::Cursor::new(&packed),
                ResourceLimits::for_input_bytes(packed.len() as u64),
                StorageProfileId::parse("mssql-extension-8.3.27").unwrap(),
                StorageProvenance::new("public native Coverage combined admission regression")
                    .unwrap(),
                PayloadEncoding::RawDeflate,
            )
            .unwrap()
        };
        let active = decode("CovRestructureBaseline");
        let proposed = decode("CovRestructureUpdate");
        let old = objects(&base, active.image()).unwrap();
        let new = objects(&next, proposed.image()).unwrap();
        let changed = classify(&base, &next, &old, &new).unwrap();
        assert!(new.iter().any(|o| o.kind == "Catalog"
            && !old.iter().any(|before| before.uuid == o.uuid)
            && changed.objects.contains(&o.uuid)));
        let state = ExtensionRestructureState {
            params: vec![],
            schemas: vec![],
            services: vec![],
        };
        let control = plan_from_source_trees(
            &base,
            &next,
            active.image(),
            proposed.image(),
            [0; 16],
            &state,
        )
        .unwrap_err();
        assert!(
            format!("{control:#}").contains("extension schema row 1 is absent"),
            "valid native catalog additions must reach schema-state validation: {control:#}"
        );
        let form = next.join("CommonForms/Cov_ActivationForm.xml");
        let xml = std::fs::read_to_string(&form).unwrap();
        let model = MetadataXml::parse(xml.as_bytes()).unwrap();
        let old_id = model.object().unwrap().attr("uuid").unwrap();
        let changed = xml.replacen(
            &format!("uuid=\"{old_id}\""),
            "uuid=\"aaaaaaaa-0000-4000-8000-000000000099\"",
            1,
        );
        assert_ne!(changed, xml);
        std::fs::write(&form, changed).unwrap();
        let refusal = plan_from_source_trees(
            &base,
            &next,
            active.image(),
            proposed.image(),
            [0; 16],
            &state,
        )
        .unwrap_err();
        assert!(
            format!("{refusal:#}").contains("changes descriptor uuid"),
            "a valid schema addition must not override retained tableless identity refusal: {refusal:#}"
        );
        std::fs::write(&form, &xml).unwrap();
        let module = "Catalogs/Cov_Own/Ext/ObjectModule.bsl";
        assert!(base.join(module).is_file() && next.join(module).is_file());
        std::fs::remove_file(next.join(module)).unwrap();
        let refusal = plan_from_source_trees(
            &base,
            &next,
            active.image(),
            proposed.image(),
            [0; 16],
            &state,
        )
        .unwrap_err();
        assert!(
            format!("{refusal:#}").contains("source-transition refusal")
                && format!("{refusal:#}").contains(module),
            "a valid schema addition must not override an unmodeled retained-body refusal: {refusal:#}"
        );
    }
    #[test]
    fn final_admission_skipped_assets_preserve_source_rules_and_form_module_exception() {
        for (path, admitted) in [
            ("Catalogs/Existing/Ext/ObjectModule.bsl", false),
            ("Catalogs/Existing/Forms/Flow.xml", false),
            ("Catalogs/Existing/Templates/Print.xml", false),
            ("Ext/SessionModule.bsl", false),
            ("DataProcessors/Existing/Other/Unknown.xml", false),
            ("DataProcessors/Existing/Ext/ObjectModule.bsl", true),
            ("DataProcessors/Existing/Forms/Flow.xml", true),
            ("Catalogs/Existing/Forms/Flow/Ext/Form/Module.bsl", true),
        ] {
            for added in [false, true] {
                let base = Scratch::new().unwrap();
                let next = Scratch::new().unwrap();
                let target = if added { &next.0 } else { &base.0 }.join(path);
                std::fs::create_dir_all(target.parent().unwrap()).unwrap();
                std::fs::write(target, b"source asset").unwrap();
                assert_eq!(
                    classify(&base.0, &next.0, &[], &[]).is_ok(),
                    admitted,
                    "{path}, added={added}"
                );
            }
        }
    }
    #[test]
    fn service_context_is_copied_and_guarded_without_nullable_default_guesses() {
        let fields = vec![
            FieldEntry::new(
                "DataSeparationUse901",
                false,
                vec![crate::restructure::schema::TypeEntry::new("L", 0, 0, "", 0)],
            ),
            FieldEntry::new(
                "Fld902",
                true,
                vec![crate::restructure::schema::TypeEntry::new(
                    "S", 0x8000000a, 0, "", 0,
                )],
            ),
        ];
        let scope = ServiceScope::from_schemas(&context_schema(fields), [1; 16]).unwrap();
        assert_eq!(scope.insert_columns(), ",[_DataSeparationUse901],[_Fld902]");
        assert_eq!(
            scope.insert_values(),
            ",ctx.[_DataSeparationUse901],ctx.[_Fld902]"
        );
        let predicate = scope.predicate("r");
        assert!(predicate.contains("ctx._ExtensionScope=1"));
        assert!(predicate.contains("ctx.[_DataSeparationUse901]=0x00"));
        assert!(predicate.contains(
            "ctx.[_Fld902]=r.[_Fld902] OR (ctx.[_Fld902] IS NULL AND r.[_Fld902] IS NULL)"
        ));
        assert!(ServiceScope::from_schemas(&[], [1; 16]).is_err());
        let bad = vec![FieldEntry::new(
            "UnknownScope",
            true,
            vec![crate::restructure::schema::TypeEntry::new(
                "S", 10, 0, "", 0,
            )],
        )];
        assert!(ServiceScope::from_schemas(&context_schema(bad), [1; 16]).is_err());
    }

    #[test]
    fn predefined_job_instances_refuse_before_schema_planning() {
        let mut job = enumeration(&[]);
        job.kind = "ScheduledJob".into();
        job.family = "ScheduledJobs".into();
        job.element.name = "ScheduledJob".into();
        let p = job
            .element
            .children
            .iter_mut()
            .find(|c| c.name == "Properties")
            .unwrap();
        p.children.push(Element {
            name: "Predefined".into(),
            text: "true".into(),
            ..Element::default()
        });
        assert!(
            validate_new(&job)
                .unwrap_err()
                .to_string()
                .contains("predefined scheduled-job")
        );
        let p = job
            .element
            .children
            .iter_mut()
            .find(|c| c.name == "Properties")
            .unwrap();
        p.children
            .iter_mut()
            .find(|c| c.name == "Predefined")
            .unwrap()
            .text = "false".into();
        assert!(validate_new(&job).is_ok());
    }

    #[test]
    fn retained_paths_cannot_replace_old_data_object_identities() {
        let before = enumeration(&["A"]);
        let mut after = before.clone();
        after.uuid = "aaaaaaaa-0000-4000-8000-000000000099".into();
        assert!(validate_identities(&[before.clone()], &[after]).is_err());
        let mut renamed = before.clone();
        renamed.name = "Renamed".into();
        assert!(validate_identities(&[before.clone()], &[renamed]).is_err());
        assert!(validate_identities(&[before.clone()], &[before]).is_ok());
    }

    #[test]
    fn enum_values_can_only_append_without_reordering_or_replacing_existing_ids() {
        let old = enumeration(&["A", "B"]);
        assert!(validate_object_update(&old, &enumeration(&["A", "B", "C"])).is_ok());
        for changed in [vec!["A", "C", "B"], vec!["B", "A", "C"], vec!["A", "C"]] {
            assert!(
                validate_object_update(&old, &enumeration(&changed)).is_err(),
                "{changed:?}"
            );
        }
    }
    #[test]
    fn data_processor_dialog_paths_do_not_request_sql_schema_planning() {
        let base = Scratch::new().unwrap();
        let next = Scratch::new().unwrap();
        for root in [&base.0, &next.0] {
            std::fs::create_dir_all(root.join("DataProcessors/Tools/Forms/Import/Ext")).unwrap();
        }
        std::fs::write(base.0.join("DataProcessors/Tools.xml"), b"before").unwrap();
        std::fs::write(next.0.join("DataProcessors/Tools.xml"), b"after").unwrap();
        std::fs::write(
            next.0.join("DataProcessors/Tools/Forms/Import.xml"),
            b"form descriptor",
        )
        .unwrap();
        std::fs::write(
            next.0
                .join("DataProcessors/Tools/Forms/Import/Ext/Form.xml"),
            b"form body",
        )
        .unwrap();
        assert!(classify(&base.0, &next.0, &[], &[]).unwrap().is_empty());
        std::fs::create_dir_all(next.0.join("Unmodeled")).unwrap();
        std::fs::write(next.0.join("Unmodeled/Object.xml"), b"unknown").unwrap();
        assert!(classify(&base.0, &next.0, &[], &[]).is_err());
    }
}
