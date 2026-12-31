//! Single-source bidirectional registry of managed-form event identifiers
//! (root events, item/field events, option-bag event collections, and 8.5.1
//! group events) shared across `ibcmd-form-native`, `ibcmd-form-schema`,
//! `ibcmd-form-body`, `ibcmd-form-writer`, and `ibcmd-ir`.

use crate::form::{GROUP_CLICK_EVENT_UUID, is_canonical_uuid};

/// Field-level `OnChange` event UUID (stored on the field record itself, not in
/// option-bag event collections).
pub const FIELD_ON_CHANGE_EVENT_UUID: &str = "fe115cc8-9e33-4684-a166-bd5136fe7a9f";

/// Looks up the native event UUID for `(owner_tag, main_attribute_class, name)`.
///
/// If `name` is already a canonical hyphenated UUID (as written by the platform
/// when an event has no known spelling), it is returned verbatim.
pub fn form_event_uuid<'a>(
    owner_tag: &str,
    main_attribute_class: &str,
    name: &'a str,
) -> Option<&'a str> {
    if is_canonical_uuid(name) {
        return Some(name);
    }
    FORM_EVENT_UUIDS
        .iter()
        .find(|(tag, class, candidate, _)| {
            *tag == owner_tag && *class == main_attribute_class && *candidate == name
        })
        .or_else(|| {
            FORM_EVENT_UUIDS.iter().find(|(tag, class, candidate, _)| {
                *tag == owner_tag && class.is_empty() && *candidate == name
            })
        })
        .map(|(_, _, _, uuid)| *uuid)
}

/// Resolves an event UUID inside an item's strict option-bag event collection
/// (excluding field-record `OnChange`).
pub fn form_child_collection_event_name(owner_tag: &str, event_id: &str) -> Option<&'static str> {
    if event_id.eq_ignore_ascii_case(FIELD_ON_CHANGE_EVENT_UUID) {
        return None;
    }
    FORM_EVENT_UUIDS
        .iter()
        .find_map(|(tag, class, name, uuid)| {
            (*tag == owner_tag && class.is_empty() && uuid.eq_ignore_ascii_case(event_id))
                .then_some(*name)
        })
}

/// Resolves an 8.5.1 `UsualGroup` appended event UUID.
pub fn group_event_name_8_5_1(event_id: &str) -> Option<&'static str> {
    event_id
        .eq_ignore_ascii_case(GROUP_CLICK_EVENT_UUID)
        .then_some("Click")
}

/// Whether a root event UUID belongs to the form's write extension (`DocumentObject`
/// vs non-document metadata objects vs extensionless / `DataProcessorObject`).
pub fn form_root_event_extension_owns(identifier: &str, write_extension: Option<&str>) -> bool {
    let Some(name) = form_event_name_from_identifier(identifier) else {
        return true;
    };
    if !matches!(
        name,
        "AfterWrite"
            | "AfterWriteAtServer"
            | "BeforeWrite"
            | "BeforeWriteAtServer"
            | "OnReadAtServer"
            | "OnWriteAtServer"
            | "OnUpdateUserSettingSetAtServer"
    ) {
        return true;
    }
    match write_extension {
        None | Some("DataProcessorObject") => false,
        Some("DocumentObject") => !matches!(
            identifier,
            "9cc34712-da5f-4faa-a653-343d2085fbe8" | "bf0ac0e1-bcbb-4dfe-8fc4-0b1923b461a6"
        ),
        Some(_) => !matches!(
            identifier,
            "8a5894c9-d2ff-4c1d-b433-89cc352bbfbc" | "8f42e083-be92-4102-b1f0-fa58452c1a63"
        ),
    }
}

