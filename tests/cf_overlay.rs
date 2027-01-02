use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use ibcmd_cf::{
    archive::decode_archive_uniform,
    overlay::{OverlayCodec, PublishOverlayError, publish_overlay_new},
    payload::{PayloadEncoding, decode_payload, encode_payload},
};
use ibcmd_core::{
    artifact::StorageProfileId,
    limits::ResourceLimits,
    storage::{
        MultipartIdentity, StorageEntry, StorageKey, StoragePatch, StoragePatchEntry,
        StoragePatchOutcome, StoragePatchTarget, StorageProvenance,
    },
};
use ibcmd_rs::module_blob::unpack_module_blob_text;
use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15_to_vec};
use serde_json::Value;

mod rebuild;

const PROFILE: &str = "storage:mssql-config-configsave";
const MODULE_KEY: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa.0";
const ASSET_KEY: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb.0";
const INTERFACE_KEY: &str = "cccccccc-cccc-4ccc-8ccc-cccccccccccc.0";

// Retained clean-room evidence for a compiled DCS Template body: the packed
// body is the platform's own single raw-deflate stream and the manifest
// records the SHA-256 of both the packed bytes and the one-inflate plaintext.
const DCS_CORPUS_MANIFEST: &str =
    include_str!("fixtures/native-evidence/8.3.27.2214/dcs-area-style-item-uuid/manifest.json");
const DCS_CORPUS_PACKED_BODY_B64: &str = include_str!(
    "fixtures/native-evidence/8.3.27.2214/dcs-area-style-item-uuid/raw-packed.bin.b64"
);
const DCS_CORPUS_UNPACKED_BODY_B64: &str = include_str!(
    "fixtures/native-evidence/8.3.27.2214/dcs-area-style-item-uuid/raw-unpacked.bin.b64"
);

fn decode_base64(source: &str) -> Vec<u8> {
    let mut output = Vec::new();
    let mut buffer = 0_u32;
    let mut bits = 0_u8;
    let mut saw_padding = false;
    for byte in source.bytes() {
        if byte.is_ascii_whitespace() {
            continue;
        }
        if byte == b'=' {
            saw_padding = true;
            continue;
        }
        assert!(!saw_padding, "non-padding data after Base64 padding");
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => panic!("invalid Base64 byte 0x{byte:02x}"),
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push(((buffer >> bits) & 0xff) as u8);
            buffer &= if bits == 0 { 0 } else { (1_u32 << bits) - 1 };
        }
    }
    assert!(bits == 0 || buffer == 0, "non-zero trailing Base64 bits");
    output
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}

struct TempDirectory(PathBuf);

