"""File acceptance contract with in-memory CLI receipts and index witnesses."""
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

import db_acceptance_adapters as adapters


CLIENT = "ClientOrdinaryApplication"
MODULE = "CommonModules/CovServer_true.xml"
MARKER = "0123456789abcdef" * 2
ACTIVE = sha256(b"CONFIG").hexdigest()
EMPTY = sha256().hexdigest()
GENERATION = "2e6bfe1e-3369-4a23-9f2c-b00f812865d4"


def reply(code=0, stdout="", stderr=""):
    return subprocess.CompletedProcess([], code, stdout.encode(), stderr.encode())


def witness(marker=MARKER, active=ACTIVE, staged=EMPTY):
    return reply(stdout=f"{marker} {active} {staged}\n")


class FileAcceptance(unittest.TestCase):
    def setUp(self):
        process = patch.object(adapters.subprocess, "run")
        self.run_process = process.start()
        self.addCleanup(process.stop)
        self.work = Path("db-acceptance-" + MARKER)
        with patch.object(Path, "resolve", autospec=True, side_effect=lambda p, **kw: p):
            self.db = adapters.FileAdapter(Path("ibcmd-rs"), "8.3.27.2214", self.work,
                                           MARKER, Path("acceptance_snapshot"))
        self.source = self.work / "edited"

    def test_partial_refusal_matches_the_requested_field(self):
        # Observed on all three builds in the File pilot.
        self.run_process.return_value = reply(1, stderr=(
            '[ERROR] CommonModule missing property FieldId("CommonModule.ClientOrdinaryApplication")\n'
            '[ERROR] Импорт файлов конфигурации из XML завершен с ошибкой\n'
        ))
        self.assertEqual(self.db.stage(self.source, partial=MODULE, expected_field=CLIENT),
                         "invalid_input")
        self.assertEqual(self.run_process.call_args.args[0], [
            self.db.binary, "--telemetry", "infobase", "config", "import", "files",
            "--db-path=" + str(self.work / ("file-" + MARKER)), "--platform=8.3.27.2214",
            "--base-dir=" + str(self.source), "--partial", MODULE,
        ])

    def test_full_catalog_self_check_requires_one_path_and_an_absent_check_unique(self):
        path = "Catalogs/CovTemplate.xml"
        error = ("[ERROR] не удалось загрузить дерево поверх конфигурации файловой базы: "
                 "the loaded file does not export back to the edited tree -- "
                 "the compiler does not write these faithfully yet, so nothing was written: " + path)
        summary = "\n[ERROR] Импорт конфигурации из XML завершен с ошибкой\n"
        xml = ('<MetaDataObject xmlns="test"><Catalog><Properties><Name>CovTemplate</Name>'
               '{}</Properties></Catalog></MetaDataObject>')

        def stage(message=error, field="CheckUnique", partial=None, prop=""):
            self.run_process.return_value = reply(1, stderr=message + summary)
            with patch.object(Path, "read_bytes", autospec=True,
                              return_value=xml.format(prop).encode()) as read:
                result = self.db.stage(self.source, partial=partial, expected_field=field)
                read.assert_called_once_with(self.source / path)
                return result

        self.assertEqual(stage(), "invalid_input")
        for change in (dict(message=error.replace(path, "Catalogs/Other.xml")),
                       dict(message=error + ", CommonModules/Other.xml"),
                       dict(message=error + "\n[ERROR] disk full"),
                       dict(message="[ERROR] disk full: " + path),
                       dict(message='[ERROR] missing property FieldId("Catalog.CheckUnique")'),
                       dict(partial=path), dict(field=None), dict(field="Autonumbering"),
                       dict(prop="<CheckUnique/>"), dict(prop="<CheckUnique>false</CheckUnique>")):
            with self.subTest(change=change), self.assertRaises(adapters.FileCommandError):
                stage(**change)

    def test_full_catalog_empty_scalar_requires_matching_input_and_compile_error(self):
        from db_acceptance import cases
        import property_pilot as pilot

        matrix = list(cases())
        prefix = "[ERROR] не удалось загрузить дерево поверх конфигурации файловой базы: "
        summary = "[ERROR] Импорт конфигурации из XML завершен с ошибкой"
        legacy = (prefix + "the loaded file does not export back to the edited tree -- "
                  "the compiler does not write these faithfully yet, so nothing was written: "
                  + pilot.CATALOG)
        for index, field, old in ((17, "CheckUnique", "true"), (20, "CheckUnique", "false"),
                                  (23, "Autonumbering", "true"), (26, "Autonumbering", "false"),
                                  (29, "CodeLength", "9"), (32, "CodeLength", "11"),
                                  (35, "LevelCount", "2"), (38, "LevelCount", "3")):
            case = matrix[index]
            self.assertEqual(case, pilot.Case("full_file", field, old, ""))
            original = ('<MetaDataObject xmlns="test"><Catalog><Properties><Name>CovTemplate</Name>\n'
                        f'<{field}>{old}</{field}>\n</Properties></Catalog></MetaDataObject>').encode()
            with patch.object(Path, "read_bytes", return_value=original), \
                    patch.object(Path, "write_bytes") as write:
                pilot.edit(self.source, case)
            edited, = write.call_args.args
            empty = f"<{field}></{field}>".encode()
            self.assertIn(empty, edited)
            error = prefix + "failed to compile the edited objects: expected one scalar " + field
            other = "Autonumbering" if field == "CheckUnique" else "CheckUnique"

            def stage(data=edited, message=error, expected=field, partial=None):
                self.run_process.return_value = reply(4294967295, stderr=f"{message}\n{summary}\n")
                with patch.object(Path, "read_bytes", autospec=True, return_value=data) as read:
                    result = self.db.stage(self.source, partial=partial, expected_field=expected)
                    read.assert_called_once_with(self.source / pilot.CATALOG)
                    return result

            with self.subTest(index=index):
                self.assertEqual(stage(), "invalid_input")
            nil = f'<{field} xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:nil="true"/>'
            nested = f"<{field}><Value/></{field}>"
            for change in (dict(data=original), dict(data=edited.replace(empty, b"")),
                           dict(data=edited.replace(empty, empty * 2)),
                           dict(data=edited.replace(empty, nil.encode())),
                           dict(data=edited.replace(empty, nested.encode())),
                           dict(expected=other), dict(expected=None), dict(partial=pilot.CATALOG),
                           dict(message=error.replace(field, other)), dict(message=legacy),
                           dict(message=error + "\n[ERROR] disk full"),
                           dict(message=prefix + "expected one scalar " + field)):
                with self.subTest(index=index, change=change), self.assertRaises(adapters.FileCommandError):
                    stage(**change)

    def test_partial_catalog_refusal_checks_selected_path_owner_scalar_and_summary(self):
        from db_acceptance import cases
        import property_pilot as pilot

        matrix = list(cases())
        summary = "[ERROR] Импорт файлов конфигурации из XML завершен с ошибкой"
        for number in (41, 44, 47, 50, 53, 56, 59, 62):
            case = matrix[number]
            self.assertEqual((case.operation, case.path, case.new), ("partial_file", pilot.CATALOG, None))
            field = case.field
            missing = f'[ERROR] Catalog missing property FieldId("Catalog.{field}")'
            empty = f"[ERROR] expected one scalar {field}"
            xml = ('<MetaDataObject xmlns="test"><Catalog><Properties><Name>CovTemplate</Name>'
                   '{}</Properties></Catalog></MetaDataObject>')
            tag = f"<{field}/>"

            def stage(message=missing, path=case.path, template=xml, scalar="", trailer=summary):
                self.run_process.return_value = reply(4294967295, stderr=f"{message}\n{trailer}\n[REPORT] sent\n")
                with patch.object(Path, "read_bytes", autospec=True,
                                  return_value=template.format(scalar).encode()) as read:
                    result = self.db.stage(self.source, partial=path, expected_field=field)
                    read.assert_called_once_with(self.source / case.path)
                    return result

            with self.subTest(number=number):
                self.assertEqual(stage(), "invalid_input")
                self.assertEqual(stage(message=empty, scalar=tag), "invalid_input")
            for change in (dict(path=pilot.MODULE), dict(path="Catalogs/Other.xml"),
                           dict(template=xml.replace("CovTemplate", "Other")),
                           dict(template=xml.replace("Catalog", "Document")),
                           dict(message=missing.replace("Catalog", "CommonModule")),
                           dict(message=missing.replace(field, "Other")),
                           dict(message=missing + ": other"), dict(trailer=""),
                           dict(trailer=summary + "\n[ERROR] disk full"),
                           dict(scalar=tag), dict(scalar=f"<{field}>{case.old}</{field}>"),
                           dict(message=empty), dict(message=empty, scalar=tag * 2),
                           dict(message=empty, scalar=f'<{field} nil="true"/>')):
                with self.subTest(number=number, change=change), self.assertRaises(adapters.FileCommandError):
                    stage(**change)

    def test_other_failures_are_not_expected_refusals(self):
        for error in ("Catalog: missing required property <CheckUnique>",
                      "Catalog: missing required property <CodeLength>\n[ERROR] disk full"):
            with self.subTest(error=error), self.assertRaises(RuntimeError):
                self.run_process.return_value = reply(1, stderr=(
                    f"[ERROR] {error}\n[ERROR] Импорт конфигурации из XML завершен с ошибкой\n"
                ))
                self.db.stage(self.source, expected_field="CodeLength")

    def test_unsupported_selected_catalog_is_not_an_input_refusal(self):
        self.run_process.return_value = reply(1, stderr=(
            "[ERROR] selected Catalog descriptor compilation is not yet supported on this backend; "
            "nothing written\n[ERROR] Импорт файлов конфигурации из XML завершен с ошибкой\n"
        ))
        with self.assertRaises(NotImplementedError):
            self.db.stage(self.source, partial="Catalogs/CovTemplate.xml", expected_field="CodeLength")

    def test_first_publication_seeds_the_index_from_a_read_only_stream(self):
        receipt = {"apply": {"ok": True, "nothing_to_apply": False, "generation": GENERATION}}
        self.run_process.side_effect = [reply(), witness()]
        with patch.object(Path, "exists", return_value=False), \
                patch.object(Path, "read_bytes", return_value=json.dumps(receipt).encode()), \
                patch.object(Path, "open", autospec=True, return_value=BytesIO(b"seed")) as opened:
            self.db.create(self.source)
        opened.assert_called_once_with(self.work / ("seed-" + MARKER) / "1Cv8.1CD", "rb")
        seed = self.run_process.call_args
        self.assertEqual(seed.args[0], [self.db.helper, "seed", MARKER])
        self.assertIs(seed.kwargs["stdin"], opened.return_value)
        self.assertTrue(opened.return_value.closed)
        self.assertEqual(self.db.generation, GENERATION)

    def test_covbase_uuid_selects_the_same_catalog_for_seed_and_every_read(self):
        base_uuid = "193974b9-daaa-5b64-9d7e-cf3491c0991d"
        receipt = {"apply": {"ok": True, "nothing_to_apply": False, "generation": GENERATION}}
        self.run_process.side_effect = [witness(), witness(), reply(1, stderr="index changed")]
        with patch.object(self.db, "_command", return_value=receipt), \
                patch.object(Path, "exists", return_value=False), \
                patch.object(Path, "open", return_value=BytesIO(b"seed")), \
                patch.object(adapters, "file_hash", return_value=ACTIVE):
            self.db.create(self.work / "base", catalog_uuid=base_uuid)
            self.assertEqual(self.db.snapshot()["marker"], MARKER)
            with self.assertRaisesRegex(RuntimeError, "File marker/index check failed"):
                self.db.snapshot()
        self.assertEqual([call.args[0] for call in self.run_process.call_args_list],
                         [[self.db.helper, action, MARKER, base_uuid] for action in ("seed", "read", "read")])

    def test_snapshot_preserves_separate_config_and_backup_evidence(self):
        self.run_process.return_value = witness()
        with patch.object(Path, "exists", return_value=True), \
                patch.object(Path, "open", side_effect=[BytesIO(b"db"), BytesIO(b"backup")]):
            state = self.db.snapshot()
        self.assertEqual(self.run_process.call_args.args[0], [self.db.helper, "read", MARKER])
        self.assertEqual(state, dict(marker=MARKER, active=ACTIVE, staged=EMPTY,
                                     database=sha256(b"db").hexdigest(),
                                     backup=sha256(b"backup").hexdigest(), generation=None))

    def test_invalid_marker_index_or_digest_fails_before_hashing_files(self):
        index_error = reply(1, stderr="unrelated File control row or its index changed")
        for result in (index_error, witness("0" * 32), witness(MARKER, ACTIVE[:-1], "0" + EMPTY)):
            with self.subTest(result=result), patch.object(adapters, "file_hash") as digest, \
                    patch.object(Path, "exists", return_value=False), self.assertRaises(RuntimeError):
                self.run_process.return_value = result
                self.db.snapshot()
            digest.assert_not_called()

    def test_successful_repeat_requires_a_consistent_apply_receipt(self):
        self.db.generation = GENERATION
        self.run_process.return_value = reply()
        self.assertIsNone(self.db.stage(self.source, partial=MODULE))
        report = dict(ok=True, backend="file-infobase-own-apply", generation=GENERATION,
                      nothing_to_apply=True)
        with patch.object(Path, "read_bytes", return_value=json.dumps(report).encode()):
            self.db.apply()
        self.assertEqual(self.db.generation, GENERATION)
        report["nothing_to_apply"] = False
        with patch.object(Path, "read_bytes", return_value=json.dumps(report).encode()), \
                self.assertRaisesRegex(RuntimeError, "generation"):
            self.db.apply()


if __name__ == "__main__":
    unittest.main()
