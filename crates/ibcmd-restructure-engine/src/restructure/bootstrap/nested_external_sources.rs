//! Initial service projection of the declared ExternalDataSource graph.
//! EDBT names are virtual and must never create physical SQL/File tables.
use std::collections::{BTreeMap, BTreeSet, HashMap};

use anyhow::{Context, Result, bail, ensure};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    common::Header,
    export::GeneratedTypeName,
    native_text,
    types::type_pattern,
    xml::{Element, MetadataXml},
    xml_names::is_ncname,
};
use ibcmd_restructure::{
    brace::{Brace, NIL_UUID, serialize_row},
    brace_list,
    schema::{
        TypeEntry, external_data_source_child_layout as eds, external_data_source_layout as root,
    },
    service_cache::rows,
};

use super::{ServiceRow, registry_only::VerifiedDescriptor};
use crate::restructure::{
    caches::{
        help_props::{Entry as PropertyEntry, HelpProps, initial_ref_type_property},
        names_tables::{Entry as NameEntry, NamesTables, TableRef},
        order::iteration_order,
        registry::initial_class,
        type_index::{Entry, Section, TypeSlot},
        xdto_types::{XdtoModel, nillable_property, primitive_property, reference_property},
    },
    names::{DbNames, deflate},
    plan::Running,
};
use crate::si::NewRecord;

use eds::initial_service as service;
use service::xdto::block;

#[path = "existing_eds.rs"]
pub(super) mod existing_eds;

pub(super) fn is_child(kind: &str) -> bool {
    matches!(
        kind,
        eds::TABLE_KIND | eds::CUBE_KIND | eds::DIMENSION_TABLE_KIND
    )
}
pub(super) fn is_family(kind: &str) -> bool {
    kind == root::KIND || is_child(kind)
}

fn class(kind: &str) -> Result<&'static str> {
    Ok(match kind {
        eds::TABLE_KIND => eds::ROOT_TABLES_COLLECTION,
        eds::CUBE_KIND => eds::ROOT_CUBES_COLLECTION,
        eds::DIMENSION_TABLE_KIND => eds::CUBE_DIMENSION_TABLES_COLLECTION,
        eds::FIELD_KIND => eds::FIELDS_COLLECTION,
        eds::DIMENSION_KIND => eds::CUBE_INLINE_DIMENSIONS_COLLECTION,
        eds::RESOURCE_KIND => eds::CUBE_INLINE_RESOURCES_COLLECTION,
        root::function::KIND => eds::ROOT_FORMULAS_COLLECTION,
        root::KIND => root::ROOT_CLASS,
        _ => bail!("unrepresented EDS registry class {kind}"),
    })
}

