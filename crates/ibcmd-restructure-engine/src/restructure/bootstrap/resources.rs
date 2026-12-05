//! Strict resource descriptors and unchanged, owner-bound payloads.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, bail, ensure};
use ibcmd_compiler_families::compiler::bodies::{
    dcs_frame, mxl, style::Layout as StyleLayout, template_kind::TemplateKind,
};
use ibcmd_compiler_families::compiler::families::{
    assets::{
        SourceAssetCodec, SourceAssetRegistry, SourceAssetRole, analyze_help_search_plaintext,
        decode_picture, validate_help_plaintext,
    },
    template_payload,
};
use ibcmd_core::source_policy::SourceOperationPolicy;
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    bodies_flowchart::validate_graphical_template,
    bodies_rows::body_row_suffix,
    brace::{Brace, NIL_UUID, parse_row_strict},
    common::{
        CommonResourceServiceFacts, common_resource_service_facts, exact_template_service_facts,
        owned_template_service_facts, validate_registry_identity,
    },
    compile_descriptor,
    export::{ExportContext, decode_object, object_names, write_document},
    root::export::configuration_service_facts,
    xml::Element,
};
use ibcmd_restructure::{
    configuration_service::{ConfigurationVersions, inflate_complete_row, parse_root_plain},
    descriptor::{Coll, TEMPLATES, owner_collections},
    help_search::{self, HelpDocument},
    service_cache::{
        self as protocol, COMMON_PICTURE_KIND, COMMON_TEMPLATE_KIND, TEMPLATE_KIND,
        configuration_rows,
    },
};
use uuid::Uuid;

use super::ServiceRow;
use crate::restructure::{caches::facts::ObjectFacts, names::deflate};

/// Complete direct Template membership from the owner's declared collection.
pub(super) fn owned_template_ids(kind: &str, tree: &Brace) -> Result<Vec<String>> {
    let (_, collection, values) = owner_collections(kind, tree)?
        .into_iter()
        .find(|(class, _, _)| *class == TEMPLATES)
        .context("owner has no Template collection")?;
    let Coll::Templates = collection else {
        anyhow::bail!("declared Template collection has a different schema role");
    };
    let mut seen = BTreeSet::new();
    values
        .iter()
        .map(|id| {
            let id = id.as_atom().context("Template member is not an identity")?;
            ensure!(seen.insert(id), "duplicate Template collection identity");
            Ok(id.to_owned())
        })
        .collect()
}

/// Reference owners other than Report/DataProcessor, whose Template effects
/// are already consumed by the nonpersistent owner model.
pub(super) fn physical_template_owner(kind: &str) -> bool {
    super::owned_template_owner_supported(kind) && !super::nonpersistent::admitted(kind)
}

/// A descriptor with no inline/other separate children. Called after the
/// closed compiler has bound all of its declared Template members.
pub(super) fn only_template_children(object: &Element) -> bool {
    object.child("ChildObjects").is_some_and(|children| {
        children
            .children
            .iter()
            .all(|child| child.name == TEMPLATE_KIND)
    })
}

/// Known typed reference owners whose only separately stored children are
/// already bound Template/Form cohorts. Their real member identities and
/// classes are verified by the corresponding closed initial planners.
pub(super) fn only_template_or_form_children(object: &Element) -> bool {
    object.child("ChildObjects").is_some_and(|children| {
        children.children.iter().all(|child| {
            child.name == TEMPLATE_KIND || child.name == ibcmd_restructure::service_cache::FORM_KIND
        })
    })
}

