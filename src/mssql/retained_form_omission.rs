//! Source-side admission of omitted retained bodies in a whole configuration
//! import (managed Form, Schedule, Rights, resource and Template). The exported
//! prior descriptors establish retained identities; path resemblance alone
//! cannot authorize deletion of a Config row.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::{
    bodies::template_kind::TemplateKind,
    families::assets::{SourceAssetRegistry, SourceAssetRole, SourceAssetRoute},
};
use ibcmd_metadata_model::metadata_model::{
    bodies_rows::body_row_suffix,
    external_data_source_children as eds,
    index::{NESTED_COLLECTIONS, ROOT_COLLECTIONS},
    xml::MetadataXml,
};
use ibcmd_restructure::service_cache::{
    COMMON_MODULE_KIND, COMMON_PICTURE_KIND, COMMON_TEMPLATE_KIND, FORM_KIND, SCHEDULED_JOB_KIND,
    TEMPLATE_KIND,
};
use ibcmd_restructure_engine::restructure::bootstrap::{
    optional_root_leaf_body_suffix, owned_form_body_suffix, owned_form_owner_supported,
    owned_template_owner_supported,
};
use ibcmd_schema::metadata_storage_facts::StyleBodyLayout as Style;
use ibcmd_schema::role_rights::RoleRightsLayout;

use super::stage_guard::{Difference, FileDifference};
use crate::module_blob::hex_sha256;
use crate::source::SourceManifest;

fn key(path: &str) -> String {
    path.replace('\\', "/").to_lowercase()
}

/// Facts from the actual export sink, not inferred from the new source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DescriptorIdentity {
    kind: String,
    uuid: String,
    name: String,
    managed: bool,
    forms: Vec<String>,
    eds_members: Vec<(String, String)>,
    templates: Vec<String>,
    template_type: Option<TemplateKind>,
}

impl DescriptorIdentity {
    pub(super) fn read(bytes: &[u8]) -> Result<Self> {
        let document = MetadataXml::parse(bytes)?;
        ensure!(
            document.root.name == "MetaDataObject" && document.root.children.len() == 1,
            "expected one metadata descriptor"
        );
        let object = document.object()?;
        let uuid = uuid::Uuid::parse_str(object.attr("uuid").context("descriptor UUID absent")?)?;
        ensure!(!uuid.is_nil(), "descriptor UUID is nil");
        let properties = object
            .child("Properties")
            .context("descriptor Properties absent")?;
        let name = properties
            .child_text("Name")
            .context("descriptor Name absent")?;
        ensure!(!name.is_empty(), "descriptor Name empty");
        let forms = object
            .child("ChildObjects")
            .into_iter()
            .flat_map(|children| children.children_named(FORM_KIND))
            .map(|child| child.text.clone())
            .collect();
        let templates = object
            .child("ChildObjects")
            .into_iter()
            .flat_map(|children| children.children_named(TEMPLATE_KIND))
            .map(|child| child.text.clone())
            .collect();
        let mut template_types = properties.children_named("TemplateType");
        let template_type = template_types
            .next()
            .and_then(|value| TemplateKind::parse(&value.text).ok())
            .filter(|_| template_types.next().is_none());
        let eds_members = if object.name == eds::ROOT_KIND {
            object
                .child("ChildObjects")
                .into_iter()
                .flat_map(|children| &children.children)
                .filter(|child| [eds::TABLE_KIND, eds::CUBE_KIND].contains(&child.name.as_str()))
                .map(|child| (child.name.clone(), child.text.clone()))
                .collect()
        } else {
            Vec::new()
        };
        Ok(Self {
            kind: object.name.clone(),
            uuid: uuid.to_string(),
            name: name.to_owned(),
            managed: object.name == FORM_KIND
                && properties.child_text("FormType") == Some("Managed"),
            forms,
            eds_members,
            templates,
            template_type,
        })
    }

    fn declares(&self, form: &Self) -> bool {
        self.forms.iter().filter(|name| *name == &form.name).count() == 1
    }

