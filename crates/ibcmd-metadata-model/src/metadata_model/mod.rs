//! Base-free metadata descriptor compiler: a metadata object's XML becomes the
//! complete native text of its Config row without reading the target
//! database, so a configuration can be loaded into an empty infobase.
//!
//! Layout: `brace` (the row as a plain tree, one layout rule for every
//! descriptor), `xml` (a small DOM), `index` (names -> uuids for the whole
//! tree), shared encoders here, and one module per family of kinds.
//! `compile_descriptor` dispatches by the XML's kind; `audit` measures every
//! kind against the rows a platform stored.

pub mod audit;
pub mod brace;
pub mod command_references;
pub mod descriptor_patch;
pub mod export;
pub mod index;
pub(crate) mod ir_codec;
// The metadata XML element tree is `ibcmd-metadata-blob`'s, beside the
// packers that read the same XML.
pub use ibcmd_metadata_blob::xml;
pub use ibcmd_xml::names as xml_names;

// Shared encoders owned by the simple-objects track: type descriptions,
// typed values and the attribute body every "attribute-like" object shares.
pub mod attribute;
pub mod types;

// Kind families, one track each.
pub mod common;
#[doc(hidden)]
pub mod interface;
// Base-free body rows of track D: predefined data, flowcharts, aggregates.
pub mod bodies_aggregates;
pub mod bodies_flowchart;
pub mod bodies_predefined;
pub mod bodies_rows;
pub mod bodies_value_table;
#[doc(hidden)]
pub mod external_data_source;
#[doc(hidden)]
pub mod external_data_source_children;
mod external_data_source_children_compile;
pub mod objects;
pub mod projection;
pub mod registers;
pub mod root;
pub mod simple;
/// The platform's standard pictures, the `ibcmd-1c-vocab` crate's table,
/// under the path the crate's readers and writers name them by.
pub mod standard_pictures {
    #[doc(hidden)]
    pub use ibcmd_1c_vocab::{standard_picture_name, standard_picture_uuid};
}

#[cfg(test)]
mod descriptor_patch_tests;
#[cfg(test)]
mod record_layout_tests;
#[cfg(test)]
mod slot_evidence_tests;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail, ensure};

use self::brace::{Brace, serialize_row};
use self::index::ConfigIndex;
use self::xml::{Element, MetadataXml};
use ibcmd_metadata_blob::MetadataSourceContext;
use ibcmd_restructure::brace_list;

use ibcmd_format_schema::{
    ObjectKind, ProfileId, ResolvedSchema, SlotAccounting, md_object::MdHeaderRevision,
};
use ibcmd_ir::md_header::MdObjectHeader;
use ibcmd_schema::metadata_kind::{ENUM_KIND, REPORT_KIND};

/// The record and the shared header have independent revisions. An older
/// record can survive in a configuration saved with V4 headers.
#[derive(Clone, Copy)]
pub struct RecordLayout {
    kind: ObjectKind,
    profile: ProfileId,
    header: MdHeaderRevision,
}

impl RecordLayout {
    fn fresh(kind: &str, profile: ProfileId) -> Option<Self> {
        let kind = match kind {
            ENUM_KIND => ObjectKind::Enum,
            REPORT_KIND => ObjectKind::Report,
            _ => return None,
        };
        Some(Self {
            kind,
            profile,
            header: MdHeaderRevision::for_profile(profile),
        })
    }

    pub fn from_blob(kind: &str, blob: &[u8]) -> Result<Option<Self>> {
        let plain = ibcmd_restructure::configuration_service::inflate_complete_row(blob)?;
        Self::stored(kind, &brace::parse_row_strict(&plain)?)
    }

    /// Only the stored owner and the complete counted value collection can
    /// select a retained revision. Never infer it from the edited XML.
    pub fn stored(kind: &str, row: &Brace) -> Result<Option<Self>> {
        let Some([version, owner, count, collections @ ..]) = row.as_list() else {
            bail!("invalid {kind} descriptor envelope");
        };
        ensure!(
            version == &Brace::num(1) && count == &Brace::atom(collections.len()),
            "invalid {kind} descriptor version or collection count"
        );
        let fields = owner.as_list().context("invalid descriptor owner")?;
        let tag = fields.first().and_then(Brace::as_atom);
        let revisions = match kind {
            ENUM_KIND => ibcmd_format_schema::enum_object::OWNER_REVISIONS,
            REPORT_KIND => ibcmd_format_schema::report::OWNER_REVISIONS,
            _ => bail!("unsupported descriptor kind {kind}"),
        };
        let revision = revisions
            .iter()
            .find(|rev| tag == Some(rev.revision_tag) && fields.len() == rev.arity)
            .with_context(|| format!("unsupported {kind} owner revision or width"))?;
        let header = revision
            .slot(fields, SlotAccounting::WrappedHeader)
            .context("missing descriptor header")?;
        let Some([wrapper, header]) = header.as_list() else {
            bail!("invalid {kind} header wrapper");
        };
        ensure!(
            wrapper == &Brace::num(0),
            "unsupported {kind} header wrapper"
        );
        let header = MdObjectHeader::decode_with_revision(header)?.0;
        // A recognized historical row without a current writer follows
        // the ordinary XML rebuild. Unknown widths and headers still fail.
        if header < MdHeaderRevision::V3 {
            return Ok(None);
        }
        let Some(mut layout) = ProfileId::ALL
            .iter()
            .filter_map(|&profile| Self::fresh(kind, profile))
            .find(|layout| {
                let writer = &ResolvedSchema::resolve_cached(layout.kind, layout.profile).revision;
                writer.revision_tag == revision.revision_tag && writer.arity == revision.arity
            })
        else {
            return Ok(None);
        };
        layout.header = header;
        if layout.kind == ObjectKind::Enum {
            let values = ibcmd_restructure::descriptor::layout(kind)
                .context("missing enumeration layout")?
                .enumeration_value_profile(row)?;
            // With no retained value, V4 still identifies the 8.5.4 writer.
            // V3 alone cannot distinguish 8.3.27 from 8.5.1.
            layout.profile = match (values, layout.header) {
                (Some(profile), _) => profile,
                (None, MdHeaderRevision::V4) => ProfileId::V8_5_4,
                _ => return Ok(None),
            };
        }
        ensure!(
            layout.header >= MdHeaderRevision::for_profile(layout.profile),
            "inconsistent {kind} record and header"
        );
        Ok(Some(layout))
    }

    fn header_profile(self) -> ProfileId {
        if self.header == MdHeaderRevision::V4 {
            ProfileId::V8_5_4
        } else {
            self.profile
        }
    }

