//! Issue #1175: localized presentation properties across multilingual metadata
//! (reordered `en`/`ru`/`ro` `<v8:item>` pairs, edits, added/removed languages)
//! must be classified as non-structural presentation changes rather than
//! `a property no rule covers`, while genuine structural and unknown property
//! changes remain refused across `apply_check`, `ApplyCheckGate`, and S1.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::Result;
use ibcmd_apply_check::apply_check::{
    Inputs, Reason, ReasonClass, RowProvider, RuleId, Verdict, check, check_trees,
    s1::{self, RefusalCode},
};
use ibcmd_config_apply::mssql_config_apply::{check_gate, synonyms};
use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
use ibcmd_schema::configuration_mobile::FUNCTIONALITIES;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

struct ScratchTrees {
    root: PathBuf,
}

impl ScratchTrees {
    fn new(label: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "ibcmd-issue-1175-{label}-{}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(root.join("old")).unwrap();
        fs::create_dir_all(root.join("new")).unwrap();
        Self { root }
    }

    fn put(&self, side: &str, rel: &str, text: &str) {
        let path = self.root.join(side).join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn check(&self) -> Verdict {
        check_trees(&self.root.join("old"), &self.root.join("new")).unwrap()
    }
}

impl Drop for ScratchTrees {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).ok();
    }
}

const NS: &str = concat!(
    "xmlns=\"http://v8.1c.ru/8.3/MDClasses\" ",
    "xmlns:app=\"http://v8.1c.ru/8.2/managed-application/core\" ",
    "xmlns:cfg=\"http://v8.1c.ru/8.1/data/enterprise/current-config\" ",
    "xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" ",
    "xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" ",
    "xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" ",
    "xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\""
);

fn localized(tag: &str, pairs: &[(&str, &str)]) -> String {
    if pairs.is_empty() {
        return format!("<{tag}/>");
    }
    let items = pairs
        .iter()
        .map(|(lang, text)| {
            format!("<v8:item><v8:lang>{lang}</v8:lang><v8:content>{text}</v8:content></v8:item>")
        })
        .collect::<String>();
    format!("<{tag}>{items}</{tag}>")
}

fn meta_doc(version: &str, body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
         <MetaDataObject {NS} version=\"{version}\">{body}</MetaDataObject>"
    )
}

fn object_doc(
    version: &str,
    kind: &str,
    uuid: &str,
    name: &str,
    properties: &str,
    children: &str,
) -> String {
    meta_doc(
        version,
        &format!(
            "<{kind} uuid=\"{uuid}\">\
             <Properties><Name>{name}</Name>{properties}</Properties>\
             <ChildObjects>{children}</ChildObjects></{kind}>"
        ),
    )
}

const CFG_UUID: &str = "10000000-0000-4000-8000-000000000001";
const LANG_EN_UUID: &str = "10000000-0000-4000-8000-000000000011";
const LANG_RU_UUID: &str = "10000000-0000-4000-8000-000000000012";
const LANG_RO_UUID: &str = "10000000-0000-4000-8000-000000000013";
const CONST_UUID: &str = "10000000-0000-4000-8000-000000000021";
const CAT_UUID: &str = "10000000-0000-4000-8000-000000000031";
const CAT_ATTR_UUID: &str = "10000000-0000-4000-8000-000000000032";
const CAT_TS_UUID: &str = "10000000-0000-4000-8000-000000000033";
const CAT_TS_ATTR_UUID: &str = "10000000-0000-4000-8000-000000000034";
const DOC_UUID: &str = "10000000-0000-4000-8000-000000000041";
const DOC_ATTR_UUID: &str = "10000000-0000-4000-8000-000000000042";
const REG_UUID: &str = "10000000-0000-4000-8000-000000000051";
const REG_DIM_UUID: &str = "10000000-0000-4000-8000-000000000052";
const REG_RES_UUID: &str = "10000000-0000-4000-8000-000000000053";
const COMMON_ATTR_UUID: &str = "10000000-0000-4000-8000-000000000061";
const COA_UUID: &str = "10000000-0000-4000-8000-000000000071";

const CONFIG_SECTIONS: [&str; 7] = [
    "9cd510cd-abfc-11d4-9434-004095e12fc7",
    "9fcd25a0-4822-11d4-9414-008048da11f9",
    "e3687481-0a87-462c-a166-9f34594f9bba",
    "9de14907-ec23-4a07-96f0-85521cb6b53b",
    "51f2d5d8-ea4d-4064-8892-82951750031e",
    "e68182ea-4237-4383-967f-90c1e3370bc7",
    "fb282519-d103-4dd3-bc12-cb271d631dfc",
];

