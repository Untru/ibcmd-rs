"""Own-only disposable PostgreSQL managed Form lifecycle, both exact profiles.

Reuse the exact reviewed custody runner. Canonical source is generated solely
by ibcmd-rs from copies of independently frozen synthetic File snapshots;
never invoke the historical native fixture runner.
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
import zlib

LAB = Path('F:/ibcmd-autonomy-817').resolve(strict=True)
HELPER = Path(__file__).with_name('own-retained-registry-sql.py')
HELPERS = {
    HELPER: 'dedf1fae6b01f973d311828a45a608b0dcc33c307c7271e257e4696e99d4f658',
    HELPER.with_name('native-retained-registry-sql.py'): '3d03151f4eda620f955f081b13ccc545e7c798952c58923d6dcdc2be703f7f0a',
}
FROZEN = LAB / 'native-owned-form-existing-lifecycle-ab42db6ace'
INVERSE = LAB / 'native-owned-form-27-inverse-be07a91648'
HASHES = {
    FROZEN: 'aea02867fac0e343bb5584dec3bddb5eacc5df63fdd2b72c7997a4172a3dd11e',
    INVERSE: 'ea888cb166fd4fedd4eb66487c21b089283601c71569ad06cfb108baa4a891e1',
}
CACHES = ('1a621f0f-5568-4183-bd9f-f6ef670e7090.si',
          'c4629235-4823-4320-b8b5-1d08f4c6d612.si',
          'facbfffe-feb2-4d30-8930-a557b185e5c4.si')
PROFILES = ('8.3.27.2214', '8.5.1.1529')


def sha(path):
    with path.open('rb') as handle:
        return hashlib.file_digest(handle, 'sha256').hexdigest()


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def load_module():
    for path, digest in HELPERS.items():
        require(hashlib.sha256(path.read_bytes().replace(b'\r\n', b'\n')).hexdigest() == digest, 'custody helper differs')
    spec = importlib.util.spec_from_file_location('own_registry_custody', HELPER)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


OWN = load_module()
SQL = OWN.SQL


def frozen_cases(profile):
    for root, digest in HASHES.items():
        require(sha(root / 'manifest.json') == digest, 'frozen manifest drift')
    original = json.loads((FROZEN / 'manifest.json').read_bytes())['profiles'][profile]['states']
    inverse = json.loads((INVERSE / 'manifest.json').read_bytes())['states']
    selected = [(label, FROZEN / profile, original[label+'-applied'])
                for label in ('first', 'add', 'edit', 'restore', 'bodyless')]
    if profile == PROFILES[0]:
        selected += [('cf-restore', INVERSE, inverse['cf-restore-applied']),
                     ('remove', INVERSE, inverse['remove-applied'])]
    else:
        selected += [(label, FROZEN / profile, original[label+'-applied'])
                     for label in ('body-restore', 'remove')]
    for label, folder, entry in selected:
        require(sha(folder / (label+'-applied.1CD')) == entry['db_sha256'], 'frozen File drift')
        require(sha(folder / (label+'-applied-rows.json')) == entry['rows_sha256'], 'frozen census drift')
    return selected


def tree(folder):
    return SQL.fixture.canonical_role_tree(folder)


def frozen_cache_hashes(folder, label):
    census = json.loads((folder / (label+'-applied-rows.json')).read_bytes())
    params = census['services']['PARAMS']
    result = {}
    for name in CACHES:
        parts = sorted((row['part'], bytes.fromhex(row['hex'])) for row in params
                       if row['name'].lower() == name)
        require(parts and [part for part, _ in parts] == list(range(len(parts))), 'incomplete frozen cache')
        packed = b''.join(data for _, data in parts)
        decoder = zlib.decompressobj(-15)
        plain = decoder.decompress(packed) + decoder.flush()
        require(decoder.eof and not decoder.unused_data and not decoder.unconsumed_tail, 'invalid frozen cache')
        result[name] = hashlib.sha256(plain).hexdigest()
    return result


def live_cache_hashes(snapshot):
    return {name: hashlib.sha256(SQL.param_plain(snapshot, name)).hexdigest() for name in CACHES}


class Case(OWN.OwnCase):
    def __init__(self, args, root, profile):
        self.selected = frozen_cases(profile)
        _, first, entry = self.selected[0]
        super().__init__(args, root, 'postgres',
                         (profile, 'owned-forms', first, first,
                          {'source': entry['export']}, {'source': entry['export']}, None))

    def canonical_donor(self, label, folder, entry):
        file = folder / (label+'-applied.1CD')
        image = self.run / (label+'-donor')
        image.mkdir()
        copied = image/'1Cv8.1CD'
        require(sha(file) == entry['db_sha256'], 'frozen donor drift')
        shutil.copyfile(file, copied)
        require(sha(copied) == entry['db_sha256'], 'donor copy differs')
        output = self.run / (label+'-canonical-source')
        self.call(label+'-own-file-export', [self.args.binary, 'infobase', 'config',
                  'export', '--db-path='+str(image), '--platform='+self.profile,
                  '--data='+str(self.run / (label+'-file-data')), output], own=True)
        require(sha(copied) == sha(file) == entry['db_sha256'], 'read-only File export changed donor')
        require('Configuration.xml' in tree(output), 'incomplete own source export')
        return output

    def run_case(self):
        self.receipt['lifecycle'] = []
        db = self.own_db
        self.create(db)
        self.config('own-create', db, 'create', '--create-database', '--locale=en_US')
        before = None
        baseline = None
        cache_states = {}
        source_states = {}
        for label, folder, entry in self.selected:
            desired = self.canonical_donor(label, folder, entry)
            expected = tree(desired)
            source_states[label] = expected
            self.import_source(label+'-import', desired)
            staged = self.capture(label+'-stage')
            if before is not None:
                self.stage_change(label+'-stage-preimage', before, staged)
            self.apply(label+'-apply', staged)
            applied = self.capture(label+'-applied')
            result = {'stage': label, 'stage_empty': SQL.stage_empty(applied)}
            if baseline is None:
                baseline = applied
            result['delta_to_baseline'] = SQL.differences(baseline, applied)
            result['dbnames_exact'] = OWN.dbnames(baseline) == OWN.dbnames(applied)
            actual_dir = self.run / (label+'-sql-export')
            self.export(label+'-own-export', actual_dir)
            actual = tree(actual_dir)
            result['source_diff'] = sorted(k for k in expected.keys() | actual.keys()
                                           if expected.get(k) != actual.get(k))
            result['own_file_source_hashes'] = expected
            native_caches = frozen_cache_hashes(folder, label)
            own_caches = live_cache_hashes(applied)
            cache_states[label] = own_caches
            result['reference_cache_hashes'] = native_caches
            result['own_cache_hashes'] = own_caches
            result['reference_cache_diff'] = sorted(k for k in native_caches if native_caches[k] != own_caches[k])
            self.apply(label+'-repeat', applied)
            repeat = self.capture(label+'-repeated')
            result['repeat_delta'] = SQL.differences(applied, repeat)
            result['passed'] = (result['stage_empty'] and not result['source_diff'] and
                                not result['reference_cache_diff'] and result['dbnames_exact'] and
                                result['delta_to_baseline']['catalog_equal'] and
                                not result['delta_to_baseline']['nonservice_tables_changed'] and
                                result['repeat_delta']['catalog_equal'] and
                                not result['repeat_delta']['tables_changed'])
            self.receipt['lifecycle'].append(result)
            self.record()
            print(self.profile, label, 'PASS' if result['passed'] else 'DIFFER', flush=True)
            before = repeat
        self.receipt['inverse_source_exact'] = source_states['first'] == source_states['remove']
        self.receipt['inverse_caches_exact'] = cache_states['first'] == cache_states['remove']
        self.receipt['frozen_unchanged'] = len(frozen_cases(self.profile)) == len(self.selected)
        self.receipt['success'] = (all(r['passed'] for r in self.receipt['lifecycle']) and
                                   self.receipt['inverse_source_exact'] and self.receipt['inverse_caches_exact'] and
                                   self.receipt['frozen_unchanged'])
        self.record()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--binary-sha256', required=True)
    parser.add_argument('--commit', required=True)
    parser.add_argument('--profile', action='append', choices=PROFILES)
    parser.add_argument('--execute', action='store_true')
    parser.add_argument('--confirm-owned-targets', action='store_true')
    args = parser.parse_args()
    args.binary = args.binary.resolve(strict=True)
    require(args.binary.name.lower().startswith('ibcmd-rs') and args.binary.suffix.lower() == '.exe'
            and sha(args.binary) == args.binary_sha256.lower(), 'sealed executable required')
    require(os.name == 'nt' and LAB.drive.upper() == 'F:' and SQL.PG.is_file()
            and SQL.PG_ROOT.resolve(strict=True).is_relative_to(LAB), 'owned F PostgreSQL lab required')
    profiles = args.profile or PROFILES
    for profile in profiles:
        frozen_cases(profile)
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_'))}
    env['PATH'] = ''
    build = json.loads(subprocess.check_output([str(args.binary), 'build-info'], timeout=30, env=env))
    require(build.get('commit') == args.commit and build.get('dirty') is False, 'sealed build-info differs')
    peak = 3 * SQL.GIB
    free = shutil.disk_usage(LAB).free
    print(json.dumps({'native_invocations': 0, 'profiles': profiles, 'stages_per_profile': 7,
                      'reserve_bytes': SQL.RESERVE, 'peak_allowance': peak,
                      'free_bytes': free, 'eligible': free >= SQL.RESERVE + peak}), flush=True)
    if not args.execute:
        return 0
    require(args.confirm_owned_targets and free >= SQL.RESERVE + peak, 'owned disposable targets and reserve required')
    # Historical custody constructor stores an executable identity. Use only
    # the same sealed own binary; OwnCase guards every allowed executable.
    args.native27 = args.native85 = args.binary
    args.sqlcmd = None
    root = LAB / ('own-owned-form-pg-' + uuid.uuid4().hex[:10])
    root.mkdir()
    print(root, flush=True)
    index = {'comparison_mode': 'own_roundtrip_and_frozen_file_caches', 'native_invocations': 0,
             'build_info': build, 'binary_sha256': args.binary_sha256.lower(),
             'script_sha256': sha(Path(__file__)), 'completed': False, 'profiles': []}
    SQL.save(root/'manifest.json', index)
    for profile in profiles:
        case = Case(args, root, profile)
        try:
            case.run_case()
        except Exception as error:
            case.receipt['error'] = str(error)
            case.receipt['success'] = False
            case.record()
        finally:
            case.cleanup()
        index['profiles'].append({'profile': profile, 'success': case.receipt.get('success', False),
                                  'error': case.receipt.get('error'), 'cleanup': case.receipt['cleanup'],
                                  'manifest_sha256': sha(case.run/'manifest.json')})
        SQL.save(root/'manifest.json', index)
    index['completed'] = True
    SQL.save(root/'manifest.json', index)
    print('manifest', sha(root/'manifest.json'), flush=True)
    return 0 if all(p['success'] for p in index['profiles']) else 1


if __name__ == '__main__':
    raise SystemExit(main())