    fn declares_eds_owner(&self, owner: &Self) -> bool {
        self.kind == eds::ROOT_KIND
            && self
                .eds_members
                .iter()
                .filter(|(kind, name)| kind == &owner.kind && name == &owner.name)
                .count()
                == 1
    }

    fn declares_template(&self, template: &Self) -> bool {
        self.templates
            .iter()
            .filter(|name| *name == &template.name)
            .count()
            == 1
    }
}

struct Candidate {
    owner: String,
    form: String,
    body: String,
    owner_kind: &'static str,
    owner_name: String,
    form_name: String,
    eds_root: Option<(String, String)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RootBody {
    Schedule,
    RoleRights,
}

impl RootBody {
    fn kind(self) -> &'static str {
        match self {
            Self::Schedule => SCHEDULED_JOB_KIND,
            Self::RoleRights => RoleRightsLayout::KIND,
        }
    }

    fn for_folder(folder: &str) -> Option<Self> {
        [Self::Schedule, Self::RoleRights].into_iter().find(|body| {
            ROOT_COLLECTIONS.iter().any(|(collection, kind)| {
                *kind == body.kind() && collection.eq_ignore_ascii_case(folder)
            })
        })
    }

    fn route(self) -> Result<&'static SourceAssetRoute> {
        let role = match self {
            Self::Schedule => SourceAssetRole::Schedule,
            Self::RoleRights => SourceAssetRole::Rights,
        };
        SourceAssetRegistry
            .route(self.kind(), role)
            .context("retained root body route missing")
    }

    pub(super) fn suffix(self) -> Result<&'static str> {
        Ok(self.route()?.suffix())
    }
}

struct RootBodyCandidate {
    family: RootBody,
    descriptor: String,
    body: String,
    name: String,
}

/// A separate optional physical body. Root and owned Template paths share
/// the same body codec but have different declaring descriptor identities.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ResourceFamily {
    Style,
    Picture,
    Module,
    CommonTemplate,
    OwnedTemplate,
}

impl ResourceFamily {
    fn kind(self) -> &'static str {
        match self {
            Self::Style => Style::KIND,
            Self::Picture => COMMON_PICTURE_KIND,
            Self::Module => COMMON_MODULE_KIND,
            Self::CommonTemplate => COMMON_TEMPLATE_KIND,
            Self::OwnedTemplate => TEMPLATE_KIND,
        }
    }

    fn for_root(folder: &str) -> Option<Self> {
        [
            Self::Style,
            Self::Picture,
            Self::Module,
            Self::CommonTemplate,
        ]
        .into_iter()
        .find(|family| {
            ROOT_COLLECTIONS.iter().any(|(collection, kind)| {
                *kind == family.kind() && collection.eq_ignore_ascii_case(folder)
            })
        })
    }

    fn asset_stem(self) -> &'static str {
        match self {
            Self::Style => "Style",
            Self::Picture => "Picture",
            Self::Module => "Module",
            Self::CommonTemplate | Self::OwnedTemplate => "Template",
        }
    }

    fn is_template(self) -> bool {
        matches!(self, Self::CommonTemplate | Self::OwnedTemplate)
    }

    fn prior_source_files(self, template: Option<TemplateKind>) -> Option<Vec<&'static str>> {
        Some(match self {
            Self::Style => vec!["Style.xml"],
            Self::Picture => vec!["Picture.xml"],
            Self::Module => vec!["Module.bsl", "Module.bin"],
            Self::CommonTemplate | Self::OwnedTemplate => vec![template?.source_file()],
        })
    }

    pub(super) fn body_suffix(self) -> Result<&'static str> {
        if self == Self::OwnedTemplate {
            body_row_suffix(self.kind())
        } else {
            optional_root_leaf_body_suffix(self.kind())
        }
        .context("retained resource body route missing")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ResourceRemoval {
    pub(super) family: ResourceFamily,
    pub(super) descriptor: String,
    pub(super) owner: String,
}

impl ResourceRemoval {
    pub(super) fn body_name(&self) -> Result<String> {
        ensure!(
            (self.family == ResourceFamily::OwnedTemplate) == (self.descriptor != self.owner),
            "retained resource declaring identity differs from its family"
        );
        Ok(format!(
            "{}.{}",
            self.descriptor,
            self.family.body_suffix()?
        ))
    }
}

