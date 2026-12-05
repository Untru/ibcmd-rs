//! Existing physical owner projections use the initial schema builders.

use std::collections::BTreeSet;

use anyhow::{Context, Result, bail, ensure};
use ibcmd_restructure::{
    brace::{Brace, NIL_UUID},
    descriptor::{
        AttributeWrapper, Coll, Versioned, owner_collections, validate_complete_member_collections,
    },
    schema::{
        self, FieldEntry, TaskShape, business_task_layout as workflow,
        calculation_layout as calculation,
    },
};

use super::{ObjectKind, document_attribute};
use crate::restructure::caches::slots::{RecordMap, owner_record};
use crate::restructure::{
    caches::facts::ObjectFacts as DescriptorFacts,
    catalog::{AttributeFacts, catalog_attribute},
    names::DbNames,
};

#[derive(Clone, Debug, PartialEq, Eq)]
enum PhysicalShape {
    Characteristic {
        hierarchical: bool,
        code: u32,
        fixed: bool,
        description: u32,
    },
    Account {
        code: u32,
        description: u32,
        order: u32,
    },
    Calculation {
        code: u32,
        description: u32,
        action_period: bool,
    },
    BusinessProcess {
        number_length: u32,
    },
    Task {
        number_length: u32,
        variable: bool,
        description: u32,
    },
}

/// Direct retained membership, with exact ownership and non-member state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetainedPhysicalOwner {
    pub kind: ObjectKind,
    pub uuid: String,
    pub name: String,
    pub ref_type: String,
    pub attributes: Vec<AttributeFacts>,
    shape: Brace,
    members: Vec<Brace>,
    physical: PhysicalShape,
}

/// These graph facts are proven against both active and staged reference
/// graphs; they are not inferred from the presence of a physical column.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct WorkflowShape {
    pub singleton_task: Option<u64>,
    pub processes: Vec<(u64, u64)>,
    /// Exact route-point models for retained inverse process links. They
    /// are real companion relations to be witnessed, not rebuilt.
    pub read_only_relations: Vec<schema::PhysicalTable>,
}

fn length(facts: &DescriptorFacts, property: &str) -> Result<u32> {
    Ok(u32::try_from(facts.number(property)?)?)
}

fn flag(facts: &DescriptorFacts, property: &str) -> Result<bool> {
    match facts.number(property)? {
        0 => Ok(false),
        1 => Ok(true),
        _ => bail!("invalid {property} value in retained owner"),
    }
}

/// Use the descriptor layout's old/modern envelopes, with exact constant
/// tails. The actual member body and its storage-relevant qualifiers are
/// parsed by the existing Catalog/Document helpers.
fn retained_attribute(
    item: &Brace,
    wrappers: Versioned<AttributeWrapper>,
) -> Result<AttributeFacts> {
    let Some([record, trailing]) = item.as_list() else {
        bail!("retained physical attribute has an invalid item envelope");
    };
    ensure!(
        trailing == &Brace::num(0),
        "retained physical attribute trailer differs"
    );
    let record = record
        .as_list()
        .context("retained physical attribute record")?;
    let validate = |wrapper| match (wrapper, record) {
        (AttributeWrapper::Plain(v), [version, _, _, _, _]) => version == &Brace::num(v),
        (AttributeWrapper::PlainModern(v), [version, _, _, _, _, zero, nil]) => {
            version == &Brace::num(v)
                && zero == &Brace::num(0)
                && nil == &Brace::List(vec![Brace::num(1), Brace::uuid(NIL_UUID)])
        }
        (AttributeWrapper::Hierarchical(v), [version, _, _, _, _, _]) => version == &Brace::num(v),
        (AttributeWrapper::HierarchicalModern(v), [version, _, _, _, _, _, zero, nil]) => {
            version == &Brace::num(v)
                && zero == &Brace::num(0)
                && nil == &Brace::List(vec![Brace::num(1), Brace::uuid(NIL_UUID)])
        }
        _ => false,
    };
    ensure!(
        validate(wrappers.old) || validate(wrappers.modern),
        "retained physical attribute wrapper differs"
    );
    let attribute = match wrappers.old {
        AttributeWrapper::Hierarchical(_) => catalog_attribute(item)?,
        AttributeWrapper::Plain(_) => document_attribute(item)?,
        _ => bail!("unsupported retained direct attribute wrapper"),
    };
    let supported_usage = matches!(attribute.usage, None | Some(0..=2));
    ensure!(
        attribute.indexing == Some(0) && supported_usage,
        "retained physical owner requires an unindexed direct attribute"
    );
    Ok(attribute)
}

