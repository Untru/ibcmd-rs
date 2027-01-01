//! A descriptor can delete a field while its owner's stored form remains
//! identical. Bind any resulting path projection to that exact input form.
use super::{BTreeMap, Mutex, sha256_hex};
use crate::plan::parse_indexed_xml_values;

#[derive(Default)]
pub(in crate::mssql) struct Bindings {
    forms: Mutex<BTreeMap<String, (String, bool)>>,
    owners: Mutex<BTreeMap<String, Owner>>,
}

struct Owner {
    id: String,
    digest: String,
    removed: BTreeMap<String, String>,
}

fn attributes(xml: &[u8], kind: &str) -> Option<(String, BTreeMap<String, String>)> {
    let values = parse_indexed_xml_values(xml).ok()?;
    let root = format!("MetaDataObject[1]/{kind}[1]");
    let owner = values.get(&format!("{root}/@uuid"))?;
    uuid::Uuid::parse_str(owner).ok()?;
    let children = format!("{root}/ChildObjects[1]/Attribute[");
    let mut result = BTreeMap::new();
    for (path, id) in &values {
        let Some(prefix) = path.strip_suffix("/@uuid") else {
            continue;
        };
        let Some(index) = prefix
            .strip_prefix(&children)
            .and_then(|x| x.strip_suffix(']'))
        else {
            continue;
        };
        if index.parse::<usize>().is_err() {
            continue;
        }
        let name = values.get(&format!("{prefix}/Properties[1]/Name[1]"))?;
        if uuid::Uuid::parse_str(id).is_err() || result.insert(name.clone(), id.clone()).is_some() {
            return None;
        }
    }
    Some((owner.clone(), result))
}

impl Bindings {
    pub(super) fn record_form(&self, path: &str, hash: String, plain: bool) {
        self.forms
            .lock()
            .unwrap()
            .insert(path.to_owned(), (hash, plain));
    }
    pub(in crate::mssql) fn matches_form(&self, path: &str, source: &[u8]) -> bool {
        self.forms.lock().unwrap().get(path) == Some(&(sha256_hex(source), true))
    }
    pub(super) fn record_owner(&self, path: &str, active: &[u8], source: &[u8]) {
        let Some(owner) = path.strip_suffix(".xml") else {
            return;
        };
        let kind = match owner.split('/').collect::<Vec<_>>().as_slice() {
            ["Catalogs", _] => "Catalog",
            ["Documents", _] => "Document",
            _ => return,
        };
        if let (Some((id, mut before)), Some((target, after))) =
            (attributes(active, kind), attributes(source, kind))
            && id == target
        {
            before.retain(|name, id| !after.contains_key(name) && !after.values().any(|v| v == id));
            self.owners.lock().unwrap().insert(
                owner.into(),
                Owner {
                    id,
                    digest: sha256_hex(source),
                    removed: before,
                },
            );
        }
    }

    pub(in crate::mssql) fn matches_owner(&self, path: &str, id: &str, source: &[u8]) -> bool {
        path.strip_suffix(".xml").is_some_and(|owner| {
            self.owners
                .lock()
                .unwrap()
                .get(owner)
                .is_some_and(|v| v.id == id && v.digest == sha256_hex(source))
        })
    }
    pub(super) fn allows(&self, path: &str, state: &[u8], source: &[u8]) -> bool {
        let Some((owner, _)) = path.split_once("/Forms/") else {
            return false;
        };
        if !path.ends_with("/Ext/Form.xml")
            || self
                .forms
                .lock()
                .unwrap()
                .get(path)
                .is_none_or(|(digest, _)| *digest != sha256_hex(source))
        {
            return false;
        }
        let removed = self.owners.lock().unwrap();
        let Some(fields) = removed
            .get(owner)
            .map(|v| &v.removed)
            .filter(|v| !v.is_empty())
        else {
            return false;
        };
        restored(source, state, fields)
            .is_some_and(|xml| super::strict_source_content_equal(path, &xml, source))
    }
}

// Compare the entire XML again after undoing just the proven path changes.
// The strict XML comparison still sees scalar whitespace, other siblings
// and attributes outside these text spans.
struct PathText<'a> {
    range: std::ops::Range<usize>,
    text: &'a str,
    list: Option<usize>,
}

