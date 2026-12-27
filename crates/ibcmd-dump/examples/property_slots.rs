//! Read only the owner fields selected by the public coverage measurement.
//! The caller supplies the descriptor UUIDs and the immutable CF checked by the pilot.
use anyhow::{Context, Result, bail, ensure};
use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
use ibcmd_format_schema::{
    ObjectKind, ProfileId, ResolvedSchema, SlotAccounting, ValueKind, basic_form,
};
use ibcmd_restructure::brace::{Brace, parse_row};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Request {
    version: String,
    objects: BTreeMap<String, String>,
    fields: BTreeMap<String, Vec<String>>,
}

fn observe(class: &str, profile: ProfileId, names: &[String], root: &Brace) -> Result<Value> {
    let Some([_, Brace::List(owner), ..]) = root.as_list() else {
        bail!("missing owner record")
    };
    let revision = owner.first().and_then(Brace::as_atom).context("revision")?;
    // CommonForm exposes a wrapper flag, not a BasicForm field.
    if class == "CommonForm" {
        ensure!(names == ["UseStandardCommands"]);
        let wrapper = basic_form::common_form_wrapper(owner, Brace::as_atom).context("wrapper")?;
        ensure!(wrapper.tail.is_empty());
        let value = wrapper.commands.as_atom().context("commands flag")?;
        ensure!(matches!(value, "0" | "1"));
        return Ok(json!({"revision":revision, "fields": {
            "UseStandardCommands":{"id":null,"value":(value=="1").to_string()}
        }}));
    }

    let kind = ObjectKind::ALL
        .iter()
        .find(|k| k.xml_name() == class)
        .context("unknown class")?;
    let schema = ResolvedSchema::resolve_cached(*kind, profile);
    let layout = &schema.revision;
    ensure!(
        revision == layout.revision_tag && owner.len() == layout.arity,
        "unexpected owner {revision}/{}",
        owner.len()
    );
    let mut fields = BTreeMap::new();
    for name in names {
        let field = schema
            .field_by_xml(name)
            .context("not in resolved schema")?;
        let code = layout
            .slot(owner, SlotAccounting::Field(field.id))
            .and_then(Brace::as_atom)
            .with_context(|| format!("no direct scalar for {name}"))?;
        let value = match field.value_kind {
            ValueKind::Bool if matches!(code, "0" | "1") => (code == "1").to_string(),
            ValueKind::UInt => code.parse::<u32>()?.to_string(),
            ValueKind::Int => code.parse::<i32>()?.to_string(),
            ValueKind::Enum(map) => map
                .from_brace(code)
                .and_then(|entry| entry.xml)
                .with_context(|| format!("unknown {name} enum"))?
                .to_owned(),
            ValueKind::DesignTimeRef {
                expected_kind: Some("Task"),
            } if field.id == ibcmd_format_schema::business_process::F_TASK => code.to_owned(),
            _ => bail!("unsupported {name} scalar"),
        };
        fields.insert(name, json!({"id":field.id.0, "value":value}));
    }
    Ok(json!({"revision":revision, "fields":fields}))
}

fn main() -> Result<()> {
    let request: Request = serde_json::from_reader(std::io::stdin().lock())?;
    let profile = ProfileId::from_xml_version(&request.version).context("unknown XML version")?;
    let bytes = std::fs::read(std::env::args_os().nth(1).context("expected saved CF")?)?;
    let limits = ResourceLimits::for_input_bytes(bytes.len() as u64);
    let archive = ibcmd_cf::archive::decode_packed_archive(
        std::io::Cursor::new(bytes),
        limits,
        StorageProfileId::parse("storage:cf-cli")?,
    )?;
    let mut result = BTreeMap::new();
    for entry in archive.entries() {
        let Some(class) = request.objects.get(entry.name()) else {
            continue;
        };
        let raw = ibcmd_module_blob::inflate_raw(entry.payload())?;
        let root = parse_row(&raw)?;
        let names = request.fields.get(class).context("missing class")?;
        let row = observe(class, profile, names, &root)
            .with_context(|| format!("{class} {}", entry.name()))?;
        ensure!(result.insert(entry.name(), row).is_none(), "duplicate row");
    }
    ensure!(result.len() == request.objects.len(), "missing descriptors");
    serde_json::to_writer(std::io::stdout().lock(), &result)?;
    Ok(())
}
