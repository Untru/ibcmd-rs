//! Build the private main-project view consumed by the CFE compiler.
//! The source settings and metadata outside this view remain authoritative
//! for a full conversion of the main configuration.
//!
//! Instead of staging and full-converting the entire main EDT configuration
//! (tens of thousands of `.bsl`, unused `.form`, `.mxlx`, `.dcs`, `.addin`
//! assets), this module projects ONLY:
//! - `DT-INF/PROJECT.PMF` (and optional `.project`),
//! - all metadata `.mdo` descriptors (needed for UUID, `GeneratedType`,
//!   `Catalog` standard-attribute, `Constant` type-pattern, and
//!   `InformationRegister` field lookups), and
//! - ONLY the form directories (`Form.form` + form-local sidecars, excluding
//!   `.bsl`) whose base UUID is actually adopted by the extension.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use ibcmd_xml::source_tree::{SourceEntry, SourcePath, SourceTree};
use ibcmd_xml::{
    Attribute, AttributeKind, LexicalPolicy, QName, XmlElement, XmlNode, XmlReader, XmlText,
    XmlWriter,
};
use rayon::prelude::*;

use crate::conversion::{PreparedBaseReferenceImport, prepare_edt_base_reference_stage};

pub(super) fn prepare_from_edt_dir(
    base_dir: &Path,
    extension: &SourceTree,
    scratch: &Path,
    profile: &str,
    base_overrides: Option<&SourceTree>,
) -> Result<PreparedBaseReferenceImport> {
    let adopted_forms = collect_adopted_form_uuids(extension)?;
    let overrides: BTreeMap<&str, &[u8]> = base_overrides
        .into_iter()
        .flat_map(|tree| tree.entries().iter())
        .map(|entry| (entry.path().as_str(), entry.bytes()))
        .collect();
    let pruned = scratch.join("base-reference-project");
    let pruned_src = pruned.join("src");
    fs::create_dir_all(&pruned_src)?;

    // Copy required project manifest and optional Eclipse descriptor.
    require_no_redirect_ancestors(base_dir, "DT-INF/PROJECT.PMF")?;
    copy_required_file(
        &base_dir.join("DT-INF/PROJECT.PMF"),
        &pruned.join("DT-INF/PROJECT.PMF"),
    )?;
    let dot_project = base_dir.join(".project");
    if dot_project.try_exists()? {
        copy_required_file(&dot_project, &pruned.join(".project"))?;
    }

    let base_src = base_dir.join("src");
    require_ordinary_dir(&base_src)?;
    // Copy root Configuration MdPicture sidecars (Logo, Splash, MainSectionPicture)
    // required by the EDT reader when declared in Configuration.mdo.
    copy_configuration_pictures(
        &base_src.join("Configuration"),
        &pruned_src.join("Configuration"),
    )?;
    let mdo_files = collect_mdo_relative_paths(&base_src)?;

    // Process and stage all .mdo descriptors in parallel while discovering
    // which base form directories correspond to the extension's adopted forms.
    let form_dir_groups: Vec<Vec<String>> = mdo_files
        .par_iter()
        .map(|rel| {
            stage_mdo_and_collect_adopted_forms(
                &base_src,
                &pruned_src,
                rel,
                &adopted_forms,
                &overrides,
            )
            .with_context(|| format!("EDT base src/{rel}"))
        })
        .collect::<Result<Vec<_>>>()?;

    let adopted_form_dirs: BTreeSet<String> = form_dir_groups.into_iter().flatten().collect();

    // Stage ONLY the base form directories actually adopted by the extension
    // (Form.form + form-local sidecars like ListSettings.dcss / SpreadsheetData.mxlx,
    // excluding .bsl modules and already-staged .mdo descriptors).
    adopted_form_dirs.par_iter().try_for_each(|form_dir_rel| {
        let src_form_dir = base_src.join(form_dir_rel);
        if !src_form_dir.try_exists()? {
            return Ok::<(), anyhow::Error>(());
        }
        copy_form_assets_dir(
            &src_form_dir,
            &pruned_src.join(form_dir_rel),
            form_dir_rel,
            &overrides,
        )
        .with_context(|| format!("EDT base adopted form src/{form_dir_rel}"))
    })?;

    prepare_edt_base_reference_stage(&pruned, profile)
}