/// Maps a root/general managed-form event name or UUID to its canonical XML event name.
pub fn form_event_name_from_identifier(identifier: &str) -> Option<&'static str> {
    match identifier {
        "ActivationProcessing" => Some("ActivationProcessing"),
        "AdditionalDetailProcessing" => Some("AdditionalDetailProcessing"),
        // The events below were missing from this table altogether, so the
        // platform's identifier was exported verbatim and the writer refused
        // the name: a form root that binds one of them (`BeforeReopenFromOtherServer`
        // and `OnReopenFromOtherServer` on eighteen forms of one typical
        // configuration) could not be read back. The identities are the
        // platform's own, from the installed 8.3.27 / 8.5.1 runtime type tables
        // (`ibcmd-edt/vendor/morph1c`, `event_order::FORM_EVENT_GUIDS`), the
        // same source the rest of this table was mined from.
        "AddInDetachmentOnError" => Some("AddInDetachmentOnError"),
        "AfterComposeResult" => Some("AfterComposeResult"),
        "BeforeExecute" => Some("BeforeExecute"),
        "BeforeReopenFromOtherServer" => Some("BeforeReopenFromOtherServer"),
        "BeforeStart" => Some("BeforeStart"),
        "CollaborationSystemUsersAutoComplete" => Some("CollaborationSystemUsersAutoComplete"),
        "CollaborationSystemUsersChoiceFormGetProcessing" => {
            Some("CollaborationSystemUsersChoiceFormGetProcessing")
        }
        "OnClientApplicationResume" => Some("OnClientApplicationResume"),
        "OnClientApplicationSuspend" => Some("OnClientApplicationSuspend"),
        "OnComposeResult" => Some("OnComposeResult"),
        "OnReopenFromOtherServer" => Some("OnReopenFromOtherServer"),
        "OnSettingsChange" => Some("OnSettingsChange"),
        "ValueChoice" => Some("ValueChoice"),
        "OnOpen" => Some("OnOpen"),
        "BeforeClose" => Some("BeforeClose"),
        "OnClose" => Some("OnClose"),
        "OnCreateAtServer" => Some("OnCreateAtServer"),
        "OnReadAtServer" => Some("OnReadAtServer"),
        "AfterWrite" => Some("AfterWrite"),
        "BeforeWrite" => Some("BeforeWrite"),
        "BeforeWriteAtServer" => Some("BeforeWriteAtServer"),
        "AfterWriteAtServer" => Some("AfterWriteAtServer"),
        "OnWriteAtServer" => Some("OnWriteAtServer"),
        "BeforeCollapse" => Some("BeforeCollapse"),
        "BeforeEditEnd" => Some("BeforeEditEnd"),
        "BeforeExpand" => Some("BeforeExpand"),
        "OnLoadDataFromSettingsAtServer" => Some("OnLoadDataFromSettingsAtServer"),
        "BeforeLoadDataFromSettingsAtServer" => Some("BeforeLoadDataFromSettingsAtServer"),
        "OnSaveDataInSettingsAtServer" => Some("OnSaveDataInSettingsAtServer"),
        "BeforeLoadUserSettingsAtServer" => Some("BeforeLoadUserSettingsAtServer"),
        "OnLoadUserSettingsAtServer" => Some("OnLoadUserSettingsAtServer"),
        "OnSaveUserSettingsAtServer" => Some("OnSaveUserSettingsAtServer"),
        "BeforeLoadVariantAtServer" => Some("BeforeLoadVariantAtServer"),
        "OnLoadVariantAtServer" => Some("OnLoadVariantAtServer"),
        "OnSaveVariantAtServer" => Some("OnSaveVariantAtServer"),
        "OnUpdateUserSettingSetAtServer" => Some("OnUpdateUserSettingSetAtServer"),
        "FillCheckProcessingAtServer" => Some("FillCheckProcessingAtServer"),
        "ChoiceProcessing" => Some("ChoiceProcessing"),
        "Click" => Some("Click"),
        "Creating" => Some("Creating"),
        "DetailProcessing" => Some("DetailProcessing"),
        "DocumentComplete" => Some("DocumentComplete"),
        "EditTextChange" => Some("EditTextChange"),
        "NotificationProcessing" => Some("NotificationProcessing"),
        "ExternalEvent" => Some("ExternalEvent"),
        "NavigationProcessing" => Some("NavigationProcessing"),
        "NewWriteProcessing" => Some("NewWriteProcessing"),
        "OnActivateField" => Some("OnActivateField"),
        "Selection" => Some("Selection"),
        "StartListChoice" => Some("StartListChoice"),
        "TextEditEnd" => Some("TextEditEnd"),
        "URLGetProcessing" => Some("URLGetProcessing"),
        "URLProcessing" => Some("URLProcessing"),
        "Opening" => Some("Opening"),
        "OnReopen" => Some("OnReopen"),
        "OnActivate" => Some("OnActivate"),
        "OnMainServerAvailabilityChange" => Some("OnMainServerAvailabilityChange"),
        "047d4d09-961c-4bdc-8519-eef10674c35b" => Some("AfterWrite"),
        "0b8dc702-d001-4637-a215-9f35613e096c" => Some("AdditionalDetailProcessing"),
        "14256303-d2b7-4a58-bfab-e77493d10a59" => Some("EditTextChange"),
        "1dd89674-8b50-4240-9899-e3426b79cb02" => Some("BeforeLoadVariantAtServer"),
        "2042ec93-3108-4190-b767-ec6c10dd9ff4" => Some("ActivationProcessing"),
        "213d1900-dcad-4616-9f20-3f077156a40f" => Some("AfterWriteAtServer"),
        "22287505-97d8-4258-a318-209e2493f7eb" => Some("Selection"),
        "2988b2a5-c887-4928-94ae-5d0c9c31e999" => Some("DetailProcessing"),
        "390d5e4b-e732-4c88-8748-9e211a416984" => Some("OnReadAtServer"),
        "3c3da18f-fc18-4f77-8c2d-96c25bec40a5" => Some("Selection"),
        "40925042-2517-455b-a600-d68282829334" => Some("BeforeLoadUserSettingsAtServer"),
        "c41e7b98-098c-433e-8ac3-56ec2a2c49e2" => Some("BeforeLoadUserSettingsAtServer"),
        "499bb7af-6262-4de4-819f-ef264d1a20ec" => Some("OnSaveVariantAtServer"),
        "4d88756d-bad4-4fde-92e1-c1f1402ac6b2" => Some("BeforeEditEnd"),
        "53325f0c-b112-4c44-ab12-5d1ee0b1f07b" => Some("DocumentComplete"),
        "674956b3-e469-4fdc-acf5-24ebf88cf7ab" => Some("URLGetProcessing"),
        "6e973761-8683-47fa-a609-4e230950294d" => Some("OnActivateField"),
        "7b15b3db-1cd0-4e1d-a74b-2c972c9e2226" => Some("OnLoadUserSettingsAtServer"),
        "7c39b7bc-db0f-4410-9d98-8e5b7896995e" => Some("BeforeExpand"),
        "87ce636e-9de6-4e42-9395-f0f189d08397" => Some("OnLoadVariantAtServer"),
        "8a5894c9-d2ff-4c1d-b433-89cc352bbfbc" => Some("BeforeWrite"),
        "8bfdb5eb-62dc-4851-8a2c-e983526356bf" => Some("ChoiceProcessing"),
        "8f42e083-be92-4102-b1f0-fa58452c1a63" => Some("BeforeWriteAtServer"),
        "93dfba16-26db-46f8-acb5-4f92f50c855f" => Some("NavigationProcessing"),
        "961ee7c6-0327-422b-adcb-97a90c46753d" => Some("OnSaveUserSettingsAtServer"),
        "a73dae96-734d-42e4-8ae7-b70249ecd233" => Some("OnSaveUserSettingsAtServer"),
        "9cc34712-da5f-4faa-a653-343d2085fbe8" => Some("BeforeWrite"),
        "a7a9dc42-29b6-4c5b-8980-6d0b87149bdd" => Some("BeforeCollapse"),
        "aeba313d-c467-44b3-b4a2-956340932c8f" => Some("Creating"),
        "b3b65989-73ac-4db3-b6cb-398cb41a062f" => Some("StartListChoice"),
        "b7646583-04d3-4905-8f04-8985914bd1b7" => Some("BeforeWrite"),
        "bf0ac0e1-bcbb-4dfe-8fc4-0b1923b461a6" => Some("BeforeWriteAtServer"),
        "c1bc0d3e-d35e-4207-a06b-ece68ed25314" => Some("OnWriteAtServer"),
        "c331eb1b-d32b-4533-844c-1276600b64e3" => Some("TextEditEnd"),
        "ce67decf-16b8-4d61-b347-4e6a063580dc" => Some("NewWriteProcessing"),
        "d6b86f20-722b-4fe6-83fa-85c6aa4c1fe5" => Some("OnMainServerAvailabilityChange"),
        "d817bccf-504e-4133-a79a-dd16e3a4df73" => Some("OnUpdateUserSettingSetAtServer"),
        "da8dfb86-c5d1-4e35-a8a4-01b167a60ad3" => Some("Click"),
        "e0cd9bdf-88fa-428c-9f1f-86f7f73b11e2" => Some("URLProcessing"),
        "3ccc650e-f631-4cae-8e33-3eaac610b5f9" => Some("OnOpen"),
        "52dbb775-1631-4fd5-8c55-1615b5881dac" => Some("BeforeClose"),
        "6b3175a5-c143-4179-a670-ef231dc0a688" => Some("OnReopen"),
        "ca21cd18-35b2-4281-b5c8-016ecc8da8ac" => Some("OnClose"),
        "1d632984-de3c-4b4b-ad9f-d69682a10182" => Some("ChoiceProcessing"),
        "3699f6a3-9a2a-4c82-a775-6ff4824a08ca" => Some("NotificationProcessing"),
        "9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b" => Some("OnCreateAtServer"),
        "79cea13e-f6fb-4483-905d-713326405771" => Some("OnLoadDataFromSettingsAtServer"),
        "e73d6384-49d2-4885-a752-a674d6ff7742" => Some("FillCheckProcessingAtServer"),
        "1952a54f-35ad-4928-902f-df212ab38ca3" => Some("OnSaveDataInSettingsAtServer"),
        "e773807c-0c0c-4689-a093-231ddcd6409f" => Some("BeforeLoadDataFromSettingsAtServer"),
        "5426e344-5740-4f23-99c1-99179a200dc5" => Some("ExternalEvent"),
        "ac5a9c5a-5f1d-4fc5-b88c-a187038c16d1" => Some("Opening"),
        "3b644f4f-055f-4808-bdc6-a50ce895e4d9" => Some("NewWriteProcessing"),
        "e91128e6-621d-4dc8-b12e-bd65aeb37e2d" => Some("OnUpdateUserSettingSetAtServer"),
        "fe115cc8-9e33-4684-a166-bd5136fe7a9f" => Some("OnChange"),
        "44498116-1641-4bfa-ae33-86e53c205797" => Some("URLListGetProcessing"),
        "ff33c4d6-a0db-4906-992e-37b3f44cd97a" => Some("RefreshRequestProcessing"),
        "336b3ee5-d67f-4651-b098-e2c53f8317e2" => Some("OnLoadUserSettingsAtServer"),
        "49ede602-af78-4a50-b821-ec81f6778f2d" => Some("MultipleValuesDelete"),
        "2971b9a9-1724-4f34-aaa4-f3db584c3ca0" => Some("OnCurrentParentChange"),
        "b98da5a8-349c-4159-a6a8-17a34ceb10ec" => Some("OnChangeDisplaySettings"),
        "b47699e1-b5d8-4c8a-91e9-183dec5820f5" => Some("ActivationProcessing"),
        "2c5f182c-1a2b-4fe1-a340-71979d5c39a8" => Some("OnPasteFromClipboard"),
        "e6e68c5f-dc83-43c1-b6ca-438be00b77c1" => Some("MultipleValueOpening"),
        "7de586c4-b5b7-40f7-917f-8049b127e015" => Some("BeforePrint"),
        // The identifiers of the events added above, in the same table.
        "ecc0d8bf-c3da-4af5-a7ec-836635143bf9" => Some("AddInDetachmentOnError"),
        "b634e40b-c7cd-471b-9d2d-03406a7ee2b2" => Some("AfterComposeResult"),
        "ea0a9886-1607-44fe-a446-2cc57548f57d" => Some("BeforeExecute"),
        "07884f97-281c-45ed-bb58-b1df2529c968" => Some("BeforeReopenFromOtherServer"),
        "36205ca4-af87-4708-b594-00ffb647b887" => Some("BeforeStart"),
        "54bc68a5-4ffc-430c-8dd7-2d07cbb48ae5" => Some("CollaborationSystemUsersAutoComplete"),
        "a00bb88f-4de1-4a8f-a720-1bc9b74689db" => {
            Some("CollaborationSystemUsersChoiceFormGetProcessing")
        }
        "8edde14c-57d9-480d-8119-8eb26ed7dde2" => Some("OnClientApplicationResume"),
        "1a97ed33-7804-41cc-abfe-9d45f937cb3c" => Some("OnClientApplicationSuspend"),
        "acb39a89-2fa6-4a11-a764-5597b67f5fff" => Some("OnComposeResult"),
        "14e2ecfe-38f1-402c-8107-44c13851e739" => Some("OnReopenFromOtherServer"),
        "58a9c022-69bc-495e-aab1-32be2210fb79" => Some("OnSettingsChange"),
        "0bf5cb1e-85d7-4344-8e8e-e8e131006339" => Some("ValueChoice"),
        _ => None,
    }
}

