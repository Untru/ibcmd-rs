"""Read-only metadata-check matrix on uniquely owned, synthetic SQL targets.

The frozen compact File controls are read-only sources and historical oracle
expectations. Only ibcmd-rs performs configuration source I/O. For the
negative case remove exactly one declared synthetic descriptor from the
owned database; verify the resulting census before checking it. No real
database, user-security row or platform process is involved. Dry run default.
"""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import uuid
import xml.etree.ElementTree as ET


SPEC = importlib.util.spec_from_file_location('own_check_custody', Path(__file__).with_name('own-retained-registry-sql.py'))
OWN = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(OWN)
SQL, LAB = OWN.SQL, OWN.LAB
CONTROL = LAB / 'native-config-check-controls-20261203'
CONTROL_SHA = '915d6f49922ba44411fecd07f002c2599e3f96b89b5b8fd097261d02e3791c93'
SEEDS = {
    '8.3.27.2214': '2f4fc6e9bc2029ea68b41972b82ca2f46e762b8f0079ee6a60d344f377a7d9d1',
    '8.5.1.1529': 'd513c842d5fb2dcd123f2cb0f9282d6bb056fc7f4f2a5bda10d04a21033a20b7',
}
TABLES = {'applied': 'config', 'prepared': 'configsave'}
DIAGNOSTIC = 'Нарушена целостность структуры конфигурации'


def seed(profile):
    SQL.require(SQL.fixture.sha(CONTROL / 'index.json') == CONTROL_SHA, 'historical check control differs')
    path = (CONTROL / profile / 'applied-good.1CD').resolve(strict=True)
    SQL.require(path.parent.parent == CONTROL.resolve(strict=True) and
                SQL.fixture.sha(path) == SEEDS[profile], 'frozen applied File seed differs')
    return path


def row_identity(row):
    fields = {key.lower(): value for key, value in row.items()}
    return str(fields['filename']).lower(), fields['partno']


def remove_expected_descriptor(before, table, identity):
    """Return the *expected* one-row difference without changing the input."""
    SQL.require(table in TABLES.values() and str(uuid.UUID(identity)) == identity,
                'invalid synthetic descriptor selector')
    name = [name for name in before['tables'] if name.lower() == table]
    SQL.require(len(name) == 1, 'missing or ambiguous selected configuration table')
    rows = before['tables'][name[0]]
    matched = [row for row in rows if row_identity(row)[0] == identity]
    SQL.require(len(matched) == 1 and row_identity(matched[0]) == (identity, 0),
                'expected exactly one complete synthetic descriptor row')
    return {'catalog': before['catalog'], 'tables': {
        key: [row for row in values if row_identity(row) != (identity, 0)] if key == name[0] else values
        for key, values in before['tables'].items()}}


