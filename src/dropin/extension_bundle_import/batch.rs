//! One protected, all-member XML proposal. Each own compiler process is
//! isolated, while all candidates share one captured immutable main context.
use super::*;
use crate::{
    dropin::{
        extension_bundle::UnboundBundleTree,
        extension_save::{archive_rows, write_worker_base},
        parse::ImportAllExtensionsRequest,
    },
    load::{
        cfe_worker::{TreeStamp, tree_stamp},
        reference_index_wire,
    },
};
use ibcmd_mssql_extensions::extension_bundle_stage::{BundleMemberCapture, validate_bundle_name};
use std::{
    io::Write,
    process::{Child, Command, ExitStatus, Stdio},
    time::Duration,
};

struct BundleSource {
    root: PathBuf,
    guard: File,
    stamp: TreeStamp,
    names: Vec<String>,
}

fn names(root: &Path) -> Result<Vec<String>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(root)? {
        crate::cancel::check()?;
        let entry = entry?;
        validate_unlinked_path(&entry.path())?;
        ensure!(
            entry.file_type()?.is_dir(),
            "bundle root may contain only extension directories"
        );
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("non-UTF8 extension directory name"))?;
        validate_bundle_name(&name)?;
        found.push(name);
    }
    found.sort_unstable();
    Ok(found)
}

impl BundleSource {
    fn open(path: &Path) -> Result<Self> {
        let root = std::path::absolute(path)?;
        validate_unlinked_path(&root)?;
        ensure!(
            fs::symlink_metadata(&root)?.is_dir(),
            "extension bundle input is not a directory"
        );
        let guard = open_parent_guard(&root)?;
        let stamp = tree_stamp(&root)?;
        let names = names(&root)?;
        let result = Self {
            root,
            guard,
            stamp,
            names,
        };
        result.verify()?;
        Ok(result)
    }
    fn verify(&self) -> Result<()> {
        validate_unlinked_path(&self.root)?;
        ensure!(
            file_identity(&open_parent_guard(&self.root)?)? == file_identity(&self.guard)?,
            "extension source bundle root identity changed"
        );
        ensure!(
            names(&self.root)? == self.names && tree_stamp(&self.root)? == self.stamp,
            "extension source bundle changed after admission"
        );
        crate::cancel::check()?;
        Ok(())
    }

    fn profile(&self, config: &crate::infobase::ConnectionConfig) -> Result<Profile> {
        let mut profile = None;
        for name in &self.names {
            let path = self.root.join(name).join("Configuration.xml");
            let mut input = SourceFile::open(&path)?;
            let mut bytes = Vec::new();
            bytes.try_reserve_exact(usize::try_from(input.len)?)?;
            let mut buffer = [0u8; 65536];
            loop {
                crate::cancel::check()?;
                let count = input.file.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                bytes.try_reserve(count)?;
                bytes.extend_from_slice(&buffer[..count]);
            }
            input.verify()?;
            let xml = ibcmd_xml::XmlReader::from_slice(&bytes)?;
            let root = xml.root();
            ensure!(
                root.name().raw() == "MetaDataObject",
                "invalid extension root {name}"
            );
            let mut versions = root.attributes().iter().filter_map(|attribute| {
                if let ibcmd_xml::AttributeKind::Ordinary(key) = attribute.kind()
                    && key.prefix().is_none()
                    && key.local() == "version"
                {
                    Some(attribute.value())
                } else {
                    None
                }
            });
            let version = versions.next().context("extension XML version missing")?;
            ensure!(versions.next().is_none(), "ambiguous extension XML version");
            let child = Profile::ALL
                .into_iter()
                .find(|profile| profile.xml_dialect() == version)
                .context("unclassified extension XML dialect")?;
            ensure!(
                profile.is_none_or(|prior| prior == child),
                "mixed extension bundle XML dialects"
            );
            profile = Some(child);
        }
        if let Some(profile) = profile {
            Ok(profile)
        } else {
            ensure!(
                config.xml_version_given,
                "empty bundle requires an explicit target platform or XML dialect"
            );
            match config.legacy_source_version()? {
                Version::V2_20 => Ok(Profile::V8327),
                Version::V2_21 => Ok(Profile::V851529),
            }
        }
    }
}

