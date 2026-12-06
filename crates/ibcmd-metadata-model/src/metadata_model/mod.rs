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
pub mod export;
pub mod index;
// The metadata XML element tree is `ibcmd-metadata-blob`'s, beside the
// packers that read the same XML.
pub use ibcmd_metadata_blob::xml;
pub use ibcmd_schema::metadata_kind;
pub use ibcmd_xml::names as xml_names;

// Shared encoders owned by the simple-objects track: type descriptions,
// typed values and the attribute body every "attribute-like" object shares.
pub mod attribute;
pub mod types;

// Kind families, one track each.
pub mod common;
#[doc(hidden)]
pub mod interface;
pub mod websocket_client;
// Base-free body rows of track D: predefined data, flowcharts, aggregates.
pub mod bodies_aggregates;
pub mod bodies_flowchart;
pub mod bodies_predefined;
pub mod bodies_rows;
pub mod bodies_value_table;
pub mod extension_create;
#[doc(hidden)]
pub mod external_data_source;
#[doc(hidden)]
pub mod external_data_source_children;
mod external_data_source_children_compile;
pub mod objects;
pub mod registers;
pub mod root;
pub mod simple;
pub mod specialized_owned_form_references;
/// The platform's standard pictures, the `ibcmd-1c-vocab` crate's table,
/// under the path the crate's readers and writers name them by.
pub mod standard_pictures {
    #[doc(hidden)]
    pub use ibcmd_1c_vocab::{standard_picture_name, standard_picture_uuid};
}

#[cfg(test)]
mod slot_evidence_tests;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};

use self::brace::{Brace, serialize_row};
use self::index::ConfigIndex;
use self::xml::{Element, MetadataXml};
use ibcmd_metadata_blob::MetadataSourceContext;
use ibcmd_restructure::brace_list;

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

