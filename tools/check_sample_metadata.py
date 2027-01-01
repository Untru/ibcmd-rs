"""Read-only audit of a trusted Format16 sample.cf and its native 2.20 dump.

Run with Python 3.11 and a directory containing sample.cf and native/.
Only the 8.3.27.2214 writer layouts are checked. Anything outside this
subset needs review against the reader, including other supported revisions.
The checker never runs a platform, extracts files or inspects form bodies.
"""

import argparse
from collections import Counter
from pathlib import Path
import re
import struct
import xml.etree.ElementTree as ET
import zlib

NIL = "00000000-0000-0000-0000-000000000000"
UUID = re.compile(r"[\da-f]{8}(?:-[\da-f]{4}){3}-[\da-f]{12}")
TOKEN = re.compile(r'\s*("(?:[^"]|"")*"|[{},]|[^{}",\s]+)')
BOOL = ("0", "1")
TRI = (*BOOL, "2")


def require(condition, what):
    if not condition:
        raise ValueError(what)


def block(data, offset):
    result = bytearray()
    seen = set()
    while offset != 0xffffffffffffffff:
        require(offset not in seen, "cyclic CF page")
        seen.add(offset)
        size, capacity, following = (int(x, 16) for x in bytes(data[offset:offset + 55]).split())
        if len(seen) == 1:
            total = size
        start = offset + 55
        result.extend(data[start:start + min(capacity, total - len(result))])
        offset = following
    require(seen and len(result) == total, "truncated CF stream")
    return result


def archive(path):
    # Format16 offsets are relative to the end of the Format15 preamble.
    data = memoryview(path.read_bytes())[4953:]
    require(data[:8] == b"\xff" * 8, "expected Format16")
    index = {}
    for header, body, _ in struct.iter_unpack("<QQQ", block(data, 20)):
        name = block(data, header)[20:].decode("utf-16-le").rstrip("\0")
        require(name not in index, "duplicate CF entry")
        index[name] = body
    return index, lambda key: zlib.decompress(block(data, index[key]), -15)


def parse(data):
    # Retain the quotes to distinguish strings from numeric atoms.
    text = data.decode("utf-8-sig").strip()
    stack, roots = [], []
    current = roots
    pos = 0
    need_value = True
    for match in TOKEN.finditer(text):
        require(match.start() == pos, "unknown brace token")
        pos = match.end()
        token = match[1]
        if token == "{":
            require(need_value, "missing separator")
            stack.append(current)
            current = []
        elif token == "}":
            require(stack, "bad closing brace")
            if current and need_value:
                current.append("")  # The root pointer has an empty final atom.
            parent = stack.pop()
            parent.append(current)
            current = parent
            need_value = False
        elif token == ",":
            require(stack and not need_value, "empty brace field")
            need_value = True
        else:
            require(need_value, "missing separator")
            current.append(token)
            need_value = False
    require(not stack and len(roots) == 1 and pos == len(text), "bad brace envelope")
    return roots[0]



