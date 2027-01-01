"""Check literal Rust slot tables and templates against the isolated sweep.

Run with python3 tools/test_form_slots.py. This is a static test: the two
sides are inventoried independently and every property/code without a
reachable table is printed. An opaque template or missing table anchor is
an error. Procedural codecs also have Rust tests in the form crates.
"""

import json
from pathlib import Path
import re
import unittest

CRATES = Path(__file__).resolve().parents[1] / "crates"
DATA = CRATES / "ibcmd-schema/data/form-oracle-slots-8.3.27.2214.json"


def source(crate, module="lib"):
    return (CRATES / f"ibcmd-form-{crate}/src/{module}.rs").read_text(encoding="utf-8")


def section(text, start, end="\n}"):
    first = text.index(start)
    return text[first:text.index(end, first + len(start))]


def normalized(name):
    return name.lower().replace("_", "")


def literals(text):
    return re.findall(r'\("(\w+)",\s*"(-?\d+)"\)', text)


def split_members(value):
    """Top-level members only, respecting both quoted strings and arrays."""
    depth = start = 0
    for token in re.finditer(r'"(?:[^"\\]|\\.)*"|[][(){},]', value):
        if token[0] in "[({":
            depth += 1
        elif token[0] in "])}":
            depth -= 1
        elif not depth and token[0] == ",":
            yield value[start:token.start()].strip()
            start = token.end()
    if depth:
        raise ValueError(f"unbalanced template {value}")
    if value[start:].strip():
        yield value[start:].strip()


def uncomment(text):
    return re.sub(r"//[^\n]*", "", text)


def reverse_codes(block):
    return [(xml, wire) for wire, xml in re.findall(
        r'(?:Some\()?"?(-?\d+)"?\)? => Some\("?(true|false|[A-Za-z]\w*)"?\)', block
    )]


def slot_number(block, name):
    return int(re.search(r"const " + name + r": usize = (\d+);", block)[1])


def root_codes(expression, native):
    for name in re.findall(r',\s*([A-Z][A-Z_]+),', expression):
        declaration = section(native, "const " + name + ":", "];")
        return literals(declaration)
    return literals(expression)


def code_tables(block, native):
    # Inline slices, named slices, local temporaries and format! arguments.
    tables = {}
    pattern = (r'\b(\w+)\s*=\s*root_code\(\s*(?:\w+\.)?(\w+),\s*'
               r'(?:&\[.*?\]|[A-Z][A-Z_]+),\s*"-?\d+"\s*,?\s*\)')
    for entry in re.finditer(pattern, block, re.S):
        tables[entry[1]] = (entry[2], root_codes(entry[0], native))
    return tables


def template(block, fn):
    matches = list(re.finditer(r'format!\(\s*"((?:[^"\\]|\\.)*)"', block, re.S))
    raw = max(matches, key=lambda match: len(match[1]))[1]
    fmt = re.sub(r"\\\s*\n\s*", "", raw).replace(r'\"', '"')
    if fn == "period_payload":
        # The period uses positional fields in argument order.
        args = iter(re.findall(r'\bpayload\.(\w+)', block))
        fmt = re.sub(r"\{\}", lambda _: "@" + next(args), fmt)
    fmt = re.sub(r"\{([a-zA-Z_]\w*)\}", r"@\1", fmt)
    fmt = fmt.replace("{{", "{").replace("}}", "}")
    if fn not in ("table_head", "table_tail"):
        if not (fmt.startswith("{") and fmt.endswith("}")):
            raise ValueError("unrecognized record in " + fn)
        fmt = fmt[1:-1]
    values = list(split_members(fmt))
    # In these templates services expand to (present, record).
    if fn == "decoration_item":
        values.insert(values.index("@menu"), "1")
    if fn in ("decoration_item", "group_item"):
        values.insert(values.index("@tooltip"), "1")
    return values


