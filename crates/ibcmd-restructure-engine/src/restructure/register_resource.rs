//! Tail additions to an existing main-configuration independent information register.

use std::collections::BTreeSet;

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::brace::{Brace, parse_row};
use ibcmd_restructure::descriptor::register::{
    ATTRIBUTES, DIMENSIONS, InformationRegister, RESOURCES, same_member_layout, simple_new_resource,
};
use ibcmd_restructure::extension::{SchemaPlan, TableChange};
use sha2::{Digest, Sha256};

use crate::restructure::caches::members::{Member, attribute_member};
use crate::restructure::caches::plan::CacheRow;
use crate::restructure::catalog::type_entries;
use crate::restructure::extensions::{self, ChangedObject};
use crate::restructure::names::{DbNames, inflate, next_number, version_row};
use crate::restructure::new_storage;
use crate::restructure::plan::{Inputs, Plan, PlanOptions};
use crate::restructure::schema::{DbSchema, FieldEntry, TableView, insert_field};
use crate::si::{self, Insertion, NewRecord};
use crate::text::hex_upper;

pub struct ResourceRequest<'a> {
    pub owner: &'a str,
    pub name: &'a str,
    pub resources: &'a BTreeSet<String>,
}

struct Append {
    owner: String,
    name: String,
    retained: usize,
    resources: Vec<Member>,
}

pub struct ResourcePlan {
    names_and_schema: Plan,
    schema: SchemaPlan,
    appends: Vec<Append>,
    pub created_caches: Vec<CacheRow>,
    created_descriptions: Vec<String>,
}

fn stage_register(bytes: &[u8]) -> Result<Brace> {
    parse_row(&inflate(bytes)?)
}

