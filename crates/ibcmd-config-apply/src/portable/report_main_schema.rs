//! The ordinary File lifecycle of a retained Report's single primary schema.

use std::collections::BTreeSet;

use anyhow::{Context, Result, ensure};
use ibcmd_compiler::compiler::bodies::dcs::{
    DcsBodyLayout, DcsTemplateKind, decode_compatible_dcs,
};
use ibcmd_compiler::compiler::bodies::template::TemplateKind;
use ibcmd_metadata_model::metadata_model::{
    common::{Template, validate_registry_identity},
    root::export::configuration_service_facts,
};
use ibcmd_module_blob::{DeletedEntryKind, parse_deleted_plain};
use ibcmd_restructure::{
    brace::{Brace, NIL_UUID, parse_row_strict},
    configuration_service::parse_root_plain,
    descriptor::{REPORT_MAIN_SCHEMA_PROPERTY, TEMPLATES, layout},
    names::deflate,
    service_cache::{CACHE_ORDER, SI_SUFFIX, SI_VERSIONS, configuration_rows as service, rows},
};
use ibcmd_restructure_engine::{
    restructure::{
        bootstrap::BootstrapProfile,
        caches::{
            facts::ObjectFacts,
            help_props::HelpProps,
            root::{collections, kind_of_class},
            slots::{OwnerBranch, RecordMap, owner_record},
        },
    },
    si,
};
use ibcmd_schema::metadata_kind::{REPORT_KIND, TEMPLATE_BODY_SUFFIX};
use uuid::Uuid;

use super::{
    ExistingStructuralBuild,
    check::{Rows, inventory, is_service, xml_dialect},
    structural,
};
use crate::snapshot::{ConfigurationSnapshot, StoredTimestamp};

#[derive(Clone, Debug)]
pub(crate) struct ReportSchemaPublication {
    changed: BTreeSet<String>,
    removed: BTreeSet<String>,
    registry: Vec<u8>,
    help_props: Vec<u8>,
    epoch: Vec<u8>,
}

fn read_descriptor(rows: &Rows<'_>, id: &str) -> Result<Brace> {
    parse_row_strict(&rows.plain(id)?.context("declared descriptor missing")?)
}

fn report_shape(row: &Brace, id: &str, profile: BootstrapProfile) -> Result<Brace> {
    let facts = ObjectFacts::parse(REPORT_KIND, row)?;
    let reference = facts
        .slot(REPORT_MAIN_SCHEMA_PROPERTY)?
        .as_atom()
        .context("Report primary schema is not an identity")?;
    ensure!(facts.uuid == id, "Report descriptor identity differs");
    let (record, tag) = owner_record(row)?;
    ensure!(
        RecordMap::inspect(REPORT_KIND, record)?
            .observations()
            .iter()
            .any(|possible| {
                possible.expected_width() == record.len()
                    && match possible.branch() {
                        OwnerBranch::Before8_3_27 => false,
                        OwnerBranch::From8_3_27 => true,
                        OwnerBranch::From8_5_1 => profile != BootstrapProfile::Platform83,
                        OwnerBranch::From8_5_4 => profile == BootstrapProfile::Platform854,
                    }
            }),
        "Report descriptor width does not match the measured profile"
    );
    let mut normalized = row.clone();
    let Brace::List(items) = &mut normalized else {
        anyhow::bail!("invalid Report descriptor");
    };
    let [_, Brace::List(fields), count, collections @ ..] = items.as_mut_slice() else {
        anyhow::bail!("incomplete Report descriptor");
    };
    let layout = layout(REPORT_KIND).context("Report descriptor layout missing")?;
    ensure!(
        count.as_atom() == Some(layout.collections.len().to_string().as_str())
            && collections.len() == layout.collections.len(),
        "Report descriptor collection inventory differs"
    );
    for (collection, &(class, _)) in collections.iter_mut().zip(layout.collections) {
        let Brace::List(items) = collection else {
            anyhow::bail!("invalid Report descriptor collection");
        };
        let expected = if class == TEMPLATES && reference != NIL_UUID {
            vec![Brace::atom(class), Brace::num(1), Brace::atom(reference)]
        } else {
            vec![Brace::atom(class), Brace::num(0)]
        };
        ensure!(
            *items == expected,
            "Report mixes an unrepresented owned member"
        );
        *items = vec![Brace::atom(class), Brace::num(0)];
    }
    let map = RecordMap::new(REPORT_KIND, tag)?;
    let slot = map.names[REPORT_MAIN_SCHEMA_PROPERTY];
    fields[slot] = Brace::nil_uuid();
    Ok(normalized)
}

