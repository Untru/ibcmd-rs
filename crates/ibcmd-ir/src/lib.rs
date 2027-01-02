//! Canonical semantic intermediate representation (`IR`) and single-pass,
//! schema-driven codecs for 1C:Enterprise metadata and managed forms.
//!
//! Every codec in this crate reads its slot indices, enum tables, XML element
//! names/order, EDT implicit defaults, and `.si` projections exclusively from
//! [`ibcmd_format_schema::ResolvedSchema`] — never duplicating per-version logic.

#![forbid(unsafe_code)]

mod application_codec;
pub mod brace_codec;
pub mod command_storage;
pub mod db_object_codec;
pub mod edt_codec;
pub mod form_ir_codec;
pub mod form_xml_codec;
pub mod ir;
pub mod list_storage;
pub mod md_header;
pub mod migrate;
pub mod picture_codec;
pub mod register_codec;
mod service_storage;
pub mod si_project;
pub mod style_codec;
pub mod type_pattern;
pub mod typed_value;
pub mod v79_tail;
mod wire;
pub mod xml_codec;

pub use ir::{
    BorderIr, CharacteristicIr, ChoiceParameterIr, ChoiceParameterLinkIr, ColorIr, DbWriteCompat,
    FontIr, FontKindIr, FontReference, FormIr, GeneratedTypeIr, InvalidWireValue, IrObject,
    IrValue, LinkByTypeIr, MapResolver, OwnedChildRefIr, PictureIr, RefResolver,
    StandardAttributeIr, StyleValueIr, TypedValueIr, XdtoPackageRef,
    check_profile_representability, check_schema_representability, validate_profile_compatibility,
};
pub use md_header::{MdObjectHeader, ObjectBelonging, PropertyState};
