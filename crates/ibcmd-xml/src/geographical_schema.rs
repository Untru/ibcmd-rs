//! Codec for 1C `GeographicalSchema` templates (`Ext/Template.xml` <-> native
//! `"1CInternalMapFormat",2,{...}` brace storage).

use std::error::Error;
use std::fmt::{self, Display, Formatter};

use crate::{AttributeKind, XmlElement, XmlNode, XmlReader};

pub const GEOGRAPHICAL_SCHEME_XML_ROOT: &str = "GeographicalScheme";
pub const GEOGRAPHICAL_SCHEME_XML_NS: &str = "http://v8.1c.ru/8.3/xcf/extrnprops";
const GEO_DATA_NS: &str = "http://v8.1c.ru/8.2/data/geo";
const CORE_NS: &str = "http://v8.1c.ru/8.1/data/core";
const MAP_FORMAT_TAG: &str = "\"1CInternalMapFormat\"";

/// All 37 `GeographicalSchemaProjection` enum literals in platform ordinal order (0..36).
pub const GEOGRAPHICAL_SCHEMA_PROJECTIONS: &[&str] = &[
    "CylindricalMillerProjection",
    "CylindricalLambertEqualAreaProjection",
    "CylindricalGallStereographicProjection",
    "CylindricalEquidistantProjection",
    "PseudoCylindricalSinusoidalProjection",
    "PseudoCylindricalMollweideProjection",
    "PseudoCylindricalRobinsonProjection",
    "PseudoCylindricalEckert1Projection",
    "PseudoCylindricalEckert2Projection",
    "PseudoCylindricalEckert3Projection",
    "PseudoCylindricalEckert4Projection",
    "PseudoCylindricalEckert5Projection",
    "PseudoCylindricalEckert6Projection",
    "PseudoCylindricalHatanoAsymetricalEqualAreaProjection",
    "PseudoCylindricalLoximutalProjection",
    "PseudoCylindricalMcBrydeThomasFlatPolarParabolicProjection",
    "PseudoCylindricalMcBrydeThomasFlatPolarQuarticProjection",
    "PseudoCylindricalMcBrydeThomasFlatPolarSinusoidalProjection",
    "PseudoCylindricalPutninP2Projection",
    "PseudoCylindricalPutninP5Projection",
    "PseudoCylindricalWinkel1Projection",
    "PseudoCylindricalBoggsEumorphicProjection",
    "AzimuthalHammerProjection",
    "AzimuthalWagner7Projection",
    "AzimuthalAitoffProjection",
    "AzimuthalWinkelTripelProjection",
    "AzimuthalEquidistantProjection",
    "AzimuthalLambertEqualAreaProjection",
    "MiscellaneousAugustEpicycloidalProjection",
    "MiscellaneousBaconGlobularProjection",
    "MiscellaneousNicolosiGlobularProjection",
    "MiscellaneousApianGlobular1Projection",
    "MiscellaneousOrteliusOvalProjection",
    "MiscellaneousVanDerGrinten1Projection",
    "MiscellaneousVanDerGrinten2Projection",
    "MiscellaneousVanDerGrinten3Projection",
    "ConicLambertEqualAreaProjection",
];

const DEFAULT_TITLE_FONT: &str = "{7,2,0,\r\n{-20},1,100}";
const DEFAULT_TEXT_COLOR: &str = "{3,3,\r\n{-3}\r\n}";
const DEFAULT_BORDER: &str = "{3,0,\r\n{0},0,1,0,48312c09-257f-4b29-b280-284dd89efc1e}";
const DEFAULT_BACK_COLOR: &str = "{3,3,\r\n{-22}\r\n}";
const DEFAULT_BORDER_COLOR: &str = "{3,3,\r\n{-10}\r\n}";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GeographicalSchemaCodecError(String);

impl GeographicalSchemaCodecError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl Display for GeographicalSchemaCodecError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Error for GeographicalSchemaCodecError {}

#[derive(Clone, Copy, Debug, Default)]
struct GeoMargins {
    left: i64,
    right: i64,
    top: i64,
    bottom: i64,
}

#[derive(Clone, Debug)]
struct GeoSchemaModel {
    cur_id: i64,
    proj_index: usize,
    show_mode: u8,
    scale: f64,
    xmn: f64,
    ymn: f64,
    xmx: f64,
    ymx: f64,
    vxn: f64,
    vxx: f64,
    vyn: f64,
    vyx: f64,
    title_show: bool,
    title_txt: Vec<(String, String)>,
    title_margins: GeoMargins,
    legend_show: bool,
    legend_margins: GeoMargins,
    drawing_margins: GeoMargins,
}

