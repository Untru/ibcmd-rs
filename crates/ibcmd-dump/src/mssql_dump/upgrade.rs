//! Metadata records stored in older record versions, upgraded the way the
//! platform upgrades them when it loads a configuration.
//!
//! A configuration saved by an older platform keeps its records in the
//! object-record versions of that platform; 8.3.27 reads them and, on save,
//! writes the current version. The readers of this crate know the current
//! versions (and some older ones); a rule here rewrites a record from an older
//! version into one they read, member by member, only where the platform's own
//! upgrade is evidenced:
//!
//! - pairs of a corpus as stored and the same configuration re-serialized by
//!   8.3.27 (`_onecdec/reserialize.py`: its native XML loaded back and saved),
//!   compared record by record (`_onecdec/upgrade_rules.py`);
//! - fixtures derived from a platform-built configuration by the inverse
//!   rewrite, which the platform itself loads and dumps to the XML of the
//!   original (`_onecdec/make_upgrade_fixtures.py`).
//!
//! A record in a version no rule names is left as stored; its reader refuses
//! it as before (fail closed).

use ibcmd_format_schema::configuration_root::USE_PURPOSE_CLASS_ID;
use ibcmd_schema::metadata_record_upgrades::{
    ATTRIBUTE_WRAPPER_UPGRADES, INLINE_ATTRIBUTE_BODY_COLLECTIONS, INLINE_ATTRIBUTE_BODY_LAYOUT,
    INLINE_ATTRIBUTE_EMPTY_STRING_FILL_TAIL, INLINE_ATTRIBUTE_TARGET_REVISION,
    INLINE_ATTRIBUTE_UNDEFINED_FILL_TAIL, INLINE_ATTRIBUTE_WRAPPER_TAG, InlineAttributeBodyShape,
    LEGACY_EXTERNAL_FORM_LAYOUT, LegacyExternalFormKind, LegacyMetadataRecordLayout,
    TABULAR_SECTION_APPENDED_MEMBERS, TABULAR_SECTION_HEADER_TAG, TABULAR_SECTION_LEGACY_REVISION,
    TABULAR_SECTION_RECORD_LAYOUT, TABULAR_SECTION_RECORD_MARKER, TABULAR_SECTION_TARGET_REVISION,
    enum_owner_upgrade, history_owner_upgrade, information_register_owner_upgrade,
    inline_attribute_body_shape, legacy_external_form_flags_valid,
    legacy_external_form_header_matches_uuid, legacy_external_form_kind,
    legacy_tabular_section_identity,
};
use std::ops::Range;

use super::metadata::{MetadataTextRow, parse_metadata_object_code};

/// Upgrade every row whose kind (as the configuration root states it) has a
/// rule for the version the row is stored in.
pub(super) fn upgrade_metadata_text_rows(rows: &mut [MetadataTextRow]) {
    for row in rows {
        let Some(kind) = row.kind.as_deref() else {
            continue;
        };
        if let Some(text) = upgrade_metadata_record(kind, &row.text) {
            row.object_code = parse_metadata_object_code(&text);
            row.text = text;
        }
    }
}

/// The record rewritten into a version the readers know, or `None` when no
/// rule applies (current versions, unknown versions, other kinds).
pub(super) fn upgrade_metadata_record(kind: &str, text: &str) -> Option<String> {
    match kind {
        "ExchangePlan" => upgrade_exchange_plan(text),
        "CommonPicture" => upgrade_common_picture(text),
        "Subsystem" => retag_owner(text, "20", 8, "21"),
        LegacyMetadataRecordLayout::ENUM_KIND => upgrade_enum(text),
        _ => None,
    }
}

/// An enum owner `{19,…}` (20 members) or `{18,…}` (19) -> `{20,…}` (21).
///
/// Evidence: one 8.3.27 corpus stores enums in all three versions; member by
/// member the older ones are the current one cut short -- version 19 lacks
/// the trailing choice-history-on-input code (dumped `Auto`, `0`), version 18
/// also the characteristics list before it (dumped empty, `{0,{0}}`). Their
/// `{0}` standard-attribute slot dumps no `<StandardAttributes>`, as in a
/// current enum.
fn upgrade_enum(text: &str) -> Option<String> {
    let root_open = text.find('{')?;
    let (root, _) = members(text, root_open)?;
    if !LegacyMetadataRecordLayout::ordinary_root(member(text, root.first()?)) {
        return None;
    }
    let (owner, owner_close) = members(text, list_open(text, root.get(1)?)?)?;
    let upgrade = enum_owner_upgrade(member(text, owner.first()?), owner.len())?;
    let target = upgrade.target_revision;
    let appended = upgrade.appended_members;
    let tag = trimmed(text, &owner[0]);
    Some(format!(
        "{}{target}{}{appended}{}",
        &text[..tag.start],
        &text[tag.end..owner_close],
        &text[owner_close..]
    ))
}

/// An information register owner of version 27, 29 or 30 -> 33.
///
/// Older owners stop before the slots later versions append: version 30
/// lacks the last two data-history flags, version 29 also the data-history
/// slot, version 27 also both totals-slice flags; two 8.3.27 corpora dump
/// them as `false`, `false`, `DontUse`, `false`, `false` (`0` each). Kinds and
/// generated-type schemas are told by the version, so the register is only
/// read as one -- and its record-set types indexed -- once upgraded.
fn upgrade_information_register_owner(text: &str) -> Option<String> {
    let root_open = text.find('{')?;
    let (root, _) = members(text, root_open)?;
    if !LegacyMetadataRecordLayout::information_register_root(
        member(text, root.first()?),
        root.len(),
        member(text, root.get(2)?),
    ) {
        return None;
    }
    let collections = root[3..]
        .iter()
        .map(|range| {
            let compact: String = member(text, range)
                .chars()
                .filter(|c| !c.is_whitespace())
                .take(38)
                .collect();
            compact.get(1..37).map(str::to_owned)
        })
        .collect::<Option<Vec<_>>>()?;
    if !collections
        .iter()
        .any(|id| id == LegacyMetadataRecordLayout::INFORMATION_REGISTER_RESOURCES)
    {
        return None;
    }
    let (owner, owner_close) = members(text, list_open(text, &root[1])?)?;
    let upgrade = information_register_owner_upgrade(member(text, owner.first()?), owner.len())?;
    let target = upgrade.target_revision;
    let appended = upgrade.appended_members;
    let tag = trimmed(text, &owner[0]);
    Some(format!(
        "{}{target}{}{appended}{}",
        &text[..tag.start],
        &text[tag.end..owner_close],
        &text[owner_close..]
    ))
}

fn upgrade_document_journal(text: &str) -> Option<String> {
    let root_open = text.find('{')?;
    let (root, _) = members(text, root_open)?;
    let owner_open = list_open(text, root.get(1)?)?;
    let (owner, _) = members(text, owner_open)?;
    let attributes: String = member(text, owner.get(12)?)
        .chars()
        .filter(|c| !c.is_whitespace())
        .take(17)
        .collect();
    if !LegacyMetadataRecordLayout::document_journal_owner(owner.len(), &attributes) {
        return None;
    }
    retag_owner(text, "25", 17, "26")
}

/// A command group `{1,{3,{3,…8 members},…},…}` -> its picture `{4,…,""}`.
///
/// Evidence: one 8.3.27 corpus stores 13 of its 31 command groups with the
/// older picture record; 8.3.27.2214 dumps them like the current ones (the
/// header block is left to `upgrade_header_blocks`).
fn upgrade_command_group(text: &str) -> Option<String> {
    let root_open = text.find('{')?;
    let (root, _) = members(text, root_open)?;
    if !LegacyMetadataRecordLayout::ordinary_root(member(text, root.first()?)) {
        return None;
    }
    let (owner, _) = members(text, list_open(text, root.get(1)?)?)?;
    if !LegacyMetadataRecordLayout::command_group_owner(member(text, owner.first()?), owner.len()) {
        return None;
    }
    let (picture, picture_close) = members(text, list_open(text, &owner[1])?)?;
    if !LegacyMetadataRecordLayout::command_picture(member(text, picture.first()?), picture.len()) {
        return None;
    }
    let tag = trimmed(text, &picture[0]);
    Some(format!(
        "{}4{},\"\"{}",
        &text[..tag.start],
        &text[tag.end..picture_close],
        &text[picture_close..]
    ))
}

