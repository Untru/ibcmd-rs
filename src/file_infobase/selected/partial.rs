//! Physical roles of existing file-base objects selected with --partial.
use super::*;
use crate::compiler::bodies::template::TemplateKind;
use crate::compiler::families::assets::SourceAssetRole;
use crate::module_blob::MetadataSourceContext;
use crate::stored_objects::StoredObject;

pub(super) type StoredShape = (crate::metadata_model::root::ConfigurationShape, bool);

/// The registry exposes a release only when all its builds agree on the
/// form layout. A carried V68 needs a measured target for the upgrade.
pub(super) fn check_form_layout(
    kind: &str,
    platform: crate::platform::PlatformSpec,
    shape: StoredShape,
    version: InfobaseConfigSourceVersion,
) -> Result<InfobaseConfigSourceVersion> {
    use crate::metadata_model::root::ConfigurationShape::{V68, V76};
    use InfobaseConfigSourceVersion::{V2_20, V2_21, V2_22};

    if platform.xml_version() == version {
        match (shape, version) {
            ((V68, false), V2_20) | ((V76, false), V2_21) | ((V76, true), V2_22) => {
                return Ok(version);
            }
            ((V68, false), V2_21 | V2_22) => {
                let build = if version == V2_21 {
                    "8.5.1.1621"
                } else {
                    "8.5.4.2145"
                };
                ensure!(
                    platform.is_exact_build(),
                    "ambiguous partial {kind} target {platform}, stored shape {shape:?}, XML {}. Specify --platform={build} for the measured upgrade",
                    version.as_str()
                );
                if platform.display() == build {
                    return Ok(V2_20);
                }
            }
            _ => {}
        }
    }
    Err(anyhow!(
        "no measured partial {kind} writer for {platform}, stored shape {shape:?}, XML {}",
        version.as_str()
    ))
}

pub(super) fn template_layout(
    kind: TemplateKind,
    platform: crate::platform::PlatformSpec,
    shape: StoredShape,
    version: InfobaseConfigSourceVersion,
) -> Result<crate::platform::FormLayout> {
    use crate::metadata_model::root::ConfigurationShape::{V68, V76};
    ensure!(
        kind != TemplateKind::AddIn,
        "no measured partial {kind} writer"
    );
    let measured = matches!(
        (platform.display(), shape),
        ("8.3.27.2214", (V68, false))
            | ("8.5.1.1621", (V68 | V76, false))
            | ("8.5.4.2145", (V68, false) | (V76, true))
    );
    ensure!(
        measured && platform.xml_version() == version,
        "no measured partial {kind} writer for {platform}, stored shape {shape:?}, XML {}. Specify an exact matching build with --platform",
        version.as_str()
    );
    Ok(platform.form_layout())
}

pub(super) fn existing_scalar_route(
    platform: crate::platform::PlatformSpec,
    xml: &[u8],
) -> Result<bool> {
    Ok(matches!(
        template_kind(xml)?,
        TemplateKind::TextDocument | TemplateKind::BinaryData
    ) && matches!(
        platform.display(),
        "8.3.27.2214" | "8.5.1.1150" | "8.5.1.1529"
    ))
}

fn template_kind(xml: &[u8]) -> Result<TemplateKind> {
    let doc = crate::metadata_model::xml::MetadataXml::parse(xml)?;
    let name = doc
        .object()?
        .child("Properties")
        .context("missing template properties")?
        .explicit_scalar("TemplateType")?
        .context("missing template type")?;
    Ok(TemplateKind::parse(name)?)
}