# Public class IDs from ibcmd-format-schema/configuration_root and the
# corresponding owner modules. Use the full ID when admitting a collection.
ROOTS = {
    "cf4abea6-37b2-11d4-940f-008048da11f9": "Catalog",
    "2deed9b8-0056-4ffe-a473-c20a6c32a0bc": "AccountingRegister",
    "b64d9a40-1642-11d6-a3c7-0050bae0a776": "AccumulationRegister",
    "6e6dc072-b7ac-41e7-8f88-278d25b6da2a": "Bot",
    "fcd3404e-1523-48ce-9bc0-ecdb822684a1": "BusinessProcess",
    "f2de87a8-64e5-45eb-a22d-b3aedab050e7": "CalculationRegister",
    "238e7e88-3c5f-48b2-8a3b-81ebbecb20ed": "ChartOfAccounts",
    "30b100d6-b29f-47ac-aec7-cb8ca8a54767": "ChartOfCalculationTypes",
    "82a1b659-b220-4d94-a9bd-14d757b95a48": "ChartOfCharacteristicTypes",
    "1c57eabe-7349-44b3-b1de-ebfeab67b47d": "CommandGroup",
    "15794563-ccec-41f6-a83c-ec5f7b9a5bc1": "CommonAttribute",
    "2f1a5187-fb0e-4b05-9489-dc5dd6412348": "CommonCommand",
    "07ee8426-87f1-11d5-b99c-0050bae0a95d": "CommonForm",
    "0fe48980-252d-11d6-a3c7-0050bae0a776": "CommonModule",
    "7dcd43d9-aca5-4926-b549-1842e6a4e8cf": "CommonPicture",
    "0c89c792-16c3-11d5-b96b-0050bae0a95d": "CommonTemplate",
    "0195e80c-b157-11d4-9435-004095e12fc7": "Constant",
    "bf845118-327b-4682-b5c6-285d2a0eb296": "DataProcessor",
    "c045099e-13b9-4fb6-9d50-fca00202971e": "DefinedType",
    "4612bd75-71b7-4a5c-8cc5-2b0b65f9fa0d": "DocumentJournal",
    "36a8e346-9aaa-4af9-bdbd-83be3c177977": "DocumentNumerator",
    "f6a80749-5ad7-400b-8519-39dc5dff2542": "Enum",
    "4e828da6-0f44-4b5b-b1c0-a2b3cfe7bdcc": "EventSubscription",
    "857c4a91-e5f4-4fac-86ec-787626f1c108": "ExchangePlan",
    "5274d9fc-9c3a-4a71-8f5e-a0db8ab23de5": "ExternalDataSource",
    "3e7bfcc0-067d-11d6-a3c7-0050bae0a776": "FilterCriterion",
    "af547940-3268-434f-a3e7-e47d6d2638c3": "FunctionalOption",
    "30d554db-541e-4f62-8970-a1c6dcfeb2bc": "FunctionalOptionsParameter",
    "0fffc09c-8f4c-47cc-b41c-8d5c5a221d79": "HTTPService",
    "13134201-f60b-11d5-a3c7-0050bae0a776": "InformationRegister",
    "bf3420b0-f6f9-41a0-b83a-fe9d4ab0b65d": "IntegrationService",
    "39bddf6a-0c3c-452b-921c-d99cfa1c2f1b": "Interface",
    "9cd510ce-abfc-11d4-9434-004095e12fc7": "Language",
    "102f6202-43fa-40b0-8898-acd3876daacb": "PaletteColor",
    "c2d63c52-1e2e-45af-bb2d-490d6cf869bf": "Queue",
    "631b75a0-29e2-11d6-a3c7-0050bae0a776": "Report",
    "09736b02-9cac-4e3f-b4f7-d3e9576ab948": "Role",
    "11bdaf85-d5ad-4d91-bb24-aa0eee139052": "ScheduledJob",
    "bc587f20-35d9-11d6-a3c7-0050bae0a776": "Sequence",
    "24c43748-c938-45d0-8d14-01424a72b11e": "SessionParameter",
    "46b4cd97-fd13-4eaa-aba2-3bddd7699218": "SettingsStorage",
    "3e5404af-6ef8-4c73-ad11-91bd2dfac4c8": "Style",
    "58848766-36ea-4076-8800-e91eb49590d7": "StyleItem",
    "37f2fa9a-b276-11d4-9435-004095e12fc7": "Subsystem",
    "3e63355c-1378-4953-be9b-1deb5fb6bec5": "Task",
    "d26096fb-7a5d-4df9-af63-47d04771fa9b": "WSReference",
    "8657032e-7740-4e1d-a3ba-5dd6e8afb78f": "WebService",
    "a7641777-7813-45c6-96ef-9d51587a6ac6": "WebSocketClient",
    "cc9df798-7c94-4616-97d2-7aa0b7bc515e": "XDTOPackage",
    "061d872a-5787-460e-95ac-ed74ea3a3e84": "Document",
}
CHILDREN = {
    "00867c40-06b1-11d6-a3c7-0050bae0a776": "Form",
    "054aa8cf-faa6-4634-aef4-1087ca0d88fc": "TabularSection",
    "0dc22ad2-476a-4794-afae-cfa7ed251752": "Attribute",
    "0df30176-6865-4787-9fc8-609eb144174f": "Command",
    "13134202-f60b-11d5-a3c7-0050bae0a776": "Resource",
    "13134203-f60b-11d5-a3c7-0050bae0a776": "Dimension",
    "13134204-f60b-11d5-a3c7-0050bae0a776": "Form",
    "17816ebc-4068-496e-adc4-8879945a832f": "Form",
    "1a1b4fea-e093-470d-94ff-1d2f16cda2ab": "Attribute",
    "1b304502-2216-440b-960f-60decd04bb5d": "Attribute",
    "21c53e09-8950-4b5e-a6a0-1054f1bbc274": "TabularSection",
    "21c96ea8-c8fc-424a-a0b4-e1ffb2fa1a73": "Method",
    "2367cec0-5648-49d7-95f0-76d387653517": "Form",
    "23fa3b84-220a-40e9-8331-e588bed87f7d": "Command",
    "274bf899-db0e-4df6-8ab5-67bf6371ec0b": "Recalculation",
    "2bb208ca-e441-4023-9ab9-32a7807a85d0": "Cube",
    "2bcef0d1-0981-11d6-b9b8-0050bae0a95d": "TabularSection",
    "2e90c75b-2f0c-4899-a7d4-5426eaefc96e": "Command",
    "31182525-9346-4595-81f8-6f91a72ebe06": "Attribute",
    "33f2e54b-37ce-4a7a-a569-b648d7aa4634": "Form",
    "3448e506-5add-4fce-a604-7305466b2d8e": "Form",
    "35b63b9d-0adf-4625-a047-10ae874c19a3": "Dimension",
    "36186084-c23a-43bd-876c-a3a8ba1a9622": "Operation",
    "37f2fa9a-b276-11d4-9435-004095e12fc7": "Subsystem",
    "3c456b74-4ea5-4b22-a957-e9fad9133b54": "Dimension",
    "3daea016-69b7-4ed4-9453-127911372fe6": "Template",
    "3f58cbfb-4172-4e54-be49-561a579bb38b": "Form",
    "3f7a8120-b71a-4265-98bf-4d9bc09b7719": "Form",
    "437488c0-35e2-11d6-a3c7-0050bae0a776": "Dimension",
    "45556acb-826a-4f73-898a-6025fc9536e1": "Command",
    "45e46cbc-3e24-4165-8b7b-cc98a6f80211": "Attribute",
    "4c7fec95-d1bd-4508-8a01-f1db090d9af8": "TabularSection",
    "4ee40ec7-3469-439f-adb4-aa26ce2d3ec3": "Command",
    "4fe87c89-9ad4-43f6-9fdb-9dc83b3879c6": "Command",
    "52293f4b-f98c-43ea-a80f-41047ae7ab58": "TabularSection",
    "5372e285-03db-4f8c-8565-fe56f1aea40e": "Form",
    "54e36536-7863-42fd-bea3-c5edd3122fdc": "TabularSection",
    "5aee69df-0513-4c6c-9815-103102471712": "Column",
    "5bb6f09e-5d80-41f6-8070-9faa4d15b69b": "Command",
    "5d24a9d1-098e-11d6-b9b8-0050bae0a95d": "Attribute",
    "631411f3-8c65-4066-a78f-57a72e015c1c": "DimensionTable",
    "63405499-7491-4ce3-ac72-43433cbe4112": "Resource",
    "6d8d73a7-ba29-401d-9032-3872ec2d6433": "Command",
    "6e65cbf5-daa8-4d8d-bef8-59723f4e5777": "Attribute",
    "702b33ad-843e-41aa-8064-112cd38cc92c": "Resource",
    "7162da60-f7fe-4d78-ad5d-e31700f9af18": "Command",
    "7374aaf6-fe8c-4bba-8574-2075a293f0b6": "Dimension",
    "78bd1243-c4df-46c3-8138-e147465cb9a4": "AccountingFlag",
    "7a3e533c-f232-40d5-a932-6a311d2480bf": "Command",
    "7e7123e0-29e2-11d6-a3c7-0050bae0a776": "Attribute",
    "8352a2a3-943d-43a2-95d9-1c592b1d337d": "Command",
    "87c509ab-3d38-4d67-b379-aca796298578": "Form",
    "87c988de-ecbf-413b-87b0-b9516df05e28": "Attribute",
    "888744e1-b616-11d4-9436-004095e12fc7": "Attribute",
    "8ddfb495-c5fc-46b9-bdc5-bcf58341bff0": "Attribute",
    "932159f9-95b2-4e76-a8dd-8849fe5c5ded": "TabularSection",
    "95b5e1d4-abfa-4a16-818d-a5b07b7d3f73": "Command",
    "99f328af-a77f-4572-a2d8-80ed20c81890": "Command",
    "9d28ee33-9c7e-4a1b-8f13-50aa9b36607b": "Attribute",
    "a2207540-1400-11d6-a3c7-0050bae0a776": "Attribute",
    "a2cb086c-db98-43e4-a1a9-0760ab048f8d": "Form",
    "a3b368c0-29e2-11d6-a3c7-0050bae0a776": "Form",
    "a3fe6537-d787-40f7-8a06-419d2f0c1cfd": "TabularSection",
    "a49a35ce-120a-4c80-8eea-b0618479cd70": "Command",
    "a7f8f92a-7a4b-484b-937e-42d242e64144": "Form",
    "a98a108a-49a0-4dcf-bfd0-aa4b89eeb3f5": "Function",
    "acb7e81f-0637-4ebd-88ff-954ba075ae51": "IntegrationServiceChannel",
    "acdf0f11-2d59-4e37-9945-c6721871a8fe": "Command",
    "b077d780-29e2-11d6-a3c7-0050bae0a776": "TabularSection",
    "b12fc850-8210-43c8-ae05-89567e698fbb": "Dimension",
    "b44ba719-945c-445c-8aab-1088fa4df16e": "Command",
    "b544fc6a-2ba3-4885-8fb2-cb289fb6d65e": "Command",
    "b64d9a41-1642-11d6-a3c7-0050bae0a776": "Resource",
    "b64d9a42-1642-11d6-a3c7-0050bae0a776": "Attribute",
    "b64d9a43-1642-11d6-a3c7-0050bae0a776": "Dimension",
    "b64d9a44-1642-11d6-a3c7-0050bae0a776": "Form",
    "b78a00b2-2260-4ef5-a70c-17889cfee695": "Parameter",
    "b8533c0c-2342-4db3-91a2-c2b08cbf6b23": "Form",
    "bee0a08c-07eb-40c0-8544-5c364c171465": "EnumValue",
    "c339c860-29e2-11d6-a3c7-0050bae0a776": "Attribute",
    "c7075688-01c1-41ba-bd1c-1023c8189079": "Field",
    "c70ca527-5042-4cad-a315-dcb4007e32a3": "ExtDimensionAccountingFlag",
    "cead2290-2080-4077-a57b-73051d618683": "Resource",
    "cf4abea7-37b2-11d4-940f-008048da11f9": "Attribute",
    "d3b5d6eb-4ea2-4610-a3e2-624d4e815934": "Form",
    "d5207c64-11d5-4d46-bba2-55b7b07ff4eb": "Command",
    "d5b0e5ed-256d-401c-9c36-f630cafd8a62": "Form",
    "e3403acd-1c95-421b-87e4-4dfa29d38b52": "Table",
    "e7ff38c0-ec3c-47a0-ae90-20c73ca72246": "Command",
    "e97c0570-251c-4566-b0f1-10686820f143": "AddressingAttribute",
    "eb2b78a8-40a6-4b7e-b1b3-6ca9966cbc94": "Form",
    "ec6896c2-9b28-42d8-9140-48491146b8ea": "URLTemplate",
    "ec6bb5e5-b7a8-4d75-bec9-658107a699cf": "Attribute",
    "ec81ad10-ca07-11d5-b9a5-0050bae0a95d": "Form",
    "ee865d4b-a458-48a0-b38f-5a26898feeb0": "TabularSection",
    "f27c2152-a2c9-4c30-adb1-130f5eb2590f": "Command",
    "fb880e93-47d7-4127-9357-a20e69c17545": "Form",
    "fdf816d2-1ead-11d5-b975-0050bae0a95d": "Form",
}
COLLECTIONS = {
    "AccountingRegister": "35b63b9d 3daea016 63405499 7162da60 9d28ee33 d3b5d6eb",
    "AccumulationRegister": "3daea016 99f328af b64d9a41 b64d9a42 b64d9a43 b64d9a44",
    "BusinessProcess": "3daea016 3f7a8120 7a3e533c 87c988de a3fe6537",
    "CalculationRegister": "1b304502 274bf899 3daea016 702b33ad a2cb086c acdf0f11 b12fc850",
    "Catalog": "3daea016 4fe87c89 932159f9 cf4abea7 fdf816d2",
    "ChartOfAccounts": "0df30176 3daea016 4c7fec95 5372e285 6e65cbf5 78bd1243 c70ca527",
    "ChartOfCalculationTypes": "054aa8cf 0dc22ad2 2e90c75b 3daea016 a7f8f92a",
    "ChartOfCharacteristicTypes": "31182525 3daea016 54e36536 95b5e1d4 eb2b78a8",
    "Cube": "3448e506 3daea016 4ee40ec7 631411f3 7374aaf6 cead2290",
    "DataProcessor": "2bcef0d1 3daea016 45556acb d5b0e5ed ec6bb5e5",
    "DimensionTable": "2367cec0 3daea016 8352a2a3 c7075688",
    "Document": "21c53e09 3daea016 45e46cbc b544fc6a fb880e93",
    "DocumentJournal": "3daea016 5aee69df a49a35ce ec81ad10",
    "Enum": "33f2e54b 3daea016 6d8d73a7 bee0a08c",
    "ExchangePlan": "1a1b4fea 3daea016 52293f4b 87c509ab d5207c64",
    "ExternalDataSource": "2bb208ca a98a108a e3403acd",
    "FilterCriterion": "00867c40 23fa3b84",
    "HTTPService": "ec6896c2",
    "InformationRegister": "13134202 13134203 13134204 3daea016 a2207540 b44ba719",
    "IntegrationService": "acb7e81f",
    "Recalculation": "3c456b74",
    "Report": "3daea016 7e7123e0 a3b368c0 b077d780 e7ff38c0",
    "Sequence": "437488c0",
    "SettingsStorage": "3daea016 b8533c0c",
    "Subsystem": "37f2fa9a",
    "Table": "17816ebc 3daea016 5bb6f09e c7075688",
    "Task": "3daea016 3f58cbfb 8ddfb495 e97c0570 ee865d4b f27c2152",
    "WebService": "36186084",
    "Operation": "b78a00b2",
    "URLTemplate": "21c96ea8",
    "TabularSection": "888744e1",
    "DataProcessorSection": "5d24a9d1",
    "ReportSection": "c339c860",
}