impl ResourcePlan {
    pub fn build(
        inputs: &Inputs,
        options: &PlanOptions,
        requests: &[ResourceRequest<'_>],
        new_objects: &[new_storage::Request<'_>],
        new_exchange_members: &BTreeSet<String>,
    ) -> Result<Self> {
        ensure!(
            !options.skip_registry,
            "resource additions require the object registry"
        );
        let schema = DbSchema::parse(&inputs.schema)?;
        let mut names = DbNames::parse_row(&inputs.main_names)?;
        let extension_names = inputs
            .extension_names
            .iter()
            .map(|(_, row)| DbNames::parse_row(row))
            .collect::<Result<Vec<_>>>()?;
        let mut number = next_number(std::iter::once(&names).chain(&extension_names));
        let (mut changes, created_caches, created_descriptions) = if new_objects.is_empty() {
            (Vec::new(), Vec::new(), Vec::new())
        } else {
            let created = new_storage::plan(
                inputs,
                new_objects,
                new_exchange_members,
                &mut names,
                &mut number,
            )?;
            (created.changes, created.caches, created.descriptions)
        };
        let mut appends = Vec::new();

        for request in requests {
            let (append, change) =
                plan_append(inputs, &schema, &mut names, &mut number, request)
                    .with_context(|| format!("InformationRegister.{}", request.name))?;
            appends.push(append);
            changes.push(change);
        }

        let schema = SchemaPlan::build(&inputs.schema, &changes)?;
        let version = options
            .names_version
            .clone()
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let names_and_schema = Plan {
            objects: Vec::new(),
            new_schema: schema.after.clone(),
            new_names_text: names.to_text(),
            new_names_row: names.to_row()?,
            names_version_row: version_row(&version),
            old_schema_sha256: hex_upper(&Sha256::digest(&inputs.schema)),
            old_names_size: inputs.main_names.len(),
            old_names_sha256: hex_upper(&Sha256::digest(&inputs.main_names)),
            method: options.method,
            caches: Vec::new(),
        };
        Ok(Self {
            names_and_schema,
            schema,
            appends,
            created_caches,
            created_descriptions,
        })
    }

    pub fn phase_sql(&self, now: &str) -> Result<String> {
        self.names_and_schema
            .phase_sql_with_ddl(now, &self.schema.main_ddl()?)
    }

    pub fn tables(&self) -> impl Iterator<Item = &str> {
        self.schema
            .tables
            .iter()
            .map(|table| table.after.name.as_str())
    }

    pub fn descriptions(&self) -> impl Iterator<Item = String> + '_ {
        self.created_descriptions
            .iter()
            .cloned()
            .chain(self.appends.iter().map(|append| {
                let names = append.resources[append.retained..]
                    .iter()
                    .map(|member| member.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "InformationRegister.{}: appended resources {names}",
                    append.name
                )
            }))
    }

    pub fn update_registry(&self, text: &[u8]) -> Result<Vec<u8>> {
        if self.appends.is_empty() {
            return Ok(text.to_vec());
        }
        let main = si::parse(text)?;
        let kind = main
            .kind_of_class(RESOURCES)
            .context("the registry lacks the resource class")?;
        let mut insertions = Vec::new();
        let mut synonyms = Vec::new();
        for append in &self.appends {
            let index = main
                .index_of(&append.owner)
                .context("the registry lacks the register")?;
            let children: Vec<_> = main
                .children(index)
                .into_iter()
                .filter(|&index| main.records[index].kind == kind)
                .collect();
            let (retained, tail) = append.resources.split_at(append.retained);
            ensure!(
                children.len() == retained.len(),
                "the registry resource count differs"
            );
            for (index, resource) in children.into_iter().zip(retained) {
                let record = &main.records[index];
                ensure!(
                    record.uuid == resource.uuid && record.name == resource.name,
                    "the registry resource prefix differs"
                );
                synonyms.push((index, registry_synonyms(resource)));
            }
            let at = main.place(
                &append.owner,
                kind,
                retained.last().map(|member| member.uuid.as_str()),
                None,
            )?;
            let records = tail
                .iter()
                .map(|resource| NewRecord {
                    uuid: resource.uuid.clone(),
                    parent: append.owner.clone(),
                    kind,
                    name: resource.name.clone(),
                    synonyms: registry_synonyms(resource),
                    flags: (0, 0),
                })
                .collect();
            insertions.push(Insertion { at, records });
        }
        let (localized, _) = si::set_synonyms(text, &main, &synonyms)?;
        si::insert_records(&localized, &si::parse(&localized)?, &insertions)
    }
}

fn registry_synonyms(member: &Member) -> Vec<(String, String)> {
    member
        .synonyms
        .iter()
        .map(|(language, text)| (language.clone(), text.replace('"', "\"\"")))
        .collect()
}

fn read_image(
    register: &InformationRegister<'_>,
    request: &ResourceRequest<'_>,
) -> Result<RegisterImage> {
    let header = register
        .owner_header()
        .context("unmodeled register owner header")?;
    ensure!(
        register.simple_independent()
            && header.at(&[1, 2]).and_then(Brace::as_atom) == Some(request.owner)
            && header.at(&[2]).and_then(Brace::as_str) == Some(request.name),
        "the descriptor must describe the requested independent non-periodic register"
    );
    let decode = |items: &[Brace]| {
        items
            .iter()
            .map(attribute_member)
            .collect::<Result<Vec<_>>>()
    };
    Ok(RegisterImage {
        resources: decode(register.resources)?,
        dimensions: decode(register.dimensions)?,
        attributes: decode(register.attributes)?,
    })
}

struct RegisterImage {
    resources: Vec<Member>,
    dimensions: Vec<Member>,
    attributes: Vec<Member>,
}

impl RegisterImage {
    fn aliases(&self) -> Vec<(&str, &str, &str)> {
        [
            (RESOURCES, &self.resources),
            (DIMENSIONS, &self.dimensions),
            (ATTRIBUTES, &self.attributes),
        ]
        .into_iter()
        .flat_map(|(class, members)| {
            members
                .iter()
                .map(move |member| (class, member.uuid.as_str(), member.name.as_str()))
        })
        .collect()
    }

