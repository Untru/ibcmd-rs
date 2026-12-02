"""Generate a clean-room EDT/Designer translation pair and one external dictionary."""

import argparse
import json
from pathlib import Path
import uuid
from xml.etree import ElementTree

from interface_fixture import CORE, METADATA, nstr_variants, read, write


MDCLASS = "http://g5.1c.ru/v8/dt/metadata/mdclass"
EXTENSION = f"{MDCLASS}/extension"
BASE = "PairBase"
EXT = "PairExtension"
ORIGINAL = "Order %1"
BSL = f'Function Heading() Export\n    Return NStr("en = \'{ORIGINAL}\'");\nEndFunction\n'


def identity(name):
    return uuid.uuid5(uuid.NAMESPACE_URL, f"https://github.com/Untru/ibcmd-rs/i18n-pair/{name}")


def designer_object(kind, name, body, *, identifier=None):
    return (
        f'<MetaDataObject xmlns="{METADATA}" xmlns:v8="{CORE}" version="2.21">\n'
        f'  <{kind} uuid="{identifier or identity(name)}">'
        f'<Properties><Name>{name}</Name>{body}</Properties></{kind}>\n'
        '</MetaDataObject>\n'
    )


def language_designer(owner, name, code, borrowed):
    base_uuid = identity(f"{BASE}/English")
    adoption = (
        "<ObjectBelonging>Adopted</ObjectBelonging>"
        f"<ExtendedConfigurationObject>{base_uuid}</ExtendedConfigurationObject>"
    ) if borrowed else ""
    return designer_object(
        "Language", name, f"{adoption}<LanguageCode>{code}</LanguageCode>",
        identifier=identity(f"{owner}/{name}"),
    )


def language_edt(owner, name, code, borrowed):
    reference = f' extendedConfigurationObject="{identity(f"{BASE}/English")}"' if borrowed else ""
    adoption = (
        '<objectBelonging>Adopted</objectBelonging>'
        '<extension xsi:type="mdclassExtension:LanguageExtension">'
        '<extendedConfigurationObject>Checked</extendedConfigurationObject>'
        '<languageCode>Checked</languageCode></extension>'
    ) if borrowed else ""
    return (f'<languages uuid="{identity(f"{owner}/{name}")}"{reference}>'
            f'<name>{name}</name>{adoption}<languageCode>{code}</languageCode></languages>')


def create_pair(destination):
    destination.mkdir()
    source_cases = [
        (BASE, "OrderLabels", "Comandă", False),
        (EXT, "PairExtension_Labels", "Comandă extensie", True),
    ]
    expected = []
    profiles = []
    for owner, module, target, extension in source_cases:
        designer = destination / "designer" / owner
        edt = destination / "edt" / owner
        registrations = [("English", "en")] if extension else [("English", "en"), ("Romanian", "ro")]
        children = "".join(f"<Language>{name}</Language>" for name, _ in registrations)
        children += f"<CommonModule>{module}</CommonModule>"
        root_properties = '<ScriptVariant>English</ScriptVariant><DefaultLanguage>Language.English</DefaultLanguage>'
        extension_properties = ''
        extension_element = ''
        if extension:
            extension_properties = (
                '<ObjectBelonging>Adopted</ObjectBelonging>'
                '<ConfigurationExtensionPurpose>Customization</ConfigurationExtensionPurpose>'
                '<NamePrefix>PairExtension_</NamePrefix><Version>1.0.0.1</Version>'
            )
            extension_element = (
                '<objectBelonging>Adopted</objectBelonging>'
                '<extension xsi:type="mdclassExtension:ConfigurationExtension">'
                '<defaultLanguage>Checked</defaultLanguage></extension>'
                '<configurationExtensionPurpose>Customization</configurationExtensionPurpose>'
                '<namePrefix>PairExtension_</namePrefix><version>1.0.0.1</version>'
            )
        configuration = designer_object("Configuration", owner, extension_properties + root_properties)
        configuration = configuration.replace("</Configuration>", f"<ChildObjects>{children}</ChildObjects></Configuration>")
        write(designer / "Configuration.xml", configuration)
        write(edt / "src/Configuration/Configuration.mdo", (
            f'<mdclass:Configuration xmlns:mdclass="{MDCLASS}" xmlns:mdclassExtension="{EXTENSION}" '
            f'xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" uuid="{identity(owner)}">\n'
            f'<name>{owner}</name>{extension_element}<scriptVariant>English</scriptVariant>'
            '<defaultLanguage>Language.English</defaultLanguage>'
            + "".join(language_edt(owner, name, code, extension) for name, code in registrations)
            + f'<commonModules>CommonModule.{module}</commonModules></mdclass:Configuration>\n'
        ))
        for name, code in registrations:
            write(designer / f"Languages/{name}.xml", language_designer(owner, name, code, extension))
        pmf = "Manifest-Version: 1.0\nRuntime-Version: 8.5.1\n"
        if extension:
            pmf += f"Base-Project: {BASE}\n"
        write(edt / "DT-INF/PROJECT.PMF", pmf)
        project_kind = "V8ExtensionNature" if extension else "V8ConfigurationNature"
        write(edt / ".project", (
            '<?xml version="1.0" encoding="UTF-8"?>\n'
            f'<projectDescription><name>{owner}</name><comment/><projects/>'
            '<buildSpec><buildCommand><name>org.eclipse.xtext.ui.shared.xtextBuilder</name>'
            '<arguments/></buildCommand></buildSpec><natures>'
            f'<nature>com._1c.g5.v8.dt.core.{project_kind}</nature>'
            '<nature>org.eclipse.xtext.ui.shared.xtextNature</nature>'
            '</natures></projectDescription>\n'
        ))
        write(designer / f"CommonModules/{module}.xml", designer_object(
            "CommonModule", module,
            '<Synonym><v8:item><v8:lang>en</v8:lang><v8:content>Order</v8:content></v8:item></Synonym>',
        ))
        write(edt / f"src/CommonModules/{module}/{module}.mdo", (
            f'<mdclass:CommonModule xmlns:mdclass="{MDCLASS}" uuid="{identity(module)}">'
            f'<name>{module}</name><synonym><key>en</key><value>Order</value></synonym></mdclass:CommonModule>\n'
        ))
        for directory, path in [(designer, f"CommonModules/{module}/Ext/Module.bsl"),
                                (edt, f"src/CommonModules/{module}/Module.bsl")]:
            write(directory / path, BSL)
        dictionary_resource = destination / "dictionary/src/CommonModules" / module
        write(dictionary_resource / f"{module}_ro.lstr", f"#Translations for: interface\nSynonym={target}\n")
        bsl_key = r"Method.Heading.NStr.Order\ %1.Lines"
        write(dictionary_resource / "Module_ro.lstr", f"#Translations for: interface\n{bsl_key}={target} %1\n")
        for wire, source_format, profile in (
            ("designer", "xml", "xml-2.21"),
            ("edt", "edt", "edt-2025.2.3-xml-2.21"),
        ):
            base_root = f'base-root = "{wire}/{BASE}"\n' if extension else ""
            profiles.append(
                '[[translation]]\n'
                f'id = "{wire}-{owner}"\n'
                f'source-root = "{wire}/{owner}"\n'
                f'source-format = "{source_format}"\n'
                f'source-profile = "{profile}"\n'
                'mode = "interface"\n'
                'source-language = "en"\n'
                'target-languages = ["ro"]\n'
                'dictionary-projects = ["dictionary"]\n'
                'scopes = ["CommonModules"]\n'
                'interface-parts = { ro = ["captions", "nstr"] }\n'
                + base_root
            )
        expected.append({
            "owner": owner, "dictionary_owner": BASE,
            "resource": f"CommonModules/{module}", "languages": ["en", "ro"],
            "synonym": target, "nstr": f"{target} %1",
            "module_uuid": str(identity(module)),
            "borrowed_language_uuid": str(identity(f"{BASE}/English")) if extension else None,
        })
    write(destination / "dictionary/DT-INF/DEPENDENT.PMF", f"Manifest-Version: 1.0\nParent-Project: {BASE}\n")
    write(destination / "expected.json", json.dumps(expected, ensure_ascii=False, indent=2) + "\n")
    write(destination / "ibcmd-rs.toml", "\n".join(profiles))


