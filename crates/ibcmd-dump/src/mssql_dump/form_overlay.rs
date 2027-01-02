//! Build just the descriptor, predefined-data and selected form rows needed
//! by CF overlay. The production asset writer supplies both XML and Items.
use super::*;
use ibcmd_core::storage::StorageEntry;
use ibcmd_form_writer::{FormModule, replace_form_body};
use ibcmd_metadata_blob::MetadataSourceContext;
use ibcmd_metadata_model::metadata_model::root::ConfigurationShape;
use std::sync::Mutex;

use ibcmd_form_body::FormItemAsset;
use ibcmd_xml::{AttributeKind, XmlElement, XmlNode, XmlReader};

fn children(element: &XmlElement) -> impl Iterator<Item = &XmlElement> {
    element.children().iter().filter_map(|node| match node {
        XmlNode::Element(child) => Some(child),
        _ => None,
    })
}

fn attribute<'a>(element: &'a XmlElement, key: &str) -> Option<&'a str> {
    element.attributes().iter().find_map(|a| match a.kind() {
        AttributeKind::Ordinary(name) if name.raw() == key => Some(a.value()),
        _ => None,
    })
}

#[derive(Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Item {
    base: bool,
    element: String,
    file: String,
}

impl Item {
    fn path(&self) -> String {
        let owner = if self.base { "BaseForm" } else { "Form" };
        format!("{owner}/Items/{}/{}", self.element, self.file)
    }
}

fn requested_items(xml: &[u8]) -> Result<BTreeSet<Item>> {
    let document = XmlReader::from_slice(xml)?;
    let mut pending = vec![(document.root(), false, "")];
    let mut items = BTreeSet::new();
    while let Some((node, base, owner)) = pending.pop() {
        let base = base || node.name().local() == "BaseForm";
        let owner = attribute(node, "name").unwrap_or(owner);
        if node.name().local() == "Abs" {
            let mut file = String::new();
            for child in node.children() {
                match child {
                    XmlNode::Text(text) => file.push_str(text.value()),
                    XmlNode::CData(text) => file.push_str(text.value()),
                    _ => bail!("invalid Items/{owner}/Abs"),
                }
            }
            items.insert(Item {
                base,
                element: owner.to_owned(),
                file: file.trim().to_owned(),
            });
        }
        pending.extend(children(node).map(|child| (child, base, owner)));
    }
    Ok(items)
}

#[derive(Default)]
pub(super) struct Evidence {
    items: Vec<(bool, FormItemAsset)>,
    diagnostics: Vec<FormSourceAssetDiagnostic>,
    pub(super) base_diagnostics: Vec<FormSourceAssetDiagnostic>,
}

impl Evidence {
    pub(super) fn collect_items(
        &mut self,
        base: bool,
        body: &ParsedFormBodyBlob,
        extra: Vec<FormItemAsset>,
    ) {
        use ibcmd_form_body::{adopted_base_record_slot, form_body::form_item_assets_before_dedup};

        let mut text = body.layout.clone();
        let snapshot = adopted_base_record_slot(body);
        for (index, block) in body.trailing.iter().enumerate() {
            if Some(index) != snapshot {
                text.push_str(block);
            }
        }
        self.items.extend(
            form_item_assets_before_dedup(&text)
                .into_iter()
                .chain(extra)
                .map(|asset| (base, asset)),
        );
    }

    pub(super) fn export_items(&self) -> Vec<FormItemAsset> {
        dedup_form_item_assets(
            self.items
                .iter()
                .map(|(_, asset)| FormItemAsset {
                    item_name: asset.item_name.clone(),
                    file_name: asset.file_name.clone(),
                    content: asset.content.clone(),
                })
                .collect(),
        )
    }

