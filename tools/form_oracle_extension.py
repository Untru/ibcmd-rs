"""Adopted common forms. See tests/fixtures/external/{adopted,v85_extension}
for the catalog form and extension metadata on which this scene is based.
"""

import re
import xml.etree.ElementTree as ET

import form_oracle as fo
import form_oracle_rest as rest
from form_oracle_scenes import _uuid


NAME = "OracleExtension"
EVENT = "EventHandlerExtension.callType"
COMMAND = "CommandHandlerExtension.callType"
HANDLERS = "FormExtensionCommandHandlerContainer.handlers"
BASE = "Form.baseForm"
FEATURES = {
    EVENT: ("AdoptedEvent", "@callType", "Events/Event"),
    COMMAND: ("AdoptedCommand", "@callType", "Commands/Command/Action"),
    HANDLERS: ("AdoptedCommand", "Action", "Commands/Command"),
    BASE: ("AdoptedForm", "BaseForm", ""),
}
CALL_TYPES = ["Before", "After", "Override", "ChangeAndValidate"]
SOURCE = ("ibcmd-form-body/src/form_extension.rs CALL_TYPES. ibcmd-edt/src/borrowed_form_calls.rs "
          "prepare_element and insert admit all four on extension handlers. "
          "ibcmd-form-writer/src/adopted_form.rs without_adoption allows them on Event and Action with BaseForm.")
WIDTHS = {"Form.width": "", "InputFieldExtInfo.width": "ChildItems/InputField"}


def only_width_changed(row):
    edits = row.get("diffs", [])
    return (row["status"] == "measured" and not row.get("noise") and not row.get("normalized")
            and len(edits) == 1 and row["control"]["xmlValues"] == [edits[0]["control"]]
            and row["xmlValues"] == [edits[0]["probe"]])


def declarations(inventory, probes=None):
    back = "Form.extensionForm"
    rows = {back: dict(inventory[back], account="not_stored", status="not_stored",
                       reason="Back reference of Form.baseForm in the EDT model (Form.xcore, "
                              "edt-2025.2.3-feature-semantics.json). No XML element known. "
                              "Storage disposition inferred, not measured.")}
    status = "not_probed"
    reason = "No XML element known for userChangedProperties. No adopted width measurements available."
    if probes:
        reason = "Cannot tie the adopted width changes to userChangedProperties. See adoptedPropertyProbes."
        if probes.keys() == WIDTHS.keys() and all(map(only_width_changed, probes.values())):
            status = "not_stored"
            reason = ("Changing an adopted property changed only its own slot. No separate mark in the body "
                      "(see adoptedPropertyProbes for Form.width and InputFieldExtInfo.width).")
    for member in ("key", "value"):
        key = "ExtensionUserChangedPropertyEntry." + member
        rows[key] = dict(inventory[key], account=status, status=status, reason=reason)
    for key, (host, tag, container) in FEATURES.items():
        row = rows[key] = dict(inventory[key], account="scene", scene="extension", hosts=[host],
                               xmlTag=tag, container=container, shapeEvidence="repository")
        row.pop("status", None)
        row.pop("reason", None)
    rows[HANDLERS]["note"] = ("Plain second Action normalized on all three builds. The second replaces the first "
                              "at [5][2][8], exporting one Before action. Only the repository writer "
                              "(ibcmd-form-native/src/lib.rs format_form_command) assumes code 1 for that input.")
    return rows


def contents(version, event, action, width=42, field_width=23):
    defaults = "" if version == "2.20" else "<WindowOpeningMode>DontBlock</WindowOpeningMode><Group>Vertical</Group>"
    field = rest.TEMPLATES["InputField"].replace(
        "<ContextMenu", f"<DataPath>Data</DataPath><Width>{field_width}</Width><ContextMenu")
    return (f'<Width>{width}</Width>{defaults}<AutoCommandBar name="FormCommandBar" id="-1"/>'
            f'<Events>{event}</Events><ChildItems>{field}</ChildItems>'
            f'<Attributes>{rest.attr("Data", 1, "xs:string")}</Attributes>'
            f'<Commands><Command name="RunProbe" id="1">{action}</Command></Commands>')


def form(version, body):
    return (f'<?xml version="1.0" encoding="UTF-8"?>\n<Form {fo.FORM_NS_HEADER} version="{version}">'
            f'{body}</Form>')


def base_contents(version, width=42, *, snapshot=False):
    mode = ' callType="Before"' if snapshot else ""
    return contents(version, f'<Event name="OnOpen"{mode}>BaseOpen</Event>', f'<Action{mode}>BaseRun</Action>', width)


