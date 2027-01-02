//! Build just the descriptor, predefined-data and selected form rows needed
//! by CF and single-row overlay. The production asset writer supplies both XML and Items.
use super::*;
use ibcmd_core::storage::StorageEntry;
use ibcmd_form_schema::FormBodyRootKind;
use ibcmd_form_writer::{FormModule, FormTarget, replace_form_body_for_target};
use ibcmd_format_schema::ProfileId as FormProfile;
use ibcmd_metadata_blob::{ContainerDescriptors, MetadataSourceWithReader};
use ibcmd_platform_spec::platform::PlatformSpec;
use std::sync::Mutex;

use crate::legacy_version::InfobaseConfigSourceVersion as Version;
use ibcmd_form_body::{FormHandlerBindings, FormItemAsset};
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

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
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
        let base = base || node.name().local() == ibcmd_form_schema::FORM_BASE_ELEMENT;
        let owner = attribute(node, "name").unwrap_or(owner);
        if node.name().local() == ibcmd_form_schema::FORM_ITEM_FILE_ELEMENT {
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
    pub(super) xml_only: bool,
    pub(super) default_importance: bool,
    items: Vec<(bool, FormItemAsset)>,
    pub(super) handlers: FormHandlerBindings,
    pub(super) has_base: bool,
    picture_colors: BTreeMap<(bool, String), String>,
    diagnostics: Vec<FormSourceAssetDiagnostic>,
    pub(super) base_diagnostics: Vec<FormSourceAssetDiagnostic>,
}

