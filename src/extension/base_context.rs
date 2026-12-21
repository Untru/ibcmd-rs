//! Reference context of an extension's main configuration. Context names are
//! lookup-only: no object from the main configuration becomes a CFE row.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, bail};

use crate::legacy_version::InfobaseConfigSourceVersion;
use crate::metadata_model::{
    DescriptorContext,
    index::ConfigIndex,
    types::{is_uuid, type_pattern},
    xml::MetadataXml,
};
use crate::mssql_dump::extension::{BaseIndexProvider, ResolvedIndexes};

pub(crate) fn read(root: &Path, version: InfobaseConfigSourceVersion) -> Result<ResolvedIndexes> {
    let root = std::fs::canonicalize(root).context("resolve the main configuration source")?;
    let path = root.join("Configuration.xml");
    let bytes = std::fs::read(&path)
        .with_context(|| format!("read main configuration {}", path.display()))?;
    let document = MetadataXml::parse(&bytes)?;
    let object = document.object()?;
    if object.name != "Configuration" || super::build::is_extension_root(object) {
        bail!("--base-source must be a main configuration XML dump, not an extension");
    }
    if document.version() != Some(version.as_str()) {
        bail!(
            "--base-source XML version {:?} differs from {}",
            document.version(),
            version.as_str()
        );
    }
    let context = DescriptorContext::new(&root, version.as_str())?;
    let index = &context.index;
    let mut type_index = BTreeMap::new();
    let mut object_refs = BTreeMap::new();
    let mut role_field_refs = BTreeMap::new();
    for generated in index.generated_types.values() {
        insert(
            &mut type_index,
            &generated.type_id,
            format!("cfg:{}", generated.name),
        )?;
    }
    for entry in index
        .objects
        .values()
        .filter(|entry| entry.kind != "Configuration")
    {
        insert(&mut object_refs, &entry.uuid, entry.full_name.clone())?;
    }
    // Copied objects may own identically named fields with the same UUID.
    // Keep their qualified declarations in the source, but never bind a
    // global UUID lookup to whichever owner happened to be visited last.
    let mut scoped_role_fields = BTreeMap::<String, BTreeMap<String, String>>::new();
    let mut ambiguous_fields = BTreeMap::<String, String>::new();
    for (name, id) in &index.children {
        let key = id.to_ascii_lowercase();
        if let Some(fields) = scoped_role_fields.get_mut(&key) {
            add_catalog_field(fields, id, name)?;
            continue;
        }
        if let Some(previous) = object_refs.get(&key)
            && catalog_field(previous).is_some()
            && catalog_field(name).is_some()
        {
            let fields = scoped_role_fields.entry(key.clone()).or_default();
            add_catalog_field(fields, id, previous)?;
            add_catalog_field(fields, id, name)?;
            object_refs.remove(&key);
            role_field_refs.remove(&key);
            continue;
        }
        if let Some(previous) = ambiguous_fields.get(&key) {
            if !same_field_in_different_owners(previous, name) {
                bail!("ambiguous main-configuration reference UUID {id}: {previous}, {name}");
            }
            continue;
        }
        if object_refs
            .get(&key)
            .is_some_and(|previous| same_field_in_different_owners(previous, name))
        {
            object_refs.remove(&key);
            role_field_refs.remove(&key);
            ambiguous_fields.insert(key, name.clone());
            continue;
        }
        insert(&mut object_refs, id, name.clone())?;
        let mut parts = name.rsplit('.');
        if let (
            Some(field),
            Some(
                "Attribute"
                | "Dimension"
                | "Resource"
                | "AccountingFlag"
                | "ExtDimensionAccountingFlag"
                | "AddressingAttribute",
            ),
        ) = (parts.next(), parts.next())
        {
            insert(&mut role_field_refs, id, field.to_owned())?;
        }
    }
    let mut form_sources = BTreeMap::new();
    let mut common_form_types = BTreeMap::new();
    for entry in index
        .objects
        .values()
        .filter(|entry| matches!(entry.kind.as_str(), "Form" | "CommonForm"))
    {
        if entry.kind == "CommonForm" {
            let descriptor = MetadataXml::parse(&std::fs::read(&entry.path)?)?;
            let form_type = descriptor.object()?.path(&["Properties", "FormType"]);
            if let Some(form_type) = form_type.and_then(|field| match field.text.as_str() {
                "Managed" => Some(crate::mssql_dump::DeclaredFormType::Managed),
                "Ordinary" => Some(crate::mssql_dump::DeclaredFormType::Ordinary),
                _ => None,
            }) {
                common_form_types.insert(entry.uuid.to_ascii_lowercase(), form_type);
            }
        }
        let path = entry.path.with_extension("").join("Ext/Form.xml");
        let form = match std::fs::canonicalize(&path) {
            Ok(form) => form,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(error).with_context(|| format!("resolve main form {}", path.display()));
            }
        };
        if !form.starts_with(&root) {
            bail!(
                "main form {} resolves outside the supplied source",
                path.display()
            );
        }
        if form_sources
            .insert(entry.uuid.to_ascii_lowercase(), form)
            .is_some()
        {
            bail!("more than one main form declares UUID {}", entry.uuid);
        }
    }
    let mut constant_type_patterns = BTreeMap::new();
    let mut table_fields = BTreeMap::new();
    for entry in index
        .objects
        .values()
        .filter(|entry| matches!(entry.kind.as_str(), "Catalog" | "InformationRegister"))
    {
        let declaration = (|| -> Result<_> {
            let doc = MetadataXml::parse(&std::fs::read(&entry.path)?)?;
            let properties = doc
                .object()?
                .child("Properties")
                .context("table Properties")?;
            if entry.kind == "InformationRegister" {
                let periodical = ibcmd_format_schema::information_register::PERIODICITY_VALUES
                    .from_xml(properties.child_text("InformationRegisterPeriodicity"))
                    .and_then(|entry| entry.xml)
                    .map(|periodicity| periodicity != "Nonperiodical");
                return Ok(ibcmd_form_body::MetadataTableStandardAttributes {
                    periodical,
                    ..Default::default()
                });
            }
            let boolean = |name: &str| match properties.child_text(name) {
                Some("true") => Some(true),
                Some("false") => Some(false),
                _ => None,
            };
            Ok(ibcmd_form_body::MetadataTableStandardAttributes {
                code_length: properties
                    .child_text("CodeLength")
                    .and_then(|v| v.parse().ok()),
                description_length: properties
                    .child_text("DescriptionLength")
                    .and_then(|v| v.parse().ok()),
                owned: properties
                    .child("Owners")
                    .map(|owners| !owners.children.is_empty()),
                hierarchical: boolean("Hierarchical"),
                folder_hierarchy: match properties.child_text("HierarchyType") {
                    Some("HierarchyFoldersAndItems") => Some(true),
                    Some("HierarchyItems") => Some(false),
                    _ => None,
                },
                periodical: None,
            })
        })();
        if let Ok(fields) = declaration {
            table_fields.insert(entry.uuid.to_ascii_lowercase(), fields);
        }
    }
    for entry in index
        .objects
        .values()
        .filter(|entry| entry.kind == "Constant")
    {
        // An unrelated constant need not be compilable for an extension to
        // use this index. If this one's type cannot be resolved, leave it
        // absent: the adopted-constant compiler refuses a missing type
        // rather than guessing. The actual XML is read-only.
        let pattern = (|| {
            let doc = MetadataXml::parse(&std::fs::read(&entry.path)?)?;
            let object = doc.object()?;
            let type_element = object
                .path(&["Properties", "Type"])
                .context("Constant Type")?;
            type_pattern(Some(type_element), &context)
        })();
        if let Ok(pattern) = pattern
            && pattern.as_list().is_some_and(|members| members.len() > 1)
        {
            constant_type_patterns.insert(entry.uuid.clone(), pattern);
        }
    }
    Ok(ResolvedIndexes {
        type_index,
        object_refs,
        role_field_refs,
        scoped_role_fields,
        form_sources,
        common_form_types,
        main_source_root: Some(root),
        table_fields,
        constant_type_patterns,
        compatibility_mode: index.compatibility_mode.clone(),
    })
}