impl TempDirectory {
    fn new() -> Self {
        // The wall clock alone can collide when parallel tests hit the same
        // timer tick; a per-process sequence keeps the names unique.
        static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        let nonce = format!(
            "{}-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(format!(
            "ibcmd-rs-cf-overlay-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn deflate(bytes: &[u8]) -> Vec<u8> {
    encode_payload(
        PayloadEncoding::RawDeflate,
        bytes,
        ResourceLimits::default(),
    )
    .unwrap()
}

fn base_archive() -> Vec<u8> {
    let versions = format!(
        "\u{feff}{{1,7,\"\",11111111-1111-4111-8111-111111111111,\"root\",22222222-2222-4222-8222-222222222222,\"version\",33333333-3333-4333-8333-333333333333,\"versions\",44444444-4444-4444-8444-444444444444,\"{MODULE_KEY}\",55555555-5555-4555-8555-555555555555,\"{ASSET_KEY}\",66666666-6666-4666-8666-666666666666,\"{INTERFACE_KEY}\",77777777-7777-4777-8777-777777777777,\"unknown.0\",88888888-8888-4888-8888-888888888888}}"
    );
    let command_interface =
        b"{7,1,1,{0,aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa},{0,{0,{\"B\",0},0}},0,0,0,0,0}";
    write_format15_to_vec(&Format15Document::new(
        7,
        vec![
            Format15Element::named("unknown.0", Some(deflate(b"opaque bytes"))),
            Format15Element::named(MODULE_KEY, Some(deflate(b"old module"))),
            Format15Element::named(ASSET_KEY, Some(deflate(b"old asset"))),
            Format15Element::named(INTERFACE_KEY, Some(deflate(command_interface))),
            Format15Element::named("versions", Some(deflate(versions.as_bytes()))),
        ],
    ))
    .unwrap()
}

fn decode(bytes: &[u8], provenance: &str) -> ibcmd_cf::archive::CfArchive {
    decode_archive_uniform(
        Cursor::new(bytes),
        ResourceLimits::default(),
        StorageProfileId::parse(PROFILE).unwrap(),
        StorageProvenance::new(provenance).unwrap(),
        PayloadEncoding::RawDeflate,
    )
    .unwrap()
}

fn table_manifest() -> Value {
    serde_json::from_str(include_str!(
        "fixtures/native-evidence/8.3.27.2214/dcs-form-attributes-conditional-appearance/manifest.json"
    ))
    .unwrap()
}

fn overlay_form(base: &[u8], xml: &str, key: &str) -> (Vec<u8>, Vec<u8>) {
    let temp = TempDirectory::new();
    fs::write(temp.path().join("base.cf"), base).unwrap();
    fs::write(temp.path().join("Form.xml"), xml).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "overlay"])
        .arg(temp.path().join("base.cf"))
        .arg(temp.path().join("result.cf"))
        .args(["--source-version", "2.20"])
        .arg("--form-xml")
        .arg(format!("{key}={}", temp.path().join("Form.xml").display()))
        .env("PATH", "")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{} {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let cf = fs::read(temp.path().join("result.cf")).unwrap();
    let archive = decode(&cf, "table-overlay");
    let body = archive.entry(key).unwrap().unpacked_payload().to_vec();
    (cf, body)
}

fn overlay_table(base: &[u8], xml: &str) -> (Vec<u8>, Vec<u8>) {
    overlay_form(
        base,
        xml,
        table_manifest()["form"]["body_key"].as_str().unwrap(),
    )
}

fn table_compiler_input() -> (Vec<u8>, String) {
    let base = decode_base64(include_str!(
        "fixtures/native-evidence/8.3.27.2214/dcs-form-attributes-conditional-appearance/configuration.cf.b64"
    ));
    let xml = decode_base64(include_str!(
        "fixtures/native-evidence/8.3.27.2214/dcs-form-attributes-conditional-appearance/native-form.xml.b64"
    ));
    (base, String::from_utf8(xml).unwrap())
}

#[test]
fn unchanged_table_preserves_the_platform_fixture_body() {
    let (base, xml) = table_compiler_input();
    let (candidate, body) = overlay_table(&base, &xml);
    let manifest = table_manifest();
    let key = manifest["form"]["body_key"].as_str().unwrap();
    let archive = decode(&base, "native-table");
    let stored = archive.entry(key).unwrap().unpacked_payload();
    assert_eq!(body.as_slice(), stored);
    let accepted = &manifest["form"]["body_row"];
    assert_eq!(
        body.len() as u64,
        accepted["unpacked_size"].as_u64().unwrap()
    );
    assert_eq!(
        sha256_hex(&body),
        accepted["unpacked_sha256"].as_str().unwrap()
    );
    assert_eq!(overlay_table(&candidate, &xml).1, body);
}

#[test]
fn table_edits_and_omissions_use_import_defaults() {
    let (base, xml) = table_compiler_input();
    let location = "<CommandBarLocation>None</CommandBarLocation>";
    let top = xml.replace(location, "<CommandBarLocation>Top</CommandBarLocation>");
    let edited = top.replacen(
        "<DataPath>",
        "<ChangeRowOrder>false</ChangeRowOrder><DataPath>",
        1,
    );
    let (previous, changed) = overlay_table(&base, &edited);
    let absent = xml.replace(location, "");
    let reset = overlay_table(&previous, &absent).1;
    assert_eq!(reset, overlay_table(&base, &absent).1);
    let explicit = xml.replace(
        location,
        "<CommandBarLocation>Auto</CommandBarLocation><ChangeRowOrder>true</ChangeRowOrder>",
    );
    assert_eq!(reset, overlay_table(&previous, &explicit).1);
    for (bytes, bar, order) in [(changed, "2", "0"), (reset, "1", "1")] {
        let text = std::str::from_utf8(&bytes).unwrap();
        let start = text.find("{55,").unwrap();
        let fields = ibcmd_form_body::record_text::scan_braced_fields(text, start).unwrap();
        assert_eq!(&text[fields[8].clone()], bar);
        assert_eq!(&text[fields[18].clone()], order);
    }
}

#[test]
fn every_native_form_xml_fixture_overlays_its_own_body_verbatim() {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/native-evidence/8.3.27.2214");
    let mut checked = 0;
    for folder in fs::read_dir(root).unwrap() {
        let dir = folder.unwrap().path();
        let xml = dir.join("native-form.xml.b64");
        if !xml.is_file() {
            continue;
        }
        let read = |name: &str| decode_base64(&fs::read_to_string(dir.join(name)).unwrap());
        let manifest: Value =
            serde_json::from_slice(&fs::read(dir.join("manifest.json")).unwrap()).unwrap();
        let expected = manifest["form"]["body_row"]["unpacked_sha256"]
            .as_str()
            .unwrap();
        let base = read("configuration.cf.b64");
        let archive = decode(&base, "native-form");
        let entry = archive
            .image()
            .entries()
            .iter()
            .find(|entry| sha256_hex(entry.unpacked_payload()) == expected)
            .unwrap();
        let source = String::from_utf8(read("native-form.xml.b64")).unwrap();
        let key = entry.logical_key().as_str();
        let (result, body) = overlay_form(&base, &source, key);
        assert_eq!(
            decode(&result, "round trip")
                .entry(key)
                .unwrap()
                .packed_payload(),
            entry.packed_payload(),
            "{}",
            dir.display()
        );
        assert_eq!(
            body.as_slice(),
            entry.unpacked_payload(),
            "{}",
            dir.display()
        );
        checked += 1;
    }
    assert!(checked >= 5);
}

#[test]
fn cli_overlays_module_raw_asset_and_needs_base_without_platform() {
    let temp = TempDirectory::new();
    let base_path = temp.path().join("base.cf");
    let output_path = temp.path().join("overlay.cf");
    let module_path = temp.path().join("Module.bsl");
    let asset_path = temp.path().join("asset.bin");
    let interface_path = temp.path().join("CommandInterface.xml");
    fs::write(&base_path, base_archive()).unwrap();
    fs::write(&module_path, b"Procedure Offline()\nEndProcedure").unwrap();
    fs::write(&asset_path, b"new exact asset bytes").unwrap();
    fs::write(
        &interface_path,
        br#"<?xml version="1.0" encoding="UTF-8"?>
<CommandInterface xmlns="http://v8.1c.ru/8.3/xcf/extrnprops" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="2.20">
  <CommandsVisibility>
    <Command name="Catalog.Products.StandardCommand.OpenList">
      <Visibility><xr:Common>true</xr:Common></Visibility>
    </Command>
  </CommandsVisibility>
</CommandInterface>"#,
    )
    .unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "overlay"])
        .arg(&base_path)
        .arg(&output_path)
        .arg("--module")
        .arg(format!("{MODULE_KEY}={}", module_path.display()))
        .arg("--raw-asset")
        .arg(format!("{ASSET_KEY}={}", asset_path.display()))
        .arg("--command-interface")
        .arg(format!("{INTERFACE_KEY}={}", interface_path.display()))
        .args(["--source-version", "2.20"])
        .env("PATH", "")
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["command"], "overlay");
    assert_eq!(report["ok"], true);
    assert_eq!(report["overlay"]["requested_entries"], 3);
    assert_eq!(report["overlay"]["preserved_entries"], 1);
    assert_eq!(report["overlay"]["versions_updated"], true);
    assert_eq!(report["publication"]["entries_validated"], 5);
    assert!(
        report["overlay"]["changes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|change| change["source"] == "needs_base")
    );

    let base = decode(&fs::read(&base_path).unwrap(), "base");
    let overlaid = decode(&fs::read(&output_path).unwrap(), "output");
    assert_eq!(
        base.image()
            .entries()
            .iter()
            .map(|entry| entry.logical_key().as_str())
            .collect::<Vec<_>>(),
        overlaid
            .image()
            .entries()
            .iter()
            .map(|entry| entry.logical_key().as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        base.entry("unknown.0").unwrap().packed_payload(),
        overlaid.entry("unknown.0").unwrap().packed_payload()
    );
    assert_eq!(
        unpack_module_blob_text(overlaid.entry(MODULE_KEY).unwrap().packed_payload()).unwrap(),
        b"Procedure Offline()\nEndProcedure"
    );
    assert_eq!(
        overlaid.entry(ASSET_KEY).unwrap().unpacked_payload(),
        b"new exact asset bytes"
    );
    let command_interface = String::from_utf8(
        overlaid
            .entry(INTERFACE_KEY)
            .unwrap()
            .unpacked_payload()
            .to_vec(),
    )
    .unwrap();
    assert!(command_interface.contains("aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa"));
    assert!(command_interface.contains("{\"B\",1}"));
    let versions = String::from_utf8(
        overlaid
            .entry("versions")
            .unwrap()
            .unpacked_payload()
            .to_vec(),
    )
    .unwrap();
    assert!(versions.contains("\"unknown.0\",88888888-8888-4888-8888-888888888888"));
    assert_ne!(
        base.entry("versions").unwrap().packed_payload(),
        overlaid.entry("versions").unwrap().packed_payload()
    );
}

/// A compiled DCS Template body (the corpus's platform-produced raw-deflate
/// stream) overlaid via `--compiled-asset` must land in the CF verbatim: the
/// stored physical payload is byte-identical to the input file, and a single
/// inflate yields the XML plaintext whose SHA-256 the corpus manifest records
/// as `unpacked_body`. The `--raw-asset` path would instead deflate the body a
/// second time, producing the double-compressed payload the platform accepts
/// but cannot export ("Stream format error").
#[test]
fn cli_overlay_compiled_asset_stores_corpus_dcs_body_verbatim() {
    let manifest: Value = serde_json::from_str(DCS_CORPUS_MANIFEST).unwrap();
    let compiled = decode_base64(DCS_CORPUS_PACKED_BODY_B64);
    assert_eq!(
        sha256_hex(&compiled),
        manifest["retained"]["packed_body"]["sha256"]
            .as_str()
            .unwrap(),
        "retained raw-packed.bin.b64 fixture no longer matches its manifest sha256"
    );

    let temp = TempDirectory::new();
    let base_path = temp.path().join("base.cf");
    let output_path = temp.path().join("overlay.cf");
    let body_path = temp.path().join("compiled-dcs-body.bin");
    fs::write(&base_path, base_archive()).unwrap();
    fs::write(&body_path, &compiled).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "overlay"])
        .arg(&base_path)
        .arg(&output_path)
        .arg("--compiled-asset")
        .arg(format!("{ASSET_KEY}={}", body_path.display()))
        .args(["--source-version", "2.20"])
        .env("PATH", "")
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["command"], "overlay");
    assert_eq!(report["ok"], true);
    assert_eq!(report["overlay"]["requested_entries"], 1);

    let overlaid = decode(&fs::read(&output_path).unwrap(), "compiled-asset-output");
    let entry = overlaid.entry(ASSET_KEY).unwrap();
    assert_eq!(
        entry.packed_payload(),
        compiled.as_slice(),
        "compiled body must be stored verbatim, without a second deflate layer"
    );
    let inflated_once = decode_payload(
        PayloadEncoding::RawDeflate,
        entry.packed_payload(),
        ResourceLimits::default(),
    )
    .unwrap()
    .into_bytes();
    assert_eq!(
        sha256_hex(&inflated_once),
        manifest["retained"]["unpacked_body"]["sha256"]
            .as_str()
            .unwrap(),
        "one inflate of the stored payload must yield the manifest unpacked body"
    );
    assert!(
        String::from_utf8_lossy(&inflated_once)
            .contains("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"),
        "one inflate must already expose the XML plaintext"
    );
    assert_eq!(entry.unpacked_payload(), inflated_once.as_slice());
}

