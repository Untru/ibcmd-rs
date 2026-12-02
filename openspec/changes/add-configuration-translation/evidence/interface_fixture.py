"""Reproduce the synthetic external-interface probe for issue #783."""

import argparse
from pathlib import Path
import re
from xml.etree import ElementTree


METADATA = "http://v8.1c.ru/8.3/MDClasses"
CORE = "http://v8.1c.ru/8.1/data/core"
LANGUAGES = (
    ("Russian", "ru", "5e1de031-9c61-47ac-b146-9c87c0df392f"),
    ("Romanian", "ro", "db9c2c0d-ce81-407b-93e4-4465d144e9fd"),
)
MODULES = (
    ("OrderLabels", "70254fa6-f489-4be2-b536-5635fbfc7c50", "Comanda", "Заказ"),
    ("ShipmentLabels", "e88e30cd-16f4-4f75-a26e-d40c2c040166", "Expediere", "Отправление"),
)


def read(path):
    return path.read_text(encoding="utf-8-sig")


def write(path, content):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8")


def replace_unique(content, old, new):
    if content.count(old) != 1:
        raise ValueError(f"Expected a single template value {old!r}")
    return content.replace(old, new)


def create(source, destination, english_source, russian_model):
    """Generate fresh Designer XML fixtures from the repository's tiny XML template."""
    destination.mkdir()
    configuration = read(source / "Configuration.xml")
    if russian_model:
        configuration = replace_unique(configuration, "<ScriptVariant>English", "<ScriptVariant>Russian")
        configuration = replace_unique(configuration, "<DefaultLanguage>Language.English", "<DefaultLanguage>Language.Russian")
    objects = (
        "<Language>Romanian</Language>",
        "<Language>Russian</Language>",
        "<CommonModule>OrderLabels</CommonModule>",
        "<CommonModule>ShipmentLabels</CommonModule>",
    )
    registration = replace_unique(
        configuration,
        "<CommonModule>ФайловаяБазаПроверка</CommonModule>",
        "\n\t\t\t".join(objects),
    )
    write(destination / "Configuration.xml", registration)

    language_template = read(source / "Languages/English.xml")
    write(destination / "Languages/English.xml", language_template)
    for name, code, uuid in LANGUAGES:
        xml = replace_unique(language_template, "9a236262-c0b7-41e5-a4f6-48c9778f198e", uuid)
        xml = xml.replace(">English<", f">{name}<")
        xml = replace_unique(xml, "<LanguageCode>en</LanguageCode>", f"<LanguageCode>{code}</LanguageCode>")
        write(destination / "Languages" / f"{name}.xml", xml)

    module_template = read(source / "CommonModules/ФайловаяБазаПроверка.xml")
    for name, uuid, romanian, russian in MODULES:
        localized = [("en", "Order")]
        if not english_source:
            localized.extend((("ro", romanian), ("ru", russian)))
        synonym = "<Synonym>\n" + "".join(
            f"<v8:item><v8:lang>{lang}</v8:lang><v8:content>{text}</v8:content></v8:item>\n"
            for lang, text in localized
        ) + "</Synonym>"
        xml = replace_unique(module_template, "6d1c2a0e-1cd0-4f00-9a00-000000000001", uuid)
        xml = replace_unique(xml, "ФайловаяБазаПроверка", name)
        xml, count = re.subn(r"<Synonym>.*?</Synonym>", synonym, xml, flags=re.DOTALL)
        if count != 1:
            raise ValueError("Expected a single Synonym in the module template")
        write(destination / "CommonModules" / f"{name}.xml", xml)
        nstr = "; ".join(f"{lang} = '{text} %1'" for lang, text in localized)
        bsl = f'Function Heading() Export\n    Return NStr("{nstr}");\nEndFunction\n'
        if russian_model:
            expression = 'НСтр("ru = \'Заказ %1\'; en = \'Order %1\'")'
            if name == "ShipmentLabels":
                expression = "OrderLabels.Заголовок()"
            bsl = f"Функция Заголовок() Экспорт\n    Возврат {expression};\nКонецФункции\n"
        write(destination / "CommonModules" / name / "Ext/Module.bsl", bsl)