pub(super) fn decode_owned_templates(
    kind: &str,
    owner: &str,
    tree: &Brace,
    compiler: &DescriptorContext,
    staged: &BTreeMap<String, &Vec<u8>>,
    context: &ExportContext,
    owned: &[super::owned_descriptors::OwnedDescriptor],
) -> Result<Vec<CommonResourceServiceFacts>> {
    let mut templates = Vec::new();
    for id in owned_template_ids(kind, tree)? {
        let descriptor = owned
            .iter()
            .find(|node| node.id == id && node.kind == TEMPLATE_KIND && node.owner == owner)
            .context("missing declared owned Template")?;
        let row = parse_row_strict(&inflate_complete_row(
            staged
                .get(&id)
                .context("missing owned Template descriptor row")?,
        )?)?;
        let xml = write_document(
            &decode_object(TEMPLATE_KIND, &row, context)?,
            &context.version,
        );
        let reconstructed = compile_descriptor(
            TEMPLATE_KIND,
            &compiler.root.join(&descriptor.path),
            xml.as_bytes(),
            compiler,
        )?;
        ensure!(
            parse_row_strict(&reconstructed)? == row,
            "owned Template descriptor has an unrepresented stored field"
        );
        let template = owned_template_service_facts(&row)?;
        ensure!(
            template.header.uuid == id,
            "owned Template identity differs"
        );
        TemplateKind::parse(
            template
                .template_type
                .context("missing owned Template kind")?,
        )?;
        templates.push(template);
    }
    Ok(templates)
}

pub(super) fn initial_template_records(
    owner: &str,
    templates: &[CommonResourceServiceFacts],
    class: &str,
    classes: &mut Vec<String>,
) -> Result<Vec<crate::si::NewRecord>> {
    if class != TEMPLATES {
        return Ok(Vec::new());
    }
    templates
        .iter()
        .map(|template| {
            Ok(crate::si::NewRecord {
                uuid: template.header.uuid.clone(),
                parent: owner.to_owned(),
                kind: crate::restructure::caches::registry::initial_class(classes, class)?,
                name: template.header.name.clone(),
                synonyms: super::escaped_synonyms(template.header.synonym.clone()),
                flags: (0, 0),
            })
        })
        .collect()
}

/// Physical owner collections can be consumed by the table creator only
/// after their exact ordered descriptor records have been independently
/// bound to the same closed first-publication graph.
#[derive(Default)]
pub(super) struct PhysicalTemplates {
    owners: BTreeMap<String, Vec<CommonResourceServiceFacts>>,
}

impl PhysicalTemplates {
    pub(super) fn bind(
        &mut self,
        owner: &str,
        templates: Vec<CommonResourceServiceFacts>,
    ) -> Result<()> {
        ensure!(
            !templates.is_empty() && self.owners.insert(owner.to_owned(), templates).is_none(),
            "physical Template inventory empty or duplicated"
        );
        Ok(())
    }

    pub(super) fn templates(&self, owner: &str) -> &[CommonResourceServiceFacts] {
        self.owners.get(owner).map_or(&[], Vec::as_slice)
    }

    pub(super) fn account_for_physical(
        &self,
        item: &mut crate::restructure::create::Created,
    ) -> Result<()> {
        self.account_for_members(&item.facts.kind, &item.uuid, &item.row, &mut item.members)
    }

    pub(super) fn verify_owner(&self, kind: &str, owner: &str, tree: &Brace) -> Result<usize> {
        let declared = owned_template_ids(kind, tree)?;
        let actual = self.templates(owner);
        ensure!(
            declared
                .iter()
                .map(String::as_str)
                .eq(actual.iter().map(|item| item.header.uuid.as_str())),
            "physical owner has unaccounted Template descriptors"
        );
        Ok(declared.len())
    }

    pub(super) fn account_for_members(
        &self,
        kind: &str,
        owner: &str,
        tree: &Brace,
        members: &mut crate::restructure::caches::members::Members,
    ) -> Result<()> {
        let count = self.verify_owner(kind, owner, tree)?;
        if count == 0 {
            return Ok(());
        }
        let mut matched = 0;
        members.others.retain(|(class, actual)| {
            if class == TEMPLATES && *actual == count {
                matched += 1;
                false
            } else {
                true
            }
        });
        ensure!(
            matched == 1,
            "physical owner Template collection differs from consumed service plan"
        );
        Ok(())
    }

    pub(super) fn records(
        &self,
        owner: &str,
        classes: &mut Vec<String>,
    ) -> Result<Vec<crate::si::NewRecord>> {
        initial_template_records(owner, self.templates(owner), TEMPLATES, classes)
    }
}