# standard_attribute_bag::KEY_* in the schema, abbreviated only for display.
BAG_KEYS = {
    "1183c14f-f814-49c6-9233-a3c26b3f64cf": "LINK_BY_TYPE",
    "2723eb98-b4c1-498a-a6f3-70444757902f": "FILL_CHECKING",
    "2bbba66b-fabf-4863-8ba3-54b3c64c896e": "MULTI_LINE",
    "2c8143d5-4248-4c43-8bfb-307c0be2e415": "FILL_FROM_FILLING_VALUE",
    "33c74a4d-561f-4bc0-9eaa-8d21c893c0a9": "CREATE_ON_INPUT",
    "3b10624f-1e3d-495d-8093-25225efc5313": "TYPE_REDUCTION_MODE",
    "3eaf5a8b-06d6-47b0-ac7d-a9698247f499": "MAX_VALUE",
    "4690ff70-e3fa-4914-9127-6a9acc5fc949": "TOOL_TIP",
    "4de03908-56f4-4396-a61e-17253afca9ac": "EXTENDED_EDIT",
    "580c29e2-8af4-4258-882a-7cf8073e61c8": "FORMAT",
    "6c4f7074-e7d4-48eb-b31b-132873666262": "CHOICE_FORM",
    "6e3a1131-37a3-4da5-8895-572d9d0c9db6": "QUICK_CHOICE",
    "7ba608f2-e654-42a3-8885-334fe88ca910": "CHOICE_HISTORY_ON_INPUT",
    "88149a78-9448-4767-867b-0e650d165d2e": "EDIT_FORMAT",
    "90ae4b5d-e0fd-49ef-a008-d67c1e75038c": "PASSWORD_MODE",
    "9288a8ed-b259-46d0-a8e3-70d87956ff2d": "DATA_HISTORY",
    "b02800e9-a8d1-42ab-9a12-f673e92be968": "MARK_NEGATIVES",
    "c65a541f-0b91-4f33-bc88-fbaaa57f9992": "MIN_VALUE",
    "cf4abea3-37b2-11d4-940f-008048da11f9": "SYNONYM",
    "cf4abea4-37b2-11d4-940f-008048da11f9": "COMMENT",
    "d4232326-022b-421e-b6d3-88e418f74327": "FULL_TEXT_SEARCH",
    "e3da683b-c54a-457a-a243-b9b4f9bf76dd": "CHOICE_PARAMETER_LINKS",
    "e6b3f5f3-bdf3-4ad0-bc60-7323b3feb208": "FILL_VALUE",
    "f49e4ced-4033-4e6c-8755-9fbaaccd6078": "MASK",
    "fcf503b8-1c06-454a-970c-06413e64aee5": "CHOICE_PARAMETERS",
}