/// Plain (not raw-deflated) bytes handed to `--compiled-asset` must be
/// rejected fail-closed with the dedicated diagnostic code before any output
/// is written, and the message must point at `--raw-asset` as the family for
/// plain source bytes. The corpus's unpacked body doubles as the realistic
/// wrong input: it is exactly what an extraction produces.
#[test]
fn cli_overlay_compiled_asset_rejects_plain_bytes_with_raw_asset_hint() {
    let temp = TempDirectory::new();
    let base_path = temp.path().join("base.cf");
    let output_path = temp.path().join("overlay.cf");
    let plain_path = temp.path().join("plain-dcs-body.bin");
    fs::write(&base_path, base_archive()).unwrap();
    fs::write(&plain_path, decode_base64(DCS_CORPUS_UNPACKED_BODY_B64)).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "overlay"])
        .arg(&base_path)
        .arg(&output_path)
        .arg("--compiled-asset")
        .arg(format!("{ASSET_KEY}={}", plain_path.display()))
        .args(["--source-version", "2.20"])
        .env("PATH", "")
        .output()
        .unwrap();

    assert!(
        !output.status.success(),
        "plain bytes must not be accepted: stdout: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    let report: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(report["command"], "overlay");
    assert_eq!(report["ok"], false);
    let error = &report["errors"][0];
    assert_eq!(error["code"], "invalid_compiled_asset");
    let message = error["message"].as_str().unwrap();
    assert!(
        message.contains("--raw-asset"),
        "error must point at --raw-asset for plain bytes: {message}"
    );
    assert!(
        message.contains(ASSET_KEY),
        "error must name the rejected storage key: {message}"
    );
    assert!(!output_path.exists());
}

