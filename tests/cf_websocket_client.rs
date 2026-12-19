//! Cleanroom WebSocketClient layout, public CF routes and module ownership.
//! No SDK/foreign fixture bytes are copied into this suite.

use ibcmd_cf::payload::{PayloadEncoding, encode_payload};
use ibcmd_core::limits::ResourceLimits;
use ibcmd_metadata_model::metadata_model::objects::parts::Compat;
use ibcmd_rs::{
    compiler::families::assets::{SourceAssetCodec, SourceAssetRegistry},
    metadata_model::{
        DescriptorContext,
        brace::{Brace, parse_row, serialize_row},
        common::Header,
        compile_descriptor,
        export::{
            ExportContext, NameIndex, configuration_objects, export_descriptor,
            names::{root_kinds, root_members},
            object_names,
        },
        index::{ConfigIndex, ObjectEntry},
        root::{ConfigurationFacts, ConfigurationShape, root_row, section_class_ids, version_row},
        xml::MetadataXml,
    },
    module_blob::{pack_module_blob_bytes_base_free, unpack_module_blob_text},
};
use ibcmd_schema::websocket_client::WebSocketClientLayout as Layout;
use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15_to_vec};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

const CONFIG: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const CLIENT: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
const MODULE: &[u8] = b"\xef\xbb\xbf// Public cleanroom module witness.\r\nProcedure SocketWitness() Export\r\nEndProcedure\r\n";

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "ibcmd-websocket-{}-{nonce}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct WebSocketClient {
    header: Header,
    predefined: bool,
    auto_connect: bool,
    server_url: String,
    user: String,
    password: String,
    headers: Vec<(String, String)>,
    use_os_proxy: bool,
    use_os_authentication: bool,
    timeout: u64,
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

impl WebSocketClient {
    fn to_xml_doc(&self, version: &str) -> String {
        let mut out = String::new();
        out.push_str("\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n");
        let pal = if version != "2.20" {
            "xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\" "
        } else {
            ""
        };
        out.push_str(&format!(
            "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" {pal}xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"{version}\">\r\n"
        ));
        out.push_str(&format!(
            "\t<WebSocketClient uuid=\"{}\">\r\n",
            self.header.uuid
        ));
        out.push_str("\t\t<Properties>\r\n");
        out.push_str(&format!(
            "\t\t\t<Name>{}</Name>\r\n",
            escape_xml(&self.header.name)
        ));
        if self.header.synonym.is_empty() {
            out.push_str("\t\t\t<Synonym/>\r\n");
        } else {
            out.push_str("\t\t\t<Synonym>\r\n");
            for (lang, content) in &self.header.synonym {
                out.push_str("\t\t\t\t<v8:item>\r\n");
                out.push_str(&format!(
                    "\t\t\t\t\t<v8:lang>{}</v8:lang>\r\n",
                    escape_xml(lang)
                ));
                out.push_str(&format!(
                    "\t\t\t\t\t<v8:content>{}</v8:content>\r\n",
                    escape_xml(content)
                ));
                out.push_str("\t\t\t\t</v8:item>\r\n");
            }
            out.push_str("\t\t\t</Synonym>\r\n");
        }
        if self.header.comment.is_empty() {
            out.push_str("\t\t\t<Comment/>\r\n");
        } else {
            out.push_str(&format!(
                "\t\t\t<Comment>{}</Comment>\r\n",
                escape_xml(&self.header.comment)
            ));
        }
        out.push_str(&format!(
            "\t\t\t<Predefined>{}</Predefined>\r\n",
            self.predefined
        ));
        out.push_str(&format!(
            "\t\t\t<AutoConnect>{}</AutoConnect>\r\n",
            self.auto_connect
        ));
        out.push_str(&format!(
            "\t\t\t<ServerURL>{}</ServerURL>\r\n",
            escape_xml(&self.server_url)
        ));
        out.push_str(&format!(
            "\t\t\t<User>{}</User>\r\n",
            escape_xml(&self.user)
        ));
        out.push_str(&format!(
            "\t\t\t<Password>{}</Password>\r\n",
            escape_xml(&self.password)
        ));
        if self.headers.is_empty() {
            out.push_str("\t\t\t<Headers xsi:type=\"xr:ValueList\"/>\r\n");
        } else {
            out.push_str("\t\t\t<Headers xsi:type=\"xr:ValueList\">\r\n");
            for (key, value) in &self.headers {
                out.push_str("\t\t\t\t<xr:Item>\r\n");
                out.push_str("\t\t\t\t\t<xr:Presentation/>\r\n");
                out.push_str("\t\t\t\t\t<xr:CheckState>0</xr:CheckState>\r\n");
                out.push_str("\t\t\t\t\t<xr:Value xsi:type=\"v8:KeyAndValue\">\r\n");
                out.push_str(&format!(
                    "\t\t\t\t\t\t<v8:Key xsi:type=\"xs:string\">{}</v8:Key>\r\n",
                    escape_xml(key)
                ));
                out.push_str(&format!(
                    "\t\t\t\t\t\t<v8:Value xsi:type=\"xs:string\">{}</v8:Value>\r\n",
                    escape_xml(value)
                ));
                out.push_str("\t\t\t\t\t</xr:Value>\r\n");
                out.push_str("\t\t\t\t</xr:Item>\r\n");
            }
            out.push_str("\t\t\t</Headers>\r\n");
        }
        out.push_str(&format!(
            "\t\t\t<UseOSProxy>{}</UseOSProxy>\r\n",
            self.use_os_proxy
        ));
        out.push_str(&format!(
            "\t\t\t<UseOSAuthentication>{}</UseOSAuthentication>\r\n",
            self.use_os_authentication
        ));
        out.push_str(&format!("\t\t\t<Timeout>{}</Timeout>\r\n", self.timeout));
        out.push_str("\t\t</Properties>\r\n");
        out.push_str("\t</WebSocketClient>\r\n");
        out.push_str("</MetaDataObject>");
        out
    }