fn compilable_configuration_xml() -> String {
    let contained = CONFIG_SECTIONS
        .iter()
        .enumerate()
        .map(|(index, class_id)| {
            format!(
                "<xr:ContainedObject>\
                 <xr:ClassId>{class_id}</xr:ClassId>\
                 <xr:ObjectId>20000000-0000-4000-8000-00000000000{}</xr:ObjectId>\
                 </xr:ContainedObject>",
                index + 1
            )
        })
        .collect::<String>();
    let funcs = FUNCTIONALITIES
        .iter()
        .map(|(_, name)| {
            format!(
                "<app:functionality>\
                 <app:functionality>{name}</app:functionality>\
                 <app:use>false</app:use>\
                 </app:functionality>"
            )
        })
        .collect::<String>();
    meta_doc(
        "2.20",
        &format!(
            "<Configuration uuid=\"{CFG_UUID}\">\
             <InternalInfo>{contained}</InternalInfo>\
             <Properties>\
               <Name>MainApp</Name>\
               {}\
               <Comment/>\
               <NamePrefix/>\
               <ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode>\
               <DefaultRunMode>ManagedApplication</DefaultRunMode>\
               <UsePurposes><v8:Value xsi:type=\"app:ApplicationUsePurpose\">PlatformApplication</v8:Value></UsePurposes>\
               <ScriptVariant>English</ScriptVariant>\
               <DefaultRoles/>\
               <Vendor>Synthetic</Vendor>\
               <Version>1.0.0.1</Version>\
               <UpdateCatalogAddress/>\
               <IncludeHelpInContents>false</IncludeHelpInContents>\
               <UseManagedFormInOrdinaryApplication>true</UseManagedFormInOrdinaryApplication>\
               <UseOrdinaryFormInManagedApplication>false</UseOrdinaryFormInManagedApplication>\
               <AdditionalFullTextSearchDictionaries/>\
               <CommonSettingsStorage/>\
               <ReportsUserSettingsStorage/>\
               <ReportsVariantsStorage/>\
               <FormDataSettingsStorage/>\
               <DynamicListsUserSettingsStorage/>\
               <URLExternalDataStorage/>\
               <Content/>\
               <DefaultReportForm/>\
               <DefaultReportVariantForm/>\
               <DefaultReportSettingsForm/>\
               <DefaultReportAppearanceTemplate/>\
               <DefaultDynamicListSettingsForm/>\
               <DefaultSearchForm/>\
               <DefaultDataHistoryChangeHistoryForm/>\
               <DefaultDataHistoryVersionDataForm/>\
               <DefaultDataHistoryVersionDifferencesForm/>\
               <DefaultCollaborationSystemUsersChoiceForm/>\
               <RequiredMobileApplicationPermissions/>\
               <UsedMobileApplicationFunctionalities>{funcs}</UsedMobileApplicationFunctionalities>\
               <StandaloneConfigurationRestrictionRoles/>\
               <MobileApplicationURLs/>\
               <AllowedIncomingShareRequestTypes/>\
               <MainClientApplicationWindowMode>Normal</MainClientApplicationWindowMode>\
               <DefaultInterface/>\
               <DefaultStyle/>\
               <DefaultLanguage>Language.English</DefaultLanguage>\
               <BriefInformation/>\
               <DetailedInformation/>\
               <Copyright/>\
               <VendorInformationAddress/>\
               <ConfigurationInformationAddress/>\
               <DataLockControlMode>Managed</DataLockControlMode>\
               <ObjectAutonumerationMode>NotAutoFree</ObjectAutonumerationMode>\
               <ModalityUseMode>UseWithWarnings</ModalityUseMode>\
               <SynchronousPlatformExtensionAndAddInCallUseMode>Use</SynchronousPlatformExtensionAndAddInCallUseMode>\
               <InterfaceCompatibilityMode>TaxiEnableVersion8_2</InterfaceCompatibilityMode>\
               <DatabaseTablespacesUseMode>DontUse</DatabaseTablespacesUseMode>\
               <CompatibilityMode>Version8_3_27</CompatibilityMode>\
               <DefaultConstantsForm/>\
             </Properties>\
             <ChildObjects>\
               <Language>English</Language>\
               <Language>Russian</Language>\
               <Language>Romanian</Language>\
               <Constant>SystemFlag</Constant>\
             </ChildObjects>\
             </Configuration>",
            localized(
                "Synonym",
                &[
                    ("en", "Main app"),
                    ("ru", "Приложение"),
                    ("ro", "Aplicatie")
                ]
            )
        ),
    )
}

fn compilable_language_xml(uuid: &str, name: &str, code: &str) -> String {
    meta_doc(
        "2.20",
        &format!(
            "<Language uuid=\"{uuid}\">\
             <Properties>\
               <Name>{name}</Name>\
               <Synonym/>\
               <Comment/>\
               <LanguageCode>{code}</LanguageCode>\
             </Properties>\
             </Language>"
        ),
    )
}

struct ConstantSpec<'a> {
    synonym: &'a [(&'a str, &'a str)],
    tooltip: &'a [(&'a str, &'a str)],
    extended_presentation: &'a [(&'a str, &'a str)],
    explanation: &'a [(&'a str, &'a str)],
    format: &'a [(&'a str, &'a str)],
    edit_format: &'a [(&'a str, &'a str)],
    string_length: u32,
}

fn compilable_constant_xml(spec: &ConstantSpec<'_>) -> String {
    meta_doc(
        "2.20",
        &format!(
            "<Constant uuid=\"{CONST_UUID}\">\
             <InternalInfo>\
               <xr:GeneratedType name=\"ConstantManager.SystemFlag\" category=\"Manager\">\
                 <xr:TypeId>30000000-0000-4000-8000-000000000001</xr:TypeId>\
                 <xr:ValueId>30000000-0000-4000-8000-000000000002</xr:ValueId>\
               </xr:GeneratedType>\
               <xr:GeneratedType name=\"ConstantValueManager.SystemFlag\" category=\"ValueManager\">\
                 <xr:TypeId>30000000-0000-4000-8000-000000000003</xr:TypeId>\
                 <xr:ValueId>30000000-0000-4000-8000-000000000004</xr:ValueId>\
               </xr:GeneratedType>\
               <xr:GeneratedType name=\"ConstantValueKey.SystemFlag\" category=\"ValueKey\">\
                 <xr:TypeId>30000000-0000-4000-8000-000000000005</xr:TypeId>\
                 <xr:ValueId>30000000-0000-4000-8000-000000000006</xr:ValueId>\
               </xr:GeneratedType>\
             </InternalInfo>\
             <Properties>\
               <Name>SystemFlag</Name>\
               {synonym}\
               <Comment/>\
               <Type>\
                 <v8:Type>xs:string</v8:Type>\
                 <v8:StringQualifiers>\
                   <v8:Length>{len}</v8:Length>\
                   <v8:AllowedLength>Variable</v8:AllowedLength>\
                 </v8:StringQualifiers>\
               </Type>\
               <UseStandardCommands>true</UseStandardCommands>\
               <DefaultForm/>\
               {extended_presentation}\
               {explanation}\
               <PasswordMode>false</PasswordMode>\
               {format}\
               {edit_format}\
               {tooltip}\
               <MarkNegatives>false</MarkNegatives>\
               <Mask/>\
               <MultiLine>false</MultiLine>\
               <ExtendedEdit>false</ExtendedEdit>\
               <MinValue xsi:nil=\"true\"/>\
               <MaxValue xsi:nil=\"true\"/>\
               <FillChecking>DontCheck</FillChecking>\
               <ChoiceFoldersAndItems>Items</ChoiceFoldersAndItems>\
               <ChoiceParameterLinks/>\
               <ChoiceParameters/>\
               <QuickChoice>Auto</QuickChoice>\
               <ChoiceForm/>\
               <LinkByType/>\
               <ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>\
               <DataLockControlMode>Managed</DataLockControlMode>\
               <DataHistory>DontUse</DataHistory>\
               <UpdateDataHistoryImmediatelyAfterWrite>false</UpdateDataHistoryImmediatelyAfterWrite>\
               <ExecuteAfterWriteDataHistoryVersionProcessing>false</ExecuteAfterWriteDataHistoryVersionProcessing>\
             </Properties>\
             </Constant>",
            synonym = localized("Synonym", spec.synonym),
            extended_presentation = localized("ExtendedPresentation", spec.extended_presentation),
            explanation = localized("Explanation", spec.explanation),
            format = localized("Format", spec.format),
            edit_format = localized("EditFormat", spec.edit_format),
            tooltip = localized("ToolTip", spec.tooltip),
            len = spec.string_length,
        ),
    )
}

