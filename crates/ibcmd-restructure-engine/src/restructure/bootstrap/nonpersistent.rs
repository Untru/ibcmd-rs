//! First-publication facts for objects without application relations.
//! Their generated identities and declared assets are nevertheless part of
//! the same closed registry and search-information state as physical objects.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::bodies::template_kind::TemplateKind;
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    common::CommonResourceServiceFacts,
    compile_descriptor,
    export::{
        ExportContext, ObjectNames, decode_object, names::owned_objects_strict, write_document,
    },
    xml::MetadataXml,
};
use ibcmd_restructure::{
    brace::{Brace, NIL_UUID, parse_row_strict},
    configuration_service::inflate_complete_row,
    descriptor::{Coll, TEMPLATES, layout},
    service_cache::{
        DATA_PROCESSOR_KIND, NONPERSISTENT_FORM_REFERENCES, REPORT_AUXILIARY_VARIANT_PROPERTY,
        REPORT_KIND, TEMPLATE_KIND, TYPE_SET_ORDER, rows,
    },
};
use uuid::Uuid;

use crate::restructure::caches::{
    facts::{ObjectFacts, tabular_class},
    help_props::HelpProps,
    members::Members,
    order::iteration_order,
    plan::section_entry,
    root::{Collection, class_of_kind, kind_of_class},
    synonyms::Synonyms,
    type_index::{Entry, Section, TypeSlot},
};

const KINDS: [&str; 2] = [REPORT_KIND, DATA_PROCESSOR_KIND];

pub(super) fn admitted(kind: &str) -> bool {
    KINDS.contains(&kind)
}

pub(super) struct Nonpersistent {
    pub facts: ObjectFacts,
    pub members: Members,
    pub generated_identities: BTreeSet<Uuid>,
    pub templates: Vec<CommonResourceServiceFacts>,
    slots: Vec<TypeSlot>,
}

