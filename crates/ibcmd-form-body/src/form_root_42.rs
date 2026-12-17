//! A managed form stored by an older platform, layout root revision `42`
//! (container `3`), read as 8.3.27.2214 re-saves it (container `4`, root
//! `50`).
//!
//! The readers know the records of roots `49`/`50` only; a `42` root's
//! command bar and items (record `21` and its older nested records) were
//! refused one by one and the form written truncated. Upgrading the whole
//! body first gives every reader the records it knows.
//!
//! Roots `38` and `46` (older still) take the same path.
//!
//! Evidence: 1C:Документооборот holds 217 root-`42`, 56 root-`38` and 53
//! root-`46` forms. Each was loaded into 8.3.27.2214 and saved again
//! (`_onecdec/reserialize.py`); the rules below are what the platform did to
//! every record kind, derived over those pairs (`LEARNED`: a record's new tag,
//! its dropped default visibility tuple, fixed members and appended tail,
//! keyed by the root revision, the parent record and position; the others
//! where a new member depends on an old one). With them 125 of the 217
//! root-`42` bodies equal the platform's re-save byte for byte, and 197 of the
//! 326 forms export to the platform's own `Form.xml` (none did before).
//! Not yet read: root-`46` attribute chains (`{2,{attribute},{field}}`), which
//! number attributes differently from their records; the forms whose
//! conditional appearance binds such a chain are refused, not truncated.

pub(crate) mod retained;

use ibcmd_form_schema::{FormRootPropertyBagSchema, HistoricalForm};

/// One node of a brace record.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Node {
    Leaf(String),
    List(Vec<Node>),
}

impl Node {
    fn leaf(value: &str) -> Self {
        Self::Leaf(value.to_owned())
    }

    fn as_leaf(&self) -> Option<&str> {
        match self {
            Self::Leaf(value) => Some(value),
            Self::List(_) => None,
        }
    }

    fn as_list(&self) -> Option<&[Node]> {
        match self {
            Self::List(items) => Some(items),
            Self::Leaf(_) => None,
        }
    }

    fn is(&self, value: &str) -> bool {
        self.as_leaf() == Some(value)
    }

    fn render(&self, out: &mut String) {
        match self {
            Self::Leaf(value) => out.push_str(value),
            Self::List(items) => {
                out.push('{');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    item.render(out);
                }
                out.push('}');
            }
        }
    }

    fn rendered(&self) -> String {
        let mut out = String::new();
        self.render(&mut out);
        out
    }
}

/// The brace list opening at byte `start` and the index after it. Line
/// breaks outside strings are dropped, leaves are trimmed, strings are kept
/// with their quotes.
fn parse(text: &str, start: usize) -> Option<(Node, usize)> {
    let bytes = text.as_bytes();
    if bytes.get(start) != Some(&b'{') {
        return None;
    }
    let mut items = Vec::new();
    let mut current: Option<String> = Some(String::new());
    let mut index = start + 1;
    let mut quoted = false;
    while index < bytes.len() {
        let ch = text[index..].chars().next()?;
        let width = ch.len_utf8();
        if quoted {
            current.get_or_insert_with(String::new).push(ch);
            if ch == '"' {
                if bytes.get(index + 1) == Some(&b'"') {
                    current.get_or_insert_with(String::new).push('"');
                    index += 1;
                } else {
                    quoted = false;
                }
            }
        } else {
            match ch {
                '"' => {
                    quoted = true;
                    current.get_or_insert_with(String::new).push(ch);
                }
                '{' => {
                    let (node, next) = parse(text, index)?;
                    items.push(node);
                    current = None;
                    index = next;
                    continue;
                }
                ',' | '}' => {
                    if let Some(value) = current.take() {
                        items.push(Node::Leaf(value.trim().to_owned()));
                    }
                    if ch == '}' {
                        return Some((Node::List(items), index + 1));
                    }
                    current = Some(String::new());
                }
                '\r' | '\n' => {}
                _ => current.get_or_insert_with(String::new).push(ch),
            }
        }
        index += width;
    }
    None
}

fn parse_str(text: &str) -> Node {
    parse(text, 0)
        .map(|(node, _)| node)
        .unwrap_or_else(|| Node::leaf(text))
}

