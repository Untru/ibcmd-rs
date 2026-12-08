/// The `MarkRequiredComplete` member appended by the native revision-73 table.
/// Native 8.5.1.1529 probes over the 28-member table tail place it at slot 15:
/// code 0 writes `false`, code 1 writes `true`, and code 2 omits the XML element.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormTableMarkRequiredCompleteSchema;

impl FormTableMarkRequiredCompleteSchema {
    pub const TABLE_XML_NAME: &'static str = "Table";
    pub const REVISION: &'static str = "73";
    pub const XML_NAME: &'static str = "MarkRequiredComplete";
    pub const XML_NAMESPACE: &'static str = "http://v8.1c.ru/8.3/xcf/logform";
    pub const VALUES: &'static [(&'static str, Option<&'static str>)] =
        &[("0", Some("false")), ("1", Some("true")), ("2", None)];

    pub const fn tail_slot() -> usize {
        15
    }

    pub fn from_raw_layout(revision: &str, tail_members: usize) -> Option<Self> {
        (revision == Self::REVISION && tail_members == 28).then_some(Self)
    }

    /// Native 8.5.1.1529 XML 2.21 places this member after `AutoMarkIncomplete`
    /// and before `SearchOnInput`. Keep every other child unchanged.
    pub fn complete_xml_child_order<'a>(
        parent: &str,
        existing: &'a [&'static str],
    ) -> std::borrow::Cow<'a, [&'static str]> {
        if parent != Self::TABLE_XML_NAME || existing.contains(&Self::XML_NAME) {
            return std::borrow::Cow::Borrowed(existing);
        }
        let Some(anchor) = existing
            .iter()
            .position(|name| *name == "AutoMarkIncomplete")
        else {
            return std::borrow::Cow::Borrowed(existing);
        };
        let mut order = existing.to_vec();
        order.insert(anchor + 1, Self::XML_NAME);
        std::borrow::Cow::Owned(order)
    }
}