pub(super) fn decode(
    kind: &str,
    tree: &Brace,
    names: ObjectNames,
    compiler: &DescriptorContext,
    staged: &BTreeMap<String, &Vec<u8>>,
    context: &ExportContext,
    owned: &[super::owned_descriptors::OwnedDescriptor],
) -> Result<Nonpersistent> {
    ensure!(admitted(kind), "unknown nonpersistent family");
    let facts = ObjectFacts::parse(kind, tree)?;
    ensure!(
        facts.uuid == names.uuid && names.type_definition.is_none(),
        "invalid nonpersistent owner identity"
    );
    let members = Members::parse(kind, tree)?;
    let form_class = layout(kind)
        .context("missing nonpersistent descriptor schema")?
        .collections
        .iter()
        .find_map(|(class, collection)| matches!(collection, Coll::Forms).then_some(*class));
    let form_class = form_class.context("missing nonpersistent form collection")?;
    ensure!(
        members
            .others
            .iter()
            .all(|(class, _)| class == form_class || class == TEMPLATES),
        "initial {kind} has an unmeasured owned collection"
    );
    let mut templates = Vec::new();
    for (kind, id) in owned_objects_strict(tree)? {
        if kind != TEMPLATE_KIND {
            continue;
        }
        let descriptor = owned
            .iter()
            .find(|node| node.id == id && node.kind == kind)
            .context("missing declared nonpersistent template")?;
        let row = parse_row_strict(&inflate_complete_row(
            staged
                .get(&id)
                .context("missing nonpersistent template row")?,
        )?)?;
        let xml = write_document(&decode_object(kind, &row, context)?, &context.version);
        let reconstructed = compile_descriptor(
            kind,
            &compiler.root.join(&descriptor.path),
            xml.as_bytes(),
            compiler,
        )?;
        ensure!(
            parse_row_strict(&reconstructed)? == row,
            "owned Template descriptor has an unrepresented stored field"
        );
        let document = MetadataXml::parse(xml.as_bytes())?;
        let object = document.object()?;
        let properties = object
            .child("Properties")
            .context("missing Template properties")?;
        let header = ibcmd_metadata_model::metadata_model::common::Header::from_properties(
            object.attr("uuid").context("missing Template identity")?,
            properties,
        );
        ensure!(header.uuid == id, "owned Template identity differs");
        let template_type = TemplateKind::parse(
            properties
                .child_text("TemplateType")
                .context("missing Template kind")?,
        )?;
        templates.push(CommonResourceServiceFacts {
            header,
            template_type: Some(template_type.as_str()),
        });
    }
    if kind == REPORT_KIND
        && let Some(id) = super::owned_forms::referenced_role(&facts, "MainDataCompositionSchema")?
    {
        ensure!(
            templates.iter().any(|template| template.header.uuid == id
                && template.template_type == Some(TemplateKind::DataCompositionSchema.as_str())),
            "Report MainDataCompositionSchema has no declared owned composition template"
        );
        ensure!(
            staged.contains_key(&format!("{id}.0")),
            "Report MainDataCompositionSchema has no body"
        );
    }
    for property in ["VariantsStorage", "SettingsStorage"] {
        if facts.names().any(|name| name == property) {
            ensure!(
                facts.slot(property)?.as_atom() == Some(NIL_UUID),
                "initial {kind} {property} consequence is not represented"
            );
        }
    }
    ensure!(
        facts.generated.len() == 2
            && facts.sections.len() == members.sections.len()
            && facts
                .sections
                .iter()
                .zip(&members.sections)
                .all(|(facts, member)| facts.uuid == member.uuid),
        "nonpersistent generated owner or member inventory differs"
    );
    let mut slots = Vec::new();
    for (index, category) in ["Object", "Manager"].into_iter().enumerate() {
        let generated = facts.generated_type(category)?;
        slots.push(TypeSlot {
            type_id: generated.type_id.clone(),
            value_id: generated.value_id.clone(),
            index: u32::try_from(index)?,
        });
    }
    let mut generated_identities = BTreeSet::new();
    for id in slots
        .iter()
        .flat_map(|slot| [&slot.type_id, &slot.value_id])
        .chain(
            facts
                .sections
                .iter()
                .flat_map(|section| section.types.iter().flat_map(|(ty, value)| [ty, value])),
        )
    {
        ensure!(
            crate::text::is_uuid_text(id),
            "invalid nonpersistent generated identity"
        );
        let uuid = Uuid::parse_str(id)?;
        ensure!(
            !uuid.is_nil()
                && generated_identities.insert(uuid)
                && TYPE_SET_ORDER
                    .iter()
                    .all(|reserved| !reserved.eq_ignore_ascii_case(id)),
            "nonpersistent generated identity is nil, aliased or reserved"
        );
    }
    let listed = names
        .types
        .iter()
        .flat_map(|generated| [&generated.type_id, &generated.value_id])
        .map(|id| Uuid::parse_str(id))
        .collect::<std::result::Result<BTreeSet<_>, _>>()?;
    ensure!(
        names.types.len().checked_mul(2) == Some(generated_identities.len())
            && listed == generated_identities,
        "nonpersistent generated member identities differ from descriptor graph"
    );
    Ok(Nonpersistent {
        facts,
        members,
        generated_identities,
        templates,
        slots,
    })
}

impl Nonpersistent {
    pub(super) fn template_records(
        &self,
        class: &str,
        classes: &mut Vec<String>,
    ) -> Result<Vec<crate::si::NewRecord>> {
        if class != TEMPLATES {
            return Ok(Vec::new());
        }
        self.templates
            .iter()
            .map(|template| {
                Ok(crate::si::NewRecord {
                    uuid: template.header.uuid.clone(),
                    parent: self.facts.uuid.clone(),
                    kind: crate::restructure::caches::registry::initial_class(classes, class)?,
                    name: template.header.name.clone(),
                    synonyms: super::escaped_synonyms(template.header.synonym.clone()),
                    flags: (0, 0),
                })
            })
            .collect()
    }
}

