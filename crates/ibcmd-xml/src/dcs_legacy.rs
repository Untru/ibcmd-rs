//! Upgrades of the direct-XML data-composition schema bodies stored by older
//! platforms into the current document shape.
//!
//! An 8.2-era template stores one `<DataCompositionSchema>` whose default
//! settings are a `<defaultSettings>` root child. 8.3.27 writes the same
//! settings as a named `<settingsVariant>` with a `<dcsset:settings>` child,
//! and spells the XML Schema prefix `xs` (the stored body uses `xsd`). The
//! root also loses the unused `v8ui` declaration of the settings node and
//! gains the current namespace set. This module performs that measured
//! rewrite; bodies without `<defaultSettings>` and non-UTF-8 bodies are
//! returned untouched.

use crate::dcs_schema::DcsInnerSchemaError;

const UTF8_BOM: &[u8] = b"\xef\xbb\xbf";

/// The root every current schema uses (native 8.3.27.2214).
const ROOT_OPEN: &str = "<DataCompositionSchema xmlns=\"http://v8.1c.ru/8.1/data-composition-system/schema\" xmlns:dcscom=\"http://v8.1c.ru/8.1/data-composition-system/common\" xmlns:dcscor=\"http://v8.1c.ru/8.1/data-composition-system/core\" xmlns:dcsset=\"http://v8.1c.ru/8.1/data-composition-system/settings\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">";

const CORE_NS: &str = "http://v8.1c.ru/8.1/data-composition-system/core";
const SETTINGS_NS: &str = "http://v8.1c.ru/8.1/data-composition-system/settings";
const DATA_CORE_NS: &str = "http://v8.1c.ru/8.1/data/core";
const UI_NS: &str = "http://v8.1c.ru/8.1/data/ui";
const XSD_NS: &str = "http://www.w3.org/2001/XMLSchema";
const XSI_NS: &str = "http://www.w3.org/2001/XMLSchema-instance";

type NamespaceScope = std::collections::BTreeMap<String, String>;

#[derive(Default)]
struct PrefixPlan {
    settings_prefix: String,
    xsi_prefix: String,
    xmlschema_prefix: String,
    rewrite_xsd: bool,
}

/// A legacy direct schema after the settings-variant rewrite. `wrapped` says
/// whether the generated wrapper was added (false when the bytes were kept).
pub struct UpgradedDirectSchema {
    pub bytes: Vec<u8>,
    pub wrapped: bool,
}

/// Rewrites an older direct schema body into the current settings-variant
/// shape. `variant_name` is the script-variant name of the default variant
/// (`Основной` / `Main`). Non-UTF-8 bodies are returned unchanged, as the
/// exporter writes them as-is.
pub fn upgrade_legacy_direct_schema(
    source: &[u8],
    variant_name: &str,
) -> Result<Vec<u8>, DcsInnerSchemaError> {
    Ok(upgrade_legacy_direct_schema_with_status(source, variant_name)?.bytes)
}

/// [`upgrade_legacy_direct_schema`] that also reports whether the wrapper was
/// added, so the follow-up parameter-name pass can account for its bounded
/// wrapper events and depth level without changing its source limits.
pub fn upgrade_legacy_direct_schema_with_status(
    source: &[u8],
    variant_name: &str,
) -> Result<UpgradedDirectSchema, DcsInnerSchemaError> {
    let unchanged = || UpgradedDirectSchema {
        bytes: source.to_vec(),
        wrapped: false,
    };
    let body = source.strip_prefix(UTF8_BOM).unwrap_or(source);
    let Ok(text) = std::str::from_utf8(body) else {
        return Ok(unchanged());
    };
    let Some(root) = find_legacy_root_settings(text) else {
        return Ok(unchanged());
    };
    let source_root_tag = &text[root.root_start..=root.root_gt];
    let Some(source_root_attrs) = tag_attributes(source_root_tag) else {
        return Ok(unchanged());
    };
    let Some(source_default_attrs) = tag_attributes(&text[root.settings_start..=root.settings_gt])
    else {
        return Ok(unchanged());
    };
    let declarations = collect_namespace_declarations(text);
    let plan = plan_prefixes(&source_root_attrs, &declarations);
    let line_start = text[..root.settings_start]
        .rfind('\n')
        .map_or(0, |end| end + 1);
    let (prefix_end, indent) = if line_start > root.root_gt
        && text[line_start..root.settings_start]
            .chars()
            .all(|ch| ch == ' ' || ch == '\t')
    {
        (line_start, &text[line_start..root.settings_start])
    } else {
        (root.settings_start, "")
    };
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut content_start = root.settings_gt + 1;
    if text[content_start..].starts_with("\r\n") {
        content_start += 2;
    } else if text[content_start..].starts_with('\n') {
        content_start += 1;
    }
    let inner = text[content_start..root.settings_close].trim_end_matches([' ', '\t']);
    let mut item_scope = standard_scope();
    extend_scope(&mut item_scope, &source_root_attrs);
    extend_scope(&mut item_scope, &source_default_attrs);
    extend_scope(
        &mut item_scope,
        &[
            (
                format!("xmlns:{}", plan.settings_prefix),
                SETTINGS_NS.to_owned(),
            ),
            (format!("xmlns:{}", plan.xsi_prefix), XSI_NS.to_owned()),
            (
                format!("xmlns:{}", plan.xmlschema_prefix),
                XSD_NS.to_owned(),
            ),
        ],
    );
    let inner = upgrade_default_settings_items(inner, &item_scope, &plan);
    let indented = indent_settings_body(&inner);
    let Some(root_open) =
        root_open_with_source_namespaces(&source_root_attrs, &plan, &declarations)
    else {
        return Ok(unchanged());
    };
    let mut inherited_root_scope = NamespaceScope::new();
    if let Some(root_attrs) = tag_attributes(&root_open) {
        extend_scope(&mut inherited_root_scope, &root_attrs);
    }
    let Some(attributes) =
        default_settings_attributes(&source_default_attrs, &inherited_root_scope)
    else {
        return Ok(unchanged());
    };

    let mut out = String::with_capacity(text.len() + 512);
    out.push_str(&text[..root.root_start]);
    out.push_str(&root_open);
    out.push_str(&text[root.root_gt + 1..prefix_end]);
    out.push_str(indent);
    out.push_str("<settingsVariant>");
    out.push_str(newline);
    out.push_str(indent);
    out.push('\t');
    out.push_str(&format!("<{}:name>", plan.settings_prefix));
    out.push_str(variant_name);
    out.push_str(&format!("</{}:name>", plan.settings_prefix));
    out.push_str(newline);
    out.push_str(indent);
    out.push('\t');
    out.push_str(&format!(
        "<{}:presentation {}:type=\"{}:string\">",
        plan.settings_prefix, plan.xsi_prefix, plan.xmlschema_prefix
    ));
    out.push_str(variant_name);
    out.push_str(&format!("</{}:presentation>", plan.settings_prefix));
    out.push_str(newline);
    out.push_str(indent);
    out.push('\t');
    out.push_str(&format!("<{}:settings", plan.settings_prefix));
    out.push_str(&attributes);
    out.push('>');
    out.push_str(newline);
    out.push_str(&indented);
    out.push_str(indent);
    out.push('\t');
    out.push_str(&format!("</{}:settings>", plan.settings_prefix));
    out.push_str(newline);
    out.push_str(indent);
    out.push_str("</settingsVariant>");
    out.push_str(&text[root.settings_close_end..]);

    let out = if plan.rewrite_xsd {
        let mut rewrite_scope = standard_scope();
        extend_scope(&mut rewrite_scope, &source_root_attrs);
        rewrite_xsd_prefix(&out, &rewrite_scope, &plan.xmlschema_prefix)
    } else {
        out
    };
    let mut bytes = Vec::with_capacity(source.len());
    if source.starts_with(UTF8_BOM) {
        bytes.extend_from_slice(UTF8_BOM);
    }
    bytes.extend_from_slice(out.as_bytes());
    Ok(UpgradedDirectSchema {
        bytes,
        wrapped: true,
    })
}

