//! Exact body roles and owned-object bindings for the measured dynamic cohort.
//! Descriptor/property changes are still judged separately against effective Config.

use std::collections::HashMap;

use anyhow::{Context, Result, anyhow, ensure};

use crate::metadata_model::brace::Brace;
use crate::metadata_model::export::names::own_header;
use ibcmd_compiler::compiler::bodies::template::{TemplateKind, decode_compatible_template};
use ibcmd_compiler_families::compiler::families::assets::{SourceAssetRegistry, SourceAssetRole};
use ibcmd_compiler_families::compiler::families::native::{NativeValue, parse_optional_bom};
use ibcmd_schema::metadata_record_upgrades::FormDescriptorRecordLayout as FormLayout;
use ibcmd_schema::{graphical_scheme, metadata_kind as kind_name};

/// Independent decoding bounds: a small compressed row must not inflate without limit.
pub(super) const MAX_PLAIN_ROW: usize = 8 * 1024 * 1024;
pub(super) const MAX_GRAPH_ROWS: usize = 2048;
pub(super) const MAX_GRAPH_BYTES: usize = 32 * 1024 * 1024;
// ERP УХ 3.3.5.1 has 9,031 body-owning parent rows. Their 26.3 MB of
// compressed descriptors inflate to 157.2 MB. Bound this scan separately
// from publication, overlay and per-row limits.
pub(super) const MAX_OWNER_PROOF_ROWS: usize = 10240;
pub(super) const MAX_OWNER_PROOF_PLAIN_BYTES: usize = 160 * 1024 * 1024;
const MAX_OWNER_PROOF_CHILDREN: usize = 32768;

/// Object and manager roles measured in the native matrix. Other module roles
/// are admitted below with their own owner class requirements.
const MODULE_KINDS: &[&str] = &[
    "CommonModule",
    "Catalog",
    "Document",
    "Report",
    "DataProcessor",
    "ExchangePlan",
    "Task",
    "BusinessProcess",
    "ChartOfAccounts",
    "ChartOfCalculationTypes",
    "ChartOfCharacteristicTypes",
    "Enum",
    "Constant",
    "SettingsStorage",
    "DocumentJournal",
    "InformationRegister",
    "AccumulationRegister",
    kind_name::ACCOUNTING_REGISTER_KIND,
    kind_name::CALCULATION_REGISTER_KIND,
];

const RECORD_SET_MODULE_KINDS: &[&str] = &[
    "InformationRegister",
    "AccumulationRegister",
    "AccountingRegister",
    "CalculationRegister",
    kind_name::SEQUENCE_KIND,
];

const SERVICE_MODULE_KINDS: &[&str] = &[
    kind_name::HTTP_SERVICE_KIND,
    kind_name::WEB_SERVICE_KIND,
    kind_name::BOT_KIND,
    kind_name::INTEGRATION_SERVICE_KIND,
];

const FORM_PARENTS: &[&str] = &[
    "Catalog",
    "Document",
    "Report",
    "DataProcessor",
    "ExchangePlan",
    "Task",
    "BusinessProcess",
    "ChartOfAccounts",
    "ChartOfCalculationTypes",
    "ChartOfCharacteristicTypes",
    "SettingsStorage",
    "DocumentJournal",
    "InformationRegister",
    "AccumulationRegister",
    "AccountingRegister",
    "CalculationRegister",
    kind_name::ENUM_KIND,
    kind_name::FILTER_CRITERION_KIND,
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum BodyRole {
    CommonModule,
    Module,
    Form,
    Template(TemplateKind),
    UnchangedHelp,
}

#[derive(Clone, Debug)]
struct Owned {
    parent: String,
    kind: &'static str,
    template: Option<TemplateKind>,
    validated: bool,
}

#[derive(Default)]
pub(super) struct Owners {
    pub(super) empty_exchange_plans: bool,
    pub(super) kinds: HashMap<String, &'static str>,
    owned: HashMap<String, Owned>,
    common_templates: HashMap<String, TemplateKind>,
    configuration_module_group: Option<String>,
}

impl From<HashMap<String, &'static str>> for Owners {
    fn from(kinds: HashMap<String, &'static str>) -> Self {
        Self {
            kinds,
            ..Self::default()
        }
    }
}

impl Owners {
    pub(super) fn bind_configuration_modules(
        &mut self,
        configuration: &str,
        group: String,
    ) -> Result<()> {
        ensure!(
            configuration != group
                && !self.kinds.contains_key(configuration)
                && !self.kinds.contains_key(&group)
                && uuid::Uuid::parse_str(&group)?.hyphenated().to_string() == group,
            "duplicate or invalid configuration module group"
        );
        self.kinds
            .insert(configuration.to_owned(), kind_name::CONFIGURATION_KIND);
        self.kinds
            .insert(group.clone(), kind_name::CONFIGURATION_KIND);
        self.configuration_module_group = Some(group);
        Ok(())
    }

    pub(super) fn may_own_bodies(kind: &str) -> bool {
        FORM_PARENTS.contains(&kind)
    }

    /// Bind each relevant nested UUID exactly once, from its parent's immutable descriptor.
    pub(super) fn bind_children(&mut self, parent: &str, kind: &str, row: &Brace) -> Result<()> {
        ensure!(Self::may_own_bodies(kind), "unmeasured parent kind {kind}");
        ensure!(
            own_header(row).is_some_and(|(uuid, _)| uuid == parent),
            "owner descriptor identity mismatch"
        );
        let classes = crate::metadata_model::objects::owned_body_classes(kind)
            .ok_or_else(|| anyhow!("parent has no typed body collections"))?;
        let all_classes: HashMap<_, _> = FORM_PARENTS
            .iter()
            .filter_map(|kind| crate::metadata_model::objects::owned_body_classes(kind))
            .flatten()
            .collect();
        let expected: HashMap<_, _> = classes.into_iter().collect();
        let mut groups = std::collections::HashSet::new();
        let mut children = Vec::new();
        collect_children(
            row,
            kind,
            &expected,
            &all_classes,
            &mut groups,
            &mut children,
        )?;
        ensure!(
            groups.len() == expected.len(),
            "missing owned-body collection"
        );
        let mut seen = std::collections::HashSet::new();
        for (_, uuid) in &children {
            ensure!(
                uuid::Uuid::parse_str(uuid)?.hyphenated().to_string() == *uuid,
                "noncanonical owned UUID"
            );
            ensure!(
                !self.kinds.contains_key(uuid)
                    && !self.owned.contains_key(uuid)
                    && seen.insert(uuid.clone()),
                "duplicate or ambiguous owned UUID {uuid}"
            );
        }
        ensure!(
            self.owned
                .len()
                .checked_add(children.len())
                .is_some_and(|n| n <= MAX_OWNER_PROOF_CHILDREN),
            "owned-body graph exceeds row budget"
        );
        // Publish bindings only after the complete descriptor passes validation.
        for (child_kind, uuid) in children {
            self.owned.insert(
                uuid.clone(),
                Owned {
                    parent: parent.to_owned(),
                    kind: child_kind,
                    template: None,
                    validated: child_kind == kind_name::COMMAND_KIND,
                },
            );
            self.kinds.insert(uuid, child_kind);
        }
        Ok(())
    }