class Inventory:
    def __init__(self, controls):
        self.hosts = list(controls)
        self.spelling = {(k, normalized(p)): p for k in controls for p in controls[k]}
        self.rows = []
        self.unmatched = set()
        self.fields = [k for k in controls if k.endswith("Field")]
        self.additions = [k for k in controls if k.endswith("Addition")]

    def bind(self, side, kinds, name, path, source_name, codes=()):
        for kind in kinds:
            prop = self.spelling.get((kind, normalized(name)))
            if prop:
                self.rows.append((side, kind, prop, path, source_name, list(codes)))
            elif codes or len(kinds) == 1:
                self.unmatched.add(f"{side} {kind}.{name} ({source_name})")

    def schema(self, schema, body):
        def read(kinds, name, path, table, codes=()):
            self.bind("read", kinds, name, path, table, codes)

        field_base = slot_number(section(schema, "impl FormFieldSchema {"), "OPTIONS_BASE_SLOT")
        for table, kinds, prefix in [
            ("FormInputFieldExtendedOptionSlot", ["InputField"], (field_base,)),
            ("FormFieldTopLevelSlot", self.fields, ()),
            ("FormLabelFieldOptionSlot", ["LabelField"], (field_base,)),
            ("FormTableSlot", ["Table"], ()),
        ]:
            block = section(schema, "impl " + table + " {")
            for name, slot in re.findall(r"Self::(\w+) => (\d+)", uncomment(block)):
                read(kinds, name, prefix + (int(slot),), table)

        # The counted walk has its own anchor independent of the key table.
        bag_base = slot_number(section(schema, "fn form_table_counted_property_bag_bounds("), "PAIR_COUNT_SLOT")
        table = section(schema, "impl FormTableSchema {")
        size = int(re.search(r"BASE_FIELD_COUNT: usize = (\d+)", table)[1])
        for name, mode, slot in re.findall(r"const (\w+?)_(SLOT|REVERSE_OFFSET): usize = (\d+);", table):
            index = int(slot) if mode == "SLOT" else size - int(slot)
            read(["Table"], name, (index,), "FormTableSchema")
        self.bag = int(re.search(r"COUNTED_PROPERTY_BAG_PAIR_COUNT_SLOT: usize = (\d+)", table)[1])
        for keys in ["FormTableRootPropertyBagKey", "FormTablePropertyBagKey"]:
            block = section(schema, "impl " + keys + " {")
            for name, key in re.findall(r'Self::(\w+) => "?(\d+)"?,', block):
                read(["Table"], name, (self.bag, f".{key}"), keys)
                read(["Table"], name, (bag_base, f".{key}"), "counted bounds")

        period = section(schema, "impl FormPeriodFieldSchema {")
        constants = dict(re.findall(r"const (\w+): usize = (\d+);", period))
        for name, slot in constants.items():
            read(["PeriodField"], name, (field_base, int(slot)), "FormPeriodFieldSchema")
        geometry = section(body, "const FORM_DOCUMENT_FIELD_GEOMETRY:", "\n];")
        for host in re.finditer(
            r'(?:"(\w+Field)"|ibcmd_form_schema::Form(\w+Field)Schema::XML_TAG),\s+'
            r'FormDocumentFieldGeometry \{(.*?)\n        \}', geometry, re.S
        ):
            for name, slot in re.findall(
                r'^            (\w+): Some\(\(?(?:ibcmd_form_schema::FormPeriodFieldSchema::)?(\w+)',
                host[3], re.M
            ):
                read([host[1] or host[2]], name, (field_base, int(constants.get(slot, slot))), "geometry")

        block = uncomment(section(schema, "title_slot: 9 + top_level_offset", "extended_edit_multiple_values_option_slot:"))
        for name, gate, slot in re.findall(
            r"(\w+)_slot: (?:matches!\((.*?)\)\s*\.then_some\(|Some\()?(\d+) \+ top_level_offset",
            block, re.S
        ):
            kinds = re.findall(r'"(\w+Field)"', gate) if gate else self.fields
            read(kinds, name, (int(slot),), "FormFieldSchema")
        for entry in re.finditer(
            r"pub const fn (\w+)_slot\(self\) -> usize \{\s*(\d+) \+ self.top_level_offset", schema
        ):
            prefix = schema[:entry.start()]
            button = prefix.rfind("impl FormButtonColorSchema") > prefix.rfind("impl FormFieldSchema")
            read(["Button"] if button else self.fields, entry[1], (int(entry[2]),), "offset slot")
        for entry in re.finditer(
            r'"(\w+Field)" => \(\s*"\d+",\s*\d+,\s*"\d+",\s*'
            r'((?:(?:Some\(\d+\)|None),\s*){2}(?:Some\(\d+\)|None)),?\s*\)', schema
        ):
            slots = re.findall(r"Some\((\d+)\)|None", entry[2])
            for name, slot in zip(["TextColor", "BackColor", "BorderColor"], slots):
                if slot:
                    read([entry[1]], name, (field_base, int(slot)), "field colours")

        spreadsheet = section(schema, "fn from_raw_layout(fields: &[&str], options: &[&str], top_level_offset: usize)")
        for name, slot in re.findall(r"(\w+): (?:match )?(?:option|explicit_true|explicit_false|dimension|scroll_bar)\((\d+)", spreadsheet):
            codes = []
            if f"{name}: match" in spreadsheet:
                block = section(spreadsheet, f"\n            {name}: match", "\n            }")
                codes = reverse_codes(block)
            read(["SpreadSheetDocumentField"], name, (field_base, int(slot)), "spreadsheet", codes)

        for kind, prop, method, prefix in [
            ("ViewStatusAddition", "HorizontalLocation", "parse_form_view_status_addition_horizontal_location", (13,)),
            ("ViewStatusAddition", "HorizontalStretch", "parse_form_view_status_addition_horizontal_stretch", (13,)),
        ]:
            block = uncomment(section(body, "fn " + method + "("))
            slot = int(re.search(r"options.get\((\d+)\)", block)[1])
            read([kind], prop, prefix + (slot,), method, reverse_codes(block))

        picture = section(body, "fn form_picture_size_mode(")
        slot = int(re.search(r'picture_size_option_slot: \(item_tag == "PictureField"\).then_some\((\d+)\)', schema)[1])
        read(["PictureField"], "PictureSize", (field_base, slot), "picture_size_option_slot", reverse_codes(picture))
        edit = section(body, "edit_mode: if FormFieldSchema::supports_edit_mode_slot", "fixing_in_table:")
        index = int(re.search(r"\.get\((\d+) \+ input_field_top_level_offset", edit)[1])
        read(self.fields, "EditMode", (index,), "edit_mode", reverse_codes(section(body, "fn parse_form_input_field_edit_mode(")))
        hyperlink = section(schema, "fn multiple_values_hyperlink(")
        index = int(re.search(r"members.get\((\d+)\)", hyperlink)[1])
        option_table = section(schema, "impl FormInputFieldExtendedOptionSlot {")
        bag_slot = int(re.search(r"Self::MultipleValuesOptions => (\d+)", option_table)[1])
        read(["InputField"], "MultipleValuesHyperlink", (field_base, bag_slot, index),
             "multiple_values_hyperlink", reverse_codes(hyperlink.split("\n    }", 1)[0]))
        for name, slot in [("refresh_request", "REFRESH_REQUEST"), ("height_control_variant", "HEIGHT_CONTROL_VARIANT")]:
            block = section(table, "fn " + name + "(", "\n    }")
            match = re.search(slot + r"_REVERSE_OFFSET: usize = (\d+)", table)
            if match:
                read(["Table"], name, (size - int(match[1]),), name, reverse_codes(block))

        for name, mode, value in re.findall(
            r"const FORM_TABLE_(\w+?)_(SLOT|FROM_END): usize = (\d+);", body
        ):
            coord = int(value) if mode == "SLOT" else size - int(value)
            read(["Table"], name, (coord,), "FORM_TABLE_" + name)
        for name, method, decoder in [
            ("Representation", "representation_from_fields", "representation"),
            ("CommandBarLocation", "command_bar_location", "command_bar_location_field"),
        ]:
            block = section(body, "fn parse_form_table_" + method + "(")
            index = int(re.search(r'"55" => fields\s*\.get\((\d+)\)', block)[1])
            read(["Table"], name, (index,), method,
                 reverse_codes(section(body, "fn parse_form_table_" + decoder + "(")))

        # Named option slots live in different containers, even when the
        # payload functions have identical placeholders.
        for kind, table, base in [
            ("CheckBoxField", "CheckBoxField", field_base), ("Page", "Page", None),
            ("UsualGroup", "UsualGroup", None), ("LabelDecoration", "LabelDecoration", None),
            ("ColumnGroup", "ColumnGroup", None), ("Popup", "PopupColor", None),
            ("Popup", "PopupShapeRepresentation", None),
        ]:
            block = section(schema, "impl Form" + table + "Schema {")
            if base is None:
                if kind == "Popup":
                    base = slot_number(section(schema, "impl FormPopupSchema {"), "OPTIONS_SLOT")
                else:
                    base = slot_number(block, "OPTIONS_SLOT")
            for name, index in re.findall(r"const (\w+)_OPTION_SLOT: usize = (\d+);", block):
                read([kind], name, (base, int(index)), table)
            if kind == "CheckBoxField":
                for name in ["SHOW_IN_FOOTER", "GROUP_HORIZONTAL_ALIGN", "GROUP_VERTICAL_ALIGN"]:
                    read([kind], name, (slot_number(block, name + "_SLOT"),), table)
        block = section(schema, "impl FormSearchStringAdditionSchema {")
        for kind, fields in re.findall(r'\("(\w+Addition)", \d+\) => Some\(Self \{(.*?)\}\)', block, re.S):
            for name, index in re.findall(r"(\w+)_slot: Some\((\d+)\)", fields):
                prop = name.removesuffix("_option")
                prefix = (slot_number(block, "OPTIONS_SLOT"),) if name != prop else ()
                read([kind], prop, prefix + (int(index),), "FormSearchStringAdditionSchema")
        block = section(schema, "impl FormFieldHeaderPictureSchema {")
        for name in ["Header", "Footer"]:
            read(self.fields, name + "Picture", (slot_number(block, "FIELD_" + name.upper() + "_BASE_SLOT"),),
                 "FormFieldHeaderPictureSchema")
        base = slot_number(block, "COLUMN_GROUP_CONTAINER_SLOT")
        read(["ColumnGroup"], "HeaderPicture", (base, slot_number(block, "COLUMN_GROUP_PICTURE_SLOT")), "column picture")
        read(["Button"], "Type", (slot_number(schema, "FORM_LONG_BUTTON_TYPE_SLOT"),), "extended button",
             reverse_codes(section(body, "fn parse_form_extended_button_type(")))
        location = section(body, "fn parse_form_button_location_in_command_bar_at_revision(")
        slot = int(re.search(r"let canonical = fields.get\((\d+) \+ top_level_offset", location)[1])
        read(["Button"], "LocationInCommandBar", (slot,), "extended button",
             reverse_codes(section(body, "fn parse_form_button_location_in_command_bar(")))
        for prop, block in [
            ("HeaderHorizontalAlign", section(body, "fn parse_form_field_header_horizontal_align(")),
            ("FooterHorizontalAlign", section(schema, "fn footer_horizontal_align(", "\n    }")),
            ("SkipOnInput", section(section(schema, "impl FormFieldSchema {"), "fn skip_on_input(", "\n    }")),
        ]:
            index = int(re.search(r"fields.get\((\d+) \+ (?:self\.)?top_level_offset", block)[1])
            read(self.fields, prop, (index,), prop, reverse_codes(block))
        for method in re.findall(r"fn (parse_form_input_field_\w+)\(", body):
            block = uncomment(section(body, "fn " + method + "("))
            slots = re.findall(r"InputFieldSlot::(\w+)", block)
            mapping = reverse_codes(block)
            if len(slots) == 1 and mapping:
                for side, host, name, path, table, _ in list(self.rows):
                    if table == "FormInputFieldExtendedOptionSlot" and name == slots[0]:
                        read([host], name, path, method, mapping)

    def secondary_tables(self, schema, body):
        def read(hosts, prop, path, origin, codes=()):
            self.bind("read", hosts, prop, path, origin, codes)

        groups = re.findall(r'"(\w+)"', section(body, "const FORM_GROUP_LAYOUT_TAGS:", "\n];"))
        for name, index in re.findall(r"const FORM_GROUP_(\w+)_SLOT: usize = (\d+);", body):
            read(groups, name, (int(index),), "FORM_GROUP_" + name)
        command = section(schema, "impl FormCommandBarSchema {")
        size = int(re.search(r'expected_field_count = .*?checked_add\((\d+)\)', command)[1])
        for name, mode, value in re.findall(r"const (\w+?)_(SLOT|REVERSE_OFFSET): usize = (\d+);", command):
            coord = int(value) if mode == "SLOT" else size - int(value)
            read(["CommandBar"], name, (coord,), "FormCommandBarSchema")
        for name, value in re.findall(r"const FORM_PAGES_(\w+)_FROM_END: usize = (\d+);", body):
            read(["Page", "Pages", "ColumnGroup", "ButtonGroup"], name,
                 (size - int(value),), "group suffix")
        for name, key in re.findall(r'const FORM_TABLE_(\w+)_BAG_KEY: &str = "(\d+)"', body):
            read(["Table"], name, (self.bag, "." + key), "typed table key")
        picture = section(schema, "impl FormPictureDecorationSchema {")
        read(["PictureDecoration"], "BorderColor", (slot_number(picture, "OPTIONS_SLOT"),
             slot_number(picture, "BORDER_COLOR_SLOT")), "FormPictureDecorationSchema")
        read(["LabelDecoration", "PictureDecoration"], "Font",
             (slot_number(body, "FORM_LABEL_DECORATION_FONT_SLOT"),), "decoration font")
        common = uncomment(section(schema, "impl FormButtonCommonSchema {"))
        for method in re.finditer(r'pub (?:const )?fn (\w+).*?\n    }', common, re.S):
            slot = re.search(r'(\d+) \+ self\.top_level_offset|non_zero_dimension\(fields, (\d+)\)', method[0])
            if slot:
                read(["Button"], method[1].removesuffix("_slot"), (int(slot[1] or slot[2]),),
                     "FormButtonCommonSchema", reverse_codes(method[0]))
        shape = section(schema, "impl FormButtonShapeSchema {")
        for name, delta in re.findall(r"const (\w+)_REVERSE_OFFSET: usize = (\d+);", shape):
            decoder = section(shape, "fn " + name.lower() + "(", "\n    }")
            read(["Button"], name, (52 - int(delta),), "FormButtonShapeSchema", reverse_codes(decoder))
        shape = section(schema, "impl FormButtonShapeRepresentationSchema {")
        coord = int(re.search(r'slot: (\d+) \+ top_level_offset', shape)[1])
        read(["Button"], "ShapeRepresentation", (coord,), "FormButtonShapeRepresentationSchema",
             reverse_codes(shape))

        special = uncomment(section(schema, "impl FormSpecialFieldSchema {"))
        base = slot_number(special, "OPTIONS_SLOT")
        for method in re.finditer(r'pub fn (\w+)\(self, options: .*?\n    }', special, re.S):
            for host, index in re.findall(
                r"FormSpecialFieldKind::(\w+)(?: if !self\.gantt_short_option_revision)? => (\d+),", method[0]
            ):
                read([host + "Field"], method[1], (base, int(index)), "FormSpecialFieldSchema")
            index = re.search(r"(?:options\.get\(|dimension\(options, )(\d+)", method[0])
            if not index:
                continue
            hosts = set(re.findall(r"FormSpecialFieldKind::(\w+)", method[0]))
            if len(hosts) != 1:
                continue  # Dispatch arms with separate layouts are not one table.
            host = hosts.pop() + "Field"
            read([host], method[1].removeprefix("gantt_"), (base, int(index[1])),
                 "FormSpecialFieldSchema", reverse_codes(method[0]))
        index = int(re.search(r'FormSpecialFieldKind::ProgressBar\).then_some\((\d+)\)', special)[1])
        read(["ProgressBarField"], "BorderColor", (base, index), "progress bar border")

    def typed_codes(self, schema):
        # Join independently declared enum spellings to their slot tables.
        # Ignore other contexts of a reused name (e.g. table vs field fixing).
        for kinds, stem, prop in [
            (self.hosts, "TooltipRepresentation", "ToolTipRepresentation"),
            (self.fields, "FieldGroupHorizontalAlign", "GroupHorizontalAlign"),
            (self.fields, "FieldVerticalAlign", "VerticalAlign"),
            (self.fields + ["ColumnGroup"], "FixingInTable", "FixingInTable"),
            (self.fields, "WarningOnEditRepresentation", "WarningOnEditRepresentation"),
            (["Form"], "RootVerticalAlign", "VerticalAlign"),
            *((["Table"], "Table" + prop, prop) for prop in
              ["CurrentRowUse", "InitialListView", "SearchOnInput", "HorizontalScrollBar"]),
        ]:
            block = section(schema, "impl Form" + stem + " {")
            xml = dict(re.findall(r'Self::(\w+) => (?:Some\()?"([A-Za-z]\w*)"', block))
            forward = [(xml[key], code) for key, code in re.findall(
                r'Self::(\w+) => "(\d+)"', block) if key in xml]
            reverse = [(xml[key], code) for code, key in re.findall(
                r'"(\d+)" => Some\(Self::(\w+)\)', block) if key in xml]
            for side, host, name, path, table, _ in list(self.rows):
                if host in kinds and name == prop:
                    if side == "write" or table.startswith("Form"):
                        self.bind(side, [host], name, path, stem, forward if side == "write" else reverse)

        for side, kinds, prop, helper in [
            ("write", ["TrackBarField", "ProgressBarField"], "Orientation", "bar_orientation_code"),
            ("write", ["TrackBarField"], "MarkingAppearance", "track_bar_marking_appearance_code"),
            ("write", ["ProgressBarField"], "Representation", "progress_bar_representation_code"),
            ("write", ["CalendarField"], "SelectionMode", "calendar_selection_mode_code"),
            ("write", ["CalendarField"], "CalendarNavigation", "calendar_navigation_code"),
            ("write", ["PDFDocumentField"], "ViewStatusLocation", "pdf_view_status_location_code"),
            ("write", ["TextDocumentField", "FormattedDocumentField"], "Output", "output_write_code"),
            ("read", ["TextDocumentField", "FormattedDocumentField", "SpreadSheetDocumentField"],
             "Output", "output_code"),
            ("read", self.hosts, "HorizontalSpacing", "item_spacing_xml"),
            ("read", self.hosts, "VerticalSpacing", "item_spacing_xml"),
            ("read", self.hosts, "ChildItemsWidth", "children_width_xml"),
            ("read", self.hosts, "GroupHorizontalAlign", "group_horizontal_align_xml"),
            ("read", self.hosts, "GroupVerticalAlign", "group_vertical_align_xml"),
        ]:
            block = section(schema, "fn form_" + helper + "(")
            mapping = reverse_codes(block) if side == "read" else re.findall(
                r'Some\("(\w+)"\) => Some\("(-?\d+)"\)', block)
            locations = {(host, path) for direction, host, name, path, _, _ in self.rows
                         if direction == side and host in kinds and name == prop}
            if not locations:
                self.unmatched.add(f"{side} {helper} ({prop})")
            for host, path in locations:
                self.bind(side, [host], prop, path, helper, mapping)

    def roots(self, schema, native, writer, body):
        bag = slot_number(section(schema, "impl FormRootPropertyBagSchema {"), "COUNT_SLOT")
        # With one owner pair and no optional blocks the trailer starts at 26.
        trailer = 26
        for stem, key, prop, offset in [
            ("AutoUrl", "AUTO_URL_SLOT_WITHOUT_OPTIONAL_BLOCKS", "AutoURL", trailer),
            ("Customizable", "SLOT", "Customizable", 0),
            ("Enabled", "SLOT", "Enabled", 0),
            ("SettingsStorage", "SLOT", "SettingsStorage", 0),
            ("Grouping", "CHILD_ITEMS_WIDTH_SLOT", "ChildItemsWidth", 0),
            ("Grouping", "HORIZONTAL_SPACING_SLOT", "HorizontalSpacing", trailer),
            ("Grouping", "VERTICAL_SPACING_SLOT", "VerticalSpacing", trailer),
            ("Grouping", "COLLAPSE_ITEMS_BY_IMPORTANCE_SLOT", "CollapseItemsByImportanceVariant", trailer),
            ("ConversationsRepresentation", "TRAILER_SLOT", "ConversationsRepresentation", trailer),
            ("VerticalAlign", "TRAILER_SLOT", "VerticalAlign", trailer),
            ("VerticalAlign", "CHILDREN_ALIGN_TRAILER_SLOT", "ChildrenAlign", trailer),
        ]:
            block = section(schema, "impl FormRoot" + stem + "Schema {")
            codes = reverse_codes(block) if prop in {
                "ChildrenAlign", "ConversationsRepresentation", "CollapseItemsByImportanceVariant"
            } else []
            self.bind("read", ["Form"], prop, (offset + slot_number(block, key),), "FormRoot" + stem, codes)
        group = section(schema, "impl FormRootGroupSchema {")
        marker = int(re.search(r"fields.get\((\d+)\)", section(body, "fn extract_form_root_group("))[1])
        rows = re.findall(r'\(Some\("(\d+)"\), Some\("(\d+)"\), Some\("(\d+)"\)\) => Some\("(\w+)"\)', group)
        for i, index in enumerate([marker, trailer + slot_number(group, "GROUP_KIND_SLOT"),
                                   trailer + slot_number(group, "GROUP_VALUE_SLOT")]):
            self.bind("read", ["Form"], "Group", (index,), "FormRootGroupSchema",
                      [(row[3], row[i]) for row in rows])
        scroll = section(schema, "impl FormRootVerticalScroll {")
        xml = dict(re.findall(r'Self::(\w+) => "(\w+)"', scroll))
        for i, key in enumerate(["QUALIFIER_SLOT", "MODE_SLOT"]):
            path = (trailer + slot_number(section(schema, "impl FormRootVerticalScrollSchema {"), key),)
            for side, rows in [
                ("read", re.findall(r'\("(\d+)", "(\d+)"\) => Some\(Self::(\w+)\)', scroll)),
                ("write", [(a, b, k) for k, a, b in re.findall(r'Self::(\w+) => \("(\d+)", "(\d+)"\)', scroll)]),
            ]:
                self.bind(side, ["Form"], "VerticalScroll", path, "FormRootVerticalScroll",
                          [(xml[row[2]], row[i]) for row in rows])
        for prop in ["AutoTime", "UsePostingMode", "AutoShowState", "ReportResultViewMode",
                     "ViewModeApplicationOnSetReportResult"]:
            stem = re.sub(r"([a-z])([A-Z])", r"\1_\2", prop).lower()
            block = section(writer, "fn replace_form_" + stem + "(")
            key = re.search(r'replace_form_property_bag_enum\(\s*layout,\s*"(\d+)"', block)[1]
            mapping = re.findall(r'FormXml\w+::(\w+) => "(\d+)"', section(writer, "fn form_" + stem + "_code("))
            self.bind("write", ["Form"], prop, (bag, "." + key), "replace_form_" + stem, mapping)
            block = section(body, "fn extract_form_" + stem + "(")
            key = re.search(r'form_root_property_bag_(?:entry|value)\(fields, "(\d+)"', block)[1]
            self.bind("read", ["Form"], prop, (bag, "." + key), "extract_form_" + stem, reverse_codes(block))

        names = {
            "CATALOG_USE_FOR_FOLDERS": "UseForFoldersAndItems",
            "DOCUMENT_AUTO_TIME": "AutoTime",
            "DOCUMENT_POSTING_MODE": "UsePostingMode",
            "DOCUMENT_REPOST_ON_WRITE": "RepostOnWrite",
            "REPORT_FORM_TYPE": "ReportFormType",
            "REPORT_AUTO_SHOW_STATE": "AutoShowState",
            "REPORT_RESULT_VIEW_MODE": "ReportResultViewMode",
            "REPORT_RESULT_APPLICATION_MODE": "ViewModeApplicationOnSetReportResult",
        }
        for stem, prop in names.items():
            key = re.search(stem + r'_KEY: &.static str = "(\d+)"', schema)[1]
            values = re.search(stem + r'_VALUES:[^=]+?=\s*&?\[(.*?)\];', schema, re.S)
            for side in ("read", "write"):
                self.bind(side, ["Form"], prop, (bag, "." + key), stem,
                          literals(values[1]) if values else ())
        for key, prop in re.findall(r'bag.push\(\("(\d+)", flag\("(\w+)"', writer):
            self.bind("write", ["Table"], prop, (self.bag, "." + key), "bag.push")

        for fn, first in [("root_head", 0), ("root_tail", 29)]:
            block = uncomment(section(native, "fn format_" + fn + "("))
            codes = code_tables(block, native)
            members = section(block, "let members = [", "\n    ];").split("[", 1)[1]
            for slot, expression in enumerate(split_members(members), first):
                if expression in codes:
                    prop, mapping = codes[expression]
                else:
                    field = re.search(r"(?:head|tail)\.(\w+)", expression)
                    if not field:
                        continue
                    prop = field[1]
                    mapping = root_codes(expression, native)
                    if re.fullmatch(r"u8::from\((?:head|tail)\.\w+\)\.to_string\(\)", expression):
                        mapping = [("false", "0"), ("true", "1")]
                if prop == "collapse_items_by_importance":
                    prop = "CollapseItemsByImportanceVariant"
                self.bind("write", ["Form"], prop, (slot,), fn, mapping)

    def services(self, schema, native, writer, body):
        marker = slot_number(section(schema, "impl FormNestedAutoCommandBarSchema {"), "MARKER_SLOT")
        decoder = section(schema, "fn parse_nested_auto_command_bar_marker(")
        for prop, name in [("HorizontalAlign", "horizontal_align"), ("Autofill", "autofill")]:
            block = section(decoder, "let " + name + " = match marker[", "\n    };")
            index = int(re.search(r"marker\[(\d+)\]", block)[1])
            pairs = re.findall(r'"(\d+)" => (?:FormAutoCommandBarHorizontalAlign::)?(\w+)', block)
            self.bind("read", ["AutoCommandBar"], prop, (marker, index), "nested marker",
                      [(xml, wire) for wire, xml in pairs if xml != "Default"])
        for kind, prop, method in [
            ("AutoCommandBar", "HorizontalAlign", "auto_command_bar_horizontal_align"),
            ("ContextMenu", "Autofill", "context_menu_autofill"),
        ]:
            block = section(body, "fn parse_form_" + method + "(")
            index = int(re.search(r"fields.get\((\d+)\)", block)[1])
            self.bind("read", [kind], prop, (marker, index), method, reverse_codes(block))

        block = section(writer, "fn native_command_bar_payload(")
        marker = template(section(native, "fn format_group_item("), "group_item").index("@payload")
        payload = template(block.replace("{}", "@autofill"), "native_command_bar_payload")
        mapping = re.findall(r'FormXmlHorizontalAlign::(\w+)\)(?: \| None)? => "(\d+)"', block)
        self.bind("write", ["AutoCommandBar"], "HorizontalAlign",
                  (marker, payload.index("@align")), "native_command_bar_payload", mapping)
        self.bind("write", ["AutoCommandBar"], "Autofill",
                  (marker, payload.index("@autofill")), "native_command_bar_payload")

    def templates(self, native, writer):
        fields, additions = self.fields, self.additions
        groups = "UsualGroup CommandBar Pages Page ButtonGroup ColumnGroup Popup".split()

        def member(fn, name):
            block = section(native, "fn format_" + fn + "(")
            return template(block, fn).index("@" + name)

        field = (member("field_item", "payload"),)
        group = (member("group_item", "payload"),)
        decoration = (member("decoration_item", "payload"),)
        addition = (member("table_addition_with_identity", "payload"),)
        drop_list = field + (member("input_payload", "drop_list_settings"),)
        specs = [
            (["ContextMenu"], "field_context_menu_with_identity", ()),
            (["AutoCommandBar"], "empty_auto_command_bar", ()),
            (["ChartField", "DendrogramField"], "chart_payload_with_limits", field),
            (fields, "field_item", ()),
            (groups, "group_item", ()),
            (additions, "table_addition_with_identity", ()),
            (["PictureDecoration", "LabelDecoration"], "decoration_item", ()),
            (["Button"], "button_item", ()),
            (["Table"], "table_head", ()),
            (["Table"], "table_tail", ()),
            (["InputField"], "input_drop_list_settings", drop_list),
        ]
        for kind in fields:
            if kind in ("ChartField", "DendrogramField"):
                continue
            stem = re.sub(r"([a-z])([A-Z])", r"\1_\2", kind[:-5])
            stem = re.sub(r"([A-Z])([A-Z][a-z])", r"\1_\2", stem).lower()
            specs.append(([kind], stem.replace("spread_sheet", "spreadsheet") + "_payload", field))
        for host in groups + additions + ["PictureDecoration", "LabelDecoration"]:
            stem = re.sub(r"([a-z])([A-Z])", r"\1_\2", host).lower()
            base = addition if host in additions else group if host in groups else decoration
            specs.append(([host], stem + "_payload", base))

        for kinds, fn, base in specs:
            if fn in ("calendar_payload", "track_bar_payload"):
                start = '"{{6,{width},{height},{hstretch}' if fn == "calendar_payload" else '"{{2,{width},{height},{stretch},{vertical_stretch}'
                pos = writer.index(start)
                block = writer[writer.rindex("format!(", 0, pos):writer.index("\n            ))", pos)]
            else:
                block = section(native, "fn format_" + fn + "(")
            values = template(block, fn)
            clean = uncomment(block)
            tables = code_tables(clean, native)
            # Common scalar converters. Only bind direct calls, without
            # inferring codes from a negated or composite boolean expression.
            for key, converter, arg in re.findall(
                r'\b(\w+) = (u8::from|native_tristate|tristate|native_stretch)'
                r'\((?:\w+\.)?(\w+)\),', clean
            ):
                if converter == "u8::from":
                    mapping = [("false", "0"), ("true", "1")]
                else:
                    mapping = []
                    if converter == "tristate":
                        helper = section(clean, "let tristate =", "\n    };")
                        mapping = re.findall(r'Some\((true|false)\) => "(\d+)"', helper)
                    elif "fn " + converter + "(" in native:
                        helper = section(native, "fn " + converter + "(")
                        mapping = re.findall(r'Some\((true|false)\) => "(\d+)"', helper)
                tables.setdefault(key, (arg, mapping))
            for key, arg in re.findall(r"\b(\w+) = (?:payload|item|head|tail|group|button|decoration|addition)\.(\w+),", clean):
                tables.setdefault(key, (arg, []))
            if "let spacing = |value|" in clean:
                spacing = literals(section(clean, "let spacing = |value|", "\n    };"))
                for key in ["horizontal_spacing", "vertical_spacing"]:
                    tables[key] = (key, spacing)
            if fn == "calendar_payload":
                name = re.search(r'color = native_scalar_color\(item, "(\w+)"', clean)[1]
                tables["color"] = (name, [])
            if fn == "input_payload":
                tail = section(writer, "fn native_text_input_tail(")
                names = re.findall(r'code\("(\w+)"\)', tail)
                if len(names) != 8:
                    raise ValueError("unrecognized native_text_input_tail")
                bindings = re.findall(r"(tail\d+) = payload\.text_input_tail\[(\d+)\]", clean)
                if len(bindings) != len(names):
                    raise ValueError("unrecognized input_payload tail arguments")
                for key, i in bindings:
                    name = names[int(i)]
                    tables[key] = (name, [])  # Values are looked up dynamically.
            offset = 99 - len(values) if fn == "table_tail" else 0
            for index, value in enumerate(values, offset):
                if value == "{1,@autofill}":
                    self.bind("write", kinds, "Autofill", base + (index, 1), fn)
                if not re.fullmatch(r"@\w+", value) or value == "@tooltip":
                    continue
                key = value[1:]
                arg, codes = tables.get(key, (key, []))
                prop = placeholder(fn, key, arg, base)
                self.bind("write", kinds, prop, base + (index,), fn, codes)


