//! Schema bindings and wire values specific to application objects.
use anyhow::{Result, anyhow, bail};
use ibcmd_format_schema::{
    ObjectKind, ProfileId, basic_db_object::StandardTabularSectionSpec,
    basic_feature::FILL_CHECKING_VALUES, chart_of_accounts, chart_of_calculation_types,
};
use ibcmd_restructure::{brace::Brace, brace_list};

use crate::db_object_codec::DbObjectWireSpec;
use crate::ir::{DbWriteCompat, IrValue, RefResolver, StandardSectionIr};
use crate::style_codec;
use crate::typed_value::{
    OwnerContext, decode_enum_xml_str, decode_localized_brace, decode_standard_attributes_brace,
    encode_enum_wire, encode_standard_attributes_brace,
};
use crate::wire::{as_i64, as_list, as_str, encode_localized};

macro_rules! wire {
    ($kind:ident, $module:ident, $legacy:expr, $standard:expr) => {
        const {
            &DbObjectWireSpec {
                kind: ObjectKind::$kind,
                owner_revisions: $module::OWNER_REVISIONS,
                legacy_owner_tag: $legacy,
                modern_owner_tag: $module::OWNER_REVISIONS[0].revision_tag,
                collections: $module::COLLECTIONS,
                child_xml_order: $module::CHILD_XML_ORDER,
                standard_attributes: $standard,
                produced_types: $module::PRODUCED_TYPES,
            }
        }
    };
    ($kind:ident, $module:ident) => {
        wire!(
            $kind,
            $module,
            $module::OWNER_REVISIONS[0].revision_tag,
            $module::STANDARD_ATTRIBUTES
        )
    };
    (external $kind:ident, $module:ident) => {
        const {
            &DbObjectWireSpec {
                kind: ObjectKind::$kind,
                owner_revisions: $module::EXTERNAL_OWNER_REVISIONS,
                legacy_owner_tag: $module::EXTERNAL_OWNER_REVISIONS[0].revision_tag,
                modern_owner_tag: $module::EXTERNAL_OWNER_REVISIONS[0].revision_tag,
                collections: $module::EXTERNAL_COLLECTIONS,
                child_xml_order: $module::EXTERNAL_CHILD_XML_ORDER,
                standard_attributes: &[],
                produced_types: $module::EXTERNAL_PRODUCED_TYPES,
            }
        }
    };
}

pub(crate) fn db_wire_spec(kind: ObjectKind) -> Option<&'static DbObjectWireSpec> {
    use ibcmd_format_schema::{
        business_process, chart_of_characteristic_types, data_processor, document_journal,
        enum_object, exchange_plan, queue, report, task,
    };
    Some(match kind {
        ObjectKind::ExchangePlan => wire!(
            ExchangePlan,
            exchange_plan,
            exchange_plan::OWNER_REVISIONS[1].revision_tag,
            exchange_plan::STANDARD_ATTRIBUTES
        ),
        ObjectKind::ChartOfCharacteristicTypes => {
            wire!(ChartOfCharacteristicTypes, chart_of_characteristic_types)
        }
        ObjectKind::ChartOfAccounts => wire!(ChartOfAccounts, chart_of_accounts),
        ObjectKind::ChartOfCalculationTypes => {
            wire!(ChartOfCalculationTypes, chart_of_calculation_types)
        }
        ObjectKind::BusinessProcess => wire!(BusinessProcess, business_process),
        ObjectKind::Task => wire!(Task, task),
        ObjectKind::Enum => wire!(Enum, enum_object),
        ObjectKind::DocumentJournal => wire!(DocumentJournal, document_journal),
        ObjectKind::Report => wire!(Report, report, report::BASE.revision.revision_tag, &[]),
        ObjectKind::Queue => wire!(Queue, queue, queue::BASE.revision.revision_tag, &[]),
        ObjectKind::DataProcessor => wire!(
            DataProcessor,
            data_processor,
            data_processor::BASE.revision.revision_tag,
            &[]
        ),
        ObjectKind::ExternalReport => wire!(external ExternalReport,report),
        ObjectKind::ExternalDataProcessor => wire!(external ExternalDataProcessor,data_processor),
        _ => return None,
    })
}