pub(super) fn append_type_index(
    owners: &[Nonpersistent],
    collections: &[Collection],
    sections: &mut Vec<Section>,
) -> Result<()> {
    for kind in KINDS {
        let family = owners
            .iter()
            .filter(|owner| owner.facts.kind == kind)
            .collect::<Vec<_>>();
        if family.is_empty() {
            continue;
        }
        let class = class_of_kind(kind).context("missing nonpersistent class")?;
        let collection = collections
            .iter()
            .find(|collection| collection.class == class)
            .context("missing nonpersistent root collection")?;
        let order = iteration_order(collection.objects.iter().map(String::as_str))?;
        let mut entries = Vec::new();
        entries.try_reserve_exact(order.len())?;
        for id in order {
            let owner = family
                .iter()
                .find(|owner| owner.facts.uuid == id)
                .context("missing verified nonpersistent owner")?;
            entries.push(Entry {
                object: id.to_owned(),
                types: owner.slots.clone(),
            });
        }
        ensure!(entries.len() == family.len(), "unused nonpersistent owner");
        sections.push(Section {
            class: class.to_owned(),
            entries,
        });
        let nested = family
            .iter()
            .flat_map(|owner| &owner.facts.sections)
            .collect::<Vec<_>>();
        if !nested.is_empty() {
            let order = iteration_order(nested.iter().map(|section| section.uuid.as_str()))?;
            let entries = order
                .into_iter()
                .map(|id| {
                    nested
                        .iter()
                        .find(|section| section.uuid == id)
                        .map(|section| section_entry(section))
                        .context("missing declared nonpersistent tabular section")
                })
                .collect::<Result<Vec<_>>>()?;
            sections.push(Section {
                class: tabular_class(kind)
                    .context("missing nonpersistent section class")?
                    .to_owned(),
                entries,
            });
        }
    }
    Ok(())
}

pub(super) fn add_services(
    owners: &[Nonpersistent],
    owned: &super::owned_forms::InitialOwnedForms,
    collections: &[Collection],
    service: &mut BTreeMap<&'static str, Vec<u8>>,
) -> Result<()> {
    if owners.is_empty() {
        return Ok(());
    }
    let mut help = HelpProps::parse(&service[rows::HELP_PROPS])?;
    let mut synonyms = Synonyms::parse(&service[rows::SYNONYMS])?;
    let mut roles = BTreeMap::new();
    for owner in owners {
        let facts = &owner.facts;
        help.entries.push(HelpProps::nonpersistent_entry(facts)?);
        let properties = facts.names().collect::<BTreeSet<_>>();
        let validate = |id: &str| -> Result<()> {
            ensure!(
                owned
                    .forms
                    .iter()
                    .any(|form| form.owner == facts.uuid && form.facts.header.uuid == id),
                "nonpersistent owner reference has no admitted owned Form"
            );
            Ok(())
        };
        for (property, role) in NONPERSISTENT_FORM_REFERENCES {
            if properties.contains(property)
                && let Some(id) = super::owned_forms::referenced_role(facts, property)?
            {
                validate(id)?;
                roles.entry(id.to_owned()).or_insert(*role);
            }
        }
        // Native 8.5 retains AuxiliaryVariantForm in the descriptor but
        // does not write a search-property role for it.
        if properties.contains(REPORT_AUXILIARY_VARIANT_PROPERTY)
            && let Some(id) =
                super::owned_forms::referenced_role(facts, REPORT_AUXILIARY_VARIANT_PROPERTY)?
        {
            validate(id)?;
        }
        for property in ["ExtendedPresentation", "Explanation"] {
            let values = facts.localized(property)?;
            if !values.is_empty() {
                synonyms.add_initial_object(
                    property,
                    &facts.uuid,
                    &values,
                    collections,
                    &kind_of_class,
                )?;
            }
        }
    }
    for form in &owned.forms {
        if let Some(role) = roles.get(&form.facts.header.uuid) {
            help.entries
                .push(HelpProps::owned_form_entry(&form.facts.header.uuid, *role));
        }
    }
    service.insert(rows::HELP_PROPS, help.render());
    service.insert(rows::SYNONYMS, synonyms.render());
    Ok(())
}
