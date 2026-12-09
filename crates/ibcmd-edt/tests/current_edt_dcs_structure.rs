//! Current DCS body framing: the canonical IR body is the platform Designer/CF spelling
//! (structural line breaks CRLF, TEXT-node line breaks LF; attribute values and lone CRs are
//! data). The installed EDT 2026.2.2 writer exports every line break as CRLF, so the writer
//! undoes exactly that convention and a pure bare-LF source keeps its own spelling.
use morph1c_core::ir::{MetadataObject, ObjectKind, PropertyValue, Token, Uuid};
use morph1c_core::spec::metadata::report_template_ref::F_TEMPLATE_TYPE;
use morph1c_pipeline::{Format, attach_dcs_bodies, write_dcs_bodies};

/// A schema body in the installed EDT CRLF export framing.
const SOURCE_CRLF: &[u8] = b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<DataCompositionSchema xmlns=\"http://v8.1c.ru/8.1/data-composition-system/schema\">\r\n\t<query>SELECT\r\n\tA</query>\r\n\t<caption>Caption</caption>\r\n</DataCompositionSchema>";

/// The same document with every line break as a bare LF (current-EDT framing).
fn source_lf() -> Vec<u8> {
    String::from_utf8(SOURCE_CRLF.to_vec())
        .unwrap()
        .replace("\r\n", "\n")
        .into_bytes()
}

/// Canonical IR spelling: structural CRLF, TEXT-node LF.
fn canonical() -> Vec<u8> {
    String::from_utf8(SOURCE_CRLF.to_vec())
        .unwrap()
        .replace("SELECT\r\n", "SELECT\n")
        .into_bytes()
}

fn owner(common: bool) -> MetadataObject {
    let mut t = MetadataObject::new(
        ObjectKind::new(if common {
            "CommonTemplate"
        } else {
            "Report.TemplateRef"
        }),
        "Schema",
        Uuid([0x35; 16]),
    );
    t.properties.push((
        F_TEMPLATE_TYPE,
        PropertyValue::Enum(Token::new("DataCompositionSchema")),
    ));
    if common {
        t
    } else {
        let mut p = MetadataObject::new(ObjectKind::new("Report"), "Case", Uuid([0x36; 16]));
        p.children.push(t);
        p
    }
}
fn template_owner(obj: &MetadataObject, common: bool) -> &MetadataObject {
    if common { obj } else { &obj.children[0] }
}

fn scratch(prefix: &str) -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix(prefix)
        .disable_cleanup(keep_fixtures())
        .tempdir()
        .unwrap()
}

/// The EDT writer restores CRLF for an ordinary source, a pure bare-LF source keeps its own
/// framing byte-for-byte, and the Designer dump of the same configuration is bare LF.
#[test]
fn current_dcs_framing_round_trips_both_edt_spellings_and_writes_designer_lf() {
    let lf = source_lf();
    let canonical = canonical();
    let designer = String::from_utf8(canonical.clone())
        .unwrap()
        .replace("\r\n", "\n")
        .into_bytes();
    assert_eq!(designer, lf);
    for common in [false, true] {
        for (source, source_edt_lf) in [(&SOURCE_CRLF[..], false), (lf.as_slice(), true)] {
            let owner_dir = scratch("ibcmd-dcs-structure-");
            let root = owner_dir.path();
            let anchor = root.join("input/Case.mdo");
            let relative = if common {
                "Template.dcs"
            } else {
                "Templates/Schema/Template.dcs"
            };
            let input = anchor.parent().unwrap().join(relative);
            std::fs::create_dir_all(input.parent().unwrap()).unwrap();
            std::fs::write(&input, source).unwrap();
            let mut obj = owner(common);
            attach_dcs_bodies(Format::Edt, &anchor, &mut obj).unwrap();
            let attached = template_owner(&obj, common);
            assert_eq!(
                attached.source_dcs_edt_lf, source_edt_lf,
                "{relative}: the source-only LF facet is exactly the source framing"
            );
            assert_eq!(
                attached.templates[0].body.as_deref(),
                Some(canonical.as_slice()),
                "{relative}: canonical body is the platform Designer/CF spelling"
            );

            let target = root.join("same/Case.mdo");
            write_dcs_bodies(Format::Edt, &target, &obj).unwrap();
            assert_eq!(
                std::fs::read(target.parent().unwrap().join(relative)).unwrap(),
                source,
                "{relative}: EDT write reproduces the source framing"
            );

            let native = root.join("native/Case.xml");
            write_dcs_bodies(Format::Designer, &native, &obj).unwrap();
            let native_rel = if common {
                "Case/Ext/Template.xml"
            } else {
                "Case/Templates/Schema/Ext/Template.xml"
            };
            let bytes = std::fs::read(native.parent().unwrap().join(native_rel)).unwrap();
            assert_eq!(&bytes[..3], b"\xef\xbb\xbf");
            assert_eq!(
                &bytes[3..],
                designer.as_slice(),
                "{relative}: the Designer dump is bare LF (parity reference)"
            );
            assert_eq!(std::fs::read(&input).unwrap(), source);
        }
    }
}

