//! Parts the register family shares: layout generation, generated types,
//! references and collections, standard attributes, owned commands.

use anyhow::{Context, Result, anyhow};

use crate::metadata_model::attribute::{choice_parameter_links, choice_parameters, link_by_type};
use crate::metadata_model::brace::Brace;
use crate::metadata_model::types::{type_pattern, typed_value};
use crate::metadata_model::xml::Element;
use crate::metadata_model::{
    DescriptorContext, ObjectXml, localized, md_base, native_text, parse_bool,
};
use ibcmd_restructure::brace_list;

/// Which layout generation the rows follow. It is the configuration's
/// compatibility mode that decides, not the platform: БСП in 8.3.24
/// compatibility writes the legacy rows on 8.3.27, ERP УХ in 8.3.27
/// compatibility writes the same modern rows on 8.3.27 and 8.5.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Generation {
    /// Compatibility 8.3.24 and older.
    Legacy,
    /// Compatibility 8.3.25 and newer (8.3.27 and 8.5.1 are measured), or
    /// none.
    Modern,
}

impl Generation {
    pub fn of(context: &DescriptorContext) -> Self {
        match context.index.compatibility_version() {
            Some(version) if version < (8, 3, 25) => Generation::Legacy,
            _ => Generation::Modern,
        }
    }
    pub fn is_modern(self) -> bool {
        self == Generation::Modern
    }
}

/// A code from a `(name, code)` table.
pub fn code(name: &str, value: &str, table: &[(&str, i64)]) -> Result<Brace> {
    table
        .iter()
        .find(|(candidate, _)| *candidate == value)
        .map(|(_, code)| Brace::num(*code))
        .ok_or_else(|| anyhow!("unsupported <{name}> value {value:?}"))
}

/// `{<class id>,N,item...}`
pub fn collection(class: &str, items: Vec<Brace>) -> Brace {
    let mut list = Vec::with_capacity(items.len() + 2);
    list.push(Brace::atom(class));
    list.push(Brace::num(items.len() as i64));
    list.extend(items);
    Brace::List(list)
}

/// A collection item: `{<object>,0}`.
pub fn item(object: Brace) -> Brace {
    brace_list![object, Brace::num(0)]
}

/// TypeId/ValueId pairs of the object's generated types, in the order given.
pub fn generated(object: &ObjectXml<'_>, categories: &[&str]) -> Result<Vec<Brace>> {
    let info = object
        .element
        .child("InternalInfo")
        .ok_or_else(|| anyhow!("{} {} has no <InternalInfo>", object.kind, object.name))?;
    let mut out = Vec::with_capacity(categories.len() * 2);
    for category in categories {
        let generated = info
            .children_named("GeneratedType")
            .find(|generated| generated.attr("category") == Some(category))
            .ok_or_else(|| {
                anyhow!(
                    "{} {} has no generated type {category}",
                    object.kind,
                    object.name
                )
            })?;
        for id in ["TypeId", "ValueId"] {
            out.push(Brace::uuid(
                generated.child_text(id).unwrap_or_default().trim(),
            ));
        }
    }
    Ok(out)
}

/// The uuid a full metadata name resolves to; the nil uuid for an empty or
/// absent reference.
pub fn reference(context: &DescriptorContext, text: Option<&str>) -> Result<Brace> {
    let text = text.unwrap_or_default().trim();
    if text.is_empty() {
        return Ok(Brace::nil_uuid());
    }
    context
        .index
        .uuid_of(text)
        .map(Brace::uuid)
        .ok_or_else(|| anyhow!("unresolved reference {text}"))
}

/// The object's full name (`InformationRegister.X`,
/// `CalculationRegister.R.Recalculation.X`).
pub fn full_name(object: &ObjectXml<'_>, context: &DescriptorContext) -> Result<String> {
    context
        .index
        .objects_by_uuid
        .get(&object.uuid)
        .cloned()
        .ok_or_else(|| anyhow!("{} {} is not in the index", object.kind, object.name))
}

/// Uuids of the object's own `<Form>`, `<Template>`, `<Recalculation>`
/// children (listed by name), in document order.
pub fn owned_uuids(
    object: &ObjectXml<'_>,
    context: &DescriptorContext,
    tag: &str,
) -> Result<Vec<Brace>> {
    let Some(children) = object.child_objects() else {
        return Ok(Vec::new());
    };
    let owner = full_name(object, context)?;
    children
        .children_named(tag)
        .map(|child| {
            let name = format!("{owner}.{tag}.{}", child.text.trim());
            context
                .index
                .uuid_of(&name)
                .map(Brace::uuid)
                .ok_or_else(|| anyhow!("unresolved {name}"))
        })
        .collect()
}

