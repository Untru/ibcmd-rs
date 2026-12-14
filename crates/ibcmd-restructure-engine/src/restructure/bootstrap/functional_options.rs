//! Functional-option location and inverse content mapping for first apply.
use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    brace::{Brace, serialize_row},
    common::Header,
    xml::MetadataXml,
};
use ibcmd_restructure::service_cache::FUNCTIONAL_OPTION_CONTENT_MEMBER;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

pub(super) struct FunctionalOption {
    pub uuid: String,
    location: String,
    content: Vec<String>,
}

impl FunctionalOption {
    pub(super) fn validate_location(
        &self,
        constants: &[super::constants::Constant],
        registers: &[super::information_registers::InformationRegister],
        refs: &crate::restructure::entry::RefTables,
    ) -> Result<()> {
        use ibcmd_restructure::schema::{FieldEntry, SqlType, field_columns};

        let mut locations = constants
            .iter()
            .filter(|item| item.uuid == self.location)
            .map(|item| (&item.name, super::constants::physical_types(item, refs)))
            .chain(
                registers
                    .iter()
                    .flat_map(|register| register.resources())
                    .filter(|member| member.header.uuid == self.location)
                    .map(|member| {
                        (
                            &member.header.name,
                            crate::restructure::entry::pattern_types(&member.pattern, refs),
                        )
                    }),
            );
        let (name, types) = locations
            .next()
            .context("functional option location has no represented physical store")?;
        ensure!(
            locations.next().is_none(),
            "functional option has ambiguous physical store"
        );
        let field = FieldEntry::new(name, false, types?);
        let columns = field_columns(&field)?;
        let boolean = matches!(
            (field.types.as_slice(), columns.as_slice()),
            ([_], [column]) if column.sql_type == SqlType::Boolean
        );
        ensure!(boolean, "functional option requires a boolean store");
        Ok(())
    }
}

pub(super) fn decode(
    xml: &[u8],
    header: &Header,
    compiler: &DescriptorContext,
) -> Result<FunctionalOption> {
    let doc = MetadataXml::parse(xml)?;
    let props = doc
        .object()?
        .child("Properties")
        .context("functional option properties")?;
    let resolve = |name: &str| -> Result<String> {
        let id = compiler
            .index
            .uuid_of(name)
            .context("unbound functional option metadata target")?;
        ensure!(
            super::wire_uuid(id).is_ok(),
            "invalid functional option metadata target"
        );
        Ok(id.to_owned())
    };
    let location = resolve(
        props
            .child_text("Location")
            .context("functional option location")?,
    )?;
    let content_node = props
        .child("Content")
        .context("functional option content")?;
    let mut content = Vec::new();
    let mut seen = BTreeSet::new();
    for object in &content_node.children {
        ensure!(
            object.name == FUNCTIONAL_OPTION_CONTENT_MEMBER,
            "unrepresented functional option content"
        );
        let id = resolve(&object.text)?;
        ensure!(
            seen.insert(super::wire_uuid(&id)?),
            "duplicate functional option content identity"
        );
        content.push(id);
    }
    Ok(FunctionalOption {
        uuid: header.uuid.clone(),
        location,
        content,
    })
}

pub(super) fn content_cache(
    options: &[FunctionalOption],
    registered: &BTreeMap<Uuid, (&str, usize)>,
) -> Result<Vec<u8>> {
    // Native walks the eligible targets in registry preorder, not the
    // option's Content list. The shared hash-map traversal then determines
    // serialization. Reversing 24 target references leaves the native
    // cache unchanged, including colliding UUIDs and the ninth insertion.
    let mut entries = BTreeMap::<usize, (&str, Vec<&str>)>::new();
    for option in options {
        for id in &option.content {
            let (class, position) = registered
                .get(&Uuid::parse_str(id)?)
                .context("functional option content is not a registered metadata identity")?;
            let visible =
                ibcmd_restructure::service_cache::functional_option_cache::visibility(class)
                    .context("functional option content has an unmeasured registry class")?;
            if !visible {
                continue;
            }
            entries
                .entry(*position)
                .or_insert_with(|| (id, Vec::new()))
                .1
                .push(&option.uuid);
        }
    }
    let entries = entries.into_values().collect::<Vec<_>>();
    let mut table = crate::restructure::caches::order::MsvcTable::new();
    for (target, _) in &entries {
        table.insert(crate::restructure::caches::order::uuid_hash(target)?);
    }
    let mut body = vec![Brace::atom(entries.len())];
    for &position in table.order() {
        let (target, ids) = &entries[position];
        body.push(Brace::atom(target));
        body.push(Brace::atom(ids.len()));
        body.extend(ids.iter().map(Brace::atom));
    }
    Ok(serialize_row(&Brace::List(vec![
        Brace::num(0),
        Brace::List(body),
    ])))
}