/// Reads the minimal EDT base view (`DT-INF/PROJECT.PMF`, optional `.project`,
/// `src/Configuration/Configuration.mdo`, any `src/Languages/<slot>/<slot>.tlx`,
/// plus ONLY the base owner `.mdo` and `Form.form` files referenced by the
/// extension's forms for form translation authority and detached-form proof)
/// without loading tens of thousands of unrelated base files into RAM.
pub(super) fn read_edt_base_envelope(
    base_dir: &Path,
    extension: &SourceTree,
) -> Result<SourceTree> {
    require_ordinary_dir(base_dir)?;
    let mut entries = Vec::new();
    for (relative, required) in [
        ("DT-INF/PROJECT.PMF", true),
        (".project", false),
        (".settings/com.e1c.langtool.v8.dt.prefs", false),
        (".settings/translation_storages.yml", false),
        ("src/Configuration/Configuration.mdo", true),
    ] {
        if !require_no_redirect_ancestors_if_present(base_dir, relative)? {
            if required {
                anyhow::bail!("missing EDT base {relative}");
            }
            continue;
        }
        let full = base_dir.join(relative);
        match fs::symlink_metadata(&full) {
            Ok(meta) => {
                ensure!(
                    meta.is_file() && !is_redirect(&meta),
                    "unsafe EDT base envelope file {}",
                    full.display()
                );
                let bytes = fs::read(&full)
                    .with_context(|| format!("read EDT base envelope {}", full.display()))?;
                entries.push(SourceEntry::from_bytes(SourcePath::new(relative)?, bytes)?);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound && !required => {}
            Err(error) => {
                return Err(error).with_context(|| format!("missing EDT base {relative}"));
            }
        }
    }

    if require_no_redirect_ancestors_if_present(base_dir, "src/Languages/placeholder")? {
        let languages_dir = base_dir.join("src/Languages");
        if let Ok(meta) = fs::symlink_metadata(&languages_dir)
            && meta.is_dir()
            && !is_redirect(&meta)
        {
            for child in fs::read_dir(&languages_dir)? {
                let child = child?;
                let child_meta = fs::symlink_metadata(child.path())?;
                if !child_meta.is_dir() || is_redirect(&child_meta) {
                    continue;
                }
                let Some(slot) = child.file_name().to_str().map(str::to_owned) else {
                    continue;
                };
                let tlx_path = child.path().join(format!("{slot}.tlx"));
                if let Ok(tlx_meta) = fs::symlink_metadata(&tlx_path)
                    && tlx_meta.is_file()
                    && !is_redirect(&tlx_meta)
                {
                    let rel = format!("src/Languages/{slot}/{slot}.tlx");
                    let bytes = fs::read(&tlx_path)?;
                    entries.push(SourceEntry::from_bytes(SourcePath::new(rel)?, bytes)?);
                }
            }
        }
    }

    let mut form_lookup_paths = BTreeSet::new();
    for entry in extension.entries() {
        let Some(directory) = entry.path().as_str().strip_suffix("/Form.form") else {
            continue;
        };
        let directory = directory.strip_suffix("/BaseForm").unwrap_or(directory);
        if let Some(name) = directory.strip_prefix("src/CommonForms/")
            && !name.contains('/')
        {
            form_lookup_paths.insert(format!("{directory}/{name}.mdo"));
            form_lookup_paths.insert(format!("{directory}/Form.form"));
        } else if let Some((owner, name)) = directory.rsplit_once("/Forms/")
            && owner.starts_with("src/")
            && !name.contains('/')
            && let Some(parent) = owner.rsplit('/').next()
        {
            form_lookup_paths.insert(format!("{owner}/{parent}.mdo"));
            form_lookup_paths.insert(format!("{directory}/Form.form"));
        }
    }

    for relative in form_lookup_paths {
        if relative == "src/Configuration/Configuration.mdo" {
            continue;
        }
        if !require_no_redirect_ancestors_if_present(base_dir, &relative)? {
            continue;
        }
        let full = base_dir.join(&relative);
        match fs::symlink_metadata(&full) {
            Ok(meta) => {
                ensure!(
                    meta.is_file() && !is_redirect(&meta),
                    "unsafe EDT base form context file {}",
                    full.display()
                );
                let bytes = fs::read(&full)
                    .with_context(|| format!("read EDT base form context {}", full.display()))?;
                entries.push(SourceEntry::from_bytes(SourcePath::new(relative)?, bytes)?);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("read EDT base form context {relative}"));
            }
        }
    }

    Ok(SourceTree::new(entries)?)
}

