//! Export direction for `Language` plus schema-driven IR projections for
//! runtime/restructure consumers (`use_standard_commands`,
//! `common_attribute_separator_identity`, `declared_session_parameter`,
//! `scheduled_job_runtime_text`).
//!
//! All 10 service/typed classes formerly decoded here now export and extract
//! names through `ibcmd-ir` (`ir_codec.rs`).

use anyhow::{Result, anyhow, bail};
use ibcmd_format_schema::{ProfileId, constant, scheduled_job, session_parameter};
use ibcmd_ir::IrValue;
use ibcmd_schema::metadata_kind::LANGUAGE_KIND;

use crate::metadata_model::brace::Brace;
use crate::metadata_model::export::values::{header, header_elements};
use crate::metadata_model::export::{
    Build, ExportContext, ObjectNames, atom, el, item, leaf, list, short, string,
};
use crate::metadata_model::ir_codec::RawUnresolvedResolver;
use crate::metadata_model::xml::Element;

/// Decodes one stored row of a simple kind into the object's element.
pub(crate) fn decode(kind: &str, row: &Brace, context: &ExportContext) -> Result<Element> {
    if let Some(codec) = crate::metadata_model::ir_codec::for_kind(kind) {
        return crate::metadata_model::ir_codec::export_element(codec, row, context);
    }
    let root = list(row)?;
    if atom(item(root, 0)?)? != "1" {
        bail!("not a descriptor row: {}", short(row));
    }
    let payload = item(root, 1)?;
    match kind {
        LANGUAGE_KIND => language(payload),
        other => bail!("{other} is not a simple kind"),
    }
}

/// The `<UseStandardCommands>` a simple kind's row carries, read through `ibcmd-ir`.
#[doc(hidden)]
pub fn use_standard_commands(kind: &str, row: &Brace) -> Option<bool> {
    if kind != constant::KIND {
        return None;
    }
    let object =
        ibcmd_ir::brace_codec::decode_constant_row(row, ProfileId::V8_3_27, &RawUnresolvedResolver)
            .ok()?;
    object
        .get(constant::F_USE_STANDARD_COMMANDS)
        .and_then(IrValue::as_bool)
}

/// Read only the declared identity and separation flag from a validated
/// ordinary CommonAttribute descriptor through `ibcmd-ir`.
pub fn common_attribute_separator_identity(row: &Brace) -> Result<(String, String, bool)> {
    ibcmd_ir::brace_codec::decode_common_attribute_separator_identity(row)
}

/// The identity and declared type of an ordinary SessionParameter metadata
/// descriptor. This reads no session values or runtime/security state.
pub struct DeclaredSessionParameter {
    pub uuid: String,
    pub name: String,
    pub pattern: Brace,
}

pub fn declared_session_parameter(row: &Brace) -> Result<DeclaredSessionParameter> {
    let object = ibcmd_ir::brace_codec::decode_session_parameter_row(
        row,
        ProfileId::V8_3_27,
        &RawUnresolvedResolver,
    )?;
    let pattern = object
        .get(session_parameter::F_TYPE)
        .and_then(IrValue::as_type_pattern)
        .cloned()
        .ok_or_else(|| anyhow!("SessionParameter missing Type pattern"))?;
    Ok(DeclaredSessionParameter {
        uuid: object.uuid.clone(),
        name: object.name().to_owned(),
        pattern,
    })
}

/// Initial job creation removes one CR before each LF in the stored descriptor,
/// retaining additional CRs. Projects through `ibcmd-ir` identically to export.
pub fn scheduled_job_runtime_text(row: &Brace) -> Result<(String, String)> {
    let object = ibcmd_ir::brace_codec::decode_scheduled_job_row(
        row,
        ProfileId::V8_3_27,
        &RawUnresolvedResolver,
    )?;
    let description = object
        .get(scheduled_job::F_DESCRIPTION)
        .and_then(IrValue::as_str)
        .unwrap_or_default()
        .to_owned();
    let key = object
        .get(scheduled_job::F_KEY)
        .and_then(IrValue::as_str)
        .unwrap_or_default()
        .to_owned();
    Ok((description, key))
}

fn record<'a>(payload: &'a Brace, version: &str, kind: &str) -> Result<&'a [Brace]> {
    let fields = list(payload)?;
    if atom(item(fields, 0)?)? != version {
        bail!("not a {kind} record: {}", short(payload));
    }
    Ok(fields)
}

