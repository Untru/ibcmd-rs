#!/usr/bin/env python3
"""Clean-room differential form oracle for 1C:Enterprise managed forms (#1622).

Measures managed-form storage layouts (.0 brace trees), container/sub-bag
revisions, property slot paths, defaults, XML omission rules, canonical XML
tag ordering, and cross-version deltas strictly by feeding synthetic Designer
XML probes into native `ibcmd.exe` and diffing the saved `.cf` bodies and
exported `Form.xml` outputs.

Inputs are strictly clean-room:
  - `crates/ibcmd-schema/data/edt-2025.2.3-feature-semantics.json` (`model/Form.xcore`)
  - Optional clean-room enum literal map (derived from `model/Form.xcore` via EDT)
  - Synthetic minimal Designer XML configurations imported/saved/exported by `ibcmd.exe`

Outputs contain zero absolute filesystem paths and zero proprietary source bytes,
passing `tools/validate-edt-corpus.ps1`.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import uuid
import xml.etree.ElementTree as ET
import zlib
from collections import OrderedDict
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any


# ---------------------------------------------------------------------------
# 1. V8 Container (.cf) Reader (Format 15 & Format 16)
# ---------------------------------------------------------------------------

FORMAT15_SENTINEL = 0x7FFFFFFF
FORMAT16_BASE_OFFSET = 0x1359
FORMAT16_SENTINEL = 0xFFFFFFFFFFFFFFFF


def _read_v8_chain_32(buf: bytes, start_off: int) -> bytes:
    chunks: list[bytes] = []
    total: int | None = None
    off = start_off
    while off != FORMAT15_SENTINEL and off + 31 <= len(buf):
        hdr = buf[off : off + 31]
        if not (hdr.startswith(b"\r\n") and hdr.endswith(b"\r\n")):
            break
        parts = hdr.strip().split()
        doc_size = int(parts[0], 16)
        page_size = int(parts[1], 16)
        next_addr = int(parts[2], 16)
        if total is None:
            total = doc_size
        chunks.append(buf[off + 31 : off + 31 + page_size])
        off = next_addr
    raw = b"".join(chunks)
    return raw[:total] if total is not None else raw


def _read_v8_chain_64(buf: bytes, base: int, rel_off: int) -> bytes:
    chunks: list[bytes] = []
    total: int | None = None
    off = rel_off
    while off != FORMAT16_SENTINEL and base + off + 55 <= len(buf):
        abs_off = base + off
        hdr = buf[abs_off : abs_off + 55]
        if not (hdr.startswith(b"\r\n") and hdr.endswith(b"\r\n")):
            break
        parts = hdr.strip().split()
        doc_size = int(parts[0], 16)
        page_size = int(parts[1], 16)
        next_addr = int(parts[2], 16)
        if total is None:
            total = doc_size
        chunks.append(buf[abs_off + 55 : abs_off + 55 + page_size])
        off = next_addr
    raw = b"".join(chunks)
    return raw[:total] if total is not None else raw


def read_cf_members(cf_path: str | Path) -> dict[str, bytes]:
    """Read all members from a `.cf` file (supports Format 16 and Format 15)."""
    buf = Path(cf_path).read_bytes()
    members: dict[str, bytes] = {}

    # Detect Format 16 primary container at offset 0x1359 (20-byte header + 55-byte block header)
    if (
        len(buf) > FORMAT16_BASE_OFFSET + 20 + 55
        and buf[FORMAT16_BASE_OFFSET + 20 : FORMAT16_BASE_OFFSET + 22] == b"\r\n"
        and buf[FORMAT16_BASE_OFFSET + 20 + 53 : FORMAT16_BASE_OFFSET + 20 + 55] == b"\r\n"
    ):
        toc = _read_v8_chain_64(buf, FORMAT16_BASE_OFFSET, 20)
        for i in range(0, len(toc) - 23, 24):
            ha, da, marker = struct.unpack_from("<QQQ", toc, i)
            if marker != FORMAT16_SENTINEL:
                break
            hdr_bytes = _read_v8_chain_64(buf, FORMAT16_BASE_OFFSET, ha)
            name = hdr_bytes[20:].decode("utf-16le", "ignore").rstrip("\x00")
            if da == FORMAT16_SENTINEL:
                members[name] = b""
            else:
                members[name] = _read_v8_chain_64(buf, FORMAT16_BASE_OFFSET, da)
        return members

    # Fallback: Format 15 container at offset 0
    toc = _read_v8_chain_32(buf, 16)
    for i in range(0, len(toc) - 11, 12):
        ha, da, marker = struct.unpack_from("<III", toc, i)
        if marker != FORMAT15_SENTINEL:
            break
        hdr_bytes = _read_v8_chain_32(buf, ha)
        name = hdr_bytes[20:].decode("utf-16le", "ignore").rstrip("\x00")
        if da == FORMAT15_SENTINEL:
            members[name] = b""
        else:
            members[name] = _read_v8_chain_32(buf, da)
    return members


def decode_cf_text_member(raw: bytes) -> str:
    """Decompress a raw-deflated (or plain UTF-8) `.cf` member into text.

    Handles both direct text form blobs and nested V8 containers holding a `form` entry.
    """
    if not raw:
        return ""
    try:
        dec = zlib.decompress(raw, -15)
    except zlib.error:
        dec = raw
    # Check if `dec` is itself a nested Format 15 V8 container (`\xff\xff\xff\x7f` header)
    if len(dec) > 47 and dec[:4] == b"\xff\xff\xff\x7f" and dec[16:18] == b"\r\n":
        toc = _read_v8_chain_32(dec, 16)
        for i in range(0, len(toc) - 11, 12):
            ha, da, marker = struct.unpack_from("<III", toc, i)
            if marker != FORMAT15_SENTINEL:
                break
            nm = _read_v8_chain_32(dec, ha)[20:].decode("utf-16le", "ignore").rstrip("\x00")
            if nm.lower() == "form" and da != FORMAT15_SENTINEL:
                inner = _read_v8_chain_32(dec, da)
                try:
                    inner = zlib.decompress(inner, -15)
                except zlib.error:
                    pass
                return inner.decode("utf-8-sig", errors="replace")
    return dec.decode("utf-8-sig", errors="replace")


# ---------------------------------------------------------------------------
# 2. 1C Brace AST Parser & Structural Differ
# ---------------------------------------------------------------------------

@dataclass(frozen=True)
class BraceString:
    value: str

    def to_compact(self) -> str:
        return json.dumps(self.value, ensure_ascii=False)


def parse_brace_ast(text: str) -> Any:
    """Parse 1C brace serialization text into nested Python lists, str atoms, and BraceString."""
    n = len(text)
    pos = 0

    def skip_ws() -> None:
        nonlocal pos
        while pos < n and text[pos] in " \t\r\n\ufeff":
            pos += 1

    def parse_val() -> Any:
        nonlocal pos
        skip_ws()
        if pos >= n:
            return ""
        ch = text[pos]
        if ch == "{":
            pos += 1
            items: list[Any] = []
            skip_ws()
            if pos < n and text[pos] == "}":
                pos += 1
                return items
            while pos < n:
                items.append(parse_val())
                skip_ws()
                if pos < n and text[pos] == ",":
                    pos += 1
                    continue
                if pos < n and text[pos] == "}":
                    pos += 1
                    break
                break
            return items
        if ch == '"':
            pos += 1
            out: list[str] = []
            while pos < n:
                c = text[pos]
                if c == '"':
                    if pos + 1 < n and text[pos + 1] == '"':
                        out.append('"')
                        pos += 2
                        continue
                    pos += 1
                    break
                out.append(c)
                pos += 1
            return BraceString("".join(out))
        start = pos
        while pos < n and text[pos] not in ",}":
            pos += 1
        return text[start:pos].strip()

    return parse_val()


def compact_ast(node: Any, max_len: int = 120) -> str:
    if isinstance(node, BraceString):
        s = node.to_compact()
    elif isinstance(node, list):
        inner = ",".join(compact_ast(x, max_len=40) for x in node[:10])
        if len(node) > 10:
            inner += f",...(+{len(node)-10})"
        s = "{" + inner + "}"
    else:
        s = str(node)
    return s if len(s) <= max_len else s[: max_len - 3] + "..."


UUID_RE = re.compile(r"^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$")


def find_element_by_name(ast: Any, target_name: str) -> tuple[str | None, list[Any]] | None:
    """Locate a child element node carrying `BraceString(target_name)` and its preceding CLSID GUID."""
    if not isinstance(ast, list):
        return None
    for idx, child in enumerate(ast):
        if isinstance(child, list):
            # Check if target_name appears directly at top level of `child` (typical slot 3..8)
            for item in child[:14]:
                if isinstance(item, BraceString) and item.value == target_name:
                    clsid = None
                    if idx > 0 and isinstance(ast[idx - 1], str) and UUID_RE.match(ast[idx - 1]):
                        clsid = ast[idx - 1].lower()
                    return (clsid, child)
            found = find_element_by_name(child, target_name)
            if found is not None:
                return found
    return None


def find_subbag_info(elem_node: list[Any]) -> dict[str, Any] | None:
    """Heuristically identify the polymorphic `*Data` (ExtInfo) sub-bag inside an element node.

    In 1C managed forms, Field/Group/Decoration/Addition store a polymorphic
    options sub-bag as a nested list starting with an integer revision (usually
    at slot 4..10 or after a `1` presence marker). We inspect both direct nested
    lists and `[..., '1', [...]]` pairs.
    """
    candidates: list[dict[str, Any]] = []
    for idx, item in enumerate(elem_node):
        if idx == 0:
            continue
        if isinstance(item, list) and len(item) >= 2 and isinstance(item[0], str) and item[0].isdigit():
            # Skip CompositeID `{id, uuid}` and LocalString `{0}`/`{1,...}` and event blocks
            if len(item) == 2 and isinstance(item[1], str) and UUID_RE.match(item[1]):
                continue
            if idx > 0 and elem_node[idx - 1] == "1":
                candidates.append({
                    "slot": idx,
                    "preceded_by_flag": True,
                    "rev": int(item[0]),
                    "len": len(item),
                })
    # Return first flagged sub-bag (for Field/Group/Decoration/Addition this is the *Data bag)
    return candidates[0] if candidates else None


def diff_ast(ctrl: Any, probe: Any, prefix: str = "") -> list[dict[str, Any]]:
    """Compute minimal structural diff entries between control AST and probe AST."""
    diffs: list[dict[str, Any]] = []

    if type(ctrl) is not type(probe):
        diffs.append({
            "path": prefix or "root",
            "control": compact_ast(ctrl),
            "probe": compact_ast(probe),
        })
        return diffs

    if isinstance(ctrl, BraceString):
        if ctrl.value != probe.value:
            diffs.append({
                "path": prefix or "root",
                "control": ctrl.to_compact(),
                "probe": probe.to_compact(),
            })
        return diffs

    if isinstance(ctrl, list):
        if len(ctrl) != len(probe):
            diffs.append({
                "path": f"{prefix}.len" if prefix else "len",
                "control": str(len(ctrl)),
                "probe": str(len(probe)),
            })
            min_len = min(len(ctrl), len(probe))
            for i in range(min_len):
                if ctrl[i] != probe[i]:
                    if (
                        isinstance(ctrl[i], str)
                        and isinstance(probe[i], str)
                        and UUID_RE.match(ctrl[i])
                        and UUID_RE.match(probe[i])
                    ):
                        continue
                    diffs.extend(diff_ast(ctrl[i], probe[i], f"{prefix}[{i}]"))
            if len(probe) > len(ctrl):
                for i in range(min_len, len(probe)):
                    diffs.append({
                        "path": f"{prefix}[{i}]",
                        "control": "<absent>",
                        "probe": compact_ast(probe[i]),
                    })
            elif len(ctrl) > len(probe):
                for i in range(min_len, len(ctrl)):
                    diffs.append({
                        "path": f"{prefix}[{i}]",
                        "control": compact_ast(ctrl[i]),
                        "probe": "<absent>",
                    })
            return diffs

        for i, (c_item, p_item) in enumerate(zip(ctrl, probe)):
            if c_item != p_item:
                # Ignore synthetic UUID changes (randomly generated per form/attribute)
                if (
                    isinstance(c_item, str)
                    and isinstance(p_item, str)
                    and UUID_RE.match(c_item)
                    and UUID_RE.match(p_item)
                ):
                    continue
                child_prefix = f"{prefix}[{i}]"
                diffs.extend(diff_ast(c_item, p_item, child_prefix))
        return diffs

    if ctrl != probe:
        # Ignore pure UUID differences
        if isinstance(ctrl, str) and isinstance(probe, str) and UUID_RE.match(ctrl) and UUID_RE.match(probe):
            return diffs
        diffs.append({
            "path": prefix or "root",
            "control": str(ctrl),
            "probe": str(probe),
        })
    return diffs


# ---------------------------------------------------------------------------
# 3. Clean-Room Designer XML Templates & Platform Profiles
# ---------------------------------------------------------------------------

@dataclass(frozen=True)
class PlatformProfile:
    version: str
    ibcmd_path: str
    xml_version: str
    compat_mode: str
    is_v85: bool


DEFAULT_PLATFORMS = [
    PlatformProfile("8.3.27.2214", r"C:\Program Files\1cv8\8.3.27.2214\bin\ibcmd.exe", "2.20", "Version8_3_27", False),
    PlatformProfile("8.5.1.1150", r"C:\Program Files\1cv8\8.5.1.1150\bin\ibcmd.exe", "2.21", "Version8_5_1", True),
    PlatformProfile("8.5.4.2072", r"C:\Program Files\1cv8\8.5.4.2072\bin\ibcmd.exe", "2.21", "Version8_5_4", True),
]

FORM_NS_HEADER = (
    'xmlns="http://v8.1c.ru/8.3/xcf/logform" '
    'xmlns:app="http://v8.1c.ru/8.2/managed-application/core" '
    'xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" '
    'xmlns:dcscor="http://v8.1c.ru/8.1/data-composition-system/core" '
    'xmlns:dcssch="http://v8.1c.ru/8.1/data-composition-system/schema" '
    'xmlns:dcsset="http://v8.1c.ru/8.1/data-composition-system/settings" '
    'xmlns:ent="http://v8.1c.ru/8.1/data/enterprise" '
    'xmlns:lf="http://v8.1c.ru/8.2/managed-application/logform" '
    'xmlns:pal="http://v8.1c.ru/8.1/data/ui/colors/palette" '
    'xmlns:style="http://v8.1c.ru/8.1/data/ui/style" '
    'xmlns:sys="http://v8.1c.ru/8.1/data/ui/fonts/system" '
    'xmlns:v8="http://v8.1c.ru/8.1/data/core" '
    'xmlns:v8ui="http://v8.1c.ru/8.1/data/ui" '
    'xmlns:web="http://v8.1c.ru/8.1/data/ui/colors/web" '
    'xmlns:win="http://v8.1c.ru/8.1/data/ui/colors/windows" '
    'xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" '
    'xmlns:xs="http://www.w3.org/2001/XMLSchema" '
    'xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"'
)


def sha256_file(path: str | Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 16), b""):
            h.update(chunk)
    return h.hexdigest()


def sha256_text(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def sanitize_error(msg: str) -> str:
    """Strip any local filesystem paths from platform stderr messages."""
    lines = []
    for line in msg.splitlines():
        s = line.strip()
        if not s:
            continue
        # Remove Windows/Unix paths and file:// URIs
        s = re.sub(r"file://[^\s]+", "<uri>", s)
        s = re.sub(r"[A-Za-z]:\\[^\s'\"]+", "<path>", s)
        s = re.sub(r"[A-Za-z]:/[^\s'\"]+", "<path>", s)
        s = re.sub(r"(?<![A-Za-z0-9_.:/-])/[A-Za-z0-9_./-]+", "<path>", s)
        lines.append(s)
    return " | ".join(lines[:4])[:320]


class IbcmdBatchSession:
    """Manages one reusable file infobase for a single 1C platform version."""

    def __init__(self, profile: PlatformProfile, repo_root: Path) -> None:
        self.profile = profile
        self.repo_root = repo_root
        self.template_dir = repo_root / "tests" / "fixtures" / "file-infobase" / "default-button-xml"
        self.tmp_obj = tempfile.TemporaryDirectory(prefix=f"ibcmd_oracle_{profile.version}_")
        self.root = Path(self.tmp_obj.name)
        self.db_path = self.root / "db"
        self.data_path = self.root / "data"
        self.ibcmd_sha256 = sha256_file(profile.ibcmd_path)
        self._initialized = False

    def close(self) -> None:
        self.tmp_obj.cleanup()

    def _write_config_tree(self, src_dir: Path, forms: dict[str, tuple[str, str]]) -> None:
        """Write a minimal valid Configuration with `forms = {name: (uuid_str, form_xml_body)}`."""
        if src_dir.exists():
            shutil.rmtree(src_dir)
        shutil.copytree(self.template_dir, src_dir)
        for sub in ("CommonModules", "CommonForms"):
            p = src_dir / sub
            if p.exists():
                shutil.rmtree(p)
        cdi = src_dir / "ConfigDumpInfo.xml"
        if cdi.exists():
            cdi.unlink()

        xml_ver = self.profile.xml_version
        compat = self.profile.compat_mode

        # Patch Languages/English.xml
        lang_p = src_dir / "Languages" / "English.xml"
        lang_txt = lang_p.read_text(encoding="utf-8-sig").replace('version="2.21"', f'version="{xml_ver}"')
        lang_p.write_text(lang_txt, encoding="utf-8-sig")

        # Patch Configuration.xml
        cfg_p = src_dir / "Configuration.xml"
        cfg = cfg_p.read_text(encoding="utf-8-sig")
        cfg = cfg.replace('version="2.21"', f'version="{xml_ver}"')
        cfg = cfg.replace("Version8_5_1", compat)
        if not self.profile.is_v85:
            for tag in ("Version85InterfaceMigrationMode", "DatabaseTablespacesUseMode", "ClientApplicationTheme"):
                cfg = re.sub(rf"\s*<{tag}>.*?</{tag}>", "", cfg, flags=re.S)
            cfg = re.sub(
                r"<UsedMobileApplicationFunctionalities>.*?</UsedMobileApplicationFunctionalities>",
                "<UsedMobileApplicationFunctionalities/>",
                cfg,
                flags=re.S,
            )
        cfg = cfg.replace("<CommonModule>ФайловаяБазаПроверка</CommonModule>", "")
        form_refs = "\n\t\t\t".join(f"<CommonForm>{name}</CommonForm>" for name in forms.keys())
        cfg = cfg.replace("<CommonForm>ДополнительноеОписание</CommonForm>", form_refs)
        cfg_p.write_text(cfg, encoding="utf-8-sig")

        # Write all CommonForms
        cf_dir = src_dir / "CommonForms"
        cf_dir.mkdir(parents=True, exist_ok=True)
        for name, (f_uuid, form_xml) in forms.items():
            (cf_dir / f"{name}.xml").write_text(
                f'<?xml version="1.0" encoding="UTF-8"?>\n'
                f'<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" '
                f'xmlns:app="http://v8.1c.ru/8.2/managed-application/core" '
                f'xmlns:v8="http://v8.1c.ru/8.1/data/core" '
                f'xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" version="{xml_ver}">\n'
                f'\t<CommonForm uuid="{f_uuid}">\n'
                f'\t\t<Properties>\n'
                f'\t\t\t<Name>{name}</Name>\n'
                f'\t\t\t<FormType>Managed</FormType>\n'
                f'\t\t\t<UsePurposes><v8:Value xsi:type="app:ApplicationUsePurpose">PlatformApplication</v8:Value></UsePurposes>\n'
                f'\t\t</Properties>\n'
                f'\t</CommonForm>\n'
                f'</MetaDataObject>\n',
                encoding="utf-8-sig",
            )
            ext_dir = cf_dir / name / "Ext" / "Form"
            ext_dir.mkdir(parents=True, exist_ok=True)
            (cf_dir / name / "Ext" / "Form.xml").write_text(form_xml, encoding="utf-8-sig")
            (ext_dir / "Module.bsl").write_text("", encoding="utf-8-sig")

    def _import_tree(self, src_dir: Path) -> subprocess.CompletedProcess[str]:
        if not self._initialized:
            r = subprocess.run(
                [
                    self.profile.ibcmd_path,
                    "infobase",
                    "create",
                    "--db-path",
                    str(self.db_path),
                    "--data",
                    str(self.data_path),
                    "--import",
                    str(src_dir),
                ],
                capture_output=True,
                text=True,
            )
            if r.returncode == 0:
                self._initialized = True
            else:
                # Clean failed db so next attempt starts fresh
                if self.db_path.exists():
                    shutil.rmtree(self.db_path, ignore_errors=True)
                if self.data_path.exists():
                    shutil.rmtree(self.data_path, ignore_errors=True)
            return r
        return subprocess.run(
            [
                self.profile.ibcmd_path,
                "infobase",
                "config",
                "import",
                "--db-path",
                str(self.db_path),
                "--data",
                str(self.data_path),
                str(src_dir),
            ],
            capture_output=True,
            text=True,
        )

    def run_batch(
        self,
        batch_id: str,
        forms_xml: dict[str, str],
    ) -> tuple[dict[str, dict[str, str]], dict[str, str]]:
        """Import a batch of CommonForms, isolating any platform-rejected forms automatically.

        Returns `(accepted, rejected)`:
          - `accepted[name] = {"uuid": ..., "raw_body": ..., "exported_xml": ...}`
          - `rejected[name] = sanitized_error_message`
        """
        src_dir = self.root / f"src_{batch_id}"
        cf_path = self.root / f"out_{batch_id}.cf"
        exp_dir = self.root / f"exp_{batch_id}"

        # Deterministic UUIDs per form name so re-runs are reproducible
        uuids = {
            name: str(uuid.uuid5(uuid.NAMESPACE_DNS, f"ibcmd-rs.form-oracle.{batch_id}.{name}"))
            for name in forms_xml
        }
        active = OrderedDict((name, (uuids[name], xml)) for name, xml in forms_xml.items())
        rejected: dict[str, str] = {}

        # Adaptive import loop: remove only forms explicitly rejected by ibcmd.exe
        while active:
            self._write_config_tree(src_dir, active)
            res = self._import_tree(src_dir)
            if res.returncode == 0:
                break
            err_text = (res.stderr or "") + "\n" + (res.stdout or "")
            # Identify failing form(s) from error output: CommonForms\<Name>\Ext\Form.xml
            bad_names = set(re.findall(r"CommonForms[\\/]([A-Za-z0-9_]+)[\\/]Ext[\\/]Form\.xml", err_text))
            bad_names = {b for b in bad_names if b in active}
            if bad_names:
                san = sanitize_error(err_text)
                for b in sorted(bad_names):
                    rejected[b] = san
                    del active[b]
                continue
            # Fallback: if error didn't name a specific form and >1 forms remain, bisect!
            if len(active) == 1:
                # Guard against environment/license/disk failures masquerading as platform rejections
                looks_like_xml_rejection = any(
                    tok in err_text
                    for tok in (
                        "XML",
                        "xml",
                        "импорт",
                        "Импорт",
                        "Формат",
                        "формат",
                        "свойств",
                        "элемент",
                        "Invalid",
                        "unknown",
                        "Unexpected",
                        "CommonForms",
                    )
                )
                if not looks_like_xml_rejection:
                    raise RuntimeError(f"ibcmd environment failure (not XML rejection): {sanitize_error(err_text)}")
                only = next(iter(active))
                rejected[only] = sanitize_error(err_text)
                del active[only]
                break
            keys = list(active.keys())
            mid = len(keys) // 2
            left = OrderedDict((k, forms_xml[k]) for k in keys[:mid])
            right = OrderedDict((k, forms_xml[k]) for k in keys[mid:])
            acc_l, rej_l = self.run_batch(f"{batch_id}_L", left)
            acc_r, rej_r = self.run_batch(f"{batch_id}_R", right)
            acc_l.update(acc_r)
            rej_l.update(rej_r)
            return acc_l, rej_l

        accepted: dict[str, dict[str, str]] = {}
        if not active:
            return accepted, rejected

        if cf_path.exists():
            cf_path.unlink()
        if exp_dir.exists():
            shutil.rmtree(exp_dir)
        exp_dir.mkdir(parents=True, exist_ok=True)

        r_save = subprocess.run(
            [
                self.profile.ibcmd_path,
                "infobase",
                "config",
                "save",
                "--db-path",
                str(self.db_path),
                "--data",
                str(self.data_path),
                str(cf_path),
            ],
            capture_output=True,
            text=True,
            check=True,
        )
        r_exp = subprocess.run(
            [
                self.profile.ibcmd_path,
                "infobase",
                "config",
                "export",
                "--db-path",
                str(self.db_path),
                "--data",
                str(self.data_path),
                str(exp_dir),
            ],
            capture_output=True,
            text=True,
            check=True,
        )

        members = read_cf_members(cf_path)
        members_lower = {k.lower(): v for k, v in members.items()}
        for name, (f_uuid, _) in active.items():
            raw_bytes = members_lower.get(f"{f_uuid}.0".lower(), b"")
            raw_body = decode_cf_text_member(raw_bytes)
            exp_xml_path = exp_dir / "CommonForms" / name / "Ext" / "Form.xml"
            exp_xml = exp_xml_path.read_text(encoding="utf-8-sig") if exp_xml_path.exists() else ""
            accepted[name] = {
                "uuid": f_uuid,
                "raw_body": raw_body,
                "exported_xml": exp_xml,
            }
        return accepted, rejected


# ---------------------------------------------------------------------------
# 4. Control-Kind Probe Suite (All 39+ Designer Control Kinds)
# ---------------------------------------------------------------------------

CONTROL_KIND_TEMPLATES: list[tuple[str, str, str]] = [
    # (kind_id, category, xml_snippet_inside_ChildItems)
    # --- Fields (21 classic + 1 v8.5.4) ---
    ("InputField", "Field", '<InputField name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></InputField>'),
    ("LabelField", "Field", '<LabelField name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></LabelField>'),
    ("CheckBoxField", "Field", '<CheckBoxField name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></CheckBoxField>'),
    ("PictureField", "Field", '<PictureField name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></PictureField>'),
    ("RadioButtonField", "Field", '<RadioButtonField name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></RadioButtonField>'),
    ("CalendarField", "Field", '<CalendarField name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></CalendarField>'),
    ("PeriodField", "Field", '<PeriodField name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></PeriodField>'),
    ("ProgressBarField", "Field", '<ProgressBarField name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></ProgressBarField>'),
    ("TrackBarField", "Field", '<TrackBarField name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></TrackBarField>'),
    ("ChartField", "Field", '<ChartField name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></ChartField>'),
    ("GanttChartField", "Field", '<GanttChartField name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></GanttChartField>'),
    ("DendrogramField", "Field", '<DendrogramField name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></DendrogramField>'),
    ("SpreadSheetDocumentField", "Field", '<SpreadSheetDocumentField name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></SpreadSheetDocumentField>'),
    ("HTMLDocumentField", "Field", '<HTMLDocumentField name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></HTMLDocumentField>'),
    ("GraphicalSchemaField", "Field", '<GraphicalSchemaField name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></GraphicalSchemaField>'),
    ("GeographicalSchemaField", "Field", '<GeographicalSchemaField name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></GeographicalSchemaField>'),
    ("FormattedDocumentField", "Field", '<FormattedDocumentField name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></FormattedDocumentField>'),
    ("TextDocumentField", "Field", '<TextDocumentField name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></TextDocumentField>'),
    ("PlannerField", "Field", '<PlannerField name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></PlannerField>'),
    ("PDFDocumentField", "Field", '<PDFDocumentField name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></PDFDocumentField>'),
    ("RepresentableDocumentField", "Field", '<RepresentableDocumentField name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></RepresentableDocumentField>'),
    # --- Groups (7 classic + 2 v8.5.1) ---
    ("UsualGroup", "Group", '<UsualGroup name="ProbeTarget" id="1"><ExtendedTooltip name="ProbeTargetET" id="2"/></UsualGroup>'),
    ("Pages", "Group", '<Pages name="ProbeTarget" id="1"><ExtendedTooltip name="ProbeTargetET" id="2"/><ChildItems><Page name="ProbePage" id="3"><ExtendedTooltip name="ProbePageET" id="4"/></Page></ChildItems></Pages>'),
    ("Page", "Group", '<Pages name="WrapPages" id="10"><ExtendedTooltip name="WrapPagesET" id="11"/><ChildItems><Page name="ProbeTarget" id="1"><ExtendedTooltip name="ProbeTargetET" id="2"/></Page></ChildItems></Pages>'),
    ("ColumnGroup", "Group", '<Table name="WrapTable" id="10"><AutoCommandBar name="WrapTableCB" id="11"/><SearchStringAddition name="WrapTableSS" id="12"><AdditionSource><Item>WrapTable</Item><Type>SearchStringRepresentation</Type></AdditionSource><ContextMenu name="WrapTableSSCM" id="13"/><ExtendedTooltip name="WrapTableSSET" id="14"/></SearchStringAddition><ViewStatusAddition name="WrapTableVS" id="15"><AdditionSource><Item>WrapTable</Item><Type>ViewStatusRepresentation</Type></AdditionSource><ContextMenu name="WrapTableVSCM" id="16"/><ExtendedTooltip name="WrapTableVSET" id="17"/></ViewStatusAddition><SearchControlAddition name="WrapTableSC" id="18"><AdditionSource><Item>WrapTable</Item><Type>SearchControl</Type></AdditionSource><ContextMenu name="WrapTableSCCM" id="19"/><ExtendedTooltip name="WrapTableSCET" id="20"/></SearchControlAddition><ChildItems><ColumnGroup name="ProbeTarget" id="1"><ExtendedTooltip name="ProbeTargetET" id="2"/></ColumnGroup></ChildItems></Table>'),
    ("ButtonGroup", "Group", '<ButtonGroup name="ProbeTarget" id="1"><ExtendedTooltip name="ProbeTargetET" id="2"/></ButtonGroup>'),
    ("CommandBar", "Group", '<CommandBar name="ProbeTarget" id="1"><ExtendedTooltip name="ProbeTargetET" id="2"/></CommandBar>'),
    ("Popup", "Group", '<CommandBar name="WrapCB" id="10"><ExtendedTooltip name="WrapCBET" id="11"/><ChildItems><Popup name="ProbeTarget" id="1"><ExtendedTooltip name="ProbeTargetET" id="2"/></Popup></ChildItems></CommandBar>'),
    ("RowActionsPanel", "Group", '<Table name="WrapTable" id="10"><AutoCommandBar name="WrapTableCB" id="11"/><RowActionsPanel name="ProbeTarget" id="1"/><SearchStringAddition name="WrapTableSS" id="12"><AdditionSource><Item>WrapTable</Item><Type>SearchStringRepresentation</Type></AdditionSource><ContextMenu name="WrapTableSSCM" id="13"/><ExtendedTooltip name="WrapTableSSET" id="14"/></SearchStringAddition><ViewStatusAddition name="WrapTableVS" id="15"><AdditionSource><Item>WrapTable</Item><Type>ViewStatusRepresentation</Type></AdditionSource><ContextMenu name="WrapTableVSCM" id="16"/><ExtendedTooltip name="WrapTableVSET" id="17"/></ViewStatusAddition><SearchControlAddition name="WrapTableSC" id="18"><AdditionSource><Item>WrapTable</Item><Type>SearchControl</Type></AdditionSource><ContextMenu name="WrapTableSCCM" id="19"/><ExtendedTooltip name="WrapTableSCET" id="20"/></SearchControlAddition></Table>'),
    ("SelectedItemsActionsPanel", "Group", '<Table name="WrapTable" id="10"><AutoCommandBar name="WrapTableCB" id="11"/><SelectedItemsActionsPanel name="ProbeTarget" id="1"/><SearchStringAddition name="WrapTableSS" id="12"><AdditionSource><Item>WrapTable</Item><Type>SearchStringRepresentation</Type></AdditionSource><ContextMenu name="WrapTableSSCM" id="13"/><ExtendedTooltip name="WrapTableSSET" id="14"/></SearchStringAddition><ViewStatusAddition name="WrapTableVS" id="15"><AdditionSource><Item>WrapTable</Item><Type>ViewStatusRepresentation</Type></AdditionSource><ContextMenu name="WrapTableVSCM" id="16"/><ExtendedTooltip name="WrapTableVSET" id="17"/></ViewStatusAddition><SearchControlAddition name="WrapTableSC" id="18"><AdditionSource><Item>WrapTable</Item><Type>SearchControl</Type></AdditionSource><ContextMenu name="WrapTableSCCM" id="19"/><ExtendedTooltip name="WrapTableSCET" id="20"/></SearchControlAddition></Table>'),
    # --- Table, Button, Decorations, Additions ---
    ("Table", "Table", '<Table name="ProbeTarget" id="1"><AutoCommandBar name="ProbeTargetCB" id="2"/><SearchStringAddition name="ProbeTargetSS" id="3"><AdditionSource><Item>ProbeTarget</Item><Type>SearchStringRepresentation</Type></AdditionSource><ContextMenu name="ProbeTargetSSCM" id="4"/><ExtendedTooltip name="ProbeTargetSSET" id="5"/></SearchStringAddition><ViewStatusAddition name="ProbeTargetVS" id="6"><AdditionSource><Item>ProbeTarget</Item><Type>ViewStatusRepresentation</Type></AdditionSource><ContextMenu name="ProbeTargetVSCM" id="7"/><ExtendedTooltip name="ProbeTargetVSET" id="8"/></ViewStatusAddition><SearchControlAddition name="ProbeTargetSC" id="9"><AdditionSource><Item>ProbeTarget</Item><Type>SearchControl</Type></AdditionSource><ContextMenu name="ProbeTargetSCCM" id="10"/><ExtendedTooltip name="ProbeTargetSCET" id="11"/></SearchControlAddition></Table>'),
    ("Button", "Button", '<Button name="ProbeTarget" id="1"><Type>UsualButton</Type><CommandName>Form.StandardCommand.Close</CommandName><ExtendedTooltip name="ProbeTargetET" id="2"/></Button>'),
    ("LabelDecoration", "Decoration", '<LabelDecoration name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></LabelDecoration>'),
    ("PictureDecoration", "Decoration", '<PictureDecoration name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></PictureDecoration>'),
    ("SearchStringAddition", "Addition", '<SearchStringAddition name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></SearchStringAddition>'),
    ("ViewStatusAddition", "Addition", '<ViewStatusAddition name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></ViewStatusAddition>'),
    ("SearchControlAddition", "Addition", '<SearchControlAddition name="ProbeTarget" id="1"><ContextMenu name="ProbeTargetCM" id="2"/><ExtendedTooltip name="ProbeTargetET" id="3"/></SearchControlAddition>'),
]


def wrap_form_xml(xml_version: str, root_props: str = "", child_items: str = "", attributes: str = "", commands: str = "", extra_tail: str = "") -> str:
    parts = [
        '<?xml version="1.0" encoding="UTF-8"?>',
        f'<Form {FORM_NS_HEADER} version="{xml_version}">',
    ]
    if root_props:
        parts.append(root_props)
    parts.append('\t<AutoCommandBar name="FormCommandBar" id="-1"/>')
    if child_items:
        parts.append(f"\t<ChildItems>\n\t\t{child_items}\n\t</ChildItems>")
    else:
        parts.append("\t<ChildItems/>")
    if attributes:
        parts.append(f"\t<Attributes>\n{attributes}\n\t</Attributes>")
    else:
        parts.append("\t<Attributes/>")
    if commands:
        parts.append(f"\t<Commands>\n{commands}\n\t</Commands>")
    if extra_tail:
        parts.append(extra_tail)
    parts.append("</Form>\n")
    return "\n".join(parts)


# ---------------------------------------------------------------------------
# 5. Form.xcore Feature -> Probe Value Synthesizer
# ---------------------------------------------------------------------------

# Maps Form.xcore class name -> (host_kind, target_xml_tag_prefix)
# `host_kind == "Form"` inserts properties directly under <Form>; otherwise inside <ProbeTarget>
XCORE_CLASS_TO_HOST: dict[str, str] = {
    "Form": "Form",
    "FormField": "InputField",
    "InputFieldExtInfo": "InputField",
    "LabelFieldExtInfo": "LabelField",
    "CheckBoxFieldExtInfo": "CheckBoxField",
    "ImageFieldExtInfo": "PictureField",
    "RadioButtonsFieldExtInfo": "RadioButtonField",
    "CalendarFieldExtInfo": "CalendarField",
    "PeriodFieldExtInfo": "PeriodField",
    "ProgressBarFieldExtInfo": "ProgressBarField",
    "TrackBarFieldExtInfo": "TrackBarField",
    "ChartFieldExtInfo": "ChartField",
    "GanttChartFieldExtInfo": "GanttChartField",
    "DendrogramFieldExtInfo": "DendrogramField",
    "SpreadSheetDocFieldExtInfo": "SpreadSheetDocumentField",
    "HtmlFieldExtInfo": "HTMLDocumentField",
    "FlowchartFieldExtInfo": "GraphicalSchemaField",
    "GeoSchemaFieldExtInfo": "GeographicalSchemaField",
    "FormattedDocFieldExtInfo": "FormattedDocumentField",
    "TextDocFieldExtInfo": "TextDocumentField",
    "PlannerFieldExtInfo": "PlannerField",
    "PDFDocumentFieldExtInfo": "PDFDocumentField",
    "FormGroup": "UsualGroup",
    "UsualGroupExtInfo": "UsualGroup",
    "PagesGroupExtInfo": "Pages",
    "PageGroupExtInfo": "Page",
    "ColumnGroupExtInfo": "ColumnGroup",
    "ButtonGroupExtInfo": "ButtonGroup",
    "CommandBarExtInfo": "CommandBar",
    "PopupGroupExtInfo": "Popup",
    "Table": "Table",
    "Button": "Button",
    "Decoration": "LabelDecoration",
    "LabelDecorationExtInfo": "LabelDecoration",
    "PictureDecorationExtInfo": "PictureDecoration",
    "Addition": "SearchStringAddition",
    "SearchStringAdditionExtInfo": "SearchStringAddition",
    "ViewStatusAdditionExtInfo": "ViewStatusAddition",
    "SearchControlAdditionExtInfo": "SearchControlAddition",
}

# Known EDT camelCase -> Designer XML tag overrides where simple ucfirst differs
EDT_TO_XML_TAG_OVERRIDES: dict[str, str] = {
    "autoSaveDataInSettings": "AutoSaveDataInSettings",
    "saveDataInSettings": "SaveDataInSettings",
    "toolTip": "ToolTip",
    "toolTipRepresentation": "ToolTipRepresentation",
    "horizontalStretch": "HorizontalStretch",
    "verticalStretch": "VerticalStretch",
    "editMode": "EditMode",
    "multiLine": "MultiLine",
    "autoMaxWidth": "AutoMaxWidth",
    "autoMaxHeight": "AutoMaxHeight",
    "maxWidth": "MaxWidth",
    "maxHeight": "MaxHeight",
    "textColor": "TextColor",
    "backColor": "BackColor",
    "borderColor": "BorderColor",
    "titleTextColor": "TitleTextColor",
    "titleBackColor": "TitleBackColor",
    "titleFont": "TitleFont",
    "headerHorizontalAlign": "HeaderHorizontalAlign",
    "footerHorizontalAlign": "FooterHorizontalAlign",
    "footerText": "FooterText",
    "footerTextColor": "FooterTextColor",
    "footerBackColor": "FooterBackColor",
    "footerFont": "FooterFont",
    "footerPicture": "FooterPicture",
    "footerDataPath": "FooterDataPath",
    "cellHyperlink": "CellHyperlink",
    "warningOnEdit": "WarningOnEdit",
    "warningOnEditRepresentation": "WarningOnEditRepresentation",
    "inputHint": "InputHint",
    "mask": "Mask",
    "incompleteChoiceMode": "IncompleteChoiceMode",
    "autoChoiceIncomplete": "AutoChoiceIncomplete",
    "autoMarkIncomplete": "AutoMarkIncomplete",
    "clearButton": "ClearButton",
    "dropListButton": "DropListButton",
    "choiceButton": "ChoiceButton",
    "openButton": "OpenButton",
    "createButton": "CreateButton",
    "spinButton": "SpinButton",
    "choiceListButton": "ChoiceListButton",
    "listChoiceMode": "ListChoiceMode",
    "passwordMode": "PasswordMode",
    "extendedEdit": "ExtendedEdit",
    "extendedEditMultipleValues": "ExtendedEditMultipleValues",
    "choiceHistoryOnInput": "ChoiceHistoryOnInput",
    "quickChoice": "QuickChoice",
    "choiceFoldersAndItems": "ChoiceFoldersAndItems",
    "textEdit": "TextEdit",
    "choiceButtonRepresentation": "ChoiceButtonRepresentation",
    "choiceButtonPicture": "ChoiceButtonPicture",
    "editFormat": "EditFormat",
    "format": "Format",
    "minValue": "MinValue",
    "maxValue": "MaxValue",
    "markNegatives": "MarkNegatives",
    "autoEditMode": "AutoEditMode",
    "allowInputEmptyMultipleValues": "AllowInputEmptyMultipleValues",
    "allowMultipleValuesDuplicates": "AllowMultipleValuesDuplicates",
    "hyperLink": "Hyperlink",
    "hyperlink": "Hyperlink",
    "horizontalLines": "HorizontalLines",
    "verticalLines": "VerticalLines",
    "useAlternationRowColor": "UseAlternationRowColor",
    "header": "Header",
    "footer": "Footer",
    "headerHeight": "HeaderHeight",
    "footerHeight": "FooterHeight",
    "enableStartDrag": "EnableStartDrag",
    "enableDrag": "EnableDrag",
    "readOnly": "ReadOnly",
    "enabled": "Enabled",
    "visible": "Visible",
    "skipOnInput": "SkipOnInput",
    "defaultItem": "DefaultItem",
    "showTitle": "ShowTitle",
    "titleLocation": "TitleLocation",
    "representation": "Representation",
    "behavior": "Behavior",
    "group": "Group",
    "united": "United",
    "showLeftMargin": "ShowLeftMargin",
    "collapsed": "Collapsed",
    "throughAlign": "ThroughAlign",
    "horizontalAlign": "HorizontalAlign",
    "verticalAlign": "VerticalAlign",
    "horizontalAlignInGroup": "HorizontalAlignInGroup",
    "verticalAlignInGroup": "VerticalAlignInGroup",
    "width": "Width",
    "height": "Height",
    "horizontalSpacing": "HorizontalSpacing",
    "verticalSpacing": "VerticalSpacing",
    "childrenWidth": "ChildrenWidth",
    "childrenHorizontalAlign": "ChildrenHorizontalAlign",
    "childrenVerticalAlign": "ChildrenVerticalAlign",
    "defaultButton": "DefaultButton",
    "onlyInAllActions": "OnlyInAllActions",
    "check": "Check",
    "shape": "Shape",
    "shapeRepresentation": "ShapeRepresentation",
    "pictureLocation": "PictureLocation",
    "pictureSize": "PictureSize",
    "zoomable": "Zoomable",
    "fileDragMode": "FileDragMode",
    "showGrid": "ShowGrid",
    "showHeaders": "ShowHeaders",
    "showGroups": "ShowGroups",
    "output": "Output",
    "blackAndWhiteView": "BlackAndWhiteView",
    "marking": "Marking",
    "markingStep": "MarkingStep",
    "step": "Step",
    "pageSize": "PageSize",
    "orientation": "Orientation",
    "columnsCount": "ColumnsCount",
    "equalColumnsWidth": "EqualColumnsWidth",
    "itemWidth": "ItemWidth",
    "itemHeight": "ItemHeight",
    "itemTitleHeight": "ItemTitleHeight",
    "radioButtonType": "RadioButtonType",
    "checkBoxType": "CheckBoxType",
    "threeState": "ThreeState",
    "equalElementsWidth": "EqualElementsWidth",
    "pagesRepresentation": "PagesRepresentation",
    "autofill": "Autofill",
    "showRoot": "ShowRoot",
    "changeRowSet": "ChangeRowSet",
    "changeRowOrder": "ChangeRowOrder",
    "autoInsertNewRow": "AutoInsertNewRow",
    "autoAddIncomplete": "AutoAddIncomplete",
    "autoMarkIncomplete": "AutoMarkIncomplete",
    "searchOnInput": "SearchOnInput",
    "initialListView": "InitialListView",
    "initialTreeView": "InitialTreeView",
    "horizontalScrollBar": "HorizontalScrollBar",
    "verticalScrollBar": "VerticalScrollBar",
    "rowInputMode": "RowInputMode",
    "selectionMode": "SelectionMode",
    "rowSelectionMode": "RowSelectionMode",
    "rowFilter": "RowFilter",
    "commandBarLocation": "CommandBarLocation",
    "windowOpeningMode": "WindowOpeningMode",
    "autoTitle": "AutoTitle",
    "autoURL": "AutoURL",
    "autoFillCheck": "AutoFillCheck",
    "customizable": "Customizable",
    "enterKeyBehavior": "EnterKeyBehavior",
    "verticalScroll": "VerticalScroll",
    "conversationsRepresentation": "ConversationsRepresentation",
    "width": "Width",
    "height": "Height",
    "scalingMode": "ScalingMode",
    "showCommandBar": "ShowCommandBar",
    "windowViewMode": "WindowViewMode",
    "scaleVariant": "ScaleVariant",
    "childItemsTitleLocation": "ChildItemsTitleLocation",
    "showAsCard": "ShowAsCard",
    "buttonImportance": "ButtonImportance",
    "appearanceMode": "AppearanceMode",
    "tumblerRepresentation": "TumblerRepresentation",
    "backgroundShowMode": "BackgroundShowMode",
    "pictureColor": "PictureColor",
    "cellMark": "CellMark",
    "markRequiredComplete": "MarkRequiredComplete",
    "appearanceInCard": "AppearanceInCard",
    "showInCard": "ShowInCard",
    "fixInCard": "FixInCard",
    "showTitleInCard": "ShowTitleInCard",
    "widthInCard": "WidthInCard",
    "autoWidthInTable": "AutoWidthInTable",
    "textSize": "TextSize",
    "timeChoiceMode": "TimeChoiceMode",
    "dropListHint": "DropListHint",
    "choiceButtonTitle": "ChoiceButtonTitle",
    "useCopy": "UseCopy",
}


def feature_to_xml_tag(feat_name: str) -> str:
    if feat_name in EDT_TO_XML_TAG_OVERRIDES:
        return EDT_TO_XML_TAG_OVERRIDES[feat_name]
    return feat_name[0].upper() + feat_name[1:]


def extract_clean_enum_literals_from_edt(edt_plugins_dir: Path | None) -> dict[str, list[str]]:
    """Optional clean-room extractor of enum literal identifiers from installed EDT `model/Form.xcore`.

    Extracts ONLY `{enumName: [literalName, ...]}` — zero source code, zero comments,
    zero archive bytes, zero paths.
    """
    if edt_plugins_dir is None or not edt_plugins_dir.exists():
        return {}
    jars = sorted(edt_plugins_dir.glob("com._1c.g5.v8.dt.form.model_*.jar"))
    if not jars:
        return {}
    import zipfile

    enums: dict[str, list[str]] = {}
    with zipfile.ZipFile(jars[0], "r") as zf:
        if "model/Form.xcore" not in zf.namelist():
            return {}
        text = zf.read("model/Form.xcore").decode("utf-8", errors="replace")

    # Strip comments
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    text = re.sub(r"//[^\n]*", "", text)

    cur_enum: str | None = None
    depth = 0
    for raw_line in text.splitlines():
        line = raw_line.strip()
        if not line:
            continue
        if cur_enum is None:
            m = re.match(r"^enum\s+\^?([A-Za-z_][A-Za-z0-9_]*)\s*\{?", line)
            if m:
                cur_enum = m.group(1)
                enums[cur_enum] = []
                depth = line.count("{") - line.count("}")
                if depth == 0 and "}" in line:
                    cur_enum = None
            continue
        depth += line.count("{") - line.count("}")
        if depth <= 0:
            cur_enum = None
            continue
        # Match enum literal: `LiteralName` or `LiteralName as "XmlName" = 1`
        m_as = re.match(r'^\^?([A-Za-z_][A-Za-z0-9_]*)(?:\s+as\s+"([^"]+)")?(?:\s*=\s*-?\d+)?\s*,?$', line)
        if m_as:
            # Designer XML uses the `as "..."` name if present, else PascalCase literal name
            lit = m_as.group(2) if m_as.group(2) else m_as.group(1)
            if lit not in enums[cur_enum]:
                enums[cur_enum].append(lit)
    return enums


def synthesize_probe_xml_values(
    xml_tag: str,
    model_type: str,
    enum_literals: dict[str, list[str]],
) -> list[tuple[str, str]]:
    """Return list of `(probe_label, xml_fragment)` pairs for one Form.xcore feature."""
    if model_type == "boolean":
        return [
            ("true", f"<{xml_tag}>true</{xml_tag}>"),
            ("false", f"<{xml_tag}>false</{xml_tag}>"),
        ]
    if model_type in ("int", "Integer", "short", "long"):
        return [
            ("7", f"<{xml_tag}>7</{xml_tag}>"),
            ("0", f"<{xml_tag}>0</{xml_tag}>"),
        ]
    if model_type in ("double", "float", "BigDecimal"):
        return [
            ("7.5", f"<{xml_tag}>7.5</{xml_tag}>"),
        ]
    if model_type == "String":
        return [
            ("str", f"<{xml_tag}>OracleProbeStr</{xml_tag}>"),
        ]
    if model_type in ("LocalString", "MultiLanguageString", "FormattedString"):
        return [
            (
                "lstr",
                f'<{xml_tag}><v8:item><v8:lang>en</v8:lang><v8:content>OracleProbeText</v8:content></v8:item></{xml_tag}>',
            ),
        ]
    if model_type in ("Color", "PlatformColor"):
        return [
            ("color", f'<{xml_tag} xsi:type="v8ui:Color">#123456</{xml_tag}>'),
        ]
    if model_type in ("Font", "PlatformFont", "PlatformFontRef"):
        return [
            ("font", f'<{xml_tag} ref="sys:DefaultGUIFont" height="12" bold="true" kind="WindowsFont"/>'),
        ]
    if model_type in ("Border", "PlatformBorder"):
        return [
            ("border", f'<{xml_tag} ref="style:ControlBorder" width="2" kind="WindowsBorder"/>'),
        ]
    if model_type in ("Picture", "PlatformPicture"):
        return [
            (
                "picture",
                f"<{xml_tag}><xr:Ref>StdPicture.Refresh</xr:Ref><xr:LoadTransparent>true</xr:LoadTransparent></{xml_tag}>",
            ),
        ]
    if model_type in enum_literals and enum_literals[model_type]:
        return [
            (f"enum_{lit}", f"<{xml_tag}>{lit}</{xml_tag}>")
            for lit in enum_literals[model_type][:12]
        ]
    return []


def insert_prop_into_host(host_kind: str, host_template: str, xml_fragment: str) -> tuple[str, str]:
    """Return `(root_props, child_items)` with `xml_fragment` injected into the target element."""
    if host_kind == "Form":
        return (f"\t{xml_fragment}", "")
    # Insert right after `<ProbeTarget ...>` opening tag
    m = re.search(r'(<[A-Za-z0-9_]+\s+name="ProbeTarget"[^>]*>)', host_template)
    assert m is not None, f"ProbeTarget not found in template for {host_kind}"
    idx = m.end()
    injected = host_template[:idx] + xml_fragment + host_template[idx:]
    return ("", injected)


def inspect_exported_xml_prop(exported_xml: str, host_kind: str, xml_tag: str) -> dict[str, Any]:
    """Inspect whether `xml_tag` survived `ibcmd config export` and record canonical child tag order."""
    if not exported_xml:
        return {"status": "no_export", "tag_order": []}
    try:
        root = ET.fromstring(exported_xml)
    except ET.ParseError:
        return {"status": "parse_error", "tag_order": []}

    def strip_ns(t: str) -> str:
        return t.split("}", 1)[-1] if "}" in t else t

    target = root
    if host_kind != "Form":
        found = None
        for el in root.iter():
            if el.attrib.get("name") == "ProbeTarget":
                found = el
                break
        if found is None:
            return {"status": "target_missing", "tag_order": []}
        target = found

    tags = [strip_ns(c.tag) for c in target]
    matching = [c for c in target if strip_ns(c.tag) == xml_tag]
    if not matching:
        return {"status": "omitted", "tag_order": tags}
    el = matching[0]
    val = (el.text or "").strip()
    if not val and len(el) > 0:
        val = ET.tostring(el, encoding="unicode")[:120]
    elif not val and el.attrib:
        val = json.dumps(dict(sorted(el.attrib.items())), ensure_ascii=False)[:120]
    return {"status": "present", "value": val, "tag_order": tags}


def merge_tag_orders(observed_orders: list[list[str]]) -> list[str]:
    """Merge multiple exported XML child-tag sequences via Kahn topological sort."""
    nodes: list[str] = []
    edges: dict[str, set[str]] = {}
    indeg: dict[str, int] = {}
    for seq in observed_orders:
        seen_in_seq: list[str] = []
        for t in seq:
            if t not in seen_in_seq:
                seen_in_seq.append(t)
            if t not in edges:
                nodes.append(t)
                edges[t] = set()
                indeg[t] = 0
        for a, b in zip(seen_in_seq, seen_in_seq[1:]):
            if b not in edges[a]:
                edges[a].add(b)
                indeg[b] += 1
    rank = {t: i for i, t in enumerate(nodes)}
    ready = sorted([t for t in nodes if indeg[t] == 0], key=lambda x: rank[x])
    result: list[str] = []
    while ready:
        cur = ready.pop(0)
        result.append(cur)
        for nxt in edges[cur]:
            indeg[nxt] -= 1
            if indeg[nxt] == 0:
                ready.append(nxt)
                ready.sort(key=lambda x: rank[x])
    # Append any remaining nodes in case of an anomalous cycle
    for t in nodes:
        if t not in result:
            result.append(t)
    return result


# ---------------------------------------------------------------------------
# 6. Full Measurement Runner for One Platform
# ---------------------------------------------------------------------------

def measure_platform(
    profile: PlatformProfile,
    repo_root: Path,
    semantics_path: Path,
    enum_literals: dict[str, list[str]],
    only_kinds: bool = False,
    batch_size: int = 75,
) -> dict[str, Any]:
    t_start = time.monotonic()
    sem = json.loads(semantics_path.read_text(encoding="utf-8"))
    form_pkg = next(p for p in sem["packages"] if p["resource"] == "model/Form.xcore")
    xcore_classes = {c["name"]: c for c in form_pkg["classifiers"] if c["kind"] == "class"}

    session = IbcmdBatchSession(profile, repo_root)
    try:
        # ---- Stage 1: Measure all control kinds ----
        kind_forms: dict[str, str] = OrderedDict()
        kind_forms["Ctrl_FormRoot"] = wrap_form_xml(profile.xml_version)
        for kind_id, _cat, snippet in CONTROL_KIND_TEMPLATES:
            kind_forms[f"Kind_{kind_id}"] = wrap_form_xml(profile.xml_version, child_items=snippet)

        acc_kinds, rej_kinds = session.run_batch("kinds", kind_forms)

        control_asts: dict[str, Any] = {}
        control_kinds_out: dict[str, Any] = OrderedDict()

        # Root control
        if "Ctrl_FormRoot" in acc_kinds:
            root_ast = parse_brace_ast(acc_kinds["Ctrl_FormRoot"]["raw_body"])
            control_asts["Form"] = root_ast[1] if isinstance(root_ast, list) and len(root_ast) > 1 else root_ast
            exp_xml = acc_kinds["Ctrl_FormRoot"]["exported_xml"]
            m_ver = re.search(r"<Form\b[^>]*\bversion=\"([^\"]+)\"", exp_xml)
            control_kinds_out["Form"] = {
                "category": "FormRoot",
                "status": "accepted",
                "exportedXmlVersion": m_ver.group(1) if m_ver else None,
                "envelopeRev": root_ast[0] if isinstance(root_ast, list) and root_ast else None,
                "envelopeSlots": len(root_ast) if isinstance(root_ast, list) else None,
                "elementRev": control_asts["Form"][0] if isinstance(control_asts["Form"], list) and control_asts["Form"] else None,
                "elementSlots": len(control_asts["Form"]) if isinstance(control_asts["Form"], list) else None,
                "bodySha256": sha256_text(acc_kinds["Ctrl_FormRoot"]["raw_body"]),
            }

        kind_template_map = {k: s for k, _, s in CONTROL_KIND_TEMPLATES}
        for kind_id, cat, _snippet in CONTROL_KIND_TEMPLATES:
            fname = f"Kind_{kind_id}"
            if fname in rej_kinds:
                control_kinds_out[kind_id] = {
                    "category": cat,
                    "status": "rejected_by_platform",
                    "error": rej_kinds[fname],
                }
                continue
            item = acc_kinds.get(fname)
            if not item:
                continue
            ast = parse_brace_ast(item["raw_body"])
            found = find_element_by_name(ast, "ProbeTarget")
            if found is None:
                control_kinds_out[kind_id] = {
                    "category": cat,
                    "status": "target_not_found_in_body",
                    "bodySha256": sha256_text(item["raw_body"]),
                }
                continue
            clsid, elem_node = found
            control_asts[kind_id] = elem_node
            subbag = find_subbag_info(elem_node)
            control_kinds_out[kind_id] = {
                "category": cat,
                "status": "accepted",
                "clsid": clsid,
                "elementRev": int(elem_node[0]) if elem_node and str(elem_node[0]).isdigit() else str(elem_node[0]),
                "elementSlots": len(elem_node),
                "subbag": subbag,
                "bodySha256": sha256_text(item["raw_body"]),
            }

        # ---- Stage 2: Measure Form.xcore scalar & enum properties ----
        properties_out: dict[str, Any] = OrderedDict()
        observed_tag_orders: dict[str, list[list[str]]] = {}
        stats = {
            "xcore_classes_mapped": 0,
            "features_total_in_mapped_classes": 0,
            "features_probed": 0,
            "features_measured_slot": 0,
            "features_unchanged_or_default_only": 0,
            "features_rejected_by_platform": 0,
            "features_skipped_complex_type": 0,
        }

        if not only_kinds:
            # Build all probe specs first
            probe_specs: list[dict[str, Any]] = []
            for cls_name, host_kind in XCORE_CLASS_TO_HOST.items():
                cls_obj = xcore_classes.get(cls_name)
                if not cls_obj or host_kind not in control_asts:
                    continue
                stats["xcore_classes_mapped"] += 1
                host_tpl = kind_template_map.get(host_kind, "")
                cls_entry = properties_out.setdefault(cls_name, OrderedDict())
                for feat in cls_obj["features"]:
                    stats["features_total_in_mapped_classes"] += 1
                    fname = feat["name"]
                    mtype = feat["modelType"]
                    if feat["kind"] != "attribute" and mtype not in (
                        "LocalString", "MultiLanguageString", "FormattedString",
                        "Color", "PlatformColor", "Font", "PlatformFont", "PlatformFontRef",
                        "Border", "PlatformBorder", "Picture", "PlatformPicture",
                    ):
                        stats["features_skipped_complex_type"] += 1
                        cls_entry[fname] = {
                            "modelType": mtype,
                            "status": "skipped_complex_reference",
                        }
                        continue
                    xml_tag = feature_to_xml_tag(fname)
                    vals = synthesize_probe_xml_values(xml_tag, mtype, enum_literals)
                    if not vals:
                        stats["features_skipped_complex_type"] += 1
                        cls_entry[fname] = {
                            "modelType": mtype,
                            "xmlTag": xml_tag,
                            "status": "skipped_no_probe_generator",
                        }
                        continue
                    stats["features_probed"] += 1
                    cls_entry[fname] = {
                        "hostKind": host_kind,
                        "modelType": mtype,
                        "xmlTag": xml_tag,
                        "probes": OrderedDict(),
                    }
                    for p_label, frag in vals:
                        root_p, child_p = insert_prop_into_host(host_kind, host_tpl, frag)
                        form_xml = wrap_form_xml(profile.xml_version, root_props=root_p, child_items=child_p)
                        safe_id = f"P{len(probe_specs):04d}"
                        probe_specs.append({
                            "form_name": safe_id,
                            "cls_name": cls_name,
                            "feat_name": fname,
                            "host_kind": host_kind,
                            "xml_tag": xml_tag,
                            "probe_label": p_label,
                            "form_xml": form_xml,
                        })

            # Execute in batches of `batch_size`
            total_batches = (len(probe_specs) + batch_size - 1) // batch_size
            print(
                f"[form-oracle] {profile.version}: running {len(probe_specs)} property probes in {total_batches} batches...",
                flush=True,
            )
            for b_idx in range(0, len(probe_specs), batch_size):
                b_num = b_idx // batch_size
                chunk = probe_specs[b_idx : b_idx + batch_size]
                batch_forms = OrderedDict((s["form_name"], s["form_xml"]) for s in chunk)
                acc, rej = session.run_batch(f"props_{b_num:03d}", batch_forms)
                if (b_num + 1) % 5 == 0 or (b_num + 1) == total_batches:
                    print(
                        f"[form-oracle] {profile.version}: batch {b_num + 1}/{total_batches} done (acc={len(acc)}, rej={len(rej)})",
                        flush=True,
                    )
                for s in chunk:
                    fn = s["form_name"]
                    feat_rec = properties_out[s["cls_name"]][s["feat_name"]]
                    if fn in rej:
                        feat_rec["probes"][s["probe_label"]] = {
                            "status": "rejected_by_platform",
                            "error": rej[fn],
                        }
                        continue
                    item = acc.get(fn)
                    if not item:
                        continue
                    ast = parse_brace_ast(item["raw_body"])
                    if s["host_kind"] == "Form":
                        target_node = ast[1] if isinstance(ast, list) and len(ast) > 1 else ast
                    else:
                        found = find_element_by_name(ast, "ProbeTarget")
                        target_node = found[1] if found else None
                    if target_node is None:
                        feat_rec["probes"][s["probe_label"]] = {"status": "target_not_found"}
                        continue
                    diffs = diff_ast(control_asts[s["host_kind"]], target_node)
                    xml_obs = inspect_exported_xml_prop(item["exported_xml"], s["host_kind"], s["xml_tag"])
                    # Track canonical tag order observations for topological merge
                    if xml_obs["status"] == "present" and xml_obs["tag_order"]:
                        observed_tag_orders.setdefault(s["host_kind"], []).append(xml_obs["tag_order"])
                    feat_rec["probes"][s["probe_label"]] = {
                        "status": "measured" if diffs else "unchanged",
                        "xmlExport": xml_obs["status"],
                        "xmlValue": xml_obs.get("value"),
                        "diffs": diffs[:24],
                    }

            # Classify each probed feature summary & derive compact per-path schema entry
            for cls_name, feats in properties_out.items():
                for fname, frec in feats.items():
                    if "probes" not in frec:
                        continue
                    probes = frec["probes"]
                    statuses = [p["status"] for p in probes.values()]
                    if any(st == "measured" for st in statuses):
                        frec["summary"] = "measured_slot"
                        stats["features_measured_slot"] += 1
                        slot_paths: list[str] = []
                        wire_by_path: dict[str, dict[str, str]] = OrderedDict()
                        control_by_path: dict[str, str] = OrderedDict()
                        default_probes: list[str] = []
                        for plab, pval in probes.items():
                            if pval.get("status") == "measured" and pval.get("diffs"):
                                for d_entry in pval["diffs"]:
                                    dp = d_entry["path"]
                                    if dp not in slot_paths:
                                        slot_paths.append(dp)
                                    wire_by_path.setdefault(dp, OrderedDict())[plab] = d_entry["probe"]
                                    if dp not in control_by_path:
                                        control_by_path[dp] = d_entry["control"]
                            elif pval.get("status") == "unchanged" and pval.get("xmlExport") == "omitted":
                                default_probes.append(plab)
                        frec["slotPaths"] = slot_paths
                        frec["controlWireByPath"] = control_by_path
                        frec["wireValuesByPath"] = wire_by_path
                        if default_probes:
                            frec["observedDefaults"] = default_probes
                    elif all(st == "rejected_by_platform" for st in statuses):
                        frec["summary"] = "rejected_by_platform"
                        stats["features_rejected_by_platform"] += 1
                    else:
                        frec["summary"] = "unchanged_or_default"
                        stats["features_unchanged_or_default_only"] += 1

        canonical_tag_orders = {
            hk: merge_tag_orders(seqs) for hk, seqs in sorted(observed_tag_orders.items())
        }

        elapsed = round(time.monotonic() - t_start, 2)
        return {
            "platform": profile.version,
            "xmlVersion": profile.xml_version,
            "compatibilityMode": profile.compat_mode,
            "ibcmdSha256": session.ibcmd_sha256,
            "elapsedSeconds": elapsed,
            "stats": stats,
            "controlKinds": control_kinds_out,
            "canonicalTagOrders": canonical_tag_orders,
            "properties": properties_out,
        }
    finally:
        session.close()


# ---------------------------------------------------------------------------
# 7. Cross-Platform Delta Builder & CLI Entrypoint
# ---------------------------------------------------------------------------

def build_cross_platform_deltas(results: list[dict[str, Any]]) -> dict[str, Any]:
    by_ver = {r["platform"]: r for r in results}
    vers = [r["platform"] for r in results]
    kind_deltas: dict[str, Any] = OrderedDict()
    all_kinds = sorted(set().union(*(r["controlKinds"].keys() for r in results)))
    for k in all_kinds:
        row = OrderedDict()
        sigs = set()
        for v in vers:
            info = by_ver[v]["controlKinds"].get(k)
            if not info:
                row[v] = None
                sigs.add(None)
            elif info.get("status") != "accepted":
                row[v] = info.get("status")
                sigs.add(info.get("status"))
            else:
                sub = info.get("subbag")
                sub_sig = f"sub[s{sub['slot']}]:r{sub['rev']}({sub['len']})" if sub else None
                row[v] = {
                    "clsid": info.get("clsid"),
                    "rev": info.get("elementRev"),
                    "slots": info.get("elementSlots"),
                    "subbag": sub,
                }
                sigs.add((info.get("elementRev"), info.get("elementSlots"), sub_sig))
        if len(sigs) > 1:
            kind_deltas[k] = row

    prop_deltas: dict[str, Any] = OrderedDict()
    if len(vers) >= 2:
        all_classes = sorted(set().union(*(r["properties"].keys() for r in results)))
        for cls in all_classes:
            all_feats = sorted(set().union(*(r["properties"].get(cls, {}).keys() for r in results)))
            for feat in all_feats:
                summaries = {v: by_ver[v]["properties"].get(cls, {}).get(feat, {}).get("summary") for v in vers}
                if len(set(summaries.values())) > 1:
                    prop_deltas[f"{cls}.{feat}"] = summaries
    return {
        "platforms": vers,
        "controlKindDeltas": kind_deltas,
        "propertyAvailabilityDeltas": prop_deltas,
    }


def main() -> int:
    ap = argparse.ArgumentParser(description="Clean-room 1C managed-form differential oracle (#1622 Phase 0)")
    ap.add_argument("--repo-root", default=str(Path(__file__).resolve().parent.parent))
    ap.add_argument("--platforms", nargs="+", default=["8.3.27.2214", "8.5.1.1150", "8.5.4.2072"])
    ap.add_argument("--only-kinds", action="store_true", help="Measure only the 39 control kinds (fast smoke run)")
    ap.add_argument("--edt-plugins-dir", default=r"C:\Program Files\1C\1CE\components\1c-edt-2025.2.3+30-x86_64\plugins")
    ap.add_argument("--batch-size", type=int, default=75)
    ap.add_argument("--output", required=True, help="Output JSON report path")
    args = ap.parse_args()

    repo_root = Path(args.repo_root).resolve()
    semantics_path = repo_root / "crates" / "ibcmd-schema" / "data" / "edt-2025.2.3-feature-semantics.json"
    edt_dir = Path(args.edt_plugins_dir) if args.edt_plugins_dir else None
    enum_literals = extract_clean_enum_literals_from_edt(edt_dir)
    print(f"[form-oracle] loaded {len(enum_literals)} clean-room enum literal lists", flush=True)

    profile_map = {p.version: p for p in DEFAULT_PLATFORMS}
    selected: list[PlatformProfile] = []
    for v in args.platforms:
        if v in profile_map:
            selected.append(profile_map[v])
        else:
            is_v85 = v.startswith("8.5.")
            parts = v.split(".")
            compat = f"Version{parts[0]}_{parts[1]}_{parts[2]}"
            selected.append(PlatformProfile(v, rf"C:\Program Files\1cv8\{v}\bin\ibcmd.exe", "2.21" if is_v85 else "2.20", compat, is_v85))

    from concurrent.futures import ThreadPoolExecutor

    def _run_one(prof: PlatformProfile) -> dict[str, Any]:
        print(f"[form-oracle] starting platform {prof.version}...", flush=True)
        res = measure_platform(prof, repo_root, semantics_path, enum_literals, only_kinds=args.only_kinds, batch_size=args.batch_size)
        print(
            f"[form-oracle] finished {prof.version} in {res['elapsedSeconds']}s: "
            f"kinds={len(res['controlKinds'])}, stats={res['stats']}",
            flush=True,
        )
        return res

    with ThreadPoolExecutor(max_workers=len(selected)) as pool:
        results = list(pool.map(_run_one, selected))

    report = {
        "schemaVersion": 1,
        "source": {
            "product": "1C:Enterprise ibcmd",
            "release": ", ".join(p.version for p in selected),
            "derivation": "clean-room black-box differential measurement via native ibcmd.exe using synthetic Form.xcore-derived XML probes; no private inputs, source text, or absolute paths",
        },
        "provenance": {
            "tool": "tools/form_oracle.py",
            "method": "clean-room black-box differential measurement via native ibcmd.exe",
            "semanticsSource": "crates/ibcmd-schema/data/edt-2025.2.3-feature-semantics.json",
            "enumCount": len(enum_literals),
            "privateInputUsed": False,
        },
        "platforms": results,
        "crossPlatformDeltas": build_cross_platform_deltas(results),
    }

    out_path = Path(args.output)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"[form-oracle] wrote {out_path} ({out_path.stat().st_size} bytes)", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
