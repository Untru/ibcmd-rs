//! Narrow, native-proven equivalence for CFE bootstrap's export proof (#577).
//!
//! The native round trip may change the QName spelling of a type reference,
//! write a proven external type as TypeId, or supply a missing independent
//! register dimension's TypeReductionMode, or restore the evidenced defaults
//! of enum and catalog standard attributes. Compare every other byte, rather
//! than canonicalizing the entire XML document.

use crate::mssql_dump::extension::ResolvedIndexes;
use quick_xml::{
    NsReader,
    events::Event,
    name::{QName, ResolveResult},
};
use std::ops::Range;

const MD: &[u8] = b"http://v8.1c.ru/8.3/MDClasses";
const CORE: &[u8] = b"http://v8.1c.ru/8.1/data/core";
const CURRENT: &[u8] = b"http://v8.1c.ru/8.1/data/enterprise/current-config";
const XR: &[u8] = b"http://v8.1c.ru/8.3/xcf/readable";

struct Node {
    namespace: Vec<u8>,
    name: Vec<u8>,
    parent: Option<usize>,
    children: Vec<usize>,
    start: usize,
    open_end: usize,
    close_start: usize,
    end: usize,
    attrs: Vec<(Vec<u8>, Vec<u8>)>,
    qname_is_current: bool,
}

impl Node {
    fn is(&self, namespace: &[u8], name: &[u8]) -> bool {
        self.namespace == namespace && self.name == name
    }

    fn span(&self) -> Range<usize> {
        self.start..self.end
    }
}

struct Document<'a> {
    bytes: &'a [u8],
    nodes: Vec<Node>,
}

impl<'a> Document<'a> {
    fn parse(bytes: &'a [u8]) -> Option<Self> {
        let body = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        let offset = bytes.len() - body.len();
        let mut reader = NsReader::from_reader(body);
        let mut stack = Vec::<usize>::new();
        let mut nodes = Vec::<Node>::new();
        let mut roots = 0;
        loop {
            let start = offset + usize::try_from(reader.buffer_position()).ok()?;
            let event = reader.read_event().ok()?;
            let end = offset + usize::try_from(reader.buffer_position()).ok()?;
            let empty = matches!(&event, Event::Empty(_));
            match event {
                Event::Start(element) | Event::Empty(element) => {
                    let (namespace, local) = reader.resolve_element(element.name());
                    let namespace = match namespace {
                        ResolveResult::Bound(namespace) => namespace.as_ref().to_vec(),
                        ResolveResult::Unbound => Vec::new(),
                        ResolveResult::Unknown(_) => return None,
                    };
                    let parent = stack.last().copied();
                    let id = nodes.len();
                    if let Some(parent) = parent {
                        nodes[parent].children.push(id);
                    } else {
                        roots += 1;
                    }
                    let attrs = element
                        .attributes()
                        .map(|attribute| {
                            let attribute = attribute.ok()?;
                            Some((attribute.key.as_ref().to_vec(), attribute.value.to_vec()))
                        })
                        .collect::<Option<Vec<_>>>()?;
                    nodes.push(Node {
                        namespace,
                        name: local.as_ref().to_vec(),
                        parent,
                        children: Vec::new(),
                        start,
                        open_end: end,
                        close_start: end,
                        end,
                        attrs,
                        qname_is_current: false,
                    });
                    if !empty {
                        stack.push(id);
                    }
                    if stack.len() > 128 || nodes.len() > 1_000_000 {
                        return None;
                    }
                }
                Event::End(_) => {
                    let id = stack.pop()?;
                    let node = &mut nodes[id];
                    node.close_start = start;
                    node.end = end;
                    // The QName is the *value*, and its prefix has precisely the
                    // scope at this scalar's closing tag (before the next event).
                    if node.is(CORE, b"Type") && node.children.is_empty() {
                        let raw = bytes.get(node.open_end..node.close_start)?;
                        let (namespace, _) = reader.resolve_attribute(QName(raw));
                        node.qname_is_current = matches!(namespace, ResolveResult::Bound(uri) if uri.as_ref() == CURRENT);
                    }
                }
                Event::Eof => break,
                Event::DocType(_) => return None,
                _ => {}
            }
        }
        if !stack.is_empty() || roots != 1 || !nodes.first()?.is(MD, b"MetaDataObject") {
            return None;
        }
        Some(Self { bytes, nodes })
    }

    fn parent(&self, node: &Node) -> Option<&Node> {
        node.parent.map(|id| &self.nodes[id])
    }

    fn types(&self) -> impl Iterator<Item = &Node> {
        self.nodes.iter().filter(|node| {
            node.is(MD, b"Type") && self.parent(node).is_some_and(|p| p.is(MD, b"Properties"))
        })
    }

    fn event_sources(&self) -> impl Iterator<Item = &Node> {
        self.nodes.iter().filter(|node| {
            node.is(MD, b"Source")
                && self
                    .parent(node)
                    .filter(|parent| parent.is(MD, b"Properties"))
                    .and_then(|properties| self.parent(properties))
                    .is_some_and(|owner| {
                        owner.parent == Some(0) && owner.is(MD, b"EventSubscription")
                    })
        })
    }

    fn is_permutable_member_type(&self, node: &Node, staged: bool) -> bool {
        let Some((field, owner)) = self
            .parent(node)
            .filter(|parent| parent.is(MD, b"Properties"))
            .and_then(|properties| self.parent(properties))
            .and_then(|field| {
                self.parent(field)
                    .filter(|parent| parent.is(MD, b"ChildObjects"))
                    .and_then(|children| self.parent(children))
                    .map(|owner| (field, owner))
            })
        else {
            return false;
        };
        owner.parent == Some(0)
            && ((owner.is(MD, b"Catalog") && field.is(MD, b"Attribute"))
                || (owner.is(MD, b"InformationRegister")
                    && (field.is(MD, b"Dimension") || (staged && field.is(MD, b"Resource")))))
    }