pub(super) fn decode(
    kind: &str,
    blob: &[u8],
    context: &ExportContext,
) -> Result<CommonResourceServiceFacts> {
    let tree = parse_row_strict(&inflate_complete_row(blob)?)?;
    let facts = common_resource_service_facts(kind, &tree, context)?;
    // Empty descriptors for every known template kind have the same registry
    // effect. A present body must additionally prove its exact storage codec.
    if let Some(kind) = facts.template_type {
        TemplateKind::parse(kind)?;
    }
    Ok(facts)
}

pub(super) fn validate(
    kind: &str,
    facts: &CommonResourceServiceFacts,
    suffix: &str,
    blob: &[u8],
    style_reference_types: &BTreeMap<String, String>,
) -> Result<()> {
    match kind {
        COMMON_PICTURE_KIND => {
            let route = SourceAssetRegistry
                .route_by_suffix(kind, suffix)
                .context("picture row is not a declared source-asset route")?;
            ensure!(
                route.role() == SourceAssetRole::Picture
                    && route.codec() == SourceAssetCodec::Picture,
                "initial picture asset role is unsupported"
            );
            decode_picture(blob)?;
        }
        COMMON_TEMPLATE_KIND | TEMPLATE_KIND => {
            ensure!(
                Some(suffix) == body_row_suffix(kind),
                "template row has an undeclared body suffix"
            );
            let template =
                TemplateKind::parse(facts.template_type.context("template type is missing")?)?;
            match template {
                TemplateKind::TextDocument => {
                    template_payload::verify_text_source(blob, &mut || Ok(()))?;
                }
                TemplateKind::BinaryData | TemplateKind::AddIn => {
                    template_payload::decode_binary(blob)?;
                }
                TemplateKind::SpreadsheetDocument => {
                    mxl::decode_evidenced_mxl_with_policy(
                        blob,
                        SourceOperationPolicy::Source,
                        &mut || Ok(()),
                    )?;
                }
                TemplateKind::DataCompositionSchema => {
                    dcs_frame::validate_native_schema(blob, style_reference_types)?;
                }
                TemplateKind::GraphicalSchema => {
                    validate_graphical_template(&inflate_complete_row(blob)?)?
                }
                other => bail!("template body codec for {other} is unsupported"),
            }
        }
        _ => bail!("not an admitted common resource"),
    }
    Ok(())
}

struct BoundTemplate {
    kind: &'static str,
    scoped_name: String,
    ancestry: Vec<String>,
    facts: CommonResourceServiceFacts,
    template_type: TemplateKind,
}

/// The complete retained Template and Style owner graph of one captured main generation.
/// Every body name is derived from actual Configuration and ChildObjects
/// membership plus the schema-owned body route, never from a `.0` suffix
/// or a version UUID alone. Retain exact owner ancestry for transitions.
pub struct ExistingResourceInventory {
    templates: BTreeMap<String, BoundTemplate>,
    styles: BTreeMap<String, String>,
    style_cohort: super::existing_style::Cohort,
}

/// Kept as the original template admission entry point.
pub type ExistingTemplateInventory = ExistingResourceInventory;

