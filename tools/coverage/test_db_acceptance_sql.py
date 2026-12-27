"""Offline SQL acceptance tests. No database, subprocess, or scratch files."""
from pathlib import Path, PureWindowsPath
import stat
import subprocess
import unittest
from unittest.mock import MagicMock, Mock, patch
from uuid import uuid4

import db_acceptance_sql as sql
import property_pilot as pilot


class SqlAcceptance(unittest.TestCase):
    def setUp(self):
        child = patch.object(sql.subprocess, "run", side_effect=AssertionError("external call"))
        self.run_process = child.start()
        self.addCleanup(child.stop)

    def adapter(self, pg=False):
        db = object.__new__(sql.SqlAdapter)
        db.pg = pg
        db.backend = "postgres" if pg else "mssql"
        db.marker = uuid4().hex
        db.name = "ibcmd_accept_" + db.marker
        db.work = Path.cwd()
        db.workspace = db.work.stat()
        db.build = "8.3.27.2214"
        db.identity = (db.name, "123" if pg else str(uuid4()))
        db.removed = False
        db.owner = Mock(return_value=db.identity)
        if not pg:
            db.mssql_files = Mock(return_value=self.lab_files(db))
        db.catalog = "_reference53" if pg else "_Reference53"
        db.baseline_row = None
        db.sql = Mock()
        return db

    @staticmethod
    def lab_files(db):
        work = PureWindowsPath(r"F:\O'Brien\$(case)") / ("db-acceptance-" + db.marker)
        return tuple(work / (db.name + ext) for ext in (".mdf", ".ldf"))

    def test_mssql_requires_explicit_loopback_port_and_disables_sqlcmd_substitution(self):
        binary = Path(sql.__file__).resolve()
        marker = uuid4().hex
        work = MagicMock(spec=Path)
        work.name = "db-acceptance-" + marker
        work.resolve.return_value = work
        with patch.dict(sql.os.environ, {}, clear=True), patch.object(sql.shutil, "which", return_value="sqlcmd"):
            with self.assertRaisesRegex(NotImplementedError, "IBCMD_ACCEPT_MSSQL_PORT"):
                sql.SqlAdapter("MSSQL", binary, "8.3.27.2214", work, marker)
            sql.os.environ["IBCMD_ACCEPT_MSSQL_PORT"] = "51433"
            db = sql.SqlAdapter("MSSQL", binary, "8.3.27.2214", work, marker)
        self.assertIn("-x", db.client_args)
        self.assertIn("-E", db.client_args)
        self.assertEqual(db.client_args[-2:], ["-S", "tcp:127.0.0.1,51433"])
        self.run_process.assert_not_called()

    def test_mssql_requires_f_work_and_absent_regular_files(self):
        db = self.adapter()
        del db.mssql_files
        db.identity = db.removed = None
        paths = self.lab_files(db)
        db.work = paths[0].parent
        live = {}
        normal = Mock(st_mode=stat.S_IFREG, st_nlink=1, st_file_attributes=0)

        def info(path):
            if path == db.work:
                return db.workspace
            if path not in live:
                raise FileNotFoundError
            return live[path]

        with patch.object(PureWindowsPath, "lstat", info, create=True), \
                patch.object(PureWindowsPath, "resolve", lambda p, **kw: p, create=True):
            db.work = PureWindowsPath("D:/") / paths[0].parent.name
            with self.assertRaisesRegex(sql.SqlOperationError, "F:"):
                db.allocate()
            db.work = paths[0].parent
            self.assertEqual(db.mssql_files(present=False), paths)
            for path in paths:
                live[path] = normal
                with self.assertRaisesRegex(sql.SqlOperationError, "unexpected SQL file"):
                    db.allocate()
                live.clear()
            db.sql.assert_not_called()
            live[paths[0]] = normal
            with self.assertRaisesRegex(sql.SqlOperationError, "missing SQL file"):
                db.mssql_files(present=True)
            live[paths[1]] = normal
            self.assertEqual(db.mssql_files(present=True), paths)
            for attrs, links in ((stat.FILE_ATTRIBUTE_REPARSE_POINT, 1), (0, 2)):
                live[paths[1]] = Mock(st_mode=stat.S_IFREG, st_nlink=links, st_file_attributes=attrs)
                with self.assertRaisesRegex(sql.SqlOperationError, "unsafe SQL file"):
                    db.mssql_files(present=True)

    def test_mssql_create_binds_both_paths_and_owner_before_drop(self):
        db = self.adapter()
        del db.owner
        guid = db.identity[1]
        db.identity = db.removed = None
        data, log = self.lab_files(db)

        def manifest(*paths):
            return "\n".join(f"{guid}|{i}|{str(path).encode('utf-16le').hex().upper()}"
                             for i, path in enumerate(paths))

        correct = manifest(data, log)
        wrong = manifest(data, log.with_name("other.ldf"))
        db.sql.side_effect = ["1", "", correct]
        db.allocate()
        query = db.sql.call_args_list[1].args[0]
        for path in (data, log):
            self.assertIn("FILENAME=N'" + str(path).replace("'", "''") + "'", query)
        self.assertIn(" ON PRIMARY ", query)
        self.assertIn(" LOG ON ", query)
        self.assertIn("owner_sid=SUSER_SID()", db.sql.call_args.args[0])
        self.assertIn("sys.master_files", db.sql.call_args.args[0])
        self.assertEqual(db.identity, (db.name, guid))
        for invalid in ("", wrong, manifest(data), manifest(log, data), manifest(data, log, data)):
            db.sql.side_effect = [correct, "4096", "0", invalid]
            with self.assertRaisesRegex(sql.SqlOperationError, "SQL file binding"):
                db.remove()
            self.assertFalse(db.removed)
            self.assertFalse(any(c.args[0].startswith("DROP") for c in db.sql.call_args_list))

        db.identity = db.removed = None
        db.sql.side_effect = ["1", "", wrong]
        with self.assertRaisesRegex(sql.SqlOperationError, "SQL file binding"):
            db.allocate()
        self.assertIsNone(db.identity)
        self.assertIs(db.removed, False)

    def test_mssql_drop_requires_physical_absence_even_when_database_is_gone(self):
        db = self.adapter()
        db.sql.side_effect = ["4096", "0", "", "0"]
        db.mssql_files.side_effect = sql.SqlOperationError("unexpected SQL file")
        with self.assertRaisesRegex(sql.SqlOperationError, "unexpected SQL file"):
            db.remove()
        db.mssql_files.assert_called_once_with(present=False)
        self.assertIs(db.removed, False)

    def test_target_requires_explicit_lab_and_unique_workspace(self):
        binary = Path(sql.__file__).resolve()
        work = binary.parent
        with self.assertRaisesRegex(sql.SqlOperationError, "unsafe workspace"):
            sql.SqlAdapter("MSSQL", binary, "8.3.27.2214", work, uuid4().hex)
        marker = uuid4().hex
        scratch = Mock()
        scratch.name = "db-acceptance-" + marker
        scratch.resolve.return_value = scratch
        with patch.dict(sql.os.environ, {}, clear=True), patch.object(sql.shutil, "which", return_value=None):
            with self.assertRaises(NotImplementedError):
                sql.SqlAdapter("PostgreSQL", binary, "8.5.1.1529", scratch, marker)
        self.run_process.assert_not_called()

    def test_cleanup_requires_matching_owner_idle_database_and_verified_absence(self):
        for pg in (False, True):
            db = self.adapter(pg)
            db.owner.return_value = (db.name, "changed")
            with self.assertRaisesRegex(sql.SqlOperationError, "identity"):
                db.remove()
            db.sql.assert_not_called()
            for busy, exists in (("1", "0"), ("0", "1"), ("0", "0")):
                db = self.adapter(pg)
                db.sql.side_effect = ["4096", busy, "", exists]
                if "1" in (busy, exists):
                    with self.assertRaises(sql.SqlOperationError):
                        db.remove()
                else:
                    db.remove()
                drops = [c for c in db.sql.call_args_list if "DROP" in c.args[0]]
                self.assertEqual(len(drops), int(busy == "0"))
                self.assertEqual(db.removed, busy == exists == "0")
                self.assertEqual(db.size_bytes, 4096)

    def test_collision_or_lost_identity_blocks_without_dropping(self):
        for create in (RuntimeError("collision"), ""):
            db = self.adapter()
            db.identity = db.removed = None
            db.sql.side_effect = ["1", create]
            db.owner.side_effect = RuntimeError("lost access")
            db.remove = Mock()
            with patch.object(sql, "SqlAdapter", return_value=db):
                with self.assertRaisesRegex(RuntimeError, "collision" if create else "lost access"):
                    with sql.open_adapter(*[None] * 5) as opened:
                        opened.allocate()
            self.assertIs(db.removed, False)
            self.assertIsNone(db.identity)
            db.remove.assert_not_called()

    def test_create_timeout_blocks_without_claiming_or_dropping_database(self):
        for pg in (False, True):
            db = self.adapter(pg)
            db.identity = db.removed = None
            db.sql.side_effect = ["1", subprocess.TimeoutExpired("CREATE", 60)]
            with patch.object(sql, "SqlAdapter", return_value=db):
                with self.assertRaises(subprocess.TimeoutExpired):
                    with sql.open_adapter(*[None] * 5) as opened:
                        opened.allocate()
            self.assertIs(db.removed, False)
            self.assertIsNone(db.identity)
            db.owner.assert_not_called()
            self.assertEqual(db.sql.call_count, 2)
            self.assertTrue(db.sql.call_args.args[0].startswith("CREATE DATABASE "))
            with self.assertRaisesRegex(sql.SqlOperationError, "identity"):
                db.remove()
            self.assertEqual(db.sql.call_count, 2)

    def test_sql_failures_report_only_the_fixed_phase(self):
        for pg in (False, True):
            db = self.adapter(pg)
            del db.sql
            db.client, db.client_args, db.env = "client", ["private"], {}
            self.run_process.side_effect = None
            self.run_process.return_value = subprocess.CompletedProcess([], 1, b"private", b"private")
            for action, phase in ((db.tables, "SQL table inventory failed"),
                                  (db.read_marker, "control record read failed")):
                with self.assertRaises(sql.SqlOperationError) as error:
                    action()
                self.assertIsInstance(error.exception, ValueError)
                self.assertEqual(str(error.exception), phase)
            db.tables = Mock(return_value=[db.catalog, "config", "configsave"])
            db.read_marker = Mock(return_value="control")
            with self.assertRaisesRegex(sql.SqlOperationError, "^SQL row fingerprint query failed$"):
                db.snapshot()

    def test_sql_create_failure_distinguishes_first_apply_without_copying_diagnostics(self):
        db = self.adapter(pg=True)
        db.binary, db.target, db.env = Path("verified"), ["private"], {}
        self.run_process.side_effect = None
        self.run_process.return_value = subprocess.CompletedProcess([], 1, b"private", b"private")
        for parts, phase in (({}, "SQL infobase creation or initial import failed"),
                             ({"create": {}, "apply": {}}, "initial SQL apply failed after creation")):
            receipt = dict(operation="infobase create", ok=False, error="private", **parts)
            with patch.object(Path, "is_file", return_value=True), \
                    patch.object(Path, "read_text", return_value=sql.json.dumps(receipt)):
                with self.assertRaises(sql.SqlOperationError) as error:
                    db.run("infobase", "create", "--import=private")
                self.assertEqual(str(error.exception), phase)

    def test_marker_is_exact_and_unique_even_under_case_insensitive_collation(self):
        for pg in (False, True):
            db = self.adapter(pg)
            description = "P0-" + db.marker[:12]

            def record(key, text):
                return key + "|" + text.encode("utf-8" if pg else "utf-16le").hex()

            valid = record(db.marker, description)
            db.sql.return_value = valid if pg else valid.upper()
            self.assertEqual(db.read_marker(), sql.digest([db.marker, description]))
            query = db.sql.call_args.args[0].lower()
            self.assertIn("_idrref", query)
            self.assertIn("_description", query)
            if pg:
                self.assertIn("convert_to(_description::text,'utf8')", query)
            self.assertNotIn("where", query)
            for bad in ("", valid + "\n" + valid, record("0"*32, description),
                        record(db.marker, description.lower()), record(db.marker, description + " ")):
                db.sql.return_value = bad
                with self.assertRaisesRegex(sql.SqlOperationError, "control record"):
                    db.read_marker()

    def test_all_rows_are_checked_including_pending_and_marker(self):
        for pg in (False, True):
            db = self.adapter(pg)
            db.tables = Mock(return_value=[db.catalog, "config", "configsave", "params"])
            rows = ["config|" + "a"*64, "config|" + "b"*64, "params|" + "c"*64,
                    "_reference53|" + "d"*64]

            description = ("P0-" + db.marker[:12]).encode("utf-8" if pg else "utf-16le")

            def state(data):
                db.sql.side_effect = [db.marker + "|" + description.hex(), "\n".join(data)]
                return db.snapshot()

            initial = state(rows)
            modified = rows[:-1] + ["_reference53|" + "e"*64]
            changed = state(modified)
            self.assertEqual(initial["marker"], changed["marker"])
            self.assertNotEqual(initial["catalog_row"], changed["catalog_row"])
            self.assertNotEqual(initial["tables"], changed["tables"])
            db.baseline_row = initial["catalog_row"]
            self.assertEqual(initial, state(reversed(rows)))
            staged = state(rows + ["configsave|" + "e"*64])
            self.assertEqual(initial["active"], staged["active"])
            self.assertNotEqual(initial["staged"], staged["staged"])
            self.assertNotEqual(initial["tables"], state(rows + [rows[2]])["tables"])
            self.assertNotEqual(initial["active"], state(rows[1:])["active"])
            with self.assertRaisesRegex(sql.SqlOperationError, "unexpected catalog rows"):
                state(rows + [rows[-1]])
            with self.assertRaisesRegex(sql.SqlOperationError, "full control record changed"):
                state(modified)

    def test_selected_module_requires_the_exact_missing_property_diagnostic(self):
        field = "ClientOrdinaryApplication"
        error = 'CommonModule missing property FieldId("CommonModule.ClientOrdinaryApplication")'
        report = dict(operation="infobase config import files", ok=False, error=error)
        self.assertEqual(sql.refusal(report, field), "invalid_input")
        self.assertEqual(sql.refusal(dict(report, error="parse: " + error), field), "invalid_input")
        for other in (None, "CheckUnique"):
            with self.assertRaises(NotImplementedError):
                sql.refusal(report, other)
        for other in (dict(operation="infobase config import"),
                      dict(error=error.replace(field, "Server")),
                      dict(error=error.replace("CommonModule.", "Catalog.")),
                      dict(error=error + ": connection failed")):
            with self.assertRaises(NotImplementedError):
                sql.refusal({**report, **other}, field)

    def test_only_the_expected_scalar_can_explain_a_refusal(self):
        examples = {
            "CodeLength": "Catalog: missing required property <CodeLength>",
            "LevelCount": "descriptor: Catalog.LevelCount: invalid integer value ``",
            "CheckUnique": "Catalog.CheckUnique: invalid boolean value ``",
            "Autonumbering": "missing required field `Autonumbering` (no XML default)",
            "ClientOrdinaryApplication": "CommonModule.ClientOrdinaryApplication: missing required field",
        }
        for field, error in examples.items():
            with self.subTest(field=field):
                self.assertEqual(sql.refusal({"error": error}, field), "invalid_input")
                for other in [None, *examples]:
                    if other != field:
                        with self.assertRaises(NotImplementedError):
                            sql.refusal({"error": f"requested {other}: {error}"}, other)
        self.assertEqual(sql.refusal({"error": "selected files have no changes"}), "no_changes")
        for message in ("cannot connect", "invalid boolean value", "unknown field CheckUnique",
                        "OtherCheckUnique: invalid boolean value"):
            with self.assertRaises(NotImplementedError):
                sql.refusal({"error": message}, "CheckUnique")

    def test_stage_checks_field_on_full_and_selected_receipts(self):
        for pg in (False, True):
            db = self.adapter(pg)
            db.check_input = Mock()
            db.snapshot = Mock(return_value={"marker": "m"})
            db.binary = Path("verified")
            db.env, db.target = {}, []
            self.run_process.side_effect = None
            self.run_process.return_value = subprocess.CompletedProcess([], 1)
            for partial in (None, "Catalogs/CovTemplate.xml"):
                operation = "infobase config import" + (" files" if partial else "")
                receipt = dict(operation=operation, ok=False,
                               error="Catalog: missing required property <CheckUnique>")
                with patch.object(Path, "is_file", return_value=True), \
                        patch.object(Path, "read_text", return_value=sql.json.dumps(receipt)):
                    self.assertEqual(db.stage(db.work, partial, expected_field="CheckUnique"),
                                     "invalid_input")
                    with self.assertRaises(NotImplementedError):
                        db.stage(db.work, partial, expected_field="Autonumbering")
                    with self.assertRaises(NotImplementedError):
                        db.stage(db.work, partial)

    def test_full_postgres_empty_check_unique_requires_matching_input_and_diagnostic(self):
        db = self.adapter(pg=True)
        db.check_input = Mock()
        db.snapshot = Mock(return_value={"marker": "m"})
        db.binary = Path("verified")
        db.env, db.target = {}, []
        self.run_process.side_effect = None
        self.run_process.return_value = subprocess.CompletedProcess([], 1)
        source = db.work / "edited"
        error = ("не удалось загрузить дерево поверх конфигурации файловой базы: "
                 "failed to compile the edited objects: expected one scalar CheckUnique")
        empty = "<CheckUnique></CheckUnique>"

        def stage(prop=empty, message=error, field="CheckUnique", partial=None):
            xml = ('<MetaDataObject xmlns="test"><Catalog><Properties><Name>CovTemplate</Name>'
                   f'{prop}</Properties></Catalog></MetaDataObject>')
            operation = "infobase config import" + (" files" if partial else "")
            receipt = dict(operation=operation, ok=False, error=message)
            with patch.object(Path, "is_file", return_value=True), \
                    patch.object(Path, "read_text", return_value=sql.json.dumps(receipt)), \
                    patch.object(Path, "read_bytes", autospec=True, return_value=xml.encode()) as read:
                result = db.stage(source, partial=partial, expected_field=field)
                read.assert_called_once_with(source / pilot.CATALOG)
                return result

        self.assertEqual(stage(), "invalid_input")
        for change in (dict(message=error.replace("CheckUnique", "Autonumbering")),
                       dict(field="Autonumbering"), dict(prop="<CheckUnique>false</CheckUnique>"),
                       dict(prop=""), dict(prop=empty * 2), dict(partial=pilot.CATALOG),
                       dict(message=error.replace("expected one scalar CheckUnique", "disk full"))):
            with self.subTest(change=change), self.assertRaises(NotImplementedError):
                stage(**change)

    def test_full_import_refusal_reports_only_the_failed_step(self):
        db = self.adapter(pg=True)
        db.check_input = Mock()
        db.snapshot = Mock(return_value={"marker": "m"})
        db.binary = Path("verified")
        db.env, db.target = {}, []
        self.run_process.side_effect = None
        self.run_process.return_value = subprocess.CompletedProcess([], 1)
        unknown = "unclassified SQL import refusal"
        tree_patch = "не удалось загрузить дерево поверх конфигурации файловой базы: "
        mismatch = (tree_patch + "the loaded file does not export back to the edited tree -- "
                    "the compiler does not write these faithfully yet, so nothing was written: "
                    "Catalogs/CovTemplate.xml")
        generic = "SQL import: tree patch"
        prefixes = [
            (None, "failed to read the config table: ", "SQL import: config read"),
            (None, "не удалось собрать .cf из CONFIG файловой базы: ", "SQL import: config archive"),
            (None, tree_patch, generic),
            (None, "Не удалось проверить результат загрузки: ", "SQL import: verification failed"),
            (None, "Загрузка отменена: конфигурация базы после неё не совпала бы с деревом ",
             "SQL import: verification mismatch"),
            (None, "не удалось записать configsave базы ", "SQL import: configsave write"),
            (None, "other: failed to read the config table: ", unknown),
            ("Catalogs/CovTemplate.xml", "failed to read the config table: ", unknown),
        ]
        cases = [(partial, prefix + "private diagnostic", expected) for partial, prefix, expected in prefixes]
        for partial, message, expected in cases + [
            (None, mismatch, generic + ": round-trip mismatch in Catalogs/CovTemplate.xml"),
            (None, mismatch + " private diagnostic", generic),
            (None, mismatch.replace("CovTemplate.xml", "Other.xml"), generic),
        ]:
            operation = "infobase config import" + (" files" if partial else "")
            receipt = dict(operation=operation, ok=False, error=message)
            with self.subTest(operation=operation, message=message), \
                    patch.object(Path, "is_file", return_value=True), \
                    patch.object(Path, "read_text", return_value=sql.json.dumps(receipt)):
                with self.assertRaises(NotImplementedError) as caught:
                    db.stage(db.work, partial)
                self.assertEqual(str(caught.exception), expected)

    def test_seed_with_or_without_code_and_capture_baseline(self):
        for pg in (False, True):
            for code in (False, True):
                db = self.adapter(pg)
                db.check_input = db.allocate = Mock()
                db.tables = Mock(side_effect=[[], [db.catalog]])
                db.snapshot = Mock(return_value={"marker": "logical", "catalog_row": "observed"})
                db.run = Mock(return_value={
                    "create": dict(backend=db.backend + "-infobase-create",
                                   database_created=False, db_name=db.name),
                    "apply": dict(executed=True, nothing_to_apply=False, generation=str(uuid4()),
                                  new_generation=str(uuid4()))})
                columns = "_idrref\n_version\n_marked\n_predefinedid\n_description"
                db.sql.side_effect = [columns + ("\n_code" if code else ""), "0", ""]
                db.create(db.work)
                insert = db.sql.call_args.args[0]
                self.assertIn(db.marker, insert)
                self.assertEqual("_Code" in insert, code)
                self.assertEqual("_version" in insert, pg)
                self.assertEqual(db.baseline_row, "observed")

    def create_for_reference(self, db, names, output=b"53\n", code=0, *, columns=None):
        db.check_input = db.allocate = Mock()
        db.env = {"PGPASSWORD": "private"}
        db.tables = Mock(side_effect=[[], ["_Reference1", db.catalog, "_Reference9"]])
        db.run = Mock(return_value={
            "create": dict(backend=db.backend + "-infobase-create", database_created=False, db_name=db.name),
            "apply": dict(executed=True, nothing_to_apply=False, generation=str(uuid4()), new_generation=str(uuid4()))})
        db.snapshot = Mock(return_value={"catalog_row": "observed"})
        db.sql.side_effect = [names, columns or "_idrref\n_version\n_marked\n_predefinedid\n_description\n_code",
                              "0", ""]
        self.run_process.side_effect = None
        self.run_process.return_value = subprocess.CompletedProcess([], code, output, b"private")
        helper, owner = str(Path(sql.__file__).resolve()), str(uuid4())
        with patch.dict(sql.os.environ, {"IBCMD_FILE_SNAPSHOT": helper}):
            db.create(db.work, catalog_uuid=owner)
        return helper, owner

    def test_extension_marker_resolves_base_reference_from_one_complete_row(self):
        raw = bytes(range(256)) * 2 + b"\x00\xff"
        for pg in (False, True):
            db = self.adapter(pg)
            names = f"0|{len(raw)}|{raw.hex()}" if pg else f"0|{len(raw)}|\r\n{raw[:512].hex()}\r\n00FF"
            self.run_process.reset_mock()
            helper, owner = self.create_for_reference(db, names)
            self.run_process.assert_called_once()
            call = self.run_process.call_args
            self.assertEqual(call.args[0], [helper, "reference", owner])
            self.assertEqual(call.kwargs["input"], raw)
            self.assertNotIn("PGPASSWORD", call.kwargs["env"])
            query = db.sql.call_args_list[0].args[0]
            self.assertIn("public.params" if pg else "dbo.Params", query)
            self.assertIn("lower(filename::text)='dbnames'" if pg else "@@ROWCOUNT=1", query)
            self.assertIn('INSERT INTO public."_reference53"' if pg else "INSERT INTO dbo.[_Reference53]",
                          db.sql.call_args.args[0])
            self.assertEqual(db.baseline_row, "observed")

    def test_extension_marker_rejects_incomplete_or_ambiguous_reference_before_insert(self):
        for pg in (False, True):
            for names in ("", "1|1|AA", "0|2|AA", "0|1|GG", "0|1|AA\n1|1|BB"):
                db = self.adapter(pg)
                self.run_process.reset_mock()
                with self.subTest(pg=pg, names=names), self.assertRaisesRegex(sql.SqlOperationError, "DBNames"):
                    self.create_for_reference(db, names)
                self.run_process.assert_not_called()
                self.assertEqual(db.sql.call_count, 1)
            for params in (dict(code=1), dict(output=b"0\n"), dict(output=b"53\n9\n"),
                           dict(output=b"99\n"), dict(columns="_idrref")):
                db = self.adapter(pg)
                with self.subTest(pg=pg, params=params), self.assertRaises((sql.SqlOperationError, NotImplementedError)):
                    self.create_for_reference(db, "0|1|FF", **params)
                self.assertFalse(any("INSERT" in call.args[0] for call in db.sql.call_args_list))
                db.snapshot.assert_not_called()

    def test_selected_stage_requires_the_requested_uuid(self):
        path = "CommonModules/CovServer_true.xml"
        for pg in (False, True):
            db = self.adapter(pg)
            db.check_input = Mock()
            db.snapshot = Mock(return_value={"marker": "m"})
            db.run = Mock(return_value=dict(backend=db.backend + "-configsave-stage",
                                            files=[path], stage_mode="patch", staged_rows_after=4))
            identity = str(uuid4())
            document = Mock()
            document.getroot.return_value = [Mock(attrib={"uuid": identity})]
            with patch.object(sql.ElementTree, "parse", return_value=document):
                db.sql.return_value = "root\nversion\nversions\n" + identity
                self.assertIsNone(db.stage(db.work, path))
                db.sql.return_value = "root\nversion\nversions\n" + str(uuid4())
                with self.assertRaisesRegex(sql.SqlOperationError, "UUID"):
                    db.stage(db.work, path)

    def test_refusal_cannot_mask_a_modified_active_or_pending_state(self):
        for pg in (False, True):
            db = self.adapter(pg)
            db.run = Mock(side_effect=NotImplementedError("transition"))
            initial = {"active": "old", "staged": "new"}
            db.snapshot = Mock(side_effect=[initial, initial])
            with self.assertRaisesRegex(NotImplementedError, "transition"):
                db.apply()
            for key in initial:
                db.snapshot.side_effect = [initial, {**initial, key: "unexpected"}]
                with self.assertRaisesRegex(sql.SqlOperationError, "changed the database"):
                    db.apply()

    def test_active_and_staged_reads_and_mutation_detection(self):
        for pg in (False, True):
            db = self.adapter(pg)
            db.snapshot = Mock(return_value={"marker": "m"})
            save = dict(backend=db.backend + "-config-rows",
                        save=dict(configuration="database", source="postgres-infobase" if pg else "Config",
                                  elements=7, staged_elements=0))
            direct = dict(backend=db.backend + "-config-direct")
            db.run = Mock(side_effect=[save, None, direct, direct])
            destination = db.work / uuid4().hex
            db.export(destination)
            db.export(destination, staged=True)
            calls = [c.args for c in db.run.call_args_list]
            self.assertEqual(calls[0][:4], ("infobase", "config", "save", "--db"))
            self.assertEqual(calls[1], ("cf", "export", calls[0][4], destination, "--platform", db.build))
            self.assertEqual(calls[2], ("infobase", "config", "export", destination))
            db.snapshot.side_effect = [{"marker": "m"}, {"marker": "lost"}]
            with self.assertRaisesRegex(sql.SqlOperationError, "read changed"):
                db.export(destination, staged=True)

    @staticmethod
    def cf_export(*opaque, failed=0):
        entries = [dict(logical_name="configuration", disposition="supported")]
        entries.extend(dict(logical_name=name, disposition="opaque") for name in opaque)
        storage = dict(supported=1, failed=failed, opaque=len(opaque), entries=entries)
        report = dict(command="export", ok=True, export=dict(storage=storage))
        return subprocess.CompletedProcess([], 0, sql.json.dumps(report).encode())

    def test_cf_export_allows_only_ordinary_service_rows(self):
        sql.check_archive_export(self.cf_export())
        sql.check_archive_export(self.cf_export("root", "version", "versions"))
        for result in (self.cf_export("root", "unknown"), self.cf_export("versions", "versions"),
                       self.cf_export("root", failed=1), subprocess.CompletedProcess([], 0, b"")):
            with self.assertRaises(sql.SqlOperationError):
                sql.check_archive_export(result)

    def test_cf_export_refusal_never_copies_private_diagnostics(self):
        for code, reason in (("invalid_archive", "active archive export: invalid_archive"),
                             ("private", "active archive export failed")):
            failure = dict(command="export", ok=False, errors=[dict(code=code, message="private")])
            result = subprocess.CompletedProcess([], 1, b"", sql.json.dumps(failure).encode())
            with self.assertRaises(sql.SqlOperationError) as error:
                sql.check_archive_export(result)
            self.assertEqual(str(error.exception), reason)

    def test_cf_command_keeps_telemetry_and_database_guard(self):
        db = self.adapter()
        db.binary = Path("verified")
        db.env = {}
        self.run_process.side_effect = None
        self.run_process.return_value = self.cf_export("root", "version", "versions")
        db.run("cf", "export", "a", "b")
        self.assertEqual(self.run_process.call_args.args[0], ["verified", "--telemetry", "cf", "export", "a", "b"])
        db.owner.return_value = ("different", "123")
        with self.assertRaisesRegex(sql.SqlOperationError, "identity"):
            db.run("cf", "export", "a", "b")
        self.run_process.assert_called_once()


if __name__ == "__main__":
    unittest.main()
