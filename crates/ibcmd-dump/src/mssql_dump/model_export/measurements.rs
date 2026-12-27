//! Test-only observation of the descriptor pipeline. Keep traces per plan:
//! unrelated exports can run concurrently in this test binary.
use super::*;
use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
use sha2::{Digest, Sha256};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Parses {
    pub(super) stored: AtomicUsize,
    pub(super) normalized: AtomicUsize,
    pub(super) upgraded: AtomicUsize,
}

#[derive(Default)]
struct Counts {
    rows: usize,
    stored: usize,
    normalized: usize,
    upgraded: usize,
    fields: usize,
}

#[derive(Default)]
pub(super) struct Trace {
    decoded: Mutex<Vec<String>>,
    prepared: BTreeMap<String, (&'static str, usize)>,
}

impl Trace {
    pub(super) fn record(&self, id: &str) {
        self.decoded.lock().unwrap().push(id.to_owned());
    }

    // Indexed becomes Xml before build returns. Inspect it while the
    // pending nodes (including inline children's fields) still exist.
    pub(super) fn capture(&mut self, rows: &HashMap<String, PreparedRow>) {
        for (id, row) in rows {
            let state = match &row.descriptor {
                PreparedDescriptor::Style(..) => ("Style", 0),
                PreparedDescriptor::CommonCommand(..) => ("CommonCommand", 0),
                PreparedDescriptor::Service(..) => ("Service", 0),
                PreparedDescriptor::References(_) => ("References", 0),
                PreparedDescriptor::Indexed(object) => ("Indexed", object.pending_count()),
                PreparedDescriptor::Deferred(object) => ("Deferred", object.capture_count()),
                PreparedDescriptor::Configuration(_) => ("Configuration", 0),
                PreparedDescriptor::Xml(_) => ("Xml", 0),
                PreparedDescriptor::Tree(..) => ("Tree", 0),
                PreparedDescriptor::Invalid(_) => ("Invalid", 0),
                PreparedDescriptor::Unresolved(_) => ("Unresolved", 0),
            };
            assert!(self.prepared.insert(id.clone(), state).is_none());
        }
    }
}

// Independent of audit and owner discovery: both could omit the same row.
// In these pinned combined trees Ext directories contain object bodies.
fn check_inventory(native: &Path, output: BTreeSet<&PathBuf>) {
    let mut expected = BTreeSet::new();
    for entry in walkdir::WalkDir::new(native)
        .into_iter()
        .filter_entry(|e| !e.file_type().is_dir() || e.file_name() != "Ext")
    {
        let entry = entry.unwrap();
        if entry.file_type().is_file() && entry.path().extension().is_some_and(|ext| ext == "xml") {
            expected.insert(entry.path().strip_prefix(native).unwrap().to_owned());
        }
    }
    for path in output {
        assert!(
            expected.remove(path),
            "unexpected descriptor {}",
            path.display()
        );
    }
    assert!(
        expected.is_empty(),
        "missing native descriptors: {expected:?}"
    );
}

fn exactly_once(expected: &BTreeSet<String>, actual: &[String]) -> bool {
    expected.len() == actual.len()
        && actual
            .iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .eq(expected)
}

#[test]
fn upgraded_retry_keeps_stored_parse_count() {
    for cached in [false, true] {
        let raw = "{1,2}";
        let input = DescriptorInput::new(raw.as_bytes().to_vec(), raw.to_owned(), true);
        if cached {
            input.tree().unwrap();
        }
        let stored = model_tree(Some(&input), raw.as_bytes(), false).unwrap();
        let retry = model_tree(Some(&input), b"{1,2,3}", true).unwrap();
        assert_ne!(stored, retry);
        assert_eq!(
            input.parses.upgraded.load(Ordering::Relaxed),
            1,
            "cached={cached}"
        );
        assert_eq!(input.parses.normalized.load(Ordering::Relaxed), 0);
        assert_eq!(
            input.parses.stored.load(Ordering::Relaxed),
            1,
            "cached={cached}"
        );
    }
}

#[test]
fn duplicate_cannot_offset_missing_descriptor() {
    let ids = BTreeSet::from(["a".into(), "b".into()]);
    assert!(exactly_once(&ids, &["b".into(), "a".into()]));
    assert!(!exactly_once(&ids, &["a".into(), "a".into()]));
}

const CASES: [(&str, InfobaseConfigSourceVersion); 2] = [
    ("8.3.27.2214", InfobaseConfigSourceVersion::V2_20),
    ("8.5.1.1529", InfobaseConfigSourceVersion::V2_21),
];

// Keep the trace and XML hashing out of the timed samples.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Check,
    Observe,
    Timed,
    Phases,
}