    fn item(&self, requested: &Item) -> Result<&[u8]> {
        let mut bytes = None;
        let mut owned = false;
        for (base, asset) in &self.items {
            if asset.item_name != requested.element || asset.file_name != requested.file {
                continue;
            }
            // Both halves of the import writer read the same physical path.
            // Different payloads there cannot be supplied unambiguously.
            if bytes
                .replace(asset.content.as_slice())
                .is_some_and(|old| old != asset.content.as_slice())
            {
                bail!("conflicting bytes for {}", requested.path());
            }
            owned |= *base == requested.base;
        }
        bytes
            .filter(|_| owned)
            .with_context(|| format!("missing {}", requested.path()))
    }

    fn check_items(&self, requested: &BTreeSet<Item>, stored: Option<&Self>) -> Result<()> {
        for item in requested {
            let actual = self.item(item)?;
            if let Some(stored) = stored
                && actual != stored.item(item)?
            {
                bail!("changed bytes for {}", item.path());
            }
        }
        Ok(())
    }

    fn check_diagnostics(&self, stored: &Self, xml: &[u8]) -> Result<()> {
        if self.diagnostics.is_empty() && self.base_diagnostics.is_empty() {
            return Ok(());
        }
        let document = XmlReader::from_slice(xml)?;
        let mut tags = BTreeSet::new();
        let mut pending = vec![document.root()];
        while let Some(element) = pending.pop() {
            tags.insert(element.name().local());
            pending.extend(children(element));
        }
        for (owner, current, previous) in [
            ("Form", &self.diagnostics, &stored.diagnostics),
            ("BaseForm", &self.base_diagnostics, &stored.base_diagnostics),
        ] {
            let mut remaining = previous.iter().collect::<Vec<_>>();
            for diagnostic in current {
                let found = remaining.iter().position(|&old| old == diagnostic);
                if tags.contains(diagnostic.property) || found.is_none() {
                    bail!(
                        "{}: {owner} {} id={} property {}",
                        diagnostic.code,
                        diagnostic.form_item_tag,
                        diagnostic.form_item_id,
                        diagnostic.property
                    );
                }
                if let Some(index) = found {
                    remaining.swap_remove(index);
                }
            }
        }
        Ok(())
    }
}

type Files = HashMap<PathBuf, Arc<Vec<u8>>>;

#[derive(Default)]
struct MemoryFiles(Mutex<Files>);

impl FileSink for MemoryFiles {
    fn accept(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        let mut files = self.0.lock().map_err(|_| anyhow!("form source lock"))?;
        anyhow::ensure!(
            files
                .insert(path.to_owned(), Arc::new(bytes.to_vec()))
                .is_none(),
            "ambiguous form source path {}",
            path.display()
        );
        Ok(())
    }
}

impl MemoryFiles {
    fn take(&self) -> Result<Files> {
        let mut files = self.0.lock().map_err(|_| anyhow!("form source lock"))?;
        Ok(std::mem::take(&mut *files))
    }
}

pub(super) struct Batch<'a> {
    entries: BTreeMap<&'a str, &'a StorageEntry>,
    requests: BTreeMap<&'a str, &'a [u8]>,
    files: Arc<MemoryFiles>,
    result: BTreeMap<String, Vec<u8>>,
}

fn row(name: &str, binary: Vec<u8>) -> Result<ConfigRow> {
    Ok(config_row_from_binary(BinaryConfigRow {
        file_name: name.to_owned(),
        part_no: 0,
        data_size: i64::try_from(binary.len())?,
        binary,
    }))
}