    fn to_brace(&self) -> Brace {
        let xml = self.to_xml_doc("2.20");
        let context = DescriptorContext::standalone("2.20");
        let bytes = compile_descriptor(
            Layout::KIND,
            Path::new("WebSocketClients/SocketWitness.xml"),
            xml.as_bytes(),
            &context,
        )
        .unwrap();
        parse_row(&bytes).unwrap()
    }

    fn from_brace(row: &Brace) -> anyhow::Result<Self> {
        let context = ExportContext {
            names: NameIndex::default(),
            version: "2.20".to_owned(),
            compat: Compat(8, 3, 27),
        };
        let xml = export_descriptor(Layout::KIND, &serialize_row(row), &context)?;
        let parsed = MetadataXml::parse(xml.as_bytes())?;
        let obj = parsed.object()?;
        let props = obj
            .child("Properties")
            .ok_or_else(|| anyhow::anyhow!("WebSocketClient missing Properties"))?;
        let synonym = props
            .child("Synonym")
            .map(|syn| {
                syn.children
                    .iter()
                    .filter(|c| c.name == "item")
                    .map(|item| {
                        (
                            item.child_text("lang").unwrap_or_default().to_owned(),
                            item.child_text("content").unwrap_or_default().to_owned(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let headers = props
            .child("Headers")
            .map(|h| {
                h.children
                    .iter()
                    .filter(|c| c.name == "Item")
                    .map(|item| {
                        let kv = item.child("Value").expect("xr:Value");
                        (
                            kv.child_text("Key").unwrap_or_default().to_owned(),
                            kv.child_text("Value").unwrap_or_default().to_owned(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(Self {
            header: Header {
                uuid: obj.attr("uuid").unwrap_or_default().to_owned(),
                name: props.child_text("Name").unwrap_or_default().to_owned(),
                synonym,
                comment: props.child_text("Comment").unwrap_or_default().to_owned(),
            },
            predefined: props.child_text("Predefined") == Some("true"),
            auto_connect: props.child_text("AutoConnect") == Some("true"),
            server_url: props.child_text("ServerURL").unwrap_or_default().to_owned(),
            user: props.child_text("User").unwrap_or_default().to_owned(),
            password: props.child_text("Password").unwrap_or_default().to_owned(),
            headers,
            use_os_proxy: props.child_text("UseOSProxy") == Some("true"),
            use_os_authentication: props.child_text("UseOSAuthentication") == Some("true"),
            timeout: props
                .child_text("Timeout")
                .unwrap_or("0")
                .parse()
                .unwrap_or(0),
        })
    }
}

fn client() -> WebSocketClient {
    WebSocketClient {
        header: Header {
            uuid: CLIENT.into(),
            name: "SocketWitness".into(),
            synonym: vec![("ru".into(), "Клиент \"связи\"".into())],
            comment: "cleanroom".into(),
        },
        predefined: false,
        auto_connect: true,
        server_url: "wss://example.invalid/socket".into(),
        user: "public-user".into(),
        password: "PUBLIC-NONSECRET".into(),
        headers: vec![
            ("X-A".into(), "A&B<typed>".into()),
            ("X-B".into(), "quoted \"value\"".into()),
        ],
        use_os_proxy: true,
        use_os_authentication: false,
        timeout: 47,
    }
}

fn recompile(xml: &str, version: &str) -> anyhow::Result<Brace> {
    let scratch = Scratch::new();
    let path = scratch.0.join("WebSocketClients/SocketWitness.xml");
    fs::create_dir(path.parent().unwrap())?;
    fs::write(&path, xml)?;
    let context = DescriptorContext::new(&scratch.0, version)?;
    parse_row(&compile_descriptor(
        Layout::KIND,
        &path,
        xml.as_bytes(),
        &context,
    )?)
}

#[test]
fn websocket_all_boolean_slots_and_authored_pairs_roundtrip_both_profiles() {
    for version in ["2.20", "2.21"] {
        for bits in 0..16 {
            let mut value = client();
            value.predefined = bits & 1 != 0;
            value.auto_connect = bits & 2 != 0;
            value.use_os_proxy = bits & 4 != 0;
            value.use_os_authentication = bits & 8 != 0;
            let row = value.to_brace();
            let fields = row.at(&[1]).unwrap().as_list().unwrap();
            for (index, flag) in [
                (2, value.predefined),
                (7, value.use_os_proxy),
                (8, value.use_os_authentication),
                (10, value.auto_connect),
            ] {
                assert_eq!(fields[index], Brace::flag(flag));
            }
            assert_eq!(fields[3], Brace::str("wss://example.invalid/socket"));
            assert_eq!(fields[4], Brace::str("public-user"));
            assert_eq!(fields[5], Brace::str("PUBLIC-NONSECRET"));
            assert_eq!(fields[9], Brace::num(47));
            assert_eq!(WebSocketClient::from_brace(&row).unwrap(), value);
            let xml = value.to_xml_doc(version);
            assert!(xml.contains("<xr:Item>"));
            assert!(xml.contains("xsi:type=\"v8:KeyAndValue\""));
            assert!(xml.contains("A&amp;B&lt;typed&gt;"));
            assert_eq!(recompile(&xml, version).unwrap(), row);
            assert_eq!(
                object_names(Layout::KIND, &row).unwrap().full_name,
                "WebSocketClient.SocketWitness"
            );
        }
    }
}

#[test]
fn websocket_empty_pairs_duplicate_keys_and_integer_range_are_not_capped() {
    for version in ["2.20", "2.21"] {
        for timeout in [0u64, 30, i64::MAX as u64, u64::MAX] {
            for headers in [
                Vec::new(),
                vec![
                    (String::new(), String::new()),
                    ("X".into(), "one".into()),
                    ("X".into(), "two".into()),
                ],
            ] {
                let mut value = client();
                value.headers = headers;
                value.timeout = timeout;
                let row = value.to_brace();
                let xml = value.to_xml_doc(version);
                assert_eq!(recompile(&xml, version).unwrap(), row);
            }
        }
    }
}

#[test]
fn websocket_malformed_native_shapes_counts_and_flags_are_refused() {
    let good = client().to_brace();
    for path in [
        vec![0],
        vec![2],
        vec![1, 0],
        vec![1, 2],
        vec![1, 7],
        vec![1, 8],
        vec![1, 10],
        vec![1, 6, 0],
    ] {
        let mut bad = good.clone();
        let mut node = &mut bad;
        for index in &path[..path.len() - 1] {
            node = &mut node.as_list_mut().unwrap()[*index];
        }
        node.as_list_mut().unwrap()[*path.last().unwrap()] = Brace::num(9);
        let error = WebSocketClient::from_brace(&bad).unwrap_err();
        assert!(format!("{error:#}").contains("WebSocketClient"));
    }
    let mut bad = good.clone();
    bad.as_list_mut().unwrap().push(Brace::num(0));
    assert!(WebSocketClient::from_brace(&bad).is_err());
    let mut bad = good.clone();
    bad.as_list_mut().unwrap()[1].as_list_mut().unwrap().pop();
    assert!(WebSocketClient::from_brace(&bad).is_err());
    let mut bad = good;
    bad.as_list_mut().unwrap()[1].as_list_mut().unwrap()[6]
        .as_list_mut()
        .unwrap()[1] = Brace::num(1);
    assert!(WebSocketClient::from_brace(&bad).is_err());
}

#[test]
fn websocket_unsupported_headers_are_refused_instead_of_dropped() {
    let xml = client().to_xml_doc("2.20");
    for bad in [
        xml.replace(
            "<xr:CheckState>0</xr:CheckState>",
            "<xr:CheckState>1</xr:CheckState>",
        ),
        xml.replace("xsi:type=\"v8:KeyAndValue\"", "xsi:type=\"xs:string\""),
        xml.replace("xsi:type=\"xs:string\"", "xsi:type=\"xs:integer\""),
        xml.replace(
            "<xr:Presentation/>",
            "<xr:Presentation>lost text</xr:Presentation>",
        ),
        xml.replace(
            "</Properties>",
            "<UnknownProperty>must not disappear</UnknownProperty></Properties>",
        ),
    ] {
        assert!(recompile(&bad, "2.20").is_err());
    }
}

#[test]
fn websocket_headers_resolve_namespace_aliases_and_local_bindings_before_compilation() {
    for version in ["2.20", "2.21"] {
        let xml = client().to_xml_doc(version);
        let aliases = xml
            .replace("xr:", "r:")
            .replace("xmlns:xr=", "xmlns:r=")
            .replace("v8:", "d:")
            .replace("xmlns:v8=", "xmlns:d=")
            .replace("xs:", "s:")
            .replace("xmlns:xs=", "xmlns:s=")
            .replace("xsi:", "i:")
            .replace("xmlns:xsi=", "xmlns:i=");
        assert_eq!(recompile(&aliases, version).unwrap(), client().to_brace());
        let localized = xml
            .replace(
                "<xr:Item>",
                "<r:Item xmlns:r=\"http://v8.1c.ru/8.3/xcf/readable\">",
            )
            .replace("</xr:Item>", "</r:Item>");
        assert_eq!(recompile(&localized, version).unwrap(), client().to_brace());
        for bad in [
            xml.replace("http://v8.1c.ru/8.3/xcf/readable", "urn:wrong-readable"),
            xml.replace(
                "http://www.w3.org/2001/XMLSchema-instance",
                "urn:wrong-instance",
            ),
            xml.replace("<xr:Item>", "<xr:Item xmlns:xr=\"urn:wrong-local\">"),
            xml.replace("xsi:type=", "type="),
            xml.replace("<v8:Key ", "<xr:Key ")
                .replace("</v8:Key>", "</xr:Key>"),
            xml.replace("<Headers xsi:type=\"xr:ValueList\">", "<Headers>"),
        ] {
            assert!(
                recompile(&bad, version).is_err(),
                "namespace/type admission must refuse {bad}"
            );
        }
    }
}

fn archive(value: &WebSocketClient, with_module: bool) -> Vec<u8> {
    archive_with_row(value.to_brace(), with_module)
}

fn archive_with_row(row: Brace, with_module: bool) -> Vec<u8> {
    let mut index = ConfigIndex::default();
    let full_name = format!("{}.{}", Layout::KIND, Layout::KIND);
    index
        .objects_by_uuid
        .insert(CLIENT.to_owned(), full_name.clone());
    index.objects.insert(
        full_name.clone(),
        ObjectEntry {
            kind: Layout::KIND.to_owned(),
            name: Layout::KIND.to_owned(),
            uuid: CLIENT.to_owned(),
            full_name,
            path: PathBuf::from(format!("{}/{}.xml", Layout::FOLDER, Layout::KIND)),
        },
    );
    let mut internal = String::new();
    for (i, class) in section_class_ids().into_iter().enumerate() {
        internal.push_str(&format!(
            "<xr:ContainedObject><xr:ClassId>{class}</xr:ClassId><xr:ObjectId>10000000-0000-4000-8000-0000000001{:02x}</xr:ObjectId></xr:ContainedObject>",
            i + 1
        ));
    }
    let child_xml = format!("<{}>{}</{}>", Layout::KIND, Layout::KIND, Layout::KIND);
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" xmlns:app=\"http://v8.1c.ru/8.2/managed-application/core\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\
         <Configuration uuid=\"{CONFIG}\"><InternalInfo>{internal}</InternalInfo><Properties>\
         <Name>SocketConfiguration</Name><Synonym/><Comment/><NamePrefix/><ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode>\
         <DefaultRunMode>ManagedApplication</DefaultRunMode><UsePurposes><v8:Value xsi:type=\"app:ApplicationUsePurpose\">PlatformApplication</v8:Value></UsePurposes>\
         <ScriptVariant>Russian</ScriptVariant><DefaultRoles/><Vendor/><Version/><UpdateCatalogAddress/><IncludeHelpInContents>false</IncludeHelpInContents>\
         <UseManagedFormInOrdinaryApplication>false</UseManagedFormInOrdinaryApplication><UseOrdinaryFormInManagedApplication>false</UseOrdinaryFormInManagedApplication>\
         <AdditionalFullTextSearchDictionaries/><CommonSettingsStorage/><ReportsUserSettingsStorage/><ReportsVariantsStorage/><FormDataSettingsStorage/>\
         <DynamicListsUserSettingsStorage/><URLExternalDataStorage/><Content/><DefaultReportForm/><DefaultReportVariantForm/><DefaultReportSettingsForm/>\
         <DefaultReportAppearanceTemplate/><DefaultDynamicListSettingsForm/><DefaultSearchForm/><DefaultDataHistoryChangeHistoryForm/>\
         <DefaultDataHistoryVersionDataForm/><DefaultDataHistoryVersionDifferencesForm/><DefaultCollaborationSystemUsersChoiceForm/>\
         <RequiredMobileApplicationPermissions/><StandaloneConfigurationRestrictionRoles/><MobileApplicationURLs/>\
         <AllowedIncomingShareRequestTypes/><MainClientApplicationWindowMode>Normal</MainClientApplicationWindowMode><DefaultInterface/><DefaultStyle/>\
         <DefaultLanguage/><BriefInformation/><DetailedInformation/><Copyright/><VendorInformationAddress/><ConfigurationInformationAddress/>\
         <DataLockControlMode>Managed</DataLockControlMode><ObjectAutonumerationMode>NotAutoFree</ObjectAutonumerationMode><ModalityUseMode>DontUse</ModalityUseMode>\
         <SynchronousPlatformExtensionAndAddInCallUseMode>DontUse</SynchronousPlatformExtensionAndAddInCallUseMode><InterfaceCompatibilityMode>Taxi</InterfaceCompatibilityMode>\
         <DatabaseTablespacesUseMode>DontUse</DatabaseTablespacesUseMode><CompatibilityMode>Version8_3_27</CompatibilityMode><DefaultConstantsForm/>\
         </Properties><ChildObjects>{child_xml}</ChildObjects></Configuration></MetaDataObject>"
    );
    let context = DescriptorContext {
        root: PathBuf::from("."),
        index,
        source: ibcmd_metadata_blob::MetadataSourceContext::new(PathBuf::from(".")),
        version: "2.20".into(),
    };
    let config_plain = compile_descriptor(
        "Configuration",
        Path::new("Configuration.xml"),
        xml.as_bytes(),
        &context,
    )
    .unwrap();
    let facts = ConfigurationFacts {
        uuid: CONFIG.to_owned(),
        compatibility: 80327,
        shape: ConfigurationShape::V68,
        features: Vec::new(),
    };
    let mut elements = [
        ("root", root_row(&facts)),
        ("version", version_row(&facts).unwrap()),
        (CONFIG, config_plain),
    ]
    .into_iter()
    .map(|(entry_name, plain)| {
        Format15Element::named(
            entry_name,
            Some(
                encode_payload(
                    PayloadEncoding::RawDeflate,
                    &plain,
                    ResourceLimits::default(),
                )
                .unwrap(),
            ),
        )
    })
    .collect::<Vec<_>>();
    let bytes = serialize_row(&row);
    elements.push(Format15Element::named(
        CLIENT,
        Some(
            encode_payload(
                PayloadEncoding::RawDeflate,
                &bytes,
                ResourceLimits::default(),
            )
            .unwrap(),
        ),
    ));
    if with_module {
        elements.push(Format15Element::named(
            &format!("{CLIENT}.0"),
            Some(pack_module_blob_bytes_base_free(MODULE, None).unwrap().blob),
        ));
    }
    write_format15_to_vec(&Format15Document::new(7, elements)).unwrap()
}

fn report(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["ok"], true, "{report}");
    report
}
fn export(cf: &Path, target: &Path, version: &str) -> Value {
    let result = report(
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["cf", "export"])
            .arg(cf)
            .arg(target)
            .args(["--source-version", version])
            .env("PATH", "")
            .output()
            .unwrap(),
    );
    // The public compatibility route accounts for structural entries which
    // are not metadata decoders. Strict export deliberately refuses them.
    let storage = &result["export"]["storage"];
    assert_eq!(storage["failed"], 0, "{result}");
    let entries = storage["entries"].as_array().unwrap();
    let opaque: Vec<_> = entries
        .iter()
        .filter(|entry| entry["disposition"] == "opaque")
        .collect();
    assert_eq!(storage["opaque"].as_u64().unwrap(), opaque.len() as u64);
    for entry in opaque {
        assert!(
            matches!(
                entry["logical_name"].as_str(),
                Some("root" | "version" | "versions")
            ),
            "unexpected undecoded metadata: {entry}"
        );
    }
    assert!(
        entries
            .iter()
            .any(|entry| { entry["logical_key"] == CLIENT && entry["disposition"] == "supported" }),
        "WebSocketClient must be decoded: {result}"
    );
    result
}

#[test]
fn websocket_public_base_free_cf_routes_keep_owner_headers_and_module_both_profiles() {
    let route = SourceAssetRegistry
        .route_by_suffix(Layout::KIND, ".0")
        .unwrap();
    assert_eq!(route.codec(), SourceAssetCodec::Module);
    assert_eq!(route.relative_path(), "Ext/Module.bsl");
    for version in ["2.20", "2.21"] {
        for with_module in [false, true] {
            let scratch = Scratch::new();
            let first = scratch.0.join("first.cf");
            fs::write(&first, archive(&client(), with_module)).unwrap();
            let source = scratch.0.join("source");
            let r = export(&first, &source, version);
            assert_eq!(r["export"]["storage"]["failed"], 0, "{r}");
            let configuration = fs::read_to_string(source.join("Configuration.xml")).unwrap();
            assert!(
                configuration.contains("<WebSocketClient>SocketWitness</WebSocketClient>"),
                "{configuration}"
            );
            let ws = source.join("WebSocketClients/SocketWitness.xml");
            let expected = fs::read(&ws).unwrap();
            let decoded = recompile(std::str::from_utf8(&expected).unwrap(), version).unwrap();
            assert_eq!(decoded, client().to_brace());
            let module = source.join("WebSocketClients/SocketWitness/Ext/Module.bsl");
            if with_module {
                assert_eq!(fs::read(&module).unwrap(), MODULE);
            } else {
                assert!(!module.exists());
            }
            let rebuilt = scratch.0.join("rebuilt.cf");
            report(
                Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
                    .args(["cf", "bootstrap"])
                    .arg(&source)
                    .arg(&rebuilt)
                    .args(["--base-free", "--source-version", version])
                    .env("PATH", "")
                    .output()
                    .unwrap(),
            );
            for target_version in ["2.20", "2.21"] {
                let output = scratch.0.join(format!("export-{target_version}"));
                export(&rebuilt, &output, target_version);
                assert_eq!(
                    recompile(
                        &fs::read_to_string(output.join("WebSocketClients/SocketWitness.xml"))
                            .unwrap(),
                        target_version
                    )
                    .unwrap(),
                    decoded
                );
                if with_module {
                    assert_eq!(
                        fs::read(output.join("WebSocketClients/SocketWitness/Ext/Module.bsl"))
                            .unwrap(),
                        MODULE
                    );
                } else {
                    assert!(
                        !output
                            .join("WebSocketClients/SocketWitness/Ext/Module.bsl")
                            .exists()
                    );
                }
            }
        }
    }
}

#[test]
fn websocket_root_family_uses_existing_seven_groups_and_canonical_uuid() {
    let scratch = Scratch::new();
    let archive = archive(&client(), false);
    let cf = scratch.0.join("root.cf");
    fs::write(&cf, archive).unwrap();
    let output = scratch.0.join("xml");
    export(&cf, &output, "2.20");
    let configuration = fs::read_to_string(output.join("Configuration.xml")).unwrap();
    let context = DescriptorContext::new(&output, "2.20").unwrap();
    let bytes = compile_descriptor(
        "Configuration",
        &output.join("Configuration.xml"),
        configuration.as_bytes(),
        &context,
    )
    .unwrap();
    let row = parse_row(&bytes).unwrap();
    assert_eq!(row.at(&[2]), Some(&Brace::num(7)));
    let family = row.at(&[3, 1, 23]).unwrap().as_list().unwrap();
    assert_eq!(
        family,
        [
            Brace::atom(Layout::FAMILY_UUID),
            Brace::num(1),
            Brace::uuid(CLIENT)
        ]
    );
    assert!(
        configuration_objects(&row)
            .unwrap()
            .contains(&(Layout::KIND.into(), CLIENT.into()))
    );
    // The model plan's name reader has its own root-class projection. Check
    // this route too: legacy family inference can otherwise mask omissions.
    assert_eq!(root_kinds(&row).get(CLIENT), Some(&Layout::KIND));
    assert_eq!(root_members(&row), [(Layout::KIND, CLIENT.into())]);
    // The module codec stores the exact source bytes, not a guessed encoding.
    assert_eq!(
        unpack_module_blob_text(&pack_module_blob_bytes_base_free(MODULE, None).unwrap().blob)
            .unwrap(),
        MODULE
    );
}

#[test]
fn websocket_current_xml_edits_and_module_body_survive_base_free_rebuild() {
    for version in ["2.20", "2.21"] {
        let scratch = Scratch::new();
        let first = scratch.0.join("first.cf");
        fs::write(&first, archive(&client(), true)).unwrap();
        let source = scratch.0.join("source");
        export(&first, &source, version);
        let mut current = client();
        current.predefined = true;
        current.auto_connect = false;
        current.use_os_proxy = false;
        current.use_os_authentication = true;
        current.timeout = 79;
        current.server_url = "wss://example.invalid/edited".into();
        current.user = "edited-public-user".into();
        current.password = "PUBLIC-NONSECRET-EDIT".into();
        current.headers.reverse();
        current.headers.push(("X-C".into(), "edited&value".into()));
        fs::write(
            source.join("WebSocketClients/SocketWitness.xml"),
            current.to_xml_doc(version),
        )
        .unwrap();
        let edited_module = b"\xef\xbb\xbf// Edited cleanroom module.\r\nProcedure CurrentSocket() Export\r\nEndProcedure\r\n";
        fs::write(
            source.join("WebSocketClients/SocketWitness/Ext/Module.bsl"),
            edited_module,
        )
        .unwrap();
        let rebuilt = scratch.0.join("rebuilt.cf");
        report(
            Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
                .args(["cf", "bootstrap"])
                .arg(&source)
                .arg(&rebuilt)
                .args(["--base-free", "--source-version", version])
                .env("PATH", "")
                .output()
                .unwrap(),
        );
        let output = scratch.0.join("output");
        export(&rebuilt, &output, version);
        assert_eq!(
            recompile(
                &fs::read_to_string(output.join("WebSocketClients/SocketWitness.xml")).unwrap(),
                version
            )
            .unwrap(),
            current.to_brace()
        );
        assert_eq!(
            fs::read(output.join("WebSocketClients/SocketWitness/Ext/Module.bsl")).unwrap(),
            edited_module
        );
        let extracted = scratch.0.join("module-entry");
        report(
            Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
                .args(["cf", "extract"])
                .arg(&rebuilt)
                .arg(format!("{CLIENT}.0"))
                .arg(&extracted)
                .env("PATH", "")
                .output()
                .unwrap(),
        );
        assert_eq!(
            unpack_module_blob_text(&fs::read(extracted.join("packed.bin")).unwrap()).unwrap(),
            edited_module
        );
    }
}

#[test]
fn websocket_declared_malformed_descriptor_does_not_become_form_or_partial_xml() {
    for version in ["2.20", "2.21"] {
        let scratch = Scratch::new();
        let mut row = client().to_brace();
        row.as_list_mut().unwrap()[1].as_list_mut().unwrap()[6]
            .as_list_mut()
            .unwrap()[0] = Brace::num(3);
        let cf = scratch.0.join("bad.cf");
        fs::write(&cf, archive_with_row(row, false)).unwrap();
        let output = scratch.0.join("output");
        let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["cf", "export"])
            .arg(&cf)
            .arg(&output)
            .args(["--source-version", version, "--fail-on-opaque"])
            .env("PATH", "")
            .output()
            .unwrap();
        assert!(!result.status.success());
        if !result.stdout.is_empty() {
            let status: Value = serde_json::from_slice(&result.stdout).unwrap();
            assert_eq!(status["ok"], false, "{status}");
        }
        let diagnostics = format!(
            "{} {}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(diagnostics.contains("WebSocketClient"), "{diagnostics}");
        assert!(!output.join("WebSocketClients/SocketWitness.xml").exists());
        assert!(!output.join("Forms/SocketWitness.xml").exists());
        assert!(!output.join("ConfigDumpInfo.xml").exists());
    }
}