impl Mode {
    fn boundary(self, phase: &str) -> u64 {
        if self == Self::Phases {
            eprintln!("\ndescriptor_phase {phase}");
            // The sampler can read the process peak before this phase
            // starts (or before verification resumes after output).
            #[cfg(windows)]
            if std::env::var("DESCRIPTOR_ACK").as_deref() == Ok("1") {
                let mut line = String::new();
                std::io::stdin().read_line(&mut line).unwrap();
                assert_eq!(line.trim(), "ok");
            }
            super::super::process_cpu_ms()
        } else {
            0
        }
    }
}

// The BTreeMap sorts by physical id. Frame every component so adjacent
// values cannot alias. Paths in the inventory use the same separator on
// every host, while XML bytes are never normalized.
fn fingerprints(rendered: &BTreeMap<String, (PathBuf, Vec<u8>)>) -> (String, String) {
    fn component(hash: &mut Sha256, bytes: &[u8]) {
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    }
    let mut inventory = Sha256::new();
    let mut output = Sha256::new();
    for (id, (path, xml)) in rendered {
        component(&mut inventory, id.as_bytes());
        component(
            &mut inventory,
            path.to_str().unwrap().replace('\\', "/").as_bytes(),
        );
        component(&mut output, id.as_bytes());
        component(&mut output, xml);
    }
    (
        format!("{:x}", inventory.finalize()),
        format!("{:x}", output.finalize()),
    )
}

#[test]
fn descriptor_fingerprints_distinguish_identity_path_and_bytes() {
    let sample = |id: &str, path: &str, xml: &[u8]| {
        fingerprints(&BTreeMap::from([(
            id.to_owned(),
            (PathBuf::from(path), xml.to_vec()),
        )]))
    };
    let (inventory, output) = sample("a", "dir/file.xml", b"<a/>\n");
    assert_eq!(
        sample("a", r"dir\file.xml", b"<a/>\n"),
        (inventory.clone(), output.clone())
    );
    let renamed = sample("a", "dir/new.xml", b"<a/>\n");
    assert_ne!(renamed.0, inventory);
    assert_eq!(renamed.1, output);
    let edited = sample("a", "dir/file.xml", b"<a/>\r\n");
    assert_eq!(edited.0, inventory);
    assert_ne!(edited.1, output);
    let replaced = sample("b", "dir/file.xml", b"<a/>\n");
    assert_ne!(replaced.0, inventory);
    assert_ne!(replaced.1, output);
}

pub(super) fn check_combined() {
    // The intermediate build has its own XML, but no historical D1 timing.
    run(
        "8.5.1.1150",
        InfobaseConfigSourceVersion::V2_21,
        1,
        Mode::Check,
    );
    for (platform, version) in CASES {
        run(platform, version, 1, Mode::Check);
    }
}

#[test]
#[ignore = "run in an isolated process via tools/measure-descriptors.py"]
fn benchmark_descriptors() {
    let target = std::env::var("DESCRIPTOR_PLATFORM").unwrap();
    let (platform, version) = CASES.into_iter().find(|(p, _)| *p == target).unwrap();
    let copies = match std::env::var("DESCRIPTOR_COPIES").unwrap().as_str() {
        "1" => 1,
        "8" => 8,
        _ => panic!("expected 1 or 8 combined configurations"),
    };
    let observe = std::env::var("DESCRIPTOR_OBSERVE").as_deref() == Ok("1");
    let phases = std::env::var("DESCRIPTOR_PHASES").as_deref() == Ok("1");
    let mode = if observe {
        assert_eq!(copies, 1, "observe exactly one combined configuration");
        assert!(!phases, "collect observations separately from timings");
        Mode::Observe
    } else if phases {
        Mode::Phases
    } else {
        Mode::Timed
    };
    run(platform, version, copies, mode);
}

pub(super) fn combined_archive(
    platform: &str,
) -> (std::path::PathBuf, ibcmd_cf::archive::PackedCfArchive) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/1c-fixtures/coverage")
        .join(platform)
        .join("combined");
    let encoded = std::fs::read_to_string(root.join("configuration.cf.b64")).unwrap();
    let bytes = ibcmd_1c_text::decode_base64_mime(&encoded).unwrap();
    let limits = ResourceLimits::for_input_bytes(bytes.len() as u64);
    let archive = ibcmd_cf::archive::decode_packed_archive(
        std::io::Cursor::new(bytes),
        limits,
        StorageProfileId::parse("storage:cf-cli").unwrap(),
    )
    .unwrap();
    (root, archive)
}