/// One index per invocation. No unselected form, BSL, template or help
/// payload enters the source exporter.
pub fn rebuild_overlay_forms(
    image: &StorageImage,
    requests: BTreeMap<&str, &[u8]>,
    extension: bool,
) -> Result<BTreeMap<String, Vec<u8>>> {
    use crate::legacy_version::InfobaseConfigSourceVersion as Version;
    use ibcmd_form_writer::form::load_8_5_1::{is_xml_2_21_form, is_xml_2_22_form};

    let mut batch = Batch {
        entries: BTreeMap::new(),
        requests,
        files: Arc::default(),
        result: BTreeMap::new(),
    };
    let mut descriptors = BTreeMap::new();
    for entry in image.entries() {
        let name = entry.logical_key().as_str();
        anyhow::ensure!(
            batch.entries.insert(name, entry).is_none(),
            "ambiguous container row {name}"
        );
        if is_uuid_like_ascii(name.as_bytes()) {
            descriptors.insert(name.to_owned(), entry.packed_payload().to_vec());
        }
    }
    let _extension = extension
        .then(|| extension::overlay_descriptors(&mut descriptors))
        .transpose()?;
    let mut version = None;
    for (&name, &xml) in &batch.requests {
        let dialect = if is_xml_2_22_form(xml) {
            Version::V2_22
        } else if is_xml_2_21_form(xml) {
            Version::V2_21
        } else {
            Version::V2_20
        };
        anyhow::ensure!(
            version
                .replace(dialect)
                .is_none_or(|prior| prior == dialect),
            "mixed Form.xml dialects at {name}"
        );
    }
    let version = version.context("missing Form.xml request")?;
    if version != Version::V2_20 {
        batch.require_modern(version, extension, &descriptors)?;
    }
    let mut rows = descriptors
        .into_iter()
        .map(|(name, bytes)| row(&name, bytes))
        .collect::<Result<Vec<_>>>()?;
    for &name in batch.requests.keys() {
        anyhow::ensure!(
            name.strip_suffix(".0")
                .is_some_and(|id| is_uuid_like_ascii(id.as_bytes())),
            "expected a managed form UUID.0, got {name}"
        );
        rows.push(batch.row(name)?);
    }
    let _ = prepare_dump_rows(
        Path::new("overlay"),
        false,
        "Config",
        rows,
        false,
        false,
        false,
        true,
        version,
        RootMetadataInventoryScope::Scoped,
        SourceAssetCompletenessScope::Scoped,
        false,
        false,
        false,
        SourceOrigin::Standalone,
        Some(&mut batch),
    )?;
    Ok(batch.result)
}