const METADATA_REF: &str = "157fa490-4ce9-11d4-9415-008048da11f9";

/// `{"#",157fa490-...,{1,<uuid>}}`: a metadata object reference value.
pub fn md_ref(uuid: Brace) -> Brace {
    brace_list![
        Brace::str("#"),
        Brace::atom(METADATA_REF),
        brace_list![Brace::num(1), uuid],
    ]
}

/// `{0,N,<md ref>...}` from a list of `<xr:Item>` full names.
pub fn md_ref_list(context: &DescriptorContext, items: Option<&Element>) -> Result<Brace> {
    let mut list = vec![Brace::num(0)];
    let mut refs = Vec::new();
    if let Some(items) = items {
        for item in items.children_named("Item") {
            refs.push(md_ref(reference(context, Some(&item.text))?));
        }
    }
    list.push(Brace::num(refs.len() as i64));
    list.extend(refs);
    Ok(Brace::List(list))
}

// ---------------------------------------------------------------------------
// Standard attributes.

const STANDARD_ATTRIBUTE_CLASS: &str = "510405d3-2a0c-4fea-960a-7fee59b32f9b";
const LOCALIZED_STRING: &str = "87024738-fc2a-4436-ada1-df79d395c424";

/// The `<StandardAttributes>` of a register or journal:
/// `{1,{1,N,<marker>,510405d3-...,<bag>,...}}`, `{0}` when there are none.
pub struct StandardAttributes {
    entries: Vec<(Brace, StandardAttribute)>,
}

impl StandardAttributes {
    pub fn from_xml(
        object: &ObjectXml<'_>,
        context: &DescriptorContext,
        marker: fn(&str) -> Option<Brace>,
    ) -> Result<Self> {
        let generation = Generation::of(context);
        let mut entries = Vec::new();
        if let Some(list) = object.properties()?.child("StandardAttributes") {
            for element in list.children_named("StandardAttribute") {
                let name = element.attr("name").unwrap_or_default();
                let code = marker(name).ok_or_else(|| {
                    anyhow!("unknown standard attribute {name} of {}", object.kind)
                })?;
                let attribute = StandardAttribute::from_xml(element, context, generation, marker)
                    .with_context(|| format!("standard attribute {name}"))?;
                entries.push((code, attribute));
            }
        }
        Ok(Self { entries })
    }

    pub fn to_brace(self) -> Brace {
        if self.entries.is_empty() {
            return brace_list![Brace::num(0)];
        }
        let mut list = vec![Brace::num(1), Brace::num(self.entries.len() as i64)];
        for (marker, attribute) in self.entries {
            list.push(marker);
            list.push(Brace::atom(STANDARD_ATTRIBUTE_CLASS));
            list.push(attribute.to_brace());
        }
        brace_list![Brace::num(1), Brace::List(list)]
    }
}

/// One standard attribute's property bag: `{13,24,<key>,<value>,...}` with
/// the keys in uuid order, `{14,25,...}` when the modern generation adds
/// TypeReductionMode.
pub struct StandardAttribute {
    generation: Generation,
    link_by_type: Brace,
    choice_parameter_links: Brace,
    choice_parameters: Brace,
    fill_checking: i64,
    multi_line: bool,
    fill_from_filling_value: bool,
    create_on_input: i64,
    type_reduction_mode: i64,
    max_value: Brace,
    tool_tip: Brace,
    extended_edit: bool,
    format: Brace,
    choice_form: Brace,
    quick_choice: i64,
    choice_history_on_input: i64,
    edit_format: Brace,
    password_mode: bool,
    data_history: i64,
    mark_negatives: bool,
    min_value: Brace,
    synonym: Brace,
    comment: String,
    full_text_search: i64,
    fill_value: Brace,
    mask: String,
}

fn enum_value(name: &str, value: &str, table: &[(&str, i64)]) -> Result<i64> {
    table
        .iter()
        .find(|(candidate, _)| *candidate == value)
        .map(|(_, code)| *code)
        .ok_or_else(|| anyhow!("unsupported <{name}> value {value:?}"))
}

