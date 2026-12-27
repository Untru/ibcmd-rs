//! Verify direct edits against stored platform variants. Each variant supplies
//! only its scalar atom. Identity, children and every other field must stay
//! those of the original descriptor, including on the reverse edit.
#[path = "common/coverage_paths.rs"]
mod coverage_paths;

use std::{collections::BTreeSet, fs, io::Cursor, path::Path};

use anyhow::{Context, Result, bail, ensure};
use ibcmd_1c_text::decode_base64_mime;
use ibcmd_cf::archive::{PackedCfArchive, decode_packed_archive};
use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
use ibcmd_format_schema::{ObjectKind, ProfileId, ResolvedSchema, SlotAccounting, basic_form};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext, compile_descriptor,
    descriptor_patch::{compile_common_module_descriptor_blob, compile_or_patch_descriptor_blob},
    xml::MetadataXml,
};
use ibcmd_module_blob::{deflate_raw, hex_sha256, inflate_raw};
use ibcmd_restructure::brace::{Brace, parse_row};

const CONTROLS: &str = include_str!("../tools/coverage/property_controls.tsv");
const PROBES: &str = include_str!("../tools/coverage/property_probes.txt");

struct Control<'a> {
    owner: &'a str,
    field: &'a str,
    id: &'a str,
}

impl Control<'_> {
    fn scalar<'a>(&self, row: &'a mut Brace, profile: ProfileId) -> Result<&'a mut Brace> {
        let [_, Brace::List(owner), ..] = row.as_list_mut().context("descriptor")?.as_mut_slice()
        else {
            bail!("missing owner")
        };
        if self.owner == "CommonForm" {
            ensure!(self.field == "UseStandardCommands" && self.id == "-");
            let wrapper =
                basic_form::common_form_wrapper(owner, Brace::as_atom).context("wrapper")?;
            ensure!(wrapper.tail.is_empty() && wrapper.commands.as_atom().is_some());
            return owner.last_mut().context("commands flag");
        }
        let kind = ObjectKind::ALL
            .iter()
            .find(|k| k.xml_name() == self.owner)
            .context("class")?;
        let schema = ResolvedSchema::resolve_cached(*kind, profile);
        let layout = schema.revision;
        ensure!(
            owner.len() == layout.arity
                && owner.first().and_then(Brace::as_atom) == Some(layout.revision_tag)
        );
        let field = schema.field_by_xml(self.field).context("property")?;
        ensure!(field.id.0 == self.id, "unexpected FieldId");
        let slot = layout
            .slots
            .iter()
            .position(|s| *s == SlotAccounting::Field(field.id))
            .context("direct slot")?;
        owner.get_mut(slot).context("owner scalar")
    }

    fn check(
        &self,
        archive: &PackedCfArchive,
        native: &Path,
        profile: ProfileId,
        probe: &str,
    ) -> Result<()> {
        let read = |path: &Path| -> Result<_> {
            let xml = fs::read_to_string(path)?;
            let doc = MetadataXml::parse(xml.as_bytes())?;
            let object = doc.object()?;
            ensure!(object.name == self.owner && doc.version() == Some(profile.xml_version()));
            let uuid = object.attr("uuid").context("UUID")?;
            let entry = archive
                .entries()
                .iter()
                .find(|e| e.name() == uuid)
                .context("saved descriptor")?;
            let value = object
                .path(&["Properties", self.field])
                .context("owner property")?;
            Ok((xml, entry.payload(), value.text.clone()))
        };
        let path = native.join(probe);
        // The pilot disables the ordinary client on a server-enabled module.
        let base_name = if self.owner == "CommonModule" && self.field == "ClientOrdinaryApplication"
        {
            "CovServer_true.xml"
        } else {
            "CovTemplate.xml"
        };
        let base_path = path.with_file_name(base_name);
        let (xml, base, old) = read(&base_path)?;
        let (_, variant, new) = read(&path)?;
        let tag = |v: &str| format!("<{0}>{v}</{0}>", self.field);
        let properties = xml.split_once("</Properties>").context("properties")?.0;
        ensure!(old != new && properties.matches(&tag(&old)).count() == 1);
        let edited = xml.replacen(&tag(&old), &tag(&new), 1);

        let original = parse_row(&inflate_raw(base)?)?;
        let mut expected = original.clone();
        let mut witness = parse_row(&inflate_raw(variant)?)?;
        let from = self.scalar(&mut expected, profile)?;
        let to = self.scalar(&mut witness, profile)?;
        ensure!(
            from.as_atom().is_some() && to.as_atom().is_some() && from != to,
            "missing scalar transition"
        );
        from.clone_from(to);

        let write = |packed: &[u8], data: &[u8]| -> Result<Vec<u8>> {
            match self.owner {
                "CommonModule" => Ok(compile_common_module_descriptor_blob(packed, data)?.blob),
                // Ordinary subsystems are compiled whole in offline_compile.
                "Subsystem" => deflate_raw(&compile_descriptor(
                    self.owner,
                    &base_path,
                    data,
                    &DescriptorContext::standalone(profile.xml_version()),
                )?),
                _ => Ok(compile_or_patch_descriptor_blob(packed, data, None)?.blob),
            }
        };
        let changed = write(base, edited.as_bytes())?;
        ensure!(
            parse_row(&inflate_raw(&changed)?)? == expected,
            "forward edit {old} -> {new} disagrees with stored row"
        );
        let restored = write(&changed, xml.as_bytes())?;
        ensure!(
            parse_row(&inflate_raw(&restored)?)? == original,
            "reverse edit changed stored row"
        );
        Ok(())
    }
}

