//! The resource boundary of one stage invocation. Portable ordinary
//! base-free CF bootstrap and main database staging select Source;
//! explicit compatibility, research and other callers retain their policy.

use crate::resource_diagnostics::{SourceResourceKind, source_resource_failure};
use anyhow::Result;
use ibcmd_core::source_policy::SourceOperationPolicy;
use ibcmd_core::storage::StorageBuildError;
use std::sync::{Arc, Mutex};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub(super) type ModelContextCache =
    Mutex<BTreeMap<(PathBuf, String), Arc<crate::metadata_model::DescriptorContext>>>;

#[derive(Clone, Copy)]
pub(super) struct StageResources<'a> {
    pub policy: SourceOperationPolicy,
    check: &'a (dyn Fn() -> Result<(), StorageBuildError> + Sync),
    model_cache: Option<&'a ModelContextCache>,
}

impl<'a> StageResources<'a> {
    pub fn bounded() -> Self {
        Self {
            policy: SourceOperationPolicy::Bounded,
            check: &|| Ok(()),
            model_cache: None,
        }
    }

    pub fn source(check: &'a (dyn Fn() -> Result<(), StorageBuildError> + Sync)) -> Self {
        Self {
            policy: SourceOperationPolicy::Source,
            check,
            model_cache: None,
        }
    }

    pub fn for_operation(policy: SourceOperationPolicy) -> StageResources<'static> {
        match policy {
            SourceOperationPolicy::Bounded => StageResources::bounded(),
            SourceOperationPolicy::Source => StageResources::source(&|| {
                crate::cancel::check()
                    .map_err(|error| StorageBuildError::Interrupted(error.to_string()))
            }),
        }
    }

    /// A live patch stage can need the complete typed source graph for an
    /// initially absent body. Index it once per invocation, not per body;
    /// the normal retained native-row patches never acquire this cache.
    pub fn with_model_cache<'b>(self, cache: &'b ModelContextCache) -> StageResources<'b>
    where
        'a: 'b,
    {
        StageResources {
            policy: self.policy,
            check: self.check,
            model_cache: Some(cache),
        }
    }

    pub fn model_context(
        self,
        root: &Path,
        version: &str,
        source: Option<&crate::module_blob::MetadataSourceContext>,
    ) -> Result<Arc<crate::metadata_model::DescriptorContext>> {
        self.check()?;
        let build = || -> Result<_> {
            let mut context = crate::metadata_model::DescriptorContext::new(root, version)?;
            if let Some(source) = source {
                context.source = source.clone();
            }
            self.check()?;
            Ok(Arc::new(context))
        };
        let Some(cache) = self.model_cache else {
            return build();
        };
        let mut cached = cache
            .lock()
            .map_err(|_| anyhow::anyhow!("typed source graph cache poisoned"))?;
        let identity = (root.to_path_buf(), version.to_owned());
        if let Some(context) = cached.get(&identity) {
            return Ok(context.clone());
        }
        let context = build()?;
        cached.insert(identity, context.clone());
        Ok(context)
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
            ibcmd_xml::source_tree::read_regular_source_bytes_checked(path, &mut || self.check())
                .map_err(anyhow::Error::new)
                .map_err(|error| normalize_source_io_oom("stage source file bytes", error))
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
        result.map_err(|error| normalize_source_io_oom("stage row DEFLATE", error))
    }

    /// Only semantic refusals may become per-object failures or activate an
    /// existing compatibility writer. Resource aborts must stop the stage.
    pub fn classify<T>(self, result: Result<T>) -> Result<Result<T>> {
        self.check()?;
        match result {
            Err(error) if self.is_source() && source_resource_failure(error.as_ref()).is_some() => {
                Err(normalize_source_io_oom("stage body", error))
            }
            other => Ok(other),
        }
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

fn normalize_source_io_oom(resource: &'static str, error: anyhow::Error) -> anyhow::Error {
    if matches!(
        source_resource_failure(error.as_ref()),
        Some((SourceResourceKind::IoOutOfMemory, _))
    ) {
        allocation(resource, format!("{error:#}")).into()
    } else {
        error
    }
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
            let original = format!("{:#}", case.error);
            let classified = resources.classify::<()>(Err(case.error));
            let aborted = classified.is_err();
            if aborted != case.expected.is_some() {
                mismatches.push(case.label);
            } else if case.expected.is_none() {
                assert_eq!(
                    format!("{:#}", classified.unwrap().unwrap_err()),
                    original,
                    "Source semantic refusal changed: {}",
                    case.label
                );
            }
        }
        assert!(
            mismatches.is_empty(),
            "incorrect Source stage classification: {mismatches:?}"
        );
        for case in crate::resource_diagnostics::test_cases::cases() {
            let original = format!("{:#}", case.error);
            assert_eq!(
                format!(
                    "{:#}",
                    StageResources::bounded()
                        .classify::<()>(Err(case.error))
                        .unwrap()
                        .unwrap_err()
                ),
                original,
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
        assert!(matches!(
            source_resource_failure(resources.classify(resource).unwrap_err().as_ref()),
            Some((SourceResourceKind::Interrupted, _))
        ));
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

    #[test]
    fn source_resource_cases_checked_descriptor_read_maps_only_io_oom() {
        use ibcmd_xml::source_tree::SourceTreeError;
        use std::io;
        let nested = || {
            anyhow!(SourceTreeError::Io(io::Error::from(
                io::ErrorKind::OutOfMemory
            )))
        };
        let normalized = normalize_source_io_oom("stage source file bytes", nested());
        assert!(matches!(
            normalized.downcast_ref::<StorageBuildError>(),
            Some(StorageBuildError::AllocationFailed {
                resource: "stage source file bytes",
                ..
            })
        ));
        let denied = SourceTreeError::Io(io::Error::from(io::ErrorKind::PermissionDenied));
        let original = denied.to_string();
        let denied = normalize_source_io_oom("stage source file bytes", anyhow!(denied));
        assert!(denied.downcast_ref::<SourceTreeError>().is_some());
        assert_eq!(denied.to_string(), original);
    }
}
