//! The resource boundary of one stage invocation. Only portable, ordinary
//! base-free CF bootstrap opts into Source; all other stage callers retain
//! the existing compatibility behavior.

use anyhow::Result;
use ibcmd_core::source_policy::SourceOperationPolicy;
use ibcmd_core::storage::{StorageBuildError, StoragePatchBuildError};
use std::{fs, path::Path};

#[derive(Clone, Copy)]
pub(super) struct StageResources<'a> {
    pub policy: SourceOperationPolicy,
    check: &'a (dyn Fn() -> Result<(), StorageBuildError> + Sync),
}

impl<'a> StageResources<'a> {
    pub fn bounded() -> Self {
        Self {
            policy: SourceOperationPolicy::Bounded,
            check: &|| Ok(()),
        }
    }

    #[cfg(not(feature = "platform-oracle"))]
    pub fn source(check: &'a (dyn Fn() -> Result<(), StorageBuildError> + Sync)) -> Self {
        Self {
            policy: SourceOperationPolicy::Source,
            check,
        }
    }

    pub fn is_source(self) -> bool {
        self.policy == SourceOperationPolicy::Source
    }

    pub fn check(self) -> Result<(), StorageBuildError> {
        (self.check)()
    }

    pub fn reserve<T>(
        self,
        values: &mut Vec<T>,
        additional: usize,
        resource: &'static str,
    ) -> Result<()> {
        self.check()?;
        if self.is_source() {
            values
                .try_reserve(additional)
                .map_err(|error| allocation(resource, error))?;
        } else {
            values.reserve(additional);
        }
        Ok(())
    }

    pub fn read(self, path: &Path) -> Result<Vec<u8>> {
        if self.is_source() {
            Ok(ibcmd_xml::source_tree::read_regular_source_bytes_checked(
                path,
                &mut || self.check(),
            )?)
        } else {
            Ok(fs::read(path)?)
        }
    }

    pub fn deflate(self, bytes: &[u8]) -> Result<Vec<u8>> {
        if !self.is_source() {
            return crate::module_blob::deflate_raw(bytes);
        }
        let result = ibcmd_module_blob::deflate_raw_checked(bytes, &mut || {
            self.check().map_err(anyhow::Error::new)
        });
        result.map_err(|error| {
            if error.chain().any(|cause| {
                cause
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|error| error.kind() == std::io::ErrorKind::OutOfMemory)
            }) {
                allocation("stage row DEFLATE", error).into()
            } else {
                error
            }
        })
    }

    /// Only semantic refusals may become per-object failures or activate an
    /// existing compatibility writer. Resource aborts must stop the stage.
    pub fn classify<T>(self, result: Result<T>) -> Result<Result<T>> {
        self.check()?;
        if self.is_source()
            && let Err(error) = &result
        {
            if error.chain().any(is_resource_error) {
                return result.map(Ok);
            }
            if error.chain().any(|cause| {
                cause
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|error| error.kind() == std::io::ErrorKind::OutOfMemory)
            }) {
                return Err(allocation("stage body", error).into());
            }
        }
        Ok(result)
    }
}

pub(super) fn allocation(
    resource: &'static str,
    error: impl std::fmt::Display,
) -> StorageBuildError {
    StorageBuildError::AllocationFailed {
        resource,
        reason: error.to_string(),
    }
}

fn is_resource_error(cause: &(dyn std::error::Error + 'static)) -> bool {
    matches!(
        cause.downcast_ref::<StorageBuildError>(),
        Some(
            StorageBuildError::Interrupted(_)
                | StorageBuildError::AllocationFailed { .. }
                | StorageBuildError::RetainedByteCountOverflow
        )
    ) || matches!(
        cause.downcast_ref::<StoragePatchBuildError>(),
        Some(StoragePatchBuildError::RetainedByteCountOverflow)
    )
}

#[cfg(all(test, not(feature = "platform-oracle")))]
mod tests {
    use super::*;
    use anyhow::anyhow;

    #[test]
    fn source_resource_cases_abort_stage_without_reclassifying_semantic_or_bounded_refusals() {
        let resources = StageResources::source(&|| Ok(()));
        let mut mismatches = Vec::new();
        for case in crate::resource_diagnostics::test_cases::cases() {
            let aborted = resources.classify::<()>(Err(case.error)).is_err();
            if aborted != case.expected.is_some() {
                mismatches.push(case.label);
            }
        }
        assert!(
            mismatches.is_empty(),
            "incorrect Source stage classification: {mismatches:?}"
        );
        for case in crate::resource_diagnostics::test_cases::cases() {
            assert!(
                StageResources::bounded()
                    .classify::<()>(Err(case.error))
                    .unwrap()
                    .is_err(),
                "bounded stage changed: {}",
                case.label
            );
        }
    }

    #[test]
    fn authored_stage_preserves_typed_resource_refusals_through_legacy_fallbacks() {
        let resources = StageResources::source(&|| Ok(()));
        let ordinary: Result<()> = Err(anyhow!("unrecognized semantic layout"));
        assert!(resources.classify(ordinary).unwrap().is_err());
        let resource: Result<()> =
            Err(anyhow!(StorageBuildError::Interrupted("test".into())).context("nested writer"));
        assert!(
            resources
                .classify(resource)
                .unwrap_err()
                .chain()
                .any(is_resource_error)
        );
        let oom: Result<()> = Err(anyhow!(std::io::Error::from(
            std::io::ErrorKind::OutOfMemory
        )));
        assert!(matches!(
            resources
                .classify(oom)
                .unwrap_err()
                .downcast_ref::<StorageBuildError>(),
            Some(StorageBuildError::AllocationFailed { .. })
        ));
    }
}