    pub fn compile(self, path: &Path, xml: &[u8], context: &DescriptorContext) -> Result<Vec<u8>> {
        self.compile_for_target(path, xml, context, None)
    }

    /// Keep the stored revision until a non-default field requires a newer
    /// one. A named platform takes precedence over the configuration mode.
    pub fn compile_for_target(
        self,
        path: &Path,
        xml: &[u8],
        context: &DescriptorContext,
        target: Option<ProfileId>,
    ) -> Result<Vec<u8>> {
        let limit = target.unwrap_or_else(|| match context.index.compatibility_version() {
            Some((8, 5, 4)) => ProfileId::V8_5_4,
            Some((8, 5, 1)) => ProfileId::V8_5_1,
            _ => self.profile,
        });
        compile_descriptor_with_layout(
            self.kind.xml_name(),
            path,
            xml,
            context,
            Layout::Record(self, limit),
        )
    }
}

/// A retained descriptor cannot represent a requested non-default field.
#[derive(Debug)]
pub struct RecordFieldError {
    target: ProfileId,
    field: ibcmd_format_schema::FieldId,
}

impl std::fmt::Display for RecordFieldError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "record for {:?} cannot store {}",
            self.target, self.field.0
        )
    }
}

impl std::error::Error for RecordFieldError {}

/// What a kind compiler may read besides its own XML.
pub struct DescriptorContext {
    pub root: PathBuf,
    /// Names -> uuids for the whole tree.
    pub index: ConfigIndex,
    /// The older, lazily filled source context the load writers use.
    pub source: MetadataSourceContext,
    /// XML dialect of the tree: `2.20` (8.3.27) or `2.21` (8.5).
    pub version: String,
}

/// Generated immutable descriptor inventory. Unlike an ordinary XML tree,
/// a missing source member must never trigger a host filesystem lookup.
struct ClosedDescriptorSource {
    root: PathBuf,
    files: std::collections::HashMap<PathBuf, std::sync::Arc<Vec<u8>>>,
    layout: ibcmd_platform::FormLayout,
}

impl std::fmt::Debug for ClosedDescriptorSource {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ClosedDescriptorSource")
            .field("root", &self.root)
            .field("file_count", &self.files.len())
            .field("layout", &self.layout)
            .finish()
    }
}
impl ibcmd_metadata_blob::OriginalSourceTree for ClosedDescriptorSource {
    fn canonical_root(&self) -> &Path {
        &self.root
    }
    fn read_original_path(&self, path: &Path) -> Result<std::sync::Arc<Vec<u8>>> {
        self.files.get(path).cloned().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "descriptor is not part of the closed source tree",
            )
            .into()
        })
    }
    fn require_unchanged(&self) -> Result<()> {
        Ok(())
    }
    fn bound_form_layout(&self) -> Option<ibcmd_platform::FormLayout> {
        Some(self.layout)
    }
}

#[cfg(test)]
#[test]
fn closed_descriptor_source_has_no_filesystem_fallback_or_path_aliases() {
    use ibcmd_metadata_blob::OriginalSourceTree;
    let root = PathBuf::from("virtual-descriptor-context");
    let member = root.join("Configuration.xml");
    let bytes = std::sync::Arc::new(b"captured descriptor".to_vec());
    let source = ClosedDescriptorSource {
        root: root.clone(),
        files: std::collections::HashMap::from([(member.clone(), bytes.clone())]),
        layout: ibcmd_platform::FormLayout::V8_3,
    };
    assert!(std::sync::Arc::ptr_eq(
        &source.read_original_path(&member).unwrap(),
        &bytes
    ));
    assert!(
        source
            .read_original_path(&root.join("missing.xml"))
            .is_err()
    );
    assert!(source.read_original_path(Path::new("Cargo.toml")).is_err());
    for invalid in [
        root.join("../outside.xml"),
        root.join("StyleItems/CON.xml"),
        root.join("StyleItems/ name.xml"),
    ] {
        let files = [(member.clone(), bytes.clone()), (invalid, bytes.clone())];
        let error = DescriptorContext::with_closed_files(
            &root,
            "2.20",
            &files,
            root::ConfigurationShape::V68,
        )
        .err()
        .expect("invalid path must be rejected before XML parsing");
        assert!(
            error
                .to_string()
                .contains("invalid closed descriptor relative path"),
            "{error:#}"
        );
    }
    for duplicate in [member.clone(), root.join("configuration.xml")] {
        let files = [(member.clone(), bytes.clone()), (duplicate, bytes.clone())];
        let error = DescriptorContext::with_closed_files(
            &root,
            "2.20",
            &files,
            root::ConfigurationShape::V68,
        )
        .err()
        .expect("aliased path must be rejected before XML parsing");
        assert!(
            error
                .to_string()
                .contains("duplicate or aliased closed descriptor path"),
            "{error:#}"
        );
    }
}