pub(crate) fn decode_color(node: &Brace, resolver: &dyn RefResolver) -> Result<IrValue> {
    let [revision, space, payload, mode] = as_list(node, "Color")? else {
        bail!("invalid EnumValue color")
    };
    let [index] = as_list(payload, "EnumValue color payload")? else {
        bail!("invalid EnumValue color payload")
    };
    if revision != &Brace::num(4) {
        bail!("invalid EnumValue color header");
    }
    // Style codes can be negative and RGB occupies up to 24 bits. Only
    // automatic and palette colors go through the byte-sized index below.
    if space != &Brace::num(4) {
        let color = style_codec::decode_color_brace(node, resolver, "EnumValue.Color")?;
        let text = style_codec::encode_color_designer(&color, resolver)?;
        return Ok(IrValue::Str(text));
    }
    let index = u8::try_from(as_i64(index, "Color index")?)?;
    let name = match (as_i64(mode, "Color mode")?, index) {
        (4, 0) => "auto".to_owned(),
        (5, i) => resolver
            .palette_name(i)
            .ok_or_else(|| anyhow!("unsupported EnumValue palette index {i}"))?,
        _ => bail!("unsupported EnumValue color"),
    };
    Ok(IrValue::Str(name))
}

pub(crate) fn encode_color(
    text: &str,
    profile: ProfileId,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    if profile < ibcmd_format_schema::enum_object::ENUM_VALUE_COLOR_FIELD.min_profile {
        bail!("EnumValue.Color requires Designer 2.21 or later");
    }
    let (index, mode) = match text.trim() {
        "" | "auto" => (0, 4),
        name if name.starts_with('#') || (name.contains(':') && !name.starts_with("pal:")) => {
            let color = style_codec::decode_color_designer(name, "EnumValue.Color")?;
            // EnumValue has only a singleton payload in the measured layouts.
            if let crate::ColorIr::Style(item) = &color
                && ibcmd_1c_vocab::style_item::color_by_name(item).is_none()
            {
                bail!("unsupported EnumValue style color {item}");
            }
            return style_codec::encode_color_brace(&color, profile, resolver, "EnumValue.Color");
        }
        name => (
            resolver
                .palette_index(name.strip_prefix("pal:").unwrap_or(name))
                .ok_or_else(|| anyhow!("unsupported EnumValue color {name}"))?,
            5,
        ),
    };
    Ok(brace_list![
        Brace::num(4),
        Brace::num(4),
        brace_list![Brace::num(i64::from(index))],
        Brace::num(mode)
    ])
}

fn section_specs(owner: &str) -> Result<&'static [StandardTabularSectionSpec]> {
    match owner {
        chart_of_accounts::KIND => Ok(chart_of_accounts::STANDARD_TABULAR_SECTIONS),
        chart_of_calculation_types::KIND => {
            Ok(chart_of_calculation_types::STANDARD_TABULAR_SECTIONS)
        }
        _ => bail!("{owner} has no predefined tabular sections"),
    }
}

pub(crate) fn decode_sections(
    node: &Brace,
    owner: OwnerContext<'_>,
    resolver: &dyn RefResolver,
) -> Result<IrValue> {
    let entries = match as_list(node, "StandardTabularSections")? {
        [flag] if flag == &Brace::num(0) => return Ok(IrValue::StandardTabularSections(vec![])),
        [flag, body] if flag == &Brace::num(1) => as_list(body, "StandardTabularSections body")?,
        _ => bail!("invalid StandardTabularSections"),
    };
    let [tag, count, items @ ..] = entries else {
        bail!("missing StandardTabularSections count")
    };
    if tag != &Brace::num(0)
        || items.is_empty()
        || items.len() % 2 != 0
        || usize::try_from(as_i64(count, "StandardTabularSections count")?)? != items.len() / 2
    {
        bail!("invalid StandardTabularSections count");
    }
    let mut sections = Vec::with_capacity(items.len() / 2);
    for [marker, record] in items.as_chunks::<2>().0 {
        let marker = as_i64(marker, "StandardTabularSection marker")?;
        let spec = section_specs(owner.kind)?
            .iter()
            .find(|s| s.marker == marker)
            .ok_or_else(|| anyhow!("unknown standard tabular section {marker}"))?;
        let [revision, synonym, comment, checking, zero, attrs, tooltip] =
            as_list(record, spec.name)?
        else {
            bail!("invalid standard tabular section {}", spec.name)
        };
        if revision != &Brace::num(3) || zero != &Brace::num(0) {
            bail!("invalid standard tabular section {}", spec.name);
        }
        let attributes = if attrs == &brace_list![Brace::num(0)] {
            Vec::new()
        } else {
            decode_standard_attributes_brace(
                &brace_list![Brace::num(1), attrs.clone()],
                spec.attribute_codes,
                owner,
                resolver,
            )?
        };
        sections.push(StandardSectionIr {
            name: spec.name.to_owned(),
            synonym: decode_localized_brace(synonym, "Synonym")?,
            comment: as_str(comment, "Comment")?.replace("\r\n", "\n"),
            fill_checking: decode_enum_xml_str(checking, &FILL_CHECKING_VALUES)?,
            tool_tip: decode_localized_brace(tooltip, "ToolTip")?,
            attributes,
        });
    }
    Ok(IrValue::StandardTabularSections(sections))
}