pub fn looks_like_geographical_schema_blob_text(text: &str) -> bool {
    text.trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with("\"1CInternalMapFormat\",")
}

/// Compiles `Ext/Template.xml` (`<GeographicalScheme ...>`) into the native
/// UTF-8 BOM + `"1CInternalMapFormat",2,{...}` plain payload (before raw-deflate).
pub fn compile_geographical_schema_xml(
    xml: &[u8],
) -> Result<Vec<u8>, GeographicalSchemaCodecError> {
    let document = XmlReader::from_slice(xml).map_err(|err| {
        GeographicalSchemaCodecError::new(format!("invalid GeographicalScheme XML: {err}"))
    })?;
    let root = document.root();
    if root.name().local() != GEOGRAPHICAL_SCHEME_XML_ROOT {
        return Err(GeographicalSchemaCodecError::new(format!(
            "expected root `<{GEOGRAPHICAL_SCHEME_XML_ROOT}>`, got `<{}>`",
            root.name().local()
        )));
    }
    if let Some(ns) = default_namespace_uri(root)
        && ns != GEOGRAPHICAL_SCHEME_XML_NS
    {
        return Err(GeographicalSchemaCodecError::new(format!(
            "unexpected GeographicalScheme namespace `{ns}`"
        )));
    }

    let cur_id = parse_opt_i64(attr_local(root, "curId"), 1, "curId")?;
    let proj_name = attr_local(root, "proj").unwrap_or("CylindricalMillerProjection");
    let proj_index = GEOGRAPHICAL_SCHEMA_PROJECTIONS
        .iter()
        .position(|&item| item == proj_name)
        .ok_or_else(|| {
            GeographicalSchemaCodecError::new(format!(
                "unsupported GeographicalSchema projection `{proj_name}`"
            ))
        })?;
    let show_mode = match attr_local(root, "showMode").unwrap_or("AllData") {
        "AllData" => 0,
        "ScaleDefined" => 1,
        "SpecifiedArea" => 2,
        other => {
            return Err(GeographicalSchemaCodecError::new(format!(
                "unsupported GeographicalSchema showMode `{other}`"
            )));
        }
    };
    if let Some(use_output) = attr_local(root, "useOutput")
        && !matches!(use_output, "Auto" | "Enable" | "Disable")
    {
        return Err(GeographicalSchemaCodecError::new(format!(
            "unsupported GeographicalSchema useOutput `{use_output}`"
        )));
    }

    let scale = parse_opt_f64(attr_local(root, "scale"), 1.0, "scale")?;
    let xmn = parse_opt_f64(attr_local(root, "xmn"), 0.0, "xmn")?;
    let xmx = parse_opt_f64(attr_local(root, "xmx"), 0.0, "xmx")?;
    let ymn = parse_opt_f64(attr_local(root, "ymn"), 0.0, "ymn")?;
    let ymx = parse_opt_f64(attr_local(root, "ymx"), 0.0, "ymx")?;
    let vxn = parse_opt_f64(attr_local(root, "vxn"), 0.0, "vxn")?;
    let vxx = parse_opt_f64(attr_local(root, "vxx"), 0.0, "vxx")?;
    let vyn = parse_opt_f64(attr_local(root, "vyn"), 0.0, "vyn")?;
    let vyx = parse_opt_f64(attr_local(root, "vyx"), 0.0, "vyx")?;

    let mut title_show = false;
    let mut title_txt = Vec::new();
    let mut title_margins = GeoMargins::default();
    let mut legend_show = false;
    let mut legend_margins = GeoMargins::default();
    let mut drawing_margins = GeoMargins::default();

    for child in child_elements(root) {
        match child.name().local() {
            "legend" => {
                legend_show = parse_opt_bool(attr_local(child, "show"), false, "legend/@show")?;
                legend_margins = parse_margins(child, "legend")?;
                if child_elements(child).next().is_some() {
                    return Err(GeographicalSchemaCodecError::new(
                        "unsupported child elements inside `<legend>`",
                    ));
                }
            }
            "title" => {
                title_show = parse_opt_bool(attr_local(child, "show"), false, "title/@show")?;
                title_margins = parse_margins(child, "title")?;
                for sub in child_elements(child) {
                    if sub.name().local() != "txt" {
                        return Err(GeographicalSchemaCodecError::new(format!(
                            "unsupported child element `<{}>` inside `<title>`",
                            sub.name().local()
                        )));
                    }
                    title_txt = parse_localized_items(sub)?;
                }
            }
            "drawing" => {
                drawing_margins = parse_margins(child, "drawing")?;
                if child_elements(child).next().is_some() {
                    return Err(GeographicalSchemaCodecError::new(
                        "unsupported child elements inside `<drawing>`",
                    ));
                }
            }
            other => {
                return Err(GeographicalSchemaCodecError::new(format!(
                    "unsupported GeographicalScheme child element `<{other}>`"
                )));
            }
        }
    }

    let model = GeoSchemaModel {
        cur_id,
        proj_index,
        show_mode,
        scale,
        xmn,
        ymn,
        xmx,
        ymx,
        vxn,
        vxx,
        vyn,
        vyx,
        title_show,
        title_txt: strip_redundant_default_lang(title_txt),
        title_margins,
        legend_show,
        legend_margins,
        drawing_margins,
    };

    Ok(format_native_geographical_schema(&model).into_bytes())
}