/// Every structural preflight blocker must reach the JSON report as its own
/// typed record.  `OverlayPreflightError`'s `Display` renders only "found N
/// blocker(s)", so a report carrying just that string tells a reader something
/// is wrong without ever saying which target or why.
#[test]
fn cli_overlay_reports_every_preflight_blocker_individually() {
    const ABSENT_ONE: &str = "aaaaaaaa-0000-4000-8000-000000000001.0";
    const ABSENT_TWO: &str = "aaaaaaaa-0000-4000-8000-000000000002.0";

    let temp = TempDirectory::new();
    let base_path = temp.path().join("base.cf");
    let output_path = temp.path().join("overlay.cf");
    let module_path = temp.path().join("Module.bsl");
    fs::write(&base_path, base_archive()).unwrap();
    fs::write(&module_path, b"Procedure Offline()\nEndProcedure").unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "overlay"])
        .arg(&base_path)
        .arg(&output_path)
        .arg("--module")
        .arg(format!("{ABSENT_ONE}={}", module_path.display()))
        .arg("--module")
        .arg(format!("{ABSENT_TWO}={}", module_path.display()))
        .args(["--source-version", "2.20"])
        .env("PATH", "")
        .output()
        .unwrap();

    assert!(
        !output.status.success(),
        "overlay onto absent targets must fail: stdout: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    let report: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(report["ok"], false);
    let errors = report["errors"].as_array().unwrap();
    assert_eq!(errors[0]["code"], "overlay_failed");
    let blockers = errors
        .iter()
        .skip(1)
        .map(|error| {
            (
                error["code"].as_str().unwrap(),
                error["element"].as_str().unwrap(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        blockers,
        [
            ("overlay_target_missing", ABSENT_ONE),
            ("overlay_target_missing", ABSENT_TWO),
        ],
        "each blocker must be named, not collapsed into a count: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!output_path.exists());
}

struct CountingCodec<'a>(&'a AtomicUsize);

impl OverlayCodec for CountingCodec<'_> {
    fn resolve_needs_base(
        &mut self,
        _target: &StoragePatchTarget,
        _required: &StorageKey,
        _base: &StorageEntry,
    ) -> Result<Vec<u8>, String> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok(Vec::new())
    }

    fn update_versions(
        &mut self,
        _base: &StorageEntry,
        _changed_keys: &[String],
    ) -> Result<Vec<u8>, String> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Ok(Vec::new())
    }
}

