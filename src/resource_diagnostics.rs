//! A Source operation's resource abort must retain its type across stage
//! collection, checked readers and public diagnostics. Explicit compatibility
//! quotas and body/format/semantic refusals are a different contract.

use std::{error::Error, io};

use ibcmd_cf::payload::{PayloadDecodeError, PayloadEncodeError};
use ibcmd_core::{
    limits::ResourceLimitError,
    storage::{StorageBuildError, StoragePatchBuildError},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SourceResourceKind {
    Interrupted,
    Exhausted,
    IoOutOfMemory,
}

impl SourceResourceKind {
    pub(crate) const fn diagnostic_code(self) -> &'static str {
        match self {
            Self::Interrupted => "operation_interrupted",
            Self::Exhausted | Self::IoOutOfMemory => "resource_exhausted",
        }
    }
}

/// Returns the first precise resource cause, including standalone counter
/// errors which do not wrap a StorageBuildError. Never match diagnostic text.
pub(crate) fn source_resource_failure<'a>(
    error: &'a (dyn Error + 'static),
) -> Option<(SourceResourceKind, &'a (dyn Error + 'static))> {
    let mut current = Some(error);
    while let Some(cause) = current {
        let kind = if matches!(
            cause.downcast_ref::<StorageBuildError>(),
            Some(StorageBuildError::Interrupted(_))
        ) {
            Some(SourceResourceKind::Interrupted)
        } else if matches!(
            cause.downcast_ref::<StorageBuildError>(),
            Some(
                StorageBuildError::AllocationFailed { .. }
                    | StorageBuildError::RetainedByteCountOverflow
            )
        ) || matches!(
            cause.downcast_ref::<StoragePatchBuildError>(),
            Some(StoragePatchBuildError::RetainedByteCountOverflow)
        ) || matches!(
            cause.downcast_ref::<PayloadEncodeError>(),
            Some(PayloadEncodeError::CounterOverflow)
        ) || matches!(
            cause.downcast_ref::<PayloadDecodeError>(),
            Some(PayloadDecodeError::CounterOverflow)
        ) || matches!(
            cause.downcast_ref::<ResourceLimitError>(),
            Some(ResourceLimitError::CounterOverflow { .. })
        ) {
            Some(SourceResourceKind::Exhausted)
        } else if cause
            .downcast_ref::<io::Error>()
            .is_some_and(|error| error.kind() == io::ErrorKind::OutOfMemory)
        {
            Some(SourceResourceKind::IoOutOfMemory)
        } else {
            None
        };
        if let Some(kind) = kind {
            return Some((kind, cause));
        }
        current = cause.source();
    }
    None
}

#[cfg(test)]
pub(crate) mod test_cases {
    use ibcmd_cf::payload::{PayloadDecodeError, PayloadEncodeError};
    use ibcmd_core::{
        limits::ResourceLimitError,
        storage::{StorageBuildError, StoragePatchBuildError},
    };
    use ibcmd_xml::source_tree::SourceTreeError;
    use std::io;

    pub(crate) struct Case {
        pub label: &'static str,
        pub error: anyhow::Error,
        pub expected: Option<&'static str>,
    }

    pub(crate) fn cases() -> Vec<Case> {
        fn case(
            label: &'static str,
            error: impl std::error::Error + Send + Sync + 'static,
            expected: Option<&'static str>,
        ) -> Case {
            Case {
                label,
                error: anyhow::Error::new(error).context("synthetic outer stage"),
                expected,
            }
        }
        let exhausted = Some("resource_exhausted");
        vec![
            case(
                "storage interruption",
                StorageBuildError::Interrupted("test".into()),
                Some("operation_interrupted"),
            ),
            case(
                "storage allocation",
                StorageBuildError::AllocationFailed {
                    resource: "test",
                    reason: "synthetic".into(),
                },
                exhausted,
            ),
            case(
                "storage retained count",
                StorageBuildError::RetainedByteCountOverflow,
                exhausted,
            ),
            case(
                "standalone patch retained count",
                StoragePatchBuildError::RetainedByteCountOverflow,
                exhausted,
            ),
            case(
                "raw encoder counter",
                PayloadEncodeError::CounterOverflow,
                exhausted,
            ),
            case(
                "raw decoder counter",
                PayloadDecodeError::CounterOverflow,
                exhausted,
            ),
            case(
                "nested resource counter",
                PayloadDecodeError::Limit(ResourceLimitError::CounterOverflow {
                    counter: "synthetic decode",
                }),
                exhausted,
            ),
            case(
                "direct descriptor read OOM",
                SourceTreeError::Io(io::Error::from(io::ErrorKind::OutOfMemory)),
                exhausted,
            ),
            case(
                "genuine ratio limit",
                PayloadDecodeError::Limit(ResourceLimitError::CompressionRatioExceeded {
                    maximum: 200,
                    encoded: 1,
                    decoded: 201,
                }),
                None,
            ),
            case(
                "explicit patch count limit",
                StoragePatchBuildError::TooManyEntries {
                    maximum: 1,
                    actual: 2,
                },
                None,
            ),
            case(
                "invalid deflate",
                PayloadDecodeError::InvalidDeflate(
                    "counter overflow text is not a typed resource error".into(),
                ),
                None,
            ),
            case(
                "exact mismatch",
                PayloadDecodeError::PlaintextMismatch,
                None,
            ),
            case(
                "ordinary file error",
                SourceTreeError::Io(io::Error::from(io::ErrorKind::PermissionDenied)),
                None,
            ),
        ]
    }
}
