//! Clean-room end-to-end tests for issue #1350:
//! `BasicDbObject`, `BasicFeature`, `BasicTabularSection`, `BasicCommand` owned
//! commands, `BasicForm` / `BasicTemplate` descriptors, `Catalog`, and
//! `Document` across `8.3.27` (`2.20`) and `8.5.1` (`2.21`).
//!
//! All identifiers, UUIDs, and payloads in this file are purely synthetic.

use ibcmd_format_schema::basic_db_object::{
    F_CHARACTERISTICS, F_DATA_HISTORY, F_INPUT_BY_STRING, F_STANDARD_ATTRIBUTES,
    F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE,
};
use ibcmd_format_schema::basic_feature::{
    F_FILL_VALUE, F_INDEXING, F_LINK_BY_TYPE, F_USE as F_ATTR_USE,
};
use ibcmd_format_schema::basic_form::{
    F_FORM_TYPE, F_INCLUDE_HELP_IN_CONTENTS, F_USE_IN_INTERFACE_COMPATIBILITY_MODE, F_USE_PURPOSES,
};
use ibcmd_format_schema::basic_tabular_section::{F_LINE_NUMBER_LENGTH, F_USE as F_TS_USE};
use ibcmd_format_schema::basic_template::F_TEMPLATE_TYPE;
use ibcmd_format_schema::common_command::{
    F_COMMAND_PARAMETER_TYPE, F_GROUP, F_MODIFIES_DATA, F_PARAMETER_USE_MODE, F_REPRESENTATION,
};
use ibcmd_format_schema::md_object::{F_COMMENT, F_EXTENDED_OBJECT, F_NAME, F_OBJECT_BELONGING};
use ibcmd_format_schema::{ObjectKind, ProfileId, ResolvedSchema, catalog, document};
use ibcmd_ir::brace_codec::{
    decode_catalog_names, decode_catalog_row, decode_document_names, decode_document_row,
    decode_form_descriptor_row, decode_template_descriptor_row, encode_catalog_row,
    encode_document_row, encode_form_descriptor_row, encode_template_descriptor_row,
};
use ibcmd_ir::ir::{
    CharacteristicIr, ChoiceParameterIr, ChoiceParameterLinkIr, DbWriteCompat, InvalidWireValue,
    IrObject, IrValue, LinkByTypeIr, MapResolver, TypedValueIr,
};
use ibcmd_ir::md_header::{MdObjectHeader, ObjectBelonging, PropertyState};
use ibcmd_ir::xml_codec::{decode_metadata_xml_with_resolver, encode_metadata_xml_with_resolver};
use ibcmd_restructure::brace::{Brace, parse_row, serialize_row};

fn xml_header(version: &str) -> String {
    let pal = if matches!(version, "2.21" | "2.22") {
        "xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\" "
    } else {
        ""
    };
    format!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" xmlns:app=\"http://v8.1c.ru/8.2/managed-application/core\" xmlns:cfg=\"http://v8.1c.ru/8.1/data/enterprise/current-config\" xmlns:cmi=\"http://v8.1c.ru/8.2/managed-application/cmi\" xmlns:ent=\"http://v8.1c.ru/8.1/data/enterprise\" xmlns:lf=\"http://v8.1c.ru/8.2/managed-application/logform\" {pal}xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" xmlns:web=\"http://v8.1c.ru/8.1/data/ui/colors/web\" xmlns:win=\"http://v8.1c.ru/8.1/data/ui/colors/windows\" xmlns:xen=\"http://v8.1c.ru/8.3/xcf/enums\" xmlns:xpr=\"http://v8.1c.ru/8.3/xcf/predef\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"{version}\">\r\n"
    )
}

