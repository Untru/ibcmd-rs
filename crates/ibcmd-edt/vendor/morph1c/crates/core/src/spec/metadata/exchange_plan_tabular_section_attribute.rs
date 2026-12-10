//! Канонический спек ДОЧЕРНЕГО вида `ExchangePlan.TabularSection.Attribute` (реквизит
//! табличной части плана обмена) — child-objects substrate, ExchangePlan-срез. Лист-вид.
//! БЕЗ `HARNESS_ENTRY` (транзитивно).
//!
//! Поля = [`crate::spec::ir_child`] `base_child_fields()` БЕЗ `fillFromFillingValue`/
//! `fillValue` (как `Document.TabularSection.Attribute`: их НЕ несут оба формата) и БЕЗ
//! `use`. `choiceParameters`/`linkByType`/`choiceForm` — Designer-only пустые.

use crate::spec::catalog_child::tabular_attribute_fields;
use crate::spec::common::EntitySpec;

/// `&'static EntitySpec` вида `ExchangePlan.TabularSection.Attribute` (кэш на процесс).
pub fn exchange_plan_tabular_section_attribute() -> &'static EntitySpec {
    use std::sync::OnceLock;
    static SPEC: OnceLock<EntitySpec> = OnceLock::new();
    SPEC.get_or_init(|| EntitySpec {
        entity: "ExchangePlan.TabularSection.Attribute",
        fields: Box::leak(tabular_attribute_fields().into_boxed_slice()),
        children: &[],
    })
}
