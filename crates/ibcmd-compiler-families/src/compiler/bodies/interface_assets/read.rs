//! Strict inverses of the stored client-interface and standalone content layouts.
use super::*;
use crate::compiler::families::native::{
    exact_token, parse_bool_token, parse_optional_bom, required_list, required_text, required_token,
};
use ibcmd_1c_vocab::client_application_panel_def_is_standard;
use ibcmd_format_schema::command_interface::{PANEL_PICTURE, PANEL_PICTURE_ON_LEFT_AND_TEXT};

fn shape(field: &'static str) -> NativeError {
    NativeError::Shape { field }
}
fn uuid(value: &NativeValue, field: &'static str) -> Result<ObjectUuid, NativeError> {
    let raw = required_token(value, field)?;
    if raw == NIL_UUID {
        return Err(shape(field));
    }
    ObjectUuid::parse(raw).map_err(|_| shape(field))
}

fn standalone_items<T>(
    fields: &mut std::slice::Iter<'_, NativeValue>,
    field: &'static str,
    mut read: impl FnMut(ObjectUuid, &mut std::slice::Iter<'_, NativeValue>) -> Result<T, NativeError>,
) -> Result<Vec<T>, NativeError> {
    let count = required_token(fields.next().ok_or_else(|| shape(field))?, field)?
        .parse::<usize>()
        .map_err(|_| shape(field))?;
    if count > fields.len() {
        return Err(shape(field));
    }
    let mut items = Vec::with_capacity(count);
    for _ in 0..count {
        let id = uuid(fields.next().ok_or_else(|| shape(field))?, field)?;
        items.push(read(id, fields)?);
    }
    Ok(items)
}

pub fn parse_standalone_content_plaintext(
    bytes: &[u8],
) -> Result<StandaloneContentModel, NativeError> {
    let native = parse_optional_bom(bytes)?;
    let mut fields = required_list(&native, "StandaloneContent")?.iter();
    let revision = match fields.next().and_then(NativeValue::as_token) {
        Some("2") => StandaloneContentRevision::V2,
        Some("3") => StandaloneContentRevision::V3,
        _ => return Err(shape("StandaloneContent revision")),
    };
    let used = standalone_items(&mut fields, "StandaloneContent.UsedItem", |id, _| Ok(id))?;
    let unused = standalone_items(&mut fields, "StandaloneContent.UnusedItem", |id, _| Ok(id))?;
    let priorities = standalone_items(
        &mut fields,
        "StandaloneContent.PriorityItem",
        |id, fields| {
            let priority = fields
                .next()
                .and_then(NativeValue::as_token)
                .and_then(StandalonePriority::from_code)
                .ok_or_else(|| shape("StandaloneContent.PriorityItem.Priority"))?;
            Ok((id, priority))
        },
    )?;
    let [plan, on_change, period, count, reserved, timeout, tail @ ..] = fields.as_slice() else {
        return Err(shape("StandaloneContent.DataExchangeSettings"));
    };
    let exchange_plan = if plan.as_token() == Some(NIL_UUID) {
        None
    } else {
        Some(uuid(plan, "DataExchangeSettings.ExchangePlanUUID")?)
    };
    exact_token(reserved, "0", "DataExchangeSettings reserved field")?;
    match (revision, tail) {
        (StandaloneContentRevision::V2, []) => {}
        (StandaloneContentRevision::V3, [end]) => {
            exact_token(end, "0", "DataExchangeSettings revision 3 tail")?;
        }
        _ => return Err(shape("StandaloneContent.DataExchangeSettings tail")),
    }
    let number = |value: &NativeValue, field: &'static str| {
        required_token(value, field)?
            .parse::<u32>()
            .map_err(|_| shape(field))
    };
    let settings = DataExchangeSettings {
        exchange_on_change_data: parse_bool_token(on_change, "ExchangeOnChangeData")?,
        exchange_period: number(period, "ExchangePeriod")?,
        transaction_count: number(count, "TransactionCount")?,
        inactive_nodes_cleanup_timeout: number(timeout, "InactiveNodesCleanupTimeout")?,
    };
    Ok(StandaloneContentModel {
        revision,
        used,
        unused,
        priorities,
        exchange_plan,
        settings,
    })
}