/// On 8.5 a versionless schema in the same request as a versioned layout
/// can leave temporary members even on native failure. Refuse the whole
/// combination independently of the order in which owners were resolved.
pub(super) fn check_mixed_layouts(
    version: InfobaseConfigSourceVersion,
    files: &Files,
    inputs: &Files,
) -> Result<()> {
    if version == InfobaseConfigSourceVersion::V2_20 {
        return Ok(());
    }
    let mut schema = None;
    let mut layout = None;
    for path in inputs.keys() {
        if path.ends_with("/Ext/Form.xml") {
            layout = Some(path);
        }
        let Some(folder) = path.strip_suffix("/Ext/Template.xml") else {
            continue;
        };
        let descriptor = files
            .get(&format!("{folder}.xml"))
            .with_context(|| format!("no published template for {path}"))?;
        match template_kind(descriptor)? {
            TemplateKind::DataCompositionSchema
            | TemplateKind::DataCompositionAppearanceTemplate
            | TemplateKind::GeographicalSchema => schema = Some(path),
            TemplateKind::GraphicalSchema | TemplateKind::HtmlDocument => layout = Some(path),
            _ => {}
        }
    }
    if let (Some(schema), Some(layout)) = (schema, layout) {
        return Err(refuse(format!(
            "unsafe mixed XML versions in partial import of {schema} and {layout}"
        )));
    }
    Ok(())
}

/// An editor selection covers the top-level object. A partial import needs
/// the exact descriptor at the end of the stored ownership chain.
pub(super) fn owner_name(path: &str) -> Option<String> {
    let mut name = object_of_path(path)?;
    let mut parts = path.strip_suffix(".xml")?.split('/').skip(2);
    while let Some(folder) = parts.next() {
        let kind = crate::metadata_model::index::kind_of_collection(folder)?;
        let child = parts.next()?;
        name.push('.');
        name.push_str(kind);
        name.push('.');
        name.push_str(child);
    }
    Some(name)
}

pub(super) fn owner_dialect(
    held: &HeldSourceRoot,
    owner: &str,
    file_partial: bool,
) -> Result<String> {
    let version = if file_partial && held.baseline().file(owner)?.is_none() {
        let stem = owner
            .strip_suffix(".xml")
            .context("missing descriptor extension")?;
        let xml = held.source_bytes(&format!("{stem}/Ext/Form.xml"))?;
        let layout = crate::metadata_model::xml::parse_element_tree(&xml)?;
        ensure!(layout.name == "Form", "expected a managed form layout");
        layout.attr("version").map(str::to_owned)
    } else {
        let xml = held.source_bytes(owner)?;
        crate::mssql::source_xml_version_from_bytes(&xml)?
    };
    version.with_context(|| format!("{owner}: missing XML dialect"))
}

/// A partial catalog selection may replace its header. Scalar edits require
/// the full import path, even when the patch codec can encode the new value.
pub(super) fn check_catalog_scalars(stored: &[u8], requested: &[u8]) -> Result<()> {
    use crate::metadata_model::xml::MetadataXml;
    use ibcmd_format_schema::{ObjectKind, ProfileId, ResolvedSchema};
    let old = MetadataXml::parse(stored)?;
    let new = MetadataXml::parse(requested)?;
    let profile = old
        .version()
        .and_then(ProfileId::from_xml_version)
        .context("missing Catalog XML profile")?;
    let stored = old
        .object()?
        .child("Properties")
        .context("missing stored Catalog properties")?;
    let requested = new
        .object()?
        .child("Properties")
        .context("missing requested Catalog properties")?;
    for field in ResolvedSchema::resolve_cached(ObjectKind::Catalog, profile).direct_scalars() {
        let name = field.xml.tag;
        ensure!(
            stored.explicit_scalar(name)? == requested.explicit_scalar(name)?,
            "partial import cannot change Catalog.{name}"
        );
    }
    Ok(())
}