/// Maps a child-item event name or UUID to its canonical XML event name
/// (prior to falling back to general root/event parsing).
pub fn form_child_event_name_from_identifier(identifier: &str) -> Option<&'static str> {
    match identifier {
        "ActivationProcessing" => Some("ActivationProcessing"),
        "AdditionalDetailProcessing" => Some("AdditionalDetailProcessing"),
        "AutoComplete" => Some("AutoComplete"),
        "OnGetDataAtServer" => Some("OnGetDataAtServer"),
        "OnChange" => Some("OnChange"),
        "StartChoice" => Some("StartChoice"),
        "1960479b-4d89-4eba-8b39-0aa802020558" => Some("StartChoice"),
        "StartListChoice" => Some("StartListChoice"),
        "ValueChoice" => Some("ValueChoice"),
        "0d8cf5b0-55eb-4d1e-960a-22c160210945" => Some("ValueChoice"),
        "Click" => Some("Click"),
        "OnClick" => Some("OnClick"),
        "11707a99-4eb9-4373-bc8c-84891483a034" => Some("Click"),
        "9874537f-454c-40ae-83e9-3b9cefbc6d08" => Some("Click"),
        "Clearing" => Some("Clearing"),
        "ChoiceProcessing" => Some("ChoiceProcessing"),
        "b50dc41b-c15a-4ebe-a17f-d01e51c47de6" => Some("Clearing"),
        "f72043b8-2d79-414e-bc4e-3972fe9dbca1" => Some("ChoiceProcessing"),
        "URLProcessing" => Some("URLProcessing"),
        "d710ea07-5c96-4c43-ab6e-e138d3653780" => Some("URLProcessing"),
        "URLGetProcessing" => Some("URLGetProcessing"),
        "URLListGetProcessing" => Some("URLListGetProcessing"),
        "TextEditEnd" => Some("TextEditEnd"),
        "EditTextChange" => Some("EditTextChange"),
        "ac5a9c5a-5f1d-4fc5-b88c-a187038c16d1" => Some("Opening"),
        "178a97c4-0ffe-4fcc-93e6-505369939da5" => Some("AutoComplete"),
        "OnActivateCell" => Some("OnActivateCell"),
        "f228b12f-d892-4925-b338-695617357b32" => Some("OnActivateCell"),
        "OnActivateValue" => Some("OnActivateValue"),
        "cb9edbbe-3f19-4173-b664-e2cfe2c4b7e7" => Some("OnActivateValue"),
        // A `SpreadSheetDocumentField` writes this event and no other item kind
        // does; `GanttChartField` writes the two above and `BeforeExpand`
        // below. Their identifiers were absent, so the whole `<Events>` block
        // of such an item was dropped (see `form_child_collection_event_name`).
        "b4fef3a2-96cf-4516-9d34-bb5e2b6f6c37" => Some("AfterWrite"),
        "ebd6ed3f-b3f2-4918-aad3-56bddfc7aa40" => Some("BeforeExpand"),
        "OnActivateField" => Some("OnActivateField"),
        "OnActivateRow" => Some("OnActivateRow"),
        "60edb81d-887b-478e-94ee-7fef2b13393d" => Some("OnActivateRow"),
        "c676f87f-6c33-4dba-aad8-0526726d1bcf" => Some("OnHover"),
        "26b8cded-3de1-4118-90ea-08e3cde193ec" => Some("MultipleValueURLProcessing"),
        "9d59f117-9183-4044-be98-829c9cd48754" => Some("MultipleValuesAdd"),
        "147fd867-8f22-4463-939d-4b48c5860c89" => Some("OnSelectedRowsSetChange"),
        "fe115cc8-9e33-4684-a166-bd5136fe7a9f" => Some("OnChange"),
        "97365900-eadf-4dfd-a9aa-fbb9ecabd079" => Some("OnGetDataAtServer"),
        "BeforeAddRow" => Some("BeforeAddRow"),
        "2391e7b8-7235-45d7-ab7e-6ff3dc086396" => Some("BeforeAddRow"),
        "Creating" => Some("Creating"),
        "OnCurrentPageChange" => Some("OnCurrentPageChange"),
        "OnCurrentParentChange" => Some("OnCurrentParentChange"),
        "OnEditEnd" => Some("OnEditEnd"),
        "01d80ddd-dce5-4db3-beb5-f63c97cb05b9" => Some("OnEditEnd"),
        "BeforeEditEnd" => Some("BeforeEditEnd"),
        "BeforeDeleteRow" => Some("BeforeDeleteRow"),
        "2ccfdec5-583d-4eca-8319-e55de492665a" => Some("BeforeDeleteRow"),
        "OnStartEdit" => Some("OnStartEdit"),
        "b3c10170-c5ff-4cba-b537-679e1c872b45" => Some("OnStartEdit"),
        "Selection" => Some("Selection"),
        "1282f000-23b6-4887-87f4-9e8e79db3d32" => Some("Selection"),
        "BeforeRowChange" => Some("BeforeRowChange"),
        "ab930362-ff94-4dcb-ad16-188805d23e3c" => Some("BeforeRowChange"),
        "AfterDeleteRow" => Some("AfterDeleteRow"),
        "de65638d-a806-4a76-bc10-f62bbc86e0e7" => Some("AfterDeleteRow"),
        "BeforeCollapse" => Some("BeforeCollapse"),
        "BeforeExpand" => Some("BeforeExpand"),
        "BeforePrint" => Some("BeforePrint"),
        "DetailProcessing" => Some("DetailProcessing"),
        "DocumentComplete" => Some("DocumentComplete"),
        "Drag" => Some("Drag"),
        "8ad48496-8d0b-4f6c-ae48-99d95227884b" => Some("Drag"),
        "DragCheck" => Some("DragCheck"),
        "0d644ff6-443b-4390-86fa-7f9105e42711" => Some("DragCheck"),
        "DragEnd" => Some("DragEnd"),
        "cb286ab3-3a1c-40d2-a232-6e64f624ccec" => Some("DragEnd"),
        "DragStart" => Some("DragStart"),
        "6d4d6747-a823-4f61-ab31-a426572f2c6c" => Some("DragStart"),
        "MultipleValuesDelete" => Some("MultipleValuesDelete"),
        "NavigationProcessing" => Some("NavigationProcessing"),
        "NewWriteProcessing" => Some("NewWriteProcessing"),
        "OnChangeAreaContent" => Some("OnChangeAreaContent"),
        "OnChangeDisplaySettings" => Some("OnChangeDisplaySettings"),
        "OnIntervalEditEnd" => Some("OnIntervalEditEnd"),
        "OnPeriodOutput" => Some("OnPeriodOutput"),
        "RefreshRequestProcessing" => Some("RefreshRequestProcessing"),
        "Tuning" => Some("Tuning"),
        "70636369-514c-4662-977e-1c3976c9756c" => Some("Tuning"),
        _ => None,
    }
}

