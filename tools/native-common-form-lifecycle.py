"""Compare native and platform-free CommonForm generations on compact File controls.

The default only verifies the frozen inputs. Executing creates new disposable
bases and immutable evidence under the F lab root, including an own import
and a byte-identical copy of each native stage for the candidate.
"""

import argparse
import hashlib
import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import uuid
import zlib
from pathlib import Path


sys.dont_write_bytecode = True
REPO = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location('lifecycle', REPO / 'tools/native-role-lifecycle.py')
HARNESS = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(HARNESS)
CONTROLS = {
    '8.3.27.2214': {
        'composition': ('initial-common-form-composition-be7563c5e0', '26703d29e5653b3a8d6b8dad0ef248e66b99f88270f79ed2e1242cbce801e6a6'),
        'presentation': ('initial-common-form-presentation-6d86b61f6a', 'b7a84afaae740cce7eb38d2ee4c3325bdf1021fa0e4b09c0553f6b07f119bf89'),
    },
    '8.5.1.1529': {
        'composition': ('initial-common-form-composition-7daf808c5f', '575a9a52829ca03ecc0add2c1b38b1dd712ff832b1e42b93f590f9105d63ef47'),
        'presentation': ('initial-common-form-presentation-bf2e6878b0', '0a6f4926ba1a3e5372ad14692810b69560b1933f2a44b6b9a1f9a728c19df2fe'),
    },
}
FORMS = ('CovTemplate', *(f'CovBodyless{i}' for i in range(7)))
DESCRIPTOR = 'CommonForms/CovTemplate.xml'
BODY = 'CommonForms/CovTemplate/Ext/Form.xml'
CACHES = {
    'registry': '1a621f0f-5568-4183-bd9f-f6ef670e7090.si',
    'properties': 'c4629235-4823-4320-b8b5-1d08f4c6d612.si',
    'presentations': 'facbfffe-feb2-4d30-8930-a557b185e5c4.si',
}
NAME_ROWS = frozenset(('dbnames', 'dbnamesversion-dbnames'))
GIB = 1024**3
MIB = 1024**2


def source_tree(path):
    return {name: sha for name, sha in HARNESS.tree(path).items() if name != 'ConfigDumpInfo.xml'}


def source_delta(left, right):
    return sorted(name for name in left.keys() | right.keys() if left.get(name) != right.get(name))


def dbnames_payloads(snapshot):
    rows = [row for row in snapshot['services']['PARAMS'] if row['name'].lower() in NAME_ROWS]
    by_key = {(row['name'].lower(), row['part']): (row['size'], row['attributes'], row['hex']) for row in rows}
    assert len(by_key) == len(rows) and {name for name, _ in by_key} == NAME_ROWS
    for name in NAME_ROWS:
        parts = sorted(part for key, part in by_key if key == name)
        assert parts == list(range(len(parts)))
    return by_key


def cache(snapshot, name):
    parts = sorted((row for row in snapshot['services']['PARAMS'] if row['name'].lower() == name), key=lambda row: row['part'])
    assert parts and [p['part'] for p in parts] == list(range(len(parts)))
    packed = bytes.fromhex(''.join(p['hex'] for p in parts))
    decoder = zlib.decompressobj(-15)
    plain = decoder.decompress(packed) + decoder.flush()
    assert decoder.eof and not decoder.unused_data and not decoder.unconsumed_tail
    return hashlib.sha256(plain).hexdigest()


def create_source(original, target, stage, profile):
    assert not target.exists()
    for path in original.rglob('*'):
        if not path.is_file():
            continue
        relative = path.relative_to(original)
        if relative.as_posix() == 'ConfigDumpInfo.xml' or (stage == 'remove' and relative.parts[0] == 'CommonForms'):
            continue
        out = target / relative
        out.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(path, out)
    if stage in ('body', 'flags'):
        donor = REPO / f'tests/fixtures/1c-fixtures/coverage/{profile}/combined/native/CommonForms/CovBoundButtonCheck_true/Ext/Form.xml'
        assert HARNESS.sha(donor) != HARNESS.sha(target / BODY)
        shutil.copyfile(donor, target / BODY)
    if stage == 'flags':
        path = target / DESCRIPTOR
        data = path.read_bytes()
        for before, after in (
            (b'<UseStandardCommands>true</UseStandardCommands>', b'<UseStandardCommands>false</UseStandardCommands>'),
            (b'<IncludeHelpInContents>false</IncludeHelpInContents>', b'<IncludeHelpInContents>true</IncludeHelpInContents>'),
            (b'<ExtendedPresentation/>', b'<ExtendedPresentation>\r\n\t\t\t\t<v8:item>\r\n\t\t\t\t\t<v8:lang>ru</v8:lang>\r\n\t\t\t\t\t<v8:content>Coverage caption</v8:content>\r\n\t\t\t\t</v8:item>\r\n\t\t\t</ExtendedPresentation>'),
        ):
            data = HARNESS.replace_bytes_once(data, before, after)
        path.write_bytes(data)
    if stage == 'remove':
        path = target / 'Configuration.xml'
        data = path.read_bytes()
        for form in FORMS:
            line = f'\t\t\t<CommonForm>{form}</CommonForm>\r\n'.encode()
            data = HARNESS.replace_bytes_once(data, line, b'')
        path.write_bytes(data)
    return source_tree(target)