    /// The separators are exact lexical whitespace. No qualifiers, members
    /// with attributes, comments or mixed text may be hidden by reordering.
    fn list_separators(&self, node: &Node) -> Option<Vec<&'a [u8]>> {
        if node.children.len() < 2
            || !(node.attrs.is_empty()
                || (node.is(XR, b"ExtendValue")
                    && node.attrs.len() == 1
                    && node.attrs[0].0 == b"xsi:type"
                    && node.attrs[0].1 == b"v8:TypeDescription"))
        {
            return None;
        }
        let mut separators = Vec::with_capacity(node.children.len() + 1);
        let mut start = node.open_end;
        for id in &node.children {
            let child = &self.nodes[*id];
            if !child.children.is_empty() {
                return None;
            }
            separators.push(self.bytes.get(start..child.start)?);
            start = child.end;
        }
        separators.push(self.bytes.get(start..node.close_start)?);
        separators
            .iter()
            .all(|bytes| bytes.iter().all(u8::is_ascii_whitespace))
            .then_some(separators)
    }

    fn dimensions(&self) -> impl Iterator<Item = &Node> {
        self.nodes.iter().filter(|node| {
            if !node.is(MD, b"Properties") {
                return false;
            }
            let Some(dimension) = self.parent(node).filter(|p| p.is(MD, b"Dimension")) else {
                return false;
            };
            let Some(children) = self.parent(dimension).filter(|p| p.is(MD, b"ChildObjects"))
            else {
                return false;
            };
            self.parent(children)
                .is_some_and(|p| p.is(MD, b"InformationRegister") && p.parent == Some(0))
        })
    }

    fn reference_standard_attributes(&self) -> impl Iterator<Item = &Node> {
        self.nodes.iter().filter(|node| {
            if !node.is(XR, b"StandardAttribute") || node.attrs.len() != 1 {
                return false;
            }
            if node.attrs[0].0 != b"name" {
                return false;
            }
            let Some(attributes) = self
                .parent(node)
                .filter(|p| p.is(MD, b"StandardAttributes"))
            else {
                return false;
            };
            let Some(properties) = self.parent(attributes).filter(|p| p.is(MD, b"Properties"))
            else {
                return false;
            };
            self.parent(properties).is_some_and(|p| {
                (p.parent == Some(0)
                    && ((p.is(MD, b"Enum")
                        && matches!(node.attrs[0].1.as_slice(), b"Ref" | b"Order"))
                        || (p.is(MD, b"Catalog")
                            && matches!(
                                node.attrs[0].1.as_slice(),
                                b"PredefinedDataName"
                                    | b"Predefined"
                                    | b"Ref"
                                    | b"DeletionMark"
                                    | b"IsFolder"
                                    | b"Owner"
                                    | b"Parent"
                                    | b"Description"
                                    | b"Code"
                            ))))
                    || (p.is(MD, b"TabularSection") && node.attrs[0].1.as_slice() == b"LineNumber")
            })
        })
    }

    /// A single type scalar and only whitespace around it. Do not absorb a
    /// qualifier, a second type, a comment or any other content.
    fn scalar(&self, wrapper: &Node) -> Option<&Node> {
        let [id] = wrapper.children.as_slice() else {
            return None;
        };
        let scalar = &self.nodes[*id];
        if !wrapper.attrs.is_empty()
            || !scalar.children.is_empty()
            || !self.bytes[wrapper.open_end..scalar.start]
                .iter()
                .all(u8::is_ascii_whitespace)
            || !self.bytes[scalar.end..wrapper.close_start]
                .iter()
                .all(u8::is_ascii_whitespace)
        {
            return None;
        }
        Some(scalar)
    }

    /// Read a plain QName with no attributes other than its own local binding.
    /// The actual namespace is resolved, not guessed from the prefix text.
    fn current_qname(&self, node: &Node) -> Option<(&'a str, &'a str)> {
        if !node.is(CORE, b"Type") || !node.qname_is_current || !node.children.is_empty() {
            return None;
        }
        let raw = std::str::from_utf8(&self.bytes[node.open_end..node.close_start]).ok()?;
        let (prefix, name) = raw.split_once(':')?;
        if prefix.is_empty()
            || name.is_empty()
            || raw.contains(['<', '>', '&', '"', '\''])
            || raw.chars().any(char::is_whitespace)
            || name.contains(':')
        {
            return None;
        }
        if !node.attrs.is_empty()
            && (node.attrs.len() != 1
                || node.attrs[0].0 != format!("xmlns:{prefix}").as_bytes()
                || node.attrs[0].1 != CURRENT)
        {
            return None;
        }
        // Only the measured lexical wrapper is eligible. A changed element
        // QName or extra lexical content in the tag is not a type-value edit.
        let opening = if node.attrs.is_empty() {
            "<v8:Type>".to_owned()
        } else {
            format!(
                "<v8:Type xmlns:{prefix}=\"{}\">",
                std::str::from_utf8(CURRENT).ok()?
            )
        };
        if self.bytes[node.start..node.open_end] != *opening.as_bytes()
            || self.bytes[node.close_start..node.end] != *b"</v8:Type>"
        {
            return None;
        }
        Some((prefix, name))
    }

    fn type_id(&self, node: &Node) -> Option<&'a str> {
        if !node.is(CORE, b"TypeId")
            || !node.attrs.is_empty()
            || !node.children.is_empty()
            || self.bytes[node.start..node.open_end] != *b"<v8:TypeId>"
            || self.bytes[node.close_start..node.end] != *b"</v8:TypeId>"
        {
            return None;
        }
        let value = std::str::from_utf8(&self.bytes[node.open_end..node.close_start]).ok()?;
        (uuid::Uuid::parse_str(value).ok()?.hyphenated().to_string() == value).then_some(value)
    }

    fn reduction_modes<'b>(&'b self, properties: &'b Node) -> impl Iterator<Item = &'b Node> + 'b {
        properties
            .children
            .iter()
            .map(|id| &self.nodes[*id])
            .filter(|n| n.is(MD, b"TypeReductionMode"))
    }

    /// Remove only the default line actually added by the native writer.
    /// Any additional whitespace or unrelated sibling remains in the compare.
    fn reduction_default_span(&self, node: &Node) -> Option<Range<usize>> {
        if &self.bytes[node.span()] != b"<TypeReductionMode>TransformValues</TypeReductionMode>" {
            return None;
        }
        let mut start = node.start;
        while start > 0 && self.bytes[start - 1] == b'\t' {
            start -= 1;
        }
        if start > 0 && self.bytes[start - 1] == b'\n' {
            start -= 1;
            if start > 0 && self.bytes[start - 1] == b'\r' {
                start -= 1;
            }
        } else {
            start = node.start;
        }
        Some(start..node.end)
    }
}