struct EmptyRowProvider;

impl RowProvider for EmptyRowProvider {
    fn old_rows(&self, _: &[String]) -> Result<BTreeMap<String, Vec<u8>>> {
        Ok(BTreeMap::new())
    }

    fn staged_rows(&self, _: &[String]) -> Result<BTreeMap<String, Vec<u8>>> {
        Ok(BTreeMap::new())
    }
}

fn compile_synthetic_config(constant: &ConstantSpec<'_>) -> (Vec<u8>, BTreeMap<String, Vec<u8>>) {
    let source = Path::new("synthetic-i1175");
    let cfg_xml = compilable_configuration_xml();
    let files = vec![
        (
            source.join("Configuration.xml"),
            Arc::new(cfg_xml.clone().into_bytes()),
        ),
        (
            source.join("Languages/English.xml"),
            Arc::new(compilable_language_xml(LANG_EN_UUID, "English", "en").into_bytes()),
        ),
        (
            source.join("Languages/Russian.xml"),
            Arc::new(compilable_language_xml(LANG_RU_UUID, "Russian", "ru").into_bytes()),
        ),
        (
            source.join("Languages/Romanian.xml"),
            Arc::new(compilable_language_xml(LANG_RO_UUID, "Romanian", "ro").into_bytes()),
        ),
        (
            source.join("Constants/SystemFlag.xml"),
            Arc::new(compilable_constant_xml(constant).into_bytes()),
        ),
    ];
    let context = DescriptorContext::with_files(source, "2.20", &files).unwrap();
    let facts = root::configuration_facts(cfg_xml.as_bytes()).unwrap();
    let root_bytes = root::root_row(&facts);
    let mut descriptors = BTreeMap::new();
    for entry in context.index.objects.values() {
        let xml = &files.iter().find(|(p, _)| p == &entry.path).unwrap().1;
        let row = compile_descriptor(&entry.kind, &entry.path, xml, &context).unwrap();
        descriptors.insert(entry.uuid.clone(), row);
    }
    (root_bytes, descriptors)
}

fn run_row_check(
    old_root: &[u8],
    old_descriptors: &BTreeMap<String, Vec<u8>>,
    staged_constant: Vec<u8>,
) -> Verdict {
    let inventory: BTreeSet<String> = old_descriptors.keys().cloned().collect();
    let mut staged_descriptors = BTreeMap::new();
    staged_descriptors.insert(CONST_UUID.to_owned(), staged_constant);
    let inputs = Inputs {
        xml_version: Some("2.20".to_owned()),
        old_descriptors: old_descriptors.clone(),
        old_root: Some(old_root.to_vec()),
        old_version: None,
        old_inventory: inventory.clone(),
        old_versions: BTreeMap::new(),
        new_versions: BTreeMap::new(),
        staged_descriptors,
        staged_root: Some(old_root.to_vec()),
        staged_version: None,
        staged_deleted: Some(b"\xef\xbb\xbf0".to_vec()),
        staged_has_versions: true,
        new_inventory: inventory,
        staged_names: BTreeSet::from([
            CONST_UUID.to_owned(),
            "root".to_owned(),
            "versions".to_owned(),
            "deleted".to_owned(),
        ]),
    };
    check(&inputs, &EmptyRowProvider)
}

#[test]
fn constant_tooltip_reordering_en_ru_ro_is_non_structural_in_tree_and_gate() {
    let trees = ScratchTrees::new("constant-tooltip-reorder");
    let old_xml = object_doc(
        "2.20",
        "Constant",
        CONST_UUID,
        "SystemFlag",
        &localized(
            "ToolTip",
            &[
                ("en", "System flag tooltip"),
                ("ru", "Подсказка системного флага"),
                ("ro", "Indiciu indicator sistem"),
            ],
        ),
        "",
    );
    let new_xml = object_doc(
        "2.20",
        "Constant",
        CONST_UUID,
        "SystemFlag",
        &localized(
            "ToolTip",
            &[
                ("ro", "Indiciu indicator sistem"),
                ("en", "System flag tooltip"),
                ("ru", "Подсказка системного флага"),
            ],
        ),
        "",
    );
    trees.put("old", "Constants/SystemFlag.xml", &old_xml);
    trees.put("new", "Constants/SystemFlag.xml", &new_xml);

    let verdict = trees.check();
    assert!(!verdict.needs_restructuring, "{:?}", verdict.reasons);
    assert!(verdict.reasons.is_empty(), "{:?}", verdict.reasons);
    assert!(
        verdict
            .notes
            .iter()
            .any(|n| n.property == "Properties/ToolTip/item/lang"),
        "expected ToolTip/item/lang note: {:?}",
        verdict.notes
    );
    assert!(
        verdict
            .notes
            .iter()
            .any(|n| n.property == "Properties/ToolTip/item/content"),
        "expected ToolTip/item/content note: {:?}",
        verdict.notes
    );
    assert_eq!(verdict.objects.len(), 1);
    assert_eq!(verdict.objects[0].class, None);

    let gate = check_gate::gate_verdict(verdict.clone(), &HashSet::new());
    assert!(!gate.restructuring_required, "{:?}", gate.blockers);
    assert!(gate.refusal.is_none());
    assert!(gate.blockers.is_empty());

    let s1_class = s1::classify(&verdict);
    assert!(s1_class.accepted(), "{:?}", s1_class.refusals);
    assert!(s1_class.operations.is_empty());
}