/// An immutable generated descriptor tree. Unlike the ordinary preloaded
/// reader it never consults the host filesystem for a missing member.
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
fn closed_descriptor_source_has_no_filesystem_fallback() {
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
    let invalid = [(root.join("../outside.xml"), bytes.clone())];
    assert!(
        DescriptorContext::with_closed_files(
            &root,
            "2.20",
            &invalid,
            root::ConfigurationShape::V68
        )
        .is_err()
    );
    let duplicate = [(member.clone(), bytes.clone()), (member, bytes)];
    assert!(
        DescriptorContext::with_closed_files(
            &root,
            "2.20",
            &duplicate,
            root::ConfigurationShape::V68
        )
        .is_err()
    );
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
    let style = std::sync::Arc::new(std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/1c-fixtures/coverage/8.5.1.1529/combined/native/StyleItems/CovStyleColorLinen.xml")).unwrap());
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
    let same_compat_modern = DescriptorContext::with_closed_files(
        &root,
        "2.21",
        &files(legacy.clone()),
        root::ConfigurationShape::V76,
    )
    .unwrap();
    let legacy = DescriptorContext::with_closed_files(
        &root,
        "2.21",
        &files(legacy),
        root::ConfigurationShape::V68,
    )
    .unwrap();
    let modern = DescriptorContext::with_closed_files(
        &root,
        "2.21",
        &files(modern),
        root::ConfigurationShape::V76,
    )
    .unwrap();
    assert!(!common::stores_layout_8_5_1(&legacy));
    assert!(common::stores_layout_8_5_1(&modern));
    assert!(common::stores_layout_8_5_1(&same_compat_modern));
    use objects::parts::{Compat, compatibility};
    assert_eq!(compatibility(&legacy), Compat(8, 3, 27));
    assert_eq!(compatibility(&modern), Compat(8, 5, 1));
    assert_eq!(compatibility(&same_compat_modern), Compat(8, 3, 27));
    let old = compile_descriptor("StyleItem", &style_path, &style, &legacy).unwrap();
    let new = compile_descriptor("StyleItem", &style_path, &style, &modern).unwrap();
    assert_ne!(old, new);
    assert_eq!(
        new,
        compile_descriptor("StyleItem", &style_path, &style, &same_compat_modern).unwrap()
    );
    assert!(!common::stores_layout_8_5_1(&legacy));
}

impl DescriptorContext {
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
        let preloaded = std::sync::Arc::new(
            files
                .iter()
                .cloned()
                .collect::<std::collections::HashMap<_, _>>(),
        );
        Ok(Self {
            root: root.to_path_buf(),
            index: ConfigIndex::build_from_files(root, files)
                .context("failed to index the source tree")?,
            source: MetadataSourceContext::with_preloaded(root.to_path_buf(), preloaded),
            version: version.to_string(),
        })
    }

    /// Build the same compiler context from a complete immutable generated
    /// descriptor inventory. Missing members are errors, never disk reads.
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
        preloaded.try_reserve(files.len())?;
        for (path, bytes) in files {
            let relative = path
                .strip_prefix(root)
                .context("descriptor outside closed root")?;
            anyhow::ensure!(
                !relative.as_os_str().is_empty()
                    && relative
                        .components()
                        .all(|part| matches!(part, std::path::Component::Normal(_))),
                "invalid closed descriptor relative path"
            );
            anyhow::ensure!(
                preloaded.insert(path.clone(), bytes.clone()).is_none(),
                "duplicate closed descriptor path"
            );
        }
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
    let mut fields = Vec::new();
    // Detection precedes owner/Properties selection: compact accessors select
    // the first matching wrapper and would otherwise hide an orphan profile.
    let mut candidates = roots.iter().map(|root| (root, false)).collect::<Vec<_>>();
    while let Some((element, in_characteristics)) = candidates.pop() {
        let in_characteristics = in_characteristics || element.name == schema::PROPERTY;
        if in_characteristics && schema::is_identity_field(&element.name) {
            fields.push(element);
        }
        candidates.extend(
            element
                .children
                .iter()
                .map(|child| (child, in_characteristics)),
        );
    }
    if !observed_marker {
        return Ok(());
    }
    ibcmd_xml::metadata::validate_characteristics_document(
        &ibcmd_xml::XmlReader::from_slice(xml)?,
        kind,
    )?;
    for field in fields {
        if field.text != field.text.trim() {
            bail!("Characteristic field identity is not canonical");
        }
        if let Some(raw) = schema::detached_uuid(&field.text) {
            let uuid = ibcmd_core::identity::ObjectUuid::parse(raw)?.to_string();
            if uuid == uuid::Uuid::nil().to_string()
                || context.index.objects_by_uuid.contains_key(&uuid)
                || context
                    .index
                    .children
                    .values()
                    .any(|known| known.eq_ignore_ascii_case(&uuid))
                || context
                    .index
                    .configuration_uuid
                    .as_ref()
                    .is_some_and(|known| known.eq_ignore_ascii_case(&uuid))
            {
                bail!("detached characteristic UUID is nil or already has a metadata identity");
            }
        }
    }
    // Source whitespace is never an empty source in the new profile.
    let mut pending = roots.iter().collect::<Vec<_>>();
    while let Some(element) = pending.pop() {
        if element.name == schema::PROPERTY {
            let mut groups = element.children.iter().collect::<Vec<_>>();
            while let Some(child) = groups.pop() {
                if let Some(from) = child.attr(schema::SOURCE_ATTRIBUTE)
                    && from != from.trim()
                {
                    bail!("Characteristic source is not canonical");
                }
                groups.extend(&child.children);
            }
        }
        pending.extend(&element.children);
    }
    Ok(())
}

/// Compiles one metadata XML into the inflated text of its Config row
/// (BOM included).
pub fn compile_descriptor(
    kind: &str,
    xml_path: &Path,
    xml: &[u8],
    context: &DescriptorContext,
) -> Result<Vec<u8>> {
    compile_descriptor_with_dimension_ids(kind, xml_path, xml, context, None)
}