/// A read-only input cannot also be the output, including through an existing
/// directory link. Resolve the existing part of a not-yet-created output.
pub(crate) fn require_separate_destination(root: &Path, destination: &Path) -> Result<()> {
    let root = std::fs::canonicalize(root)?;
    let output = std::path::absolute(destination)?;
    let mut ancestor = output.as_path();
    let resolved = loop {
        match std::fs::canonicalize(ancestor) {
            Ok(path) => {
                let relative = output.strip_prefix(ancestor)?;
                if relative
                    .components()
                    .any(|part| part == std::path::Component::ParentDir)
                {
                    bail!("cannot resolve parent traversal in a not-yet-created output path");
                }
                break path.join(relative);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                ancestor = ancestor.parent().context("cannot resolve output path")?;
            }
            Err(error) => return Err(error.into()),
        }
    };
    if resolved.starts_with(&root) || root.starts_with(&resolved) {
        bail!("--base-source and output must be separate paths");
    }
    Ok(())
}

fn catalog_field(path: &str) -> Option<(&str, &str)> {
    let (owner, field) = path.split_once(".Attribute.")?;
    let catalog = owner.strip_prefix("Catalog.")?;
    (!catalog.is_empty() && !field.is_empty() && !catalog.contains('.') && !field.contains('.'))
        .then_some((owner, field))
}