#[cfg(test)]
#[test]
fn closed_context_layout_does_not_depend_on_reused_virtual_path() {
    let root = PathBuf::from("virtual-layout-descriptor-context");
    let member = root.join("Configuration.xml");
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/file-infobase/empty-xml-8.5.1/Configuration.xml");
    let modern = std::fs::read_to_string(fixture).unwrap();
    let legacy = modern.replace("Version8_5_1", "Version8_3_27");
    assert_ne!(modern, legacy);
    let style=std::sync::Arc::new(std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/1c-fixtures/coverage/8.5.1.1529/combined/native/StyleItems/CovStyleColorLinen.xml")).unwrap());
    let style_path = root.join("StyleItems/CovStyleColorLinen.xml");
    let files = |configuration: String| {
        [
            (
                member.clone(),
                std::sync::Arc::new(configuration.into_bytes()),
            ),
            (style_path.clone(), style.clone()),
        ]
    };
    assert!(
        DescriptorContext::with_closed_files(
            &root,
            "2.20",
            &files(legacy.clone()),
            root::ConfigurationShape::V76
        )
        .is_err()
    );
    let modern_compat_legacy_layout = DescriptorContext::with_closed_files(
        &root,
        "2.21",
        &files(legacy.clone()),
        root::ConfigurationShape::V68,
    )
    .unwrap();
    let legacy_compat_modern_layout = DescriptorContext::with_closed_files(
        &root,
        "2.21",
        &files(legacy),
        root::ConfigurationShape::V76,
    )
    .unwrap();
    let modern = DescriptorContext::with_closed_files(
        &root,
        "2.21",
        &files(modern),
        root::ConfigurationShape::V76,
    )
    .unwrap();
    assert!(!common::stores_layout_8_5_1(&modern_compat_legacy_layout));
    assert!(common::stores_layout_8_5_1(&legacy_compat_modern_layout));
    assert_eq!(
        objects::parts::compatibility(&legacy_compat_modern_layout),
        objects::parts::Compat(8, 3, 27)
    );
    assert!(common::stores_layout_8_5_1(&modern));
    let old = compile_descriptor(
        "StyleItem",
        &style_path,
        &style,
        &modern_compat_legacy_layout,
    )
    .unwrap();
    let new = compile_descriptor("StyleItem", &style_path, &style, &modern).unwrap();
    assert_ne!(old, new);
    assert_eq!(
        new,
        compile_descriptor(
            "StyleItem",
            &style_path,
            &style,
            &legacy_compat_modern_layout
        )
        .unwrap()
    );
    assert!(!common::stores_layout_8_5_1(&modern_compat_legacy_layout));
}

impl DescriptorContext {
    /// Self-contained context with an empty index (for kinds such as
    /// `CommonModule` or sparse patches without a configuration tree).
    pub fn standalone(version: &str) -> Self {
        Self {
            root: PathBuf::from("."),
            index: ConfigIndex::default(),
            source: MetadataSourceContext::new(PathBuf::from(".")),
            version: version.to_string(),
        }
    }

    /// Build a context backed by an existing `MetadataSourceContext`, inheriting
    /// its source root and any extension external reference maps.
    pub fn from_source_context(source: &MetadataSourceContext, version: &str) -> Result<Self> {
        let root = source.source_root().to_path_buf();
        let mut index = if root.is_dir() {
            ConfigIndex::build(&root).context("failed to index the source tree")?
        } else {
            ConfigIndex::default()
        };
        index.external_types.extend(
            source
                .external_types()
                .iter()
                .map(|(key, value)| (key.clone(), value.clone())),
        );
        index.external_objects.extend(
            source
                .external_objects()
                .iter()
                .map(|(key, value)| (key.clone(), value.clone())),
        );
        Ok(Self {
            root,
            index,
            source: source.clone_without_descriptor_cache(),
            version: version.to_string(),
        })
    }

    pub fn new(root: &Path, version: &str) -> Result<Self> {
        Ok(Self {
            root: root.to_path_buf(),
            index: ConfigIndex::build(root).context("failed to index the source tree")?,
            source: MetadataSourceContext::new(root.to_path_buf()),
            version: version.to_string(),
        })
    }

    /// The same context from descriptor XMLs the caller already read (`(path,
    /// bytes)` for what `audit::descriptor_xmls(root)` lists): the index is
    /// built from them, and the source context's resolvers read them from
    /// memory instead of from disk.
    pub fn with_files(
        root: &Path,
        version: &str,
        files: &[(PathBuf, std::sync::Arc<Vec<u8>>)],
    ) -> Result<Self> {
        Self::from_inventory(root, version, files, None)
    }

    /// A full initial configuration has no retained objects to satisfy
    /// missing declarations. Patches and extensions use their separate index.
    pub fn with_initial_files(
        root: &Path,
        version: &str,
        files: &[(PathBuf, std::sync::Arc<Vec<u8>>)],
        configuration: &[u8],
    ) -> Result<Self> {
        let path = root.join("Configuration.xml");
        let mut snapshots = files.iter().filter(|(p, _)| *p == path);
        anyhow::ensure!(
            snapshots
                .next()
                .is_some_and(|(_, bytes)| bytes.as_slice() == configuration)
                && snapshots.next().is_none(),
            "initial descriptors require one matching Configuration.xml snapshot"
        );
        Self::from_inventory(root, version, files, Some(configuration))
    }

    fn from_inventory(
        root: &Path,
        version: &str,
        files: &[(PathBuf, std::sync::Arc<Vec<u8>>)],
        initial: Option<&[u8]>,
    ) -> Result<Self> {
        let preloaded = std::sync::Arc::new(
            files
                .iter()
                .cloned()
                .collect::<std::collections::HashMap<_, _>>(),
        );
        Ok(Self {
            root: root.to_path_buf(),
            index: ConfigIndex::build_from_files_with(root, files, false, initial)
                .context("failed to index the source tree")?,
            source: MetadataSourceContext::with_preloaded(root.to_path_buf(), preloaded),
            version: version.to_string(),
        })
    }

    /// Compile from a closed native graph with the actual stored root shape,
    /// not a process-global path cache or a compatibility guess.
    pub fn with_closed_files(
        root: &Path,
        version: &str,
        files: &[(PathBuf, std::sync::Arc<Vec<u8>>)],
        stored_shape: root::ConfigurationShape,
    ) -> Result<Self> {
        let stored_layout = if stored_shape == root::ConfigurationShape::V76 {
            ibcmd_platform::FormLayout::V8_5_1
        } else {
            ibcmd_platform::FormLayout::V8_3
        };
        anyhow::ensure!(
            stored_layout <= ibcmd_platform::of_xml_dialect(version).form_layout(),
            "stored descriptor layout is newer than the selected platform"
        );
        let mut preloaded = std::collections::HashMap::new();
        let mut names = std::collections::HashSet::new();
        preloaded.try_reserve(files.len())?;
        names.try_reserve(files.len())?;
        for (path, bytes) in files {
            let relative = path
                .strip_prefix(root)
                .context("descriptor outside closed root")?;
            let mut path_names = Vec::new();
            for part in relative.components() {
                let std::path::Component::Normal(name) = part else {
                    bail!("invalid closed descriptor relative path")
                };
                let name = name
                    .to_str()
                    .context("closed descriptor path is not Unicode")?;
                anyhow::ensure!(
                    ibcmd_1c_text::is_source_path_segment(name),
                    "invalid closed descriptor relative path"
                );
                path_names.push(name.to_lowercase());
            }
            anyhow::ensure!(
                !path_names.is_empty() && names.insert(path_names.join("/")),
                "duplicate or aliased closed descriptor path"
            );
            anyhow::ensure!(
                preloaded.insert(path.clone(), bytes.clone()).is_none(),
                "duplicate closed descriptor path"
            );
        }
        anyhow::ensure!(
            preloaded.contains_key(&root.join("Configuration.xml")),
            "closed descriptor source lacks its configuration"
        );
        Ok(Self {
            root: root.to_path_buf(),
            index: ConfigIndex::build_from_files_strict(root, files)
                .context("failed to index closed descriptor tree")?,
            source: MetadataSourceContext::with_original_source(std::sync::Arc::new(
                ClosedDescriptorSource {
                    root: root.to_path_buf(),
                    files: preloaded,
                    layout: stored_layout,
                },
            )),
            version: version.to_owned(),
        })
    }

    /// The tree is written in dialect `2.21` rather than `2.20`.
    pub fn is_xml_2_21(&self) -> bool {
        self.version != "2.20"
    }

    /// The platform the tree is written for, as the platform registry maps
    /// its dialect: `2.20` -> 8.3.27, `2.21` -> 8.5.1.
    pub fn platform(&self) -> ibcmd_platform::Platform {
        ibcmd_platform::of_xml_dialect(&self.version)
    }
}

/// One metadata object's XML, parsed.
pub struct ObjectXml<'a> {
    /// The object element (`<Catalog uuid=...>`).
    pub element: &'a Element,
    /// `Catalog`, `Form`, ...
    pub kind: &'a str,
    pub uuid: String,
    pub name: String,
    /// The XML file, for bodies next to it.
    pub path: &'a Path,
}