/// Decodes a native `"1CInternalMapFormat",2,{...}` plain payload into
/// platform-canonical `<GeographicalScheme ...>` XML.
pub fn decode_geographical_schema_blob_text(
    plain: &str,
) -> Result<String, GeographicalSchemaCodecError> {
    let trimmed = plain.trim_start_matches('\u{feff}').trim();
    let rest = trimmed
        .strip_prefix(MAP_FORMAT_TAG)
        .ok_or_else(|| {
            GeographicalSchemaCodecError::new(
                "GeographicalSchema body does not start with `\"1CInternalMapFormat\"`",
            )
        })?
        .trim_start();
    let rest = rest
        .strip_prefix(',')
        .ok_or_else(|| GeographicalSchemaCodecError::new("missing comma after format marker"))?
        .trim_start();
    let rest = rest
        .strip_prefix('2')
        .ok_or_else(|| {
            GeographicalSchemaCodecError::new("unsupported GeographicalSchema revision")
        })?
        .trim_start();
    let rest = rest
        .strip_prefix(',')
        .ok_or_else(|| GeographicalSchemaCodecError::new("missing comma after revision"))?
        .trim_start();

    let fields = split_braced_fields(rest)?;
    if fields.len() < 12 {
        return Err(GeographicalSchemaCodecError::new(format!(
            "GeographicalSchema root tuple expected at least 12 members, got {}",
            fields.len()
        )));
    }

    let head = split_braced_fields(fields[0])?;
    if head.len() < 2 {
        return Err(GeographicalSchemaCodecError::new(
            "GeographicalSchema header tuple is too short",
        ));
    }
    let cur_id = head[0].trim().parse::<i64>().map_err(|_| {
        GeographicalSchemaCodecError::new(format!("invalid curId `{}`", head[0].trim()))
    })?;
    let proj_index = head[1].trim().parse::<usize>().map_err(|_| {
        GeographicalSchemaCodecError::new(format!("invalid proj index `{}`", head[1].trim()))
    })?;
    if proj_index >= GEOGRAPHICAL_SCHEMA_PROJECTIONS.len() {
        return Err(GeographicalSchemaCodecError::new(format!(
            "out-of-range GeographicalSchema projection index {proj_index}"
        )));
    }

    let bounds = split_braced_fields(fields[1])?;
    if bounds.len() < 6 {
        return Err(GeographicalSchemaCodecError::new(
            "GeographicalSchema bounds tuple is too short",
        ));
    }
    let xmn = parse_native_f64(bounds[0], "xmn")?;
    let ymn = parse_native_f64(bounds[1], "ymn")?;
    let xmx = parse_native_f64(bounds[2], "xmx")?;
    let ymx = parse_native_f64(bounds[3], "ymx")?;
    if bounds[4].trim() != "0" {
        return Err(GeographicalSchemaCodecError::new(format!(
            "unsupported non-empty GeographicalSchema bounds collection count `{}`",
            bounds[4].trim()
        )));
    }

    let title = split_braced_fields(fields[2])?;
    if title.len() < 13 {
        return Err(GeographicalSchemaCodecError::new(
            "GeographicalSchema title tuple is too short",
        ));
    }
    let title_show = parse_native_bool(title[0], "title.show")?;
    let title_txt = parse_native_localized_string(title[1])?;
    let title_margins = GeoMargins {
        left: parse_native_i64(title[9], "title.left")?,
        right: parse_native_i64(title[10], "title.right")?,
        top: parse_native_i64(title[11], "title.top")?,
        bottom: parse_native_i64(title[12], "title.bottom")?,
    };

    let legend = split_braced_fields(fields[3])?;
    if legend.len() < 14 {
        return Err(GeographicalSchemaCodecError::new(
            "GeographicalSchema legend tuple is too short",
        ));
    }
    let legend_show = parse_native_bool(legend[0], "legend.show")?;
    if legend[7].trim() != "0" {
        return Err(GeographicalSchemaCodecError::new(
            "unsupported non-empty GeographicalSchema legend items",
        ));
    }
    let legend_margins = GeoMargins {
        left: parse_native_i64(legend[9], "legend.left")?,
        right: parse_native_i64(legend[10], "legend.right")?,
        top: parse_native_i64(legend[11], "legend.top")?,
        bottom: parse_native_i64(legend[12], "legend.bottom")?,
    };

    let drawing = split_braced_fields(fields[4])?;
    if drawing.len() < 8 {
        return Err(GeographicalSchemaCodecError::new(
            "GeographicalSchema drawing tuple is too short",
        ));
    }
    let drawing_margins = GeoMargins {
        left: parse_native_i64(drawing[4], "drawing.left")?,
        right: parse_native_i64(drawing[5], "drawing.right")?,
        top: parse_native_i64(drawing[6], "drawing.top")?,
        bottom: parse_native_i64(drawing[7], "drawing.bottom")?,
    };

    let layers = split_braced_fields(fields[5])?;
    if layers.first().map(|s| s.trim()) != Some("0") {
        return Err(GeographicalSchemaCodecError::new(
            "unsupported non-empty GeographicalSchema layers",
        ));
    }

    let proj = GEOGRAPHICAL_SCHEMA_PROJECTIONS[proj_index];
    let mut xml = String::new();
    xml.push_str("\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n");
    xml.push_str(&format!(
        "<GeographicalScheme xmlns=\"{GEOGRAPHICAL_SCHEME_XML_NS}\" \
         xmlns:d1p1=\"{GEO_DATA_NS}\" \
         xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" \
         xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" \
         xsi:type=\"d1p1:GeographicalSchema\" \
         curId=\"{cur_id}\" proj=\"{proj}\" showMode=\"AllData\" scale=\"1\" \
         xmn=\"{xmn}\" xmx=\"{xmx}\" ymn=\"{ymn}\" ymx=\"{ymx}\" \
         dxn=\"0\" dxx=\"0\" dyn=\"0\" dyx=\"0\" \
         vxn=\"0\" vxx=\"0\" vyn=\"0\" vyx=\"0\" useOutput=\"Auto\">\r\n",
        xmn = format_xml_number(xmn),
        xmx = format_xml_number(xmx),
        ymn = format_xml_number(ymn),
        ymx = format_xml_number(ymx),
    ));

    xml.push_str("\t<d1p1:legend");
    if legend_show {
        xml.push_str(" show=\"true\"");
    }
    xml.push_str(&format!(
        " left=\"{}\" right=\"{}\" top=\"{}\" bottom=\"{}\"/>\r\n",
        legend_margins.left, legend_margins.right, legend_margins.top, legend_margins.bottom
    ));

    let emitted_txt = with_default_lang_fallback(&title_txt);
    xml.push_str("\t<d1p1:title");
    if title_show {
        xml.push_str(" show=\"true\"");
    }
    xml.push_str(&format!(
        " left=\"{}\" right=\"{}\" top=\"{}\" bottom=\"{}\"",
        title_margins.left, title_margins.right, title_margins.top, title_margins.bottom
    ));
    if emitted_txt.is_empty() {
        xml.push_str("/>\r\n");
    } else {
        xml.push_str(">\r\n\t\t<d1p1:txt>\r\n");
        for (lang, content) in emitted_txt {
            xml.push_str(&format!(
                "\t\t\t<item xmlns=\"{CORE_NS}\">\r\n\
                 \t\t\t\t<lang>{}</lang>\r\n\
                 \t\t\t\t<content>{}</content>\r\n\
                 \t\t\t</item>\r\n",
                escape_xml(&lang),
                escape_xml(&content)
            ));
        }
        xml.push_str("\t\t</d1p1:txt>\r\n\t</d1p1:title>\r\n");
    }

    xml.push_str(&format!(
        "\t<d1p1:drawing left=\"{}\" right=\"{}\" top=\"{}\" bottom=\"{}\"/>\r\n",
        drawing_margins.left, drawing_margins.right, drawing_margins.top, drawing_margins.bottom
    ));
    xml.push_str("</GeographicalScheme>");
    Ok(xml)
}