def placeholder(fn, key, arg, base):
    """Resolve template-local abbreviations to XML tags, never to coordinates."""
    if fn == "calendar_payload" and key == "color":
        return arg
    if fn == "input_drop_list_settings":
        return {
            "allow_empty": "AllowInputEmptyMultipleValues",
            "allow_duplicates": "AllowMultipleValuesDuplicates",
            "check": "ShowCheckBoxesInDropList",
            "value_path": "MultipleValueDataPath",
            "picture_path": "MultipleValuePictureDataPath",
            "present_path": "MultipleValuePresentDataPath",
        }.get(key, "MultipleValues" + key)
    if fn == "field_item" and re.fullmatch(r"a[0-5]", key):
        return ["TitleTextColor", "TitleFont", "TitleBackColor", "FooterTextColor",
                "FooterBackColor", "FooterFont"][int(key[1])]
    if fn == "table_head" and re.fullmatch(r"a[0-5]", key):
        return ["BackColor", "TextColor", "BorderColor", "Font",
                "TitleTextColor", "TitleFont"][int(key[1])]
    specific = {
        "field_item": {"warning": "WarningOnEditRepresentation"},
        "check_box_payload": {"format": "EditFormat"},
        "group_item": {"back_color": "TitleTextColor", "font": "TitleFont",
                       "horizontal": "GroupHorizontalAlign", "vertical": "GroupVerticalAlign"},
        "picture_payload": {"picture": "ValuesPicture", "title": "NonselectedPictureText",
                            "back_color": "BorderColor"},
        "label_payload": {"hyperlink": "Hiperlink"},
        "input_payload": {"picture": "ChoiceButtonPicture", "links": "ChoiceParameterLinks",
                          "links_again": "ChoiceParameterLinks", "type_domain": "TypeDomainEnabled",
                          "multiple_values": "ExtendedEditMultipleValues"},
        "radio_button_payload": {"columns": "ColumnsCount"},
        "progress_bar_payload": {"min": "MinValue", "max": "MaxValue", "percent": "ShowPercent"},
        "track_bar_payload": {"min": "MinValue", "max": "MaxValue", "marking": "MarkingAppearance"},
        "calendar_payload": {"hstretch": "HorizontalStretch", "vstretch": "VerticalStretch",
                             "current": "ShowCurrentDate",
                             "selection": "SelectionMode", "months_panel": "ShowMonthsPanel",
                             "across": "WidthInMonths", "down": "HeightInMonths",
                             "start_drag": "EnableStartDrag", "drag": "EnableDrag"},
        "pages_payload": {"first": "PagesRepresentation", "second": "PagesRepresentation"},
        "page_payload": {"named": "Group"},
        "column_group_payload": {"picture": "HeaderPicture"},
        "usual_group_payload": {"hidden": "HiddenStateTitleBackColor"},
        "picture_decoration_payload": {"drag_enabled": "EnableDrag", "start_drag": "EnableStartDrag",
                                       "text": "NonselectedPictureText", "scale": "ImageScale"},
        "planner_payload": {"drag": "EnableDrag", "start_drag": "EnableStartDrag"},
        "chart_payload_with_limits": {"auto_width": "AutoMaxWidth", "auto_height": "AutoMaxHeight"},
        "button_item": {"coarse_type": "Type", "fine_type": "Type",
                        "coarse_location": "LocationInCommandBar", "fine_location": "LocationInCommandBar",
                        "back": "BackColor",
                        "text": "TextColor", "border": "BorderColor"},
        "table_tail": {"drag": "FileDragMode"},
        "decoration_item": {"content": "EnableContentChange"},
    }
    if key in specific.get(fn, {}):
        return specific[fn][key]
    if key in ("horizontal", "vertical") and key == arg:
        if fn == "spreadsheet_payload":
            return key + "_scroll_bar"
        if fn == "field_item":
            return key + "_align"
        return key + ("_stretch" if base else "_group_align")
    if fn in ("command_bar_payload", "view_status_addition_payload") and key == "location":
        return "HorizontalLocation"
    return {
        "tooltip_title": "ToolTip", "group_horizontal": "GroupHorizontalAlign",
        "group_vertical": "GroupVerticalAlign", "header_horizontal": "HeaderHorizontalAlign",
        "footer_horizontal": "FooterHorizontalAlign", "warning": "WarningOnEditRepresentation",
        "header_title": "WarningOnEdit", "footer_title": "FooterText", "fixing": "FixingInTable",
        "command": "CommandName", "content_change": "EnableContentChange",
        "height_variant": "HeightControlVariant", "refresh": "RefreshRequest",
        "auto_max_rows": "AutoMaxRowsCount", "max_rows": "MaxRowsCount",
        "auto_add": "AutoAddIncomplete", "auto_mark": "AutoMarkIncomplete",
        "horizontal_scroll": "HorizontalScrollBar", "vertical_scroll": "VerticalScrollBar",
        "row_picture": "RowsPicture", "alternation": "UseAlternationRowColor",
        "auto_insert": "AutoInsertNewRow", "initial_tree": "InitialTreeView",
        "initial_list": "InitialListView", "password": "PasswordMode",
        "folders": "ChoiceFoldersAndItems", "history": "ChoiceHistoryOnInput",
        "incomplete": "IncompleteChoiceMode", "choice_representation": "ChoiceButtonRepresentation",
        "selection_tail": "SelectionShowMode", "drawing_selection": "DrawingSelectionShowMode",
        "selection": "SelectionShowMode", "scaling": "ViewScalingMode",
        "arrangement": "Group", "arrangement_named": "Group", "arrangement_tail": "Group",
        "collapsible": "Behavior", "behavior_tail": "Behavior", "separation": "Representation",
        "stretch": "HorizontalStretch",
    }.get(arg, arg)