impl StandardAttribute {
    fn from_xml(
        element: &Element,
        context: &DescriptorContext,
        generation: Generation,
        marker: fn(&str) -> Option<Brace>,
    ) -> Result<Self> {
        let text = |name: &str| -> &str { element.child_text(name).unwrap_or_default().trim() };
        let flag = |name: &str| -> Result<bool> {
            match element.child_text(name) {
                Some(value) => parse_bool(value.trim()),
                None => Ok(false),
            }
        };
        let choice = |name: &str, table: &[(&str, i64)]| enum_value(name, text(name), table);
        // A link to another standard attribute of the same register is the
        // register's own marker (`AccountingRegister.X.StandardAttribute.Account`
        // -> `{-10}`); anything else is a plain field data path.
        let link = element.child("LinkByType");
        let path = link
            .and_then(|link| link.child_text("DataPath"))
            .unwrap_or_default()
            .trim();
        let link_by_type = match path.rsplit_once(".StandardAttribute.") {
            Some((_, attribute)) => {
                let target = marker(attribute)
                    .ok_or_else(|| anyhow!("unsupported LinkByType data path {path}"))?;
                let item = link
                    .and_then(|link| link.child_text("LinkItem"))
                    .unwrap_or("0")
                    .trim();
                brace_list![Brace::num(3), Brace::num(1), target, Brace::atom(item)]
            }
            None => link_by_type(link, context)?,
        };
        Ok(Self {
            generation,
            link_by_type,
            choice_parameter_links: choice_parameter_links(
                element.child("ChoiceParameterLinks"),
                context,
            )?,
            choice_parameters: choice_parameters(element.child("ChoiceParameters"), context)?,
            fill_checking: choice(
                "FillChecking",
                &[("DontCheck", 0), ("ShowError", 1), ("ShowWarning", 2)],
            )?,
            multi_line: flag("MultiLine")?,
            fill_from_filling_value: flag("FillFromFillingValue")?,
            create_on_input: choice("CreateOnInput", &[("Auto", 0), ("DontUse", 1), ("Use", 2)])?,
            type_reduction_mode: match element.child_text("TypeReductionMode") {
                Some(value) => enum_value(
                    "TypeReductionMode",
                    value.trim(),
                    &[("TransformValues", 0), ("DeleteData", 1)],
                )?,
                None => 0,
            },
            max_value: typed_value(element.child("MaxValue"), context)?,
            tool_tip: localized(element.child("ToolTip")),
            extended_edit: flag("ExtendedEdit")?,
            format: localized(element.child("Format")),
            choice_form: reference(context, element.child_text("ChoiceForm"))?,
            quick_choice: choice("QuickChoice", &[("Use", 0), ("DontUse", 1), ("Auto", 2)])?,
            choice_history_on_input: choice(
                "ChoiceHistoryOnInput",
                &[("Auto", 0), ("DontUse", 1)],
            )?,
            edit_format: localized(element.child("EditFormat")),
            password_mode: flag("PasswordMode")?,
            data_history: choice("DataHistory", &[("DontUse", 0), ("Use", 1)])?,
            mark_negatives: flag("MarkNegatives")?,
            min_value: typed_value(element.child("MinValue"), context)?,
            synonym: localized(element.child("Synonym")),
            comment: native_text(element.child_text("Comment").unwrap_or_default()),
            full_text_search: choice("FullTextSearch", &[("DontUse", 0), ("Use", 1)])?,
            fill_value: typed_value(element.child("FillValue"), context)?,
            mask: native_text(element.child_text("Mask").unwrap_or_default()),
        })
    }