fn format_native_geographical_schema(model: &GeoSchemaModel) -> String {
    let txt_tuple = if model.title_txt.is_empty() {
        "{1,0}".to_string()
    } else {
        let mut s = format!("{{1,{},\r\n", model.title_txt.len());
        for (idx, (lang, content)) in model.title_txt.iter().enumerate() {
            if idx > 0 {
                s.push_str(",\r\n");
            }
            s.push_str(&format!(
                "{{\"{}\",\"{}\"}}",
                escape_brace_str(lang),
                escape_brace_str(content)
            ));
        }
        s.push_str("\r\n}");
        s
    };

    let scale_int = model.scale.trunc() as i64;
    let (vyn, vyx) = match model.show_mode {
        1 => (model.ymn, model.ymx),
        2 => (model.vyn, model.vyx),
        _ => (0.0, 0.0),
    };
    let (vxn, vxx) = (model.vxn, model.vxx);
    let _ = (vxn, vxx);

    format!(
        "\u{feff}{MAP_FORMAT_TAG},2,\r\n\
         {{\r\n\
         {{{cur_id},{proj},0,0}},\r\n\
         {{{xmn},{ymn},{xmx},{ymx},0,\r\n\
         {{}}\r\n\
         }},\r\n\
         {{{title_show},\r\n\
         {txt_tuple},\r\n\
         {DEFAULT_TITLE_FONT},\r\n\
         {DEFAULT_TEXT_COLOR},1,\r\n\
         {DEFAULT_BORDER},\r\n\
         {DEFAULT_BACK_COLOR},0,\r\n\
         {DEFAULT_BORDER_COLOR},{tl},{tr},{tt},{tb}}},\r\n\
         {{{legend_show},\r\n\
         {DEFAULT_TITLE_FONT},\r\n\
         {DEFAULT_TEXT_COLOR},\r\n\
         {DEFAULT_BORDER},\r\n\
         {DEFAULT_BACK_COLOR},0,\r\n\
         {DEFAULT_BORDER_COLOR},0,\r\n\
         {{}},{ll},{lr},{lt},{lb},0}},\r\n\
         {{\r\n\
         {DEFAULT_BORDER},\r\n\
         {DEFAULT_BACK_COLOR},0,\r\n\
         {DEFAULT_BORDER_COLOR},{dl},{dr},{dt},{db}}},\r\n\
         {{0,\r\n\
         {{}}\r\n\
         }},{show_mode},{scale_int},0,0,{vyn},{vyx}}}",
        cur_id = model.cur_id,
        proj = model.proj_index,
        xmn = format_xml_number(model.xmn),
        ymn = format_xml_number(model.ymn),
        xmx = format_xml_number(model.xmx),
        ymx = format_xml_number(model.ymx),
        title_show = u8::from(model.title_show),
        tl = model.title_margins.left,
        tr = model.title_margins.right,
        tt = model.title_margins.top,
        tb = model.title_margins.bottom,
        legend_show = u8::from(model.legend_show),
        ll = model.legend_margins.left,
        lr = model.legend_margins.right,
        lt = model.legend_margins.top,
        lb = model.legend_margins.bottom,
        dl = model.drawing_margins.left,
        dr = model.drawing_margins.right,
        dt = model.drawing_margins.top,
        db = model.drawing_margins.bottom,
        show_mode = model.show_mode,
        vyn = format_xml_number(vyn),
        vyx = format_xml_number(vyx),
    )
}