/// A Designer-source schema body is attached verbatim and written back verbatim (BOM kept);
/// the EDT write applies the CRLF export convention.
#[test]
fn designer_dcs_body_is_attached_and_written_verbatim() {
    let canonical = canonical();
    let owner_dir = scratch("ibcmd-dcs-legacy-");
    let root = owner_dir.path();
    let mut obj = owner(true);
    let path = root.join("in/Case.xml");
    let body_path = root.join("in/Case/Ext/Template.xml");
    std::fs::create_dir_all(body_path.parent().unwrap()).unwrap();
    let mut raw = b"\xef\xbb\xbf".to_vec();
    raw.extend_from_slice(&canonical);
    std::fs::write(&body_path, &raw).unwrap();
    attach_dcs_bodies(Format::Designer, &path, &mut obj).unwrap();
    assert!(!obj.source_dcs_edt_lf);
    assert_eq!(obj.templates[0].body.as_deref(), Some(canonical.as_slice()));
    write_dcs_bodies(Format::Designer, &root.join("out/Case.xml"), &obj).unwrap();
    let mut native = b"\xef\xbb\xbf".to_vec();
    native.extend_from_slice(
        &String::from_utf8(canonical.clone())
            .unwrap()
            .replace("\r\n", "\n")
            .into_bytes(),
    );
    assert_eq!(
        std::fs::read(root.join("out/Case/Ext/Template.xml")).unwrap(),
        native
    );
    write_dcs_bodies(Format::Edt, &root.join("edt/Case.mdo"), &obj).unwrap();
    assert_eq!(
        std::fs::read(root.join("edt/Template.dcs")).unwrap(),
        SOURCE_CRLF
    );
}

/// A lone CR inside a text node is DATA, not a line ending: it survives both projections,
/// while the surrounding structural breaks follow the target framing.
#[test]
fn lone_cr_data_survives_framing() {
    let source = String::from_utf8(SOURCE_CRLF.to_vec())
        .unwrap()
        .replace("<query>", "<query marker=\"lone\rcr\">");
    let owner_dir = scratch("ibcmd-dcs-boundaries-");
    let root = owner_dir.path();
    let anchor = root.join("input/Case.mdo");
    let input = root.join("input/Template.dcs");
    std::fs::create_dir_all(input.parent().unwrap()).unwrap();
    std::fs::write(&input, source.as_bytes()).unwrap();
    let mut obj = owner(true);
    attach_dcs_bodies(Format::Edt, &anchor, &mut obj).unwrap();
    assert!(!obj.source_dcs_edt_lf);
    let body = obj.templates[0].body.as_ref().unwrap();
    assert!(
        body.windows(b"marker=\"lone\rcr\">".len())
            .any(|w| w == b"marker=\"lone\rcr\">"),
        "an attribute value's lone CR is data and stays verbatim"
    );
    write_dcs_bodies(Format::Edt, &root.join("same/Case.mdo"), &obj).unwrap();
    assert_eq!(
        std::fs::read(root.join("same/Template.dcs")).unwrap(),
        source.as_bytes()
    );
    assert_eq!(std::fs::read(&input).unwrap(), source.as_bytes());
}

/// Whether the fixtures are kept for debugging: `IBCMD_TEST_KEEP_FIXTURES=1`.
fn keep_fixtures() -> bool {
    std::env::var_os("IBCMD_TEST_KEEP_FIXTURES").is_some_and(|value| value == "1")
}