impl Batch<'_> {
    fn entry(&self, name: &str) -> Result<&StorageEntry> {
        self.entries
            .get(name)
            .copied()
            .with_context(|| format!("missing container row {name}"))
    }

    fn row(&self, name: &str) -> Result<ConfigRow> {
        row(name, self.entry(name)?.packed_payload().to_vec())
    }

    fn require_modern(
        &self,
        version: InfobaseConfigSourceVersion,
        extension: bool,
        descriptors: &BTreeMap<String, Vec<u8>>,
    ) -> Result<()> {
        use ibcmd_metadata_model::metadata_model::{brace::parse_row, root::export::stored_shape};
        use ibcmd_mssql_extensions::mssql_extension_stage::validate_overlay_configinfo_manifest;
        use ibcmd_restructure::configuration_service::{parse_root_plain, parse_version_plain};

        // The version row follows compatibility. A modern Configuration
        // tuple can coexist with 8.3 compatibility in an 8.5 archive.
        let (id, compatibility) = if extension {
            let info =
                validate_overlay_configinfo_manifest(self.entry("configinfo")?.unpacked_payload())?;
            (
                info.identity.configuration_id.to_string(),
                info.storage_format,
            )
        } else {
            let root = parse_root_plain(self.entry("root")?.unpacked_payload())?;
            let service = parse_version_plain(self.entry("version")?.unpacked_payload())?;
            (root.configuration_uuid, service.compatibility)
        };
        ibcmd_restructure::configuration_service::CompatibilityMode::from_stored(compatibility)?;
        if ConfigurationShape::for_compatibility(compatibility) != ConfigurationShape::V76 {
            let descriptor = descriptors
                .get(&id)
                .context("missing Configuration descriptor")?;
            let shape = stored_shape(&parse_row(&inflate_raw_deflate(descriptor)?)?)?;
            anyhow::ensure!(
                shape == ConfigurationShape::V76,
                "Form.xml {} requires 8.5 storage, container is 8.3",
                version.as_str()
            );
        }
        Ok(())
    }

    pub(super) fn add_predefined(
        &self,
        metadata: &[MetadataTextRow],
        rows: &mut Vec<ConfigRow>,
        names: &mut BTreeSet<String>,
    ) -> Result<()> {
        let owners = build_body_owner_source_index_from_texts(metadata, &BTreeMap::new());
        for name in predefined_data_body_file_names(&owners) {
            if self.entries.contains_key(name.as_str()) && names.insert(name.clone()) {
                rows.push(self.row(&name)?);
            }
        }
        Ok(())
    }

    pub(super) fn writer(&self) -> OutputWriter {
        OutputWriter::inline_to_sink(self.files.clone())
    }

    pub(super) fn rebuild(
        &mut self,
        context: &DumpRowContext<'_>,
        rows: &[ConfigRow],
    ) -> Result<()> {
        let mut originals = BTreeMap::new();
        let mut edited = false;
        for (&name, &xml) in &self.requests {
            let stored = self.entry(name)?.packed_payload();
            let (path, evidence) = render(context, name, stored, &self.files)
                .with_context(|| failure_context(name))?;
            let original = self
                .files
                .0
                .lock()
                .map_err(|_| anyhow!("form source lock"))?
                .get(&path)
                .cloned()
                .context("missing exported Form.xml")?;
            let mut requested = BTreeSet::new();
            if original.as_slice() != xml
                && !ibcmd_xml::equal_ignoring_source_formatting(&original, xml)
            {
                evidence.check_diagnostics(&evidence, xml)?;
                requested = requested_items(xml)?;
                evidence.check_items(&requested, None)?;
                edited = true;
            }
            originals.insert(name, (path, original, evidence, requested));
        }
        // Only changed forms need the inverse name lookup. Share one
        // preloaded tree across all changed rows and their Items directories.
        if edited {
            parallel::install(|| {
                rows.par_iter()
                    .filter(|row| !self.requests.contains_key(row.file_name.as_str()))
                    .try_for_each(|row| {
                        dump_table_row(context, row).map(drop).with_context(|| {
                            format!(
                                "cannot preload descriptor or predefined data {}",
                                row.file_name
                            )
                        })
                    })
            })??;
        }
        let source = MetadataSourceContext::from_container(
            context.output_dir.to_owned(),
            self.files.take()?,
        );
        for (&name, &xml) in &self.requests {
            let (path, original, stored, requested) =
                originals.remove(name).context("missing stored Form.xml")?;
            let items = path.with_extension("").join("Items");
            let adopted = adopted_form(name);
            let mut before = Some(original);
            let result = replace_form_body(
                self.entry(name)?.packed_payload(),
                xml,
                FormModule::Keep,
                Some(&source),
                Some(&items),
                adopted,
                |blob| {
                    if let Some(original) = before.take() {
                        return Ok(original.as_ref().clone());
                    }
                    let (path, rebuilt) = render(context, name, blob, &self.files)?;
                    rebuilt.check_diagnostics(&stored, xml)?;
                    rebuilt.check_items(&requested, Some(&stored))?;
                    self.files
                        .take()?
                        .remove(&path)
                        .map(Arc::unwrap_or_clone)
                        .context("missing rebuilt Form.xml")
                },
            );
            let packed = result.with_context(|| failure_context(name))?;
            self.result.insert(name.to_owned(), packed.blob);
        }
        Ok(())
    }
}