fn default_namespace_uri(element: &XmlElement) -> Option<&str> {
    element
        .attributes()
        .iter()
        .find_map(|attr| match attr.kind() {
            AttributeKind::Namespace(None) => Some(attr.value()),
            _ => None,
        })
}

fn child_elements(element: &XmlElement) -> impl Iterator<Item = &XmlElement> {
    element.children().iter().filter_map(|node| match node {
        XmlNode::Element(el) => Some(el),
        _ => None,
    })
}

fn attr_local<'a>(element: &'a XmlElement, local: &str) -> Option<&'a str> {
    element
        .attributes()
        .iter()
        .find_map(|attr| match attr.kind() {
            AttributeKind::Ordinary(qname)
                if qname.local() == local && qname.prefix().is_none() =>
            {
                Some(attr.value())
            }
            _ => None,
        })
}

fn parse_margins(
    element: &XmlElement,
    label: &str,
) -> Result<GeoMargins, GeographicalSchemaCodecError> {
    Ok(GeoMargins {
        left: parse_opt_i64(attr_local(element, "left"), 0, &format!("{label}/@left"))?,
        right: parse_opt_i64(attr_local(element, "right"), 0, &format!("{label}/@right"))?,
        top: parse_opt_i64(attr_local(element, "top"), 0, &format!("{label}/@top"))?,
        bottom: parse_opt_i64(
            attr_local(element, "bottom"),
            0,
            &format!("{label}/@bottom"),
        )?,
    })
}

