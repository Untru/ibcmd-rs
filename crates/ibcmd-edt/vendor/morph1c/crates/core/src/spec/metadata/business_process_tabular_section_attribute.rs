//! Канонический спек ДОЧЕРНЕГО вида `BusinessProcess.TabularSection.Attribute` (реквизит
//! табличной части бизнес-процесса) — child-objects substrate, BusinessProcess-срез.
//! Лист-вид. БЕЗ `HARNESS_ENTRY` (транзитивно).
//!
//! Поля = [`crate::spec::ir_child`] `base_child_fields()` БЕЗ `fillFromFillingValue`/
//! `fillValue` (как `Document.TabularSection.Attribute`/`Task.TabularSection.Attribute`: их
//! НЕ несут оба формата) и БЕЗ `use`. `linkByType`/`choiceForm` —
//! Designer-only пустые.

use crate::spec::common::EntitySpec;
use crate::spec::ir_child::{base_child_fields, F_FILL_FROM_FILLING_VALUE, F_FILL_VALUE};

/// Поля реквизита табличной части = base БЕЗ fillFromFillingValue/fillValue.
fn tabular_attribute_fields() -> Vec<crate::spec::common::FieldSpec> {
    let mut v = base_child_fields();
    crate::spec::metadata::data_processor_attribute::retype_choice_parameters(&mut v);
    v.retain(|f| f.id != F_FILL_FROM_FILLING_VALUE && f.id != F_FILL_VALUE);
    v
}

/// `&'static EntitySpec` вида `BusinessProcess.TabularSection.Attribute` (кэш на процесс).
pub fn business_process_tabular_section_attribute() -> &'static EntitySpec {
    use std::sync::OnceLock;
    static SPEC: OnceLock<EntitySpec> = OnceLock::new();
    SPEC.get_or_init(|| EntitySpec {
        entity: "BusinessProcess.TabularSection.Attribute",
        fields: Box::leak(tabular_attribute_fields().into_boxed_slice()),
        children: &[],
    })
}