/// `{1,{0,<md base>,"<code>"},0}`
fn language(payload: &Brace) -> Result<Element> {
    let fields = record(payload, "0", LANGUAGE_KIND)?;
    let head = header(item(fields, 1)?)?;
    let [name, synonym, comment] = header_elements(&head)?;
    Ok(el(LANGUAGE_KIND).attr("uuid", &head.uuid).child(
        el("Properties")
            .child(name)
            .child(synonym)
            .child(comment)
            .child(leaf("LanguageCode", string(item(fields, 2)?)?)),
    ))
}

/// What a simple object's row contributes to a name index.
pub(crate) fn names(kind: &str, row: &Brace) -> Result<ObjectNames> {
    if let Some(codec) = crate::metadata_model::ir_codec::for_kind(kind) {
        return crate::metadata_model::ir_codec::names(codec, row);
    }
    let root = list(row)?;
    let fields = list(item(root, 1)?)?;
    match kind {
        LANGUAGE_KIND => {
            let head = header(item(fields, 1)?)?;
            Ok(ObjectNames {
                type_definition: None,
                uuid: head.uuid,
                full_name: format!("{kind}.{}", head.name),
                children: Vec::new(),
                types: Vec::new(),
                string_types: Vec::new(),
            })
        }
        other => bail!("{other} is not a simple kind"),
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::metadata_model::ObjectXml;
    use crate::metadata_model::export::{NameIndex, write_document};
    use crate::metadata_model::index::ObjectEntry;
    use crate::metadata_model::objects::parts::Compat;
    use crate::metadata_model::simple::compile;
    use crate::metadata_model::types::tests::{context, element};

    const MODULE: &str = "dc2b7a9e-132b-4a30-b7a8-ec72bf3d2e63";

    /// XML -> row (the load direction) -> model -> XML: the same text.
    fn round_trip(kind: &str, xml: &str) {
        let mut context = context();
        context.index.objects.insert(
            "CommonModule.Курсы".to_string(),
            ObjectEntry {
                kind: "CommonModule".to_string(),
                name: "Курсы".to_string(),
                uuid: MODULE.to_string(),
                full_name: "CommonModule.Курсы".to_string(),
                path: PathBuf::new(),
            },
        );
        let original = element(xml);
        let object = ObjectXml {
            element: &original,
            kind,
            uuid: Element::attr(&original, "uuid")
                .unwrap_or_default()
                .to_string(),
            name: original
                .path(&["Properties", "Name"])
                .map(|name| name.text.clone())
                .unwrap_or_default(),
            path: Path::new("."),
        };
        let row = compile(&object, &context).unwrap();
        let export = ExportContext {
            names: NameIndex::from_config_index(&context.index),
            version: "2.20".to_string(),
            compat: Compat(8, 3, 27),
        };
        let decoded = decode(kind, &row, &export).unwrap();
        assert_eq!(
            write_document(&decoded, "2.20"),
            write_document(&original, "2.20")
        );
        let names = names(kind, &row).unwrap();
        assert_eq!(names.full_name, format!("{kind}.{}", object.name));
    }

    #[test]
    fn a_constant_round_trips() {
        round_trip(
            "Constant",
            r##"<Constant uuid="63eb6a1b-5f48-461a-9a6f-821db663c9d3"><InternalInfo><xr:GeneratedType name="ConstantManager.Валюта" category="Manager"><xr:TypeId>82211c3a-a0cd-4ac5-8106-193203e97955</xr:TypeId><xr:ValueId>72acea06-1205-4b0c-8db0-969d6002a9c9</xr:ValueId></xr:GeneratedType><xr:GeneratedType name="ConstantValueManager.Валюта" category="ValueManager"><xr:TypeId>49501720-15c0-4497-88d5-4d7a8a778371</xr:TypeId><xr:ValueId>32b6a40a-64a5-424d-bba3-2fad12699c8d</xr:ValueId></xr:GeneratedType><xr:GeneratedType name="ConstantValueKey.Валюта" category="ValueKey"><xr:TypeId>0f5a15f4-3580-52e6-99e1-8d4ccc66a3ff</xr:TypeId><xr:ValueId>80b42169-11c7-51db-8032-3520f0fc9f4b</xr:ValueId></xr:GeneratedType></InternalInfo><Properties><Name>Валюта</Name><Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>Валюта
учета</v8:content></v8:item></Synonym><Comment/><Type><v8:Type>cfg:CatalogRef.Валюты</v8:Type></Type><UseStandardCommands>true</UseStandardCommands><DefaultForm/><ExtendedPresentation/><Explanation/><PasswordMode>false</PasswordMode><Format/><EditFormat/><ToolTip/><MarkNegatives>false</MarkNegatives><Mask/><MultiLine>false</MultiLine><ExtendedEdit>false</ExtendedEdit><MinValue xsi:nil="true"/><MaxValue xsi:nil="true"/><FillChecking>ShowError</FillChecking><ChoiceFoldersAndItems>Items</ChoiceFoldersAndItems><ChoiceParameterLinks/><ChoiceParameters><app:item name="Отбор.ПометкаУдаления"><app:value xsi:type="xs:boolean">false</app:value></app:item></ChoiceParameters><QuickChoice>Auto</QuickChoice><ChoiceForm/><LinkByType/><ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput><DataLockControlMode>AutomaticAndManaged</DataLockControlMode><DataHistory>DontUse</DataHistory><UpdateDataHistoryImmediatelyAfterWrite>false</UpdateDataHistoryImmediatelyAfterWrite><ExecuteAfterWriteDataHistoryVersionProcessing>false</ExecuteAfterWriteDataHistoryVersionProcessing></Properties></Constant>"##,
        );
    }

    #[test]
    fn a_constant_keeps_automatic_and_managed_through_the_round_trip() {
        // `AutomaticAndManaged` is the platform's third `<DataLockControlMode>`
        // value; the compile table used to stop at `Managed`, so a tree that
        // carried it was refused and the property could not round-trip.
        round_trip(
            "Constant",
            r##"<Constant uuid="63eb6a1b-5f48-461a-9a6f-821db663c9d3"><InternalInfo><xr:GeneratedType name="ConstantManager.Валюта" category="Manager"><xr:TypeId>82211c3a-a0cd-4ac5-8106-193203e97955</xr:TypeId><xr:ValueId>72acea06-1205-4b0c-8db0-969d6002a9c9</xr:ValueId></xr:GeneratedType><xr:GeneratedType name="ConstantValueManager.Валюта" category="ValueManager"><xr:TypeId>49501720-15c0-4497-88d5-4d7a8a778371</xr:TypeId><xr:ValueId>32b6a40a-64a5-424d-bba3-2fad12699c8d</xr:ValueId></xr:GeneratedType><xr:GeneratedType name="ConstantValueKey.Валюта" category="ValueKey"><xr:TypeId>0f5a15f4-3580-52e6-99e1-8d4ccc66a3ff</xr:TypeId><xr:ValueId>80b42169-11c7-51db-8032-3520f0fc9f4b</xr:ValueId></xr:GeneratedType></InternalInfo><Properties><Name>Валюта</Name><Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>Валюта
учета</v8:content></v8:item></Synonym><Comment/><Type><v8:Type>cfg:CatalogRef.Валюты</v8:Type></Type><UseStandardCommands>true</UseStandardCommands><DefaultForm/><ExtendedPresentation/><Explanation/><PasswordMode>false</PasswordMode><Format/><EditFormat/><ToolTip/><MarkNegatives>false</MarkNegatives><Mask/><MultiLine>false</MultiLine><ExtendedEdit>false</ExtendedEdit><MinValue xsi:nil="true"/><MaxValue xsi:nil="true"/><FillChecking>ShowError</FillChecking><ChoiceFoldersAndItems>Items</ChoiceFoldersAndItems><ChoiceParameterLinks/><ChoiceParameters><app:item name="Отбор.ПометкаУдаления"><app:value xsi:type="xs:boolean">false</app:value></app:item></ChoiceParameters><QuickChoice>Auto</QuickChoice><ChoiceForm/><LinkByType/><ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput><DataLockControlMode>AutomaticAndManaged</DataLockControlMode><DataHistory>DontUse</DataHistory><UpdateDataHistoryImmediatelyAfterWrite>false</UpdateDataHistoryImmediatelyAfterWrite><ExecuteAfterWriteDataHistoryVersionProcessing>false</ExecuteAfterWriteDataHistoryVersionProcessing></Properties></Constant>"##,
        );
    }

    #[test]
    fn a_subscription_round_trips_with_family_sets_in_platform_order() {
        // Stored by type id (Document 061d, Catalog cf4a, BusinessProcess
        // fcd3), written in the platform's order.
        round_trip(
            "EventSubscription",
            r##"<EventSubscription uuid="c7ffd8ab-15e9-4cf1-a7fd-d05534dff000"><Properties><Name>Подписка</Name><Synonym/><Comment/><Source><v8:Type>cfg:CatalogRef.Валюты</v8:Type><v8:TypeSet>cfg:BusinessProcessObject</v8:TypeSet><v8:TypeSet>cfg:CatalogObject</v8:TypeSet><v8:TypeSet>cfg:DocumentObject</v8:TypeSet></Source><Event>BeforeWrite</Event><Handler>CommonModule.Курсы.ПередЗаписью</Handler></Properties></EventSubscription>"##,
        );
    }
}
