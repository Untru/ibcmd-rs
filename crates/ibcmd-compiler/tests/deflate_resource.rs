//! Tiny one-shot compressor reserve failures run only in isolated subprocesses.
use ibcmd_compiler::compiler::{
    bootstrap::compile_bootstrap_source_tree_with_policy,
    graph::{ObjectStorageRoute, build_bootstrap_graph},
    identity::collect_bootstrap_identities,
    root::{SpecialEntryBuildError, compile_root, compile_root_with_policy},
    version::SpecialEntryProfile,
};
use ibcmd_compiler_families::profile_registry::load_bundled_profile_registry;
use ibcmd_core::version::XmlDialect;
use ibcmd_core::{
    artifact::ProfileId,
    diagnostic::{ObjectPath, PathSegment, PropertyPath},
    identity::{LogicalIdentity, ObjectUuid},
    model::{CanonicalConfiguration, CanonicalObject, CanonicalObjectParts, MetadataKind},
    provenance::{CanonicalAnchor, SourceProvenance},
    source_policy::SourceOperationPolicy,
    storage::StorageBuildError,
    validate::validate_configuration,
};
use ibcmd_xml::source_tree::{SourceEntry, SourcePath, SourceTree};
use std::{error::Error, process::Command};

// Sole test-only unsafe allowance; package production lint policy is unchanged.
#[allow(unsafe_code)]
mod allocator {
    use std::{
        alloc::{GlobalAlloc, Layout, System},
        ptr,
        sync::atomic::{AtomicUsize, Ordering},
    };
    static OBSERVE: AtomicUsize = AtomicUsize::new(0);
    static LAST_CHECK: AtomicUsize = AtomicUsize::new(0);
    static CHECK: AtomicUsize = AtomicUsize::new(0);
    static FAIL: AtomicUsize = AtomicUsize::new(0);
    static HITS: AtomicUsize = AtomicUsize::new(0);
    struct OneFailure;
    unsafe impl GlobalAlloc for OneFailure {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            if layout.size() == OBSERVE.load(Ordering::SeqCst) {
                LAST_CHECK.store(CHECK.load(Ordering::SeqCst), Ordering::SeqCst);
            }
            if FAIL
                .compare_exchange(layout.size(), 0, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
            {
                HITS.fetch_add(1, Ordering::SeqCst);
                return ptr::null_mut();
            }
            unsafe { System.alloc(layout) }
        }
        unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
            unsafe { System.dealloc(pointer, layout) }
        }
    }
    #[global_allocator]
    static ALLOCATOR: OneFailure = OneFailure;
    pub fn begin(observe: usize) {
        OBSERVE.store(observe, Ordering::SeqCst);
        LAST_CHECK.store(0, Ordering::SeqCst);
        CHECK.store(0, Ordering::SeqCst);
        HITS.store(0, Ordering::SeqCst);
    }
    pub fn checkpoint() -> usize {
        CHECK.fetch_add(1, Ordering::SeqCst) + 1
    }
    pub fn arm(size: usize) {
        assert_ne!(size, 0);
        FAIL.store(size, Ordering::SeqCst);
    }
    pub fn finish() -> (usize, usize) {
        FAIL.store(0, Ordering::SeqCst);
        OBSERVE.store(0, Ordering::SeqCst);
        (
            LAST_CHECK.load(Ordering::SeqCst),
            HITS.load(Ordering::SeqCst),
        )
    }
}

const UUID: &str = "10000000-0000-4000-8000-000000000001";
const CONFIGURATION: &str = r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20"><Configuration uuid="10000000-0000-4000-8000-000000000001"><Properties><Name>Own</Name><Synonym/><Comment/><DefaultRunMode>ManagedApplication</DefaultRunMode><ScriptVariant>English</ScriptVariant><CompatibilityMode>Version8_3_24</CompatibilityMode></Properties><ChildObjects/></Configuration></MetaDataObject>"#;