/// The owner record `{<from>,…}` of `members` members retagged `<to>`, all
/// members kept.
///
/// Subsystem `{20,…}` -> `{21,…}` (8 members each): re-serialized by 8.3.27,
/// the subsystems of a real configuration stored as 20 and as 21 came back
/// alike -- `{22,…}` with one member `0` appended, nothing else changed (2 and
/// 4 records); the reader reads 21 as it is.
fn retag_owner(text: &str, from: &str, count: usize, to: &str) -> Option<String> {
    let root_open = text.find('{')?;
    let (root, _) = members(text, root_open)?;
    if member(text, root.first()?) != "1" {
        return None;
    }
    let owner_open = list_open(text, root.get(1)?)?;
    let (owner, _) = members(text, owner_open)?;
    if owner.len() != count || member(text, &owner[0]) != from {
        return None;
    }
    let tag = trimmed(text, &owner[0]);
    Some(format!("{}{to}{}", &text[..tag.start], &text[tag.end..]))
}

/// Upgrades a Subsystem owner record `{20,…}` or `{21,…}` (8 members) to `{22,…}`
/// (9 members, appending `UseOneCommand = 0`) for `ibcmd-metadata-model`.
pub(super) fn upgrade_subsystem_to_v22(text: &str) -> Option<String> {
    let root_open = text.find('{')?;
    let (root, _) = members(text, root_open)?;
    if !LegacyMetadataRecordLayout::ordinary_root(member(text, root.first()?))
        || root.len() != 4
        || member(text, root.get(2)?).parse::<u32>().ok() != Some(1)
    {
        return None;
    }
    let owner_open = list_open(text, root.get(1)?)?;
    let (owner, owner_close) = members(text, owner_open)?;
    let rev = member(text, &owner[0]).parse::<u32>().ok()?;
    // Some v21 owners already carry UseOneCommand. Preserve that field
    // and let the model validate its boolean value and the whole row.
    if rev == 21 && owner.len() == 9 {
        return retag_owner(text, "21", owner.len(), "22");
    }
    if owner.len() != 8 || !matches!(rev, 20 | 21) {
        return None;
    }
    let tag = trimmed(text, &owner[0]);
    Some(format!(
        "{}22{},0{}",
        &text[..tag.start],
        &text[tag.end..owner_close],
        &text[owner_close..]
    ))
}

/// Every rule that reads a record by its shape alone (no kind needed), in the
/// order they apply; `None` when none does.
///
/// A code-3 record of one `{2,…}` header block is a common picture (the
/// older of its two layouts, see `metadata_source_for_text`): it is upgraded
/// whole, before the header rule would make it read as a Style's.
pub(super) fn upgrade_record_by_shape(text: &str, uuid: &str) -> Option<String> {
    if is_code3_picture_with_two_header(text) {
        let text = upgrade_header_blocks(text)?;
        return upgrade_common_picture(&text);
    }
    let grouped = upgrade_command_group(text);
    let text = grouped.as_deref().unwrap_or(text);
    let upgraded = upgrade_header_blocks(text).or(grouped.clone());
    let text_now = upgraded.as_deref().unwrap_or(text);
    let upgraded = upgrade_root_section_identities(text_now, uuid).or(upgraded);
    let text_now = upgraded.as_deref().unwrap_or(text);
    let upgraded = upgrade_legacy_history_owner(text_now).or(upgraded);
    let text_now = upgraded.as_deref().unwrap_or(text);
    let upgraded = upgrade_common_command(text_now).or(upgraded);
    let text_now = upgraded.as_deref().unwrap_or(text);
    let upgraded = upgrade_old_attribute_wrappers(text_now).or(upgraded);
    let text_now = upgraded.as_deref().unwrap_or(text);
    let upgraded = upgrade_inline_attribute_bodies(text_now).or(upgraded);
    let text_now = upgraded.as_deref().unwrap_or(text);
    let upgraded = upgrade_tabular_section_records(text_now).or(upgraded);
    let text_now = upgraded.as_deref().unwrap_or(text);
    let upgraded = upgrade_catalog_predefined_data_name(text_now).or(upgraded);
    let text_now = upgraded.as_deref().unwrap_or(text);
    // Kinds are told by record version, so these old versions are read by
    // shape: a document journal of the same members
    // with an older tag (one 8.3.27 corpus, 17 journals, revision-12
    // standard attributes read as they are).
    let upgraded = upgrade_document_journal(text_now).or(upgraded);
    let text_now = upgraded.as_deref().unwrap_or(text);
    let upgraded = upgrade_information_register_owner(text_now).or(upgraded);
    let text_now = upgraded.as_deref().unwrap_or(text);
    upgrade_form_record(text_now, uuid).or(upgraded)
}

/// Attribute collections whose old wrapper is a current one without the
/// trailing data-history slot: (collection, old tag, member count, new tag).
///
/// Evidence: one 8.3.27 corpus stores catalog attributes as `{3,<common>,
/// <indexing>,<use>,<fts>}`, document attributes as `{3,<common>,<indexing>,
/// <fts>}` and tabular-section attributes of both as `{6,<common>,<indexing>,
/// <fts>}` next to current `{5,…,<history>}` and `{8,…,<history>}` ones;
/// 8.3.27.2214 dumps the old ones with `<DataHistory>Use</DataHistory>` (`1`).
fn upgrade_old_attribute_wrappers(text: &str) -> Option<String> {
    let mut edits: Vec<(Range<usize>, &str)> = Vec::new();
    for upgrade in ATTRIBUTE_WRAPPER_UPGRADES {
        let collection = upgrade.collection_id;
        let marker = format!("{{{collection},");
        for open in unquoted_list_offsets(text, &marker) {
            let Some((items, _)) = members(text, open) else {
                continue;
            };
            for item in items.iter().skip(2) {
                let Some((wrapper_item, _)) =
                    list_open(text, item).and_then(|at| members(text, at))
                else {
                    continue;
                };
                let Some((wrapper, close)) = wrapper_item
                    .first()
                    .and_then(|first| list_open(text, first))
                    .and_then(|at| members(text, at))
                else {
                    continue;
                };
                let common = wrapper
                    .get(1)
                    .map(|range| member(text, range))
                    .unwrap_or("");
                if wrapper.first().is_some_and(|field| {
                    upgrade.accepts(member(text, field), wrapper.len(), common)
                }) {
                    edits.push((trimmed(text, &wrapper[0]), upgrade.target_revision));
                    if !upgrade.appended_members.is_empty() {
                        edits.push((close..close, upgrade.appended_members));
                    }
                }
            }
        }
    }
    if edits.is_empty() {
        return None;
    }
    edits.sort_by_key(|(range, _)| range.start);
    let mut out = String::with_capacity(text.len() + edits.len() * 2);
    let mut copied = 0;
    for (range, replacement) in edits {
        out.push_str(&text[copied..range.start]);
        out.push_str(replacement);
        copied = range.end;
    }
    out.push_str(&text[copied..]);
    Some(out)
}