struct LegacyRootSettings {
    root_start: usize,
    root_gt: usize,
    settings_start: usize,
    settings_gt: usize,
    settings_close: usize,
    settings_close_end: usize,
}

fn find_legacy_root_settings(text: &str) -> Option<LegacyRootSettings> {
    let mut index = 0usize;
    let (root_start, root_end) = loop {
        let relative = text[index..].find('<')?;
        let at = index + relative;
        if text[at..].starts_with("<?") {
            index = text[at + 2..]
                .find("?>")
                .map_or(text.len(), |len| at + 2 + len + 2);
            continue;
        }
        if text[at..].starts_with("<!--") {
            index = text[at + 4..]
                .find("-->")
                .map_or(text.len(), |len| at + 4 + len + 3);
            continue;
        }
        if text[at..].starts_with("<![CDATA[") {
            index = text[at + 9..]
                .find("]]>")
                .map_or(text.len(), |len| at + 9 + len + 3);
            continue;
        }
        if text[at..].starts_with("<!") {
            index = tag_end(text, at)?;
            continue;
        }
        let end = tag_end(text, at)?;
        let trimmed = text[at + 1..end - 1].trim();
        if trimmed.starts_with('/') || trimmed.ends_with('/') {
            return None;
        }
        let name = trimmed
            .split(|ch: char| ch.is_whitespace())
            .next()
            .unwrap_or("");
        if name != "DataCompositionSchema" {
            return None;
        }
        break (at, end - 1);
    };
    let mut depth = 1usize;
    let mut cursor = root_end + 1;
    while cursor < text.len() {
        let relative = text[cursor..].find('<')?;
        let at = cursor + relative;
        if text[at..].starts_with("<!--") {
            cursor = text[at + 4..]
                .find("-->")
                .map_or(text.len(), |len| at + 4 + len + 3);
            continue;
        }
        if text[at..].starts_with("<![CDATA[") {
            cursor = text[at + 9..]
                .find("]]>")
                .map_or(text.len(), |len| at + 9 + len + 3);
            continue;
        }
        if text[at..].starts_with("<?") {
            cursor = text[at + 2..]
                .find("?>")
                .map_or(text.len(), |len| at + 2 + len + 2);
            continue;
        }
        if text[at..].starts_with("<!") {
            cursor = tag_end(text, at)?;
            continue;
        }
        let end = tag_end(text, at)?;
        let trimmed = text[at + 1..end - 1].trim();
        if let Some(closing) = trimmed.strip_prefix('/') {
            let name = closing
                .trim()
                .split(|ch: char| ch.is_whitespace())
                .next()
                .unwrap_or("");
            if name == "DataCompositionSchema" && depth == 1 {
                return None;
            }
            depth = depth.saturating_sub(1);
            cursor = end;
            continue;
        }
        let self_closing = trimmed.ends_with('/');
        let name = trimmed
            .trim_end_matches('/')
            .trim_end()
            .split(|ch: char| ch.is_whitespace())
            .next()
            .unwrap_or("");
        if depth == 1 && name == "defaultSettings" {
            if self_closing {
                return None;
            }
            let settings_close = matching_element_close(text, end, "defaultSettings")?;
            let settings_close_end = tag_end(text, settings_close)?;
            return Some(LegacyRootSettings {
                root_start,
                root_gt: root_end,
                settings_start: at,
                settings_gt: end - 1,
                settings_close,
                settings_close_end,
            });
        }
        if !self_closing {
            depth += 1;
        }
        cursor = end;
    }
    None
}

fn matching_element_close(text: &str, from: usize, element: &str) -> Option<usize> {
    let mut depth = 1usize;
    let mut cursor = from;
    while cursor < text.len() {
        let relative = text[cursor..].find('<')?;
        let at = cursor + relative;
        if text[at..].starts_with("<!--") {
            cursor = text[at + 4..]
                .find("-->")
                .map_or(text.len(), |len| at + 4 + len + 3);
            continue;
        }
        if text[at..].starts_with("<![CDATA[") {
            cursor = text[at + 9..]
                .find("]]>")
                .map_or(text.len(), |len| at + 9 + len + 3);
            continue;
        }
        if text[at..].starts_with("<?") {
            cursor = text[at + 2..]
                .find("?>")
                .map_or(text.len(), |len| at + 2 + len + 2);
            continue;
        }
        if text[at..].starts_with("<!") {
            cursor = tag_end(text, at)?;
            continue;
        }
        let end = tag_end(text, at)?;
        let trimmed = text[at + 1..end - 1].trim();
        if let Some(closing) = trimmed.strip_prefix('/') {
            let name = closing
                .trim()
                .split(|ch: char| ch.is_whitespace())
                .next()
                .unwrap_or("");
            if name == element {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(at);
                }
            }
        } else if !trimmed.ends_with('/') {
            let name = trimmed
                .trim_end_matches('/')
                .trim_end()
                .split(|ch: char| ch.is_whitespace())
                .next()
                .unwrap_or("");
            if name == element {
                depth += 1;
            }
        }
        cursor = end;
    }
    None
}

fn standard_scope() -> NamespaceScope {
    let mut scope = NamespaceScope::new();
    let bindings = [
        ("", "http://v8.1c.ru/8.1/data-composition-system/schema"),
        (
            "dcscom",
            "http://v8.1c.ru/8.1/data-composition-system/common",
        ),
        ("dcscor", CORE_NS),
        ("dcsset", SETTINGS_NS),
        ("v8", DATA_CORE_NS),
        ("v8ui", UI_NS),
        ("xs", XSD_NS),
        ("xsd", XSD_NS),
        ("xsi", XSI_NS),
    ];
    for (prefix, uri) in bindings {
        scope.insert(prefix.to_owned(), uri.to_owned());
    }
    scope
}

fn extend_scope(scope: &mut NamespaceScope, attrs: &[(String, String)]) {
    for (key, value) in attrs {
        if key == "xmlns" {
            scope.insert(String::new(), value.trim().to_owned());
        } else if let Some(prefix) = key.strip_prefix("xmlns:") {
            scope.insert(prefix.to_owned(), value.trim().to_owned());
        }
    }
}

fn split_qname(name: &str) -> (&str, &str) {
    match name.rfind(':') {
        Some(index) => (&name[..index], &name[index + 1..]),
        None => ("", name),
    }
}

fn resolve_prefix<'a>(scope: &'a NamespaceScope, prefix: &str) -> Option<&'a str> {
    scope.get(prefix).map(String::as_str)
}

fn resolve_element_ns<'a>(scope: &'a NamespaceScope, name: &str) -> Option<&'a str> {
    let (prefix, _) = split_qname(name);
    resolve_prefix(scope, prefix)
}

fn resolve_attribute_ns<'a>(scope: &'a NamespaceScope, name: &str) -> Option<&'a str> {
    let (prefix, _) = split_qname(name);
    if prefix.is_empty() {
        None
    } else {
        resolve_prefix(scope, prefix)
    }
}

fn collect_namespace_declarations(text: &str) -> Vec<(String, String)> {
    let mut declarations = Vec::new();
    let mut cursor = 0usize;
    while let Some((at, end)) = next_markup_token(text, cursor) {
        cursor = end;
        let token = &text[at..end];
        if element_tag(token).is_none() {
            continue;
        }
        let Some(attrs) = tag_attributes(token) else {
            continue;
        };
        for (key, value) in attrs {
            if let Some(prefix) = key.strip_prefix("xmlns:") {
                declarations.push((prefix.to_owned(), value));
            }
        }
    }
    declarations
}