fn make_catalog_xml(version: &str) -> String {
    let hdr = xml_header(version);
    format!(
        "{hdr}\
\t<Catalog uuid=\"10000000-0000-4000-8000-000000000001\">\r\n\
\t\t<InternalInfo>\r\n\
\t\t\t<xr:GeneratedType name=\"CatalogObject.DemoItems\" category=\"Object\">\r\n\
\t\t\t\t<xr:TypeId>10000000-0000-4000-8000-000000000011</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>10000000-0000-4000-8000-000000000012</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"CatalogRef.DemoItems\" category=\"Ref\">\r\n\
\t\t\t\t<xr:TypeId>10000000-0000-4000-8000-000000000013</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>10000000-0000-4000-8000-000000000014</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"CatalogSelection.DemoItems\" category=\"Selection\">\r\n\
\t\t\t\t<xr:TypeId>10000000-0000-4000-8000-000000000015</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>10000000-0000-4000-8000-000000000016</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"CatalogList.DemoItems\" category=\"List\">\r\n\
\t\t\t\t<xr:TypeId>10000000-0000-4000-8000-000000000017</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>10000000-0000-4000-8000-000000000018</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"CatalogManager.DemoItems\" category=\"Manager\">\r\n\
\t\t\t\t<xr:TypeId>10000000-0000-4000-8000-000000000019</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>10000000-0000-4000-8000-00000000001a</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t</InternalInfo>\r\n\
\t\t<Properties>\r\n\
\t\t\t<Name>DemoItems</Name>\r\n\
\t\t\t<Synonym>\r\n\
\t\t\t\t<v8:item>\r\n\
\t\t\t\t\t<v8:lang>en</v8:lang>\r\n\
\t\t\t\t\t<v8:content>Demo items</v8:content>\r\n\
\t\t\t\t</v8:item>\r\n\
\t\t\t</Synonym>\r\n\
\t\t\t<Comment>Clean-room pilot catalog</Comment>\r\n\
\t\t\t<Hierarchical>true</Hierarchical>\r\n\
\t\t\t<HierarchyType>HierarchyFoldersAndItems</HierarchyType>\r\n\
\t\t\t<LimitLevelCount>false</LimitLevelCount>\r\n\
\t\t\t<LevelCount>2</LevelCount>\r\n\
\t\t\t<FoldersOnTop>true</FoldersOnTop>\r\n\
\t\t\t<UseStandardCommands>true</UseStandardCommands>\r\n\
\t\t\t<Owners>\r\n\
\t\t\t\t<xr:Item xsi:type=\"xr:MDObjectRef\">Catalog.DemoGroups</xr:Item>\r\n\
\t\t\t</Owners>\r\n\
\t\t\t<SubordinationUse>ToItems</SubordinationUse>\r\n\
\t\t\t<CodeLength>9</CodeLength>\r\n\
\t\t\t<DescriptionLength>50</DescriptionLength>\r\n\
\t\t\t<CodeType>String</CodeType>\r\n\
\t\t\t<CodeAllowedLength>Variable</CodeAllowedLength>\r\n\
\t\t\t<CodeSeries>WholeCatalog</CodeSeries>\r\n\
\t\t\t<CheckUnique>true</CheckUnique>\r\n\
\t\t\t<Autonumbering>true</Autonumbering>\r\n\
\t\t\t<DefaultPresentation>AsDescription</DefaultPresentation>\r\n\
\t\t\t<StandardAttributes>\r\n\
\t\t\t\t<xr:StandardAttribute name=\"PredefinedDataName\">\r\n\
\t\t\t\t\t<xr:LinkByType/>\r\n\
\t\t\t\t\t<xr:FillChecking>DontCheck</xr:FillChecking>\r\n\
\t\t\t\t\t<xr:MultiLine>false</xr:MultiLine>\r\n\
\t\t\t\t\t<xr:FillFromFillingValue>false</xr:FillFromFillingValue>\r\n\
\t\t\t\t\t<xr:CreateOnInput>Auto</xr:CreateOnInput>\r\n\
\t\t\t\t\t<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>\r\n\
\t\t\t\t\t<xr:MaxValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:ToolTip/>\r\n\
\t\t\t\t\t<xr:ExtendedEdit>false</xr:ExtendedEdit>\r\n\
\t\t\t\t\t<xr:Format/>\r\n\
\t\t\t\t\t<xr:ChoiceForm/>\r\n\
\t\t\t\t\t<xr:QuickChoice>Auto</xr:QuickChoice>\r\n\
\t\t\t\t\t<xr:ChoiceHistoryOnInput>Auto</xr:ChoiceHistoryOnInput>\r\n\
\t\t\t\t\t<xr:EditFormat/>\r\n\
\t\t\t\t\t<xr:PasswordMode>false</xr:PasswordMode>\r\n\
\t\t\t\t\t<xr:DataHistory>Use</xr:DataHistory>\r\n\
\t\t\t\t\t<xr:MarkNegatives>false</xr:MarkNegatives>\r\n\
\t\t\t\t\t<xr:MinValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Synonym/>\r\n\
\t\t\t\t\t<xr:Comment/>\r\n\
\t\t\t\t\t<xr:FullTextSearch>Use</xr:FullTextSearch>\r\n\
\t\t\t\t\t<xr:ChoiceParameterLinks/>\r\n\
\t\t\t\t\t<xr:FillValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Mask/>\r\n\
\t\t\t\t\t<xr:ChoiceParameters/>\r\n\
\t\t\t\t</xr:StandardAttribute>\r\n\
\t\t\t\t<xr:StandardAttribute name=\"Predefined\">\r\n\
\t\t\t\t\t<xr:LinkByType/>\r\n\
\t\t\t\t\t<xr:FillChecking>DontCheck</xr:FillChecking>\r\n\
\t\t\t\t\t<xr:MultiLine>false</xr:MultiLine>\r\n\
\t\t\t\t\t<xr:FillFromFillingValue>false</xr:FillFromFillingValue>\r\n\
\t\t\t\t\t<xr:CreateOnInput>Auto</xr:CreateOnInput>\r\n\
\t\t\t\t\t<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>\r\n\
\t\t\t\t\t<xr:MaxValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:ToolTip/>\r\n\
\t\t\t\t\t<xr:ExtendedEdit>false</xr:ExtendedEdit>\r\n\
\t\t\t\t\t<xr:Format/>\r\n\
\t\t\t\t\t<xr:ChoiceForm/>\r\n\
\t\t\t\t\t<xr:QuickChoice>Auto</xr:QuickChoice>\r\n\
\t\t\t\t\t<xr:ChoiceHistoryOnInput>Auto</xr:ChoiceHistoryOnInput>\r\n\
\t\t\t\t\t<xr:EditFormat/>\r\n\
\t\t\t\t\t<xr:PasswordMode>false</xr:PasswordMode>\r\n\
\t\t\t\t\t<xr:DataHistory>Use</xr:DataHistory>\r\n\
\t\t\t\t\t<xr:MarkNegatives>false</xr:MarkNegatives>\r\n\
\t\t\t\t\t<xr:MinValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Synonym/>\r\n\
\t\t\t\t\t<xr:Comment/>\r\n\
\t\t\t\t\t<xr:FullTextSearch>Use</xr:FullTextSearch>\r\n\
\t\t\t\t\t<xr:ChoiceParameterLinks/>\r\n\
\t\t\t\t\t<xr:FillValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Mask/>\r\n\
\t\t\t\t\t<xr:ChoiceParameters/>\r\n\
\t\t\t\t</xr:StandardAttribute>\r\n\
\t\t\t\t<xr:StandardAttribute name=\"Ref\">\r\n\
\t\t\t\t\t<xr:LinkByType/>\r\n\
\t\t\t\t\t<xr:FillChecking>DontCheck</xr:FillChecking>\r\n\
\t\t\t\t\t<xr:MultiLine>false</xr:MultiLine>\r\n\
\t\t\t\t\t<xr:FillFromFillingValue>false</xr:FillFromFillingValue>\r\n\
\t\t\t\t\t<xr:CreateOnInput>Auto</xr:CreateOnInput>\r\n\
\t\t\t\t\t<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>\r\n\
\t\t\t\t\t<xr:MaxValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:ToolTip/>\r\n\
\t\t\t\t\t<xr:ExtendedEdit>false</xr:ExtendedEdit>\r\n\
\t\t\t\t\t<xr:Format/>\r\n\
\t\t\t\t\t<xr:ChoiceForm/>\r\n\
\t\t\t\t\t<xr:QuickChoice>Auto</xr:QuickChoice>\r\n\
\t\t\t\t\t<xr:ChoiceHistoryOnInput>Auto</xr:ChoiceHistoryOnInput>\r\n\
\t\t\t\t\t<xr:EditFormat/>\r\n\
\t\t\t\t\t<xr:PasswordMode>false</xr:PasswordMode>\r\n\
\t\t\t\t\t<xr:DataHistory>Use</xr:DataHistory>\r\n\
\t\t\t\t\t<xr:MarkNegatives>false</xr:MarkNegatives>\r\n\
\t\t\t\t\t<xr:MinValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Synonym/>\r\n\
\t\t\t\t\t<xr:Comment/>\r\n\
\t\t\t\t\t<xr:FullTextSearch>Use</xr:FullTextSearch>\r\n\
\t\t\t\t\t<xr:ChoiceParameterLinks/>\r\n\
\t\t\t\t\t<xr:FillValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Mask/>\r\n\
\t\t\t\t\t<xr:ChoiceParameters/>\r\n\
\t\t\t\t</xr:StandardAttribute>\r\n\
\t\t\t\t<xr:StandardAttribute name=\"DeletionMark\">\r\n\
\t\t\t\t\t<xr:LinkByType/>\r\n\
\t\t\t\t\t<xr:FillChecking>DontCheck</xr:FillChecking>\r\n\
\t\t\t\t\t<xr:MultiLine>false</xr:MultiLine>\r\n\
\t\t\t\t\t<xr:FillFromFillingValue>false</xr:FillFromFillingValue>\r\n\
\t\t\t\t\t<xr:CreateOnInput>Auto</xr:CreateOnInput>\r\n\
\t\t\t\t\t<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>\r\n\
\t\t\t\t\t<xr:MaxValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:ToolTip/>\r\n\
\t\t\t\t\t<xr:ExtendedEdit>false</xr:ExtendedEdit>\r\n\
\t\t\t\t\t<xr:Format/>\r\n\
\t\t\t\t\t<xr:ChoiceForm/>\r\n\
\t\t\t\t\t<xr:QuickChoice>Auto</xr:QuickChoice>\r\n\
\t\t\t\t\t<xr:ChoiceHistoryOnInput>Auto</xr:ChoiceHistoryOnInput>\r\n\
\t\t\t\t\t<xr:EditFormat/>\r\n\
\t\t\t\t\t<xr:PasswordMode>false</xr:PasswordMode>\r\n\
\t\t\t\t\t<xr:DataHistory>Use</xr:DataHistory>\r\n\
\t\t\t\t\t<xr:MarkNegatives>false</xr:MarkNegatives>\r\n\
\t\t\t\t\t<xr:MinValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Synonym/>\r\n\
\t\t\t\t\t<xr:Comment/>\r\n\
\t\t\t\t\t<xr:FullTextSearch>Use</xr:FullTextSearch>\r\n\
\t\t\t\t\t<xr:ChoiceParameterLinks/>\r\n\
\t\t\t\t\t<xr:FillValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Mask/>\r\n\
\t\t\t\t\t<xr:ChoiceParameters/>\r\n\
\t\t\t\t</xr:StandardAttribute>\r\n\
\t\t\t\t<xr:StandardAttribute name=\"IsFolder\">\r\n\
\t\t\t\t\t<xr:LinkByType/>\r\n\
\t\t\t\t\t<xr:FillChecking>DontCheck</xr:FillChecking>\r\n\
\t\t\t\t\t<xr:MultiLine>false</xr:MultiLine>\r\n\
\t\t\t\t\t<xr:FillFromFillingValue>false</xr:FillFromFillingValue>\r\n\
\t\t\t\t\t<xr:CreateOnInput>Auto</xr:CreateOnInput>\r\n\
\t\t\t\t\t<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>\r\n\
\t\t\t\t\t<xr:MaxValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:ToolTip/>\r\n\
\t\t\t\t\t<xr:ExtendedEdit>false</xr:ExtendedEdit>\r\n\
\t\t\t\t\t<xr:Format/>\r\n\
\t\t\t\t\t<xr:ChoiceForm/>\r\n\
\t\t\t\t\t<xr:QuickChoice>Auto</xr:QuickChoice>\r\n\
\t\t\t\t\t<xr:ChoiceHistoryOnInput>Auto</xr:ChoiceHistoryOnInput>\r\n\
\t\t\t\t\t<xr:EditFormat/>\r\n\
\t\t\t\t\t<xr:PasswordMode>false</xr:PasswordMode>\r\n\
\t\t\t\t\t<xr:DataHistory>Use</xr:DataHistory>\r\n\
\t\t\t\t\t<xr:MarkNegatives>false</xr:MarkNegatives>\r\n\
\t\t\t\t\t<xr:MinValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Synonym/>\r\n\
\t\t\t\t\t<xr:Comment/>\r\n\
\t\t\t\t\t<xr:FullTextSearch>Use</xr:FullTextSearch>\r\n\
\t\t\t\t\t<xr:ChoiceParameterLinks/>\r\n\
\t\t\t\t\t<xr:FillValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Mask/>\r\n\
\t\t\t\t\t<xr:ChoiceParameters/>\r\n\
\t\t\t\t</xr:StandardAttribute>\r\n\
\t\t\t\t<xr:StandardAttribute name=\"Owner\">\r\n\
\t\t\t\t\t<xr:LinkByType/>\r\n\
\t\t\t\t\t<xr:FillChecking>ShowError</xr:FillChecking>\r\n\
\t\t\t\t\t<xr:MultiLine>false</xr:MultiLine>\r\n\
\t\t\t\t\t<xr:FillFromFillingValue>true</xr:FillFromFillingValue>\r\n\
\t\t\t\t\t<xr:CreateOnInput>Auto</xr:CreateOnInput>\r\n\
\t\t\t\t\t<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>\r\n\
\t\t\t\t\t<xr:MaxValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:ToolTip/>\r\n\
\t\t\t\t\t<xr:ExtendedEdit>false</xr:ExtendedEdit>\r\n\
\t\t\t\t\t<xr:Format/>\r\n\
\t\t\t\t\t<xr:ChoiceForm/>\r\n\
\t\t\t\t\t<xr:QuickChoice>Auto</xr:QuickChoice>\r\n\
\t\t\t\t\t<xr:ChoiceHistoryOnInput>Auto</xr:ChoiceHistoryOnInput>\r\n\
\t\t\t\t\t<xr:EditFormat/>\r\n\
\t\t\t\t\t<xr:PasswordMode>false</xr:PasswordMode>\r\n\
\t\t\t\t\t<xr:DataHistory>Use</xr:DataHistory>\r\n\
\t\t\t\t\t<xr:MarkNegatives>false</xr:MarkNegatives>\r\n\
\t\t\t\t\t<xr:MinValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Synonym/>\r\n\
\t\t\t\t\t<xr:Comment/>\r\n\
\t\t\t\t\t<xr:FullTextSearch>Use</xr:FullTextSearch>\r\n\
\t\t\t\t\t<xr:ChoiceParameterLinks/>\r\n\
\t\t\t\t\t<xr:FillValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Mask/>\r\n\
\t\t\t\t\t<xr:ChoiceParameters/>\r\n\
\t\t\t\t</xr:StandardAttribute>\r\n\
\t\t\t\t<xr:StandardAttribute name=\"Parent\">\r\n\
\t\t\t\t\t<xr:LinkByType/>\r\n\
\t\t\t\t\t<xr:FillChecking>DontCheck</xr:FillChecking>\r\n\
\t\t\t\t\t<xr:MultiLine>false</xr:MultiLine>\r\n\
\t\t\t\t\t<xr:FillFromFillingValue>true</xr:FillFromFillingValue>\r\n\
\t\t\t\t\t<xr:CreateOnInput>Auto</xr:CreateOnInput>\r\n\
\t\t\t\t\t<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>\r\n\
\t\t\t\t\t<xr:MaxValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:ToolTip/>\r\n\
\t\t\t\t\t<xr:ExtendedEdit>false</xr:ExtendedEdit>\r\n\
\t\t\t\t\t<xr:Format/>\r\n\
\t\t\t\t\t<xr:ChoiceForm/>\r\n\
\t\t\t\t\t<xr:QuickChoice>Auto</xr:QuickChoice>\r\n\
\t\t\t\t\t<xr:ChoiceHistoryOnInput>Auto</xr:ChoiceHistoryOnInput>\r\n\
\t\t\t\t\t<xr:EditFormat/>\r\n\
\t\t\t\t\t<xr:PasswordMode>false</xr:PasswordMode>\r\n\
\t\t\t\t\t<xr:DataHistory>Use</xr:DataHistory>\r\n\
\t\t\t\t\t<xr:MarkNegatives>false</xr:MarkNegatives>\r\n\
\t\t\t\t\t<xr:MinValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Synonym/>\r\n\
\t\t\t\t\t<xr:Comment/>\r\n\
\t\t\t\t\t<xr:FullTextSearch>Use</xr:FullTextSearch>\r\n\
\t\t\t\t\t<xr:ChoiceParameterLinks/>\r\n\
\t\t\t\t\t<xr:FillValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Mask/>\r\n\
\t\t\t\t\t<xr:ChoiceParameters/>\r\n\
\t\t\t\t</xr:StandardAttribute>\r\n\
\t\t\t\t<xr:StandardAttribute name=\"Description\">\r\n\
\t\t\t\t\t<xr:LinkByType/>\r\n\
\t\t\t\t\t<xr:FillChecking>ShowError</xr:FillChecking>\r\n\
\t\t\t\t\t<xr:MultiLine>false</xr:MultiLine>\r\n\
\t\t\t\t\t<xr:FillFromFillingValue>false</xr:FillFromFillingValue>\r\n\
\t\t\t\t\t<xr:CreateOnInput>Auto</xr:CreateOnInput>\r\n\
\t\t\t\t\t<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>\r\n\
\t\t\t\t\t<xr:MaxValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:ToolTip/>\r\n\
\t\t\t\t\t<xr:ExtendedEdit>false</xr:ExtendedEdit>\r\n\
\t\t\t\t\t<xr:Format/>\r\n\
\t\t\t\t\t<xr:ChoiceForm/>\r\n\
\t\t\t\t\t<xr:QuickChoice>Auto</xr:QuickChoice>\r\n\
\t\t\t\t\t<xr:ChoiceHistoryOnInput>Auto</xr:ChoiceHistoryOnInput>\r\n\
\t\t\t\t\t<xr:EditFormat/>\r\n\
\t\t\t\t\t<xr:PasswordMode>false</xr:PasswordMode>\r\n\
\t\t\t\t\t<xr:DataHistory>Use</xr:DataHistory>\r\n\
\t\t\t\t\t<xr:MarkNegatives>false</xr:MarkNegatives>\r\n\
\t\t\t\t\t<xr:MinValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Synonym/>\r\n\
\t\t\t\t\t<xr:Comment/>\r\n\
\t\t\t\t\t<xr:FullTextSearch>Use</xr:FullTextSearch>\r\n\
\t\t\t\t\t<xr:ChoiceParameterLinks/>\r\n\
\t\t\t\t\t<xr:FillValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Mask/>\r\n\
\t\t\t\t\t<xr:ChoiceParameters/>\r\n\
\t\t\t\t</xr:StandardAttribute>\r\n\
\t\t\t\t<xr:StandardAttribute name=\"Code\">\r\n\
\t\t\t\t\t<xr:LinkByType/>\r\n\
\t\t\t\t\t<xr:FillChecking>DontCheck</xr:FillChecking>\r\n\
\t\t\t\t\t<xr:MultiLine>false</xr:MultiLine>\r\n\
\t\t\t\t\t<xr:FillFromFillingValue>false</xr:FillFromFillingValue>\r\n\
\t\t\t\t\t<xr:CreateOnInput>Auto</xr:CreateOnInput>\r\n\
\t\t\t\t\t<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>\r\n\
\t\t\t\t\t<xr:MaxValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:ToolTip/>\r\n\
\t\t\t\t\t<xr:ExtendedEdit>false</xr:ExtendedEdit>\r\n\
\t\t\t\t\t<xr:Format/>\r\n\
\t\t\t\t\t<xr:ChoiceForm/>\r\n\
\t\t\t\t\t<xr:QuickChoice>Auto</xr:QuickChoice>\r\n\
\t\t\t\t\t<xr:ChoiceHistoryOnInput>Auto</xr:ChoiceHistoryOnInput>\r\n\
\t\t\t\t\t<xr:EditFormat/>\r\n\
\t\t\t\t\t<xr:PasswordMode>false</xr:PasswordMode>\r\n\
\t\t\t\t\t<xr:DataHistory>Use</xr:DataHistory>\r\n\
\t\t\t\t\t<xr:MarkNegatives>false</xr:MarkNegatives>\r\n\
\t\t\t\t\t<xr:MinValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Synonym/>\r\n\
\t\t\t\t\t<xr:Comment/>\r\n\
\t\t\t\t\t<xr:FullTextSearch>Use</xr:FullTextSearch>\r\n\
\t\t\t\t\t<xr:ChoiceParameterLinks/>\r\n\
\t\t\t\t\t<xr:FillValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Mask/>\r\n\
\t\t\t\t\t<xr:ChoiceParameters/>\r\n\
\t\t\t\t</xr:StandardAttribute>\r\n\
\t\t\t</StandardAttributes>\r\n\
\t\t\t<Characteristics/>\r\n\
\t\t\t<PredefinedDataUpdate>Auto</PredefinedDataUpdate>\r\n\
\t\t\t<EditType>InDialog</EditType>\r\n\
\t\t\t<QuickChoice>false</QuickChoice>\r\n\
\t\t\t<ChoiceMode>BothWays</ChoiceMode>\r\n\
\t\t\t<InputByString>\r\n\
\t\t\t\t<xr:Field>Catalog.DemoItems.StandardAttribute.Description</xr:Field>\r\n\
\t\t\t\t<xr:Field>Catalog.DemoItems.StandardAttribute.Code</xr:Field>\r\n\
\t\t\t</InputByString>\r\n\
\t\t\t<SearchStringModeOnInputByString>Begin</SearchStringModeOnInputByString>\r\n\
\t\t\t<FullTextSearchOnInputByString>DontUse</FullTextSearchOnInputByString>\r\n\
\t\t\t<ChoiceDataGetModeOnInputByString>Directly</ChoiceDataGetModeOnInputByString>\r\n\
\t\t\t<DefaultObjectForm>Catalog.DemoItems.Form.ItemForm</DefaultObjectForm>\r\n\
\t\t\t<DefaultFolderForm/>\r\n\
\t\t\t<DefaultListForm/>\r\n\
\t\t\t<DefaultChoiceForm/>\r\n\
\t\t\t<DefaultFolderChoiceForm/>\r\n\
\t\t\t<AuxiliaryObjectForm/>\r\n\
\t\t\t<AuxiliaryFolderForm/>\r\n\
\t\t\t<AuxiliaryListForm/>\r\n\
\t\t\t<AuxiliaryChoiceForm/>\r\n\
\t\t\t<AuxiliaryFolderChoiceForm/>\r\n\
\t\t\t<IncludeHelpInContents>false</IncludeHelpInContents>\r\n\
\t\t\t<BasedOn/>\r\n\
\t\t\t<DataLockFields/>\r\n\
\t\t\t<DataLockControlMode>Managed</DataLockControlMode>\r\n\
\t\t\t<FullTextSearch>Use</FullTextSearch>\r\n\
\t\t\t<ObjectPresentation/>\r\n\
\t\t\t<ExtendedObjectPresentation/>\r\n\
\t\t\t<ListPresentation/>\r\n\
\t\t\t<ExtendedListPresentation/>\r\n\
\t\t\t<Explanation/>\r\n\
\t\t\t<CreateOnInput>Use</CreateOnInput>\r\n\
\t\t\t<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>\r\n\
\t\t\t<DataHistory>Use</DataHistory>\r\n\
\t\t\t<UpdateDataHistoryImmediatelyAfterWrite>false</UpdateDataHistoryImmediatelyAfterWrite>\r\n\
\t\t\t<ExecuteAfterWriteDataHistoryVersionProcessing>false</ExecuteAfterWriteDataHistoryVersionProcessing>\r\n\
\t\t</Properties>\r\n\
\t\t<ChildObjects>\r\n\
\t\t\t<Attribute uuid=\"10000000-0000-4000-8000-000000000101\">\r\n\
\t\t\t\t<Properties>\r\n\
\t\t\t\t\t<Name>SkuCode</Name>\r\n\
\t\t\t\t\t<Synonym/>\r\n\
\t\t\t\t\t<Comment/>\r\n\
\t\t\t\t\t<Type>\r\n\
\t\t\t\t\t\t<v8:Type>xs:string</v8:Type>\r\n\
\t\t\t\t\t\t<v8:StringQualifiers>\r\n\
\t\t\t\t\t\t\t<v8:Length>20</v8:Length>\r\n\
\t\t\t\t\t\t\t<v8:AllowedLength>Variable</v8:AllowedLength>\r\n\
\t\t\t\t\t\t</v8:StringQualifiers>\r\n\
\t\t\t\t\t</Type>\r\n\
\t\t\t\t\t<PasswordMode>false</PasswordMode>\r\n\
\t\t\t\t\t<Format/>\r\n\
\t\t\t\t\t<EditFormat/>\r\n\
\t\t\t\t\t<ToolTip/>\r\n\
\t\t\t\t\t<MarkNegatives>false</MarkNegatives>\r\n\
\t\t\t\t\t<Mask/>\r\n\
\t\t\t\t\t<MultiLine>false</MultiLine>\r\n\
\t\t\t\t\t<ExtendedEdit>false</ExtendedEdit>\r\n\
\t\t\t\t\t<MinValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<MaxValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<FillFromFillingValue>false</FillFromFillingValue>\r\n\
\t\t\t\t\t<FillValue xsi:type=\"xs:string\">SKU-000</FillValue>\r\n\
\t\t\t\t\t<FillChecking>ShowError</FillChecking>\r\n\
\t\t\t\t\t<ChoiceFoldersAndItems>Items</ChoiceFoldersAndItems>\r\n\
\t\t\t\t\t<ChoiceParameterLinks/>\r\n\
\t\t\t\t\t<ChoiceParameters/>\r\n\
\t\t\t\t\t<QuickChoice>Auto</QuickChoice>\r\n\
\t\t\t\t\t<CreateOnInput>Auto</CreateOnInput>\r\n\
\t\t\t\t\t<ChoiceForm/>\r\n\
\t\t\t\t\t<LinkByType/>\r\n\
\t\t\t\t\t<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>\r\n\
\t\t\t\t\t<Use>ForItem</Use>\r\n\
\t\t\t\t\t<Indexing>Index</Indexing>\r\n\
\t\t\t\t\t<FullTextSearch>Use</FullTextSearch>\r\n\
\t\t\t\t\t<DataHistory>Use</DataHistory>\r\n\
\t\t\t\t</Properties>\r\n\
\t\t\t</Attribute>\r\n\
\t\t\t<TabularSection uuid=\"10000000-0000-4000-8000-000000000201\">\r\n\
\t\t\t\t<InternalInfo>\r\n\
\t\t\t\t\t<xr:GeneratedType name=\"CatalogTabularSection.DemoItems.Barcodes\" category=\"TabularSection\">\r\n\
\t\t\t\t\t\t<xr:TypeId>10000000-0000-4000-8000-000000000211</xr:TypeId>\r\n\
\t\t\t\t\t\t<xr:ValueId>10000000-0000-4000-8000-000000000212</xr:ValueId>\r\n\
\t\t\t\t\t</xr:GeneratedType>\r\n\
\t\t\t\t\t<xr:GeneratedType name=\"CatalogTabularSectionRow.DemoItems.Barcodes\" category=\"TabularSectionRow\">\r\n\
\t\t\t\t\t\t<xr:TypeId>10000000-0000-4000-8000-000000000213</xr:TypeId>\r\n\
\t\t\t\t\t\t<xr:ValueId>10000000-0000-4000-8000-000000000214</xr:ValueId>\r\n\
\t\t\t\t\t</xr:GeneratedType>\r\n\
\t\t\t\t</InternalInfo>\r\n\
\t\t\t\t<Properties>\r\n\
\t\t\t\t\t<Name>Barcodes</Name>\r\n\
\t\t\t\t\t<Synonym/>\r\n\
\t\t\t\t\t<Comment/>\r\n\
\t\t\t\t\t<ToolTip/>\r\n\
\t\t\t\t\t<FillChecking>DontCheck</FillChecking>\r\n\
\t\t\t\t\t<StandardAttributes>\r\n\
\t\t\t\t\t\t<xr:StandardAttribute name=\"LineNumber\">\r\n\
\t\t\t\t\t\t\t<xr:LinkByType/>\r\n\
\t\t\t\t\t\t\t<xr:FillChecking>DontCheck</xr:FillChecking>\r\n\
\t\t\t\t\t\t\t<xr:MultiLine>false</xr:MultiLine>\r\n\
\t\t\t\t\t\t\t<xr:FillFromFillingValue>false</xr:FillFromFillingValue>\r\n\
\t\t\t\t\t\t\t<xr:CreateOnInput>Auto</xr:CreateOnInput>\r\n\
\t\t\t\t\t\t\t<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>\r\n\
\t\t\t\t\t\t\t<xr:MaxValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t\t\t<xr:ToolTip/>\r\n\
\t\t\t\t\t\t\t<xr:ExtendedEdit>false</xr:ExtendedEdit>\r\n\
\t\t\t\t\t\t\t<xr:Format/>\r\n\
\t\t\t\t\t\t\t<xr:ChoiceForm/>\r\n\
\t\t\t\t\t\t\t<xr:QuickChoice>Auto</xr:QuickChoice>\r\n\
\t\t\t\t\t\t\t<xr:ChoiceHistoryOnInput>Auto</xr:ChoiceHistoryOnInput>\r\n\
\t\t\t\t\t\t\t<xr:EditFormat/>\r\n\
\t\t\t\t\t\t\t<xr:PasswordMode>false</xr:PasswordMode>\r\n\
\t\t\t\t\t\t\t<xr:DataHistory>Use</xr:DataHistory>\r\n\
\t\t\t\t\t\t\t<xr:MarkNegatives>false</xr:MarkNegatives>\r\n\
\t\t\t\t\t\t\t<xr:MinValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t\t\t<xr:Synonym/>\r\n\
\t\t\t\t\t\t\t<xr:Comment/>\r\n\
\t\t\t\t\t\t\t<xr:FullTextSearch>Use</xr:FullTextSearch>\r\n\
\t\t\t\t\t\t\t<xr:ChoiceParameterLinks/>\r\n\
\t\t\t\t\t\t\t<xr:FillValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t\t\t<xr:Mask/>\r\n\
\t\t\t\t\t\t\t<xr:ChoiceParameters/>\r\n\
\t\t\t\t\t\t</xr:StandardAttribute>\r\n\
\t\t\t\t\t</StandardAttributes>\r\n\
\t\t\t\t\t<Use>ForItem</Use>\r\n\
\t\t\t\t\t<LineNumberLength>9</LineNumberLength>\r\n\
\t\t\t\t</Properties>\r\n\
\t\t\t\t<ChildObjects>\r\n\
\t\t\t\t\t<Attribute uuid=\"10000000-0000-4000-8000-000000000221\">\r\n\
\t\t\t\t\t\t<Properties>\r\n\
\t\t\t\t\t\t\t<Name>Code</Name>\r\n\
\t\t\t\t\t\t\t<Synonym/>\r\n\
\t\t\t\t\t\t\t<Comment/>\r\n\
\t\t\t\t\t\t\t<Type>\r\n\
\t\t\t\t\t\t\t\t<v8:Type>xs:string</v8:Type>\r\n\
\t\t\t\t\t\t\t\t<v8:StringQualifiers>\r\n\
\t\t\t\t\t\t\t\t\t<v8:Length>32</v8:Length>\r\n\
\t\t\t\t\t\t\t\t\t<v8:AllowedLength>Variable</v8:AllowedLength>\r\n\
\t\t\t\t\t\t\t\t</v8:StringQualifiers>\r\n\
\t\t\t\t\t\t\t</Type>\r\n\
\t\t\t\t\t\t\t<PasswordMode>false</PasswordMode>\r\n\
\t\t\t\t\t\t\t<Format/>\r\n\
\t\t\t\t\t\t\t<EditFormat/>\r\n\
\t\t\t\t\t\t\t<ToolTip/>\r\n\
\t\t\t\t\t\t\t<MarkNegatives>false</MarkNegatives>\r\n\
\t\t\t\t\t\t\t<Mask/>\r\n\
\t\t\t\t\t\t\t<MultiLine>false</MultiLine>\r\n\
\t\t\t\t\t\t\t<ExtendedEdit>false</ExtendedEdit>\r\n\
\t\t\t\t\t\t\t<MinValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t\t\t<MaxValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t\t\t<FillChecking>DontCheck</FillChecking>\r\n\
\t\t\t\t\t\t\t<ChoiceFoldersAndItems>Items</ChoiceFoldersAndItems>\r\n\
\t\t\t\t\t\t\t<ChoiceParameterLinks/>\r\n\
\t\t\t\t\t\t\t<ChoiceParameters/>\r\n\
\t\t\t\t\t\t\t<QuickChoice>Auto</QuickChoice>\r\n\
\t\t\t\t\t\t\t<CreateOnInput>Auto</CreateOnInput>\r\n\
\t\t\t\t\t\t\t<ChoiceForm/>\r\n\
\t\t\t\t\t\t\t<LinkByType/>\r\n\
\t\t\t\t\t\t\t<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>\r\n\
\t\t\t\t\t\t\t<Indexing>DontIndex</Indexing>\r\n\
\t\t\t\t\t\t\t<FullTextSearch>Use</FullTextSearch>\r\n\
\t\t\t\t\t\t\t<DataHistory>Use</DataHistory>\r\n\
\t\t\t\t\t\t</Properties>\r\n\
\t\t\t\t\t</Attribute>\r\n\
\t\t\t\t</ChildObjects>\r\n\
\t\t\t</TabularSection>\r\n\
\t\t\t<Form>ItemForm</Form>\r\n\
\t\t\t<Template>PrintSheet</Template>\r\n\
\t\t\t<Command uuid=\"10000000-0000-4000-8000-000000000301\">\r\n\
\t\t\t\t<Properties>\r\n\
\t\t\t\t\t<Name>PrintLabel</Name>\r\n\
\t\t\t\t\t<Synonym/>\r\n\
\t\t\t\t\t<Comment/>\r\n\
\t\t\t\t\t<Group>FormCommandBarImportant</Group>\r\n\
\t\t\t\t\t<CommandParameterType>\r\n\
\t\t\t\t\t\t<v8:Type>cfg:CatalogRef.DemoItems</v8:Type>\r\n\
\t\t\t\t\t</CommandParameterType>\r\n\
\t\t\t\t\t<ParameterUseMode>Multiple</ParameterUseMode>\r\n\
\t\t\t\t\t<ModifiesData>false</ModifiesData>\r\n\
\t\t\t\t\t<Representation>Auto</Representation>\r\n\
\t\t\t\t\t<ToolTip/>\r\n\
\t\t\t\t\t<Picture/>\r\n\
\t\t\t\t\t<Shortcut/>\r\n\
\t\t\t\t\t<OnMainServerUnavalableBehavior>Auto</OnMainServerUnavalableBehavior>\r\n\
\t\t\t\t</Properties>\r\n\
\t\t\t</Command>\r\n\
\t\t</ChildObjects>\r\n\
\t</Catalog>\r\n\
</MetaDataObject>"
    )
}