fn add_catalog_field(fields: &mut BTreeMap<String, String>, id: &str, name: &str) -> Result<()> {
    let Some((owner, field)) = catalog_field(name) else {
        bail!("ambiguous main-configuration reference UUID {id}: catalog attributes and {name}");
    };
    if let Some(previous) = fields.insert(owner.to_owned(), field.to_owned()) {
        bail!(
            "ambiguous main-configuration reference UUID {id}: {owner}.Attribute.{previous}, {name}"
        );
    }
    Ok(())
}

fn same_field_in_different_owners(left: &str, right: &str) -> bool {
    fn field(path: &str) -> Option<(&str, &str, &str, &str)> {
        let mut parts = path.split('.');
        let result = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
        (parts.next().is_none() && matches!(result.2, "Attribute" | "Dimension" | "Resource"))
            .then_some(result)
    }
    matches!((field(left), field(right)),
        (Some((kind, owner, member, name)), Some((other_kind, other_owner, other_member, other_name)))
            if kind == other_kind && owner != other_owner && member == other_member && name == other_name)
}

fn insert(map: &mut BTreeMap<String, String>, id: &str, name: String) -> Result<()> {
    if !is_uuid(id) {
        bail!("invalid main-configuration reference UUID {id}");
    }
    if let Some(previous) = map.insert(id.to_ascii_lowercase(), name.clone())
        && previous != name
    {
        bail!("ambiguous main-configuration reference UUID {id}: {previous}, {name}");
    }
    Ok(())
}

pub(crate) fn install(index: &mut ConfigIndex, base: &ResolvedIndexes) -> Result<()> {
    for (id, pattern) in &base.constant_type_patterns {
        if let Some(previous) = index
            .external_constant_patterns
            .insert(id.clone(), pattern.clone())
            && previous != *pattern
        {
            bail!("ambiguous main-configuration Constant Type for {id}");
        }
    }
    for (id, name) in &base.type_index {
        let Some(local) = name.strip_prefix("cfg:") else {
            continue;
        };
        if let Some(previous) = index.external_types.insert(local.to_owned(), id.clone())
            && previous != *id
        {
            bail!("ambiguous main-configuration type {name}");
        }
    }
    let mut ambiguous = BTreeSet::new();
    for (id, name) in &base.object_refs {
        // SQL also reports non-unique short names for nested metadata objects.
        // Exclude those names instead of selecting an arbitrary identifier.
        if !is_uuid(id) || ambiguous.contains(name) {
            continue;
        }
        if let Some(previous) = index.external_objects.insert(name.clone(), id.clone())
            && previous != *id
        {
            index.external_objects.remove(name);
            ambiguous.insert(name.clone());
        }
    }
    Ok(())
}

