//! Editor apply uses the existing own backend only. File databases return a
//! descriptor for an explicit editor-side native operation; the server never
//! discovers or executes a platform tool.
use super::*;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct ApplyParams {
    infobase: String,
    mode: String,
    #[serde(default)]
    confirm: bool,
    /// Existing backend recovery artifacts must remain available for inspection.
    recovery_dir: PathBuf,
    /// Optional structural restructure class (`"s1"`) for exclusive apply.
    #[serde(default)]
    allow_restructure: Option<String>,
    /// Operator consent that a SQL Server backup already exists (required for S1 restructure unless `recoveryBackup` is given).
    #[serde(default)]
    i_have_a_backup: bool,
    /// Absolute SQL Server backup path for `BACKUP DATABASE ... WITH COPY_ONLY` before structural S1 restructure.
    #[serde(default)]
    recovery_backup: Option<PathBuf>,
    /// Exclusivity mode for exclusive apply: `"sql"` (default) or `"assumed"`.
    #[serde(default)]
    exclusivity: Option<String>,
}

impl State {
    pub(super) fn prepare_apply(&mut self, params: InfobaseParams) -> Result<Value, RpcError> {
        let session = self.session(&params.infobase)?;
        match session.configuration.source() {
            ConfigSource::FileDb(path) => {
                if !path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.eq_ignore_ascii_case("1Cv8.1CD"))
                {
                    return Err(RpcError::invalid_params(
                        "native apply requires a standard 1Cv8.1CD database filename",
                    ));
                }
                Ok(json!({
                    "backend": "external-native", "modes": ["exclusive"],
                    "dbPath": path.parent(), "platform": session.entry.platform,
                    "warning": "Close all sessions and retain a backup. Native cancellation can leave an uncertain outcome; inspect pending state before retrying."
                }))
            }
            ConfigSource::Database { .. } => {
                crate::dropin::apply::profile_of(session.configuration.platform())
                    .map_err(failure)?;
                Ok(json!({
                    "backend": "own",
                    "modes": ["exclusive", "dynamic"],
                    "restructureModes": ["s1"],
                    "backupRequiredForRestructure": true,
                    "warning": "Exclusive access is required for exclusive mode; dynamic mode publishes eligible online updates. Structural S1 changes require allowRestructure: \"s1\" and explicit backup consent (iHaveABackup: true or recoveryBackup). Cancellation after SQL starts cannot guarantee rollback; inspect pending state before retrying."
                }))
            }
            _ => Err(offline("config/apply", session)),
        }
    }

    pub(super) fn apply_config(&mut self, params: ApplyParams) -> Result<Value, RpcError> {
        let dynamic = match params.mode.as_str() {
            "exclusive" => false,
            "dynamic" => true,
            _ => {
                return Err(RpcError::invalid_params(
                    "mode must be \"exclusive\" or \"dynamic\"",
                ));
            }
        };
        if !params.confirm {
            return Err(RpcError::new(
                codes::CONFIRMATION_REQUIRED,
                "explicit apply consent is required",
            ));
        }
        if !params.recovery_dir.is_absolute() {
            return Err(RpcError::invalid_params("recoveryDir must be absolute"));
        }
        let allow_restructure = match params.allow_restructure.as_deref() {
            None => None,
            Some(mode) if mode.eq_ignore_ascii_case("s1") => {
                if dynamic {
                    return Err(RpcError::invalid_params(
                        "allowRestructure requires exclusive mode",
                    ));
                }
                Some(crate::mssql_config_apply::AllowRestructure::S1)
            }
            Some(_) => {
                return Err(RpcError::invalid_params(
                    "allowRestructure only supports \"s1\"",
                ));
            }
        };
        let backup = match (params.i_have_a_backup, params.recovery_backup) {
            (true, Some(_)) => {
                return Err(RpcError::invalid_params(
                    "specify either iHaveABackup or recoveryBackup, not both",
                ));
            }
            (false, Some(path)) => {
                if !is_sql_host_absolute_path(&path) {
                    return Err(RpcError::invalid_params("recoveryBackup must be absolute"));
                }
                crate::mssql_config_apply::BackupPolicy::File(path)
            }
            (true, None) => crate::mssql_config_apply::BackupPolicy::Acknowledged,
            (false, None) => crate::mssql_config_apply::BackupPolicy::None,
        };
        let exclusivity = match params.exclusivity.as_deref() {
            None | Some("sql") => crate::mssql_config_apply::Exclusivity::SqlSessions,
            Some("assumed") => crate::mssql_config_apply::Exclusivity::Assumed,
            Some(_) => {
                return Err(RpcError::invalid_params(
                    "exclusivity must be \"sql\" or \"assumed\"",
                ));
            }
        };
        let output = self.output.clone();
        let restructure_limit =
            crate::restructure::size_guard::resolve_limit(&self.settings, None, None)
                .map_err(failure)?;
        let session = self.session(&params.infobase)?;
        let ConfigSource::Database { sql, database } = session.configuration.source() else {
            if dynamic {
                return Err(RpcError::invalid_params(
                    "dynamic apply requires an MSSQL database connection",
                ));
            }
            return Err(offline(
                "config/apply (use the explicit external-native editor route for file-db)",
                session,
            ));
        };
        let profile =
            crate::dropin::apply::profile_of(session.configuration.platform()).map_err(failure)?;
        let mut options = crate::mssql_config_apply::ConfigApplyOptions::new(
            database,
            profile,
            crate::restructure::extensions::read_adoptions,
            &crate::mssql_dump::StoredActivationRows,
        );
        options.recovery_dir = Some(params.recovery_dir.join(uuid::Uuid::new_v4().to_string()));
        // Never prune operator artifacts from this editor operation.
        options.recovery_keep = 0;
        options.allow_restructure = allow_restructure;
        options.backup = backup;
        options.exclusivity = exclusivity;
        options.restructure_limit = restructure_limit;
        crate::cancel::check().map_err(|e| failure(e.into()))?;
        let mode_label = if dynamic { "dynamic" } else { "exclusive" };
        output.log("info", format!("config/apply: {mode_label} apply started"));
        let report = objects::exclusive(|| {
            crate::cancel::check()?;
            if dynamic {
                crate::mssql_config_apply::dynamic::apply_dynamic(sql, &options)
            } else {
                crate::mssql_config_apply::apply_staged_configuration(sql, &options)
            }
        })
        .map_err(failure)?;
        // Do not turn a successful publication into a cancellation afterwards.
        self.import_plans.clear();
        self.extension_import_plans.clear();
        output.log(
            "info",
            format!("config/apply: {mode_label} apply completed"),
        );
        Ok(json!({"backend": "own", "report": report}))
    }
}

/// Validates SQL Server host backup paths independently of the editor-server host OS
/// (Unix absolute `/...`, Windows drive `C:\...` / `C:/...`, or UNC `\\server\share...`).
fn is_sql_host_absolute_path(path: &std::path::Path) -> bool {
    let Some(raw) = path.to_str() else {
        return path.is_absolute();
    };
    if raw.starts_with('/') || raw.starts_with("\\\\") {
        return true;
    }
    let bytes = raw.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/')
}
