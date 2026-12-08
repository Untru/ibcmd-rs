import importlib.util
import json
from pathlib import Path
import subprocess
import struct
import sys
import tempfile
import tomllib
import unittest
from unittest import mock
import zipfile

source = Path(__file__).resolve().parents[2] / "scripts" / "audit_release.py"
spec = importlib.util.spec_from_file_location("audit_release", source)
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


class ExtensionCommandBoundary(unittest.TestCase):
    target = ("--dbms=MSSQLServer", "--db-server=release-audit.invalid", "--db-name=audit", "--extension=E")
    cases = {
        ("config", "import", *target, "audit-nonexistent-extension-source"):
            "extension writes require --cluster-id",
        ("config", "apply", *target):
            "ordinary extension apply requires the exact measured platform build",
        ("config", "apply", *target, "--infobase-id=00000000-0000-0000-0000-000000000002"):
            "extension writes require --cluster-id",
        ("config", "apply", *target, "--cluster-id=00000000-0000-0000-0000-000000000001"):
            "extension writes require --infobase-id",
        ("config", "apply", *target, "--platform=8.5.1.1150"):
            "unmeasured ordinary extension apply build 8.5.1.1150",
    }

    def exercise(self, changed=None):
        failed = 0xFFFFFFFF if audit.os.name == "nt" else 255
        calls = []
        environment = {"PATH": ""}

        def run(args, **kwargs):
            self.assertIs(kwargs["env"], environment)
            self.assertEqual(kwargs["timeout"], 60)
            command = tuple(args[2:])
            calls.append(command)
            if command == ("--help",):
                result = (0, "export import", "")
            elif command[0] == "dump":
                result = (1, "", "не поддерживается в этой версии ibcmd-rs")
            elif command[:2] in [("config", "roundtrip"), ("config", "sweep")]:
                result = (2, "Указана неполная команда", "")
            elif command[:2] in [("config", "import"), ("config", "apply")]:
                # Identify the route independently of the safe dummy hostname so
                # that an old audit fails on the changed direct-apply contract.
                route = tuple(arg for arg in command if not arg.startswith("--db-server="))
                expected = {tuple(arg for arg in case if not arg.startswith("--db-server=")): message
                            for case, message in self.cases.items()}
                self.assertIn(route, expected)
                result = (failed, "", expected[route])
                if changed and command == changed[0]:
                    result = changed[1:]
            else:
                self.fail(f"unexpected audit command: {command}")
            return subprocess.CompletedProcess(args, *result)

        with mock.patch.object(audit.subprocess, "run", side_effect=run):
            audit.audit_infobase_mode(Path("binary"), environment)
        return calls

    def test_extension_commands_require_target_binding_in_an_empty_path(self):
        calls = self.exercise()
        self.assertCountEqual([args for args in calls
                               if args[:2] in [("config", "import"), ("config", "apply")]], self.cases)

    def test_extension_audit_rejects_success_old_refusal_and_wrong_failure(self):
        failed = 0xFFFFFFFF if audit.os.name == "nt" else 255
        for command, message in self.cases.items():
            wrong_route = next(guard for guard in self.cases.values() if guard != message)
            for result in [(0, "", ""), (1, "", "не поддерживается в этой версии ibcmd-rs"),
                           (-9, "", message), (failed, message, ""),
                           (failed, "", "cannot launch external program"),
                           (failed, "", wrong_route)]:
                with self.subTest(command=command, result=result):
                    with self.assertRaises(SystemExit):
                        self.exercise((command, *result))

    def test_binary_audit_does_not_inherit_target_configuration(self):
        inherited = {
            "IBCMD_RS_CONFIG": "operator.toml",
            "IBCMD_RS_PLATFORM": "8.3.27.2214",
            "IBCMD_RS_DB_SERVER": "operator-server",
            "IBCMD_RS_DB_USER": "operator-user",
            "IBCMD_DB_PSW": "dummy-password",
            "IBCMD_RS_ROW_OVERRIDE_DIR": "research-rows",
            "IBCMD_PATH": "platform-bin",
        }
        seen_scratch = []

        def boundary(binary, environment):
            settings = Path(environment["IBCMD_RS_CONFIG"])
            empty_path = Path(environment["PATH"])
            self.assertEqual(settings.read_bytes(), b"")
            self.assertEqual(list(empty_path.iterdir()), [])
            self.assertEqual(settings.parent, empty_path.parent)
            for variable in inherited.keys() - {"IBCMD_RS_CONFIG"}:
                self.assertNotIn(variable, environment)
            seen_scratch.append(settings.parent)

        with tempfile.TemporaryDirectory() as directory:
            binary = Path(directory) / "ibcmd-rs.exe"
            binary.write_bytes(b"test fixture")
            help_text = "Commands:\n  convert\n  cf\n  compatibility\n  infobase\nOptions:\n"
            # Patch the audit's OS facade rather than clearing/restoring the
            # process environment (Windows cannot restore empty values).
            fake_os = mock.Mock(wraps=audit.os, environ={**audit.os.environ, **inherited})
            with mock.patch.object(audit, "os", fake_os), \
                 mock.patch.object(audit.subprocess, "run", return_value=subprocess.CompletedProcess([], 0, help_text, "")), \
                 mock.patch.object(audit, "audit_infobase_mode", side_effect=boundary):
                audit.audit_binary(binary)
                for variable, value in inherited.items():
                    self.assertEqual(audit.os.environ[variable], value)
        self.assertEqual(len(seen_scratch), 1)
        self.assertFalse(seen_scratch[0].exists())


