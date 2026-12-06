//! Declared Configuration interface assets, retained after complete typed admission.

use anyhow::{Result, ensure};
use ibcmd_compiler_families::compiler::{
    bodies::{
        command_interface::parse_command_interface_plaintext,
        interface_assets::{
            parse_client_application_interface_plaintext, parse_home_page_work_area_plaintext,
        },
    },
    families::assets::SourceAssetRole,
};
use ibcmd_restructure::configuration_service::inflate_complete_row;
use std::collections::BTreeSet;

pub fn handles(role: SourceAssetRole) -> bool {
    matches!(
        role,
        SourceAssetRole::HomePageWorkArea
            | SourceAssetRole::ClientApplicationInterface
            | SourceAssetRole::CommandInterface
            | SourceAssetRole::MainSectionCommandInterface
    )
}

pub fn validate(role: SourceAssetRole, bytes: &[u8], forms: &BTreeSet<&str>) -> Result<()> {
    let plain = inflate_complete_row(bytes)?;
    match role {
        SourceAssetRole::HomePageWorkArea => {
            let model = parse_home_page_work_area_plaintext(&plain)?;
            for item in model.left_column.iter().chain(&model.right_column) {
                ensure!(
                    forms.contains(item.form.to_string().as_str()),
                    "home-page asset references a form without an admitted descriptor/bundle"
                );
            }
        }
        SourceAssetRole::ClientApplicationInterface => {
            parse_client_application_interface_plaintext(&plain)?;
        }
        SourceAssetRole::CommandInterface | SourceAssetRole::MainSectionCommandInterface => {
            parse_command_interface_plaintext(&plain)?;
        }
        _ => anyhow::bail!("asset role has no initial interface admission"),
    }
    Ok(())
}
