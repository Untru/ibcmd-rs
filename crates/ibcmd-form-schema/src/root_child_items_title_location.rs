/// The child-items title-location member appended by the native revision-59 form root.
/// Native 8.5.1.1529 probes over the 12-member logical root trailer place it at
/// logical slot 8 (`-4` from the end when 0 optional panels are present):
/// code 0 omits the XML element (`Auto`), code 1 writes `Left`, code 2 writes
/// `LeftIfPossible`, and code 3 writes `Top`.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormRootChildItemsTitleLocationSchema;

impl FormRootChildItemsTitleLocationSchema {
    pub const FORM_XML_NAME: &'static str = "Form";
    pub const REVISION: &'static str = crate::FormRootV85TrailerSchema::REVISION;
    pub const XML_NAME: &'static str = "ChildItemsTitleLocation";
    pub const XML_NAMESPACE: &'static str = "http://v8.1c.ru/8.3/xcf/logform";
    pub const VALUES: &'static [(&'static str, Option<&'static str>)] = &[
        ("0", None),
        ("1", Some("Left")),
        ("2", Some("LeftIfPossible")),
        ("3", Some("Top")),
    ];

    pub const fn tail_slot() -> usize {
        8
    }

    pub fn from_raw_layout(tail_members: usize) -> Option<Self> {
        (tail_members == crate::FormRootV85TrailerSchema::LOGICAL_MEMBERS).then_some(Self)
    }

    /// Native 8.5.1.1529 XML 2.21 writes this element immediately after the
    /// layout alignment/width block (`ChildItemsWidth` / `VerticalAlign`) and
    /// immediately before `AutoFillCheck`. Keep every other child unchanged.
    pub fn complete_xml_child_order<'a>(
        parent: &str,
        existing: &'a [&'static str],
    ) -> std::borrow::Cow<'a, [&'static str]> {
        if parent != Self::FORM_XML_NAME || existing.contains(&Self::XML_NAME) {
            return std::borrow::Cow::Borrowed(existing);
        }
        let Some(anchor) = existing.iter().position(|name| *name == "AutoFillCheck") else {
            return std::borrow::Cow::Borrowed(existing);
        };
        let mut order = existing.to_vec();
        order.insert(anchor, Self::XML_NAME);
        std::borrow::Cow::Owned(order)
    }
}
