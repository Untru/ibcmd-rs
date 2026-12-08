//! Registry class identities follow their first encounter in the record traversal.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, ensure};

use super::{SiMain, parse};

fn used_order(main: &SiMain) -> Result<Vec<usize>> {
    ensure!(
        main.classes.iter().collect::<BTreeSet<_>>().len() == main.classes.len()
            && main
                .classes
                .iter()
                .all(|class| uuid::Uuid::parse_str(class).is_ok_and(|id| !id.is_nil())),
        "registry class identities are invalid or ambiguous"
    );
    let mut used = BTreeSet::new();
    let mut objects = BTreeSet::new();
    let mut order = Vec::new();
    for record in &main.records {
        ensure!(
            record.kind < main.classes.len()
                && uuid::Uuid::parse_str(&record.uuid).is_ok_and(|id| !id.is_nil())
                && objects.insert(&record.uuid),
            "registry record has no unique object/class binding"
        );
        if used.insert(record.kind) {
            order.push(record.kind);
        }
    }
    Ok(order)
}

fn order(main: &SiMain) -> Result<Vec<usize>> {
    let order = used_order(main)?;
    ensure!(
        order.len() == main.classes.len(),
        "registry contains an unreferenced class"
    );
    Ok(order)
}

fn replace(text: &[u8], mut edits: Vec<(usize, usize, Vec<u8>)>) -> Result<Vec<u8>> {
    edits.sort_by_key(|(start, end, _)| (*start, *end));
    let mut result = Vec::new();
    let mut copied = 0;
    for (start, end, bytes) in edits {
        ensure!(
            start >= copied && end >= start && end <= text.len(),
            "invalid registry class edit"
        );
        result.extend_from_slice(&text[copied..start]);
        result.extend_from_slice(&bytes);
        copied = end;
    }
    result.extend_from_slice(&text[copied..]);
    Ok(result)
}

fn class_text(classes: &[String]) -> Vec<u8> {
    let mut text = classes.len().to_string();
    for class in classes {
        text.push(',');
        text.push_str(class);
    }
    text.into_bytes()
}

/// Add temporary class bindings without changing existing kind numbers.
/// The caller inserts their records, then calls [`canonical_classes`].
pub(crate) fn append_classes(text: &[u8], additional: &[&str]) -> Result<Vec<u8>> {
    let main = parse(text)?;
    ensure!(
        order(&main)? == (0..main.classes.len()).collect::<Vec<_>>(),
        "registry class order is not its measured first-use traversal"
    );
    let mut classes = main.classes.clone();
    for class in additional {
        ensure!(
            uuid::Uuid::parse_str(class).is_ok_and(|id| !id.is_nil()),
            "new registry class is not a UUID"
        );
        let class = class.to_ascii_lowercase();
        if !classes.contains(&class) {
            classes.push(class);
        }
    }
    if classes == main.classes {
        return Ok(text.to_vec());
    }
    replace(
        text,
        vec![(main.class_span.0, main.class_span.1, class_text(&classes))],
    )
}

/// Rebuild the class list from first use and remap all record kinds together.
/// Names, parents, synonyms, flags and unrelated byte spans stay unchanged.
pub(crate) fn canonical_classes(text: &[u8]) -> Result<Vec<u8>> {
    let main = parse(text)?;
    let order = order(&main)?;
    remap(text, &main, &order)
}

/// Reindex the complete registry after deleting one proved leaf. Its class
/// may cease to be used; every other class must still have a record.
pub(super) fn classes_after_leaf_removal(text: &[u8], class: usize) -> Result<Vec<u8>> {
    let main = parse(text)?;
    let order = used_order(&main)?;
    ensure!(
        class < main.classes.len()
            && (0..main.classes.len()).all(|index| index == class || order.contains(&index)),
        "registry leaf removal unbinds an unrelated class"
    );
    remap(text, &main, &order)
}

fn remap(text: &[u8], main: &SiMain, order: &[usize]) -> Result<Vec<u8>> {
    if order == (0..main.classes.len()).collect::<Vec<_>>() {
        return Ok(text.to_vec());
    }
    let remap = order
        .iter()
        .enumerate()
        .map(|(new, old)| (*old, new))
        .collect::<BTreeMap<_, _>>();
    let classes = order
        .iter()
        .map(|old| main.classes[*old].clone())
        .collect::<Vec<_>>();
    let mut edits = vec![(main.class_span.0, main.class_span.1, class_text(&classes))];
    for (record, span) in main.records.iter().zip(&main.kind_spans) {
        let kind = remap[&record.kind];
        if kind != record.kind {
            edits.push((span.0, span.1, kind.to_string().into_bytes()));
        }
    }
    let result = replace(text, edits)?;
    let check = parse(&result)?;
    ensure!(
        check.classes == classes && order_from_output(&check)?,
        "registry class remap did not verify"
    );
    Ok(result)
}

