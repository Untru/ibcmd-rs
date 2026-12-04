"""Compact generated File FunctionalOption alias/Content own-only controls.

No frozen application base is copied into publication. The starting source
is four public generated descriptors and the matching empty XML scaffold.
The only configuration executable is the exact hash/commit-bound ibcmd-rs.
"""
import argparse
import hashlib
import importlib.util
import json
import os
import shutil
import subprocess
import uuid
from pathlib import Path
from xml.etree import ElementTree as ET

REPO = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location('form_controls', REPO / 'tools/native-common-form-lifecycle.py')
FORM = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(FORM)
H = FORM.HARNESS
LAB = Path('F:/ibcmd-autonomy-817')
READER = LAB / 'bootstrap/common-resources-4297a47a81/service-reader.exe'
READER_SHA = 'f4379ece166d8247d779a96483122c6a7b37252c259c444cf2c55e350ce30df9'
FO = 'FunctionalOptions/CovTemplate_FO.xml'
CATALOG = 'Catalogs/CovTemplate.xml'
CONSTANT = 'Constants/CovFlag.xml'
SECURITY = ('V8USERS', 'V8USERPWDPLCS', 'V8USERSMATKEYS', '_USERSWORKHISTORY', '_EXTENSIONSINFO', '_EXTENSIONSINFONGS', '_EXTENSIONSRESTRUCT', '_EXTENSIONSRESTRUCTNGS')
GIB = 1024 ** 3


def source_tree(folder):
    return FORM.source_tree(folder)


def generate_source(profile, folder):
    empty, declared = {
        '8.3.27.2214': ('empty-xml-8.3.27', 'Конфигурация'),
        '8.5.1.1529': ('empty-xml-8.5.1', 'Configuration'),
    }[profile]
    scaffold = REPO / 'tests/fixtures/file-infobase' / empty
    public = REPO / 'tests/fixtures/1c-fixtures/coverage' / profile / 'combined/native'
    folder.mkdir()
    for relative, base in [('Languages/Русский.xml', scaffold), (CATALOG, public), (CONSTANT, public), (FO, public)]:
        target = folder / relative
        target.parent.mkdir(exist_ok=True, parents=True)
        shutil.copyfile(base / relative, target)
    root = (scaffold / 'Configuration.xml').read_bytes()
    root = H.replace_bytes_once(root, '<Name>Конфигурация</Name>'.encode(), f'<Name>{declared}</Name>'.encode()) if declared != 'Конфигурация' else root
    children = b'\t\t\t<FunctionalOption>CovTemplate_FO</FunctionalOption>\r\n\t\t\t<Constant>CovFlag</Constant>\r\n\t\t\t<Catalog>CovTemplate</Catalog>\r\n\t\t</ChildObjects>'
    root = H.replace_bytes_once(root, b'\t\t</ChildObjects>', children)
    (folder / 'Configuration.xml').write_bytes(root)
    descriptor = folder / FO
    content = b'<Content>\r\n\t\t\t\t<xr:Object>Configuration</xr:Object>\r\n\t\t\t\t<xr:Object>Catalog.CovTemplate</xr:Object>\r\n\t\t\t</Content>'
    descriptor.write_bytes(H.replace_bytes_once(descriptor.read_bytes(), b'<Content/>', content))
    return declared


def identity(folder, relative, kind):
    obj = ET.parse(folder / relative).getroot().find(H.MD + kind)
    value = uuid.UUID(obj.attrib['uuid'])
    assert value.int != 0
    return str(value)


def cache_map(snapshot):
    return FORM.functional_option_inverse_map(FORM.cache_plain(snapshot, FORM.CACHES['functional_options']))


