//! Base-free serializers for the configuration's interface assets that sit
//! beside its command interfaces: `Ext/HomePageWorkArea.xml` (row `.8`),
//! `Ext/ClientApplicationInterface.xml` (row `.b`) and
//! `Ext/StandaloneConfigurationContent.bin` (row `.f`).
//!
//! Each is the inverse of the exporter's reader for the same row
//! (`parse_home_page_work_area_text`, `parse_client_application_interface_text`
//! and `extract_standalone_content_xml`), laid out the way the platform lays out
//! its own plain text.

use ibcmd_core::identity::ObjectUuid;
use ibcmd_format_schema::command_interface::{CUSTOM_PANEL, STANDARD_PANEL};
pub use ibcmd_schema::source_asset_storage_facts::{
    DataExchangeSettings, StandaloneContentRevision, StandalonePriority,
};

mod read;
pub use read::{parse_client_application_interface_plaintext, parse_standalone_content_plaintext};

use crate::compiler::bodies::command_interface::{VisibilityValue, native_visibility};
use crate::compiler::families::native::{
    NativeError, NativeValue, platform_list, serialize, text, token,
};

const NIL_UUID: &str = "00000000-0000-0000-0000-000000000000";

/// `{1,<template>,<left count>,<items>,<right count>,<items>,<displays>}`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HomePageWorkAreaModel {
    /// The stored template code: `0` OneColumn (its items in the left
    /// column), `1` TwoColumnsEqualWidth, `2` TwoColumnsVariableWidth.
    pub template: &'static str,
    pub left_column: Vec<HomePageWorkAreaItem>,
    pub right_column: Vec<HomePageWorkAreaItem>,
    /// `MACommandInterfaceDisplays`: `0` Top, `1` Bottom, `2` None (the
    /// element absent).
    pub ma_command_interface_displays: &'static str,
}

/// `{0,{0,<form uuid>},<height>,<visibility>}`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HomePageWorkAreaItem {
    pub form: ObjectUuid,
    /// The height exactly as the source spells it: a non-negative integer.
    pub height: String,
    pub common: bool,
    pub values: Vec<VisibilityValue>,
}

pub fn home_page_work_area_plaintext(
    model: &HomePageWorkAreaModel,
) -> Result<Vec<u8>, NativeError> {
    let mut fields = vec![token("1"), token(model.template)];
    for column in [&model.left_column, &model.right_column] {
        fields.push(token(column.len().to_string()));
        for item in column {
            fields.push(platform_list(vec![
                token("0"),
                platform_list(vec![token("0"), token(item.form.to_string())]),
                token(item.height.clone()),
                native_visibility(item.common, &item.values),
            ]));
        }
    }
    // `2` (None) unless the source names a placement (fixtures `home_page`).
    fields.push(token(model.ma_command_interface_displays));
    serialize(&platform_list(fields))
}

/// The platform's own class ids for the two kinds of node an area holds,
/// written before each node. Constant over every stored record of both
/// corpora; the exporter skips them.
pub(crate) const CLIENT_APPLICATION_GROUP_MARKER: &str = "f1d2a809-46ac-46ab-8b37-b2135ac5b323";
pub(crate) const CLIENT_APPLICATION_PANEL_MARKER: &str = "8b252cb5-d895-4c40-8ccb-581ce795fb80";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClientApplicationInterfaceModel {
    pub top: Vec<ClientApplicationNode>,
    pub left: Vec<ClientApplicationNode>,
    pub bottom: Vec<ClientApplicationNode>,
    pub panel_defs: Vec<ClientApplicationPanelDef>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ClientApplicationNode {
    /// `{0,<id>,0,{0,<count>,<marker>,<child>,…}}`.
    Group {
        id: ObjectUuid,
        children: Vec<ClientApplicationNode>,
    },
    /// `{0,<id>,<panel uuid>,2,<height>}`; zero is the default height.
    Panel {
        id: ObjectUuid,
        uuid: ObjectUuid,
        height: u32,
    },
}

/// One `<panelDef>`: `2,{<id>,0}` for one of the platform's standard
/// definitions, `1,{<id>,1,""}` for any other.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClientApplicationPanelDef {
    pub id: ObjectUuid,
    pub standard: bool,
    /// The stored representation code of a standard panel that states an
    /// `<spr>`: `0` `Picture`, `4` `PictureOnLeftAndText`.
    pub representation: Option<&'static str>,
}