pub(super) fn diagnostic_names(diagnostics: &[FormSourceAssetDiagnostic]) -> String {
    diagnostics
        .iter()
        .map(|d| {
            format!(
                "{} {} id={} property {}",
                d.code, d.form_item_tag, d.form_item_id, d.property
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

// Resolve stored IDs in the original export. A control may be renumbered
// while retaining its name. Form and BaseForm have independent namespaces.
fn item_names(root: &XmlElement, controls_only: bool) -> BTreeMap<(bool, &str, &str), &str> {
    let mut names = BTreeMap::new();
    let mut pending = vec![(root, false)];
    while let Some((node, base)) = pending.pop() {
        let base = base || node.name().local() == ibcmd_form_schema::FORM_BASE_ELEMENT;
        for child in children(node) {
            if (!controls_only
                || node.name().local() == ibcmd_form_schema::FormFieldSchema::CHILD_ITEMS)
                && let (Some(id), Some(name)) = (attribute(child, "id"), attribute(child, "name"))
                && !name.is_empty()
            {
                let tag = if controls_only {
                    ""
                } else {
                    child.name().local()
                };
                names.insert((base, tag, id), name);
            }
            pending.push((child, base));
        }
    }
    names
}

impl Evidence {
    // 2.21 aliases this colour to TextColor on export. 2.22 omits
    // it entirely, so compare the actual 2.21 bag members by item id.
    pub(super) fn collect_picture_colors(
        &mut self,
        base: bool,
        facts: &ibcmd_form_body::layout_8_5_1::FormFactsV8_5_1,
    ) {
        use ibcmd_format_schema::{
            form::{FORM_BAG_REVISIONS, UNSET_COLOR_8_3_BRACE},
            form_v85_rules::{FACT_OBJECT_RULES, FactObject, FactSource},
        };
        for rule in FACT_OBJECT_RULES {
            let (FactObject::Color, FactSource::Bag(revision, slot)) = (rule.object, rule.source)
            else {
                continue;
            };
            for (id, item) in &facts.items {
                if item.bag_revision.as_deref() != Some(revision) {
                    continue;
                }
                let Some((owner, _)) = ibcmd_form_body::layout_8_5_1::item_revision(&item.revision)
                else {
                    continue;
                };
                if FORM_BAG_REVISIONS.iter().any(|spec| {
                    spec.owner_v8_3_rev == owner
                        && Some(spec.kind_code) == item.kind.as_deref()
                        && spec.bag_v8_5_1_rev == revision
                        && spec.appended_defaults.get(slot).copied() == Some(UNSET_COLOR_8_3_BRACE)
                }) && let Some(value) = item.bag_tail.get(slot)
                    && value.to_text() != UNSET_COLOR_8_3_BRACE
                {
                    self.picture_colors
                        .insert((base, id.clone()), value.to_text());
                }
            }
        }
    }

    fn color_resets(
        &self,
        stored: &Self,
        name: &str,
        version: Version,
        original: &[u8],
        xml: &[u8],
    ) -> Result<Vec<String>> {
        if stored.picture_colors.is_empty() {
            return Ok(Vec::new());
        }
        let original = XmlReader::from_slice(original)?;
        let names = item_names(original.root(), true);
        // Attribute and command IDs can coincide with control IDs.
        let document = XmlReader::from_slice(xml)?;
        let mut pending = vec![(document.root(), false)];
        let mut controls = BTreeSet::new();
        let mut renamed = BTreeMap::new();
        while let Some((node, base)) = pending.pop() {
            let base = base || node.name().local() == ibcmd_form_schema::FORM_BASE_ELEMENT;
            for child in children(node) {
                if node.name().local() == ibcmd_form_schema::FormFieldSchema::CHILD_ITEMS
                    && let Some(id) = attribute(child, "id")
                {
                    controls.insert((base, id));
                    if let Some(name) = attribute(child, "name") {
                        renamed.insert((base, name), id);
                    }
                }
                pending.push((child, base));
            }
        }
        Ok(stored
            .picture_colors
            .iter()
            .filter(|(key, color)| {
                let id = names
                    .get(&(key.0, "", key.1.as_str()))
                    .and_then(|name| renamed.get(&(key.0, *name)).copied())
                    .or_else(|| {
                        controls
                            .contains(&(key.0, key.1.as_str()))
                            .then_some(key.1.as_str())
                    });
                id.is_some_and(|id| {
                    self.picture_colors.get(&(key.0, id.to_owned())) != Some(*color)
                })
            })
            .map(|((base, id), _)| {
                let owner = if *base { "BaseForm" } else { "Form" };
                format!(
                    "{name}: Form.xml {} reset {owner} item id={id} PictureColor",
                    version.as_str()
                )
            })
            .collect())
    }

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

    fn check_items(&self, requested: &BTreeSet<Item>, stored: &Self) -> Result<()> {
        for item in requested {
            let actual = self.item(item)?;
            if actual != stored.item(item)? {
                bail!("changed bytes for {}", item.path());
            }
        }
        Ok(())
    }

    fn check_diagnostics(&self, stored: &Self, original: &[u8], xml: &[u8]) -> Result<Vec<String>> {
        let mut warnings = Vec::new();
        if self.diagnostics.is_empty()
            && self.base_diagnostics.is_empty()
            && stored.diagnostics.is_empty()
            && stored.base_diagnostics.is_empty()
        {
            return Ok(warnings);
        }
        let document = XmlReader::from_slice(xml)?;
        let mut pending = vec![(document.root(), false)];
        let original = XmlReader::from_slice(original)?;
        let names = item_names(original.root(), false);
        let mut ids = BTreeMap::new();
        let mut elements = BTreeSet::new();
        let mut properties = BTreeSet::new();
        while let Some((element, base)) = pending.pop() {
            let tag = element.name().local();
            let base = base || tag == ibcmd_form_schema::FORM_BASE_ELEMENT;
            // Chart attribute diagnostics identify the attribute by name.
            let key = if tag == ibcmd_form_schema::appearance::ATTRIBUTE {
                "name"
            } else {
                "id"
            };
            let id = attribute(element, key);
            if let Some(id) = id {
                elements.insert((base, tag, id));
                if key == "id"
                    && let Some(name) = attribute(element, "name")
                {
                    ids.insert((base, tag, name), id);
                }
            }
            for child in children(element) {
                if let Some(id) = id {
                    properties.insert((base, tag, id, child.name().local()));
                }
                pending.push((child, base));
            }
        }
        for (base, current, previous) in [
            (false, &self.diagnostics, &stored.diagnostics),
            (true, &self.base_diagnostics, &stored.base_diagnostics),
        ] {
            let owner = if base { "BaseForm" } else { "Form" };
            let identities = |d: &FormSourceAssetDiagnostic| {
                let tag = d.form_item_tag;
                let moved = names
                    .get(&(base, tag, d.form_item_id.as_str()))
                    .and_then(|name| ids.get(&(base, tag, *name)).copied());
                [Some(d.form_item_id.clone()), moved.map(str::to_owned)]
                    .into_iter()
                    .flatten()
            };
            let mut remaining = previous.iter().collect::<Vec<_>>();
            for diagnostic in previous {
                if identities(diagnostic).any(|id| {
                    properties.contains(&(
                        base,
                        diagnostic.form_item_tag,
                        id.as_str(),
                        diagnostic.property,
                    ))
                }) {
                    let reason = diagnostic_names(std::slice::from_ref(diagnostic));
                    bail!("{owner}: {reason}");
                }
            }
            for diagnostic in current {
                let Some(index) = remaining.iter().position(|&old| old == diagnostic) else {
                    let reason = diagnostic_names(std::slice::from_ref(diagnostic));
                    bail!("{owner}: {reason}");
                };
                remaining.swap_remove(index);
            }
            for diagnostic in remaining {
                if !identities(diagnostic)
                    .any(|id| elements.contains(&(base, diagnostic.form_item_tag, id.as_str())))
                {
                    continue;
                }
                let reason = diagnostic_names(std::slice::from_ref(diagnostic));
                warnings.push(format!("{owner}: reset {reason}"));
            }
        }
        Ok(warnings)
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
    fn check_files(
        &self,
        path: &Path,
        requested: &BTreeSet<Item>,
        evidence: &Evidence,
    ) -> Result<()> {
        if requested.is_empty() {
            return Ok(());
        }
        let files = self.0.lock().map_err(|_| anyhow!("form source lock"))?;
        let items = path.with_extension("").join("Items");
        for item in requested {
            let file = items
                .join(sanitize_source_path_segment(&item.element))
                .join(&item.file);
            let expected = evidence.item(item)?;
            let emitted = files
                .get(&file)
                .with_context(|| format!("export omitted {}", item.path()))?;
            if emitted.as_slice() != expected {
                bail!("export changed bytes for {}", item.path());
            }
        }
        Ok(())
    }

    fn xml(&self, path: &Path) -> Result<Vec<u8>> {
        self.take()?
            .remove(path)
            .map(Arc::unwrap_or_clone)
            .context("missing rebuilt Form.xml")
    }

    fn take(&self) -> Result<Files> {
        let mut files = self.0.lock().map_err(|_| anyhow!("form source lock"))?;
        Ok(std::mem::take(&mut *files))
    }
}

type Requests<'a> = BTreeMap<&'a str, &'a [u8]>;

pub(super) struct Batch<'a> {
    entries: BTreeMap<&'a str, &'a StorageEntry>,
    packed: &'a BTreeMap<&'a str, &'a [u8]>,
    groups: Vec<(Version, Requests<'a>)>,
    files: Arc<MemoryFiles>,
    result: OverlayForms,
    platform: Option<PlatformSpec>,
    extension: bool,
    standalone: bool,
    item_source: Option<&'a StorageEntry>,
    started: Instant,
}

#[derive(Default)]
pub struct OverlayForms {
    pub rows: BTreeMap<String, Vec<u8>>,
    pub plain_sizes: BTreeMap<String, usize>,
    pub warnings: Vec<String>,
}

fn row(name: &str, binary: Vec<u8>) -> Result<ConfigRow> {
    Ok(config_row_from_binary(BinaryConfigRow {
        file_name: name.to_owned(),
        part_no: 0,
        data_size: i64::try_from(binary.len())?,
        binary,
    }))
}

pub fn is_overlay_form_reference(name: &str) -> bool {
    is_uuid_like_ascii(name.as_bytes())
}

/// Share indexes across request dialects, keeping unrelated assets packed.
pub fn rebuild_overlay_forms_with_packed(
    entries: &[StorageEntry],
    packed: &BTreeMap<&str, &[u8]>,
    requests: BTreeMap<&str, &[u8]>,
    extension: bool,
    platform: Option<PlatformSpec>,
) -> Result<OverlayForms> {
    rebuild_forms(entries, packed, requests, extension, platform, None)
}

/// The caller's row owns the layout and module. A container can contribute
/// metadata and missing Items for the same key, never a replacement module.
pub fn rebuild_overlay_form_row(
    selected: &StorageEntry,
    xml: &[u8],
    platform: PlatformSpec,
    entries: &[StorageEntry],
    packed: &BTreeMap<&str, &[u8]>,
    extension: bool,
) -> Result<OverlayForms> {
    let key = selected.logical_key().as_str();
    rebuild_forms(
        entries,
        packed,
        BTreeMap::from([(key, xml)]),
        extension,
        Some(platform),
        Some(selected),
    )
}

fn rebuild_forms(
    entries: &[StorageEntry],
    packed: &BTreeMap<&str, &[u8]>,
    requests: BTreeMap<&str, &[u8]>,
    extension: bool,
    platform: Option<PlatformSpec>,
    selected: Option<&StorageEntry>,
) -> Result<OverlayForms> {
    use ibcmd_form_writer::form::load_8_5_1::form_root_declares_version;

    anyhow::ensure!(!requests.is_empty(), "missing Form.xml request");
    let mut groups = [
        (Version::V2_20, BTreeMap::new()),
        (Version::V2_21, BTreeMap::new()),
        (Version::V2_22, BTreeMap::new()),
    ];
    for (name, xml) in requests {
        anyhow::ensure!(
            name.strip_suffix(".0")
                .is_some_and(|id| is_uuid_like_ascii(id.as_bytes())),
            "expected a managed form UUID.0, got {name}"
        );
        let (_, group) = groups
            .iter_mut()
            .find(|(version, _)| form_root_declares_version(xml, version.as_str()))
            .with_context(|| format!("{name}: expected Form.xml version 2.20, 2.21 or 2.22"))?;
        group.insert(name, xml);
    }
    let mut batch = Batch {
        packed,
        entries: BTreeMap::new(),
        groups: groups
            .into_iter()
            .filter(|(_, group)| !group.is_empty())
            .collect(),
        files: Arc::default(),
        result: OverlayForms::default(),
        platform,
        extension,
        standalone: selected.is_some() && entries.is_empty(),
        item_source: None,
        started: Instant::now(),
    };
    let mut descriptors = BTreeMap::new();
    for entry in entries {
        let name = entry.logical_key().as_str();
        anyhow::ensure!(
            batch.entries.insert(name, entry).is_none(),
            "ambiguous container row {name}"
        );
        if is_uuid_like_ascii(name.as_bytes()) {
            descriptors.insert(name.to_owned(), entry.packed_payload().to_vec());
        }
    }
    if let Some(entry) = selected {
        let key = entry.logical_key().as_str();
        batch.item_source = batch
            .entries
            .insert(key, entry)
            .filter(|other| other.unpacked_payload() != entry.unpacked_payload());
    }
    let _extension = extension
        .then(|| extension::overlay_descriptors(&mut descriptors, &batch))
        .transpose()?;
    let mut rows = descriptors
        .into_iter()
        .map(|(name, bytes)| row(&name, bytes))
        .collect::<Result<Vec<_>>>()?;
    for (_, group) in &batch.groups {
        for &name in group.keys() {
            rows.push(batch.row(name)?);
        }
    }
    let version = batch.groups.first().context("missing request dialect")?.0;
    batch.prepare(version, rows)?;
    Ok(batch.result)
}

impl Batch<'_> {
    fn prepare(&mut self, version: Version, rows: Vec<ConfigRow>) -> Result<()> {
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
            Some(self),
        )?;
        Ok(())
    }

    fn entry(&self, name: &str) -> Result<&StorageEntry> {
        self.entries
            .get(name)
            .copied()
            .with_context(|| format!("missing container row {name}"))
    }

    // A normalized CFE descriptor has different packed bytes. Only an
    // exact match may reuse the container reader's verified plaintext.
    pub(super) fn plain(&self, name: &str, packed: &[u8]) -> Option<&[u8]> {
        let entry = self.entries.get(name)?;
        (entry.compression() == &ibcmd_core::storage::CompressionKind::raw_deflate()
            && entry.packed_payload() == packed)
            .then(|| entry.unpacked_payload())
    }

    fn row(&self, name: &str) -> Result<ConfigRow> {
        row(name, self.entry(name)?.packed_payload().to_vec())
    }

    fn configuration_version(&self, plan: &model_export::ModelPlan) -> Result<Version> {
        use ibcmd_format_schema::configuration as cfg;
        use ibcmd_mssql_extensions::mssql_extension_stage::validate_overlay_configinfo_manifest;
        use ibcmd_restructure::configuration_service::{parse_root_plain, parse_version_plain};

        // The version row follows compatibility. A modern Configuration
        // tuple can coexist with 8.3 compatibility in an 8.5 archive.
        let (id, compatibility) = if self.extension {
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
        let text = plan
            .stored_text(&id)
            .with_context(|| format!("missing Configuration descriptor {id}"))?;
        refs::parse_configuration_reference_text_for_row(text, &id)
            .with_context(|| format!("cannot resolve Configuration descriptor {id}"))?;
        // Only a recognized modern tuple can promote a classic form. A
        // carried prefix or an unknown tuple gives no such evidence. The
        // stored marker, request and explicit platform still apply.
        let fields = refs::configuration_root_fields(text);
        let tag = fields
            .as_ref()
            .and_then(|fields| fields.first())
            .map(|s| s.trim());
        Ok(if tag == Some(cfg::V79.revision_tag) {
            Version::V2_22
        } else if tag == Some(cfg::V76.revision_tag) {
            Version::V2_21
        } else {
            Version::V2_20
        })
    }

    pub(super) fn add_predefined(
        &self,
        metadata: &[MetadataTextRow],
        rows: &mut Vec<ConfigRow>,
        names: &mut BTreeSet<String>,
    ) -> Result<()> {
        let owners = build_body_owner_source_index_from_texts(metadata, &BTreeMap::new());
        for name in predefined_data_body_file_names(&owners) {
            if names.contains(&name) {
                continue;
            }
            let bytes = if let Some(entry) = self.entries.get(name.as_str()) {
                entry.packed_payload()
            } else if let Some(&bytes) = self.packed.get(name.as_str()) {
                bytes
            } else {
                continue;
            };
            rows.push(row(&name, bytes.to_vec())?);
            names.insert(name);
        }
        Ok(())
    }

    pub(super) fn writer(&self) -> OutputWriter {
        OutputWriter::inline_to_sink(self.files.clone())
    }

    fn default_importance(&self) -> bool {
        self.platform
            .is_some_and(|platform| platform.writes_default_button_importance())
    }

    fn unknown_button_spelling(&self) -> bool {
        self.platform
            .is_none_or(|p| !p.is_exact_build() || p.has_only_format_evidence())
    }

    fn compare(&mut self, context: &DumpRowContext<'_>, requests: &mut Requests<'_>) -> Result<()> {
        for (name, xml) in std::mem::take(requests) {
            let entry = self.entry(name)?;
            let stored = entry.packed_payload();
            let matches = |importance| -> Result<bool> {
                let (path, _) = render(
                    context,
                    name,
                    stored,
                    Some(entry.unpacked_payload()),
                    &self.files,
                    true,
                    importance,
                )
                .with_context(|| failure_context(name))?;
                let original = self.files.xml(&path)?;
                Ok(ibcmd_form_writer::overlay_form_xml_equal(&original, xml))
            };
            // Compare complete exports, never strip a requested property.
            // The same spelling applies to the form and its snapshot.
            if matches(self.default_importance())?
                || (context.source_version != Version::V2_20
                    && self.unknown_button_spelling()
                    && matches(!self.default_importance())?)
            {
                let size = entry.unpacked_payload().len();
                let packed = stored.to_vec();
                self.result.plain_sizes.insert(name.to_owned(), size);
                self.result.rows.insert(name.to_owned(), packed);
            } else {
                requests.insert(name, xml);
            }
        }
        Ok(())
    }

    pub(super) fn rebuild(
        &mut self,
        context: &DumpRowContext<'_>,
        rows: &[ConfigRow],
        texts: &[MetadataTextRow],
        plan: model_export::ModelPlan,
        ordered_aliases: &BTreeMap<String, Vec<String>>,
        mut eds: Option<eds_export::EdsExport<'_>>,
    ) -> Result<()> {
        // A standalone managed row has no descriptor. Supply only the
        // in-memory output path, leaving every metadata index empty.
        let assets;
        let standalone;
        let context = if self.standalone {
            let key = self.entries.keys().next().context("missing selected row")?;
            assets = BTreeMap::from([(
                (*key).to_owned(),
                SourceAsset {
                    primary_path: PathBuf::from("Ext/Form.xml"),
                    kind: SourceAssetKind::Form {
                        owner_reference: None,
                        header_revision: None,
                    },
                },
            )]);
            standalone = DumpRowContext {
                source_assets: &assets,
                ..*context
            };
            &standalone
        } else {
            context
        };
        let prepared = Instant::now();
        let mut groups = std::mem::take(&mut self.groups);
        for (version, requests) in &mut groups {
            let view = DumpRowContext {
                eds_export: eds.as_ref(),
                ..*context
            };
            with_dialect(&view, texts, *version, |view| self.compare(view, requests))?;
        }
        let compared = Instant::now();
        let changed = groups.iter().map(|(_, group)| group.len()).sum::<usize>();
        if changed > 0 {
            let configuration = if self.standalone {
                context.source_version
            } else {
                anyhow::ensure!(
                    texts
                        .iter()
                        .filter(|row| is_configuration_metadata_row(row))
                        .take(2)
                        .count()
                        == 1,
                    "cannot determine descriptor ownership without a unique Configuration root"
                );
                self.configuration_version(&plan)?
            };
            let mut model = model_export::ModelExport::for_overlay(
                plan,
                texts,
                context.form_object_refs,
                ordered_aliases,
                context.type_index,
                extension::active().as_deref(),
            );
            if let Some(export) = &mut eds {
                export.bind_configuration(model.names());
            }
            for (version, requests) in groups {
                if requests.is_empty() {
                    continue;
                }
                let descriptor_version = match (configuration, version) {
                    (Version::V2_22, _) => Version::V2_22,
                    (Version::V2_21, Version::V2_20) => Version::V2_21,
                    _ => version,
                };
                model.overlay_version(descriptor_version);
                if let Some(export) = &mut eds {
                    export.overlay_version(descriptor_version.as_str());
                }
                let descriptor_context = DumpRowContext {
                    source_version: descriptor_version,
                    eds_export: eds.as_ref(),
                    model_export: Some(&model),
                    asset_names: model.names(),
                    ..*context
                };
                let descriptors = DescriptorIndex::new(&descriptor_context, rows);
                let view = DumpRowContext {
                    eds_export: eds.as_ref(),
                    ..*context
                };
                with_dialect(&view, texts, version, |view| {
                    self.edit(view, &requests, configuration, &descriptors)
                })?;
            }
        }
        if config_dump_info::profile_native_inventory() {
            eprintln!(
                "cf overlay forms: rows={} changed={changed} prepare_ms={} compare_ms={} edit_ms={}",
                rows.len(),
                prepared.duration_since(self.started).as_millis(),
                compared.duration_since(prepared).as_millis(),
                compared.elapsed().as_millis()
            );
        }
        Ok(())
    }

    fn supply_missing_items(
        &self,
        context: &DumpRowContext<'_>,
        requested: &BTreeSet<Item>,
        evidence: &mut Evidence,
    ) -> Result<()> {
        let Some(entry) = self.item_source else {
            return Ok(());
        };
        let missing = requested
            .iter()
            .filter(|item| {
                !evidence.items.iter().any(|(base, asset)| {
                    *base == item.base
                        && asset.item_name == item.element
                        && asset.file_name == item.file
                })
            })
            .cloned()
            .collect::<BTreeSet<_>>();
        if missing.is_empty() {
            return Ok(());
        }
        let files = Arc::new(MemoryFiles::default());
        let output = OutputWriter::inline_to_sink(files.clone());
        let view = DumpRowContext {
            output: &output,
            ..*context
        };
        let (path, extra) = render(
            &view,
            entry.logical_key().as_str(),
            entry.packed_payload(),
            Some(entry.unpacked_payload()),
            &files,
            false,
            self.default_importance(),
        )?;
        files.check_files(&path, &missing, &extra)?;
        for item in &missing {
            let bytes = extra.item(item)?;
            let relative = path
                .with_extension("")
                .join("Items")
                .join(sanitize_source_path_segment(&item.element))
                .join(&item.file);
            if !evidence
                .items
                .iter()
                .any(|(_, asset)| asset.item_name == item.element && asset.file_name == item.file)
            {
                self.files.accept(&relative, bytes)?;
            }
            evidence.items.push((
                item.base,
                FormItemAsset {
                    item_name: item.element.clone(),
                    file_name: item.file.clone(),
                    content: bytes.to_vec(),
                },
            ));
        }
        Ok(())
    }

    fn edit(
        &mut self,
        context: &DumpRowContext<'_>,
        requests: &Requests<'_>,
        configuration: Version,
        descriptors: &DescriptorIndex<'_>,
    ) -> Result<()> {
        let mut originals = BTreeMap::new();
        for (&name, &xml) in requests {
            if let Some(reason) = context.orphans.uncertainty_for(name) {
                bail!("{name}: cannot determine form ownership: {reason}");
            }
            let entry = self.entry(name)?;
            let layout = EditLayout::select(
                context.source_version,
                configuration,
                entry.unpacked_payload(),
                self.platform,
            )
            .with_context(|| failure_context(name))?;
            let (path, mut evidence) = render(
                context,
                name,
                entry.packed_payload(),
                Some(entry.unpacked_payload()),
                &self.files,
                false,
                self.default_importance(),
            )
            .with_context(|| failure_context(name))?;
            let original = self
                .files
                .0
                .lock()
                .map_err(|_| anyhow!("form source lock"))?
                .get(&path)
                .cloned()
                .context("missing exported Form.xml")?;
            evidence
                .check_diagnostics(&evidence, &original, xml)
                .with_context(|| failure_context(name))?;
            let requested = requested_items(xml).with_context(|| failure_context(name))?;
            self.supply_missing_items(context, &requested, &mut evidence)
                .with_context(|| failure_context(name))?;
            self.files
                .check_files(&path, &requested, &evidence)
                .with_context(|| failure_context(name))?;
            originals.insert(name, (path, original, evidence, requested, layout));
        }
        let source = MetadataSourceWithReader::from_container(
            context.output_dir.to_owned(),
            self.files.take()?,
        )
        .with_container_descriptors(descriptors);
        for (&name, &xml) in requests {
            let (path, original, stored, requested, layout) =
                originals.remove(name).context("missing stored Form.xml")?;
            let items = path.with_extension("").join("Items");
            let adopted = adopted_form(name);
            let mut before = Some(original.clone());
            let mut warnings = Vec::new();
            let entry = self.entry(name)?;
            let result = replace_form_body_for_target(
                entry.packed_payload(),
                xml,
                FormModule::KeepDecoded(std::str::from_utf8(entry.unpacked_payload())?),
                Some(&source),
                Some(&items),
                FormTarget {
                    adopted,
                    promote_to: layout.promote_to,
                },
                |blob| {
                    if let Some(original) = before.take() {
                        return Ok(original.as_ref().clone());
                    }
                    let (path, rebuilt) = render(
                        context,
                        name,
                        blob,
                        None,
                        &self.files,
                        false,
                        self.default_importance(),
                    )?;
                    let reset = |reason: String| format!("{name}: {reason}");
                    warnings.extend(
                        rebuilt
                            .check_diagnostics(&stored, &original, xml)?
                            .into_iter()
                            .map(reset),
                    );
                    rebuilt.check_items(&requested, &stored)?;
                    self.files.check_files(&path, &requested, &rebuilt)?;
                    let mut actual = self.files.xml(&path)?;
                    // A build can synthesize Main for a default button with
                    // no stored importance. Verify the entire alternate export
                    // before accepting the writer's implicit default.
                    if context.source_version != Version::V2_20
                        && (self.default_importance() || self.unknown_button_spelling())
                        && !ibcmd_form_writer::overlay_form_xml_equal(&actual, xml)
                    {
                        let (path, _) = render(
                            context,
                            name,
                            blob,
                            None,
                            &self.files,
                            true,
                            !self.default_importance(),
                        )?;
                        let alternate = self.files.xml(&path)?;
                        if ibcmd_form_writer::overlay_form_xml_equal(&alternate, xml) {
                            actual = alternate;
                        }
                    }
                    if stored.has_base && !rebuilt.has_base {
                        warnings.push(format!("{name}: BaseForm snapshot removed"));
                    }
                    if !adopted {
                        let plain = std::str::from_utf8(entry.unpacked_payload())?;
                        if ibcmd_form_body::visit_form_handler_slots(plain, |_, _, _| {}).is_none()
                        {
                            warnings.push(format!(
                                "{name}: could not read previous handler call types"
                            ));
                        }
                        warnings.extend(handler_warnings(
                            name,
                            &stored.handlers,
                            &rebuilt.handlers,
                        ));
                    }
                    warnings.extend(duplicate_warnings(name, xml, &actual)?);
                    if context.source_version == Version::V2_22 {
                        warnings.extend(rebuilt.color_resets(
                            &stored,
                            name,
                            context.source_version,
                            &original,
                            xml,
                        )?);
                    }
                    if let Some(source_version) = layout.reset_view {
                        let modern_context = DumpRowContext {
                            source_version,
                            ..*context
                        };
                        let modern = |bytes, plain| {
                            let (path, evidence) = render(
                                &modern_context,
                                name,
                                bytes,
                                plain,
                                &self.files,
                                true,
                                self.default_importance(),
                            )?;
                            Ok::<_, anyhow::Error>((self.files.xml(&path)?, evidence))
                        };
                        let (old, baseline) =
                            modern(entry.packed_payload(), Some(entry.unpacked_payload()))?;
                        let (new, after) = modern(blob, None)?;
                        warnings.extend(
                            after
                                .check_diagnostics(&baseline, &old, xml)?
                                .into_iter()
                                .map(reset),
                        );
                        warnings.extend(after.color_resets(
                            &baseline,
                            name,
                            context.source_version,
                            &old,
                            xml,
                        )?);
                        warnings.extend(reset_warnings(name, &old, &original, &new)?);
                    }
                    Ok(actual)
                },
            );
            source
                .check_descriptor_reads()
                .with_context(|| failure_context(name))?;
            let packed = result.with_context(|| failure_context(name))?;
            let plain = inflate_raw_deflate(&packed.blob)?;
            let actual =
                ibcmd_form_body::FormBodyContainer::root_revision(std::str::from_utf8(&plain)?)?;
            let expected = ibcmd_format_schema::form::written_root_revision(layout.target);
            anyhow::ensure!(
                actual == expected,
                "{name}: expected form root {expected}, writer produced {actual}"
            );
            if layout.upgrade {
                warnings.push(format!(
                    "{name}: form is now stored in the 8.5 layout (root {expected})"
                ));
            }
            warnings.sort();
            warnings.dedup();
            self.result.warnings.extend(warnings);
            self.result
                .plain_sizes
                .insert(name.to_owned(), packed.plain_bytes);
            self.result.rows.insert(name.to_owned(), packed.blob);
        }
        Ok(())
    }
}

fn with_dialect<T>(
    context: &DumpRowContext<'_>,
    texts: &[MetadataTextRow],
    version: Version,
    run: impl FnOnce(&DumpRowContext<'_>) -> Result<T>,
) -> Result<T> {
    if context.source_version == version {
        return run(context);
    }
    let mode = configuration_compatibility_mode_from_texts(texts, version);
    let compatibility = form_compatibility_from_texts(texts, version);
    let fields = context
        .metadata_field_declarations
        .clone()
        .written_as(version)
        .withholding_register_dimensions(!compatibility.no_main_table_default_picture_marked);
    run(&DumpRowContext {
        source_version: version,
        metadata_field_declarations: &fields,
        forms_declare_dcs_schema_namespace: forms_declare_dcs_schema_namespace(mode.as_deref()),
        form_compatibility: compatibility,
        ..*context
    })
}

struct EditLayout {
    target: FormProfile,
    promote_to: Option<FormProfile>,
    reset_view: Option<Version>,
    upgrade: bool,
}

impl EditLayout {
    fn select(
        request: Version,
        configuration: Version,
        plain: &[u8],
        platform: Option<PlatformSpec>,
    ) -> Result<Self> {
        let marker =
            ibcmd_form_body::FormBodyContainer::root_revision(std::str::from_utf8(plain)?)?;
        let stored = FormBodyRootKind::from_raw(marker)
            .with_context(|| format!("unsupported stored form root {marker}"))?;
        let profile = |version: Version| {
            FormProfile::from_xml_version(version.as_str()).context("missing Form.xml profile")
        };
        let target = if let Some(platform) = platform {
            let target = profile(platform.xml_version())?;
            anyhow::ensure!(
                profile(request)? <= target,
                "Form.xml {} is too new for --platform {} (XML {})",
                request.as_str(),
                platform.display(),
                target.xml_version()
            );
            target
        } else if request != Version::V2_20 {
            profile(request)?
        } else if stored == FormBodyRootKind::Modern {
            profile(configuration)?.max(FormProfile::V8_5_1)
        } else {
            profile(configuration)?
        };
        let modern = target != FormProfile::V8_3_27;
        let legacy_xml = request == Version::V2_20;
        // An explicit 8.3 target can also reset properties of a stored 59.
        // Even a classic Configuration can carry a 59 with 2.22-only
        // document fields. The hidden 2.21 colours are read separately.
        let reset_view = (legacy_xml && (modern || stored == FormBodyRootKind::Modern))
            .then_some(Version::V2_22);
        Ok(Self {
            target,
            promote_to: (legacy_xml && modern).then_some(target),
            reset_view,
            upgrade: modern && stored == FormBodyRootKind::Classic,
        })
    }
}

fn handler_warnings(
    name: &str,
    old: &FormHandlerBindings,
    new: &FormHandlerBindings,
) -> Vec<String> {
    let mut warnings = Vec::new();
    for (key, modes) in old {
        let (owner, event) = key;
        let owner = if owner.is_empty() { "Form" } else { owner };
        // Deleting the control or event removes the binding intentionally.
        let Some(mut remaining) = new.get(key).cloned() else {
            continue;
        };
        if modes.len() > 1 && remaining.len() < modes.len() {
            warnings.push(format!("{name}: {owner}.{event} duplicate handler reset"));
        }
        for &mode in modes {
            if let Some(index) = remaining.iter().position(|&current| current == mode) {
                remaining.swap_remove(index);
            } else if mode != ibcmd_form_schema::FormCommandActionCallType::Before.xml_name() {
                warnings.push(format!("{name}: {owner}.{event} reset {mode} handler"));
            }
        }
    }
    warnings
}

fn duplicate_warnings(name: &str, xml: &[u8], actual: &[u8]) -> Result<Vec<String>> {
    use ibcmd_form_schema::{FORM_BASE_ELEMENT, FORM_EVENT_ELEMENT, FormCommandSchema};

    fn counts(xml: &[u8]) -> Result<BTreeMap<(String, String), usize>> {
        let document = XmlReader::from_slice(xml)?;
        let mut counts = BTreeMap::new();
        let mut pending = vec![(document.root(), "Form", false)];
        while let Some((node, owner, base)) = pending.pop() {
            let tag = node.name().local();
            let base = base || tag == FORM_BASE_ELEMENT;
            if tag == FORM_EVENT_ELEMENT || tag == FormCommandSchema::ACTION_XML_NAME {
                let event = attribute(node, "name").unwrap_or(tag);
                let prefix = if base { "BaseForm/" } else { "" };
                *counts
                    .entry((format!("{prefix}{owner}"), event.to_owned()))
                    .or_default() += 1;
            } else {
                let owner = attribute(node, "name").unwrap_or(owner);
                pending.extend(children(node).map(|child| (child, owner, base)));
            }
        }
        Ok(counts)
    }
    let input = counts(xml)?;
    if input.values().all(|&count| count < 2) {
        return Ok(Vec::new());
    }
    let output = counts(actual)?;
    Ok(input
        .into_iter()
        .filter(|(key, count)| *count > 1 && output.get(key) < Some(count))
        .map(|((owner, event), _)| format!("{name}: {owner}.{event} duplicate handler reset"))
        .collect())
}

// Keep the descriptor exporter behind the writer's actual path lookups.
// An unrelated broken row, including one with no recoverable path, cannot
// fail a title edit. Never install partial output from a failed export.
struct DescriptorIndex<'a> {
    context: &'a DumpRowContext<'a>,
    paths: HashMap<PathBuf, Result<&'a ConfigRow, String>>,
    cache: Mutex<Files>,
}

impl std::fmt::Debug for DescriptorIndex<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} container descriptor paths", self.paths.len())
    }
}

impl<'a> DescriptorIndex<'a> {
    fn new(context: &'a DumpRowContext<'a>, rows: &'a [ConfigRow]) -> Self {
        let mut paths = HashMap::new();
        for row in rows {
            let id = row.file_name.as_str();
            if context.orphans.contains_row(id) {
                continue;
            }
            let Some(relative) = descriptor_path(context, id) else {
                continue;
            };
            let path = context.output_dir.join(relative);
            let candidate = match context.orphans.uncertainty_for(id) {
                Some(reason) => Err(format!(
                    "cannot determine ownership of {} ({id}): {reason}",
                    path.display()
                )),
                None => Ok(row),
            };
            paths
                .entry(path.clone())
                .and_modify(|previous| {
                    *previous = Err(format!("ambiguous container descriptor {}", path.display()));
                })
                .or_insert(candidate);
        }
        Self {
            context,
            paths,
            cache: Mutex::default(),
        }
    }

    fn export(&self, row: &ConfigRow, path: &Path) -> Result<Arc<Vec<u8>>> {
        let files = Arc::new(MemoryFiles::default());
        let output = OutputWriter::inline_to_sink(files.clone());
        let predefined;
        let mut context = DumpRowContext {
            output: &output,
            ..*self.context
        };
        if row.file_name.contains('.') {
            // Account and calculation lists can name other predefined
            // items. Derive their lookup from the existing qualified
            // form references only when a list is actually requested.
            predefined = predefined_references(context.form_object_refs);
            context.predefined_item_refs = &predefined;
        }
        let dumped = dump_table_row(&context, row)?;
        if is_uuid_like_ascii(row.file_name.as_bytes()) {
            if let Some(reason) = dumped.model_fallback {
                bail!("{reason}");
            }
            if let Some(d) = dumped.metadata_xml_diagnostic {
                bail!(
                    "{}: {} {} ({})",
                    d.code,
                    d.family,
                    d.parser_stage,
                    d.structural_signature
                );
            }
        }
        files
            .take()?
            .remove(path)
            .context("export did not produce the requested file")
    }
}

impl ContainerDescriptors for DescriptorIndex<'_> {
    fn read(&self, path: &Path) -> Result<Option<Arc<Vec<u8>>>> {
        let Some(candidate) = self.paths.get(path) else {
            return Ok(None);
        };
        let row = candidate.as_ref().map_err(|reason| anyhow!("{reason}"))?;
        let mut cache = self
            .cache
            .lock()
            .map_err(|_| anyhow!("descriptor cache lock"))?;
        if let Some(bytes) = cache.get(path) {
            return Ok(Some(bytes.clone()));
        }
        let bytes = self.export(row, path).with_context(|| {
            format!(
                "cannot export descriptor {} ({})",
                path.display(),
                row.file_name
            )
        })?;
        cache.insert(path.to_owned(), bytes.clone());
        Ok(Some(bytes))
    }
}