/// A TypeDescription writes these symbolic members in UUID order. Its
/// descriptor presentation can differ in order, but only the exact
/// same members are interchangeable at these evidenced source sites.
fn symbolic_type_permutation(
    input: &Document<'_>,
    left: &Node,
    output: &Document<'_>,
    right: &Node,
    base: Option<&ResolvedIndexes>,
    has_own_type: &impl Fn(&str) -> bool,
    staged: bool,
) -> bool {
    if left.name != right.name
        || input.bytes.get(left.start..left.open_end)
            != output.bytes.get(right.start..right.open_end)
        || input.bytes.get(left.close_start..left.end)
            != output.bytes.get(right.close_start..right.end)
        || !input
            .list_separators(left)
            .zip(output.list_separators(right))
            // Both lists have already rejected mixed content, comments
            // and qualifiers. Staged XML may use CRLF for source LF.
            .is_some_and(|(left, right)| staged || left == right)
    {
        return false;
    }
    let source_names = left
        .children
        .iter()
        .map(|id| input.current_qname(&input.nodes[*id]).map(|(_, name)| name))
        .collect::<Option<Vec<_>>>();
    let output_names = right
        .children
        .iter()
        .map(|id| {
            let member = &output.nodes[*id];
            output
                .current_qname(member)
                .map(|(_, name)| name)
                .or_else(|| {
                    let id = output.type_id(member)?;
                    let name = base?.type_index.get(id)?.strip_prefix("cfg:")?;
                    (!has_own_type(name)).then_some(name)
                })
        })
        .collect::<Option<Vec<_>>>();
    let (Some(mut source_names), Some(mut output_names)) = (source_names, output_names) else {
        return false;
    };
    source_names.sort_unstable();
    output_names.sort_unstable();
    source_names == output_names
}

fn apply_replacements(bytes: &[u8], mut edits: Vec<(Range<usize>, &[u8])>) -> Option<Vec<u8>> {
    edits.sort_by_key(|(range, _)| range.start);
    let mut result = Vec::with_capacity(bytes.len());
    let mut copied = 0;
    for (range, replacement) in edits {
        result.extend_from_slice(bytes.get(copied..range.start)?);
        result.extend_from_slice(replacement);
        copied = range.end;
    }
    result.extend_from_slice(bytes.get(copied..)?);
    Some(result)
}

pub(crate) fn native_normalization(
    source: &[u8],
    exported: &[u8],
    base: Option<&ResolvedIndexes>,
    has_own_type: impl Fn(&str) -> bool,
) -> bool {
    compare(source, exported, base, has_own_type, None).unwrap_or(false)
}

type DescriptorMatch<'a> = dyn Fn(&[u8], &[u8]) -> bool + 'a;

/// Compose the exact type bindings with extension-only descriptor defaults.
/// Do not apply this projection when choosing files to compile.
pub(crate) fn staged_descriptor_matches(
    source: &[u8],
    exported: &[u8],
    base: Option<&ResolvedIndexes>,
    has_own_type: impl Fn(&str) -> bool,
    matches: &DescriptorMatch<'_>,
) -> bool {
    compare(source, exported, base, has_own_type, Some(matches)).unwrap_or(false)
}

/// A body supplied for an adopted common form can retain the active
/// descriptor's Form block state. Accept only that state, with no change
/// to the rest of the descriptor. The caller also verifies the new body.
pub(crate) fn common_form_state_preserved(source: &[u8], exported: &[u8], active: &[u8]) -> bool {
    use ibcmd_xml::equal_ignoring_source_formatting as equal;

    const EXTENDED_FORM: &[u8] = b"<InternalInfo><xr:PropertyState><xr:Property>Form</xr:Property><xr:State>Extended</xr:State></xr:PropertyState></InternalInfo>";
    if !equal(exported, active) {
        return false;
    }
    let Some(output) = Document::parse(exported) else {
        return false;
    };
    let [object] = output.nodes[0].children.as_slice() else {
        return false;
    };
    let object = &output.nodes[*object];
    if !object.is(MD, b"CommonForm") {
        return false;
    }
    let adopted = object
        .children
        .iter()
        .map(|id| &output.nodes[*id])
        .any(|node| {
            node.is(MD, b"Properties")
                && node
                    .children
                    .iter()
                    .map(|id| &output.nodes[*id])
                    .any(|prop| {
                        prop.is(MD, b"ObjectBelonging")
                            && prop.children.is_empty()
                            && &exported[prop.open_end..prop.close_start] == b"Adopted"
                    })
        });
    if !adopted {
        return false;
    }
    let Some(info) = object
        .children
        .iter()
        .map(|id| &output.nodes[*id])
        .find(|node| node.is(MD, b"InternalInfo"))
    else {
        return false;
    };
    let [state] = info.children.as_slice() else {
        return false;
    };
    if !output.nodes[*state].is(XR, b"PropertyState")
        || !equal(&exported[info.span()], EXTENDED_FORM)
    {
        return false;
    }
    apply_replacements(exported, vec![(info.span(), b"<InternalInfo/>")])
        .is_some_and(|projection| equal(source, &projection))
}

