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
import tempfile
import time
import uuid
import zlib
from pathlib import Path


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


def source_tree(path):
    return {name: sha for name, sha in HARNESS.tree(path).items() if name != 'ConfigDumpInfo.xml'}


def source_delta(left, right):
    return sorted(name for name in left.keys() | right.keys() if left.get(name) != right.get(name))


def physical(snapshot):
    return {table['name']: table for table in snapshot['tables'] if table['name'] not in ('CONFIG', 'CONFIGSAVE', 'PARAMS', 'FILES')}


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
    parser.add_argument('--execute', action='store_true')
    args = parser.parse_args()
    lab = args.lab_root.resolve(strict=True)
    assert os.name == 'nt' and lab.drive.upper() == 'F:' and lab.is_dir()
    candidate, reader = (path.resolve(strict=True) for path in (args.candidate, args.reader))
    assert HARNESS.sha(candidate) == args.candidate_sha256.lower()
    assert HARNESS.sha(reader) == args.reader_sha256.lower()
    binaries = dict(zip(CONTROLS, (args.native27.resolve(strict=True), args.native85.resolve(strict=True))))
    plans = list(frozen_controls(lab))
    for profile, _, _, entry in plans:
        assert HARNESS.sha(binaries[profile]) == entry['native_sha256']
    if not args.execute:
        print(f'Validated {len(plans)} immutable native preimages; no writes')
        return
    HARNESS.reserve(lab)
    assert shutil.disk_usage(lab).free >= 18 * 1024**3
    own_env = dict(os.environ, PATH='', LANG='en_US.UTF-8')
    for key in list(own_env):
        if key.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_')):
            del own_env[key]
    info = json.loads(subprocess.check_output([str(candidate), 'build-info'], env=own_env, timeout=30))
    assert info.get('commit') == args.commit and info.get('dirty') is False
    run = lab / ('native-existing-common-form-' + uuid.uuid4().hex)
    run.mkdir()
    receipt = {'candidate': info, 'candidate_sha256': HARNESS.sha(candidate), 'reader_sha256': HARNESS.sha(reader),
               'driver_sha256': HARNESS.sha(Path(__file__).resolve()), 'cases': []}
    manifest = run / 'manifest.json'

    def save():
        manifest.write_text(json.dumps(receipt, indent=2), encoding='utf-8')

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

            def invoke(label, argv, own=False):
                HARNESS.reserve(lab)
                start = time.monotonic()
                result = subprocess.run([str(value) for value in argv], cwd=case, env=candidate_env if own else oracle_env,
                                        capture_output=True, timeout=900, creationflags=subprocess.CREATE_NO_WINDOW)
                (case / f'{label}.stdout').write_bytes(result.stdout)
                (case / f'{label}.stderr').write_bytes(result.stderr)
                record['steps'].append({'name': label, 'exit': result.returncode, 'seconds': round(time.monotonic()-start, 3)})
                save()
                if result.returncode:
                    raise RuntimeError(f'{profile}/{mode}/{label}: exit {result.returncode}')

            native_base = case / 'native-base'
            native_base.mkdir()
            native_db = native_base / '1Cv8.1CD'
            shutil.copyfile(folder / 'applied.1CD', native_db)
            assert HARNESS.sha(native_db) == entry['applied_sha256']

            def config(label, base, command, own=False, *tail):
                exe = candidate if own else binaries[profile]
                options = [f'--db-path={base}', f'--data={case / "own-data" if own else cache_dir}']
                if own:
                    options += [f'--platform={profile}']
                invoke(label, [exe, 'infobase', 'config', command, *options, *tail], own)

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
                    result['native_physical_equal'] = physical(native_rows) == physical(before)
                    result['native_caches'] = {kind: cache(native_rows, name) for kind, name in CACHES.items()}
                    assert not native_rows['services']['CONFIGSAVE']
                    config(stage + '-own-import', imported_base, 'import', True, source)
                    for lane, base in [('own-import', imported_base), ('native-stage', stage_base)]:
                        label = stage + '-' + lane
                        config(label + '-apply', base, 'apply', True, '--dynamic=disable', '--force')
                        out = case / (label + '-export')
                        config(label + '-export', base, 'export', True, out)
                        actual = read(label, base)
                        row = {'lane': lane, 'xml_delta': source_delta(native_tree, source_tree(out)),
                               'physical_equal_native': physical(actual) == physical(native_rows),
                               'physical_equal_before': physical(actual) == physical(before),
                               'caches': {kind: cache(actual, name) for kind, name in CACHES.items()},
                               'stage_empty': not actual['services']['CONFIGSAVE']}
                        result['lanes'].append(row)
                        file_sha = HARNESS.sha(base / '1Cv8.1CD')
                        config(label + '-repeat', base, 'apply', True, '--dynamic=disable', '--force')
                        row['repeat_unchanged'] = HARNESS.sha(base / '1Cv8.1CD') == file_sha
                        row['success'] = not row['xml_delta'] and row['physical_equal_native'] and row['physical_equal_before'] and row['caches'] == result['native_caches'] and row['stage_empty'] and row['repeat_unchanged']
                        save()
                    result['source_unchanged'] = source_tree(source) == authored
                    result['success'] = not result['native_source_delta'] and result['native_physical_equal'] and result['source_unchanged'] and all(lane['success'] for lane in result['lanes'])
                    prior_tree = authored
                    save()
                record['inverse_native_xml_delta'] = source_delta(base_tree, source_tree(native_export))
                record['inverse_native_caches_equal'] = result['native_caches'] == {kind: cache(before, name) for kind, name in CACHES.items()}
                record['success'] = all(stage['success'] for stage in record['stages']) and not record['inverse_native_xml_delta'] and record['inverse_native_caches_equal']
            except Exception as error:
                record['error'] = str(error)
                record['success'] = False
            save()
            print(profile, mode, 'PASS' if record['success'] else 'FAIL', flush=True)
    receipt['success'] = all(record['success'] for record in receipt['cases'])
    save()
    print(manifest, HARNESS.sha(manifest), flush=True)
    if not receipt['success']:
        raise SystemExit(1)


if __name__ == '__main__':
    main()
