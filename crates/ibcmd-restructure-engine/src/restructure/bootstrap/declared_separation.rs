//! Read-only declaration preflight. No system schema, security/tenant state
//! or runtime data is read or generated here. A verified declaration still
//! requires a separate complete physical lifecycle before publication.

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    brace::{Brace, parse_row_strict},
    export::object_names,
    root::export::ConfigurationServiceFacts,
    simple::export::{
        DeclaredSessionParameter, common_attribute_separator_identity, declared_session_parameter,
    },
};
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    schema::common_attribute_layout::{self as layout, SeparatedDataUse, SessionParameterLayout},
    service_cache::{CATALOG_KIND, DOCUMENT_KIND},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};
use uuid::Uuid;

use crate::restructure::{catalog::type_entries, common::CommonAttribute};

/// Only the ordinary metadata declaration's identity and measured use mode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredSeparator {
    pub metadata_id: Uuid,
    pub name: String,
    pub mode: SeparatedDataUse,
}

/// Typed refusal: the declared metadata prerequisites were checked, but no
/// physical application or access-state semantics have been established.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingSeparationPhysicalLifecycle {
    pub declarations: Vec<DeclaredSeparator>,
}

impl fmt::Display for MissingSeparationPhysicalLifecycle {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("initial data-separation declaration requires complete verified system schema and service lifecycle before physical publication: ")?;
        for (index, declared) in self.declarations.iter().enumerate() {
            if index > 0 {
                formatter.write_str(", ")?;
            }
            write!(
                formatter,
                "{} ({})",
                declared.name,
                declared.mode.xml_name()
            )?;
        }
        Ok(())
    }
}

impl std::error::Error for MissingSeparationPhysicalLifecycle {}

fn descriptor(staged: &BTreeMap<String, &Vec<u8>>, id: &str) -> Result<Brace> {
    let bytes = staged
        .get(id)
        .context("missing declared data-separation metadata descriptor")?;
    parse_row_strict(&inflate_complete_row(bytes)?)
}

fn uuid(text: &str, allow_nil: bool) -> Result<Uuid> {
    let id = Uuid::parse_str(text)?;
    ensure!(
        id.to_string() == text && (allow_nil || !id.is_nil()),
        "invalid declared data-separation metadata identity"
    );
    Ok(id)
}

fn reference(fields: &[Brace], slot: usize) -> Result<Option<Uuid>> {
    let row = fields
        .get(slot)
        .and_then(Brace::as_list)
        .context("missing declared data-separation reference")?;
    ensure!(
        row.len() == layout::REFERENCE_WRAPPER_FIELDS
            && row.first() == Some(&Brace::num(layout::REFERENCE_WRAPPER_VERSION)),
        "invalid declared data-separation reference framing"
    );
    let id = uuid(
        row[layout::REFERENCE_WRAPPER_ID]
            .as_atom()
            .context("missing declared data-separation reference identity")?,
        true,
    )?;
    Ok((!id.is_nil()).then_some(id))
}

fn ordinary_conditions(fields: &[Brace]) -> Result<()> {
    ensure!(
        reference(fields, layout::CONDITIONAL_REFERENCE_SLOT)?.is_none(),
        "conditional data-separation metadata is outside the measured declaration cohort"
    );
    ensure!(
        layout::ADDITIONAL_SEPARATION_SETTINGS_SLOTS.iter().all(
            |&slot| fields.get(slot) == Some(&Brace::num(layout::ADDITIONAL_SETTINGS_DONT_USE))
        ),
        "additional data-separation settings are outside the measured declaration cohort"
    );
    let items = fields[layout::CONTENT_SLOT]
        .as_list()
        .context("missing declared content")?;
    // Exact shape/count/identity/use were already checked by the shared
    // CommonAttribute reader. The simple measured cohort has no conditional
    // content declaration; do not interpret or discard conditional semantics.
    for pair in items[layout::CONTENT_ITEMS_START..].chunks(layout::CONTENT_ITEM_WIDTH) {
        let use_fields = pair[layout::CONTENT_ITEM_USE_SLOT]
            .as_list()
            .context("missing declared content condition")?;
        let condition = use_fields[layout::CONTENT_CONDITION_SLOT]
            .as_atom()
            .context("missing declared content condition identity")?;
        ensure!(
            uuid(condition, true)?.is_nil(),
            "conditional owner data-separation metadata is outside the measured declaration cohort"
        );
    }
    Ok(())
}