def cases(plan, version):
    def adopted(event="Before", action="Before", extra="", base_width=42, **widths):
        own = contents(version, f'<Event name="OnOpen" callType="{event}">OracleExtension_Open</Event>',
                       f'<Action callType="{action}">OracleExtension_Run</Action>' + extra, **widths)
        snapshot = base_contents(version, base_width, snapshot=True)
        return form(version, own + f'<BaseForm version="{version}">{snapshot}</BaseForm>')

    def probe(key, label, fragment, variant, control):
        host, tag, container = FEATURES[key]
        return rest.Case(key, host, plan[key]["modelType"], tag, label, fragment, control, variant,
                         container=container)

    control = adopted()
    for key, arg in ((EVENT, "event"), (COMMAND, "action")):
        for mode in CALL_TYPES:
            other = "Override" if mode == "Before" else "Before"
            yield probe(key, "enum_" + mode, f'callType="{mode}"',
                        adopted(**{arg: mode}), adopted(**{arg: other}))
    extra = '<Action callType="After">OracleExtension_After</Action>'
    yield probe(HANDLERS, "BeforeAfter", extra, adopted(extra=extra), control)
    variant = adopted(base_width=64)
    yield probe(BASE, "width64", variant[variant.index("<BaseForm"):variant.index("</Form>")], variant, control)
    for key, container in WIDTHS.items():
        variant = adopted(field_width=37) if container else adopted(width=37)
        yield rest.Case(key, "AdoptedForm", plan[key]["modelType"], "Width", "width37",
                        "<Width>37</Width>", control, variant, container=container)


def module(folder, handlers):
    code = "".join(f"&AtClient\nProcedure {name}({arg})\nEndProcedure\n\n" for name, arg in handlers)
    (folder / "Form/Module.bsl").write_text(code, encoding="utf-8-sig")


def write_trees(session, src, base, named):
    """Use the base's XML namespaces and class IDs, with distinct extension object IDs."""
    profile = session.profile
    version = profile.xml_version
    body = form(version, base_contents(version))
    session._write_config_tree(base, {n: (_uuid(n), body) for n in named})
    config = (base / "Configuration.xml").read_text(encoding="utf-8-sig")
    header = config.split("<Configuration uuid=", 1)[0]
    internal = config.split("<InternalInfo>", 1)[1].split("</InternalInfo>", 1)[0]
    internal = re.sub(r"<xr:ObjectId>(.*?)</xr:ObjectId>",
                      lambda m: f"<xr:ObjectId>{_uuid(m[1])}</xr:ObjectId>", internal)

    def write(path, kind, uid, name, properties, info="", children=""):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(
            f'{header}<{kind} uuid="{uid}"><InternalInfo>{info}</InternalInfo><Properties>'
            f'<ObjectBelonging>Adopted</ObjectBelonging><Name>{name}</Name><Comment/>'
            f'{properties}</Properties>{children}</{kind}></MetaDataObject>', encoding="utf-8-sig")

    refs = "".join(f"<CommonForm>{name}</CommonForm>" for name in named)
    write(src / "Configuration.xml", "Configuration", _uuid(NAME), NAME,
          "<ConfigurationExtensionPurpose>Customization</ConfigurationExtensionPurpose>"
          "<KeepMappingToExtendedConfigurationObjectsByIDs>true</KeepMappingToExtendedConfigurationObjectsByIDs>"
          f"<NamePrefix>{NAME}_</NamePrefix>"
          f"<ConfigurationExtensionCompatibilityMode>{profile.compat_mode}</ConfigurationExtensionCompatibilityMode>"
          "<DefaultRunMode>ManagedApplication</DefaultRunMode>"
          '<UsePurposes><v8:Value xsi:type="app:ApplicationUsePurpose">PlatformApplication</v8:Value></UsePurposes>'
          "<ScriptVariant>English</ScriptVariant><DefaultLanguage>Language.English</DefaultLanguage>"
          "<InterfaceCompatibilityMode>Taxi</InterfaceCompatibilityMode>", internal,
          f"<ChildObjects><Language>English</Language>{refs}</ChildObjects>")
    language = "Languages/English.xml"
    english = ET.parse(base / language).getroot()[0].attrib["uuid"]
    write(src / language, "Language", _uuid(NAME + "/English"), "English",
          f"<ExtendedConfigurationObject>{english}</ExtendedConfigurationObject><LanguageCode>en</LanguageCode>")
    for name, (uid, xml) in named.items():
        folder = src / "CommonForms"
        write(folder / (name + ".xml"), "CommonForm", uid, name,
              f"<ExtendedConfigurationObject>{_uuid(name)}</ExtendedConfigurationObject><FormType>Managed</FormType>",
              "<xr:PropertyState><xr:Property>Form</xr:Property><xr:State>Extended</xr:State></xr:PropertyState>")
        ext = folder / name / "Ext"
        (ext / "Form").mkdir(parents=True)
        (ext / "Form.xml").write_text(xml, encoding="utf-8-sig")
        module(ext, [("OracleExtension_Open", "Cancel"), ("OracleExtension_Run", "Command"),
                     ("OracleExtension_After", "Command")])
        module(base / "CommonForms" / name / "Ext", [("BaseOpen", "Cancel"), ("BaseRun", "Command")])