fn order_from_output(main: &SiMain) -> Result<bool> {
    Ok(order(main)? == (0..main.classes.len()).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(classes: &[String], kinds: &[usize]) -> Vec<u8> {
        let root = "a0000000-0000-4000-8000-000000000000";
        let records = kinds.iter().enumerate().map(|(n, kind)| {
            let id = format!("a0000000-0000-4000-8000-{n:012}");
            let owner = if n == 0 { "00000000-0000-0000-0000-000000000000" } else { root };
            format!("{id},{owner},{kind},\"Record{n}\",{{1,1,{{\"ru\",\"A, {{value}} and \"\"quotes\"\"\"}}}},1,0")
        }).collect::<Vec<_>>();
        format!(
            "\u{feff}{{4,\r\n{{{},{}}},\r\n{{{},{}}}\r\n}}",
            classes.len(),
            classes.join(","),
            records.len(),
            records.join(",\r\n")
        )
        .into_bytes()
    }

    fn class(n: usize) -> String {
        format!("b0000000-0000-4000-8000-{n:012}")
    }

    #[test]
    fn a_remap_across_decimal_widths_preserves_every_record_tail() {
        let classes = (0..12).map(class).collect::<Vec<_>>();
        let kinds = [0, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1];
        let before = row(&classes, &kinds);
        let original = parse(&before).unwrap();
        let after = canonical_classes(&before).unwrap();
        let result = parse(&after).unwrap();
        for (n, (old, new)) in original.records.iter().zip(&result.records).enumerate() {
            assert_eq!(result.classes[new.kind], original.classes[old.kind]);
            assert_eq!(new.kind, n);
            let old_tail = &before[original.kind_spans[n].1..old.end];
            let new_tail = &after[result.kind_spans[n].1..new.end];
            assert_eq!(old_tail, new_tail);
            assert_eq!(old.parent, new.parent);
            assert_eq!(old.uuid, new.uuid);
        }
        assert_eq!(canonical_classes(&after).unwrap(), after);
    }

    #[test]
    fn known_classes_leave_the_complete_source_spelling_untouched() {
        let classes = (0..3).map(class).collect::<Vec<_>>();
        let before = row(&classes, &[0, 1, 2, 1]);
        assert_eq!(
            append_classes(&before, &[classes[1].as_str()]).unwrap(),
            before
        );
        assert_eq!(canonical_classes(&before).unwrap(), before);
    }

    #[test]
    fn invalid_or_unproved_class_bindings_refuse_before_reindexing() {
        for (classes, kinds) in [
            (vec![class(0), class(0)], vec![0, 1]),
            (vec![class(0)], vec![0, 1]),
            (vec![class(0), class(1)], vec![0]),
        ] {
            let before = row(&classes, &kinds);
            assert!(append_classes(&before, &[class(2).as_str()]).is_err());
            assert!(canonical_classes(&before).is_err());
        }
        let before = row(&[class(0)], &[0]);
        assert!(append_classes(&before, &["invalid"]).is_err());
        let nil = "00000000-0000-0000-0000-000000000000";
        assert!(append_classes(&before, &[nil]).is_err());
        assert!(canonical_classes(&row(&[nil.to_owned()], &[0])).is_err());
        let alias = String::from_utf8(row(&[class(0)], &[0, 0]))
            .unwrap()
            .replace(
                "a0000000-0000-4000-8000-000000000001",
                "a0000000-0000-4000-8000-000000000000",
            );
        assert!(append_classes(alias.as_bytes(), &[class(1).as_str()]).is_err());
        assert!(canonical_classes(alias.as_bytes()).is_err());
    }

    #[test]
    fn oversized_declared_counts_refuse_without_panicking() {
        let identity = class(0);
        for text in [
            format!("{{4,{{{},{identity}}},{{0}}}}", usize::MAX),
            format!("{{4,{{1,{identity}}},{{{}}}}}", usize::MAX),
            format!("{{4,{{1,{identity}}},{{}}}}"),
            "{4,{},{0}}".into(),
        ] {
            let result = std::panic::catch_unwind(|| append_classes(text.as_bytes(), &[]));
            assert!(result.is_ok(), "declared count caused a parser panic");
            assert!(result.unwrap().is_err());
        }
    }
}
