//! Typed inverses of the adjacent native interface-asset writers. Every
//! field is consumed; unknown records are never an opaque success.

use super::*;
use crate::compiler::bodies::command_interface::parse_visibility;
use crate::compiler::families::native::{
    exact_token, parse_optional_bom, required_list, required_text, required_token,
};
use ibcmd_1c_vocab::{HOME_PAGE_WORK_AREA_TEMPLATES, ONE_COLUMN_TEMPLATE};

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
fn counted<'a>(
    fields: &mut &'a [NativeValue],
    field: &'static str,
) -> Result<&'a [NativeValue], NativeError> {
    let (count, tail) = fields.split_first().ok_or_else(|| shape(field))?;
    let count = required_token(count, field)?
        .parse::<usize>()
        .map_err(|_| shape(field))?;
    if count > tail.len() {
        return Err(shape(field));
    }
    let (values, tail) = tail.split_at(count);
    *fields = tail;
    Ok(values)
}

pub fn parse_home_page_work_area_plaintext(
    bytes: &[u8],
) -> Result<HomePageWorkAreaModel, NativeError> {
    let native = parse_optional_bom(bytes)?;
    let [marker, template, tail @ ..] = required_list(&native, "home-page root")? else {
        return Err(shape("home-page root"));
    };
    let mut tail = tail;
    exact_token(marker, "1", "home-page revision")?;
    let code = required_token(template, "home-page template")?;
    let (template, name) = HOME_PAGE_WORK_AREA_TEMPLATES
        .iter()
        .find(|(stored, _)| *stored == code)
        .ok_or_else(|| shape("home-page template"))?;
    let left_column = counted(&mut tail, "home-page left count")?
        .iter()
        .map(home_item)
        .collect::<Result<Vec<_>, _>>()?;
    let right_column = counted(&mut tail, "home-page right count")?
        .iter()
        .map(home_item)
        .collect::<Result<Vec<_>, _>>()?;
    if *name == ONE_COLUMN_TEMPLATE && !right_column.is_empty() {
        return Err(shape("one-column home-page right column"));
    }
    let ma_command_interface_displays = match tail {
        [display] => match required_token(display, "home-page command-interface display")? {
            "0" => "0",
            "1" => "1",
            "2" => "2",
            _ => return Err(shape("home-page command-interface display")),
        },
        _ => return Err(shape("home-page command-interface display/tail")),
    };
    Ok(HomePageWorkAreaModel {
        template,
        left_column,
        right_column,
        ma_command_interface_displays,
    })
}

fn home_item(value: &NativeValue) -> Result<HomePageWorkAreaItem, NativeError> {
    let [marker, form, height, visibility] = required_list(value, "home-page item")? else {
        return Err(shape("home-page item"));
    };
    exact_token(marker, "0", "home-page item marker")?;
    let [marker, form] = required_list(form, "home-page form reference")? else {
        return Err(shape("home-page form reference"));
    };
    exact_token(marker, "0", "home-page form-reference marker")?;
    let form = uuid(form, "home-page form UUID")?;
    let height = required_token(height, "home-page height")?;
    if height.is_empty() || !height.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(shape("home-page height"));
    }
    let (common, values) =
        parse_visibility(visibility).map_err(|_| shape("home-page visibility"))?;
    Ok(HomePageWorkAreaItem {
        form,
        height: height.to_owned(),
        common,
        values,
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
    while let [kind, value, rest @ ..] = tail {
        let fields = required_list(value, "client-interface panel definition")?;
        let kind = required_token(kind, "client-interface panel-definition kind")?;
        let (id, standard, representation) = match (kind, fields) {
            ("2", [id, absent]) => {
                exact_token(absent, "0", "standard panel definition")?;
                (uuid(id, "panel-definition UUID")?, true, None)
            }
            ("2", [id, marker, representation]) => {
                exact_token(marker, "2", "standard panel representation marker")?;
                let representation =
                    match required_token(representation, "standard panel representation")? {
                        "0" => "0",
                        "4" => "4",
                        _ => return Err(shape("standard panel representation")),
                    };
                (
                    uuid(id, "panel-definition UUID")?,
                    true,
                    Some(representation),
                )
            }
            ("1", [id, marker, empty]) => {
                exact_token(marker, "1", "custom panel-definition marker")?;
                if !required_text(empty, "custom panel-definition payload")?.is_empty() {
                    return Err(shape("unclassified custom panel-definition payload"));
                }
                (uuid(id, "panel-definition UUID")?, false, None)
            }
            _ => return Err(shape("client-interface panel definition")),
        };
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
