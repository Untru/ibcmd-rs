//! Defined-type expression graph traversal tests.

use super::*;

fn reference(id: &str) -> Brace {
    Brace::List(vec![Brace::str("#"), Brace::uuid(id)])
}

#[test]
fn acyclic_deep_and_shared_defined_types_keep_order_without_a_fixed_depth() {
    let mut refs = RefTables::default();
    let ids = (1..=16)
        .map(|index| uuid::Uuid::from_u128(index).to_string())
        .collect::<Vec<_>>();
    let primitive = Brace::List(vec![Brace::str("B")]);
    for pair in ids.windows(2) {
        refs.defined
            .insert(pair[0].clone(), vec![reference(&pair[1])]);
    }
    refs.defined
        .insert(ids.last().unwrap().clone(), vec![primitive.clone()]);
    let direct = Brace::List(vec![
        Brace::str("N"),
        Brace::num(10),
        Brace::num(0),
        Brace::num(0),
    ]);
    let items = [reference(&ids[0]), direct.clone(), reference(&ids[3])];
    assert_eq!(
        refs.expand(&items).unwrap(),
        vec![&primitive, &direct, &primitive]
    );
}

#[test]
fn cyclic_defined_type_graph_refuses_instead_of_growing_a_partial_pattern() {
    let mut refs = RefTables::default();
    let a = uuid::Uuid::from_u128(1).to_string();
    let b = uuid::Uuid::from_u128(2).to_string();
    refs.defined.insert(a.clone(), vec![reference(&b)]);
    refs.defined.insert(b.clone(), vec![reference(&a)]);
    let error = refs.expand(&[reference(&a)]).unwrap_err();
    assert!(format!("{error:#}").contains("cyclic defined type"));
}

#[test]
fn mixed_case_defined_identity_and_unexpanded_reference_preserve_existing_grammar() {
    let mut refs = RefTables::default();
    let id = uuid::Uuid::from_u128(0xabcde).to_string();
    let unresolved = reference(&uuid::Uuid::from_u128(0x123).to_string());
    refs.defined.insert(id.clone(), vec![unresolved.clone()]);
    let item = Brace::List(vec![Brace::str("#"), Brace::atom(id.to_ascii_uppercase())]);
    assert_eq!(refs.expand(&[item]).unwrap(), vec![&unresolved]);
}
