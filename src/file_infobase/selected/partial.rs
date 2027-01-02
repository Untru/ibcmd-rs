//! Physical roles of existing file-base objects selected with --partial.
use super::*;
use crate::compiler::families::assets::SourceAssetRole;
use crate::module_blob::MetadataSourceContext;
use crate::stored_objects::StoredObject;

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

    pub(super) fn form(&mut self, owner: &StoredObject, descriptor: &[u8]) -> Result<()> {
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
            .with_context(|| format!("rebuilding a form requires {layout}"))?;
        let document = crate::metadata_model::xml::parse_element_tree(&xml)?;
        let version = self.source.version.as_str();
        ensure!(
            document.name == "Form" && document.attr("version").is_none_or(|v| v == version),
            "form layout does not match the selected XML dialect"
        );
        let text = if inventory.file(&module)?.is_some() {
            Some(self.input(&module)?)
        } else {
            ensure!(
                stored.module_text.is_empty(),
                "missing {module} would erase the stored form module"
            );
            None
        };
        let items = format!("{}/Ext/Form/Items/", owner.folder);
        for file in inventory
            .files()
            .filter(|file| file.path().starts_with(&items))
        {
            self.input(file.path())?;
        }
        // The form layout and module share a single native row. A selected
        // import recomputes hidden defaults even when only the module is listed.
        let xml =
            ibcmd_form_writer::form::load_8_5_1::form_with_descriptor_version(&xml, Some(version))?;
        let items = self.source.held.canonical_root().join(items);
        let packed = crate::module_blob::pack_native_form_body_blob(
            &xml,
            text.as_ref().map(|bytes| bytes.as_slice()),
            Some(self.context),
            Some(&items),
        )?;
        self.stage(key, packed.blob)
    }

    pub(super) fn help(&mut self, owner: &StoredObject, descriptor: &[u8]) -> Result<()> {
        let index = format!("{}/Ext/Help.xml", owner.folder);
        let folder = format!("{}/Ext/Help/", owner.folder);
        if !self.selected.contains(&index)
            && !self.selected.iter().any(|path| path.starts_with(&folder))
        {
            return Ok(());
        }
        let held = self.source.held.clone();
        self.input(&index)?;
        for file in held
            .baseline()
            .files()
            .filter(|file| file.path().starts_with(&folder))
        {
            self.input(file.path())?;
        }
        let props = crate::module_blob::parse_simple_metadata_xml_properties(descriptor)?;
        let row = crate::mssql::object_help_source_row(
            &held.canonical_root().join(&owner.path),
            &props,
            Some(self.context),
        )?
        .context("missing selected help index")?;
        self.stage(row.body_id, row.blob)
    }
}