/// Candidate layout identifiers (symbolic name + known UUIDs) for patching an
/// existing managed-form event entry by XML event name.
pub fn form_event_layout_identifiers(name: &str) -> Vec<&str> {
    let mut identifiers = vec![name];
    match name {
        "AddInDetachmentOnError" => identifiers.push("ecc0d8bf-c3da-4af5-a7ec-836635143bf9"),
        "AfterComposeResult" => identifiers.push("b634e40b-c7cd-471b-9d2d-03406a7ee2b2"),
        "BeforeExecute" => identifiers.push("ea0a9886-1607-44fe-a446-2cc57548f57d"),
        "BeforeReopenFromOtherServer" => identifiers.push("07884f97-281c-45ed-bb58-b1df2529c968"),
        "BeforeStart" => identifiers.push("36205ca4-af87-4708-b594-00ffb647b887"),
        "CollaborationSystemUsersAutoComplete" => {
            identifiers.push("54bc68a5-4ffc-430c-8dd7-2d07cbb48ae5")
        }
        "CollaborationSystemUsersChoiceFormGetProcessing" => {
            identifiers.push("a00bb88f-4de1-4a8f-a720-1bc9b74689db")
        }
        "OnClientApplicationResume" => identifiers.push("8edde14c-57d9-480d-8119-8eb26ed7dde2"),
        "OnClientApplicationSuspend" => identifiers.push("1a97ed33-7804-41cc-abfe-9d45f937cb3c"),
        "OnComposeResult" => identifiers.push("acb39a89-2fa6-4a11-a764-5597b67f5fff"),
        "OnReopenFromOtherServer" => identifiers.push("14e2ecfe-38f1-402c-8107-44c13851e739"),
        "OnSettingsChange" => identifiers.push("58a9c022-69bc-495e-aab1-32be2210fb79"),
        "ValueChoice" => identifiers.push("0bf5cb1e-85d7-4344-8e8e-e8e131006339"),
        "ActivationProcessing" => identifiers.push("2042ec93-3108-4190-b767-ec6c10dd9ff4"),
        "AdditionalDetailProcessing" => identifiers.push("0b8dc702-d001-4637-a215-9f35613e096c"),
        "AfterWrite" => identifiers.push("047d4d09-961c-4bdc-8519-eef10674c35b"),
        "AfterWriteAtServer" => identifiers.push("213d1900-dcad-4616-9f20-3f077156a40f"),
        "BeforeClose" => identifiers.push("52dbb775-1631-4fd5-8c55-1615b5881dac"),
        "BeforeCollapse" => identifiers.push("a7a9dc42-29b6-4c5b-8980-6d0b87149bdd"),
        "BeforeEditEnd" => identifiers.push("4d88756d-bad4-4fde-92e1-c1f1402ac6b2"),
        "BeforeExpand" => identifiers.push("7c39b7bc-db0f-4410-9d98-8e5b7896995e"),
        "BeforeLoadDataFromSettingsAtServer" => {
            identifiers.push("e773807c-0c0c-4689-a093-231ddcd6409f")
        }
        "BeforeLoadUserSettingsAtServer" => {
            identifiers.push("40925042-2517-455b-a600-d68282829334")
        }
        "BeforeLoadVariantAtServer" => identifiers.push("1dd89674-8b50-4240-9899-e3426b79cb02"),
        "BeforeWrite" => identifiers.extend([
            "9cc34712-da5f-4faa-a653-343d2085fbe8",
            "8a5894c9-d2ff-4c1d-b433-89cc352bbfbc",
            "b7646583-04d3-4905-8f04-8985914bd1b7",
        ]),
        "BeforeWriteAtServer" => identifiers.extend([
            "bf0ac0e1-bcbb-4dfe-8fc4-0b1923b461a6",
            "8f42e083-be92-4102-b1f0-fa58452c1a63",
        ]),
        "ChoiceProcessing" => identifiers.extend([
            "1d632984-de3c-4b4b-ad9f-d69682a10182",
            "8bfdb5eb-62dc-4851-8a2c-e983526356bf",
            "f72043b8-2d79-414e-bc4e-3972fe9dbca1",
        ]),
        "Click" => identifiers.extend([
            "11707a99-4eb9-4373-bc8c-84891483a034",
            "9874537f-454c-40ae-83e9-3b9cefbc6d08",
            "da8dfb86-c5d1-4e35-a8a4-01b167a60ad3",
        ]),
        "Creating" => identifiers.push("aeba313d-c467-44b3-b4a2-956340932c8f"),
        "DetailProcessing" => identifiers.push("2988b2a5-c887-4928-94ae-5d0c9c31e999"),
        "DocumentComplete" => identifiers.push("53325f0c-b112-4c44-ab12-5d1ee0b1f07b"),
        "EditTextChange" => identifiers.push("14256303-d2b7-4a58-bfab-e77493d10a59"),
        "ExternalEvent" => identifiers.push("5426e344-5740-4f23-99c1-99179a200dc5"),
        "FillCheckProcessingAtServer" => identifiers.push("e73d6384-49d2-4885-a752-a674d6ff7742"),
        "NavigationProcessing" => identifiers.push("93dfba16-26db-46f8-acb5-4f92f50c855f"),
        "NewWriteProcessing" => identifiers.push("ce67decf-16b8-4d61-b347-4e6a063580dc"),
        "NotificationProcessing" => identifiers.push("3699f6a3-9a2a-4c82-a775-6ff4824a08ca"),
        "OnChange" => identifiers.push("fe115cc8-9e33-4684-a166-bd5136fe7a9f"),
        "OnClose" => identifiers.push("ca21cd18-35b2-4281-b5c8-016ecc8da8ac"),
        "OnCreateAtServer" => identifiers.push("9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b"),
        "OnGetDataAtServer" => identifiers.push("97365900-eadf-4dfd-a9aa-fbb9ecabd079"),
        "OnLoadDataFromSettingsAtServer" => {
            identifiers.push("79cea13e-f6fb-4483-905d-713326405771")
        }
        "OnLoadUserSettingsAtServer" => identifiers.push("7b15b3db-1cd0-4e1d-a74b-2c972c9e2226"),
        "OnLoadVariantAtServer" => identifiers.push("87ce636e-9de6-4e42-9395-f0f189d08397"),
        "OnMainServerAvailabilityChange" => {
            identifiers.push("d6b86f20-722b-4fe6-83fa-85c6aa4c1fe5")
        }
        "OnOpen" => identifiers.push("3ccc650e-f631-4cae-8e33-3eaac610b5f9"),
        "OnReadAtServer" => identifiers.push("390d5e4b-e732-4c88-8748-9e211a416984"),
        "OnReopen" => identifiers.push("6b3175a5-c143-4179-a670-ef231dc0a688"),
        "OnSaveDataInSettingsAtServer" => identifiers.push("1952a54f-35ad-4928-902f-df212ab38ca3"),
        "OnSaveUserSettingsAtServer" => identifiers.push("961ee7c6-0327-422b-adcb-97a90c46753d"),
        "OnSaveVariantAtServer" => identifiers.push("499bb7af-6262-4de4-819f-ef264d1a20ec"),
        "OnUpdateUserSettingSetAtServer" => {
            identifiers.push("d817bccf-504e-4133-a79a-dd16e3a4df73")
        }
        "OnWriteAtServer" => identifiers.push("c1bc0d3e-d35e-4207-a06b-ece68ed25314"),
        "OnActivateField" => identifiers.push("6e973761-8683-47fa-a609-4e230950294d"),
        "Opening" => identifiers.push("ac5a9c5a-5f1d-4fc5-b88c-a187038c16d1"),
        "Selection" => identifiers.extend([
            "1282f000-23b6-4887-87f4-9e8e79db3d32",
            "22287505-97d8-4258-a318-209e2493f7eb",
            "3c3da18f-fc18-4f77-8c2d-96c25bec40a5",
        ]),
        "StartListChoice" => identifiers.push("b3b65989-73ac-4db3-b6cb-398cb41a062f"),
        "TextEditEnd" => identifiers.push("c331eb1b-d32b-4533-844c-1276600b64e3"),
        "URLGetProcessing" => identifiers.push("674956b3-e469-4fdc-acf5-24ebf88cf7ab"),
        "URLProcessing" => identifiers.extend([
            "d710ea07-5c96-4c43-ab6e-e138d3653780",
            "e0cd9bdf-88fa-428c-9f1f-86f7f73b11e2",
        ]),
        _ => {}
    }
    identifiers
}
pub const FORM_EVENT_UUIDS: &[(&str, &str, &str, &str)] = &[
    (
        "Form",
        "",
        "ValueChoice",
        "0bf5cb1e-85d7-4344-8e8e-e8e131006339",
    ),
    (
        "Form",
        "",
        "AddInDetachmentOnError",
        "ecc0d8bf-c3da-4af5-a7ec-836635143bf9",
    ),
    (
        "Form",
        "",
        "AfterComposeResult",
        "b634e40b-c7cd-471b-9d2d-03406a7ee2b2",
    ),
    (
        "Form",
        "",
        "BeforeExecute",
        "ea0a9886-1607-44fe-a446-2cc57548f57d",
    ),
    (
        "Form",
        "",
        "BeforeReopenFromOtherServer",
        "07884f97-281c-45ed-bb58-b1df2529c968",
    ),
    (
        "Form",
        "",
        "BeforeStart",
        "36205ca4-af87-4708-b594-00ffb647b887",
    ),
    (
        "Form",
        "",
        "CollaborationSystemUsersAutoComplete",
        "54bc68a5-4ffc-430c-8dd7-2d07cbb48ae5",
    ),
    (
        "Form",
        "",
        "CollaborationSystemUsersChoiceFormGetProcessing",
        "a00bb88f-4de1-4a8f-a720-1bc9b74689db",
    ),
    (
        "Form",
        "",
        "OnClientApplicationResume",
        "8edde14c-57d9-480d-8119-8eb26ed7dde2",
    ),
    (
        "Form",
        "",
        "OnClientApplicationSuspend",
        "1a97ed33-7804-41cc-abfe-9d45f937cb3c",
    ),
    (
        "Form",
        "",
        "OnComposeResult",
        "acb39a89-2fa6-4a11-a764-5597b67f5fff",
    ),
    (
        "Form",
        "",
        "OnReopenFromOtherServer",
        "14e2ecfe-38f1-402c-8107-44c13851e739",
    ),
    (
        "Form",
        "",
        "OnSettingsChange",
        "58a9c022-69bc-495e-aab1-32be2210fb79",
    ),
    (
        "GanttChartField",
        "",
        "OnActivateValue",
        "cb9edbbe-3f19-4173-b664-e2cfe2c4b7e7",
    ),
    (
        "GanttChartField",
        "",
        "BeforeExpand",
        "ebd6ed3f-b3f2-4918-aad3-56bddfc7aa40",
    ),
    (
        "SpreadSheetDocumentField",
        "",
        "AfterWrite",
        "b4fef3a2-96cf-4516-9d34-bb5e2b6f6c37",
    ),
    (
        "CalendarField",
        "",
        "OnChange",
        "fe115cc8-9e33-4684-a166-bd5136fe7a9f",
    ),
    (
        "CalendarField",
        "",
        "OnPeriodOutput",
        "1490ede6-6f33-4c6d-b971-53b2541331ea",
    ),
    (
        "CalendarField",
        "",
        "Drag",
        "8ad48496-8d0b-4f6c-ae48-99d95227884b",
    ),
    (
        "CalendarField",
        "",
        "DragCheck",
        "0d644ff6-443b-4390-86fa-7f9105e42711",
    ),
    (
        "CalendarField",
        "",
        "OnActivateDate",
        "3793cac5-9f9a-4b7c-adda-386e5cccf794",
    ),
    (
        "CalendarField",
        "",
        "Selection",
        "2feb1ee9-b750-4352-bb4c-67ba1c608dc6",
    ),
    (
        "ChartField",
        "",
        "OnActivate",
        "97b47b15-7987-4fb4-915f-3ed53d69adfa",
    ),
    (
        "ChartField",
        "",
        "DetailProcessing",
        "650da4af-3233-4ce0-a1ae-23f87a226eee",
    ),
    (
        "ChartField",
        "",
        "Selection",
        "515cd17b-dd4c-4181-bbbf-8676467acf49",
    ),
    (
        "CheckBoxField",
        "",
        "OnChange",
        "fe115cc8-9e33-4684-a166-bd5136fe7a9f",
    ),
    (
        "ExtendedTooltip",
        "",
        "Click",
        "11707a99-4eb9-4373-bc8c-84891483a034",
    ),
    (
        "ExtendedTooltip",
        "",
        "URLProcessing",
        "d710ea07-5c96-4c43-ab6e-e138d3653780",
    ),
    (
        "Form",
        "",
        "047d4d09-961c-4bdc-8519-eef10674c35b",
        "047d4d09-961c-4bdc-8519-eef10674c35b",
    ),
    (
        "Form",
        "",
        "213d1900-dcad-4616-9f20-3f077156a40f",
        "213d1900-dcad-4616-9f20-3f077156a40f",
    ),
    (
        "Form",
        "",
        "390d5e4b-e732-4c88-8748-9e211a416984",
        "390d5e4b-e732-4c88-8748-9e211a416984",
    ),
    (
        "Form",
        "",
        "8f42e083-be92-4102-b1f0-fa58452c1a63",
        "8f42e083-be92-4102-b1f0-fa58452c1a63",
    ),
    (
        "Form",
        "",
        "9cc34712-da5f-4faa-a653-343d2085fbe8",
        "9cc34712-da5f-4faa-a653-343d2085fbe8",
    ),
    (
        "Form",
        "",
        "ActivationProcessing",
        "b47699e1-b5d8-4c8a-91e9-183dec5820f5",
    ),
    (
        "Form",
        "",
        "AfterWrite",
        "047d4d09-961c-4bdc-8519-eef10674c35b",
    ),
    (
        "Form",
        "",
        "AfterWriteAtServer",
        "213d1900-dcad-4616-9f20-3f077156a40f",
    ),
    (
        "Form",
        "",
        "BeforeClose",
        "52dbb775-1631-4fd5-8c55-1615b5881dac",
    ),
    (
        "Form",
        "",
        "BeforeLoadDataFromSettingsAtServer",
        "e773807c-0c0c-4689-a093-231ddcd6409f",
    ),
    (
        "Form",
        "",
        "BeforeLoadUserSettingsAtServer",
        "40925042-2517-455b-a600-d68282829334",
    ),
    (
        "Form",
        "",
        "BeforeLoadVariantAtServer",
        "1dd89674-8b50-4240-9899-e3426b79cb02",
    ),
    (
        "Form",
        "",
        "ChoiceProcessing",
        "1d632984-de3c-4b4b-ad9f-d69682a10182",
    ),
    (
        "Form",
        "",
        "ExternalEvent",
        "5426e344-5740-4f23-99c1-99179a200dc5",
    ),
    (
        "Form",
        "",
        "FillCheckProcessingAtServer",
        "e73d6384-49d2-4885-a752-a674d6ff7742",
    ),
    (
        "Form",
        "",
        "NavigationProcessing",
        "93dfba16-26db-46f8-acb5-4f92f50c855f",
    ),
    (
        "Form",
        "",
        "NewWriteProcessing",
        "3b644f4f-055f-4808-bdc6-a50ce895e4d9",
    ),
    (
        "Form",
        "",
        "NotificationProcessing",
        "3699f6a3-9a2a-4c82-a775-6ff4824a08ca",
    ),
    (
        "Form",
        "",
        "OnChangeDisplaySettings",
        "b98da5a8-349c-4159-a6a8-17a34ceb10ec",
    ),
    (
        "Form",
        "",
        "OnClose",
        "ca21cd18-35b2-4281-b5c8-016ecc8da8ac",
    ),
    (
        "Form",
        "",
        "OnCreateAtServer",
        "9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b",
    ),
    (
        "Form",
        "",
        "OnLoadDataFromSettingsAtServer",
        "79cea13e-f6fb-4483-905d-713326405771",
    ),
    (
        "Form",
        "",
        "OnLoadUserSettingsAtServer",
        "7b15b3db-1cd0-4e1d-a74b-2c972c9e2226",
    ),
    (
        "Form",
        "",
        "OnLoadVariantAtServer",
        "87ce636e-9de6-4e42-9395-f0f189d08397",
    ),
    (
        "Form",
        "",
        "OnMainServerAvailabilityChange",
        "d6b86f20-722b-4fe6-83fa-85c6aa4c1fe5",
    ),
    (
        "Form",
        "",
        "OnPasteFromClipboard",
        "2c5f182c-1a2b-4fe1-a340-71979d5c39a8",
    ),
    (
        "HTMLDocumentField",
        "",
        "BeforePrint",
        "7de586c4-b5b7-40f7-917f-8049b127e015",
    ),
    (
        "InputField",
        "",
        "Click",
        "11707a99-4eb9-4373-bc8c-84891483a034",
    ),
    (
        "InputField",
        "",
        "URLProcessing",
        "d710ea07-5c96-4c43-ab6e-e138d3653780",
    ),
    (
        "InputField",
        "",
        "MultipleValueOpening",
        "e6e68c5f-dc83-43c1-b6ca-438be00b77c1",
    ),
    (
        "Table",
        "",
        "URLListGetProcessing",
        "44498116-1641-4bfa-ae33-86e53c205797",
    ),
    ("Form", "", "OnOpen", "3ccc650e-f631-4cae-8e33-3eaac610b5f9"),
    (
        "Form",
        "",
        "OnReadAtServer",
        "390d5e4b-e732-4c88-8748-9e211a416984",
    ),
    (
        "Form",
        "",
        "OnReopen",
        "6b3175a5-c143-4179-a670-ef231dc0a688",
    ),
    (
        "Form",
        "",
        "OnSaveDataInSettingsAtServer",
        "1952a54f-35ad-4928-902f-df212ab38ca3",
    ),
    (
        "Form",
        "",
        "OnSaveUserSettingsAtServer",
        "961ee7c6-0327-422b-adcb-97a90c46753d",
    ),
    (
        "Form",
        "",
        "OnSaveVariantAtServer",
        "499bb7af-6262-4de4-819f-ef264d1a20ec",
    ),
    (
        "Form",
        "",
        "OnUpdateUserSettingSetAtServer",
        "d817bccf-504e-4133-a79a-dd16e3a4df73",
    ),
    (
        "Form",
        "",
        "OnWriteAtServer",
        "c1bc0d3e-d35e-4207-a06b-ece68ed25314",
    ),
    (
        "Form",
        "",
        "URLGetProcessing",
        "674956b3-e469-4fdc-acf5-24ebf88cf7ab",
    ),
    (
        "Form",
        "",
        "URLListGetProcessing",
        "44498116-1641-4bfa-ae33-86e53c205797",
    ),
    (
        "Form",
        "",
        "URLProcessing",
        "e0cd9bdf-88fa-428c-9f1f-86f7f73b11e2",
    ),
    (
        "Form",
        "",
        "bf0ac0e1-bcbb-4dfe-8fc4-0b1923b461a6",
        "bf0ac0e1-bcbb-4dfe-8fc4-0b1923b461a6",
    ),
    (
        "Form",
        "",
        "c1bc0d3e-d35e-4207-a06b-ece68ed25314",
        "c1bc0d3e-d35e-4207-a06b-ece68ed25314",
    ),
    (
        "FormattedDocumentField",
        "",
        "OnChange",
        "fe115cc8-9e33-4684-a166-bd5136fe7a9f",
    ),
    (
        "GanttChartField",
        "",
        "DetailProcessing",
        "8724b8d4-140d-4357-8ac9-46e29ba7b168",
    ),
    (
        "GanttChartField",
        "",
        "OnChange",
        "fe115cc8-9e33-4684-a166-bd5136fe7a9f",
    ),
    (
        "GanttChartField",
        "",
        "Selection",
        "3aab5acd-9e00-4d33-8242-3cdb677bb0f3",
    ),
    (
        "GanttChartField",
        "",
        "OnIntervalEditEnd",
        "fe4544e7-5b1a-441c-8ab9-198137e6d3c7",
    ),
    (
        "GraphicalSchemaField",
        "",
        "OnActivate",
        "83c14f85-ab1f-4c77-bd3b-81970b72543b",
    ),
    (
        "GraphicalSchemaField",
        "",
        "OnChange",
        "fe115cc8-9e33-4684-a166-bd5136fe7a9f",
    ),
    (
        "PlannerField",
        "",
        "CommandGenerateProcessing",
        "b34abb58-ee89-4119-945c-6432e9ef04a9",
    ),
    (
        "PlannerField",
        "",
        "DragCheck",
        "0d644ff6-443b-4390-86fa-7f9105e42711",
    ),
    (
        "PlannerField",
        "",
        "DragStart",
        "6d4d6747-a823-4f61-ab31-a426572f2c6c",
    ),
    (
        "PlannerField",
        "",
        "DragEnd",
        "cb286ab3-3a1c-40d2-a232-6e64f624ccec",
    ),
    (
        "PlannerField",
        "",
        "BeforeCreate",
        "2c8ad9e0-53f0-406d-9c8b-460f6cb6fd74",
    ),
    (
        "PlannerField",
        "",
        "BeforeDelete",
        "6f758c30-b414-4949-a236-584bccb0102a",
    ),
    (
        "PlannerField",
        "",
        "BeforeStartEdit",
        "82f5f464-5aa5-4efc-9813-51432c74ff8e",
    ),
    (
        "PlannerField",
        "",
        "BeforeStartQuickEdit",
        "b56fa930-855b-4e67-a87c-8ea917d1dfab",
    ),
    (
        "PlannerField",
        "",
        "OnActivate",
        "be7d3bef-f900-44da-a5e9-88da3c0a9a8a",
    ),
    (
        "PlannerField",
        "",
        "OnCurrentRepresentationPeriodChange",
        "5e6c8466-44d0-4fd0-8d87-ac749c16ff60",
    ),
    (
        "PlannerField",
        "",
        "OnEditEnd",
        "68fc3ed6-a517-4843-a7a4-473cf4e27209",
    ),
    (
        "PlannerField",
        "",
        "Selection",
        "b6aaed5c-8a5a-4a03-bd5b-1f14d0f099ec",
    ),
    (
        "GraphicalSchemaField",
        "",
        "Selection",
        "3c3da18f-fc18-4f77-8c2d-96c25bec40a5",
    ),
    (
        "HTMLDocumentField",
        "",
        "DocumentComplete",
        "53325f0c-b112-4c44-ab12-5d1ee0b1f07b",
    ),
    (
        "HTMLDocumentField",
        "",
        "OnChange",
        FIELD_ON_CHANGE_EVENT_UUID,
    ),
    (
        "HTMLDocumentField",
        "",
        "OnClick",
        "da8dfb86-c5d1-4e35-a8a4-01b167a60ad3",
    ),
    (
        "InputField",
        "",
        "AutoComplete",
        "178a97c4-0ffe-4fcc-93e6-505369939da5",
    ),
    (
        "InputField",
        "",
        "ChoiceProcessing",
        "f72043b8-2d79-414e-bc4e-3972fe9dbca1",
    ),
    (
        "InputField",
        "",
        "Clearing",
        "b50dc41b-c15a-4ebe-a17f-d01e51c47de6",
    ),
    (
        "InputField",
        "",
        "Creating",
        "aeba313d-c467-44b3-b4a2-956340932c8f",
    ),
    (
        "InputField",
        "",
        "EditTextChange",
        "14256303-d2b7-4a58-bfab-e77493d10a59",
    ),
    (
        "InputField",
        "",
        "MultipleValuesDelete",
        "49ede602-af78-4a50-b821-ec81f6778f2d",
    ),
    (
        "InputField",
        "",
        "OnChange",
        "fe115cc8-9e33-4684-a166-bd5136fe7a9f",
    ),
    (
        "InputField",
        "",
        "MultipleValuesAdd",
        "9d59f117-9183-4044-be98-829c9cd48754",
    ),
    (
        "InputField",
        "",
        "MultipleValueURLProcessing",
        "26b8cded-3de1-4118-90ea-08e3cde193ec",
    ),
    (
        "InputField",
        "",
        "Opening",
        "ac5a9c5a-5f1d-4fc5-b88c-a187038c16d1",
    ),
    (
        "InputField",
        "",
        "StartChoice",
        "1960479b-4d89-4eba-8b39-0aa802020558",
    ),
    (
        "InputField",
        "",
        "StartListChoice",
        "b3b65989-73ac-4db3-b6cb-398cb41a062f",
    ),
    (
        "InputField",
        "",
        "TextEditEnd",
        "c331eb1b-d32b-4533-844c-1276600b64e3",
    ),
    (
        "InputField",
        "",
        "Tuning",
        "70636369-514c-4662-977e-1c3976c9756c",
    ),
    (
        "LabelDecoration",
        "",
        "Click",
        "11707a99-4eb9-4373-bc8c-84891483a034",
    ),
    (
        "LabelDecoration",
        "",
        "URLProcessing",
        "d710ea07-5c96-4c43-ab6e-e138d3653780",
    ),
    (
        "LabelField",
        "",
        "Click",
        "eba5f295-c611-4dd9-84b5-22911ad60c53",
    ),
    (
        "LabelField",
        "",
        "OnChange",
        "fe115cc8-9e33-4684-a166-bd5136fe7a9f",
    ),
    (
        "LabelField",
        "",
        "URLProcessing",
        "509eca20-d6e4-4fef-a0f8-3a6b44c64178",
    ),
    (
        "Pages",
        "",
        "OnCurrentPageChange",
        "526c501f-ed3f-4db4-8731-fd0324707501",
    ),
    (
        "PictureDecoration",
        "",
        "Click",
        "9874537f-454c-40ae-83e9-3b9cefbc6d08",
    ),
    (
        "PictureDecoration",
        "",
        "Drag",
        "8ad48496-8d0b-4f6c-ae48-99d95227884b",
    ),
    (
        "PictureDecoration",
        "",
        "DragCheck",
        "0d644ff6-443b-4390-86fa-7f9105e42711",
    ),
    (
        "PictureField",
        "",
        "Click",
        "996b8c30-7a89-4973-8d56-2c9ce2976695",
    ),
    (
        "PictureField",
        "",
        "Drag",
        "8ad48496-8d0b-4f6c-ae48-99d95227884b",
    ),
    (
        "PictureField",
        "",
        "DragCheck",
        "0d644ff6-443b-4390-86fa-7f9105e42711",
    ),
    (
        "PictureField",
        "",
        "OnChange",
        "fe115cc8-9e33-4684-a166-bd5136fe7a9f",
    ),
    (
        "RadioButtonField",
        "",
        "OnChange",
        "fe115cc8-9e33-4684-a166-bd5136fe7a9f",
    ),
    (
        "SpreadSheetDocumentField",
        "",
        "AdditionalDetailProcessing",
        "0b8dc702-d001-4637-a215-9f35613e096c",
    ),
    (
        "SpreadSheetDocumentField",
        "",
        "BeforeWrite",
        "b7646583-04d3-4905-8f04-8985914bd1b7",
    ),
    (
        "Table",
        "",
        "OnCurrentParentChange",
        "2971b9a9-1724-4f34-aaa4-f3db584c3ca0",
    ),
    (
        "SpreadSheetDocumentField",
        "",
        "BeforePrint",
        "61455593-0982-4415-bc2e-2e8722a7abd0",
    ),
    (
        "SpreadSheetDocumentField",
        "",
        "DetailProcessing",
        "2988b2a5-c887-4928-94ae-5d0c9c31e999",
    ),
    (
        "SpreadSheetDocumentField",
        "",
        "Drag",
        "8ad48496-8d0b-4f6c-ae48-99d95227884b",
    ),
    (
        "SpreadSheetDocumentField",
        "",
        "DragCheck",
        "0d644ff6-443b-4390-86fa-7f9105e42711",
    ),
    (
        "SpreadSheetDocumentField",
        "",
        "DragEnd",
        "cb286ab3-3a1c-40d2-a232-6e64f624ccec",
    ),
    (
        "SpreadSheetDocumentField",
        "",
        "DragStart",
        "6d4d6747-a823-4f61-ab31-a426572f2c6c",
    ),
    (
        "SpreadSheetDocumentField",
        "",
        "OnActivate",
        "2042ec93-3108-4190-b767-ec6c10dd9ff4",
    ),
    (
        "SpreadSheetDocumentField",
        "",
        "OnChange",
        "fe115cc8-9e33-4684-a166-bd5136fe7a9f",
    ),
    (
        "SpreadSheetDocumentField",
        "",
        "OnChangeAreaContent",
        "411a4578-276c-4f4a-b56a-b3b01181c997",
    ),
    (
        "SpreadSheetDocumentField",
        "",
        "Selection",
        "22287505-97d8-4258-a318-209e2493f7eb",
    ),
    (
        "SpreadSheetDocumentField",
        "",
        "URLProcessing",
        "06d41ccc-4e8a-46f8-aeff-b3303cf753d2",
    ),
    (
        "Table",
        "",
        "2391e7b8-7235-45d7-ab7e-6ff3dc086396",
        "2391e7b8-7235-45d7-ab7e-6ff3dc086396",
    ),
    (
        "Table",
        "",
        "2ccfdec5-583d-4eca-8319-e55de492665a",
        "2ccfdec5-583d-4eca-8319-e55de492665a",
    ),
    (
        "Table",
        "",
        "4d88756d-bad4-4fde-92e1-c1f1402ac6b2",
        "4d88756d-bad4-4fde-92e1-c1f1402ac6b2",
    ),
    (
        "Table",
        "",
        "AfterDeleteRow",
        "de65638d-a806-4a76-bc10-f62bbc86e0e7",
    ),
    (
        "Table",
        "",
        "BeforeAddRow",
        "2391e7b8-7235-45d7-ab7e-6ff3dc086396",
    ),
    (
        "Table",
        "",
        "BeforeCollapse",
        "a7a9dc42-29b6-4c5b-8980-6d0b87149bdd",
    ),
    (
        "Table",
        "",
        "BeforeDeleteRow",
        "2ccfdec5-583d-4eca-8319-e55de492665a",
    ),
    (
        "Table",
        "",
        "BeforeEditEnd",
        "4d88756d-bad4-4fde-92e1-c1f1402ac6b2",
    ),
    (
        "Table",
        "",
        "BeforeExpand",
        "7c39b7bc-db0f-4410-9d98-8e5b7896995e",
    ),
    (
        "Table",
        "",
        "BeforeLoadUserSettingsAtServer",
        "c41e7b98-098c-433e-8ac3-56ec2a2c49e2",
    ),
    (
        "Table",
        "",
        "BeforeRowChange",
        "ab930362-ff94-4dcb-ad16-188805d23e3c",
    ),
    (
        "Table",
        "",
        "ChoiceProcessing",
        "8bfdb5eb-62dc-4851-8a2c-e983526356bf",
    ),
    ("Table", "", "Drag", "8ad48496-8d0b-4f6c-ae48-99d95227884b"),
    (
        "Table",
        "",
        "DragCheck",
        "0d644ff6-443b-4390-86fa-7f9105e42711",
    ),
    (
        "Table",
        "",
        "DragEnd",
        "cb286ab3-3a1c-40d2-a232-6e64f624ccec",
    ),
    (
        "Table",
        "",
        "DragStart",
        "6d4d6747-a823-4f61-ab31-a426572f2c6c",
    ),
    (
        "Table",
        "",
        "NewWriteProcessing",
        "ce67decf-16b8-4d61-b347-4e6a063580dc",
    ),
    (
        "Table",
        "",
        "OnActivateCell",
        "f228b12f-d892-4925-b338-695617357b32",
    ),
    (
        "Table",
        "",
        "OnActivateField",
        "6e973761-8683-47fa-a609-4e230950294d",
    ),
    (
        "Table",
        "",
        "OnActivateRow",
        "60edb81d-887b-478e-94ee-7fef2b13393d",
    ),
    (
        "Table",
        "",
        "OnHover",
        "c676f87f-6c33-4dba-aad8-0526726d1bcf",
    ),
    (
        "Table",
        "",
        "OnSelectedRowsSetChange",
        "147fd867-8f22-4463-939d-4b48c5860c89",
    ),
    (
        "Table",
        "",
        "OnChange",
        "fe115cc8-9e33-4684-a166-bd5136fe7a9f",
    ),
    (
        "Table",
        "",
        "OnEditEnd",
        "01d80ddd-dce5-4db3-beb5-f63c97cb05b9",
    ),
    (
        "Table",
        "",
        "OnGetDataAtServer",
        "97365900-eadf-4dfd-a9aa-fbb9ecabd079",
    ),
    (
        "Table",
        "",
        "OnLoadUserSettingsAtServer",
        "336b3ee5-d67f-4651-b098-e2c53f8317e2",
    ),
    (
        "Table",
        "",
        "OnSaveUserSettingsAtServer",
        "a73dae96-734d-42e4-8ae7-b70249ecd233",
    ),
    (
        "Table",
        "",
        "OnStartEdit",
        "b3c10170-c5ff-4cba-b537-679e1c872b45",
    ),
    (
        "Table",
        "",
        "OnUpdateUserSettingSetAtServer",
        "e91128e6-621d-4dc8-b12e-bd65aeb37e2d",
    ),
    (
        "Table",
        "",
        "RefreshRequestProcessing",
        "ff33c4d6-a0db-4906-992e-37b3f44cd97a",
    ),
    (
        "Table",
        "",
        "Selection",
        "1282f000-23b6-4887-87f4-9e8e79db3d32",
    ),
    (
        "Table",
        "",
        "URLGetProcessing",
        "674956b3-e469-4fdc-acf5-24ebf88cf7ab",
    ),
    (
        "Table",
        "",
        "ValueChoice",
        "0d8cf5b0-55eb-4d1e-960a-22c160210945",
    ),
    (
        "Table",
        "",
        "ab930362-ff94-4dcb-ad16-188805d23e3c",
        "ab930362-ff94-4dcb-ad16-188805d23e3c",
    ),
    (
        "Table",
        "",
        "b3c10170-c5ff-4cba-b537-679e1c872b45",
        "b3c10170-c5ff-4cba-b537-679e1c872b45",
    ),
    (
        "Table",
        "",
        "de65638d-a806-4a76-bc10-f62bbc86e0e7",
        "de65638d-a806-4a76-bc10-f62bbc86e0e7",
    ),
    (
        "TextDocumentField",
        "",
        "OnChange",
        "fe115cc8-9e33-4684-a166-bd5136fe7a9f",
    ),
    (
        "TrackBarField",
        "",
        "OnChange",
        "fe115cc8-9e33-4684-a166-bd5136fe7a9f",
    ),
    (
        "Form",
        "cfg:AccountingRegisterRecordSet",
        "BeforeWrite",
        "9cc34712-da5f-4faa-a653-343d2085fbe8",
    ),
    (
        "Form",
        "cfg:AccountingRegisterRecordSet",
        "BeforeWriteAtServer",
        "bf0ac0e1-bcbb-4dfe-8fc4-0b1923b461a6",
    ),
    (
        "Form",
        "cfg:BusinessProcessObject",
        "BeforeWrite",
        "9cc34712-da5f-4faa-a653-343d2085fbe8",
    ),
    (
        "Form",
        "cfg:BusinessProcessObject",
        "BeforeWriteAtServer",
        "bf0ac0e1-bcbb-4dfe-8fc4-0b1923b461a6",
    ),
    (
        "Form",
        "cfg:CatalogObject",
        "BeforeWrite",
        "9cc34712-da5f-4faa-a653-343d2085fbe8",
    ),
    (
        "Form",
        "cfg:CatalogObject",
        "BeforeWriteAtServer",
        "bf0ac0e1-bcbb-4dfe-8fc4-0b1923b461a6",
    ),
    (
        "Form",
        "cfg:ChartOfAccountsObject",
        "BeforeWriteAtServer",
        "bf0ac0e1-bcbb-4dfe-8fc4-0b1923b461a6",
    ),
    (
        "Form",
        "cfg:ChartOfCalculationTypesObject",
        "BeforeWrite",
        "9cc34712-da5f-4faa-a653-343d2085fbe8",
    ),
    (
        "Form",
        "cfg:ChartOfCalculationTypesObject",
        "BeforeWriteAtServer",
        "bf0ac0e1-bcbb-4dfe-8fc4-0b1923b461a6",
    ),
    (
        "Form",
        "cfg:ChartOfCharacteristicTypesObject",
        "BeforeWrite",
        "9cc34712-da5f-4faa-a653-343d2085fbe8",
    ),
    (
        "Form",
        "cfg:ChartOfCharacteristicTypesObject",
        "BeforeWriteAtServer",
        "bf0ac0e1-bcbb-4dfe-8fc4-0b1923b461a6",
    ),
    (
        "Form",
        "cfg:ConstantsSet",
        "BeforeWrite",
        "9cc34712-da5f-4faa-a653-343d2085fbe8",
    ),
    (
        "Form",
        "cfg:ConstantsSet",
        "BeforeWriteAtServer",
        "bf0ac0e1-bcbb-4dfe-8fc4-0b1923b461a6",
    ),
    (
        "Form",
        "cfg:DocumentObject",
        "BeforeWrite",
        "8a5894c9-d2ff-4c1d-b433-89cc352bbfbc",
    ),
    (
        "Form",
        "cfg:DocumentObject",
        "BeforeWriteAtServer",
        "8f42e083-be92-4102-b1f0-fa58452c1a63",
    ),
    (
        "Form",
        "cfg:ExchangePlanObject",
        "BeforeWrite",
        "9cc34712-da5f-4faa-a653-343d2085fbe8",
    ),
    (
        "Form",
        "cfg:ExchangePlanObject",
        "BeforeWriteAtServer",
        "bf0ac0e1-bcbb-4dfe-8fc4-0b1923b461a6",
    ),
    (
        "Form",
        "cfg:InformationRegisterRecordManager",
        "BeforeWrite",
        "9cc34712-da5f-4faa-a653-343d2085fbe8",
    ),
    (
        "Form",
        "cfg:InformationRegisterRecordManager",
        "BeforeWriteAtServer",
        "bf0ac0e1-bcbb-4dfe-8fc4-0b1923b461a6",
    ),
    (
        "Form",
        "cfg:InformationRegisterRecordSet",
        "BeforeWrite",
        "9cc34712-da5f-4faa-a653-343d2085fbe8",
    ),
    (
        "Form",
        "cfg:InformationRegisterRecordSet",
        "BeforeWriteAtServer",
        "bf0ac0e1-bcbb-4dfe-8fc4-0b1923b461a6",
    ),
    (
        "Form",
        "cfg:TaskObject",
        "BeforeWrite",
        "9cc34712-da5f-4faa-a653-343d2085fbe8",
    ),
    (
        "Form",
        "cfg:TaskObject",
        "BeforeWriteAtServer",
        "bf0ac0e1-bcbb-4dfe-8fc4-0b1923b461a6",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_event_uuid_entry_is_canonical_and_roundtrips() {
        for &(owner, class, name, uuid) in FORM_EVENT_UUIDS {
            assert!(
                is_canonical_uuid(uuid),
                "non-canonical UUID {uuid} for ({owner}, {class}, {name})"
            );
            assert_eq!(form_event_uuid(owner, class, name), Some(uuid));
            assert_eq!(form_event_uuid(owner, class, uuid), Some(uuid));
        }
    }

    #[test]
    fn child_collection_excludes_field_on_change_and_resolves_all_owners() {
        assert_eq!(
            form_child_collection_event_name("CalendarField", FIELD_ON_CHANGE_EVENT_UUID),
            None
        );
        assert_eq!(
            form_child_collection_event_name(
                "CalendarField",
                "1490ede6-6f33-4c6d-b971-53b2541331ea"
            ),
            Some("OnPeriodOutput")
        );
        assert_eq!(
            form_child_collection_event_name("Pages", "526c501f-ed3f-4db4-8731-fd0324707501"),
            Some("OnCurrentPageChange")
        );
        assert_eq!(
            group_event_name_8_5_1(GROUP_CLICK_EVENT_UUID),
            Some("Click")
        );
    }

    /// Every event the writer can place reads back under the name it was
    /// placed by, for the owner it was placed for.
    ///
    /// The reading tables (`form_event_name_from_identifier` for the form root
    /// and an item's own record, `form_child_collection_event_name` for an
    /// item's option-bag collection) and the writing table (`FORM_EVENT_UUIDS`)
    /// are two directions of one fact, and each was kept by hand: a uuid the
    /// writer knew and the reader did not exported as a bare identifier, and a
    /// uuid the reader knew and the writer did not refused the form. This walks
    /// the writing table and asks the reading side for the same name back.
    ///
    /// Two kinds of row are not read back as a name, and both are deliberate:
    /// the `name == uuid` rows, which are the identifiers the platform writes
    /// for an event it declines to name, and a named row whose owner also holds
    /// such an identifier row for the same uuid (`Table`'s `BeforeAddRow`,
    /// `BeforeDeleteRow`, `BeforeEditEnd`) -- the identifier row is what the
    /// reader answers there, by design.
    #[test]
    fn every_writable_event_reads_back_under_its_own_name() {
        let identifier_rows = FORM_EVENT_UUIDS
            .iter()
            .filter(|(_, _, name, uuid)| name.eq_ignore_ascii_case(uuid))
            .map(|(owner, _, _, uuid)| (*owner, *uuid))
            .collect::<Vec<_>>();
        for &(owner, class, name, uuid) in FORM_EVENT_UUIDS {
            if identifier_rows.iter().any(|(row_owner, row_uuid)| {
                *row_owner == owner && row_uuid.eq_ignore_ascii_case(uuid)
            }) {
                assert_eq!(form_event_uuid(owner, class, uuid), Some(uuid));
                continue;
            }
            let read_back = if owner == "Form" {
                form_event_name_from_identifier(uuid)
            } else {
                form_child_collection_event_name(owner, uuid)
                    .or_else(|| form_child_event_name_from_identifier(uuid))
            };
            assert_eq!(
                read_back,
                Some(name),
                "{uuid} of ({owner}, {class}) is written as {name} and read back as {read_back:?}"
            );
        }
    }

    /// The two root events the platform names and both tables lacked.
    #[test]
    fn reopen_from_other_server_events_have_their_names() {
        for (uuid, name) in [
            (
                "07884f97-281c-45ed-bb58-b1df2529c968",
                "BeforeReopenFromOtherServer",
            ),
            (
                "14e2ecfe-38f1-402c-8107-44c13851e739",
                "OnReopenFromOtherServer",
            ),
        ] {
            assert_eq!(form_event_name_from_identifier(uuid), Some(name));
            assert_eq!(form_event_uuid("Form", "", name), Some(uuid));
            assert_eq!(
                form_event_layout_identifiers(name),
                vec![name, uuid],
                "an existing layout entry stored under {uuid} is kept only if {name} names it"
            );
        }
    }

    /// The item events the platform names and both tables lacked: one
    /// `SpreadSheetDocumentField` event and two `GanttChartField` ones.
    #[test]
    fn spreadsheet_and_gantt_item_events_have_their_names() {
        for (owner, uuid, name) in [
            (
                "SpreadSheetDocumentField",
                "b4fef3a2-96cf-4516-9d34-bb5e2b6f6c37",
                "AfterWrite",
            ),
            (
                "GanttChartField",
                "cb9edbbe-3f19-4173-b664-e2cfe2c4b7e7",
                "OnActivateValue",
            ),
            (
                "GanttChartField",
                "ebd6ed3f-b3f2-4918-aad3-56bddfc7aa40",
                "BeforeExpand",
            ),
        ] {
            assert_eq!(form_child_collection_event_name(owner, uuid), Some(name));
            assert_eq!(form_child_event_name_from_identifier(uuid), Some(name));
            assert_eq!(form_event_uuid(owner, "", name), Some(uuid));
        }
    }
}