# ibcmd-1c-vocab, in wire order. Windows skips 25.
WEB = dict(enumerate("""
AliceBlue AntiqueWhite Aqua Aquamarine Azure Beige Bisque Black BlanchedAlmond
Blue BlueViolet Brown BurlyWood CadetBlue Chartreuse Chocolate Coral
CornFlowerBlue CornSilk Cream Crimson Cyan DarkBlue DarkCyan DarkGoldenRod
DarkGray DarkGreen DarkKhaki DarkMagenta DarkOliveGreen DarkOrange DarkOrchid
DarkRed DarkSalmon DarkSeaGreen DarkSlateBlue DarkSlateGray DarkTurquoise
DarkViolet DeepPink DeepSkyBlue DimGray DodgerBlue FireBrick FloralWhite
ForestGreen Fuchsia Gainsboro GhostWhite Gold Goldenrod Gray Green GreenYellow
HoneyDew HotPink IndianRed Indigo Ivory Khaki Lavender LavenderBlush LawnGreen
LemonChiffon LightBlue LightCoral LightCyan LightGoldenRod LightGoldenRodYellow
LightGreen LightGray LightPink LightSalmon LightSeaGreen LightSkyBlue
LightSlateBlue LightSlateGray LightSteelBlue LightYellow Lime LimeGreen Linen
Magenta Maroon MediumAquaMarine MediumBlue MediumGray MediumGreen MediumOrchid
MediumPurple MediumSeaGreen MediumSlateBlue MediumSpringGreen MediumTurquoise
MediumVioletRed MidnightBlue MintCream MistyRose Moccasin NavajoWhite Navy
OldLace Olive Olivedrab Orange OrangeRed Orchid PaleGoldenrod PaleGreen
PaleTurquoise PaleVioletRed PapayaWhip PeachPuff Peru Pink Plum PowderBlue
Purple Red RosyBrown RoyalBlue SaddleBrown Salmon SandyBrown Seagreen SeaShell
Sienna Silver SkyBlue SlateBlue SlateGray Snow SpringGreen SteelBlue Tan Teal
Thistle Tomato Turquoise Violet VioletRed Wheat White WhiteSmoke Yellow
YellowGreen
""".split(), 1))
WINDOWS = dict(zip([*range(-2, 25), 26, 27, 28], """
MiddleGradientInactiveCaption MiddleGradientActiveCaption ScrollBar Desktop
ActiveTitleBar InactiveTitleBar MenuBar WindowBackground WindowFrame
MenuItemText WindowText ActiveTitleBarText ActiveBorder InactiveBorder
ApplicationWorkspace Highlight HighlightText ButtonFace ButtonShadow
DisabledText ButtonText InactiveTitleBarText ButtonHighlight ButtonDarkShadow
ButtonLightShadow ToolTipText ToolTip HotLight GradientActiveCaption
GradientInactiveCaption
""".split(), strict=True))

# Schema snapshot for the modern 2.20 records. Columns are revision, arity,
# 0/1 fields, 0/1/2 fields, other scalar domains. Tuple positions here
# belong to the diagnostic only. Production slots live in ibcmd-format-schema.
OWNERS = {
    "AccountingRegister": (21, 30, [16, 17, 20, 22, 23, 29], [21]),
    "AccumulationRegister": (28, 26, [15, 16, 17, 19, 20], [18]),
    "Bot": (1, 4, [2], []),
    "BusinessProcess": (30, 49, [2, 16, 19, 20, 26, 29, 31, 40, 45, 46, 47, 48],
                        [21, 28, 42], {17: range(5), 18: int}),
    "CalculationRegister": (21, 33, [17, 18, 24, 25, 27], [26], {16: range(4)}),
    "Catalog": (57, 61, [13, 14, 15, 18, 20, 31, 33, 36, 37, 38, 41, 44, 51, 57, 58, 59, 60],
                [11, 16, 39, 40, 43, 53, 55], {10: int, 17: int, 19: int}),
    "ChartOfAccounts": (32, 57, [16, 17, 24, 25, 26, 32, 34, 35, 37, 53, 54, 55, 56],
                        [27, 31, 36, 49, 51], {20: int, 22: int, 23: int}),
    "ChartOfCalculationTypes": (35, 63, [26, 29, 31, 35, 37, 39, 42, 53, 59, 60, 61, 62],
                                [24, 27, 38, 41, 55, 57], {25: int, 30: int}),
    "ChartOfCharacteristicTypes": (34, 59, [14, 16, 19, 20, 22, 24, 32, 34, 35, 37, 49, 55, 56, 57, 58],
                                   [25, 31, 36, 51, 53], {21: int, 23: int}),
    "CommandGroup": (3, 7, [], [], {2: (1, 2, 4, 8), 3: range(4)}),
    "CommonAttribute": (5, 15, [4, 5, 6, 10, 11, 12, 13, 14], [3]),
    "CommonCommand": (2, 2, [], []),
    "CommonForm": (4, 5, [4], []),
    "CommonModule": (12, 10, [2, 3, 4, 5, 6, 7, 9], [8]),
    "CommonPicture": (4, 4, [2, 3], []),
    "CommonTemplate": (4, 3, [], [], {2: range(10)}),
    "Constant": (16, 17, [7, 12, 15, 16], [6], {11: (0,)}),
    "Cube": (0, 27, [15, 16], []),
    "DataProcessor": (17, 12, [5, 6], []),
    "DefinedType": (0, 5, [], []),
    "DimensionTable": (0, 33, [16, 17, 24, 30], [27]),
    "Document": (40, 53, [11, 14, 15, 19, 21, 23, 25, 28, 31, 33, 34, 43, 44, 49, 50, 51, 52],
                 [20, 30, 46], {12: int, 13: range(5)}),
    "DocumentJournal": (26, 17, [5, 7], []),
    "DocumentNumerator": (3, 7, [2, 5, 6], [], {3: int, 4: range(5)}),
    "Enum": (20, 21, [6, 12, 20], [11]),
    "EventSubscription": (1, 6, [], []),
    "ExchangePlan": (37, 51, [13, 18, 23, 25, 26, 29, 39, 44, 45, 46, 47, 48],
                     [21, 22, 28, 41], {15: int, 16: (0,), 17: int, 49: (0,), 50: (1,)}),
    "ExternalDataSource": (2, 10, [], [9], {8: (0,)}),
    "FilterCriterion": (14, 13, [7], []),
    "Form": (13, 5, [2, 3], []),
    "FunctionalOption": (2, 5, [4], []),
    "FunctionalOptionsParameter": (0, 3, [], []),
    "HTTPService": (2, 5, [], [3], {4: int}),
    "InformationRegister": (33, 39, [19, 21, 22, 23, 25, 34, 35, 36, 37, 38], [20, 24], {18: range(7)}),
    "IntegrationService": (0, 5, [], []),
    "Interface": (7, 4, [1], [], {3: (1,)}),
    "Language": (0, 3, [], []),
    "Recalculation": (4, 9, [], [8]),
    "Report": (19, 18, [7, 11], []),
    "Role": (6, 5, [2, 3, 4], []),
    "ScheduledJob": (2, 10, [4, 5], [], {8: int, 9: int}),
    "Sequence": (6, 12, [10], [11]),
    "SessionParameter": (1, 2, [], []),
    "SettingsStorage": (2, 8, [], []),
    "Style": (3, 2, [], []),
    "StyleItem": (3, 4, [], [1]),
    "Subsystem": (22, 9, [2, 4, 8], []),
    "Table": (11, 52, [16, 20, 21, 22, 42, 43, 45], [40, 48, 51], {46: range(5)}),
    "Task": (33, 52, [2, 18, 20, 21, 24, 27, 31, 32, 43, 48, 49, 50, 51],
             [23, 33, 45], {19: int, 22: int}),
    "Template": (2, 3, [], [], {1: range(10)}),
    "WSReference": (2, 5, [], []),
    "WebService": (4, 8, [], [6], {7: int}),
    "WebSocketClient": (0, 11, [2, 7, 8, 10], [], {9: int}),
    "XDTOPackage": (1, 3, [], []),
}

# Standard-attribute markers in each owner's STANDARD_ATTRIBUTES.
STANDARD = {
    "AccountingRegister": (24, [2, 3, 4, 5, 9, 10, 30]),
    "AccumulationRegister": (21, [2, 3, 4, 5, 9]),
    "BusinessProcess": (30, [2, 3, 4, 5, 7, 8, 9]),
    "CalculationRegister": (28, [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13]),
    "Catalog": (45, [2, 3, 4, 5, 6, 7, 8, 10, 13]),
    "ChartOfAccounts": (38, [2, 4, 5, 6, 7, 8, 10, 11, 17, 28]),
    "ChartOfCalculationTypes": (43, [2, 3, 4, 5, 6, 8, 11]),
    "ChartOfCharacteristicTypes": (38, [2, 4, 5, 6, 7, 8, 9, 11, 14]),
    "Document": (32, [2, 3, 4, 5, 7]),
    "DocumentJournal": (12, [2, 4, 7, 100, 101, 60003]),
    "Enum": (18, [2, 3]),
    "ExchangePlan": (30, [2, 3, 4, 6, 9, 10, 13, 14]),
    "InformationRegister": (26, [2, 3, 4, 5]),
    "Task": (34, [2, 3, 4, 5, 7, 8, 9, 10]),
}