/// A sparse adopted root may acquire its default purpose during bootstrap.
/// Only the one generated Patch node is removed from the readback.
pub(super) fn implicit_patch_matches(source: &[u8], exported: &[u8]) -> bool {
    let Ok(metadata) = super::MetadataXml::parse(source) else {
        return false;
    };
    if !metadata.object().is_ok_and(super::implicit_patch_root) {
        return false;
    }
    let Some(output) = Document::parse(exported) else {
        return false;
    };
    let mut purposes = output.nodes.iter().filter(|node| {
        node.is(MD, b"ConfigurationExtensionPurpose")
            && output
                .parent(node)
                .filter(|properties| properties.is(MD, b"Properties"))
                .and_then(|properties| output.parent(properties))
                .is_some_and(|owner| owner.parent == Some(0) && owner.is(MD, b"Configuration"))
    });
    let Some(purpose) = purposes.next() else {
        return false;
    };
    if purposes.next().is_some()
        || &exported[purpose.span()]
            != b"<ConfigurationExtensionPurpose>Patch</ConfigurationExtensionPurpose>"
    {
        return false;
    }
    apply_replacements(exported, vec![(purpose.span(), b"")])
        .is_some_and(|projection| ibcmd_xml::equal_ignoring_source_formatting(source, &projection))
}