def verify(edt, dictionary, exported):
    """Check the synthetic observations in the actual EDT and export outputs."""
    manifest = read(dictionary / "DT-INF/DEPENDENT.PMF")
    if "Parent-Project: InterfaceReference" not in manifest.splitlines():
        raise ValueError("The external project lost its parent binding")

    for name, uuid, romanian, russian in MODULES:
        edt_module = edt / "src/CommonModules" / name
        dictionary_module = dictionary / "src/CommonModules" / name
        source_bsl = read(edt_module / "Module.bsl")
        if nstr_variants(source_bsl) != {"en": "Order %1"}:
            raise ValueError(f"{name} does not retain the English-only NStr")

        for lang, expected in (("ro", romanian), ("ru", russian)):
            synonym = read(dictionary_module / f"{name}_{lang}.lstr").splitlines()
            bsl = read(dictionary_module / f"Module_{lang}.lstr").splitlines()
            if f"Synonym={expected}" not in synonym:
                raise ValueError(f"{name} {lang} synonym was not externalized")
            key = r"Method.Heading.NStr.Order\ %1.Lines"
            if f"{key}={expected} %1" not in bsl:
                raise ValueError(f"{name} {lang} BSL key or value was not externalized")

        export_module = exported / "CommonModules"
        xml = ElementTree.parse(export_module / f"{name}.xml")
        obj = xml.find(f"{{{METADATA}}}CommonModule")
        if obj is None or obj.attrib["uuid"] != uuid:
            raise ValueError(f"{name} lost its exported identity")
        items = list(obj.iter(f"{{{CORE}}}item"))
        exported_synonyms = {
            item.findtext(f"{{{CORE}}}lang"): item.findtext(f"{{{CORE}}}content")
            for item in items
        }
        if exported_synonyms != {"en": "Order"}:
            raise ValueError(f"{name} Designer export changed the observed synonym behavior")

        exported_bsl = read(export_module / name / "Ext/Module.bsl")
        expected_bsl = {"en": "Order %1", "ro": f"{romanian} %1", "ru": f"{russian} %1"}
        actual_bsl = nstr_variants(exported_bsl)
        if actual_bsl != expected_bsl:
            raise ValueError(f"{name} exported incorrect BSL translations")

    print("Verified two distinct EDT contexts, eight LSTR files and the Designer export")


def nstr_variants(content):
    calls = re.findall(
        r'^[ \t]*Return[ \t]+NStr\([ \t]*"((?:""|[^"])*)"\)[ \t]*;[ \t]*$',
        content,
        flags=re.MULTILINE,
    )
    if len(calls) != 1:
        raise ValueError("Expected one active Return NStr expression")
    variants = {}
    for raw in re.sub(r"\r?\n[ \t]*\|", " ", calls[0]).split(";"):
        match = re.fullmatch(r"\s*([a-z]{2})\s*=\s*'((?:''|[^'])*)'\s*", raw)
        if not match or match[1] in variants:
            raise ValueError(f"Malformed or duplicate NStr variant: {raw!r}")
        variants[match[1]] = match[2].replace("''", "'").replace('""', '"')
    return variants


def verify_priority(exported, explicit_read_only=False):
    """Check the context/common conflict and empty-context export results."""
    modules = exported / "CommonModules"
    order = nstr_variants(read(modules / "OrderLabels/Ext/Module.bsl"))
    shipment = nstr_variants(read(modules / "ShipmentLabels/Ext/Module.bsl"))
    if explicit_read_only:
        if order != {"en": "Order %1"} or shipment != order:
            raise ValueError("The explicit read-only profile differs from the English-only observation")
        print("Verified unchanged original values with the explicit read-only profile")
        return
    if order != {"en": "Order %1", "ro": "Comanda %1", "ru": "Заказ %1"}:
        raise ValueError("OrderLabels did not keep the contextual value")
    if shipment != {"en": "Order %1", "ru": "Отправление %1"}:
        raise ValueError("ShipmentLabels differs from the measured empty-context export")
    print("Verified contextual precedence and the absent Romanian fallback in Designer export")