# Path to the MdObject header within each descriptor body. Most simple
# descriptors have it immediately after the revision. Forms and commands
# have their own wrappers. AccountingRegister uses the normalized body.
HEADER_PATHS = {
    kind: path for path, kinds in [
        ((1, 1), "ChartOfCalculationTypes ExternalDataSource DimensionTable Table Cube SessionParameter SettingsStorage"),
        ((9, 1), "Catalog Document"),
        ((13, 1), "ChartOfCharacteristicTypes AccumulationRegister"),
        ((15, 1), "AccountingRegister ChartOfAccounts CalculationRegister InformationRegister"),
        ((3, 1), "DataProcessor DocumentJournal Report"),
        ((3,), "StyleItem DefinedType"),
        ((1, 1, 1), "Constant CommonAttribute"),
        ((12,), "ExchangePlan"),
        ((5, 1), "Enum FilterCriterion"),
        ((2,), "HTTPService WebService Interface Template WSReference"),
        ((7, 1), "Sequence Recalculation"),
        ((6,), "CommandGroup"),
    ] for kind in kinds.split()
}
EDS_FORMS = {
    "Table": {23: "DefaultChoiceForm", 24: "DefaultListForm", 25: "DefaultRecordForm", 26: "DefaultObjectForm"},
    "Cube": {17: "DefaultListForm", 18: "DefaultRecordForm"},
    "DimensionTable": {10: "DefaultChoiceForm", 11: "DefaultListForm", 12: "DefaultObjectForm"},
}

# Design-time object lists, field lists and input modes in DB owner revisions.
REFERENCES = {
    "BusinessProcess": ([15], [27, 43], 44),
    "Catalog": ([12, 32], [42, 54], 56),
    "ChartOfAccounts": ([18], [33, 50], 52),
    "ChartOfCalculationTypes": ([28, 36], [40, 56], 58),
    "ChartOfCharacteristicTypes": ([15], [33, 52], 54),
    "Document": ([22, 24], [29, 47], 48),
    "DocumentJournal": ([6], [], None),
    "ExchangePlan": ([24], [27, 42], 43),
    "Sequence": ([9], [], None),
    "Table": ([18, 49], [33, 50], 41),
    "Task": ([30], [28, 46], 47),
}


# Inline wrappers keyed by their collection class. The tuple after the
# AttributeBody is described by b (0/1), t (0..2), u (UUID), s (string),
# z (constant zero), n (wrapped nil), r (wrapped storage reference).
FEATURES = {
    "cf4abea7": (6, "ttbbbr"), "45e46cbc": (6, "tbbzn"),
    "31182525": (3, "ttbbzn"), "87c988de": (3, "tbbzn"),
    "6e65cbf5": (3, "tbbzn"), "8ddfb495": (3, "tbbzn"),
    "0dc22ad2": (4, "tbbzn"), "1a1b4fea": (4, "tbbzn"),
    "78bd1243": (6, "b"), "c70ca527": (6, "b"),
    "e97c0570": (4, "tubb"), "ec6bb5e5": (0, ""), "7e7123e0": (0, ""),
    "888744e1": (8, "tbb"), "5d24a9d1": (0, ""), "c339c860": (0, ""),
    "13134202": (8, "tbbbr"), "13134203": (10, "bbtbbbt"), "a2207540": (5, "tbbbn"),
    "35b63b9d": (6, "butbb"), "63405499": (2, "buub"), "9d28ee33": (3, "tbbn"),
    "b64d9a41": (5, "b"), "b64d9a42": (4, "tbbn"), "b64d9a43": (8, "btbb"),
    "702b33ad": (4, "b"), "1b304502": (3, "utbbn"), "b12fc850": (5, "bbutb"),
    "c7075688": (1, "sbb"), "7374aaf6": (27, ""), "cead2290": (0, "s"),
}
SECTIONS = {
    "Catalog": (2, 4), "Document": (2, 3), "ChartOfCharacteristicTypes": (1, 4),
    "Report": (0, 2), "DataProcessor": (0, 2),
}
INLINE = {
    "EnumValue": (0, 2, [], []),
    "Column": (4, 4, [], [3]),
    "Operation": (1, 7, [3, 4], [6]),
    "Parameter": (0, 5, [3], [4]),
    "URLTemplate": (0, 3, [], []),
    "Method": (0, 4, [], [], {2: (*range(17), 1000)}),
    "IntegrationServiceChannel": (1, 8, [6, 7], []),
    "Function": (0, 4, [2], []),
    "Command": (9, 13, [6, 10, 11], [12], {2: range(4), 4: (1,)}),
    "Sequence.Dimension": (0, 4, [], []),
    "Recalculation.Dimension": (1, 4, [], []),
    "BasicFeature": (27, 23, [2, 5, 7, 13, 17, 20, 22], [10, 12, 21]),
}


def shape(row, revision, arity):
    require(isinstance(row, list) and len(row) == arity and row[0] == str(revision),
            f"expected revision {revision}, {arity} fields, got {len(row)} fields")


def record(row, spec):
    revision, arity, flags, enums, *other = spec
    shape(row, revision, arity)
    checked = {0, *flags, *enums, *(other[0] if other else {})}
    for i, value in enumerate(row):
        if i not in checked and isinstance(value, str):
            require(not value.lstrip("-").isdigit(), f"unexpected numeric field {i}")
    for position in flags:
        require(row[position] in BOOL, f"boolean/enum at {position}")
    for position in enums:
        require(row[position] in TRI, f"enum at {position}")
    for position, domain in (other[0] if other else {}).items():
        value = int(row[position])
        require(domain is int or value in domain, f"enum {value} at {position}")


def counted(values, offset=1, stride=1):
    require(isinstance(values, list) and len(values) > offset
            and len(values) == offset + 1 + stride * int(values[offset]), "count mismatch")
    return values[offset + 1:]


def header(h):
    shape(h, 3, 9)
    require(h[1][:2] == ["1", "0"] and UUID.fullmatch(h[1][2]), "MdObject identity")
    require(h[2].startswith('"') and h[2] != '""' and h[4].startswith('"'), "MdObject strings")
    require(len(h[1]) == 3 and all(x.startswith('"') for x in counted(h[3], 0, 2)), "localized header")
    require(h[5:] == ["0", "0", NIL, "0"], "MdObject tail")
    return h[1][2]


def pattern(p):
    require(p[0] == '"Pattern"', "type pattern")
    for item in p[1:]:
        tag = item[0]
        require(tag in ('"B"', '"S"', '"N"', '"D"', '"L"', '"R"', '"#"'), "unknown type tag")
        if tag == '"#"':
            require(len(item) == 2 and UUID.fullmatch(item[1]), "type UUID")
        elif tag in ('"B"', '"L"'):
            require(len(item) == 1, "simple type arity")
        elif tag in ('"S"', '"N"', '"R"'):
            require(len(item) in (1, 4 if tag == '"N"' else 3), "qualifier arity")
            require(all(x.isdecimal() for x in item[1:]), "type qualifier")
        else:
            require(len(item) == 1 or len(item) == 2 and item[1] in ('"D"', '"T"'), "date part")


def typed(v):
    tag = v[0]
    if tag == '"#"':
        require(len(v) == 3 and v[1] == "5c14e26f-099b-4d37-84a6-b433d87400da",
                "typed value class outside measured design-time refs")
        shape(v[2], 0, 3)
        require(all(UUID.fullmatch(x) for x in v[2][1:]), "design-time reference pair")
    elif tag == '"B"':
        require(len(v) == 2 and v[1] in BOOL, "typed boolean")
    elif tag == '"S"':
        require(len(v) == 2 and v[1].startswith('"'), "typed string")
    else:
        require(v == ['"U"'], "unmeasured typed value")


