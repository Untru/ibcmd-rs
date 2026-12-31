"""Offline checks for the shared #1487 driver. No database, files or subprocesses."""
from contextlib import nullcontext
from pathlib import Path
import io
import json
import tarfile
import unittest
from unittest.mock import Mock, call, mock_open, patch

import db_acceptance as driver
import property_pilot as pilot


class AcceptanceTests(unittest.TestCase):
    def test_pilot_inputs_stay_distinct(self):
        cases = list(driver.cases())
        self.assertEqual(len(cases), len(set(cases)))
        self.assertEqual([case for case in cases if case.operation == "new_file"],
                         [c for c in pilot.cases() if c.operation == "new_file" and c.new is not None])
        self.assertEqual(sum(c.operation == "new_file" for c in cases), 11)
        self.assertIn(pilot.COMMENT, cases)
        self.assertEqual([c for c in cases if c.operation == "full_file" and
                          c.field == pilot.CLIENT and c.new is None],
                         [c for c in pilot.cases() if c.operation == "full_file"
                          and c.field == pilot.CLIENT and c.new is None])
        for operation in ("full_file", "partial_file"):
            self.assertIn(pilot.Case(operation, "CodeLength", "9", "0"), cases)
            for value in (None, "", "false"):
                self.assertIn(pilot.Case(operation, "CheckUnique", "true", value), cases)
        for server in ("true", "false"):
            self.assertIn(pilot.Case("full_file", pilot.CLIENT, "false", "true", server), cases)

    def test_compare_reports_every_category_and_separate_dump_info(self):
        initial = {"Configuration.xml": "1", "a": "2", driver.DUMP_INFO: "old"}
        updated = {"Configuration.xml": "3", "b": "4", driver.DUMP_INFO: "new"}
        delta = driver.compare(initial, updated)
        for field in ("changed", "extra", "missing"):
            self.assertEqual(delta[field], 1)
        self.assertEqual(delta["first"], "Configuration.xml")
        self.assertEqual(delta["config_dump_info"], ["old", "new"])
        self.assertIsNone(driver.compare(initial, {**initial, driver.DUMP_INFO: "new"})["first"])
        with self.assertRaisesRegex(ValueError, "reference root"):
            driver.compare({}, {})

    def setUp(self):
        self.db = Mock()
        self.db.stage.return_value = None
        self.work = Path("virtual")
        self.src = self.work / "source"
        self.edited = self.work / "edited"
        self.row = {"states": {}, "exports": {}}
        self.old = dict(marker="marker", active="first", staged="empty", database="before")
        self.pending = dict(self.old, staged="patch")
        self.applied = dict(self.old, active="second", database="after")
        self.valid = pilot.Case("full_file", "CodeLength", "9", "11")
        self.invalid = pilot.Case("partial_file", pilot.CLIENT, "false", None)

    def run_case(self, case, states, wrong=None, final=None):
        reads = [state for state in states for _ in range(2)]
        if final is not None:
            reads[-1] = final
        self.db.snapshot.side_effect = reads

        def files(path):
            prior = case.operation != "new_file" and path.name in ("source", "initial", "after_refusal")
            return {"Configuration.xml": "root", case.path: "damaged" if path.name == wrong
                    else "before" if prior else "after"}

        with patch.object(driver, "inventory", side_effect=files):
            driver.transition(self.db, self.work, self.row, case, self.src, self.edited)

    def test_stage_apply_repeat_use_independent_reads(self):
        self.db.stage.side_effect = [None, "no_changes"]
        self.run_case(self.valid, [self.old, self.pending, self.applied, self.applied])
        self.assertEqual(self.db.export.call_args_list, [
            call(self.work / label, staged=label == "staged")
            for label in ("initial", "staged", "active", "repeat")
        ])
        self.db.apply.assert_called_once_with()
        self.assertEqual(self.db.stage.call_args_list, [call(self.edited, partial=None)] * 2)

    def test_stale_stage_and_damaged_repeat_are_visible(self):
        with self.assertRaisesRegex(ValueError, "missing staged"):
            self.run_case(self.valid, [self.old, self.old])
        self.db.apply.assert_not_called()
        with self.assertRaisesRegex(ValueError, "repeat differs"):
            self.run_case(self.valid, [self.old, self.pending, self.applied, self.applied], "repeat")
        self.assertEqual(self.row["exports"]["repeat"]["first"], self.valid.path)

    def test_publication_before_apply_and_marker_loss_fail(self):
        with self.assertRaisesRegex(ValueError, "early"):
            self.run_case(self.valid, [self.old, self.applied])
        with self.assertRaisesRegex(ValueError, "marker changed"):
            self.run_case(self.valid, [self.old, self.pending, dict(self.applied, marker="other")])

    def test_final_read_cannot_mutate_the_database(self):
        for case, states in [
            (pilot.Case("new_file", "CodeLength", None, "3"), [self.old]),
            (self.invalid, [self.old, self.old]),
            (self.valid, [self.old, self.pending, self.applied, self.applied]),
        ]:
            self.db.stage.return_value = "invalid_input" if case == self.invalid else None
            final = dict(states[-1], database="changed by export")
            with self.subTest(case=case), self.assertRaisesRegex(ValueError, "export changed"):
                self.run_case(case, states, final=final)

    def test_unsupported_stage_still_checks_active_and_pending_rows(self):
        self.db.stage.side_effect = NotImplementedError("selected Catalog")
        with self.assertRaisesRegex(NotImplementedError, "selected Catalog"):
            self.run_case(self.valid, [self.old, self.old])
        self.assertIn("failed_stage", self.row["states"])
        with self.assertRaisesRegex(ValueError, "failed stage changed"):
            self.run_case(self.valid, [self.old, self.pending])
        self.db.apply.assert_not_called()

    def test_refusal_requires_diagnostic_and_complete_snapshot(self):
        self.db.stage.return_value = "invalid_input"
        self.run_case(self.invalid, [self.old, self.old])
        self.db.stage.assert_called_once_with(self.edited, partial=pilot.MODULE,
                                              expected_field=pilot.CLIENT)
        self.db.apply.assert_not_called()
        for key in ("staged", "database", "backup"):
            with self.subTest(key=key), self.assertRaisesRegex(ValueError, "stored data"):
                self.run_case(self.invalid, [self.old, dict(self.old, **{key: "changed"})])
        for code in (None, "no_changes", "unavailable"):
            self.db.stage.return_value = code
            with self.subTest(code=code), self.assertRaisesRegex(ValueError, "diagnosed"):
                self.run_case(self.invalid, [self.old, self.old])

    def test_full_file_check_unique_refusal_preserves_original_catalog(self):
        case = list(driver.cases())[16]
        self.assertEqual(case, pilot.Case("full_file", "CheckUnique", "true", None))
        self.db.stage.return_value = "invalid_input"
        self.db.snapshot.return_value = self.old
        original = {"Configuration.xml": "root", pilot.CATALOG: "before"}
        edited = {**original, pilot.CATALOG: "omitted CheckUnique"}
        trees = {self.src: original, self.edited: edited, self.work / "initial": original}
        for defect, observed in [(None, original), ("missing", {"Configuration.xml": "root"}),
                                 ("changed", edited)]:
            with self.subTest(defect=defect):
                self.db.reset_mock()
                row = {"states": {}, "exports": {}}
                trees[self.work / "after_refusal"] = observed
                outcome = (self.assertRaisesRegex(ValueError, "after_refusal differs")
                           if defect else nullcontext())
                with patch.object(driver, "inventory", side_effect=trees.__getitem__), outcome:
                    driver.transition(self.db, self.work, row, case, self.src, self.edited)
                self.db.stage.assert_called_once_with(self.edited, partial=None,
                                                      expected_field="CheckUnique")
                self.db.apply.assert_not_called()
                self.assertEqual(self.db.export.call_args_list, [
                    call(self.work / "initial", staged=False),
                    call(self.work / "after_refusal", staged=False),
                ])
                self.assertEqual(row["refusal"], "invalid_input")
                self.assertEqual(list(row["exports"]), ["initial", "after_refusal"])
                delta = row["exports"]["after_refusal"]
                self.assertEqual(delta["first"], pilot.CATALOG if defect else None)
                if defect:
                    self.assertEqual(delta[defect], 1)

    def test_unavailable_adapter_cannot_pass_and_cleanup_failure_wins(self):
        args = Mock()
        unavailable = Mock(side_effect=NotImplementedError("no database"))
        for cleanup, expected in (("removed", "unchecked"), ("blocked", "failed")):
            def workspace(parent, token, ledger, peak):
                ledger.update(status=cleanup)
                return nullcontext(self.work)
            with patch.object(driver, "workspace", workspace):
                row = driver.measure("File", pilot.BUILDS[0], self.valid, args, unavailable)
            self.assertEqual(row["result"], expected)
            self.assertEqual(row["reason"], "no database")

    def test_pending_sql_keeps_files_out_of_generic_cleanup(self):
        ledger = {}
        with patch.object(driver, "free_space", return_value=({"v": 2**34}, {"v": 0})), \
                patch.dict("sys.modules", psutil=Mock()), \
                patch.object(Path, "mkdir"), patch.object(Path, "lstat"), \
                patch.object(driver, "remove_work") as remove:
            with driver.workspace(self.work, "token", ledger, 1):
                ledger["sql_pending"] = True
            remove.assert_not_called()
        self.assertEqual(ledger["status"], "blocked")
        # The SQL guard's own invariant name is what the ledger records.
        self.assertEqual(ledger["error"], "SQL cleanup unverified")
        self.assertIn("after", ledger)

    def test_extension_validates_catalog_links_before_opening_a_database(self):
        build = pilot.BUILDS[0]
        fixture = self.work / "pinned"
        source = fixture / "native/CovCombined"
        adopted, own = "Catalogs/CovBase.xml", "Catalogs/Cov_Own.xml"
        base_id = "193974b9-daaa-5b64-9d7e-cf3491c0991d"
        adopted_id = "47735296-34a3-5246-a45b-69f19c61b48a"
        own_id = "5cc05c17-3d84-5275-a6f2-39139fd5fbd0"
        role = "<ObjectBelonging>Adopted</ObjectBelonging>"
        link = f"<ExtendedConfigurationObject>{base_id}</ExtendedConfigurationObject>"

        def catalog(uuid, name, properties=""):
            return (f'<MetaDataObject xmlns="test"><Catalog uuid="{uuid}"><Properties>'
                    f'<Name>{name}</Name>{properties}<CodeLength>9</CodeLength>'
                    '</Properties></Catalog></MetaDataObject>').encode()

        base = catalog(base_id, "CovBase")
        borrowed = catalog(adopted_id, "CovBase", role + link)
        local = catalog(own_id, "Cov_Own")

        def workspace(parent, token, ledger, peak):
            ledger.update(status="removed")
            return nullcontext(self.work)

        def measure(main=base, first=borrowed, second=local, bad_hash=None, duplicate=False):
            files = {source / adopted: first, source / own: second}
            entries = [dict(path="CovCombined/" + path.relative_to(source).as_posix(),
                            size=len(data), sha256=driver.sha256(data).hexdigest())
                       for path, data in files.items()]
            if duplicate:
                entries.append(entries[0])
            if bad_hash == "extension":
                entries[-1]["sha256"] = "0" * 64
            evidence = dict(platform_version=build, source_version="2.20", status="platform_proven")
            variant = dict(name="CovCombined", status="platform_proven", files=entries)
            base_hash = driver.sha256(b"Catalogs/CovBase.xml\0" + main).hexdigest()
            inputs = {"input/base": "0" * 64 if bad_hash == "base" else base_hash}
            manifest = dict(evidence=evidence, variants=[variant], proven_inputs_sha256=inputs)
            files[fixture / "manifest.json"] = json.dumps(manifest).encode()
            files[fixture / "input/base" / adopted] = main
            db = Mock(spec=["create"])
            adapter = Mock(return_value=nullcontext(db))
            args = Mock(corpus_repo=Path("corpus"), fixtures="pin")
            with (
                patch.object(driver, "workspace", workspace),
                patch.object(driver, "case_archive", return_value=fixture) as archive,
                patch.object(Path, "read_bytes", autospec=True, side_effect=files.__getitem__),
                patch.object(Path, "rglob", autospec=True,
                             side_effect=lambda root, pattern: [p for p in files if p.is_relative_to(root)]),
                patch.object(Path, "is_file", return_value=True),
            ):
                row = driver.measure("File", build, None, args, adapter)
            archive.assert_called_once_with(args.corpus_repo, args.fixtures, build, fixture, None)
            db.create.assert_not_called()
            self.assertEqual((row["states"], row["exports"]), ({}, {}))
            self.assertEqual(row["cleanup"]["status"], "removed")
            return row, adapter

        row, adapter = measure()
        adapter.assert_called_once()
        self.assertEqual(row["result"], "unchecked")
        self.assertEqual(row["objects"], {
            "Adopted": dict(path=adopted, uuid=adopted_id, code_length=9, base_uuid=base_id),
            "Own": dict(path=own, uuid=own_id, code_length=9, base_uuid=None),
        })
        # Regenerate hashes for each malformed XML to exercise the semantic checks.
        for change in (
            dict(main=catalog("00000000-0000-4000-8000-000000000001", "CovBase")),
            dict(first=borrowed.replace(base_id.encode(), own_id.encode())),
            dict(first=catalog(adopted_id, "CovBase", role)),
            dict(first=catalog(adopted_id, "CovBase", link)),
            dict(first=catalog(adopted_id, "CovBase"), second=catalog(own_id, "Cov_Own", role + link)),
            dict(second=catalog(own_id, "Cov_Own", link)),
            dict(main=base.replace(b">9<", b">11<")),
            dict(first=borrowed.replace(b">9<", b">11<")),
            dict(second=local.replace(b">9<", b">11<")),
            dict(bad_hash="extension"),
            dict(bad_hash="base"),
            dict(duplicate=True),
        ):
            with self.subTest(change=change):
                row, adapter = measure(**change)
                adapter.assert_not_called()
                self.assertEqual(row["result"], "failed")
                self.assertFalse(row.get("objects"))

    def test_extension_seeds_the_base_catalog_not_the_adopted_uuid(self):
        base_id = "193974b9-daaa-5b64-9d7e-cf3491c0991d"
        self.row["objects"] = {
            "Adopted": dict(uuid="47735296-34a3-5246-a45b-69f19c61b48a", base_uuid=base_id),
            "Own": dict(uuid="5cc05c17-3d84-5275-a6f2-39139fd5fbd0", base_uuid=None),
        }
        self.db.snapshot.return_value = self.old
        with patch.object(driver.shutil, "copytree"), \
                patch.object(driver, "inventory", return_value={"Configuration.xml": "root"}):
            driver.extension(self.db, self.work / "pinned", self.work, self.row)
        self.db.create.assert_called_once_with(self.work / "base", catalog_uuid=base_id)

    def test_database_cleanup_survives_context_exit_and_blocks_a_false_pass(self):
        def workspace(parent, token, ledger, peak):
            ledger.update(status="removed")
            return nullcontext(self.work)

        self.db.removed = False
        self.db.size_bytes = 512
        with patch.object(driver, "workspace", workspace), \
                patch.object(driver, "extension_inputs", return_value={}), \
                patch.object(driver, "extension", side_effect=NotImplementedError("unavailable")):
            row = driver.measure("MSSQL", pilot.BUILDS[0], None, Mock(corpus_repo=None),
                                 Mock(return_value=nullcontext(self.db)))
        self.assertFalse(row["sql_removed"])
        self.assertTrue(row["cleanup"]["sql_pending"])
        self.assertEqual(row["sql_bytes"], 512)
        self.assertEqual(row["result"], "failed")
        self.assertEqual(row["reason"], "unavailable")

    def test_postgres_marker_read_failure_before_first_snapshot_is_not_a_refusal(self):
        import db_acceptance_sql as sql

        def workspace(parent, token, ledger, peak):
            ledger.update(status="removed")
            return nullcontext(self.work)

        # Case 15 reaches the marker read inside create(), before the driver
        # can record its first state. Only the last SQL operation fails.
        case = pilot.Case("full_file", "CheckUnique", "true", "false")
        db = object.__new__(sql.SqlAdapter)
        db.pg, db.backend, db.work = True, "postgres", self.work
        db.client, db.client_args, db.env = "psql", [], {}
        db.marker = "456bb2e482b34d34a8fc85ef5d705bb2"
        db.name = "ibcmd_accept_" + db.marker
        db.identity, db.removed = (db.name, "17"), False
        db.check_input, db.allocate, db.guard = Mock(), Mock(), Mock()
        db.remove = Mock(side_effect=lambda: setattr(db, "removed", True))
        db.tables = Mock(side_effect=[[], ["_reference53"], ["_reference53"]])
        db.run = Mock(return_value={
            "create": dict(db_name=db.name, database_created=False, backend="postgres-infobase-create"),
            "apply": dict(executed=True, nothing_to_apply=False, generation="b" * 32),
        })
        inputs = self.src, self.edited, "17af7d5b-d70f-5d41-b57b-9e0f4b0b05c4"
        columns = b"_idrref\n_version\n_marked\n_predefinedid\n_code\n_description"
        results = [Mock(returncode=0, stdout=data) for data in (columns, b"0", b"")]
        results.append(Mock(returncode=1, stderr=b"private SQL diagnostic"))
        with patch.object(driver, "uuid4", return_value=driver.UUID(db.marker)), \
                patch.object(driver, "workspace", workspace), \
                patch.object(driver, "prepare", return_value=inputs), \
                patch.object(driver, "inventory", return_value={}), \
                patch.object(sql, "SqlAdapter", return_value=db), \
                patch.object(sql.subprocess, "run", side_effect=results) as client:
            row = driver.measure("PostgreSQL", pilot.BUILDS[0], case, Mock(corpus_repo=None),
                                 sql.open_adapter)
        db.remove.assert_called_once_with()
        self.assertIs(row["sql_removed"], True)
        self.assertEqual(row["sql_name"], db.name)
        self.assertEqual(row["result"], "failed")
        self.assertEqual(row["reason"], "control record read failed")
        self.assertIn("convert_to(_description::text", client.call_args.args[0][-1])
        self.assertNotIn("refusal", row)
        self.assertNotIn("private SQL diagnostic", str(row))
        self.assertEqual((row["states"], row["exports"]), ({}, {}))

    def test_interrupt_after_create_records_failed_row_and_reraises(self):
        token = driver.UUID("00000000-0000-4000-8000-000000000001")
        filters = ["--build", pilot.BUILDS[0], "--engine", "PostgreSQL", "--case", "15"]
        argv = ["driver", "binary", "report", "--sha256", "hash", "--revision", "commit",
                "--scratch", "virtual", "--peak-gib", "1", *filters]
        output = io.StringIO()
        interrupt = KeyboardInterrupt()
        self.db.snapshot.side_effect = interrupt
        self.db.removed, self.db.identity, self.db.size_bytes = False, "oid", 512
        self.db.remove.side_effect = lambda: setattr(self.db, "removed", True)

        with (
            patch("sys.argv", argv),
            patch.object(Path, "resolve", return_value=self.work),
            patch.object(Path, "is_dir", return_value=True),
            patch.object(Path, "open", return_value=nullcontext(output)),
            patch.object(driver, "source_identity", return_value={"gitlink_head": "pin"}),
            patch.object(pilot, "digest", return_value="hash"),
            patch.object(driver.subprocess, "check_output", return_value="ibcmd-rs test"),
            patch.object(driver, "uuid4", return_value=token),
            patch.dict("sys.modules", psutil=Mock()),
            patch.object(driver, "free_space", return_value=({"v": 2**34}, {"v": 0})),
            patch.object(Path, "mkdir"), patch.object(Path, "lstat"),
            patch.object(driver, "remove_work") as remove,
            patch("db_acceptance_sql.SqlAdapter", return_value=self.db),
            patch.object(driver, "prepare", return_value=(self.src, self.edited, "uuid")),
            patch.object(driver, "inventory", return_value={}),
            self.assertRaises(KeyboardInterrupt) as caught,
        ):
            driver.main()

        self.assertIs(caught.exception, interrupt)
        self.db.create.assert_called_once_with(self.src)
        self.db.remove.assert_called_once_with()
        remove.assert_called_once()
        report = json.loads(output.getvalue())
        self.assertIs(report["end_verified"], False)
        self.assertIs(report["passed"], False)
        group, = report["profiles"]
        self.assertEqual(group["counts"], {"failed": 1})
        row, = group["rows"]
        self.assertEqual(row["replay"], filters)
        self.assertEqual(row["result"], "failed")
        self.assertEqual(row["reason"], "interrupted")
        self.assertEqual(row["sql_name"], "ibcmd_accept_" + token.hex)
        self.assertIs(row["sql_removed"], True)
        self.assertEqual(row["sql_bytes"], 512)
        self.assertEqual(row["cleanup"]["path"], str(self.work / ("db-acceptance-" + token.hex)))
        self.assertEqual(row["cleanup"]["status"], "removed")
        self.assertIn("after", row["cleanup"])

    def test_absent_pilot_does_not_claim_historical_totals(self):
        self.assertFalse(driver.p0_report(None, "binary", "fixtures")["passed"])
        with patch.object(Path, "read_bytes", return_value=b'{"binary_sha256":"other"}'):
            with self.assertRaisesRegex(ValueError, "different pilot"):
                driver.p0_report(Path("report"), "binary", "fixtures")

    def test_exact_pilot_row_needs_matching_values_and_reverse_tree(self):
        item = dict(uuid="17af7d5b-d70f-5d41-b57b-9e0f4b0b05c4", present=True, value="false")
        row = dict(operation="saved_cf", field="CheckUnique", old="true", new="false",
                   short=False, server="true", server_input="true", requested_file=pilot.CATALOG,
                   input=item, observed=item.copy(), input_sha256="a"*64, output_sha256="a"*64,
                   prior_sha256="b"*64, reverse=dict(result="exact", output_sha256="b"*64),
                   result="exact")
        driver.check_pilot_edit(row)
        for delta in (dict(observed=dict(item, value="true")), dict(output_sha256="b"*64),
                      dict(requested_file=pilot.MODULE), dict(server_input="false"),
                      dict(reverse=dict(result="exact", output_sha256="a"*64))):
            with self.subTest(delta=delta), self.assertRaises(ValueError):
                driver.check_pilot_edit({**row, **delta})

    def test_full_report_requires_both_clean_checkouts_on_the_pinned_revisions(self):
        repo, commit, pin = Path("corpus"), "2" * 40, "3" * 40
        with patch.object(driver, "fixture_revision", return_value=pin), patch.object(driver, "git") as git:
            git.side_effect = [commit, pin, "", ""]
            identity = driver.source_identity(commit, repo, True)
            self.assertEqual(identity, dict(revision=commit, gitlink_head=pin, gitlink_index=pin,
                                            corpus_head=pin, clean=True))
            for answers in ([pin], [commit, commit], [commit, pin, " M script"],
                            [commit, pin, "", "?? xml"]):
                git.side_effect = answers
                with self.subTest(answers=answers), self.assertRaises(ValueError):
                    driver.source_identity(commit, repo, True)
            git.side_effect = [commit]
            replay = driver.source_identity(commit, repo, False)
            self.assertNotIn("clean", replay)

    def test_pilot_digest_covers_the_bytes_parsed_and_rejects_later_changes(self):
        path = Path("p0.json")
        payload = b'{"profiles":[],"fixtures":"pin","version":"tool","binary_sha256":"bin"}'
        with patch.object(Path, "read_bytes", return_value=payload) as read,                 patch.object(pilot, "check_p0", return_value=dict(passed=False)):
            evidence = driver.p0_report(path, "bin", "pin")
        read.assert_called_once_with()
        self.assertEqual(evidence["binary_sha256"], "bin")
        self.assertEqual(evidence["fixtures"], "pin")
        with patch.object(pilot, "digest", return_value=driver.sha256(payload).hexdigest()):
            driver.verify_pilot(path, evidence, "tool")
            with self.assertRaises(ValueError):
                driver.verify_pilot(path, evidence, "different")
        with patch.object(pilot, "digest", return_value="changed"):
            with self.assertRaises(ValueError):
                driver.verify_pilot(path, evidence, "tool")

    def test_archive_uses_project_gitlink_and_refuses_a_staged_change(self):
        commit = "a" * 40
        tree = f"160000 commit {commit}\t{driver.SUBMODULE}"
        index = f"160000 {commit} 0\t{driver.SUBMODULE}"
        with patch.object(driver, "git", side_effect=[tree, index, commit]) as git:
            self.assertEqual(driver.fixture_revision(Path("corpus")), commit)
            self.assertEqual(git.call_args.args[-1], commit + "^{commit}")
        for repo in (None, Path("corpus")):
            with self.subTest(repo=repo), patch.object(driver, "check_identity") as check, \
                    patch.object(driver, "git", side_effect=[tree, index.replace(commit, "b" * 40)]):
                with self.assertRaisesRegex(ValueError, "staged fixture"):
                    driver.fixture_revision(repo)
                check.assert_not_called()

    def test_archive_copies_only_case_files_and_rejects_escapes(self):
        build = pilot.BUILDS[0]
        root = Path.cwd() / "virtual"
        prefix = f"coverage/{build}/combined/native/"
        for name in (pilot.ZERO, "Languages/../unrelated.xml"):
            data = io.BytesIO()
            with tarfile.open(mode="w", fileobj=data) as archive:
                member = tarfile.TarInfo(prefix + name)
                member.size = 3
                archive.addfile(member, io.BytesIO(b"abc"))
            with patch.object(driver.subprocess, "check_output", return_value=data.getvalue()) as git, \
                    patch.object(Path, "mkdir"), patch.object(Path, "open", mock_open()) as output:
                case = pilot.Case("full_file", "CodeLength", "9", "0")
                if name == pilot.ZERO:
                    driver.case_archive("repo", "a" * 40, build, root, case)
                    output().write.assert_called_once_with(b"abc")
                    self.assertEqual(git.call_args.args[0][-4:], [
                        prefix + path for path in ("Configuration.xml", "Languages", pilot.ZERO, pilot.MODULE)
                    ])
                else:
                    with self.assertRaisesRegex(ValueError, "unsafe corpus path"):
                        driver.case_archive("repo", "a" * 40, build, root, case)
                    output.assert_not_called()

    def test_launcher_may_name_work_but_must_not_hold_it(self):
        proc = Mock(pid=driver.os.getppid(), info={"username": "owner"})
        proc.cwd.return_value = str(Path.cwd())
        proc.cmdline.return_value = [str(self.work)]
        proc.open_files.return_value = []
        processes = Mock(NoSuchProcess=ProcessLookupError)
        processes.Process.return_value.username.return_value = "owner"
        processes.process_iter.return_value = [proc]
        driver.check_idle(self.work, processes)
        proc.cwd.return_value = str(self.work)
        with self.assertRaisesRegex(ValueError, "active work directory"):
            driver.check_idle(self.work, processes)
        proc.pid = -100
        with self.assertRaisesRegex(ValueError, "process in work"):
            driver.check_idle(self.work, processes)

    @unittest.skipUnless(driver.os.name == "nt", "Windows SID")
    def test_windows_owner_sid_blocks_mismatched_directory_before_removal(self):
        self.assertTrue(driver.windows_owner_sid())
        self.assertTrue(driver.windows_owner_sid(Path(driver.__file__)))
        work = Mock()
        work.resolve.return_value = work
        with patch.object(driver.os.path, "samestat", return_value=True), \
                patch.object(driver, "windows_owner_sid", side_effect=[b"me", b"other"]):
            with self.assertRaisesRegex(ValueError, "unexpected file owner"):
                driver.remove_work(work, Mock(), {}, Mock())
        work.iterdir.assert_not_called()
        work.rmdir.assert_not_called()


if __name__ == "__main__":
    unittest.main()