    pub fn to_brace(self) -> Brace {
        fn hash(class: &str, value: Brace) -> Brace {
            brace_list![Brace::str("#"), Brace::atom(class), value]
        }
        fn nested(class: &str, code: i64) -> Brace {
            hash(class, brace_list![Brace::atom(class), Brace::num(code)])
        }
        fn boolean(value: bool) -> Brace {
            brace_list![Brace::str("B"), Brace::flag(value)]
        }
        fn string(value: String) -> Brace {
            brace_list![Brace::str("S"), Brace::str(value)]
        }
        use ibcmd_format_schema::standard_attribute_bag as bag;
        let modern = self.generation.is_modern();
        let mut entries: Vec<(&str, Brace)> = vec![
            (
                bag::KEY_LINK_BY_TYPE,
                hash(bag::WRAPPER_LINK_BY_TYPE, self.link_by_type),
            ),
            (
                bag::KEY_FILL_CHECKING,
                hash(bag::WRAPPER_FILL_CHECKING, Brace::num(self.fill_checking)),
            ),
            (bag::KEY_MULTI_LINE, boolean(self.multi_line)),
            (
                bag::KEY_FILL_FROM_FILLING_VALUE,
                boolean(self.fill_from_filling_value),
            ),
            (
                bag::KEY_CREATE_ON_INPUT,
                nested(bag::WRAPPER_CREATE_ON_INPUT, self.create_on_input),
            ),
        ];
        if modern {
            entries.push((
                bag::KEY_TYPE_REDUCTION_MODE,
                nested(bag::WRAPPER_TYPE_REDUCTION_MODE, self.type_reduction_mode),
            ));
        }
        entries.extend([
            (bag::KEY_MAX_VALUE, self.max_value),
            (bag::KEY_TOOL_TIP, hash(LOCALIZED_STRING, self.tool_tip)),
            (bag::KEY_EXTENDED_EDIT, boolean(self.extended_edit)),
            (bag::KEY_FORMAT, hash(LOCALIZED_STRING, self.format)),
            (bag::KEY_CHOICE_FORM, md_ref(self.choice_form)),
            (
                bag::KEY_QUICK_CHOICE,
                nested(bag::WRAPPER_QUICK_CHOICE, self.quick_choice),
            ),
            (
                bag::KEY_CHOICE_HISTORY_ON_INPUT,
                hash(
                    bag::WRAPPER_CHOICE_HISTORY_ON_INPUT,
                    Brace::num(self.choice_history_on_input),
                ),
            ),
            (
                bag::KEY_EDIT_FORMAT,
                hash(LOCALIZED_STRING, self.edit_format),
            ),
            (bag::KEY_PASSWORD_MODE, boolean(self.password_mode)),
            (
                bag::KEY_DATA_HISTORY,
                nested(bag::WRAPPER_DATA_HISTORY, self.data_history),
            ),
            (bag::KEY_MARK_NEGATIVES, boolean(self.mark_negatives)),
            (bag::KEY_MIN_VALUE, self.min_value),
            (bag::KEY_SYNONYM, hash(LOCALIZED_STRING, self.synonym)),
            (bag::KEY_COMMENT, string(self.comment)),
            (
                bag::KEY_FULL_TEXT_SEARCH,
                nested(bag::WRAPPER_FULL_TEXT_SEARCH, self.full_text_search),
            ),
            (
                bag::KEY_CHOICE_PARAMETER_LINKS,
                hash(
                    bag::WRAPPER_CHOICE_PARAMETER_LINKS,
                    self.choice_parameter_links,
                ),
            ),
            (bag::KEY_FILL_VALUE, self.fill_value),
            (bag::KEY_MASK, string(self.mask)),
            (
                bag::KEY_CHOICE_PARAMETERS,
                hash(bag::WRAPPER_CHOICE_PARAMETERS, self.choice_parameters),
            ),
        ]);
        let mut list = vec![
            Brace::num(if modern { 14 } else { 13 }),
            Brace::num(entries.len() as i64),
        ];
        for (key, value) in entries {
            list.push(Brace::atom(key));
            list.push(value);
        }
        Brace::List(list)
    }
}

// ---------------------------------------------------------------------------
// Owned commands.

const COMMAND_CLASS: &str = "078a6af8-d22c-4248-9c33-7e90075a3d2c";

/// A `<Command>` child: `{{0,{1,{2,<uuid>,078a6af8-...},{9,<picture>,
/// Representation,ToolTip,1,Shortcut,0,{1,Group},CommandParameterType,
/// <md base>,ModifiesData,ParameterUseMode,OnMainServerUnavalableBehavior}}},0}`.
pub fn command(element: &Element, context: &DescriptorContext) -> Result<Brace> {
    let properties = element
        .child("Properties")
        .ok_or_else(|| anyhow!("<Command> has no <Properties>"))?;
    let uuid = element
        .attr("uuid")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let text = |name: &str| -> &str { properties.child_text(name).unwrap_or_default().trim() };
    let name = text("Name");
    let group = command_group(text("Group"), context).with_context(|| format!("command {name}"))?;
    let body = brace_list![
        Brace::num(9),
        picture(properties.child("Picture"), context).with_context(|| format!("command {name}"))?,
        code(
            "Representation",
            text("Representation"),
            &[
                ("Text", 0),
                ("Picture", 1),
                ("PictureAndText", 2),
                ("Auto", 3)
            ],
        )?,
        localized(properties.child("ToolTip")),
        Brace::num(1),
        shortcut(text("Shortcut"))?,
        Brace::num(0),
        brace_list![Brace::num(1), group],
        type_pattern(properties.child("CommandParameterType"), context)
            .with_context(|| format!("command {name}"))?,
        md_base(&uuid, properties),
        Brace::flag(parse_bool(text("ModifiesData"))?),
        code(
            "ParameterUseMode",
            text("ParameterUseMode"),
            &[("Single", 0), ("Multiple", 1)],
        )?,
        code(
            "OnMainServerUnavalableBehavior",
            text("OnMainServerUnavalableBehavior"),
            crate::metadata_model::common::MAIN_SERVER_UNAVAILABLE_BEHAVIORS,
        )?,
    ];
    Ok(item(brace_list![
        Brace::num(0),
        brace_list![
            Brace::num(1),
            brace_list![
                Brace::num(2),
                Brace::uuid(&uuid),
                Brace::atom(COMMAND_CLASS)
            ],
            body,
        ],
    ]))
}