impl<'a> ObjectXml<'a> {
    pub fn properties(&self) -> Result<&'a Element> {
        self.element
            .child("Properties")
            .ok_or_else(|| anyhow!("{} {} has no <Properties>", self.kind, self.name))
    }
    /// A property element, erroring when absent.
    pub fn prop(&self, name: &str) -> Result<&'a Element> {
        self.properties()?
            .child(name)
            .ok_or_else(|| anyhow!("{} {} has no <{name}>", self.kind, self.name))
    }
    pub fn prop_text(&self, name: &str) -> Result<&'a str> {
        Ok(self.prop(name)?.text.as_str())
    }
    pub fn prop_bool(&self, name: &str) -> Result<bool> {
        parse_bool(self.prop_text(name)?)
    }
    pub fn child_objects(&self) -> Option<&'a Element> {
        self.element.child("ChildObjects")
    }
}

pub fn parse_bool(text: &str) -> Result<bool> {
    match text {
        "true" => Ok(true),
        "false" => Ok(false),
        other => bail!("expected true/false, got {other:?}"),
    }
}

/// `{N,"lang","text",...}`, `{0}` when empty: synonyms, tooltips, formats,
/// presentations.
pub fn localized(element: Option<&Element>) -> Brace {
    let pairs = element.map(Element::localized).unwrap_or_default();
    let mut items = vec![Brace::num(pairs.len() as i64)];
    for (lang, content) in pairs {
        items.push(Brace::str(lang));
        items.push(Brace::str(native_text(&content)));
    }
    Brace::List(items)
}

/// XML text -> the stored string: the XML carries a line break as a bare LF,
/// the row as CRLF (every multi-line string of the 4 932 BSP descriptor rows
/// is CRLF-only). Idempotent: some paths apply it twice. A CR LF the string
/// itself holds arrives already spelled `\r\r\n` (`MetadataXml::parse`).
pub fn native_text(text: &str) -> String {
    ibcmd_1c_text::crlf_line_breaks(text)
}

/// The block every metadata object and child object starts with:
/// `{3,{1,0,<uuid>},"Name",<synonym>,"Comment",0,0,<nil uuid>,0}`.
pub fn md_base(uuid: &str, properties: &Element) -> Brace {
    brace_list![
        Brace::num(3),
        brace_list![Brace::num(1), Brace::num(0), Brace::uuid(uuid)],
        Brace::str(properties.child_text("Name").unwrap_or_default()),
        localized(properties.child("Synonym")),
        Brace::str(native_text(
            properties.child_text("Comment").unwrap_or_default()
        )),
        Brace::num(0),
        Brace::num(0),
        Brace::nil_uuid(),
        Brace::num(0),
    ]
}

fn orphan_characteristics_admission_source(xml: &[u8]) -> Result<(Vec<Element>, bool)> {
    use ibcmd_metadata_blob::xml::ElementTextEvent;
    use ibcmd_schema::characteristics as schema;
    struct Frame {
        characteristics: bool,
        filter_value: bool,
        identity_scope: bool,
        probe: Option<schema::OrphanMarkerProbe>,
    }
    let mut frames: Vec<Frame> = Vec::new();
    let mut observed_marker = false;
    let roots =
        ibcmd_metadata_blob::xml::parse_element_forest_raw_line_breaks_with_events(xml, |event| {
            match event {
                ElementTextEvent::Start(name) => {
                    let characteristics =
                        frames.last().is_some_and(|parent| parent.characteristics)
                            || name == schema::PROPERTY;
                    // A new candidate container cannot hide behind a disguised
                    // filter wrapper; a real filter union does not name fields.
                    let filter_value = name != schema::PROPERTY
                        && (frames.last().is_some_and(|parent| parent.filter_value)
                            || name == schema::FILTER_VALUE);
                    let identity_scope = frames.last().is_some_and(|parent| parent.identity_scope)
                        || (characteristics && !filter_value && schema::is_identity_field(name));
                    frames.push(Frame {
                        characteristics,
                        filter_value,
                        identity_scope,
                        probe: identity_scope.then(schema::OrphanMarkerProbe::default),
                    });
                }
                ElementTextEvent::Text(text) => {
                    if !observed_marker {
                        for frame in frames.iter_mut().rev() {
                            if let Some(probe) = frame.probe.as_mut() {
                                probe.observe(text);
                                if probe.is_marker() {
                                    observed_marker = true;
                                    break;
                                }
                            }
                        }
                    }
                }
                ElementTextEvent::End => {
                    frames.pop();
                }
            }
        })?;
    observed_marker |= frames
        .iter()
        .filter_map(|frame| frame.probe.as_ref())
        .any(schema::OrphanMarkerProbe::is_marker);
    Ok((roots, observed_marker))
}

