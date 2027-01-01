//! Test-only observation of the descriptor pipeline. Keep traces per plan:
//! unrelated exports can run concurrently in this test binary.
use super::*;
use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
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
    pub(super) fn assert_decodes(&self, platform: &str, ids: &BTreeSet<String>) {
        let decoded = self.decoded.lock().unwrap();
        assert!(
            exactly_once(ids, &decoded),
            "{platform}: missing or duplicate decode"
        );
    }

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
                PreparedDescriptor::Malformed(_) => ("Malformed", 0),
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

pub(super) fn check_combined() {
    for (platform, version) in CASES {
        run(platform, version, 1, true);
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
    run(platform, version, copies, false);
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

// Keep recompiled descriptors first, in the caller's discovery order. The
// configuration root and every other row still come from the same full CF.
pub(super) fn combined_rows(
    archive: &ibcmd_cf::archive::PackedCfArchive,
    mut rows: Vec<ConfigRow>,
) -> Vec<ConfigRow> {
    let replaced: BTreeSet<_> = rows.iter().map(|row| row.file_name.clone()).collect();
    assert_eq!(replaced.len(), rows.len());
    for entry in archive.entries() {
        if !replaced.contains(entry.name()) {
            rows.push(config_row_from_binary(BinaryConfigRow {
                file_name: entry.name().to_owned(),
                part_no: 0,
                data_size: entry.payload().len() as i64,
                binary: entry.payload().to_vec(),
            }));
        }
    }
    assert_eq!(rows.len(), archive.entries().len());
    rows
}

pub(super) fn combined_plan(
    rows: &[ConfigRow],
    version: InfobaseConfigSourceVersion,
) -> (ModelPlan, Vec<MetadataTextRow>, Vec<ConfigRow>) {
    let files = rows.iter().map(|row| row.file_name.clone()).collect();
    assert!(
        check_reference_inventory(
            config_versions_blob(rows).unwrap().as_deref(),
            &files,
            VersionsBlobOrigin::CfStorageImage,
            InventoryRequirement::AllowExtraRows,
        )
        .unwrap(),
        "combined CF must prove its inventory"
    );
    let (audit, mut inputs) = audit_for_model(rows, true);
    let texts = audit.rows;
    validate_interfaces_with_inputs(&texts, &mut inputs, version.as_str()).unwrap();
    let plan = ModelPlan::from_rows(rows, &texts, version, true, inputs, Some(&files));
    assert!(plan.has_root());
    let predefined = plan.predefined_body_file_names();
    let items = rows
        .iter()
        .filter(|r| predefined.contains(&r.file_name))
        .cloned()
        .collect();
    (plan, texts, items)
}

fn run(platform: &str, version: InfobaseConfigSourceVersion, copies: usize, check: bool) {
    let mut prepare = Duration::ZERO;
    let mut index = Duration::ZERO;
    let mut output = Duration::ZERO;
    let mut retained = Vec::new();
    for _ in 0..copies {
        let start = Instant::now();
        let (root, archive) = combined_archive(platform);
        let rows = combined_rows(&archive, Vec::new());
        let (mut plan, texts, items) = combined_plan(&rows, version);
        assert!(!plan.owned.is_empty());
        for (owner, _, _) in &plan.owned {
            assert!(
                matches!(plan.inputs[owner].tree.get(), Some(Ok(_))),
                "{platform}/{owner}: ownership must retain the stored tree for decoding"
            );
        }
        prepare += start.elapsed();
        let mut parses = BTreeMap::<String, Arc<Parses>>::new();
        if check {
            plan.trace = Some(Trace::default());
            for (id, input) in &plan.inputs {
                parses.insert(id.clone(), input.parses.clone());
            }
        }
        let start = Instant::now();
        let model = ModelExport::build(plan, &rows, &texts, &items, None, None, None).unwrap();
        index += start.elapsed();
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
            if is_independent_leaf(kind) || DeferredDescriptor::requires_reference_validation(kind)
            {
                assert!(
                    matches!(prepared.descriptor, PreparedDescriptor::Xml(_)),
                    "{platform}/{kind}/{id}"
                );
            } else if matches!(kind, "DefinedType" | "SessionParameter") {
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
            trace.assert_decodes(platform, &ids);
            assert_eq!(ids, trace.prepared.keys().cloned().collect());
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
    let workers = ibcmd_parallel::install_memory_bound_or_inline(rayon::current_num_threads);
    eprintln!(
        "descriptor_ms workers={workers} prepare={:.3} index={:.3} output={:.3}",
        prepare.as_secs_f64() * 1000.,
        index.as_secs_f64() * 1000.,
        output.as_secs_f64() * 1000.
    );
}