fn paths(xml: &[u8]) -> Option<Vec<PathText<'_>>> {
    use quick_xml::{Reader, events::Event};
    // Reader positions exclude the UTF-8 BOM. Ranges index the original XML.
    let payload = xml.strip_prefix(b"\xef\xbb\xbf").unwrap_or(xml);
    let offset = xml.len() - payload.len();
    let mut reader = Reader::from_reader(payload);
    let mut stack = Vec::new();
    let mut group = 0;
    let mut values = Vec::new();
    loop {
        let start = offset + reader.buffer_position() as usize;
        match reader.read_event().ok()? {
            Event::Start(node) => {
                let name: &[u8] = match node.name().as_ref() {
                    b"UseAlways" => b"UseAlways",
                    // Attributed fields stay in the strict XML comparison.
                    b"Field" if node.attributes().next().is_none() => b"Field",
                    b"DataPath" => b"DataPath",
                    _ => b"",
                };
                // An attributed field anchors the order of its neighbours.
                // Keep its XML intact and compare each side separately.
                if name == b"UseAlways" || (node.name().as_ref() == b"Field" && name != b"Field") {
                    group += 1;
                }
                stack.push(name);
            }
            Event::Empty(node) if node.name().as_ref() == b"Field" => group += 1,
            Event::End(_) => {
                stack.pop()?;
            }
            Event::Text(_) => {
                let list = stack.ends_with(&[b"UseAlways".as_slice(), b"Field".as_slice()]);
                if list || stack.last().is_some_and(|n| *n == b"DataPath") {
                    let range = start..offset + reader.buffer_position() as usize;
                    let text = std::str::from_utf8(xml.get(range.clone())?).ok()?;
                    values.push(PathText {
                        range,
                        text,
                        list: list.then_some(group),
                    });
                }
            }
            Event::Eof => return Some(values),
            _ => {}
        }
    }
}

fn restored(source: &[u8], state: &[u8], fields: &BTreeMap<String, String>) -> Option<Vec<u8>> {
    let before = paths(source)?;
    let after = paths(state)?;
    if before.len() != after.len() {
        return None;
    }
    let mut lists = BTreeMap::<usize, (Vec<&str>, Vec<&str>)>::new();
    let mut out = Vec::with_capacity(state.len());
    let mut at = 0;
    let mut projected = false;
    for (old, new) in before.into_iter().zip(after) {
        if old.list != new.list {
            return None;
        }
        if let Some(group) = old.list {
            let (left, right) = lists.entry(group).or_default();
            left.push(old.text);
            right.push(new.text);
        } else if old.text != new.text {
            if list_path(new.text) != Some(old.text) {
                let name = old.text.strip_prefix("Объект.")?;
                if new.text.strip_prefix("1/0:")? != fields.get(name)? {
                    return None;
                }
            }
            projected = true;
        }
        out.extend_from_slice(&state[at..new.range.start]);
        out.extend_from_slice(old.text.as_bytes());
        at = new.range.end;
    }
    out.extend_from_slice(&state[at..]);
    for (mut left, mut right) in lists.into_values() {
        if left == right {
            continue;
        }
        // Only a uniquely identified projected field may move in its own
        // UseAlways. All other fields must retain their relative order.
        let index = right.iter().position(|v| list_path(v).is_some())?;
        let original = list_path(right.remove(index))?;
        let old_index = left.iter().position(|v| *v == original)?;
        left.remove(old_index);
        if left.contains(&original) || left != right {
            return None;
        }
        projected = true;
    }
    projected.then_some(out)
}