fn make_document_xml(version: &str) -> String {
    let hdr = xml_header(version);
    format!(
        "{hdr}\
\t<Document uuid=\"20000000-0000-4000-8000-000000000001\">\r\n\
\t\t<InternalInfo>\r\n\
\t\t\t<xr:GeneratedType name=\"DocumentObject.DemoOrders\" category=\"Object\">\r\n\
\t\t\t\t<xr:TypeId>20000000-0000-4000-8000-000000000011</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>20000000-0000-4000-8000-000000000012</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"DocumentRef.DemoOrders\" category=\"Ref\">\r\n\
\t\t\t\t<xr:TypeId>20000000-0000-4000-8000-000000000013</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>20000000-0000-4000-8000-000000000014</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"DocumentSelection.DemoOrders\" category=\"Selection\">\r\n\
\t\t\t\t<xr:TypeId>20000000-0000-4000-8000-000000000015</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>20000000-0000-4000-8000-000000000016</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"DocumentList.DemoOrders\" category=\"List\">\r\n\
\t\t\t\t<xr:TypeId>20000000-0000-4000-8000-000000000017</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>20000000-0000-4000-8000-000000000018</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t\t<xr:GeneratedType name=\"DocumentManager.DemoOrders\" category=\"Manager\">\r\n\
\t\t\t\t<xr:TypeId>20000000-0000-4000-8000-000000000019</xr:TypeId>\r\n\
\t\t\t\t<xr:ValueId>20000000-0000-4000-8000-00000000001a</xr:ValueId>\r\n\
\t\t\t</xr:GeneratedType>\r\n\
\t\t</InternalInfo>\r\n\
\t\t<Properties>\r\n\
\t\t\t<Name>DemoOrders</Name>\r\n\
\t\t\t<Synonym>\r\n\
\t\t\t\t<v8:item>\r\n\
\t\t\t\t\t<v8:lang>en</v8:lang>\r\n\
\t\t\t\t\t<v8:content>Demo orders</v8:content>\r\n\
\t\t\t\t</v8:item>\r\n\
\t\t\t</Synonym>\r\n\
\t\t\t<Comment>Clean-room pilot document</Comment>\r\n\
\t\t\t<UseStandardCommands>true</UseStandardCommands>\r\n\
\t\t\t<Numerator/>\r\n\
\t\t\t<NumberType>String</NumberType>\r\n\
\t\t\t<NumberLength>11</NumberLength>\r\n\
\t\t\t<NumberAllowedLength>Variable</NumberAllowedLength>\r\n\
\t\t\t<NumberPeriodicity>Year</NumberPeriodicity>\r\n\
\t\t\t<CheckUnique>true</CheckUnique>\r\n\
\t\t\t<Autonumbering>true</Autonumbering>\r\n\
\t\t\t<StandardAttributes>\r\n\
\t\t\t\t<xr:StandardAttribute name=\"Posted\">\r\n\
\t\t\t\t\t<xr:LinkByType/>\r\n\
\t\t\t\t\t<xr:FillChecking>DontCheck</xr:FillChecking>\r\n\
\t\t\t\t\t<xr:MultiLine>false</xr:MultiLine>\r\n\
\t\t\t\t\t<xr:FillFromFillingValue>false</xr:FillFromFillingValue>\r\n\
\t\t\t\t\t<xr:CreateOnInput>Auto</xr:CreateOnInput>\r\n\
\t\t\t\t\t<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>\r\n\
\t\t\t\t\t<xr:MaxValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:ToolTip/>\r\n\
\t\t\t\t\t<xr:ExtendedEdit>false</xr:ExtendedEdit>\r\n\
\t\t\t\t\t<xr:Format/>\r\n\
\t\t\t\t\t<xr:ChoiceForm/>\r\n\
\t\t\t\t\t<xr:QuickChoice>Auto</xr:QuickChoice>\r\n\
\t\t\t\t\t<xr:ChoiceHistoryOnInput>Auto</xr:ChoiceHistoryOnInput>\r\n\
\t\t\t\t\t<xr:EditFormat/>\r\n\
\t\t\t\t\t<xr:PasswordMode>false</xr:PasswordMode>\r\n\
\t\t\t\t\t<xr:DataHistory>Use</xr:DataHistory>\r\n\
\t\t\t\t\t<xr:MarkNegatives>false</xr:MarkNegatives>\r\n\
\t\t\t\t\t<xr:MinValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Synonym/>\r\n\
\t\t\t\t\t<xr:Comment/>\r\n\
\t\t\t\t\t<xr:FullTextSearch>Use</xr:FullTextSearch>\r\n\
\t\t\t\t\t<xr:ChoiceParameterLinks/>\r\n\
\t\t\t\t\t<xr:FillValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Mask/>\r\n\
\t\t\t\t\t<xr:ChoiceParameters/>\r\n\
\t\t\t\t</xr:StandardAttribute>\r\n\
\t\t\t\t<xr:StandardAttribute name=\"Ref\">\r\n\
\t\t\t\t\t<xr:LinkByType/>\r\n\
\t\t\t\t\t<xr:FillChecking>DontCheck</xr:FillChecking>\r\n\
\t\t\t\t\t<xr:MultiLine>false</xr:MultiLine>\r\n\
\t\t\t\t\t<xr:FillFromFillingValue>false</xr:FillFromFillingValue>\r\n\
\t\t\t\t\t<xr:CreateOnInput>Auto</xr:CreateOnInput>\r\n\
\t\t\t\t\t<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>\r\n\
\t\t\t\t\t<xr:MaxValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:ToolTip/>\r\n\
\t\t\t\t\t<xr:ExtendedEdit>false</xr:ExtendedEdit>\r\n\
\t\t\t\t\t<xr:Format/>\r\n\
\t\t\t\t\t<xr:ChoiceForm/>\r\n\
\t\t\t\t\t<xr:QuickChoice>Auto</xr:QuickChoice>\r\n\
\t\t\t\t\t<xr:ChoiceHistoryOnInput>Auto</xr:ChoiceHistoryOnInput>\r\n\
\t\t\t\t\t<xr:EditFormat/>\r\n\
\t\t\t\t\t<xr:PasswordMode>false</xr:PasswordMode>\r\n\
\t\t\t\t\t<xr:DataHistory>Use</xr:DataHistory>\r\n\
\t\t\t\t\t<xr:MarkNegatives>false</xr:MarkNegatives>\r\n\
\t\t\t\t\t<xr:MinValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Synonym/>\r\n\
\t\t\t\t\t<xr:Comment/>\r\n\
\t\t\t\t\t<xr:FullTextSearch>Use</xr:FullTextSearch>\r\n\
\t\t\t\t\t<xr:ChoiceParameterLinks/>\r\n\
\t\t\t\t\t<xr:FillValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Mask/>\r\n\
\t\t\t\t\t<xr:ChoiceParameters/>\r\n\
\t\t\t\t</xr:StandardAttribute>\r\n\
\t\t\t\t<xr:StandardAttribute name=\"DeletionMark\">\r\n\
\t\t\t\t\t<xr:LinkByType/>\r\n\
\t\t\t\t\t<xr:FillChecking>DontCheck</xr:FillChecking>\r\n\
\t\t\t\t\t<xr:MultiLine>false</xr:MultiLine>\r\n\
\t\t\t\t\t<xr:FillFromFillingValue>false</xr:FillFromFillingValue>\r\n\
\t\t\t\t\t<xr:CreateOnInput>Auto</xr:CreateOnInput>\r\n\
\t\t\t\t\t<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>\r\n\
\t\t\t\t\t<xr:MaxValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:ToolTip/>\r\n\
\t\t\t\t\t<xr:ExtendedEdit>false</xr:ExtendedEdit>\r\n\
\t\t\t\t\t<xr:Format/>\r\n\
\t\t\t\t\t<xr:ChoiceForm/>\r\n\
\t\t\t\t\t<xr:QuickChoice>Auto</xr:QuickChoice>\r\n\
\t\t\t\t\t<xr:ChoiceHistoryOnInput>Auto</xr:ChoiceHistoryOnInput>\r\n\
\t\t\t\t\t<xr:EditFormat/>\r\n\
\t\t\t\t\t<xr:PasswordMode>false</xr:PasswordMode>\r\n\
\t\t\t\t\t<xr:DataHistory>Use</xr:DataHistory>\r\n\
\t\t\t\t\t<xr:MarkNegatives>false</xr:MarkNegatives>\r\n\
\t\t\t\t\t<xr:MinValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Synonym/>\r\n\
\t\t\t\t\t<xr:Comment/>\r\n\
\t\t\t\t\t<xr:FullTextSearch>Use</xr:FullTextSearch>\r\n\
\t\t\t\t\t<xr:ChoiceParameterLinks/>\r\n\
\t\t\t\t\t<xr:FillValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Mask/>\r\n\
\t\t\t\t\t<xr:ChoiceParameters/>\r\n\
\t\t\t\t</xr:StandardAttribute>\r\n\
\t\t\t\t<xr:StandardAttribute name=\"Date\">\r\n\
\t\t\t\t\t<xr:LinkByType/>\r\n\
\t\t\t\t\t<xr:FillChecking>ShowError</xr:FillChecking>\r\n\
\t\t\t\t\t<xr:MultiLine>false</xr:MultiLine>\r\n\
\t\t\t\t\t<xr:FillFromFillingValue>false</xr:FillFromFillingValue>\r\n\
\t\t\t\t\t<xr:CreateOnInput>Auto</xr:CreateOnInput>\r\n\
\t\t\t\t\t<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>\r\n\
\t\t\t\t\t<xr:MaxValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:ToolTip/>\r\n\
\t\t\t\t\t<xr:ExtendedEdit>false</xr:ExtendedEdit>\r\n\
\t\t\t\t\t<xr:Format/>\r\n\
\t\t\t\t\t<xr:ChoiceForm/>\r\n\
\t\t\t\t\t<xr:QuickChoice>Auto</xr:QuickChoice>\r\n\
\t\t\t\t\t<xr:ChoiceHistoryOnInput>Auto</xr:ChoiceHistoryOnInput>\r\n\
\t\t\t\t\t<xr:EditFormat/>\r\n\
\t\t\t\t\t<xr:PasswordMode>false</xr:PasswordMode>\r\n\
\t\t\t\t\t<xr:DataHistory>Use</xr:DataHistory>\r\n\
\t\t\t\t\t<xr:MarkNegatives>false</xr:MarkNegatives>\r\n\
\t\t\t\t\t<xr:MinValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Synonym/>\r\n\
\t\t\t\t\t<xr:Comment/>\r\n\
\t\t\t\t\t<xr:FullTextSearch>Use</xr:FullTextSearch>\r\n\
\t\t\t\t\t<xr:ChoiceParameterLinks/>\r\n\
\t\t\t\t\t<xr:FillValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Mask/>\r\n\
\t\t\t\t\t<xr:ChoiceParameters/>\r\n\
\t\t\t\t</xr:StandardAttribute>\r\n\
\t\t\t\t<xr:StandardAttribute name=\"Number\">\r\n\
\t\t\t\t\t<xr:LinkByType/>\r\n\
\t\t\t\t\t<xr:FillChecking>DontCheck</xr:FillChecking>\r\n\
\t\t\t\t\t<xr:MultiLine>false</xr:MultiLine>\r\n\
\t\t\t\t\t<xr:FillFromFillingValue>false</xr:FillFromFillingValue>\r\n\
\t\t\t\t\t<xr:CreateOnInput>Auto</xr:CreateOnInput>\r\n\
\t\t\t\t\t<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>\r\n\
\t\t\t\t\t<xr:MaxValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:ToolTip/>\r\n\
\t\t\t\t\t<xr:ExtendedEdit>false</xr:ExtendedEdit>\r\n\
\t\t\t\t\t<xr:Format/>\r\n\
\t\t\t\t\t<xr:ChoiceForm/>\r\n\
\t\t\t\t\t<xr:QuickChoice>Auto</xr:QuickChoice>\r\n\
\t\t\t\t\t<xr:ChoiceHistoryOnInput>Auto</xr:ChoiceHistoryOnInput>\r\n\
\t\t\t\t\t<xr:EditFormat/>\r\n\
\t\t\t\t\t<xr:PasswordMode>false</xr:PasswordMode>\r\n\
\t\t\t\t\t<xr:DataHistory>Use</xr:DataHistory>\r\n\
\t\t\t\t\t<xr:MarkNegatives>false</xr:MarkNegatives>\r\n\
\t\t\t\t\t<xr:MinValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Synonym/>\r\n\
\t\t\t\t\t<xr:Comment/>\r\n\
\t\t\t\t\t<xr:FullTextSearch>Use</xr:FullTextSearch>\r\n\
\t\t\t\t\t<xr:ChoiceParameterLinks/>\r\n\
\t\t\t\t\t<xr:FillValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<xr:Mask/>\r\n\
\t\t\t\t\t<xr:ChoiceParameters/>\r\n\
\t\t\t\t</xr:StandardAttribute>\r\n\
\t\t\t</StandardAttributes>\r\n\
\t\t\t<Characteristics/>\r\n\
\t\t\t<BasedOn/>\r\n\
\t\t\t<InputByString>\r\n\
\t\t\t\t<xr:Field>Document.DemoOrders.StandardAttribute.Number</xr:Field>\r\n\
\t\t\t</InputByString>\r\n\
\t\t\t<CreateOnInput>DontUse</CreateOnInput>\r\n\
\t\t\t<SearchStringModeOnInputByString>Begin</SearchStringModeOnInputByString>\r\n\
\t\t\t<FullTextSearchOnInputByString>DontUse</FullTextSearchOnInputByString>\r\n\
\t\t\t<ChoiceDataGetModeOnInputByString>Directly</ChoiceDataGetModeOnInputByString>\r\n\
\t\t\t<DefaultObjectForm>Document.DemoOrders.Form.DocumentForm</DefaultObjectForm>\r\n\
\t\t\t<DefaultListForm/>\r\n\
\t\t\t<DefaultChoiceForm/>\r\n\
\t\t\t<AuxiliaryObjectForm/>\r\n\
\t\t\t<AuxiliaryListForm/>\r\n\
\t\t\t<AuxiliaryChoiceForm/>\r\n\
\t\t\t<Posting>Allow</Posting>\r\n\
\t\t\t<RealTimePosting>Allow</RealTimePosting>\r\n\
\t\t\t<RegisterRecordsDeletion>AutoDeleteOnUnpost</RegisterRecordsDeletion>\r\n\
\t\t\t<RegisterRecordsWritingOnPost>WriteSelected</RegisterRecordsWritingOnPost>\r\n\
\t\t\t<SequenceFilling>AutoFill</SequenceFilling>\r\n\
\t\t\t<RegisterRecords>\r\n\
\t\t\t\t<xr:Item xsi:type=\"xr:MDObjectRef\">AccumulationRegister.DemoStock</xr:Item>\r\n\
\t\t\t</RegisterRecords>\r\n\
\t\t\t<PostInPrivilegedMode>true</PostInPrivilegedMode>\r\n\
\t\t\t<UnpostInPrivilegedMode>true</UnpostInPrivilegedMode>\r\n\
\t\t\t<IncludeHelpInContents>false</IncludeHelpInContents>\r\n\
\t\t\t<DataLockFields/>\r\n\
\t\t\t<DataLockControlMode>Managed</DataLockControlMode>\r\n\
\t\t\t<FullTextSearch>Use</FullTextSearch>\r\n\
\t\t\t<ObjectPresentation/>\r\n\
\t\t\t<ExtendedObjectPresentation/>\r\n\
\t\t\t<ListPresentation/>\r\n\
\t\t\t<ExtendedListPresentation/>\r\n\
\t\t\t<Explanation/>\r\n\
\t\t\t<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>\r\n\
\t\t\t<DataHistory>Use</DataHistory>\r\n\
\t\t\t<UpdateDataHistoryImmediatelyAfterWrite>false</UpdateDataHistoryImmediatelyAfterWrite>\r\n\
\t\t\t<ExecuteAfterWriteDataHistoryVersionProcessing>false</ExecuteAfterWriteDataHistoryVersionProcessing>\r\n\
\t\t</Properties>\r\n\
\t\t<ChildObjects>\r\n\
\t\t\t<Attribute uuid=\"20000000-0000-4000-8000-000000000101\">\r\n\
\t\t\t\t<Properties>\r\n\
\t\t\t\t\t<Name>TotalAmount</Name>\r\n\
\t\t\t\t\t<Synonym/>\r\n\
\t\t\t\t\t<Comment/>\r\n\
\t\t\t\t\t<Type>\r\n\
\t\t\t\t\t\t<v8:Type>xs:decimal</v8:Type>\r\n\
\t\t\t\t\t\t<v8:NumberQualifiers>\r\n\
\t\t\t\t\t\t\t<v8:Digits>15</v8:Digits>\r\n\
\t\t\t\t\t\t\t<v8:FractionDigits>2</v8:FractionDigits>\r\n\
\t\t\t\t\t\t\t<v8:AllowedSign>Nonnegative</v8:AllowedSign>\r\n\
\t\t\t\t\t\t</v8:NumberQualifiers>\r\n\
\t\t\t\t\t</Type>\r\n\
\t\t\t\t\t<PasswordMode>false</PasswordMode>\r\n\
\t\t\t\t\t<Format/>\r\n\
\t\t\t\t\t<EditFormat/>\r\n\
\t\t\t\t\t<ToolTip/>\r\n\
\t\t\t\t\t<MarkNegatives>false</MarkNegatives>\r\n\
\t\t\t\t\t<Mask/>\r\n\
\t\t\t\t\t<MultiLine>false</MultiLine>\r\n\
\t\t\t\t\t<ExtendedEdit>false</ExtendedEdit>\r\n\
\t\t\t\t\t<MinValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<MaxValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<FillFromFillingValue>false</FillFromFillingValue>\r\n\
\t\t\t\t\t<FillValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<FillChecking>DontCheck</FillChecking>\r\n\
\t\t\t\t\t<ChoiceFoldersAndItems>Items</ChoiceFoldersAndItems>\r\n\
\t\t\t\t\t<ChoiceParameterLinks/>\r\n\
\t\t\t\t\t<ChoiceParameters/>\r\n\
\t\t\t\t\t<QuickChoice>Auto</QuickChoice>\r\n\
\t\t\t\t\t<CreateOnInput>Auto</CreateOnInput>\r\n\
\t\t\t\t\t<ChoiceForm/>\r\n\
\t\t\t\t\t<LinkByType/>\r\n\
\t\t\t\t\t<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>\r\n\
\t\t\t\t\t<Indexing>DontIndex</Indexing>\r\n\
\t\t\t\t\t<FullTextSearch>Use</FullTextSearch>\r\n\
\t\t\t\t\t<DataHistory>Use</DataHistory>\r\n\
\t\t\t\t</Properties>\r\n\
\t\t\t</Attribute>\r\n\
\t\t\t<Form>DocumentForm</Form>\r\n\
\t\t\t<TabularSection uuid=\"20000000-0000-4000-8000-000000000201\">\r\n\
\t\t\t\t<InternalInfo>\r\n\
\t\t\t\t\t<xr:GeneratedType name=\"DocumentTabularSection.DemoOrders.Lines\" category=\"TabularSection\">\r\n\
\t\t\t\t\t\t<xr:TypeId>20000000-0000-4000-8000-000000000211</xr:TypeId>\r\n\
\t\t\t\t\t\t<xr:ValueId>20000000-0000-4000-8000-000000000212</xr:ValueId>\r\n\
\t\t\t\t\t</xr:GeneratedType>\r\n\
\t\t\t\t\t<xr:GeneratedType name=\"DocumentTabularSectionRow.DemoOrders.Lines\" category=\"TabularSectionRow\">\r\n\
\t\t\t\t\t\t<xr:TypeId>20000000-0000-4000-8000-000000000213</xr:TypeId>\r\n\
\t\t\t\t\t\t<xr:ValueId>20000000-0000-4000-8000-000000000214</xr:ValueId>\r\n\
\t\t\t\t\t</xr:GeneratedType>\r\n\
\t\t\t\t</InternalInfo>\r\n\
\t\t\t\t<Properties>\r\n\
\t\t\t\t\t<Name>Lines</Name>\r\n\
\t\t\t\t\t<Synonym/>\r\n\
\t\t\t\t\t<Comment/>\r\n\
\t\t\t\t\t<ToolTip/>\r\n\
\t\t\t\t\t<FillChecking>DontCheck</FillChecking>\r\n\
\t\t\t\t\t<StandardAttributes>\r\n\
\t\t\t\t\t\t<xr:StandardAttribute name=\"LineNumber\">\r\n\
\t\t\t\t\t\t\t<xr:LinkByType/>\r\n\
\t\t\t\t\t\t\t<xr:FillChecking>DontCheck</xr:FillChecking>\r\n\
\t\t\t\t\t\t\t<xr:MultiLine>false</xr:MultiLine>\r\n\
\t\t\t\t\t\t\t<xr:FillFromFillingValue>false</xr:FillFromFillingValue>\r\n\
\t\t\t\t\t\t\t<xr:CreateOnInput>Auto</xr:CreateOnInput>\r\n\
\t\t\t\t\t\t\t<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>\r\n\
\t\t\t\t\t\t\t<xr:MaxValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t\t\t<xr:ToolTip/>\r\n\
\t\t\t\t\t\t\t<xr:ExtendedEdit>false</xr:ExtendedEdit>\r\n\
\t\t\t\t\t\t\t<xr:Format/>\r\n\
\t\t\t\t\t\t\t<xr:ChoiceForm/>\r\n\
\t\t\t\t\t\t\t<xr:QuickChoice>Auto</xr:QuickChoice>\r\n\
\t\t\t\t\t\t\t<xr:ChoiceHistoryOnInput>Auto</xr:ChoiceHistoryOnInput>\r\n\
\t\t\t\t\t\t\t<xr:EditFormat/>\r\n\
\t\t\t\t\t\t\t<xr:PasswordMode>false</xr:PasswordMode>\r\n\
\t\t\t\t\t\t\t<xr:DataHistory>Use</xr:DataHistory>\r\n\
\t\t\t\t\t\t\t<xr:MarkNegatives>false</xr:MarkNegatives>\r\n\
\t\t\t\t\t\t\t<xr:MinValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t\t\t<xr:Synonym/>\r\n\
\t\t\t\t\t\t\t<xr:Comment/>\r\n\
\t\t\t\t\t\t\t<xr:FullTextSearch>Use</xr:FullTextSearch>\r\n\
\t\t\t\t\t\t\t<xr:ChoiceParameterLinks/>\r\n\
\t\t\t\t\t\t\t<xr:FillValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t\t\t<xr:Mask/>\r\n\
\t\t\t\t\t\t\t<xr:ChoiceParameters/>\r\n\
\t\t\t\t\t\t</xr:StandardAttribute>\r\n\
\t\t\t\t\t</StandardAttributes>\r\n\
\t\t\t\t\t<LineNumberLength>5</LineNumberLength>\r\n\
\t\t\t\t</Properties>\r\n\
\t\t\t\t<ChildObjects>\r\n\
\t\t\t\t\t<Attribute uuid=\"20000000-0000-4000-8000-000000000221\">\r\n\
\t\t\t\t\t\t<Properties>\r\n\
\t\t\t\t\t\t\t<Name>Quantity</Name>\r\n\
\t\t\t\t\t\t\t<Synonym/>\r\n\
\t\t\t\t\t\t\t<Comment/>\r\n\
\t\t\t\t\t\t\t<Type>\r\n\
\t\t\t\t\t\t\t\t<v8:Type>xs:decimal</v8:Type>\r\n\
\t\t\t\t\t\t\t\t<v8:NumberQualifiers>\r\n\
\t\t\t\t\t\t\t\t\t<v8:Digits>10</v8:Digits>\r\n\
\t\t\t\t\t\t\t\t\t<v8:FractionDigits>3</v8:FractionDigits>\r\n\
\t\t\t\t\t\t\t\t\t<v8:AllowedSign>Nonnegative</v8:AllowedSign>\r\n\
\t\t\t\t\t\t\t\t</v8:NumberQualifiers>\r\n\
\t\t\t\t\t\t\t</Type>\r\n\
\t\t\t\t\t\t\t<PasswordMode>false</PasswordMode>\r\n\
\t\t\t\t\t\t\t<Format/>\r\n\
\t\t\t\t\t\t\t<EditFormat/>\r\n\
\t\t\t\t\t\t\t<ToolTip/>\r\n\
\t\t\t\t\t\t\t<MarkNegatives>false</MarkNegatives>\r\n\
\t\t\t\t\t\t\t<Mask/>\r\n\
\t\t\t\t\t\t\t<MultiLine>false</MultiLine>\r\n\
\t\t\t\t\t\t\t<ExtendedEdit>false</ExtendedEdit>\r\n\
\t\t\t\t\t\t\t<MinValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t\t\t<MaxValue xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t\t\t<FillChecking>DontCheck</FillChecking>\r\n\
\t\t\t\t\t\t\t<ChoiceFoldersAndItems>Items</ChoiceFoldersAndItems>\r\n\
\t\t\t\t\t\t\t<ChoiceParameterLinks/>\r\n\
\t\t\t\t\t\t\t<ChoiceParameters/>\r\n\
\t\t\t\t\t\t\t<QuickChoice>Auto</QuickChoice>\r\n\
\t\t\t\t\t\t\t<CreateOnInput>Auto</CreateOnInput>\r\n\
\t\t\t\t\t\t\t<ChoiceForm/>\r\n\
\t\t\t\t\t\t\t<LinkByType/>\r\n\
\t\t\t\t\t\t\t<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>\r\n\
\t\t\t\t\t\t\t<Indexing>DontIndex</Indexing>\r\n\
\t\t\t\t\t\t\t<FullTextSearch>Use</FullTextSearch>\r\n\
\t\t\t\t\t\t\t<DataHistory>Use</DataHistory>\r\n\
\t\t\t\t\t\t</Properties>\r\n\
\t\t\t\t\t</Attribute>\r\n\
\t\t\t\t</ChildObjects>\r\n\
\t\t\t</TabularSection>\r\n\
\t\t\t<Template>OrderBlank</Template>\r\n\
\t\t\t<Command uuid=\"20000000-0000-4000-8000-000000000301\">\r\n\
\t\t\t\t<Properties>\r\n\
\t\t\t\t\t<Name>ApproveOrder</Name>\r\n\
\t\t\t\t\t<Synonym/>\r\n\
\t\t\t\t\t<Comment/>\r\n\
\t\t\t\t\t<Group>FormCommandBarImportant</Group>\r\n\
\t\t\t\t\t<CommandParameterType>\r\n\
\t\t\t\t\t\t<v8:Type>cfg:DocumentRef.DemoOrders</v8:Type>\r\n\
\t\t\t\t\t</CommandParameterType>\r\n\
\t\t\t\t\t<ParameterUseMode>Single</ParameterUseMode>\r\n\
\t\t\t\t\t<ModifiesData>true</ModifiesData>\r\n\
\t\t\t\t\t<Representation>Auto</Representation>\r\n\
\t\t\t\t\t<ToolTip/>\r\n\
\t\t\t\t\t<Picture/>\r\n\
\t\t\t\t\t<Shortcut/>\r\n\
\t\t\t\t\t<OnMainServerUnavalableBehavior>Auto</OnMainServerUnavalableBehavior>\r\n\
\t\t\t\t</Properties>\r\n\
\t\t\t</Command>\r\n\
\t\t</ChildObjects>\r\n\
\t</Document>\r\n\
</MetaDataObject>"
    )
}

