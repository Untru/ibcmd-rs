//! Editor and agent RPC operations for configuration extensions:
//! `extensions/list`, `extensions/export`, `extensions/import/prepare`,
//! `extensions/import`, `extensions/apply/prepare`, and `extensions/apply`.
//!
//! All operations reuse the direct SQL Server / FileDb extension storage
//! engines (`dropin::extension_query`, `mssql_extension_export`,
//! `dropin::extension_bundle_import`) in the same session as main
//! configuration operations, preserving the session's `trust_server_certificate`
//! setting and operator filesystem boundaries.

use super::*;
use crate::cli::{MssqlDumpExtensionArgs, MssqlExtensionImage};
use crate::dropin::{
    Common, LoadRequest, extension_bundle::validate_name, extension_bundle_import, extension_query,
    parse::ImportAllExtensionsRequest,
};
use sha2::{Digest, Sha256};
use std::path::Path;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct ExtensionExportParams {
    infobase: String,
    extension: String,
    target_dir: PathBuf,
    #[serde(default)]
    overwrite: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct ExtensionImportPrepareParams {
    infobase: String,
    #[serde(default)]
    extension: Option<String>,
    #[serde(default)]
    source_dir: Option<PathBuf>,
    #[serde(default)]
    cfe_path: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct ExtensionImportParams {
    infobase: String,
    plan: String,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct ExtensionNameParams {
    infobase: String,
    extension: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct ExtensionApplyParams {
    infobase: String,
    extension: String,
    #[serde(default)]
    confirm: bool,
}

pub(super) enum ExtensionImportSource {
    Cfe { extension: String, path: PathBuf },
    Bundle { dir: PathBuf },
    SingleDir { extension: String, dir: PathBuf },
}

pub(super) struct PreparedExtensionImport {
    source: ExtensionImportSource,
    fingerprints: Vec<(String, [u8; 32])>,
}

fn validate_extension_name(name: &str) -> Result<(), RpcError> {
    validate_name(name).map_err(|error| RpcError::invalid_params(format!("{error:#}")))
}

fn session_common(session: &Session, extension: Option<String>) -> Result<Common, RpcError> {
    let mut common = Common {
        platform: Some(session.configuration.platform()),
        extension,
        trust_server_certificate: session.entry.trust_server_certificate,
        ..Common::default()
    };
    match session.configuration.source() {
        ConfigSource::Database { database, .. } => {
            common.dbms = Some("MSSQLServer".to_owned());
            common.db_server = Some(session.server.clone());
            common.db_name = Some(database.clone());
            common.db_user = session.login.user.clone();
            common.db_pwd = session
                .login
                .password
                .as_ref()
                .map(|secret| secret.expose().to_owned());
            Ok(common)
        }
        ConfigSource::FileDb(path) => {
            common.db_path = Some(path.clone());
            Ok(common)
        }
        ConfigSource::RowsDir(_) => Err(offline("extensions", session)),
    }
}

fn hash_single_file(path: &Path) -> anyhow::Result<Vec<(String, [u8; 32])>> {
    let bytes = std::fs::read(path)?;
    let digest: [u8; 32] = Sha256::digest(&bytes).into();
    let label = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("extension.cfe")
        .to_owned();
    Ok(vec![(label, digest)])
}

fn hash_directory(dir: &Path) -> anyhow::Result<(Vec<String>, Vec<(String, [u8; 32])>)> {
    let files: Vec<String> = crate::load::relative_files(dir)?.into_iter().collect();
    let fingerprints = hash_source_files(dir, &files)?;
    Ok((files, fingerprints))
}

fn verify_extension_source_unchanged(plan: &PreparedExtensionImport) -> anyhow::Result<()> {
    let current = match &plan.source {
        ExtensionImportSource::Cfe { path, .. } => hash_single_file(path)?,
        ExtensionImportSource::Bundle { dir } | ExtensionImportSource::SingleDir { dir, .. } => {
            hash_directory(dir)?.1
        }
    };
    anyhow::ensure!(
        current == plan.fingerprints,
        "extension source changed since extensions/import/prepare; prepare again before importing"
    );
    Ok(())
}

struct ScratchBundle(PathBuf);
impl ScratchBundle {
    fn create(extension: &str, source_dir: &Path) -> anyhow::Result<Self> {
        let root = std::env::temp_dir().join(format!("ibcmd-ext-rpc-{}", uuid::Uuid::new_v4()));
        let dest = root.join(extension);
        std::fs::create_dir_all(&dest)?;
        let bundle = Self(root);
        copy_tree(source_dir, &dest)?;
        Ok(bundle)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for ScratchBundle {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn copy_tree(src: &Path, dst: &Path) -> anyhow::Result<()> {
    for entry in std::fs::read_dir(src)? {
        crate::cancel::check()?;
        let entry = entry?;
        let from = entry.path();
        let meta = std::fs::symlink_metadata(&from)?;
        anyhow::ensure!(
            !meta.file_type().is_symlink(),
            "extension source may not contain symlinks: {}",
            from.display()
        );
        let to = dst.join(entry.file_name());
        if meta.is_dir() {
            std::fs::create_dir_all(&to)?;
            copy_tree(&from, &to)?;
        } else {
            anyhow::ensure!(
                meta.is_file(),
                "extension source contains non-regular file: {}",
                from.display()
            );
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

impl State {
    pub(super) fn list_extensions(&mut self, params: InfobaseParams) -> Result<Value, RpcError> {
        let session = self.session(&params.infobase)?;
        let common = session_common(session, None)?;
        let entries = extension_query::read(&common).map_err(failure)?;
        let extensions: Vec<Value> = entries.iter().map(|entry| entry.to_json()).collect();
        Ok(json!({ "extensions": extensions }))
    }

    pub(super) fn export_extension(
        &mut self,
        params: ExtensionExportParams,
    ) -> Result<Value, RpcError> {
        validate_extension_name(&params.extension)?;
        let session = self.session(&params.infobase)?;
        let ConfigSource::Database { database, .. } = session.configuration.source() else {
            return Err(offline("extensions/export", session));
        };
        let platform = session.configuration.platform();
        let args = MssqlDumpExtensionArgs {
            sqlcmd: None,
            bcp_executable: None,
            server: session.server.clone(),
            sql_user: session.login.user.clone(),
            sql_pwd: session
                .login
                .password
                .as_ref()
                .map(|secret| secret.expose().to_owned()),
            sql_pwd_env: crate::settings::ENV_DB_PASSWORD.to_owned(),
            sqlcmd_trust_cert: session.entry.trust_server_certificate,
            database: database.clone(),
            extension: Some(params.extension),
            all_extensions: false,
            output_dir: params.target_dir,
            overwrite: params.overwrite,
            image: MssqlExtensionImage::Auto,
            platform: Some(platform),
            source_version: platform.xml_version(),
        };
        let report = objects::exclusive(|| crate::mssql_extension_export::dump_extensions(&args))
            .map_err(failure)?;
        Ok(json!({ "report": report }))
    }

    pub(super) fn prepare_extension_import(
        &mut self,
        params: ExtensionImportPrepareParams,
    ) -> Result<Value, RpcError> {
        if let Some(name) = params.extension.as_deref() {
            validate_extension_name(name)?;
        }
        let session = self.session(&params.infobase)?;
        let backend = match session.configuration.source() {
            ConfigSource::Database { .. } => "mssql-extension-stage",
            ConfigSource::FileDb(_) => "file-db-extension-stage",
            ConfigSource::RowsDir(_) => return Err(offline("extensions/import/prepare", session)),
        };

        let (source, source_kind, files, fingerprints, target_extension) =
            match (params.cfe_path, params.source_dir) {
                (Some(_), Some(_)) => {
                    return Err(RpcError::invalid_params(
                        "specify either cfePath or sourceDir, not both",
                    ));
                }
                (None, None) => {
                    return Err(RpcError::invalid_params(
                        "specify either cfePath or sourceDir",
                    ));
                }
                (Some(path), None) => {
                    let extension = params.extension.ok_or_else(|| {
                        RpcError::invalid_params("extension is required when importing a .cfe file")
                    })?;
                    if !path.is_file() {
                        return Err(RpcError::invalid_params(format!(
                            "cfePath is not an existing file: {}",
                            path.display()
                        )));
                    }
                    let fingerprints = hash_single_file(&path).map_err(failure)?;
                    let files = fingerprints.iter().map(|(f, _)| f.clone()).collect();
                    (
                        ExtensionImportSource::Cfe {
                            extension: extension.clone(),
                            path,
                        },
                        "cfe",
                        files,
                        fingerprints,
                        Some(extension),
                    )
                }
                (None, Some(dir)) => {
                    if !dir.is_dir() {
                        return Err(RpcError::invalid_params(format!(
                            "sourceDir is not an existing directory: {}",
                            dir.display()
                        )));
                    }
                    let (files, fingerprints) = hash_directory(&dir).map_err(failure)?;
                    if dir.join("Configuration.xml").is_file() {
                        let extension = params.extension.ok_or_else(|| {
                        RpcError::invalid_params(
                            "extension is required when sourceDir is a single extension directory",
                        )
                    })?;
                        (
                            ExtensionImportSource::SingleDir {
                                extension: extension.clone(),
                                dir,
                            },
                            "source",
                            files,
                            fingerprints,
                            Some(extension),
                        )
                    } else {
                        if files.is_empty() {
                            return Err(RpcError::invalid_params(
                                "extension sourceDir contains no files",
                            ));
                        }
                        (
                            ExtensionImportSource::Bundle { dir },
                            "bundle",
                            files,
                            fingerprints,
                            params.extension,
                        )
                    }
                }
            };

        let token = uuid::Uuid::new_v4().to_string();
        let preflight = json!({
            "backend": backend,
            "extension": target_extension,
            "sourceKind": source_kind,
            "files": files,
            "ready": true,
        });
        self.extension_import_plans
            .retain(|_, (id, _, _)| id != &params.infobase);
        if self.extension_import_plans.len() >= 4 {
            self.extension_import_plans.clear();
        }
        self.extension_import_plans.insert(
            token.clone(),
            (
                params.infobase,
                self.connection_epoch,
                PreparedExtensionImport {
                    source,
                    fingerprints,
                },
            ),
        );
        Ok(json!({ "plan": token, "preflight": preflight }))
    }

    pub(super) fn import_extension(
        &mut self,
        params: ExtensionImportParams,
    ) -> Result<Value, RpcError> {
        if !params.confirm {
            return Err(RpcError::new(
                codes::CONFIRMATION_REQUIRED,
                "confirm the prepared extension import before publication",
            ));
        }
        let (id, epoch, plan) = self
            .extension_import_plans
            .remove(&params.plan)
            .ok_or_else(|| {
                RpcError::invalid_params("extension import preflight expired; prepare again")
            })?;
        if id != params.infobase || epoch != self.connection_epoch {
            return Err(RpcError::invalid_params(
                "connection changed since extension preflight; prepare again",
            ));
        }
        verify_extension_source_unchanged(&plan).map_err(failure)?;
        let session = self.session(&params.infobase)?;
        let report = match plan.source {
            ExtensionImportSource::Cfe { extension, path } => {
                let common = session_common(session, Some(extension))?;
                let request = LoadRequest {
                    common,
                    path: path.into_os_string(),
                };
                extension_bundle_import::load(&request).map_err(failure)?
            }
            ExtensionImportSource::Bundle { dir } => {
                let common = session_common(session, None)?;
                let request = ImportAllExtensionsRequest { common, path: dir };
                extension_bundle_import::import(&request).map_err(failure)?
            }
            ExtensionImportSource::SingleDir { extension, dir } => {
                let common = session_common(session, None)?;
                let scratch = ScratchBundle::create(&extension, &dir).map_err(failure)?;
                let request = ImportAllExtensionsRequest {
                    common,
                    path: scratch.path().to_path_buf(),
                };
                extension_bundle_import::import(&request).map_err(failure)?
            }
        };
        Ok(json!({ "report": report }))
    }

    pub(super) fn prepare_extension_apply(
        &mut self,
        params: ExtensionNameParams,
    ) -> Result<Value, RpcError> {
        validate_extension_name(&params.extension)?;
        let session = self.session(&params.infobase)?;
        let common = session_common(session, Some(params.extension.clone()))?;
        let entries = extension_query::read(&common).map_err(failure)?;
        let entry = entries
            .iter()
            .find(|item| item.name() == params.extension)
            .ok_or_else(|| {
                RpcError::new(
                    codes::UNKNOWN_OBJECT,
                    format!(
                        "extension '{}' is not registered in infobase",
                        params.extension
                    ),
                )
            })?;
        Ok(json!({
            "backend": "own",
            "extension": entry.to_json(),
            "modes": ["exclusive"],
            "warning": "Exclusive access is required to activate staged extension content. Cancellation after database writes start cannot guarantee rollback; inspect extension status before retrying.",
        }))
    }

    pub(super) fn apply_extension(
        &mut self,
        params: ExtensionApplyParams,
    ) -> Result<Value, RpcError> {
        validate_extension_name(&params.extension)?;
        if !params.confirm {
            return Err(RpcError::new(
                codes::CONFIRMATION_REQUIRED,
                "explicit extension apply consent is required",
            ));
        }
        let output = self.output.clone();
        let session = self.session(&params.infobase)?;
        let common = session_common(session, Some(params.extension.clone()))?;
        crate::cancel::check().map_err(|e| failure(e.into()))?;
        output.log(
            "info",
            format!(
                "extensions/apply: activating extension {}",
                params.extension
            ),
        );
        let report = extension_bundle_import::activation::apply_direct(&common).map_err(failure)?;
        self.import_plans.clear();
        self.extension_import_plans.clear();
        output.log(
            "info",
            format!("extensions/apply: extension {} completed", params.extension),
        );
        Ok(json!({ "backend": "own", "report": report }))
    }
}