fn predefined_references(refs: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut result = BTreeMap::new();
    let mut ambiguous = BTreeSet::new();
    for (key, name) in refs {
        let Some((_, id)) = metadata_owner_value_reference_key_parts(key) else {
            continue;
        };
        result.insert(key.clone(), name.clone());
        if !ambiguous.contains(id)
            && let Some(previous) = result.insert(id.to_owned(), name.clone())
            && previous != *name
        {
            result.remove(id);
            ambiguous.insert(id);
        }
    }
    result
}

fn descriptor_path(context: &DumpRowContext<'_>, id: &str) -> Option<PathBuf> {
    if let Some((owner, suffix)) = id.split_once('.') {
        let owner = context.body_owners.get(owner)?;
        let route = source_assets::predefined_data_route(&owner.kind)?;
        return (route.suffix().strip_prefix('.')? == suffix)
            .then(|| owner.object_path.join(route.relative_path()));
    }
    if let Some(path) = context.eds_export.and_then(|eds| eds.descriptor_path(id)) {
        return Some(path);
    }
    let row = context.metadata_texts_by_file_name.get(id);
    let header = row.and_then(|row| row.header.as_ref());
    context
        .model_export
        .and_then(|model| model.validation_path(id, header))
        .or_else(|| {
            context
                .form_refs
                .get(id)
                .map(|form| form.relative_path.clone())
        })
        .or_else(|| {
            let folder = row?.folder?;
            let header = header?;
            (header.uuid == id && ibcmd_1c_text::is_source_path_segment(&header.name))
                .then(|| PathBuf::from(folder).join(format!("{}.xml", header.name)))
        })
}

