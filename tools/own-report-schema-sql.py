"""Prove retained Report/MainDataCompositionSchema publication in real SQL.

The candidate is the only configuration executable. Both compact File
preimages and their native service snapshots are historical, immutable
clean-room controls; no platform operation is needed to read them.
"""

import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import uuid
import zlib

sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location(
    'resources', Path(__file__).with_name('own-retained-resources-sql.py'))
RESOURCE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(RESOURCE)
HELPER, OWN, SQL, LAB = RESOURCE.HELPER, RESOURCE.OWN, RESOURCE.SQL, RESOURCE.LAB
require, source_tree = RESOURCE.require, RESOURCE.source_tree
PROFILES = RESOURCE.PROFILES
CONTROLS = {
    '8.3.27.2214': (
        ('initial-nonpersistent-plain-8b5ab8d921', 'f0dcf99cc833aae45978f73838d261b0446a8d20d0807ba17c35d7499aac2a97'),
        ('initial-nonpersistent-composition-schema-b03ecbcf12', '87fc3011a883eca4cd87a32b4923fbc6a2461c3e4043b8b20dfdc55348461a82')),
    '8.5.1.1529': (
        ('initial-nonpersistent-plain-95d1003404', '86fb8392a9bc406863675d7660075f80d785f3cb8d938d3c28ca8329161baff8'),
        ('initial-nonpersistent-composition-schema-db6dfcd12d', '7a1252d99fbfc62e3a85b34140811a9c39176a0f16c900cfd12d40c417df8951')),
}
REPORT = 'Reports/CovTemplate.xml'
TEMPLATE = 'Reports/CovTemplate/Templates/MainSchema.xml'
SCHEMA = 'Reports/CovTemplate/Templates/MainSchema/Ext/Template.xml'
PATHS = frozenset((REPORT, TEMPLATE, SCHEMA))
SERVICE_NAMES = HELPER.CACHE_NAMES


def checked_controls(profile):
    result = []
    for (name, digest), mode in zip(CONTROLS[profile], ('plain', 'composition-schema')):
        root = LAB / name
        manifest = root / 'manifest.json'
        require(root.resolve(strict=True).parent == LAB.resolve(strict=True)
                and HELPER.sha(manifest) == digest, 'frozen Report manifest differs')
        folder, entry = SQL.fixture.control(root, json.loads(manifest.read_bytes()), profile, mode)
        OWN.verify_frozen_seed(folder, entry)
        result.append((folder, entry))
    plain, composition = (entry['source'] for _, entry in result)
    require({name for name in plain.keys() | composition.keys() if plain.get(name) != composition.get(name)} == PATHS,
            'authored Report control includes unrelated source differences')
    return result


def historical_services(folder):
    snapshot = json.loads((folder / 'applied-rows.json').read_bytes())
    output = {}
    for name in SERVICE_NAMES:
        parts = sorted((row for row in snapshot['services']['PARAMS'] if row['name'].lower() == name),
                       key=lambda row: row['part'])
        require(parts and [row['part'] for row in parts] == list(range(len(parts))),
                'incomplete historical Report service row: ' + name)
        chunks = [bytes.fromhex(row['hex']) for row in parts]
        require(all(len(chunk) == row['size'] for chunk, row in zip(chunks, parts)),
                'historical Report service row size differs: ' + name)
        decoder = zlib.decompressobj(-15)
        plain = decoder.decompress(b''.join(chunks)) + decoder.flush()
        require(decoder.eof and not decoder.unused_data and not decoder.unconsumed_tail,
                'invalid complete historical Report service stream: ' + name)
        output[name] = plain
    return output