fn allocate_fresh(base: &str, used: &mut std::collections::BTreeSet<String>) -> String {
    let mut index = 1usize;
    loop {
        let candidate = format!("{base}{index}");
        if !used.contains(&candidate) {
            used.insert(candidate.clone());
            return candidate;
        }
        index += 1;
    }
}

fn choose_prefix(
    canonical: &str,
    uri: &str,
    declarations: &[(String, String)],
    used: &mut std::collections::BTreeSet<String>,
) -> String {
    let conflict = declarations
        .iter()
        .any(|(prefix, value)| prefix == canonical && value.trim() != uri);
    if conflict {
        allocate_fresh(canonical, used)
    } else {
        canonical.to_owned()
    }
}

fn plan_prefixes(
    source_root_attrs: &[(String, String)],
    declarations: &[(String, String)],
) -> PrefixPlan {
    let mut used: std::collections::BTreeSet<String> = declarations
        .iter()
        .map(|(prefix, _)| prefix.clone())
        .collect();
    if let Some(canonical) = tag_attributes(ROOT_OPEN) {
        for (key, _) in canonical {
            if let Some(prefix) = key.strip_prefix("xmlns:") {
                used.insert(prefix.to_owned());
            }
        }
    }
    let settings_prefix = choose_prefix("dcsset", SETTINGS_NS, declarations, &mut used);
    let xsi_prefix = choose_prefix("xsi", XSI_NS, declarations, &mut used);
    let xmlschema_prefix = choose_prefix("xs", XSD_NS, declarations, &mut used);
    let xs_conflict = declarations
        .iter()
        .any(|(prefix, value)| prefix == "xs" && value.trim() != XSD_NS);
    let root_xsd_conflict = source_root_attrs
        .iter()
        .any(|(key, value)| key == "xmlns:xsd" && value.trim() != XSD_NS);
    PrefixPlan {
        settings_prefix,
        xsi_prefix,
        xmlschema_prefix,
        rewrite_xsd: !xs_conflict && !root_xsd_conflict,
    }
}

fn escape_attribute_value(value: &str) -> String {
    value.replace('"', "&quot;")
}

fn root_open_with_source_namespaces(
    source_root_attrs: &[(String, String)],
    plan: &PrefixPlan,
    declarations: &[(String, String)],
) -> Option<String> {
    let canonical = tag_attributes(ROOT_OPEN)?;
    let mut used: std::collections::BTreeSet<String> = declarations
        .iter()
        .map(|(prefix, _)| prefix.clone())
        .collect();
    for (key, _) in &canonical {
        if let Some(prefix) = key.strip_prefix("xmlns:") {
            used.insert(prefix.to_owned());
        }
    }
    let mut source_declarations = std::collections::BTreeMap::new();
    let mut other_attrs = Vec::new();
    for (key, value) in source_root_attrs {
        if key == "xmlns" {
            source_declarations.insert(String::new(), value.clone());
        } else if let Some(prefix) = key.strip_prefix("xmlns:") {
            source_declarations.insert(prefix.to_owned(), value.clone());
        } else {
            other_attrs.push((key.clone(), value.clone()));
        }
    }
    let canonical_uri = |prefix: &str| -> Option<&str> {
        canonical.iter().find_map(|(key, value)| {
            (key.strip_prefix("xmlns:") == Some(prefix)).then_some(value.as_str())
        })
    };
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (key, value) in &canonical {
        let Some(prefix) = key.strip_prefix("xmlns:") else {
            pairs.push((key.clone(), value.clone()));
            continue;
        };
        let desired = value.as_str();
        let root_conflict = source_declarations
            .get(prefix)
            .is_some_and(|source| source.trim() != desired);
        if root_conflict {
            let alias = match prefix {
                "dcsset" => plan.settings_prefix.clone(),
                "xsi" => plan.xsi_prefix.clone(),
                "xs" => plan.xmlschema_prefix.clone(),
                other => allocate_fresh(other, &mut used),
            };
            pairs.push((format!("xmlns:{alias}"), value.clone()));
            continue;
        }
        pairs.push((key.clone(), value.clone()));
        let generated_alias = match prefix {
            "dcsset" => Some(plan.settings_prefix.as_str()),
            "xsi" => Some(plan.xsi_prefix.as_str()),
            "xs" => Some(plan.xmlschema_prefix.as_str()),
            _ => None,
        };
        if let Some(alias) = generated_alias
            && alias != prefix
        {
            pairs.push((format!("xmlns:{alias}"), value.clone()));
        }
    }
    for (prefix, value) in &source_declarations {
        if prefix.is_empty() {
            continue;
        }
        if let Some(desired) = canonical_uri(prefix) {
            if value.trim() == desired {
                continue;
            }
            pairs.push((format!("xmlns:{prefix}"), value.clone()));
            continue;
        }
        if prefix == "xsd" && plan.rewrite_xsd && value.trim() == XSD_NS {
            continue;
        }
        pairs.push((format!("xmlns:{prefix}"), value.clone()));
    }
    pairs.extend(other_attrs);
    pairs.sort_by(|left, right| left.0.cmp(&right.0));
    let mut out = String::from("<DataCompositionSchema");
    for (key, value) in pairs {
        out.push(' ');
        out.push_str(&key);
        out.push_str("=\"");
        out.push_str(&escape_attribute_value(&value));
        out.push('"');
    }
    out.push('>');
    Some(out)
}

fn tag_attributes(tag: &str) -> Option<Vec<(String, String)>> {
    let inner = tag.strip_prefix('<')?.strip_suffix('>')?;
    let mut rest = inner.trim_start();
    let name_len = rest
        .find(|ch: char| ch.is_whitespace())
        .unwrap_or(rest.len());
    rest = rest.get(name_len..)?.trim_start();
    let mut pairs = Vec::new();
    while !rest.is_empty() {
        if rest.starts_with('/') {
            break;
        }
        let key_end = rest
            .find(|ch: char| ch.is_whitespace() || ch == '=')
            .unwrap_or(rest.len());
        if key_end == 0 {
            return None;
        }
        let key = rest.get(..key_end)?.to_owned();
        rest = rest.get(key_end..)?.trim_start();
        rest = rest.strip_prefix('=')?.trim_start();
        let quote = rest.chars().next()?;
        if quote != '"' && quote != '\'' {
            return None;
        }
        rest = rest.get(1..)?;
        let value_end = rest.find(quote)?;
        let value = rest.get(..value_end)?.to_owned();
        rest = rest.get(value_end + 1..)?.trim_start();
        pairs.push((key, value));
    }
    Some(pairs)
}

struct OpenItemFrame {
    scope: NamespaceScope,
    item: Option<usize>,
}

struct ItemCandidate {
    start: usize,
    end: usize,
    existing_type: bool,
    has_parameter: bool,
}