fn parse_localized_items(
    txt: &XmlElement,
) -> Result<Vec<(String, String)>, GeographicalSchemaCodecError> {
    let mut items = Vec::new();
    for item in child_elements(txt) {
        if item.name().local() != "item" {
            return Err(GeographicalSchemaCodecError::new(format!(
                "unsupported child `<{}>` inside `<txt>`",
                item.name().local()
            )));
        }
        let mut lang = None;
        let mut content = String::new();
        for field in child_elements(item) {
            match field.name().local() {
                "lang" => lang = Some(element_text(field, "lang")?),
                "content" => content = element_text(field, "content")?,
                other => {
                    return Err(GeographicalSchemaCodecError::new(format!(
                        "unsupported child `<{other}>` inside `<txt>/<item>`"
                    )));
                }
            }
        }
        let lang = lang.ok_or_else(|| {
            GeographicalSchemaCodecError::new("missing `<lang>` inside `<txt>/<item>`")
        })?;
        items.push((lang, content));
    }
    Ok(items)
}

fn element_text(element: &XmlElement, label: &str) -> Result<String, GeographicalSchemaCodecError> {
    let mut out = String::new();
    for node in element.children() {
        match node {
            XmlNode::Text(t) => out.push_str(t.value()),
            XmlNode::CData(c) => out.push_str(c.value()),
            XmlNode::Element(child) => {
                return Err(GeographicalSchemaCodecError::new(format!(
                    "unsupported nested element `<{}>` inside `<{label}>`",
                    child.name().local()
                )));
            }
            _ => {}
        }
    }
    Ok(out)
}

fn strip_redundant_default_lang(items: Vec<(String, String)>) -> Vec<(String, String)> {
    let Some(first_specific_content) = items
        .iter()
        .find(|(lang, _)| lang != "#")
        .map(|(_, content)| content.clone())
    else {
        return items;
    };
    items
        .into_iter()
        .filter(|(lang, content)| !(lang == "#" && content == &first_specific_content))
        .collect()
}

fn with_default_lang_fallback(items: &[(String, String)]) -> Vec<(String, String)> {
    if items.is_empty() || items.iter().any(|(lang, _)| lang == "#") {
        return items.to_vec();
    }
    let mut out = items.to_vec();
    out.push(("#".to_string(), items[0].1.clone()));
    out
}

fn parse_opt_i64(
    value: Option<&str>,
    default: i64,
    label: &str,
) -> Result<i64, GeographicalSchemaCodecError> {
    match value {
        None => Ok(default),
        Some(raw) => raw.trim().parse::<i64>().map_err(|_| {
            GeographicalSchemaCodecError::new(format!("invalid integer for {label}: `{raw}`"))
        }),
    }
}

fn parse_opt_f64(
    value: Option<&str>,
    default: f64,
    label: &str,
) -> Result<f64, GeographicalSchemaCodecError> {
    match value {
        None => Ok(default),
        Some(raw) => raw.trim().parse::<f64>().map_err(|_| {
            GeographicalSchemaCodecError::new(format!("invalid number for {label}: `{raw}`"))
        }),
    }
}

fn parse_opt_bool(
    value: Option<&str>,
    default: bool,
    label: &str,
) -> Result<bool, GeographicalSchemaCodecError> {
    match value {
        None => Ok(default),
        Some("true") => Ok(true),
        Some("false") => Ok(false),
        Some(other) => Err(GeographicalSchemaCodecError::new(format!(
            "invalid boolean for {label}: `{other}`"
        ))),
    }
}

fn parse_native_i64(raw: &str, label: &str) -> Result<i64, GeographicalSchemaCodecError> {
    raw.trim().parse::<i64>().map_err(|_| {
        GeographicalSchemaCodecError::new(format!("invalid native integer {label}: `{raw}`"))
    })
}

fn parse_native_f64(raw: &str, label: &str) -> Result<f64, GeographicalSchemaCodecError> {
    raw.trim().parse::<f64>().map_err(|_| {
        GeographicalSchemaCodecError::new(format!("invalid native number {label}: `{raw}`"))
    })
}

fn parse_native_bool(raw: &str, label: &str) -> Result<bool, GeographicalSchemaCodecError> {
    match raw.trim() {
        "0" => Ok(false),
        "1" => Ok(true),
        other => Err(GeographicalSchemaCodecError::new(format!(
            "invalid native flag {label}: `{other}`"
        ))),
    }
}