fn demo_resolver() -> MapResolver {
    let mut r = MapResolver::default();
    r.insert("Catalog.DemoGroups", "10000000-0000-4000-8000-000000000099");
    r.insert("Catalog.DemoItems", "10000000-0000-4000-8000-000000000001");
    r.insert_type(
        "CatalogRef.DemoItems",
        "10000000-0000-4000-8000-000000000013",
    );
    r.insert(
        "Catalog.DemoItems.Form.ItemForm",
        "10000000-0000-4000-8000-000000000401",
    );
    r.insert(
        "Catalog.DemoItems.Template.PrintSheet",
        "10000000-0000-4000-8000-000000000501",
    );
    r.insert(
        "Document.DemoOrders",
        "20000000-0000-4000-8000-000000000001",
    );
    r.insert_type(
        "DocumentRef.DemoOrders",
        "20000000-0000-4000-8000-000000000013",
    );
    r.insert(
        "Document.DemoOrders.Form.DocumentForm",
        "20000000-0000-4000-8000-000000000401",
    );
    r.insert(
        "Document.DemoOrders.Template.OrderBlank",
        "20000000-0000-4000-8000-000000000501",
    );
    r.insert(
        "AccumulationRegister.DemoStock",
        "30000000-0000-4000-8000-000000000001",
    );
    r
}

#[test]
fn catalog_required_scalars_have_named_slots_in_every_supported_revision() {
    use ibcmd_format_schema::{SlotAccounting, catalog};

    for revision in catalog::OWNER_REVISIONS {
        for &id in catalog::EXPLICIT_SCALARS {
            let field = SlotAccounting::Field(id);
            assert_eq!(revision.slot(revision.slots, field), Some(&field));
        }
    }
    // A genuinely absent trailing slot is not a stored false bit.
    let oldest = catalog::OWNER_REVISIONS
        .iter()
        .find(|r| r.revision_tag == "46")
        .unwrap();
    assert!(
        oldest
            .slot(
                oldest.slots,
                SlotAccounting::Field(F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE)
            )
            .is_none()
    );
}

#[test]
fn catalog_scalar_presence_survives_designer_projection() {
    use ibcmd_format_schema::catalog;

    let resolver = demo_resolver();
    for (profile, version) in [(ProfileId::V8_3_27, "2.20"), (ProfileId::V8_5_1, "2.21")] {
        let xml = make_catalog_xml(version);
        let decode = |input: &str| {
            decode_metadata_xml_with_resolver(
                input.as_bytes(),
                ObjectKind::Catalog,
                profile,
                true,
                &resolver,
            )
        };
        for (field, name, old) in [
            (catalog::F_CHECK_UNIQUE, "CheckUnique", "true"),
            (catalog::F_AUTONUMBERING, "Autonumbering", "true"),
            (catalog::F_CODE_LENGTH, "CodeLength", "9"),
            (catalog::F_LEVEL_COUNT, "LevelCount", "2"),
        ] {
            let tag = format!("<{name}>{old}</{name}>");
            let omitted = xml.replace(&format!("\t\t\t{tag}\r\n"), "");
            assert_ne!(xml, omitted);
            let input = decode(&omitted).unwrap();
            assert!(input.get(field).is_none());
            let err = encode_catalog_row(&input, profile, DbWriteCompat::Modern8_3_27, &resolver)
                .unwrap_err();
            assert!(format!("{err:#}").contains(name));
            let projected = encode_metadata_xml_with_resolver(&input, profile, &resolver).unwrap();
            assert!(!projected.contains(&format!("<{name}>")), "invented {name}");
            assert_eq!(projected, omitted);
            for empty in [format!("<{name}/>"), format!("<{name}></{name}>")] {
                assert!(decode(&xml.replace(&tag, &empty)).is_err());
            }
        }
    }
}

#[test]
fn catalog_attribute_binary_storage_tail_round_trips() -> anyhow::Result<()> {
    for &profile in ProfileId::ALL {
        check_catalog_storage_tail(profile)?;
    }
    Ok(())
}