fn overlay(build: &str, base: &Path, out: &Path, data: &str) -> Result<(bool, String)> {
    let doc = MetadataXml::parse(data.as_bytes())?;
    let uuid = doc.object()?.attr("uuid").context("UUID")?;
    let xml = out.with_extension("xml");
    fs::write(&xml, data)?;
    let run = std::process::Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["--telemetry", "cf", "overlay"])
        .arg(format!("--platform={build}"))
        .arg(base)
        .arg(out)
        .arg("--metadata-xml")
        .arg(format!("{uuid}={}", xml.display()))
        .output()?;
    Ok((
        run.status.success(),
        format!(
            "{} {}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        ),
    ))
}

#[test]
fn overlay_checks_the_effective_period_filter_before_publication() -> Result<()> {
    for build in ["8.3.27.2214", "8.5.1.1150", "8.5.1.1529"] {
        let root = coverage_paths::root()
            .join("coverage")
            .join(build)
            .join("combined");
        let scratch = crate::common::Scratch::new("scalar-overlay-period");
        let base = scratch.join("base.cf");
        let out = scratch.join("out.cf");
        let restored = scratch.join("restored.cf");
        let cf = decode_base64_mime(&fs::read_to_string(root.join("configuration.cf.b64"))?)
            .context("saved CF")?;
        fs::write(&base, &cf)?;
        // This saved flag is set but invisible while the register has no period.
        let original = fs::read_to_string(
            root.join("native/InformationRegisters/CovMainFilterOnPeriod_true.xml"),
        )?;
        let inactive = "<MainFilterOnPeriod>false</MainFilterOnPeriod>";
        let active = "<MainFilterOnPeriod>true</MainFilterOnPeriod>";
        let day = original.replacen(
            ">Nonperiodical</InformationRegisterPeriodicity>",
            ">Day</InformationRegisterPeriodicity>",
            1,
        );
        ensure!(day != original && day.contains(inactive));
        let mut sparse = original.clone();
        let start = original
            .find("<UseStandardCommands>")
            .context("first scalar")?;
        let end = original.find("</Properties>").context("properties end")?;
        sparse.replace_range(start..end, active);
        for input in [
            &day,
            &day.replace(inactive, ""),
            &original.replace(inactive, active),
            &sparse,
        ] {
            let (ok, message) = overlay(build, &base, &out, input)?;
            ensure!(
                !ok && message.contains("MainFilterOnPeriod"),
                "{build}: {message}"
            );
            ensure!(!out.exists() && fs::read(&base)? == cf);
        }
        let (ok, message) = overlay(build, &base, &out, &day.replace(inactive, active))?;
        ensure!(ok && out.is_file(), "{build}: {message}");
        let (ok, message) = overlay(build, &out, &restored, &original.replace(inactive, active))?;
        ensure!(
            !ok && message.contains("MainFilterOnPeriod"),
            "{build}: {message}"
        );
        ensure!(!restored.exists());
        let (ok, message) = overlay(build, &out, &restored, &original)?;
        ensure!(ok && restored.is_file(), "{build}: {message}");
    }
    Ok(())
}