fn parse_native_localized_string(
    raw: &str,
) -> Result<Vec<(String, String)>, GeographicalSchemaCodecError> {
    let fields = split_braced_fields(raw)?;
    if fields.len() < 2 || fields[0].trim() != "1" {
        return Err(GeographicalSchemaCodecError::new(
            "invalid localized string tuple in GeographicalSchema",
        ));
    }
    let count = fields[1]
        .trim()
        .parse::<usize>()
        .map_err(|_| GeographicalSchemaCodecError::new("invalid localized string item count"))?;
    if fields.len() != 2 + count {
        return Err(GeographicalSchemaCodecError::new(
            "mismatched localized string item count",
        ));
    }
    let mut out = Vec::with_capacity(count);
    for entry in &fields[2..] {
        let pair = split_braced_fields(entry)?;
        if pair.len() != 2 {
            return Err(GeographicalSchemaCodecError::new(
                "invalid localized string entry tuple",
            ));
        }
        out.push((parse_quoted_str(pair[0])?, parse_quoted_str(pair[1])?));
    }
    Ok(out)
}

fn parse_quoted_str(raw: &str) -> Result<String, GeographicalSchemaCodecError> {
    let s = raw.trim();
    let inner = s
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .ok_or_else(|| {
            GeographicalSchemaCodecError::new(format!("expected quoted string, got `{s}`"))
        })?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '"' && chars.peek() == Some(&'"') {
            chars.next();
            out.push('"');
        } else {
            out.push(ch);
        }
    }
    Ok(out)
}

fn escape_brace_str(value: &str) -> String {
    value.replace('"', "\"\"")
}

