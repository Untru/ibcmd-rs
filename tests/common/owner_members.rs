//! Clean-room declared Catalog/Document member XML for own publication tests.

use uuid::Uuid;

pub fn attribute_xml(uuid: &str, name: &str, catalog: bool) -> String {
    format!(
        r#"<Attribute uuid="{uuid}"><Properties><Name>{name}</Name><Synonym/><Comment/>
<Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>12</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers></Type>
<PasswordMode>false</PasswordMode><Format/><EditFormat/><ToolTip/><MarkNegatives>false</MarkNegatives><Mask/><MultiLine>false</MultiLine><ExtendedEdit>false</ExtendedEdit>
<MinValue xsi:nil="true"/><MaxValue xsi:nil="true"/><FillFromFillingValue>false</FillFromFillingValue><FillValue xsi:type="xs:string"/><FillChecking>DontCheck</FillChecking>
<ChoiceFoldersAndItems>Items</ChoiceFoldersAndItems><ChoiceParameterLinks/><ChoiceParameters/><QuickChoice>Auto</QuickChoice><CreateOnInput>Auto</CreateOnInput><ChoiceForm/><LinkByType/><ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>
{usage}<Indexing>DontIndex</Indexing><FullTextSearch>Use</FullTextSearch><DataHistory>Use</DataHistory></Properties></Attribute>"#,
        usage = if catalog { "<Use>ForItem</Use>" } else { "" }
    )
}

pub fn builtin_attributes(base: u128, catalog: bool) -> String {
    [
        ("Boolean", r#"<v8:Type>xs:boolean</v8:Type>"#),
        ("Number", r#"<v8:Type>xs:decimal</v8:Type><v8:NumberQualifiers><v8:Digits>15</v8:Digits><v8:FractionDigits>3</v8:FractionDigits><v8:AllowedSign>Any</v8:AllowedSign></v8:NumberQualifiers>"#),
        ("Date", r#"<v8:Type>xs:dateTime</v8:Type><v8:DateQualifiers><v8:DateFractions>DateTime</v8:DateFractions></v8:DateQualifiers>"#),
        ("UUID", r#"<v8:Type>v8:UUID</v8:Type>"#),
        ("Storage", r#"<v8:Type>v8:ValueStorage</v8:Type>"#),
        ("CatalogLink", r#"<v8:Type>cfg:CatalogRef.CovTemplate</v8:Type>"#),
        ("DocumentLink", r#"<v8:Type>cfg:DocumentRef.CovTemplate</v8:Type>"#),
        ("Composite", r#"<v8:Type>xs:boolean</v8:Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>20</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers>"#),
    ].into_iter().enumerate().map(|(index,(name,pattern))| {
        let mut xml=attribute_xml(&Uuid::from_u128(base+index as u128).to_string(),name,catalog);
        let start=xml.find("<Type>").unwrap();
        let end=start+xml[start..].find("</Type>").unwrap()+"</Type>".len();
        xml.replace_range(start..end,&format!("<Type>{pattern}</Type>"));
        let fill=match name {
            "Boolean"=>r#"<FillValue xsi:type="xs:boolean">false</FillValue>"#,
            "Number"=>r#"<FillValue xsi:type="xs:decimal">0</FillValue>"#,
            "Date"=>r#"<FillValue xsi:type="xs:dateTime">0001-01-01T00:00:00</FillValue>"#,
            _=>r#"<FillValue xsi:nil="true"/>"#,
        };
        xml=xml.replace(r#"<FillValue xsi:type="xs:string"/>"#,fill);
        if name=="DocumentLink" {xml=xml.replace("<Indexing>DontIndex</Indexing>","<Indexing>Index</Indexing>");}
        xml
    }).collect::<Vec<_>>().join("")
}

pub fn section_xml(kind: &str, owner: &str, base: u128, length: u32, full_types: bool) -> String {
    let uuid = Uuid::from_u128(base);
    let type_id = Uuid::from_u128(base + 1);
    let type_value = Uuid::from_u128(base + 2);
    let row_id = Uuid::from_u128(base + 3);
    let row_value = Uuid::from_u128(base + 4);
    let prefix = if kind == "Catalogs" {
        "Catalog"
    } else {
        "Document"
    };
    let mut attr = attribute_xml(&Uuid::from_u128(base + 5).to_string(), "LineText", false)
        .replace("<FillFromFillingValue>false</FillFromFillingValue>", "")
        .replace(r#"<FillValue xsi:type="xs:string"/>"#, "");
    if full_types {
        let mut typed = builtin_attributes(base + 20, false)
            .replace("<FillFromFillingValue>false</FillFromFillingValue>", "");
        while let Some(start) = typed.find("<FillValue ") {
            let tail = &typed[start..];
            let close = tail.find('>').unwrap() + 1;
            let end = if tail[..close].ends_with("/>") {
                close
            } else {
                tail.find("</FillValue>").unwrap() + "</FillValue>".len()
            };
            typed.replace_range(start..start + end, "");
        }
        attr.push_str(&typed);
    }
    format!(
        r#"<TabularSection uuid="{uuid}"><InternalInfo>
<xr:GeneratedType name="{prefix}TabularSection.{owner}.Rows" category="TabularSection"><xr:TypeId>{type_id}</xr:TypeId><xr:ValueId>{type_value}</xr:ValueId></xr:GeneratedType>
<xr:GeneratedType name="{prefix}TabularSectionRow.{owner}.Rows" category="TabularSectionRow"><xr:TypeId>{row_id}</xr:TypeId><xr:ValueId>{row_value}</xr:ValueId></xr:GeneratedType>
</InternalInfo><Properties><Name>Rows</Name><Synonym/><Comment/><ToolTip/><FillChecking>DontCheck</FillChecking>{usage}<LineNumberLength>{length}</LineNumberLength></Properties><ChildObjects>{attr}</ChildObjects></TabularSection>"#,
        usage = if kind == "Catalogs" {
            "<Use>ForItem</Use>"
        } else {
            ""
        }
    )
}

pub fn append_children(xml: &str, children: &str) -> String {
    if xml.contains("<ChildObjects/>") {
        xml.replace(
            "<ChildObjects/>",
            &format!("<ChildObjects>{children}</ChildObjects>"),
        )
    } else {
        assert!(xml.contains("</ChildObjects>"));
        xml.replacen("</ChildObjects>", &format!("{children}</ChildObjects>"), 1)
    }
}