fn schema_leaf(rows: &Rows<'_>, owner: &str, id: &str, body: &str) -> Result<si::NewRecord> {
    let template = Template::from_owned_brace(&read_descriptor(rows, id)?)?;
    ensure!(
        template.header.uuid == id
            && TemplateKind::from_metadata_code(template.template_type)?
                == TemplateKind::DataCompositionSchema,
        "Report primary schema must name its complete DataCompositionSchema Template"
    );
    validate_registry_identity(&template.header.name, &template.header.synonym)?;
    // The strict row boundary rejects trailing compressed bytes. The
    // compatible reader alone also accepts direct XML; this route does not.
    rows.plain(body)?
        .context("Report primary schema body is missing")?;
    let packed = rows
        .stored(body)
        .context("Report primary schema body disappeared")?;
    ensure!(
        decode_compatible_dcs(DcsTemplateKind::Schema, &packed)?.layout()
            == DcsBodyLayout::NativeThreeDocument,
        "Report primary schema body is not the measured framed layout"
    );
    Ok(si::NewRecord {
        uuid: id.to_owned(),
        parent: owner.to_owned(),
        kind: 0,
        name: template.header.name,
        synonyms: template
            .header
            .synonym
            .into_iter()
            .map(|(language, text)| (language, text.replace('"', "\"\"")))
            .collect(),
        flags: (0, 0),
    })
}