/// An attribute collection member whose body is the older record --
/// `{<tag>,{10,<typed header>}}` or `{<tag>,{2,<md header>,<pattern>}}` --
/// becomes the current `{27,<typed header>,<defaults>}`.
///
/// Evidence: the attributes of 8.2 external objects re-serialized by 8.3.27
/// keep only the md header and the type pattern and carry the same 21 default
/// members, the collection keeping its inline members. The platform writes
/// the body in place, not as a separate entry.
///
/// The two older bodies differ in their default fill value. A `{2,…}` body
/// re-serializes with the empty string of a string attribute
/// (`<FillValue xsi:type="xs:string"/>`), while a `{10,{2,…}}` body
/// re-serializes with an undefined one (`<FillValue xsi:nil="true"/>` for
/// every type).
fn upgrade_inline_attribute_bodies(text: &str) -> Option<String> {
    let mut collections: Vec<&str> = INLINE_ATTRIBUTE_BODY_COLLECTIONS.to_vec();
    for upgrade in ATTRIBUTE_WRAPPER_UPGRADES {
        if !collections.contains(&upgrade.collection_id) {
            collections.push(upgrade.collection_id);
        }
    }
    let layout = INLINE_ATTRIBUTE_BODY_LAYOUT;
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    for collection in collections {
        let marker = format!("{{{collection},");
        for open in unquoted_list_offsets(text, &marker) {
            let Some((items, _)) = members(text, open) else {
                continue;
            };
            for item in items.iter().skip(layout.collection_item_start) {
                let Some((member_fields, _)) =
                    list_open(text, item).and_then(|at| members(text, at))
                else {
                    continue;
                };
                let Some((wrapper, _)) = member_fields
                    .first()
                    .and_then(|first| list_open(text, first))
                    .and_then(|at| members(text, at))
                else {
                    continue;
                };
                if wrapper.len() != layout.wrapper_members
                    || member(text, &wrapper[layout.wrapper_tag_slot])
                        != INLINE_ATTRIBUTE_WRAPPER_TAG
                {
                    continue;
                }
                let Some(body_open) = list_open(text, &wrapper[layout.wrapper_body_slot]) else {
                    continue;
                };
                let Some((body, close)) = members(text, body_open) else {
                    continue;
                };
                let body_fields: Vec<&str> = body.iter().map(|range| member(text, range)).collect();
                // Two older bodies: `{10,{2,<md header>,<pattern>}}` and
                // `{2,<md header>,<pattern>}`; both state only the header and
                // the type pattern.
                let (typed, tail) = match inline_attribute_body_shape(&body_fields) {
                    Some(InlineAttributeBodyShape::Typed) => (
                        body_fields[layout.typed_value_slot].to_owned(),
                        INLINE_ATTRIBUTE_UNDEFINED_FILL_TAIL,
                    ),
                    Some(InlineAttributeBodyShape::Raw) => (
                        format!(
                            "{{2,{},{}}}",
                            body_fields[layout.raw_header_slot],
                            body_fields[layout.raw_pattern_slot]
                        ),
                        INLINE_ATTRIBUTE_EMPTY_STRING_FILL_TAIL,
                    ),
                    None => continue,
                };
                edits.push((
                    body_open..close + 1,
                    format!("{{{},{typed},{tail}}}", INLINE_ATTRIBUTE_TARGET_REVISION),
                ));
            }
        }
    }
    if edits.is_empty() {
        return None;
    }
    edits.sort_by_key(|(range, _)| range.start);
    let mut out = String::with_capacity(text.len() + edits.len() * 64);
    let mut copied = 0;
    for (range, replacement) in edits {
        if range.start < copied {
            continue;
        }
        out.push_str(&text[copied..range.start]);
        out.push_str(&replacement);
        copied = range.end;
    }
    out.push_str(&text[copied..]);
    Some(out)
}

/// A tabular section record of the older layout
/// `{2,<ts type>,<ts value>,<row type>,<row value>,<header>}` becomes the
/// current `{11,…}` with the three appended members the platform writes when
/// it loads and saves such a record: the fill-checking code `0` (`DontCheck`),
/// no standard attributes (`{0}`) and an empty tool tip (`{0}`).
///
/// Evidence: six 8.2 external objects store every tabular section this way;
/// 8.3.27's own export of them writes `<FillChecking>DontCheck`, no
/// `<StandardAttributes>` and an empty `<ToolTip>` -- exactly the XML the
/// current writer produces from those defaults.
fn upgrade_tabular_section_records(text: &str) -> Option<String> {
    let layout = TABULAR_SECTION_RECORD_LAYOUT;
    let mut edits: Vec<(Range<usize>, &str)> = Vec::new();
    for open in unquoted_list_offsets(text, TABULAR_SECTION_RECORD_MARKER) {
        let Some((items, close)) = members(text, open) else {
            continue;
        };
        // Names and references are not uuids, so a header or an attribute
        // record of another shape never reaches the edit.
        if items.len() != layout.members
            || member(text, &items[layout.revision_slot]) != TABULAR_SECTION_LEGACY_REVISION
            || !items[layout.uuid_start..layout.uuid_end]
                .iter()
                .all(|item| is_uuid(member(text, item)))
        {
            continue;
        }
        let Some(header_open) = list_open(text, &items[layout.header_slot]) else {
            continue;
        };
        let Some((header, _)) = members(text, header_open) else {
            continue;
        };
        // `{0,{0,{0,0,<uuid>},<name>,<synonym>,<comment>}}`.
        if header
            .get(layout.header_tag_slot)
            .is_none_or(|field| member(text, field) != TABULAR_SECTION_HEADER_TAG)
        {
            continue;
        }
        let Some(body_open) = header
            .get(layout.header_body_slot)
            .and_then(|field| list_open(text, field))
        else {
            continue;
        };
        let Some((body, _)) = members(text, body_open) else {
            continue;
        };
        // The inner header is still the old `{0,{0,0,<uuid>},…}` when this
        // rule runs on its own, and the current `{3,{1,0,<uuid>},…}` after
        // `upgrade_header_blocks` has already rewritten it.
        if !body
            .get(layout.body_identity_slot)
            .is_some_and(|field| legacy_tabular_section_identity(member(text, field)))
        {
            continue;
        }
        edits.push((
            trimmed(text, &items[layout.revision_slot]),
            TABULAR_SECTION_TARGET_REVISION,
        ));
        edits.push((close..close, TABULAR_SECTION_APPENDED_MEMBERS));
    }
    if edits.is_empty() {
        return None;
    }
    edits.sort_by_key(|(range, _)| range.start);
    let mut out = String::with_capacity(text.len() + edits.len() * 16);
    let mut copied = 0;
    for (range, replacement) in edits {
        out.push_str(&text[copied..range.start]);
        out.push_str(replacement);
        copied = range.end;
    }
    out.push_str(&text[copied..]);
    Some(out)
}

/// A catalog standard-attribute list of eight `{1,8,{-10},…}` -> nine, the
/// `PredefinedDataName` (`{-13}`) entry inserted first as a copy of the
/// `Predefined` (`{-10}`) one.
///
/// Evidence: catalogs of versions 46/47 in one 8.3.27 corpus store eight
/// standard attributes; 8.3.27.2214 dumps nine, and in all 451 catalogs of
/// that dump the `PredefinedDataName` block equals the `Predefined` one.
fn upgrade_catalog_predefined_data_name(text: &str) -> Option<String> {
    for open in unquoted_list_offsets(text, "{1,8,") {
        let Some((list, _)) = members(text, open) else {
            continue;
        };
        // A catalog's eight codes; a task's list also opens with `{-10}`.
        let codes = [
            "{-10}", "{-8}", "{-7}", "{-6}", "{-5}", "{-4}", "{-3}", "{-2}",
        ];
        if list.len() != 26
            || codes
                .iter()
                .enumerate()
                .any(|(index, code)| member(text, &list[2 + index * 3]) != *code)
        {
            continue;
        }
        let triplet = text[list[2].start..list[4].end].trim_start();
        let triplet = triplet.replacen("{-10}", "{-13}", 1);
        let count = trimmed(text, &list[1]);
        let insert = trimmed(text, &list[2]).start;
        return Some(format!(
            "{}9{}{triplet},{}",
            &text[..count.start],
            &text[count.end..insert],
            &text[insert..]
        ));
    }
    None
}

/// Physical list starts only; record-shaped text in a quoted property is data.
fn unquoted_list_offsets(text: &str, marker: &str) -> Vec<usize> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut cursor = 0;
    let mut in_string = false;
    while cursor < bytes.len() {
        if bytes[cursor] == b'"' {
            if in_string && bytes.get(cursor + 1) == Some(&b'"') {
                cursor += 2;
                continue;
            }
            in_string = !in_string;
        } else if !in_string && bytes[cursor..].starts_with(marker.as_bytes()) {
            found.push(cursor);
        }
        cursor += 1;
    }
    found
}