def verify_pair(destination, translated):
    dictionary = read(destination / "dictionary/DT-INF/DEPENDENT.PMF").splitlines()
    for case in json.loads(read(destination / "expected.json")):
        owner = case["owner"]
        if f"Parent-Project: {case['dictionary_owner']}" not in dictionary:
            raise ValueError(f"{owner} did not use the shared dictionary owner")
        module = case["resource"].rsplit("/", 1)[1]
        native = translated / "designer" / owner
        edt = translated / "edt" / owner / "src"
        native_descriptor = ElementTree.parse(native / f"CommonModules/{module}.xml")
        native_object = native_descriptor.find(f"{{{METADATA}}}CommonModule")
        edt_object = ElementTree.parse(edt / f"CommonModules/{module}/{module}.mdo").getroot()
        if native_object is None or any(
            obj.get("uuid") != case["module_uuid"] for obj in (native_object, edt_object)
        ):
            raise ValueError(f"{owner} module lost its identity")
        native_items = native_object.findall(f"{{{METADATA}}}Properties/{{{METADATA}}}Synonym/{{{CORE}}}item")
        native_synonym = {item.findtext(f"{{{CORE}}}lang"): item.findtext(f"{{{CORE}}}content") for item in native_items}
        edt_items = edt_object.findall("synonym")
        edt_synonym = {item.findtext("key"): item.findtext("value") for item in edt_items}
        if (len(native_items) != len(case["languages"]) or len(edt_items) != len(native_items)
                or native_synonym != edt_synonym or native_synonym != {"en": "Order", "ro": case["synonym"]}):
            raise ValueError(f"{owner} synonym differs between formats or from its expectation")
        for module_path in [native / f"CommonModules/{module}/Ext/Module.bsl", edt / f"CommonModules/{module}/Module.bsl"]:
            if nstr_variants(read(module_path)) != {"en": ORIGINAL, "ro": case["nstr"]}:
                raise ValueError(f"{module_path} has unexpected language variants")
        if borrowed := case["borrowed_language_uuid"]:
            native_language = ElementTree.parse(native / "Languages/English.xml")
            native_base = native_language.findtext(
                f"{{{METADATA}}}Language/{{{METADATA}}}Properties/{{{METADATA}}}ExtendedConfigurationObject"
            )
            edt_language = ElementTree.parse(edt / "Configuration/Configuration.mdo").find("languages")
            if (native_base != borrowed or edt_language is None
                    or edt_language.get("extendedConfigurationObject") != borrowed):
                raise ValueError("Borrowed language lost its base identity")
    print("Verified two formats, two owners, two properties and the borrowed language")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--translated", type=Path)
    selection = parser.parse_args()
    if selection.translated:
        verify_pair(selection.destination, selection.translated)
    else:
        create_pair(selection.destination)