struct ResourceCandidate {
    family: ResourceFamily,
    descriptor: String,
    name: String,
    ext: String,
    // Descriptor of the actual top-level declaring owner for a Template.
    owner: Option<(String, &'static str, String)>,
}

fn no_resource_asset(
    files: &BTreeMap<String, &crate::source::SourceFile>,
    ext: &str,
    family: ResourceFamily,
) -> bool {
    let stem = key(&format!("{ext}/{}", family.asset_stem()));
    [format!("{stem}."), format!("{stem}/")]
        .into_iter()
        .all(|prefix| {
            !files
                .range(prefix.clone()..)
                .next()
                .is_some_and(|(name, _)| name.starts_with(&prefix))
        })
}

/// Paths are discovered only among already retained, stage-prepared
/// descriptors. The source manifest binds absence of a typed optional root
/// asset or every companion of a single managed Form's physical body.
pub(super) struct Census<'a> {
    files: BTreeMap<String, &'a crate::source::SourceFile>,
    candidates: Vec<Candidate>,
    root_bodies: Vec<RootBodyCandidate>,
    resources: Vec<ResourceCandidate>,
}

impl<'a> Census<'a> {
    pub(super) fn new(root: &Path, xmls: &[&Path], manifest: &'a SourceManifest) -> Result<Self> {
        let mut files = BTreeMap::new();
        let mut ambiguous = HashSet::new();
        for file in &manifest.files {
            let path = key(&file.path);
            if files.insert(path.clone(), file).is_some() {
                ambiguous.insert(path);
            }
        }
        let mut candidates = Vec::new();
        let mut root_bodies = Vec::new();
        let mut resources = Vec::new();
        for xml in xmls {
            let relative = xml
                .strip_prefix(root)
                .with_context(|| {
                    format!("metadata descriptor escaped source root: {}", xml.display())
                })?
                .to_string_lossy()
                .replace('\\', "/");
            let parts = relative.split('/').collect::<Vec<_>>();
            if let [folder, descriptor_file] = parts.as_slice()
                && let Some(family) = ResourceFamily::for_root(folder)
                && let Some(name) = Path::new(descriptor_file)
                    .file_stem()
                    .and_then(|name| name.to_str())
            {
                let descriptor = key(&relative);
                let ext = key(&format!("{folder}/{name}/Ext"));
                if files.contains_key(&descriptor)
                    && !ambiguous.contains(&descriptor)
                    && no_resource_asset(&files, &ext, family)
                {
                    resources.push(ResourceCandidate {
                        family,
                        descriptor,
                        name: name.to_owned(),
                        ext,
                        owner: None,
                    });
                }
                continue;
            }
            if let [folder, descriptor_file] = parts.as_slice()
                && let Some(family) = RootBody::for_folder(folder)
                && let Some(name) = Path::new(descriptor_file)
                    .file_stem()
                    .and_then(|name| name.to_str())
            {
                let descriptor = key(&relative);
                let body = key(&format!(
                    "{folder}/{name}/{}",
                    family.route()?.relative_path()
                ));
                if files.contains_key(&descriptor)
                    && !ambiguous.contains(&descriptor)
                    && !files.contains_key(&body)
                {
                    root_bodies.push(RootBodyCandidate {
                        family,
                        descriptor,
                        body,
                        name: name.to_owned(),
                    });
                }
                continue;
            }
            let (owner_base, owner_kind, owner_name, collection, form_file, eds_root) =
                match parts.as_slice() {
                    [folder, owner_name, collection, form_file] => {
                        let Some((_, kind)) = ROOT_COLLECTIONS
                            .iter()
                            .find(|(name, _)| name.eq_ignore_ascii_case(folder))
                        else {
                            continue;
                        };
                        (
                            format!("{folder}/{owner_name}"),
                            *kind,
                            *owner_name,
                            *collection,
                            *form_file,
                            None,
                        )
                    }
                    [
                        folder,
                        source_name,
                        nested_folder,
                        owner_name,
                        collection,
                        form_file,
                    ] if ROOT_COLLECTIONS.iter().any(|(name, kind)| {
                        *kind == eds::ROOT_KIND && name.eq_ignore_ascii_case(folder)
                    }) =>
                    {
                        let Some((_, kind)) = NESTED_COLLECTIONS.iter().find(|(name, kind)| {
                            [eds::TABLE_KIND, eds::CUBE_KIND].contains(kind)
                                && name.eq_ignore_ascii_case(nested_folder)
                        }) else {
                            continue;
                        };
                        (
                            format!("{folder}/{source_name}/{nested_folder}/{owner_name}"),
                            *kind,
                            *owner_name,
                            *collection,
                            *form_file,
                            Some((
                                key(&format!("{folder}/{source_name}.xml")),
                                (*source_name).to_owned(),
                            )),
                        )
                    }
                    _ => continue,
                };
            if collection.eq_ignore_ascii_case("Templates")
                && eds_root.is_none()
                && owned_template_owner_supported(owner_kind)
            {
                let Some(name) = Path::new(form_file)
                    .file_stem()
                    .and_then(|name| name.to_str())
                else {
                    continue;
                };
                let descriptor = key(&relative);
                let owner = key(&format!("{owner_base}.xml"));
                let ext = key(&format!("{owner_base}/{collection}/{name}/Ext"));
                let family = ResourceFamily::OwnedTemplate;
                if files.contains_key(&descriptor)
                    && files.contains_key(&owner)
                    && !ambiguous.contains(&descriptor)
                    && !ambiguous.contains(&owner)
                    && no_resource_asset(&files, &ext, family)
                {
                    resources.push(ResourceCandidate {
                        family,
                        descriptor,
                        name: name.to_owned(),
                        ext,
                        owner: Some((owner, owner_kind, owner_name.to_owned())),
                    });
                }
                continue;
            }
            if !collection.eq_ignore_ascii_case("Forms") {
                continue;
            }
            if !owned_form_owner_supported(owner_kind) {
                continue;
            }
            let Some(form_name) = Path::new(form_file)
                .file_stem()
                .and_then(|name| name.to_str())
            else {
                continue;
            };
            let stem = key(&format!("{owner_base}/{collection}/{form_name}/Ext/Form"));
            let body = format!("{stem}.xml");
            let companion = format!("{stem}/");
            if files.contains_key(&body)
                || files.contains_key(&format!("{stem}.bin"))
                || files
                    .range(companion.clone()..)
                    .next()
                    .is_some_and(|(name, _)| name.starts_with(&companion))
            {
                continue;
            }
            let owner = key(&format!("{owner_base}.xml"));
            let form = key(&relative);
            if !files.contains_key(&owner)
                || !files.contains_key(&form)
                || ambiguous.contains(&owner)
                || ambiguous.contains(&form)
                || eds_root
                    .as_ref()
                    .is_some_and(|(root, _)| !files.contains_key(root) || ambiguous.contains(root))
            {
                continue;
            }
            candidates.push(Candidate {
                owner,
                form,
                body,
                owner_kind,
                owner_name: owner_name.to_owned(),
                form_name: form_name.to_owned(),
                eds_root,
            });
        }
        Ok(Self {
            files,
            candidates,
            root_bodies,
            resources,
        })
    }