impl ExistingResourceInventory {
    pub fn from_effective(
        packed: &BTreeMap<String, Vec<u8>>,
        profile: super::BootstrapProfile,
    ) -> Result<Self> {
        let stored = super::normalized("template descriptor inventory", packed)?;
        let load = |id: &str| -> Result<_> {
            let bytes = stored
                .get(id)
                .with_context(|| format!("template owner descriptor {id} is missing"))?;
            parse_row_strict(&inflate_complete_row(bytes)?)
        };
        let configuration = parse_root_plain(&inflate_complete_row(
            stored
                .get(configuration_rows::ROOT)
                .context("template inventory has no root row")?,
        )?)?
        .configuration_uuid;
        let root = load(&configuration)?;
        let facts = configuration_service_facts(&root)?;
        ensure!(
            facts.uuid == configuration,
            "template inventory root identity differs from descriptor"
        );
        let root_id = Uuid::parse_str(&facts.uuid)?;
        let module_group = Uuid::parse_str(&facts.module_group_uuid)?;
        ensure!(
            !root_id.is_nil() && !module_group.is_nil() && root_id != module_group,
            "invalid template inventory Configuration ownership"
        );
        let mut context = profile.context(facts.compatibility)?;
        context.names.add(&object_names("Configuration", &root)?);
        let mut declared = BTreeSet::from([configuration.clone(), facts.module_group_uuid.clone()]);
        let mut parents = BTreeMap::new();
        let mut template_kinds = BTreeMap::new();
        let mut styles = BTreeMap::new();
        let mut style_descriptors = BTreeMap::new();
        for (kind, ids) in &facts.children {
            for id in ids {
                ensure!(
                    declared.insert(id.clone()),
                    "duplicate template owner descriptor identity"
                );
                let tree = load(id)?;
                let names = object_names(kind, &tree)?;
                ensure!(
                    names.uuid == *id,
                    "template owner identity differs from named row"
                );
                let short = names
                    .full_name
                    .strip_prefix(&format!("{kind}."))
                    .context("template owner scope differs from family")?;
                validate_registry_identity(short, &[])?;
                if kind == COMMON_TEMPLATE_KIND {
                    template_kinds.insert(id.clone(), COMMON_TEMPLATE_KIND);
                }
                if kind == StyleLayout::ITEM_KIND {
                    styles.insert(id.clone(), short.to_owned());
                }
                let style_kind = match kind.as_str() {
                    StyleLayout::KIND => Some(StyleLayout::KIND),
                    StyleLayout::ITEM_KIND => Some(StyleLayout::ITEM_KIND),
                    _ => None,
                };
                if let Some(kind) = style_kind {
                    style_descriptors.insert(
                        id.clone(),
                        super::existing_style::Descriptor {
                            kind,
                            name: short.to_owned(),
                            tree,
                        },
                    );
                }
                parents.insert(id.clone(), configuration.clone());
                context.names.add(&names);
            }
        }
        let owned = super::owned_descriptors::bind_strict(
            &facts.children,
            &stored,
            &mut context,
            &mut declared,
        )?;
        for node in owned {
            if node.kind == TEMPLATE_KIND {
                template_kinds.insert(node.id.clone(), TEMPLATE_KIND);
            }
            ensure!(
                parents.insert(node.id, node.owner).is_none(),
                "template owner graph has duplicate parent identity"
            );
        }
        context.names.validate_unique_logical_names()?;
        let mut templates = BTreeMap::new();
        for (id, kind) in template_kinds {
            let tree = load(&id)?;
            let facts = exact_template_service_facts(kind, &tree, &context)?;
            ensure!(
                facts.header.uuid == id,
                "template descriptor UUID differs from declared owner"
            );
            let template_type =
                TemplateKind::parse(facts.template_type.context("template type is missing")?)?;
            let scoped_name = context
                .names
                .name(&id)
                .context("template has no owner scope")?
                .to_owned();
            let mut ancestry = Vec::new();
            let mut owner = id.as_str();
            while owner != configuration {
                owner = parents
                    .get(owner)
                    .context("template body has no declared owner")?;
                ancestry.push(owner.to_owned());
            }
            let suffix = body_row_suffix(kind).context("template family has no body route")?;
            ensure!(
                templates
                    .insert(
                        format!("{id}.{suffix}"),
                        BoundTemplate {
                            kind,
                            scoped_name,
                            ancestry,
                            facts,
                            template_type
                        }
                    )
                    .is_none(),
                "duplicate template body route"
            );
        }
        let style_cohort =
            super::existing_style::Cohort::new(configuration, root, context, style_descriptors);
        Ok(Self {
            templates,
            styles,
            style_cohort,
        })
    }

    pub fn body_names(&self) -> impl Iterator<Item = &String> {
        self.templates.keys().chain(self.style_cohort.bodies.keys())
    }