#[test]
fn localized_presentation_changes_across_metadata_kinds_are_non_structural() {
    let trees = ScratchTrees::new("multilang-matrix");

    let old_const = object_doc(
        "2.20",
        "Constant",
        CONST_UUID,
        "SystemFlag",
        &format!(
            "{}{}{}{}{}{}<Comment>Old note</Comment>",
            localized("Synonym", &[("en", "Flag"), ("ru", "Флаг")]),
            localized(
                "ToolTip",
                &[("en", "Hint"), ("ru", "Подсказка"), ("ro", "Indiciu")]
            ),
            localized(
                "ExtendedPresentation",
                &[("en", "Flag ext"), ("ru", "Флаг расш")]
            ),
            localized("Explanation", &[("en", "Explain"), ("ru", "Пояснение")]),
            localized(
                "Format",
                &[("en", "BF=No; BT=Yes"), ("ru", "БЛ=Нет; БИ=Да")]
            ),
            localized(
                "EditFormat",
                &[("en", "BF=No; BT=Yes"), ("ru", "БЛ=Нет; БИ=Да")]
            ),
        ),
        "",
    );
    let new_const = object_doc(
        "2.20",
        "Constant",
        CONST_UUID,
        "SystemFlag",
        &format!(
            "{}{}{}{}{}{}<Comment>Updated note</Comment>",
            localized(
                "Synonym",
                &[("ru", "Флаг (нов)"), ("en", "Flag"), ("ro", "Indicator")]
            ),
            localized(
                "ToolTip",
                &[("ro", "Indiciu"), ("ru", "Подсказка"), ("en", "Hint")]
            ),
            localized(
                "ExtendedPresentation",
                &[("ro", "Extins"), ("en", "Flag ext"), ("ru", "Флаг расш")]
            ),
            localized(
                "Explanation",
                &[
                    ("ru", "Пояснение 2"),
                    ("en", "Explain 2"),
                    ("ro", "Explicatie")
                ]
            ),
            localized(
                "Format",
                &[
                    ("ru", "БЛ=Нет; БИ=Да"),
                    ("en", "BF=No; BT=Yes"),
                    ("ro", "BF=Nu; BT=Da")
                ]
            ),
            localized(
                "EditFormat",
                &[("ro", "BF=Nu; BT=Da"), ("en", "BF=No; BT=Yes")]
            ),
        ),
        "",
    );
    trees.put("old", "Constants/SystemFlag.xml", &old_const);
    trees.put("new", "Constants/SystemFlag.xml", &new_const);

    let catalog_body = |lang_order: &[(&str, &str)], comment: &str| {
        object_doc(
            "2.20",
            "Catalog",
            CAT_UUID,
            "ItemCatalog",
            &format!(
                "{}{}{}{}{}{}<Comment>{comment}</Comment>\
                 <StandardAttributes>\
                   <xr:StandardAttribute name=\"Description\">\
                     {}{}{}{}\
                   </xr:StandardAttribute>\
                 </StandardAttributes>",
                localized("Synonym", lang_order),
                localized("ObjectPresentation", lang_order),
                localized("ExtendedObjectPresentation", lang_order),
                localized("ListPresentation", lang_order),
                localized("ExtendedListPresentation", lang_order),
                localized("Explanation", lang_order),
                localized("xr:Synonym", lang_order),
                localized("xr:ToolTip", lang_order),
                localized("xr:Format", lang_order),
                localized("xr:EditFormat", lang_order),
            ),
            &format!(
                "<Attribute uuid=\"{CAT_ATTR_UUID}\"><Properties><Name>Title</Name>\
                 {}{}{}{}<Comment>{comment}</Comment></Properties></Attribute>\
                 <TabularSection uuid=\"{CAT_TS_UUID}\"><Properties><Name>Lines</Name>\
                 {}{}<Comment>{comment}</Comment>\
                 <StandardAttributes><xr:StandardAttribute name=\"LineNumber\">\
                 {}{}</xr:StandardAttribute></StandardAttributes></Properties>\
                 <ChildObjects><Attribute uuid=\"{CAT_TS_ATTR_UUID}\"><Properties><Name>Caption</Name>\
                 {}{}{}{}</Properties></Attribute></ChildObjects></TabularSection>",
                localized("Synonym", lang_order),
                localized("ToolTip", lang_order),
                localized("Format", lang_order),
                localized("EditFormat", lang_order),
                localized("Synonym", lang_order),
                localized("ToolTip", lang_order),
                localized("xr:Synonym", lang_order),
                localized("xr:ToolTip", lang_order),
                localized("Synonym", lang_order),
                localized("ToolTip", lang_order),
                localized("Format", lang_order),
                localized("EditFormat", lang_order),
            ),
        )
    };
    let langs_a = [("en", "Item"), ("ru", "Элемент")];
    let langs_b = [
        ("ro", "Articol"),
        ("ru", "Элемент (ред)"),
        ("en", "Item (ed)"),
    ];
    trees.put(
        "old",
        "Catalogs/ItemCatalog.xml",
        &catalog_body(&langs_a, "v1"),
    );
    trees.put(
        "new",
        "Catalogs/ItemCatalog.xml",
        &catalog_body(&langs_b, "v2"),
    );

    let doc_body = |lang_order: &[(&str, &str)], comment: &str| {
        object_doc(
            "2.20",
            "Document",
            DOC_UUID,
            "LedgerDocument",
            &format!(
                "{}{}{}{}{}{}<Comment>{comment}</Comment>",
                localized("Synonym", lang_order),
                localized("ObjectPresentation", lang_order),
                localized("ExtendedObjectPresentation", lang_order),
                localized("ListPresentation", lang_order),
                localized("ExtendedListPresentation", lang_order),
                localized("Explanation", lang_order),
            ),
            &format!(
                "<Attribute uuid=\"{DOC_ATTR_UUID}\"><Properties><Name>Note</Name>\
                 {}{}{}{}</Properties></Attribute>",
                localized("Synonym", lang_order),
                localized("ToolTip", lang_order),
                localized("Format", lang_order),
                localized("EditFormat", lang_order),
            ),
        )
    };
    trees.put(
        "old",
        "Documents/LedgerDocument.xml",
        &doc_body(&langs_a, "d1"),
    );
    trees.put(
        "new",
        "Documents/LedgerDocument.xml",
        &doc_body(&langs_b, "d2"),
    );

    let reg_body = |lang_order: &[(&str, &str)]| {
        object_doc(
            "2.20",
            "InformationRegister",
            REG_UUID,
            "RatesRegister",
            &format!(
                "{}{}{}{}{}{}",
                localized("Synonym", lang_order),
                localized("RecordPresentation", lang_order),
                localized("ExtendedRecordPresentation", lang_order),
                localized("ListPresentation", lang_order),
                localized("ExtendedListPresentation", lang_order),
                localized("Explanation", lang_order),
            ),
            &format!(
                "<Dimension uuid=\"{REG_DIM_UUID}\"><Properties><Name>Key</Name>{}{}</Properties></Dimension>\
                 <Resource uuid=\"{REG_RES_UUID}\"><Properties><Name>Amount</Name>{}{}{}</Properties></Resource>",
                localized("Synonym", lang_order),
                localized("ToolTip", lang_order),
                localized("ToolTip", lang_order),
                localized("Format", lang_order),
                localized("EditFormat", lang_order),
            ),
        )
    };
    trees.put(
        "old",
        "InformationRegisters/RatesRegister.xml",
        &reg_body(&langs_a),
    );
    trees.put(
        "new",
        "InformationRegisters/RatesRegister.xml",
        &reg_body(&langs_b),
    );

    let common_attr_body = |lang_order: &[(&str, &str)], comment: &str| {
        object_doc(
            "2.20",
            "CommonAttribute",
            COMMON_ATTR_UUID,
            "TenantMarker",
            &format!(
                "{}{}{}{}<Comment>{comment}</Comment>",
                localized("Synonym", lang_order),
                localized("ToolTip", lang_order),
                localized("Format", lang_order),
                localized("EditFormat", lang_order),
            ),
            "",
        )
    };
    trees.put(
        "old",
        "CommonAttributes/TenantMarker.xml",
        &common_attr_body(&langs_a, "c1"),
    );
    trees.put(
        "new",
        "CommonAttributes/TenantMarker.xml",
        &common_attr_body(&langs_b, "c2"),
    );

    let coa_body = |lang_order: &[(&str, &str)], comment: &str| {
        object_doc(
            "2.20",
            "ChartOfAccounts",
            COA_UUID,
            "AccountPlan",
            &format!(
                "{}<StandardTabularSections>\
                   <xr:StandardTabularSection name=\"ExtDimensionTypes\">\
                     {}{}<xr:Comment>{comment}</xr:Comment><xr:FillChecking>DontCheck</xr:FillChecking>\
                     <xr:StandardAttributes>\
                       <xr:StandardAttribute name=\"LineNumber\">\
                         {}{}{}{}\
                       </xr:StandardAttribute>\
                     </xr:StandardAttributes>\
                   </xr:StandardTabularSection>\
                 </StandardTabularSections>",
                localized("Synonym", lang_order),
                localized("xr:Synonym", lang_order),
                localized("xr:ToolTip", lang_order),
                localized("xr:Synonym", lang_order),
                localized("xr:ToolTip", lang_order),
                localized("xr:Format", lang_order),
                localized("xr:EditFormat", lang_order),
            ),
            "",
        )
    };
    trees.put(
        "old",
        "ChartsOfAccounts/AccountPlan.xml",
        &coa_body(&langs_a, "s1"),
    );
    trees.put(
        "new",
        "ChartsOfAccounts/AccountPlan.xml",
        &coa_body(&langs_b, "s2"),
    );

    let cfg_body = |lang_order: &[(&str, &str)], comment: &str| {
        object_doc(
            "2.21",
            "Configuration",
            CFG_UUID,
            "MainApp",
            &format!(
                "{}{}{}{}{}{}{}{}<Comment>{comment}</Comment>",
                localized("Synonym", lang_order),
                localized("Caption", lang_order),
                localized("ShortCaption", lang_order),
                localized("BriefInformation", lang_order),
                localized("DetailedInformation", lang_order),
                localized("Copyright", lang_order),
                localized("VendorInformationAddress", lang_order),
                localized("ConfigurationInformationAddress", lang_order),
            ),
            "",
        )
    };
    trees.put("old", "Configuration.xml", &cfg_body(&langs_a, "cfg1"));
    trees.put("new", "Configuration.xml", &cfg_body(&langs_b, "cfg2"));

    let verdict = trees.check();
    assert!(!verdict.needs_restructuring, "{:?}", verdict.reasons);
    assert!(verdict.reasons.is_empty(), "{:?}", verdict.reasons);
    assert_eq!(verdict.objects.len(), 7);
    assert!(verdict.objects.iter().all(|o| o.class.is_none()));
    assert!(!verdict.notes.is_empty());

    let gate = check_gate::gate_verdict(verdict.clone(), &HashSet::new());
    assert!(!gate.restructuring_required, "{:?}", gate.blockers);
    assert!(gate.refusal.is_none());

    let s1_class = s1::classify(&verdict);
    assert!(s1_class.accepted(), "{:?}", s1_class.refusals);
}