/// Admits only the newly supported detached-marker profile through the strict
/// codec. Older profiles retain their existing admission contract.
pub fn validate_orphan_characteristics_source(
    kind: &str,
    xml: &[u8],
    context: &DescriptorContext,
) -> Result<()> {
    use ibcmd_schema::characteristics as schema;
    let (roots, observed_marker) = orphan_characteristics_admission_source(xml)?;
    if !observed_marker {
        return Ok(());
    }
    let resolver = ContextResolver(context);
    let unbound = |id: &str| ibcmd_ir::typed_value::explicit_unbound_uuid(id, &resolver);
    let marker: fn(&str) -> Option<i32> = ibcmd_ir::typed_value::detached_characteristic_marker;
    ibcmd_xml::metadata::validate_characteristics_document_with_sources(
        &ibcmd_xml::XmlReader::from_slice(xml)?,
        kind,
        &|source| unbound(source).then_some(marker),
    )?;
    // Only after validating the entire envelope (including duplicate blocks)
    // can the compact tree safely select the one block the compiler will read.
    let [root] = roots.as_slice() else {
        bail!("expected one Characteristics owner");
    };
    let block = root
        .path(&[kind, "Properties", schema::PROPERTY])
        .context("missing validated Characteristics")?;
    for group in block.children.iter().flat_map(|item| &item.children) {
        let from = group
            .attr(schema::SOURCE_ATTRIBUTE)
            .context("missing Characteristic source")?;
        if from != from.trim() {
            bail!("Characteristic source is not canonical");
        }
        let detached = unbound(from);
        for field in &group.children {
            if !schema::is_identity_field(&field.name) {
                continue;
            }
            if field.text != field.text.trim() {
                bail!("Characteristic field identity is not canonical");
            }
            if let Some(raw) = schema::detached_uuid(&field.text) {
                let uuid = ibcmd_core::identity::ObjectUuid::parse(raw)?.to_string();
                if uuid == brace::NIL_UUID || (!detached && !unbound(&uuid)) {
                    bail!("detached characteristic UUID is nil or already has a metadata identity");
                }
            }
        }
    }
    Ok(())
}

/// Maps a Designer XML dialect string to its platform profile.
pub(crate) fn profile_for_version(version: &str) -> Result<ibcmd_format_schema::ProfileId> {
    ibcmd_format_schema::ProfileId::from_xml_version(version)
        .ok_or_else(|| anyhow!("unsupported metadata XML version {version:?}"))
}

/// Resolver over the compile-time metadata index.
pub struct ContextResolver<'a>(pub &'a DescriptorContext);

impl ibcmd_ir::RefResolver for ContextResolver<'_> {
    fn palette_index(&self, name: &str) -> Option<u8> {
        ibcmd_1c_vocab::palette::index_of(name)
    }

    fn uuid_of(&self, full_name: &str) -> Option<&str> {
        self.0.index.uuid_of(full_name)
    }

    fn name_of(&self, uuid: &str) -> Option<&str> {
        self.0
            .index
            .objects_by_uuid
            .get(&uuid.to_ascii_lowercase())
            .map(String::as_str)
    }

    fn configuration_contains_uuid(&self, uuid: &str) -> Option<bool> {
        let index = &self.0.index;
        Some(
            self.name_of(uuid).is_some()
                || index
                    .children
                    .values()
                    .chain(index.external_objects.values())
                    .chain(index.configuration_uuid.iter())
                    .any(|known| known.eq_ignore_ascii_case(uuid)),
        )
    }

    fn type_id_of(&self, full_name: &str) -> Option<&str> {
        self.0.index.generated_type_id(full_name)
    }

    fn predefined_item_id(&self, kind: &str, name: &str, item: &str) -> Result<Option<String>> {
        types::predefined_item_id(kind, name, item, self.0).map(Some)
    }

    fn external_constant_pattern(&self, extended_object_uuid: &str) -> Option<Brace> {
        self.0
            .index
            .external_constant_patterns
            .get(&extended_object_uuid.to_ascii_lowercase())
            .cloned()
    }
}

/// Resolver over the export-time name index.
pub(crate) struct ExportResolver<'a>(pub(crate) &'a export::NameIndex);

impl ibcmd_ir::RefResolver for ExportResolver<'_> {
    fn palette_name(&self, index: u8) -> Option<String> {
        ibcmd_1c_vocab::spellings::palette(index)
    }

    fn uuid_of(&self, _full_name: &str) -> Option<&str> {
        None
    }

    fn name_of(&self, uuid: &str) -> Option<&str> {
        self.0.name(uuid)
    }

    fn design_time_value_name(&self, owner: &str, uuid: &str) -> Option<&str> {
        self.0.design_time_value_name(owner, uuid)
    }

    fn type_name_of(&self, type_id: &str) -> Option<&str> {
        self.0.type_name(type_id)
    }

    fn type_qname_of(&self, type_id: &str) -> Option<&str> {
        self.0.type_override(type_id)
    }
    fn allow_raw_unresolved_refs(&self) -> bool {
        true
    }

    fn allow_raw_unresolved_db_refs(&self) -> bool {
        self.0.raw_unresolved_refs()
    }

    fn absent_object(&self, uuid: &str) -> Option<bool> {
        self.0.absent_object(uuid)
    }

    fn absent_type(&self, type_id: &str) -> bool {
        self.0.absent_type(type_id)
    }

    fn absent_value(&self, owner: &str, _value: &str) -> bool {
        self.0.absent_value(owner)
    }

    fn value_diagnostic(&self, owner: &str) -> String {
        self.0.value_diagnostic(owner)
    }

    fn name_pass_diagnostic(&self) -> String {
        self.0.name_pass_diagnostic()
    }

    fn inherits_tabular_line_length(&self, ts_uuid: &str) -> bool {
        self.0.inherits_tabular_line_length(ts_uuid)
    }

    fn predefined_item_name(&self, uuid: &str) -> Option<&str> {
        self.0.predefined(uuid)
    }

    fn predefined_item_in(&self, owner: &str, uuid: &str) -> Option<&str> {
        self.0.predefined_in(owner, uuid)
    }

    fn base_design_time_owner(&self, type_id: &str) -> Option<&str> {
        self.0.base_design_time_owner(type_id)
    }

    fn resolve_base_enum_value(
        &self,
        type_id: &str,
        owner: &str,
        value_uuid: &str,
    ) -> Result<Option<String>> {
        self.0.resolve_base_enum_value(type_id, owner, value_uuid)
    }

    fn type_excludes_string(&self, pattern: &Brace) -> Option<bool> {
        types::export::pattern_excludes_string(pattern, self.0)
    }
}

/// Converts a compact `Element` into an `ibcmd-ir` `XmlNode`.
pub(crate) fn xml_node_from_element(element: &Element) -> ibcmd_ir::xml_codec::XmlNode {
    ibcmd_ir::xml_codec::XmlNode {
        local: element.name.clone(),
        prefix: element.prefix.clone(),
        attrs: element.attrs.clone(),
        // `MetadataXml::parse` encodes XML `\r\n` as `\r\r\n` for idempotent
        // legacy `native_text`; restore canonical XML text for IR codecs.
        text: element.text.replace("\r\r\n", "\r\n"),
        children: element.children.iter().map(xml_node_from_element).collect(),
        namespaces: element.namespaces.clone(),
        type_name_namespace: element.type_name_namespace.clone(),
    }
}