def segments(items):
    for item in items:
        require(len(item) == 1 and int(item[0]) < 0 or
                len(item) == 2 and item[0] == "0" and UUID.fullmatch(item[1]), "field segment")


def choices(links, link, params):
    require(link[0] == "3" and len(link) == 3 + int(link[1]), "LinkByType")
    segments(link[2:-1])
    require(links[0] == "5006", "ChoiceParameterLinks")
    pos = 2
    for _ in range(int(links[1])):
        n = int(links[pos + 1])
        require(links[pos].startswith('"') and links[pos + n + 2] in BOOL, "choice link")
        segments(links[pos + 2:pos + 2 + n])
        pos += n + 3
    require(len(links) == pos, "choice link count")
    for v in counted(params, 1, 2)[1::2]:
        typed(v)


def feature(body):
    record(body, INLINE["BasicFeature"])
    shape(body[1], 2, 3)
    header(body[1][1])
    pattern(body[1][2])
    for i in (8, 9, 19):
        typed(body[i])
    choices(body[14], body[15], body[16])


def standard(values, codes):
    if values in (["0"], ["1", ["0"]]):
        return
    shape(values, 1, 2)
    entries = counted(values[1], 1, 3)
    for marker, cls, bag in zip(entries[::3], entries[1::3], entries[2::3]):
        require(len(marker) == 1 and -int(marker[0]) in codes, "standard attribute code")
        require(cls == "510405d3-2a0c-4fea-960a-7fee59b32f9b", "standard attribute class")
        shape(bag, 14, 52)
        pairs = counted(bag, 1, 2)
        require(set(pairs[::2]) == BAG_KEYS.keys(), "standard attribute keys")
        props = {BAG_KEYS[key]: v for key, v in zip(pairs[::2], pairs[1::2])}
        for k in ("PASSWORD_MODE", "MARK_NEGATIVES", "MULTI_LINE", "EXTENDED_EDIT",
                  "FILL_FROM_FILLING_VALUE"):
            require(props[k][1] in BOOL, k)
        for k in ("CREATE_ON_INPUT", "QUICK_CHOICE", "TYPE_REDUCTION_MODE", "FULL_TEXT_SEARCH", "DATA_HISTORY"):
            require(props[k][2][1] in (BOOL if k in ("FULL_TEXT_SEARCH", "DATA_HISTORY") else TRI), k)
        for k in ("FILL_CHECKING", "CHOICE_HISTORY_ON_INPUT"):
            require(props[k][2] in BOOL, k)
        for k in ("MIN_VALUE", "MAX_VALUE", "FILL_VALUE"):
            typed(props[k])
        choices(props["CHOICE_PARAMETER_LINKS"][2], props["LINK_BY_TYPE"][2], props["CHOICE_PARAMETERS"][2])


def picture(p):
    shape(p, 4, 9)
    require(p[1] in BOOL and p[6] in BOOL and p[7:] == ["0", '""'], "picture flags")
    require(p[2] in (["0"], ["-1"], ["-10"], ["-11"])
            or len(p[2]) == 2 and p[2][0] == "0" and UUID.fullmatch(p[2][1]), "picture source")


def command(body):
    if len(body) == 4:
        require(body[:3] == ["0"] * 3, "command wrapper")
        body = body[3]
    shape(body, 1, 3)
    shape(body[1], 2, 3)
    d = body[2]
    record(d, INLINE["Command"])
    require(header(d[9]) == body[1][1], "command identity")
    picture(d[1])
    pattern(d[8])
    shape(d[5], 0, 3)
    require(int(d[5][1]) in (0, 8, 9, 13, 27, *range(32, 41), 45, 46, *range(48, 58),
                             *range(65, 91), *range(96, 108), *range(109, 124)), "shortcut")
    shape(d[7], 1, 2)
    require(UUID.fullmatch(d[7][1]), "command group")
    return body[1][1]


def references(kind, body):
    objects, fields, modes = REFERENCES[kind]
    for i in objects:
        require(body[i][0] == "0", f"object list {i}")
        for ref in counted(body[i]):
            require(ref[:2] == ['"#"', "157fa490-4ce9-11d4-9415-008048da11f9"] and len(ref) == 3,
                    f"object reference {i}")
            shape(ref[2], 1, 2)
            require(UUID.fullmatch(ref[2][1]), "reference UUID")
    for i in fields:
        shape(body[i], 1, 2)
        require(body[i][1][0] == "0", f"field list {i}")
        for ref in counted(body[i][1]):
            require(ref[:2] == ['"#"', "60ea359f-3a6e-48bb-8e71-d2a457572918"] and len(ref) == 3,
                    f"field reference {i}")
            if ref[2] != ["0"]:
                segments([ref[2]])
    if modes is not None:
        search, full, choice = body[modes]
        require(search in ("1", "2") and choice in BOOL and full in ("1", "2"), "input modes")
        require(kind != "Table" or full == "2", "table search mode marker")


def standard_sections(kind, body):
    if kind == "ChartOfAccounts":
        value, markers, codes = body[39], (-12,), (12, 13, 14, 15)
    else:
        value, markers, codes = body[44], (-30, -20, -10), (100, 101, 102)
    if value == ["0"]:
        return
    shape(value, 1, 2)
    entries = counted(value[1], 1, 2)
    require(value[1][0] == "0" and entries, "standard section table")
    for code, section in zip(entries[::2], entries[1::2]):
        require(int(code) in markers, "standard section code")
        shape(section, 3, 7)
        require(section[3] in BOOL and section[4] == "0", "standard section flags")
        standard(["1", section[5]], codes)


BORDERS = dict(enumerate(("WithoutBorder", "Single", "Embossed", "Indented",
                          "Underline", "DoubleUnderline", "Rounded", "Overline")))
BORDERS[200] = "Double"
TEMPLATES = ("SpreadsheetDocument", "BinaryData", "ActiveDocument", "HTMLDocument",
             "TextDocument", "GeographicalSchema", "DataCompositionSchema",
             "DataCompositionAppearanceTemplate", "GraphicalSchema", "AddIn")


def style(row, props, stats, baseline):
    # Declared Type and the Value's class are independent.
    require(props.findtext("{*}Type") == ("Color", "Font", "Border")[int(row[1])], "style Type")
    stats["Declared " + props.findtext("{*}Type")] += 1
    value = props.find("{*}Value")
    typed_value = row[2]
    require(typed_value[0] == '"#"', "style value marker")
    kind = {
        "9cd510c7-abfc-11d4-9434-004095e12fc7": "Color",
        "9cd510c8-abfc-11d4-9434-004095e12fc7": "Font",
        "4d10ca00-111a-4d43-9c96-92cd773716de": "Border",
    }.get(typed_value[1])
    require(kind and value.get("{http://www.w3.org/2001/XMLSchema-instance}type") == "v8ui:" + kind,
            "style value type")
    p = typed_value[3]
    if kind == "Color":
        shape(p, 3, 3)
        require(len(typed_value) == 4 and typed_value[2] == "2" and len(p[2]) == 1, "color wrapper")
        space, code = p[1], int(p[2][0])
        stats["Color." + space] += 1
        if space == "0":
            spelling = "#" + code.to_bytes(3, "little").hex().upper()
        elif space == "1":
            spelling = "win:" + WINDOWS[code]
        elif space == "2":
            spelling = "web:" + WEB[code]
        else:
            require(space == "4" and code == 0, "unmeasured color space/code")
            spelling = "auto"
        require(value.text == spelling, f"space {space} code {code} spelling")
        require(not baseline or space != "4", "style_codec::decode_color_brace space 4 code 0")
        return
    stats[kind] += 1
    require(typed_value[2] == "1" and typed_value[4:] == ["0"], "font/border wrapper")
    if kind == "Border":
        shape(p, 3, 7)
        require(BORDERS[int(p[3])] == value.findtext("{*}style") and p[4] == value.get("width"),
                "border code or width")
        require(p[1:3] == ["0", ["0"]] and p[5:] == ["0", "48312c09-257f-4b29-b280-284dd89efc1e"],
                "border payload")
    else:
        name = value.get("kind")
        require(p[0] == "7" and p[-2:] == ["1", "100"], "font version or tail")
        if name == "Absolute":
            shape(p, 7, 19)
            require(p[1:3] == ["0", "575"] and p[7] in ("400", "700")
                    and all(x in BOOL for x in p[8:11]) and p[16][1:-1] == value.get("faceName")
                    and int(p[3]) == 10 * int(value.get("height")) and p[-1] == value.get("scale"),
                    "absolute font")
        else:
            expected = {
                "WindowsFont": (["1", "0", ["0"]], "sys:DefaultGUIFont"),
                "StyleItem": (["2", "0", ["-20"]], "style:TextFont"),
                "AutoFont": (["3", "0"], None),
            }
            require((p[1:-2], value.get("ref")) == expected[name], "font reference")