impl RetainedPhysicalOwner {
    pub fn parse(kind: ObjectKind, row: &Brace) -> Result<Self> {
        let metadata_kind = kind.metadata_kind();
        let (record, tag) = owner_record(row)?;
        ensure!(
            RecordMap::inspect(metadata_kind, record)?
                .observations()
                .iter()
                .any(|shape| shape.declared_tag() == tag
                    && shape.expected_width() == shape.actual_width()),
            "retained physical owner record does not match a declared schema envelope"
        );
        validate_complete_member_collections(metadata_kind, row)?;
        let facts = DescriptorFacts::parse(metadata_kind, row)?;
        ensure!(
            facts.number("DataHistory")? == 0,
            "retained owner history is unrepresented"
        );
        let physical = match kind {
            ObjectKind::CharacteristicChart => {
                let hierarchical = flag(&facts, "Hierarchical")?;
                ensure!(
                    facts.number("CodeSeries")? == 0
                        && (!hierarchical || flag(&facts, "FoldersOnTop")?)
                        && facts.slot("CharacteristicExtValues")?.as_atom() == Some(NIL_UUID),
                    "retained characteristic chart topology differs from the typed projection"
                );
                PhysicalShape::Characteristic {
                    hierarchical,
                    code: length(&facts, "CodeLength")?,
                    fixed: !flag(&facts, "CodeAllowedLength")?,
                    description: length(&facts, "DescriptionLength")?,
                }
            }
            ObjectKind::AccountChart => {
                ensure!(
                    facts.number("MaxExtDimensionCount")? == 0
                        && facts.slot("ExtDimensionTypes")?.as_atom() == Some(NIL_UUID),
                    "retained account chart has unrepresented extra dimensions"
                );
                PhysicalShape::Account {
                    code: length(&facts, "CodeLength")?,
                    description: length(&facts, "DescriptionLength")?,
                    order: length(&facts, "OrderLength")?,
                }
            }
            ObjectKind::CalculationChart => {
                ensure!(
                    facts.number("CodeType")? == 1
                        && facts.number("CodeAllowedLength")? == 1
                        && facts.number("DependenceOnCalculationTypes")? == 0,
                    "retained calculation chart topology differs from the typed projection"
                );
                PhysicalShape::Calculation {
                    code: length(&facts, "CodeLength")?,
                    description: length(&facts, "DescriptionLength")?,
                    action_period: flag(&facts, "ActionPeriodUse")?,
                }
            }
            ObjectKind::BusinessProcess => {
                ensure!(
                    facts.number("NumberType")? == 1
                        && facts.number("NumberAllowedLength")? == 1
                        && facts.number("NumberPeriodicity")? == 0,
                    "retained business process number shape is unrepresented"
                );
                PhysicalShape::BusinessProcess {
                    number_length: length(&facts, "NumberLength")?,
                }
            }
            ObjectKind::Task => {
                ensure!(
                    facts.number("NumberType")? == 1
                        && facts.number("TaskNumberAutoPrefix")? == 1
                        && facts.slot("Addressing")?.as_atom() == Some(NIL_UUID)
                        && facts.slot("MainAddressingAttribute")?.as_atom() == Some(NIL_UUID),
                    "retained task number/addressing shape is unrepresented"
                );
                PhysicalShape::Task {
                    number_length: length(&facts, "NumberLength")?,
                    variable: flag(&facts, "NumberAllowedLength")?,
                    description: length(&facts, "DescriptionLength")?,
                }
            }
            _ => bail!("not a retained physical owner"),
        };
        let class = kind.attribute_class();
        let mut attributes = Vec::new();
        let mut members = Vec::new();
        let mut identities = BTreeSet::new();
        let mut names = BTreeSet::new();
        for (actual, collection, values) in owner_collections(metadata_kind, row)? {
            if actual == class {
                let Coll::Children(
                    ibcmd_metadata_model::metadata_model::metadata_kind::ATTRIBUTE_KIND,
                    wrappers,
                ) = collection
                else {
                    bail!("retained physical owner attribute collection has the wrong layout");
                };
                for item in values {
                    let attribute = retained_attribute(item, wrappers)?;
                    ensure!(
                        identities.insert(attribute.uuid.clone())
                            && names.insert(attribute.name.to_lowercase()),
                        "retained physical owner has duplicate attribute identity or name"
                    );
                    attributes.push(attribute);
                    members.push(item.clone());
                }
            } else if matches!(
                collection,
                Coll::Children(..) | Coll::TabularSections { .. } | Coll::Empty
            ) {
                ensure!(
                    values.is_empty(),
                    "retained physical owner has a separate unrepresented member relation"
                );
            }
        }
        let mut shape = row.clone();
        let collection = shape
            .as_list_mut()
            .context("owner shape is not a list")?
            .iter_mut()
            .find_map(|member| {
                let list = member.as_list_mut()?;
                (list.first().and_then(Brace::as_atom) == Some(class)).then_some(list)
            })
            .context("retained physical owner own attribute collection absent")?;
        collection.truncate(2);
        collection[1] = Brace::num(0);
        // The changed attributes must not collide with standard names,
        // including the calculation chart's standard collection properties.
        ensure!(
            attributes.iter().all(|member| {
                !(kind
                    .xdto_standard()
                    .iter()
                    .any(|name| name.eq_ignore_ascii_case(&member.name))
                    || (kind == ObjectKind::CalculationChart
                        && calculation::CHART_XDTO_PROPERTIES
                            .iter()
                            .any(|name| name.eq_ignore_ascii_case(&member.name))))
            }),
            "retained physical owner attribute aliases a standard property"
        );
        Ok(Self {
            kind,
            uuid: facts.uuid.clone(),
            name: facts.name.clone(),
            ref_type: facts.generated_type("Ref")?.type_id.clone(),
            attributes,
            shape,
            members,
            physical,
        })
    }