/// A common command `{1,{2,{0,<ids>,{7,{3,…8 members},…12 members}},…}}` ->
/// `{1,{2,{1,<ids>,{8,{4,…,""},…}},…}}`: the outer flag `0` -> `1`, the
/// record `7` -> `8` and its first member `{3,…}` -> `{4,…,""}`.
///
/// Evidence: one 8.3.27 corpus stores 436 common commands this way next to
/// current ones; 8.3.27.2214 dumps both alike, the old ones with the
/// defaults the current ones state (`_onecdec` exact compare, agp).
fn upgrade_common_command(text: &str) -> Option<String> {
    let root_open = text.find('{')?;
    let (root, _) = members(text, root_open)?;
    if !LegacyMetadataRecordLayout::common_command_root(member(text, root.first()?), root.len()) {
        return None;
    }
    let (wrapper, _) = members(text, list_open(text, &root[1])?)?;
    if !LegacyMetadataRecordLayout::common_command_wrapper(
        member(text, wrapper.first()?),
        wrapper.len(),
    ) {
        return None;
    }
    let (command, _) = members(text, list_open(text, &wrapper[1])?)?;
    if !LegacyMetadataRecordLayout::common_command_envelope(
        member(text, command.first()?),
        command.len(),
    ) {
        return None;
    }
    let (ids, _) = members(text, list_open(text, &command[1])?)?;
    if !LegacyMetadataRecordLayout::common_command_identity(member(text, ids.first()?), ids.len()) {
        return None;
    }
    let (record, record_close) = members(text, list_open(text, &command[2])?)?;
    if !LegacyMetadataRecordLayout::common_command_record(
        member(text, record.first()?),
        record.len(),
    ) {
        return None;
    }
    let (first, first_close) = members(text, list_open(text, &record[1])?)?;
    // A later variant (166 commands of the same corpus) already stores the
    // flag `1` and `{4,…,""}`; only its record tag is old.
    let old_first = match (member(text, &first[0]), first.len()) {
        ("3", 8) => true,
        ("4", 9) => false,
        _ => return None,
    };
    let mut edits = vec![
        (trimmed(text, &command[0]), "1"),
        (
            trimmed(text, &record[0]),
            LegacyMetadataRecordLayout::COMMON_COMMAND_TARGET_REVISION,
        ),
    ];
    if old_first {
        edits.push((trimmed(text, &first[0]), "4"));
        edits.push((first_close..first_close, ",\"\""));
    }
    edits.push((
        record_close..record_close,
        LegacyMetadataRecordLayout::COMMON_COMMAND_DEFAULT_BEHAVIOR,
    ));
    let mut out = String::with_capacity(text.len() + 8);
    let mut copied = 0;
    for (range, replacement) in edits {
        out.push_str(&text[copied..range.start]);
        out.push_str(replacement);
        copied = range.end;
    }
    out.push_str(&text[copied..]);
    Some(out)
}

/// The two history processing flags were appended to these owner layouts.
/// Native 8.3.27 XML of R6 publishes false for both absent flags; the old
/// members occupy the same slots as the current readers, including DataHistory.
fn upgrade_legacy_history_owner(text: &str) -> Option<String> {
    let root_open = text.find('{')?;
    let (root, _) = members(text, root_open)?;
    if !LegacyMetadataRecordLayout::history_root(
        member(text, root.first()?),
        root.len(),
        member(text, root.get(2)?),
    ) {
        return None;
    }
    let owner_open = list_open(text, root.get(1)?)?;
    let (owner, owner_close) = members(text, owner_open)?;
    // Catalog versions 52 and 53 (58 members, one 8.3.27 corpus) also lack
    // the data-history slot before the flags; 8.3.27.2214 dumps `DontUse`.
    let upgrade = history_owner_upgrade(member(text, owner.first()?), owner.len())?;
    let target = upgrade.target_revision;
    let appended = upgrade.appended_members;
    let tag = trimmed(text, &owner[0]);
    Some(format!(
        "{}{target}{}{appended}{}",
        &text[..tag.start],
        &text[tag.end..owner_close],
        &text[owner_close..]
    ))
}

/// A form's metadata record `{12,<header>,…}` (5 members; an owned form under
/// `{0,…}`, a common form under `{4,…}`) -> `{13,…}`, members unchanged.
///
/// Evidence: re-serialized by 8.3.27, the 93 forms of two real
/// configurations stored as 12 came back as 13 with nothing else changed but
/// their header (upgraded on its own); the 2 common forms likewise.
fn upgrade_form_record(text: &str, uuid: &str) -> Option<String> {
    let root_open = text.find('{')?;
    let (root, _) = members(text, root_open)?;
    if root.len() != 3 || member(text, &root[0]) != "1" {
        return None;
    }
    let wrapper_open = list_open(text, &root[1])?;
    let (mut wrapper, _) = members(text, wrapper_open)?;
    // One form record of 1C:Документооборот sits a level deeper,
    // `{1,{0,{12,…}},{0}}`.
    if LegacyMetadataRecordLayout::form_has_nested_wrapper(
        member(text, wrapper.first()?),
        wrapper.len(),
    ) {
        let inner_open = list_open(text, &wrapper[1])?;
        wrapper = members(text, inner_open)?.0;
        if member(text, wrapper.first()?) != "0" {
            return None;
        }
    }
    if !matches!(member(text, wrapper.first()?), "0" | "4") {
        return None;
    }
    let form_open = list_open(text, wrapper.get(1)?)?;
    let (form, _) = members(text, form_open)?;
    // An external object's form of the older store: the ordinary
    // `{1,{0,{5|7,<header>,<help>}},0}` and the managed
    // `{1,{1,{0,{9,<header>,<help>,<type>},<presentation>}},0}`. The platform's
    // own export writes both as the current record with both application
    // purposes, keeping the wrapper's extended presentation: revisions 5 and
    // 7 as Ordinary (the type is implicit), revision 9 with the type the
    // record states. Evidence: every form of the private 8.1/8.2 external
    // objects; 8.3.27 dumps each with `<FormType>` Ordinary/Managed, the
    // stored help flag, the stored presentation and those purposes.
    let layout = LEGACY_EXTERNAL_FORM_LAYOUT;
    let legacy_form = form
        .first()
        .map(|revision| member(text, revision))
        .and_then(|revision| legacy_external_form_kind(form.len(), revision));
    if let Some(kind) = legacy_form
        && member(text, &form[layout.header_slot]).starts_with(layout.header_prefix)
        && legacy_external_form_header_matches_uuid(member(text, &form[layout.header_slot]), uuid)
        && member(text, &root[layout.root_condition_slot]) == layout.root_condition_value
    {
        let header = member(text, &form[layout.header_slot]);
        // Revision 7 states the help flag and implies Ordinary; revision 9
        // states both the help flag and the form type.
        let (help, form_type) = match kind {
            LegacyExternalFormKind::Ordinary => (
                member(text, &form[layout.help_slot]),
                layout.ordinary_form_type,
            ),
            LegacyExternalFormKind::Managed => (
                member(text, &form[layout.help_slot]),
                member(text, &form[layout.form_type_slot]),
            ),
        };
        if !legacy_external_form_flags_valid(help, form_type) {
            return None;
        }
        // The wrapper's extended presentation is the user's edit, not a
        // version artefact: keep it when the record carries one.
        let presentation = wrapper
            .get(layout.wrapper_presentation_slot)
            .map(|range| member(text, range))
            .filter(|presentation| presentation.starts_with('{'))
            .unwrap_or(layout.default_presentation);
        let purposes =
            format!("{{2,{{\"#\",{USE_PURPOSE_CLASS_ID},1}},{{\"#\",{USE_PURPOSE_CLASS_ID},2}}}}");
        let record = format!(
            "{{{},{header},{help},{form_type},{purposes}}}",
            layout.target_revision
        );
        return Some(format!("{{1,{{1,{{0,{record},{presentation}}}}},0}}"));
    }
    if form.len() != 5
        || member(text, &form[0]) != "12"
        || !member(text, &form[1]).starts_with("{3,")
        || list_open(text, &form[4]).is_none()
    {
        return None;
    }
    let tag = trimmed(text, &form[0]);
    Some(format!("{}13{}", &text[..tag.start], &text[tag.end..]))
}

fn is_code3_picture_with_two_header(text: &str) -> bool {
    (|| {
        let root_open = text.find('{')?;
        let (root, _) = members(text, root_open)?;
        let owner_open = list_open(text, root.get(1)?)?;
        let (owner, _) = members(text, owner_open)?;
        let header = member(text, owner.get(1)?);
        Some(
            root.len() == 3
                && member(text, &root[0]) == "1"
                && owner.len() == 2
                && member(text, &owner[0]) == "3"
                && header.starts_with("{2,"),
        )
    })()
    .unwrap_or(false)
}