/// Decodes one already parsed metadata element directly into IR, without
/// serializing it back to XML. The element local name is normalized to the
/// target schema's root name (for example an owned `<Command>` decoded with
/// the shared command schema).
pub fn decode_metadata_element(
    element: &Element,
    kind: ibcmd_format_schema::ObjectKind,
    context: &DescriptorContext,
) -> Result<ibcmd_ir::IrObject> {
    let profile = profile_for_version(&context.version)?;
    decode_metadata_element_with_profile(element, kind, profile, context)
}

pub(crate) fn decode_metadata_element_with_profile(
    element: &Element,
    kind: ibcmd_format_schema::ObjectKind,
    profile: ibcmd_format_schema::ProfileId,
    context: &DescriptorContext,
) -> Result<ibcmd_ir::IrObject> {
    let resolver = ContextResolver(context);
    let mut node = xml_node_from_element(element);
    if node.local != kind.xml_name() {
        node.local = kind.xml_name().to_owned();
    }
    let root = ibcmd_ir::xml_codec::XmlNode {
        local: "MetaDataObject".to_owned(),
        attrs: vec![("version".to_owned(), context.version.clone())],
        text: String::new(),
        children: vec![node],
        ..Default::default()
    };
    ibcmd_ir::xml_codec::decode_metadata_xml_node(&root, kind, profile, true, &resolver)
}

/// Decodes an already parsed `Command` / `CommonCommand` element directly
/// into IR, without serializing it back to an XML string.
pub(crate) fn decode_common_command_element(
    element: &Element,
    context: &DescriptorContext,
) -> Result<ibcmd_ir::IrObject> {
    ir_codec::decode_element(ir_codec::IrCodec::CommonCommand, element, context)
}

/// Decodes an already parsed `CommonModule` element directly into IR.
pub(crate) fn decode_common_module_element(
    element: &Element,
    version: &str,
    profile: ibcmd_format_schema::ProfileId,
) -> Result<ibcmd_ir::IrObject> {
    let root = ibcmd_ir::xml_codec::XmlNode {
        local: "MetaDataObject".to_owned(),
        attrs: vec![("version".to_owned(), version.to_owned())],
        text: String::new(),
        children: vec![xml_node_from_element(element)],
        ..Default::default()
    };
    ibcmd_ir::xml_codec::decode_metadata_xml_node(
        &root,
        ibcmd_format_schema::ObjectKind::CommonModule,
        profile,
        true,
        &ibcmd_ir::ir::MapResolver::default(),
    )
}

/// Encodes a `CommonModule` IR object into its native descriptor row.
pub(crate) fn encode_common_module_row_from_ir(
    object: &ibcmd_ir::IrObject,
    profile: ibcmd_format_schema::ProfileId,
) -> Result<Brace> {
    let mut row = ir_codec::encode_row_ir(
        ir_codec::IrCodec::CommonModule,
        object,
        profile,
        &ibcmd_ir::ir::MapResolver::default(),
    )?;
    common::crlf_strings(&mut row);
    Ok(row)
}

/// Compiles one metadata XML into the inflated text of its Config row
/// (BOM included).
pub fn compile_descriptor(
    kind: &str,
    xml_path: &Path,
    xml: &[u8],
    context: &DescriptorContext,
) -> Result<Vec<u8>> {
    compile_descriptor_with_layout(kind, xml_path, xml, context, Layout::Normal)
}

/// Compile a new main configuration for an empty base or CF bootstrap.
/// The context carries the target writer dialect, even for an older XML tree.
pub fn compile_fresh_descriptor(
    kind: &str,
    xml_path: &Path,
    xml: &[u8],
    context: &DescriptorContext,
) -> Result<Vec<u8>> {
    compile_target_descriptor(
        kind,
        xml_path,
        xml,
        context,
        profile_for_version(&context.version)?,
    )
}

/// Select the measured record independently of the XML input dialect.
pub fn compile_target_descriptor(
    kind: &str,
    xml_path: &Path,
    xml: &[u8],
    context: &DescriptorContext,
    target: ProfileId,
) -> Result<Vec<u8>> {
    use ibcmd_format_schema::ProfileId::{V8_3_27, V8_5_1, V8_5_4};
    use ibcmd_schema::metadata_kind::CONFIGURATION_KIND;
    use ibcmd_schema::metadata_record_upgrades::ConfigurationRecordLayout as Mode;

    let mode = context.index.compatibility_mode.as_deref();
    let elevated = mode == Some(Mode::ELEVATED_CONFIGURATION_MODE);
    if kind == CONFIGURATION_KIND
        && elevated
        && target != V8_3_27
        && target.xml_version() == context.version
    {
        return compile_descriptor_with_layout(kind, xml_path, xml, context, Layout::Writer);
    }
    let Some(layout) = RecordLayout::fresh(kind, target) else {
        return compile_descriptor(kind, xml_path, xml, context);
    };
    // Both 8.5 writers used the same records for every measured main mode.
    let compatibility = context.index.compatibility_version();
    // Earlier modes never select an 8.5 record in the ordinary writer.
    if let Some((major, minor, patch)) = compatibility
        && (major, minor, patch) >= (8, 5, 1)
        && [major, minor, patch] > ibcmd_platform::of_xml_dialect(target.xml_version()).release()
    {
        bail!("configuration mode {mode:?} is newer than the target {target:?}");
    }
    let measured = elevated
        || match (target, compatibility) {
            (V8_5_1 | V8_5_4, Some((8, 5, 1))) | (V8_5_4, Some((8, 5, 4))) => true,
            (V8_5_1 | V8_5_4, _) => mode == Some(Mode::DISABLED_CONFIGURATION_MODE),
            _ => false,
        };
    if measured {
        return compile_descriptor_with_layout(kind, xml_path, xml, context, Layout::Fresh(layout));
    }
    compile_descriptor(kind, xml_path, xml, context)
}

/// Compiles a descriptor for an import over an existing main configuration.
/// In the 2.20 patch route, the writer uses its own Catalog and Document
/// record layout even when the configuration runs in an older mode.
pub fn compile_patch_descriptor(
    kind: &str,
    xml_path: &Path,
    xml: &[u8],
    context: &DescriptorContext,
) -> Result<Vec<u8>> {
    const PATCH_DESCRIPTOR_FAMILIES: &[&str] = &["Catalog", "Document"];
    let writer_layout = !context.is_xml_2_21() && PATCH_DESCRIPTOR_FAMILIES.contains(&kind);
    compile_descriptor_with_layout(
        kind,
        xml_path,
        xml,
        context,
        if writer_layout {
            Layout::Writer
        } else {
            Layout::Normal
        },
    )
}