fn check_catalog_storage_tail(profile: ProfileId) -> anyhow::Result<()> {
    use ibcmd_format_schema::basic_register::F_BINARY_DATA_STORAGE_LOCATION_USE_FIELD;
    use ibcmd_ir::db_object_codec::{encode_attribute_item, resolve_indexed_fields};

    let resolver = demo_resolver();
    let history = "\t\t\t\t\t<DataHistory>Use</DataHistory>";
    for (tag, value, mode, target) in [
        (
            "BinaryDataStorageLocationUse",
            "DontUse",
            1,
            Brace::nil_uuid(),
        ),
        (
            "BinaryDataStorageLocationUseField",
            "Catalog.DemoGroups",
            0,
            Brace::uuid("10000000-0000-4000-8000-000000000099"),
        ),
    ] {
        let xml = make_catalog_xml(profile.xml_version()).replacen(
            history,
            &format!("{history}\r\n\t\t\t\t\t<{tag}>{value}</{tag}>"),
            1,
        );
        let object = decode_metadata_xml_with_resolver(
            xml.as_bytes(),
            ObjectKind::Catalog,
            profile,
            true,
            &resolver,
        )?;
        let mut row = encode_catalog_row(&object, profile, DbWriteCompat::Modern8_3_27, &resolver)?;
        let mut decoded = decode_catalog_row(&row, profile, &BeforeFieldIndex)?;
        let index = decoded
            .children
            .iter()
            .position(|c| c.kind == ObjectKind::CatalogAttribute)
            .unwrap();
        let reference = decoded.children[index].get(F_BINARY_DATA_STORAGE_LOCATION_USE_FIELD);
        if target == Brace::nil_uuid() {
            assert_eq!(reference, Some(&IrValue::Ref(String::new())));
        } else {
            assert!(matches!(reference, Some(IrValue::Pending(_))));
        }
        resolve_indexed_fields(&mut decoded, &resolver)?;
        let mdo = ibcmd_ir::edt_codec::encode_edt_mdo_with_resolver(&decoded, profile, &resolver)?;
        if mode == 0 {
            assert!(!mdo.contains("<binaryDataStorageLocationUse>"));
        } else {
            assert!(
                mdo.contains(
                    "<binaryDataStorageLocationUse>DontUse</binaryDataStorageLocationUse>"
                )
            );
        }
        let error = encode_attribute_item(
            &decoded.children[index],
            profile,
            DbWriteCompat::Legacy8_3_24,
            &resolver,
        )
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("SkuCode: binary storage settings require a modern attribute wrapper")
        );
        assert_eq!(
            encode_metadata_xml_with_resolver(&decoded, profile, &resolver)?,
            xml
        );
        let collection = row
            .as_list_mut()
            .unwrap()
            .iter_mut()
            .find(|c| c.at(&[0]).and_then(Brace::as_atom) == Some(catalog::CATALOG_ATTRIBUTE_CLASS))
            .unwrap();
        let wrapper = &mut collection.as_list_mut().unwrap()[2].as_list_mut().unwrap()[0];
        assert_eq!(wrapper.at(&[6]), Some(&Brace::num(mode)));
        assert_eq!(wrapper.at(&[7, 0]), Some(&Brace::num(1)));
        assert_eq!(wrapper.at(&[7, 1]), Some(&target));
        wrapper.as_list_mut().unwrap()[7] = parse_row(b"{0,00000000-0000-0000-0000-000000000000}")?;
        assert!(decode_catalog_row(&row, profile, &resolver).is_err());
    }
    Ok(())
}

#[test]
fn catalog_and_document_native_xml_brace_roundtrip_both_profiles() {
    let resolver = demo_resolver();
    for (profile, version) in [(ProfileId::V8_3_27, "2.20"), (ProfileId::V8_5_1, "2.21")] {
        // Catalog round-trip (XML -> IR -> Brace -> IR -> XML)
        let cat_xml = make_catalog_xml(version);
        let cat_ir = decode_metadata_xml_with_resolver(
            cat_xml.as_bytes(),
            ObjectKind::Catalog,
            profile,
            true,
            &resolver,
        )
        .expect("decode Catalog XML");
        check_db_edt(&cat_ir, profile, &resolver);
        let cat_xml_direct = encode_metadata_xml_with_resolver(&cat_ir, profile, &resolver)
            .expect("encode Catalog XML");
        assert_eq!(cat_xml_direct, cat_xml, "Catalog XML Diff=0 ({profile:?})");

        let cat_row = encode_catalog_row(&cat_ir, profile, DbWriteCompat::Modern8_3_27, &resolver)
            .expect("encode Catalog brace row");
        // Verify fast identity-only decoder requires no resolver
        let cat_names = decode_catalog_names(&cat_row).expect("decode Catalog names");
        assert_eq!(cat_names.name(), "DemoItems");
        assert_eq!(cat_names.generated_types.len(), 5);
        assert_eq!(cat_names.children.len(), 3); // Attribute, TabularSection, Command

        let cat_from_brace =
            decode_catalog_row(&cat_row, profile, &resolver).expect("decode Catalog brace row");
        let cat_xml_after = encode_metadata_xml_with_resolver(&cat_from_brace, profile, &resolver)
            .expect("re-encode Catalog XML");
        assert_eq!(
            cat_xml_after, cat_xml,
            "Catalog XML->IR->Brace->IR->XML Diff=0 ({profile:?})"
        );

        // Verify TabularSectionAttribute slot 19 stores {"S",""} (not {"U"}).
        let ts = cat_from_brace
            .children
            .iter()
            .find(|c| c.kind == ObjectKind::CatalogTabularSection)
            .expect("CatalogTabularSection child");
        assert_eq!(ts.get(F_TS_USE).and_then(IrValue::as_str), Some("ForItem"));
        assert_eq!(
            ts.get(F_LINE_NUMBER_LENGTH).and_then(IrValue::as_int),
            Some(9)
        );
        let cmd = cat_from_brace
            .children
            .iter()
            .find(|c| c.kind == ObjectKind::CatalogCommand)
            .expect("CatalogCommand child");
        assert_eq!(
            cmd.get(F_GROUP).and_then(IrValue::as_str),
            Some("FormCommandBarImportant")
        );
        assert_eq!(
            cmd.get(F_PARAMETER_USE_MODE).and_then(IrValue::as_str),
            Some("Multiple")
        );
        assert_eq!(
            cmd.get(F_MODIFIES_DATA).and_then(IrValue::as_bool),
            Some(false)
        );
        assert_eq!(
            cmd.get(F_REPRESENTATION).and_then(IrValue::as_str),
            Some("Auto")
        );
        assert!(cmd.get(F_COMMAND_PARAMETER_TYPE).is_some());

        // Document round-trip (XML -> IR -> Brace -> IR -> XML)
        let doc_xml = make_document_xml(version);
        let doc_ir = decode_metadata_xml_with_resolver(
            doc_xml.as_bytes(),
            ObjectKind::Document,
            profile,
            true,
            &resolver,
        )
        .expect("decode Document XML");
        check_db_edt(&doc_ir, profile, &resolver);
        let doc_xml_direct = encode_metadata_xml_with_resolver(&doc_ir, profile, &resolver)
            .expect("encode Document XML");
        assert_eq!(doc_xml_direct, doc_xml, "Document XML Diff=0 ({profile:?})");

        let doc_row = encode_document_row(&doc_ir, profile, DbWriteCompat::Modern8_3_27, &resolver)
            .expect("encode Document brace row");
        let doc_names = decode_document_names(&doc_row).expect("decode Document names");
        assert_eq!(doc_names.name(), "DemoOrders");
        assert_eq!(doc_names.generated_types.len(), 5);
        assert_eq!(doc_names.children.len(), 3);

        let doc_from_brace =
            decode_document_row(&doc_row, profile, &resolver).expect("decode Document brace row");
        let doc_xml_after = encode_metadata_xml_with_resolver(&doc_from_brace, profile, &resolver)
            .expect("re-encode Document XML");
        assert_eq!(
            doc_xml_after, doc_xml,
            "Document XML->IR->Brace->IR->XML Diff=0 ({profile:?})"
        );
    }
}

#[test]
fn adopted_extension_catalog_and_document_preserve_property_states_and_uncontrolled_zero() {
    let resolver = demo_resolver();
    let base_uuid = "99990000-0000-4000-8000-000000000001";
    let cat_schema = ResolvedSchema::resolve_cached(ObjectKind::Catalog, ProfileId::V8_3_27);
    let doc_schema = ResolvedSchema::resolve_cached(ObjectKind::Document, ProfileId::V8_3_27);

    // Exact @MdProperty UUID resolution across inherited BasicDbObject & concrete subclasses.
    let prop_data_history = cat_schema
        .field(F_DATA_HISTORY)
        .and_then(|f| f.property_id)
        .expect("DataHistorySupport.DataHistory property_id");
    assert_eq!(
        cat_schema
            .field_by_property_id(prop_data_history)
            .map(|f| f.id),
        Some(F_DATA_HISTORY)
    );
    assert_eq!(
        doc_schema
            .field_by_property_id(prop_data_history)
            .map(|f| f.id),
        Some(F_DATA_HISTORY)
    );
    let prop_code_length = cat_schema
        .field(catalog::F_CODE_LENGTH)
        .and_then(|f| f.property_id)
        .expect("Catalog.CodeLength property_id");
    assert_eq!(
        cat_schema
            .field_by_property_id(prop_code_length)
            .map(|f| f.id),
        Some(catalog::F_CODE_LENGTH)
    );
    let prop_posting = doc_schema
        .field(document::F_POSTING)
        .and_then(|f| f.property_id)
        .expect("Document.Posting property_id");
    assert_eq!(
        doc_schema.field_by_property_id(prop_posting).map(|f| f.id),
        Some(document::F_POSTING)
    );

    // Build an adopted Catalog whose header carries uncontrolled state `0` (#1341)
    // alongside controlled state `2` and `ExtendedConfigurationObject`.
    let cat_xml = make_catalog_xml("2.20");
    let mut cat_ir = decode_metadata_xml_with_resolver(
        cat_xml.as_bytes(),
        ObjectKind::Catalog,
        ProfileId::V8_3_27,
        true,
        &resolver,
    )
    .expect("decode Catalog XML");
    let mut header = MdObjectHeader::native(&cat_ir.uuid, "DemoItems", vec![], "");
    header.belonging = ObjectBelonging::Adopted;
    header.extended_configuration_object = Some(base_uuid.to_owned());
    header.property_states = vec![
        (prop_code_length.to_owned(), PropertyState::Recorded),
        (prop_data_history.to_owned(), PropertyState::NotControlled),
    ];
    cat_ir.header = Some(header);
    cat_ir.set(F_OBJECT_BELONGING, IrValue::Str("Adopted".to_owned()));
    cat_ir.set(F_EXTENDED_OBJECT, IrValue::Uuid(base_uuid.to_owned()));

    let row = encode_catalog_row(
        &cat_ir,
        ProfileId::V8_3_27,
        DbWriteCompat::Modern8_3_27,
        &resolver,
    )
    .expect("encode adopted Catalog");
    let decoded =
        decode_catalog_row(&row, ProfileId::V8_3_27, &resolver).expect("decode adopted Catalog");
    assert!(decoded.is_adopted());
    assert_eq!(
        decoded.get(F_EXTENDED_OBJECT).and_then(IrValue::as_str),
        Some(base_uuid)
    );
    let decoded_header = decoded.header.as_ref().expect("adopted header");
    assert_eq!(decoded_header.belonging, ObjectBelonging::Adopted);
    assert_eq!(
        decoded_header.extended_configuration_object.as_deref(),
        Some(base_uuid)
    );
    assert_eq!(decoded_header.property_states.len(), 2);
    assert_eq!(decoded_header.property_states[0].1, PropertyState::Recorded);
    assert_eq!(
        decoded_header.property_states[1].1,
        PropertyState::NotControlled,
        "uncontrolled property state 0 (#1341) must round-trip losslessly"
    );
}

#[test]
fn adopted_db_properties_project_only_controlled_values_to_xml_and_edt() {
    use ibcmd_ir::edt_codec::{decode_edt_mdo_with_resolver, encode_edt_mdo_with_resolver};
    let resolver = demo_resolver();
    let profile = ProfileId::V8_3_27;
    for (kind, source, length) in [
        (
            ObjectKind::Catalog,
            make_catalog_xml("2.20"),
            catalog::F_CODE_LENGTH,
        ),
        (
            ObjectKind::Document,
            make_document_xml("2.20"),
            document::F_NUMBER_LENGTH,
        ),
    ] {
        let schema = ResolvedSchema::resolve_cached(kind, profile);
        let property = |id| schema.field(id).unwrap().property_id.unwrap().to_owned();
        let mut object =
            decode_metadata_xml_with_resolver(source.as_bytes(), kind, profile, true, &resolver)
                .unwrap();
        let base = "99990000-0000-4000-8000-000000000001";
        object.set(F_OBJECT_BELONGING, IrValue::Str("Adopted".into()));
        object.set(F_EXTENDED_OBJECT, IrValue::Uuid(base.into()));
        let header = object.header.as_mut().unwrap();
        header.belonging = ObjectBelonging::Adopted;
        header.extended_configuration_object = Some(base.into());
        header.property_states = vec![
            (property(F_EXTENDED_OBJECT), PropertyState::Recorded),
            (property(length), PropertyState::Recorded),
            (property(F_DATA_HISTORY), PropertyState::NotControlled),
        ];
        let round_trip = |object: &IrObject| {
            let encode = if kind == ObjectKind::Catalog {
                encode_catalog_row
            } else {
                encode_document_row
            };
            let decode = if kind == ObjectKind::Catalog {
                decode_catalog_row
            } else {
                decode_document_row
            };
            let row = encode(object, profile, DbWriteCompat::Modern8_3_27, &resolver).unwrap();
            decode(&row, profile, &resolver).unwrap()
        };
        let mut decoded = round_trip(&object);
        assert_eq!(
            decoded.header.as_ref().unwrap().property_states,
            object.header.as_ref().unwrap().property_states
        );
        let xml = encode_metadata_xml_with_resolver(&decoded, profile, &resolver).unwrap();
        let edt = encode_edt_mdo_with_resolver(&decoded, profile, &resolver).unwrap();
        let properties = xml.split_once("</Properties>").unwrap().0;
        assert!(!properties.contains("<DataHistory>"));
        assert_eq!(
            properties.contains("<RegisterRecords>"),
            kind == ObjectKind::Document
        );
        assert!(edt.contains(&format!("extendedConfigurationObject=\"{base}\"")));
        assert!(edt.contains(&format!(
            "<{}>Checked</",
            schema.field(length).unwrap().edt.unwrap().tag
        )));
        for actual in [
            decode_metadata_xml_with_resolver(xml.as_bytes(), kind, profile, true, &resolver)
                .unwrap(),
            decode_edt_mdo_with_resolver(edt.as_bytes(), kind, profile, &resolver).unwrap(),
        ] {
            assert!(actual.is_adopted());
            assert_eq!(actual.get(length), object.get(length));
            assert_eq!(actual.get(F_EXTENDED_OBJECT), object.get(F_EXTENDED_OBJECT));
            assert_eq!(actual.get(F_DATA_HISTORY), None);
            assert_eq!(
                actual.header.as_ref().unwrap().property_states,
                decoded.header.as_ref().unwrap().property_states[..2]
            );
            let restored =
                encode_metadata_xml_with_resolver(&round_trip(&actual), profile, &resolver)
                    .unwrap();
            assert_eq!(restored.split_once("</Properties>").unwrap().0, properties);
        }
        // An unsupported override must never silently become a checked field.
        decoded.header.as_mut().unwrap().property_states[1].1 = PropertyState::Extended;
        assert!(encode_edt_mdo_with_resolver(&decoded, profile, &resolver).is_err());
        assert!(encode_metadata_xml_with_resolver(&decoded, profile, &resolver).is_err());
    }
}

#[test]
fn adopted_attribute_edt_round_trips_checked_types_and_binding() {
    use ibcmd_format_schema::basic_feature::F_TYPE;
    use ibcmd_ir::edt_codec::{decode_edt_mdo, encode_edt_mdo};

    let fixture = include_str!(
        "../../ibcmd-edt/tests/fixtures/extension-adoption/adopted-compound/Documents/ProbeDocument/ProbeDocument.mdo"
    );
    let profile = ProfileId::V8_3_27;
    let decode = |source: &str| decode_edt_mdo(source.as_bytes(), ObjectKind::Document, profile);
    let compound = fixture.replace(
        "</typeExtension>",
        "<types><state>Checked</state><type>String</type></types>\
         <stringQualifiers><length>31</length></stringQualifiers></typeExtension>",
    );
    for source in [fixture, &compound] {
        let object = decode(source).unwrap();
        let attr = &object.children[0];
        assert!(attr.is_adopted());
        assert_eq!(attr.name(), "Ready");
        let base = "b1000000-0000-4000-8000-0000000000e7";
        assert_eq!(
            attr.get(F_EXTENDED_OBJECT).and_then(IrValue::as_str),
            Some(base)
        );
        let schema = ResolvedSchema::resolve_cached(attr.kind, profile);
        for id in [F_EXTENDED_OBJECT, F_TYPE] {
            let guid = schema.field(id).unwrap().property_id.unwrap();
            assert!(
                attr.header
                    .as_ref()
                    .unwrap()
                    .property_states
                    .contains(&(guid.into(), PropertyState::Recorded))
            );
        }
        let edt = encode_edt_mdo(&object, profile).unwrap();
        let child = edt.split_once("<attributes ").unwrap().1;
        assert!(child.contains(&format!("extendedConfigurationObject=\"{base}\"")));
        assert!(child.contains("mdclassExtension:BasicFeatureExtension"));
        assert!(
            child.contains("<extendedConfigurationObject>Checked</extendedConfigurationObject>")
        );
        let compact = child.split_whitespace().collect::<String>();
        assert!(compact.contains("<types><state>Checked</state><type>Boolean</type></types>"));
        assert_eq!(compact.contains("<length>31</length>"), source == compound);
        assert_eq!(decode(&edt).unwrap().children[0], *attr);
    }
    assert!(decode(&fixture.replace("<state>Checked", "<state>Extended")).is_err());
}

#[test]
fn adopted_inline_attributes_keep_their_binding_with_a_checked_type() {
    use ibcmd_ir::edt_codec::{decode_edt_inline_entity, encode_edt_inline_entity};
    let profile = ProfileId::V8_3_27;
    let source = br#"<attributes uuid="11110000-0000-4000-8000-000000000001"
                         extendedConfigurationObject="11110000-0000-4000-8000-000000000002">
        <name>Amount</name><objectBelonging>Adopted</objectBelonging>
        <extension xsi:type="mdclassExtension:BasicFeatureExtension">
          <extendedConfigurationObject>Checked</extendedConfigurationObject>
          <typeExtension><types><state>Checked</state><type>Number</type></types>
            <numberQualifiers><precision>12</precision><scale>3</scale></numberQualifiers>
          </typeExtension>
        </extension><type/>
    </attributes>"#;
    for kind in [
        ObjectKind::CatalogAttribute,
        ObjectKind::TabularSectionAttribute,
    ] {
        let attr = decode_edt_inline_entity(source, kind, profile).unwrap();
        let edt = encode_edt_inline_entity(&attr, profile, "attributes", "").unwrap();
        assert!(edt.contains("<precision>12</precision>"));
        assert!(edt.contains("<scale>3</scale>"));
        assert_eq!(
            decode_edt_inline_entity(edt.as_bytes(), kind, profile).unwrap(),
            attr
        );
    }
}