/// A record's version tag: its first member when that is a number.
fn tag(node: &Node) -> Option<&str> {
    let first = node.as_list()?.first()?.as_leaf()?;
    let digits = first.strip_prefix('-').unwrap_or(first);
    (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then_some(first)
}

/// The tag a child's rule is keyed by: an item record (`{tag,{id,class}}`)
/// adds the first eight characters of its class.
fn context_tag(node: &Node) -> Option<String> {
    let tag = tag(node)?;
    let items = node.as_list()?;
    if let Some(identity) = items.get(1).and_then(Node::as_list)
        && identity.len() == 2
        && let Some(class) = identity[1].as_leaf()
        && class.len() == 36
        && class.is_ascii()
    {
        return Some(format!("{tag}:{}", &class[..8]));
    }
    Some(tag.to_owned())
}

fn is_uuid(value: &str) -> bool {
    uuid::Uuid::parse_str(value).is_ok() && value.len() == 36
}

const DEFAULT_VISIBLE: &str = r#"{0,{0,{"B",1},0}}"#;

/// `{N, (uuid, name)*N, 0, 0}`: an event list as the older platform stores it.
fn is_event_list(node: &Node) -> bool {
    is_event_list_shaped(node, false)
}

/// [`is_event_list`], also taking the bare `{0}` when `short` is set.
fn is_event_list_shaped(node: &Node, short: bool) -> bool {
    let Some(items) = node.as_list() else {
        return false;
    };
    let Some(count) = items
        .first()
        .and_then(Node::as_leaf)
        .filter(|value| !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|value| value.parse::<usize>().ok())
    else {
        return false;
    };
    // Roots `38`/`46` store a non-empty list without its closing `0,0`.
    if count > items.len() / 2 {
        return false;
    }
    let shape = (items.len() == 2 * count + 3
        && items[items.len() - 2].is("0")
        && items[items.len() - 1].is("0"))
        || ((count >= 1 || short) && items.len() == 2 * count + 1);
    shape && (0..count).all(|j| items[1 + 2 * j].as_leaf().is_some_and(is_uuid))
}

/// `{N, (uuid, name)*N, 0, 0}` -> `{N, (uuid, name)*N, 1, 0, (uuid, 0, 1)*N}`.
fn upgrade_events(node: Node) -> Node {
    if !is_event_list_shaped(&node, true) {
        return node;
    }
    let Node::List(mut items) = node else {
        return node;
    };
    let count = items[0]
        .as_leaf()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    if items.len() == 2 * count + 1 {
        items.extend([Node::leaf("0"), Node::leaf("0")]);
    }
    let count = (items.len() - 3) / 2;
    let handlers = (0..count)
        .map(|j| items[1 + 2 * j].clone())
        .collect::<Vec<_>>();
    let len = items.len();
    items[len - 2] = Node::leaf("1");
    items[len - 1] = Node::leaf("0");
    for handler in handlers {
        items.extend([handler, Node::leaf("0"), Node::leaf("1")]);
    }
    Node::List(items)
}

/// Positions (parent tag, slot) whose empty event list `{0,0,0}` the
/// platform upgrades; everywhere else `{0,0,0}` is not an event list.
const EMPTY_EVENT_SLOTS: &[(&str, usize)] = &[
    ("1", 6),
    ("1", 7),
    ("1", 10),
    ("1", 12),
    ("3", 5),
    ("3", 6),
    ("4", 2),
    ("4", 10),
    ("5", 5),
    ("10", 16),
    ("11", 12),
    ("36", 36),
    ("37", 40),
    ("37", 41),
    ("50", 19),
    ("50", 21),
    ("50", 25),
    ("50", 27),
];

/// Positions whose empty event list roots `37`/`38` store as a bare `{0}`.
const SHORT_EMPTY_EVENT_SLOTS: &[(&str, usize)] = &[
    ("5", 5),
    ("36", 36),
    ("37", 40),
    ("50", 19),
    ("50", 21),
    ("50", 25),
];

/// Drops the default visibility tuple an item record keeps at slot 4 or 5
/// behind its `1` flag.
fn drop_default_visibility(items: &mut Vec<Node>) -> bool {
    if items.len() <= 5 || items[1].as_list().is_none() {
        return false;
    }
    for slot in [4, 3] {
        if items[slot].is("1") && items[slot + 1].rendered() == DEFAULT_VISIBLE {
            items[slot] = Node::leaf("0");
            items.remove(slot + 1);
            return true;
        }
    }
    false
}

/// The members a root `50` closes with, behind its two empty strings and the
/// navigator flag.
const ROOT_50_TRAILER: &[&str] = &[
    "1", "\"\"", "0", "0", "0", "0", "0", "0", "3", "3", "0", "0", "0", "100", "1", "1", "0", "0",
    "0", "{50,0}", "1",
];

/// Roots `37`/`38`/`42`/`46` -> `50`. Behind the root's two empty strings the
/// navigator flag drops to `0` with its item; what follows is a prefix of the
/// `50` trailer, completed from it. Roots `37`/`38` keep four members there (its
/// caption-button items leave) and repeats the third at trailer slot 12.
fn upgrade_root(items: Vec<Node>) -> Vec<Node> {
    let Some(anchor) = (0..items.len().saturating_sub(1))
        .rev()
        .find(|&j| items[j].is("\"\"") && items[j + 1].is("\"\""))
    else {
        return items;
    };
    let old_root = items[0].as_leaf().unwrap_or_default().to_owned();
    let tail_at = anchor + 2;
    let mut rest = items[tail_at..].to_vec();
    let skip = if rest.first().is_some_and(|flag| flag.is("1"))
        && rest.get(1).and_then(Node::as_list).is_some()
    {
        2
    } else {
        1
    };
    rest.drain(..skip.min(rest.len()));
    let trailer = ROOT_50_TRAILER
        .iter()
        .map(|value| parse_str_or_leaf(value))
        .collect::<Vec<_>>();
    let new_rest = if HistoricalForm::uses_short_root_trailer(&old_root) && rest.len() >= 4 {
        let mut new_rest = rest[..4].to_vec();
        new_rest.extend_from_slice(&trailer[4..12]);
        new_rest.push(rest[2].clone());
        new_rest.extend_from_slice(&trailer[13..]);
        new_rest
    } else if rest.len() <= trailer.len() {
        let mut new_rest = rest.clone();
        new_rest.extend_from_slice(&trailer[rest.len()..]);
        new_rest
    } else {
        return items;
    };
    let mut out = Vec::with_capacity(tail_at + 1 + new_rest.len());
    out.push(Node::leaf("50"));
    out.extend_from_slice(&items[1..tail_at]);
    out.push(Node::leaf("0"));
    out.extend(new_rest);
    out
}

/// Item `21` -> `22`: the default visibility tuple leaves, a `0` closes it.
fn upgrade_item(mut items: Vec<Node>) -> Vec<Node> {
    items[0] = Node::leaf("22");
    if items[4].is("1") && items[5].rendered() == DEFAULT_VISIBLE {
        items[4] = Node::leaf("0");
        items.remove(5);
    }
    items.push(Node::leaf("0"));
    items
}

/// Usual group `23` -> `29`: old slots 10 and 22 reappear in the tail.
///
/// Slot 10 is the group's behavior and stays where it is, echoed at 24 and
/// closing slot 28: `0` is an explicit `Usual`, which 8.3.27.2214 writes for
/// these groups under compatibility 8.3.21 (1C:Документооборот z34, 120
/// forms). The re-save the other rules come from went through XML dumped
/// under 8.3.17, where `Usual` is not written, and so reads back as the
/// default (`1` at 10, `3` at 28) instead.
fn upgrade_group(mut items: Vec<Node>) -> Vec<Node> {
    let slot10 = items[10].clone();
    let slot22 = items[22].clone();
    let closing = slot10.as_leaf().unwrap_or("3").to_owned();
    let closing = closing.as_str();
    items[0] = Node::leaf("29");
    items.push(parse_str("{3,4,{0}}"));
    items.push(slot10);
    items.extend([Node::leaf("2"), Node::leaf("0")]);
    items.push(slot22);
    items.push(Node::leaf(closing));
    items
}

/// Button `28` -> `31`: slot 49 refines old slot 15 the way
/// `parse_form_button_location_in_command_bar_at_revision` reads the pair.
fn upgrade_button(items: Vec<Node>) -> Vec<Node> {
    let mut upgraded = items.clone();
    drop_default_visibility(&mut upgraded);
    if upgraded.len() != 48 {
        return items;
    }
    let location = match upgraded[15].as_leaf() {
        Some("0") => "1",
        Some("1") => "3",
        _ => "0",
    };
    upgraded[0] = Node::leaf("31");
    upgraded.extend(["0", location, "1", "0"].map(Node::leaf));
    upgraded
}

/// Table `49` -> `55`: its property bag gains `19 = {"S",""}`, the event
/// list after the bag upgrades, eight members close the record.
fn upgrade_table(items: Vec<Node>) -> Vec<Node> {
    let mut upgraded = items.clone();
    drop_default_visibility(&mut upgraded);
    let Some(count) = upgraded
        .get(54)
        .and_then(Node::as_leaf)
        .and_then(|value| value.parse::<usize>().ok())
    else {
        return items;
    };
    // The record must contain two members per declared entry and its event list.
    if count > upgraded.len().saturating_sub(56) / 2 || upgraded.len() < 56 {
        return items;
    }
    let mut events_slot = 55 + 2 * count;
    upgraded[0] = Node::leaf("55");
    if !upgraded[55..events_slot]
        .chunks_exact(2)
        .any(|entry| entry[0].is("19"))
    {
        upgraded[54] = Node::Leaf((count + 1).to_string());
        upgraded.splice(
            events_slot..events_slot,
            [Node::leaf("19"), parse_str(r#"{"S",""}"#)],
        );
        events_slot += 2;
    }
    if let Some(events) = upgraded
        .get_mut(events_slot)
        .filter(|events| is_event_list(events))
    {
        let old = std::mem::replace(events, Node::leaf(""));
        *events = upgrade_events(old);
    }
    upgraded.extend(["0", "1", "0", "0", "0", "0", "0", "0"].map(Node::leaf));
    upgraded
}

/// Dynamic-list table `51` -> `55`: its property bag loses keys 15 and 19
/// and gains `20 = {"B",1}`, the event list after the bag upgrades, five
/// zeros close the record.
///
/// Table `53` (root `48`, ЗУП 3.1.18: 44 tables re-saved by 8.3.27.2214)
/// takes the same path but closes with two zeros: up to the bag it is the
/// `55` record behind the default visibility tuple, `20` joins its bag in
/// all 44, and 15/19 leave it in most (14 of 21, 11 of 18; their values are
/// the defaults, which `Form.xml` does not spell either way).
fn upgrade_dynamic_list_table(items: Vec<Node>) -> Vec<Node> {
    let closing = if items.first().is_some_and(|tag| tag.is("53")) {
        2
    } else {
        5
    };
    let mut upgraded = items.clone();
    drop_default_visibility(&mut upgraded);
    let Some(count) = upgraded
        .get(54)
        .and_then(Node::as_leaf)
        .and_then(|value| value.parse::<usize>().ok())
    else {
        return items;
    };
    let bag_start = 55;
    if count > (upgraded.len() - bag_start) / 2 {
        return items;
    }
    let bag_end = bag_start + 2 * count;
    let mut bag = upgraded[bag_start..bag_end]
        .chunks_exact(2)
        .map(|pair| (pair[0].clone(), pair[1].clone()))
        .collect::<Vec<_>>();
    let had_20 = bag.iter().any(|(key, _)| key.is("20"));
    bag.retain(|(key, _)| !key.is("15") && !key.is("19"));
    if !had_20 {
        bag.push((Node::leaf("20"), parse_str(r#"{"B",1}"#)));
    }
    let mut rest = upgraded[bag_end..].to_vec();
    if let Some(events) = rest.first_mut().filter(|events| is_event_list(events)) {
        let old = std::mem::replace(events, Node::leaf(""));
        *events = upgrade_events(old);
    }
    let mut out = Vec::with_capacity(upgraded.len() + 5);
    out.push(Node::leaf("55"));
    out.extend_from_slice(&upgraded[1..54]);
    out.push(Node::Leaf(bag.len().to_string()));
    for (key, value) in bag {
        out.push(key);
        out.push(value);
    }
    out.extend(rest);
    out.extend(std::iter::repeat_with(|| Node::leaf("0")).take(closing));
    out
}

/// An item's slot 20: `{1,k,X}` with an event list X grows to
/// `{4,k,X,2,0,1}`; a `{4,k,X,2,0,0}` closes with `1`.
fn upgrade_item_slot_20(items: Vec<Node>) -> Vec<Node> {
    match (items.first().and_then(Node::as_leaf), items.len()) {
        (Some("1"), 3) if is_event_list(&items[2]) => vec![
            Node::leaf("4"),
            items[1].clone(),
            items[2].clone(),
            Node::leaf("2"),
            Node::leaf("0"),
            Node::leaf("1"),
        ],
        (Some("4"), 6) if items[3].is("2") && items[4].is("0") => {
            let mut items = items;
            items[5] = Node::leaf("1");
            items
        }
        _ => items,
    }
}

pub(super) struct Learned {
    root: &'static str,
    parent: &'static str,
    slot: Option<usize>,
    tag: &'static str,
    len: usize,
    new_tag: &'static str,
    visible: bool,
    overrides: &'static [(usize, &'static str)],
    tail: &'static [&'static str],
}

/// The rule learned for this record under the form's own root revision, or
/// failing that under root `42`, the revision with the most evidence.
fn learned_rule(
    root: &str,
    parent: Option<&str>,
    slot: Option<usize>,
    tag: &str,
    len: usize,
) -> Option<&'static Learned> {
    let parent = parent?;
    let matches = |rule: &&Learned, root: &str, slot: Option<usize>| {
        rule.root == root
            && rule.parent == parent
            && rule.slot == slot
            && rule.tag == tag
            && rule.len == len
    };
    HistoricalForm::learned_rule_roots(root)
        .iter()
        .copied()
        .find_map(|root| {
            LEARNED
                .iter()
                .find(|rule| matches(rule, root, slot))
                .or_else(|| LEARNED.iter().find(|rule| matches(rule, root, None)))
        })
}

fn apply_learned(rule: &Learned, items: Vec<Node>) -> Vec<Node> {
    let mut items = items;
    if rule.visible {
        drop_default_visibility(&mut items);
    }
    items[0] = Node::leaf(rule.new_tag);
    for &(slot, value) in rule.overrides {
        if let Some(member) = items.get_mut(slot) {
            *member = parse_str_or_leaf(value);
        }
    }
    items.extend(rule.tail.iter().map(|value| parse_str_or_leaf(value)));
    items
}

/// The root-37 HTML field stores only the first six members of its options
/// and leaves automatically generated service names empty.
fn upgrade_html_field_32(items: &mut [Node]) {
    if let Node::List(options) = &mut items[39]
        && options.len() == 6
        && options[0].is("2")
    {
        options[0] = Node::leaf("3");
        options.extend(["1", "0", "0", "1", "0", "1", "1"].map(Node::leaf));
        options[5] = upgrade_events(options[5].clone());
    }
    let Some(owner) = items[6]
        .as_leaf()
        .and_then(|name| name.strip_suffix('"'))
        .filter(|name| name.starts_with('"') && name.len() > 1)
        .map(str::to_owned)
    else {
        return;
    };
    for (slot, revision, suffix) in [
        (42, "19", "КонтекстноеМеню"),
        (52, "8", "РасширеннаяПодсказка"),
    ] {
        if let Node::List(service) = &mut items[slot]
            && service.first().is_some_and(|tag| tag.is(revision))
            && service.get(6).is_some_and(|name| name.is(r#""""#))
        {
            service[6] = Node::Leaf(format!("{owner}{suffix}\""));
        }
    }
}

/// Root 42 can leave names empty on the service records of a table
/// and its three additions. Expand only the stored, identified children.
/// Their record identities and any explicit names remain authoritative.
fn expand_table_service_names(owner: &str, children: &mut [Node], table: bool) {
    let Some(prefix) = owner
        .strip_suffix('"')
        .filter(|s| s.starts_with('"') && s.len() > 1)
    else {
        return;
    };
    for child in children {
        let Node::List(fields) = child else { continue };
        let [
            revision,
            Node::List(identity),
            _,
            _,
            flag,
            kind,
            name,
            rest @ ..,
        ] = fields.as_mut_slice()
        else {
            continue;
        };
        let [id, class] = identity.as_slice() else {
            continue;
        };
        if !flag.is("0")
            || !class.is(ibcmd_format_schema::form::FORM_ITEM_CLASS_UUID)
            || id
                .as_leaf()
                .and_then(|v| v.parse::<u32>().ok())
                .is_none_or(|v| v == 0)
        {
            continue;
        }
        let Some(suffix) = ibcmd_format_schema::form::legacy_table_service_suffix(
            revision.as_leaf(),
            kind.as_leaf(),
            table,
        ) else {
            continue;
        };
        if name.is(r#""""#) {
            *name = Node::Leaf(format!("{prefix}{suffix}\""));
        }
        if revision.is("4")
            && let Some(name) = name.as_leaf()
        {
            expand_table_service_names(name, rest, false);
        }
    }
}

fn synthesize_choice_parameter_links_pair(primary: &[Node]) -> Option<(Vec<Node>, Vec<Node>)> {
    let tag = primary.first()?.as_leaf()?;
    if !HistoricalForm::is_choice_parameter_links_primary_tag(tag) {
        return None;
    }
    let count_token = primary.get(1)?.as_leaf()?;
    let count = count_token.parse::<usize>().ok()?;
    if count_token != count.to_string() {
        return None;
    }
    let mut upgraded_primary = Vec::with_capacity(primary.len());
    upgraded_primary.push(Node::leaf(
        HistoricalForm::CHOICE_PARAMETER_LINKS_PRIMARY_TAG,
    ));
    upgraded_primary.push(Node::leaf(count_token));

    let mut mirror = Vec::with_capacity(primary.len().saturating_add(count.saturating_mul(2)));
    mirror.push(Node::leaf(
        HistoricalForm::CHOICE_PARAMETER_LINKS_MIRROR_TAG,
    ));
    mirror.push(Node::leaf(count_token));

    let mut cursor = 2usize;
    for _ in 0..count {
        let name = primary
            .get(cursor)?
            .as_leaf()
            .and_then(|raw| crate::record_text::parse_1c_quoted_string(raw).ok())?;
        if name.is_empty() {
            return None;
        }
        let mode = primary.get(cursor + 1)?.as_leaf()?;
        let segments = HistoricalForm::choice_parameter_link_path_segments(mode)?;
        for offset in 0..segments {
            let segment = primary.get(cursor + 2 + offset)?.as_list()?;
            let valid_len = if segments == 1 {
                segment.len() == 1
            } else {
                !segment.is_empty() && segment.len() <= 2
            };
            if !valid_len {
                return None;
            }
        }
        let value_change_index = cursor + 2 + segments;
        let value_change = primary.get(value_change_index)?.as_leaf()?;
        if !HistoricalForm::is_choice_parameter_link_value_change(value_change) {
            return None;
        }
        let entry_end = value_change_index + 1;
        upgraded_primary.extend_from_slice(&primary[cursor..entry_end]);
        mirror.extend_from_slice(&primary[cursor..entry_end]);
        mirror.push(Node::leaf("\"\""));
        mirror.push(Node::leaf("\"\""));
        cursor = entry_end;
    }
    (cursor == primary.len()).then_some((upgraded_primary, mirror))
}

fn upgrade_synthesized_choice_parameter_links(upgraded: &mut [Node]) {
    let Some((upgraded_primary, mirror)) = upgraded
        .get(HistoricalForm::INPUT_FIELD_OPTIONS_PRIMARY_LINKS_SLOT)
        .and_then(Node::as_list)
        .and_then(synthesize_choice_parameter_links_pair)
    else {
        return;
    };
    upgraded[HistoricalForm::INPUT_FIELD_OPTIONS_PRIMARY_LINKS_SLOT] = Node::List(upgraded_primary);
    upgraded[HistoricalForm::INPUT_FIELD_OPTIONS_MIRROR_LINKS_SLOT] = Node::List(mirror);
}

fn parse_str_or_leaf(value: &str) -> Node {
    if value.starts_with('{') {
        parse_str(value)
    } else {
        Node::leaf(value)
    }
}

fn upgrade(
    node: Node,
    root: &str,
    depth: usize,
    parent: Option<&str>,
    slot: Option<usize>,
    lossless: &mut bool,
) -> Node {
    let Node::List(items) = node else {
        return node;
    };
    let own = items
        .first()
        .and_then(Node::as_leaf)
        .map(str::to_owned)
        .unwrap_or_default();
    let is_item = items.len() > 5
        && items[1]
            .as_list()
            .is_some_and(|identity| identity.len() == 2);
    let parent_kind = parent.map(|parent| parent.split(':').next().unwrap_or(parent));
    let items = if depth == 0 && own == "3" {
        let mut items = items;
        items[0] = Node::leaf("4");
        items
    } else if depth == 0 && own == "2" {
        // Container `2` lacks the last two members of `4`.
        let mut items = items;
        items[0] = Node::leaf("4");
        items.extend([Node::leaf("0"), Node::leaf("0")]);
        items
    } else if depth == 1 && HistoricalForm::is_legacy_root_tag(&own) {
        upgrade_root(items)
    } else if HistoricalForm::uses_legacy_attribute_markers(root)
        && depth == 2
        && parent.is_some_and(HistoricalForm::is_attributes_container_tag)
        && HistoricalForm::is_attribute_record_tag(&own)
        && items.len() >= 6
        && items[1].as_list().is_some_and(|id| id.len() == 1)
    {
        let mut items = items;
        // An empty language/text pair supplies no title. The legacy type
        // tuple carries its element descriptors behind an empty marker.
        if items[4] == parse_str(r#"{1,1,{"",""}}"#) {
            items[4] = parse_str("{1,0}");
        }
        if let Node::List(pattern) = &mut items[5]
            && pattern.len() > 1
            && pattern[0].is(r#""""#)
        {
            pattern[0] = Node::leaf(r#""Pattern""#);
        }
        items
    } else if own == "21" && is_item {
        upgrade_item(items)
    } else if own == "49" && depth > 1 && items.len() > 90 && items[1].as_list().is_some() {
        let mut upgraded = upgrade_table(items);
        if let [revision, _, _, _, visibility, name, children @ ..] = upgraded.as_mut_slice()
            && ibcmd_format_schema::form::has_legacy_table_service_defaults(
                root,
                revision.as_leaf(),
                visibility.as_leaf(),
            )
            && let Some(owner) = name.as_leaf()
        {
            expand_table_service_names(owner, children, true);
        }
        upgraded
    } else if matches!(own.as_str(), "51" | "53")
        && depth > 1
        && items.len() > 90
        && items[1].as_list().is_some()
    {
        // This export rule can discard old property-bag entries.
        *lossless = false;
        upgrade_dynamic_list_table(items)
    } else if parent_kind == Some("22") && own == "28" && matches!(items.len(), 48 | 49) {
        upgrade_button(items)
    } else if parent_kind == Some("22") && own == "23" && items.len() == 23 {
        upgrade_group(items)
    } else if parent_kind == Some("22")
        && slot == Some(20)
        && matches!((own.as_str(), items.len()), ("1", 3) | ("4", 6))
    {
        // Completing the short tuple is additive. The long rule can
        // overwrite an existing final value.
        *lossless &= ibcmd_form_schema::HistoricalForm::additive_item_options(&own);
        upgrade_item_slot_20(items)
    } else if let Some(rule) = learned_rule(root, parent, slot, &own, items.len()) {
        *lossless &= rule.overrides.is_empty();
        let mut upgraded = apply_learned(rule, items);
        if HistoricalForm::is_upgraded_input_field_options(rule.new_tag, upgraded.len(), rule.tail)
        {
            upgrade_synthesized_choice_parameter_links(&mut upgraded);
        }
        if HistoricalForm::uses_html_field_32_upgrade(root)
            && HistoricalForm::is_html_field_32_upgrade(&own, rule.new_tag)
            && upgraded[5].is("15")
        {
            upgrade_html_field_32(&mut upgraded);
        }
        upgraded
    } else {
        items
    };
    let mut items = items;
    let field_prefix = usize::from(items.get(4).is_some_and(|flag| flag.is("1")));
    // Revision 33 stores empty names on a field's own menu and tooltip.
    // The native re-save expands each using the name of the owning field.
    if root == "46"
        && own == "33"
        && items.first().is_some_and(|tag| tag.is("37"))
        && let Some(name) = items
            .get(6 + field_prefix)
            .and_then(Node::as_leaf)
            .and_then(|name| name.strip_suffix('"'))
            .filter(|name| name.starts_with('"') && name.len() > 1)
    {
        let name = name.to_owned();
        for (slot, revision, suffix) in [
            (42, "21", "КонтекстноеМеню"),
            (52, "10", "РасширеннаяПодсказка"),
        ] {
            if let Some(Node::List(service)) = items.get_mut(slot + field_prefix)
                && service.first().is_some_and(|tag| tag.is(revision))
                && service.get(6).is_some_and(|value| value.is(r#""""#))
            {
                service[6] = Node::leaf(&format!("{name}{suffix}\""));
            }
        }
    }
    let this = Node::List(items);
    let context = context_tag(&this);
    let kind = context
        .as_deref()
        .map(|context| context.split(':').next().unwrap_or(context).to_owned());
    let Node::List(items) = this else {
        unreachable!()
    };
    let root_events_slot = if depth == 1
        && kind
            .as_deref()
            .is_some_and(HistoricalForm::is_upgraded_root_tag)
    {
        items
            .get(FormRootPropertyBagSchema::COUNT_SLOT)
            .and_then(Node::as_leaf)
            .and_then(|value| value.parse::<usize>().ok())
            .and_then(|count| {
                FormRootPropertyBagSchema::FIRST_ENTRY_SLOT.checked_add(count.checked_mul(2)?)
            })
    } else {
        None
    };
    let attributes_extras_start = if depth == 1
        && slot == Some(3)
        && kind
            .as_deref()
            .is_some_and(HistoricalForm::is_attributes_container_tag)
    {
        items
            .get(1)
            .and_then(Node::as_leaf)
            .and_then(|value| value.parse::<usize>().ok())
            .and_then(|count| 2usize.checked_add(count))
    } else {
        None
    };
    Node::List(
        items
            .into_iter()
            .enumerate()
            .map(|(index, child)| {
                if attributes_extras_start.is_some_and(|start| index >= start) {
                    return child;
                }
                let slot_is = |slots: &[(&str, usize)]| {
                    kind.as_deref()
                        .is_some_and(|kind| slots.contains(&(kind, index)))
                };
                let len = child.as_list().map_or(0, <[Node]>::len);
                let empty = child.as_list().is_some_and(|list| list[0].is("0"));
                // A standard object field uses its stored form attribute id directly.
                // The historical id substitutions for other chains would change its owner.
                if root == "46"
                    && slot_is(&[("37", 11 + field_prefix)])
                    && let Some([count, attribute, field]) = child.as_list()
                    && count.is("2")
                    && attribute.as_list().is_some_and(|parts| parts.len() == 1)
                    && let Some([id]) = field.as_list()
                    && id
                        .as_leaf()
                        .and_then(|value| value.parse::<i32>().ok())
                        .is_some_and(|value| value < 0)
                {
                    return child;
                }
                let is_root_events = root_events_slot == Some(index);
                let child = if is_event_list_shaped(&child, true)
                    && (!empty
                        || (len == 3 && (is_root_events || slot_is(EMPTY_EVENT_SLOTS)))
                        || (len == 1 && (is_root_events || slot_is(SHORT_EMPTY_EVENT_SLOTS))))
                {
                    upgrade_events(child)
                } else {
                    child
                };
                upgrade(
                    child,
                    root,
                    depth + 1,
                    context.as_deref(),
                    Some(index),
                    lossless,
                )
            })
            .collect(),
    )
}

/// The body text of a root-`42` form as 8.3.27.2214 re-saves it; `None` for
/// any other body.
pub(super) fn upgrade_root_42_body(plain: &str) -> Option<String> {
    let start = plain.find('{')?;
    let (body, end) = parse(plain, start)?;
    let items = body.as_list()?;
    let root = items.get(1).and_then(tag)?.to_owned();
    let container_ok =
        tag(&body).is_some_and(|container| HistoricalForm::export_upgraded_root(container, &root));
    if !container_ok {
        return None;
    }
    let mut lossless = true;
    let upgraded = upgrade(body, &root, 0, None, None, &mut lossless);
    let mut out = String::with_capacity(plain.len() + plain.len() / 8);
    out.push_str(&plain[..start]);
    upgraded.render(&mut out);
    out.push_str(&plain[end..]);
    Some(out)
}

include!("form_root_42_rules.rs");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_unnamed_table_services_get_the_owning_name() {
        let mut children = [
            parse_str(r#"{21,{5,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,8,""}"#),
            parse_str(r#"{21,{6,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,"Bar"}"#),
            parse_str(r#"{21,{7,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,2,""}"#),
            parse_str(r#"{21,{8,00000000-0000-0000-0000-000000000000},0,0,0,8,""}"#),
        ];
        let before = children.clone();
        expand_table_service_names(r#""Grid""#, &mut children, true);
        assert!(children[0].rendered().contains(r#""GridКонтекстноеМеню""#));
        assert_eq!(&children[1..], &before[1..]);
    }

    #[test]
    fn an_old_event_list_gains_its_handler_calls() {
        let events =
            parse_str("{1,9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b,\"ПриСозданииНаСервере\",0,0}");
        assert_eq!(
            upgrade_events(events).rendered(),
            "{1,9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b,\"ПриСозданииНаСервере\",1,0,9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b,0,1}"
        );
    }

    #[test]
    fn a_root_42_command_bar_reads_as_the_re_saved_record() {
        // The shape of 1C:Документооборот's root-42 forms: container 3, the
        // root's command bar a record `21` behind the default visibility
        // tuple, a navigator item before the tail.
        let plain = concat!(
            "\u{feff}{3,{42,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,0,0,",
            "{1,9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b,\"ПриСозданииНаСервере\",0,0},{0},1,",
            "{21,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,1,{0,{0,{\"B\",1},0}},9,\"ФормаКоманднаяПанель\",",
            "{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3},",
            "0,\"\",\"\",1,{21,{0},0,0,0,7,\"Navigator\",{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3},",
            "1,\"\",0,0,0,0,0,0,3,3,0,0,0},\"\",{0,0},{0,0},{0,0},{0,0},0,0}"
        );
        let upgraded = upgrade_root_42_body(plain).unwrap();
        assert_eq!(
            upgraded,
            concat!(
                "\u{feff}{4,{50,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,0,0,",
                "{1,9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b,\"ПриСозданииНаСервере\",1,0,9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b,0,1},{0},1,",
                "{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,\"ФормаКоманднаяПанель\",",
                "{1,0},{1,0},0,1,0,0,0,2,2,{3,4,{0}},{7,3,0,1,100},{0,0,0},1,{0,0,1},0,1,0,0,0,3,3,0},",
                "0,\"\",\"\",0,1,\"\",0,0,0,0,0,0,3,3,0,0,0,100,1,1,0,0,0,{50,0},1},\"\",{0,0},{0,0},{0,0},{0,0},0,0}"
            )
        );
    }

    #[test]
    fn a_table_53_reads_as_the_re_saved_55() {
        // Up to its bag a `53` is the `55` behind the default visibility
        // tuple; key 15 leaves the bag, `20` joins it, two zeros close.
        let mut members = vec![
            "53".to_owned(),
            "{1,02023637-7868-4a5f-8576-835a76e0c9ba}".to_owned(),
            "0".to_owned(),
            "0".to_owned(),
            "1".to_owned(),
            DEFAULT_VISIBLE.to_owned(),
        ];
        members.resize(55, "0".to_owned());
        members.extend(["1", "15", r#"{"U"}"#].map(str::to_owned));
        members.resize(95, "0".to_owned());
        let items = parse_str(&format!("{{{}}}", members.join(",")))
            .as_list()
            .unwrap()
            .to_vec();
        let upgraded = upgrade_dynamic_list_table(items);
        let mut expected = vec![
            "55".to_owned(),
            "{1,02023637-7868-4a5f-8576-835a76e0c9ba}".to_owned(),
            "0".to_owned(),
            "0".to_owned(),
            "0".to_owned(),
        ];
        expected.resize(54, "0".to_owned());
        expected.extend(["1", "20", r#"{"B",1}"#].map(str::to_owned));
        expected.resize(96, "0".to_owned());
        assert_eq!(
            Node::List(upgraded).rendered(),
            format!("{{{}}}", expected.join(","))
        );
    }

    #[test]
    fn revision_49_keeps_existing_property_19_and_checks_the_declared_count() {
        let mut table = vec![Node::leaf("0"); 55];
        table[0] = Node::leaf("49");
        table[54] = Node::leaf("1");
        let value = parse_str(r#"{"S","saved"}"#);
        table.extend([Node::leaf("19"), value.clone(), parse_str("{0,0,0}")]);
        let upgraded = upgrade_table(table.clone());
        assert!(upgraded[0].is("55"));
        assert!(upgraded[54].is("1"));
        assert!(upgraded[55].is("19"));
        assert_eq!(upgraded[56], value);
        table[54] = Node::Leaf(usize::MAX.to_string());
        assert_eq!(upgrade_table(table.clone()), table);
    }

    #[test]
    fn oversized_dynamic_list_property_counts_keep_the_original_record() {
        for tag in ["53", "51"] {
            for count in [usize::MAX, usize::MAX / 2 + 1, usize::MAX / 2, 20] {
                let mut members = vec![
                    tag.to_owned(),
                    "{1,02023637-7868-4a5f-8576-835a76e0c9ba}".to_owned(),
                    "0".to_owned(),
                    "0".to_owned(),
                    "1".to_owned(),
                    DEFAULT_VISIBLE.to_owned(),
                ];
                members.resize(55, "0".to_owned());
                members.push(count.to_string());
                members.resize(95, "0".to_owned());
                let items = parse_str(&format!("{{{}}}", members.join(",")))
                    .as_list()
                    .unwrap()
                    .to_vec();
                let original = Node::List(items.clone()).rendered();
                assert_eq!(
                    Node::List(upgrade_dynamic_list_table(items)).rendered(),
                    original,
                    "tag {tag}, oversized count {count}"
                );
            }
        }
    }

    #[test]
    fn a_body_of_another_root_is_left_alone() {
        assert_eq!(upgrade_root_42_body("{4,{50,0},\"\",0}"), None);
        assert_eq!(upgrade_root_42_body("{2,{35,0},\"\",0}"), None);
        assert_eq!(upgrade_root_42_body("{2,{39,0},\"\",0}"), None);
    }

    #[test]
    fn synthesizes_matching_5006_and_5007_links_for_legacy_input_field_options() {
        let primary = parse_str(
            r#"{5004,2,"Filter.Owner",1,{1},0,"Filter.Item",2,{94,02023637-7868-4a5f-8576-835a76e0c9ba},{18,5bdad865-f2c5-434b-8041-ba4aad3b6687},1}"#,
        );
        let (upgraded_primary, mirror) =
            synthesize_choice_parameter_links_pair(primary.as_list().unwrap()).unwrap();
        assert_eq!(
            Node::List(upgraded_primary).rendered(),
            r#"{5006,2,"Filter.Owner",1,{1},0,"Filter.Item",2,{94,02023637-7868-4a5f-8576-835a76e0c9ba},{18,5bdad865-f2c5-434b-8041-ba4aad3b6687},1}"#
        );
        assert_eq!(
            Node::List(mirror).rendered(),
            r#"{5007,2,"Filter.Owner",1,{1},0,"","","Filter.Item",2,{94,02023637-7868-4a5f-8576-835a76e0c9ba},{18,5bdad865-f2c5-434b-8041-ba4aad3b6687},1,"",""}"#
        );

        // Malformed primary collections must fail closed instead of synthesizing a mirror.
        for bad in [
            r#"{5004,1,"",1,{1},0}"#,
            r#"{5004,1,"Filter.Owner",9,{1},0}"#,
            r#"{5004,1,"Filter.Owner",1,{1},2}"#,
            r#"{5004,01,"Filter.Owner",1,{1},0}"#,
            r#"{5004,1,"Filter.Owner",1,{1},0,extra}"#,
        ] {
            let parsed = parse_str(bad);
            assert!(
                synthesize_choice_parameter_links_pair(parsed.as_list().unwrap()).is_none(),
                "accepted malformed primary: {bad}"
            );
        }
    }

    #[test]
    fn already_modern_input_field_options_do_not_rewrite_stored_5004_pair() {
        let mut options = vec!["0".to_owned(); 66];
        options[0] = "36".to_owned();
        options[26] = "{5004,0}".to_owned();
        options[64] = "{5007,0}".to_owned();
        let plain = format!(
            r#"{{3,{{46,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{{1,0}},0,0,1,1,1,0,0,0,{{0,1,0}},{{0}},0,1,77ffcc29-7f2d-4223-b22f-19666e7250ba,{{37,{{1,02023637-7868-4a5f-8576-835a76e0c9ba}},0,0,0,2,"Probe",{{{}}}}},"","",0,1,"",0,0,0,0,0,0,3,3,0,1,0}},"",{{4,0}},{{0,0}},{{0,0}},{{0,0}},{{0,0}},0,0}}"#,
            options.join(",")
        );
        let upgraded = upgrade_root_42_body(&plain).unwrap();
        assert!(upgraded.contains("{5004,0}"));
        assert!(!upgraded.contains("{5006,0}"));
    }

    #[test]
    fn container_2_roots_36_and_38_upgrade_structure_and_events() {
        let root36 = concat!(
            "{2,{36,0,1,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,1,24,{\"\",0},{0},{0},1,",
            "{19,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,\"FormCommandBar\",{1,0},{1,0},0,1,0,0,0,2,2,{4,4,{0},4},{8,3,0,1,100},{0,0,0},1,{1,0,1,0},0,1,0,0},",
            "0,\"\",\"\",0,1,\"\",2,0},\"\",{4,0},{0,0},{0,0},{0,0},{0,0}}"
        );
        let upgraded36 = upgrade_root_42_body(root36).unwrap();
        assert!(upgraded36.starts_with("{4,{50,"));
        assert!(upgraded36.contains(",24,{\"\",0},{0,1,0},{0},1,{22,"));
        assert!(
            upgraded36
                .contains(",\"\",\"\",0,1,\"\",2,0,0,0,0,0,3,3,0,0,2,100,1,1,0,0,0,{50,0},1}")
        );
        assert!(upgraded36.ends_with(",{0,0},{0,0},0,0}"));

        let root38 = concat!(
            "{2,{38,0,1,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},0,0,1,1,1,0,1,2,0,{\"\",0,0},24,{\"\",0},{0},{0},1,",
            "{19,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,\"FormCommandBar\",{1,0},{1,0},0,1,0,0,0,2,2,{4,4,{0},4},{8,3,0,1,100},{0,0,0},1,{1,0,1,0},0,1,0,0},",
            "0,\"\",\"\",0,1,\"\",2,0},\"\",{4,0},{0,0},{0,0},{0,0},{0,0}}"
        );
        let upgraded38 = upgrade_root_42_body(root38).unwrap();
        assert!(upgraded38.starts_with("{4,{50,"));
        assert!(upgraded38.contains(",0,{\"\",0,0},24,{\"\",0},{0,1,0},{0},1,{22,"));
        assert!(
            upgraded38
                .contains(",\"\",\"\",0,1,\"\",2,0,0,0,0,0,3,3,0,0,2,100,1,1,0,0,0,{50,0},1}")
        );
        assert!(upgraded38.ends_with(",{0,0},{0,0},0,0}"));
    }

    #[test]
    fn root_46_preserves_conditional_appearance_binding_chains_without_swapping() {
        for id in ["1", "2", "3", "4", "5"] {
            let plain = format!(
                concat!(
                    "{{3,{{46,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{{1,0}},1,0,1,1,1,0,1,0,{{0,1,0}},{{0}},0,0,\"\",\"\",0,1,\"\",0,0,0,0,0,0,3,3,0,1,0}},\"\",",
                    "{{4,1,{{9,{{{id}}},0,\"Object\",{{1,0}},{{\"Pattern\"}},{{0}},{{0}},{{0,0}},{{0,0}},1,0,0,0,{{0,0}},{{0,0}}}},0,1,\"Object.Вид\",\"Object.Type\",{{2,{{{id}}},{{-10}}}},{{1,{{{id}}}}},{{#base64:AA==}}}},",
                    "{{0,0}},{{0,0}},{{0,0}},{{0,0}},0,0}}"
                ),
                id = id
            );
            let upgraded = upgrade_root_42_body(&plain).unwrap();
            assert!(
                upgraded.contains(&format!(
                    r#""Object.Вид","Object.Type",{{2,{{{id}}},{{-10}}}},{{1,{{{id}}}}}"#
                )),
                "id={id} chain was mutated: {upgraded}"
            );
            let parsed = crate::blob::parse_declared_form_body(&upgraded).unwrap();
            let layout =
                crate::attributes_tail::scan_form_attributes_tail_layout(&parsed.trailing[0])
                    .unwrap()
                    .unwrap();
            assert_eq!(layout.binding_count, 1);
        }

        // A genuinely mismatched resolved/owner pair must not be accidentally repaired by 2->1 swap.
        let mismatched = concat!(
            "{3,{46,0,0,0,0,1,0,0,00000000-0000-0000-0000-000000000000,1,{1,0},1,0,1,1,1,0,1,0,{0,1,0},{0},0,0,\"\",\"\",0,1,\"\",0,0,0,0,0,0,3,3,0,1,0},\"\",",
            "{4,1,{9,{1},0,\"Object\",{1,0},{\"Pattern\"},{0},{0},{0,0},{0,0},1,0,0,0,{0,0},{0,0}},0,1,\"Object.Вид\",\"Object.Type\",{2,{2},{-10}},{1,{1}},{#base64:AA==}},",
            "{0,0},{0,0},{0,0},{0,0},0,0}"
        );
        let upgraded = upgrade_root_42_body(mismatched).unwrap();
        let parsed = crate::blob::parse_declared_form_body(&upgraded).unwrap();
        assert!(
            crate::attributes_tail::scan_form_attributes_tail_layout(&parsed.trailing[0]).is_err()
        );
    }
}