fn compare(
    source: &[u8],
    exported: &[u8],
    base: Option<&ResolvedIndexes>,
    has_own_type: impl Fn(&str) -> bool,
    readback: Option<&DescriptorMatch<'_>>,
) -> Option<bool> {
    let input = Document::parse(source)?;
    let output = Document::parse(exported)?;
    let source_types = input.types().collect::<Vec<_>>();
    let output_types = output.types().collect::<Vec<_>>();
    if source_types.len() != output_types.len() {
        return Some(false);
    }
    let mut source_edits = Vec::new();
    let source_events = input.event_sources().collect::<Vec<_>>();
    let output_events = output.event_sources().collect::<Vec<_>>();
    if source_events.len() != output_events.len() {
        return Some(false);
    }
    for (left, right) in source_events.into_iter().zip(output_events) {
        if readback.is_some()
            && let (Some(a), Some(b)) = (input.scalar(left), output.scalar(right))
            && let Some((_, name)) = input.current_qname(a)
            && output.current_qname(b) == Some(("cfg", name))
        {
            source_edits.push((a.span(), &exported[b.span()]));
            continue;
        }
        if source[left.span()] != exported[right.span()]
            && symbolic_type_permutation(&input, left, &output, right, base, &has_own_type, false)
        {
            source_edits.push((left.span(), &exported[right.span()]));
        }
    }
    for (left, right) in source_types.into_iter().zip(output_types) {
        if source[left.span()] == exported[right.span()] {
            continue;
        }
        if readback.is_some()
            && input.is_permutable_member_type(left, false)
            && output.is_permutable_member_type(right, false)
            && let ([_, i], [_, j]) = (left.children.as_slice(), right.children.as_slice())
            && let (a, b) = (&input.nodes[*i], &output.nodes[*j])
            && a.is(XR, b"ExtendValue")
            && b.is(XR, b"ExtendValue")
            && symbolic_type_permutation(&input, a, &output, b, base, &has_own_type, false)
        {
            source_edits.push((a.span(), &exported[b.span()]));
            continue;
        }
        if input.is_permutable_member_type(left, readback.is_some())
            && output.is_permutable_member_type(right, readback.is_some())
            && symbolic_type_permutation(
                &input,
                left,
                &output,
                right,
                base,
                &has_own_type,
                readback.is_some(),
            )
        {
            source_edits.push((left.span(), &exported[right.span()]));
            continue;
        }
        if left.children.len() > 1 && left.children.len() == right.children.len() {
            for (left_id, right_id) in left.children.iter().zip(&right.children) {
                let left_scalar = &input.nodes[*left_id];
                let right_scalar = &output.nodes[*right_id];
                let Some((_, name)) = input.current_qname(left_scalar) else {
                    continue;
                };
                if readback.is_some() && output.current_qname(right_scalar) == Some(("cfg", name)) {
                    source_edits.push((left_scalar.span(), &exported[right_scalar.span()]));
                    continue;
                }
                let exact_base_binding = !has_own_type(name)
                    && output.type_id(right_scalar).is_some_and(|id| {
                        base.and_then(|index| index.type_index.get(id))
                            .is_some_and(|value| value == &format!("cfg:{name}"))
                    });
                if exact_base_binding {
                    source_edits.push((left_scalar.span(), &exported[right_scalar.span()]));
                }
            }
            continue;
        }
        let (Some(left_scalar), Some(right_scalar)) = (input.scalar(left), output.scalar(right))
        else {
            continue;
        };
        // A formatting change of the wrapper is only admitted together with a
        // proven change of the scalar's value representation.
        if source[left.start..left.open_end] != exported[right.start..right.open_end]
            || source[left.close_start..left.end] != exported[right.close_start..right.end]
        {
            continue;
        }
        let Some((prefix, name)) = input.current_qname(left_scalar) else {
            continue;
        };
        let same_alias = prefix != "cfg"
            && right_scalar.attrs.is_empty()
            && output.current_qname(right_scalar) == Some(("cfg", name));
        // The ordinary compiler resolves extension-owned types first. A base
        // entry with a colliding name cannot prove the value of such a type.
        let external_type = !has_own_type(name)
            && output.type_id(right_scalar).is_some_and(|id| {
                base.and_then(|b| b.type_index.get(id))
                    .is_some_and(|value| value == &format!("cfg:{name}"))
            });
        if same_alias || external_type {
            source_edits.push((left.span(), &exported[right.span()]));
        }
    }

    let source_dimensions = input.dimensions().collect::<Vec<_>>();
    let output_dimensions = output.dimensions().collect::<Vec<_>>();
    if source_dimensions.len() != output_dimensions.len() {
        return Some(false);
    }
    let mut output_edits = Vec::new();
    for (left, right) in source_dimensions.into_iter().zip(output_dimensions) {
        if input.reduction_modes(left).next().is_some() {
            continue;
        }
        let mut modes = output.reduction_modes(right);
        let Some(added) = modes.next() else {
            continue;
        };
        // Native places the omitted default at the end of Properties.
        if modes.next().is_none()
            && right
                .children
                .last()
                .is_some_and(|id| output.nodes[*id].start == added.start)
        {
            if let Some(span) = output.reduction_default_span(added) {
                output_edits.push((span, &b""[..]));
            }
        }
    }
    let source_attributes = input.reference_standard_attributes().collect::<Vec<_>>();
    let output_attributes = output.reference_standard_attributes().collect::<Vec<_>>();
    if source_attributes.len() != output_attributes.len() {
        return Some(false);
    }
    for (left, right) in source_attributes.into_iter().zip(output_attributes) {
        if left.attrs != right.attrs {
            return Some(false);
        }
        let modes = |doc: &Document<'_>, node: &Node| {
            node.children
                .iter()
                .filter(|id| doc.nodes[**id].is(XR, b"TypeReductionMode"))
                .copied()
                .collect::<Vec<_>>()
        };
        if !modes(&input, left).is_empty() {
            continue;
        }
        let ids = modes(&output, right);
        if let [id] = ids.as_slice() {
            let added = &output.nodes[*id];
            let expected: &[u8] = if left.attrs[0].1 == b"Owner" {
                b"<xr:TypeReductionMode>Deny</xr:TypeReductionMode>"
            } else {
                b"<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>"
            };
            if &exported[added.span()] == expected {
                let mut start = added.start;
                while start > 0 && exported[start - 1] == b'\t' {
                    start -= 1;
                }
                if start > 0 && exported[start - 1] == b'\n' {
                    start -= 1;
                    if start > 0 && exported[start - 1] == b'\r' {
                        start -= 1;
                    }
                } else {
                    continue;
                }
                output_edits.push((start..added.end, &b""[..]));
            }
        }
    }
    // Native 1C omits uncontrolled `Catalog.FoldersOnTop` and
    // `CommonModule.Privileged` on adopted-object re-export even when source
    // XML declared them.
    for node in &input.nodes {
        let Some(properties) = input.parent(node).filter(|p| p.is(MD, b"Properties")) else {
            continue;
        };
        let Some(owner) = input.parent(properties).filter(|p| p.parent == Some(0)) else {
            continue;
        };
        let is_uncontrolled_adopted_prop =
            std::str::from_utf8(&owner.name).ok().is_some_and(|kind| {
                ibcmd_format_schema::extension_properties::adopted_omitted_properties(kind)
                    .iter()
                    .any(|name| node.name.as_slice() == name.as_bytes())
            });
        if !is_uncontrolled_adopted_prop || !node.children.is_empty() {
            continue;
        }
        let is_adopted = properties.children.iter().any(|id| {
            let child = &input.nodes[*id];
            child.is(MD, b"ObjectBelonging")
                && &source[child.open_end..child.close_start] == b"Adopted"
        });
        let value = &source[node.open_end..node.close_start];
        if !is_adopted || !matches!(value, b"true" | b"false") {
            continue;
        }
        let output_has_prop = output.nodes.iter().any(|out_node| {
            out_node.name == node.name
                && out_node.namespace == node.namespace
                && output.parent(out_node).is_some_and(|p| {
                    p.is(MD, b"Properties") && output.parent(p).is_some_and(|o| o.parent == Some(0))
                })
        });
        if output_has_prop {
            continue;
        }
        let mut start = node.start;
        while start > 0 && source[start - 1] == b'\t' {
            start -= 1;
        }
        if start > 0 && source[start - 1] == b'\n' {
            start -= 1;
            if start > 0 && source[start - 1] == b'\r' {
                start -= 1;
            }
        } else {
            continue;
        }
        source_edits.push((start..node.end, &b""[..]));
    }
    // Native 8.3.27/8.5.1 materializes `<LineNumberLength>9</LineNumberLength>`
    // when an older tabular-section source omits `<LineNumberLength>`.
    fn ts_props<'d>(doc: &'d Document<'_>) -> Vec<&'d Node> {
        doc.nodes
            .iter()
            .filter(|n| {
                n.is(MD, b"Properties")
                    && doc.parent(n).is_some_and(|p| p.is(MD, b"TabularSection"))
            })
            .collect()
    }
    let source_ts_props = ts_props(&input);
    let output_ts_props = ts_props(&output);
    if source_ts_props.len() == output_ts_props.len() {
        for (left, right) in source_ts_props.into_iter().zip(output_ts_props) {
            let has_len = |doc: &Document<'_>, props: &Node| {
                props
                    .children
                    .iter()
                    .find(|id| doc.nodes[**id].is(MD, b"LineNumberLength"))
                    .copied()
            };
            if has_len(&input, left).is_some() {
                continue;
            }
            let Some(added_id) = has_len(&output, right) else {
                continue;
            };
            let added = &output.nodes[added_id];
            if &exported[added.span()] == b"<LineNumberLength>9</LineNumberLength>" {
                let mut start = added.start;
                while start > 0 && exported[start - 1] == b'\t' {
                    start -= 1;
                }
                if start > 0 && exported[start - 1] == b'\n' {
                    start -= 1;
                    if start > 0 && exported[start - 1] == b'\r' {
                        start -= 1;
                    }
                    output_edits.push((start..added.end, &b""[..]));
                }
            }
        }
    }
    if source_edits.is_empty() && output_edits.is_empty() {
        return Some(false);
    }
    let left = apply_replacements(source, source_edits)?;
    let right = apply_replacements(exported, output_edits)?;
    Some(left == right || readback.is_some_and(|compare| compare(&left, &right)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn native_normalization(
        source: &[u8],
        exported: &[u8],
        base: Option<&ResolvedIndexes>,
    ) -> bool {
        super::native_normalization(source, exported, base, |_| false)
    }

    fn doc(body: &str) -> Vec<u8> {
        format!("\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<MetaDataObject xmlns=\"{}\" xmlns:v8=\"{}\" xmlns:cfg=\"{}\" version=\"2.20\">{body}</MetaDataObject>", std::str::from_utf8(MD).unwrap(), std::str::from_utf8(CORE).unwrap(), std::str::from_utf8(CURRENT).unwrap()).into_bytes()
    }

    #[test]
    fn accepts_only_the_preserved_common_form_block_state() {
        let make = |info: &str, name: &str| {
            format!(
                r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="2.21"><CommonForm uuid="aaaaaaaa-0000-4000-8000-000000000001">{info}<Properties><Name>{name}</Name><ObjectBelonging>Adopted</ObjectBelonging></Properties></CommonForm></MetaDataObject>"#
            )
        };
        let state = "<InternalInfo><xr:PropertyState><xr:Property>Form</xr:Property><xr:State>Extended</xr:State></xr:PropertyState></InternalInfo>";
        let authored = make("<InternalInfo/>", "Report");
        let actual = make(state, "Report");
        let matches = |source: &str, exported: &str, active: &str| {
            common_form_state_preserved(source.as_bytes(), exported.as_bytes(), active.as_bytes())
        };
        assert!(matches(&authored, &actual, &actual));
        assert!(!matches(&authored, &actual, &authored));
        assert!(!matches(
            &make("<InternalInfo/>", "Changed"),
            &actual,
            &actual
        ));
        let other = make(&state.replace("Extended", "Notify"), "Report");
        assert!(!matches(&authored, &other, &other));
        assert!(!matches(&other, &actual, &actual));
        let owned = actual.replace(">Adopted<", ">Own<");
        assert!(!matches(
            &authored.replace(">Adopted<", ">Own<"),
            &owned,
            &owned
        ));
    }

    #[test]
    fn staged_register_resource_keeps_every_type_member() {
        let resource = |first: &str, second: &str| {
            doc(&format!(
                "<InformationRegister><ChildObjects><Resource><Properties><Type>{first}{second}</Type></Properties></Resource></ChildObjects></InformationRegister>"
            ))
        };
        let a = "<v8:Type>cfg:DocumentRef.First</v8:Type>";
        let b = "<v8:Type>cfg:DocumentRef.Second</v8:Type>";
        let matches = |result: &[u8]| {
            compare(
                &resource(a, b),
                result,
                None,
                |_| false,
                Some(&|x, y| x == y),
            )
            .unwrap_or(false)
        };
        assert!(matches(&resource(b, a)));
        assert!(matches(&resource(&format!("{b}\r\n"), a)));
        assert!(!matches(&resource(&format!("{b}<!--keep-->"), a)));
        assert!(!matches(&resource(b, b)));
        assert!(!native_normalization(
            &resource(a, b),
            &resource(b, a),
            None
        ));
    }
    #[test]
    fn accepts_only_exact_symbolic_permutations_in_measured_metadata_fields() {
        let a = "<v8:Type>cfg:CatalogObject.First</v8:Type>";
        let b = "<v8:Type>cfg:CatalogObject.Second</v8:Type>";
        let subscription = |first, second| {
            doc(&format!(
                "<EventSubscription><Properties><Source>{first}{second}</Source><Event>OnWrite</Event></Properties></EventSubscription>"
            ))
        };
        let attribute = |first, second| {
            doc(&format!(
                "<Catalog><ChildObjects><Attribute><Properties><Type>{first}{second}</Type></Properties></Attribute></ChildObjects></Catalog>"
            ))
        };
        for (source, exported) in [
            (subscription(a, b), subscription(b, a)),
            (attribute(a, b), attribute(b, a)),
        ] {
            assert!(native_normalization(&source, &exported, None));
        }
        assert!(!native_normalization(
            &subscription(a, b),
            &subscription(b, b),
            None,
        ));
        let qualifier = "<v8:StringQualifiers/><v8:Type>cfg:CatalogObject.First</v8:Type>";
        assert!(!native_normalization(
            &attribute(a, b),
            &attribute(b, qualifier),
            None,
        ));
        let comment = "<!-- retained --><v8:Type>cfg:CatalogObject.First</v8:Type>";
        assert!(!native_normalization(
            &subscription(a, b),
            &subscription(b, comment),
            None,
        ));
        let unrelated = |first, second| {
            doc(&format!(
                "<Constant><Properties><Type>{first}{second}</Type></Properties></Constant>"
            ))
        };
        assert!(!native_normalization(
            &unrelated(a, b),
            &unrelated(b, a),
            None,
        ));
    }

    const ALIAS: &str = "<Type><v8:Type xmlns:d5p1=\"http://v8.1c.ru/8.1/data/enterprise/current-config\">d5p1:CatalogRef.Sample</v8:Type></Type>";
    const CANONICAL: &str = "<Type>\r\n\t\t<v8:Type>cfg:CatalogRef.Sample</v8:Type>\r\n\t</Type>";

    fn descriptor(typ: &str, other: &str) -> Vec<u8> {
        doc(&format!(
            "<Document><Properties><Name>Sample</Name>{typ}{other}</Properties></Document>"
        ))
    }

    #[test]
    fn only_the_resolved_qname_alias_is_equivalent() {
        let native = descriptor(CANONICAL, "<Comment/>");
        assert!(native_normalization(
            &descriptor(ALIAS, "<Comment/>"),
            &native,
            None
        ));
        for invalid in [
            ALIAS.replace("current-config", "other-config"),
            ALIAS.replace("CatalogRef.Sample", "CatalogRef.Other"),
            ALIAS.replace("<v8:Type ", "<v8:Type extra=\"value\" "),
            ALIAS.replace("</v8:Type>", "<!--content--></v8:Type>"),
            CANONICAL.replace("\r\n", ""),
        ] {
            assert!(
                !native_normalization(&descriptor(&invalid, "<Comment/>"), &native, None),
                "{invalid}"
            );
        }
        assert!(!native_normalization(
            &descriptor(ALIAS, "<Comment>Changed</Comment>"),
            &native,
            None
        ));
        assert!(!native_normalization(
            &descriptor(ALIAS, "<FillValue>Other</FillValue>"),
            &descriptor(CANONICAL, "<FillValue/>"),
            None
        ));
    }

    #[test]
    fn external_type_id_in_union_requires_exact_binding() {
        const ID: &str = "2981d426-0b45-5f62-88a6-e4bf7df69119";
        let source = descriptor(
            "<Type><v8:Type>xs:string</v8:Type><v8:Type>cfg:CatalogRef.Sample</v8:Type></Type>",
            "<Comment/>",
        );
        let output = descriptor(
            &format!("<Type><v8:Type>xs:string</v8:Type><v8:TypeId>{ID}</v8:TypeId></Type>"),
            "<Comment/>",
        );
        let base = ResolvedIndexes {
            type_index: [(ID.to_owned(), "cfg:CatalogRef.Sample".to_owned())].into(),
            ..ResolvedIndexes::default()
        };
        assert!(native_normalization(&source, &output, Some(&base)));
        assert!(!native_normalization(&source, &output, None));
    }

    #[test]
    fn external_type_id_requires_the_exact_main_configuration_binding() {
        const ID: &str = "2981d426-0b45-5f62-88a6-e4bf7df69119";
        let source = descriptor(
            "<Type><v8:Type>cfg:CatalogRef.Sample</v8:Type></Type>",
            "<Comment/>",
        );
        let output = descriptor(
            &format!("<Type>\r\n\t\t<v8:TypeId>{ID}</v8:TypeId>\r\n\t</Type>"),
            "<Comment/>",
        );
        let mut base = ResolvedIndexes {
            type_index: [(ID.to_owned(), "cfg:CatalogRef.Sample".to_owned())].into(),
            ..ResolvedIndexes::default()
        };
        assert!(native_normalization(&source, &output, Some(&base)));
        assert!(!super::native_normalization(
            &source,
            &output,
            Some(&base),
            |name| name == "CatalogRef.Sample"
        ));
        assert!(!native_normalization(&source, &output, None));
        base.type_index
            .insert(ID.to_owned(), "cfg:EnumRef.Sample".to_owned());
        assert!(!native_normalization(&source, &output, Some(&base)));
    }

    #[test]
    fn only_a_missing_dimension_default_may_be_inserted() {
        let register = |mode: &str, other: &str| {
            doc(&format!(
                "<InformationRegister><ChildObjects><Dimension><Properties><Name>D</Name>\r\n\t\t\t<Comment/>{mode}{other}\r\n\t\t</Properties></Dimension></ChildObjects></InformationRegister>"
            ))
        };
        let default = "\r\n\t\t\t<TypeReductionMode>TransformValues</TypeReductionMode>";
        let native = register(default, "");
        assert!(native_normalization(&register("", ""), &native, None));
        assert!(!native_normalization(
            &register("<TypeReductionMode/>", ""),
            &native,
            None
        ));
        assert!(!native_normalization(
            &register(
                "<TypeReductionMode>DontTransformValues</TypeReductionMode>",
                ""
            ),
            &native,
            None
        ));
        assert!(!native_normalization(
            &register("", "<Extra/>"),
            &native,
            None
        ));
        assert!(!native_normalization(
            &register("", ""),
            &register(default, "<Extra/>"),
            None
        ));
        assert!(!native_normalization(
            &register("", ""),
            &register(default, default),
            None
        ));
        let resource = |mode: &str| {
            doc(&format!(
                "<InformationRegister><ChildObjects><Resource><Properties><Name>R</Name>{mode}</Properties></Resource></ChildObjects></InformationRegister>"
            ))
        };
        assert!(!native_normalization(
            &resource(""),
            &resource(default),
            None
        ));
    }

    #[test]
    fn saved_native_witnesses_preserve_every_unrelated_byte() {
        use crate::legacy_version::InfobaseConfigSourceVersion::{V2_20, V2_21};
        let coverage = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/1c-fixtures/coverage");
        for (build, version) in [
            ("8.3.27.2214", V2_20),
            ("8.5.1.1150", V2_21),
            ("8.5.1.1529", V2_21),
        ] {
            let set = coverage.join(build).join("extensions/combined-real-world");
            let base =
                crate::extension::base_context::read(&set.join("input/base"), version).unwrap();
            let read_pair = |name: &str| {
                (
                    std::fs::read(set.join("input/additions").join(name)).unwrap(),
                    std::fs::read(set.join("native/CovCombined").join(name)).unwrap(),
                )
            };

            let (raw, native) = read_pair("Documents/Cov_AliasDocument.xml");
            let locate = |bytes: &[u8], prefix: &str| {
                let document = Document::parse(bytes).unwrap();
                let wrapper = document
                    .types()
                    .find(|node| {
                        document
                            .scalar(node)
                            .and_then(|scalar| document.current_qname(scalar))
                            == Some((prefix, "CatalogRef.CovAdoptedType"))
                    })
                    .unwrap();
                wrapper.span()
            };
            // Start from the native canonical document, then copy only the
            // witnessed alias wrapper into it. The raw generated input also
            // differed in FillValue: this unrelated change must still fail.
            let edited = apply_replacements(
                &native,
                vec![(locate(&native, "cfg"), &raw[locate(&raw, "d5p1")])],
            )
            .unwrap();
            assert!(
                native_normalization(&edited, &native, Some(&base)),
                "{build}: QName alias"
            );
            assert!(
                !native_normalization(&raw, &native, Some(&base)),
                "{build}: unrelated FillValue"
            );

            let (raw, native) = read_pair("InformationRegisters/Cov_ReductionMissing.xml");
            assert!(
                native_normalization(&raw, &native, Some(&base)),
                "{build}: missing default"
            );

            let (raw, native) = read_pair("Catalogs/Cov_ExternalRefs.xml");
            assert!(
                native_normalization(&raw, &native, Some(&base)),
                "{build}: external types"
            );
            assert!(
                !native_normalization(&raw, &native, None),
                "{build}: no reference context"
            );
        }
    }

    #[test]
    fn accepts_omitted_tabular_section_line_number_reduction_mode_and_uncontrolled_adopted_flags() {
        let source_ts = concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
            "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" version=\"2.21\">\r\n",
            "\t<Catalog uuid=\"11111111-1111-4111-8111-111111111111\">\r\n",
            "\t\t<Properties><Name>Probe</Name></Properties>\r\n",
            "\t\t<ChildObjects>\r\n",
            "\t\t\t<TabularSection uuid=\"22222222-2222-4222-8222-222222222222\">\r\n",
            "\t\t\t\t<Properties>\r\n",
            "\t\t\t\t\t<Name>Rows</Name>\r\n",
            "\t\t\t\t\t<StandardAttributes>\r\n",
            "\t\t\t\t\t\t<xr:StandardAttribute name=\"LineNumber\">\r\n",
            "\t\t\t\t\t\t\t<xr:LinkByType/>\r\n",
            "\t\t\t\t\t\t</xr:StandardAttribute>\r\n",
            "\t\t\t\t\t</StandardAttributes>\r\n",
            "\t\t\t\t</Properties>\r\n",
            "\t\t\t</TabularSection>\r\n",
            "\t\t</ChildObjects>\r\n",
            "\t</Catalog>\r\n",
            "</MetaDataObject>",
        );
        let exported_ts = source_ts.replace(
            "\t\t\t\t\t\t\t<xr:LinkByType/>\r\n",
            "\t\t\t\t\t\t\t<xr:LinkByType/>\r\n\t\t\t\t\t\t\t<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>\r\n",
        );
        assert!(native_normalization(
            source_ts.as_bytes(),
            exported_ts.as_bytes(),
            None
        ));

        let source_cat = concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
            "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" version=\"2.21\">\r\n",
            "\t<Catalog uuid=\"11111111-1111-4111-8111-111111111111\">\r\n",
            "\t\t<Properties>\r\n",
            "\t\t\t<ObjectBelonging>Adopted</ObjectBelonging>\r\n",
            "\t\t\t<Name>Probe</Name>\r\n",
            "\t\t\t<FoldersOnTop>false</FoldersOnTop>\r\n",
            "\t\t</Properties>\r\n",
            "\t</Catalog>\r\n",
            "</MetaDataObject>",
        );
        let exported_cat = source_cat.replace("\t\t\t<FoldersOnTop>false</FoldersOnTop>\r\n", "");
        assert!(native_normalization(
            source_cat.as_bytes(),
            exported_cat.as_bytes(),
            None
        ));

        let source_mod = concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
            "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" version=\"2.21\">\r\n",
            "\t<CommonModule uuid=\"11111111-1111-4111-8111-111111111111\">\r\n",
            "\t\t<Properties>\r\n",
            "\t\t\t<ObjectBelonging>Adopted</ObjectBelonging>\r\n",
            "\t\t\t<Name>Probe</Name>\r\n",
            "\t\t\t<Privileged>true</Privileged>\r\n",
            "\t\t</Properties>\r\n",
            "\t</CommonModule>\r\n",
            "</MetaDataObject>",
        );
        let exported_mod = source_mod.replace("\t\t\t<Privileged>true</Privileged>\r\n", "");
        assert!(native_normalization(
            source_mod.as_bytes(),
            exported_mod.as_bytes(),
            None
        ));
    }
}

#[test]
fn patch_default_does_not_mask_other_root_differences() {
    let source = r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20"><Configuration uuid="11111111-1111-4111-8111-111111111111"><Properties><Name>Probe</Name><ObjectBelonging>Adopted</ObjectBelonging><ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode></Properties></Configuration></MetaDataObject>"#;
    let output = source.replace(
        "</Properties>",
        "<ConfigurationExtensionPurpose>Patch</ConfigurationExtensionPurpose></Properties>",
    );
    let same = |a: &str, b: &str| implicit_patch_matches(a.as_bytes(), b.as_bytes());
    assert!(same(source, &output));
    assert!(!same(source, &output.replace("Probe", "Other")));
    assert!(!same(source, &output.replace("Patch", "AddOn")));
    assert!(!same(
        &source.replace("Adopted", "Own"),
        &output.replace("Adopted", "Own")
    ));
    assert!(!same(&output, &output));
}