#[test]
fn compiled_constant_rows_with_reordered_multilingual_tooltip_pass_row_check_and_gate() {
    let base = ConstantSpec {
        synonym: &[
            ("en", "System flag"),
            ("ru", "Системный флаг"),
            ("ro", "Indicator sistem"),
        ],
        tooltip: &[
            ("en", "Flag hint"),
            ("ru", "Подсказка флага"),
            ("ro", "Indiciu indicator"),
        ],
        extended_presentation: &[("en", "Extended flag"), ("ru", "Расширенный флаг")],
        explanation: &[("en", "Flag explanation"), ("ru", "Пояснение флага")],
        format: &[("en", "CL=10"), ("ru", "ЧДЦ=2")],
        edit_format: &[("en", "CL=10"), ("ru", "ЧДЦ=2")],
        string_length: 50,
    };
    let reordered = ConstantSpec {
        synonym: &[
            ("ro", "Indicator sistem"),
            ("en", "System flag"),
            ("ru", "Системный флаг"),
        ],
        tooltip: &[
            ("ro", "Indiciu indicator"),
            ("en", "Flag hint"),
            ("ru", "Подсказка флага"),
        ],
        extended_presentation: &[("ru", "Расширенный флаг"), ("en", "Extended flag")],
        explanation: &[("ru", "Пояснение флага"), ("en", "Flag explanation")],
        format: &[("ru", "ЧДЦ=2"), ("en", "CL=10")],
        edit_format: &[("ru", "ЧДЦ=2"), ("en", "CL=10")],
        string_length: 50,
    };
    let (old_root, old_descriptors) = compile_synthetic_config(&base);
    let (_, reordered_descriptors) = compile_synthetic_config(&reordered);
    let old_const_row = &old_descriptors[CONST_UUID];
    let reordered_const_row = &reordered_descriptors[CONST_UUID];
    assert_ne!(
        old_const_row, reordered_const_row,
        "reordered language items must differ in stored bytes"
    );

    let verdict = run_row_check(&old_root, &old_descriptors, reordered_const_row.clone());
    assert!(!verdict.needs_restructuring, "{:?}", verdict.reasons);
    assert!(verdict.reasons.is_empty(), "{:?}", verdict.reasons);
    assert!(
        verdict
            .notes
            .iter()
            .any(|n| n.property == "Properties/ToolTip/item/lang"),
        "{:?}",
        verdict.notes
    );
    assert!(
        verdict
            .notes
            .iter()
            .any(|n| n.property == "Properties/ToolTip/item/content"),
        "{:?}",
        verdict.notes
    );
    let gate = check_gate::gate_verdict(verdict, &HashSet::new());
    assert!(!gate.restructuring_required, "{:?}", gate.blockers);
    assert!(gate.refusal.is_none());

    // Pure reordering of Synonym language items does not require a registry rewrite.
    assert!(
        synonyms::changes_between(old_const_row, reordered_const_row)
            .unwrap()
            .is_empty()
    );

    // Editing localized text / adding a language still passes the gate and updates synonyms.
    let edited = ConstantSpec {
        synonym: &[
            ("en", "System flag updated"),
            ("ru", "Системный флаг"),
            ("ro", "Indicator sistem"),
        ],
        tooltip: &[
            ("ro", "Indiciu nou"),
            ("en", "Flag hint updated"),
            ("ru", "Подсказка флага"),
        ],
        ..reordered
    };
    let (_, edited_descriptors) = compile_synthetic_config(&edited);
    let edited_const_row = &edited_descriptors[CONST_UUID];
    let verdict = run_row_check(&old_root, &old_descriptors, edited_const_row.clone());
    assert!(!verdict.needs_restructuring, "{:?}", verdict.reasons);
    assert!(!check_gate::gate_verdict(verdict, &HashSet::new()).restructuring_required);
    let syn_changes = synonyms::changes_between(old_const_row, edited_const_row).unwrap();
    assert_eq!(syn_changes.len(), 1);
    assert_eq!(syn_changes[0].uuid, CONST_UUID);

    // Genuine structural change on the same compiled Constant row (StringQualifiers/Length)
    // alongside reordered ToolTip MUST be refused, and ONLY for Type/Length.
    let widened = ConstantSpec {
        string_length: 120,
        ..reordered
    };
    let (_, widened_descriptors) = compile_synthetic_config(&widened);
    let verdict = run_row_check(
        &old_root,
        &old_descriptors,
        widened_descriptors[CONST_UUID].clone(),
    );
    assert!(verdict.needs_restructuring);
    assert_eq!(verdict.reasons.len(), 1, "{:?}", verdict.reasons);
    assert_eq!(verdict.reasons[0].class, ReasonClass::Structure);
    assert_eq!(verdict.reasons[0].rule, RuleId::PropertyNotCovered);
    assert_eq!(
        verdict.reasons[0].property,
        "Properties/Type/StringQualifiers/Length"
    );
    let gate = check_gate::gate_verdict(verdict, &HashSet::new());
    assert!(gate.restructuring_required);
    assert!(
        gate.refusal
            .as_deref()
            .is_some_and(|text| text.starts_with("требуется штатный config apply: "))
    );
    assert_eq!(gate.blockers.len(), 1);
    assert!(
        gate.blockers[0]
            .reason
            .contains("Properties/Type/StringQualifiers/Length")
    );
}