/// A command's `<Group>`: a platform group by name or a `CommandGroup.X`.
fn command_group(name: &str, context: &DescriptorContext) -> Result<Brace> {
    if let Some(platform) = ibcmd_format_schema::form_commands::common_command_group_uuid(name) {
        return Ok(Brace::atom(platform));
    }
    reference(context, Some(name))
}

/// Standard pictures stored by code rather than by uuid.
#[doc(hidden)]
pub const STANDARD_PICTURE_CODES: &[(&str, i64)] = ibcmd_1c_vocab::PICTURE_CODES;

/// `{4,0,{0},"",-1,-1,1,0,""}` for no picture, `{4,1,{0,<uuid>},...}` for a
/// common or uuid-stored standard picture, `{4,1,{<code>},...}` for a coded
/// standard picture; slot 6 is LoadTransparent.
fn picture(element: Option<&Element>, context: &DescriptorContext) -> Result<Brace> {
    let reference_text = element
        .and_then(|element| element.child_text("Ref"))
        .unwrap_or_default()
        .trim();
    let tail = |present: bool, value: Brace, transparent: bool| {
        brace_list![
            Brace::num(4),
            Brace::flag(present),
            value,
            Brace::str(""),
            Brace::num(-1),
            Brace::num(-1),
            Brace::flag(transparent),
            Brace::num(0),
            Brace::str(""),
        ]
    };
    if reference_text.is_empty() {
        return Ok(tail(false, brace_list![Brace::num(0)], true));
    }
    let transparent = match element.and_then(|element| element.child_text("LoadTransparent")) {
        Some(value) => parse_bool(value.trim())?,
        None => false,
    };
    const ZERO_PICTURE_REFERENCE: &str = "0";
    let value = if reference_text == ZERO_PICTURE_REFERENCE {
        // A present picture can carry the platform's zero picture code.
        brace_list![Brace::num(0)]
    } else if let Some(name) = reference_text.strip_prefix("StdPicture.") {
        if let Some((_, code)) = STANDARD_PICTURE_CODES
            .iter()
            .find(|(candidate, _)| *candidate == name)
        {
            brace_list![Brace::num(*code)]
        } else {
            let uuid = ibcmd_1c_vocab::standard_picture_uuid(reference_text)
                .ok_or_else(|| anyhow!("unknown standard picture {reference_text}"))?;
            brace_list![Brace::num(0), Brace::uuid(uuid)]
        }
    } else {
        brace_list![Brace::num(0), reference(context, Some(reference_text))?]
    };
    Ok(tail(true, value, transparent))
}

/// `{0,<virtual-key code>,<modifiers>}` with Shift 4, Ctrl 8 and Alt 16
/// summed; `{0,0,0}` for none.
pub fn shortcut(text: &str) -> Result<Brace> {
    let (code, mask) = ibcmd_format_schema::form::parse_shortcut_tuple(
        text,
        false,
        ibcmd_format_schema::form::ShortcutKeySet::BasicNoSpace,
    )
    .map_err(|_| anyhow!("unsupported shortcut {text:?}"))?;
    Ok(brace_list![
        Brace::num(0),
        Brace::num(i64::from(code)),
        Brace::num(i64::from(mask)),
    ])
}

#[cfg(test)]
mod picture_tests {
    use super::*;

    #[test]
    fn zero_code_preserves_a_present_command_picture() {
        let context = DescriptorContext::with_files(std::path::Path::new("."), "2.20", &[])
            .expect("empty descriptor index");
        let leaf = |name: &str, text: &str| Element {
            name: name.to_string(),
            text: text.to_string(),
            ..Element::default()
        };
        let xml = Element {
            name: "Picture".to_string(),
            children: vec![leaf("Ref", "0"), leaf("LoadTransparent", "false")],
            ..Element::default()
        };
        let actual = picture(Some(&xml), &context).expect("recognize native zero picture code");
        let expected = brace_list![
            Brace::num(4),
            Brace::num(1),
            brace_list![Brace::num(0)],
            Brace::str(""),
            Brace::num(-1),
            Brace::num(-1),
            Brace::num(0),
            Brace::num(0),
            Brace::str(""),
        ];
        assert_eq!(actual, expected);
    }
}