class MarkerBoundary(unittest.TestCase):
    def test_windows_managed_observer_is_the_only_platform_marker_exception(self) -> None:
        data = b"1CV8C.EXE 1CV8.EXE ibcmd.exe designer.exe"
        self.assertEqual(len(audit.forbidden_binary_markers(data)), 4)
        self.assertCountEqual(
            audit.forbidden_binary_markers(data, windows_observer=True),
            [b"1cv8.exe", b"ibcmd.exe", b"designer.exe"],
        )

    def test_windows_observer_exception_refuses_multiple_binary_occurrences(self) -> None:
        data = b"1cv8c.exe\0another use\0" + b"1CV8C.EXE"
        self.assertIn(b"1cv8c.exe", audit.forbidden_binary_markers(data, windows_observer=True))

    def test_managed_observer_source_boundary_accepts_only_audited_identity(self) -> None:
        repo = source.parent.parent
        audit.require_windows_observer_source_boundary(repo)
        with tempfile.TemporaryDirectory(prefix="observer-audit-") as temp:
            fixture = Path(temp)
            for path in audit.WINDOWS_OBSERVER_SOURCE_FIXTURE_PATHS:
                target = fixture / path
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes((repo / path).read_bytes())
            audit.require_windows_observer_source_boundary(fixture)
            # An additional reference, even if its binary constant were
            # deduplicated, is not covered by the observer exception.
            unexpected = fixture / "src" / "unreviewed.rs"
            unexpected.write_text('const OTHER: &str = "1CV8C.EXE";\n', encoding="utf-8")
            with self.assertRaisesRegex(SystemExit, "observer source boundary"):
                audit.require_windows_observer_source_boundary(fixture)
            unexpected.unlink()
            # An altered identity consumer cannot inherit the old approval.
            target = fixture / audit.WINDOWS_OBSERVER_NATIVE_SOURCE
            target.write_bytes(target.read_bytes() + b"\n// unreviewed source change\n")
            with self.assertRaisesRegex(SystemExit, "observer source boundary"):
                audit.require_windows_observer_source_boundary(fixture)

    def elf_fixture(self):
        return bytearray.fromhex((source.parent.parent / "tests/fixtures/elf-debug-numeric.hex").read_text(encoding="ascii"))

    def test_numeric_debug_reference_is_distinct_from_loaded_bytes_and_strings(self):
        numeric = self.elf_fixture()
        self.assertIn(b".jar", numeric)
        self.assertEqual(audit.forbidden_binary_markers(numeric), [])
        for offset in (384, 416):
            data = self.elf_fixture()
            data[offset:offset + 4] = b".jar"
            self.assertIn(b".jar", audit.forbidden_binary_markers(data))

    def test_allocated_debug_info_is_scanned_and_load_segment_overlap_refuses(self):
        data = self.elf_fixture()
        struct.pack_into("<Q", data, 200, 2)
        self.assertIn(b".jar", audit.forbidden_binary_markers(data))
        data = self.elf_fixture()
        struct.pack_into("<Q", data, 592, 408)
        with self.assertRaisesRegex(SystemExit, "overlaps loadable"):
            audit.forbidden_binary_markers(data)

    def test_malformed_ranges_and_names_refuse_without_masking(self):
        for offset, value in ((216, 1 << 63), (320, (1 << 64) - 1)):
            data = self.elf_fixture()
            struct.pack_into("<Q", data, offset, value)
            with self.assertRaises(SystemExit):
                audit.forbidden_binary_markers(data)

    def test_extended_header_counts_use_the_actual_section_zero_fields(self):
        data = self.elf_fixture()
        for offset, value in ((60, 0), (62, 0xffff), (56, 0xffff)):
            struct.pack_into("<H", data, offset, value)
        struct.pack_into("<Q", data, 96, 5)
        struct.pack_into("<I", data, 104, 4)
        struct.pack_into("<I", data, 108, 1)
        self.assertEqual(audit.forbidden_binary_markers(data), [])

    def test_debug_cannot_hide_headers_string_table_or_other_section_payloads(self):
        for offset in (64, 416, 432, 560):
            data = self.elf_fixture()
            struct.pack_into("<Q", data, 216, offset)
            with self.assertRaises(SystemExit):
                audit.forbidden_binary_markers(data)

    def test_nonnull_program_payloads_cannot_alias_debug_or_escape_file_bounds(self):
        for kind in (3, 2, 4, 7, 0x6fffffff):
            for offset in (400, (1 << 64) - 1):
                data = self.elf_fixture()
                struct.pack_into("<I", data, 560, kind)
                struct.pack_into("<Q", data, 568, offset)
                struct.pack_into("<Q", data, 592, 8)
                with self.assertRaises(SystemExit):
                    audit.forbidden_binary_markers(data)

    def test_source_ids_are_accepted_but_do_not_mask_any_runtime_marker(self):
        project = b" ".join(audit.EDT_SOURCE_IDS)
        self.assertEqual(audit.forbidden_binary_markers(project), [])
        for marker in audit.FORBIDDEN_BINARY_MARKERS:
            payload = marker if marker != b"org.eclipse" else b"org.eclipse.equinox.launcher"
            self.assertIn(marker, audit.forbidden_binary_markers(project + b" " + payload))

    def test_arbitrary_eclipse_source_id_is_not_allowed(self):
        self.assertIn(b"org.eclipse", audit.forbidden_binary_markers(b"org.eclipse.unknown.builder"))

    def test_allowed_ids_cannot_mask_extended_package_or_class_names(self):
        for identifier in audit.EDT_SOURCE_IDS:
            if identifier.startswith(b".settings/"):
                continue
            for suffix in (b".evil.Launcher", b"/Runtime", b"$Runtime"):
                self.assertIn(b"org.eclipse", audit.forbidden_binary_markers(identifier + suffix))

    def test_source_preferences_path_is_distinct_from_runtime_package(self):
        self.assertEqual(audit.forbidden_binary_markers(b".settings/org.eclipse.core.resources.prefs.ibcmd-provenance/"), [])
        self.assertIn(b"org.eclipse", audit.forbidden_binary_markers(b"org.eclipse.core.resources.prefs.evil.Launcher"))