#[test]
fn overlay_refuses_an_unconfirmed_scalar_profile_before_publication() -> Result<()> {
    let fixture = coverage_paths::root().join("coverage-records/platform-854");
    let scratch = crate::common::Scratch::new("scalar-overlay-profile");
    let base = scratch.join("base.cf");
    let out = scratch.join("out.cf");
    let cf = decode_base64_mime(&fs::read_to_string(fixture.join("modern.cf.b64"))?)
        .context("saved CF")?;
    fs::write(&base, &cf)?;
    let original = fs::read_to_string(fixture.join("xml/Catalogs/CovLegacyCatalog.xml"))?;
    let doc = MetadataXml::parse(original.as_bytes())?;
    ensure!(doc.version() == Some("2.22"));
    let edited = original.replacen(
        "<CodeLength>9</CodeLength>",
        "<CodeLength>10</CodeLength>",
        1,
    );
    ensure!(edited != original);
    for data in [&edited, &edited.replace(" version=\"2.22\"", "")] {
        let (ok, message) = overlay("8.5.4.2072", &base, &out, data)?;
        ensure!(!ok && message.contains("CodeLength"), "{message}");
        ensure!(!out.exists() && fs::read(&base)? == cf);
    }
    Ok(())
}

#[test]
fn edits_and_restores_each_saved_scalar() -> Result<()> {
    ensure!(CONTROLS.lines().skip(1).count() == 163 && PROBES.lines().count() == 188);
    let mut failures = Vec::new();
    for build in ["8.3.27.2214", "8.5.1.1150", "8.5.1.1529"] {
        let root = coverage_paths::root()
            .join("coverage")
            .join(build)
            .join("combined");
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("manifest.json"))?)?;
        let evidence = &manifest["evidence"];
        ensure!(evidence["status"] == "platform_proven" && evidence["platform_version"] == build);
        let profile = evidence["source_version"]
            .as_str()
            .and_then(ProfileId::from_xml_version)
            .context("XML version")?;
        let cf = decode_base64_mime(&fs::read_to_string(root.join("configuration.cf.b64"))?)
            .context("saved CF")?;
        ensure!(
            manifest["configuration_cf"]["decoded_sha256"] == hex_sha256(&cf).to_ascii_lowercase()
        );
        let limits = ResourceLimits::for_input_bytes(cf.len() as u64);
        let archive = decode_packed_archive(
            Cursor::new(cf),
            limits,
            StorageProfileId::parse("storage:cf-cli")?,
        )?;

        let mut covered = BTreeSet::new();
        let mut probes = BTreeSet::new();
        for line in CONTROLS.lines().skip(1) {
            let columns: Vec<_> = line.split('\t').collect();
            let &[owner, folder, field, id, ..] = columns.as_slice() else {
                bail!("bad control {line}")
            };
            let control = Control { owner, field, id };
            let prefix = format!("{folder}/Cov{field}_");
            for probe in PROBES.lines().filter(|s| s.starts_with(&prefix)) {
                ensure!(probes.insert(probe), "duplicate {probe}");
                covered.insert((owner, field));
                if let Err(error) = control.check(&archive, &root.join("native"), profile, probe) {
                    failures.push(format!("{build}/{probe}: {error:#}"));
                }
            }
        }
        ensure!(covered.len() == 163 && probes.len() == 188);
    }
    ensure!(
        failures.is_empty(),
        "{} failed edits:\n{}",
        failures.len(),
        failures.join("\n")
    );
    Ok(())
}