def paths(rule):
    key = ("." + str(rule["bag_key"]),) if "bag_key" in rule else ()
    return [tuple(path) + key for path in rule["slot_access"]]


class FormSlots(unittest.TestCase):
    def test_record_tables(self):
        controls = json.loads(DATA.read_text(encoding="utf-8"))["controls"]
        inventory = Inventory(controls)
        schema, writer, native = source("schema"), source("writer"), source("native")
        body = source("body", "form_body")
        inventory.schema(schema, body)
        inventory.secondary_tables(schema, body)
        inventory.roots(schema, native, writer, body)
        inventory.services(schema, native, writer, body)
        inventory.templates(native, writer)
        inventory.typed_codes(schema)
        errors = []
        locations, codes = set(), set()
        for side, host, name, path, table, mapping in inventory.rows:
            rule = controls[host][name]
            actual = f"{side} {host}.{name} {table} {path}"
            expected = paths(rule)
            # Whole appearance/picture tuples contain their measured leaves.
            leaves = [i for i, p in enumerate(expected) if p == path or (
                not rule.get("wire_mappings") and "bag_key" not in rule and p[:len(path)] == path
            )]
            if not leaves:
                errors.append(f"{actual} expected {expected}")
                continue
            for i in leaves:
                locations.add((side, host, name, i))
                for xml, value in mapping:
                    measured = rule.get("wire_mappings", {}).get(xml)
                    if not measured:
                        inventory.unmatched.add(f"{actual}={xml} (no isolated code)")
                    elif value != measured[i]:
                        errors.append(f"{actual} {xml}={value} expected {measured[i]}")
                    else:
                        codes.add((side, host, name, i, xml))

        # Losing a binding that used to be checked must not silently promote
        # a regression to the list of procedural or absent tables.
        required_locations = {
            ("CheckBoxField", "BorderColor"), ("CheckBoxField", "TextColor"),
            ("RadioButtonField", "BackColor"), ("RadioButtonField", "BorderColor"),
            ("InputField", "AutoCellHeight"), ("Table", "DefaultItem"),
            ("Table", "UseAlternationRowColor"), ("Table", "RestoreCurrentRow"),
            ("Table", "RowPictureDataPath"),
        }
        complete_writer_domains = {
            ("Button", "Type"), ("PictureField", "PictureSize"), ("Table", "RefreshRequest"),
            ("SpreadSheetDocumentField", "SelectionShowMode"),
            ("SpreadSheetDocumentField", "DrawingSelectionShowMode"),
            ("ViewStatusAddition", "HorizontalLocation"),
            *((host, "GroupHorizontalAlign") for host in inventory.additions),
        }
        for host, properties in controls.items():
            for name, rule in properties.items():
                for i, path in enumerate(paths(rule)):
                    for side in ("read", "write"):
                        missing = [xml for xml in rule.get("wire_mappings", {})
                                   if (side, host, name, i, xml) not in codes]
                        if (side, host, name, i) not in locations:
                            print("no literal location", side, host + "." + name, path)
                            if (host, name) in required_locations:
                                errors.append(f"missing {side} binding for {host}.{name} {path}")
                        if missing:
                            print("no literal codes", side, host + "." + name, path, *missing)
                            if side == "write" and (host, name) in complete_writer_domains:
                                errors.append(f"missing {side} codes for {host}.{name} {path}: {missing}")
        for entry in sorted(inventory.unmatched):
            print("no isolated match", entry)
        print(f"Compared {len(locations)} locations and {len(codes)} codes including both sides")
        if errors:
            self.fail("\n".join(sorted(set(errors))))
        self.assertEqual(len(controls), 37)
        self.assertEqual(sum(map(len, controls.values())), 1446)
        for side in ("read", "write"):
            self.assertEqual({host for direction, host, *_ in locations if direction == side},
                             set(controls), f"missing {side} control")
            self.assertTrue(any(row[0] == side for row in codes), f"no {side} codes")


if __name__ == "__main__":
    unittest.main()