fn collect_adopted_form_uuids(extension: &SourceTree) -> Result<BTreeSet<String>> {
    let mut uuids = BTreeSet::new();
    for entry in extension.entries() {
        let path = entry.path().as_str();
        if !path.starts_with("src/") || !path.ends_with(".mdo") {
            continue;
        }
        let bytes = entry.bytes();
        // Fast pre-filter: skip .mdo files that cannot declare an adopted form.
        if !bytes_contains(bytes, b"extendedConfigurationObject") {
            continue;
        }
        let document = XmlReader::from_slice(bytes)
            .with_context(|| format!("parse extension descriptor {path}"))?;
        let root = document.root();
        if root.name().local() == "CommonForm" {
            if let Some(base_id) = ordinary_attr(root, "extendedConfigurationObject") {
                uuids.insert(base_id.trim().to_ascii_lowercase());
            }
            continue;
        }
        for node in root.children() {
            let XmlNode::Element(element) = node else {
                continue;
            };
            if element.name().local() == "forms"
                && let Some(base_id) = ordinary_attr(element, "extendedConfigurationObject")
            {
                uuids.insert(base_id.trim().to_ascii_lowercase());
            }
        }
    }
    Ok(uuids)
}

fn collect_mdo_relative_paths(src_root: &Path) -> Result<Vec<String>> {
    let mut result = Vec::new();
    let mut stack: Vec<(PathBuf, String)> = vec![(src_root.to_path_buf(), String::new())];
    while let Some((dir, prefix)) = stack.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            let meta = fs::symlink_metadata(&path)?;
            ensure!(
                !is_redirect(&meta),
                "symbolic link or reparse point is forbidden in EDT base: {}",
                path.display()
            );
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| anyhow::anyhow!("non-UTF8 filename in EDT base"))?;
            let rel = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            if meta.is_dir() {
                stack.push((path, rel));
            } else if meta.is_file() && rel.ends_with(".mdo") {
                result.push(rel);
            }
        }
    }
    Ok(result)
}