#[test]
fn adopted_raw_section_allows_zero_only_for_inherited_length() {
    use ibcmd_ir::db_object_codec::{decode_tabular_section_item, encode_tabular_section_item};
    use ibcmd_ir::typed_value::OwnerContext;

    let profile = ProfileId::V8_3_27;
    let resolver = MapResolver::default();
    let mut section = decode_metadata_xml_with_resolver(
        make_document_xml("2.20").as_bytes(),
        ObjectKind::Document,
        profile,
        true,
        &demo_resolver(),
    )
    .unwrap()
    .children
    .into_iter()
    .find(|c| c.kind == ObjectKind::DocumentTabularSection)
    .unwrap();
    section.children.clear();
    let encode = |section: &IrObject| {
        encode_tabular_section_item(
            section,
            "Document",
            profile,
            DbWriteCompat::Modern8_3_27,
            &resolver,
        )
        .unwrap()
    };
    let decode_zero = |section: &IrObject| {
        let mut stored = encode(section);
        let wrapper = stored.as_list_mut().unwrap()[0].as_list_mut().unwrap();
        *wrapper.last_mut().unwrap() = Brace::num(0);
        let owner = OwnerContext {
            kind: "Document",
            full_name: "Document.Probe",
        };
        decode_tabular_section_item(&stored, section.kind, profile, owner, "Probe", &resolver)
    };
    assert!(decode_zero(&section).is_err());
    section.set(F_OBJECT_BELONGING, IrValue::Str("Adopted".into()));
    let schema = ResolvedSchema::resolve_cached(section.kind, profile);
    let property = |id| schema.field(id).unwrap().property_id.unwrap().to_owned();
    let header = section.header.as_mut().unwrap();
    header.extended_configuration_object = Some("99990000-0000-4000-8000-000000000002".into());
    header.property_states = vec![(property(F_EXTENDED_OBJECT), PropertyState::Recorded)];
    let decoded = decode_zero(&section).unwrap();
    assert!(decoded.is_adopted());
    assert_eq!(decoded.get(F_LINE_NUMBER_LENGTH), None);
    assert_eq!(
        encode(&decoded).at(&[0, 2]).and_then(Brace::as_atom),
        Some("0")
    );
    section
        .header
        .as_mut()
        .unwrap()
        .property_states
        .push((property(F_LINE_NUMBER_LENGTH), PropertyState::Recorded));
    assert!(decode_zero(&section).is_err());
}

#[test]
fn adopted_db_edt_keeps_inherited_line_length_distinct_from_explicit_five() {
    use ibcmd_ir::edt_codec::{decode_edt_mdo_with_resolver, encode_edt_mdo_with_resolver};
    let resolver = demo_resolver();
    let profile = ProfileId::V8_3_27;
    for (kind, source) in [
        (ObjectKind::Catalog, make_catalog_xml("2.20")),
        (ObjectKind::Document, make_document_xml("2.20")),
    ] {
        let mut object =
            decode_metadata_xml_with_resolver(source.as_bytes(), kind, profile, true, &resolver)
                .unwrap();
        let index = object
            .children
            .iter()
            .position(|c| c.get(F_LINE_NUMBER_LENGTH).is_some())
            .unwrap();
        let section = &mut object.children[index];
        section
            .fields
            .retain(|id, _| [F_NAME, F_COMMENT].contains(id));
        section.header = None;
        section.set(F_OBJECT_BELONGING, IrValue::Str("Adopted".into()));
        let base = "99990000-0000-4000-8000-000000000002";
        section.set(F_EXTENDED_OBJECT, IrValue::Uuid(base.into()));
        for length in [None, Some(5), Some(9)] {
            let section = &mut object.children[index];
            section.fields.remove(&F_LINE_NUMBER_LENGTH);
            if let Some(n) = length {
                section.set(F_LINE_NUMBER_LENGTH, IrValue::Int(n));
            }
            let xml = encode_metadata_xml_with_resolver(&object, profile, &resolver).unwrap();
            let from_xml =
                decode_metadata_xml_with_resolver(xml.as_bytes(), kind, profile, true, &resolver)
                    .unwrap();
            let stored = ibcmd_ir::db_object_codec::encode_tabular_section_item(
                &from_xml.children[index],
                kind.xml_name(),
                profile,
                DbWriteCompat::Modern8_3_27,
                &resolver,
            )
            .unwrap();
            let wrapper = stored.at(&[0]).unwrap().as_list().unwrap();
            assert_eq!(wrapper.last(), Some(&Brace::num(length.unwrap_or(9))));
            let edt = encode_edt_mdo_with_resolver(&from_xml, profile, &resolver).unwrap();
            assert!(edt.contains("mdclassExtension:MdObjectExtension"));
            let actual =
                decode_edt_mdo_with_resolver(edt.as_bytes(), kind, profile, &resolver).unwrap();
            assert!(actual.children[index].is_adopted());
            assert_eq!(
                actual.children[index]
                    .get(F_EXTENDED_OBJECT)
                    .and_then(IrValue::as_str),
                Some(base)
            );
            assert_eq!(
                actual.children[index]
                    .get(F_LINE_NUMBER_LENGTH)
                    .and_then(IrValue::as_int),
                length
            );
        }
    }
}

#[test]
fn historical_catalog_revisions_decode_declaratively_without_string_upgrades() {
    let resolver = demo_resolver();
    let cat_xml = make_catalog_xml("2.20");
    let cat_ir = decode_metadata_xml_with_resolver(
        cat_xml.as_bytes(),
        ObjectKind::Catalog,
        ProfileId::V8_3_27,
        true,
        &resolver,
    )
    .expect("decode Catalog XML");
    let modern_row = encode_catalog_row(
        &cat_ir,
        ProfileId::V8_3_27,
        DbWriteCompat::Modern8_3_27,
        &resolver,
    )
    .expect("encode modern rev-57 Catalog");

    // Extract the 61-slot rev-57 owner tuple and construct historical revisions:
    // rev 56 (61), rev 54/55 (59), rev 52/53 (58), and rev 46/47 (53 + 8-entry StandardAttributes).
    let root = modern_row.as_list().expect("root list");
    let owner_57 = root[1].as_list().expect("owner 57");
    assert_eq!(owner_57.len(), 61);

    let wrap = |owner_items: Vec<Brace>| -> Brace {
        let mut new_root = root.to_vec();
        new_root[1] = Brace::List(owner_items);
        Brace::List(new_root)
    };

    // Rev 56 (same 61 slots as rev 57, different tag)
    let mut owner_56 = owner_57.to_vec();
    owner_56[0] = Brace::num(56);
    let dec_56 = decode_catalog_row(&wrap(owner_56), ProfileId::V8_3_27, &resolver)
        .expect("decode Catalog rev 56");
    assert_eq!(dec_56.name(), "DemoItems");

    // Rev 54 (59 slots: drops slots 59..61 = UpdateDataHistoryImmediatelyAfterWrite, ExecuteAfterWriteDataHistoryVersionProcessing)
    let mut owner_54 = owner_57[..59].to_vec();
    owner_54[0] = Brace::num(54);
    let dec_54 = decode_catalog_row(&wrap(owner_54), ProfileId::V8_3_27, &resolver)
        .expect("decode Catalog rev 54");
    assert_eq!(dec_54.name(), "DemoItems");
    assert_eq!(
        dec_54
            .get(F_UPDATE_DATA_HISTORY_IMMEDIATELY_AFTER_WRITE)
            .and_then(IrValue::as_bool),
        Some(false)
    );

    // Rev 52 (58 slots: drops DataHistory too)
    let mut owner_52 = owner_57[..58].to_vec();
    owner_52[0] = Brace::num(52);
    let dec_52 = decode_catalog_row(&wrap(owner_52), ProfileId::V8_3_27, &resolver)
        .expect("decode Catalog rev 52");
    assert_eq!(
        dec_52.get(F_DATA_HISTORY).and_then(IrValue::as_str),
        Some("DontUse")
    );

    // Rev 46 (53 slots: drops slots 53..58 AND StandardAttributes at slot 45 has only 8 entries without PredefinedDataName)
    let mut owner_46 = owner_57[..53].to_vec();
    owner_46[0] = Brace::num(46);
    // Strip PredefinedDataName (first 3-item entry: marker, class, bag) from StandardAttributes at slot 45 (`{1, {1, 9, ...}}`).
    let std_outer = owner_46[45].as_list().expect("std attrs outer");
    let std_entries = std_outer[1].as_list().expect("std attrs body");
    let mut legacy_entries = Vec::with_capacity(std_entries.len() - 3);
    legacy_entries.push(Brace::num(1));
    legacy_entries.push(Brace::num(8));
    legacy_entries.extend_from_slice(&std_entries[5..]);
    owner_46[45] = Brace::List(vec![Brace::num(1), Brace::List(legacy_entries)]);
    let dec_46 = decode_catalog_row(&wrap(owner_46), ProfileId::V8_3_27, &resolver)
        .expect("decode Catalog rev 46 with 8-entry StandardAttributes");
    let std_attrs = match dec_46.get(F_STANDARD_ATTRIBUTES) {
        Some(IrValue::StandardAttributes(list)) => list,
        other => panic!("expected StandardAttributes, got {other:?}"),
    };
    assert_eq!(
        std_attrs.len(),
        9,
        "rev-46 8-entry StandardAttributes must declaratively synthesize PredefinedDataName"
    );
    assert_eq!(std_attrs[0].name, "PredefinedDataName");
}

#[test]
fn historical_document_revisions_decode_declaratively() {
    let resolver = demo_resolver();
    let doc_xml = make_document_xml("2.20");
    let doc_ir = decode_metadata_xml_with_resolver(
        doc_xml.as_bytes(),
        ObjectKind::Document,
        ProfileId::V8_3_27,
        true,
        &resolver,
    )
    .expect("decode Document XML");
    let modern_row = encode_document_row(
        &doc_ir,
        ProfileId::V8_3_27,
        DbWriteCompat::Modern8_3_27,
        &resolver,
    )
    .expect("encode rev-40 Document");

    let root = modern_row.as_list().expect("root list");
    let owner_40 = root[1].as_list().expect("owner 40");
    assert_eq!(owner_40.len(), 53);

    let wrap = |owner_items: Vec<Brace>| -> Brace {
        let mut new_root = root.to_vec();
        new_root[1] = Brace::List(owner_items);
        Brace::List(new_root)
    };

    // Rev 39 (51 slots: drops slots 51..53, second intermediate tag)
    let mut owner_39 = owner_40[..51].to_vec();
    owner_39[0] = Brace::num(39);
    let dec_39 = decode_document_row(&wrap(owner_39), ProfileId::V8_3_27, &resolver)
        .expect("decode Document rev 39");
    assert_eq!(dec_39.name(), "DemoOrders");

    // Rev 38 (51 slots: drops slots 51..53)
    let mut owner_38 = owner_40[..51].to_vec();
    owner_38[0] = Brace::num(38);
    let dec_38 = decode_document_row(&wrap(owner_38), ProfileId::V8_3_27, &resolver)
        .expect("decode Document rev 38");
    assert_eq!(dec_38.name(), "DemoOrders");
    assert_eq!(
        dec_38.get(F_DATA_HISTORY).and_then(IrValue::as_str),
        Some("Use")
    );

    // Rev 37 (50 slots: drops DataHistory)
    let mut owner_37 = owner_40[..50].to_vec();
    owner_37[0] = Brace::num(37);
    let dec_37 = decode_document_row(&wrap(owner_37), ProfileId::V8_3_27, &resolver)
        .expect("decode Document rev 37");
    assert_eq!(
        dec_37.get(F_DATA_HISTORY).and_then(IrValue::as_str),
        Some("DontUse")
    );

    // Rev 34 (46 slots: drops SearchStringMode..ChoiceDataGetMode + DataHistory + flags)
    let mut owner_34 = owner_40[..46].to_vec();
    owner_34[0] = Brace::num(34);
    let dec_34 = decode_document_row(&wrap(owner_34), ProfileId::V8_3_27, &resolver)
        .expect("decode Document rev 34");
    assert_eq!(dec_34.name(), "DemoOrders");
    assert!(dec_34.get(F_INPUT_BY_STRING).is_some());
}

struct BeforeFieldIndex;

impl ibcmd_ir::RefResolver for BeforeFieldIndex {
    fn defer_indexed_fields(&self) -> bool {
        true
    }
    fn name_of(&self, _: &str) -> Option<&str> {
        None
    }
    fn uuid_of(&self, _: &str) -> Option<&str> {
        None
    }
}

#[test]
fn catalog_fields_bind_after_indexing_and_reject_same_named_foreign_fields() {
    use ibcmd_ir::db_object_codec::resolve_indexed_fields;
    const OWN: &str = "Catalog.DemoItems.Attribute.SkuCode";
    const OTHER: &str = "Document.DemoOrders.Attribute.SkuCode";
    const MISSING: &str = "30000000-0000-4000-8000-000000000999";
    for (profile, version) in [(ProfileId::V8_3_27, "2.20"), (ProfileId::V8_5_1, "2.21")] {
        let mut index = demo_resolver();
        let source = make_catalog_xml(version).replacen(
            "<InputByString>",
            &format!("<InputByString>\r\n\t\t\t\t<xr:Field>{OWN}</xr:Field>"),
            1,
        );
        let catalog = decode_metadata_xml_with_resolver(
            source.as_bytes(),
            ObjectKind::Catalog,
            profile,
            true,
            &index,
        )
        .unwrap();
        let document = decode_metadata_xml_with_resolver(
            make_document_xml(version)
                .replacen("<Name>TotalAmount</Name>", "<Name>SkuCode</Name>", 1)
                .as_bytes(),
            ObjectKind::Document,
            profile,
            true,
            &index,
        )
        .unwrap();
        let sku = |object: &IrObject| {
            object
                .children
                .iter()
                .find(|child| child.name() == "SkuCode")
                .unwrap()
                .uuid
                .clone()
        };
        let own = sku(&catalog);
        let other = sku(&document);
        index.insert(OWN, &own);
        index.insert(OTHER, &other);
        let encode = |object: &IrObject| {
            encode_catalog_row(object, profile, DbWriteCompat::Modern8_3_27, &index)
        };
        let row = encode(&catalog).unwrap();
        let mut pending = decode_catalog_row(&row, profile, &BeforeFieldIndex).unwrap();
        assert!(matches!(
            pending.get(F_INPUT_BY_STRING),
            Some(IrValue::Pending(_))
        ));
        let mut copy = catalog.clone();
        copy.set(
            F_INPUT_BY_STRING,
            pending.get(F_INPUT_BY_STRING).unwrap().clone(),
        );
        assert_eq!(encode(&copy).unwrap(), row);
        resolve_indexed_fields(&mut pending, &index).unwrap();
        assert_eq!(
            pending.get(F_INPUT_BY_STRING),
            catalog.get(F_INPUT_BY_STRING)
        );
        assert_eq!(
            encode_metadata_xml_with_resolver(&pending, profile, &index).unwrap(),
            source
        );

        let serialized = ibcmd_restructure::brace::serialize(&row);
        let original = format!("{{0,{own}}}");
        assert_eq!(serialized.matches(&original).count(), 1);
        for (uuid, target) in [(other.as_str(), OTHER), (MISSING, MISSING)] {
            // Only the reference changes. The declaration remains in the catalog.
            let corrupt = parse_row(
                serialized
                    .replace(&original, &format!("{{0,{uuid}}}"))
                    .as_bytes(),
            )
            .unwrap();
            let mut pending = decode_catalog_row(&corrupt, profile, &BeforeFieldIndex).unwrap();
            for error in [
                decode_catalog_row(&corrupt, profile, &index).unwrap_err(),
                resolve_indexed_fields(&mut pending, &index).unwrap_err(),
            ] {
                assert_eq!(
                    error.downcast_ref::<InvalidWireValue>(),
                    Some(&InvalidWireValue::FieldReference {
                        owner: "Catalog.DemoItems".into(),
                        target: target.into(),
                    })
                );
            }
        }
        for field in [
            OTHER,
            "Catalog.DemoItems2.StandardAttribute.Code",
            "Catalog.DemoItems.Form.ItemForm",
        ] {
            let mut invalid = catalog.clone();
            invalid.set(
                F_INPUT_BY_STRING,
                IrValue::FieldRefList(vec![field.to_owned()]),
            );
            assert!(encode(&invalid).unwrap_err().is::<InvalidWireValue>());
        }
    }
}