fn exact_build(profile: Profile) -> &'static str {
    match profile {
        Profile::V8327 => "8.3.27.2214",
        Profile::V851529 => "8.5.1.1529",
    }
}

struct Worker(Option<Child>);

impl Worker {
    fn join(&mut self) -> Result<ExitStatus> {
        let child = self.0.as_mut().context("worker already joined")?;
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    self.0 = None;
                    return Ok(status);
                }
                Ok(None) => {}
                Err(error) => {
                    let _ = child.kill();
                    child.wait().context(UnboundBundleTree)?;
                    self.0 = None;
                    return Err(error.into());
                }
            }
            if let Err(cancelled) = crate::cancel::check() {
                let _ = child.kill();
                child.wait().context(UnboundBundleTree)?;
                self.0 = None;
                return Err(cancelled.into());
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn tail(file: &mut File) -> Result<String> {
    let len = file.metadata()?.len();
    file.seek(SeekFrom::Start(len.saturating_sub(8192)))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn own_compile(
    executable: &mut SourceFile,
    context: &Path,
    digest: &str,
    profile: Profile,
    edited: &Path,
    member: &BundleMemberCapture,
    active_root: CasHash,
    active_manifest: &CasManifest,
    temporary: Option<&Path>,
) -> Result<BundleChild> {
    // Do not retain one copy of the CFE per extension until the end.
    with_private_payload(temporary, |scratch| {
        let base = scratch.join("active.cfe");
        let candidate = scratch.join("candidate.cfe");
        let mut stdout = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(scratch.join("worker.stdout"))?;
        let mut stderr = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(scratch.join("worker.stderr"))?;
        let mut rows = Vec::new();
        rows.try_reserve_exact(member.active_rows.len())?;
        for row in &member.active_rows {
            rows.push(CasStorageRow::new(row.hash, copy_bytes(&row.packed)?));
        }
        write_worker_base(
            archive_rows(active_root, rows, Some(source_version(profile)))?,
            &base,
        )?;
        let mut base_custody = SourceFile::open(&base)?;
        base_custody.verify()?;
        executable.verify()?;
        let mut command = Command::new(&executable.path);
        // The isolated compiler needs no target settings, passwords, PATH or
        // platform variables. Preserve only OS runtime essentials.
        command.env_clear();
        for key in ["SystemRoot", "WINDIR", "SYSTEMDRIVE"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        command
            .env("PATH", "")
            .env("TEMP", scratch)
            .env("TMP", scratch);
        let mut worker = Worker(Some(
            command
                .arg("cf")
                .arg("load")
                .arg(edited)
                .arg(&candidate)
                .arg("--base")
                .arg(&base)
                .arg("--platform")
                .arg(exact_build(profile))
                .arg("--base-index-context")
                .arg(context)
                .arg("--base-index-sha256")
                .arg(digest)
                .current_dir(scratch)
                .stdin(Stdio::null())
                .stdout(Stdio::from(stdout.try_clone()?))
                .stderr(Stdio::from(stderr.try_clone()?))
                .spawn()
                .context("unable to launch own offline CFE compiler")?,
        ));
        let status = worker.join()?;
        ensure!(
            status.success(),
            "CFE worker refused {}: {}\n{}",
            member.name,
            tail(&mut stdout)?,
            tail(&mut stderr)?
        );
        base_custody.verify()?;
        executable.verify()?;
        let candidate = match fs::symlink_metadata(&candidate) {
            Ok(_) => SourceFile::open(&candidate)?.decode()?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                // No output is valid only for the explicit successful private
                // worker no-op receipt, never for arbitrary worker failures.
                stdout.seek(SeekFrom::Start(0))?;
                let receipt: serde_json::Value = serde_json::from_reader(&mut stdout)?;
                ensure!(
                    receipt["command"] == "load"
                        && receipt["ok"] == true
                        && receipt["base_export"] == "unchanged"
                        && receipt["modules"] == 0
                        && receipt["forms"] == 0
                        && [
                            "applied",
                            "compiled_objects",
                            "removed_objects",
                            "warnings",
                            "errors"
                        ]
                        .iter()
                        .all(|name| receipt[*name].as_array().is_some_and(Vec::is_empty)),
                    "CFE worker omitted candidate without a verified no-op receipt"
                );
                base_custody.decode()?
            }
            Err(error) => return Err(error.into()),
        };
        ensure!(
            candidate.profile == profile
                && candidate.manifest.identity() == active_manifest.identity(),
            "CFE worker changed registered manifest identity"
        );
        Ok(BundleChild {
            name: member.name.clone(),
            content_rows: candidate.content,
        })
    })
    .with_context(|| format!("extension {}", member.name))
}

fn compile_all(
    captured: CapturedBundle,
    source: &BundleSource,
    profile: Profile,
    temporary: Option<&Path>,
) -> Result<BundleStagePlan> {
    let CapturedBundle { capture, base } = captured;
    let preflight = BundlePreflight::new(capture, source.names.clone())?;
    if preflight.members().len() == 0 {
        return Ok(preflight.finish(Vec::new())?);
    }
    let indexes = base().context("captured main reference context is missing")?;
    let (bytes, digest) = reference_index_wire::encode(&indexes)?;
    let mut executable = SourceFile::open(&std::env::current_exe()?)?;
    let plan = with_private_payload(temporary, |scratch| {
        let path = scratch.join("reference-index.json");
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        let mut custody = SourceFile::open(&path)?;
        let mut children = Vec::new();
        children.try_reserve_exact(preflight.members().len())?;
        for (member, root, manifest) in preflight.members() {
            custody.verify()?;
            children.push(own_compile(
                &mut executable,
                &path,
                &digest,
                profile,
                &source.root.join(&member.name),
                member,
                root,
                manifest,
                temporary,
            )?);
        }
        custody.verify()?;
        source.verify()?;
        Ok(preflight.finish(children)?)
    })?;
    prove_nonstructural(&plan, base, temporary)?;
    Ok(plan)
}

#[derive(Serialize)]
pub(in crate::dropin) struct BatchReport {
    source_version: String,
    changed: Vec<String>,
    unchanged: Vec<String>,
    staged_rows: usize,
    backup: Option<PathBuf>,
}

pub(in crate::dropin) fn import(request: &ImportAllExtensionsRequest) -> Result<BatchReport> {
    let source = BundleSource::open(&request.path)?;
    let config = resolve(&request.common)?;
    let profile = source.profile(&config)?;
    check_profile(&request.common, &config, profile)?;
    source.verify()?;
    let target = Target::open(&request.common, config)?;
    let plan = compile_all(
        target.capture(profile)?,
        &source,
        profile,
        request.common.temp.as_deref(),
    )?;
    let backup = target.publish(&plan, &mut || source.verify())?;
    Ok(BatchReport {
        source_version: source_version(profile).as_str().to_owned(),
        changed: plan
            .stages()
            .iter()
            .map(|stage| stage.name().to_owned())
            .collect(),
        unchanged: plan.unchanged().to_vec(),
        staged_rows: plan.physical_rows().len(),
        backup,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direct_child_census_and_source_identity_are_exact() {
        let scratch = crate::test_scratch::TestScratch::new("bundle-source-custody");
        fs::create_dir(scratch.join("One")).unwrap();
        fs::write(scratch.join("One").join("Configuration.xml"), b"root").unwrap();
        let source = BundleSource::open(&scratch).unwrap();
        assert_eq!(source.names, ["One"]);
        fs::write(scratch.join("One").join("Configuration.xml"), b"next").unwrap();
        assert!(source.verify().is_err());
        fs::write(scratch.join("unexpected.xml"), b"").unwrap();
        assert!(BundleSource::open(&scratch).is_err());
    }
}