pub fn parse_client_application_interface_plaintext(
    bytes: &[u8],
) -> Result<ClientApplicationInterfaceModel, NativeError> {
    let native = parse_optional_bom(bytes)?;
    let [revision, top, bottom, left, unused, tail @ ..] =
        required_list(&native, "client-interface root")?
    else {
        return Err(shape("client-interface root"));
    };
    let mut tail = tail;
    exact_token(revision, "1", "client-interface revision")?;
    let top = area(top, "1")?;
    let bottom = area(bottom, "2")?;
    let left = area(left, "3")?;
    if !area(unused, "4")?.is_empty() {
        return Err(shape("unclassified fourth client-interface area"));
    }
    let mut panel_defs = Vec::new();
    let mut definitions = std::collections::BTreeSet::new();
    while let [kind, value, rest @ ..] = tail {
        let fields = required_list(value, "client-interface panel definition")?;
        let kind = required_token(kind, "client-interface panel-definition kind")?;
        let (id, standard, representation) = match (kind, fields) {
            (STANDARD_PANEL, [id, absent]) => {
                exact_token(absent, "0", "standard panel definition")?;
                (uuid(id, "panel-definition UUID")?, true, None)
            }
            (STANDARD_PANEL, [id, marker, representation]) => {
                exact_token(marker, "2", "standard panel representation marker")?;
                let representation =
                    match required_token(representation, "standard panel representation")? {
                        PANEL_PICTURE => PANEL_PICTURE,
                        PANEL_PICTURE_ON_LEFT_AND_TEXT => PANEL_PICTURE_ON_LEFT_AND_TEXT,
                        _ => return Err(shape("standard panel representation")),
                    };
                (
                    uuid(id, "panel-definition UUID")?,
                    true,
                    Some(representation),
                )
            }
            (CUSTOM_PANEL, [id, marker, empty]) => {
                exact_token(marker, "1", "custom panel-definition marker")?;
                if !required_text(empty, "custom panel-definition payload")?.is_empty() {
                    return Err(shape("unclassified custom panel-definition payload"));
                }
                (uuid(id, "panel-definition UUID")?, false, None)
            }
            _ => return Err(shape("client-interface panel definition")),
        };
        if standard != client_application_panel_def_is_standard(&id.to_string())
            || !definitions.insert(id)
        {
            return Err(shape("invalid or duplicate panel definition"));
        }
        panel_defs.push(ClientApplicationPanelDef {
            id,
            standard,
            representation,
        });
        tail = rest;
    }
    let [end] = tail else {
        return Err(shape("client-interface trailing fields"));
    };
    exact_token(end, "0", "client-interface terminator")?;
    Ok(ClientApplicationInterfaceModel {
        top,
        left,
        bottom,
        panel_defs,
    })
}

fn area(value: &NativeValue, code: &str) -> Result<Vec<ClientApplicationNode>, NativeError> {
    let [marker, area, children] = required_list(value, "client-interface area")? else {
        return Err(shape("client-interface area"));
    };
    exact_token(marker, "0", "client-interface area marker")?;
    if required_token(area, "client-interface area code")? != code {
        return Err(shape("client-interface area order/code"));
    }
    nodes(children)
}

fn nodes(value: &NativeValue) -> Result<Vec<ClientApplicationNode>, NativeError> {
    let [marker, count, pairs @ ..] = required_list(value, "client-interface nodes")? else {
        return Err(shape("client-interface nodes"));
    };
    exact_token(marker, "0", "client-interface nodes marker")?;
    let count = required_token(count, "client-interface child count")?
        .parse::<usize>()
        .map_err(|_| shape("client-interface child count"))?;
    if count.checked_mul(2) != Some(pairs.len()) {
        return Err(shape("client-interface child count"));
    }
    let mut result = Vec::new();
    for pair in pairs.chunks_exact(2) {
        let [kind, node] = pair else {
            unreachable!("exact pair");
        };
        let fields = required_list(node, "client-interface node")?;
        let node = match (required_token(kind, "client-interface node kind")?, fields) {
            (CLIENT_APPLICATION_GROUP_MARKER, [marker, id, reserved, children]) => {
                exact_token(marker, "0", "client-interface group marker")?;
                exact_token(reserved, "0", "client-interface group reserved field")?;
                ClientApplicationNode::Group {
                    id: uuid(id, "client-interface group UUID")?,
                    children: nodes(children)?,
                }
            }
            (CLIENT_APPLICATION_PANEL_MARKER, [marker, id, panel, revision, height]) => {
                exact_token(marker, "0", "client-interface panel marker")?;
                exact_token(revision, "2", "client-interface panel revision")?;
                let height = required_token(height, "client-interface panel height")?
                    .parse::<u32>()
                    .map_err(|_| shape("client-interface panel height"))?;
                ClientApplicationNode::Panel {
                    id: uuid(id, "client-interface panel identity")?,
                    uuid: uuid(panel, "client-interface panel UUID")?,
                    height,
                }
            }
            _ => return Err(shape("unknown client-interface node")),
        };
        result.push(node);
    }
    Ok(result)
}