    fn fields(&self) -> impl Iterator<Item = &Member> {
        self.dimensions
            .iter()
            .chain(&self.resources)
            .chain(&self.attributes)
    }
}

fn plan_append(
    inputs: &Inputs,
    schema: &DbSchema,
    names: &mut DbNames,
    number: &mut u64,
    request: &ResourceRequest<'_>,
) -> Result<(Append, TableChange)> {
    let owner = request.owner;
    let original = stage_register(
        inputs
            .staged
            .old_descriptors
            .get(owner)
            .context("active register missing")?,
    )?;
    let staged = stage_register(
        inputs
            .staged
            .new_descriptors
            .get(owner)
            .context("staged register missing")?,
    )?;
    let original =
        InformationRegister::parse(&original).context("unmodeled active register descriptor")?;
    let staged =
        InformationRegister::parse(&staged).context("unmodeled staged register descriptor")?;
    ensure!(
        original.same_owner_layout(&staged),
        "the register owner layout changed"
    );
    let old = read_image(&original, request)?;
    let new = read_image(&staged, request)?;
    let retained = old.resources.len();
    ensure!(new.resources.len() > retained, "the register did not grow");
    let added = &new.resources[retained..];
    for (previous, next) in [
        (original.dimensions, staged.dimensions),
        (original.resources, &staged.resources[..retained]),
        (original.attributes, staged.attributes),
    ] {
        ensure!(
            previous.len() == next.len()
                && previous
                    .iter()
                    .zip(next)
                    .all(|(a, b)| same_member_layout(a, b)),
            "the register's existing members changed identity, order or storage"
        );
    }
    let added_names = added
        .iter()
        .map(|member| member.name.clone())
        .collect::<BTreeSet<_>>();
    ensure!(
        added_names.len() == added.len() && &added_names == request.resources,
        "the staged resources and the semantic check disagree"
    );

    let table_number = names
        .number_of(owner, "InfoRg")
        .context("register missing in DBNames")?;
    let table_name = format!("InfoRg{table_number}");
    extensions::check_register_resource_append(
        &inputs.extensions,
        ChangedObject {
            uuid: owner,
            kind: "InformationRegister",
            name: request.name,
            table: &table_name,
        },
        &old.aliases(),
        &new.aliases(),
    )?;
    let pos = schema
        .position(&table_name)
        .context("register missing in DBSchema")?;
    let before = schema.tables()[pos].clone();
    let view = TableView::new(&before)?;
    let fields = view.fields()?;
    ensure!(
        view.subtables()?.is_empty(),
        "the register has a nested table"
    );
    ensure!(
        fields.len() >= old.fields().count(),
        "the register fields are incomplete"
    );
    for (field, member) in fields.iter().zip(old.fields()) {
        let member_number = names
            .number_of(&member.uuid, "Fld")
            .context("member missing in DBNames")?;
        ensure!(
            field.name == format!("Fld{member_number}"),
            "the register field order differs"
        );
    }

    let mut after = before.clone();
    for (offset, member) in added.iter().enumerate() {
        ensure!(
            simple_new_resource(&staged.resources[retained + offset])
                && names.entries_of(&member.uuid).next().is_none(),
            "resource {} has unsupported flags or an existing storage number",
            member.name
        );
        let types = type_entries(&member.pattern)?;
        ensure!(
            matches!(types.as_slice(), [ty] if matches!(ty.tag.as_str(), "L" | "N" | "T" | "S")),
            "resource {} must have one primitive type",
            member.name
        );
        names.append(&member.uuid, "Fld", *number)?;
        let field = FieldEntry::new(&format!("Fld{number}"), false, types);
        *number = number.checked_add(1).context("DBNames number overflow")?;
        insert_field(&mut after, old.dimensions.len() + retained + offset, &field)?;
    }

    Ok((
        Append {
            owner: owner.to_owned(),
            name: request.name.to_owned(),
            retained,
            resources: new.resources,
        },
        TableChange {
            before: Some(before),
            after,
        },
    ))
}
