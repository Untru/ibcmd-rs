//! One-shot allocation failures stay isolated from the other tests.
use ibcmd_compiler_families::compiler::identity::{
    BootstrapObjectIdentity, collect_bootstrap_identities_with_policy,
};
use ibcmd_core::{
    artifact::ProfileId,
    diagnostic::{ObjectPath, PathSegment, PropertyPath},
    identity::{LogicalIdentity, ObjectUuid},
    model::{
        CanonicalConfiguration, CanonicalObject, CanonicalObjectParts, GeneratedType,
        GeneratedTypeKind, MetadataKind,
    },
    provenance::{CanonicalAnchor, SourceProvenance},
    source_policy::SourceOperationPolicy,
    storage::StorageBuildError,
    validate::{ValidatedConfiguration, validate_configuration},
};
use std::{error::Error, process::Command};

// Production lib forbids unsafe; only this System-forwarding test allocator is
// allowed to inject one failure in its own child process.
#[allow(unsafe_code)]
mod allocator {
    use std::{
        alloc::{GlobalAlloc, Layout, System},
        ptr,
        sync::atomic::{AtomicUsize, Ordering},
    };
    static SIZE: AtomicUsize = AtomicUsize::new(0);
    static HITS: AtomicUsize = AtomicUsize::new(0);
    struct OneFailure;
    unsafe impl GlobalAlloc for OneFailure {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            if SIZE
                .compare_exchange(layout.size(), 0, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
            {
                HITS.fetch_add(1, Ordering::SeqCst);
                return ptr::null_mut();
            }
            unsafe { System.alloc(layout) }
        }
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            unsafe { System.dealloc(ptr, layout) }
        }
    }
    #[global_allocator]
    static ALLOCATOR: OneFailure = OneFailure;
    pub fn arm(size: usize) {
        assert_ne!(size, 0);
        SIZE.store(size, Ordering::SeqCst);
    }
    pub fn finish() -> usize {
        SIZE.store(0, Ordering::SeqCst);
        HITS.load(Ordering::SeqCst)
    }
}

fn model() -> CanonicalConfiguration {
    let profile = ProfileId::parse("clean:allocation").unwrap();
    let make = |n: u32, kind: &str| {
        let path = ObjectPath::new(vec![PathSegment::name(&format!("Own{n}")).unwrap()]).unwrap();
        let provenance = SourceProvenance::new(
            profile.clone(),
            CanonicalAnchor::new(path.clone(), PropertyPath::root()),
        );
        let mut parts = CanonicalObjectParts::new(
            LogicalIdentity::new(
                ObjectUuid::parse(&format!("73000000-0000-4000-8000-{n:012x}")).unwrap(),
                path,
            ),
            MetadataKind::new(kind).unwrap(),
            provenance,
        );
        if n == 2 {
            parts.generated_types = [3, 4]
                .into_iter()
                .map(|g| {
                    GeneratedType::new(
                        ObjectUuid::parse(&format!("73000000-0000-4000-8000-{g:012x}")).unwrap(),
                        GeneratedTypeKind::new("Object").unwrap(),
                    )
                })
                .collect();
        }
        CanonicalObject::new(parts).unwrap()
    };
    CanonicalConfiguration::new_with_policy(
        vec![make(1, "Configuration"), make(2, "CommonModule")],
        SourceOperationPolicy::Source,
    )
    .unwrap()
}
fn source_projection(
    validated: &ValidatedConfiguration<'_>,
) -> Result<
    ibcmd_compiler_families::compiler::identity::BootstrapIdentities,
    ibcmd_compiler_families::compiler::identity::BootstrapIdentityError,
> {
    // Explicit Source projection; the old bounded public function remains compatible.
    collect_bootstrap_identities_with_policy(validated, SourceOperationPolicy::Source, &mut || {
        Ok(())
    })
}
#[test]
fn allocation_child() {
    let Ok(mode) = std::env::var("IBCMD_IDENTITY_ALLOC_CHILD") else {
        return;
    };
    let model = model();
    let validated = validate_configuration(&model).unwrap();
    let size = match mode.as_str() {
        "outer" => std::mem::size_of::<BootstrapObjectIdentity>() * model.objects().len(),
        "generated" => std::mem::size_of_val(model.objects()[1].generated_types()),
        "kind" => model.objects()[0].kind().as_str().len(),
        "generated-kind" => model.objects()[1].generated_types()[0]
            .kind()
            .as_str()
            .len(),
        _ => panic!("unknown allocation probe"),
    };
    allocator::arm(size);
    let result = source_projection(&validated);
    let hits = allocator::finish();
    assert_eq!(hits, 1, "exact intended allocation did not fail");
    let error = result.expect_err("one-shot allocation must be a resource error");
    let mut cause: Option<&(dyn Error + 'static)> = Some(&error);
    let mut resource = false;
    while let Some(current) = cause {
        if matches!(
            current.downcast_ref::<StorageBuildError>(),
            Some(StorageBuildError::AllocationFailed { .. })
        ) {
            resource = true;
        }
        cause = current.source();
    }
    assert!(resource, "lost typed resource error: {error}");
}
#[test]
fn source_identity_allocation_failures_return_instead_of_aborting() {
    for mode in ["outer", "generated", "kind", "generated-kind"] {
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "allocation_child", "--nocapture"])
            .env("IBCMD_IDENTITY_ALLOC_CHILD", mode)
            .status()
            .unwrap();
        assert!(
            status.success(),
            "isolated Source identity {mode} allocation aborted or failed: {status}"
        );
    }
}