def configuration(row, roster):
    shape(row, 2, 11)
    require(row[2] == "7", "configuration section count")
    sections = (
        "9cd510cd-abfc-11d4-9434-004095e12fc7", "9fcd25a0-4822-11d4-9414-008048da11f9",
        "e3687481-0a87-462c-a166-9f34594f9bba", "9de14907-ec23-4a07-96f0-85521cb6b53b",
        "51f2d5d8-ea4d-4064-8892-82951750031e", "e68182ea-4237-4383-967f-90c1e3370bc7",
        "fb282519-d103-4dd3-bc12-cb271d631dfc",
    )
    for number, (cls, section) in enumerate(row[3:10]):
        require(cls == sections[number], "configuration section class")
        if number == 1:
            shape(section, 6, 2)
            section = section[1]
        require(section[0] == "1", "section wrapper")
        for collection in counted(section, 2):
            kind = ROOTS[collection[0]]
            for key in counted(collection):
                require(key not in roster, "duplicate configuration member")
                roster[key] = kind
    p = row[3][1][1]
    shape(p, 68, 61)
    header(p[1][1])
    require(p[26] == p[43] == "80327", "configuration compatibility")
    for i in (11, 34, 35, 46, 47, 48, 50, 55):
        require(p[i] == NIL, f"configuration reserved UUID {i}")
    for i in (18, 20, 52):
        require(p[i] == ["0", "0"], f"configuration empty list {i}")
    require(p[42] == p[56] == '""' and p[44:46] == ["1", "0"] and p[49] == p[58] == "1"
            and p[54] == ["0"], "configuration constants")
    require(p[53][:2] == ["2", "38"] and p[53][-1] == "0", "mobile functionality table")
    for i, pair in zip((*range(28), *range(32, 42)), p[53][2:-1], strict=True):
        require(len(pair) == 2 and pair[0] == str(i) and pair[1] in BOOL, "mobile flag")


def form(record_body):
    if record_body[0] == "1":
        shape(record_body, 1, 2)
        record_body = record_body[1]
        shape(record_body, 0, 3)
        counted(record_body[2], 0, 2)
        record_body = record_body[1]
    elif record_body[0] == "0":
        shape(record_body, 0, 2)
        record_body = record_body[1]
    record(record_body, OWNERS["Form"])
    identity = header(record_body[1])
    for item in counted(record_body[4], 0):
        require(item[:2] == ['"#"', "1708fdaa-cbce-4289-b373-07a5a74bee91"]
                and len(item) == 3 and item[2] in ("1", "2"), "form purpose")
    return identity