def frozen_controls(lab):
    for profile, controls in CONTROLS.items():
        for mode, (control, digest) in controls.items():
            root = lab / control
            manifest = root / 'manifest.json'
            assert HARNESS.sha(manifest) == digest, f'{profile}/{mode} manifest differs'
            folder, entry = HARNESS.control(root, json.loads(manifest.read_bytes()), profile, mode)
            yield profile, mode, folder, entry


def disk_preflight(lab, plans):
    # Four directed stages retain the two candidate bases and their write
    # backups plus native base, exports, complete reader snapshots and logs.
    # Only one fresh ~1 GiB native work cache is live at a time.
    retained = 0
    for _, _, folder, _ in plans:
        db = (folder / 'applied.1CD').stat().st_size
        rows = (folder / 'applied-rows.json').stat().st_size
        source = sum(path.stat().st_size for path in (folder / 'source').rglob('*') if path.is_file())
        retained += 40 * db + 20 * rows + 20 * source + 32 * MIB
    estimated = retained + 2 * GIB
    free = shutil.disk_usage(lab).free
    return {'retained_allowance_bytes': retained, 'native_cache_allowance_bytes': 2 * GIB,
            'estimated_peak_bytes': estimated, 'free_bytes': free, 'reserve_bytes': 15 * GIB,
            'eligible': free >= 15 * GIB + estimated}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--lab-root', required=True, type=Path)
    parser.add_argument('--candidate', required=True, type=Path)
    parser.add_argument('--candidate-sha256', required=True)
    parser.add_argument('--commit', required=True)
    parser.add_argument('--reader', required=True, type=Path)
    parser.add_argument('--reader-sha256', required=True)
    parser.add_argument('--native27', required=True, type=Path)
    parser.add_argument('--native85', required=True, type=Path)
    parser.add_argument('--profile', action='append', choices=tuple(CONTROLS))
    parser.add_argument('--mode', action='append', choices=('composition', 'presentation'))
    parser.add_argument('--execute', action='store_true')
    args = parser.parse_args()
    lab = args.lab_root.resolve(strict=True)
    assert os.name == 'nt' and lab.drive.upper() == 'F:' and lab.is_dir()
    candidate, reader = (path.resolve(strict=True) for path in (args.candidate, args.reader))
    assert HARNESS.sha(candidate) == args.candidate_sha256.lower()
    assert HARNESS.sha(reader) == args.reader_sha256.lower()
    binaries = dict(zip(CONTROLS, (args.native27.resolve(strict=True), args.native85.resolve(strict=True))))
    plans = [plan for plan in frozen_controls(lab) if (not args.profile or plan[0] in args.profile) and (not args.mode or plan[1] in args.mode)]
    assert plans
    for profile, _, _, entry in plans:
        assert HARNESS.sha(binaries[profile]) == entry['native_sha256']
    disk = disk_preflight(lab, plans)
    if not args.execute:
        print(f'Validated {len(plans)} immutable native preimages; no writes')
        print(json.dumps(disk))
        return
    HARNESS.reserve(lab)
    assert disk['eligible'], 'F reserve plus retained compact case and fresh native cache allowance insufficient'
    own_env = dict(os.environ, PATH='', LANG='en_US.UTF-8')
    for key in list(own_env):
        if key.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_')):
            del own_env[key]
    info = json.loads(subprocess.check_output([str(candidate), 'build-info'], env=own_env, timeout=30))
    assert info.get('commit') == args.commit and info.get('dirty') is False
    run = lab / ('native-existing-common-form-' + uuid.uuid4().hex)
    run.mkdir()
    receipt = {'candidate': info, 'candidate_sha256': HARNESS.sha(candidate), 'reader_sha256': HARNESS.sha(reader),
               'driver_sha256': HARNESS.sha(Path(__file__).resolve()), 'preflight': disk,
               'retained_evidence': 'compact disposable bases, backups, immutable source/export trees and complete snapshots; per-case native work cache is temporary',
               'cases': []}
    manifest = run / 'manifest.json'

    def save():
        temporary = manifest.with_suffix('.tmp')
        temporary.write_text(json.dumps(receipt, indent=2), encoding='utf-8')
        temporary.replace(manifest)

    for profile, mode, folder, entry in plans:
        case = run / profile / mode
        case.mkdir(parents=True)
        record = {'profile': profile, 'mode': mode, 'input_sha256': entry['applied_sha256'], 'native_sha256': HARNESS.sha(binaries[profile]), 'steps': [], 'stages': []}
        receipt['cases'].append(record)
        save()
        with tempfile.TemporaryDirectory(prefix='common-form-oracle-cache-', dir=lab) as scratch:
            cache_dir = Path(scratch).resolve(strict=True)
            assert cache_dir.parent == lab
            tmp = case / 'tmp'
            tmp.mkdir()
            oracle_env = dict(os.environ, TEMP=str(tmp), TMP=str(tmp), LANG='en_US.UTF-8')
            candidate_env = dict(own_env, TEMP=str(tmp), TMP=str(tmp))

            def invoke(label, argv, own=False, accepted=(0,)):
                HARNESS.reserve(lab)
                start = time.monotonic()
                result = subprocess.run([str(value) for value in argv], cwd=case, env=candidate_env if own else oracle_env,
                                        capture_output=True, timeout=900, creationflags=subprocess.CREATE_NO_WINDOW)
                (case / f'{label}.stdout').write_bytes(result.stdout)
                (case / f'{label}.stderr').write_bytes(result.stderr)
                record['steps'].append({'name': label, 'exit': result.returncode, 'seconds': round(time.monotonic()-start, 3)})
                save()
                if accepted is not None and result.returncode not in accepted:
                    raise RuntimeError(f'{profile}/{mode}/{label}: exit {result.returncode}')
                return result.returncode

            native_base = case / 'native-base'
            native_base.mkdir()
            native_db = native_base / '1Cv8.1CD'
            shutil.copyfile(folder / 'applied.1CD', native_db)
            assert HARNESS.sha(native_db) == entry['applied_sha256']

            def config(label, base, command, own=False, *tail, accepted=(0,)):
                exe = candidate if own else binaries[profile]
                options = [f'--db-path={base}', f'--data={case / "own-data" if own else cache_dir}']
                if own:
                    options += [f'--platform={profile}']
                return invoke(label, [exe, 'infobase', 'config', command, *options, *tail], own, accepted)

            def read(label, base):
                out = case / f'{label}.json'
                invoke('read-' + label, [reader, base / '1Cv8.1CD', out], True)
                return json.loads(out.read_bytes())

            try:
                before = read('before', native_base)
                initial = case / 'initial'
                config('export-before', native_base, 'export', False, initial)
                clone = case / 'initial-own'
                config('export-before-own', native_base, 'export', True, clone)
                assert HARNESS.sha(native_db) == entry['applied_sha256'], 'baseline export changed the database'
                record['before_xml_delta'] = source_delta(source_tree(initial), source_tree(clone))
                assert not record['before_xml_delta']
                base_tree = source_tree(initial)
                assert set(p.stem for p in (initial / 'CommonForms').glob('*.xml')) == set(FORMS)
                prior_tree = base_tree
                for stage in ('body', 'flags', 'remove', 'restore'):
                    source = case / ('source-' + stage)
                    authored = create_source(initial, source, stage, profile)
                    result = {'stage': stage, 'source_delta': source_delta(prior_tree, authored), 'lanes': []}
                    record['stages'].append(result)
                    imported_base = case / (stage + '-own-import')
                    imported_base.mkdir()
                    shutil.copyfile(native_db, imported_base / '1Cv8.1CD')
                    config(stage + '-native-import', native_base, 'import', False, source)
                    stage_base = case / (stage + '-own-native-stage')
                    stage_base.mkdir()
                    shutil.copyfile(native_db, stage_base / '1Cv8.1CD')
                    result['native_stage_sha256'] = HARNESS.sha(native_db)
                    assert HARNESS.sha(stage_base / '1Cv8.1CD') == result['native_stage_sha256']
                    config(stage + '-native-apply', native_base, 'apply', False, '--dynamic=disable', '--force')
                    native_export = case / (stage + '-native-export')
                    config(stage + '-native-export', native_base, 'export', False, native_export)
                    native_tree = source_tree(native_export)
                    result['native_source_delta'] = source_delta(authored, native_tree)
                    native_rows = read(stage + '-native', native_base)
                    result['native_transition'] = HARNESS.file_snapshot_delta(before, native_rows)
                    result['native_dbnames_unchanged'] = dbnames_payloads(native_rows) == dbnames_payloads(before)
                    result['native_caches'] = {kind: cache(native_rows, name) for kind, name in CACHES.items()}
                    assert not native_rows['services']['CONFIGSAVE']
                    imported_before = HARNESS.sha(imported_base / '1Cv8.1CD')
                    import_exit = config(stage + '-own-import', imported_base, 'import', True, source, accepted=None)
                    for lane, base in [('own-import', imported_base), ('native-stage', stage_base)]:
                        label = stage + '-' + lane
                        if lane == 'own-import' and import_exit:
                            result['lanes'].append({'lane': lane, 'refused_operation': 'import', 'exit': import_exit,
                                                    'refusal_preserved_preimage': HARNESS.sha(base / '1Cv8.1CD') == imported_before,
                                                    'logical_pass': False, 'strict_pass': False})
                            save()
                            continue
                        apply_before = HARNESS.sha(base / '1Cv8.1CD')
                        exit_code = config(label + '-apply', base, 'apply', True, '--dynamic=disable', '--force', accepted=None)
                        if exit_code:
                            result['lanes'].append({'lane': lane, 'refused_operation': 'apply', 'exit': exit_code,
                                                    'refusal_preserved_preimage': HARNESS.sha(base / '1Cv8.1CD') == apply_before,
                                                    'logical_pass': False, 'strict_pass': False})
                            save()
                            continue
                        out = case / (label + '-export')
                        config(label + '-export', base, 'export', True, out)
                        actual = read(label, base)
                        row = {'lane': lane, 'xml_delta': source_delta(native_tree, source_tree(out)),
                               'full_xml_delta': source_delta(HARNESS.tree(native_export), HARNESS.tree(out)),
                               'candidate_vs_native': HARNESS.file_snapshot_delta(native_rows, actual),
                               'candidate_vs_before': HARNESS.file_snapshot_delta(before, actual),
                               'dbnames_unchanged': dbnames_payloads(actual) == dbnames_payloads(native_rows) == dbnames_payloads(before),
                               'caches': {kind: cache(actual, name) for kind, name in CACHES.items()},
                               'stage_empty': not actual['services']['CONFIGSAVE']}
                        result['lanes'].append(row)
                        file_sha = HARNESS.sha(base / '1Cv8.1CD')
                        config(label + '-repeat', base, 'apply', True, '--dynamic=disable', '--force')
                        row['repeat_unchanged'] = HARNESS.sha(base / '1Cv8.1CD') == file_sha
                        compare = row['candidate_vs_native']
                        prior = row['candidate_vs_before']
                        row['logical_pass'] = (not row['xml_delta'] and compare['table_definitions_equal'] and not compare['nonservice_tables_changed']
                                               and prior['table_definitions_equal'] and not prior['nonservice_tables_changed'] and row['dbnames_unchanged']
                                               and row['caches'] == result['native_caches'] and row['stage_empty'] and row['repeat_unchanged'])
                        row['strict_pass'] = row['logical_pass'] and not row['full_xml_delta'] and not any(compare['service_raw_differences'].values())
                        save()
                    result['source_unchanged'] = source_tree(source) == authored
                    transition = result['native_transition']
                    result['logical_pass'] = (not result['native_source_delta'] and transition['table_definitions_equal'] and not transition['nonservice_tables_changed']
                                              and result['native_dbnames_unchanged'] and result['source_unchanged'] and all(lane['logical_pass'] for lane in result['lanes']))
                    result['strict_pass'] = result['logical_pass'] and all(lane['strict_pass'] for lane in result['lanes'])
                    prior_tree = authored
                    save()
                record['inverse_native_xml_delta'] = source_delta(base_tree, source_tree(native_export))
                record['inverse_native_caches_equal'] = result['native_caches'] == {kind: cache(before, name) for kind, name in CACHES.items()}
                record['frozen_inputs_unchanged'] = (HARNESS.sha(folder/'applied.1CD') == entry['applied_sha256'] and HARNESS.sha(folder/'applied-rows.json') == entry['readback_sha256'] and HARNESS.tree(folder/'source') == entry['source'])
                record['logical_pass'] = all(stage['logical_pass'] for stage in record['stages']) and not record['inverse_native_xml_delta'] and record['inverse_native_caches_equal']
                record['logical_pass'] &= record['frozen_inputs_unchanged']
                record['strict_pass'] = record['logical_pass'] and all(stage['strict_pass'] for stage in record['stages'])
            except Exception as error:
                record['error'] = str(error)
                record['logical_pass'] = False
                record['strict_pass'] = False
            save()
            print(profile, mode, 'logical PASS' if record['logical_pass'] else 'logical FAIL', 'strict PASS' if record['strict_pass'] else 'strict FAIL', flush=True)
    receipt['logical_pass'] = all(record['logical_pass'] for record in receipt['cases'])
    receipt['strict_pass'] = all(record['strict_pass'] for record in receipt['cases'])
    save()
    print(manifest, HARNESS.sha(manifest), flush=True)
    if not receipt['strict_pass']:
        raise SystemExit(1)


if __name__ == '__main__':
    main()