fn stage_mdo_and_collect_adopted_forms(
    base_src: &Path,
    pruned_src: &Path,
    rel: &str,
    adopted_forms: &BTreeSet<String>,
    overrides: &BTreeMap<&str, &[u8]>,
) -> Result<Vec<String>> {
    let source_key = format!("src/{rel}");
    let bytes: std::borrow::Cow<'_, [u8]> = match overrides.get(source_key.as_str()) {
        Some(overridden) => std::borrow::Cow::Borrowed(overridden),
        None => std::borrow::Cow::Owned(fs::read(base_src.join(rel))?),
    };
    let family = rel.split_once('/').map(|(family, _)| family).unwrap_or("");
    let needs_family_project = matches!(
        family,
        "Catalogs" | "Documents" | "ExchangePlans" | "InformationRegisters"
    );
    let has_dcs_template = bytes_contains(&bytes, b"DataCompositionSchema");
    let has_help = bytes_contains(&bytes, b"<help");
    let has_transparent_pixel =
        family == "CommonPictures" && bytes_contains(&bytes, b"transparentPixel");
    let check_common_form = !adopted_forms.is_empty() && family == "CommonForms";
    let check_nested_forms = !adopted_forms.is_empty() && bytes_contains(&bytes, b"<forms");

    let mut matched_form_dirs = Vec::new();
    let out_bytes: std::borrow::Cow<'_, [u8]> = if needs_family_project
        || has_dcs_template
        || has_help
        || has_transparent_pixel
        || check_common_form
        || check_nested_forms
    {
        let document = XmlReader::from_slice(&bytes)?;
        let root = document.root();

        if check_common_form
            && root.name().local() == "CommonForm"
            && let Some(id) = ordinary_attr(root, "uuid")
            && adopted_forms.contains(&id.trim().to_ascii_lowercase())
            && let Some((parent, _)) = rel.rsplit_once('/')
        {
            matched_form_dirs.push(parent.to_owned());
        }

        if check_nested_forms && let Some((parent, _)) = rel.rsplit_once('/') {
            for node in root.children() {
                let XmlNode::Element(form_el) = node else {
                    continue;
                };
                if form_el.name().local() == "forms"
                    && let Some(id) = ordinary_attr(form_el, "uuid")
                    && adopted_forms.contains(&id.trim().to_ascii_lowercase())
                    && let Some(name) = direct_child_text(form_el, "name")
                    && !name.is_empty()
                {
                    ensure!(
                        !name.contains('/') && !name.contains('\\') && name != "." && name != "..",
                        "invalid nested form name {name:?} in EDT base descriptor"
                    );
                    matched_form_dirs.push(format!("{parent}/Forms/{name}"));
                }
            }
        }

        if needs_family_project || has_dcs_template || has_help || has_transparent_pixel {
            if let Some(rewritten) = project_document(&document, family)? {
                std::borrow::Cow::Owned(rewritten)
            } else {
                std::borrow::Cow::Borrowed(&bytes)
            }
        } else {
            std::borrow::Cow::Borrowed(&bytes)
        }
    } else {
        std::borrow::Cow::Borrowed(&bytes)
    };

    write_file_lazy_parent(&pruned_src.join(rel), &out_bytes)?;
    Ok(matched_form_dirs)
}

fn project_document(document: &ibcmd_xml::XmlDocument, family: &str) -> Result<Option<Vec<u8>>> {
    let root = document.root();
    let kind = root.name().local();
    let needs_family_project = matches!(
        family,
        "Catalogs" | "Documents" | "ExchangePlans" | "InformationRegisters"
    );
    let mut needs_value_namespace = false;
    let children = root
        .children()
        .iter()
        // The CFE lookup consumes IDs, field types and form layouts — never help pages or picture pixels.
        .filter(|node| {
            !matches_element(node, "help")
                && !(kind == "CommonPicture" && matches_element(node, "transparentPixel"))
                && !(needs_family_project
                    && matches!(kind, "Catalog" | "Document")
                    && matches_element(node, "characteristics"))
        })
        .map(|node| {
            let XmlNode::Element(field) = node else {
                return Ok(node.clone());
            };
            let raw = field.name().raw();
            if kind == "CommonTemplate" && raw == "templateType" {
                return Ok(XmlNode::Element(neutralize_dcs_template_type(field)));
            }
            if raw == "templates" {
                return Ok(XmlNode::Element(neutralize_dcs_in_template_child(field)));
            }
            if raw == "forms" && field.children().iter().any(|c| matches_element(c, "help")) {
                return Ok(XmlNode::Element(
                    field.with_children(
                        field
                            .children()
                            .iter()
                            .filter(|c| !matches_element(c, "help"))
                            .cloned()
                            .collect(),
                    ),
                ));
            }
            if needs_family_project {
                match (kind, raw) {
                    ("ExchangePlan", "attributes") => {
                        return Ok(XmlNode::Element(
                            field.with_children(
                                field
                                    .children()
                                    .iter()
                                    .filter(|node| !matches_element(node, "choiceParameters"))
                                    .cloned()
                                    .collect(),
                            ),
                        ));
                    }
                    ("Catalog", "attributes")
                    | ("InformationRegister", "dimensions" | "resources" | "attributes") => {
                        return defaults(field, &mut needs_value_namespace).map(XmlNode::Element);
                    }
                    _ => {}
                }
            }
            Ok(node.clone())
        })
        .collect::<Result<Vec<_>>>()?;
    if children == root.children() {
        return Ok(None);
    }
    let mut attributes = root.attributes().to_vec();
    if needs_value_namespace {
        add_namespace(&mut attributes, "core", "http://g5.1c.ru/v8/dt/mcore")?;
        add_namespace(
            &mut attributes,
            "xsi",
            "http://www.w3.org/2001/XMLSchema-instance",
        )?;
    }
    let root = XmlElement::with_parts(root.name().clone(), attributes, children);
    let bytes = XmlWriter::to_vec(&document.with_root(root), LexicalPolicy::Preserve)?;
    Ok(Some(bytes))
}