fn is_allocation(error: &(dyn Error + 'static)) -> bool {
    let mut current = Some(error);
    while let Some(error) = current {
        if matches!(
            error.downcast_ref::<StorageBuildError>(),
            Some(StorageBuildError::AllocationFailed {
                resource: "bootstrap raw deflate output",
                ..
            })
        ) {
            return true;
        }
        current = error.source();
    }
    false
}

#[test]
fn allocation_child() {
    let Ok(mode) = std::env::var("IBCMD_DEFLATE_RESOURCE_CHILD") else {
        return;
    };
    if mode == "raw" {
        allocator::begin(0);
        let result = ibcmd_module_blob::deflate_raw_with_compression_checked(
            b"text",
            flate2::Compression::best(),
            &mut || {
                if allocator::checkpoint() == 2 {
                    allocator::arm(8);
                }
                Ok(())
            },
        );
        let (_, hits) = allocator::finish();
        assert_eq!(hits, 1);
        assert_eq!(
            result
                .unwrap_err()
                .downcast::<std::io::Error>()
                .unwrap()
                .kind(),
            std::io::ErrorKind::OutOfMemory
        );
        return;
    }
    let target = load_bundled_profile_registry()
        .unwrap()
        .get(&ProfileId::parse("platform-8.3.27.1989").unwrap())
        .unwrap()
        .clone();
    let profile = SpecialEntryProfile::from_effective(&target).unwrap();
    let path = ObjectPath::new(vec![PathSegment::name("Own").unwrap()]).unwrap();
    let object = CanonicalObject::new(CanonicalObjectParts::new(
        LogicalIdentity::new(ObjectUuid::parse(UUID).unwrap(), path.clone()),
        MetadataKind::new("Configuration").unwrap(),
        SourceProvenance::new(
            ProfileId::parse("clean:deflate").unwrap(),
            CanonicalAnchor::new(path, PropertyPath::root()),
        ),
    ))
    .unwrap();
    let model = CanonicalConfiguration::new(vec![object]).unwrap();
    let validated = validate_configuration(&model).unwrap();
    let identities = collect_bootstrap_identities(&validated).unwrap();
    let graph = build_bootstrap_graph(
        &identities,
        target.id.clone(),
        vec![ObjectStorageRoute::new(ObjectUuid::parse(UUID).unwrap(), Vec::new()).unwrap()],
    )
    .unwrap();
    let baseline = compile_root(&graph, &profile).unwrap();
    let payload = baseline.outcome().compiled_payload().unwrap();
    // Small DEFLATE output is one write; Vec<u8>'s minimum initial capacity is 8.
    let reserve = payload.bytes().len().max(8);
    assert!(reserve < 128, "the fixture must stay tiny");
    if mode == "root" {
        allocator::begin(reserve);
        let healthy =
            compile_root_with_policy(&graph, &profile, SourceOperationPolicy::Source, &mut || {
                allocator::checkpoint();
                Ok(())
            });
        let (checkpoint, hits) = allocator::finish();
        assert_eq!(healthy.unwrap(), baseline);
        assert_eq!(hits, 0);
        assert_ne!(checkpoint, 0);
        allocator::begin(0);
        let result =
            compile_root_with_policy(&graph, &profile, SourceOperationPolicy::Source, &mut || {
                if allocator::checkpoint() == checkpoint {
                    allocator::arm(reserve);
                }
                Ok(())
            });
        let (_, hits) = allocator::finish();
        assert_eq!(hits, 1);
        let error = result.unwrap_err();
        assert!(
            matches!(
                error,
                SpecialEntryBuildError::Storage(StorageBuildError::AllocationFailed { .. })
            ),
            "actual checked compressor allocation lost: {error:?}"
        );
        assert!(is_allocation(&error));
        return;
    }
    assert_eq!(mode, "bootstrap");
    let tree = SourceTree::new(vec![
        SourceEntry::from_bytes(
            SourcePath::new("Configuration.xml").unwrap(),
            CONFIGURATION.as_bytes().to_vec(),
        )
        .unwrap(),
    ])
    .unwrap();
    let dialect = XmlDialect::parse("2.20").unwrap();
    allocator::begin(0);
    let healthy = compile_bootstrap_source_tree_with_policy(
        &tree,
        dialect.clone(),
        &target,
        SourceOperationPolicy::Source,
        &mut || {
            allocator::checkpoint();
            Ok(())
        },
    );
    let (_, hits) = allocator::finish();
    assert!(healthy.is_ok(), "healthy fixture: {healthy:?}");
    assert_eq!(hits, 0);
    // Measured on this exact tiny fixture: the root DEFLATE data-write check.
    // Single reserve-hit and typed-origin assertions prevent a different
    // allocation site from silently becoming a passing fault-injection test.
    let checkpoint = 96;
    allocator::begin(0);
    let result = compile_bootstrap_source_tree_with_policy(
        &tree,
        dialect,
        &target,
        SourceOperationPolicy::Source,
        &mut || {
            if allocator::checkpoint() == checkpoint {
                allocator::arm(reserve);
            }
            Ok(())
        },
    );
    let (_, hits) = allocator::finish();
    assert_eq!(hits, 1);
    let error = result.unwrap_err();
    assert_eq!(
        error.code(),
        "resource_exhausted",
        "actual checked compressor allocation lost: {error}"
    );
    assert!(
        is_allocation(&error),
        "original typed output-reserve cause lost: {error}"
    );
}

#[test]
fn checked_deflate_allocation_errors_remain_typed_in_public_compilers() {
    let mut failures = Vec::new();
    for mode in ["raw", "root", "bootstrap"] {
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "allocation_child", "--nocapture"])
            .env("IBCMD_DEFLATE_RESOURCE_CHILD", mode)
            .status()
            .unwrap();
        if !status.success() {
            failures.push((mode, status));
        }
    }
    assert!(
        failures.is_empty(),
        "isolated output-reserve failures: {failures:?}"
    );
}