struct FixedOverlay;

impl OverlayCodec for FixedOverlay {
    fn resolve_needs_base(
        &mut self,
        _target: &StoragePatchTarget,
        _required: &StorageKey,
        _base: &StorageEntry,
    ) -> Result<Vec<u8>, String> {
        Ok(deflate(b"replacement"))
    }

    fn update_versions(
        &mut self,
        _base: &StorageEntry,
        _keys: &[String],
    ) -> Result<Vec<u8>, String> {
        Ok(deflate(b"fixed versions"))
    }

    fn requires_versions(&self) -> bool {
        false
    }

    fn updates_configinfo(&self) -> bool {
        true
    }

    fn update_configinfo(
        &mut self,
        _base: &StorageEntry,
        changed: &[(String, Vec<u8>)],
    ) -> Result<Vec<u8>, String> {
        assert_eq!(changed.len(), 1);
        Ok(deflate(sha1_base64(&changed[0].1).as_bytes()))
    }
}

fn fixed_patch(key: &str) -> StoragePatch {
    StoragePatch::new(vec![StoragePatchEntry::new(
        StoragePatchTarget::new(
            StorageKey::new(key).unwrap(),
            MultipartIdentity::single(),
            StorageProvenance::new("packed comparison").unwrap(),
        ),
        StoragePatchOutcome::needs_base(StorageKey::new(key).unwrap(), "form replacement").unwrap(),
    )])
    .unwrap()
}