fn neutralize_dcs_template_type(element: &XmlElement) -> XmlElement {
    let text: String = element
        .children()
        .iter()
        .filter_map(|node| match node {
            XmlNode::Text(t) => Some(t.value()),
            _ => None,
        })
        .collect();
    if text.trim() == "DataCompositionSchema" {
        element.with_children(vec![XmlNode::Text(XmlText::new("TextDocument"))])
    } else {
        element.clone()
    }
}

fn neutralize_dcs_in_template_child(template: &XmlElement) -> XmlElement {
    let children = template
        .children()
        .iter()
        .map(|node| match node {
            XmlNode::Element(child) if child.name().raw() == "templateType" => {
                XmlNode::Element(neutralize_dcs_template_type(child))
            }
            other => other.clone(),
        })
        .collect();
    template.with_children(children)
}

fn copy_configuration_pictures(src_cfg: &Path, dst_cfg: &Path) -> Result<()> {
    if !src_cfg.try_exists()? {
        return Ok(());
    }
    require_ordinary_dir(src_cfg)?;
    for entry in fs::read_dir(src_cfg)? {
        let entry = entry?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)?;
        if !meta.is_file() || is_redirect(&meta) {
            continue;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with("Logo.")
            || name_str.starts_with("Splash.")
            || name_str.starts_with("MainSectionPicture.")
        {
            let bytes = fs::read(&path)?;
            write_file_lazy_parent(&dst_cfg.join(&name), &bytes)?;
        }
    }
    Ok(())
}

fn copy_form_assets_dir(
    src_dir: &Path,
    dst_dir: &Path,
    form_dir_rel: &str,
    overrides: &BTreeMap<&str, &[u8]>,
) -> Result<()> {
    require_ordinary_dir(src_dir)?;
    let mut stack = vec![(
        src_dir.to_path_buf(),
        dst_dir.to_path_buf(),
        format!("src/{form_dir_rel}"),
    )];
    while let Some((src, dst, rel_prefix)) = stack.pop() {
        for entry in fs::read_dir(&src)? {
            let entry = entry?;
            let path = entry.path();
            let meta = fs::symlink_metadata(&path)?;
            ensure!(
                !is_redirect(&meta),
                "symbolic link or reparse point is forbidden in EDT base form: {}",
                path.display()
            );
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            let dest_path = dst.join(&name);
            let child_rel = format!("{rel_prefix}/{name_str}");
            if meta.is_dir() {
                if name_str == "Help" {
                    continue;
                }
                stack.push((path, dest_path, child_rel));
            } else if meta.is_file() {
                // Skip .bsl modules (not needed for layout/bindings) and .mdo (already staged).
                if name_str.ends_with(".bsl") || name_str.ends_with(".mdo") {
                    continue;
                }
                if let Some(overridden) = overrides.get(child_rel.as_str()) {
                    write_file_lazy_parent(&dest_path, overridden)?;
                } else {
                    let bytes = fs::read(&path)?;
                    write_file_lazy_parent(&dest_path, &bytes)?;
                }
            }
        }
    }
    Ok(())
}