    pub(super) fn target_paths(&self) -> HashSet<String> {
        self.candidates
            .iter()
            .flat_map(|candidate| {
                [candidate.owner.clone(), candidate.form.clone()]
                    .into_iter()
                    .chain(candidate.eds_root.iter().map(|(root, _)| root.clone()))
            })
            .chain(
                self.root_bodies
                    .iter()
                    .map(|candidate| candidate.descriptor.clone()),
            )
            .chain(self.resources.iter().flat_map(|candidate| {
                std::iter::once(candidate.descriptor.clone())
                    .chain(candidate.owner.iter().map(|(path, _, _)| path.clone()))
            }))
            .collect()
    }

    fn source_identity<B: std::ops::Deref<Target = [u8]>>(
        &self,
        root: &Path,
        path: &str,
        read: &mut impl FnMut(&Path) -> Result<B>,
    ) -> Result<DescriptorIdentity> {
        let file = self
            .files
            .get(path)
            .context("source descriptor left census")?;
        let bytes = read(&root.join(PathBuf::from(&file.path)))?;
        ensure!(
            hex_sha256(&bytes).eq_ignore_ascii_case(&file.sha256),
            "source descriptor changed during omission proof: {}",
            file.path
        );
        DescriptorIdentity::read(&bytes)
    }