fn boolean_pattern(pattern: &Brace) -> bool {
    pattern
        == &Brace::List(vec![
            Brace::str(SessionParameterLayout::TYPE_PATTERN_NAME),
            Brace::List(vec![Brace::str(SessionParameterLayout::BOOLEAN_TYPE_TAG)]),
        ])
}

fn ordinary_value_pattern(pattern: &Brace) -> Result<()> {
    let Some([tag, item]) = pattern.as_list() else {
        anyhow::bail!("unclassified data-separation declared value type");
    };
    let fields = item
        .as_list()
        .context("invalid data-separation declared value type")?;
    ensure!(
        tag.as_str() == Some(SessionParameterLayout::TYPE_PATTERN_NAME)
            && fields.len() == SessionParameterLayout::BOUNDED_STRING_TYPE_FIELDS
            && fields.first().and_then(Brace::as_str)
                == Some(SessionParameterLayout::STRING_TYPE_TAG),
        "data-separation value type is outside the measured bounded string declaration cohort"
    );
    let length = fields[SessionParameterLayout::STRING_LENGTH_SLOT]
        .as_atom()
        .and_then(|text| {
            text.parse::<u64>()
                .ok()
                .filter(|length| length.to_string() == text && *length > 0)
        });
    let length_mode = fields[SessionParameterLayout::STRING_LENGTH_MODE_SLOT]
        .as_atom()
        .and_then(|text| {
            text.parse::<i64>()
                .ok()
                .filter(|mode| mode.to_string() == text)
        });
    let measured_mode = matches!(
        length_mode,
        Some(
            SessionParameterLayout::STRING_LENGTH_FIXED
                | SessionParameterLayout::STRING_LENGTH_VARIABLE
        )
    );
    ensure!(
        length.is_some() && measured_mode,
        "invalid bounded string data-separation declaration"
    );
    type_entries(pattern).context("unclassified data-separation declared value type")?;
    Ok(())
}