// Only report a stored value if it differs from both the 2.20 view and
// the new 8.5 export. Walk through changed containers to name the leaf.
fn reset_warnings(name: &str, old: &[u8], legacy: &[u8], new: &[u8]) -> Result<Vec<String>> {
    fn matching<'a>(
        parent: Option<&'a XmlElement>,
        item: &XmlElement,
        ordinal: usize,
    ) -> Option<&'a XmlElement> {
        children(parent?)
            .filter(|e| {
                e.name() == item.name()
                    && attribute(e, "id") == attribute(item, "id")
                    && attribute(e, "name") == attribute(item, "name")
            })
            .nth(ordinal)
    }
    let old = XmlReader::from_slice(old)?;
    let legacy = XmlReader::from_slice(legacy)?;
    let new = XmlReader::from_slice(new)?;
    let mut warnings = BTreeSet::new();
    let mut pending = vec![(
        old.root(),
        Some(legacy.root()),
        Some(new.root()),
        "Form".to_owned(),
    )];
    while let Some((parent, legacy, new, path)) = pending.pop() {
        let mut seen = BTreeMap::new();
        for item in children(parent) {
            let key = (
                item.name().raw(),
                attribute(item, "id"),
                attribute(item, "name"),
            );
            let ordinal = seen.entry(key).or_insert(0);
            let visible = matching(legacy, item, *ordinal);
            let actual = matching(new, item, *ordinal);
            *ordinal += 1;
            if visible.is_some_and(|e| ibcmd_xml::source_elements_equal(e, item))
                || actual.is_some_and(|e| ibcmd_xml::source_elements_equal(e, item))
            {
                continue;
            }
            let mut field = format!("{path}/{}", item.name().local());
            if let Some(owner) = attribute(item, "name") {
                field.push_str(&format!("[{owner}]"));
            }
            if visible.is_some() && children(item).next().is_some() {
                pending.push((item, visible, actual, field));
            } else {
                warnings.insert(format!("{name}: Form.xml 2.20 reset {field}"));
            }
        }
    }
    Ok(warnings.into_iter().collect())
}