    pub fn contains(&self, name: &str) -> bool {
        self.templates.contains_key(name) || self.style_cohort.bodies.contains_key(name)
    }

    pub fn kind(&self, name: &str) -> Option<&'static str> {
        self.templates.get(name).map(|body| body.kind).or_else(|| {
            self.style_cohort
                .bodies
                .contains_key(name)
                .then_some(StyleLayout::KIND)
        })
    }

    /// Only retained identity/type/owner transitions are admitted here. A
    /// byte-identical body and unchanged binding introduce no new frame;
    /// otherwise validate complete raw streams against the old and effective
    /// descriptor types (including independent DCS style bindings).
    pub fn validate_transition(
        &self,
        effective: &Self,
        name: &str,
        kind: &str,
        suffix: &str,
        old: &[u8],
        new: &[u8],
    ) -> Result<()> {
        if kind == StyleLayout::KIND {
            return self.style_cohort.validate_transition(
                &effective.style_cohort,
                name,
                suffix,
                old,
                new,
            );
        }
        let before = self
            .templates
            .get(name)
            .context("active row is not a declared Template body")?;
        let after = effective
            .templates
            .get(name)
            .context("effective row is not a declared Template body")?;
        ensure!(
            before.kind == kind && after.kind == kind && body_row_suffix(kind) == Some(suffix),
            "template body kind or suffix differs from exact typed route"
        );
        ensure!(
            before.scoped_name == after.scoped_name
                && before.ancestry == after.ancestry
                && before.template_type == after.template_type,
            "existing template owner, name or type changed"
        );
        if old != new {
            validate(kind, &before.facts, suffix, old, &self.styles)
                .context("active template body preimage")?;
            validate(kind, &after.facts, suffix, new, &effective.styles)
                .context("effective template body")?;
        }
        Ok(())
    }

    /// Validate an optional typed root resource body against this complete
    /// declared graph. Publication still requires the separate root registry,
    /// inventory and deletion binding.
    pub fn validate_optional_root_body(
        &self,
        name: &str,
        kind: &str,
        suffix: &str,
        packed: &[u8],
    ) -> Result<()> {
        if kind == StyleLayout::KIND {
            return self.style_cohort.validate_body(name, suffix, packed);
        }
        let body = self
            .templates
            .get(name)
            .context("body is not a declared root Template resource")?;
        ensure!(
            kind == COMMON_TEMPLATE_KIND
                && body.kind == COMMON_TEMPLATE_KIND
                && body_row_suffix(kind) == Some(suffix),
            "optional resource body requires an exact CommonTemplate route"
        );
        validate(kind, &body.facts, suffix, packed, &self.styles)
    }

    /// A copy-valid owned template is still not permission to change its
    /// owning descriptor, membership or reference caches. The caller proves
    /// those separately; this binds the exact body to its immediate owner.
    pub fn validate_optional_owned_template_body(
        &self,
        name: &str,
        owner: &str,
        suffix: &str,
        packed: &[u8],
    ) -> Result<()> {
        let body = self
            .templates
            .get(name)
            .context("body is not a declared owned Template")?;
        ensure!(
            body.kind == TEMPLATE_KIND
                && body.ancestry.first().is_some_and(|id| id == owner)
                && body_row_suffix(TEMPLATE_KIND) == Some(suffix),
            "owned Template body does not bind its declared parent and route"
        );
        validate(TEMPLATE_KIND, &body.facts, suffix, packed, &self.styles)
    }

    pub fn owned_template_parent(&self, name: &str) -> Option<&str> {
        let body = self.templates.get(name)?;
        (body.kind == TEMPLATE_KIND).then_some(body.ancestry.first()?.as_str())
    }
}

/// Catalog and Document help is stored in its declared owner asset. The body
/// itself is preserved verbatim; the HelpProps entry is built from its presence.
pub(super) fn validate_help(blob: &[u8]) -> Result<()> {
    validate_help_plaintext(&inflate_complete_row(blob)?)?;
    Ok(())
}