/// Types the older untyped item elements in the default settings body. An item
/// is recognized by its expanded name (`item` in the DCS core namespace); it
/// becomes `SettingsParameterValue` only when its direct children include a
/// `parameter` in that namespace and no `type` attribute is already present.
fn upgrade_default_settings_items(
    inner: &str,
    initial_scope: &NamespaceScope,
    plan: &PrefixPlan,
) -> String {
    let mut candidates: Vec<ItemCandidate> = Vec::new();
    let mut frames: Vec<OpenItemFrame> = Vec::new();
    let mut cursor = 0usize;
    while let Some((at, end)) = next_markup_token(inner, cursor) {
        cursor = end;
        let token = &inner[at..end];
        let Some((name, closing, self_closing)) = element_tag(token) else {
            continue;
        };
        if closing {
            frames.pop();
            continue;
        }
        let parent_scope = frames
            .last()
            .map(|frame| &frame.scope)
            .unwrap_or(initial_scope);
        let attrs = tag_attributes(token).unwrap_or_default();
        let mut tag_scope = parent_scope.clone();
        extend_scope(&mut tag_scope, &attrs);
        let (_, local) = split_qname(name);
        let namespace = resolve_element_ns(&tag_scope, name);
        if local == "parameter"
            && namespace == Some(CORE_NS)
            && let Some(frame) = frames.last_mut()
            && let Some(index) = frame.item
        {
            candidates[index].has_parameter = true;
        }
        if self_closing {
            continue;
        }
        let item = if local == "item" && namespace == Some(CORE_NS) {
            let existing_type = attrs.iter().any(|(key, _)| {
                let (_, attr_local) = split_qname(key);
                attr_local == "type" && resolve_attribute_ns(&tag_scope, key) == Some(XSI_NS)
            });
            let index = candidates.len();
            candidates.push(ItemCandidate {
                start: at,
                end,
                existing_type,
                has_parameter: false,
            });
            Some(index)
        } else {
            None
        };
        frames.push(OpenItemFrame {
            scope: tag_scope,
            item,
        });
    }
    let edits: Vec<(usize, usize, String)> = candidates
        .into_iter()
        .filter(|item| item.has_parameter && !item.existing_type)
        .map(|item| {
            let replacement = add_item_type_attribute(
                &inner[item.start..item.end],
                &plan.xsi_prefix,
                &plan.settings_prefix,
            );
            (item.start, item.end, replacement)
        })
        .collect();
    if edits.is_empty() {
        return inner.to_owned();
    }
    let mut out = String::with_capacity(inner.len() + edits.len() * 48);
    let mut copied = 0usize;
    for (start, end, replacement) in edits {
        out.push_str(&inner[copied..start]);
        out.push_str(&replacement);
        copied = end;
    }
    out.push_str(&inner[copied..]);
    out
}

fn add_item_type_attribute(open: &str, xsi_prefix: &str, settings_prefix: &str) -> String {
    let Some(gt) = open.rfind('>') else {
        return open.to_owned();
    };
    let trimmed_len = open[..gt].trim_end().len();
    let self_closing = open[..gt].trim_end().ends_with('/');
    let insert_at = if self_closing {
        trimmed_len.saturating_sub(1)
    } else {
        gt
    };
    let mut out = String::with_capacity(open.len() + 64);
    out.push_str(&open[..insert_at]);
    if !open[..insert_at]
        .chars()
        .last()
        .is_some_and(char::is_whitespace)
    {
        out.push(' ');
    }
    out.push_str(&format!(
        "{xsi_prefix}:type=\"{settings_prefix}:SettingsParameterValue\""
    ));
    out.push_str(&open[insert_at..]);
    out
}

fn next_markup_token(text: &str, from: usize) -> Option<(usize, usize)> {
    let relative = text.get(from..)?.find('<')?;
    let at = from + relative;
    let end = if text[at..].starts_with("<!--") {
        text[at + 4..]
            .find("-->")
            .map_or(text.len(), |len| at + 4 + len + 3)
    } else if text[at..].starts_with("<![CDATA[") {
        text[at + 9..]
            .find("]]>")
            .map_or(text.len(), |len| at + 9 + len + 3)
    } else if text[at..].starts_with("<?") {
        text[at + 2..]
            .find("?>")
            .map_or(text.len(), |len| at + 2 + len + 2)
    } else {
        tag_end(text, at)?
    };
    Some((at, end))
}

fn is_xml_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n')
}

fn indent_settings_body(inner: &str) -> String {
    let mut structural_tokens = std::collections::HashSet::new();
    let mut cursor = 0usize;
    while let Some((at, end)) = next_markup_token(inner, cursor) {
        if inner[cursor..at].bytes().all(is_xml_whitespace) {
            structural_tokens.insert(at);
        }
        cursor = end;
    }
    let mut indented = String::with_capacity(inner.len() + inner.len() / 8);
    let mut line_start = 0usize;
    for line in inner.split_inclusive('\n') {
        let leading = line
            .bytes()
            .take_while(|byte| is_xml_whitespace(*byte))
            .count();
        if leading < line.len() && structural_tokens.contains(&(line_start + leading)) {
            indented.push('\t');
        }
        indented.push_str(line);
        line_start += line.len();
    }
    indented
}

fn element_tag(token: &str) -> Option<(&str, bool, bool)> {
    let inner = token.strip_prefix('<')?.strip_suffix('>')?.trim();
    if inner.is_empty() || inner.starts_with('!') || inner.starts_with('?') {
        return None;
    }
    let (closing, rest) = match inner.strip_prefix('/') {
        Some(rest) => (true, rest.trim_start()),
        None => (false, inner),
    };
    let self_closing = rest.trim_end().ends_with('/');
    let name = rest
        .split(|ch: char| ch.is_whitespace() || ch == '/')
        .next()
        .unwrap_or("");
    (!name.is_empty()).then_some((name, closing, self_closing))
}

fn tag_end(text: &str, at: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut quote: Option<u8> = None;
    let mut index = at + 1;
    while index < bytes.len() {
        let byte = bytes[index];
        match quote {
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'>' => return Some(index + 1),
            None => {}
        }
        index += 1;
    }
    None
}

struct OpenRewriteFrame {
    scope: NamespaceScope,
    is_type: bool,
}

fn is_qname_local(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '.' | '-'))
}

fn rewrite_xsd_qname_value(value: &str, target_prefix: &str, decode_entities: bool) -> String {
    let decoded = if decode_entities {
        let Ok(decoded) = quick_xml::escape::unescape(value) else {
            return value.to_owned();
        };
        decoded.into_owned()
    } else {
        value.to_owned()
    };
    let leading = decoded.len() - decoded.trim_start().len();
    let trimmed_start = &decoded[leading..];
    let trimmed = trimmed_start.trim_end();
    let trailing = &trimmed_start[trimmed.len()..];
    let Some(rest) = trimmed.strip_prefix("xsd:") else {
        return value.to_owned();
    };
    if !is_qname_local(rest) {
        return value.to_owned();
    }
    let mut out = String::with_capacity(decoded.len() + 1);
    out.push_str(&decoded[..leading]);
    out.push_str(target_prefix);
    out.push(':');
    out.push_str(rest);
    out.push_str(trailing);
    out
}

fn rewrite_xsd_name(name: &str, scope: &NamespaceScope, target_prefix: &str) -> String {
    let (prefix, local) = split_qname(name);
    if prefix == "xsd" && resolve_prefix(scope, "xsd") == Some(XSD_NS) {
        format!("{target_prefix}:{local}")
    } else {
        name.to_owned()
    }
}