fn escape_xml(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn format_xml_number(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    if value.fract() == 0.0 && value.abs() < 1e15 {
        return format!("{}", value as i64);
    }
    format!("{value}")
}

fn split_braced_fields(input: &str) -> Result<Vec<&str>, GeographicalSchemaCodecError> {
    let s = input.trim();
    if !s.starts_with('{') || !s.ends_with('}') {
        return Err(GeographicalSchemaCodecError::new(
            "expected braced tuple `{...}` in GeographicalSchema",
        ));
    }
    let inner = &s[1..s.len() - 1];
    if inner.trim().is_empty() {
        return Ok(Vec::new());
    }
    let bytes = inner.as_bytes();
    let mut fields = Vec::new();
    let mut start = 0usize;
    let mut depth = 0usize;
    let mut in_string = false;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                if in_string && i + 1 < bytes.len() && bytes[i + 1] == b'"' {
                    i += 2;
                    continue;
                }
                in_string = !in_string;
            }
            b'{' if !in_string => depth += 1,
            b'}' if !in_string => {
                if depth == 0 {
                    return Err(GeographicalSchemaCodecError::new(
                        "unmatched closing brace in GeographicalSchema",
                    ));
                }
                depth -= 1;
            }
            b',' if !in_string && depth == 0 => {
                fields.push(inner[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if in_string || depth != 0 {
        return Err(GeographicalSchemaCodecError::new(
            "unterminated string or brace tuple in GeographicalSchema",
        ));
    }
    fields.push(inner[start..].trim());
    Ok(fields)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GEO_MINIMAL: &str = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<GeographicalScheme xmlns=\"http://v8.1c.ru/8.3/xcf/extrnprops\" xmlns:d1p1=\"http://v8.1c.ru/8.2/data/geo\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:type=\"d1p1:GeographicalSchema\" curId=\"1\" proj=\"CylindricalMillerProjection\" showMode=\"AllData\" scale=\"1\" xmn=\"0\" xmx=\"0\" ymn=\"0\" ymx=\"0\" dxn=\"0\" dxx=\"0\" dyn=\"0\" dyx=\"0\" vxn=\"0\" vxx=\"0\" vyn=\"0\" vyx=\"0\" useOutput=\"Auto\">\r\n\
\t<d1p1:legend left=\"0\" right=\"0\" top=\"0\" bottom=\"0\"/>\r\n\
\t<d1p1:title left=\"0\" right=\"0\" top=\"0\" bottom=\"0\"/>\r\n\
\t<d1p1:drawing left=\"0\" right=\"0\" top=\"0\" bottom=\"0\"/>\r\n\
</GeographicalScheme>";

    const GEO_VARIED: &str = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<GeographicalScheme xmlns=\"http://v8.1c.ru/8.3/xcf/extrnprops\" xmlns:d1p1=\"http://v8.1c.ru/8.2/data/geo\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:type=\"d1p1:GeographicalSchema\" curId=\"1\" proj=\"PseudoCylindricalRobinsonProjection\" showMode=\"AllData\" scale=\"1\" xmn=\"0\" xmx=\"0\" ymn=\"0\" ymx=\"0\" dxn=\"0\" dxx=\"0\" dyn=\"0\" dyx=\"0\" vxn=\"0\" vxx=\"0\" vyn=\"0\" vyx=\"0\" useOutput=\"Auto\">\r\n\
\t<d1p1:legend show=\"true\" left=\"0\" right=\"0\" top=\"0\" bottom=\"0\"/>\r\n\
\t<d1p1:title show=\"true\" left=\"0\" right=\"0\" top=\"0\" bottom=\"0\">\r\n\
\t\t<d1p1:txt>\r\n\
\t\t\t<item xmlns=\"http://v8.1c.ru/8.1/data/core\">\r\n\
\t\t\t\t<lang>ru</lang>\r\n\
\t\t\t\t<content>Регионы</content>\r\n\
\t\t\t</item>\r\n\
\t\t\t<item xmlns=\"http://v8.1c.ru/8.1/data/core\">\r\n\
\t\t\t\t<lang>#</lang>\r\n\
\t\t\t\t<content>Регионы</content>\r\n\
\t\t\t</item>\r\n\
\t\t</d1p1:txt>\r\n\
\t</d1p1:title>\r\n\
\t<d1p1:drawing left=\"0\" right=\"0\" top=\"0\" bottom=\"0\"/>\r\n\
</GeographicalScheme>";

    #[test]
    fn roundtrips_minimal_and_varied_geographical_schema_exact() {
        for xml in [GEO_MINIMAL, GEO_VARIED] {
            let compiled = compile_geographical_schema_xml(xml.as_bytes()).unwrap();
            let plain = std::str::from_utf8(&compiled).unwrap();
            assert!(looks_like_geographical_schema_blob_text(plain));
            let decoded = decode_geographical_schema_blob_text(plain).unwrap();
            assert_eq!(decoded, xml);
        }
    }

    #[test]
    fn decodes_live_platform_scientific_bounds_and_margins() {
        let native = "\u{feff}\"1CInternalMapFormat\",2,\r\n{\r\n{2,36,0,0},\r\n{-1e1,-3e1,2e1,4e1,0,\r\n{}\r\n},\r\n{1,\r\n{1,1,\r\n{\"ru\",\"Тест1\"}\r\n},\r\n{7,2,0,\r\n{-20},1,100},\r\n{3,3,\r\n{-3}\r\n},1,\r\n{3,0,\r\n{0},0,1,0,48312c09-257f-4b29-b280-284dd89efc1e},\r\n{3,3,\r\n{-22}\r\n},0,\r\n{3,3,\r\n{-10}\r\n},21,22,23,24},\r\n{1,\r\n{7,2,0,\r\n{-20},1,100},\r\n{3,3,\r\n{-3}\r\n},\r\n{3,0,\r\n{0},0,1,0,48312c09-257f-4b29-b280-284dd89efc1e},\r\n{3,3,\r\n{-22}\r\n},0,\r\n{3,3,\r\n{-10}\r\n},0,\r\n{},11,12,13,14,0},\r\n{\r\n{3,0,\r\n{0},0,1,0,48312c09-257f-4b29-b280-284dd89efc1e},\r\n{3,3,\r\n{-22}\r\n},0,\r\n{3,3,\r\n{-10}\r\n},31,32,33,34},\r\n{0,\r\n{}\r\n},2,1,0,0,-25,35}";
        let decoded = decode_geographical_schema_blob_text(native).unwrap();
        assert!(decoded.contains("curId=\"2\" proj=\"ConicLambertEqualAreaProjection\""));
        assert!(decoded.contains("xmn=\"-10\" xmx=\"20\" ymn=\"-30\" ymx=\"40\""));
        assert!(decoded.contains(
            "<d1p1:legend show=\"true\" left=\"11\" right=\"12\" top=\"13\" bottom=\"14\"/>"
        ));
        assert!(decoded.contains(
            "<d1p1:title show=\"true\" left=\"21\" right=\"22\" top=\"23\" bottom=\"24\">"
        ));
        assert!(decoded.contains("<lang>#</lang>\r\n\t\t\t\t<content>Тест1</content>"));
        assert!(
            decoded.contains("<d1p1:drawing left=\"31\" right=\"32\" top=\"33\" bottom=\"34\"/>")
        );
    }

    #[test]
    fn refuses_non_empty_layers_instead_of_dropping() {
        let with_layers = GEO_MINIMAL.replace(
            "</GeographicalScheme>",
            "\t<d1p1:layers/>\r\n</GeographicalScheme>",
        );
        assert!(compile_geographical_schema_xml(with_layers.as_bytes()).is_err());
    }
}