def verify_model(exported, collision):
    """Check the normal rename and the lossy collision reference exports."""
    root = ElementTree.parse(exported / "Configuration.xml")
    configuration = root.find(f"{{{METADATA}}}Configuration")
    properties = configuration.find(f"{{{METADATA}}}Properties")
    if properties.findtext(f"{{{METADATA}}}ScriptVariant") != "English":
        raise ValueError("The exported configuration has the wrong script variant")
    if properties.findtext(f"{{{METADATA}}}DefaultLanguage") != "Language.English":
        raise ValueError("The exported configuration has the wrong default language")
    child_objects = configuration.find(f"{{{METADATA}}}ChildObjects")
    names = [node.text for node in child_objects.findall(f"{{{METADATA}}}CommonModule")]
    expected_names = ["OrderMessages", "OrderMessages" if collision else "ShipmentMessages"]
    if names != expected_names:
        raise ValueError(f"Unexpected module registrations: {names}")
    module_directory = exported / "CommonModules"
    if collision:
        if sorted(path.stem for path in module_directory.glob("*.xml")) != ["OrderMessages"]:
            raise ValueError("The collision did not reproduce the observed lossy export")
        print("Verified the duplicate registration and single output file on the collision route")
        return

    for translated, method, (_, uuid, _, _) in zip(
        expected_names, ("OrderCaption", "ShipmentCaption"), MODULES, strict=True
    ):
        metadata = ElementTree.parse(module_directory / f"{translated}.xml")
        module = metadata.find(f"{{{METADATA}}}CommonModule")
        if module is None or module.attrib["uuid"] != uuid:
            raise ValueError(f"{translated} did not keep its source UUID")
        source = read(module_directory / translated / "Ext/Module.bsl")
        if f"Function {method}() Export" not in map(str.strip, source.splitlines()):
            raise ValueError(f"{translated} did not rename its method")
    shipment = read(module_directory / "ShipmentMessages/Ext/Module.bsl")
    if "Return OrderMessages.OrderCaption();" not in map(str.strip, shipment.splitlines()):
        raise ValueError("The cross-module bound call was not renamed")
    print("Verified model language, UUIDs, renamed methods and the bound call")


def verify_parser():
    example = 'Return NStr("en = \'Order %1\';\n    |ro = \'Comandă %1\'");\n'
    if nstr_variants(example) != {"en": "Order %1", "ro": "Comandă %1"}:
        raise ValueError("The active fixture call did not parse")
    for invalid in ("// " + example, example.replace("ro =", "en =")):
        try:
            nstr_variants(invalid)
        except ValueError:
            continue
        raise ValueError("The verifier accepted a comment or a duplicate language")
    print("Verified the active call and rejection of commented or duplicate variants")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest="action", required=True)
    create_command = actions.add_parser("create")
    create_command.add_argument("template", type=Path)
    create_command.add_argument("destination", type=Path)
    mode = create_command.add_mutually_exclusive_group()
    mode.add_argument("--english-source", action="store_true")
    mode.add_argument("--russian-model", action="store_true")
    verify_command = actions.add_parser("verify")
    verify_command.add_argument("edt", type=Path)
    verify_command.add_argument("dictionary", type=Path)
    verify_command.add_argument("exported", type=Path)
    priority_command = actions.add_parser("verify-priority")
    priority_command.add_argument("exported", type=Path)
    priority_command.add_argument("--explicit-read-only", action="store_true")
    model_command = actions.add_parser("verify-model")
    model_command.add_argument("exported", type=Path)
    model_command.add_argument("--collision", action="store_true")
    actions.add_parser("verify-parser")
    args = parser.parse_args()
    if args.action == "create":
        create(args.template, args.destination, args.english_source, args.russian_model)
    elif args.action == "verify":
        verify(args.edt, args.dictionary, args.exported)
    elif args.action == "verify-priority":
        verify_priority(args.exported, args.explicit_read_only)
    elif args.action == "verify-model":
        verify_model(args.exported, args.collision)
    else:
        verify_parser()


if __name__ == "__main__":
    main()
