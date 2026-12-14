//! Validation view for originally stored forms. The export converter drops
//! the navigator and pads short trailers, so it cannot prove admission.
//! Walk the original envelope and declared root edges first. Only individual
//! controls use the shared revision rules, with destructive rewrites disabled.
use super::{Node, ROOT_50_TRAILER, upgrade};
use crate::form_body;
use crate::strict::{fields, root_prefix_schema};
use anyhow::{Context, Result, ensure};
use ibcmd_form_schema::HistoricalForm;

pub(crate) fn view(
    text: &str,
    refs: &std::collections::BTreeMap<String, String>,
) -> Result<Option<String>> {
    let text = text.trim_start_matches('\u{feff}').trim();
    if !HistoricalForm::candidate(text) {
        return Ok(None);
    }
    let mut envelope = fields(text)?;
    let [container, layout, _, attributes, ..] = envelope.as_slice() else {
        return Ok(None);
    };
    let mut root = fields(layout)?;
    let revision = *root.first().context("missing historical root")?;
    let Some(profile) = HistoricalForm::from_storage(container, envelope.len(), revision) else {
        return Ok(None);
    };
    let (id, section, owner) = attribute(profile, attributes, refs)?;

    // The property bag and count/presence framing are shared with root 50.
    *root.first_mut().unwrap() = "50";
    let prefix = root_prefix_schema(&root).context("historical root prefix")?;
    ensure!(
        fields(root[prefix.events_slot()])? == profile.events(),
        "historical root events"
    );
    ensure!(
        profile.command_set(&fields(root[prefix.command_set_slot()])?),
        "historical command set"
    );
    let (navigator, properties) = profile
        .trailer(&root[prefix.trailer_start()..])
        .context("historical root trailer")?;
    ensure!(
        properties == &ROOT_50_TRAILER[..properties.len()],
        "unknown historical root defaults"
    );
    let [auto_bar] = &root[prefix.command_bars()] else {
        anyhow::bail!("missing historical command bar");
    };
    let bar = command_bar(auto_bar)?;
    let mut checked: Vec<String> = root[..prefix.trailer_start()]
        .iter()
        .map(|s| s.to_string())
        .collect();
    checked[prefix.events_slot()] = "{0,1,0}".into();
    checked[prefix.command_set_slot()] = "{0}".into();
    checked[prefix.command_bars().start] = bar;

    let children = &mut checked[prefix.child_pairs()];
    ensure!(!children.is_empty(), "missing historical control");
    for pair in children.chunks_exact_mut(2) {
        let [_, item] = pair else { unreachable!() };
        let raw = fields(item)?;
        let path = profile
            .binding(&raw, |value| fields(value).ok())
            .context("unknown historical control layout")?;
        match fields(path)?.as_slice() {
            ["1", attribute] if *attribute == id && profile != HistoricalForm::Object46 => {}
            ["2", attribute, field] if *attribute == id && profile == HistoricalForm::Object46 => {
                let parts = fields(field)?;
                let [marker] = parts.as_slice() else {
                    anyhow::bail!("invalid historical system field");
                };
                form_body::form_standard_attribute_name_for_type_reference(
                    owner.as_deref().context("missing historical owner")?,
                    marker,
                )
                .context("unknown historical system field")?;
            }
            _ => anyhow::bail!("historical control binding does not match its attribute"),
        }
        *item = control(node(item, 0)?, revision)?;
    }

    checked.extend(["\"\"".into(), "\"\"".into()]);
    if let Some(record) = navigator {
        checked.push("1".into());
        checked.push(navigation(record, revision)?);
    } else {
        checked.push("0".into());
    }
    checked.extend(ROOT_50_TRAILER.iter().map(|s| s.to_string()));
    let layout = braced(&checked);
    let [marker, target, _, attrs, ..] = envelope.as_mut_slice() else {
        unreachable!()
    };
    *marker = "4";
    *target = &layout;
    *attrs = &section;
    if profile == HistoricalForm::Html37 {
        envelope.extend(["0", "0"]);
    }
    Ok(Some(braced(&envelope)))
}

fn braced<T: AsRef<str>>(parts: &[T]) -> String {
    format!(
        "{{{}}}",
        parts
            .iter()
            .map(AsRef::as_ref)
            .collect::<Vec<_>>()
            .join(",")
    )
}