pub(crate) fn install_source(
    source: &mut crate::module_blob::MetadataSourceContext,
    base: &ResolvedIndexes,
) -> Result<()> {
    let mut lookup = ConfigIndex::default();
    install(&mut lookup, base)?;
    source.set_external_references(lookup.external_types, lookup.external_objects);
    source.set_scoped_role_fields(&base.scoped_role_fields);
    source.set_external_form_sources(base.form_sources.clone());
    source.set_external_common_form_types(
        base.common_form_types
            .iter()
            .map(|(key, kind)| (key.clone(), kind.xml_name()))
            .collect(),
    );
    if let Some(root) = &base.main_source_root {
        source.set_external_metadata_source(root.clone());
    }
    Ok(())
}

pub(crate) fn install_descriptor(
    context: &mut crate::metadata_model::DescriptorContext,
    base: &ResolvedIndexes,
) -> Result<()> {
    install(&mut context.index, base)?;
    context
        .source
        .set_scoped_role_fields(&base.scoped_role_fields);
    context.source.set_external_references(
        context.index.external_types.clone(),
        context.index.external_objects.clone(),
    );
    context
        .source
        .set_external_form_sources(base.form_sources.clone());
    context.source.set_external_common_form_types(
        base.common_form_types
            .iter()
            .map(|(key, kind)| (key.clone(), kind.xml_name()))
            .collect(),
    );
    if let Some(root) = &base.main_source_root {
        context.source.set_external_metadata_source(root.clone());
    }
    Ok(())
}

pub(super) fn provider(base: &ResolvedIndexes) -> BaseIndexProvider {
    let base = base.clone();
    Arc::new(move || Some(base.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copied_fields_do_not_hide_other_uuid_collisions() {
        let name = "DataProcessor.First.Attribute.Flag";
        assert!(same_field_in_different_owners(
            name,
            "DataProcessor.Second.Attribute.Flag"
        ));
        for other in [
            "DataProcessor.Second",
            "Catalog.Second.Attribute.Flag",
            "DataProcessor.Second.Attribute.Other",
            "DataProcessor.Second.Dimension.Flag",
            "DataProcessor.Second.TabularSection.Rows.Attribute.Flag",
        ] {
            assert!(!same_field_in_different_owners(name, other));
        }
    }

    #[test]
    fn reads_catalog_fields_from_the_base_source_by_object_id() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/1c-fixtures/coverage/8.3.27.2214/extensions/combined-real-world/input/base");
        let indexes = read(&base, InfobaseConfigSourceVersion::V2_20).unwrap();
        let (uuid, _) = indexes
            .object_refs
            .iter()
            .find(|(_, name)| name.as_str() == "Catalog.CovBase")
            .expect("catalogue in native base fixture");
        let fields = indexes
            .table_fields
            .get(uuid)
            .expect("catalogue declaration");
        assert_eq!(fields.code_length, Some(9));
        assert_eq!(fields.description_length, Some(25));
        assert_eq!(fields.owned, Some(false));
        assert_eq!(fields.hierarchical, Some(false));
        let (uuid, _) = indexes
            .object_refs
            .iter()
            .find(|(_, name)| name.as_str() == "InformationRegister.CovAdoptedRegister")
            .expect("register in native base fixture");
        assert_eq!(indexes.table_fields[uuid].periodical, Some(false));
    }

    #[test]
    fn ambiguous_base_names_do_not_prevent_unambiguous_lookups() {
        let base = ResolvedIndexes {
            object_refs: BTreeMap::from([
                (
                    "10000000-0000-4000-8000-000000000001".to_owned(),
                    "Form.Choice".to_owned(),
                ),
                (
                    "10000000-0000-4000-8000-000000000002".to_owned(),
                    "Form.Choice".to_owned(),
                ),
                (
                    "10000000-0000-4000-8000-000000000003".to_owned(),
                    "Catalog.Item".to_owned(),
                ),
            ]),
            ..Default::default()
        };
        let mut index = ConfigIndex::default();
        install(&mut index, &base).unwrap();
        assert_eq!(
            index.uuid_of("Catalog.Item"),
            Some("10000000-0000-4000-8000-000000000003")
        );
        assert_eq!(index.uuid_of("Form.Choice"), None);
    }
}