def add_zlib_fixture(bom):
    bom["components"].extend([
        {"type": "library", "name": "libz-sys", "version": "1.1.20", "bom-ref": "pkg:cargo/libz-sys@1.1.20",
         "purl": "pkg:cargo/libz-sys@1.1.20",
         "licenses": [{"expression": "MIT OR Apache-2.0"}]},
        {"type": "library", "name": "zlib", "version": "1.3.1",
         "bom-ref": "pkg:generic/zlib@1.3.1", "purl": "pkg:generic/zlib@1.3.1",
         "licenses": [{"expression": "Zlib"}]},
    ])
    bom["dependencies"] = [
        {"ref": "pkg:cargo/libz-sys@1.1.20", "dependsOn": ["pkg:generic/zlib@1.3.1"]},
        {"ref": "pkg:generic/zlib@1.3.1", "dependsOn": []},
    ]


class FormatterDistribution(unittest.TestCase):
    def test_package_contains_complete_current_formatter_source_and_rejects_tampering(self):
        root = source.parent.parent
        version = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
        bom = {"bomFormat": "CycloneDX", "specVersion": "1.5",
               "metadata": {"component": {"name": "ibcmd-rs", "licenses": [{"expression": "MIT"}]}},
               "components": [{"name": "ibcmd-number-format", "licenses": [
                   {"expression": "GPL-2.0-only WITH Classpath-exception-2.0"}]}]}
        add_zlib_fixture(bom)
        with tempfile.TemporaryDirectory() as directory:
            directory = Path(directory)
            binary = directory / "ibcmd-rs.exe"
            binary.write_bytes(b"standalone package fixture")
            sbom = directory / "sbom.json"
            sbom.write_text(json.dumps(bom), encoding="utf-8")
            package = directory / "package.zip"
            subprocess.run([sys.executable, str(root / "scripts/package_release.py"),
                            "--binary", str(binary), "--sbom", str(sbom),
                            "--output", str(package), "--version", version,
                            "--target", "x86_64-pc-windows-msvc", "--repository-root", str(root)],
                           check=True, capture_output=True)
            audit.audit_sbom(sbom)
            audit.audit_archive(package, binary, bom)
            audit.audit_checksum(package, package.with_name("package.zip.sha256"))
            with zipfile.ZipFile(package) as archive:
                entries = {name: archive.read(name) for name in archive.namelist()}
            formatter_root = root / "crates/ibcmd-number-format"
            formatter_files = {"Cargo.toml", "LICENSE", "NOTICE.md"} | {
                path.relative_to(formatter_root).as_posix()
                for path in (formatter_root / "src").rglob("*.rs")
            }
            bundled_formatter_files = {
                name.split("/third-party/ibcmd-number-format/", 1)[1]
                for name in entries if "/third-party/ibcmd-number-format/" in name
            }
            self.assertEqual(bundled_formatter_files, formatter_files)
            for suffix in sorted(formatter_files):
                name = next(name for name in entries if name.endswith(
                    "/third-party/ibcmd-number-format/" + suffix))
                changed = directory / (suffix.replace("/", "-") + ".zip")
                with zipfile.ZipFile(changed, "w") as archive:
                    for key, data in sorted(entries.items()):
                        archive.writestr(key, data + b"changed" if key == name else data)
                with self.assertRaisesRegex(SystemExit, "source/notice differs"):
                    audit.audit_archive(changed, binary, bom)
                missing = directory / (suffix.replace("/", "-") + "-missing.zip")
                with zipfile.ZipFile(missing, "w") as archive:
                    for key, data in sorted(entries.items()):
                        if key != name:
                            archive.writestr(key, data)
                with self.assertRaisesRegex(SystemExit, "allowlist mismatch"):
                    audit.audit_archive(missing, binary, bom)
            extra = directory / "extra.zip"
            with zipfile.ZipFile(extra, "w") as archive:
                for key, data in sorted({**entries, f"ibcmd-rs-{version}-x86_64-pc-windows-msvc/third-party/extra.rs": b"unknown"}.items()):
                    archive.writestr(key, data)
            with self.assertRaisesRegex(SystemExit, "allowlist mismatch"):
                audit.audit_archive(extra, binary, bom)
            bom["components"][0]["licenses"][0]["expression"] = "Apache-2.0"
            sbom.write_text(json.dumps(bom), encoding="utf-8")
            with self.assertRaisesRegex(SystemExit, "actual license"):
                audit.audit_sbom(sbom)