#[test]
fn section_paths_preserve_both_segments_and_check_each_link_after_indexing() {
    use ibcmd_format_schema::basic_feature::F_CHOICE_PARAMETER_LINKS;
    use ibcmd_ir::db_object_codec::resolve_indexed_fields;
    const SECTION: &str = "10000000-0000-4000-8000-000000000201";
    const CODE: &str = "10000000-0000-4000-8000-000000000221";
    const OTHER_CODE: &str = "90000000-0000-4000-8000-000000000221";
    let mut index = demo_resolver();
    let section = "Catalog.DemoItems.TabularSection.Barcodes";
    let code = format!("{section}.Attribute.Code");
    index.insert(section, SECTION);
    index.insert(&code, CODE);
    index.insert(
        "Catalog.DemoItems.TabularSection.Alternate.Attribute.Code",
        OTHER_CODE,
    );
    for (profile, version) in [(ProfileId::V8_3_27, "2.20"), (ProfileId::V8_5_1, "2.21")] {
        let xml = make_catalog_xml(version);
        let mut catalog = decode_metadata_xml_with_resolver(
            xml.as_bytes(),
            ObjectKind::Catalog,
            profile,
            true,
            &index,
        )
        .unwrap();
        let attr = catalog
            .children
            .iter_mut()
            .find(|c| c.kind == ObjectKind::CatalogAttribute)
            .unwrap();
        attr.set(
            F_LINK_BY_TYPE,
            IrValue::LinkByType(Some(LinkByTypeIr {
                data_path: code.clone(),
                link_item: "2".into(),
            })),
        );
        attr.set(
            F_CHOICE_PARAMETER_LINKS,
            IrValue::ChoiceParameterLinks(vec![ChoiceParameterLinkIr {
                name: "Filter.Code".into(),
                data_path: code.clone(),
                value_change: "DontChange".into(),
            }]),
        );
        let encode = |object: &IrObject| {
            encode_catalog_row(object, profile, DbWriteCompat::Modern8_3_27, &index).unwrap()
        };
        let row = encode(&catalog);
        let mut pending = decode_catalog_row(&row, profile, &BeforeFieldIndex).unwrap();
        // The two stored links can be copied back before completing the index.
        let mut copy = catalog.clone();
        for id in [F_LINK_BY_TYPE, F_CHOICE_PARAMETER_LINKS] {
            let value = pending.children[0].get(id).unwrap();
            assert!(matches!(value, IrValue::Pending(_)));
            copy.children[0].set(id, value.clone());
        }
        assert_eq!(encode(&copy), row);
        resolve_indexed_fields(&mut pending, &index).unwrap();
        assert_eq!(encode(&pending), row);
        let serialized = ibcmd_restructure::brace::serialize(&row);
        let field = format!("{{0,{CODE}}}");
        assert_eq!(serialized.matches(&field).count(), 2);
        for (position, _) in serialized.match_indices(&field) {
            let mut changed = serialized.clone();
            changed.replace_range(
                position..position + field.len(),
                &format!("{{0,{OTHER_CODE}}}"),
            );
            let changed = parse_row(changed.as_bytes()).unwrap();
            let mut deferred = decode_catalog_row(&changed, profile, &BeforeFieldIndex).unwrap();
            for error in [
                resolve_indexed_fields(&mut deferred, &index).unwrap_err(),
                decode_catalog_row(&changed, profile, &index).unwrap_err(),
            ] {
                assert!(matches!(error.downcast_ref::<InvalidWireValue>(),
                    Some(InvalidWireValue::FieldReference { owner, .. }) if owner == section));
            }
        }
    }
}

#[test]
fn characteristic_fields_use_their_own_source_even_for_relative_markers() {
    use ibcmd_ir::typed_value::{decode_characteristics_brace, encode_characteristics_brace};
    let mut index = demo_resolver();
    for (n, name) in [
        "Catalog.TypeSource",
        "Catalog.ValueSource",
        "Catalog.TypeSource.Attribute.Text",
        "Catalog.ValueSource.Attribute.Text",
    ]
    .iter()
    .enumerate()
    {
        index.insert(*name, format!("60000000-0000-4000-8000-{n:012}"));
    }
    let mut group = CharacteristicIr {
        types_from: "Catalog.TypeSource".into(),
        key_field: "Catalog.TypeSource.StandardAttribute.Ref".into(),
        types_filter_field: "-1".into(),
        types_filter_value: TypedValueIr::Undefined,
        data_path_field: "Catalog.TypeSource.Attribute.Text".into(),
        multiple_values_use_field: "-1".into(),
        values_from: "Catalog.ValueSource".into(),
        object_field: "Catalog.ValueSource.StandardAttribute.Owner".into(),
        type_field: "-1".into(),
        value_field: "Catalog.ValueSource.Attribute.Text".into(),
        multiple_values_key_field: "-1".into(),
        multiple_values_order_field: "-1".into(),
    };
    let encode = |group: &CharacteristicIr| {
        encode_characteristics_brace(std::slice::from_ref(group), &index)
    };
    let stored = encode(&group).unwrap();
    assert_eq!(
        decode_characteristics_brace(&stored, &index).unwrap(),
        [group.clone()]
    );
    for input in [
        "Catalog.TypeSource.Attribute.Text",
        "Catalog.TypeSource.StandardAttribute.Description",
        "Catalog.ValueSource.TabularSection.Missing.StandardAttribute.Description",
    ] {
        group.value_field = input.into();
        let error = encode(&group).unwrap_err();
        assert_eq!(
            error.downcast_ref::<InvalidWireValue>(),
            Some(&InvalidWireValue::FieldReference {
                owner: group.values_from.clone(),
                target: input.into(),
            })
        );
    }
}

#[test]
fn absent_field_in_a_live_section_keeps_the_section_error() {
    use ibcmd_ir::ir::RefResolver;
    use ibcmd_ir::typed_value::{OwnerContext, decode_data_path, encode_data_path};
    const SECTION: &str = "10000000-0000-4000-8000-000000000201";
    const FIELD: &str = "10000000-0000-4000-8000-000000000221";
    const NAME: &str = "Catalog.Items.TabularSection.Lines";
    struct Names;
    impl RefResolver for Names {
        fn uuid_of(&self, _: &str) -> Option<&str> {
            None
        }
        fn name_of(&self, uuid: &str) -> Option<&str> {
            (uuid == SECTION).then_some(NAME)
        }
        fn absent_object(&self, uuid: &str) -> Option<bool> {
            Some(uuid == FIELD)
        }
    }
    let owner = OwnerContext {
        kind: "Catalog",
        full_name: "Catalog.Items",
    };
    let stored = encode_data_path(&format!("0:{SECTION}/0:{FIELD}"), &Names).unwrap();
    let error = decode_data_path(&stored, owner, &Names).unwrap_err();
    assert_eq!(
        error.downcast_ref::<InvalidWireValue>(),
        Some(&InvalidWireValue::FieldReference {
            owner: NAME.into(),
            target: FIELD.into(),
        })
    );
}

#[test]
fn external_dimension_paths_and_accounting_classes_remain_raw() {
    use ibcmd_ir::typed_value::{OwnerContext, decode_data_path, encode_data_path};
    let mut resolver = MapResolver::default();
    let owner = OwnerContext {
        kind: "InformationRegister",
        full_name: "InformationRegister.Rates",
    };
    let external = "InformationRegister.Prices.Dimension.Value";
    let id = "60000000-0000-4000-8000-000000000070";
    let stored = encode_data_path(&format!("0:{id}"), &resolver).unwrap();
    assert!(
        decode_data_path(&stored, owner, &resolver)
            .unwrap_err()
            .is::<InvalidWireValue>()
    );
    resolver.insert(external, id);
    assert_eq!(
        decode_data_path(&stored, owner, &resolver).unwrap(),
        format!("0:{id}")
    );
    // A path into a different descriptor keeps the entire raw chain.
    let owner = OwnerContext {
        kind: "Catalog",
        full_name: "Catalog.DemoItems",
    };
    let section = "10000000-0000-4000-8000-000000000201";
    resolver.insert("Catalog.DemoItems.TabularSection.Barcodes", section);
    let raw = format!("0:{section}/0:{id}");
    let stored = encode_data_path(&raw, &resolver).unwrap();
    assert_eq!(decode_data_path(&stored, owner, &resolver).unwrap(), raw);
    let owner = OwnerContext {
        kind: "AccountingRegister",
        full_name: "AccountingRegister.GL",
    };
    for prefix in ["ExtDimension", "ExtDimensionType"] {
        for n in 1..=3 {
            let path = format!("AccountingRegister.GL.StandardAttribute.{prefix}{n}");
            let stored = encode_data_path(&path, &resolver).unwrap();
            let raw = decode_data_path(&stored, owner, &resolver).unwrap();
            assert!(raw.starts_with(&format!("{}:", n - 1)));
            assert_eq!(encode_data_path(&raw, &resolver).unwrap(), stored);
        }
    }
}

#[test]
fn catalog_links_check_relative_marker_owners_before_writing() {
    use ibcmd_format_schema::basic_feature::F_CHOICE_PARAMETER_LINKS;
    let mut index = demo_resolver();
    index.insert(
        "Catalog.Other.Attribute.Text",
        "60000000-0000-4000-8000-000000000070",
    );
    for (profile, version) in [(ProfileId::V8_3_27, "2.20"), (ProfileId::V8_5_1, "2.21")] {
        let base = decode_metadata_xml_with_resolver(
            make_catalog_xml(version).as_bytes(),
            ObjectKind::Catalog,
            profile,
            true,
            &index,
        )
        .unwrap();
        for standard in [false, true] {
            for choice in [false, true] {
                let encode = |path: &str| {
                    let mut catalog = base.clone();
                    let link = LinkByTypeIr {
                        data_path: path.into(),
                        link_item: "1".into(),
                    };
                    let links = vec![ChoiceParameterLinkIr {
                        name: "Filter.Owner".into(),
                        data_path: path.into(),
                        value_change: "Clear".into(),
                    }];
                    if standard {
                        let Some(IrValue::StandardAttributes(attrs)) =
                            catalog.fields.get_mut(&F_STANDARD_ATTRIBUTES)
                        else {
                            panic!("missing standard attributes")
                        };
                        if choice {
                            attrs[0].choice_parameter_links = links;
                        } else {
                            attrs[0].link_by_type = Some(link);
                        }
                    } else if choice {
                        catalog.children[0].set(
                            F_CHOICE_PARAMETER_LINKS,
                            IrValue::ChoiceParameterLinks(links),
                        );
                    } else {
                        catalog.children[0].set(F_LINK_BY_TYPE, IrValue::LinkByType(Some(link)));
                    }
                    encode_catalog_row(&catalog, profile, DbWriteCompat::Modern8_3_27, &index)
                };
                encode("Catalog.DemoItems.StandardAttribute.Owner").unwrap();
                encode("Catalog.Other.Attribute.Text").unwrap();
                let target = "Catalog.Other.StandardAttribute.Owner";
                let error = encode(target).unwrap_err();
                assert_eq!(
                    error.downcast_ref::<InvalidWireValue>(),
                    Some(&InvalidWireValue::FieldReference {
                        owner: "Catalog.DemoItems".into(),
                        target: target.into(),
                    })
                );
            }
        }
    }
}

#[test]
fn attribute_characteristics_and_legacy_write_compat_roundtrip() {
    let resolver = demo_resolver();
    let cat_xml = make_catalog_xml("2.20");
    let mut cat_ir = decode_metadata_xml_with_resolver(
        cat_xml.as_bytes(),
        ObjectKind::Catalog,
        ProfileId::V8_3_27,
        true,
        &resolver,
    )
    .expect("decode Catalog XML");

    // Exercise Characteristics, LinkByType, ChoiceParameterLinks, ChoiceParameters,
    // and empty-string FillValue normalization.
    cat_ir.set(
        F_CHARACTERISTICS,
        IrValue::Characteristics(vec![CharacteristicIr {
            types_from: String::new(),
            key_field: "-1".to_owned(),
            types_filter_field: "-1".to_owned(),
            types_filter_value: TypedValueIr::Undefined,
            data_path_field: "-1".to_owned(),
            multiple_values_use_field: "-1".to_owned(),
            values_from: String::new(),
            object_field: "-1".to_owned(),
            type_field: "-1".to_owned(),
            value_field: "-1".to_owned(),
            multiple_values_key_field: "-1".to_owned(),
            multiple_values_order_field: "-1".to_owned(),
        }]),
    );
    let attr = cat_ir
        .children
        .iter_mut()
        .find(|c| c.kind == ObjectKind::CatalogAttribute)
        .expect("CatalogAttribute");
    attr.set(F_FILL_VALUE, IrValue::TypedValue(TypedValueIr::Undefined));
    attr.set(
        F_LINK_BY_TYPE,
        IrValue::LinkByType(Some(LinkByTypeIr {
            data_path: "Catalog.DemoItems.StandardAttribute.Owner".to_owned(),
            link_item: "1".to_owned(),
        })),
    );
    attr.set(
        ibcmd_format_schema::basic_feature::F_CHOICE_PARAMETER_LINKS,
        IrValue::ChoiceParameterLinks(vec![ChoiceParameterLinkIr {
            name: "Filter.Owner".to_owned(),
            data_path: "Catalog.DemoItems.StandardAttribute.Owner".to_owned(),
            value_change: "Clear".to_owned(),
        }]),
    );
    attr.set(
        ibcmd_format_schema::basic_feature::F_CHOICE_PARAMETERS,
        IrValue::ChoiceParameters(vec![ChoiceParameterIr {
            name: "Filter.DeletionMark".to_owned(),
            value: TypedValueIr::Bool(false),
        }]),
    );

    let mut edt_input = cat_ir.clone();
    let child = edt_input
        .children
        .iter_mut()
        .find(|c| c.kind == ObjectKind::CatalogAttribute)
        .unwrap();
    child.set(
        F_FILL_VALUE,
        IrValue::TypedValue(TypedValueIr::String("A&B".into())),
    );
    child.set(
        ibcmd_format_schema::basic_feature::F_MIN_VALUE,
        IrValue::TypedValue(TypedValueIr::Decimal("12".into())),
    );
    check_db_edt(&edt_input, ProfileId::V8_3_27, &resolver);

    // Encode with Legacy8_3_24 (rev-56 Catalog, rev-13 StandardAttributes, rev-1 TS)
    // and verify decode still succeeds cleanly.
    let legacy_row = encode_catalog_row(
        &cat_ir,
        ProfileId::V8_3_27,
        DbWriteCompat::Legacy8_3_24,
        &resolver,
    )
    .expect("encode Legacy8_3_24 Catalog");
    assert_eq!(
        legacy_row.at(&[1, 0]).and_then(Brace::as_atom),
        Some("56"),
        "Legacy8_3_24 writes Catalog rev 56"
    );
    // An indexed reader defers the links, but the nested value can already
    // be written from its physical representation without an index.
    struct BeforeIndex;
    impl ibcmd_ir::RefResolver for BeforeIndex {
        fn defer_indexed_fields(&self) -> bool {
            true
        }
        fn name_of(&self, _: &str) -> Option<&str> {
            None
        }
        fn uuid_of(&self, _: &str) -> Option<&str> {
            None
        }
    }
    let pending = decode_catalog_row(&legacy_row, ProfileId::V8_3_27, &BeforeIndex).unwrap();
    let field = ibcmd_format_schema::basic_feature::F_CHOICE_PARAMETERS;
    let value = pending.children[0].get(field).unwrap();
    assert_eq!(Some(value), cat_ir.children[0].get(field));
    cat_ir.children[0].set(field, value.clone());
    assert_eq!(
        encode_catalog_row(
            &cat_ir,
            ProfileId::V8_3_27,
            DbWriteCompat::Legacy8_3_24,
            &resolver
        )
        .unwrap(),
        legacy_row
    );
    let decoded = decode_catalog_row(&legacy_row, ProfileId::V8_3_27, &resolver)
        .expect("decode Legacy8_3_24 Catalog");
    let decoded_attr = decoded
        .children
        .iter()
        .find(|c| c.kind == ObjectKind::CatalogAttribute)
        .expect("decoded attr");
    assert_eq!(
        decoded_attr.get(F_ATTR_USE).and_then(IrValue::as_str),
        Some("ForItem")
    );
    assert_eq!(
        decoded_attr.get(F_INDEXING).and_then(IrValue::as_str),
        Some("Index")
    );
    assert!(matches!(
        decoded_attr.get(F_LINK_BY_TYPE),
        Some(IrValue::LinkByType(Some(l))) if l.link_item == "1"
    ));
    let decoded_ts = decoded
        .children
        .iter()
        .find(|c| c.kind == ObjectKind::CatalogTabularSection)
        .expect("decoded ts");
    assert_eq!(
        decoded_ts
            .get(F_LINE_NUMBER_LENGTH)
            .and_then(IrValue::as_int),
        Some(5),
        "Legacy8_3_24 rev-1 tabular section defaults LineNumberLength to 5"
    );
}

#[test]
fn invalid_form_use_purpose_reports_the_field_without_its_value() {
    let xml = format!(
        r#"{}<Form uuid="40000000-0000-4000-8000-000000000001">
            <Properties>
                <Name>MainForm</Name>
                <FormType>Managed</FormType>
                <UsePurposes><v8:Value>private-layout-bytes</v8:Value></UsePurposes>
            </Properties>
        </Form></MetaDataObject>"#,
        xml_header("2.21")
    );
    let error = decode_metadata_xml_with_resolver(
        xml.as_bytes(),
        ObjectKind::FormDescriptor,
        ProfileId::V8_5_1,
        true,
        &MapResolver::default(),
    )
    .expect_err("unknown use purpose");
    let message = format!("{error:#}");
    assert!(!message.contains("private-layout-bytes"), "{message}");
    assert!(message.contains("FormDescriptor.UsePurposes"), "{message}");
}

#[test]
fn adopted_descriptors_project_both_actions_to_the_requested_profile() {
    use ibcmd_format_schema::md_object::{
        F_ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR, F_ACTION_ON_CONFIGURATION_OBJECT_MISSING,
    };
    use ibcmd_ir::brace_codec::decode_common_template_row;

    let mut header =
        MdObjectHeader::native("40000000-0000-4000-8000-000000000001", "Sample", vec![], "");
    header.belonging = ObjectBelonging::Adopted;
    header.extended_configuration_object = Some("40000000-0000-4000-8000-000000000002".into());
    let stored = ibcmd_restructure::brace::serialize(&header.encode().unwrap());
    let form = parse_row(format!("{{15,{stored},0,1,{{0}},0,1}}").as_bytes()).unwrap();
    let template = parse_row(format!("{{1,{{5,{stored},0,1}},0}}").as_bytes()).unwrap();
    for &profile in ProfileId::ALL {
        for object in [
            decode_form_descriptor_row(&form, ObjectKind::CatalogForm, profile).unwrap(),
            decode_common_template_row(&template, profile, &MapResolver::default()).unwrap(),
        ] {
            assert_eq!(object.header.as_ref(), Some(&header));
            ibcmd_ir::ir::check_profile_representability(&object, profile).unwrap();
            for (field, value) in [
                (F_ACTION_ON_CONFIGURATION_OBJECT_MISSING, "Auto"),
                (F_ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR, "Warning"),
            ] {
                assert_eq!(
                    object.get(field).and_then(IrValue::as_str),
                    (profile >= ProfileId::V8_5_4).then_some(value),
                    "{:?} {profile:?} {field:?}",
                    object.kind
                );
            }
        }
    }
}

