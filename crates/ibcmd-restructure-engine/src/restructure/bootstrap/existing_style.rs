//! Closed retained Style/StyleItem graph. A changed body may not alter the
//! declared descriptor cohort or introduce an untyped custom item reference.
use std::{cell::OnceCell, collections::BTreeMap, path::PathBuf, sync::Arc};

use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::bodies::style::{self, Layout, StyleItemKind};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    brace::{Brace, parse_row_strict},
    compile_descriptor,
    export::{ExportContext, decode_object, write_document},
    index::ROOT_COLLECTIONS,
    root::export::stored_shape,
    xml::MetadataXml,
};
use ibcmd_restructure::configuration_service::inflate_complete_row;

#[derive(PartialEq, Eq)]
pub(super) struct Descriptor {
    pub(super) kind: &'static str,
    pub(super) name: String,
    pub(super) tree: Brace,
}

pub(super) struct Cohort {
    pub(super) configuration: String,
    pub(super) root: Brace,
    pub(super) context: ExportContext,
    pub(super) descriptors: BTreeMap<String, Descriptor>,
    pub(super) bodies: BTreeMap<String, String>,
    item_kinds: OnceCell<BTreeMap<String, StyleItemKind>>,
}

impl Cohort {
    pub(super) fn new(
        configuration: String,
        root: Brace,
        context: ExportContext,
        descriptors: BTreeMap<String, Descriptor>,
    ) -> Self {
        let bodies = descriptors
            .iter()
            .filter(|(_, descriptor)| descriptor.kind == Layout::KIND)
            .map(|(id, _)| (format!("{id}.{}", Layout::SUFFIX), id.clone()))
            .collect();
        Self {
            configuration,
            root,
            context,
            descriptors,
            bodies,
            item_kinds: OnceCell::new(),
        }
    }

    fn verified_items(&self) -> Result<&BTreeMap<String, StyleItemKind>> {
        if self.item_kinds.get().is_none() {
            let anchor = PathBuf::from("existing-style-descriptors");
            let mut files = Vec::new();
            let mut candidates = Vec::new();
            let mut items = BTreeMap::new();
            for (id, descriptor) in &self.descriptors {
                let folder = ROOT_COLLECTIONS
                    .iter()
                    .find_map(|(folder, kind)| (*kind == descriptor.kind).then_some(folder))
                    .context("Style descriptor has no source collection")?;
                let path = anchor.join(folder).join(format!("{}.xml", descriptor.name));
                let model = decode_object(descriptor.kind, &descriptor.tree, &self.context)?;
                let xml = Arc::new(write_document(&model, &self.context.version).into_bytes());
                let document = MetadataXml::parse(&xml)?;
                let element = document.object()?;
                ensure!(
                    element.attr("uuid") == Some(id),
                    "Style descriptor identity differs from captured owner"
                );
                if descriptor.kind == Layout::ITEM_KIND {
                    let kind = match element
                        .child("Properties")
                        .and_then(|node| node.child_text("Type"))
                    {
                        Some(Layout::XML_COLOR) => StyleItemKind::Color,
                        Some(Layout::XML_FONT) => StyleItemKind::Font,
                        Some(Layout::XML_BORDER) => StyleItemKind::Border,
                        _ => anyhow::bail!("unrepresented StyleItem type"),
                    };
                    items.insert(id.clone(), kind);
                }
                files.push((path.clone(), xml.clone()));
                candidates.push((descriptor, path, xml));
            }
            let compiler = DescriptorContext::with_closed_files(
                &anchor,
                &self.context.version,
                &files,
                stored_shape(&self.root)?,
            )?;
            for (descriptor, path, xml) in candidates {
                let rebuilt = compile_descriptor(descriptor.kind, &path, &xml, &compiler)?;
                ensure!(
                    parse_row_strict(&rebuilt)? == descriptor.tree,
                    "existing Style cohort has an unrepresented stored descriptor field or layout"
                );
            }
            self.item_kinds
                .set(items)
                .map_err(|_| anyhow::anyhow!("Style item inventory initialized twice"))?;
        }
        self.item_kinds
            .get()
            .context("missing Style item inventory")
    }

    pub(super) fn validate_transition(
        &self,
        effective: &Self,
        name: &str,
        suffix: &str,
        old: &[u8],
        new: &[u8],
    ) -> Result<()> {
        let before = self
            .bodies
            .get(name)
            .context("no declared active Style owner")?;
        let after = effective
            .bodies
            .get(name)
            .context("no declared effective Style owner")?;
        let same_binding = before == after
            && self.configuration == effective.configuration
            && self.descriptors[before].name == effective.descriptors[after].name;
        ensure!(
            suffix == Layout::SUFFIX && same_binding,
            "existing Style body route or owner changed"
        );
        // No new codec claim is necessary for an unchanged, bound payload.
        if old == new {
            return Ok(());
        }
        ensure!(
            self.descriptors == effective.descriptors
                && self.context.version == effective.context.version
                && self.context.compat == effective.context.compat
                && stored_shape(&self.root)? == stored_shape(&effective.root)?,
            "changed Style body has an altered declared Style/StyleItem cohort"
        );
        let items = self.verified_items()?;
        for (label, body) in [("active", old), ("effective", new)] {
            let plain = inflate_complete_row(body)?;
            style::validate_plaintext(&plain, self.context.is_xml_2_21(), &|id| {
                items.get(id).copied()
            })
            .with_context(|| format!("{label} Style body"))?;
        }
        Ok(())
    }

    pub(super) fn validate_body(&self, name: &str, suffix: &str, packed: &[u8]) -> Result<()> {
        ensure!(
            suffix == Layout::SUFFIX && self.bodies.contains_key(name),
            "body is not a declared typed Style resource"
        );
        let items = self.verified_items()?;
        style::validate_plaintext(
            &inflate_complete_row(packed)?,
            self.context.is_xml_2_21(),
            &|id| items.get(id).copied(),
        )
    }
}