fn attribute(
    profile: HistoricalForm,
    section: &str,
    refs: &std::collections::BTreeMap<String, String>,
) -> Result<(String, String, Option<String>)> {
    let mut members = fields(section)?;
    let ["4", "1", record, ..] = members.as_slice() else {
        anyhow::bail!("historical form requires one declared attribute");
    };
    let mut parts = fields(record)?;
    let ["9", id, _, _, title, pattern, ..] = parts.as_slice() else {
        anyhow::bail!("historical attribute layout");
    };
    let id = id.to_string();
    let numeric = fields(&id)?;
    let [number] = numeric.as_slice() else {
        anyhow::bail!("historical attribute identity")
    };
    ensure!(
        number.parse::<u32>()? > 0,
        "invalid historical attribute id"
    );
    match profile {
        HistoricalForm::Object46 => {
            let types = form_body::parse_form_type_pattern(pattern, refs, false)
                .context("historical owner pattern")?;
            let [ibcmd_1c_vocab::ConstantValueType::Reference { reference }] = types.as_slice()
            else {
                anyhow::bail!("historical form needs one typed owner");
            };
            // The descriptor index stores the local generated type name.
            // XML-derived references already carry a namespace. Preserve it
            // so the owner resolver can reject foreign namespaces.
            let owner = if reference.contains(':') {
                reference.to_owned()
            } else {
                format!("cfg:{reference}")
            };
            return Ok((id, section.to_owned(), Some(owner)));
        }
        HistoricalForm::Table42 => {
            let types = fields(pattern)?;
            let [r#""Pattern""#, member] = types.as_slice() else {
                anyhow::bail!("historical table pattern")
            };
            ensure!(
                fields(member)? == [r##""#""##, form_body::form_dynamic_list_type_uuid()],
                "historical table needs a dynamic list"
            );
            return Ok((id, section.to_owned(), None));
        }
        HistoricalForm::Html37 => {}
    }
    // An empty localized pair and an unnamed string pattern precede the
    // modern empty title and explicit Pattern markers.
    ensure!(
        fields(title)? == ["1", "1", r#"{"",""}"#] && fields(pattern)? == [r#""""#, r#"{"S"}"#],
        "historical HTML attribute markers"
    );
    let [_, _, _, _, title, pattern, ..] = parts.as_mut_slice() else {
        unreachable!()
    };
    *title = "{1,0}";
    *pattern = r#"{"Pattern",{"S"}}"#;
    let normalized = braced(&parts);
    let [_, _, record, ..] = members.as_mut_slice() else {
        unreachable!()
    };
    *record = &normalized;
    Ok((id, braced(&members), None))
}

fn command_bar(record: &str) -> Result<String> {
    let mut bar = fields(record)?;
    let button = HistoricalForm::command_button(&bar).context("historical command bar framing")?;
    let members = fields(bar[button])?;
    ensure!(
        HistoricalForm::implicit_button(&bar, &members),
        "historical command button layout"
    );
    bar[HistoricalForm::BUTTON_CLASS] =
        ibcmd_form_native::child_kind_uuid(31).context("button class")?;
    // This bar keeps the revision-19 grammar even under roots 42 and 46.
    control(node(&braced(&bar), 0)?, "37")
}

fn navigation(record: &str, revision: &str) -> Result<String> {
    let mut nav = fields(record)?;
    let slot = HistoricalForm::navigator_tooltip(&nav).context("historical navigator layout")?;
    let mut tooltip = fields(nav[slot])?;
    ensure!(
        HistoricalForm::valid_navigator_service(&nav, &tooltip),
        "historical navigator service identity"
    );
    // Auxiliary identity {0} does not carry a class. Supply the measured
    // revision suffixes without inventing an identity for either service.
    *tooltip.first_mut().unwrap() = "12";
    tooltip.extend(["0", "0"]);
    let tip = braced(&tooltip);
    nav[slot] = &tip;
    *nav.first_mut().unwrap() = "22";
    nav.push("0");
    control(node(&braced(&nav), 0)?, revision)
}

fn control(record: Node, revision: &str) -> Result<String> {
    let mut lossless = true;
    let result = upgrade(record, revision, 2, Some("50"), None, &mut lossless);
    ensure!(lossless, "unverified historical control conversion");
    Ok(result.rendered())
}

// Build a bounded tree with full field boundaries. The exporter's permissive
// scanner could consume junk around an inner record or fold a split scalar.
fn node(text: &str, depth: usize) -> Result<Node> {
    ensure!(depth <= 32, "historical control nesting");
    if text.starts_with('{') {
        let fields = fields(text)?;
        ensure!(!fields.is_empty(), "empty historical record");
        return fields
            .into_iter()
            .map(|field| node(field, depth + 1))
            .collect::<Result<Vec<_>>>()
            .map(Node::List);
    }
    if text.starts_with('"') {
        crate::record_text::parse_1c_quoted_string(text)?;
    } else {
        ensure!(
            !text.is_empty() && !text.contains(['{', '}', '"', '\n', '\r']),
            "malformed historical scalar"
        );
    }
    Ok(Node::leaf(text))
}