/// Recompile an existing main-configuration row for XML import. New objects
/// and standalone conversions keep the original localized entries.
pub fn compile_changed_descriptor(
    kind: &str,
    xml_path: &Path,
    xml: &[u8],
    context: &DescriptorContext,
) -> Result<Vec<u8>> {
    use ibcmd_schema::metadata_kind::{CHART_OF_ACCOUNTS_KIND, CHART_OF_CALCULATION_TYPES_KIND};
    if matches!(
        kind,
        CHART_OF_ACCOUNTS_KIND | CHART_OF_CALCULATION_TYPES_KIND
    ) {
        compile_descriptor_with_layout(kind, xml_path, xml, context, Layout::ImportChart)
    } else {
        compile_patch_descriptor(kind, xml_path, xml, context)
    }
}

/// Reconstruct exactly the stored Report revision, including all references
/// and owned collections. The closed graph can contain an older writer's row.
pub fn matches_report_writer_layout(
    stored: &Brace,
    xml_path: &Path,
    xml: &[u8],
    context: &DescriptorContext,
) -> Result<bool> {
    let layout = RecordLayout::stored(REPORT_KIND, stored)?.context("missing Report revision")?;
    if layout.header_profile() > profile_for_version(&context.version)? {
        return Ok(false);
    }
    let encoded = layout.compile(xml_path, xml, context)?;
    Ok(&brace::parse_row_strict(&encoded)? == stored)
}

enum Layout {
    Normal,
    Fresh(RecordLayout),
    Record(RecordLayout, ProfileId),
    Writer,
    ImportChart,
    InitialExternalSource { dimension_ids: Option<[String; 2]> },
}

/// Only a new configuration can allocate the unexposed member/parent identities.
/// Retained tables use the identifiers in their own held descriptors.
pub fn compile_initial_external_source(
    kind: &str,
    xml_path: &Path,
    xml: &[u8],
    context: &DescriptorContext,
    dimension_ids: Option<[String; 2]>,
) -> Result<Vec<u8>> {
    use ibcmd_schema::external_data_source_children as child;
    if (kind != ibcmd_schema::external_data_source::KIND && !child::is_child_kind(kind))
        || (kind == child::DIMENSION_TABLE_KIND) != dimension_ids.is_some()
    {
        bail!("invalid initial external-source descriptor kind or hidden identities");
    }
    compile_descriptor_with_layout(
        kind,
        xml_path,
        xml,
        context,
        Layout::InitialExternalSource { dimension_ids },
    )
}

fn compile_descriptor_with_layout(
    kind: &str,
    xml_path: &Path,
    xml: &[u8],
    context: &DescriptorContext,
    layout: Layout,
) -> Result<Vec<u8>> {
    validate_orphan_characteristics_source(kind, xml, context)?;
    if let Some(codec) = ir_codec::for_kind(kind) {
        let tree = ir_codec::compile_row_from_xml(codec, xml, context, &layout)?;
        let version = match layout {
            Layout::Fresh(record) | Layout::Record(record, _) => {
                record.header_profile().xml_version()
            }
            _ => &context.version,
        };
        return Ok(serialize_row(&descriptor_for_dialect(tree, version)));
    }
    let configuration_document = if kind == "Configuration" {
        let document = ibcmd_xml::XmlReader::from_slice(xml)?;
        ibcmd_xml::metadata::parse_configuration_mobile_functionalities(&document)?;
        Some(document)
    } else {
        None
    };
    let external_data_source = if kind == "ExternalDataSource" {
        Some(if matches!(&layout, Layout::InitialExternalSource { .. }) {
            external_data_source::validate_initial_graph(xml, &context.version)?
        } else {
            external_data_source::validate_source(xml, &context.version)?
        })
    } else {
        None
    };
    let mut doc = MetadataXml::parse(xml)?;
    // Family compilers receive the object, so retain namespace declarations
    // inherited from MetaDataObject for QName-valued properties.
    let inherited = doc.root.namespaces.clone();
    if let Some(element) = doc.root.children.first_mut() {
        for (prefix, uri) in inherited {
            if !element.namespaces.iter().any(|(p, _)| p == &prefix) {
                element.namespaces.push((prefix, uri));
            }
        }
    }
    let element = doc.object()?;
    let object = ObjectXml {
        element,
        kind,
        uuid: element
            .attr("uuid")
            .unwrap_or_default()
            .to_ascii_lowercase(),
        name: element
            .path(&["Properties", "Name"])
            .map(|name| name.text.clone())
            .unwrap_or_default(),
        path: xml_path,
    };
    let is_configuration = configuration_document.is_some();
    let configuration_shape = if is_configuration {
        Some(root::configuration_shape(&object, context)?)
    } else {
        None
    };
    if is_configuration {
        // The declaration is a separate coordinate from the storage context.
        if let Some(properties) = object.element.child("Properties") {
            root::validate_interface_edition(
                properties,
                doc.root.attr("version").unwrap_or_default(),
                configuration_shape.expect("configuration shape"),
            )?;
        }
    }
    if let Some(document) = configuration_document.as_ref() {
        let older_layout =
            configuration_shape.expect("configuration shape") != root::ConfigurationShape::V76;
        ibcmd_xml::metadata::validate_configuration_v85_projection(
            document,
            &context.version,
            older_layout,
        )?;
    }
    let tree = if let Some(canonical) = external_data_source.as_ref() {
        if matches!(&layout, Layout::InitialExternalSource { .. }) {
            use ibcmd_schema::external_data_source_children as child;
            external_data_source_children_compile::verify_members(
                &object,
                context,
                &[child::TABLE_KIND, child::CUBE_KIND],
            )?;
        }
        external_data_source::compile_admitted(&object, canonical, context)?
    } else if is_configuration && matches!(layout, Layout::Writer) {
        root::configuration(&object, context, true)?
    } else if let Layout::InitialExternalSource { dimension_ids } = layout {
        use external_data_source_children_compile as inverse;
        use ibcmd_schema::external_data_source_children as child;
        let export = export::ExportContext {
            names: export::NameIndex::from_bindings(&context.index),
            version: context.version.clone(),
            compat: objects::parts::compatibility(context),
        };
        match kind {
            child::TABLE_KIND => inverse::compile_table(&object, xml, context, &export)?,
            child::CUBE_KIND => {
                inverse::verify_members(&object, context, &[child::DIMENSION_TABLE_KIND])?;
                inverse::compile_cube(&object, xml, context, &export)?
            }
            child::DIMENSION_TABLE_KIND => inverse::compile_dimension_table(
                &object,
                xml,
                context,
                &export,
                dimension_ids.context("missing initial DimensionTable identities")?,
            )?,
            _ => bail!("unsupported initial external-source child"),
        }
    } else {
        compile_object(&object, context)?
    };
    Ok(serialize_row(&descriptor_for_dialect(
        tree,
        &context.version,
    )))
}