/// Replaces the old `xsd` namespace prefix only where it names an XML name or
/// a QName in its original scope: element and attribute names, QName-valued
/// `xsi:type` values (including aliased XSI prefixes and padding), and the
/// QName text or CDATA of the core `v8:Type` element. Arbitrary text content
/// is copied through. `xmlns:xsd` declarations bound to XML Schema are
/// removed only in this safe pass.
fn rewrite_xsd_prefix(text: &str, initial_scope: &NamespaceScope, target_prefix: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut index = 0usize;
    let mut frames: Vec<OpenRewriteFrame> = Vec::new();
    let mut type_depth = 0usize;
    while index < bytes.len() {
        let Some((at, end)) = next_markup_token(text, index) else {
            out.push_str(&text[index..]);
            break;
        };
        if at > index {
            let segment = &text[index..at];
            let scope = frames
                .last()
                .map(|frame| &frame.scope)
                .unwrap_or(initial_scope);
            if type_depth > 0 && resolve_prefix(scope, "xsd") == Some(XSD_NS) {
                out.push_str(&rewrite_xsd_qname_value(segment, target_prefix, true));
            } else {
                out.push_str(segment);
            }
        }
        let token = &text[at..end];
        index = end;
        if token.starts_with("<![CDATA[") {
            let scope = frames
                .last()
                .map(|frame| &frame.scope)
                .unwrap_or(initial_scope);
            if type_depth > 0 && resolve_prefix(scope, "xsd") == Some(XSD_NS) {
                let inner = &token[9..token.len().saturating_sub(3)];
                out.push_str("<![CDATA[");
                out.push_str(&rewrite_xsd_qname_value(inner, target_prefix, false));
                out.push_str("]]>");
            } else {
                out.push_str(token);
            }
            continue;
        }
        if token.starts_with("<!--") || token.starts_with("<?") || token.starts_with("<!") {
            out.push_str(token);
            continue;
        }
        let Some((name, closing, self_closing)) = element_tag(token) else {
            out.push_str(token);
            continue;
        };
        let parent_scope = frames
            .last()
            .map(|frame| &frame.scope)
            .unwrap_or(initial_scope)
            .clone();
        let attrs = tag_attributes(token).unwrap_or_default();
        let mut tag_scope = parent_scope;
        extend_scope(&mut tag_scope, &attrs);
        let namespace = resolve_element_ns(&tag_scope, name);
        let (_, local) = split_qname(name);
        let is_type = !closing && namespace == Some(DATA_CORE_NS) && local == "Type";
        out.push_str(&rewrite_tag_xsd_namespaced(
            token,
            &tag_scope,
            target_prefix,
        ));
        if closing {
            if let Some(frame) = frames.pop()
                && frame.is_type
            {
                type_depth = type_depth.saturating_sub(1);
            }
        } else if !self_closing {
            if is_type {
                type_depth += 1;
            }
            frames.push(OpenRewriteFrame {
                scope: tag_scope,
                is_type,
            });
        }
    }
    out
}

fn rewrite_tag_xsd_namespaced(tag: &str, scope: &NamespaceScope, target_prefix: &str) -> String {
    let bytes = tag.as_bytes();
    let mut out = String::with_capacity(tag.len());
    let mut index = 0usize;
    if index < bytes.len() && bytes[index] == b'<' {
        out.push('<');
        index += 1;
    }
    if bytes.get(index) == Some(&b'/') {
        out.push('/');
        index += 1;
    }
    let name_start = index;
    while index < bytes.len() && !matches!(bytes[index], b'>' | b'/' | b' ' | b'\t' | b'\r' | b'\n')
    {
        index += 1;
    }
    out.push_str(&rewrite_xsd_name(
        &tag[name_start..index],
        scope,
        target_prefix,
    ));
    while index < bytes.len() {
        let ws_start = index;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() {
            out.push_str(&tag[ws_start..]);
            break;
        }
        if bytes[index] == b'>' {
            out.push_str(&tag[ws_start..=index]);
            index += 1;
            break;
        }
        if bytes[index] == b'/' {
            out.push_str(&tag[ws_start..]);
            return out;
        }
        let attr_start = index;
        while index < bytes.len()
            && !matches!(bytes[index], b'=' | b'>' | b'/')
            && !bytes[index].is_ascii_whitespace()
        {
            index += 1;
        }
        let attr_name = &tag[attr_start..index];
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let mut value_start = index;
        let mut value_end = index;
        if index < bytes.len() && bytes[index] == b'=' {
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            value_start = index;
            if index < bytes.len() && (bytes[index] == b'"' || bytes[index] == b'\'') {
                let quote = bytes[index];
                index += 1;
                value_start = index;
                while index < bytes.len() && bytes[index] != quote {
                    index += 1;
                }
                value_end = index;
                if index < bytes.len() {
                    index += 1;
                }
            } else {
                while index < bytes.len()
                    && !bytes[index].is_ascii_whitespace()
                    && bytes[index] != b'>'
                    && bytes[index] != b'/'
                {
                    index += 1;
                }
                value_end = index;
            }
        }
        let value = &tag[value_start..value_end];
        if attr_name == "xmlns:xsd" && value.trim() == XSD_NS {
            continue;
        }
        let (_, attr_local) = split_qname(attr_name);
        let attr_is_xsi_type =
            resolve_attribute_ns(scope, attr_name) == Some(XSI_NS) && attr_local == "type";
        let rewritten_value = if attr_is_xsi_type && resolve_prefix(scope, "xsd") == Some(XSD_NS) {
            rewrite_xsd_qname_value(value, target_prefix, true)
        } else {
            value.to_owned()
        };
        out.push_str(&tag[ws_start..attr_start]);
        out.push_str(&rewrite_xsd_name(attr_name, scope, target_prefix));
        out.push_str(&tag[attr_start + attr_name.len()..value_start]);
        out.push_str(&rewritten_value);
        out.push_str(&tag[value_end..index]);
    }
    out.push_str(&tag[index..]);
    out
}