def physical(before, after):
    delta = H.file_snapshot_delta(before, after)
    assert delta['table_definitions_equal'] and not delta['nonservice_tables_changed']
    assert FORM.dbnames_payloads(before) == FORM.dbnames_payloads(after)
    assert H.file_registry_plain(before) == H.file_registry_plain(after)
    assert not after['services']['CONFIGSAVE']
    return delta


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--candidate', type=Path, required=True)
    parser.add_argument('--commit', required=True)
    parser.add_argument('--sha256', required=True)
    parser.add_argument('--execute', action='store_true')
    parser.add_argument('--alias-only', action='store_true', help='prior checkpoint only; explicitly exclude retained Content acceptance')
    args = parser.parse_args()
    assert __debug__ and os.name == 'nt' and LAB.resolve(strict=True).drive.upper() == 'F:'
    candidate = args.candidate.resolve(strict=True)
    assert candidate.name.startswith('ibcmd-rs') and H.sha(candidate) == args.sha256.lower() and H.sha(READER) == READER_SHA
    env = {key: value for key, value in os.environ.items() if not key.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_'))}
    env.update(PATH='', LANG='en_US.UTF-8')
    info = json.loads(subprocess.check_output([str(candidate), 'build-info'], env=env, timeout=30))
    assert info['package'] == 'ibcmd-rs' and info['commit'] == args.commit and info['dirty'] is False
    if not args.execute:
        print(json.dumps({'mode': 'dry-run', 'scope': 'alias-only' if args.alias_only else 'alias-and-content', 'profiles': ['8.3.27.2214', '8.5.1.1529'], 'native_invocations': 0, 'eligible': shutil.disk_usage(LAB).free >= 21 * GIB}, indent=2))
        return 0
    assert shutil.disk_usage(LAB).free >= 21 * GIB
    root = LAB / ('own-functional-option-file-' + uuid.uuid4().hex)
    root.mkdir()
    receipt = {'build_info': info, 'candidate_sha256': args.sha256.lower(), 'scope': 'alias-only' if args.alias_only else 'alias-and-content', 'native_invocations': 0, 'cases': [], 'complete': False}
    def save():
        (root / 'manifest.json').write_text(json.dumps(receipt, indent=2, ensure_ascii=False), encoding='utf8')
    print(root, flush=True)
    for profile in ('8.3.27.2214', '8.5.1.1529'):
        place = root / profile
        place.mkdir()
        tmp = place / 'tmp'
        tmp.mkdir()
        own_env = dict(env, TEMP=str(tmp), TMP=str(tmp))
        def invoke(work, record, label, argv, expected=0):
            assert shutil.disk_usage(LAB).free >= 20 * GIB
            assert Path(argv[0]).resolve() in (candidate, READER.resolve())
            result = subprocess.run([str(value) for value in argv], cwd=work, env=own_env, stdin=subprocess.DEVNULL, capture_output=True, timeout=120, creationflags=subprocess.CREATE_NO_WINDOW)
            for stream, data in [('stdout', result.stdout), ('stderr', result.stderr)]:
                (work / f'{label}.{stream}').write_bytes(data)
            record.setdefault('steps', []).append({'label': label, 'exit': result.returncode, 'stdout_sha256': hashlib.sha256(result.stdout).hexdigest(), 'stderr_sha256': hashlib.sha256(result.stderr).hexdigest()})
            save()
            if expected is not None:
                assert result.returncode == expected, label
            return result.returncode
        def config(work, record, label, base, verb, *flags, expected=0):
            return invoke(work, record, label, [candidate, 'infobase', 'config', verb, '--db-path=' + str(base), '--platform=' + profile, '--data=' + str(work / 'data'), *flags], expected)
        def snapshot(work, record, label, base):
            output = work / f'{label}.json'
            invoke(work, record, 'read-' + label, [READER, base / '1Cv8.1CD', output])
            assert all(H.security_census(output).get(name, {}).get('rows') == 0 for name in SECURITY)
            return json.loads(output.read_bytes()), H.sha(output)
        setup = {'profile': profile, 'case': 'initial', 'steps': []}
        receipt['cases'].append(setup)
        save()
        source = place / 'generated-source'
        declared = generate_source(profile, source)
        setup['generated_source_hashes'] = source_tree(source)
        canonical = place / 'canonical-baseline'
        base = place / 'baseline-db'
        base.mkdir()
        try:
            invoke(place, setup, 'own-create', [candidate, 'infobase', 'create', '--db-path=' + str(base), '--platform=' + profile, '--data=' + str(place / 'create-data'), '--create-database', '--locale=en_US'])
            config(place, setup, 'own-import', base, 'import', source)
            config(place, setup, 'own-apply', base, 'apply', '--dynamic=disable', '--force')
            config(place, setup, 'own-export', base, 'export', canonical)
            before, digest = snapshot(place, setup, 'baseline', base)
            assert not before['services']['CONFIGSAVE']
            catalog, constant, option = (identity(canonical, CATALOG, 'Catalog'), identity(canonical, CONSTANT, 'Constant'), identity(canonical, FO, 'FunctionalOption'))
            assert cache_map(before) == {catalog: [option]}
            root_ref = f'<xr:Object>Configuration.{declared}</xr:Object>'.encode()
            assert (canonical / FO).read_bytes().count(root_ref) == 1
            baseline_hash = H.sha(base / '1Cv8.1CD')
            original = source_tree(canonical)
            setup.update(success=True, baseline_image_sha256=baseline_hash, baseline_rows_sha256=digest, database_bytes=(base / '1Cv8.1CD').stat().st_size, canonical_fo_sha256=H.sha(canonical / FO))
        except Exception as error:
            setup.update(success=False, error=str(error))
            save()
            print(profile, 'initial', False, str(error), flush=True)
            continue
        save()
        for mode in (('canonical', 'legacy', 'wrong') if args.alias_only else ('canonical', 'legacy', 'wrong', 'content')):
            work = place / mode
            work.mkdir()
            record = {'profile': profile, 'case': mode, 'steps': []}
            receipt['cases'].append(record)
            save()
            target = work / 'db'
            target.mkdir()
            shutil.copyfile(base / '1Cv8.1CD', target / '1Cv8.1CD')
            assert H.sha(target / '1Cv8.1CD') == baseline_hash
            edit = work / 'source'
            shutil.copytree(canonical, edit)
            path = edit / FO
            data = path.read_bytes()
            if mode in ('legacy', 'wrong'):
                replacement = b'<xr:Object>Configuration</xr:Object>' if mode == 'legacy' else b'<xr:Object>Configuration.WrongRoot</xr:Object>'
                path.write_bytes(H.replace_bytes_once(data, root_ref, replacement))
            if mode == 'content':
                reference = b'<xr:Object>Catalog.CovTemplate</xr:Object>'
                path.write_bytes(H.replace_bytes_once(data, reference, reference + b'\r\n\t\t\t\t<xr:Object>Constant.CovFlag</xr:Object>'))
            edited = source_tree(edit)
            assert set(FORM.source_delta(original, edited)) == (set() if mode == 'canonical' else {FO})
            try:
                rc = config(work, record, 'own-import', target, 'import', edit, expected=None)
                if mode == 'wrong':
                    record.update(success=rc != 0 and H.sha(target / '1Cv8.1CD') == baseline_hash, refusal_preserved_image=H.sha(target / '1Cv8.1CD') == baseline_hash)
                    continue
                assert rc == 0, 'valid alias/Content import refused'
                config(work, record, 'own-apply', target, 'apply', '--dynamic=disable', '--force')
                out = work / 'exported'
                config(work, record, 'own-export', target, 'export', out)
                after, digest = snapshot(work, record, 'applied', target)
                record['applied_rows_sha256'] = digest
                record['physical_delta'] = physical(before, after)
                expected_map = {catalog: [option], constant: [option]} if mode == 'content' else {catalog: [option]}
                assert cache_map(after) == expected_map
                assert source_tree(out) == (edited if mode == 'content' else original)
                settled = H.sha(target / '1Cv8.1CD')
                config(work, record, 'own-repeat', target, 'apply', '--dynamic=disable', '--force')
                assert H.sha(target / '1Cv8.1CD') == settled
                if mode == 'content':
                    config(work, record, 'own-inverse-import', target, 'import', canonical)
                    config(work, record, 'own-inverse-apply', target, 'apply', '--dynamic=disable', '--force')
                    restored, digest = snapshot(work, record, 'restored', target)
                    record['inverse_rows_sha256'] = digest
                    physical(before, restored)
                    assert FORM.cache_plain(before, FORM.CACHES['functional_options']) == FORM.cache_plain(restored, FORM.CACHES['functional_options'])
                    restored_out = work / 'restored-export'
                    config(work, record, 'own-inverse-export', target, 'export', restored_out)
                    assert source_tree(restored_out) == original
                record['success'] = True
            except Exception as error:
                record.update(success=False, error=str(error))
            finally:
                assert H.sha(base / '1Cv8.1CD') == baseline_hash and source_tree(edit) == edited
                save()
                print(profile, mode, record.get('success'), record.get('error'), flush=True)
    receipt['complete'] = True
    save()
    print('manifest', root / 'manifest.json', H.sha(root / 'manifest.json'), flush=True)
    expected_cases = 8 if args.alias_only else 10
    return 0 if len(receipt['cases']) == expected_cases and all(case.get('success') for case in receipt['cases']) else 1


if __name__ == '__main__':
    raise SystemExit(main())