fn run(platform: &str, version: InfobaseConfigSourceVersion, copies: usize, mode: Mode) {
    let mut prepare = Duration::ZERO;
    let mut index = Duration::ZERO;
    let mut projection = Duration::ZERO;
    let mut output = Duration::ZERO;
    let mut retained = Vec::new();
    let mut cpu = [0_u64; 3];
    let mut cpu_available = mode == Mode::Phases && cfg!(windows);
    for _ in 0..copies {
        let start_cpu = mode.boundary("prepare");
        let start = Instant::now();
        let (root, archive) = combined_archive(platform);
        let rows = archive
            .entries()
            .iter()
            .map(|entry| {
                config_row_from_binary(BinaryConfigRow {
                    file_name: entry.name().to_string(),
                    part_no: 0,
                    data_size: entry.payload().len() as i64,
                    binary: entry.payload().to_vec(),
                })
            })
            .collect::<Vec<_>>();
        let (audit, mut inputs) = audit_for_model(&rows, true);
        let texts = audit.rows;
        validate_interfaces_with_inputs(&texts, &mut inputs, version.as_str()).unwrap();
        let mut plan = ModelPlan::from_inputs(&rows, &texts, version, true, inputs);
        assert!(!plan.owned.is_empty());
        for (owner, _, _) in &plan.owned {
            assert!(
                matches!(plan.inputs[owner].tree.get(), Some(Ok(_))),
                "{platform}/{owner}: ownership must retain the stored tree for decoding"
            );
        }
        let predefined = plan.predefined_body_file_names();
        let items = rows
            .iter()
            .filter(|r| predefined.contains(&r.file_name))
            .cloned()
            .collect::<Vec<_>>();
        prepare += start.elapsed();
        let mut parses = BTreeMap::<String, Arc<Parses>>::new();
        if matches!(mode, Mode::Check | Mode::Observe) {
            plan.trace = Some(Trace::default());
            for (id, input) in &plan.inputs {
                parses.insert(id.clone(), input.parses.clone());
            }
        }
        let index_cpu = mode.boundary("index");
        let start = Instant::now();
        let model = ModelExport::build(plan, &rows, &texts, &items, None, None, None).unwrap();
        index += start.elapsed();
        projection += model.report.projection;
        let output_cpu = mode.boundary("output");
        let start = Instant::now();
        let raw = rows
            .iter()
            .map(|row| (row.file_name.as_str(), row))
            .collect::<HashMap<_, _>>();

        let mut ids = BTreeSet::new();
        let mut unchanged = BTreeMap::new();
        for text in &texts {
            let id = text.file_name.as_str();
            let Some(kind) = model.plan.kind_of(id) else {
                continue;
            };
            let stored = raw[id].binary_bytes().unwrap();
            let prepared = &model.prepared_rows[id];
            assert!(
                prepared.stored.as_ref() == stored.as_ref(),
                "{platform}/{kind}/{id}"
            );
            if is_independent_leaf(kind) {
                assert!(
                    matches!(prepared.descriptor, PreparedDescriptor::Xml(_)),
                    "{platform}/{kind}/{id}"
                );
            }
            if matches!(
                kind,
                "DefinedType"
                    | "SessionParameter"
                    | "Constant"
                    | "CommonAttribute"
                    | "FunctionalOption"
                    | "FunctionalOptionsParameter"
            ) {
                assert!(
                    matches!(prepared.descriptor, PreparedDescriptor::Deferred(_)),
                    "{platform}/{kind}/{id}"
                );
            }
            assert!(
                !matches!(prepared.descriptor, PreparedDescriptor::Tree(..)),
                "{platform}/{kind}/{id} still needs a second descriptor reader"
            );
            assert!(ids.insert(id.to_owned()));
            unchanged.insert(id, stored);
        }
        let rendered =
            extension::render_base_descriptors(Some(&model), &texts, &ids, &unchanged).unwrap();
        output += start.elapsed();
        let idle_cpu = mode.boundary("idle");
        if cpu_available {
            let samples = [start_cpu, index_cpu, output_cpu, idle_cpu];
            for (total, times) in cpu.iter_mut().zip(samples.windows(2)) {
                if times[1] == 0 || times[1] < times[0] {
                    cpu_available = false;
                    break;
                }
                *total += times[1] - times[0];
            }
        }
        assert!(!ids.is_empty());
        assert_eq!(ids, model.prepared_rows.keys().cloned().collect());
        assert_eq!(ids, rendered.keys().cloned().collect());
        assert_eq!(
            model.plan.descriptor_decodes.load(Ordering::Relaxed),
            ids.len()
        );
        let mut files = BTreeSet::new();
        let mut counts = BTreeMap::<_, Counts>::new();
        for (id, (relative_path, xml)) in &rendered {
            assert!(files.insert(relative_path));
            let path = root.join("native").join(relative_path);
            assert!(std::fs::read(&path).unwrap() == *xml, "{}", path.display());
            if let Some(trace) = &model.plan.trace {
                let kind = model.plan.kind_of(id).unwrap();
                let (state, fields) = trace.prepared[id];
                if ServiceDescriptor::supports(kind) {
                    assert_eq!(state, "Service", "{platform}/{kind}/{id}");
                }
                if kind == "CommonCommand" {
                    assert_eq!(state, "CommonCommand", "{platform}/{kind}/{id}");
                }
                let parsed = parses[id].stored.load(Ordering::Relaxed);
                let normalized = parses[id].normalized.load(Ordering::Relaxed);
                let upgraded = parses[id].upgraded.load(Ordering::Relaxed);
                if matches!(kind, "StyleItem" | "PaletteColor") {
                    assert_eq!(
                        (state, fields, normalized, upgraded),
                        ("Style", 0, 0, 0),
                        "{platform}/{kind}/{id}"
                    );
                }
                if normalized + upgraded > 0 {
                    eprintln!(
                        "{platform}/{kind}/{id} stored={parsed} normalized={normalized} upgraded={upgraded}"
                    );
                }
                assert_eq!(parsed, 1, "{platform}/{kind}/{id}");
                let row = counts.entry((kind, state)).or_default();
                row.rows += 1;
                row.stored += parsed;
                row.normalized += normalized;
                row.upgraded += upgraded;
                row.fields += fields;
            }
        }
        if let Some(trace) = &model.plan.trace {
            check_inventory(&root.join("native"), files);
            if platform == "8.5.1.1529" {
                let id = "24ea7a52-6a4f-5c84-884e-d280279fff9c";
                assert_eq!(model.plan.kind_of(id), Some("PaletteColor"));
                assert_eq!(
                    parses[id].normalized.load(Ordering::Relaxed),
                    0,
                    "{platform}/PaletteColor/{id}"
                );
            }
            let decoded = trace.decoded.lock().unwrap();
            assert!(
                exactly_once(&ids, &decoded),
                "{platform}: missing or duplicate decode"
            );
            assert_eq!(ids, trace.prepared.keys().cloned().collect());
            if mode == Mode::Observe {
                let (inventory, xml) = fingerprints(&rendered);
                let groups: Vec<_> = counts
                    .iter()
                    .map(|(&(kind, state), row)| {
                        // The exact ID checks above prove one decode and one file per row.
                        serde_json::json!({
                            "kind": kind, "state": state, "registered_ir": has_ir_codec(kind),
                            "rows": row.rows, "stored": row.stored, "normalized": row.normalized,
                            "upgraded": row.upgraded, "decodes": row.rows, "fields": row.fields,
                            "files": row.rows,
                        })
                    })
                    .collect();
                let observation = serde_json::json!({
                    "platform": platform,
                    "workers": ibcmd_parallel::install_memory_bound_or_inline(rayon::current_num_threads),
                    "archive": rows.len(), "texts": texts.len(), "descriptors": ids.len(),
                    "outside_descriptors": rows.len() - ids.len(),
                    "inventory_sha256": inventory, "xml_sha256": xml, "groups": groups,
                });
                eprintln!("\ndescriptor_observation {observation}");
            }
            let normalized_total: usize = counts.values().map(|c| c.normalized).sum();
            let upgraded_total: usize = counts.values().map(|c| c.upgraded).sum();
            for ((kind, state), row) in counts {
                let Counts {
                    rows: count,
                    stored,
                    normalized,
                    upgraded,
                    fields,
                } = row;
                let parsed = stored + normalized + upgraded;
                eprintln!(
                    "{platform} {kind} registered_ir={} {state} rows={count} parses={parsed} stored={stored} normalized={normalized} upgraded={upgraded} decodes={count} fields={fields} files={count}",
                    has_ir_codec(kind)
                );
            }
            eprintln!(
                "{platform} archive={} texts={} descriptors={} outside_descriptors={} normalized={normalized_total} upgraded={upgraded_total} parses={}",
                rows.len(),
                texts.len(),
                ids.len(),
                rows.len() - ids.len(),
                ids.len() + normalized_total + upgraded_total
            );
        }
        retained.push((model, rendered));
    }
    // GetProcessTimes can be too coarse for a short stage. Do not
    // represent an unavailable or sub-tick sample as zero CPU cost.
    if cpu_available && !cpu.contains(&0) {
        let [prepare, index, output] = cpu;
        eprintln!("descriptor_cpu_ms prepare={prepare} index={index} output={output}");
    }
    let workers = ibcmd_parallel::install_memory_bound_or_inline(rayon::current_num_threads);
    eprintln!(
        "\ndescriptor_ms workers={workers} prepare={:.3} index={:.3} output={:.3} projection={:.3}",
        prepare.as_secs_f64() * 1000.,
        index.as_secs_f64() * 1000.,
        output.as_secs_f64() * 1000.,
        projection.as_secs_f64() * 1000.
    );
}