    pub(super) fn removed_rows<B: std::ops::Deref<Target = [u8]>>(
        &self,
        root: &Path,
        differences: &[FileDifference],
        before: &BTreeMap<String, DescriptorIdentity>,
        mut read: impl FnMut(&Path) -> Result<B>,
    ) -> Result<BTreeMap<String, String>> {
        let missing = differences
            .iter()
            .filter(|entry| entry.difference == Difference::OnlyInState)
            .map(|entry| key(&entry.path))
            .collect::<HashSet<_>>();
        let mut rows = BTreeMap::new();
        let suffix = owned_form_body_suffix()?;
        let mut sources = HashMap::new();
        for candidate in self
            .candidates
            .iter()
            .filter(|candidate| missing.contains(&candidate.body))
        {
            let (Some(old_owner), Some(old_form)) =
                (before.get(&candidate.owner), before.get(&candidate.form))
            else {
                continue;
            };
            if !sources.contains_key(&candidate.owner) {
                sources.insert(
                    candidate.owner.clone(),
                    self.source_identity(root, &candidate.owner, &mut read)?,
                );
            }
            let owner = &sources[&candidate.owner];
            let form = self.source_identity(root, &candidate.form, &mut read)?;
            if owner.kind != candidate.owner_kind
                || old_owner.kind != owner.kind
                || owner.uuid != old_owner.uuid
                || owner.name != old_owner.name
                || owner.name != candidate.owner_name
                || form.kind != FORM_KIND
                || old_form.kind != form.kind
                || !form.managed
                || !old_form.managed
                || form.uuid != old_form.uuid
                || form.name != old_form.name
                || form.name != candidate.form_name
                || form.uuid == owner.uuid
                || !owner.declares(&form)
                || !old_owner.declares(old_form)
            {
                // Leave an unproved omission to the strict state guard;
                // do not delete a row based solely on the source path.
                continue;
            }
            if let Some((path, name)) = &candidate.eds_root {
                let Some(old_root) = before.get(path) else {
                    continue;
                };
                let new_root = self.source_identity(root, path, &mut read)?;
                if new_root.name != *name
                    || new_root.name != old_root.name
                    || new_root.uuid != old_root.uuid
                    || !new_root.declares_eds_owner(owner)
                    || !old_root.declares_eds_owner(old_owner)
                    || new_root.uuid == owner.uuid
                    || new_root.uuid == form.uuid
                {
                    continue;
                }
            }
            ensure!(
                rows.insert(format!("{}.{suffix}", form.uuid), owner.uuid.clone())
                    .is_none(),
                "duplicate omitted owned Form body identity"
            );
        }
        Ok(rows)
    }

    /// An omitted Schedule is not a whole definition removal.
    pub(super) fn removed_schedule_rows<B: std::ops::Deref<Target = [u8]>>(
        &self,
        root: &Path,
        differences: &[FileDifference],
        before: &BTreeMap<String, DescriptorIdentity>,
        read: impl FnMut(&Path) -> Result<B>,
    ) -> Result<BTreeMap<String, String>> {
        self.removed_root_rows(RootBody::Schedule, root, differences, before, read)
    }

    /// An omitted Rights body retains the Role descriptor. Apply still
    /// requires its existing assigned-user/security admission proof.
    pub(super) fn removed_role_rows<B: std::ops::Deref<Target = [u8]>>(
        &self,
        root: &Path,
        differences: &[FileDifference],
        before: &BTreeMap<String, DescriptorIdentity>,
        read: impl FnMut(&Path) -> Result<B>,
    ) -> Result<BTreeMap<String, String>> {
        self.removed_root_rows(RootBody::RoleRights, root, differences, before, read)
    }