pub fn client_application_interface_plaintext(
    model: &ClientApplicationInterfaceModel,
) -> Result<Vec<u8>, NativeError> {
    let mut fields = vec![token("1")];
    // Areas are stored in code order: 1 top, 2 bottom, 3 left, 4 (never
    // populated on the stand).
    for (code, nodes) in [
        ("1", model.top.as_slice()),
        ("2", model.bottom.as_slice()),
        ("3", model.left.as_slice()),
        ("4", &[][..]),
    ] {
        fields.push(platform_list(vec![
            token("0"),
            token(code),
            client_application_children(nodes),
        ]));
    }
    for panel_def in &model.panel_defs {
        if panel_def.standard {
            fields.push(token(STANDARD_PANEL));
            let mut members = vec![token(panel_def.id.to_string())];
            match panel_def.representation {
                Some(code) => {
                    members.push(token("2"));
                    members.push(token(code));
                }
                None => members.push(token("0")),
            }
            fields.push(platform_list(members));
        } else {
            fields.push(token(CUSTOM_PANEL));
            fields.push(platform_list(vec![
                token(panel_def.id.to_string()),
                token("1"),
                text(""),
            ]));
        }
    }
    fields.push(token("0"));
    serialize(&platform_list(fields))
}

fn client_application_children(nodes: &[ClientApplicationNode]) -> NativeValue {
    let mut fields = vec![token("0"), token(nodes.len().to_string())];
    for node in nodes {
        match node {
            ClientApplicationNode::Group { id, children } => {
                fields.push(token(CLIENT_APPLICATION_GROUP_MARKER));
                fields.push(platform_list(vec![
                    token("0"),
                    token(id.to_string()),
                    token("0"),
                    client_application_children(children),
                ]));
            }
            ClientApplicationNode::Panel { id, uuid, height } => {
                fields.push(token(CLIENT_APPLICATION_PANEL_MARKER));
                fields.push(platform_list(vec![
                    token("0"),
                    token(id.to_string()),
                    token(uuid.to_string()),
                    token("2"),
                    token(height.to_string()),
                ]));
            }
        }
    }
    platform_list(fields)
}

/// Both revisions carry three counted lists followed by settings, even
/// when every list is empty. A record ending after the used list is truncated.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StandaloneContentModel {
    pub revision: StandaloneContentRevision,
    pub used: Vec<ObjectUuid>,
    pub unused: Vec<ObjectUuid>,
    pub priorities: Vec<(ObjectUuid, StandalonePriority)>,
    pub exchange_plan: Option<ObjectUuid>,
    pub settings: DataExchangeSettings,
}

pub fn standalone_content_plaintext(
    model: &StandaloneContentModel,
) -> Result<Vec<u8>, NativeError> {
    let v3 = model.revision == StandaloneContentRevision::V3;
    let mut fields = vec![
        token(if v3 { "3" } else { "2" }),
        token(model.used.len().to_string()),
    ];
    fields.extend(model.used.iter().map(|uuid| token(uuid.to_string())));
    fields.push(token(model.unused.len().to_string()));
    fields.extend(model.unused.iter().map(|uuid| token(uuid.to_string())));
    fields.push(token(model.priorities.len().to_string()));
    for (uuid, priority) in &model.priorities {
        fields.push(token(uuid.to_string()));
        fields.push(token(priority.code()));
    }
    // The timeout follows the reserved zero on all three builds.
    let settings = &model.settings;
    fields.extend([
        token(
            model
                .exchange_plan
                .map_or_else(|| NIL_UUID.to_owned(), |id| id.to_string()),
        ),
        token(u8::from(settings.exchange_on_change_data).to_string()),
        token(settings.exchange_period.to_string()),
        token(settings.transaction_count.to_string()),
        token("0"),
        token(settings.inactive_nodes_cleanup_timeout.to_string()),
    ]);
    if v3 {
        fields.push(token("0"));
    }
    serialize(&platform_list(fields))
}
