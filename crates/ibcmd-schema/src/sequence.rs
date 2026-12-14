//! Initial Sequence physical and service layouts supported by both profiles.
pub const KIND: &str = "Sequence";
pub const DIMENSION_KIND: &str = "Dimension";
pub const CLASS: &str = "bc587f20-35d9-11d6-a3c7-0050bae0a776";
pub const DIMENSION_CLASS: &str = "437488c0-35e2-11d6-a3c7-0050bae0a776";
pub const TABLE_KIND: &str = "Seq";
pub const BOUNDARY_KIND: &str = "SeqB";
pub const SHARED_INDEX_KIND: &str = "ByProp";
pub const RUSSIAN_KIND: &str = "Последовательность";
pub const BOUNDARY_NAME: &str = "Boundaries";
pub const RUSSIAN_BOUNDARY_NAME: &str = "Границы";
pub const RECORD_SET_TYPE_SET: &str = "90639d75-0c70-4dce-994e-17840d13a3e3";
pub const RECORD_SET_SLOT: u32 = 2;
/// Descriptor categories and native emitted TypeIndex order.
pub const SOURCE_TYPE_SLOTS: &[(&str, u32)] = &[("Record", 0), ("Manager", 1), ("RecordSet", 2)];
pub const NATIVE_SLOT_ORDER: &[u32] = &[0, 2, 1];