#[test]
fn structural_and_unknown_properties_remain_refused() {
    struct NegativeCase {
        label: &'static str,
        rel: &'static str,
        old_xml: String,
        new_xml: String,
        expected_rule: RuleId,
        expected_property: &'static str,
        expected_s1_refusal: Option<RefusalCode>,
    }

    let cases = vec![
        NegativeCase {
            label: "constant-type",
            rel: "Constants/SystemFlag.xml",
            old_xml: object_doc(
                "2.20",
                "Constant",
                CONST_UUID,
                "SystemFlag",
                "<Type><v8:Type>xs:string</v8:Type></Type>",
                "",
            ),
            new_xml: object_doc(
                "2.20",
                "Constant",
                CONST_UUID,
                "SystemFlag",
                "<Type><v8:Type>xs:decimal</v8:Type></Type>",
                "",
            ),
            expected_rule: RuleId::PropertyNotCovered,
            expected_property: "Properties/Type/Type",
            expected_s1_refusal: Some(RefusalCode::KindOutsideS1),
        },
        NegativeCase {
            label: "constant-unknown-prop",
            rel: "Constants/SystemFlag.xml",
            old_xml: object_doc(
                "2.20",
                "Constant",
                CONST_UUID,
                "SystemFlag",
                "<UnknownProp>old</UnknownProp>",
                "",
            ),
            new_xml: object_doc(
                "2.20",
                "Constant",
                CONST_UUID,
                "SystemFlag",
                "<UnknownProp>new</UnknownProp>",
                "",
            ),
            expected_rule: RuleId::PropertyNotCovered,
            expected_property: "Properties/UnknownProp",
            expected_s1_refusal: Some(RefusalCode::KindOutsideS1),
        },
        NegativeCase {
            label: "constant-mask",
            rel: "Constants/SystemFlag.xml",
            old_xml: object_doc(
                "2.20",
                "Constant",
                CONST_UUID,
                "SystemFlag",
                "<Mask>999</Mask>",
                "",
            ),
            new_xml: object_doc(
                "2.20",
                "Constant",
                CONST_UUID,
                "SystemFlag",
                "<Mask>999-99</Mask>",
                "",
            ),
            expected_rule: RuleId::PropertyNotCovered,
            expected_property: "Properties/Mask",
            expected_s1_refusal: Some(RefusalCode::KindOutsideS1),
        },
        NegativeCase {
            label: "catalog-code-length",
            rel: "Catalogs/ItemCatalog.xml",
            old_xml: object_doc(
                "2.20",
                "Catalog",
                CAT_UUID,
                "ItemCatalog",
                "<CodeLength>9</CodeLength>",
                "",
            ),
            new_xml: object_doc(
                "2.20",
                "Catalog",
                CAT_UUID,
                "ItemCatalog",
                "<CodeLength>12</CodeLength>",
                "",
            ),
            expected_rule: RuleId::PropertyNotCovered,
            expected_property: "Properties/CodeLength",
            expected_s1_refusal: Some(RefusalCode::PropertyOutsideS1),
        },
        NegativeCase {
            label: "catalog-unknown-prop",
            rel: "Catalogs/ItemCatalog.xml",
            old_xml: object_doc(
                "2.20",
                "Catalog",
                CAT_UUID,
                "ItemCatalog",
                "<UnknownProp>a</UnknownProp>",
                "",
            ),
            new_xml: object_doc(
                "2.20",
                "Catalog",
                CAT_UUID,
                "ItemCatalog",
                "<UnknownProp>b</UnknownProp>",
                "",
            ),
            expected_rule: RuleId::PropertyNotCovered,
            expected_property: "Properties/UnknownProp",
            expected_s1_refusal: Some(RefusalCode::PropertyOutsideS1),
        },
        NegativeCase {
            label: "attribute-type",
            rel: "Catalogs/ItemCatalog.xml",
            old_xml: object_doc(
                "2.20",
                "Catalog",
                CAT_UUID,
                "ItemCatalog",
                "",
                &format!(
                    "<Attribute uuid=\"{CAT_ATTR_UUID}\"><Properties><Name>Title</Name>\
                     <Type><v8:Type>xs:string</v8:Type></Type></Properties></Attribute>"
                ),
            ),
            new_xml: object_doc(
                "2.20",
                "Catalog",
                CAT_UUID,
                "ItemCatalog",
                "",
                &format!(
                    "<Attribute uuid=\"{CAT_ATTR_UUID}\"><Properties><Name>Title</Name>\
                     <Type><v8:Type>xs:decimal</v8:Type></Type></Properties></Attribute>"
                ),
            ),
            expected_rule: RuleId::AttributePropertyNotCovered,
            expected_property: "ChildObjects/Attribute[Title]/Properties/Type/Type",
            expected_s1_refusal: Some(RefusalCode::AttributePropertyOutsideS1),
        },
        NegativeCase {
            label: "attribute-length-shrink",
            rel: "Catalogs/ItemCatalog.xml",
            old_xml: object_doc(
                "2.20",
                "Catalog",
                CAT_UUID,
                "ItemCatalog",
                "",
                &format!(
                    "<Attribute uuid=\"{CAT_ATTR_UUID}\"><Properties><Name>Title</Name>\
                     <Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>50</v8:Length></v8:StringQualifiers></Type>\
                     </Properties></Attribute>"
                ),
            ),
            new_xml: object_doc(
                "2.20",
                "Catalog",
                CAT_UUID,
                "ItemCatalog",
                "",
                &format!(
                    "<Attribute uuid=\"{CAT_ATTR_UUID}\"><Properties><Name>Title</Name>\
                     <Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>20</v8:Length></v8:StringQualifiers></Type>\
                     </Properties></Attribute>"
                ),
            ),
            expected_rule: RuleId::AttributePropertyNotCovered,
            expected_property: "ChildObjects/Attribute[Title]/Properties/Type/StringQualifiers/Length",
            expected_s1_refusal: Some(RefusalCode::LengthNotWidened),
        },
        NegativeCase {
            label: "attribute-indexing",
            rel: "Catalogs/ItemCatalog.xml",
            old_xml: object_doc(
                "2.20",
                "Catalog",
                CAT_UUID,
                "ItemCatalog",
                "",
                &format!(
                    "<Attribute uuid=\"{CAT_ATTR_UUID}\"><Properties><Name>Title</Name>\
                     <Indexing>DontIndex</Indexing></Properties></Attribute>"
                ),
            ),
            new_xml: object_doc(
                "2.20",
                "Catalog",
                CAT_UUID,
                "ItemCatalog",
                "",
                &format!(
                    "<Attribute uuid=\"{CAT_ATTR_UUID}\"><Properties><Name>Title</Name>\
                     <Indexing>Index</Indexing></Properties></Attribute>"
                ),
            ),
            expected_rule: RuleId::AttributePropertyNotCovered,
            expected_property: "ChildObjects/Attribute[Title]/Properties/Indexing",
            // S1 accepts Indexing switch as a restructuring operation, whereas ApplyCheckGate refuses.
            expected_s1_refusal: None,
        },
        NegativeCase {
            label: "attribute-unknown-prop",
            rel: "Catalogs/ItemCatalog.xml",
            old_xml: object_doc(
                "2.20",
                "Catalog",
                CAT_UUID,
                "ItemCatalog",
                "",
                &format!(
                    "<Attribute uuid=\"{CAT_ATTR_UUID}\"><Properties><Name>Title</Name>\
                     <UnknownProp>1</UnknownProp></Properties></Attribute>"
                ),
            ),
            new_xml: object_doc(
                "2.20",
                "Catalog",
                CAT_UUID,
                "ItemCatalog",
                "",
                &format!(
                    "<Attribute uuid=\"{CAT_ATTR_UUID}\"><Properties><Name>Title</Name>\
                     <UnknownProp>2</UnknownProp></Properties></Attribute>"
                ),
            ),
            expected_rule: RuleId::AttributePropertyNotCovered,
            expected_property: "ChildObjects/Attribute[Title]/Properties/UnknownProp",
            expected_s1_refusal: Some(RefusalCode::AttributePropertyOutsideS1),
        },
        NegativeCase {
            label: "document-posting",
            rel: "Documents/LedgerDocument.xml",
            old_xml: object_doc(
                "2.20",
                "Document",
                DOC_UUID,
                "LedgerDocument",
                "<Posting>Allow</Posting>",
                "",
            ),
            new_xml: object_doc(
                "2.20",
                "Document",
                DOC_UUID,
                "LedgerDocument",
                "<Posting>Deny</Posting>",
                "",
            ),
            expected_rule: RuleId::PropertyNotCovered,
            expected_property: "Properties/Posting",
            expected_s1_refusal: Some(RefusalCode::PropertyOutsideS1),
        },
        NegativeCase {
            label: "common-attribute-data-separation",
            rel: "CommonAttributes/TenantMarker.xml",
            old_xml: object_doc(
                "2.20",
                "CommonAttribute",
                COMMON_ATTR_UUID,
                "TenantMarker",
                "<DataSeparation>DontUse</DataSeparation>",
                "",
            ),
            new_xml: object_doc(
                "2.20",
                "CommonAttribute",
                COMMON_ATTR_UUID,
                "TenantMarker",
                "<DataSeparation>Separate</DataSeparation>",
                "",
            ),
            expected_rule: RuleId::PropertyNotCovered,
            expected_property: "Properties/DataSeparation",
            expected_s1_refusal: Some(RefusalCode::KindOutsideS1),
        },
        NegativeCase {
            label: "standard-tabular-section-unknown-prop",
            rel: "ChartsOfAccounts/AccountPlan.xml",
            old_xml: object_doc(
                "2.20",
                "ChartOfAccounts",
                COA_UUID,
                "AccountPlan",
                "<StandardTabularSections><xr:StandardTabularSection name=\"ExtDimensionTypes\">\
                 <xr:UnknownProp>1</xr:UnknownProp></xr:StandardTabularSection></StandardTabularSections>",
                "",
            ),
            new_xml: object_doc(
                "2.20",
                "ChartOfAccounts",
                COA_UUID,
                "AccountPlan",
                "<StandardTabularSections><xr:StandardTabularSection name=\"ExtDimensionTypes\">\
                 <xr:UnknownProp>2</xr:UnknownProp></xr:StandardTabularSection></StandardTabularSections>",
                "",
            ),
            expected_rule: RuleId::TabularSectionPropertyNotCovered,
            expected_property: "Properties/StandardTabularSections/StandardTabularSection[ExtDimensionTypes]/UnknownProp",
            expected_s1_refusal: Some(RefusalCode::KindOutsideS1),
        },
        NegativeCase {
            label: "standard-tabular-section-attr-data-history",
            rel: "ChartsOfAccounts/AccountPlan.xml",
            old_xml: object_doc(
                "2.20",
                "ChartOfAccounts",
                COA_UUID,
                "AccountPlan",
                "<StandardTabularSections><xr:StandardTabularSection name=\"ExtDimensionTypes\">\
                 <xr:StandardAttributes><xr:StandardAttribute name=\"LineNumber\">\
                 <xr:DataHistory>DontUse</xr:DataHistory></xr:StandardAttribute></xr:StandardAttributes>\
                 </xr:StandardTabularSection></StandardTabularSections>",
                "",
            ),
            new_xml: object_doc(
                "2.20",
                "ChartOfAccounts",
                COA_UUID,
                "AccountPlan",
                "<StandardTabularSections><xr:StandardTabularSection name=\"ExtDimensionTypes\">\
                 <xr:StandardAttributes><xr:StandardAttribute name=\"LineNumber\">\
                 <xr:DataHistory>Use</xr:DataHistory></xr:StandardAttribute></xr:StandardAttributes>\
                 </xr:StandardTabularSection></StandardTabularSections>",
                "",
            ),
            expected_rule: RuleId::TabularSectionStandardAttributeNotCovered,
            expected_property: "Properties/StandardTabularSections/StandardTabularSection[ExtDimensionTypes]/StandardAttributes/StandardAttribute[LineNumber]/DataHistory",
            expected_s1_refusal: Some(RefusalCode::KindOutsideS1),
        },
    ];

    for case in cases {
        let trees = ScratchTrees::new(case.label);
        trees.put("old", case.rel, &case.old_xml);
        trees.put("new", case.rel, &case.new_xml);

        let verdict = trees.check();
        assert!(verdict.needs_restructuring, "{}", case.label);
        assert_eq!(
            verdict.reasons.len(),
            1,
            "{}: {:?}",
            case.label,
            verdict.reasons
        );
        assert_eq!(
            verdict.reasons[0].class,
            ReasonClass::Structure,
            "{}",
            case.label
        );
        assert_eq!(
            verdict.reasons[0].rule, case.expected_rule,
            "{}",
            case.label
        );
        assert_eq!(
            verdict.reasons[0].property, case.expected_property,
            "{}",
            case.label
        );

        let gate = check_gate::gate_verdict(verdict.clone(), &HashSet::new());
        assert!(gate.restructuring_required, "{}", case.label);
        assert!(gate.refusal.is_some(), "{}", case.label);
        assert_eq!(gate.blockers.len(), 1, "{}", case.label);

        let s1_class = s1::classify(&verdict);
        if let Some(code) = case.expected_s1_refusal {
            assert!(!s1_class.accepted(), "{}", case.label);
            assert_eq!(s1_class.refusals[0].code, code, "{}", case.label);
        } else {
            assert!(
                s1_class.accepted(),
                "{}: {:?}",
                case.label,
                s1_class.refusals
            );
            assert_eq!(s1_class.operations.len(), 1, "{}", case.label);
        }
    }
}