    /// Bind an omitted resource to its prior exported descriptor (and, for
    /// a separate Template, to the exact declaring owner) before removing
    /// the one physical body. Missing files within a partially supplied or
    /// differently typed body never qualify as an omission.
    pub(super) fn removed_resource_rows<B: std::ops::Deref<Target = [u8]>>(
        &self,
        root: &Path,
        differences: &[FileDifference],
        before: &BTreeMap<String, DescriptorIdentity>,
        mut read: impl FnMut(&Path) -> Result<B>,
    ) -> Result<BTreeMap<String, ResourceRemoval>> {
        let missing = differences
            .iter()
            .filter(|entry| entry.difference == Difference::OnlyInState)
            .map(|entry| key(&entry.path))
            .collect::<HashSet<_>>();
        let mut result = BTreeMap::new();
        for candidate in &self.resources {
            let Some(old) = before.get(&candidate.descriptor) else {
                continue;
            };
            let new = self.source_identity(root, &candidate.descriptor, &mut read)?;
            let family = candidate.family;
            if old.kind != family.kind()
                || old.kind != new.kind
                || old.uuid != new.uuid
                || old.name != new.name
                || new.name != candidate.name
                || (family.is_template()
                    && (new.template_type.is_none() || new.template_type != old.template_type))
            {
                continue;
            }
            let Some(prior_files) = family.prior_source_files(new.template_type) else {
                continue;
            };
            if prior_files
                .iter()
                .filter(|file| missing.contains(&key(&format!("{}/{file}", candidate.ext))))
                .count()
                != 1
            {
                continue;
            }
            let owner = if let Some((path, kind, name)) = &candidate.owner {
                let Some(old_owner) = before.get(path) else {
                    continue;
                };
                let owner = self.source_identity(root, path, &mut read)?;
                if owner.kind != *kind
                    || old_owner.kind != owner.kind
                    || old_owner.uuid != owner.uuid
                    || old_owner.name != owner.name
                    || owner.name != *name
                    || owner.uuid == new.uuid
                    || !owner.declares_template(&new)
                    || !old_owner.declares_template(old)
                {
                    continue;
                }
                owner.uuid
            } else {
                new.uuid.clone()
            };
            let removal = ResourceRemoval {
                family,
                descriptor: new.uuid,
                owner,
            };
            ensure!(
                result.insert(removal.body_name()?, removal).is_none(),
                "duplicate omitted resource body identity"
            );
        }
        Ok(result)
    }

    /// Bind the retained root descriptor to both the pinned source and
    /// actual target export before producing a typed optional body removal.
    fn removed_root_rows<B: std::ops::Deref<Target = [u8]>>(
        &self,
        family: RootBody,
        root: &Path,
        differences: &[FileDifference],
        before: &BTreeMap<String, DescriptorIdentity>,
        mut read: impl FnMut(&Path) -> Result<B>,
    ) -> Result<BTreeMap<String, String>> {
        let missing = differences
            .iter()
            .filter(|entry| entry.difference == Difference::OnlyInState)
            .map(|entry| key(&entry.path))
            .collect::<HashSet<_>>();
        let mut rows = BTreeMap::new();
        for candidate in self
            .root_bodies
            .iter()
            .filter(|candidate| candidate.family == family && missing.contains(&candidate.body))
        {
            let Some(old) = before.get(&candidate.descriptor) else {
                continue;
            };
            let new = self.source_identity(root, &candidate.descriptor, &mut read)?;
            if new.kind != family.kind()
                || old.kind != new.kind
                || old.uuid != new.uuid
                || old.name != new.name
                || new.name != candidate.name
            {
                // The strict state guard refuses an unproved omission; a
                // matching source path alone does not authorize a deletion.
                continue;
            }
            ensure!(
                rows.insert(format!("{}{}", new.uuid, family.suffix()?), new.uuid)
                    .is_none(),
                "duplicate omitted retained {} body identity",
                family.kind()
            );
        }
        Ok(rows)
    }
}