fn render(
    context: &DumpRowContext<'_>,
    name: &str,
    bytes: &[u8],
    plain: Option<&[u8]>,
    files: &MemoryFiles,
    xml_only: bool,
    default_importance: bool,
) -> Result<(PathBuf, Evidence)> {
    let asset = context
        .source_assets
        .get(name)
        .filter(|asset| matches!(asset.kind, SourceAssetKind::Form { .. }))
        .with_context(|| format!("no managed form descriptor for {name}"))?;
    let mut evidence = Evidence {
        xml_only,
        default_importance,
        ..Evidence::default()
    };
    let parsed = plain
        .map(|bytes| ibcmd_form_body::parse_form_body_plain(std::str::from_utf8(bytes)?))
        .transpose()?;
    match source_assets::write_source_asset_inner(
        context,
        name,
        asset,
        bytes,
        parsed.as_ref(),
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
        WrittenSourceAsset::OpaqueNotEmitted { diagnostics, .. }
        | WrittenSourceAsset::RejectedNotEmitted { diagnostics, .. } => {
            let reason = diagnostic_names(&diagnostics);
            bail!("cannot export Form.xml for {name}: {reason}");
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
        format!("cannot replace adopted form {name}")
    } else {
        format!("cannot replace form {name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_comparison_distinguishes_repeated_children_and_hidden_colours() -> Result<()> {
        let old = b"<Form><Value>A</Value><Value>B</Value></Form>";
        let new = b"<Form><Value>X</Value><Value>Y</Value></Form>";
        assert!(reset_warnings("key", old, old, new)?.is_empty());
        let mut stored = Evidence::default();
        use ibcmd_form_body::layout_8_5_1::{FormFactsV8_5_1, FormItemFactsV8_5_1, Node};
        let mut facts = FormFactsV8_5_1::default();
        facts.items.insert(
            "42".into(),
            FormItemFactsV8_5_1 {
                revision: "48".into(),
                kind: Some("4".into()),
                bag_revision: Some("12".into()),
                bag_tail: vec![Node::Leaf("0".into()), Node::Leaf("{3,0,{0}}".into())],
                ..Default::default()
            },
        );
        stored.collect_picture_colors(true, &facts);
        let kept = br#"<Form><BaseForm><ChildItems><PictureField id="42" name="Icon"/></ChildItems></BaseForm></Form>"#;
        let deleted = br#"<Form><ChildItems><PictureField id="42" name="Icon"/></ChildItems>
            <BaseForm><Attributes><Attribute id="42" name="Icon"/></Attributes></BaseForm></Form>"#;
        assert!(
            stored
                .color_resets(&stored, "key", Version::V2_22, kept, kept)?
                .is_empty()
        );
        let rebuilt = Evidence::default();
        assert!(
            rebuilt
                .color_resets(&stored, "key", Version::V2_22, kept, deleted)?
                .is_empty()
        );
        let warnings = rebuilt.color_resets(&stored, "key", Version::V2_22, kept, kept)?;
        let moved = br#"<Form><BaseForm><ChildItems><PictureField id="142" name="Icon"/></ChildItems></BaseForm></Form>"#;
        assert_eq!(
            rebuilt.color_resets(&stored, "key", Version::V2_22, kept, moved)?,
            warnings
        );
        assert_eq!(
            warnings,
            ["key: Form.xml 2.22 reset BaseForm item id=42 PictureColor"]
        );
        Ok(())
    }

    #[test]
    fn handler_warnings_identify_reset_modes_duplicates_and_owners() -> Result<()> {
        let bindings = |slots: &str| {
            let layout = format!(r#"{{50,{{1,"OnOpen","Run",1,0,"OnOpen",{slots}}}}}"#);
            ibcmd_form_body::form_handler_bindings(&layout, &[])
        };
        let new = bindings("0,1");
        for (slots, reason) in [
            ("2,1", "Override"),
            ("1,1", "After"),
            (r#"0,2,"Run",0"#, "duplicate"),
        ] {
            let old = bindings(slots);
            let warnings = handler_warnings("key", &old, &new);
            assert!(warnings.iter().any(|warning| {
                warning.contains("Form") && warning.contains("OnOpen") && warning.contains(reason)
            }));
            assert!(handler_warnings("key", &old, &old).is_empty());
            assert!(handler_warnings("key", &old, &BTreeMap::new()).is_empty());
        }
        let input = br#"<Form><ChildItems><InputField name="DateField"><Events>
          <Event name="OnChange">First</Event><Event name="OnChange">Last</Event>
          </Events></InputField></ChildItems></Form>"#;
        let actual = br#"<Form><ChildItems><InputField name="DateField"><Events>
          <Event name="OnChange">Last</Event></Events></InputField></ChildItems></Form>"#;
        let warnings = duplicate_warnings("key", input, actual)?;
        assert!(
            warnings
                .iter()
                .any(|warning| warning.contains("DateField") && warning.contains("OnChange"))
        );
        Ok(())
    }

    #[test]
    fn predefined_names_remain_owner_scoped_when_ids_collide() {
        let id = "11111111-1111-4111-8111-111111111111";
        let key = |owner| metadata_owner_value_reference_key(owner, id);
        let mut refs = BTreeMap::from([(key("Catalog.A"), "Catalog.A.First".to_string())]);
        assert_eq!(predefined_references(&refs)[id], "Catalog.A.First");
        refs.insert(key("Catalog.B"), "Catalog.B.Second".to_string());
        let names = predefined_references(&refs);
        assert!(!names.contains_key(id));
        assert_eq!(names[&key("Catalog.A")], "Catalog.A.First");
        assert_eq!(names[&key("Catalog.B")], "Catalog.B.Second");
    }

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
        let reference = requested.first().context("missing picture request")?;
        let missing = stored.item(reference).unwrap_err();
        assert!(
            missing
                .to_string()
                .contains("BaseForm/Items/Press/Picture.png")
        );
        stored.items.push((true, picture(2)));
        assert!(stored.item(reference).is_err());
        stored.items.remove(0);
        assert_eq!(stored.item(reference)?, &[2]);
        let mut candidate = Evidence::default();
        candidate.items.push((true, picture(1)));
        assert!(candidate.check_items(&requested, &stored).is_err());
        candidate.items.clear();
        candidate.items.push((false, picture(2)));
        assert!(candidate.check_items(&requested, &stored).is_err());
        candidate.items.push((true, picture(2)));
        candidate.check_items(&requested, &stored)?;

        let files = MemoryFiles::default();
        let form = Path::new("Ext/Form.xml");
        let picture = Path::new("Ext/Form/Items/Press/Picture.png");
        assert!(files.check_files(form, &requested, &candidate).is_err());
        files.accept(picture, &[1])?;
        assert!(files.check_files(form, &requested, &candidate).is_err());
        let files = MemoryFiles::default();
        files.accept(picture, &[2])?;
        files.check_files(form, &requested, &candidate)?;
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
        let original = br#"<Form><BaseForm><InputField id="17" name="Field"/></BaseForm></Form>"#;
        let plain = br#"<Form><InputField id="117" name="Field"/><BaseForm/></Form>"#;
        assert!(
            stored
                .check_diagnostics(&stored, original, plain)?
                .is_empty()
        );
        let other = br#"<Form><InputField id="17"><AvailableTypes/></InputField>
            <BaseForm><InputField id="17"/><InputField id="18"><AvailableTypes/></InputField>
            <Button id="17"><AvailableTypes/></Button></BaseForm></Form>"#;
        assert!(
            stored
                .check_diagnostics(&stored, original, other)?
                .is_empty()
        );
        let clean = Evidence::default();
        let warnings = clean.check_diagnostics(&stored, original, other)?;
        assert_eq!(warnings.len(), 1);
        for token in [
            "BaseForm",
            "reset",
            omitted.code,
            "InputField",
            "17",
            "AvailableTypes",
        ] {
            assert!(warnings[0].contains(token), "{warnings:?}");
        }
        let moved = br#"<Form><BaseForm><InputField id="117" name="Field"/></BaseForm></Form>"#;
        assert_eq!(clean.check_diagnostics(&stored, original, moved)?, warnings);
        assert!(
            clean
                .check_diagnostics(&stored, original, plain)?
                .is_empty()
        );
        let requested = br#"<Form><BaseForm><InputField id="17"><AvailableTypes/></InputField></BaseForm></Form>"#;
        let error = clean
            .check_diagnostics(&stored, original, requested)
            .unwrap_err();
        assert!(error.to_string().contains("BaseForm"));
        assert!(error.to_string().contains("AvailableTypes"));
        assert!(error.to_string().contains("17"));

        let mut rebuilt = Evidence::default();
        rebuilt.diagnostics.push(omitted);
        assert!(
            clean
                .check_diagnostics(&rebuilt, original, plain)?
                .is_empty()
        );
        let retained = br#"<Form><InputField id="17"/></Form>"#;
        assert!(
            clean.check_diagnostics(&rebuilt, original, retained)?[0].starts_with("Form: reset")
        );
        let error = rebuilt
            .check_diagnostics(&stored, original, plain)
            .unwrap_err();
        assert!(error.to_string().contains("available_types.opaque_omitted"));
        Ok(())
    }
}