    pub(super) fn bind_descriptor(&mut self, uuid: &str, row: &Brace) -> Result<()> {
        ensure!(
            own_header(row).is_some_and(|(id, _)| id == uuid),
            "owned descriptor identity mismatch"
        );
        if let Some(owned) = self.owned.get_mut(uuid)
            && owned.kind == kind_name::RECALCULATION_KIND
        {
            ensure!(
                self.kinds.get(&owned.parent).copied()
                    == Some(kind_name::CALCULATION_REGISTER_KIND),
                "unmeasured recalculation parent"
            );
            let outer = exact_list(row, 4)?;
            let record = exact_list(&outer[1], 9)?;
            ensure!(
                outer[0].as_atom() == Some("1")
                    && outer[2].as_atom() == Some("1")
                    && record[0].as_atom() == Some("4"),
                "unknown recalculation descriptor shape"
            );
            owned.validated = true;
            return Ok(());
        }
        let payload = owned_descriptor_payload(row)?;
        if self.kinds.get(uuid).copied() == Some(kind_name::COMMON_TEMPLATE_KIND) {
            let fields = exact_list(payload, 3)?;
            ensure!(
                fields[0].as_atom() == Some("4"),
                "unknown common template descriptor"
            );
            let kind = template_kind(&fields[2])?;
            self.common_templates.insert(uuid.to_owned(), kind);
            return Ok(());
        }
        let owned = self
            .owned
            .get_mut(uuid)
            .ok_or_else(|| anyhow!("no proven parent for {uuid}"))?;
        let parent_kind = self
            .kinds
            .get(&owned.parent)
            .ok_or_else(|| anyhow!("parent kind missing"))?;
        match owned.kind {
            kind_name::FORM_KIND => {
                managed_form_record(parent_kind, payload)?;
            }
            kind_name::TEMPLATE_KIND => {
                let fields = exact_list(payload, 3)?;
                ensure!(
                    fields[0].as_atom() == Some("2"),
                    "unknown template descriptor"
                );
                owned.template = Some(template_kind(&fields[1])?);
            }
            _ => return Err(anyhow!("unknown owned kind")),
        }
        owned.validated = true;
        Ok(())
    }

    /// A native 8.3 partial import can remove the default interface mode from
    /// an existing 8.5 form descriptor. All other fields must be identical.
    pub(super) fn measured_form_restamp(
        &self,
        uuid: &str,
        baseline: &Brace,
        staged: &Brace,
    ) -> Result<bool> {
        let Some(form) = self
            .owned
            .get(uuid)
            .filter(|item| item.kind == kind_name::FORM_KIND)
        else {
            return Ok(false);
        };
        let parent = self
            .kinds
            .get(&form.parent)
            .ok_or_else(|| anyhow!("parent kind missing"))?;
        let (old, old_presentation) =
            managed_form_record(parent, owned_descriptor_payload(baseline)?)?;
        let (new, new_presentation) =
            managed_form_record(parent, owned_descriptor_payload(staged)?)?;
        Ok(old.len() == FormLayout::LEGACY_MEMBERS + 1
            && new.len() == FormLayout::LEGACY_MEMBERS
            && old[1..FormLayout::LEGACY_MEMBERS] == new[1..]
            && old_presentation == new_presentation)
    }

    pub(super) fn admits(&self, uuid: &str) -> bool {
        match self.kinds.get(uuid).copied() {
            Some("CommonForm") => true,
            Some(kind_name::COMMON_TEMPLATE_KIND) => self.common_templates.contains_key(uuid),
            Some(
                kind_name::FORM_KIND | kind_name::COMMAND_KIND | kind_name::RECALCULATION_KIND,
            ) => self.owned.get(uuid).is_some_and(|o| o.validated),
            Some("Template") => self
                .owned
                .get(uuid)
                .is_some_and(|o| o.validated && o.template.is_some()),
            Some(kind) => {
                MODULE_KINDS.contains(&kind)
                    || SERVICE_MODULE_KINDS.contains(&kind)
                    || kind == kind_name::SEQUENCE_KIND
                    || kind == kind_name::CONFIGURATION_KIND
                    || kind == kind_name::COMMON_COMMAND_KIND
            }
            None => false,
        }
    }