/// Common picture `{3,<header>}` -> `{4,<header>,0,0}`: the two availability
/// flags the older record has no member for read as unset.
///
/// Evidence: every such picture of three real configurations prints
/// `AvailabilityForChoice`/`AvailabilityForAppearance` false in the platform's
/// dump (901 + 673 + 12); re-serialized by 8.3.27 the 12 came back as
/// `{4,<header>,0,0}`. Once the header is upgraded (`{3,{2,…}}` or
/// `{3,{1,{0,0,…}}}` stored) the record reads as a Style's by its code, so
/// the rule is keyed by the kind the configuration root states.
fn upgrade_common_picture(text: &str) -> Option<String> {
    let root_open = text.find('{')?;
    let (root, _) = members(text, root_open)?;
    if root.len() != 3 || member(text, &root[0]) != "1" || member(text, &root[2]) != "0" {
        return None;
    }
    let owner_open = list_open(text, &root[1])?;
    let (owner, owner_close) = members(text, owner_open)?;
    if owner.len() != 2 || member(text, &owner[0]) != "3" || list_open(text, &owner[1]).is_none() {
        return None;
    }
    let tag = trimmed(text, &owner[0]);
    let mut out = String::with_capacity(text.len() + 8);
    out.push_str(&text[..tag.start]);
    out.push('4');
    out.push_str(&text[tag.end..owner_close]);
    out.push_str(",0,0");
    out.push_str(&text[owner_close..]);
    Some(out)
}

/// Exchange plan `{35,…}` (49 members) -> `{36,…}`
/// (50), the oldest version the reader knows: member 49 is appended as `0`.
///
/// Evidence: in seven real configurations re-serialized by 8.3.27 every `{35,…}` plan (30)
/// became `{37,…}` with members 49, 50 = `0`, `1` and the others unchanged;
/// every `{36,…}` plan (21) kept member 49 = `0` and gained member 50 = `1`.
/// The nested records (attributes `{3,…}`, standard attribute bags
/// `{13,24,…}`) are the ones a `{36,…}` plan keeps in real
/// configurations, which the reader already reads. The platform loads the fixture
/// `upgrade/exchange_plan/v35.cf` to the XML of the original.
fn upgrade_exchange_plan(text: &str) -> Option<String> {
    let root_open = text.find('{')?;
    let (root, _) = members(text, root_open)?;
    if root.len() != 8 || member(text, &root[0]) != "1" || member(text, &root[2]) != "5" {
        return None;
    }
    let owner_open = list_open(text, &root[1])?;
    let (owner, owner_close) = members(text, owner_open)?;
    if member(text, &owner[0]) != "35" || owner.len() != 49 {
        return None;
    }
    let tag = trimmed(text, &owner[0]);
    let mut out = String::with_capacity(text.len() + 4);
    out.push_str(&text[..tag.start]);
    out.push_str("36");
    out.push_str(&text[tag.end..owner_close]);
    out.push_str(",0");
    out.push_str(&text[owner_close..]);
    Some(out)
}

const NIL_UUID: &str = "00000000-0000-0000-0000-000000000000";

/// Every metadata header block in the older spelling rewritten into the
/// current one, or `None` when the text holds none.
///
/// Older spellings, after `<Name>,<Synonym>,<Comment>`:
/// - `{1,{0,0,<uuid>},…,0,<k>,<k (uuid, state) pairs>}` and the same with
///   `{1,0,<uuid>}`;
/// - `{2,{1,0,<uuid>},…,0,<k>,<pairs>,<nil>}`;
/// - `{0,{0,0,<uuid>},…}` (nothing after the comment).
///
/// Current: `{3,{1,0,<uuid>},<Name>,<Synonym>,<Comment>,0,0,<nil>,0}` -- the
/// only spelling 8.3.27 writes (seven configurations it re-serialized hold
/// no other).
///
/// Evidence: real configurations as stored and re-serialized by 8.3.27
/// (their native XML loaded back and saved): the old shapes, 23 000 blocks
/// in three of them, all came back in the current spelling with name,
/// synonym and comment unchanged and no pairs (property states the XML does
/// not carry -- the platform dumps nothing of them).
pub(super) fn upgrade_header_blocks(text: &str) -> Option<String> {
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let mut from = 0;
    while let Some(found) = text[from..].find(",0,") {
        // An identity `{0,0,` or `{1,0,`: the digit before the found `,0,`.
        let at = from + found;
        from = at + 1;
        if at < 2 || !matches!(&text.as_bytes()[at - 2..at], b"{0" | b"{1") {
            continue;
        }
        let at = at - 2;
        if let Some(edit) = header_block_at(text, at)
            && edits
                .last()
                .is_none_or(|(last, _)| last.end <= edit.0.start)
        {
            from = edit.0.end;
            edits.push(edit);
        }
    }
    if edits.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(text.len() + edits.len() * 48);
    let mut done = 0;
    for (range, replacement) in edits {
        out.push_str(&text[done..range.start]);
        out.push_str(&replacement);
        done = range.end;
    }
    out.push_str(&text[done..]);
    Some(out)
}

/// The configuration root record `uuid` with its sections' object identities
/// `{0,0,<id>}` in the current spelling `{1,0,<id>}`, or `None`.
///
/// A root saved by an older platform (compatibility 8.3.9, container
/// version 216) spells them `{0,0,…}`; the platform's own dump of it names
/// the same ids as `<xr:ObjectId>` (and every root 8.3.27 writes spells them
/// `{1,0,…}`). Run after [`upgrade_header_blocks`], so the only `{0,0,<uuid>}`
/// left in a root are these identities.
pub(super) fn upgrade_root_section_identities(text: &str, uuid: &str) -> Option<String> {
    let body = text.trim_start_matches('\u{feff}').trim_start();
    let rest = body.strip_prefix("{2,")?.trim_start();
    let rest = rest.strip_prefix('{')?.trim_start();
    if !rest.starts_with(uuid) || !rest[uuid.len()..].trim_start().starts_with('}') {
        return None;
    }
    const OLD: &str = "{0,0,";
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    let mut from = 0;
    while let Some(found) = text[from..].find(OLD) {
        let at = from + found;
        from = at + OLD.len();
        let id_end = from + 36;
        if text.get(from..id_end).is_some_and(is_uuid) && text.as_bytes().get(id_end) == Some(&b'}')
        {
            out.push_str(&text[done..at]);
            out.push_str("{1,0,");
            done = from;
        }
    }
    if done == 0 {
        return None;
    }
    out.push_str(&text[done..]);
    Some(out)
}

/// The header block whose identity member `{0,0,<uuid>}` opens at `at`: its
/// range and its current spelling.
fn header_block_at(text: &str, at: usize) -> Option<(Range<usize>, String)> {
    let bytes = text.as_bytes();
    // Back over `<tag>,` and whitespace to the block's own opening brace.
    let mut index = at;
    let skip_ws = |mut index: usize| {
        while index > 0 && bytes[index - 1].is_ascii_whitespace() {
            index -= 1;
        }
        index
    };
    index = skip_ws(index);
    if index == 0 || bytes[index - 1] != b',' {
        return None;
    }
    index = skip_ws(index - 1);
    let tag_end = index;
    while index > 0 && bytes[index - 1].is_ascii_digit() {
        index -= 1;
    }
    let tag = &text[index..tag_end];
    index = skip_ws(index);
    if index == 0 || bytes[index - 1] != b'{' || !matches!(tag, "0" | "1" | "2") {
        return None;
    }
    let open = index - 1;
    let (fields, close) = members(text, open)?;
    let identity_open = list_open(text, fields.get(1)?)?;
    if identity_open != at {
        return None;
    }
    let (identity, _) = members(text, identity_open)?;
    let uuid = member(text, identity.get(2)?);
    if identity.len() != 3 || member(text, &identity[1]) != "0" || !is_uuid(uuid) {
        return None;
    }
    let old_identity = member(text, &identity[0]) == "0";
    if matches!(tag, "0" | "2") && old_identity == (tag == "2") {
        // `{0,{0,0,…}` and `{2,{1,0,…}` only.
        return None;
    }
    let name = member(text, fields.get(2)?);
    let synonym = member(text, fields.get(3)?);
    let comment = member(text, fields.get(4)?);
    if !is_quoted(name) || !synonym.starts_with('{') || !is_quoted(comment) {
        return None;
    }
    // `{2,…}` closes its pairs with the nil uuid.
    let trailing = usize::from(tag == "2");
    let well_formed = match (tag, fields.len()) {
        ("0", 5) => true,
        ("1" | "2", len) if len >= 7 + trailing && member(text, &fields[5]) == "0" => {
            let pairs = member(text, &fields[6]).parse::<usize>().ok()?;
            len == pairs.checked_mul(2)?.checked_add(7 + trailing)?
                && (trailing == 0 || member(text, &fields[len - 1]) == NIL_UUID)
                && (0..pairs).all(|pair| {
                    is_uuid(member(text, &fields[7 + 2 * pair]))
                        && member(text, &fields[8 + 2 * pair])
                            .bytes()
                            .all(|byte| byte.is_ascii_digit())
                })
        }
        _ => false,
    };
    well_formed.then(|| {
        (
            open..close + 1,
            format!("{{3,{{1,0,{uuid}}},{name},{synonym},{comment},0,0,{NIL_UUID},0}}"),
        )
    })
}