#[test]
fn mixed_presentation_and_structural_changes_isolate_only_real_refusal_reasons() {
    let trees = ScratchTrees::new("mixed-changes");
    let old_const = object_doc(
        "2.20",
        "Constant",
        CONST_UUID,
        "SystemFlag",
        &format!(
            "{}{}<Type><v8:Type>xs:string</v8:Type></Type>",
            localized("ToolTip", &[("en", "A"), ("ru", "Б"), ("ro", "C")]),
            localized("Format", &[("en", "CL=10"), ("ru", "ЧДЦ=2")]),
        ),
        "",
    );
    let new_const = object_doc(
        "2.20",
        "Constant",
        CONST_UUID,
        "SystemFlag",
        &format!(
            "{}{}<Type><v8:Type>xs:boolean</v8:Type></Type>",
            localized("ToolTip", &[("ro", "C"), ("en", "A"), ("ru", "Б")]),
            localized("Format", &[("ru", "ЧДЦ=2"), ("en", "CL=10")]),
        ),
        "",
    );
    trees.put("old", "Constants/SystemFlag.xml", &old_const);
    trees.put("new", "Constants/SystemFlag.xml", &new_const);

    let verdict = trees.check();
    assert!(verdict.needs_restructuring);
    assert_eq!(verdict.reasons.len(), 1, "{:?}", verdict.reasons);
    assert_eq!(verdict.reasons[0].property, "Properties/Type/Type");
    assert_eq!(verdict.reasons[0].rule, RuleId::PropertyNotCovered);
    // All 10 localized diffs (6 for ToolTip, 4 for Format) are notes, not reasons.
    assert_eq!(verdict.notes.len(), 10, "{:?}", verdict.notes);
    assert!(
        verdict
            .reasons
            .iter()
            .all(|r| !r.property.contains("ToolTip") && !r.property.contains("Format"))
    );

    let gate = check_gate::gate_verdict(verdict, &HashSet::new());
    assert!(gate.restructuring_required);
    assert_eq!(gate.blockers.len(), 1);
    assert!(gate.blockers[0].reason.contains("Properties/Type/Type"));
}

#[test]
fn gate_verdict_refuses_all_non_safe_reason_classes() {
    for class in [
        ReasonClass::Structure,
        ReasonClass::Data,
        ReasonClass::Unknown,
    ] {
        let mut verdict = Verdict::new("rows");
        verdict.push_reason(Reason::step(
            class,
            RuleId::PropertyNotCovered,
            "Constant.SystemFlag",
            CONST_UUID,
            "Properties/Type",
            "xs:string -> xs:decimal (a property no rule covers)",
        ));
        let gate = check_gate::gate_verdict(verdict, &HashSet::new());
        assert!(gate.restructuring_required, "{class:?}");
        assert!(gate.refusal.is_some(), "{class:?}");
        assert_eq!(gate.blockers.len(), 1, "{class:?}");
        assert!(
            gate.blockers[0]
                .reason
                .starts_with(&format!("[{}] ", class.label())),
            "{}",
            gate.blockers[0].reason
        );
    }
}