#[test]
fn packed_overlay_matches_full_publication_byte_for_byte() {
    for bytes in [
        decode_base64(include_str!("fixtures/cf/format15-clean-room.cf.b64")),
        decode_base64(include_str!("fixtures/cf/format16-clean-room.cf.b64")),
        base_cfe_archive(80327),
    ] {
        let temp = crate::common::Scratch::new("packed-overlay");
        let patch = fixed_patch("11111111-1111-4111-8111-111111111111");
        let limits = ResourceLimits::default();
        let old = temp.join("full.cf");
        let new = temp.join("packed.cf");
        let full = publish_overlay_new(
            &decode(&bytes, "fixture"),
            &patch,
            &mut FixedOverlay,
            &old,
            limits,
        )
        .unwrap();
        let packed = ibcmd_cf::writer::PackedOverlayBase::open(
            Cursor::new(&bytes),
            limits,
            StorageProfileId::parse(PROFILE).unwrap(),
            StorageProvenance::new("fixture").unwrap(),
            &patch,
            |_| false,
        )
        .unwrap()
        .publish(&patch, &mut FixedOverlay, &new)
        .unwrap();
        let actual = fs::read(new).unwrap();
        assert_eq!(actual, fs::read(old).unwrap());
        assert_eq!(packed.overlay.changes, full.overlay.changes);
        assert_eq!(
            packed.overlay.preserved_entries,
            full.overlay.preserved_entries
        );
        assert_eq!(
            packed.overlay.output_archive_sha256,
            Some(sha256_hex(&actual))
        );
        assert_eq!(packed.publication.validation.entries_validated, 5);
    }
}

#[test]
fn packed_overlay_only_decodes_selected_payloads() {
    use ibcmd_v8::reader::StreamingReader;
    // An invalid DEFLATE stream spanning several physical pages.
    let opaque = vec![0xff; 4097];
    let bytes = write_format15_to_vec(&Format15Document::new(
        7,
        vec![
            Format15Element::named("opaque.0", Some(opaque.clone())),
            Format15Element::named("absent", None),
            Format15Element::named(MODULE_KEY, Some(deflate(b"old"))),
            Format15Element::named("versions", Some(deflate(b"versions"))),
        ],
    ))
    .unwrap();
    let patch = fixed_patch(MODULE_KEY);
    let limits = ResourceLimits::default();
    let open = |selected| {
        ibcmd_cf::writer::PackedOverlayBase::open(
            Cursor::new(&bytes),
            limits,
            StorageProfileId::parse(PROFILE).unwrap(),
            StorageProvenance::new("fixture").unwrap(),
            &patch,
            |name| selected && name == "opaque.0",
        )
    };
    assert!(open(true).is_err());
    let temp = crate::common::Scratch::new("packed-opaque");
    let out = temp.join("packed.cf");
    open(false)
        .unwrap()
        .publish(&patch, &mut FixedOverlay, &out)
        .unwrap();
    let mut reader = StreamingReader::open(fs::File::open(out).unwrap(), limits).unwrap();
    assert_eq!(reader.read_entry_data(0).unwrap(), Some(opaque));
    assert_eq!(reader.read_entry_data(1).unwrap(), None);
}

#[test]
fn unsupported_preflight_never_creates_destination() {
    let temp = TempDirectory::new();
    let destination = temp.path().join("must-not-exist.cf");
    let archive = decode(&base_archive(), "unsupported-base");
    let patch = StoragePatch::new(vec![StoragePatchEntry::new(
        StoragePatchTarget::new(
            StorageKey::new(MODULE_KEY).unwrap(),
            MultipartIdentity::single(),
            StorageProvenance::new("unsupported test").unwrap(),
        ),
        StoragePatchOutcome::unsupported("clean-room unsupported family").unwrap(),
    )])
    .unwrap();
    let calls = AtomicUsize::new(0);
    let mut codec = CountingCodec(&calls);

    let error = publish_overlay_new(
        &archive,
        &patch,
        &mut codec,
        &destination,
        ResourceLimits::default(),
    )
    .unwrap_err();

    assert!(matches!(error, PublishOverlayError::Overlay(_)));
    assert_eq!(calls.load(Ordering::Relaxed), 0);
    assert!(!destination.exists());
    assert!(fs::read_dir(temp.path()).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".tmp")
    }));
}