fn bool_prop(props: &Element, key: &str) -> Result<bool> {
    match props.child_text(key) {
        None | Some("false") => Ok(false),
        Some("true") => Ok(true),
        _ => bail!("invalid EDS {key}"),
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Member {
    header: Header,
    kind: String,
    pattern: Brace,
    source: String,
    nullable: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Descriptor {
    kind: String,
    header: Header,
    full: String,
    generated: Vec<GeneratedTypeName>,
    refs: Vec<String>,
    forms: Vec<String>,
    members: Vec<Member>,
    source: String,
    hierarchy: String,
    level: u64,
    hierarchical: bool,
    object_data: bool,
    keys: Vec<String>,
    flags: (u8, u8),
}

impl Descriptor {
    pub(super) fn decode(
        kind: &str,
        xml: &[u8],
        header: Header,
        context: &DescriptorContext,
    ) -> Result<Self> {
        let doc = MetadataXml::parse(xml)?;
        let object = doc.object()?;
        let props = object.child("Properties").context("EDS lacks Properties")?;
        ensure!(
            !header.name.contains('.'),
            "EDS metadata name is not a single logical path segment"
        );
        let full = context
            .index
            .objects_by_uuid
            .get(&header.uuid)
            .context("EDS has no closed logical identity")?
            .clone();
        let mut generated = Vec::new();
        if let Some(info) = object.child("InternalInfo") {
            for item in &info.children {
                let name = item.attr("name").context("EDS generated name")?;
                let value = context
                    .index
                    .generated_type(name)
                    .context("EDS generated type missing")?;
                generated.push(GeneratedTypeName {
                    name: name.to_owned(),
                    category: value.category.clone(),
                    type_id: value.type_id.clone(),
                    value_id: value.value_id.clone(),
                });
            }
        }
        let mut refs = Vec::new();
        let mut forms = Vec::new();
        let mut members = Vec::new();
        if let Some(children) = object.child("ChildObjects") {
            for child in &children.children {
                if is_child(&child.name) && child.attrs.is_empty() {
                    let name = format!("{full}.{}.{}", child.name, child.text);
                    let id = context
                        .index
                        .objects
                        .get(&name)
                        .context("EDS child is not a bound descriptor")?
                        .uuid
                        .clone();
                    refs.push(id);
                    continue;
                }
                if child.name == eds::FORM_KIND {
                    ensure!(
                        is_child(kind) && child.attrs.is_empty() && child.children.is_empty(),
                        "invalid EDS separate Form declaration"
                    );
                    // The direct Table/Cube envelope is independently
                    // evidenced; an unknown owner cannot use this lane.
                    ibcmd_metadata_model::metadata_model::common::owned_form_envelope_for_owner(
                        kind,
                    )?;
                    let name = format!("{full}.{}.{}", eds::FORM_KIND, child.text);
                    let form = context
                        .index
                        .objects
                        .get(&name)
                        .context("EDS Form is not a bound descriptor")?;
                    ensure!(
                        form.kind == eds::FORM_KIND && !forms.contains(&form.uuid),
                        "duplicate or mismatched EDS Form identity"
                    );
                    forms.push(form.uuid.clone());
                    continue;
                }
                let known_member = matches!(
                    child.name.as_str(),
                    eds::FIELD_KIND
                        | eds::DIMENSION_KIND
                        | eds::RESOURCE_KIND
                        | root::function::KIND
                );
                ensure!(
                    known_member,
                    "unmeasured EDS child service kind {}",
                    child.name
                );
                let header = super::restore_projected_header(Header::of_child(child)?);
                let cp = child.child("Properties").context("EDS member properties")?;
                ensure!(
                    !bool_prop(cp, "ReadOnly")?,
                    "unmeasured EDS ReadOnly field service"
                );
                ensure!(
                    context
                        .index
                        .uuid_of(&format!("{full}.{}.{}", child.name, header.name))
                        == Some(&header.uuid),
                    "EDS member identity is not bound"
                );
                ensure!(
                    is_ncname(&header.name),
                    "EDS member name is not an XDTO name"
                );
                members.push(Member {
                    header,
                    kind: child.name.clone(),
                    pattern: type_pattern(cp.child("Type"), context)?,
                    source: native_text(cp.child_text("NameInDataSource").unwrap_or_default()),
                    nullable: if child.name == eds::FIELD_KIND {
                        bool_prop(cp, "AllowNull")?
                    } else {
                        child.name == eds::DIMENSION_KIND
                    },
                });
            }
        }
        let keys = props
            .child("KeyFields")
            .map(|key| {
                key.children
                    .iter()
                    .map(|field| {
                        let prefix = format!("{full}.Field.");
                        let name = field
                            .text
                            .strip_prefix(&prefix)
                            .context("EDS key field outside table")?;
                        ensure!(
                            members
                                .iter()
                                .any(|m| m.kind == eds::FIELD_KIND && m.header.name == name),
                            "EDS key field missing"
                        );
                        Ok(name.to_owned())
                    })
                    .collect::<Result<Vec<_>>>()
            })
            .transpose()?
            .unwrap_or_default();
        let keyset: BTreeSet<_> = keys.iter().collect();
        ensure!(keyset.len() == keys.len(), "duplicate EDS key field");
        let object_data = props.child_text("TableDataType") == Some("ObjectData");
        if kind == eds::TABLE_KIND {
            ensure!(
                props.child_text("TableType") == Some("Table"),
                "unmeasured EDS non-table source relation"
            );
            ensure!(
                !object_data || keys.len() == 1,
                "EDS ObjectData requires a single native key field"
            );
            ensure!(
                !object_data
                    || members
                        .iter()
                        .filter(|m| keys.contains(&m.header.name))
                        .all(|m| !m.nullable),
                "unmeasured nullable ObjectData key"
            );
            ensure!(
                props
                    .child_text("TransactionsIsolationLevel")
                    .is_none_or(|v| v == service::AUTO_ISOLATION),
                "unmeasured EDS isolation mode"
            );
            ensure!(
                props
                    .child_text("ExpressionInDataSource")
                    .is_none_or(str::is_empty),
                "unmeasured EDS table expression"
            );
        }
        for field in ["QuickChoice", "ReadOnly", "IncludeHelpInContents"] {
            ensure!(!bool_prop(props, field)?, "unmeasured EDS {field} service");
        }
        for field in [
            "PresentationField",
            "ParentField",
            "DataVersionField",
            "InputByString",
            "Characteristics",
            "DataLockFields",
            "BasedOn",
            "DefaultObjectForm",
            "DefaultRecordForm",
            "DefaultListForm",
            "DefaultChoiceForm",
        ] {
            ensure!(
                props
                    .child(field)
                    .is_none_or(|node| node.children.is_empty() && node.text.is_empty()),
                "unmeasured EDS {field} service"
            );
        }
        let level = props.child_text("LevelNumber").unwrap_or("0").parse()?;
        ensure!(
            generated.iter().all(|g| is_ncname(&g.name)),
            "EDS generated XDTO name cannot be represented"
        );
        Ok(Self {
            kind: kind.to_owned(),
            header,
            full,
            generated,
            refs,
            forms,
            members,
            source: native_text(props.child_text("NameInDataSource").unwrap_or_default()),
            hierarchy: native_text(
                props
                    .child_text("HierarchyNameInDataSource")
                    .unwrap_or_default(),
            ),
            level,
            hierarchical: bool_prop(props, "Hierarchical")?,
            object_data,
            keys,
            flags: (
                u8::from(bool_prop(props, "IncludeHelpInContents")?),
                u8::from(bool_prop(props, "UseStandardCommands")?),
            ),
        })
    }
    fn type_id(&self, category: &str) -> Result<&str> {
        self.generated
            .iter()
            .find(|g| g.category == category)
            .map(|g| g.type_id.as_str())
            .context("EDS generated category missing")
    }
    fn slot(&self, category: &str, code: u32) -> Result<TypeSlot> {
        let g = self
            .generated
            .iter()
            .find(|g| g.category == category)
            .context("EDS TypeIndex category missing")?;
        Ok(TypeSlot {
            type_id: g.type_id.clone(),
            value_id: g.value_id.clone(),
            index: code,
        })
    }
    fn slots(&self) -> Result<Vec<TypeSlot>> {
        let codes = service::type_index(&self.kind, self.object_data)
            .context("internal EDS TypeIndex kind")?;
        codes
            .iter()
            .map(|(kind, code)| self.slot(kind, *code))
            .collect()
    }
    fn ref_id(&self) -> Result<&str> {
        if self.object_data || self.kind == eds::DIMENSION_TABLE_KIND {
            self.type_id("Ref")
        } else {
            Ok(NIL_UUID)
        }
    }

    /// The same direct-child traversal as initial publication: nested EDS
    /// child subtrees, inline typed members, then the separately bound
    /// managed Form cohort. All identities come from the closed source graph.
    pub(super) fn form_registry_members(
        &self,
        descriptors: &[super::owned_descriptors::OwnedDescriptor],
        forms: &ibcmd_restructure::descriptor::OwnedForms,
    ) -> Result<Vec<crate::si::RootMember>> {
        use crate::si::RootMember;
        ensure!(
            self.forms == forms.identities && forms.class == eds::forms_collection(&self.kind),
            "EDS owner Form collection differs from verified descriptor"
        );
        let mut result = Vec::new();
        for identity in &self.refs {
            let child = descriptors
                .iter()
                .find(|child| child.id == *identity)
                .context("EDS child registry identity missing from graph")?;
            let class = class(child.kind)?;
            ensure!(
                child.owner == self.header.uuid && child.class == class,
                "EDS direct child registry class or parent differs"
            );
            result.push(RootMember {
                uuid: identity.clone(),
                class: class.to_owned(),
            });
        }
        for member in &self.members {
            result.push(RootMember {
                uuid: member.header.uuid.clone(),
                class: class(&member.kind)?.to_owned(),
            });
        }
        result.extend(forms.identities.iter().map(|identity| RootMember {
            uuid: identity.clone(),
            class: forms.class.to_owned(),
        }));
        ensure!(
            result
                .iter()
                .map(|member| &member.uuid)
                .collect::<BTreeSet<_>>()
                .len()
                == result.len(),
            "duplicate EDS direct registry member"
        );
        Ok(result)
    }
}

struct Node {
    descriptor: Descriptor,
    children: Vec<Node>,
}
pub(super) struct Graph {
    root: Node,
}

impl Graph {
    pub(super) fn bind(
        owner: Descriptor,
        verified: &mut HashMap<String, VerifiedDescriptor>,
    ) -> Result<Self> {
        fn node(
            descriptor: Descriptor,
            verified: &mut HashMap<String, VerifiedDescriptor>,
        ) -> Result<Node> {
            let mut children = Vec::new();
            for id in &descriptor.refs {
                let next = verified
                    .remove(id)
                    .and_then(|x| x.external_source)
                    .context("unverified EDS nested descriptor")?;
                let valid_owner = matches!(
                    (descriptor.kind.as_str(), next.kind.as_str()),
                    (root::KIND, eds::TABLE_KIND | eds::CUBE_KIND)
                        | (eds::CUBE_KIND, eds::DIMENSION_TABLE_KIND)
                );
                ensure!(valid_owner, "invalid EDS owner chain");
                children.push(node(next, verified)?);
            }
            Ok(Node {
                descriptor,
                children,
            })
        }
        ensure!(owner.kind == root::KIND, "not EDS root");
        Ok(Self {
            root: node(owner, verified)?,
        })
    }
    fn nodes(&self) -> Vec<&Node> {
        let mut pending = vec![&self.root];
        let mut result = Vec::new();
        while let Some(node) = pending.pop() {
            result.push(node);
            pending.extend(node.children.iter().rev());
        }
        result
    }
    pub(super) fn records(
        &self,
        configuration: &str,
        classes: &mut Vec<String>,
        descriptors: &mut BTreeSet<String>,
        kinds: &mut BTreeMap<String, String>,
        owned_forms: Option<&super::owned_forms::InitialOwnedForms>,
    ) -> Result<Vec<NewRecord>> {
        fn emit(
            n: &Node,
            parent: &str,
            classes: &mut Vec<String>,
            out: &mut Vec<NewRecord>,
            owned_forms: Option<&super::owned_forms::InitialOwnedForms>,
        ) -> Result<()> {
            let d = &n.descriptor;
            out.push(record(
                &d.header,
                parent,
                class(&d.kind)?,
                d.flags,
                classes,
            )?);
            for next in &n.children {
                emit(next, &d.header.uuid, classes, out, owned_forms)?;
            }
            for member in &d.members {
                out.push(record(
                    &member.header,
                    &d.header.uuid,
                    class(&member.kind)?,
                    (0, 0),
                    classes,
                )?);
            }
            if !d.forms.is_empty() {
                let bound = owned_forms
                    .context("EDS Form service plan is absent")?
                    .records_for_parent(&d.header.uuid, classes)?;
                ensure!(
                    d.forms
                        .iter()
                        .map(String::as_str)
                        .eq(bound.iter().map(|record| record.uuid.as_str())),
                    "EDS Form registry records differ from the complete owner declaration"
                );
                out.extend(bound);
            }
            Ok(())
        }
        fn record(
            h: &Header,
            parent: &str,
            class: &str,
            flags: (u8, u8),
            classes: &mut Vec<String>,
        ) -> Result<NewRecord> {
            Ok(NewRecord {
                uuid: h.uuid.clone(),
                parent: parent.to_owned(),
                kind: initial_class(classes, class)?,
                name: h.name.clone(),
                synonyms: super::escaped_synonyms(h.synonym.clone()),
                flags,
            })
        }
        for node in self.nodes().into_iter().skip(1) {
            let d = &node.descriptor;
            ensure!(
                descriptors.insert(d.header.uuid.clone())
                    && kinds
                        .insert(d.header.uuid.clone(), d.kind.clone())
                        .is_none(),
                "duplicate EDS descriptor identity"
            );
        }
        let mut result = Vec::new();
        emit(&self.root, configuration, classes, &mut result, owned_forms)?;
        Ok(result)
    }
    pub(super) fn allocation_count(&self) -> usize {
        self.nodes().len() - 1
    }
    fn allocate(&self, running: &mut Running) -> Result<()> {
        for n in &self.root.children {
            for d in &n.children {
                running.allocate(&d.descriptor.header.uuid, root::VIRTUAL_TABLE_KIND)?;
            }
            running.allocate(&n.descriptor.header.uuid, root::VIRTUAL_TABLE_KIND)?;
        }
        Ok(())
    }
    pub(super) fn validate_generated(
        &self,
        all: &BTreeMap<uuid::Uuid, BTreeSet<uuid::Uuid>>,
        registry: &BTreeSet<uuid::Uuid>,
        declared: &BTreeSet<uuid::Uuid>,
    ) -> Result<()> {
        for n in self.nodes().into_iter().skip(1) {
            let owner = uuid::Uuid::parse_str(&n.descriptor.header.uuid)?;
            let mut seen = BTreeSet::new();
            for g in &n.descriptor.generated {
                for id in [&g.type_id, &g.value_id] {
                    let id = uuid::Uuid::parse_str(id)?;
                    ensure!(
                        !id.is_nil()
                            && seen.insert(id)
                            && !registry.contains(&id)
                            && !declared.contains(&id)
                            && ibcmd_restructure::service_cache::TYPE_SET_ORDER
                                .iter()
                                .all(|reserved| !reserved.eq_ignore_ascii_case(&id.to_string()))
                            && all
                                .get(&id)
                                .is_some_and(|owners| owners.len() == 1 && owners.contains(&owner)),
                        "EDS generated identity collision"
                    );
                }
            }
        }
        Ok(())
    }
    fn descriptor_by_type(&self, id: &str) -> Option<&Descriptor> {
        if id == NIL_UUID {
            return None;
        }
        self.nodes()
            .into_iter()
            .map(|n| &n.descriptor)
            .find(|d| d.ref_id().ok() == Some(id))
    }
}

/// Native first publication assigns the EDBT number range by ascending
/// external-source owner UUID, independently of Configuration.ChildObjects
/// order. Within each owner preserve the measured table order and the
/// dimension-table-before-cube allocation in `Graph::allocate`.
pub(super) fn allocate_in_native_order(graphs: &[Graph], running: &mut Running) -> Result<()> {
    let mut ordered = Vec::new();
    ordered.try_reserve_exact(graphs.len())?;
    for graph in graphs {
        let owner = uuid::Uuid::parse_str(&graph.root.descriptor.header.uuid)
            .context("EDS allocation owner identity")?;
        ensure!(!owner.is_nil(), "nil EDS allocation owner");
        ordered.push((owner, graph));
    }
    ordered.sort_unstable_by_key(|(owner, _)| *owner);
    ensure!(
        ordered
            .iter()
            .zip(ordered.iter().skip(1))
            .all(|((left, _), (right, _))| left != right),
        "duplicate EDS allocation owner"
    );
    for (_, graph) in ordered {
        graph.allocate(running)?;
    }
    Ok(())
}

pub(super) fn append_types(graphs: &[Graph], sections: &mut Vec<Section>) -> Result<()> {
    for kind in [eds::TABLE_KIND, eds::CUBE_KIND, eds::DIMENSION_TABLE_KIND] {
        let mut entries = Vec::new();
        for n in graphs
            .iter()
            .flat_map(Graph::nodes)
            .filter(|n| n.descriptor.kind == kind)
        {
            entries.push(Entry {
                object: n.descriptor.header.uuid.clone(),
                types: n.descriptor.slots()?,
            });
        }
        if !entries.is_empty() {
            let order = iteration_order(entries.iter().map(|e| e.object.as_str()))?
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>();
            let mut by = entries
                .into_iter()
                .map(|e| (e.object.clone(), e))
                .collect::<HashMap<_, _>>();
            sections.push(Section {
                class: class(kind)?.to_owned(),
                entries: order
                    .into_iter()
                    .map(|id| by.remove(&id).expect("declared EDS"))
                    .collect(),
            });
        }
    }
    Ok(())
}

fn number(d: &Descriptor, names: &DbNames) -> Result<u64> {
    names
        .number_of(&d.header.uuid, root::VIRTUAL_TABLE_KIND)
        .context("EDS virtual relation number missing")
}
fn virtual_name(d: &Descriptor, names: &DbNames) -> Result<String> {
    Ok(format!("{}{}", root::VIRTUAL_TABLE_KIND, number(d, names)?))
}

pub(super) fn append_names_help(
    graphs: &[Graph],
    names: &DbNames,
    table_names: &mut NamesTables,
    help: &mut HelpProps,
) -> Result<()> {
    for graph in graphs {
        for n in graph.nodes().into_iter().skip(1) {
            let d = &n.descriptor;
            let russian = d
                .full
                .split('.')
                .enumerate()
                .map(|(i, x)| {
                    if i % 2 == 0 {
                        service::russian_kind(x)
                    } else {
                        x
                    }
                })
                .collect::<Vec<_>>()
                .join(".");
            let reference = d.ref_id()?;
            table_names.entries.push(NameEntry {
                name: d.full.clone(),
                russian_name: russian,
                object: d.header.uuid.clone(),
                a: 1,
                b: 0,
                table: Some(TableRef {
                    sql: virtual_name(d, names)?,
                    number: number(d, names)?,
                    type_id: reference.to_owned(),
                }),
            });
            if reference != NIL_UUID {
                help.entries.push(PropertyEntry {
                    key: d.header.uuid.clone(),
                    props: vec![initial_ref_type_property(reference)],
                });
            }
        }
    }
    Ok(())
}

fn pattern_item(pattern: &Brace) -> Result<&[Brace]> {
    let [tag, item] = pattern.as_list().context("EDS column type pattern")? else {
        bail!("EDS columns require a native single type")
    };
    ensure!(tag.as_str() == Some("Pattern"), "invalid EDS pattern");
    item.as_list().context("EDS type item")
}
fn reference_id(m: &Member) -> Result<Option<&str>> {
    let fields = pattern_item(&m.pattern)?;
    if let [kind, id] = fields
        && kind.as_str() == Some("#")
    {
        return Ok(id.as_atom());
    }
    Ok(None)
}
fn column(m: &Member) -> Result<(TypeEntry, &'static str)> {
    let f = pattern_item(&m.pattern)?;
    let tag = f.first().and_then(Brace::as_str).context("EDS type tag")?;
    ensure!(
        tag != service::REFERENCE_PATTERN || reference_id(m)? == Some(service::UUID_TYPE),
        "unmeasured EDS platform/reference field type"
    );
    let num = |i: usize| -> Result<u64> {
        f.get(i)
            .and_then(Brace::as_atom)
            .context("EDS qualifier missing")?
            .parse()
            .context("invalid EDS qualifier")
    };
    Ok(match tag {
        service::BINARY_PATTERN => {
            let length = if f.len() == 1 { 0 } else { num(1)? };
            let variable = f.len() == 1 || num(2)? != 0;
            ensure!(
                length < 0x8000_0000,
                "EDS binary width outside native representation"
            );
            (
                TypeEntry::new(
                    "B",
                    length | if variable { 0x8000_0000 } else { 0 },
                    0,
                    "",
                    0,
                ),
                service::BINARY_TYPE,
            )
        }
        _ => {
            let mut t = crate::restructure::catalog::type_entries(&m.pattern)?;
            ensure!(t.len() == 1, "unmeasured EDS physical type");
            let ty = t.remove(0);
            let label = match ty.tag.as_str() {
                service::STRING => service::STRING_TYPE,
                service::NUMBER => service::NUMERIC_TYPE,
                service::BOOLEAN => service::BOOLEAN_TYPE,
                service::DATE => service::DATETIME_TYPE,
                service::BINARY => service::BINARY_TYPE,
                _ => bail!("unrepresented EDS physical type"),
            };
            (ty, label)
        }
    })
}
fn counted(rows: Vec<Brace>) -> Brace {
    Brace::List(
        std::iter::once(Brace::atom(rows.len()))
            .chain(rows)
            .collect(),
    )
}
fn empty() -> Brace {
    brace_list![Brace::num(0)]
}
fn field(name: &str, nullable: bool, ty: TypeEntry, source: &str) -> Brace {
    brace_list![
        Brace::str(format!("_{name}")),
        Brace::flag(nullable),
        counted(vec![ty.to_brace()]),
        Brace::str(source),
        Brace::num(0)
    ]
}
fn table(d: &Descriptor, names: &DbNames, fields: Vec<Brace>, source: &str) -> Result<Brace> {
    Ok(brace_list![
        Brace::str(virtual_name(d, names)?),
        Brace::str("N"),
        Brace::atom(number(d, names)?),
        Brace::str(""),
        counted(fields),
        empty(),
        empty(),
        Brace::num(1),
        Brace::str("S"),
        empty(),
        empty(),
        Brace::str(source),
        Brace::num(0),
        Brace::num(0)
    ])
}
fn dim_source(d: &Descriptor, field: &str, kind: &str, coordinate: u8) -> String {
    let hierarchy = if d.hierarchy.is_empty() {
        "0"
    } else {
        &d.hierarchy
    };
    format!(
        "Dimension:{}:{hierarchy}:{}:{}:{field}:{kind}:{coordinate}:1",
        u8::from(d.hierarchical),
        d.source,
        d.level
    )
}
fn dim_ref(table: &str, ordinal: i64) -> TypeEntry {
    TypeEntry::new("S", 0x8000_0000 | 1000, 0, table, ordinal)
}

pub(super) fn owner_states(graphs: &[Graph], names: &DbNames) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut states = BTreeMap::new();
    for g in graphs {
        let mut rows = Vec::new();
        for n in &g.root.children {
            let d = &n.descriptor;
            let mut fields = Vec::new();
            match d.kind.as_str() {
                eds::TABLE_KIND => {
                    for m in &d.members {
                        let (mut ty, _) = column(m)?;
                        if d.object_data && d.keys.contains(&m.header.name) {
                            ty.reference = virtual_name(d, names)?;
                            ty.k = 2;
                        }
                        fields.push(field(&m.header.name, m.nullable, ty, &m.source));
                    }
                    rows.push(table(d, names, fields, &d.source)?);
                }
                eds::CUBE_KIND => {
                    for m in &d.members {
                        if m.kind == eds::DIMENSION_KIND {
                            let id = reference_id(m)?
                                .context("EDS Dimension must have a measured Ref type")?;
                            let dim = g
                                .descriptor_by_type(id)
                                .context("EDS Dimension Ref is not a dimension table")?;
                            ensure!(
                                n.children
                                    .iter()
                                    .any(|n| n.descriptor.header.uuid == dim.header.uuid),
                                "EDS dimension belongs to another cube"
                            );
                            fields.push(field(
                                &m.header.name,
                                true,
                                dim_ref(&virtual_name(dim, names)?, 3),
                                &dim_source(dim, "[MEMBER_UNIQUE_NAME]", "StringType", 0),
                            ));
                        } else {
                            let (ty, label) = column(m)?;
                            let measured =
                                matches!(label, service::STRING_TYPE | service::NUMERIC_TYPE);
                            ensure!(measured, "unmeasured EDS OLAP measure type");
                            fields.push(field(
                                &m.header.name,
                                true,
                                ty,
                                &format!("Measure:{}:{label}:0", m.source),
                            ));
                        }
                    }
                    rows.push(table(d, names, fields, &d.source)?);
                    for t in &n.children {
                        let dim = &t.descriptor;
                        let edbt = virtual_name(dim, names)?;
                        let mut fs = Vec::new();
                        for m in &dim.members {
                            let (ty, label) = column(m)?;
                            ensure!(
                                label == service::STRING_TYPE,
                                "unmeasured EDS OLAP dimension field type"
                            );
                            fs.push(field(
                                &m.header.name,
                                m.nullable,
                                ty,
                                &dim_source(dim, &m.source, label, 3),
                            ));
                        }
                        fs.push(field(
                            "MEMBER_UNIQUE_NAME",
                            true,
                            dim_ref(&edbt, 2),
                            &dim_source(dim, "[MEMBER_UNIQUE_NAME]", "StringType", 0),
                        ));
                        fs.push(field(
                            "PARENT_UNIQUE_NAME",
                            true,
                            dim_ref(&edbt, 3),
                            &dim_source(dim, "[PARENT_UNIQUE_NAME]", "StringType", 2),
                        ));
                        rows.push(table(
                            dim,
                            names,
                            fs,
                            &format!("{}+{}", d.source, dim.source),
                        )?);
                    }
                }
                _ => bail!("unmeasured EDS virtual table"),
            }
        }
        if !rows.is_empty() {
            states.insert(
                g.root.descriptor.header.uuid.clone(),
                serialize_row(&brace_list![
                    Brace::num(1),
                    brace_list![Brace::num(0), counted(rows)]
                ]),
            );
        }
    }
    Ok(states)
}

fn xdto_name(d: &Descriptor, category: &str) -> Result<String> {
    d.generated
        .iter()
        .find(|g| g.category == category)
        .map(|g| g.name.clone())
        .context("EDS XDTO category missing")
}
fn property(m: &Member, g: &Graph, lower: bool) -> Result<String> {
    if m.nullable && m.kind == eds::FIELD_KIND {
        return Ok(nillable_property(&m.header.name, lower));
    }
    if let Some(id) = reference_id(m)?
        && let Some(d) = g.descriptor_by_type(id)
    {
        return Ok(reference_property(
            &m.header.name,
            &xdto_name(d, "Ref")?,
            lower,
        ));
    }
    let (ty, _) = column(m)?;
    let name = match ty.tag.as_str() {
        service::STRING => "xs:string",
        service::NUMBER => "xs:decimal",
        service::BOOLEAN => "xs:boolean",
        service::DATE => "xs:dateTime",
        service::BINARY if reference_id(m)? == Some(service::UUID_TYPE) => {
            return Ok(service::xdto::uuid_property(&m.header.name));
        }
        service::BINARY => "xs:base64Binary",
        _ => bail!("unmeasured EDS XDTO property"),
    };
    Ok(primitive_property(&m.header.name, name, lower))
}
fn record_set(d: &Descriptor) -> Result<String> {
    let record = xdto_name(d, "Record")?;
    Ok(service::xdto::record_set(
        &xdto_name(d, "RecordSet")?,
        &record,
    ))
}

/// A Table's contiguous XDTO type group. Both initial and existing
/// publication use the same generated identities, property order and keys.
fn table_xdto(d: &Descriptor, g: &Graph) -> Result<String> {
    let fields = d
        .members
        .iter()
        .map(|m| property(m, g, false))
        .collect::<Result<Vec<_>>>()?;
    let mut content = String::new();
    if d.object_data {
        let key = d
            .members
            .iter()
            .find(|m| d.keys.contains(&m.header.name))
            .context("EDS object key")?;
        let mut value = key.clone();
        value.header.name = "value".into();
        content.push_str(&block(
            &xdto_name(d, "Ref")?,
            vec![property(&value, g, false)?],
        ));
        content.push_str(&block(&xdto_name(d, "Object")?, fields));
    } else {
        let keys = d
            .keys
            .iter()
            .map(|k| {
                d.members
                    .iter()
                    .find(|m| m.header.name == *k)
                    .context("EDS key field")
                    .and_then(|m| property(m, g, false))
            })
            .collect::<Result<Vec<_>>>()?;
        content.push_str(&block(&xdto_name(d, "RecordKey")?, keys));
        content.push_str(&block(&xdto_name(d, "Record")?, fields));
        content.push_str(&record_set(d)?);
    }
    Ok(content)
}

pub(super) fn append_xdto(graphs: &[Graph], model: &mut XdtoModel) -> Result<()> {
    let mut content = String::new();
    for g in graphs {
        for n in g
            .root
            .children
            .iter()
            .filter(|n| n.descriptor.kind == eds::TABLE_KIND)
        {
            content.push_str(&table_xdto(&n.descriptor, g)?);
        }
    }
    // Native XDTO emits every dimension-table Ref/Object group after the
    // Table groups and before *any* Cube Record groups. Keep the declaration
    // order inside each of those phases; the DBNames number order is separate.
    for g in graphs {
        for n in g
            .root
            .children
            .iter()
            .filter(|n| n.descriptor.kind == eds::CUBE_KIND)
        {
            for t in &n.children {
                let dim = &t.descriptor;
                content.push_str(&block(
                    &xdto_name(dim, "Ref")?,
                    vec![nillable_property("value", false)],
                ));
                content.push_str(&block(
                    &xdto_name(dim, "Object")?,
                    dim.members
                        .iter()
                        .map(|m| property(m, g, false))
                        .collect::<Result<Vec<_>>>()?,
                ));
            }
        }
    }
    for g in graphs {
        for n in g
            .root
            .children
            .iter()
            .filter(|n| n.descriptor.kind == eds::CUBE_KIND)
        {
            let d = &n.descriptor;
            content.push_str(&block(
                &xdto_name(d, "RecordKey")?,
                d.members
                    .iter()
                    .filter(|m| m.kind == eds::DIMENSION_KIND)
                    .map(|m| property(m, g, true))
                    .collect::<Result<Vec<_>>>()?,
            ));
            content.push_str(&block(
                &xdto_name(d, "Record")?,
                d.members
                    .iter()
                    .map(|m| property(m, g, false))
                    .collect::<Result<Vec<_>>>()?,
            ));
            content.push_str(&record_set(d)?);
        }
    }
    let end = model
        .xml
        .find(service::xdto::FIRST_OBJECT_TYPE)
        .or_else(|| model.xml.find(service::xdto::END_PACKAGE))
        .context("EDS XDTO package end")?;
    model.xml.insert_str(end, &content);
    Ok(())
}

pub(super) fn append_no_physical(
    graphs: &[Graph],
    names: &DbNames,
    service: &mut BTreeMap<&'static str, Vec<u8>>,
) -> Result<()> {
    if graphs.iter().all(|graph| graph.allocation_count() == 0) {
        return Ok(());
    }
    let mut table_names = NamesTables::parse(&service[rows::NAMES_TABLES])?;
    let mut help = HelpProps::parse(&service[rows::HELP_PROPS])?;
    append_names_help(graphs, names, &mut table_names, &mut help)?;
    service.insert(rows::NAMES_TABLES, table_names.render());
    service.insert(rows::HELP_PROPS, help.render());
    let mut model = XdtoModel::parse(&service[rows::XDTO])?;
    append_xdto(graphs, &mut model)?;
    service.insert(rows::XDTO, model.render());
    Ok(())
}

pub(super) fn apply_owner_states(
    files: &mut [ServiceRow],
    graphs: &[Graph],
    names: &DbNames,
) -> Result<()> {
    for (owner, bytes) in owner_states(graphs, names)? {
        let name = format!("{}{owner}_{}", root::FILE_OWNER_PREFIX, uuid::Uuid::nil());
        let row = files
            .iter_mut()
            .find(|r| r.name == name)
            .context("EDS Files owner row missing")?;
        row.bytes = deflate(&bytes)?;
    }
    Ok(())
}