class ProjectLicenseDistribution(unittest.TestCase):
    def setUp(self):
        self.root = source.parent.parent
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.binary = self.directory / "ibcmd-rs.exe"
        self.binary.write_bytes(b"standalone license package fixture")
        generator_spec = importlib.util.spec_from_file_location(
            "generate_sbom", self.root / "scripts/generate_sbom.py")
        generator = importlib.util.module_from_spec(generator_spec)
        generator_spec.loader.exec_module(generator)
        self.generator = generator
        root_package = tomllib.loads((self.root / "Cargo.toml").read_text(encoding="utf-8"))["package"]
        formatter_package = tomllib.loads((self.root / "crates/ibcmd-number-format/Cargo.toml").read_text(encoding="utf-8"))["package"]
        root_component = generator.component({**root_package, "id": "root"}, None, "root")
        formatter_component = generator.component({**formatter_package, "id": "formatter"}, None, "root")
        self.bom = {"bomFormat": "CycloneDX", "specVersion": "1.5",
                    "metadata": {"component": root_component},
                    "components": [root_component, formatter_component]}
        add_zlib_fixture(self.bom)
        self.sbom = self.directory / "sbom.json"
        self.sbom.write_text(json.dumps(self.bom), encoding="utf-8")
        self.package = self.directory / "package.zip"
        subprocess.run([sys.executable, str(self.root / "scripts/package_release.py"),
                        "--binary", str(self.binary), "--sbom", str(self.sbom),
                        "--output", str(self.package), "--version", root_package["version"],
                        "--target", "x86_64-pc-windows-msvc", "--repository-root", str(self.root)],
                       check=True, capture_output=True)
        with zipfile.ZipFile(self.package) as archive:
            self.entries = {name: archive.read(name) for name in archive.namelist()}
        self.archive_root = next(iter(self.entries)).split("/", 1)[0]

    def rewritten_archive(self, entries):
        changed = self.directory / "changed.zip"
        with zipfile.ZipFile(changed, "w") as archive:
            for name, data in sorted(entries.items()):
                archive.writestr(name, data)
        return changed

    def test_package_and_generated_sbom_preserve_separate_licenses(self):
        self.assertEqual(self.bom["metadata"]["component"]["licenses"], [{"expression": "MIT"}])
        self.assertEqual(self.bom["components"][1]["licenses"],
                         [{"expression": "GPL-2.0-only WITH Classpath-exception-2.0"}])
        audit.audit_sbom(self.sbom)
        audit.audit_archive(self.package, self.binary, None)
        audit.audit_checksum(self.package, self.package.with_name("package.zip.sha256"))
        paths = {
            "LICENSE": "LICENSE",
            "third-party/ibcmd-number-format/LICENSE": "crates/ibcmd-number-format/LICENSE",
            "third-party/ibcmd-number-format/NOTICE.md": "crates/ibcmd-number-format/NOTICE.md",
            "third-party/morph1c/LICENSE-APACHE": "crates/ibcmd-edt/vendor/morph1c/LICENSE-APACHE",
            "third-party/morph1c/NOTICE.md": "crates/ibcmd-edt/vendor/morph1c/NOTICE.md",
            "third-party/zlib/LICENSE": "crates/ibcmd-native-deflate/ZLIB-LICENSE",
        }
        for member, relative in paths.items():
            expected = (self.root / relative).read_text(encoding="utf-8").encode("utf-8")
            self.assertEqual(self.entries[f"{self.archive_root}/{member}"], expected)

    def test_missing_or_changed_root_license_is_rejected(self):
        name = f"{self.archive_root}/LICENSE"
        missing = {key: value for key, value in self.entries.items() if key != name}
        with self.assertRaisesRegex(SystemExit, "allowlist mismatch"):
            audit.audit_archive(self.rewritten_archive(missing), self.binary, None)
        changed = {**self.entries, name: self.entries[name].replace(b"2026", b"2025")}
        with self.assertRaisesRegex(SystemExit, "root MIT license differs"):
            audit.audit_archive(self.rewritten_archive(changed), self.binary, None)

    def test_missing_or_wrong_root_sbom_license_is_rejected_in_both_inputs(self):
        for licenses in (None, [{"expression": "Apache-2.0"}]):
            with self.subTest(licenses=licenses):
                bom = json.loads(json.dumps(self.bom))
                if licenses is None:
                    del bom["metadata"]["component"]["licenses"]
                else:
                    bom["metadata"]["component"]["licenses"] = licenses
                self.sbom.write_text(json.dumps(bom), encoding="utf-8")
                with self.assertRaisesRegex(SystemExit, "root license as MIT"):
                    audit.audit_sbom(self.sbom)
                changed = {**self.entries, f"{self.archive_root}/sbom.cdx.json": json.dumps(bom).encode("utf-8")}
                with self.assertRaisesRegex(SystemExit, "root license as MIT"):
                    audit.audit_archive(self.rewritten_archive(changed), self.binary, None)

    def test_conflicting_duplicate_root_sbom_license_is_rejected(self):
        self.bom["components"][0] = {**self.bom["components"][0], "licenses": [{"expression": "Apache-2.0"}]}
        self.sbom.write_text(json.dumps(self.bom), encoding="utf-8")
        with self.assertRaisesRegex(SystemExit, "root license as MIT"):
            audit.audit_sbom(self.sbom)

    def test_missing_or_wrong_native_zlib_sbom_record_is_rejected(self):
        for defect in ("missing", "version", "license", "wrapper", "wrapper_type", "wrapper_purl",
                       "edge", "edge_type", "duplicate"):
            with self.subTest(defect=defect):
                bom = json.loads(json.dumps(self.bom))
                zlib = next(component for component in bom["components"] if component["name"] == "zlib")
                if defect == "missing":
                    bom["components"].remove(zlib)
                elif defect == "version":
                    zlib["version"] = "1.3.0"
                elif defect == "license":
                    zlib["licenses"] = [{"expression": "MIT"}]
                elif defect == "wrapper":
                    wrapper = next(component for component in bom["components"] if component["name"] == "libz-sys")
                    wrapper["version"] = "1.1.21"
                elif defect == "wrapper_type":
                    wrapper = next(component for component in bom["components"] if component["name"] == "libz-sys")
                    wrapper["type"] = "application"
                elif defect == "wrapper_purl":
                    wrapper = next(component for component in bom["components"] if component["name"] == "libz-sys")
                    wrapper["purl"] = "pkg:cargo/libz-sys@1.1.21"
                elif defect == "edge":
                    bom["dependencies"][0]["dependsOn"] = []
                elif defect == "edge_type":
                    bom["dependencies"][0]["dependsOn"] = "pkg:generic/zlib@1.3.1"
                else:
                    bom["components"].append(dict(zlib))
                self.sbom.write_text(json.dumps(bom), encoding="utf-8")
                diagnostic = "locked libz-sys" if defect.startswith("wrapper") else "zlib"
                with self.assertRaisesRegex(SystemExit, diagnostic):
                    audit.audit_sbom(self.sbom)
                changed = {**self.entries, f"{self.archive_root}/sbom.cdx.json": json.dumps(bom).encode("utf-8")}
                with self.assertRaisesRegex(SystemExit, diagnostic):
                    audit.audit_archive(self.rewritten_archive(changed), self.binary, None)

    def test_missing_or_changed_zlib_license_is_rejected(self):
        name = f"{self.archive_root}/third-party/zlib/LICENSE"
        missing = {key: value for key, value in self.entries.items() if key != name}
        with self.assertRaisesRegex(SystemExit, "allowlist mismatch"):
            audit.audit_archive(self.rewritten_archive(missing), self.binary, None)
        changed = {**self.entries, name: self.entries[name] + b"changed"}
        with self.assertRaisesRegex(SystemExit, "zlib license differs"):
            audit.audit_archive(self.rewritten_archive(changed), self.binary, None)

    def test_generator_adds_native_component_and_preserves_other_wrapper_edges(self):
        wrapper = next(component for component in self.bom["components"] if component["name"] == "libz-sys")
        expected_native = next(component for component in self.bom["components"] if component["name"] == "zlib")
        components = [dict(wrapper)]
        edges = [{"ref": wrapper["bom-ref"], "dependsOn": ["pkg:cargo/libc@0.2.186"]}]
        self.generator.add_bundled_zlib(components, edges)
        self.assertEqual(components, [wrapper, expected_native])
        self.assertEqual(edges, [
            {"ref": wrapper["bom-ref"], "dependsOn": ["pkg:cargo/libc@0.2.186", "pkg:generic/zlib@1.3.1"]},
            {"ref": "pkg:generic/zlib@1.3.1", "dependsOn": []},
        ])
        wrong_wrapper = {**wrapper, "version": "1.1.21"}
        with self.assertRaisesRegex(SystemExit, "locked libz-sys"):
            self.generator.add_bundled_zlib([wrong_wrapper], edges)


if __name__ == "__main__":
    unittest.main()