    pub(super) fn role(&self, uuid: &str, suffix: &str) -> Option<BodyRole> {
        let kind = *self.kinds.get(uuid)?;
        if matches!(kind, "CommonForm" | "Form") && self.admits(uuid) {
            return match suffix {
                "0" => Some(BodyRole::Form),
                "1" => Some(BodyRole::UnchangedHelp),
                _ => None,
            };
        }
        if suffix == kind_name::TEMPLATE_BODY_SUFFIX {
            match kind {
                kind_name::COMMON_TEMPLATE_KIND => {
                    return self
                        .common_templates
                        .get(uuid)
                        .copied()
                        .map(BodyRole::Template);
                }
                kind_name::TEMPLATE_KIND => {
                    return self.owned.get(uuid)?.template.map(BodyRole::Template);
                }
                _ => {}
            }
        }
        let route = SourceAssetRegistry.route_by_suffix(kind, suffix)?;
        match route.role() {
            SourceAssetRole::OrdinaryApplicationModule
            | SourceAssetRole::ManagedApplicationModule
            | SourceAssetRole::ExternalConnectionModule
            | SourceAssetRole::SessionModule
                if self.configuration_module_group.as_deref() == Some(uuid) =>
            {
                Some(BodyRole::Module)
            }
            SourceAssetRole::Module if kind == "CommonModule" => Some(BodyRole::CommonModule),
            SourceAssetRole::Module if SERVICE_MODULE_KINDS.contains(&kind) => {
                Some(BodyRole::Module)
            }
            SourceAssetRole::ObjectModule | SourceAssetRole::ManagerModule
                if MODULE_KINDS.contains(&kind) =>
            {
                Some(BodyRole::Module)
            }
            SourceAssetRole::RecordSetModule
                if RECORD_SET_MODULE_KINDS.contains(&kind)
                    || (kind == kind_name::RECALCULATION_KIND && self.admits(uuid)) =>
            {
                Some(BodyRole::Module)
            }
            SourceAssetRole::Help if RECORD_SET_MODULE_KINDS.contains(&kind) => {
                Some(BodyRole::UnchangedHelp)
            }
            SourceAssetRole::ValueManagerModule if kind == kind_name::CONSTANT_KIND => {
                Some(BodyRole::Module)
            }
            SourceAssetRole::CommandModule
                if kind == kind_name::COMMON_COMMAND_KIND
                    || (kind == kind_name::COMMAND_KIND && self.admits(uuid)) =>
            {
                Some(BodyRole::Module)
            }
            _ => None,
        }
    }
}

fn template_kind(tag: &Brace) -> Result<TemplateKind> {
    let code = tag
        .as_atom()
        .and_then(|value| value.parse::<i64>().ok())
        .ok_or_else(|| anyhow!("unmeasured template type"))?;
    Ok(TemplateKind::from_metadata_code(code)?)
}

/// Unlike the export name index, admission must not collapse ambiguous identities
/// or silently skip a malformed recognized collection.
pub(super) fn root_owners(row: &Brace) -> Result<Owners> {
    fn visit(
        row: &Brace,
        classes: &HashMap<&str, &'static str>,
        groups: &mut std::collections::HashSet<String>,
        kinds: &mut HashMap<String, &'static str>,
    ) -> Result<()> {
        let Some(items) = row.as_list() else {
            return Ok(());
        };
        if let Some(class) = items.first().and_then(Brace::as_atom)
            && let Some(kind) = classes.get(class)
        {
            ensure!(groups.insert(class.to_owned()), "duplicate root collection");
            let count = items
                .get(1)
                .and_then(Brace::as_atom)
                .and_then(|n| n.parse::<usize>().ok())
                .ok_or_else(|| anyhow!("invalid root collection count"))?;
            ensure!(
                count.checked_add(2) == Some(items.len()),
                "inconsistent root collection count"
            );
            for item in &items[2..] {
                let id = item
                    .as_atom()
                    .ok_or_else(|| anyhow!("root owner UUID is not an atom"))?;
                ensure!(
                    uuid::Uuid::parse_str(id)?.hyphenated().to_string() == id,
                    "noncanonical root owner UUID"
                );
                ensure!(
                    kinds.insert(id.to_owned(), kind).is_none(),
                    "duplicate or ambiguous root owner UUID"
                );
            }
            return Ok(());
        }
        for item in items {
            visit(item, classes, groups, kinds)?;
        }
        Ok(())
    }
    let classes = crate::metadata_model::export::names::root_class_kinds()
        .iter()
        .copied()
        .collect();
    use ibcmd_restructure_engine::restructure::caches::root::EXCHANGE_PLAN_KIND;
    let mut owners = Owners::default();
    let mut groups = std::collections::HashSet::new();
    visit(row, &classes, &mut groups, &mut owners.kinds)?;
    // A missing collection cannot prove that the configuration has no plans.
    owners.empty_exchange_plans = groups
        .iter()
        .any(|class| classes.get(class.as_str()).copied() == Some(EXCHANGE_PLAN_KIND))
        && !owners
            .kinds
            .values()
            .any(|kind| *kind == EXCHANGE_PLAN_KIND);
    Ok(owners)
}