fn copy_required_file(src: &Path, dst: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(src)
        .with_context(|| format!("missing EDT base file {}", src.display()))?;
    ensure!(
        meta.is_file() && !is_redirect(&meta),
        "unsafe EDT base file {}",
        src.display()
    );
    let bytes = fs::read(src)?;
    write_file_lazy_parent(dst, &bytes)
}

fn write_file_lazy_parent(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, bytes)?;
    Ok(())
}

fn require_no_redirect_ancestors(base_dir: &Path, relative: &str) -> Result<()> {
    ensure!(
        require_no_redirect_ancestors_if_present(base_dir, relative)?,
        "missing EDT base ancestor directory for {relative}"
    );
    Ok(())
}

fn require_no_redirect_ancestors_if_present(base_dir: &Path, relative: &str) -> Result<bool> {
    let mut current = base_dir.to_path_buf();
    let components: Vec<&str> = relative.split('/').collect();
    for dir in components.iter().take(components.len().saturating_sub(1)) {
        current.push(dir);
        match fs::symlink_metadata(&current) {
            Ok(meta) => {
                ensure!(
                    meta.is_dir() && !is_redirect(&meta),
                    "unsafe EDT base directory {}",
                    current.display()
                );
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("inspect EDT base directory {}", current.display()));
            }
        }
    }
    Ok(true)
}

fn require_ordinary_dir(path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path)
        .with_context(|| format!("missing EDT base directory {}", path.display()))?;
    ensure!(
        meta.is_dir() && !is_redirect(&meta),
        "unsafe EDT base directory {}",
        path.display()
    );
    Ok(())
}

fn is_redirect(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_type().is_symlink() || metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn ordinary_attr<'a>(element: &'a XmlElement, name: &str) -> Option<&'a str> {
    element
        .attributes()
        .iter()
        .find_map(|attr| match attr.kind() {
            AttributeKind::Ordinary(qname) if qname.local() == name => Some(attr.value()),
            _ => None,
        })
}

fn direct_child_text(element: &XmlElement, tag: &str) -> Option<String> {
    element.children().iter().find_map(|node| match node {
        XmlNode::Element(child) if child.name().local() == tag => Some(
            child
                .children()
                .iter()
                .filter_map(|inner| match inner {
                    XmlNode::Text(t) => Some(t.value()),
                    _ => None,
                })
                .collect(),
        ),
        _ => None,
    })
}

fn bytes_contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

fn matches_element(node: &XmlNode, name: &str) -> bool {
    matches!(node, XmlNode::Element(element) if element.name().raw() == name)
}

fn add_namespace(attributes: &mut Vec<Attribute>, prefix: &str, uri: &str) -> Result<()> {
    if let Some(declared) = attributes.iter().find(|attribute| {
        matches!(attribute.kind(), AttributeKind::Namespace(Some(name)) if name == prefix)
    }) {
        ensure!(declared.value() == uri, "unexpected namespace for {prefix}");
    } else {
        attributes.push(Attribute::namespace(Some(prefix.into()), uri));
    }
    Ok(())
}

