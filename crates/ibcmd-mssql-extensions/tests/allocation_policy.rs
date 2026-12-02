//! Allocation failure is process-global: each armed case runs in a child of
//! this integration-test binary, never in a parallel library-test process.
use std::process::{Command, Output};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use ibcmd_core::storage::Sha256Digest;
use ibcmd_mssql_extensions::mssql_extension_stage::{
    ConfigInfoIdentity, ExtensionStageError, ExtensionStageRow, generate_configinfo_manifest,
    validate_configinfo_manifest,
};
use uuid::Uuid;

const ROWS: usize = 262_145;
const CASE_ENV: &str = "IBCMD_CAS_ALLOCATION_CHILD";
const TEST_NAME: &str = "manifest_sort_keeps_allocation_failures_in_the_resource_result";

static ARMED: AtomicBool = AtomicBool::new(false);
static MATCHES: AtomicUsize = AtomicUsize::new(0);
static FAIL_AT: AtomicUsize = AtomicUsize::new(0);

// Production lib.rs forbids unsafe code. Only this test allocator forwards the
// standard allocator interface, returning null for one selected allocation.
#[allow(unsafe_code)]
mod allocator {
    use super::*;
    use std::alloc::{GlobalAlloc, Layout, System};

    pub struct FaultAllocator;

    // SAFETY: System receives unchanged pointer/layout pairs. The only injected
    // behavior is a null alloc result, which GlobalAlloc explicitly permits.
    unsafe impl GlobalAlloc for FaultAllocator {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            if ARMED.load(Ordering::Relaxed)
                && layout.size() == ROWS * std::mem::size_of::<&ExtensionStageRow>()
            {
                let ordinal = MATCHES.fetch_add(1, Ordering::Relaxed) + 1;
                if ordinal == FAIL_AT.load(Ordering::Relaxed) {
                    return std::ptr::null_mut();
                }
            }
            // SAFETY: the caller supplied a valid allocation layout.
            unsafe { System.alloc(layout) }
        }

        unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
            // SAFETY: allocation and reallocation are delegated to System, so
            // the caller's original layout/pointer retain their provenance.
            unsafe { System.dealloc(pointer, layout) }
        }

        unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
            // SAFETY: the caller's valid System allocation and requested size
            // are forwarded without replacing or dereferencing the pointer.
            unsafe { System.realloc(pointer, layout, size) }
        }
    }
}

#[global_allocator]
static ALLOCATOR: allocator::FaultAllocator = allocator::FaultAllocator;

fn child(case: usize) -> Output {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", TEST_NAME, "--nocapture", "--test-threads=1"])
        .env(CASE_ENV, case.to_string())
        .output()
        .unwrap()
}

fn output_line(output: &Output, marker: &str) -> String {
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .find_map(|line| line.find(marker).map(|offset| line[offset..].to_owned()))
        .unwrap_or_else(|| panic!("missing {marker}: {text}"))
}

fn run_child(case: usize) {
    // Multiplication by 73 permutes this cardinality. Both stable and unstable
    // sorting must produce the same complete name order because names are unique.
    let rows = (0..ROWS)
        .map(|index| {
            ExtensionStageRow::new(
                Uuid::from_u128(((index * 73) % ROWS) as u128).to_string(),
                vec![3, 0],
            )
        })
        .collect::<Vec<_>>();
    let identity = ConfigInfoIdentity {
        storage_format: 80_327,
        configuration_id: Uuid::nil(),
        descriptor: Vec::new(),
    };

    FAIL_AT.store(case, Ordering::Relaxed);
    ARMED.store(true, Ordering::Relaxed);
    let result = generate_configinfo_manifest(&identity, &rows);
    ARMED.store(false, Ordering::Relaxed);
    // All reporting, assertions and buffer destruction happen after disarming.
    let allocations = MATCHES.load(Ordering::Relaxed);
    if case == 1 {
        assert!(matches!(result, Err(ExtensionStageError::Resource(_))));
        assert_eq!(allocations, 1);
        println!("RESOURCE first-order-reservation allocations={allocations}");
        return;
    }
    let bytes = result.unwrap();
    if case == 2 {
        assert_eq!(allocations, 1, "sorting must not allocate a scratch buffer");
    }
    let manifest = validate_configinfo_manifest(&bytes).unwrap();
    assert_eq!(manifest.entries.len(), ROWS);
    for (index, entry) in manifest.entries.iter().enumerate() {
        assert_eq!(
            entry.logical_name,
            Uuid::from_u128(index as u128).to_string()
        );
    }
    println!(
        "OUTPUT bytes={} sha256={} allocations={allocations}",
        bytes.len(),
        Sha256Digest::for_bytes(&bytes)
    );
    // Exact bytes measured from the original stable-sort implementation on this
    // generated graph, independent of injected failure and allocation strategy.
    assert_eq!(
        Sha256Digest::for_bytes(&bytes).to_string(),
        "68b126690d72e118ca63733f8a47f4c76f704181d89e6850320b2ce49589512b"
    );
}

#[test]
fn manifest_sort_keeps_allocation_failures_in_the_resource_result() {
    if let Ok(case) = std::env::var(CASE_ENV) {
        run_child(case.parse().unwrap());
        return;
    }
    let normal = child(0);
    assert!(normal.status.success(), "normal child: {normal:?}");
    println!("normal: {}", output_line(&normal, "OUTPUT"));
    let first = child(1);
    assert!(first.status.success(), "first reservation child: {first:?}");
    println!("first: {}", output_line(&first, "RESOURCE"));
    assert!(output_line(&first, "RESOURCE").contains("allocations=1"));
    let second = child(2);
    assert!(
        second.status.success(),
        "second allocation child must return, not abort: {second:?}"
    );
    assert_eq!(
        output_line(&normal, "OUTPUT"),
        output_line(&second, "OUTPUT")
    );
}