fn render(
    context: &DumpRowContext<'_>,
    name: &str,
    bytes: &[u8],
    files: &MemoryFiles,
) -> Result<(PathBuf, Evidence)> {
    let asset = context
        .source_assets
        .get(name)
        .filter(|asset| matches!(asset.kind, SourceAssetKind::Form { .. }))
        .with_context(|| format!("no managed form descriptor for {name}"))?;
    let mut evidence = Evidence::default();
    match source_assets::write_source_asset_inner(
        context,
        name,
        asset,
        bytes,
        None,
        &mut Default::default(),
        Some(&mut evidence),
    )? {
        WrittenSourceAsset::Emitted {
            primary_path,
            diagnostics,
        } => {
            evidence.diagnostics = diagnostics;
            let path = context.output_dir.join(primary_path);
            // Match the standalone extension export's completion of service
            // items and its deferred check of adopted event bindings.
            if let Some(ext) = extension::active() {
                if let Some(reason) = ext.form_event_error(name) {
                    bail!("{reason}");
                }
                let mut files = files.0.lock().map_err(|_| anyhow!("form source lock"))?;
                let xml = files.get_mut(&path).context("missing extension Form.xml")?;
                if let Some(upgraded) =
                    extension::form::upgrade_items(std::str::from_utf8(xml)?, None)
                {
                    *xml = Arc::new(upgraded.into_bytes());
                }
            }
            Ok((path, evidence))
        }
        _ => bail!("cannot export Form.xml for {name}"),
    }
}

fn adopted_form(name: &str) -> bool {
    extension::active().is_some_and(|ext| {
        name.strip_suffix(".0")
            .is_some_and(|id| ext.adopted(id).is_some())
    })
}

fn failure_context(name: &str) -> String {
    if adopted_form(name) {
        format!("adopted form {name}: main configuration declarations are unavailable")
    } else {
        format!("cannot replace form {name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_checks_precede_path_deduplication_and_compare_each_owner() -> Result<()> {
        let xml = br#"<Form xmlns:xr="urn:readable"><BaseForm><Button name="Press">
            <Picture><xr:Abs>Picture.png</xr:Abs></Picture></Button></BaseForm></Form>"#;
        let requested = requested_items(xml)?;
        let picture = |value| ibcmd_form_body::FormItemAsset {
            item_name: "Press".into(),
            file_name: "Picture.png".into(),
            content: vec![value],
        };
        let mut stored = Evidence::default();
        stored.items.push((false, picture(1)));
        let missing = stored.check_items(&requested, None).unwrap_err();
        assert!(
            missing
                .to_string()
                .contains("BaseForm/Items/Press/Picture.png")
        );
        stored.items.push((true, picture(2)));
        assert!(stored.check_items(&requested, None).is_err());
        stored.items.remove(0);
        stored.check_items(&requested, None)?;
        let mut candidate = Evidence::default();
        candidate.items.push((true, picture(1)));
        assert!(candidate.check_items(&requested, Some(&stored)).is_err());
        candidate.items.clear();
        candidate.items.push((false, picture(2)));
        assert!(candidate.check_items(&requested, Some(&stored)).is_err());
        candidate.items.push((true, picture(2)));
        candidate.check_items(&requested, Some(&stored))?;
        Ok(())
    }

    #[test]
    fn omitted_properties_are_checked_against_the_request_and_the_same_owner() -> Result<()> {
        let omitted = FormSourceAssetDiagnostic {
            code: "source_asset.form.available_types.opaque_omitted",
            classification: "opaque_property_omitted",
            parse_error_class: None,
            property: "AvailableTypes",
            property_profile: "input_field_extended_options",
            property_slot: 0,
            form_item_id: "17".into(),
            form_item_tag: "InputField",
            raw_length: 1,
            raw_sha256: "a".into(),
        };
        let mut stored = Evidence::default();
        stored.base_diagnostics.push(omitted.clone());
        let plain = b"<Form><BaseForm/></Form>";
        stored.check_diagnostics(&stored, plain)?;
        let requested = br#"<Form><BaseForm><InputField id="17"><AvailableTypes/></InputField></BaseForm></Form>"#;
        let error = stored.check_diagnostics(&stored, requested).unwrap_err();
        assert!(error.to_string().contains("BaseForm"));
        assert!(error.to_string().contains("AvailableTypes"));
        assert!(error.to_string().contains("17"));

        let mut rebuilt = Evidence::default();
        rebuilt.diagnostics.push(omitted);
        let error = rebuilt.check_diagnostics(&stored, plain).unwrap_err();
        assert!(error.to_string().contains("available_types.opaque_omitted"));
        Ok(())
    }
}