fn list_path(value: &str) -> Option<&str> {
    let raw = value.strip_prefix("~Список.")?;
    match raw {
        "Date~Список.Дата" => Some("Список.Date"),
        "Number~Список.Номер" => Some("Список.Number"),
        "Ref~Список.Ссылка" => Some("Список.Ref"),
        other if !other.contains('~') => value.strip_prefix('~'),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const FORM: &str = "Catalogs/A/Forms/B/Ext/Form.xml";
    const ID: &str = "efb60da4-345e-4ccc-a3ee-5a8caf0e207e";
    fn proof(source: &str) -> Bindings {
        let p = Bindings::default();
        p.record_form(FORM, sha256_hex(source.as_bytes()), true);
        let active = format!(
            r#"<MetaDataObject>
            <Catalog uuid="a965b982-1ce6-4bad-83f4-70347cb12f4f">
                <ChildObjects><Attribute uuid="{ID}">
                    <Properties><Name>Field</Name></Properties>
                </Attribute></ChildObjects>
            </Catalog>
        </MetaDataObject>"#
        );
        let source = br#"<MetaDataObject>
            <Catalog uuid="a965b982-1ce6-4bad-83f4-70347cb12f4f"><ChildObjects/></Catalog>
        </MetaDataObject>"#;
        p.record_owner("Catalogs/A.xml", active.as_bytes(), source);
        p
    }
    #[test]
    fn path_spans_preserve_every_other_byte_with_and_without_a_bom() {
        for prefix in ["", "\u{feff}"] {
            let source = format!(
                "{prefix}<Form>\r\n <Label>Кириллица до замены</Label><DataPath>Объект.Field</DataPath>\r\n <DataPath>Объект.Field</DataPath><Title>Ещё  текст</Title></Form>"
            );
            let state = source.replace("Объект.Field", &format!("1/0:{ID}"));
            let fields = BTreeMap::from([("Field".to_owned(), ID.to_owned())]);
            assert_eq!(
                restored(source.as_bytes(), state.as_bytes(), &fields).as_deref(),
                Some(source.as_bytes())
            );
        }
    }

    #[test]
    fn only_a_proven_removed_attribute_can_be_projected_in_an_unchanged_form() {
        let source = "\u{feff}<Form><DataPath>Объект.Field</DataPath><Title>A B</Title></Form>";
        let p = proof(source);
        let state = source.replace("Объект.Field", &format!("1/0:{ID}"));
        assert!(p.allows(FORM, state.as_bytes(), source.as_bytes()));
        for invalid in [
            state.replace(ID, "other"),
            state.replace("A B", "A  B"),
            state.replace("1/0:", "2/0:"),
        ] {
            assert!(!p.allows(FORM, invalid.as_bytes(), source.as_bytes()));
        }
        let edited = source.replace("A B", "C");
        assert!(!p.allows(
            FORM,
            state.replace("A B", "C").as_bytes(),
            edited.as_bytes()
        ));
        let other = "Catalogs/Other/Forms/B/Ext/Form.xml";
        p.record_form(other, sha256_hex(source.as_bytes()), true);
        assert!(!p.allows(other, state.as_bytes(), source.as_bytes()));
    }
    #[test]
    fn projections_do_not_authorize_unrelated_reordering_or_moving_text_across_attributes() {
        let data = "<DataPath>Объект.Field</DataPath>";
        for (old, new) in [
            (
                r#"<Field>A</Field><Field id="1">B</Field><Field>Список.Field</Field>"#,
                r#"<Field>~Список.Field</Field><Field id="1">B</Field><Field>A</Field>"#,
            ),
            (
                "<Field>A</Field><Field>B</Field>",
                "<Field>B</Field><Field>A</Field>",
            ),
            (
                "<Field>A</Field><Field>B</Field><Field>Список.Field</Field>",
                "<Field>~Список.Field</Field><Field>B</Field><Field>A</Field>",
            ),
            (
                r#"<Field id="1">A</Field><Field id="2">Список.Field</Field>"#,
                r#"<Field id="1">~Список.Field</Field><Field id="2">A</Field>"#,
            ),
        ] {
            let source = format!("<Form>{data}<UseAlways>{old}</UseAlways></Form>");
            let state =
                format!("<Form><DataPath>1/0:{ID}</DataPath><UseAlways>{new}</UseAlways></Form>");
            assert!(
                !proof(&source).allows(FORM, state.as_bytes(), source.as_bytes()),
                "{state}"
            );
        }
    }

    #[test]
    fn projected_list_preserves_membership_and_disallows_unrelated_edits() {
        let source = "\u{feff}<Form><DataPath>Список.Ref</DataPath><UseAlways><Field>Список.Ref</Field><Field>Список.Field</Field></UseAlways></Form>";
        let state = "\u{feff}<Form><DataPath>~Список.Ref~Список.Ссылка</DataPath><UseAlways><Field>~Список.Field</Field><Field>Список.Ref</Field></UseAlways></Form>";
        let p = proof(source);
        assert!(p.allows(FORM, state.as_bytes(), source.as_bytes()));
        for invalid in [
            state.replace("Ссылка", "Other"),
            state.replace("Список.Field", "Список.Other"),
        ] {
            assert!(!p.allows(FORM, invalid.as_bytes(), source.as_bytes()));
        }
    }
}
