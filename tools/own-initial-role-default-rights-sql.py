"""Own-only initial publication of explicit equal-default synthetic Rights.

No runtime accounts are created in the SQL cases. The only source change
is the viewer's two explicit denials, whose measured canonical presentation
omits the top-level Catalog block. Preserve every other source byte, the
complete ConfigDumpInfo identities and the applied database on repeat.
"""
import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import uuid


SPEC = importlib.util.spec_from_file_location('role_file', Path(__file__).with_name('own-retained-role-display-file.py'))
FILE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(FILE)
OWN, SQL, LAB = FILE.OWN, FILE.SQL, FILE.LAB


class RightsCase(OWN.OwnCase):
    def __init__(self, args, root, backend, control):
        profile, mode, relative, digest = control
        self.frozen = (LAB / relative / '1Cv8.1CD').resolve(strict=True)
        SQL.require(mode == 'isolated' and self.frozen.is_relative_to(LAB.resolve(strict=True)) and
                    SQL.fixture.sha(self.frozen) == digest, 'wrong frozen isolated role control')
        self.frozen_sha = digest
        super().__init__(args, root, backend, (profile, 'initial-default-rights', self.frozen.parent,
                                              self.frozen.parent, {'source': {}}, {'source': {}}, None))
        self.receipt['frozen_file_sha256'] = digest
        self.record()

    def run_case(self):
        folder = self.run / 'seed-file'; folder.mkdir()
        copy = folder / '1Cv8.1CD'; shutil.copyfile(self.frozen, copy)
        source = self.run / 'canonical-seed'
        self.call('own-seed-export', [self.args.binary, 'infobase', 'config', 'export',
                  '--db-path=' + str(folder), '--platform=' + self.profile,
                  '--data=' + str(self.run / 'seed-export-data'), source], own=True)
        SQL.require(SQL.fixture.sha(self.frozen) == SQL.fixture.sha(copy) == self.frozen_sha, 'frozen seed changed')
        rights = source / FILE.RIGHTS
        original = rights.read_bytes()
        expected = FILE.source(source)
        expected[FILE.RIGHTS] = hashlib.sha256(FILE.expected_canonical_revocation(original)).hexdigest()
        rights.write_bytes(FILE.revoke_synthetic_catalog_rights(original))
        self.receipt['source_identities'] = SQL.fixture.tree(source)
        self.record()
        db = self.own_db
        self.create(db)
        self.config('initialize', db, 'create', '--create-database', '--locale=en_US')
        self.import_source('initial-import', source)
        self.config('initial-apply', db, 'config', 'apply', '--dynamic=disable', '--force')
        applied = self.snapshot('applied', db)
        SQL.require(SQL.stage_empty(applied), 'initial stage not consumed')
        self.receipt['empty_security_census'] = SQL.no_assigned_users(applied)
        output = self.run / 'published-export'; self.export('export', output)
        SQL.require(FILE.source(output) == expected, 'published source differs from measured default-right projection')
        before_cdi, _ = OWN.dump_info((source / 'ConfigDumpInfo.xml').read_bytes(), self.profile)
        after_cdi, _ = OWN.dump_info((output / 'ConfigDumpInfo.xml').read_bytes(), self.profile)
        SQL.require(before_cdi == after_cdi, 'ConfigDumpInfo identity census differs')
        self.config('repeat', db, 'config', 'apply', '--dynamic=disable', '--force')
        repeated = self.snapshot('repeated', db)
        SQL.require(SQL.table_rows(applied) == SQL.table_rows(repeated) and applied['catalog'] == repeated['catalog'],
                    'no-op repeat changed the owned database')
        SQL.require(SQL.fixture.sha(self.frozen) == self.frozen_sha, 'frozen seed changed')
        self.receipt.update(canonical_source_exact=True, metadata_identities=len(after_cdi),
                            repeat_exact=True, success=True)
        self.record()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--binary-sha256', required=True)
    parser.add_argument('--commit', required=True)
    parser.add_argument('--backend', choices=('mssql', 'postgres', 'all'), default='all')
    parser.add_argument('--sqlcmd', type=Path, default=shutil.which('sqlcmd'))
    parser.add_argument('--execute', action='store_true')
    parser.add_argument('--confirm-owned-targets', action='store_true')
    args = parser.parse_args()
    SQL.require(__debug__ and os.name == 'nt' and LAB.resolve(strict=True).drive.upper() == 'F:', 'owned F lab required')
    args.binary = args.binary.resolve(strict=True)
    SQL.require(args.binary.name == 'ibcmd-rs.exe' and SQL.fixture.sha(args.binary) == args.binary_sha256.lower(), 'sealed candidate required')
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_'))}
    env['PATH'] = ''
    build = json.loads(subprocess.check_output([str(args.binary), 'build-info'], env=env, timeout=30))
    SQL.require(build.get('package') == 'ibcmd-rs' and build.get('commit') == args.commit and build.get('dirty') is False, 'wrong clean candidate')
    args.native27 = args.native85 = args.binary
    backends = ('mssql', 'postgres') if args.backend == 'all' else (args.backend,)
    if 'mssql' in backends:
        SQL.require(args.sqlcmd and args.sqlcmd.is_file(), 'MSSQL custody tools unavailable')
        args.sqlcmd = args.sqlcmd.resolve(strict=True)
        for name, digest in SQL.SQL_HELPERS.items():
            SQL.require(SQL.fixture.sha(LAB / name) == digest, 'MSSQL custody helper differs')
    else:
        args.sqlcmd = None
    if 'postgres' in backends:
        SQL.require(SQL.PG.is_file() and SQL.PG_ROOT.resolve(strict=True).is_relative_to(LAB.resolve()), 'owned PG cluster unavailable')
    controls = [x for x in FILE.CONTROLS if x[1] == 'isolated']
    for _, _, relative, digest in controls:
        SQL.require(SQL.fixture.sha(LAB / relative / '1Cv8.1CD') == digest, 'frozen role control differs')
    eligible = shutil.disk_usage(LAB).free >= SQL.RESERVE + 3 * SQL.GIB
    print(json.dumps({'cases': len(controls)*len(backends), 'native_source_invocations': 0, 'eligible': eligible}), flush=True)
    if not args.execute:
        return 0
    SQL.require(eligible and args.confirm_owned_targets, 'owned targets and reserve required')
    root = LAB / ('own-initial-role-default-rights-sql-' + uuid.uuid4().hex); root.mkdir(); print(root, flush=True)
    index = {'build_info': build, 'binary_sha256': args.binary_sha256.lower(), 'runner_sha256': SQL.fixture.sha(Path(__file__)),
             'native_invocations': 0, 'cases': [], 'complete': False}
    SQL.save(root / 'manifest.json', index)
    for control in controls:
        for backend in backends:
            case = RightsCase(args, root, backend, control)
            try:
                case.run_case()
            except Exception as error:
                case.receipt.update(success=False, error=str(error)); case.record()
            finally:
                case.cleanup()
            index['cases'].append({'profile': case.profile, 'backend': backend, 'success': case.receipt.get('success', False),
                                   'error': case.receipt.get('error'), 'cleanup': case.receipt['cleanup'],
                                   'receipt_sha256': SQL.fixture.sha(case.run / 'manifest.json')})
            SQL.save(root / 'manifest.json', index)
            if not OWN.cleanup_complete(case.receipt):
                index['stopped_reason'] = 'previous owned cleanup not confirmed'; SQL.save(root / 'manifest.json', index)
                return 1
    index['complete'] = True; SQL.save(root / 'manifest.json', index)
    print('manifest', root / 'manifest.json', SQL.fixture.sha(root / 'manifest.json'), flush=True)
    return 0 if all(case['success'] for case in index['cases']) else 1


if __name__ == '__main__':
    raise SystemExit(main())