class Audit:
    def __init__(self, root, baseline):
        self.directory = root
        self.native = root / "native"
        self.baseline = baseline
        dump = ET.parse(self.native / "ConfigDumpInfo.xml").getroot()
        require(dump.get("version") == "2.20", "expected Designer 2.20")
        self.names = {x.get("id"): x.get("name") for x in dump.iter() if x.get("id")}
        self.index, self.read = archive(root / "sample.cf")
        self.roster = {}
        self.eds_forms = set()
        self.issues = Counter()
        self.stats = Counter()
        self.kinds = Counter()
        self.inline = Counter()

    def native_object(self, key):
        folders = {"ChartOfAccounts": "ChartsOfAccounts", "ChartOfCalculationTypes": "ChartsOfCalculationTypes",
                   "ChartOfCharacteristicTypes": "ChartsOfCharacteristicTypes", "BusinessProcess": "BusinessProcesses"}
        path = self.native
        parts = self.names[key].split(".")
        for kind, name in zip(parts[::2], parts[1::2], strict=True):
            require(kind.isidentifier() and name.isidentifier(), "invalid metadata name")
            path = path / folders.get(kind, kind + "s") / name
        file = path.with_suffix(".xml")
        obj = ET.parse(file).getroot()[0]
        require(obj.get("uuid") == key, "native descriptor UUID")
        return file, obj

    def storage(self, owner, cls, w):
        mode, ref = w[-2:]
        shape(ref, 1, 2)
        require(UUID.fullmatch(ref[1]) and (ref[1] == NIL or ref[1] in self.names), "storage UUID")
        item = w[1][1][1][1][2]
        props = self.storage_xml.pop(item)
        require(props.findtext("{*}BinaryDataStorageLocationUse") == ("DontUse" if mode == "1" else None),
                "storage use spelling")
        require(props.findtext("{*}BinaryDataStorageLocationUseField") ==
                (self.names[ref[1]] if ref[1] != NIL else None), "storage reference spelling")
        self.stats[owner + " storage tails"] += 1
        if mode == "0" and ref[1] == NIL:
            return
        self.stats["storage flag" if mode == "1" else "storage reference"] += 1
        if self.baseline and (cls == "cf4abea7" or ref[1] != NIL):
            kind = owner + (".Attribute" if cls == "cf4abea7" else ".Resource")
            self.issues[kind, "decode_attribute_item", "constant storage tail"] += 1

    def member(self, owner, cls, kind, item):
        self.inline[kind] += 1
        w = item[0]
        if cls in FEATURES:
            revision, layout = FEATURES[cls]
            shape(w, revision, len(layout) + 2)
            feature(w[1])
            for i, rule in enumerate(layout, 2):
                x = w[i]
                if rule == "r":
                    self.storage(owner, cls, w)
                elif rule == "u":
                    require(UUID.fullmatch(x), "attribute UUID")
                elif rule == "s":
                    require(x.startswith('"'), "attribute string")
                else:
                    require(x in {"b": BOOL, "t": TRI, "z": ("0",), "n": (["1", NIL],)}[rule],
                            f"wrapper {cls} field {i}")
        elif kind == "Command":
            shape(w, 0, 2)
            command(w[1])
        elif kind == "TabularSection":
            shape(w, *SECTIONS.get(owner, (1, 3)))
            shape(w[1], 11, 9)
            header(w[1][5][1])
            require(w[1][6] in BOOL, "tabular fill checking")
            if len(w) == 4:
                require(w[2] in TRI, "tabular use")
            if len(w) > 2:
                require(w[-1] in ("5", "9"), "line number length")
            if w[1][7] != ["0"]:
                standard(w[1][7], [10])
            if owner in ("Report", "DataProcessor"):
                kind = owner + "Section"
        else:
            record(w, INLINE[owner + ".Dimension" if kind == "Dimension" else kind])
            if kind == "Function":
                feature(w[1])
                shape(w[3], 0, 4)
            elif owner == "Sequence":
                shape(w[1], 2, 3)
                header(w[1][1])
                pattern(w[1][2])
            else:
                header(w[{"URLTemplate": 2, "Method": 3}.get(kind, 1)])
            if kind in ("Parameter", "Operation"):
                shape(w[2], 0, 3)
        self.collections(kind, item, 1)

    def collections(self, owner, row, offset):
        seen = set()
        for c in counted(row, offset):
            cls = c[0]
            kind = CHILDREN[cls]
            require(cls not in seen, "duplicate collection")
            seen.add(cls)
            for item in counted(c):
                if isinstance(item, list):
                    self.member(owner, cls[:8], kind, item)
                else:
                    require(kind in ("Form", "Template", "Recalculation", "Table", "Cube",
                                     "DimensionTable", "Subsystem"), "expected inline child")
                    require(item not in self.roster, "duplicate owned descriptor")
                    self.roster[item] = kind
                    if owner in EDS_FORMS and kind == "Form":
                        self.eds_forms.add(item)
        require({x[:8] for x in seen} == set(COLLECTIONS.get(owner, "").split()),
                f"{owner} collection classes")

    def descriptor(self, kind, key, row):
        require(row[0] == "1", "row tag")
        body = row[1]
        if kind == "AccountingRegister" and body[0] == "22":
            shape(body, 22, 31)
            require(body[1] == "22", "second accounting tag")
            body = ["21", *body[2:]]
        if kind == "Form":
            require(form(body) == key, "form identity")
        else:
            record(body, OWNERS[kind])
            if kind not in ("CommonForm", "CommonCommand"):
                h = body
                for i in HEADER_PATHS.get(kind, (1,)):
                    h = h[i]
                require(header(h) == key, "descriptor identity")
        if kind in ("Catalog", "InformationRegister"):
            _, obj = self.native_object(key)
            child = "Attribute" if kind == "Catalog" else "Resource"
            self.storage_xml = {x.get("uuid"): x.find("{*}Properties")
                                for x in obj.findall("{*}ChildObjects/{*}" + child)}
        if kind in EDS_FORMS:
            _, obj = self.native_object(key)
            props = obj.find("{*}Properties")
            for i, prop in EDS_FORMS[kind].items():
                target = body[i]
                text = props.findtext("{*}" + prop)
                require((not text and target == NIL) or (text and text == self.names.get(target)),
                        "default form reference")
                if text:
                    family = text.split(".")[-2]
                    require(family in ("Form", "CommonForm"), "non-form target")
                    self.stats[kind + "." + family] += 1
        if kind in STANDARD:
            index, codes = STANDARD[kind]
            standard(body[index], codes)
        if kind in ("CommonAttribute", "Constant"):
            feature(body[1])
        if kind == "CommonAttribute":
            entries = counted(body[2], 1, 2)
            require(body[2][0] == "3", "common attribute content")
            for x in entries[1::2]:
                shape(x, 2, 3)
                require(x[1] in TRI, "content use")
            for ref in body[7:10]:
                shape(ref, 1, 2)
        if kind in ("EventSubscription", "DefinedType", "ChartOfCharacteristicTypes"):
            pattern(body[{"EventSubscription": 2, "DefinedType": 4, "ChartOfCharacteristicTypes": 18}[kind]])
        if kind in ("SessionParameter", "FilterCriterion"):
            typed_header = body[1 if kind == "SessionParameter" else 5]
            shape(typed_header, 2, 3)
            header(typed_header[1])
            pattern(typed_header[2])
        if kind == "CommonForm":
            require(form(body[1]) == key, "common form identity")
        if kind == "CommonCommand":
            require(command(body[1]) == key, "common command identity")
        if kind in ("CommandGroup", "Bot", "Subsystem"):
            picture(body[{"CommandGroup": 1, "Bot": 3, "Subsystem": 5}[kind]])
        if kind == "WebSocketClient":
            counted(body[6], 0, 2)
        if kind == "WSReference":
            require(body[1][1:] == ["0"], "WSReference location suffix")
        if kind == "Table":
            typed(body[39])
            shape(body[44], 0, 4)
        if kind == "DimensionTable":
            typed(body[29])
            require(body[22] == body[25] == ["0", ["0"]], "dimension table constants")
            for field in body[31:]:
                self.member(kind, "c7075688", "Field", field)
        if kind in REFERENCES:
            references(kind, body)
        if kind == "ExchangePlan":
            require(UUID.fullmatch(body[11]), "exchange node UUID")
        if kind in ("ChartOfAccounts", "ChartOfCalculationTypes"):
            standard_sections(kind, body)
        if kind == "AccountingRegister" and body[24] == ["1", ["1", "0"]]:
            require(row[1][0] == "21" and body[18] == NIL and body[20] == body[29] == "0",
                    "unmeasured empty accounting attribute set")
        if kind in ("Template", "CommonTemplate", "StyleItem"):
            file, obj = self.native_object(key)
            props = obj.find("{*}Properties")
            if kind == "StyleItem":
                style(body, props, self.stats, self.baseline)
            else:
                code = int(body[1 if kind == "Template" else 2])
                require(props.findtext("{*}TemplateType") == TEMPLATES[code], "template enum")
                if code == 2:
                    self.stats[kind + ".ActiveDocument"] += 1
                    source = self.directory / "src" / file.relative_to(self.native)
                    require(source.is_file() and not source.with_suffix("").exists()
                            and not file.with_suffix("").exists()
                            and not any(k.startswith(key + ".") for k in self.index),
                            "ActiveDocument body")
        self.collections(kind, row, 2)
        if kind in ("Catalog", "InformationRegister"):
            require(not self.storage_xml, "missing attribute or resource")

    def run(self, verbose):
        pointer = parse(self.read("root"))
        shape(pointer, 2, 3)
        root_key = pointer[1]
        configuration(parse(self.read(root_key)), self.roster)
        self.kinds["Configuration"] += 1
        keys = {k for k in self.index if UUID.fullmatch(k)} - {root_key}
        for key in sorted(keys):
            kind = self.names.get(key, "unknown.unknown").split(".")[-2]
            self.kinds[kind] += 1
            try:
                self.descriptor(kind, key, parse(self.read(key)))
            except (ValueError, IndexError, KeyError, TypeError, AttributeError, OverflowError, OSError) as exc:
                detail = str(exc) if isinstance(exc, (ValueError, IndexError)) else "invalid descriptor or lookup"
                self.issues[kind, type(exc).__name__, detail] += 1
        for key in self.eds_forms & keys:
            if parse(self.read(key))[1][0] != "13":
                self.issues["Form", "ExternalDataSource", "unexpected wrapper"] += 1
            else:
                self.stats["EDS bare Form"] += 1
        for key in keys | self.roster.keys():
            if key not in keys or key not in self.roster or self.names.get(key, "unknown.unknown").split(".")[-2] != self.roster[key]:
                self.issues["Configuration", "roster", "missing or mismatched descriptor"] += 1
        print(f"{self.kinds.total()} descriptors in {len(self.kinds)} kinds, "
              f"{self.inline.total()} inline items in {len(self.inline)} kinds (including hidden fields)")
        if verbose:
            print("Descriptors", dict(sorted(self.kinds.items())))
            print("Inline", dict(sorted(self.inline.items())))
        print(dict(sorted(self.stats.items())))
        for issue, count in sorted(self.issues.items()):
            print(count, *issue)
        print("Findings:", self.issues.total())
        return int(bool(self.issues))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--baseline", action="store_true", help="also check the pre-fix color and storage guards")
    parser.add_argument("--verbose", action="store_true", help="print the full kind census")
    args = parser.parse_args()
    raise SystemExit(Audit(args.directory, args.baseline).run(args.verbose))