/// The attributes carried from `<defaultSettings>` to the generated
/// `<dcsset:settings>`: namespace declarations except the unused `v8ui` one,
/// and inherited non-namespace attributes such as `xml:lang`.
fn default_settings_attributes(
    source_attrs: &[(String, String)],
    inherited_root_scope: &NamespaceScope,
) -> Option<String> {
    let mut namespaces = Vec::new();
    let mut inherited = Vec::new();
    for (key, value) in source_attrs {
        let is_namespace = key == "xmlns" || key.starts_with("xmlns:");
        if is_namespace {
            if key == "xmlns:v8ui"
                && value.trim() == UI_NS
                && resolve_prefix(inherited_root_scope, "v8ui") == Some(UI_NS)
            {
                continue;
            }
            namespaces.push((key.clone(), value.clone()));
        } else {
            inherited.push((key.clone(), value.clone()));
        }
    }
    namespaces.sort_by(|left, right| left.0.cmp(&right.0));
    let mut attributes = String::new();
    for (key, value) in namespaces.into_iter().chain(inherited) {
        attributes.push(' ');
        attributes.push_str(&key);
        attributes.push_str("=\"");
        attributes.push_str(&escape_attribute_value(&value));
        attributes.push('"');
    }
    Some(attributes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrades_the_older_default_settings_body() {
        let source = concat!(
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
            "<DataCompositionSchema xmlns=\"http://v8.1c.ru/8.1/data-composition-system/schema\" ",
            "xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">\r\n",
            "\t<defaultSettings xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" ",
            "xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" ",
            "xmlns:win=\"http://v8.1c.ru/8.1/data/ui/colors/windows\" ",
            "xmlns:web=\"http://v8.1c.ru/8.1/data/ui/colors/web\" ",
            "xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\">\r\n",
            "\t\t<dcsset:selection>\r\n",
            "\t\t\t<dcscor:item>\r\n",
            "\t\t\t\t<dcscor:parameter>Format</dcscor:parameter>\r\n",
            "\t\t\t</dcscor:item>\r\n",
            "\t\t</dcsset:selection>\r\n",
            "\t</defaultSettings>\r\n",
            "</DataCompositionSchema>"
        );
        let upgraded =
            String::from_utf8(upgrade_legacy_direct_schema(source.as_bytes(), "Основной").unwrap())
                .unwrap();
        assert!(upgraded.starts_with("\u{feff}<?xml"));
        assert!(upgraded.contains(ROOT_OPEN));
        assert!(!upgraded.contains("xsd:"));
        assert!(
            upgraded.contains("\r\n\t<settingsVariant>\r\n\t\t<dcsset:name>Основной</dcsset:name>")
        );
        assert!(!upgraded.contains("\r\n\t\t<settingsVariant>"));
        assert!(upgraded.contains(
            "<dcsset:presentation xsi:type=\"xs:string\">Основной</dcsset:presentation>"
        ));
        assert!(upgraded.contains(
            "\t\t<dcsset:settings xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" \
xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\" \
xmlns:web=\"http://v8.1c.ru/8.1/data/ui/colors/web\" \
xmlns:win=\"http://v8.1c.ru/8.1/data/ui/colors/windows\">"
        ));
        assert!(upgraded.contains("<dcscor:item xsi:type=\"dcsset:SettingsParameterValue\">"));
        assert!(upgraded.ends_with(
            "\t\t</dcsset:settings>\r\n\t</settingsVariant>\r\n</DataCompositionSchema>"
        ));
    }

    #[test]
    fn scopes_item_typing_and_xsd_prefix_to_qname_positions() {
        let source = concat!(
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
            "<DataCompositionSchema xmlns=\"http://v8.1c.ru/8.1/data-composition-system/schema\" ",
            "xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">\r\n",
            "\t<dataSet xsi:type=\"DataSetObject\">\r\n",
            "\t\t<v8:Type>xsd:string</v8:Type>\r\n",
            "\t\t<v8:content>xsd:keep</v8:content>\r\n",
            "\t\t<value xsi:type=\"xsd:string\" title=\"xsd:keep\">x</value>\r\n",
            "\t\t<value title=\"xsd:keep and more\">y</value>\r\n",
            "\t</dataSet>\r\n",
            "\t<template>\r\n",
            "\t\t<dcsat:appearance>\r\n",
            "\t\t\t<dcscor:item>\r\n",
            "\t\t\t\t<dcscor:parameter>BackColor</dcscor:parameter>\r\n",
            "\t\t\t\t<dcscor:value xsi:type=\"v8ui:Color\">auto</dcscor:value>\r\n",
            "\t\t\t</dcscor:item>\r\n",
            "\t\t</dcsat:appearance>\r\n",
            "\t</template>\r\n",
            "\t<defaultSettings xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\">\r\n",
            "\t\t<dcscor:item>\r\n",
            "\t\t\t<dcscor:parameter>Format</dcscor:parameter>\r\n",
            "\t\t\t<dcscor:value xsi:type=\"xsd:string\">x</dcscor:value>\r\n",
            "\t\t</dcscor:item>\r\n",
            "\t\t<dcscor:item>\r\n",
            "\t\t\t<dcsset:left>Ключ</dcsset:left>\r\n",
            "\t\t</dcscor:item>\r\n",
            "\t</defaultSettings>\r\n",
            "</DataCompositionSchema>"
        );
        let upgraded =
            String::from_utf8(upgrade_legacy_direct_schema(source.as_bytes(), "Основной").unwrap())
                .unwrap();
        let tag_before = |marker: &str| {
            let at = upgraded.find(marker).unwrap();
            let open = upgraded[..at].rfind("<dcscor:item").unwrap();
            let end = upgraded[open..].find('>').unwrap() + open;
            upgraded[open..=end].to_owned()
        };
        assert_eq!(tag_before("<dcscor:parameter>BackColor"), "<dcscor:item>");
        assert_eq!(
            tag_before("<dcscor:parameter>Format"),
            "<dcscor:item xsi:type=\"dcsset:SettingsParameterValue\">"
        );
        assert_eq!(tag_before("<dcsset:left>Ключ"), "<dcscor:item>");
        assert!(upgraded.contains("<v8:Type>xs:string</v8:Type>"));
        assert!(upgraded.contains("xsi:type=\"xs:string\""));
        assert!(upgraded.contains("<v8:content>xsd:keep</v8:content>"));
        assert!(upgraded.contains("title=\"xsd:keep\""));
        assert!(upgraded.contains("title=\"xsd:keep and more\""));
        assert!(!upgraded.contains("title=\"xs:keep\""));
        assert!(!upgraded.contains("xmlns:xsd"));
    }

    #[test]
    fn upgrades_a_same_line_child_with_single_quotes_and_whitespace_close() {
        let source = concat!(
            "<DataCompositionSchema ",
            "xmlns=\"http://v8.1c.ru/8.1/data-composition-system/schema\" ",
            "xmlns:xsd='http://www.w3.org/2001/XMLSchema' ",
            "xmlns:dcscor=\"http://v8.1c.ru/8.1/data-composition-system/core\" ",
            "xmlns:dcsset=\"http://v8.1c.ru/8.1/data-composition-system/settings\" ",
            "xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">",
            "<defaultSettings xmlns:v8ui='http://v8.1c.ru/8.1/data/ui'>",
            "<dcscor:item><dcscor:parameter>Format</dcscor:parameter>",
            "<dcscor:value xsi:type=\"xsd:string\">x</dcscor:value></dcscor:item>",
            "</defaultSettings ></DataCompositionSchema>"
        );
        let upgraded =
            String::from_utf8(upgrade_legacy_direct_schema(source.as_bytes(), "Основной").unwrap())
                .unwrap();
        assert!(upgraded.contains("<settingsVariant>"), "{upgraded}");
        assert!(!upgraded.contains("<defaultSettings"), "{upgraded}");
        assert!(upgraded.contains("<dcsset:settings>"), "{upgraded}");
        assert!(!upgraded.contains("xmlns:v8ui='"), "{upgraded}");
        assert!(upgraded.contains("<dcscor:item xsi:type=\"dcsset:SettingsParameterValue\">"));
        assert!(upgraded.contains("xsi:type=\"xs:string\""));
        assert!(
            upgraded.ends_with("</settingsVariant></DataCompositionSchema>"),
            "{upgraded}"
        );
        assert!(!upgraded.contains("</settingsVariant>>"), "{upgraded}");
    }

    #[test]
    fn ignores_commented_item_bounds_in_settings_body() {
        let source = concat!(
            "<DataCompositionSchema ",
            "xmlns=\"http://v8.1c.ru/8.1/data-composition-system/schema\" ",
            "xmlns:dcscor=\"http://v8.1c.ru/8.1/data-composition-system/core\" ",
            "xmlns:dcsset=\"http://v8.1c.ru/8.1/data-composition-system/settings\" ",
            "xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\n",
            "\t<defaultSettings>\n",
            "\t\t<!-- <dcscor:item> -->\n",
            "\t\t<dcscor:item>\n",
            "\t\t\t<dcscor:parameter>Format</dcscor:parameter>\n",
            "\t\t\t<!-- </dcscor:item> -->\n",
            "\t\t\t<dcscor:value xsi:type=\"xsd:string\">x</dcscor:value>\n",
            "\t\t</dcscor:item>\n",
            "\t\t<dcscor:item>\n",
            "\t\t\t<dcsset:left>Ключ</dcsset:left>\n",
            "\t\t</dcscor:item>\n",
            "\t</defaultSettings>\n",
            "</DataCompositionSchema>"
        );
        let upgraded =
            String::from_utf8(upgrade_legacy_direct_schema(source.as_bytes(), "Основной").unwrap())
                .unwrap();
        assert!(upgraded.contains("<!-- <dcscor:item> -->"), "{upgraded}");
        assert!(upgraded.contains("<!-- </dcscor:item> -->"), "{upgraded}");
        let tag_before = |marker: &str| {
            let at = upgraded.find(marker).unwrap();
            let open = upgraded[..at].rfind("<dcscor:item").unwrap();
            let end = upgraded[open..].find('>').unwrap() + open;
            upgraded[open..=end].to_owned()
        };
        assert_eq!(
            tag_before("<dcscor:parameter>Format"),
            "<dcscor:item xsi:type=\"dcsset:SettingsParameterValue\">"
        );
        assert_eq!(tag_before("<dcsset:left>Ключ"), "<dcscor:item>");
    }

    #[test]
    fn ignores_a_commented_default_settings_before_the_root() {
        let source = concat!(
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
            "<!--\r\n\t<defaultSettings></defaultSettings>\r\n-->\r\n",
            "<DataCompositionSchema xmlns=\"http://v8.1c.ru/8.1/data-composition-system/schema\" ",
            "xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">\r\n",
            "\t<defaultSettings xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\">\r\n",
            "\t\t<dcsset:selection>\r\n",
            "\t\t\t<dcscor:item>\r\n",
            "\t\t\t\t<dcscor:parameter>Format</dcscor:parameter>\r\n",
            "\t\t\t</dcscor:item>\r\n",
            "\t\t</dcsset:selection>\r\n",
            "\t</defaultSettings>\r\n",
            "</DataCompositionSchema>"
        );
        let upgraded =
            String::from_utf8(upgrade_legacy_direct_schema(source.as_bytes(), "Основной").unwrap())
                .unwrap();
        assert!(upgraded.contains("<!--\r\n\t<defaultSettings></defaultSettings>\r\n-->"));
        assert!(upgraded.contains("<settingsVariant>"));
        assert!(upgraded.contains("<dcscor:item xsi:type=\"dcsset:SettingsParameterValue\">"));
    }

    #[test]
    fn keeps_extra_root_namespaces_used_by_the_body() {
        let source = concat!(
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
            "<DataCompositionSchema xmlns=\"http://v8.1c.ru/8.1/data-composition-system/schema\" ",
            "xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" ",
            "xmlns:dcsat=\"http://v8.1c.ru/8.1/data-composition-system/area-template\" ",
            "xmlns:dcscor=\"http://v8.1c.ru/8.1/data-composition-system/core\" ",
            "xmlns:dcsset=\"http://v8.1c.ru/8.1/data-composition-system/settings\" ",
            "xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" ",
            "xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" ",
            "xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\r\n",
            "\t<template>\r\n",
            "\t\t<dcsat:appearance>\r\n",
            "\t\t\t<dcscor:item>\r\n",
            "\t\t\t\t<dcscor:parameter>BackColor</dcscor:parameter>\r\n",
            "\t\t\t\t<dcscor:value xsi:type=\"v8ui:Color\">auto</dcscor:value>\r\n",
            "\t\t\t</dcscor:item>\r\n",
            "\t\t</dcsat:appearance>\r\n",
            "\t</template>\r\n",
            "\t<defaultSettings>\r\n",
            "\t\t<dcsset:outputParameters>\r\n",
            "\t\t\t<dcscor:item>\r\n",
            "\t\t\t\t<dcscor:parameter>Заголовок</dcscor:parameter>\r\n",
            "\t\t\t\t<dcscor:value xsi:type=\"xsd:string\">T</dcscor:value>\r\n",
            "\t\t\t</dcscor:item>\r\n",
            "\t\t</dcsset:outputParameters>\r\n",
            "\t</defaultSettings>\r\n",
            "</DataCompositionSchema>"
        );
        let upgraded = upgrade_legacy_direct_schema(source.as_bytes(), "Основной").unwrap();
        let text = String::from_utf8(upgraded.clone()).unwrap();
        assert!(
            text.contains(
                "xmlns:dcsat=\"http://v8.1c.ru/8.1/data-composition-system/area-template\""
            ),
            "{text}"
        );
        assert!(
            text.contains("<dcsat:appearance>\r\n\t\t\t<dcscor:item>"),
            "{text}"
        );
        crate::dcs_parameters::with_russian_parameter_names(&upgraded).unwrap();
        crate::dcs_parameters::with_english_parameter_names(&upgraded).unwrap();
    }

    #[test]
    fn leaves_a_current_body_untouched() {
        let source = b"<?xml version=\"1.0\"?><DataCompositionSchema><settingsVariant/></DataCompositionSchema>";
        assert_eq!(
            upgrade_legacy_direct_schema(source, "Main").unwrap(),
            source
        );
    }

    #[test]
    fn leaves_non_utf8_bodies_untouched() {
        let without_settings =
            b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><DataCompositionSchema><v>caf\xe9</v></DataCompositionSchema>";
        assert_eq!(
            upgrade_legacy_direct_schema(without_settings, "Main").unwrap(),
            without_settings
        );
        let with_settings = b"<DataCompositionSchema><defaultSettings><v>caf\xe9</v></defaultSettings></DataCompositionSchema>";
        assert_eq!(
            upgrade_legacy_direct_schema(with_settings, "Main").unwrap(),
            with_settings
        );
    }

    #[test]
    fn indents_only_structural_lines_of_the_settings_body() {
        let source = concat!(
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
            "<DataCompositionSchema xmlns=\"http://v8.1c.ru/8.1/data-composition-system/schema\" ",
            "xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">\r\n",
            "\t<defaultSettings xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\">\r\n",
            "\t\t<dcscor:item>\r\n",
            "\t\t\t<dcscor:parameter>Format</dcscor:parameter>\r\n",
            "\t\t\t<dcscor:value xsi:type=\"xsd:string\">first\r\nsecond</dcscor:value>\r\n",
            "\t\t\t<dcscor:value><![CDATA[first\r\nsecond]]></dcscor:value>\r\n",
            "\t\t</dcscor:item>\r\n",
            "\t</defaultSettings>\r\n",
            "</DataCompositionSchema>"
        );
        let upgraded =
            String::from_utf8(upgrade_legacy_direct_schema(source.as_bytes(), "Основной").unwrap())
                .unwrap();
        assert!(
            upgraded
                .contains("\r\n\t\t\t<dcscor:item xsi:type=\"dcsset:SettingsParameterValue\">\r\n"),
            "{upgraded}"
        );
        assert!(
            upgraded.contains(
                "\r\n\t\t\t\t<dcscor:value xsi:type=\"xs:string\">first\r\nsecond</dcscor:value>\r\n"
            ),
            "{upgraded}"
        );
        assert!(
            upgraded.contains(
                "\r\n\t\t\t\t<dcscor:value><![CDATA[first\r\nsecond]]></dcscor:value>\r\n"
            ),
            "{upgraded}"
        );
        assert!(!upgraded.contains("first\r\n\tsecond"), "{upgraded}");
    }

    #[test]
    fn carries_inherited_attributes_to_the_replacement_elements() {
        let source = concat!(
            "<DataCompositionSchema xml:lang=\"ru\" ",
            "xmlns=\"http://v8.1c.ru/8.1/data-composition-system/schema\" ",
            "xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">\n",
            "\t<defaultSettings xml:lang=\"en\" ",
            "xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\">\n",
            "\t\t<dcscor:item>\n",
            "\t\t\t<dcscor:parameter>Format</dcscor:parameter>\n",
            "\t\t</dcscor:item>\n",
            "\t</defaultSettings>\n",
            "</DataCompositionSchema>"
        );
        let upgraded =
            String::from_utf8(upgrade_legacy_direct_schema(source.as_bytes(), "Основной").unwrap())
                .unwrap();
        assert!(
            upgraded.contains("<DataCompositionSchema xml:lang=\"ru\""),
            "{upgraded}"
        );
        assert!(
            upgraded.contains("<dcsset:settings xml:lang=\"en\">"),
            "{upgraded}"
        );
    }

    #[test]
    fn preserves_conflicting_bindings_and_uses_distinct_generated_prefixes() {
        let source = concat!(
            "<DataCompositionSchema ",
            "xmlns=\"http://v8.1c.ru/8.1/data-composition-system/schema\" ",
            "xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" ",
            "xmlns:dcsset=\"urn:other\">\n",
            "\t<defaultSettings xmlns:dcsset=\"urn:local-other\">\n",
            "\t\t<dcscor:item>\n",
            "\t\t\t<dcscor:parameter>Format</dcscor:parameter>\n",
            "\t\t</dcscor:item>\n",
            "\t</defaultSettings>\n",
            "</DataCompositionSchema>"
        );
        let upgraded =
            String::from_utf8(upgrade_legacy_direct_schema(source.as_bytes(), "Основной").unwrap())
                .unwrap();
        assert!(
            upgraded.contains("xmlns:dcsset=\"urn:other\""),
            "{upgraded}"
        );
        assert!(
            upgraded.contains("<dcsset1:settings xmlns:dcsset=\"urn:local-other\">"),
            "{upgraded}"
        );
        assert!(
            upgraded
                .contains("xmlns:dcsset1=\"http://v8.1c.ru/8.1/data-composition-system/settings\""),
            "{upgraded}"
        );
        assert!(
            upgraded.contains("<dcscor:item xsi:type=\"dcsset1:SettingsParameterValue\">"),
            "{upgraded}"
        );
    }

    #[test]
    fn recognizes_items_by_expanded_name_and_keeps_existing_types() {
        let source = concat!(
            "<DataCompositionSchema ",
            "xmlns=\"http://v8.1c.ru/8.1/data-composition-system/schema\" ",
            "xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" ",
            "xmlns:c=\"http://v8.1c.ru/8.1/data-composition-system/core\" ",
            "xmlns:p=\"http://v8.1c.ru/8.1/data-composition-system/core\" ",
            "xmlns:xt=\"http://www.w3.org/2001/XMLSchema-instance\">\n",
            "\t<defaultSettings>\n",
            "\t\t<c:item>\n",
            "\t\t\t<p:parameter>Format</p:parameter>\n",
            "\t\t</c:item>\n",
            "\t\t<c:item xt:type=\"keep\">\n",
            "\t\t\t<p:parameter>Format</p:parameter>\n",
            "\t\t</c:item>\n",
            "\t\t<c:item>\n",
            "\t\t\t<c:child><p:parameter>Format</p:parameter></c:child>\n",
            "\t\t</c:item>\n",
            "\t\t<c:item type=\"unrelated\">\n",
            "\t\t\t<p:parameter>Format</p:parameter>\n",
            "\t\t</c:item>\n",
            "\t</defaultSettings>\n",
            "</DataCompositionSchema>"
        );
        let upgraded =
            String::from_utf8(upgrade_legacy_direct_schema(source.as_bytes(), "Основной").unwrap())
                .unwrap();
        assert!(
            upgraded.contains("<c:item xsi:type=\"dcsset:SettingsParameterValue\">"),
            "{upgraded}"
        );
        assert!(upgraded.contains("<c:item xt:type=\"keep\">"), "{upgraded}");
        assert!(
            upgraded
                .contains("<c:item type=\"unrelated\" xsi:type=\"dcsset:SettingsParameterValue\">"),
            "{upgraded}"
        );
        assert!(
            upgraded.contains("<c:child><p:parameter>Format</p:parameter></c:child>"),
            "{upgraded}"
        );
        assert_eq!(
            upgraded.matches("SettingsParameterValue").count(),
            2,
            "{upgraded}"
        );
    }

    #[test]
    fn rewrites_qnames_in_the_core_type_and_xsi_type_only() {
        let source = concat!(
            "<DataCompositionSchema ",
            "xmlns=\"http://v8.1c.ru/8.1/data-composition-system/schema\" ",
            "xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" ",
            "xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" ",
            "xmlns:xt=\"http://www.w3.org/2001/XMLSchema-instance\" ",
            "xmlns:ext=\"urn:ext\">\n",
            "\t<list>\n",
            "\t\t<v8:Type> xsd:string </v8:Type>\n",
            "\t\t<v8:Type><![CDATA[xsd:string]]></v8:Type>\n",
            "\t\t<ext:Type>xsd:string</ext:Type>\n",
            "\t\t<v8:content>xsd:keep</v8:content>\n",
            "\t\t<value xt:type=\" xsd:string \" title=\"xsd:keep\"/>\n",
            "\t\t<value xt:type=\"xsd&#58;string\" title=\"xsd&#58;keep\"/>\n",
            "\t</list>\n",
            "\t<defaultSettings></defaultSettings>\n",
            "</DataCompositionSchema>"
        );
        let upgraded =
            String::from_utf8(upgrade_legacy_direct_schema(source.as_bytes(), "Основной").unwrap())
                .unwrap();
        assert!(
            upgraded.contains("<v8:Type> xs:string </v8:Type>"),
            "{upgraded}"
        );
        assert!(
            upgraded.contains("<v8:Type><![CDATA[xs:string]]></v8:Type>"),
            "{upgraded}"
        );
        assert!(
            upgraded.contains("<ext:Type>xsd:string</ext:Type>"),
            "{upgraded}"
        );
        assert!(
            upgraded.contains("<v8:content>xsd:keep</v8:content>"),
            "{upgraded}"
        );
        assert!(
            upgraded.contains("<value xt:type=\" xs:string \" title=\"xsd:keep\"/>"),
            "{upgraded}"
        );
        assert!(
            upgraded.contains("<value xt:type=\"xs:string\" title=\"xsd&#58;keep\"/>"),
            "{upgraded}"
        );
        assert_eq!(upgraded.matches("/>").count(), 2, "{upgraded}");
        assert!(!upgraded.contains("/>/>"), "{upgraded}");
        assert!(!upgraded.contains("xmlns:xsd="), "{upgraded}");
    }

    #[test]
    fn keeps_local_ui_binding_when_the_root_v8ui_prefix_is_other() {
        let source = concat!(
            "<DataCompositionSchema ",
            "xmlns=\"http://v8.1c.ru/8.1/data-composition-system/schema\" ",
            "xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" ",
            "xmlns:v8ui=\"urn:other\">\n",
            "\t<defaultSettings xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\">\n",
            "\t\t<dcscor:item>\n",
            "\t\t\t<dcscor:parameter>Format</dcscor:parameter>\n",
            "\t\t</dcscor:item>\n",
            "\t</defaultSettings>\n",
            "</DataCompositionSchema>"
        );
        let upgraded =
            String::from_utf8(upgrade_legacy_direct_schema(source.as_bytes(), "Основной").unwrap())
                .unwrap();
        assert!(upgraded.contains("xmlns:v8ui=\"urn:other\""), "{upgraded}");
        assert!(
            upgraded.contains("<dcsset:settings xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\">"),
            "{upgraded}"
        );
    }

    #[test]
    fn retains_xsd_binding_when_xs_has_a_conflicting_scope_binding() {
        let source = concat!(
            "<DataCompositionSchema ",
            "xmlns=\"http://v8.1c.ru/8.1/data-composition-system/schema\" ",
            "xmlns:xs=\"urn:other\" ",
            "xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" ",
            "xmlns:v8=\"http://v8.1c.ru/8.1/data/core\">\n",
            "\t<v8:Type>xsd:string</v8:Type>\n",
            "\t<defaultSettings>\n",
            "\t\t<dcscor:item>\n",
            "\t\t\t<dcscor:parameter>Format</dcscor:parameter>\n",
            "\t\t</dcscor:item>\n",
            "\t</defaultSettings>\n",
            "</DataCompositionSchema>"
        );
        let upgraded =
            String::from_utf8(upgrade_legacy_direct_schema(source.as_bytes(), "Основной").unwrap())
                .unwrap();
        assert!(upgraded.contains("xmlns:xs=\"urn:other\""), "{upgraded}");
        assert!(
            upgraded.contains("xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\""),
            "{upgraded}"
        );
        assert!(
            upgraded.contains("<v8:Type>xsd:string</v8:Type>"),
            "{upgraded}"
        );
        assert!(
            !upgraded.contains("xmlns:xs=\"http://www.w3.org/2001/XMLSchema\""),
            "{upgraded}"
        );
    }
}
