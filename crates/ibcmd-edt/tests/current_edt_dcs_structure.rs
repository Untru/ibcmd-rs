//! Current DCS body framing: the canonical IR body is the platform's LF-framed Designer/CF
//! spelling; the installed EDT 2026.2.2 exports every line break as CRLF, and a current bare-LF
//! source keeps that source-only framing on a same-dialect write. The Designer dump of the same
//! configuration (the parity reference tree) is bare LF.
use morph1c_core::ir::{MetadataObject, ObjectKind, PropertyValue, Token, Uuid};
use morph1c_core::spec::metadata::report_template_ref::F_TEMPLATE_TYPE;
use morph1c_pipeline::{Format, attach_dcs_bodies, write_dcs_bodies};

/// A schema body in the installed EDT CRLF export framing.
const SOURCE_CRLF: &[u8] = b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<DataCompositionSchema xmlns=\"http://v8.1c.ru/8.1/data-composition-system/schema\">\r\n\t<query>SELECT\r\n\tA</query>\r\n\t<caption><![CDATA[C\r\nD]]></caption>\r\n</DataCompositionSchema>";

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

/// The canonical IR body is the LF spelling; the EDT writer restores CRLF for an ordinary
/// source and the bare-LF source keeps its own framing byte-for-byte.
#[test]
fn current_dcs_framing_round_trips_both_edt_spellings_and_writes_designer_lf() {
    let lf = String::from_utf8(SOURCE_CRLF.to_vec())
        .unwrap()
        .replace("\r\n", "\n")
        .into_bytes();
    assert!(!lf.contains(&b'\r'));
    for common in [false, true] {
        for (source, source_edt_lf, edt) in [
            (SOURCE_CRLF.as_ref(), false, SOURCE_CRLF.to_vec()),
            (lf.as_slice(), true, lf.clone()),
        ] {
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
            let canonical = attached.templates[0].body.clone().unwrap();
            assert_eq!(
                canonical, lf,
                "{relative}: canonical body is the LF spelling"
            );
            assert!(!canonical.contains(&b'\r'));

            let target = root.join("same/Case.mdo");
            write_dcs_bodies(Format::Edt, &target, &obj).unwrap();
            assert_eq!(
                std::fs::read(target.parent().unwrap().join(relative)).unwrap(),
                edt,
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
                lf,
                "{relative}: the Designer dump is bare LF (parity reference)"
            );
            assert_eq!(std::fs::read(&input).unwrap(), source);
        }
    }
}

/// A Designer-source schema body is already the LF canonical form: it attaches and writes back
/// verbatim (BOM kept), and the EDT write applies the CRLF export convention.
#[test]
fn designer_dcs_body_is_attached_and_written_verbatim() {
    let lf = String::from_utf8(SOURCE_CRLF.to_vec())
        .unwrap()
        .replace("\r\n", "\n")
        .into_bytes();
    let owner_dir = scratch("ibcmd-dcs-legacy-");
    let root = owner_dir.path();
    let mut obj = owner(true);
    let path = root.join("in/Case.xml");
    let body_path = root.join("in/Case/Ext/Template.xml");
    std::fs::create_dir_all(body_path.parent().unwrap()).unwrap();
    let mut raw = b"\xef\xbb\xbf".to_vec();
    raw.extend_from_slice(&lf);
    std::fs::write(&body_path, &raw).unwrap();
    attach_dcs_bodies(Format::Designer, &path, &mut obj).unwrap();
    assert!(!obj.source_dcs_edt_lf);
    assert_eq!(obj.templates[0].body.as_deref(), Some(&lf[..]));
    write_dcs_bodies(Format::Designer, &root.join("out/Case.xml"), &obj).unwrap();
    assert_eq!(
        std::fs::read(root.join("out/Case/Ext/Template.xml")).unwrap(),
        raw
    );
    write_dcs_bodies(Format::Edt, &root.join("edt/Case.mdo"), &obj).unwrap();
    assert_eq!(
        std::fs::read(root.join("edt/Template.dcs")).unwrap(),
        SOURCE_CRLF
    );
}

/// Mixed content and `xml:space="preserve"` are not re-indented: only the line-ending bytes are
/// transcoded, a lone CR is data and survives. The current-EDT bare-LF source round-trips.
#[test]
fn mixed_content_and_lone_cr_survive_framing() {
    let owner_dir = scratch("ibcmd-dcs-boundaries-");
    let root = owner_dir.path();
    let anchor = root.join("input/Case.mdo");
    let input = root.join("input/Template.dcs");
    std::fs::create_dir_all(input.parent().unwrap()).unwrap();
    let source = b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<DataCompositionSchema xmlns=\"http://v8.1c.ru/8.1/data-composition-system/schema\">\n<node>left<child/>\n<child/>right</node>\n<node xml:space=\"preserve\"><scope><child/>\n<child/></scope><scope xml:space=\"default\"><child/>\n<child/></scope></node><text>lone\rcr</text>\n</DataCompositionSchema>";
    std::fs::write(&input, source).unwrap();
    let mut obj = owner(true);
    attach_dcs_bodies(Format::Edt, &anchor, &mut obj).unwrap();
    assert!(obj.source_dcs_edt_lf);
    let body = obj.templates[0].body.as_ref().unwrap();
    assert_eq!(body, source, "a bare-LF source is already canonical");
    let out = root.join("same/Case.mdo");
    write_dcs_bodies(Format::Edt, &out, &obj).unwrap();
    assert_eq!(
        std::fs::read(root.join("same/Template.dcs")).unwrap(),
        source
    );
    assert_eq!(std::fs::read(&input).unwrap(), source);
}

/// Whether the fixtures are kept for debugging: `IBCMD_TEST_KEEP_FIXTURES=1`.
fn keep_fixtures() -> bool {
    std::env::var_os("IBCMD_TEST_KEEP_FIXTURES").is_some_and(|value| value == "1")
}