fn sha1_base64(bytes: &[u8]) -> String {
    use sha1::{Digest, Sha1};

    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let digest = Sha1::digest(bytes);
    let mut out = String::with_capacity(28);
    for chunk in digest.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).copied().map(u32::from).unwrap_or(0);
        let b2 = chunk.get(2).copied().map(u32::from).unwrap_or(0);
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn base_cfe_archive(storage: u32) -> Vec<u8> {
    const EXT_ROOT_UUID: &str = "11111111-1111-4111-8111-111111111111";
    let root_packed = deflate(b"{1,0}");
    let untouched_packed = deflate(b"opaque extension entry");
    let module_packed = deflate(b"old extension module");
    let asset_packed = deflate(b"old extension asset");
    let configinfo = format!(
        "\u{feff}{{0,{{216,0,{{{storage},0}}}}}},{{2,{EXT_ROOT_UUID},}},{{4,\"{EXT_ROOT_UUID}\",{},\"{MODULE_KEY}\",{},\"{ASSET_KEY}\",{},\"untouched.0\",{}}}",
        sha1_base64(&root_packed),
        sha1_base64(&module_packed),
        sha1_base64(&asset_packed),
        sha1_base64(&untouched_packed),
    );
    write_format15_to_vec(&Format15Document::new(
        5,
        vec![
            Format15Element::named(EXT_ROOT_UUID, Some(root_packed)),
            Format15Element::named("untouched.0", Some(untouched_packed)),
            Format15Element::named(MODULE_KEY, Some(module_packed)),
            Format15Element::named(ASSET_KEY, Some(asset_packed)),
            Format15Element::named("configinfo", Some(deflate(configinfo.as_bytes()))),
        ],
    ))
    .unwrap()
}

#[test]
fn cli_overlay_refuses_read_only_80312_before_publication() {
    let temp = TempDirectory::new();
    let base = temp.path().join("base.cfe");
    let output = temp.path().join("overlay.cfe");
    let asset = temp.path().join("asset.bin");
    fs::write(&base, base_cfe_archive(80312)).unwrap();
    fs::write(&asset, b"updated extension asset").unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "overlay"])
        .arg(base)
        .arg(&output)
        .arg("--raw-asset")
        .arg(format!("{ASSET_KEY}={}", asset.display()))
        .args([
            "--source-version",
            "2.20",
            "--no-prompt",
            "--report-endpoint",
            "off",
        ])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(!output.exists());
    let message = format!(
        "{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(message.contains("80312"), "{message}");
}