fn defaults(field: &XmlElement, needs_namespace: &mut bool) -> Result<XmlElement> {
    let mut children = field.children().to_vec();
    // The typed reader requires these cells. EDT can omit undefined values.
    for name in ["minValue", "maxValue", "fillValue"] {
        if !children.iter().any(|node| matches_element(node, name)) {
            *needs_namespace = true;
            children.push(XmlNode::Element(XmlElement::with_parts(
                QName::new(name).map_err(anyhow::Error::msg)?,
                vec![Attribute::ordinary(
                    QName::new("xsi:type").map_err(anyhow::Error::msg)?,
                    "core:UndefinedValue",
                )],
                Vec::new(),
            )));
        }
    }
    Ok(field.with_children(children))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_keeps_field_types_and_observed_values() {
        for (family, kind, omitted, field) in [
            ("Catalogs", "Catalog", "characteristics", "attributes"),
            ("Documents", "Document", "characteristics", "attributes"),
            (
                "ExchangePlans",
                "ExchangePlan",
                "choiceParameters",
                "attributes",
            ),
        ] {
            let option = format!("<{omitted}><name>IgnoredByLookup</name></{omitted}>");
            let (object_option, field_option) = if kind == "ExchangePlan" {
                ("", option.as_str())
            } else {
                (option.as_str(), "")
            };
            let mdo = format!(
                r#"<mdclass:{kind} xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="b1000000-0000-4000-8000-000000000001"><name>Probe</name>{object_option}<{field} uuid="b1000000-0000-4000-8000-000000000002"><name>Key</name><type><types>String</types></type><minValue>Authored</minValue>{field_option}</{field}></mdclass:{kind}>"#
            );
            let doc = XmlReader::from_slice(mdo.as_bytes()).unwrap();
            let rewritten = project_document(&doc, family).unwrap().unwrap();
            let projected = std::str::from_utf8(&rewritten).unwrap();
            assert!(!projected.contains("IgnoredByLookup"));
            assert!(projected.contains(r#"uuid="b1000000-0000-4000-8000-000000000002""#));
            assert!(projected.contains("<types>String</types>"));
            assert!(projected.contains("<minValue>Authored</minValue>"));
            if kind == "Catalog" {
                assert!(projected.contains(r#"<maxValue xsi:type="core:UndefinedValue""#));
                assert!(projected.contains(r#"<fillValue xsi:type="core:UndefinedValue""#));
                assert_eq!(projected.matches("xmlns:core=").count(), 1);
            }
        }
    }

    #[test]
    fn neutralizes_dcs_template_types_and_collects_adopted_form_uuids() {
        let report_mdo = r#"<mdclass:Report xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="b1000000-0000-4000-8000-000000000010"><name>R1</name><templates uuid="b1000000-0000-4000-8000-000000000011"><name>MainDCS</name><templateType>DataCompositionSchema</templateType></templates></mdclass:Report>"#;
        let doc = XmlReader::from_slice(report_mdo.as_bytes()).unwrap();
        let rewritten = project_document(&doc, "Reports").unwrap().unwrap();
        let projected = std::str::from_utf8(&rewritten).unwrap();
        assert!(projected.contains("<templateType>TextDocument</templateType>"));
        assert!(!projected.contains("DataCompositionSchema"));

        let ext_cat = r#"<mdclass:Catalog xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="a1000000-0000-4000-8000-000000000001" extendedConfigurationObject="b1000000-0000-4000-8000-000000000001"><name>Companies</name><forms uuid="a2000000-0000-4000-8000-000000000002" extendedConfigurationObject="05B92C4F-6C1C-4B9E-B8C5-05DBB1B2D919"><name>ItemForm</name></forms></mdclass:Catalog>"#;
        let ext_cf = r#"<mdclass:CommonForm xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" uuid="a3000000-0000-4000-8000-000000000003" extendedConfigurationObject="c3000000-0000-4000-8000-000000000003"><name>ReportForm</name></mdclass:CommonForm>"#;
        let ext = SourceTree::new(vec![
            SourceEntry::from_bytes(
                SourcePath::new("src/Catalogs/Companies/Companies.mdo").unwrap(),
                ext_cat.as_bytes().to_vec(),
            )
            .unwrap(),
            SourceEntry::from_bytes(
                SourcePath::new("src/CommonForms/ReportForm/ReportForm.mdo").unwrap(),
                ext_cf.as_bytes().to_vec(),
            )
            .unwrap(),
        ])
        .unwrap();
        let uuids = collect_adopted_form_uuids(&ext).unwrap();
        assert!(uuids.contains("05b92c4f-6c1c-4b9e-b8c5-05dbb1b2d919"));
        assert!(uuids.contains("c3000000-0000-4000-8000-000000000003"));
        assert_eq!(uuids.len(), 2);
    }
}