fn collect_children(
    row: &Brace,
    parent_kind: &str,
    expected: &HashMap<&str, &'static str>,
    known: &HashMap<&str, &'static str>,
    groups: &mut std::collections::HashSet<String>,
    children: &mut Vec<(&'static str, String)>,
) -> Result<()> {
    let Some(items) = row.as_list() else {
        return Ok(());
    };
    if let Some(class) = items.first().and_then(Brace::as_atom)
        && known.contains_key(class)
    {
        let kind = *expected
            .get(class)
            .ok_or_else(|| anyhow!("foreign owned-body collection"))?;
        ensure!(
            groups.insert(class.to_owned()),
            "duplicate owned-body collection"
        );
        let count = items
            .get(1)
            .and_then(Brace::as_atom)
            .and_then(|n| n.parse::<usize>().ok())
            .ok_or_else(|| anyhow!("invalid owned-body collection count"))?;
        ensure!(
            count <= MAX_GRAPH_ROWS && count.checked_add(2) == Some(items.len()),
            "inconsistent owned-body collection count"
        );
        for child in &items[2..] {
            let uuid = if kind == kind_name::COMMAND_KIND {
                crate::metadata_model::objects::owned_command_id(parent_kind, class, child)
                    .ok_or_else(|| anyhow!("unmeasured embedded command identity"))?
            } else {
                child
                    .as_atom()
                    .ok_or_else(|| anyhow!("owned UUID is not an atom"))?
            };
            children.push((kind, uuid.to_owned()));
        }
        return Ok(());
    }
    for item in items {
        collect_children(item, parent_kind, expected, known, groups, children)?;
    }
    Ok(())
}

fn exact_list(row: &Brace, size: usize) -> Result<&[Brace]> {
    row.as_list()
        .filter(|items| items.len() == size)
        .ok_or_else(|| anyhow!("unknown descriptor shape"))
}

fn owned_descriptor_payload(row: &Brace) -> Result<&Brace> {
    let outer = exact_list(row, 3)?;
    ensure!(
        outer[0].as_atom() == Some("1") && outer[2].as_atom() == Some("0"),
        "unknown owned descriptor root"
    );
    Ok(&outer[1])
}

fn managed_form_record<'a>(
    parent: &str,
    payload: &'a Brace,
) -> Result<(&'a [Brace], Option<&'a Brace>)> {
    let (record, presentation) = match parent {
        kind_name::TASK_KIND
        | kind_name::BUSINESS_PROCESS_KIND
        | kind_name::CHART_OF_ACCOUNTS_KIND
        | kind_name::CHART_OF_CHARACTERISTIC_TYPES_KIND
        | kind_name::ACCOUNTING_REGISTER_KIND => (payload, None),
        kind_name::REPORT_KIND | kind_name::DATA_PROCESSOR_KIND => {
            let wrapper = exact_list(payload, 2)?;
            ensure!(
                wrapper[0].as_atom() == Some("1"),
                "unknown presentation form wrapper"
            );
            let inner = exact_list(&wrapper[1], 3)?;
            ensure!(inner[0].as_atom() == Some("0"), "unknown form wrapper");
            (&inner[1], Some(&inner[2]))
        }
        _ => {
            let wrapper = exact_list(payload, 2)?;
            ensure!(
                wrapper[0].as_atom() == Some("0"),
                "unknown versioned form wrapper"
            );
            (&wrapper[1], None)
        }
    };
    let fields = record
        .as_list()
        .filter(|fields| match fields.first().and_then(Brace::as_atom) {
            Some(FormLayout::LEGACY_REVISION) => fields.len() == FormLayout::LEGACY_MEMBERS,
            Some(FormLayout::EXTENDED_REVISION) => {
                fields.len() == FormLayout::LEGACY_MEMBERS + 1
                    && fields[FormLayout::INTERFACE_MODE_SLOT].as_atom()
                        == Some(FormLayout::DEFAULT_INTERFACE_MODE)
            }
            _ => false,
        })
        .ok_or_else(|| anyhow!("unknown managed form descriptor revision or interface mode"))?;
    ensure!(
        fields[FormLayout::FORM_TYPE_SLOT].as_atom() == Some(FormLayout::MANAGED_TYPE),
        "only a managed form record is dynamic"
    );
    Ok((fields, presentation))
}

pub(super) fn inflate(blob: &[u8]) -> Result<Vec<u8>> {
    inflate_limit(blob, MAX_PLAIN_ROW)
}

/// A graph caller may have less than one row's budget remaining.
pub(super) fn inflate_limit(blob: &[u8], limit: usize) -> Result<Vec<u8>> {
    let limit = limit.min(MAX_PLAIN_ROW);
    let mut plain = Vec::new();
    let mut decoder = flate2::Decompress::new(false);
    let mut chunk = [0u8; 8192];
    loop {
        let before_in = decoder.total_in();
        let before_out = decoder.total_out();
        let capacity = chunk.len().min(limit + 1 - plain.len());
        let status = decoder.decompress(
            &blob[before_in as usize..],
            &mut chunk[..capacity],
            flate2::FlushDecompress::None,
        )?;
        let produced = (decoder.total_out() - before_out) as usize;
        plain.extend_from_slice(&chunk[..produced]);
        ensure!(
            plain.len() <= limit,
            "dynamic decoded row exceeds {limit} bytes"
        );
        if status == flate2::Status::StreamEnd {
            ensure!(
                decoder.total_in() == blob.len() as u64,
                "dynamic row has trailing compressed data"
            );
            break;
        }
        ensure!(
            decoder.total_in() != before_in || produced != 0,
            "dynamic row has incomplete DEFLATE stream"
        );
    }
    Ok(plain)
}

/// The bounded native parser validates depth/UTF-8 before ownership traversal recurses.
pub(super) fn descriptor(blob: &[u8]) -> Result<(Brace, usize)> {
    let plain = inflate(blob)?;
    Ok((descriptor_plain(&plain)?, plain.len()))
}

pub(super) fn descriptor_plain(plain: &[u8]) -> Result<Brace> {
    fn brace(value: NativeValue) -> Brace {
        match value {
            NativeValue::Token(value) => Brace::Atom(value),
            NativeValue::Text(value) => Brace::Str(value),
            NativeValue::List { values, .. } => {
                Brace::List(values.into_iter().map(brace).collect())
            }
        }
    }
    Ok(brace(parse_optional_bom(plain)?))
}

pub(super) fn validate_body(role: BodyRole, blob: &[u8]) -> Result<()> {
    validate_body_layout(role, blob, false)
}

pub(super) fn validate_existing_body(role: BodyRole, blob: &[u8]) -> Result<()> {
    validate_body_layout(role, blob, true)
}