#[test]
fn cli_overlays_cfe_without_versions_and_refreshes_configinfo_sha1() {
    const EXT_ROOT_UUID: &str = "11111111-1111-4111-8111-111111111111";
    let temp = TempDirectory::new();
    let base_path = temp.path().join("base.cfe");
    let output_path = temp.path().join("overlay.cfe");
    let module_path = temp.path().join("Module.bsl");
    let asset_path = temp.path().join("asset.bin");
    fs::write(&base_path, base_cfe_archive(80327)).unwrap();
    fs::write(&module_path, b"Procedure Patched()\nEndProcedure").unwrap();
    fs::write(&asset_path, b"updated extension asset").unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "overlay"])
        .arg(&base_path)
        .arg(&output_path)
        .arg("--module")
        .arg(format!("{MODULE_KEY}={}", module_path.display()))
        .arg("--raw-asset")
        .arg(format!("{ASSET_KEY}={}", asset_path.display()))
        .args(["--source-version", "2.20"])
        .env("PATH", "")
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["command"], "overlay");
    assert_eq!(report["ok"], true);
    assert_eq!(report["overlay"]["base_entries"], 5);
    assert_eq!(report["overlay"]["output_entries"], 5);
    assert_eq!(report["overlay"]["requested_entries"], 2);
    assert_eq!(report["overlay"]["preserved_entries"], 2);
    assert_eq!(report["overlay"]["versions_updated"], false);
    assert_eq!(report["overlay"]["configinfo_updated"], true);

    let base = decode(
        &fs::read(&base_path).unwrap(),
        "offline CF CLI overlay base",
    );
    let overlaid_bytes = fs::read(&output_path).unwrap();
    let overlaid = decode(&overlaid_bytes, "offline CF CLI overlay base");

    assert_eq!(
        report["overlay"]["output_image_sha256"],
        overlaid.image().sha256().to_string()
    );
    assert_eq!(
        report["publication"]["bytes_written"],
        overlaid_bytes.len() as u64
    );
    assert_eq!(report["publication"]["entries_written"], 5);
    assert_eq!(report["publication"]["entries_validated"], 5);

    // Entry order and untouched entries are preserved byte-for-byte.
    assert_eq!(
        base.image()
            .entries()
            .iter()
            .map(|entry| entry.logical_key().as_str())
            .collect::<Vec<_>>(),
        overlaid
            .image()
            .entries()
            .iter()
            .map(|entry| entry.logical_key().as_str())
            .collect::<Vec<_>>()
    );
    for untouched in [EXT_ROOT_UUID, "untouched.0"] {
        assert_eq!(
            base.entry(untouched).unwrap().packed_payload(),
            overlaid.entry(untouched).unwrap().packed_payload(),
            "untouched entry `{untouched}` must remain byte-identical"
        );
    }

    // Replaced payloads landed cleanly.
    assert_eq!(
        unpack_module_blob_text(overlaid.entry(MODULE_KEY).unwrap().packed_payload()).unwrap(),
        b"Procedure Patched()\nEndProcedure"
    );
    assert_eq!(
        overlaid.entry(ASSET_KEY).unwrap().unpacked_payload(),
        b"updated extension asset"
    );

    // configinfo carries updated SHA-1 digests for replaced entries and retains
    // original digests for untouched entries.
    let configinfo_text = String::from_utf8(
        overlaid
            .entry("configinfo")
            .unwrap()
            .unpacked_payload()
            .to_vec(),
    )
    .unwrap();
    assert!(
        configinfo_text.contains(&format!(
            "\"{MODULE_KEY}\",{}",
            sha1_base64(overlaid.entry(MODULE_KEY).unwrap().packed_payload())
        )),
        "configinfo missing updated module SHA-1: {configinfo_text}"
    );
    assert!(
        configinfo_text.contains(&format!(
            "\"{ASSET_KEY}\",{}",
            sha1_base64(overlaid.entry(ASSET_KEY).unwrap().packed_payload())
        )),
        "configinfo missing updated asset SHA-1: {configinfo_text}"
    );
    for untouched in [EXT_ROOT_UUID, "untouched.0"] {
        assert!(
            configinfo_text.contains(&format!(
                "\"{untouched}\",{}",
                sha1_base64(overlaid.entry(untouched).unwrap().packed_payload())
            )),
            "configinfo changed untouched entry `{untouched}` SHA-1: {configinfo_text}"
        );
    }

    // Report changes match exact before/after packed SHA-256 hashes of the final file.
    let changes = report["overlay"]["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 3);
    for (key, expected_source) in [
        (MODULE_KEY, "compiled"),
        (ASSET_KEY, "compiled"),
        ("configinfo", "configinfo"),
    ] {
        let change = changes
            .iter()
            .find(|item| item["logical_key"] == key)
            .unwrap_or_else(|| panic!("missing change report for `{key}`"));
        assert_eq!(change["source"], expected_source);
        assert_eq!(
            change["before_sha256"],
            sha256_hex(base.entry(key).unwrap().packed_payload())
        );
        assert_eq!(
            change["after_sha256"],
            sha256_hex(overlaid.entry(key).unwrap().packed_payload())
        );
    }
}

#[test]
fn cli_overlay_still_rejects_ordinary_cf_without_versions_or_configinfo() {
    let temp = TempDirectory::new();
    let base_path = temp.path().join("broken.cf");
    let output_path = temp.path().join("overlay.cf");
    let module_path = temp.path().join("Module.bsl");
    let broken_cf = write_format15_to_vec(&Format15Document::new(
        7,
        vec![Format15Element::named(
            MODULE_KEY,
            Some(deflate(b"old module")),
        )],
    ))
    .unwrap();
    fs::write(&base_path, broken_cf).unwrap();
    fs::write(&module_path, b"Procedure Offline()\nEndProcedure").unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "overlay"])
        .arg(&base_path)
        .arg(&output_path)
        .arg("--module")
        .arg(format!("{MODULE_KEY}={}", module_path.display()))
        .args(["--source-version", "2.20"])
        .env("PATH", "")
        .output()
        .unwrap();

    assert!(!output.status.success());
    let report: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(report["ok"], false);
    assert!(
        report["errors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|error| error["code"] == "overlay_versions_missing"),
        "expected overlay_versions_missing, got: {report}"
    );
    assert!(!output_path.exists());
}
