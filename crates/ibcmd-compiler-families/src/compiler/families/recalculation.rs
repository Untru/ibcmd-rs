//! Base-free native compiler entry point for CalculationRegister Recalculation metadata.

use ibcmd_core::identity::ObjectUuid;
use ibcmd_core::profile::EffectiveProfile;
use ibcmd_core::storage::StoragePatchEntry;
use ibcmd_core::validate::ValidatedConfiguration;

use super::super::CompileAxes;
use super::super::graph::BootstrapGraph;
use super::business_object::{
    BusinessObjectFamily, BusinessObjectMetadataProfile, compile_business_object,
    decode_business_object_blob,
};

pub use super::business_object::{
    BusinessObjectBuildError as RecalculationBuildError,
    BusinessObjectNativeIr as RecalculationNativeIr,
    BusinessObjectProfileError as RecalculationProfileError,
};

/// Exact platform/storage layout selected for one Recalculation compilation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecalculationMetadataProfile(BusinessObjectMetadataProfile);

impl RecalculationMetadataProfile {
    pub fn from_effective(profile: &EffectiveProfile) -> Result<Self, RecalculationProfileError> {
        BusinessObjectMetadataProfile::from_effective(profile, BusinessObjectFamily::Recalculation)
            .map(Self)
    }
}

/// Compiles a validated Recalculation and its dimensions into one native row.
pub fn compile_recalculation_metadata(
    validated: &ValidatedConfiguration<'_>,
    graph: &BootstrapGraph,
    object_uuid: ObjectUuid,
    axes: &CompileAxes,
    profile: &RecalculationMetadataProfile,
) -> Result<StoragePatchEntry, RecalculationBuildError> {
    compile_business_object(validated, graph, object_uuid, axes, &profile.0)
}

/// Compiles with an explicit source resource policy; native admission is unchanged.
pub fn compile_recalculation_metadata_with_policy(
    validated: &ValidatedConfiguration<'_>,
    graph: &BootstrapGraph,
    object_uuid: ObjectUuid,
    axes: &CompileAxes,
    profile: &RecalculationMetadataProfile,
    policy: ibcmd_core::source_policy::SourceOperationPolicy,
    check: &mut dyn FnMut() -> std::result::Result<(), ibcmd_core::storage::StorageBuildError>,
) -> Result<StoragePatchEntry, RecalculationBuildError> {
    check()?;
    super::business_object::compile_business_object_with_policy(
        validated,
        graph,
        object_uuid,
        axes,
        &profile.0,
        policy,
        check,
    )
}

/// Strictly decodes an evidenced Recalculation row into inventory IR.
pub fn decode_recalculation_blob(
    blob: &[u8],
    profile: &RecalculationMetadataProfile,
) -> Result<RecalculationNativeIr, RecalculationBuildError> {
    decode_business_object_blob(blob, &profile.0)
}