#[test]
fn form_descriptor_rejects_untyped_or_malformed_purposes_and_unknown_suffixes() {
    let class = ibcmd_format_schema::configuration_root::USE_PURPOSE_CLASS_ID;
    let wrong = ibcmd_format_schema::document_numerator::CLASS_ID;
    let header = MdObjectHeader::native(
        "40000000-0000-4000-8000-000000000001",
        "MainForm",
        vec![],
        "",
    )
    .encode()
    .unwrap();
    let header = ibcmd_restructure::brace::serialize(&header);
    let valid = format!(
        r##"{{15,{header},0,1,{{1,{{"#",{},1}}}},2,1}}"##,
        class.to_ascii_uppercase()
    );
    let row = parse_row(valid.as_bytes()).unwrap();
    decode_form_descriptor_row(&row, ObjectKind::CatalogForm, ProfileId::V8_5_4)
        .expect("a typed purpose uses a case-insensitive class UUID");
    let auto = parse_row(format!("{{15,{header},0,1,{{0}},2,3}}").as_bytes()).unwrap();
    let form =
        decode_form_descriptor_row(&auto, ObjectKind::CatalogForm, ProfileId::V8_5_4).unwrap();
    assert_eq!(
        form.get(ibcmd_format_schema::md_object::F_ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR)
            .and_then(IrValue::as_str),
        Some("Auto")
    );
    for (purposes, suffix) in [
        (format!(r##"{{1,{{"#",{wrong},1}}}}"##), "1"),
        (format!(r##"{{1,{{"!",{class},1}}}}"##), "1"),
        (format!(r##"{{1,{{"#",{class},1,2}}}}"##), "1"),
        (format!(r##"{{0,{{"#",{class},1}}}}"##), "1"),
        ("{0}".to_string(), "4"),
    ] {
        let raw = format!("{{15,{header},0,1,{purposes},2,{suffix}}}");
        let row = parse_row(raw.as_bytes()).unwrap();
        assert!(
            decode_form_descriptor_row(&row, ObjectKind::CatalogForm, ProfileId::V8_5_4).is_err(),
            "{raw}"
        );
    }
}

#[test]
fn form_and_template_descriptors_roundtrip_both_profiles() {
    // CatalogForm & DocumentForm descriptor-only round-trip across 8.3.27 (rev 13) & 8.5.1 (rev 14).
    for kind in [ObjectKind::CatalogForm, ObjectKind::DocumentForm] {
        for profile in [ProfileId::V8_3_27, ProfileId::V8_5_1] {
            let mut form = IrObject::new(kind, "40000000-0000-4000-8000-000000000001");
            form.set(F_NAME, IrValue::Str("MainForm".to_owned()));
            form.set(F_COMMENT, IrValue::Str("Descriptor only".to_owned()));
            form.set(F_INCLUDE_HELP_IN_CONTENTS, IrValue::Bool(true));
            form.set(F_FORM_TYPE, IrValue::Enum(Some("Managed".to_owned())));
            form.set(
                F_USE_PURPOSES,
                IrValue::EnumList(vec![
                    "PlatformApplication".to_owned(),
                    "MobilePlatformApplication".to_owned(),
                ]),
            );
            if profile >= ProfileId::V8_5_1 {
                form.set(
                    F_USE_IN_INTERFACE_COMPATIBILITY_MODE,
                    IrValue::Enum(Some("Version85".to_owned())),
                );
            }
            let mdo =
                ibcmd_ir::edt_codec::encode_edt_inline_entity(&form, profile, "forms", "").unwrap();
            assert!(mdo.contains(">PersonalComputer<"), "{mdo}");
            assert!(!mdo.contains(">PlatformApplication<"));
            let reread =
                ibcmd_ir::edt_codec::decode_edt_inline_entity(mdo.as_bytes(), kind, profile)
                    .unwrap();
            assert_eq!(reread.get(F_USE_PURPOSES), form.get(F_USE_PURPOSES));
            let row = encode_form_descriptor_row(&form, profile).expect("encode form descriptor");
            let expected_tag = if profile >= ProfileId::V8_5_1 {
                "14"
            } else {
                "13"
            };
            assert_eq!(row.at(&[1, 0]).and_then(Brace::as_atom), Some(expected_tag));
            assert_eq!(
                row.at(&[1, 4, 1, 1]).and_then(Brace::as_atom),
                Some(ibcmd_format_schema::configuration_root::USE_PURPOSE_CLASS_ID)
            );
            let decoded =
                decode_form_descriptor_row(&row, kind, profile).expect("decode form descriptor");
            assert_eq!(decoded.get(F_USE_PURPOSES), form.get(F_USE_PURPOSES));
            assert_eq!(decoded.name(), "MainForm");
            assert_eq!(
                decoded
                    .get(F_INCLUDE_HELP_IN_CONTENTS)
                    .and_then(IrValue::as_bool),
                Some(true)
            );
            assert_eq!(
                decoded.get(F_FORM_TYPE).and_then(IrValue::as_str),
                Some("Managed")
            );
            if profile >= ProfileId::V8_5_1 {
                assert_eq!(
                    decoded
                        .get(F_USE_IN_INTERFACE_COMPATIBILITY_MODE)
                        .and_then(IrValue::as_str),
                    Some("Version85")
                );
            }
        }
    }

    // BasicTemplate descriptor-only round-trip (`{1, {2, <TemplateType>, <header>}, 0}`).
    let mut tpl = IrObject::new(ObjectKind::Template, "50000000-0000-4000-8000-000000000001");
    tpl.set(F_NAME, IrValue::Str("PrintSheet".to_owned()));
    tpl.set(F_COMMENT, IrValue::Str("Template descriptor".to_owned()));
    tpl.set(
        F_TEMPLATE_TYPE,
        IrValue::Enum(Some("SpreadsheetDocument".to_owned())),
    );
    let tpl_row =
        encode_template_descriptor_row(&tpl, ProfileId::V8_3_27).expect("encode template row");
    let tpl_bytes = serialize_row(&tpl_row);
    let reparsed = parse_row(&tpl_bytes).expect("parse template row");
    let decoded_tpl =
        decode_template_descriptor_row(&reparsed, ProfileId::V8_3_27).expect("decode template row");
    assert_eq!(decoded_tpl.name(), "PrintSheet");
    assert_eq!(
        decoded_tpl.get(F_TEMPLATE_TYPE).and_then(IrValue::as_str),
        Some("SpreadsheetDocument")
    );
}

#[test]
fn owned_template_revision_three_checks_the_action_and_projects_ordinary_xml() {
    use ibcmd_format_schema::md_object::F_ACTION_ON_CONFIGURATION_EXTENSION_CHANGE_ERROR as ACTION;

    let id = "50000000-0000-4000-8000-000000000001";
    let nil = "00000000-0000-0000-0000-000000000000";
    let header = format!("{{4,{{1,0,{id}}},\"Sheet\",{{0}},\"\",0,0,{nil},0,0,3}}");
    let row = |tail: &str| parse_row(format!("{{1,{{3,4,{header}{tail}}},0}}").as_bytes()).unwrap();
    let profile = ProfileId::V8_5_4;
    let stored = row(",1");
    let object = decode_template_descriptor_row(&stored, profile).unwrap();
    assert_eq!(
        object.get(ACTION).and_then(IrValue::as_str),
        Some("Warning")
    );
    assert_eq!(
        encode_template_descriptor_row(&object, profile).unwrap(),
        stored
    );
    let xml = encode_metadata_xml_with_resolver(&object, profile, &MapResolver::default()).unwrap();
    assert!(xml.contains("<TemplateType>TextDocument</TemplateType>"));
    assert!(!xml.contains("ActionOnConfigurationExtensionChangeError"));
    let projected = decode_template_descriptor_row(&stored, ProfileId::V8_5_1).unwrap();
    assert!(projected.get(ACTION).is_none());
    for tail in ["", ",4", ",1,0"] {
        assert!(decode_template_descriptor_row(&row(tail), profile).is_err());
    }
}

#[test]
fn fail_closed_on_invalid_wire_values_and_unknown_revisions() {
    let resolver = demo_resolver();
    let cat_xml = make_catalog_xml("2.20");
    let cat_ir = decode_metadata_xml_with_resolver(
        cat_xml.as_bytes(),
        ObjectKind::Catalog,
        ProfileId::V8_3_27,
        true,
        &resolver,
    )
    .expect("decode Catalog XML");
    let row = encode_catalog_row(
        &cat_ir,
        ProfileId::V8_3_27,
        DbWriteCompat::Modern8_3_27,
        &resolver,
    )
    .expect("encode Catalog");

    let mut incomplete = row.as_list().unwrap().to_vec();
    incomplete[2] = Brace::num(999);
    assert!(
        ibcmd_ir::db_object_codec::decode_db_object_names(
            &Brace::List(incomplete),
            &ibcmd_ir::db_object_codec::CATALOG_WIRE_SPEC
        )
        .is_err()
    );

    // Both passes must reject a duplicate collection rather than dropping
    // the first set of children from the index and the final export.
    let mut duplicate = row.clone();
    let root = duplicate.as_list_mut().unwrap();
    root.push(root[3].clone());
    root[2] = Brace::num((root.len() - 3) as i64);
    assert!(
        ibcmd_ir::db_object_codec::decode_db_object_names(
            &duplicate,
            &ibcmd_ir::db_object_codec::CATALOG_WIRE_SPEC
        )
        .is_err()
    );
    assert!(decode_catalog_row(&duplicate, ProfileId::V8_3_27, &resolver).is_err());

    // Corrupt a boolean wire slot (Hierarchical at slot 37) to an invalid value `9`.
    let mut bad_bool_root = row.as_list().expect("root").to_vec();
    let mut bad_owner = bad_bool_root[1].as_list().expect("owner").to_vec();
    bad_owner[37] = Brace::num(9);
    bad_bool_root[1] = Brace::List(bad_owner);
    let err = decode_catalog_row(&Brace::List(bad_bool_root), ProfileId::V8_3_27, &resolver)
        .expect_err("invalid bool wire value must fail closed");
    assert!(
        err.downcast_ref::<InvalidWireValue>().is_some(),
        "expected InvalidWireValue, got {err:#}"
    );

    // Unknown revision tag `999` must fail closed.
    let mut bad_rev_root = row.as_list().expect("root").to_vec();
    let mut bad_rev_owner = bad_rev_root[1].as_list().expect("owner").to_vec();
    bad_rev_owner[0] = Brace::num(999);
    bad_rev_root[1] = Brace::List(bad_rev_owner);
    let rev_err = decode_catalog_row(&Brace::List(bad_rev_root), ProfileId::V8_3_27, &resolver)
        .expect_err("unknown revision tag must fail closed");
    assert!(rev_err.to_string().contains("unsupported owner revision"));
}

#[test]
fn db_review_counted_values_reject_short_payloads() {
    use ibcmd_ir::typed_value::*;
    let resolver = demo_resolver();
    let mut array = encode_typed_value_brace(
        &TypedValueIr::FixedArray(vec![TypedValueIr::Bool(true)]),
        &resolver,
    )
    .unwrap();
    let Brace::List(fields) = &mut array else {
        unreachable!()
    };
    let Brace::List(payload) = &mut fields[2] else {
        unreachable!()
    };
    payload[0] = Brace::num(2);
    assert!(decode_typed_value_brace(&array, &resolver).is_err());
    let fields = Brace::List(vec![
        Brace::num(0),
        Brace::List(vec![Brace::num(0), Brace::num(1)]),
    ]);
    assert!(decode_field_ref_list_brace(&fields, "", &resolver, "InputByString").is_err());
}

#[test]
fn db_review_nil_reference_roundtrips() {
    use ibcmd_ir::typed_value::*;
    let resolver = demo_resolver();
    let empty = TypedValueIr::MdObjectRef(String::new());
    let row = encode_typed_value_brace(&empty, &resolver).unwrap();
    assert_eq!(decode_typed_value_brace(&row, &resolver).unwrap(), empty);
}

#[test]
fn db_review_header_uses_current_belonging_and_preserves_crlf() {
    let mut h = MdObjectHeader::native(
        "40000000-0000-4000-8000-000000000001",
        "Demo",
        vec![("en".into(), "A\r\nB".into())],
        "A\nB\r\nC",
    );
    let decoded = MdObjectHeader::decode(&h.encode().unwrap()).unwrap();
    assert_eq!(decoded.synonym[0].1, "A\nB");
    assert_eq!(decoded.comment, "A\nB\nC");
    let mut obj = IrObject::new(ObjectKind::CatalogTabularSection, &h.uuid);
    h.belonging = ObjectBelonging::Adopted;
    obj.header = Some(h);
    assert!(obj.is_adopted());
    obj.set(F_OBJECT_BELONGING, IrValue::Enum(Some("Native".into())));
    assert!(!obj.is_adopted());
}

fn check_db_edt(expected: &IrObject, profile: ProfileId, resolver: &MapResolver) {
    use ibcmd_ir::edt_codec::{decode_edt_mdo_with_resolver, encode_edt_mdo_with_resolver};
    let mdo = encode_edt_mdo_with_resolver(expected, profile, resolver).unwrap();
    assert!(mdo.contains("<standardAttributes>"));
    let actual =
        decode_edt_mdo_with_resolver(mdo.as_bytes(), expected.kind, profile, resolver).unwrap();
    fn compare(a: &IrObject, b: &IrObject) {
        assert_eq!((&a.uuid, a.kind, a.name()), (&b.uuid, b.kind, b.name()));
        for (id, value) in &a.fields {
            if matches!(
                value,
                IrValue::StandardAttributes(_)
                    | IrValue::Characteristics(_)
                    | IrValue::TypedValue(_)
                    | IrValue::ChoiceParameterLinks(_)
                    | IrValue::ChoiceParameters(_)
                    | IrValue::LinkByType(_)
            ) {
                assert_eq!(b.get(*id), Some(value), "{}", id.0);
            }
        }
        assert_eq!(a.owned_refs, b.owned_refs);
        assert_eq!(a.children.len(), b.children.len());
        for (left, right) in a.children.iter().zip(&b.children) {
            compare(left, right);
        }
    }
    compare(expected, &actual);
}

#[test]
fn catalog_fill_value_keeps_literal_crlf_distinct_from_lf() {
    fn contains(node: &Brace, value: &str) -> bool {
        node.as_str() == Some(value)
            || node
                .as_list()
                .is_some_and(|list| list.iter().any(|v| contains(v, value)))
    }
    let resolver = demo_resolver();
    for (input, stored) in [("A\nB", "A\r\nB"), ("A\r\nB", "A\r\r\nB")] {
        let xml = make_catalog_xml("2.20").replace("SKU-000", input);
        let ir = decode_metadata_xml_with_resolver(
            xml.as_bytes(),
            ObjectKind::Catalog,
            ProfileId::V8_3_27,
            true,
            &resolver,
        )
        .unwrap();
        let row = encode_catalog_row(
            &ir,
            ProfileId::V8_3_27,
            DbWriteCompat::Modern8_3_27,
            &resolver,
        )
        .unwrap();
        assert!(contains(&row, stored), "expected {stored:?}");
    }
}

#[test]
fn unresolved_owned_descriptors_cannot_be_used_as_short_names() {
    struct PartialIndex;
    impl ibcmd_ir::RefResolver for PartialIndex {
        fn uuid_of(&self, _: &str) -> Option<&str> {
            None
        }
        fn name_of(&self, _: &str) -> Option<&str> {
            None
        }
        fn allow_raw_unresolved_refs(&self) -> bool {
            true
        }
    }
    let r = demo_resolver();
    let profile = ProfileId::V8_3_27;
    let ir = decode_metadata_xml_with_resolver(
        make_catalog_xml("2.20").as_bytes(),
        ObjectKind::Catalog,
        profile,
        true,
        &r,
    )
    .unwrap();
    let row = encode_catalog_row(&ir, profile, DbWriteCompat::Modern8_3_27, &r).unwrap();
    let err = decode_catalog_row(&row, profile, &PartialIndex)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("no name for Form") || err.contains("no name for Template"),
        "{err}"
    );
}

#[test]
fn unset_owned_command_group_round_trips_as_empty() {
    let resolver = demo_resolver();
    let profile = ProfileId::V8_3_27;
    let mut object = decode_metadata_xml_with_resolver(
        make_catalog_xml("2.20").as_bytes(),
        ObjectKind::Catalog,
        profile,
        true,
        &resolver,
    )
    .unwrap();
    let command = object
        .children
        .iter_mut()
        .find(|item| item.kind == ObjectKind::CatalogCommand)
        .unwrap();
    command.set(F_GROUP, IrValue::Ref(String::new()));
    let row = encode_catalog_row(&object, profile, DbWriteCompat::Modern8_3_27, &resolver).unwrap();
    let restored = decode_catalog_row(&row, profile, &resolver).unwrap();
    let command = restored
        .children
        .iter()
        .find(|item| item.kind == ObjectKind::CatalogCommand)
        .unwrap();
    assert_eq!(command.get(F_GROUP).and_then(IrValue::as_str), Some(""));
}

#[test]
fn invalid_line_length_fails_even_when_legacy_omits_the_slot() {
    let resolver = demo_resolver();
    let profile = ProfileId::V8_3_27;
    let mut object = decode_metadata_xml_with_resolver(
        make_catalog_xml("2.20").as_bytes(),
        ObjectKind::Catalog,
        profile,
        true,
        &resolver,
    )
    .unwrap();
    let section = object
        .children
        .iter_mut()
        .find(|item| item.kind == ObjectKind::CatalogTabularSection)
        .unwrap();
    section.set(F_LINE_NUMBER_LENGTH, IrValue::Int(4));
    for compat in [DbWriteCompat::Legacy8_3_24, DbWriteCompat::Modern8_3_27] {
        assert!(encode_catalog_row(&object, profile, compat, &resolver).is_err());
    }
}