    pub fn check_attribute_membership(&self, after: &Self) -> Result<()> {
        ensure!(
            self.kind == after.kind && self.uuid == after.uuid && self.shape == after.shape,
            "retained physical owner changed unrelated descriptor state"
        );
        let old = self
            .attributes
            .iter()
            .map(|attribute| &attribute.uuid)
            .collect::<BTreeSet<_>>();
        let new = after
            .attributes
            .iter()
            .map(|attribute| &attribute.uuid)
            .collect::<BTreeSet<_>>();
        ensure!(
            old != new,
            "retained physical owner has no attribute membership change"
        );
        ensure!(
            self.attributes
                .iter()
                .zip(&self.members)
                .filter(|(a, _)| new.contains(&a.uuid))
                .map(|(_, m)| m)
                .eq(after
                    .attributes
                    .iter()
                    .zip(&after.members)
                    .filter(|(a, _)| old.contains(&a.uuid))
                    .map(|(_, m)| m)),
            "retained physical owner surviving attribute records changed or moved"
        );
        Ok(())
    }

    pub(crate) fn nullable(&self, attribute: &AttributeFacts, has_folder: bool) -> bool {
        matches!(
            self.physical,
            PhysicalShape::Characteristic {
                hierarchical: true,
                ..
            }
        ) && has_folder
            && matches!(attribute.usage, Some(0 | 1))
    }

    pub(crate) fn has_folder(&self) -> bool {
        matches!(
            self.physical,
            PhysicalShape::Characteristic {
                hierarchical: true,
                ..
            }
        )
    }

    pub(crate) fn entries(
        &self,
        number: u64,
        names: &DbNames,
        workflow: &WorkflowShape,
        fields: Vec<FieldEntry>,
    ) -> Result<Vec<Brace>> {
        let companion = |kind| {
            names
                .number_of(&self.uuid, kind)
                .with_context(|| format!("retained owner has no {kind} allocation"))
        };
        Ok(match self.physical {
            PhysicalShape::Characteristic {
                hierarchical,
                code,
                fixed,
                description,
            } => vec![schema::characteristic_chart_entry(
                number,
                hierarchical,
                code,
                fixed,
                description,
                fields,
            )?],
            PhysicalShape::Account {
                code,
                description,
                order,
            } => vec![schema::account_chart_entry(
                number,
                code,
                description,
                order,
                fields,
            )?],
            PhysicalShape::Calculation {
                code,
                description,
                action_period,
            } => schema::calculation_chart_entries(
                number,
                action_period
                    .then(|| companion(calculation::DISPLACEMENT_TABLE))
                    .transpose()?,
                code,
                description,
                action_period,
                &fields,
            )?,
            PhysicalShape::BusinessProcess { number_length } => schema::business_process_entries(
                number,
                companion(workflow::POINT_TABLE)?,
                number_length,
                workflow.singleton_task,
                &fields,
            )?
            .to_vec(),
            PhysicalShape::Task {
                number_length,
                variable,
                description,
            } => vec![schema::task_entry(TaskShape {
                number,
                number_length,
                variable,
                description_length: description,
                processes: &workflow.processes,
                addressing: &[],
                common: &fields,
            })?],
        })
    }
}