mod layout_8_5_4 {
    //! Descriptor revisions measured on native 8.5.4.2072.
    //! Only rewrite typed metadata records, never arbitrary numeric tuples.
    use super::Brace;
    use ibcmd_format_schema::md_object::MdHeaderRevision;
    use ibcmd_ir::md_header::MdObjectHeader;
    use ibcmd_schema::metadata_record_upgrades::file_854 as layout;

    fn upgrade_v3_header(node: &mut Brace) -> bool {
        if node
            .as_list()
            .and_then(|fields| fields.first())
            .and_then(Brace::as_atom)
            != Some(MdHeaderRevision::V3.tag())
        {
            return false;
        }
        let Ok(header) = MdObjectHeader::decode(node) else {
            return false;
        };
        let Ok(upgraded) = header.encode_to(MdHeaderRevision::V4) else {
            return false;
        };
        *node = upgraded;
        true
    }

    pub(super) fn upgrade_descriptor(node: &mut Brace) {
        if upgrade_v3_header(node) {
            return;
        }
        let Brace::List(fields) = node else { return };
        let count = fields.len();
        if let [revision, Brace::List(record), ..] = fields.as_mut_slice()
            && record.first().and_then(Brace::as_atom) == Some(MdHeaderRevision::V3.tag())
            && MdObjectHeader::decode(&Brace::List(record.clone())).is_ok()
        {
            for (members, old, new) in [layout::FORM, layout::TEMPLATE] {
                if count == members && *revision == Brace::num(old) {
                    *revision = Brace::num(new);
                    fields.push(Brace::num(layout::WRAPPER_SUFFIX));
                    break;
                }
            }
        }
        for child in fields {
            upgrade_descriptor(child);
        }
    }
}

/// Rebuild the descriptor in the target writer layout before comparing all fields.
pub fn descriptor_for_dialect(mut tree: Brace, version: &str) -> Brace {
    if version == ibcmd_platform::XmlFormat::V2_22.as_str() {
        layout_8_5_4::upgrade_descriptor(&mut tree);
    }
    tree
}

/// Dispatches one object to its family.
pub fn compile_object(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<Brace> {
    use ibcmd_format_schema::metadata_kind::{MetadataDecoderGroup as G, decoder_group_for_kind};
    if let Some(codec) = ir_codec::for_kind(object.kind) {
        return ir_codec::compile_row_from_object(codec, object, context);
    }
    match decoder_group_for_kind(object.kind) {
        Some(G::Simple) => simple::compile(object, context),
        Some(G::Objects) => objects::compile(object, context),
        Some(G::Registers) => registers::compile(object, context),
        Some(G::Common | G::CommonForms) => common::compile(object, context),
        Some(G::Configuration) => root::compile(object, context),
        Some(G::ExternalDataSourceChild) | None => bail!("unknown metadata kind {}", object.kind),
    }
}

/// The error a family returns for a kind it does not compile yet.
pub fn not_yet(object: &ObjectXml<'_>) -> anyhow::Error {
    anyhow!("no base-free compiler for {} yet", object.kind)
}

/// An omitted scalar on an adopted object inherits the base object's value.
pub(crate) fn absent_on_adopted(properties: &Element, name: &str) -> bool {
    properties.child(name).is_none()
        && properties.child_text("ObjectBelonging").map(str::trim) == Some("Adopted")
}

#[cfg(test)]
mod adopted_default_tests {
    use super::*;

    #[test]
    fn padded_adoption_defaults_only_omitted_properties() -> Result<()> {
        let xml = xml::MetadataXml::parse(br#"<MetaDataObject><Catalog><Properties><ObjectBelonging>  Adopted
</ObjectBelonging><UseStandardCommands>false</UseStandardCommands></Properties></Catalog></MetaDataObject>"#)?;
        let properties = xml.object()?.child("Properties").unwrap();
        assert!(absent_on_adopted(properties, "CodeLength"));
        assert!(!absent_on_adopted(properties, "UseStandardCommands"));
        Ok(())
    }
}

#[cfg(test)]
mod orphan_admission_tests {
    use super::orphan_characteristics_admission_source;

    #[test]
    fn identity_detection_observes_ordered_descendants_but_excludes_filter_union() {
        for value in [
            "-2<Unknown>tail</Unknown>",
            "<Unknown>-2</Unknown><Extra>tail</Extra>",
            "<Unknown>-2</Unknown>",
            "-<Unknown>2</Unknown>",
            "<Unknown>-</Unknown>2",
            "<Unknown>-</Unknown><Unknown>2</Unknown>",
            "-<![CDATA[2]]>",
            "&#45;2",
        ] {
            let xml = format!(
                "<Owner><Characteristics><KeyField>{value}</KeyField></Characteristics></Owner>"
            );
            assert!(
                orphan_characteristics_admission_source(xml.as_bytes())
                    .unwrap()
                    .1,
                "{value}"
            );
        }
        for value in ["-2", "<![CDATA[-2]]>", "<KeyField>-2</KeyField>"] {
            let xml = format!(
                "<Owner><Characteristics><TypesFilterValue>{value}</TypesFilterValue></Characteristics></Owner>"
            );
            assert!(
                !orphan_characteristics_admission_source(xml.as_bytes())
                    .unwrap()
                    .1,
                "{value}"
            );
        }
        for value in [
            "0:11111111-2111-4111-8111-111111111111",
            "0:11111111<![CDATA[-2]]>111-4111-8111-111111111111",
        ] {
            let xml = format!(
                "<Owner><Characteristics><KeyField>{value}</KeyField></Characteristics></Owner>"
            );
            assert!(
                !orphan_characteristics_admission_source(xml.as_bytes())
                    .unwrap()
                    .1,
                "{value}"
            );
        }
        let disguised = b"<Owner><TypesFilterValue><Characteristics><KeyField>-2</KeyField></Characteristics></TypesFilterValue></Owner>";
        assert!(
            orphan_characteristics_admission_source(disguised)
                .unwrap()
                .1
        );
        let unfinished = b"<Closed/><Owner><Characteristics><KeyField><Unknown>-</Unknown>2";
        assert!(
            orphan_characteristics_admission_source(unfinished)
                .unwrap()
                .1
        );
    }
}
