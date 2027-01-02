//! Partial body writers see the stored metadata graph. A selected descriptor
//! contributes its own XML, while asset reads still use the held source.
use super::*;
use crate::module_blob::{MetadataSourceContext, OriginalSourceDigests, OriginalSourceTree};
use ibcmd_schema::metadata_kind::is_descriptor_xml;
use sha2::{Digest, Sha256};

struct Snapshot {
    held: Arc<HeldSourceRoot>,
    layout: crate::platform::FormLayout,
    metadata: BTreeMap<PathBuf, Arc<Vec<u8>>>,
    digests: BTreeMap<String, [u8; 32]>,
}

impl std::fmt::Debug for Snapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Snapshot")
            .field("metadata", &self.metadata.len())
            .finish()
    }
}

impl OriginalSourceTree for Snapshot {
    fn bound_form_layout(&self) -> Option<crate::platform::FormLayout> {
        // Selected forms and graphical schemes are rewritten in the target
        // layout even when unchanged records retain an older spelling.
        Some(self.layout)
    }

    fn canonical_root(&self) -> &Path {
        self.held.canonical_root()
    }

    fn original_digests(&self) -> Option<OriginalSourceDigests<'_>> {
        Some(Box::new(
            self.digests
                .iter()
                .map(|(path, digest)| (path.as_str(), digest)),
        ))
    }

    fn read_original_path(&self, path: &Path) -> Result<Arc<Vec<u8>>> {
        let relative = path.strip_prefix(self.canonical_root())?;
        if is_descriptor_xml(relative.to_str().context("non-Unicode descriptor path")?)
            || relative.ends_with("Ext/Predefined.xml")
        {
            return self.metadata.get(path).cloned().ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("no published metadata file {}", relative.display()),
                )
                .into()
            });
        }
        OriginalSourceTree::read_original_path(self.held.as_ref(), path)
    }

    fn require_unchanged(&self) -> Result<()> {
        Ok(self.held.require_unchanged()?)
    }
}

pub(super) fn context(
    source: &SelectedSource,
    before: &BTreeMap<String, Arc<Vec<u8>>>,
    selected: &BTreeSet<String>,
    layout: crate::platform::FormLayout,
) -> Result<MetadataSourceContext> {
    let mut snapshot = Snapshot {
        held: source.held.clone(),
        layout,
        metadata: BTreeMap::new(),
        digests: BTreeMap::new(),
    };
    for (path, stored) in before {
        let descriptor = is_descriptor_xml(path);
        if !descriptor && !path.ends_with("/Ext/Predefined.xml") {
            continue;
        }
        let xml = if selected.contains(path) {
            source.held.source_bytes(path)?
        } else {
            stored.clone()
        };
        if descriptor {
            snapshot
                .digests
                .insert(path.clone(), Sha256::digest(xml.as_slice()).into());
        }
        snapshot
            .metadata
            .insert(source.held.canonical_root().join(path), xml);
    }
    ensure!(
        snapshot.digests.contains_key("Configuration.xml"),
        "missing published Configuration.xml"
    );
    MetadataSourceContext::with_partial_descriptors(
        Arc::new(snapshot),
        crate::metadata_model::index::kind_of_collection,
    )
}

pub(super) fn constant_flags(
    selected: &[String],
    configuration: &crate::metadata_model::brace::Brace,
    published: &BTreeMap<String, Arc<Vec<u8>>>,
) -> Result<Vec<String>> {
    if !selected
        .iter()
        .any(|path| path.ends_with("/Ext/Form.xml") || path.ends_with("/Ext/Form/Module.bsl"))
    {
        return Ok(Vec::new());
    }
    let mut flags = Vec::new();
    for (kind, id) in crate::metadata_model::export::configuration_objects(configuration)? {
        if kind != "Constant" {
            continue;
        }
        let row = published
            .get(&id)
            .with_context(|| format!("missing stored Constant {id}"))?;
        let plain = ibcmd_restructure::configuration_service::inflate_complete_row(row)?;
        if crate::mssql_dump::constant_row_always_used(std::str::from_utf8(&plain)?, &id)
            .with_context(|| format!("cannot read UseAlways for stored Constant {id}"))?
        {
            flags.push(id);
        }
    }
    flags.sort();
    Ok(flags)
}