fn is_uuid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

fn is_quoted(value: &str) -> bool {
    value.len() >= 2 && value.starts_with('"') && value.ends_with('"')
}

/// The byte ranges of the members of the brace list opening at `open`
/// (separators excluded, surrounding whitespace kept) and the index of its
/// closing brace.
fn members(text: &str, open: usize) -> Option<(Vec<Range<usize>>, usize)> {
    let bytes = text.as_bytes();
    if bytes.get(open) != Some(&b'{') {
        return None;
    }
    let mut out = Vec::new();
    let (mut depth, mut start, mut quoted) = (0usize, open + 1, false);
    let mut index = open + 1;
    while index < bytes.len() {
        let byte = bytes[index];
        if quoted {
            if byte == b'"' {
                if bytes.get(index + 1) == Some(&b'"') {
                    index += 1;
                } else {
                    quoted = false;
                }
            }
        } else {
            match byte {
                b'"' => quoted = true,
                b'{' => depth += 1,
                b'}' if depth == 0 => {
                    out.push(start..index);
                    return Some((out, index));
                }
                b'}' => depth -= 1,
                b',' if depth == 0 => {
                    out.push(start..index);
                    start = index + 1;
                }
                _ => {}
            }
        }
        index += 1;
    }
    None
}

fn trimmed(text: &str, range: &Range<usize>) -> Range<usize> {
    let slice = &text[range.clone()];
    let start = range.start + (slice.len() - slice.trim_start().len());
    let end = range.end - (slice.len() - slice.trim_end().len());
    start..end.max(start)
}

fn member<'a>(text: &'a str, range: &Range<usize>) -> &'a str {
    &text[trimmed(text, range)]
}