/// Only previously exported appearance values can establish a literal
/// reference. Titles and filter strings can contain identical text.
pub(super) fn previous_form_styles(previous: &[u8]) -> Result<BTreeSet<String>> {
    use crate::metadata_model::xml::parse_element_tree;
    let form = parse_element_tree(previous)?;
    let mut styles = BTreeSet::new();
    let mut stack = vec![(&form, false)];
    while let Some((node, appearance)) = stack.pop() {
        let appearance = appearance
            || matches!(
                node.name.as_str(),
                "ConditionalAppearance" | "conditionalAppearance"
            );
        if appearance {
            let value = match node.attr("type") {
                Some("v8ui:Color") => Some(node.text.trim()),
                Some("v8ui:Font") => node.attr("ref"),
                _ => None,
            };
            if let Some(name) = value.and_then(|v| v.strip_prefix("style:")) {
                styles.insert(name.to_owned());
            }
        }
        stack.extend(node.children.iter().map(|child| (child, appearance)));
    }
    Ok(styles)
}

pub(super) struct Assets<'a> {
    pub source: &'a SelectedSource,
    pub context: &'a MetadataSourceContext,
    pub published: &'a BTreeMap<String, Arc<Vec<u8>>>,
    pub selected: &'a BTreeSet<String>,
    pub originals: &'a mut BTreeMap<String, Arc<Vec<u8>>>,
    pub delta: &'a mut BTreeMap<String, Vec<u8>>,
}