pub(crate) fn encode_sections(
    sections: &[StandardSectionIr],
    owner: &str,
    compat: DbWriteCompat,
    resolver: &dyn RefResolver,
) -> Result<Brace> {
    if sections.is_empty() {
        return Ok(brace_list![Brace::num(0)]);
    }
    let mut entries = vec![Brace::num(0), Brace::num(sections.len() as i64)];
    for section in sections {
        let spec = section_specs(owner)?
            .iter()
            .find(|s| s.name == section.name)
            .ok_or_else(|| anyhow!("unknown standard tabular section {}", section.name))?;
        let attrs = encode_standard_attributes_brace(
            &section.attributes,
            spec.attribute_codes,
            owner,
            compat,
            resolver,
        )?;
        let body = match as_list(&attrs, "StandardAttributes")? {
            [_, body] => body.clone(),
            _ => attrs,
        };
        entries.push(Brace::num(spec.marker));
        entries.push(brace_list![
            Brace::num(3),
            encode_localized(&section.synonym),
            Brace::str(&section.comment),
            encode_enum_wire(
                &section.fill_checking,
                &FILL_CHECKING_VALUES,
                "FillChecking"
            )?,
            Brace::num(0),
            body,
            encode_localized(&section.tool_tip)
        ]);
    }
    Ok(brace_list![Brace::num(1), Brace::List(entries)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_restructure::brace::parse_row;

    #[test]
    fn enum_value_colors_use_revision_four_singleton_payloads() -> Result<()> {
        let mut refs = crate::MapResolver::default();
        refs.insert("StyleItem.Custom", "11111111-1111-4111-8111-111111111111");
        for (text, wire) in [
            ("auto", "{4,4,{0},4}"),
            ("#000000", "{4,0,{0},0}"),
            ("#FFFFFF", "{4,0,{16777215},0}"),
            ("win:ButtonFace", "{4,1,{15},1}"),
            ("web:AliceBlue", "{4,2,{1},2}"),
            ("style:FormBackColor", "{4,3,{-1},3}"),
        ] {
            let row = parse_row(wire.as_bytes())?;
            assert_eq!(decode_color(&row, &refs)?.as_str(), Some(text));
            for profile in [ProfileId::V8_5_1, ProfileId::V8_5_4] {
                assert_eq!(encode_color(text, profile, &refs)?, row);
            }
        }
        for wire in [
            "{3,0,{0}}",
            "{4,0,{16777216},0}",
            "{4,2,{1},1}",
            "{4,2,{9999},2}",
            "{4,3,{0,11111111-1111-4111-8111-111111111111},3}",
            "{4,4,{-1},4}",
        ] {
            assert!(decode_color(&parse_row(wire.as_bytes())?, &refs).is_err());
        }
        for name in ["style:Custom", "web:Unknown", "win:Unknown", "#FFF"] {
            assert!(encode_color(name, ProfileId::V8_5_1, &refs).is_err());
        }
        assert!(encode_color("#FFFFFF", ProfileId::V8_3_27, &refs).is_err());
        Ok(())
    }
}