/// The opening brace of a member that is itself a list.
fn list_open(text: &str, range: &Range<usize>) -> Option<usize> {
    let range = trimmed(text, range);
    (text.as_bytes().get(range.start) == Some(&b'{')).then_some(range.start)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_attribute_wrappers_inside_comments_stay_unchanged() {
        let body = "{cf4abea7-37b2-11d4-940f-008048da11f9,1,{{3,{27,c},0,0,1},0}}";
        let comment = format!(r#"{{1,"prefix ""quoted"" {body}"}}"#);
        assert!(upgrade_old_attribute_wrappers(&comment).is_none());
        let actual = format!("{{x,{comment},{body}}}");
        let upgraded = upgrade_old_attribute_wrappers(&actual).unwrap();
        assert!(upgraded.contains(&comment));
        assert_eq!(upgraded.matches("{{5,{27,c},0,0,1,1},0}").count(), 1);
    }

    #[test]
    fn legacy_catalog_standard_attributes_inside_comments_stay_unchanged() {
        let codes = ["-10", "-8", "-7", "-6", "-5", "-4", "-3", "-2"];
        let entries = codes
            .map(|code| format!("{{{code}}},s,{{b{code}}}"))
            .join(",");
        let body = format!("{{1,8,{entries}}}");
        let comment = format!(r#"{{1,"prefix ""quoted"" {body}"}}"#);
        assert!(upgrade_catalog_predefined_data_name(&comment).is_none());
        let actual = format!("{{x,{comment},{body}}}");
        let upgraded = upgrade_catalog_predefined_data_name(&actual).unwrap();
        assert!(upgraded.contains(&comment));
        assert_eq!(upgraded.matches("{1,9,{-13}").count(), 1);
    }

    #[test]
    fn upgrades_old_attribute_wrappers() {
        let old = "{x,{cf4abea7-37b2-11d4-940f-008048da11f9,1,{{3,{27,c},0,0,1},0}},{45e46cbc-3e24-4165-8b7b-cc98a6f80211,1,{{3,{27,d},2,1},0}}}";
        assert_eq!(
            upgrade_old_attribute_wrappers(old).unwrap(),
            "{x,{cf4abea7-37b2-11d4-940f-008048da11f9,1,{{5,{27,c},0,0,1,1},0}},{45e46cbc-3e24-4165-8b7b-cc98a6f80211,1,{{5,{27,d},2,1,1},0}}}"
        );
    }

    #[test]
    fn inserts_catalog_predefined_data_name() {
        let entry = |code: &str| format!("{{{code}}},s,{{b{code}}}");
        let rest = ["-8", "-7", "-6", "-5", "-4", "-3", "-2"]
            .map(entry)
            .join(",");
        let old = format!("{{1,{{1,8,{},{rest}}}}}", entry("-10"));
        let new = format!("{{1,{{1,9,{{-13}},s,{{b-10}},{},{rest}}}}}", entry("-10"));
        assert_eq!(upgrade_catalog_predefined_data_name(&old).unwrap(), new);
        let task = ["-10", "-9", "-8", "-7", "-5", "-4", "-3", "-2"]
            .map(entry)
            .join(",");
        assert_eq!(
            upgrade_catalog_predefined_data_name(&format!("{{1,{{1,8,{task}}}}}")),
            None
        );
    }

    #[test]
    fn upgrades_old_command_group() {
        let old = "{1,{3,{3,0,{0},\"\",-1,-1,1,0},4,3,{0},{0},{h}},0}";
        assert_eq!(
            upgrade_command_group(old).unwrap(),
            "{1,{3,{4,0,{0},\"\",-1,-1,1,0,\"\"},4,3,{0},{0},{h}},0}"
        );
    }

    #[test]
    fn upgrades_old_enums() {
        let tail = "a,b,c,d,{h},1,e,f,n,n,2,1,n,n,{0},{0},{0},{0}";
        assert_eq!(
            upgrade_metadata_record("Enum", &format!("{{1,{{19,{tail},{{0,{{0}}}}}},x}}")).unwrap(),
            format!("{{1,{{20,{tail},{{0,{{0}}}},0}},x}}")
        );
        assert_eq!(
            upgrade_metadata_record("Enum", &format!("{{1,{{18,{tail}}},x}}")).unwrap(),
            format!("{{1,{{20,{tail},{{0,{{0}}}},0}},x}}")
        );
    }

    #[test]
    fn upgrades_old_common_command() {
        let old7 = "{1,{2,{0,{2,a,b},{7,{3,0,{0},\"\",-1,-1,1,0},3,{0},1,{0,0,0},0,{1,c},{\"Pattern\"},{h},0,0}}},0}";
        let expected = "{1,{2,{1,{2,a,b},{9,{4,0,{0},\"\",-1,-1,1,0,\"\"},3,{0},1,{0,0,0},0,{1,c},{\"Pattern\"},{h},0,0,0}}},0}";
        assert_eq!(upgrade_common_command(old7).unwrap(), expected);
        let old8 = "{1,{2,{1,{2,a,b},{8,{4,0,{0},\"\",-1,-1,1,0,\"\"},3,{0},1,{0,0,0},0,{1,c},{\"Pattern\"},{h},0,0}}},0}";
        assert_eq!(upgrade_common_command(old8).unwrap(), expected);
    }

    #[test]
    fn upgrades_form_inside_two_member_legacy_wrapper() {
        let header = format!(
            "{{3,{{1,0,aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa}},\"Form\",{{0}},\"\",0,0,{NIL_UUID},0}}"
        );
        for extra in ["", ",{0}"] {
            let old = format!("{{1,{{1,{{0,{{12,{header},0,1,{{2,1,2}}}},{{0}}}}{extra}}},{{0}}}}");
            assert_eq!(
                upgrade_form_record(&old, "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa"),
                Some(old.replacen("{12,", "{13,", 1))
            );
        }
    }

    #[test]
    fn upgrades_an_ordinary_form_of_the_older_store() {
        let uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
        let header =
            format!("{{3,{{1,0,{uuid}}},\"Форма\",{{1,\"ru\",\"Форма\"}},\"\",0,0,{NIL_UUID},0}}");
        let old = format!("{{1,{{0,{{7,{header},0}}}},0}}");
        let upgraded = upgrade_form_record(&old, uuid).unwrap();
        let class = "1708fdaa-cbce-4289-b373-07a5a74bee91";
        let purposes = format!("{{2,{{\"#\",{class},1}},{{\"#\",{class},2}}}}");
        let expected = format!("{{1,{{1,{{0,{{13,{header},0,0,{purposes}}},{{0}}}}}},0}}");
        assert_eq!(upgraded, expected);

        // A managed form of the same era: `{9,<header>,<help>,<type>}`.
        let old9 = "{1,{1,{0,{9,HEADER,0,1},{0}}},0}".replace("HEADER", &header);
        let upgraded9 = upgrade_form_record(&old9, uuid).unwrap();
        let expected9 = format!("{{1,{{1,{{0,{{13,{header},0,1,{purposes}}},{{0}}}}}},0}}");
        assert_eq!(upgraded9, expected9);

        // Revision 7 states the help flag too; the type stays Ordinary.
        let old_help = format!("{{1,{{0,{{7,{header},1}}}},0}}");
        let upgraded_help = upgrade_form_record(&old_help, uuid).unwrap();
        let expected_help = format!("{{1,{{1,{{0,{{13,{header},1,0,{purposes}}},{{0}}}}}},0}}");
        assert_eq!(upgraded_help, expected_help);

        // Revision 5 has the same three members as 7.
        let old5 = format!("{{1,{{0,{{5,{header},0}}}},0}}");
        assert_eq!(
            upgrade_form_record(&old5, uuid).unwrap(),
            format!("{{1,{{1,{{0,{{13,{header},0,0,{purposes}}},{{0}}}}}},0}}")
        );

        // The stored header may spell the uuid in upper case.
        let upper_header = header.to_ascii_uppercase();
        let old_upper = format!("{{1,{{0,{{7,{upper_header},0}}}},0}}");
        assert_eq!(
            upgrade_form_record(&old_upper, uuid).unwrap(),
            format!("{{1,{{1,{{0,{{13,{upper_header},0,0,{purposes}}},{{0}}}}}},0}}")
        );

        // A wrapper's extended presentation is kept.
        let old_presentation =
            format!("{{1,{{1,{{0,{{9,{header},0,1}},{{1,\"ru\",\"Представление\"}}}}}},0}}");
        let upgraded_presentation = upgrade_form_record(&old_presentation, uuid).unwrap();
        let expected_presentation = format!(
            "{{1,{{1,{{0,{{13,{header},0,1,{purposes}}},{{1,\"ru\",\"Представление\"}}}}}},0}}"
        );
        assert_eq!(upgraded_presentation, expected_presentation);
        // A row whose header names another object is not this form.
        assert_eq!(
            upgrade_form_record(&old, "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb"),
            None
        );
    }

    #[test]
    fn upgrades_an_inline_attribute_body_of_the_older_store() {
        let uuid = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
        let header = format!(
            "{{3,{{1,0,{uuid}}},\"Реквизит\",{{1,\"ru\",\"Реквизит\"}},\"\",0,0,{NIL_UUID},0}}"
        );
        let old = "{1,{ec6bb5e5-b7a8-4d75-bec9-658107a699cf,1,\
{{0,{10,{2,HEADER,{\"Pattern\",{\"S\"}}}}},0}}}"
            .replace("HEADER", &header);
        let upgraded = upgrade_inline_attribute_bodies(&old).unwrap();
        assert!(upgraded.contains("{27,{2,"), "{upgraded}");
        assert!(!upgraded.contains("{10,"), "{upgraded}");
        assert!(upgraded.contains("{\"Pattern\",{\"S\"}}"), "{upgraded}");
        // The `{10,…}` body keeps an undefined fill value.
        assert!(upgraded.contains("{\"U\"},0,0,0}"), "{upgraded}");
        assert!(!upgraded.contains("{\"S\",\"\"}"), "{upgraded}");
        // The older direct body states the md header and the pattern itself.
        let old_direct = "{1,{ec6bb5e5-b7a8-4d75-bec9-658107a699cf,1,\
{{0,{2,HEADER,{\"Pattern\",{\"S\"}}}},0}}}"
            .replace("HEADER", &header);
        let upgraded_direct = upgrade_inline_attribute_bodies(&old_direct).unwrap();
        assert!(upgraded_direct.contains("{27,{2,"), "{upgraded_direct}");
        assert!(
            upgraded_direct.contains("{\"Pattern\",{\"S\"}}"),
            "{upgraded_direct}"
        );
        // The direct `{2,…}` body keeps the empty string fill value.
        assert!(
            upgraded_direct.contains("{\"S\",\"\"},0,0,0}"),
            "{upgraded_direct}"
        );
        // The same body outside an attribute collection is left as stored.
        assert_eq!(
            upgrade_inline_attribute_bodies(&old.replace("ec6bb5e5", "00000000")),
            None
        );
        // Tabular-section attributes of data processors and reports.
        for collection in [
            "5d24a9d1-098e-11d6-b9b8-0050bae0a95d",
            "c339c860-29e2-11d6-a3c7-0050bae0a776",
        ] {
            let text = old.replace("ec6bb5e5-b7a8-4d75-bec9-658107a699cf", collection);
            assert!(
                upgrade_inline_attribute_bodies(&text)
                    .unwrap()
                    .contains("{27,{2,"),
                "{collection}"
            );
        }
    }

    #[test]
    fn upgrades_a_tabular_section_record_of_the_older_store() {
        let old = "{2,dad07aa2-f290-4393-9112-f9f1d1aa1212,\
7fa09ff4-5608-46ea-8bc5-448db4eda417,c04bfb2a-f13d-4520-8725-6cba7294584c,\
4790fed3-de21-468b-b8fe-206a8adf3972,\
{0,{0,{0,0,455f93bc-8189-4538-9b60-8cbaa71a024f},\"УдаляемыеОбъекты\",\
{1,\"ru\",\"Удаляемые объекты\"},\"\"}}}";
        let wrapped = format!("{{{{0,{old}}},1,{{5d24a9d1-098e-11d6-b9b8-0050bae0a95d,0}}}}");
        let upgraded = upgrade_tabular_section_records(&wrapped).unwrap();
        let expected_record = old.replacen("{2,", "{11,", 1);
        let expected_record = format!(
            "{},0,{{0}},{{0}}{}",
            &expected_record[..expected_record.len() - 1],
            "}"
        );
        assert_eq!(
            upgraded,
            format!("{{{{0,{expected_record}}},1,{{5d24a9d1-098e-11d6-b9b8-0050bae0a95d,0}}}}")
        );
        // `upgrade_header_blocks` runs first and may already have rewritten
        // the record's inner header into the current `{3,{1,0,…},…}`.
        let header_upgraded = old.replacen(
            "{0,{0,{0,0,455f93bc-8189-4538-9b60-8cbaa71a024f},\"УдаляемыеОбъекты\",\
{1,\"ru\",\"Удаляемые объекты\"},\"\"}}",
            "{0,{3,{1,0,455f93bc-8189-4538-9b60-8cbaa71a024f},\"УдаляемыеОбъекты\",\
{1,\"ru\",\"Удаляемые объекты\"},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}",
            1,
        );
        assert!(header_upgraded.contains("{3,"));
        assert!(
            upgrade_tabular_section_records(&header_upgraded)
                .unwrap()
                .contains("{11,")
        );
        // A record already in the current layout and an attribute body of the
        // same outer tag are not tabular sections.
        assert_eq!(
            upgrade_tabular_section_records(&wrapped.replace("{2,", "{11,")),
            None
        );
        assert_eq!(
            upgrade_tabular_section_records(
                "{2,{3,{1,0,455f93bc-8189-4538-9b60-8cbaa71a024f},\"X\",{0},\"\",0,0,\
00000000-0000-0000-0000-000000000000,0},{\"Pattern\",{\"S\"}}}"
            ),
            None
        );
    }

    fn plan(tag: &str, count: usize) -> String {
        let owner = std::iter::once(tag.to_string())
            .chain((1..count).map(|index| format!("{{\"a,}}\",{index}}}")))
            .collect::<Vec<_>>()
            .join(",\r\n");
        format!("{{1,\r\n{{{owner}}},5,{{a}},{{b}},{{c}},{{d}},{{e}}}}")
    }

    #[test]
    fn a_35_exchange_plan_gains_member_49() {
        let upgraded = upgrade_metadata_record("ExchangePlan", &plan("35", 49)).unwrap();
        let mut expected = plan("36", 49);
        let close = expected.find("},5,").unwrap();
        expected.insert_str(close, ",0");
        assert_eq!(upgraded, expected);
    }

    const U: &str = "0133535f-082a-4e61-a891-4b939fd004a0";
    const P: &str = "32e087ab-1491-49b6-aba7-43571b41ac2b";

    #[test]
    fn an_older_header_block_reads_in_the_current_spelling() {
        let old = format!(
            "{{1,\r\n{{1,\r\n{{2,\r\n{{1,\r\n{{0,0,{U}}},\"Имя\",\r\n{{1,\"ru\",\"Имя, \"\"да\"\"\"}},\"\",0,0}},\r\n{{\"Pattern\"}}}}}},0}}"
        );
        let new = format!(
            "{{1,\r\n{{1,\r\n{{2,\r\n{{3,{{1,0,{U}}},\"Имя\",{{1,\"ru\",\"Имя, \"\"да\"\"\"}},\"\",0,0,{NIL_UUID},0}},\r\n{{\"Pattern\"}}}}}},0}}"
        );
        assert_eq!(upgrade_header_blocks(&old).unwrap(), new);
        // Property states are not carried: the platform prints nothing of them.
        let with_states = format!("{{12,{{1,{{0,0,{U}}},\"М\",{{0}},\"к\",0,1,{P},3}},1,0}}");
        assert_eq!(
            upgrade_header_blocks(&with_states).unwrap(),
            format!("{{12,{{3,{{1,0,{U}}},\"М\",{{0}},\"к\",0,0,{NIL_UUID},0}},1,0}}")
        );
        let two = format!("{{2,{{1,0,{U}}},\"Ф\",{{0}},\"\",0,1,{P},3,{NIL_UUID}}}");
        assert_eq!(
            upgrade_header_blocks(&two).unwrap(),
            format!("{{3,{{1,0,{U}}},\"Ф\",{{0}},\"\",0,0,{NIL_UUID},0}}")
        );
        let one_new = format!("{{1,{{1,0,{U}}},\"Ф\",{{0}},\"\",0,0}}");
        assert_eq!(
            upgrade_header_blocks(&one_new).unwrap(),
            format!("{{3,{{1,0,{U}}},\"Ф\",{{0}},\"\",0,0,{NIL_UUID},0}}")
        );
        let short = format!("{{0,{{0,0,{U}}},\"У\",{{1,\"ru\",\"У\"}},\"\"}}");
        assert_eq!(
            upgrade_header_blocks(&short).unwrap(),
            format!("{{3,{{1,0,{U}}},\"У\",{{1,\"ru\",\"У\"}},\"\",0,0,{NIL_UUID},0}}")
        );
    }

    #[test]
    fn a_current_or_unrecognized_header_is_left_as_stored() {
        let current = format!("{{3,{{1,0,{U}}},\"И\",{{0}},\"\",0,0,{NIL_UUID},0}}");
        assert_eq!(upgrade_header_blocks(&current), None);
        // Pair count disagreeing with the members, a state that is no number,
        // an identity that is no header's.
        for text in [
            format!("{{1,{{0,0,{U}}},\"И\",{{0}},\"\",0,2,{P},3}}"),
            format!("{{1,{{0,0,{U}}},\"И\",{{0}},\"\",0,1,{P},x}}"),
            format!("{{1,{{0,0,{U}}},И,{{0}},\"\",0,0}}"),
            format!("{{5,{{0,0,{U}}},\"И\",{{0}},\"\",0,0}}"),
            // `{2,…}` without its closing nil, with the old identity.
            format!("{{2,{{1,0,{U}}},\"И\",{{0}},\"\",0,0}}"),
            format!("{{2,{{0,0,{U}}},\"И\",{{0}},\"\",0,0,{NIL_UUID}}}"),
            format!("{{0,{{1,0,{U}}},\"И\",{{0}},\"\"}}"),
            "{0,0,0}".to_string(),
            // A multi-byte character right before `,0,` (a panic once).
            "{€,0,0}".to_string(),
        ] {
            assert_eq!(upgrade_header_blocks(&text), None, "{text}");
        }
    }

    #[test]
    fn a_3_common_picture_gains_its_two_flags() {
        let old = format!(
            "{{1,\r\n{{3,\r\n{{3,{{1,0,{U}}},\"К\",{{0}},\"\",0,0,{NIL_UUID},0}}\r\n}},0}}"
        );
        let new = format!(
            "{{1,\r\n{{4,\r\n{{3,{{1,0,{U}}},\"К\",{{0}},\"\",0,0,{NIL_UUID},0}}\r\n,0,0}},0}}"
        );
        assert_eq!(upgrade_metadata_record("CommonPicture", &old).unwrap(), new);
        // A current picture, and a style of the same shape, are left alone.
        let current =
            format!("{{1,{{4,{{3,{{1,0,{U}}},\"К\",{{0}},\"\",0,0,{NIL_UUID},0}},1,0}},0}}");
        assert_eq!(upgrade_metadata_record("CommonPicture", &current), None);
        assert_eq!(upgrade_metadata_record("Style", &old), None);
    }

    #[test]
    fn a_12_form_record_reads_as_13() {
        let old = format!(
            "{{1,\r\n{{0,\r\n{{12,\r\n{{1,\r\n{{0,0,{U}}},\"Ф\",\r\n{{0}},\"\",0,1,{P},3}},0,1,\r\n{{2,a,b}}\r\n}}\r\n}},0}}"
        );
        let new = format!(
            "{{1,\r\n{{0,\r\n{{13,\r\n{{3,{{1,0,{U}}},\"Ф\",{{0}},\"\",0,0,{NIL_UUID},0}},0,1,\r\n{{2,a,b}}\r\n}}\r\n}},0}}"
        );
        assert_eq!(upgrade_record_by_shape(&old, U).unwrap(), new);
        let common = old.replace("{1,\r\n{0,\r\n{12,", "{1,\r\n{4,\r\n{12,");
        assert!(
            upgrade_record_by_shape(&common, U)
                .unwrap()
                .starts_with("{1,\r\n{4,\r\n{13,")
        );
        // Another wrapper, or a count that is no form's, keeps its tag.
        let other = old.replace("{1,\r\n{0,\r\n{12,", "{1,\r\n{7,\r\n{12,");
        assert!(upgrade_record_by_shape(&other, U).unwrap().contains("{12,"));
    }

    /// Evidence: 1C:Документооборот stores one form record one level deeper,
    /// `{1,{1,{0,{12,…}},{0}},0}`; re-serialized by 8.3.27 it comes back as
    /// `{1,{1,{0,{13,…}},{0}},0}`, like its five siblings stored as 13.
    #[test]
    fn a_nested_12_form_record_reads_as_13() {
        let old = format!(
            "{{1,\r\n{{1,\r\n{{0,\r\n{{12,\r\n{{1,\r\n{{0,0,{U}}},\"Ф\",\r\n{{0}},\"\",0,1,{P},3}},0,1,\r\n{{2,a,b}}\r\n}}\r\n}},\r\n{{0}}\r\n}},0}}"
        );
        let upgraded = upgrade_record_by_shape(&old, U).unwrap();
        assert!(
            upgraded.starts_with("{1,\r\n{1,\r\n{0,\r\n{13,"),
            "{upgraded}"
        );
    }

    #[test]
    fn a_20_subsystem_reads_as_21() {
        let old = "{1,\r\n{20,{h},1,\r\n{0,0},1,{p},{e},{c}},\r\n{a},0}";
        assert_eq!(
            upgrade_metadata_record("Subsystem", old).unwrap(),
            "{1,\r\n{21,{h},1,\r\n{0,0},1,{p},{e},{c}},\r\n{a},0}"
        );
        assert_eq!(
            upgrade_metadata_record("Subsystem", &old.replace("{20,", "{21,")),
            None
        );
        assert_eq!(
            upgrade_metadata_record("Subsystem", &old.replace(",{c}}", "}")),
            None
        );
    }

    #[test]
    fn other_versions_and_kinds_are_left_as_stored() {
        assert_eq!(
            upgrade_metadata_record("ExchangePlan", &plan("36", 50)),
            None
        );
        assert_eq!(
            upgrade_metadata_record("ExchangePlan", &plan("37", 51)),
            None
        );
        assert_eq!(
            upgrade_metadata_record("ExchangePlan", &plan("35", 48)),
            None
        );
        assert_eq!(
            upgrade_metadata_record("ChartOfCalculationTypes", &plan("35", 49)),
            None
        );
    }
}