fn validate_body_layout(role: BodyRole, blob: &[u8], existing: bool) -> Result<()> {
    let plain = inflate(blob)?;
    match role {
        BodyRole::CommonModule if plain.starts_with(b"\xef\xbb\xbf") => {
            let text = std::str::from_utf8(&plain[3..])?;
            ensure!(
                !text.trim_start().starts_with(['<', '{', '[']),
                "plain common module is a non-BSL wrapper"
            );
        }
        BodyRole::CommonModule | BodyRole::Module => {
            let elements = crate::v8_container::parse_v8_container(&plain)?;
            ensure!(
                elements.len() == 2
                    && elements.iter().filter(|e| e.name == "text").count() == 1
                    && elements.iter().filter(|e| e.name == "info").count() == 1,
                "unmeasured module container"
            );
            ensure!(
                elements
                    .iter()
                    .find(|e| e.name == "info")
                    .expect("checked info")
                    .data
                    == b"\xef\xbb\xbf{3,1,0,\"\",0}",
                "unmeasured module info record"
            );
            let text = &elements
                .iter()
                .find(|e| e.name == "text")
                .expect("checked text")
                .data;
            let source = text
                .strip_prefix(b"\xef\xbb\xbf")
                .ok_or_else(|| anyhow!("module text has no UTF-8 BOM"))?;
            std::str::from_utf8(source)?;
        }
        BodyRole::Form => {
            ensure!(plain.starts_with(b"\xef\xbb\xbf"), "form body has no BOM");
            let body =
                ibcmd_compiler::compiler::bodies::form::decode_compatible_managed_form(blob)?;
            let parsed = body.parsed();
            let current = parsed
                .layout
                .trim()
                .strip_prefix('{')
                .and_then(|s| s.split(',').next())
                .map(str::trim)
                == Some("50");
            let inherited = existing
                && ibcmd_form_body::layout_8_5_1::has_valid_form_body_8_5_1_trailer(parsed);
            ensure!(
                (current || inherited)
                    && parsed.revision == ibcmd_form_body::FormBodyRevision::V4
                    && parsed.trailing_fields == 7
                    && parsed.trailing.len() == 7,
                "unmeasured managed form body layout"
            );
            ensure!(
                parsed.trailing[5..] == ["0", "0"],
                "unmeasured managed form tail scalars"
            );
            for (index, section) in parsed.trailing[..5].iter().enumerate() {
                let tree = parse_optional_bom(section.as_bytes())?;
                let fields = tree
                    .as_list()
                    .ok_or_else(|| anyhow!("form section is not a list"))?;
                ensure!(
                    fields.first().and_then(NativeValue::as_token)
                        == Some(if index == 0 { "4" } else { "0" }),
                    "unmeasured form section marker"
                );
                let count = fields
                    .get(1)
                    .and_then(NativeValue::as_token)
                    .and_then(|n| n.parse::<usize>().ok())
                    .ok_or_else(|| anyhow!("invalid form section count"))?;
                ensure!(
                    count.checked_add(if index == 0 { 5 } else { 2 }) == Some(fields.len()),
                    "inconsistent form section count"
                );
                if index == 0 {
                    ensure!(
                        fields.get(fields.len() - 3).and_then(NativeValue::as_token) == Some("0")
                            && fields.get(fields.len() - 2).and_then(NativeValue::as_token)
                                == Some("0")
                            && fields.last().and_then(NativeValue::as_list).is_some(),
                        "unmeasured form attribute section tail"
                    );
                }
            }
        }
        BodyRole::Template(TemplateKind::GraphicalSchema)
            if graphical_scheme::has_native_body_start(&plain) =>
        {
            ibcmd_metadata_blob::validate_native_flowchart(&plain)?;
        }
        BodyRole::Template(kind) => {
            decode_compatible_template(kind, blob)?;
        }
        BodyRole::UnchangedHelp => {}
    }
    Ok(())
}

pub(super) fn validate_body_change(role: BodyRole, active: &[u8], staged: &[u8]) -> Result<()> {
    validate_existing_body(role, active).context("unsupported active body layout")?;
    validate_body(role, staged).context("unsupported staged body layout")?;
    if role == BodyRole::Template(TemplateKind::GraphicalSchema) {
        let active = inflate(active)?;
        let staged = inflate(staged)?;
        if graphical_scheme::has_native_body_start(&active)
            || graphical_scheme::has_native_body_start(&staged)
        {
            ibcmd_metadata_blob::require_native_flowchart_grid_only_change(&active, &staged)?;
        }
    }
    Ok(())
}