pub(super) fn has_help(staged: &BTreeMap<String, &Vec<u8>>, kind: &str, owner: &str) -> bool {
    SourceAssetRegistry
        .route(kind, SourceAssetRole::Help)
        .is_some_and(|route| staged.contains_key(&format!("{owner}{}", route.suffix())))
}

/// Build the literal index from the same staged Help bodies and version IDs
/// that the transaction promotes to Config. Linguistic expansion is separate.
pub(super) fn plan_initial_help_search<'a>(
    staged: &BTreeMap<String, &Vec<u8>>,
    objects: impl IntoIterator<Item = &'a ObjectFacts>,
    language_codes: &BTreeMap<String, String>,
    default_language_uuid: &str,
    versions: &ConfigurationVersions,
) -> Result<Option<Vec<ServiceRow>>> {
    let default_language = language_codes.get(default_language_uuid);
    ensure!(
        default_language.is_some() || default_language_uuid == NIL_UUID,
        "default HelpSearch language has no descriptor"
    );
    let mut sources = Vec::new();
    let mut has_owner = false;
    for facts in objects {
        let Some(route) = SourceAssetRegistry.route(&facts.kind, SourceAssetRole::Help) else {
            continue;
        };
        let name = format!("{}{}", facts.uuid, route.suffix());
        let Some(body) = staged.get(&name) else {
            continue;
        };
        has_owner = true;
        let version = versions
            .entries
            .get(&name)
            .context("HelpSearch body has no version")?;
        let version = Uuid::parse_str(version)?;
        // Native CF load may leave an unversioned trailing Help asset. The
        // body remains in the configuration, but the initial master index
        // has no document until the asset obtains a real fingerprint.
        if version.is_nil() {
            continue;
        }
        let pages = analyze_help_search_plaintext(&inflate_complete_row(body)?)?;
        let Ok(pages) = pages
            .into_iter()
            .map(|(language, page)| page.map(|text| (language, text)))
            .collect::<Result<BTreeMap<_, _>, _>>()
        else {
            // Keep the complete stored Help body. A partially indexed page
            // would publish misleading positions for an unclassified HTML encoding.
            return Ok(None);
        };
        let version_le = version.to_bytes_le();
        let label = protocol::help_search_kind_label(&facts.kind)
            .context("HelpSearch owner kind has no measured display label")?;
        let synonym = facts.synonym.iter().find(|(language, text)| {
            default_language.is_some_and(|default| language == default) && !text.is_empty()
        });
        let name = synonym.map_or(facts.name.as_str(), |(_, text)| text.as_str());
        let fallback_title = format!("{label} {name}")
            .replace("\r\n", " ")
            .replace(['\r', '\n', '\t'], " ");
        sources.push((
            version_le,
            protocol::help_search_document_url(&facts.uuid),
            fallback_title,
            pages,
        ));
    }
    ensure!(has_owner, "HelpSearch body has no indexed owner");
    let mut rows = Vec::new();
    for language in language_codes.values().collect::<BTreeSet<_>>() {
        let mut documents = Vec::with_capacity(sources.len());
        for (at, (version_le, url, fallback_title, pages)) in sources.iter().enumerate() {
            let mut positions = BTreeMap::<String, Vec<u32>>::new();
            let page = pages.get(language);
            if let Some(page) = page {
                for (position, literal) in page.literals.iter().enumerate() {
                    positions
                        .entry(literal.clone())
                        .or_default()
                        .push(u32::try_from(position)?);
                }
            }
            documents.push(HelpDocument {
                id: u32::try_from(at + 1)?,
                version_le: *version_le,
                url: url.clone(),
                title: page
                    .and_then(|page| page.title.as_ref())
                    .unwrap_or(fallback_title)
                    .clone(),
                positions,
            });
        }
        let index = help_search::encode(&documents)?;
        for (name, payload) in protocol::help_search_file_names(language).zip([
            index.documents,
            index.postings,
            index.vocabulary,
        ]) {
            rows.push(ServiceRow {
                name,
                bytes: deflate(&payload)?,
            });
        }
    }
    Ok(Some(rows))
}
