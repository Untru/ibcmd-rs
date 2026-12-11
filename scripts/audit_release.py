#!/usr/bin/env python3
"""Fail closed when a default binary/archive contains platform-oracle payloads."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import pathlib
import re
import struct
import subprocess
import tempfile
import zipfile


# Commands that locate or run an installed platform: never in a release.
# `infobase` is released: `config export|import|apply` use SQL Server
# directly; unsupported platform operations are refused by name, never run.
ORACLE_COMMANDS = {"probe", "profile-run", "dump-sources"}
# `infobase config` research commands that run the platform's own ibcmd.
ORACLE_INFOBASE_COMMANDS = ("roundtrip", "sweep")
FORBIDDEN_BINARY_MARKERS = (
    b"ibcmd.exe",
    b"1cv8.exe",
    b"1cv8c.exe",
    b"designer.exe",
    b"jni_createjavavm",
    b"org.eclipse",
    b"org/eclipse",
    b"eclipse.osgi",
    b".jar",
)
FORBIDDEN_ARCHIVE_SUFFIXES = (".jar", ".class", ".war", ".ear", ".so", ".dylib", ".dll")
# Declarative IDs written to .project / UTF-8 prefs by the offline EDT adapter.
# These are source-format data, not runtime packages. All other Eclipse names,
# Java class paths, launchers, JNI, JARs and archive payloads remain forbidden.
EDT_SOURCE_IDS = (
    b"org.eclipse.xtext.ui.shared.xtextbuilder",
    b"org.eclipse.xtext.ui.shared.xtextnature",
    b".settings/org.eclipse.core.resources.prefs",
    b".settings/org.eclipse.core.runtime.prefs",
)

# This is an identity-only exception for the already-reviewed 8.3.27.2342
# Windows managed observer, not a general permission to use the thin client.
# Pin the source that consumes the observer identity: changes to those files
# must be explicitly reviewed before this narrow release exception can recur.
WINDOWS_OBSERVER_NATIVE_SOURCE = "crates/ibcmd-mssql-live/src/mssql_managed_worker/native.rs"
WINDOWS_OBSERVER_PINNED_SOURCES = {
    WINDOWS_OBSERVER_NATIVE_SOURCE: "7fb629959463773c044610d6e9bb1c47b1c0e31839d307aec0e7bf625d970262",
    "crates/ibcmd-mssql-live/src/mssql_managed_worker/native/observer.rs": "23d4bfbd9b7cf0f09606d1b2f44486ee3c2df671905f073227a206836225f831",
    "crates/ibcmd-mssql-live/src/mssql_managed_worker/native/quarantine.rs": "c6add454d2cc3a89950b90eb40c9f27ee1cad6443a82fae01dc0667e3b2f8449",
    "crates/ibcmd-mssql-live/src/mssql_managed_worker/native/listeners.rs": "c0ee3c3367406372f105ddd4caf7471196dec88f8f3c5ee48877dd28d038b0df",
}
WINDOWS_OBSERVER_SOURCE_FIXTURE_PATHS = (
    *WINDOWS_OBSERVER_PINNED_SOURCES,
    "Cargo.toml",
    "src/lib.rs",
    "src/probe.rs",
    "crates/ibcmd-schema/src/lib.rs",
)


def require_windows_observer_source_boundary(root: pathlib.Path) -> None:
    """Require the reviewed source identity and no other release reference."""
    def refuse(reason: str) -> None:
        raise SystemExit(f"Windows managed observer source boundary: {reason}")

    def read(relative: str) -> str:
        try:
            return (root / relative).read_text(encoding="utf-8")
        except (OSError, UnicodeError):
            refuse(f"missing or unreadable {relative}")

    for relative, digest in WINDOWS_OBSERVER_PINNED_SOURCES.items():
        # read_text normalizes the platform's newline representation.
        if hashlib.sha256(read(relative).encode("utf-8")).hexdigest() != digest:
            refuse(f"reviewed identity consumer changed: {relative}")

    # The older probe reference is available only in the nondefault research
    # feature; the schema references are test-only marker refusal tests.
    if "#[cfg(feature = \"platform-oracle\")]\npub mod probe;" not in read("src/lib.rs"):
        refuse("research probe feature guard changed")
    if not re.search(r"(?m)^default\s*=\s*\[\]$", read("Cargo.toml")):
        refuse("default feature set changed")
    schema = read("crates/ibcmd-schema/src/lib.rs")
    schema_tests = schema.rfind("#[cfg(test)]\nmod tests {")
    if schema_tests < 0 or "1cv8c.exe" in schema[:schema_tests].lower():
        refuse("schema test marker escaped its test-only module")

    expected = {
        WINDOWS_OBSERVER_NATIVE_SOURCE: (1, 4),
        "src/probe.rs": (1, 0),
        "crates/ibcmd-schema/src/lib.rs": (2, 0),
    }
    actual = {}
    for directory in (root / "src", *root.glob("crates/*/src")):
        for path in directory.rglob("*.rs"):
            relative = path.relative_to(root).as_posix()
            contents = read(relative)
            counts = (contents.lower().count("1cv8c.exe"), contents.count("THIN_OBSERVER_IMAGE"))
            if any(counts):
                actual[relative] = counts
    if actual != expected:
        refuse("the executable basename or identity constant gained an unreviewed reference")


def elf_debug_info_ranges(data: bytes) -> list[tuple[int, int]]:
    """Exclude nonloaded .debug_info metadata; keep .debug_str and other bytes."""
    if not data.startswith(b"\x7fELF\x02\x01"):
        return []

    def field(fmt: str, offset: int) -> int:
        try:
            return struct.unpack_from("<" + fmt, data, offset)[0]
        except struct.error as error:
            raise SystemExit("truncated ELF header") from error

    def span(offset: int, size: int) -> tuple[int, int]:
        end = offset + size
        if end > len(data):
            raise SystemExit("ELF range outside file")
        return offset, end

    shoff, stride, count, names_index = field("Q", 40), field("H", 58), field("H", 60), field("H", 62)
    if shoff == 0 and count == 0:
        return []
    if stride < 64:
        raise SystemExit("ELF section header width")
    span(shoff, stride)
    if count == 0:
        count = field("Q", shoff + 32)
    if names_index == 0xffff:
        names_index = field("I", shoff + 40)
    section_table = span(shoff, count * stride)
    if names_index >= count:
        raise SystemExit("ELF section name table index")
    names_header = shoff + names_index * stride
    if field("I", names_header + 4) != 3:
        raise SystemExit("ELF section name table type")
    start, end = span(field("Q", names_header + 24), field("Q", names_header + 32))
    names = data[start:end]
    allocated, debug = [], []
    protected = [(0, 64), section_table, (start, end)]
    for index in range(count):
        header = shoff + index * stride
        name_offset = field("I", header)
        if name_offset >= len(names):
            raise SystemExit("ELF section name offset")
        name_end = names.find(b"\0", name_offset)
        if name_end == -1:
            raise SystemExit("unterminated ELF section name")
        kind, flags = field("I", header + 4), field("Q", header + 8)
        if kind == 8:
            continue
        section = span(field("Q", header + 24), field("Q", header + 32))
        if flags & 2:
            allocated.append(section)
        if names[name_offset:name_end] == b".debug_info" and kind == 1 and flags == 0:
            debug.append(section)
        else:
            protected.append(section)
    phoff, phstride, phcount = field("Q", 32), field("H", 54), field("H", 56)
    if phcount == 0xffff:
        phcount = field("I", shoff + 44)
    if phcount:
        if phstride < 56:
            raise SystemExit("ELF program header width")
        protected.append(span(phoff, phcount * phstride))
        for index in range(phcount):
            header = phoff + index * phstride
            kind = field("I", header)
            if kind != 0:
                segment = span(field("Q", header + 8), field("Q", header + 32))
                protected.append(segment)
                if kind == 1:
                    allocated.append(segment)
    if any(a < d_end and d < a_end for d, d_end in debug for a, a_end in allocated):
        raise SystemExit("debug_info overlaps loadable ELF bytes")
    if any(a < d_end and d < a_end for d, d_end in debug for a, a_end in protected):
        raise SystemExit("debug_info overlaps ELF metadata or another section")
    return debug


def forbidden_binary_markers(data: bytes, *, windows_observer: bool = False) -> list[bytes]:
    lowered = data.lower()
    declarative = bytearray(lowered)
    for start, end in elf_debug_info_ranges(data):
        declarative[start:end] = b"\0" * (end - start)
    for identifier in EDT_SOURCE_IDS:
        position = 0
        while (position := lowered.find(identifier, position)) != -1:
            end = position + len(identifier)
            if identifier.startswith(b".settings/") or lowered[end:end + 1] not in (b".", b"/", b"$"):
                declarative[position:end] = b"\0" * len(identifier)
            position = end
    # The Windows caller must first prove the reviewed source boundary. Even
    # then, only one compiled basename is expected. A second occurrence is
    # never masked; neither are any of the other platform markers.
    return [
        marker
        for marker in FORBIDDEN_BINARY_MARKERS
        if marker in declarative and not (
            windows_observer and marker == b"1cv8c.exe" and declarative.count(marker) == 1
        )
    ]


def arguments() -> argparse.Namespace:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", required=True)
    parser.add_argument("--archive")
    parser.add_argument("--sbom")
    parser.add_argument("--checksum")
    return parser.parse_args()


def audit_binary(binary: pathlib.Path) -> None:
    data = binary.read_bytes()
    windows_observer = os.name == "nt" and b"1cv8c.exe" in data.lower()
    if windows_observer:
        require_windows_observer_source_boundary(pathlib.Path(__file__).resolve().parent.parent)
    for marker in forbidden_binary_markers(data, windows_observer=windows_observer):
        raise SystemExit(
            f"release binary contains forbidden platform/EDT marker: {marker.decode('ascii')}"
        )

    with tempfile.TemporaryDirectory(prefix="ibcmd-rs-empty-path-") as scratch:
        empty_path = pathlib.Path(scratch) / "path"
        empty_path.mkdir()
        # Do not inherit machine-specific database/platform bindings or allow
        # the audit's dummy target to use the operator's configured credentials.
        settings = pathlib.Path(scratch) / "ibcmd-rs.toml"
        settings.write_text("", encoding="utf-8")
        environment = os.environ.copy()
        environment["PATH"] = str(empty_path)
        environment["IBCMD_RS_CONFIG"] = str(settings)
        for variable in (
            "IBCMD_PATH",
            "JAVA_HOME",
            "JDK_HOME",
            "ECLIPSE_HOME",
            "ONEC_HOME",
            "1C_HOME",
            "IBCMD_RS_PLATFORM",
            "IBCMD_RS_DB_SERVER",
            "IBCMD_RS_DB_USER",
            "IBCMD_DB_PSW",
            "IBCMD_RS_ROW_OVERRIDE_DIR",
        ):
            environment.pop(variable, None)
        result = subprocess.run(
            [str(binary), "--help"],
            env=environment,
            check=True,
            capture_output=True,
            text=True,
        )
        audit_infobase_mode(binary, environment)
    listed = set()
    in_commands = False
    for line in result.stdout.splitlines():
        if line.strip() == "Commands:":
            in_commands = True
            continue
        if in_commands and line.strip() == "Options:":
            break
        match = re.match(r"^\s{2,}([a-z0-9][a-z0-9-]*)(?:\s|$)", line)
        if in_commands and match:
            listed.add(match.group(1))
    exposed = ORACLE_COMMANDS & listed
    if exposed:
        raise SystemExit(f"default release exposes platform-oracle commands: {sorted(exposed)}")
    required = {"convert", "cf", "compatibility", "infobase"}
    if not required <= listed:
        raise SystemExit(f"default release is missing standalone commands: {sorted(required - listed)}")


def audit_infobase_mode(binary: pathlib.Path, environment: dict) -> None:
    """The released `infobase` mode serves `config export|import|apply` and refuses
    unsupported platform operations by name (exit code 1) without launching
    anything: run here with an empty PATH, where no platform could be found."""

    def run(*args: str) -> subprocess.CompletedProcess:
        return subprocess.run(
            [str(binary), "infobase", *args],
            env=environment,
            capture_output=True,
            encoding="utf-8",
            errors="replace",
            timeout=60,
        )

    help_run = run("--help")
    if help_run.returncode != 0 or "export" not in help_run.stdout or "import" not in help_run.stdout:
        raise SystemExit("release `infobase --help` does not describe config export/import")
    for command in ORACLE_INFOBASE_COMMANDS:
        if command in help_run.stdout:
            raise SystemExit(f"release `infobase --help` names the platform-oracle command {command}")
        # an unknown command: exit 2, as the platform's ibcmd
        refused = run("config", command, "--db-server=release-audit.invalid", "--db-name=audit")
        if refused.returncode != 2 or "Указана неполная команда" not in refused.stdout:
            raise SystemExit(f"release `infobase config {command}` is not refused as unknown")
    # What only the platform does is refused by name with exit code 1.
    # `config apply` is served without the platform since 0.4, including
    # explicit dynamic force since 0.5; `infobase create` is served on File,
    # MSSQLServer and PostgreSQL. Extension writes have a target guard.
    for args in (
        ("dump", "--dbms=MSSQLServer", "--db-server=release-audit.invalid", "--db-name=audit"),
    ):
        refused = run(*args)
        if refused.returncode != 1 or "не поддерживается в этой версии ibcmd-rs" not in refused.stderr:
            raise SystemExit(f"release `infobase {' '.join(args[:2])}` is not refused by name with exit code 1")

    # Each supported extension route must reach its own pre-I/O guard even
    # when neither SQL tooling nor the native platform is available on PATH.
    # Managed writes require a complete binding; ordinary apply requires an
    # explicitly identified, measured platform build instead.
    failed_operation = 0xFFFFFFFF if os.name == "nt" else 255
    target = ("--dbms=MSSQLServer", "--db-server=release-audit.invalid", "--db-name=audit", "--extension=E")
    cases = (
        ("managed import", ("config", "import", *target, "audit-nonexistent-extension-source"),
         "extension writes require --cluster-id"),
        ("direct apply", ("config", "apply", *target),
         "ordinary extension apply requires the exact measured platform build"),
        ("managed apply missing cluster-id",
         ("config", "apply", *target, "--infobase-id=00000000-0000-0000-0000-000000000002"),
         "extension writes require --cluster-id"),
        ("managed apply missing infobase-id",
         ("config", "apply", *target, "--cluster-id=00000000-0000-0000-0000-000000000001"),
         "extension writes require --infobase-id"),
        ("direct apply unmeasured build", ("config", "apply", *target, "--platform=8.5.1.1150"),
         "unmeasured ordinary extension apply build 8.5.1.1150"),
    )
    for route, args, diagnostic in cases:
        refused = run(*args)
        if refused.returncode != failed_operation or diagnostic not in refused.stderr:
            raise SystemExit(f"release extension {route} did not enforce its pre-I/O target guard")


def audit_sbom(sbom_path: pathlib.Path) -> dict:
    bom = json.loads(sbom_path.read_text(encoding="utf-8"))
    audit_sbom_document(bom)
    return bom


def audit_sbom_document(bom: dict) -> None:
    if bom.get("bomFormat") != "CycloneDX" or bom.get("specVersion") != "1.5":
        raise SystemExit("release SBOM is not deterministic CycloneDX 1.5 JSON")
    root = bom.get("metadata", {}).get("component", {})
    if root.get("name") != "ibcmd-rs":
        raise SystemExit("release SBOM does not identify ibcmd-rs as its root component")
    root_components = [root] + [component for component in bom.get("components", [])
                                if component.get("name") == "ibcmd-rs"]
    if any(component.get("licenses") != [{"expression": "MIT"}]
           for component in root_components):
        raise SystemExit("release SBOM must identify the ibcmd-rs root license as MIT")
    names = "\n".join(
        str(component.get("name", "")) for component in bom.get("components", [])
    ).lower()
    for marker in ("eclipse", "osgi", "java", "jni", "1cv8"):
        if marker in names:
            raise SystemExit(f"release SBOM contains forbidden dependency marker: {marker}")
    formatter = [component for component in bom.get("components", [])
                 if component.get("name") == "ibcmd-number-format"]
    if len(formatter) != 1 or formatter[0].get("licenses") != [
        {"expression": "GPL-2.0-only WITH Classpath-exception-2.0"}
    ]:
        raise SystemExit("release SBOM must identify the number formatter and its actual license")
    # The native compressor has its own license, distinct from libz-sys.
    wrappers = [component for component in bom.get("components", [])
                if component.get("name") == "libz-sys"]
    wrapper_ref = "pkg:cargo/libz-sys@1.1.20"
    if len(wrappers) != 1 or any(wrappers[0].get(key) != expected for key, expected in {
        "type": "library", "version": "1.1.20", "bom-ref": wrapper_ref, "purl": wrapper_ref,
        "licenses": [{"expression": "MIT OR Apache-2.0"}],
    }.items()):
        raise SystemExit("release SBOM must identify the locked libz-sys wrapper")
    native = [component for component in bom.get("components", [])
              if component.get("name") == "zlib"]
    native_ref = "pkg:generic/zlib@1.3.1"
    if len(native) != 1 or any(native[0].get(key) != expected for key, expected in {
        "type": "library", "version": "1.3.1", "bom-ref": native_ref, "purl": native_ref,
        "licenses": [{"expression": "Zlib"}],
    }.items()):
        raise SystemExit("release SBOM must identify the bundled zlib 1.3.1 and its actual license")
    wrapper_edges = [item for item in bom.get("dependencies", []) if item.get("ref") == wrapper_ref]
    native_edges = [item for item in bom.get("dependencies", []) if item.get("ref") == native_ref]
    wrapper_dependencies = wrapper_edges[0].get("dependsOn") if len(wrapper_edges) == 1 else None
    if (not isinstance(wrapper_dependencies, list) or wrapper_dependencies.count(native_ref) != 1
            or native_edges != [{"ref": native_ref, "dependsOn": []}]):
        raise SystemExit("release SBOM is missing the exact bundled zlib dependency edge")


def audit_archive(archive_path: pathlib.Path, binary: pathlib.Path, sbom: dict | None,
                  source_root: pathlib.Path | None = None) -> None:
    source_root = source_root or pathlib.Path(__file__).resolve().parent.parent
    with zipfile.ZipFile(archive_path) as archive:
        names = archive.namelist()
        if names != sorted(names) or len(names) != len(set(names)):
            raise SystemExit("release archive entries must be sorted and unique")
        roots = {name.split("/", 1)[0] for name in names}
        if len(roots) != 1:
            raise SystemExit("release archive must contain one versioned root directory")
        root = next(iter(roots))
        expected = {
            f"{root}/LICENSE",
            f"{root}/README.md",
            f"{root}/compatibility/matrix.json",
            f"{root}/compatibility/matrix.schema.json",
            f"{root}/ibcmd-rs",
            f"{root}/sbom.cdx.json",
        }
        formatter_sources = ("Cargo.toml", "src/lib.rs", "src/parse.rs", "LICENSE", "NOTICE.md")
        expected.update(f"{root}/third-party/ibcmd-number-format/{name}"
                        for name in formatter_sources)
        expected.update(f"{root}/third-party/morph1c/{name}"
                        for name in ("LICENSE-APACHE", "NOTICE.md"))
        expected.add(f"{root}/third-party/zlib/LICENSE")
        if any(name.endswith("/ibcmd-rs.exe") for name in names):
            expected.remove(f"{root}/ibcmd-rs")
            expected.add(f"{root}/ibcmd-rs.exe")
        if set(names) != expected:
            unexpected = sorted(set(names) - expected)
            missing = sorted(expected - set(names))
            raise SystemExit(
                f"release archive allowlist mismatch; unexpected={unexpected}, missing={missing}"
            )
        for name in names:
            lowered = name.lower()
            if lowered.endswith(FORBIDDEN_ARCHIVE_SUFFIXES):
                raise SystemExit(f"release archive contains forbidden payload: {name}")
        license_text = (source_root / "LICENSE").read_text(encoding="utf-8").replace("\r\n", "\n").replace("\r", "\n")
        if archive.read(f"{root}/LICENSE") != license_text.encode("utf-8"):
            raise SystemExit("release root MIT license differs from repository LICENSE")
        for name in formatter_sources:
            source = source_root / "crates/ibcmd-number-format" / name
            text = source.read_text(encoding="utf-8").replace("\r\n", "\n").replace("\r", "\n")
            if archive.read(f"{root}/third-party/ibcmd-number-format/{name}") != text.encode("utf-8"):
                raise SystemExit(f"release number formatter source/notice differs: {name}")
        for name in ("LICENSE-APACHE", "NOTICE.md"):
            source = source_root / "crates/ibcmd-edt/vendor/morph1c" / name
            text = source.read_text(encoding="utf-8").replace("\r\n", "\n").replace("\r", "\n")
            if archive.read(f"{root}/third-party/morph1c/{name}") != text.encode("utf-8"):
                raise SystemExit(f"release morph1c license/notice differs: {name}")
        zlib_license = (source_root / "crates/ibcmd-native-deflate/ZLIB-LICENSE").read_text(encoding="utf-8")
        zlib_license = zlib_license.replace("\r\n", "\n").replace("\r", "\n")
        if archive.read(f"{root}/third-party/zlib/LICENSE") != zlib_license.encode("utf-8"):
            raise SystemExit("release zlib license differs from the pinned source notice")
        binary_members = [
            name for name in names if name.endswith("/ibcmd-rs") or name.endswith("/ibcmd-rs.exe")
        ]
        if len(binary_members) != 1 or archive.read(binary_members[0]) != binary.read_bytes():
            raise SystemExit("release archive binary is missing or differs from the audited binary")
        sbom_members = [name for name in names if name.endswith("/sbom.cdx.json")]
        if len(sbom_members) != 1:
            raise SystemExit("release archive must contain exactly one CycloneDX SBOM")
        archived_sbom = json.loads(archive.read(sbom_members[0]))
        audit_sbom_document(archived_sbom)
        if sbom is not None and archived_sbom != sbom:
            raise SystemExit("release archive SBOM differs from the audited SBOM")


def audit_checksum(archive: pathlib.Path, checksum: pathlib.Path) -> None:
    fields = checksum.read_text(encoding="ascii").strip().split()
    expected = hashlib.sha256(archive.read_bytes()).hexdigest()
    if len(fields) != 2 or fields[0] != expected or fields[1] != archive.name:
        raise SystemExit("release SHA-256 sidecar does not match the archive")


def main() -> None:
    args = arguments()
    binary = pathlib.Path(args.binary).resolve()
    audit_binary(binary)
    sbom = audit_sbom(pathlib.Path(args.sbom).resolve()) if args.sbom else None
    if args.archive:
        archive = pathlib.Path(args.archive).resolve()
        audit_archive(archive, binary, sbom)
        if args.checksum:
            audit_checksum(archive, pathlib.Path(args.checksum).resolve())
    print(f"audited standalone release binary: {binary}")


if __name__ == "__main__":
    main()