/// Keeping a prior alias is admission too: a body-only stage must not carry an
/// unmeasured descriptor/property change or help invalidation into another generation.
pub(super) fn validate_retained_alias(
    ordinary: &str,
    owners: &Owners,
    baseline: &[u8],
    alias: &[u8],
) -> Result<()> {
    match super::model::classify_name(ordinary) {
        super::model::RowName::Descriptor(owner) => {
            ensure!(owners.admits(owner), "unmeasured retained descriptor owner");
            let (base, _) = descriptor(baseline)?;
            let (pending, _) = descriptor(alias)?;
            ensure!(
                base == pending || owners.measured_form_restamp(owner, &base, &pending)?,
                "retained descriptor/property change"
            );
        }
        super::model::RowName::Body { owner, suffix } => {
            ensure!(owners.admits(owner), "unmeasured retained body owner");
            let role = owners
                .role(owner, suffix)
                .ok_or_else(|| anyhow!("unmeasured retained body role"))?;
            if role == BodyRole::UnchangedHelp {
                ensure!(
                    inflate(baseline)? == inflate(alias)?,
                    "retained help changed outside the body-only cohort"
                );
            } else {
                validate_body_change(role, baseline, alias)?;
            }
        }
        _ => return Err(anyhow!("unmeasured retained metadata alias")),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::path::PathBuf;

    fn raw(name: &str) -> Vec<u8> {
        std::fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("tests")
                .join("fixtures")
                .join("dynamic-metadata-native")
                .join(format!("{name}.bin")),
        )
        .unwrap()
    }

    fn deflate(plain: &[u8]) -> Vec<u8> {
        let mut encoder =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(plain).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn a_common_template_uses_its_bound_storage_type() {
        let owner = "33f66222-3f4e-4535-8ce6-43eae5bed791";
        let (mut row, _) = descriptor(&raw(owner)).unwrap();
        let fields = row.as_list_mut().unwrap()[1].as_list_mut().unwrap();
        fields[0] = Brace::num(4);
        fields.swap(1, 2);

        let mut owners: Owners = HashMap::from([(owner.to_owned(), "CommonTemplate")]).into();
        assert!(!owners.admits(owner));
        owners.bind_descriptor(owner, &row).unwrap();
        let role = owners.role(owner, "0").unwrap();
        assert_eq!(role, BodyRole::Template(TemplateKind::TextDocument));
        validate_body(role, &raw(&format!("{owner}.0"))).unwrap();
        assert!(owners.role(owner, "1").is_none());

        row.as_list_mut().unwrap()[1].as_list_mut().unwrap()[2] = Brace::num(2);
        let mut unsupported: Owners = HashMap::from([(owner.to_owned(), "CommonTemplate")]).into();
        assert!(unsupported.bind_descriptor(owner, &row).is_err());
        assert!(!unsupported.admits(owner));
    }

    #[test]
    fn native_matrix_binds_exact_owners_and_decodes_all_measured_body_families() {
        let manifest: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/dynamic-metadata-native/manifest.json"
        ))
        .unwrap();
        for case in manifest["cases"].as_array().unwrap() {
            let parent = case["parent"].as_str().unwrap();
            let owner = case["owner"].as_str().unwrap();
            let kind = case["kind"].as_str().unwrap();
            let kind = MODULE_KINDS
                .iter()
                .chain(FORM_PARENTS)
                .find(|k| **k == kind)
                .unwrap();
            let mut owners: Owners = HashMap::from([(parent.to_owned(), *kind)]).into();
            if parent != owner {
                owners
                    .bind_children(parent, kind, &descriptor(&raw(parent)).unwrap().0)
                    .unwrap();
                assert!(!owners.admits(owner), "unvalidated {owner}");
                owners
                    .bind_descriptor(owner, &descriptor(&raw(owner)).unwrap().0)
                    .unwrap();
            }
            assert!(owners.admits(owner), "{case}");
            let row = case["row"].as_str().unwrap();
            let suffix = row.rsplit_once('.').unwrap().1;
            let role = owners.role(owner, suffix).unwrap();
            match case["family"].as_str().unwrap() {
                "modules" => assert_eq!(role, BodyRole::Module),
                "forms" => {
                    assert_eq!(role, BodyRole::Form);
                    assert_eq!(owners.role(owner, "1"), Some(BodyRole::UnchangedHelp));
                }
                "templates" => assert!(matches!(role, BodyRole::Template(_))),
                _ => unreachable!(),
            }
            validate_body(role, &raw(row)).unwrap_or_else(|error| panic!("{case}: {error:#}"));
            assert!(owners.role(owner, "unknown").is_none());
        }
    }

    fn header(id: &str) -> Brace {
        crate::brace_list![
            Brace::num(3),
            crate::brace_list![Brace::num(1), Brace::num(0), Brace::atom(id)],
            Brace::str("fixture"),
            Brace::num(0),
            Brace::str(""),
            Brace::num(0),
            Brace::num(0),
            Brace::num(0),
            Brace::num(0)
        ]
    }
    fn collection(class: &str, count: &str, ids: &[&str]) -> Brace {
        let mut items = vec![Brace::atom(class), Brace::atom(count)];
        items.extend(ids.iter().map(Brace::atom));
        Brace::List(items)
    }
    const PARENT: &str = "00000001-0002-0003-0004-000000000005";
    const CHILD: &str = "aaaaaa11-0012-0013-0014-000000000015";
    const OTHER: &str = "00000021-0022-0023-0024-000000000025";
    fn parent(groups: Vec<Brace>) -> Brace {
        let mut row = vec![
            Brace::num(1),
            header(PARENT),
            Brace::num(groups.len() as i64),
        ];
        row.extend(groups);
        Brace::List(row)
    }
    fn catalog_groups() -> Vec<Brace> {
        crate::metadata_model::objects::owned_body_classes("Catalog")
            .unwrap()
            .iter()
            .map(|(class, kind)| {
                collection(
                    class,
                    if *kind == "Form" { "1" } else { "0" },
                    if *kind == "Form" { &[CHILD] } else { &[] },
                )
            })
            .collect()
    }

    #[test]
    fn existing_managed_form_accepts_a_revision_14_descriptor() {
        let row = |help, form_type, mode: Option<i64>| {
            let mut record = vec![
                Brace::num(if mode.is_some() { 14 } else { 13 }),
                header(CHILD),
                Brace::num(help),
                Brace::num(form_type),
                crate::brace_list![Brace::num(0)],
            ];
            if let Some(mode) = mode {
                record.push(Brace::num(mode));
            }
            crate::brace_list![
                Brace::num(1),
                crate::brace_list![Brace::num(0), Brace::List(record)],
                Brace::num(0)
            ]
        };
        let mut owners: Owners = HashMap::from([(PARENT.to_owned(), "Catalog")]).into();
        owners
            .bind_children(PARENT, "Catalog", &parent(catalog_groups()))
            .unwrap();
        assert!(owners.bind_descriptor(CHILD, &row(0, 0, Some(0))).is_err());
        assert!(owners.bind_descriptor(CHILD, &row(0, 1, Some(1))).is_err());
        assert!(!owners.admits(CHILD));
        let active = row(0, 1, Some(0));
        let staged = row(0, 1, None);
        owners.bind_descriptor(CHILD, &active).unwrap();
        assert_eq!(owners.role(CHILD, "0"), Some(BodyRole::Form));
        assert!(
            owners
                .measured_form_restamp(CHILD, &active, &staged)
                .unwrap()
        );
        assert!(
            !owners
                .measured_form_restamp(CHILD, &staged, &active)
                .unwrap()
        );
        assert!(
            !owners
                .measured_form_restamp(CHILD, &active, &row(1, 1, None))
                .unwrap()
        );
        assert!(
            owners
                .measured_form_restamp(CHILD, &row(0, 1, Some(1)), &staged)
                .is_err()
        );
    }

    #[test]
    fn enum_and_filter_criterion_bind_only_their_typed_forms() {
        let body = crate::brace_list![
            Brace::num(1),
            crate::brace_list![
                Brace::num(0),
                crate::brace_list![
                    Brace::num(13),
                    header(CHILD),
                    Brace::num(0),
                    Brace::num(1),
                    crate::brace_list![Brace::num(0)]
                ]
            ],
            Brace::num(0)
        ];
        for kind in [kind_name::ENUM_KIND, kind_name::FILTER_CRITERION_KIND] {
            assert!(Owners::may_own_bodies(kind));
            let classes = crate::metadata_model::objects::owned_body_classes(kind).unwrap();
            let groups = classes
                .iter()
                .map(|(class, role)| {
                    if *role == kind_name::FORM_KIND {
                        collection(class, "1", &[CHILD])
                    } else {
                        collection(class, "0", &[])
                    }
                })
                .collect();
            let mut owners: Owners = HashMap::from([(PARENT.to_owned(), kind)]).into();
            owners.bind_children(PARENT, kind, &parent(groups)).unwrap();
            assert!(!owners.admits(CHILD));
            assert!(owners.bind_descriptor(OTHER, &body).is_err());
            owners.bind_descriptor(CHILD, &body).unwrap();
            assert_eq!(owners.role(CHILD, "0"), Some(BodyRole::Form));
        }
    }

    #[test]
    fn inherited_85_form_body_is_valid_only_as_an_existing_body() {
        let body = |layout, scalars| {
            deflate(
                format!(
                    "\u{feff}{{4,{layout},\"\",{{4,0,0,0,{{0}}}},{{0,0}},{{0,0}},{{0,0}},{{0,0}},{scalars}}}"
                )
                .as_bytes(),
            )
        };
        let imported = "{59,{59,0},0,0,0,0,0,0,0,0,0,0,0,0,0}";
        let form = body(imported, "0,0");
        validate_existing_body(BodyRole::Form, &form).unwrap();
        assert!(validate_body(BodyRole::Form, &form).is_err());
        assert!(validate_existing_body(BodyRole::Form, &body(imported, "0,1")).is_err());
        let unknown = "{59,{58,0},0,0,0,0,0,0,0,0,0,0,0,0,0}";
        assert!(validate_existing_body(BodyRole::Form, &body(unknown, "0,0")).is_err());
    }

    #[test]
    fn an_embedded_catalog_command_requires_matching_record_and_header_identities() {
        use crate::brace_list;

        let mut groups = catalog_groups();
        let classes = crate::metadata_model::objects::owned_body_classes("Catalog").unwrap();
        let index = classes
            .iter()
            .position(|(_, kind)| *kind == "Command")
            .unwrap();
        let class = classes[index].0;
        let command = |header_id| {
            let mut record = vec![Brace::num(0); 13];
            record[0] = Brace::num(9);
            record[9] = header(header_id);
            let body = brace_list![
                Brace::num(1),
                brace_list![
                    Brace::num(2),
                    Brace::atom(OTHER),
                    Brace::atom("078a6af8-d22c-4248-9c33-7e90075a3d2c")
                ],
                Brace::List(record)
            ];
            brace_list![
                Brace::atom(class),
                Brace::num(1),
                brace_list![
                    brace_list![
                        Brace::num(0),
                        brace_list![Brace::num(0), Brace::num(0), Brace::num(0), body]
                    ],
                    Brace::num(0)
                ]
            ]
        };
        let mut owners: Owners = HashMap::from([(PARENT.to_owned(), "Catalog")]).into();
        groups[index] = command(CHILD);
        assert!(
            owners
                .bind_children(PARENT, "Catalog", &parent(groups.clone()))
                .is_err()
        );
        assert!(!owners.admits(OTHER));
        groups[index] = command(OTHER);
        owners
            .bind_children(PARENT, "Catalog", &parent(groups))
            .unwrap();
        assert!(owners.admits(OTHER));
        assert_eq!(owners.role(OTHER, "2"), Some(BodyRole::Module));
        assert_eq!(owners.role(OTHER, "0"), None);
    }

    #[test]
    fn new_module_roles_require_the_measured_owner_and_exact_suffix() {
        for (kind, body, rejected) in [
            ("Constant", "0", "2"),
            ("InformationRegister", "1", "99"),
            ("AccumulationRegister", "1", "99"),
            ("AccountingRegister", "6", "99"),
            ("AccountingRegister", "7", "99"),
            ("CalculationRegister", "1", "99"),
            ("CalculationRegister", "2", "99"),
            ("CommonCommand", "2", "0"),
            ("HTTPService", "0", "1"),
            ("WebService", "0", "1"),
            ("Bot", "1", "0"),
            ("IntegrationService", "0", "1"),
            ("Sequence", "0", "1"),
        ] {
            let owners: Owners = HashMap::from([(PARENT.to_owned(), kind)]).into();
            assert!(owners.admits(PARENT), "{kind}");
            assert_eq!(owners.role(PARENT, body), Some(BodyRole::Module), "{kind}");
            assert_eq!(owners.role(PARENT, rejected), None, "{kind}");
        }
        for (kind, help) in [
            ("InformationRegister", "0"),
            ("AccumulationRegister", "0"),
            ("AccountingRegister", "5"),
            ("CalculationRegister", "0"),
        ] {
            let owners: Owners = HashMap::from([(PARENT.to_owned(), kind)]).into();
            assert_eq!(owners.role(PARENT, help), Some(BodyRole::UnchangedHelp));
        }

        let unmeasured: Owners = HashMap::from([(PARENT.to_owned(), "WebSocketClient")]).into();
        assert!(!unmeasured.admits(PARENT));
        assert_eq!(unmeasured.role(PARENT, "0"), None);
    }

    #[test]
    fn configuration_modules_only_use_the_bound_group_and_measured_roles() {
        let mut owners: Owners = HashMap::from([(CHILD.to_owned(), "CommonModule")]).into();
        assert!(
            owners
                .bind_configuration_modules(PARENT, CHILD.to_owned())
                .is_err()
        );
        owners
            .bind_configuration_modules(PARENT, OTHER.to_owned())
            .unwrap();
        assert!(owners.admits(PARENT));
        assert!(owners.admits(OTHER));
        for suffix in ["0", "5", "6", "7"] {
            assert_eq!(owners.role(OTHER, suffix), Some(BodyRole::Module));
            assert_eq!(owners.role(PARENT, suffix), None);
        }
        assert_eq!(owners.role(OTHER, "3"), None);
    }

    #[test]
    fn ownership_refuses_foreign_unknown_count_duplicate_and_reparented_collections_atomically() {
        let groups = catalog_groups();
        let mut owners: Owners = HashMap::from([
            (PARENT.to_owned(), "Catalog"),
            (OTHER.to_owned(), "Catalog"),
        ])
        .into();
        owners
            .bind_children(PARENT, "Catalog", &parent(groups.clone()))
            .unwrap();
        assert_eq!(owners.kinds.get(CHILD), Some(&"Form"));
        assert!(!owners.admits(CHILD));
        let mut reparent = parent(groups.clone());
        // Exact own identity is independently checked before collection traversal.
        reparent.as_list_mut().unwrap()[1] = header(OTHER);
        assert!(owners.bind_children(OTHER, "Catalog", &reparent).is_err());
        for variant in 0..8 {
            let mut bad = groups.clone();
            let index = bad
                .iter()
                .position(|g| g.as_list().unwrap().len() > 2)
                .unwrap();
            match variant {
                0 => {
                    bad[index].as_list_mut().unwrap()[0] = Brace::atom(
                        crate::metadata_model::objects::owned_body_classes("Document")
                            .unwrap()
                            .iter()
                            .find(|(_, kind)| *kind == "Form")
                            .unwrap()
                            .0,
                    )
                }
                1 => bad[index].as_list_mut().unwrap()[0] = Brace::atom(OTHER),
                2 => bad[index].as_list_mut().unwrap()[1] = Brace::num(2),
                3 => bad[index].as_list_mut().unwrap()[1] = Brace::atom("-1"),
                4 => bad.push(bad[index].clone()),
                5 => {
                    bad[index].as_list_mut().unwrap().push(Brace::atom(CHILD));
                    bad[index].as_list_mut().unwrap()[1] = Brace::num(2);
                }
                6 => bad[index].as_list_mut().unwrap()[2] = Brace::str(CHILD),
                7 => bad[index].as_list_mut().unwrap()[2] = Brace::atom(CHILD.to_uppercase()),
                _ => unreachable!(),
            }
            let mut fresh: Owners = HashMap::from([(PARENT.to_owned(), "Catalog")]).into();
            assert!(
                fresh
                    .bind_children(PARENT, "Catalog", &parent(bad))
                    .is_err(),
                "variant {variant}"
            );
            assert_eq!(fresh.kinds.len(), 1, "no partial binding");
        }
        let mut collision: Owners = HashMap::from([
            (PARENT.to_owned(), "Catalog"),
            (CHILD.to_owned(), "CommonModule"),
        ])
        .into();
        assert!(
            collision
                .bind_children(PARENT, "Catalog", &parent(groups))
                .is_err()
        );
    }

    #[test]
    fn empty_exchange_plan_collection_must_be_explicit() {
        let classes = crate::metadata_model::export::names::root_class_kinds();
        let class = classes
            .iter()
            .find(|(_, kind)| *kind == "ExchangePlan")
            .unwrap()
            .0;
        let empty = collection(class, "0", &[]);
        assert!(root_owners(&empty).unwrap().empty_exchange_plans);
        assert!(
            !root_owners(&collection(class, "1", &[CHILD]))
                .unwrap()
                .empty_exchange_plans
        );
        assert!(
            !root_owners(&collection(classes[0].0, "1", &[CHILD]))
                .unwrap()
                .empty_exchange_plans
        );
        assert!(root_owners(&crate::brace_list![empty.clone(), empty]).is_err());
    }

    #[test]
    fn root_binding_refuses_duplicate_malformed_noncanonical_and_cross_kind_ids() {
        let classes = crate::metadata_model::export::names::root_class_kinds();
        let row = collection(classes[0].0, "1", &[CHILD]);
        assert_eq!(
            root_owners(&row).unwrap().kinds.get(CHILD),
            Some(&classes[0].1)
        );
        for bad in [
            collection(classes[0].0, "-1", &[CHILD]),
            collection(classes[0].0, "2", &[CHILD]),
            collection(classes[0].0, "18446744073709551615", &[]),
            collection(classes[0].0, "2", &[CHILD, CHILD]),
            crate::brace_list![row.clone(), row.clone()],
            crate::brace_list![row.clone(), collection(classes[1].0, "1", &[CHILD])],
        ] {
            assert!(root_owners(&bad).is_err());
        }
    }

    #[test]
    fn retained_aliases_refuse_property_help_unknown_role_and_unmeasured_codec_changes() {
        let owners: Owners = HashMap::from([
            (PARENT.to_owned(), "CommonModule"),
            (CHILD.to_owned(), "CommonForm"),
            (OTHER.to_owned(), "AccountingRegister"),
        ])
        .into();
        let old_descriptor = deflate(b"\xef\xbb\xbf{1,\"old property\"}");
        let new_descriptor = deflate(b"\xef\xbb\xbf{1,\"new property\"}");
        assert!(validate_retained_alias(PARENT, &owners, &old_descriptor, &old_descriptor).is_ok());
        assert!(
            validate_retained_alias(PARENT, &owners, &old_descriptor, &new_descriptor).is_err()
        );
        let old_body = deflate(b"\xef\xbb\xbfFunction Marker() Export\nReturn \"A\";\nEndFunction");
        let new_body = deflate(b"\xef\xbb\xbfFunction Marker() Export\nReturn \"B\";\nEndFunction");
        assert!(
            validate_retained_alias(&format!("{PARENT}.0"), &owners, &old_body, &new_body).is_ok()
        );
        for unknown in [
            deflate(b"no BOM"),
            deflate(b"\xef\xbb\xbf{unknown wrapper}"),
            deflate(b"\xef\xbb\xbf\xff"),
        ] {
            assert!(
                validate_retained_alias(&format!("{PARENT}.0"), &owners, &old_body, &unknown)
                    .is_err()
            );
        }
        let old_help = deflate(b"unchanged help");
        let new_help = deflate(b"changed help");
        assert!(
            validate_retained_alias(&format!("{CHILD}.1"), &owners, &old_help, &old_help).is_ok()
        );
        assert!(
            validate_retained_alias(&format!("{CHILD}.1"), &owners, &old_help, &new_help).is_err()
        );
        for row in [
            format!("{PARENT}.1"),
            format!("{PARENT}.unknown"),
            format!("{OTHER}.0"),
            "unknown".to_owned(),
        ] {
            assert!(validate_retained_alias(&row, &owners, &old_body, &new_body).is_err());
        }
    }

    #[test]
    fn all_inflated_body_paths_require_complete_bounded_deflate_without_trailing_bytes() {
        let plain = b"\xef\xbb\xbf{1,0}";
        let complete = deflate(plain);
        assert_eq!(inflate(&complete).unwrap(), plain);
        for length in 0..complete.len() {
            assert!(inflate(&complete[..length]).is_err());
        }
        let mut encoder =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(plain).unwrap();
        encoder.flush().unwrap();
        assert!(inflate(encoder.get_ref()).is_err());
        let mut trailing = complete;
        trailing.push(0);
        assert!(inflate(&trailing).is_err());
        assert!(inflate(&deflate(&vec![0; MAX_PLAIN_ROW + 1])).is_err());
    }
}
