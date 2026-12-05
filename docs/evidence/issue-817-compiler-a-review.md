# Compiler Source resource policy: review corrections (#817)

This increment corrects five failures in the explicit compiler-library Source
route. Public source intake and CF command selection remain a separate component;
this is not evidence that the complete command chain or issue #817 is finished.

| Failure | Correction | Permanent proof |
| --- | --- | --- |
| Persistent cancellation during Format15 output was returned as retryable IO Interrupted | Latch the first typed cause and stop the sink with a nonretryable IO error | Module-blob resource_cancellation integration subprocess, with a watchdog against the previous hang |
| EPF/ERF root lookup used the contained root instead of the physical main UUID | Resolve the scope main UUID while checking the original semantic owner | External processor and report, both Bounded and Source, including owned forms and suffixed entries |
| Source identities and compiler inventories allocated proportional ownership through infallible copies and collections | Explicit checked identity projection, moved validated envelopes, checked borrowed indexes and unique-key allocation-free sorting | Isolated failures of outer identity vector, generated vector and both kind copies; full large graph/bootstrap inventories; lexical refusal and output comparisons |
| Bootstrap asset/family/patch adapters flattened resource and interruption causes into text | Move and retain the original StorageBuildError, with operation_interrupted/resource_exhausted discriminators | Typed cause checks and cancellation at every callback checkpoint of full and module-overlay compiles |
| Empty checked patches did not consult cancellation | Entry/completion checks for owned construction, digest, preflight and consuming output | Empty operation cancellation tests |

The test-only checkpoint precedes the implementation. Four regressions first
failed for their actual runtime assertions; the typed-bootstrap test initially
had a test lifetime compile error, which is not RED evidence. After correcting
that test, it failed with patch_invalid instead of operation_interrupted before
the typed-error correction.

Source policy is selected only by explicit additive APIs. Existing identity
projection functions remain bounded compatibility entry points; policy is never
inferred from the canonical graph. The private kind ownership uses String so
checked copies retain allocator-provided spare capacity without an infallible
boxed shrink. Retained capacity is accounted for. ReferenceKind remains boxed,
and all token, suffix, UUID, serde and profile rules remain unchanged.

The isolated allocation harness permits unsafe only in its minimal
System-forwarding allocator module. The complete production families library
forbids unsafe; ordinary integration code inherits deny. It arms one exact
allocation only after fixture construction and resets before assertions.

Validation uses the six affected crate libraries, both isolated integration
harnesses, all-target clippy with warnings denied, formatting, the physical
adapter policy guard and strict pinned OpenSpec validation. Former 512 MiB and
262144 boundaries are generated at runtime and preserve complete content and
inventory comparisons. No native executable or new database is needed.

The complete affected-library run passed 945 tests (compiler 164, families 123,
core 238, XML 359, module-blob 26 and V8 35); XML retained one existing ignored
test. Both isolated harnesses passed four tests, including all four allocation
failure modes. After two semantics-preserving needless-borrow corrections,
all-target clippy and 159 small compiler tests passed again; the five expensive
boundary cases belong to the preceding complete run. The allocator harness also
passed after its equivalent size_of_val lint correction. Final integrated CI is
still required after merging this component.

Only two existing bootstrap protocol-family fingerprints increase by one in the
reviewed policy baseline. Every other baseline record remains unchanged; no new
EMPTY file entry is introduced.

Remaining resource frontiers include public intake/CF selection, intermediate
scalar and family body models, canonical model/intake validation allocations,
and the old ModuleContainer importer's legacy reader/owned decoding. This
increment neither bypasses their validation nor calls the whole route unlimited.

The subsequent DEFLATE correction preserves actual output-reserve failures as
StorageBuildError::AllocationFailed through special-row and bootstrap adapters.
Previously IO OutOfMemory from the checked compressor became Deflate and then
family_compiler_rejected. An isolated one-shot allocator regression now exercises
the actual 8-byte raw sink and 24-byte public root/bootstrap output failures;
bootstrap must return resource_exhausted with the typed origin. Its tiny fixture
uses a measured test-only callback checkpoint and verifies the actual single
reserve hit. Initial import/type compilation errors and an exploratory fault at
an unrelated later allocation are excluded from RED evidence. The permanent
runtime RED asserts the actual Deflate and family_compiler_rejected failures.
Other IO kinds and the original cancellation cause retain their classifications;
bounded compression and compressed bytes are unchanged. Production unsafe and
lint/dependency policies are unchanged. Large boundary runs need no repetition
for this error-only adapter correction; final integrated CI remains mandatory.
