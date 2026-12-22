use std::{fs, io::Write, path::Path, process::Command};

use flate2::{Compression, write::DeflateEncoder};
use ibcmd_cf::payload::{PayloadEncoding, decode_payload};
use ibcmd_core::limits::ResourceLimits;
use ibcmd_metadata_blob::{
    pack_form_body_blob_from_form_xml, pack_form_body_blob_from_form_xml_base_free,
};

const KEY: &str = "00000000-0000-4000-8000-000000000003.0";
const FILE: &str = "00000000-0000-4000-8000-000000000003.0__part0.bin";
const FORM: &str = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">
<AutoTitle>true</AutoTitle><AutoCommandBar name="FormCommandBar" id="-1"/>
</Form>"#;

fn unpack(blob: &[u8]) -> Vec<u8> {
    decode_payload(PayloadEncoding::RawDeflate, blob, ResourceLimits::default())
        .unwrap()
        .bytes()
        .to_vec()
}

fn run(root: &Path, key: &str, dest: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .current_dir(root)
        .env("PATH", "")
        .args([
            "rows",
            "overlay",
            "--rows-dir",
            "rows",
            "--rows-out",
            dest,
            "--platform",
            "8.3.27",
            "--form-xml",
            &format!("{key}=Form.xml"),
            "--no-prompt",
        ])
        .output()
        .unwrap()
}

#[test]
fn patches_only_the_selected_native_form_and_preserves_no_op_bytes() {
    let native =
        ibcmd_form_writer::pack_native_form_body_blob_through(FORM.as_bytes(), None, None, None)
            .unwrap();
    let compact = pack_form_body_blob_from_form_xml_base_free(FORM.as_bytes(), None, None).unwrap();
    for base in [native.blob, compact.blob] {
        assert_overlay(&base);
    }
}

fn assert_overlay(base: &[u8]) {
    let root = crate::common::Scratch::new("rows-overlay");
    let rows = root.join("rows");
    fs::create_dir(&rows).unwrap();
    let text = String::from_utf8(unpack(base)).unwrap();
    // A synthetic marker distinguishes patching from a fresh compilation.
    let marked = text.replacen("{50,0,0,0,0,1,", "{49,0,0,0,0,1,", 1);
    assert_ne!(text, marked);
    assert!(
        ibcmd_form_body::FormBodyContainer::parse_complete(&marked, &Default::default()).is_err()
    );
    let unknown = marked.replacen("{49,0,0,0,0,1,", "{99,0,0,0,0,1,", 1);
    let mut invalid = DeflateEncoder::new(Vec::new(), Compression::fast());
    invalid.write_all(unknown.as_bytes()).unwrap();
    fs::write(rows.join(FILE), invalid.finish().unwrap()).unwrap();
    fs::write(root.join("Form.xml"), FORM).unwrap();
    let unsupported = run(&root, KEY, "unknown");
    assert!(!unsupported.status.success());
    assert!(
        String::from_utf8_lossy(&unsupported.stderr).contains("unknown managed-form root revision")
    );
    assert!(!root.join("unknown").exists());
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::none());
    encoder.write_all(marked.as_bytes()).unwrap();
    let original = encoder.finish().unwrap();
    fs::write(rows.join(FILE), &original).unwrap();
    let same = run(&root, KEY, "same");
    assert!(
        same.status.success(),
        "{}",
        String::from_utf8_lossy(&same.stderr)
    );
    assert_eq!(fs::read(root.join("same").join(FILE)).unwrap(), original);
    for property in [
        r#"<AutoTitle xmlns="urn:other">false</AutoTitle>"#,
        r#"<other:AutoTitle xmlns:other="urn:other">false</other:AutoTitle>"#,
        "<AutoTitle>false</AutoTitle>",
        r#"<Title xmlns="urn:other"/>"#,
    ] {
        let ambiguous = FORM.replace("</Form>", &format!("{property}</Form>"));
        fs::write(root.join("Form.xml"), ambiguous).unwrap();
        let rejected = run(&root, KEY, "ambiguous");
        assert!(!rejected.status.success(), "{property}");
        assert!(String::from_utf8_lossy(&rejected.stderr).contains("Form property"));
        assert!(!root.join("ambiguous").exists());
    }
    let edit = FORM.replace("true", "false");
    fs::write(root.join("Form.xml"), &edit).unwrap();
    let expected = pack_form_body_blob_from_form_xml(&original, edit.as_bytes(), None).unwrap();
    let changed = run(&root, KEY, "changed");
    assert!(
        changed.status.success(),
        "{}",
        String::from_utf8_lossy(&changed.stderr)
    );
    let bytes = unpack(&fs::read(root.join("changed").join(FILE)).unwrap());
    assert_eq!(bytes, unpack(&expected.blob));
    assert_eq!(bytes.len(), marked.len());
    assert_eq!(
        bytes
            .iter()
            .zip(marked.as_bytes())
            .filter(|(a, b)| a != b)
            .count(),
        1
    );
    assert_eq!(fs::read(rows.join(FILE)).unwrap(), original);
    assert!(!run(&root, KEY, "same").status.success());
    assert_eq!(fs::read(root.join("same").join(FILE)).unwrap(), original);
    fs::write(root.join("Form.xml"), FORM.replace("2.20", "2.21")).unwrap();
    let wrong = run(&root, KEY, "mismatch");
    assert!(!wrong.status.success());
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("platform XML version"));
    assert!(!root.join("mismatch").exists());
    fs::write(root.join("Form.xml"), FORM).unwrap();
    fs::write(rows.join(FILE.replace("part0", "part1")), &original).unwrap();
    assert!(!run(&root, KEY, "split").status.success());
    assert!(!root.join("split").exists());
}

#[test]
fn bad_key_missing_row_and_invalid_payload_do_not_publish() {
    let root = crate::common::Scratch::new("rows-overlay-errors");
    let rows = root.join("rows");
    fs::create_dir(&rows).unwrap();
    fs::write(root.join("Form.xml"), FORM).unwrap();
    for (key, reason) in [
        ("../bad.0", "invalid form body UUID"),
        (KEY, "cannot read original form row"),
    ] {
        let result = run(&root, key, "result");
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains(reason));
        assert!(!root.join("result").exists());
    }
    fs::write(rows.join(FILE), b"invalid").unwrap();
    let invalid = run(&root, KEY, "result");
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("invalid packed form row"));
    assert!(!root.join("result").exists());
}