impl ReportSchemaPublication {
    pub(crate) fn plan(
        source: &ConfigurationSnapshot,
        profile: BootstrapProfile,
        build: Option<ExistingStructuralBuild>,
    ) -> Result<Option<Self>> {
        let old = Rows::new(&source.active)?;
        let staged = Rows::new(&source.staged)?;
        // Whole-tree import provides a closed stage including its deletion
        // list. Leave partial stages to their existing held planner.
        if !staged.contains(service::DELETED) {
            return Ok(None);
        }
        let active_names = old
            .names()
            .filter(|name| !is_service(name))
            .collect::<BTreeSet<_>>();
        let staged_names = staged
            .names()
            .filter(|name| !is_service(name) && name.as_str() != service::DELETED)
            .collect::<BTreeSet<_>>();
        let added = staged_names
            .difference(&active_names)
            .copied()
            .collect::<Vec<_>>();
        let removed = active_names
            .difference(&staged_names)
            .copied()
            .collect::<Vec<_>>();
        let (id, body, removing) = match (added.as_slice(), removed.as_slice()) {
            ([id, body], []) => (*id, *body, false),
            ([], [id, body]) => (*id, *body, true),
            _ => return Ok(None),
        };
        if !Uuid::parse_str(id).is_ok_and(|id| !id.is_nil())
            || *body != format!("{id}.{TEMPLATE_BODY_SUFFIX}")
        {
            return Ok(None);
        }
        let root = parse_root_plain(&old.plain(service::ROOT)?.context("missing active root")?)?;
        let configuration = read_descriptor(&old, &root.configuration_uuid)?;
        let facts = configuration_service_facts(&configuration)?;
        let Some((_, reports)) = facts.children.iter().find(|(kind, _)| kind == REPORT_KIND) else {
            return Ok(None);
        };
        let changed = reports
            .iter()
            .filter(|name| {
                old.contains(name) && staged.contains(name) && !old.same_bytes(&staged, name)
            })
            .collect::<Vec<_>>();
        let [owner] = changed.as_slice() else {
            return Ok(None);
        };
        let before = read_descriptor(&old, owner)?;
        let after = read_descriptor(&staged, owner)?;
        let expected = if removing {
            (id.as_str(), NIL_UUID)
        } else {
            (NIL_UUID, id.as_str())
        };
        let has_reference = |tree: &Brace, reference: &str| -> Result<bool> {
            Ok(ObjectFacts::parse(REPORT_KIND, tree)?
                .slot(REPORT_MAIN_SCHEMA_PROPERTY)?
                .as_atom()
                == Some(reference))
        };
        if !has_reference(&before, expected.0)? || !has_reference(&after, expected.1)? {
            return Ok(None);
        }
        let build = build
            .context("Report primary schema publication requires an exact File target build")?;
        ensure!(
            build.profile() == profile,
            "Report target build does not match the File profile"
        );
        ensure!(
            root.is_unsigned()
                && facts.compatibility
                    == ibcmd_platform_spec::platform::of_xml_dialect(xml_dialect(profile))
                        .compatibility_packed(),
            "Report schema publication requires the measured unsigned compatibility"
        );
        ensure!(
            report_shape(&before, owner, profile)? == report_shape(&after, owner, profile)?,
            "Report primary schema changes an unrelated owner property"
        );
        ensure!(
            !facts.children.iter().any(|(_, ids)| ids.contains(id)),
            "Report schema aliases a declared root object"
        );
        let groups = collections(&configuration);
        let mut owners = groups.iter().filter(|group| group.objects.contains(*owner));
        let owner_class = &owners
            .next()
            .context("Report Registry class missing")?
            .class;
        ensure!(
            owners.next().is_none() && kind_of_class(owner_class) == Some(REPORT_KIND),
            "Report declaration has an ambiguous Registry class"
        );
        let prior = old.versions()?;
        let next = staged.versions()?;
        inventory(&old, None, &prior, Some(profile))?;
        inventory(&old, Some(&staged), &next, Some(profile))?;
        prior.validate_initial_inventory(&old.names().cloned().collect())?;
        next.validate_initial_inventory(
            &staged
                .names()
                .filter(|name| name.as_str() != service::DELETED)
                .cloned()
                .collect(),
        )?;
        ensure!(
            [service::ROOT, service::VERSION]
                .iter()
                .all(|name| old.same_bytes(&staged, name) && old.same_attributes(&staged, name))
                && old.same_attributes(&staged, service::VERSIONS)
                && old.same_attributes(&staged, owner)
                && prior.entries.get(*owner) != next.entries.get(*owner)
                && !Uuid::parse_str(&prior.generation)?.is_nil()
                && !Uuid::parse_str(&next.generation)?.is_nil()
                && prior.generation != next.generation,
            "Report primary schema changes root/version or lacks a distinct owner generation"
        );
        for name in active_names.intersection(&staged_names) {
            if *name != *owner {
                ensure!(
                    old.same_bytes(&staged, name)
                        && old.same_attributes(&staged, name)
                        && prior.entries.get(*name) == next.entries.get(*name),
                    "Report primary schema changes unrelated held row or version {name}"
                );
            }
        }
        let deleted_entries = parse_deleted_plain(
            &staged
                .plain(service::DELETED)?
                .context("whole-tree deletion marker missing")?,
        )?;
        let expected_deleted = if removing {
            BTreeSet::from([id.as_str(), body.as_str()])
        } else {
            BTreeSet::new()
        };
        ensure!(
            deleted_entries.len() == expected_deleted.len()
                && deleted_entries.iter().all(|(_, flag)| {
                    DeletedEntryKind::from_wire(*flag) == Some(DeletedEntryKind::PhysicalRow)
                })
                && deleted_entries
                    .iter()
                    .map(|(name, _)| name.as_str())
                    .collect::<BTreeSet<_>>()
                    == expected_deleted,
            "Report primary schema deletion list differs from the proved leaf"
        );
        let containing_rows = if removing { &old } else { &staged };
        let containing_parts = if removing {
            &source.active
        } else {
            &source.staged
        };
        ensure!(
            containing_parts
                .iter()
                .filter(|part| part.name.eq_ignore_ascii_case(id)
                    || part.name.eq_ignore_ascii_case(body))
                .all(|part| (part.name == *id || part.name == *body) && part.attributes == 0),
            "Report primary schema has unmeasured storage flags or row spelling"
        );
        let leaf = schema_leaf(containing_rows, owner, id, body)?;
        let params = Rows::new(&source.params)?;
        let cache_inventory = CACHE_ORDER
            .iter()
            .map(|name| name.to_ascii_lowercase())
            .collect::<BTreeSet<_>>();
        ensure!(
            params
                .names()
                .filter(|name| name.ends_with(SI_SUFFIX))
                .eq(cache_inventory.iter()),
            "Report primary schema requires the complete measured SI cache inventory"
        );
        let registry = params
            .plain(rows::REGISTRY)?
            .context("Report Registry is missing")?;
        let registry = si::transition_single_owned_leaf(
            &registry,
            &root.configuration_uuid,
            owner_class,
            TEMPLATES,
            leaf,
            removing,
        )?;
        let help = params
            .plain(rows::HELP_PROPS)?
            .context("Report HelpProps is missing")?;
        let mut help_props = HelpProps::parse(&help)?;
        ensure!(
            help_props.render() == help,
            "Report HelpProps has unrepresented serialization"
        );
        help_props.replace_report_main_schema(owner, expected.0, expected.1)?;
        let epoch = params
            .stored(SI_VERSIONS)
            .context("Report cache epoch missing")?;
        Ok(Some(Self {
            changed: added
                .into_iter()
                .cloned()
                .chain([(**owner).clone()])
                .collect(),
            removed: removed.into_iter().cloned().collect(),
            registry: deflate(&registry)?,
            help_props: deflate(&help_props.render())?,
            epoch: si::renew_cache_versions(&epoch)?,
        }))
    }

    pub(super) fn retain_stage(&self, output: &mut ConfigurationSnapshot) {
        output.staged.retain(|row| {
            row.name.eq_ignore_ascii_case(service::VERSIONS)
                || self.changed.contains(&row.name.to_ascii_lowercase())
        });
        output
            .active
            .retain(|row| !self.removed.contains(&row.name.to_ascii_lowercase()));
    }

    pub(super) fn publish(
        &self,
        output: &mut ConfigurationSnapshot,
        now: &StoredTimestamp,
    ) -> Result<()> {
        structural::replace(
            &mut output.params,
            rows::REGISTRY,
            &self.registry,
            true,
            now,
        )?;
        structural::replace(
            &mut output.params,
            rows::HELP_PROPS,
            &self.help_props,
            true,
            now,
        )?;
        structural::replace(&mut output.params, SI_VERSIONS, &self.epoch, false, now)?;
        for row in &mut output.params {
            if CACHE_ORDER
                .iter()
                .any(|name| name.eq_ignore_ascii_case(&row.name))
            {
                row.creation = now.clone();
                row.modified = now.clone();
            }
        }
        Ok(())
    }
}
