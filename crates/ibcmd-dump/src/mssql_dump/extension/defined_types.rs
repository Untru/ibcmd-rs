//! Resolve stored uses of a defined type from the active main configuration.

use anyhow::{Context, Result, bail, ensure};
use uuid::Uuid;

use super::super::{
    ConstantValueType, build_metadata_type_indexes_from_texts, fetch::fetch_metadata_rows,
    is_defined_type_metadata_text, metadata::metadata_text_row_from_text,
    nested_headers_with_offsets_from_text, parse_defined_type_properties_from_text,
    parse_information_register_child_value_types, register_child_object_tag,
};
use super::{SqlExec, inflate_raw_deflate};

pub struct BaseDefinedType {
    pub generated_type: Uuid,
    /// `cfg:`-qualified members resolved by the existing descriptor reader.
    pub members: Vec<String>,
    /// `(information register descriptor, dimension descriptor)` identities.
    pub dimensions: Vec<(Uuid, Uuid)>,
}

pub fn read_base_defined_type(
    sql: &SqlExec,
    database: &str,
    descriptor: Uuid,
) -> Result<BaseDefinedType> {
    let mut raw = Vec::new();
    for row in fetch_metadata_rows(sql, database, "Config")? {
        if Uuid::parse_str(&row.file_name).is_err() {
            continue;
        }
        let bytes = row.binary_bytes()?;
        let text = String::from_utf8(inflate_raw_deflate(&bytes)?)?;
        raw.push((row.file_name, text));
    }
    let rows: Vec<_> = raw
        .iter()
        .filter_map(|(name, text)| {
            metadata_text_row_from_text(name, text.trim_start_matches('\u{feff}').to_owned())
        })
        .collect();
    let target = descriptor.to_string();
    let [owner] = rows
        .iter()
        .filter(|row| row.file_name.eq_ignore_ascii_case(&target))
        .collect::<Vec<_>>()[..]
    else {
        bail!("expected one main configuration descriptor for defined type {descriptor}");
    };
    ensure!(
        is_defined_type_metadata_text(&owner.text, &owner.file_name),
        "base descriptor {descriptor} is not a defined type"
    );
    let types = build_metadata_type_indexes_from_texts(&rows).references;
    let properties = parse_defined_type_properties_from_text(&owner.text, &target, &types)
        .context("cannot read base defined-type properties")?;
    let [generated] = properties.generated_types.as_slice() else {
        bail!("expected one generated type for base descriptor {descriptor}");
    };
    let generated_type = Uuid::parse_str(&generated.type_id)?;
    let generated_id = generated_type.to_string();
    let reference = types
        .get(&generated_id)
        .context("generated defined type is unindexed")?;
    let members = properties
        .value_types
        .into_iter()
        .map(|member| match member {
            ConstantValueType::Reference { reference }
            | ConstantValueType::ReferenceTypeSet { reference }
                if reference.starts_with("cfg:") && !reference.starts_with("cfg:DefinedType.") =>
            {
                Ok(reference)
            }
            _ => bail!("base defined type has an unmodeled member"),
        })
        .collect::<Result<Vec<_>>>()?;

    let mut dimensions = Vec::new();
    for (file, text) in raw {
        if file.eq_ignore_ascii_case(&target) {
            continue;
        }
        let mentions = text.to_ascii_lowercase().matches(&generated_id).count();
        if mentions == 0 {
            continue;
        }
        let row =
            metadata_text_row_from_text(&file, text.trim_start_matches('\u{feff}').to_owned())
                .with_context(|| {
                    format!("unmodeled descriptor {file} uses the base defined type")
                })?;
        ensure!(
            row.kind.as_deref() == Some("InformationRegister"),
            "defined type has an unmodeled dependency in {file} ({:?})",
            row.kind
        );
        let owner = row.header.context("dependent register has no identity")?;
        let mut affected = Vec::new();
        for (field, offset) in nested_headers_with_offsets_from_text(&row.text, &file, |_| true) {
            let Some(tag) = register_child_object_tag("InformationRegister", &row.text, offset)
            else {
                continue;
            };
            let Some(value_types) = parse_information_register_child_value_types(
                &row.text, offset, &field, tag, &types,
            ) else {
                continue;
            };
            let refers_to_type = |value: &ConstantValueType| {
                matches!(value,
                ConstantValueType::Reference { reference: name }
                | ConstantValueType::ReferenceTypeSet { reference: name } if name == reference)
            };
            if value_types.iter().any(refers_to_type) {
                ensure!(
                    tag == "Dimension" && value_types.len() == 1,
                    "defined type is not the sole type of dimension {} of {file}",
                    field.uuid
                );
                affected.push(Uuid::parse_str(&field.uuid)?);
            }
        }
        let [dimension] = affected.as_slice() else {
            bail!("expected one dependent dimension in register {file}");
        };
        ensure!(
            mentions == 1,
            "register {file} has an additional use of the defined type"
        );
        dimensions.push((Uuid::parse_str(&owner.uuid)?, *dimension));
    }
    ensure!(
        !dimensions.is_empty(),
        "base defined type has no modeled storage dependencies"
    );
    Ok(BaseDefinedType {
        generated_type,
        members,
        dimensions,
    })
}