fn compile_descriptor_with_dimension_ids(
    kind: &str,
    xml_path: &Path,
    xml: &[u8],
    context: &DescriptorContext,
    dimension_ids: Option<[String; 2]>,
) -> Result<Vec<u8>> {
    // Only the schema-owned compact main-descriptor shapes are completed.
    let completed = matches!(
        kind,
        ibcmd_schema::metadata_kind::COMMON_MODULE_KIND
            | ibcmd_schema::metadata_kind::DOCUMENT_KIND
    )
    .then(|| ibcmd_xml::source_defaults::normalize_compact_metadata(xml))
    .flatten();
    let xml = completed.as_deref().unwrap_or(xml);
    let native_eds = if matches!(
        kind,
        ibcmd_schema::external_data_source_children::TABLE_KIND
            | ibcmd_schema::external_data_source_children::CUBE_KIND
            | ibcmd_schema::external_data_source_children::DIMENSION_TABLE_KIND
    ) {
        xml_path
            .strip_prefix(&context.root)
            .ok()
            .and_then(|relative| {
                let relative = relative
                    .components()
                    .map(|part| part.as_os_str().to_str())
                    .collect::<Option<Vec<_>>>()?
                    .join("/");
                ibcmd_xml::external_data_source_import::normalize_eds_child_import(&relative, xml)
            })
    } else {
        None
    };
    let xml = native_eds.as_deref().unwrap_or(xml);
    validate_orphan_characteristics_source(kind, xml, context)?;
    let configuration_document = if kind == "Configuration" {
        let document = ibcmd_xml::XmlReader::from_slice(xml)?;
        ibcmd_xml::metadata::parse_configuration_mobile_functionalities(&document)?;
        Some(document)
    } else {
        None
    };
    if kind == ibcmd_schema::websocket_client::WebSocketClientLayout::KIND {
        let document = ibcmd_xml::XmlReader::from_slice(xml)?;
        ibcmd_xml::metadata::validate_websocket_client_headers_namespaces(&document)?;
    }
    let external_data_source = if kind == "ExternalDataSource" {
        Some(external_data_source::validate_source(
            xml,
            &context.version,
        )?)
    } else {
        None
    };
    if kind == "Interface" {
        interface::validate_source(xml, &context.version)?;
    }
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
    if kind == "Configuration" {
        // The declaration is a separate coordinate from the storage context.
        if let Some(properties) = element.child("Properties") {
            root::validate_interface_edition(
                properties,
                doc.root.attr("version").unwrap_or_default(),
            )?;
        }
    }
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
    if let Some(document) = configuration_document.as_ref()
        && root::configuration_shape(&object, context)? != root::ConfigurationShape::V76
    {
        ibcmd_xml::metadata::validate_older_configuration_v85_defaults(document, &context.version)?;
    }
    let tree = if kind == ibcmd_schema::external_data_source_children::TABLE_KIND {
        external_data_source_children_compile::compile_table(&object, xml, context)?
    } else if kind == ibcmd_schema::external_data_source_children::CUBE_KIND {
        external_data_source_children_compile::compile_cube(&object, xml, context)?
    } else if kind == ibcmd_schema::external_data_source_children::DIMENSION_TABLE_KIND {
        external_data_source_children_compile::compile_dimension_table(
            &object,
            xml,
            context,
            dimension_ids,
        )?
    } else if let Some(canonical) = external_data_source.as_ref() {
        external_data_source::compile_admitted(&object, canonical, context)?
    } else {
        compile_object(&object, context)?
    };
    Ok(serialize_row(&tree))
}

/// Dispatches one object to its family.
pub fn compile_object(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<Brace> {
    match object.kind {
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
        | "Language" => simple::compile(object, context),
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
        | "Enum" => objects::compile(object, context),
        "InformationRegister"
        | "AccumulationRegister"
        | "AccountingRegister"
        | "CalculationRegister"
        | "Recalculation"
        | "DocumentJournal"
        | "Sequence"
        | "DocumentNumerator" => registers::compile(object, context),
        "CommonModule" | "CommonPicture" | "CommonTemplate" | "CommonCommand" | "CommandGroup"
        | "Role" | "XDTOPackage" | "StyleItem" | "Style" | "WebService" | "HTTPService"
        | "WSReference" | "WebSocketClient" | "IntegrationService" | "Bot"
        | "ExternalDataSource" | "Subsystem" | "Form" | "Template" | "CommonForm" | "Interface"
        | "PaletteColor" => common::compile(object, context),
        "Configuration" => root::compile(object, context),
        other => bail!("unknown metadata kind {other}"),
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