/// Called only after the initial root and staged versions census have been
/// verified. The returning data is a blocker diagnostic, never a write plan.
pub(super) fn inspect(
    root: &ConfigurationServiceFacts,
    staged: &BTreeMap<String, &Vec<u8>>,
) -> Result<Vec<DeclaredSeparator>> {
    let children = &root.children;
    let mut candidates = Vec::new();
    let mut names = BTreeSet::new();
    for (_, ids) in children.iter().filter(|(kind, _)| kind == layout::KIND) {
        for id in ids {
            let tree = descriptor(staged, id)?;
            let (actual, name, separates) = common_attribute_separator_identity(&tree)?;
            ensure!(
                uuid(&actual, false)? == uuid(id, false)?
                    && !name.is_empty()
                    && !name.chars().any(char::is_control)
                    && names.insert(name.to_lowercase()),
                "ambiguous declared common attribute identity"
            );
            if separates {
                candidates.try_reserve(1)?;
                candidates.push((tree, actual, name));
            }
        }
    }
    if candidates.is_empty() {
        return Ok(Vec::new());
    }

    // The root declares parameter and owner identities; a row elsewhere in
    // the stage cannot substitute for one of those declarations.
    let mut identities = BTreeSet::from([
        super::wire_uuid(&root.uuid)?,
        super::wire_uuid(&root.module_group_uuid)?,
    ]);
    let mut declared = BTreeMap::new();
    for (kind, ids) in children {
        for id in ids {
            let identity = uuid(id, false)?;
            ensure!(
                staged.contains_key(id) && identities.insert(identity),
                "ambiguous or missing declared data-separation metadata member"
            );
            declared.insert(identity, kind.as_str());
        }
    }
    let mut parameter_names = BTreeSet::new();
    let mut parameters = BTreeMap::new();
    for (&id, &kind) in &declared {
        if kind != SessionParameterLayout::KIND {
            continue;
        }
        let row = descriptor(staged, &id.to_string())?;
        let parameter = declared_session_parameter(&row)?;
        ensure!(
            uuid(&parameter.uuid, false)? == id
                && !parameter.name.is_empty()
                && !parameter.name.chars().any(char::is_control),
            "SessionParameter descriptor differs from its declared identity"
        );
        ensure!(
            parameter_names.insert(parameter.name.to_lowercase()),
            "duplicate declared SessionParameter name"
        );
        parameters.insert(id, parameter);
    }
    let mut result = Vec::new();
    result.try_reserve_exact(candidates.len())?;
    for (tree, id, name) in candidates {
        let attribute = CommonAttribute::parse_descriptor(&tree)?;
        ensure!(
            attribute.separates_data && attribute.uuid == id && attribute.name == name,
            "common attribute readers disagree on declared data separation"
        );
        ensure!(
            attribute.indexing == layout::NO_INDEXING_CODE,
            "unclassified data-separation indexing outside the ordinary measured declaration cohort"
        );
        let fields = tree
            .as_list()
            .and_then(|row| row.get(layout::ROW_PAYLOAD_SLOT))
            .and_then(Brace::as_list)
            .context("missing declared data-separation record")?;
        ordinary_conditions(fields)?;
        let value_id = reference(fields, layout::VALUE_PARAMETER_SLOT)?
            .context("data-separation declaration has no value SessionParameter")?;
        let use_id = reference(fields, layout::USE_PARAMETER_SLOT)?
            .context("data-separation declaration has no use SessionParameter")?;
        ensure!(
            value_id != use_id,
            "ambiguous data-separation parameter identity"
        );
        let parameter = |id: Uuid| -> Result<&DeclaredSessionParameter> {
            parameters
                .get(&id)
                .context("data-separation reference is not a declared SessionParameter")
        };
        let value = parameter(value_id)?;
        let usage = parameter(use_id)?;
        ensure!(
            value.pattern == attribute.pattern,
            "data-separation value parameter type differs from declared common attribute"
        );
        // Reuse the measured primitive type parser. The declaration proof
        // does not claim support for arbitrary physical reference/alias types.
        ordinary_value_pattern(&value.pattern)?;
        ensure!(
            boolean_pattern(&usage.pattern),
            "data-separation use parameter must have the ordinary Boolean declaration"
        );
        for owner_id in attribute.content.keys() {
            let identity = uuid(owner_id, false)?;
            let kind = declared
                .get(&identity)
                .context("data-separation content references an undeclared owner")?;
            let measured_owner = matches!(
                *kind,
                CATALOG_KIND
                    | DOCUMENT_KIND
                    | super::information_registers::KIND
                    | super::accumulation_registers::KIND
            );
            ensure!(
                measured_owner,
                "data-separation content owner is outside the measured declaration cohort"
            );
            let row = descriptor(staged, owner_id)?;
            ensure!(
                uuid(&object_names(kind, &row)?.uuid, false)? == identity,
                "data-separation content owner descriptor differs from its declaration"
            );
        }
        result.push(DeclaredSeparator {
            metadata_id: uuid(&id, false)?,
            name,
            mode: if attribute.independent {
                SeparatedDataUse::Independently
            } else {
                SeparatedDataUse::IndependentlyAndSimultaneously
            },
        });
    }
    Ok(result)
}