class CheckCase(OWN.OwnCase):
    def __init__(self, args, root, backend, profile, state):
        frozen = seed(profile)
        self.frozen = frozen
        self.state = state
        super().__init__(args, root, backend, (profile, 'check-' + state, frozen.parent, frozen.parent,
                                              {'source': {}}, {'source': {}}, None))
        self.receipt.update(frozen_file_sha256=SEEDS[profile], checks=[])
        self.record()

    def check(self, label, expected, snapshot):
        for force in (False, True):
            suffix = label + ('-force' if force else '-normal')
            result = self.config(suffix, self.own_db, 'config', 'check',
                                 *(['--force'] if force else []), accepted=None)
            after = self.snapshot(suffix + '-after', self.own_db)
            equal = SQL.table_rows(snapshot) == SQL.table_rows(after) and snapshot['catalog'] == after['catalog']
            diagnostic = DIAGNOSTIC in result.stderr.decode('utf-8', 'replace')
            no_export = not (self.run / 'configuration-check').exists()
            self.receipt['checks'].append({'label': suffix, 'expected_success': expected, 'exit': result.returncode,
                                           'integrity_diagnostic': diagnostic, 'unchanged': equal,
                                           'no_export': no_export})
            self.record()
            SQL.require(equal and no_export, 'metadata check changed the owned target or created an export')
            SQL.require((result.returncode == 0) == expected and (expected or diagnostic),
                        'metadata check result differs from the historical native contract')

    def corrupt_owned_descriptor(self, table, identity, before):
        # The locked test ownership, table and exact synthetic row are bound
        # first. Never use this helper with an arbitrary connection/selector.
        expected = remove_expected_descriptor(before, table, identity)
        self.custody('negative-owned-custody', self.own_db)
        db = self.own_db.name
        if self.backend == 'postgres':
            count = self.pg('negative-remove-descriptor', db,
                            f"WITH removed AS (DELETE FROM public.{table} WHERE filename='{identity}' AND partno=0 RETURNING 1) SELECT count(*) FROM removed;")
        else:
            spelling = {'config': 'Config', 'configsave': 'ConfigSave'}[table]
            count = self.ms('negative-remove-descriptor',
                            f"SET NOCOUNT ON; DELETE FROM [{db}].dbo.{spelling} WHERE FileName=N'{identity}' AND PartNo=0; SELECT @@ROWCOUNT;")
        SQL.require(count == '1', 'negative setup did not remove exactly one row')
        after = self.snapshot('negative-preimage', self.own_db)
        SQL.require(SQL.table_rows(expected) == SQL.table_rows(after) and expected['catalog'] == after['catalog'],
                    'negative setup changed more than the exact synthetic descriptor')
        self.receipt['negative_setup'] = {'table': table, 'removed_rows': 1, 'other_rows_and_catalog_exact': True}
        self.record()
        return after

    def run_case(self):
        folder = self.run / 'seed-file'; folder.mkdir()
        copy = folder / '1Cv8.1CD'; shutil.copyfile(self.frozen, copy)
        source = self.run / 'canonical-seed'
        self.call('own-seed-export', [self.args.binary, 'infobase', 'config', 'export',
                  '--db-path=' + str(folder), '--platform=' + self.profile,
                  '--data=' + str(self.run / 'seed-export-data'), source], own=True)
        SQL.require(SQL.fixture.sha(self.frozen) == SQL.fixture.sha(copy) == SEEDS[self.profile], 'frozen source drift')
        root = ET.fromstring((source / 'CommonModules/CheckControl.xml').read_bytes())
        module = root.find('{http://v8.1c.ru/8.3/MDClasses}CommonModule')
        SQL.require(module is not None, 'synthetic CheckControl descriptor unavailable')
        identity = str(uuid.UUID(module.attrib['uuid']))
        self.receipt['source_identities'] = SQL.fixture.tree(source)
        self.record()
        db = self.own_db
        self.create(db)
        self.config('initialize', db, 'create', '--create-database', '--locale=en_US')
        empty = self.snapshot('empty-preimage', db)
        self.check('empty', True, empty)
        self.import_source('initial-import', source)
        prepared = self.snapshot('prepared-preimage', db)
        self.check('prepared', True, prepared)
        if self.state == 'applied':
            self.config('initial-apply', db, 'config', 'apply', '--dynamic=disable', '--force')
            before = self.snapshot('applied-preimage', db)
            self.check('applied', True, before)
        else:
            before = prepared
        corrupted = self.corrupt_owned_descriptor(TABLES[self.state], identity, before)
        self.check('missing-descriptor', False, corrupted)
        SQL.require(SQL.fixture.sha(self.frozen) == SEEDS[self.profile], 'immutable File seed changed')
        self.receipt['success'] = True
        self.record()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--binary-sha256', required=True)
    parser.add_argument('--commit', required=True)
    parser.add_argument('--backend', choices=('mssql', 'postgres', 'all'), default='all')
    parser.add_argument('--profile', action='append', choices=tuple(SEEDS))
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
            SQL.require(SQL.fixture.sha(LAB / name) == digest, 'MSSQL helper differs')
    else:
        args.sqlcmd = None
    if 'postgres' in backends:
        SQL.require(SQL.PG.is_file() and SQL.PG_ROOT.resolve(strict=True).is_relative_to(LAB.resolve()), 'owned PG cluster unavailable')
    profiles = args.profile or tuple(SEEDS)
    for profile in profiles:
        seed(profile)
    cases = len(profiles) * len(backends) * len(TABLES)
    eligible = shutil.disk_usage(LAB).free >= SQL.RESERVE + 3 * SQL.GIB
    print(json.dumps({'cases': cases, 'native_invocations': 0, 'eligible': eligible}), flush=True)
    if not args.execute:
        return 0
    SQL.require(args.confirm_owned_targets and eligible, 'owned target confirmation and reserve required')
    root = LAB / ('own-config-check-sql-' + uuid.uuid4().hex); root.mkdir(); print(root, flush=True)
    index = {'build_info': build, 'binary_sha256': args.binary_sha256.lower(), 'control_sha256': CONTROL_SHA,
             'runner_sha256': SQL.fixture.sha(Path(__file__)), 'native_invocations': 0, 'cases': [], 'complete': False}
    SQL.save(root / 'manifest.json', index)
    for profile in profiles:
        for backend in backends:
            for state in TABLES:
                case = CheckCase(args, root, backend, profile, state)
                try:
                    case.run_case()
                except Exception as error:
                    case.receipt.update(success=False, error=str(error)); case.record()
                finally:
                    case.cleanup()
                index['cases'].append({'profile': profile, 'backend': backend, 'state': state,
                                       'success': case.receipt.get('success', False), 'error': case.receipt.get('error'),
                                       'checks': case.receipt['checks'], 'cleanup': case.receipt['cleanup'],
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