impl Assets<'_> {
    fn input(&mut self, path: &str) -> Result<Arc<Vec<u8>>> {
        let bytes = self.source.held.source_bytes(path)?;
        self.originals.insert(path.to_owned(), bytes.clone());
        Ok(bytes)
    }

    fn stage(&mut self, key: String, blob: Vec<u8>) -> Result<()> {
        let original = self.published.get(&key).with_context(|| {
            format!("selected body {key} is not stored; adding a role is not supported")
        })?;
        ibcmd_restructure::configuration_service::inflate_complete_row(original)?;
        ensure!(
            self.delta.insert(key, blob).is_none(),
            "duplicate selected storage role"
        );
        Ok(())
    }

    pub(super) fn form(
        &mut self,
        owner: &StoredObject,
        descriptor: &[u8],
        files: &Files,
    ) -> Result<()> {
        let route = SourceAssetRegistry
            .route(&owner.kind, SourceAssetRole::FormModule)
            .context("form has no registered body role")?;
        let layout = format!("{}/Ext/Form.xml", owner.folder);
        let module = format!("{}/{}", owner.folder, route.relative_path());
        if !self.selected.contains(&layout) && !self.selected.contains(&module) {
            return Ok(());
        }
        let metadata = crate::metadata_model::xml::MetadataXml::parse(descriptor)?;
        let properties = metadata
            .object()?
            .child("Properties")
            .context("form lacks Properties")?;
        ensure!(
            properties.explicit_scalar("FormType")? == Some("Managed"),
            "a selected layout requires a managed form descriptor"
        );
        let key = format!("{}{}", owner.uuid, route.suffix());
        let previous = self
            .published
            .get(&key)
            .context("missing stored form body")?;
        let stored = crate::module_blob::parse_form_body_blob(previous)?;
        let held = self.source.held.clone();
        let inventory = held.baseline();
        ensure!(
            inventory
                .file(&format!("{}/Ext/Form.bin", owner.folder))?
                .is_none(),
            "managed form conflicts with Form.bin"
        );
        let xml = self
            .input(&layout)
            .with_context(|| format!("rebuilding a form requires {layout} to preserve layout defaults during a module edit"))?;
        let xml = if self.context.configuration_script_variant()
            == Some(ibcmd_schema::metadata_record_upgrades::ConfigurationScriptVariant::Russian)
            && let Some(completed) = ibcmd_xml::source_defaults::partial_form_defaults(&xml)
        {
            let completed = Arc::new(completed);
            self.originals.insert(layout.clone(), completed.clone());
            completed
        } else {
            xml
        };
        let document = crate::metadata_model::xml::parse_element_tree(&xml)?;
        let version = self.source.version.as_str();
        ensure!(
            document.name == "Form" && document.attr("version").is_none_or(|v| v == version),
            "form layout does not match the selected XML dialect"
        );
        let text = if inventory.file(&module)?.is_some() {
            Some(self.input(&module)?)
        } else if stored.module_text.is_empty() {
            None
        } else {
            // Leave the prior export as the exact comparator for this peer.
            Some(Arc::new(
                format!("\u{feff}{}", stored.module_text).into_bytes(),
            ))
        };
        let items = format!("{}/Ext/Form/Items/", owner.folder);
        self.include_folder(&items)?;
        // The form layout and module share a single native row. A selected
        // import recomputes hidden defaults even when only the module is listed.
        let xml =
            ibcmd_form_writer::form::load_8_5_1::form_with_descriptor_version(&xml, Some(version))?;
        let items = self.source.held.canonical_root().join(items);
        let context = self.context.with_previous_form_styles(previous_form_styles(
            files
                .get(&layout)
                .with_context(|| format!("missing published {layout}"))?,
        )?);
        let packed = crate::module_blob::pack_native_form_body_blob(
            &xml,
            text.as_ref().map(|bytes| bytes.as_slice()),
            Some(&context),
            Some(&items),
        )?;
        self.stage(key, packed.blob)
    }

    pub(super) fn help(&mut self, owner: &StoredObject, descriptor: &[u8]) -> Result<()> {
        let Some(route) = SourceAssetRegistry.route(&owner.kind, SourceAssetRole::Help) else {
            return Ok(());
        };
        let index = format!("{}/{}", owner.folder, route.relative_path());
        let folder = format!("{}/Ext/Help/", owner.folder);
        if !self.selected.contains(&index)
            && !self.selected.iter().any(|path| path.starts_with(&folder))
        {
            return Ok(());
        }
        let held = self.source.held.clone();
        self.input(&index)?;
        self.include_folder(&folder)?;
        let props = crate::module_blob::parse_simple_metadata_xml_properties(descriptor)?;
        let row = crate::mssql::object_help_source_row(
            &held.canonical_root().join(&owner.path),
            &props,
            Some(self.context),
        )?
        .context("missing selected help index")?;
        ensure!(
            row.body_id == format!("{}{}", owner.uuid, route.suffix()),
            "selected help does not match the stored owner of {index}"
        );
        self.stage(row.body_id, row.blob)
    }

    fn include_folder(&mut self, folder: &str) -> Result<()> {
        let held = self.source.held.clone();
        for file in held
            .baseline()
            .files()
            .filter(|file| file.path().starts_with(folder))
        {
            self.input(file.path())?;
        }
        Ok(())
    }

    fn descriptors(&self) -> Result<Arc<crate::metadata_model::DescriptorContext>> {
        use crate::metadata_model::{
            DescriptorContext, audit::is_descriptor_xml, index::ConfigIndex,
        };
        self.context.cached_descriptor_context(|| {
            let held = &self.source.held;
            let root = held.canonical_root();
            let snapshot = self
                .context
                .original_source()
                .context("missing metadata snapshot")?;
            let files = snapshot
                .original_digests()
                .context("missing descriptor census")?
                .filter(|(path, _)| is_descriptor_xml(path))
                .map(|(name, _)| {
                    let path = root.join(name);
                    let bytes = snapshot.read_original_path(&path)?;
                    Ok((path, bytes))
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(DescriptorContext {
                root: root.to_owned(),
                index: ConfigIndex::build_from_files(root, &files)?,
                source: self.context.clone_without_descriptor_cache(),
                version: self.source.version.as_str().to_owned(),
            })
        })
    }

    fn model_body(&mut self, owner: &StoredObject, xml: &[u8], path: &str) -> Result<()> {
        let context = self.descriptors()?;
        let root = self.source.held.canonical_root();
        let mut rows = crate::metadata_model::bodies_rows::compile_body_rows(
            &owner.kind,
            &root.join(&owner.path),
            xml,
            &context,
        )?;
        ensure!(
            rows.len() == 1 && rows[0].source == root.join(path),
            "selected {path} has no unique storage role"
        );
        let row = rows.remove(0);
        self.stage(row.file_name, crate::module_blob::deflate_raw(&row.text)?)
    }

    pub(super) fn template(
        &mut self,
        owner: &StoredObject,
        xml: &[u8],
        files: &Files,
        platform: crate::platform::PlatformSpec,
        shape: StoredShape,
    ) -> Result<()> {
        use crate::compiler::bodies::template::{
            TemplateSource, compile_evidenced_template, compile_scalar_source_template,
        };
        let retained = files
            .get(&owner.path)
            .context("missing retained template")?;
        let kind = template_kind(xml)?;
        let layout = template_layout(kind, platform, shape, self.source.version)?;
        let modern = layout >= crate::platform::FormLayout::V8_5_1;
        ensure!(
            kind == template_kind(retained)?,
            "selected template type differs from the retained descriptor"
        );
        let path = format!("{}/Ext/{}", owner.folder, kind.source_file());
        if !self.selected.contains(&path) {
            return Ok(());
        }
        let bytes = self.input(&path)?;
        let suffix = crate::metadata_model::bodies_rows::body_row_suffix(&owner.kind)
            .context("missing template body suffix")?;
        let key = format!("{}.{suffix}", owner.uuid);
        let source = Some(self.context);
        let blob = match kind {
            TemplateKind::TextDocument | TemplateKind::BinaryData => {
                let compiled = compile_scalar_source_template(kind, &bytes)?;
                if owner.kind == COMMON_TEMPLATE_KIND {
                    let typed = if kind == TemplateKind::TextDocument {
                        ScalarTemplateKind::Text
                    } else {
                        ScalarTemplateKind::Binary
                    };
                    let previous = self
                        .published
                        .get(&key)
                        .context("missing scalar CommonTemplate body")?;
                    validate_retained_scalar_template_body(typed, suffix, previous)?;
                    validate_retained_scalar_template_body(typed, suffix, &compiled)?;
                }
                compiled
            }
            TemplateKind::SpreadsheetDocument => {
                let packed = compile_evidenced_template(
                    kind,
                    TemplateSource::Spreadsheet {
                        xml: &bytes,
                        source,
                        number_format_hint: None,
                    },
                )?;
                if modern {
                    crate::mssql::modern_spreadsheet_template(packed)?
                } else {
                    packed
                }
            }
            TemplateKind::DataCompositionSchema
            | TemplateKind::DataCompositionAppearanceTemplate => {
                let xml = if modern {
                    ibcmd_1c_text::declare_palette_namespace_beside_style(bytes.as_ref().clone())
                } else {
                    ibcmd_xml::palette::strip_unused_palette_namespace(bytes.as_ref().clone())
                };
                if kind == TemplateKind::DataCompositionSchema {
                    self.include_folder(&format!("{}/Ext/Template/", owner.folder))?;
                    crate::mssql::compile_dcs_template_file(
                        &self.source.held.canonical_root().join(&path),
                        &xml,
                        source,
                    )?
                } else {
                    compile_evidenced_template(kind, TemplateSource::Bytes(&xml))?
                }
            }
            TemplateKind::GeographicalSchema => {
                let plain = ibcmd_xml::compile_geographical_schema_xml(&bytes)
                    .map_err(|error| anyhow!("cannot compile {kind} at {path}: {error}"))?;
                if modern {
                    let text = crate::mssql_dump::up_convert_primitives_8_5_1_in_place(
                        std::str::from_utf8(&plain)?,
                    );
                    crate::module_blob::deflate_raw(text.as_bytes())?
                } else {
                    crate::module_blob::deflate_raw(&plain)?
                }
            }
            TemplateKind::HtmlDocument => {
                self.include_folder(&format!("{}/Ext/Template/", owner.folder))?;
                let props = crate::module_blob::parse_simple_metadata_xml_properties(xml)?;
                let row = crate::mssql::html_template_source_row(
                    &self.source.held.canonical_root().join(&owner.path),
                    &props,
                    source,
                )?
                .with_context(|| format!("missing {kind} index at {path}"))?;
                ensure!(row.body_id == key, "wrong {kind} owner at {path}");
                row.blob
            }
            TemplateKind::GraphicalSchema => {
                self.include_folder(&format!("{}/Ext/Template/Items/", owner.folder))?;
                let previous = files
                    .get(&path)
                    .with_context(|| format!("missing retained {path}"))?;
                let stored = self
                    .published
                    .get(&key)
                    .context("missing retained GraphicalSchema")?;
                let context = self.descriptors()?;
                let row = crate::metadata_model::bodies_flowchart::partial_graphical_schema_row(
                    &self.source.held.canonical_root().join(&path),
                    &context,
                    &crate::module_blob::inflate_raw(stored)?,
                    previous,
                    &bytes,
                )?;
                crate::module_blob::deflate_raw(&crate::metadata_model::brace::serialize_row(&row))?
            }
            TemplateKind::AddIn => {
                return Err(refuse(format!(
                    "no verified partial writer for {kind} at {path}"
                )));
            }
        };
        self.stage(key, blob)
    }

    pub(super) fn predefined(
        &mut self,
        owner: &StoredObject,
        xml: &[u8],
        retained: &[u8],
    ) -> Result<()> {
        let Some(route) = SourceAssetRegistry.route(&owner.kind, SourceAssetRole::Predefined)
        else {
            return Ok(());
        };
        let path = format!("{}/{}", owner.folder, route.relative_path());
        if !self.selected.contains(&path) {
            return Ok(());
        }
        self.input(&path)?;
        // Unselected properties such as code length cannot change the table.
        if self.selected.contains(&owner.path) {
            self.model_body(owner, xml, &path)
        } else {
            self.model_body(owner, retained, &path)
        }
    }

    pub(super) fn external(&mut self, owner: &StoredObject) -> Result<()> {
        use crate::module_blob as blob;
        for route in SourceAssetRegistry.routes_for_family(&owner.kind) {
            let path = format!("{}/{}", owner.folder, route.relative_path());
            if !self.selected.contains(&path) {
                continue;
            }
            let bytes = match (owner.kind.as_str(), route.role()) {
                ("CommonPicture", SourceAssetRole::Picture) => {
                    let xml = self.input(&path)?;
                    let file = blob::parse_ext_picture_file_name_from_xml(&xml)?;
                    let picture = self.input(&format!("{}/Ext/Picture/{file}", owner.folder))?;
                    blob::pack_ext_picture_blob_from_xml_and_bytes(&xml, &picture)?.blob
                }
                ("Role", SourceAssetRole::Rights) => {
                    let xml = self.input(&path)?;
                    let (packed, exported) =
                        blob::pack_role_rights_with_projection(&xml, self.context)?;
                    // Compare the validated projection with the actual staged
                    // export, which resolves names against the retained database.
                    self.originals.insert(path, Arc::new(exported.into_bytes()));
                    packed.blob
                }
                ("Subsystem", SourceAssetRole::CommandInterface) => {
                    let xml = self.input(&path)?;
                    blob::pack_interface_asset_blob(
                        blob::InterfaceAssetSource::CommandInterface,
                        &xml,
                        Some(self.context),
                    )?
                    .blob
                }
                _ => continue,
            };
            self.stage(format!("{}{}", owner.uuid, route.suffix()), bytes)?;
        }
        Ok(())
    }

    fn module(&mut self, path: &str, key: String, xml: &[u8]) -> Result<()> {
        let bytes = self.input(path)?;
        let packed = crate::mssql::pack_selected_module_body(Path::new(path), &key, xml, &bytes)?;
        self.stage(key, packed)
    }

    pub(super) fn configuration_modules(
        &mut self,
        owner: &StoredObject,
        xml: &[u8],
        retained: &[u8],
    ) -> Result<()> {
        let group = |bytes: &[u8]| -> Result<String> {
            crate::mssql::configuration_asset_owner_uuid_in_xml(std::str::from_utf8(bytes)?)
                .context("missing or ambiguous configuration module group")
        };
        let id = group(xml)?;
        ensure!(id == group(retained)?, "configuration module group changed");
        for route in SourceAssetRegistry.module_routes(&owner.kind) {
            let path = route.relative_path();
            if self.selected.contains(path) {
                self.module(path, format!("{id}{}", route.suffix()), xml)?;
            }
        }
        Ok(())
    }

    pub(super) fn commands(
        &mut self,
        owner: &StoredObject,
        xml: &[u8],
        retained: &[u8],
    ) -> Result<()> {
        let folder = format!("{}/Commands/", owner.folder);
        let route = SourceAssetRegistry
            .route("Command", SourceAssetRole::CommandModule)
            .context("command module route missing")?;
        let selected = self.selected;
        for path in selected
            .range(folder.clone()..)
            .take_while(|path| path.starts_with(&folder))
        {
            let Some((name, relative)) = path[folder.len()..].split_once('/') else {
                continue;
            };
            if relative != route.relative_path() {
                continue;
            }
            let id = command_id(xml, name)?;
            ensure!(
                id == command_id(retained, name)?,
                "selected command {path} does not match the stored command"
            );
            self.module(path, format!("{id}{}", route.suffix()), xml)?;
        }
        Ok(())
    }
}

/// A command has no descriptor of its own. Only a direct child of this
/// owner can authorize the module UUID, even if another row also exists.
fn command_id(xml: &[u8], name: &str) -> Result<uuid::Uuid> {
    let metadata = crate::metadata_model::xml::MetadataXml::parse(xml)?;
    let mut matches = metadata
        .object()?
        .children_named("ChildObjects")
        .flat_map(|children| children.children_named("Command"))
        .filter(|command| {
            command
                .path(&["Properties", "Name"])
                .is_some_and(|node| node.text == name)
        });
    let command = matches
        .next()
        .context("no matching command on selected owner")?;
    ensure!(
        matches.next().is_none(),
        "ambiguous command on selected owner"
    );
    let id = uuid::Uuid::parse_str(command.attr("uuid").context("command UUID missing")?)?;
    ensure!(!id.is_nil(), "nil command UUID");
    Ok(id)
}

type Files = BTreeMap<String, Arc<Vec<u8>>>;

/// A stored reference keeps its UUID across a rename. The unselected
/// form must still export byte for byte apart from that typed value.
pub(super) fn project_predefined_renames(before: &mut Files, inputs: &Files) -> Result<()> {
    fn names(xml: &[u8]) -> Result<BTreeMap<uuid::Uuid, String>> {
        let document = crate::metadata_model::xml::parse_element_tree(xml)?;
        let mut ids = BTreeMap::new();
        let mut unique = BTreeSet::new();
        let mut stack = vec![&document];
        while let Some(parent) = stack.pop() {
            for item in parent.children_named("Item") {
                if let Some(children) = item.child("ChildItems") {
                    stack.push(children);
                }
                let Some(name) = item.child_text("Name").filter(|name| !name.is_empty()) else {
                    continue;
                };
                let id = uuid::Uuid::parse_str(item.attr("id").context("missing predefined ID")?)?;
                ensure!(
                    !id.is_nil()
                        && unique.insert(name.to_lowercase())
                        && ids.insert(id, name.to_owned()).is_none(),
                    "ambiguous predefined item {name}"
                );
            }
        }
        Ok(ids)
    }
    let mut renames = BTreeMap::new();
    for (path, xml) in inputs {
        let Some(folder) = path.strip_suffix("/Ext/Predefined.xml") else {
            continue;
        };
        let Some(stored) = before.get(path) else {
            continue;
        };
        let owner = owner_name(&format!("{folder}.xml")).context("unknown predefined owner")?;
        let requested = names(xml)?;
        for (id, old) in names(stored)? {
            if let Some(new) = requested.get(&id)
                && *new != old
                && old != "EmptyRef"
                && new != "EmptyRef"
            {
                renames.insert(format!("{owner}.{old}"), format!("{owner}.{new}"));
            }
        }
    }
    if renames.is_empty() {
        return Ok(());
    }
    for (path, xml) in before {
        if inputs.contains_key(path) || !path.ends_with("/Ext/Form.xml") {
            continue;
        }
        let content = xml.strip_prefix(b"\xef\xbb\xbf").unwrap_or(xml.as_slice());
        let offset = xml.len() - content.len();
        let mut reader = quick_xml::Reader::from_reader(content);
        let mut replacements = Vec::new();
        loop {
            use quick_xml::events::Event;
            match reader.read_event()? {
                Event::Start(tag)
                    if tag
                        .try_get_attribute("xsi:type")?
                        .is_some_and(|a| a.value.as_ref() == b"xr:DesignTimeRef") =>
                {
                    let start = offset + usize::try_from(reader.buffer_position())?;
                    let text = reader.read_text(tag.name())?;
                    if let Some(new) = renames.get(text.as_ref()) {
                        let range = start..start + text.len();
                        ensure!(
                            xml.get(range.clone()) == Some(text.as_bytes()),
                            "invalid reference range"
                        );
                        replacements.push((range, new));
                    }
                }
                Event::Eof => break,
                _ => {}
            }
        }
        for (range, new) in replacements.into_iter().rev() {
            Arc::make_mut(xml).splice(range, new.bytes());
        }
    }
    Ok(())
}

struct Before {
    root: PathBuf,
    files: std::sync::Mutex<Files>,
}

impl crate::mssql_dump::FileSink for Before {
    fn accept(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        let relative = path
            .strip_prefix(&self.root)?
            .to_str()
            .context("non-Unicode stored export path")?
            .replace('\\', "/");
        if relative.eq_ignore_ascii_case("ConfigDumpInfo.xml") {
            return Ok(());
        }
        let mut files = self
            .files
            .lock()
            .map_err(|_| anyhow!("stored export failed"))?;
        ensure!(
            files
                .insert(relative.clone(), Arc::new(bytes.to_vec()))
                .is_none(),
            "duplicate stored export path {relative}"
        );
        Ok(())
    }
}

/// Use the same exporter and dialect for both sides of the guard. The sink
/// owns the export in memory and never writes into the caller's source tree.
pub(super) fn export_before(
    published: &Files,
    version: InfobaseConfigSourceVersion,
) -> Result<Files> {
    let _engine = ibcmd_cancel::engine();
    let sink = Arc::new(Before {
        root: std::env::temp_dir().join("ibcmd-rs-before-selection"),
        files: std::sync::Mutex::new(Files::new()),
    });
    crate::mssql_dump::export_staged_state(
        crate::mssql_dump::StateBase::Memory(published),
        &[],
        &[],
        version,
        &sink.root,
        sink.clone(),
    )?;
    let mut files = sink
        .files
        .lock()
        .map_err(|_| anyhow!("stored export failed"))?;
    Ok(std::mem::take(&mut *files))
}

/// Native import rebuilds an entire Help row even for one HTML page. When
/// _files is absent it drops the old attachments and warns about the links.
/// A present but incomplete directory still has to pass the ordinary guard.
pub(super) fn missing_help_attachments(
    before: &mut Files,
    inputs: &Files,
    inventory: &crate::mssql_source_change::SourceInventory,
) -> Vec<String> {
    let mut warnings = Vec::new();
    before.retain(|path, _| {
        let Some((owner, _)) = path.rsplit_once("/Ext/Help/_files/") else {
            return true;
        };
        if inputs.contains_key(&format!("{owner}/Ext/Help.xml"))
            && inventory.directory_absent(&format!("{owner}/Ext/Help/_files"))
        {
            warnings.push(format!(
                "Partial import removed help attachment {path} because _files is absent"
            ));
            return false;
        }
        true
    });
    warnings
}
