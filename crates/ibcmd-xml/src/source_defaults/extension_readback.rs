//! Extension-only readback. This must not change how a source edit is selected.
use super::*;

const MD: &str = "http://v8.1c.ru/8.3/MDClasses";
const XR: &str = "http://v8.1c.ru/8.3/xcf/readable";

fn bound(root: &XmlElement, prefix: &str, uri: &str) -> bool {
    root.attributes().iter().any(|a| {
        matches!(a.kind(),AttributeKind::Namespace(Some(p)) if p==prefix) && a.value() == uri
    })
}

fn empty(e: &XmlElement) -> bool {
    e.attributes().is_empty() && e.children().is_empty()
}

// Root metadata collections are stored by family. The order within each
// family (including every field, role, or form) is significant.
fn group_families(children: &mut [XmlNode]) {
    if children.iter().all(|c| match c {
        XmlNode::Element(_) => true,
        XmlNode::Text(t) => t.value().trim().is_empty(),
        _ => false,
    }) {
        fn key(n: &XmlNode) -> Option<&str> {
            match n {
                XmlNode::Element(e) => Some(e.name().raw()),
                _ => None,
            }
        }
        children.sort_by(|a, b| key(a).cmp(&key(b)))
    }
}

struct Projection<'a> {
    owner: &'a str,
    block: Option<&'a str>,
    xr: bool,
    fill_bindings: bool,
    edition: &'a str,
}

impl Projection<'_> {
    fn empty_fill(&self, parent: &XmlElement) -> bool {
        if !self.fill_bindings || scalar(parent, "FillFromFillingValue") != Some("false") {
            return false;
        }
        let Some(value) = elements(parent).find(|e| e.name().raw() == "FillValue") else {
            return false;
        };
        let Some(typ) = elements(parent).find(|e| e.name().raw() == "Type") else {
            return false;
        };
        if !value.children().is_empty()
            || value.attributes().len() != 1
            || typ
                .attributes()
                .iter()
                .any(|a| matches!(a.kind(), AttributeKind::Namespace(_)))
        {
            return false;
        }
        match scalar(typ, "v8:Type") {
            Some("xs:string") => attr(value, "xsi:type") == Some("xs:string"),
            Some("xs:boolean" | "xs:decimal" | "v8:UUID") => attr(value, "xsi:nil") == Some("true"),
            _ => false,
        }
    }

    fn added(&self, scope: &[&str], parent: &XmlElement, field: &XmlElement) -> bool {
        let tag = field.name().raw();
        match (self.owner, scope, tag) {
            (
                "InformationRegister",
                ["ChildObjects", "Resource", "Properties", "Type"],
                "v8:BinaryDataQualifiers",
            ) => {
                self.fill_bindings
                    && scalar(parent, "v8:Type") == Some("xs:base64Binary")
                    && field.attributes().is_empty()
                    && elements(field).count() == 2
                    && field.children().iter().all(|n| {
                        matches!(n, XmlNode::Element(_))
                            || matches!(n,XmlNode::Text(t) if t.value().trim().is_empty())
                    })
                    && scalar(field, "v8:Length") == Some("0")
                    && scalar(field, "v8:AllowedLength") == Some("Variable")
            }
            (
                "InformationRegister",
                ["ChildObjects", "Attribute", "Properties"],
                "FillValue" | "FillFromFillingValue",
            ) => self.empty_fill(parent),
            ("Document", ["Properties"], "RegisterRecords") => empty(field),
            ("Report", ["Properties"], "AuxiliaryVariantForm") => {
                matches!(self.edition, "2.21" | "2.22") && empty(field)
            }
            ("HTTPService", ["ChildObjects", "URLTemplate", "Properties"], "Comment")
            | (
                "HTTPService",
                [
                    "ChildObjects",
                    "URLTemplate",
                    "ChildObjects",
                    "Method",
                    "Properties",
                ],
                "Comment" | "Synonym",
            ) => empty(field),
            (
                "InformationRegister",
                ["Properties", "StandardAttributes", "xr:StandardAttribute"],
                "xr:TypeReductionMode",
            ) if self.xr
                && matches!(
                    attr(parent, "name"),
                    Some("Period" | "Active" | "LineNumber" | "Recorder")
                ) =>
            {
                scalar(parent, tag) == Some("TransformValues")
            }
            (
                "InformationRegister",
                ["ChildObjects", "Dimension", "Properties"],
                "TypeReductionMode",
            ) => scalar(parent, tag) == Some("TransformValues"),
            ("Catalog" | "Document" | "Form", ["InternalInfo"], "xr:PropertyState") if self.xr => {
                self.block.is_some()
                    && field.attributes().is_empty()
                    && scalar(field, "xr:Property") == self.block
                    && scalar(field, "xr:State") == Some("Extended")
                    && elements(field).count() == 2
                    && field.children().iter().all(|n| {
                        matches!(n, XmlNode::Element(_))
                            || matches!(n,XmlNode::Text(t) if t.value().trim().is_empty())
                    })
            }
            _ => false,
        }
    }

    fn project<'a>(
        &self,
        e: &'a XmlElement,
        other: Option<&XmlElement>,
        scope: &mut Vec<&'a str>,
    ) -> XmlElement {
        if scope.len() > 5
            || e.attributes()
                .iter()
                .any(|a| matches!(a.kind(), AttributeKind::Namespace(_)))
            || attr(e, "xml:space").is_some()
        {
            return e.clone();
        }
        let mut children = Vec::new();
        let mut peers = std::collections::HashMap::<_, std::collections::VecDeque<_>>::new();
        if let Some(o) = other {
            for p in elements(o) {
                peers.entry(p.name().raw()).or_default().push_back(p)
            }
        }
        for child in e.children() {
            let XmlNode::Element(c) = child else {
                children.push(child.clone());
                continue;
            };
            let name = c.name().raw();
            let peer = peers.get_mut(name).and_then(|items| items.pop_front());
            if let Some(o) = other
                && self.added(scope, e, c)
                && elements(e).filter(|v| v.name() == c.name()).count() == 1
                && !elements(o).any(|v| v.name() == c.name())
            {
                continue;
            }
            scope.push(name);
            children.push(XmlNode::Element(self.project(c, peer, scope)));
            scope.pop();
        }
        if scope == &["ChildObjects"] && matches!(self.owner, "Configuration" | "Document") {
            group_families(&mut children);
        }
        if children
            .iter()
            .all(|n| matches!(n,XmlNode::Text(t) if t.value().trim().is_empty()))
            && elements(e).next().is_some()
        {
            children.clear();
        }
        e.with_children(children)
    }
}