class ReportCase(RESOURCE.Lifecycle, OWN.OwnCase):
    def capture(self, label):
        snapshot = super().capture(label)
        expected = self.oracles.get(label)
        if expected is not None:
            actual = {name: SQL.param_plain(snapshot, name) for name in SERVICE_NAMES}
            digest = lambda data: hashlib.sha256(data).hexdigest()
            proof = {name: {'expected_sha256': digest(expected[name]), 'actual_sha256': digest(actual[name]),
                            'exact': expected[name] == actual[name]} for name in SERVICE_NAMES}
            self.receipt.setdefault('historical_services', {})[label] = proof
            self.record()
            require(all(row['exact'] for row in proof.values()), label + ': historical registry or inverse cache differs')
        return snapshot

    def run_case(self):
        seed = self.canonical_seed()
        donor = self.target
        donor_entry = self.target_entry
        OWN.verify_frozen_seed(donor, donor_entry)
        data = self.run / 'schema-donor'
        data.mkdir()
        copy = data / '1Cv8.1CD'
        shutil.copyfile(donor / 'applied.1CD', copy)
        require(HELPER.sha(copy) == donor_entry['applied_sha256'], 'Report donor copy differs')
        output = self.run / 'schema-donor-export'
        self.call('own-export-file-schema-donor', [self.args.binary, 'infobase', 'config', 'export',
                  '--db-path=' + str(data), '--platform=' + self.profile,
                  '--data=' + str(self.run / 'schema-donor-file-data'), output], own=True)
        require(HELPER.sha(copy) == donor_entry['applied_sha256'], 'read-only Report donor changed')
        OWN.verify_frozen_seed(donor, donor_entry)
        initial, composed = source_tree(seed), source_tree(output)
        require({name for name in initial.keys() | composed.keys() if initial.get(name) != composed.get(name)} == PATHS,
                'canonical Report pair differs outside the intended source paths')
        kind, owner_id, owner_name = RESOURCE.descriptor(composed[REPORT])
        child_kind, identity, name = RESOURCE.descriptor(composed[TEMPLATE])
        require((kind, owner_name, child_kind, name) == ('Report', 'CovTemplate', 'Template', 'MainSchema')
                and RESOURCE.descriptor(initial[REPORT]) == (kind, owner_id, owner_name), 'Report owner/Template identity differs')
        members = {identity: {'kind': child_kind, 'owner': owner_id, 'name': name,
                             'descriptor': TEMPLATE, 'assets': [SCHEMA], 'reference': f'{kind}.{owner_name}.Template.{name}'}}
        old, new = historical_services(self.source), historical_services(donor)
        require(old[SQL.REGISTRY] != new[SQL.REGISTRY] and old[HELPER.CACHE_NAMES[1]] != new[HELPER.CACHE_NAMES[1]],
                'Report oracle must measure Registry and HelpProps changes')
        self.oracles = {'baseline': old, 'add-main-schema-applied': new, 'remove-main-schema-applied': old}
        self.receipt.update(donor_file_sha256=donor_entry['applied_sha256'],
                            donor_source_hashes=HELPER.hashes(composed), changed_source_paths=sorted(PATHS))
        self.record()
        self.exercise(seed, initial, members, [('add-main-schema', composed), ('remove-main-schema', initial)], False, {})
        OWN.verify_frozen_seed(self.source, self.entry)
        OWN.verify_frozen_seed(donor, donor_entry)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--backend', choices=('mssql', 'postgres', 'all'), default='all')
    parser.add_argument('--profile', action='append', choices=PROFILES)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--binary-sha256', required=True)
    parser.add_argument('--commit', required=True)
    parser.add_argument('--sqlcmd', type=Path, default=shutil.which('sqlcmd'))
    parser.add_argument('--execute', action='store_true')
    parser.add_argument('--confirm-owned-targets', action='store_true')
    args = parser.parse_args()
    require(__debug__ and os.name == 'nt' and LAB.resolve(strict=True).drive.upper() == 'F:', 'owned laboratory required')
    args.binary = args.binary.resolve(strict=True)
    require(args.binary.name == 'ibcmd-rs.exe' and HELPER.sha(args.binary) == args.binary_sha256.lower(), 'sealed binary hash differs')
    env = {key: value for key, value in os.environ.items() if not key.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_'))}
    env['PATH'] = ''
    build = json.loads(subprocess.check_output([str(args.binary), 'build-info'], env=env, timeout=30))
    require(build.get('package') == 'ibcmd-rs' and build.get('commit') == args.commit and build.get('dirty') is False, 'unsealed candidate')
    args.native27 = args.native85 = args.binary
    profiles = args.profile or PROFILES
    require(len(set(profiles)) == len(profiles), 'duplicate profile')
    backends = ('mssql', 'postgres') if args.backend == 'all' else (args.backend,)
    if 'mssql' in backends:
        require(args.sqlcmd and args.sqlcmd.is_file() and SQL.PS.is_file(), 'MSSQL custody tools unavailable')
        args.sqlcmd = args.sqlcmd.resolve(strict=True)
        for name, digest in SQL.SQL_HELPERS.items():
            require(HELPER.sha(LAB / name) == digest, 'MSSQL custody helper differs')
    else:
        args.sqlcmd = None
    if 'postgres' in backends:
        require(SQL.PG.is_file() and SQL.PG_ROOT.resolve(strict=True).is_relative_to(LAB.resolve()), 'owned PostgreSQL unavailable')
    controls = {profile: checked_controls(profile) for profile in profiles}
    free = shutil.disk_usage(LAB).free
    eligible = free >= SQL.RESERVE + 3 * SQL.GIB
    print(json.dumps({'native_invocations': 0, 'profiles': profiles, 'backends': backends,
                      'cases': len(profiles) * len(backends), 'free_bytes': free, 'eligible': eligible}), flush=True)
    if not args.execute:
        return 0
    require(args.confirm_owned_targets and eligible, 'disposable confirmation and laboratory reserve required')
    root = LAB / ('own-report-schema-sql-' + uuid.uuid4().hex)
    root.mkdir()
    print(root, flush=True)
    receipt = {'build_info': build, 'binary_sha256': args.binary_sha256.lower(), 'control_manifest_sha256': CONTROLS,
               'runner_sha256': HELPER.sha(Path(__file__)), 'native_invocations': 0, 'complete': False, 'cases': []}
    SQL.save(root / 'manifest.json', receipt)
    for profile in profiles:
        (old, old_entry), (new, new_entry) = controls[profile]
        for backend in backends:
            case = ReportCase(args, root, backend, (profile, 'report-main-schema', old, new, old_entry, new_entry, None))
            try:
                case.run_case()
            except Exception as error:
                case.receipt.update(success=False, error=str(error))
                case.record()
            finally:
                case.cleanup()
            receipt['cases'].append({'profile': profile, 'backend': backend, 'success': case.receipt['success'],
                                     'error': case.receipt.get('error'), 'cleanup': case.receipt.get('cleanup'),
                                     'receipt_sha256': HELPER.sha(case.run / 'manifest.json')})
            SQL.save(root / 'manifest.json', receipt)
    receipt['complete'] = True
    SQL.save(root / 'manifest.json', receipt)
    print('manifest', root / 'manifest.json', HELPER.sha(root / 'manifest.json'), flush=True)
    return 0 if all(case['success'] for case in receipt['cases']) else 1


if __name__ == '__main__':
    raise SystemExit(main())