/// Only for a proposed extension image. A block is evidenced by the matching
/// side file in both trees, which is independently checked by the caller.
pub fn extension_readback_equal(source: &[u8], output: &[u8], body: Option<&str>) -> bool {
    let (Ok(a), Ok(b)) = (XmlReader::from_slice(source), XmlReader::from_slice(output)) else {
        return false;
    };
    let root = a.root();
    if root.name().raw() != "MetaDataObject"
        || namespace(root) != Some(MD)
        || namespace(b.root()) != Some(MD)
        || !matches!(attr(root, "version"), Some("2.20" | "2.21" | "2.22"))
    {
        return false;
    }
    let (Some(x), Some(y)) = (elements(root).next(), elements(b.root()).next()) else {
        return false;
    };
    if elements(root).count() != 1 || elements(b.root()).count() != 1 || x.name() != y.name() {
        return false;
    }
    let owner = x.name().raw();
    let block = body.filter(|s| {
        matches!(
            (owner, *s),
            ("Catalog" | "Document", "ObjectModule") | ("Form", "Form")
        ) && elements(x).any(|e| {
            e.name().raw() == "Properties" && scalar(e, "ObjectBelonging") == Some("Adopted")
        })
    });
    let rule = Projection {
        owner,
        block,
        xr: bound(b.root(), "xr", XR),
        fill_bindings: bound(b.root(), "xs", "http://www.w3.org/2001/XMLSchema")
            && bound(b.root(), "xsi", "http://www.w3.org/2001/XMLSchema-instance")
            && bound(b.root(), "v8", "http://v8.1c.ru/8.1/data/core"),
        edition: attr(root, "version").unwrap_or(""),
    };
    let rewrite = |r: &XmlElement, child: XmlElement| {
        r.with_children(
            r.children()
                .iter()
                .map(|n| match n {
                    XmlNode::Element(_) => XmlNode::Element(child.clone()),
                    _ => n.clone(),
                })
                .collect(),
        )
    };
    let left = a.with_root(rewrite(root, rule.project(x, None, &mut Vec::new())));
    let right = b.with_root(rewrite(b.root(), rule.project(y, Some(x), &mut Vec::new())));
    documents_equal(&left, &right)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn md(body: &str) -> Vec<u8> {
        format!(r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="2.21">{body}</MetaDataObject>"#).into_bytes()
    }

    #[test]
    fn register_completion_requires_an_empty_typed_fill_and_unlimited_binary_length() {
        let make = |qualifiers: &str, fill: &str| {
            format!(r#"<MetaDataObject xmlns="{MD}" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:v8="http://v8.1c.ru/8.1/data/core" version="2.20"><InformationRegister><ChildObjects><Resource><Properties><Type><v8:Type>xs:base64Binary</v8:Type>{qualifiers}</Type></Properties></Resource><Attribute><Properties><Type><v8:Type>xs:string</v8:Type></Type>{fill}</Properties></Attribute></ChildObjects></InformationRegister></MetaDataObject>"#).into_bytes()
        };
        let q = "<v8:BinaryDataQualifiers><v8:Length>0</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:BinaryDataQualifiers>";
        let fill = r#"<FillFromFillingValue>false</FillFromFillingValue><FillValue xsi:type="xs:string"/>"#;
        let same =
            |q: &str, fill: &str| extension_readback_equal(&make("", ""), &make(q, fill), None);
        assert!(same(q, fill));
        assert!(!same(&q.replace(">0<", ">1<"), fill));
        assert!(!same(q, &fill.replace("false", "true")));
        assert!(!same(q, &fill.replace("/>", ">A</FillValue>")));
        assert!(!same(q, &fill.replace("xs:string", "xs:boolean")));
    }
    #[test]
    fn extension_groups_preserve_members_and_order_inside_each_family() {
        let tree = |items: &str| {
            md(&format!(
                "<Configuration><ChildObjects>{items}</ChildObjects></Configuration>"
            ))
        };
        let a = tree("<Role>A</Role><CommonModule>C</CommonModule><Role>B</Role>");
        assert!(extension_readback_equal(
            &a,
            &tree("<Role>A</Role><Role>B</Role><CommonModule>C</CommonModule>"),
            None
        ));
        for wrong in [
            "<Role>B</Role><Role>A</Role><CommonModule>C</CommonModule>",
            "<Role>A</Role><CommonModule>C</CommonModule>",
            "<Role>A</Role><Role>B</Role><CommonModule>D</CommonModule>",
        ] {
            assert!(!extension_readback_equal(&a, &tree(wrong), None));
        }
    }

    #[test]
    fn extension_default_is_not_a_wildcard() {
        let register = |mode: &str| {
            md(&format!(
                r#"<InformationRegister><Properties><StandardAttributes><xr:StandardAttribute name="Period">{mode}<xr:MaxValue/></xr:StandardAttribute></StandardAttributes></Properties></InformationRegister>"#
            ))
        };
        let default = "<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>";
        assert!(extension_readback_equal(
            &register(""),
            &register(default),
            None
        ));
        assert!(!extension_readback_equal(
            &register(""),
            &register(&default.repeat(2)),
            None
        ));
        assert!(!extension_readback_equal(
            &register(""),
            &register(&default.replace("TransformValues", "Deny")),
            None
        ));
        assert!(!extension_readback_equal(
            &register(default),
            &register(""),
            None
        ));
    }

    #[test]
    fn extension_block_needs_an_adopted_owner_and_verified_side_file() {
        let descriptor = |state: &str| {
            md(&format!(
                "<Form><InternalInfo>{state}</InternalInfo><Properties><ObjectBelonging>Adopted</ObjectBelonging></Properties></Form>"
            ))
        };
        let state = "<xr:PropertyState><xr:Property>Form</xr:Property><xr:State>Extended</xr:State></xr:PropertyState>";
        let a = descriptor("");
        assert!(extension_readback_equal(
            &a,
            &descriptor(state),
            Some("Form")
        ));
        assert!(!extension_readback_equal(&a, &descriptor(state), None));
        assert!(!extension_readback_equal(
            &a,
            &descriptor(&state.replace("Extended", "Other")),
            Some("Form")
        ));
    }
}
