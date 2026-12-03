"""Compact, opt-in native File oracle for Role membership/body/default changes.

The inputs are the three generated, immutable first-apply Role controls.
No production databases or typical configuration corpus is used. The output
is local evidence only, never a fixture commit. Run serially in the native
reference lane after confirming sufficient lab space on F.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time
import uuid


PROFILES = ('8.3.27.2214', '8.5.1.1529')
CONTROL_MANIFEST = 'ffe301d03a7b96cc4fae7baf14b7f43cbb329142929a3c5f39b4fd5fa8668b02'
ROLE = 'CovObjectRights'
RENAMED = 'RoleLifecycleRenamed'
CASES = (
    ('add-empty', 'empty-role', 'rights-role'),
    ('add-rights', 'empty-role', 'rights-role'),
    ('remove-rights', 'rights-role', 'empty-role'),
    ('rename-rights', 'rights-role', 'rights-role'),
    ('remove-default', 'default-role', 'empty-role'),
    ('clear-default', 'default-role', 'rights-role'),
    ('set-default', 'rights-role', 'default-role'),
    ('rename-default', 'default-role', 'default-role'),
    ('remove-rights-body', 'rights-role', 'rights-role'),
)


def sha(path):
    with path.open('rb') as handle:
        return hashlib.file_digest(handle, 'sha256').hexdigest()


def tree(root):
    return {p.relative_to(root).as_posix(): sha(p) for p in sorted(root.rglob('*')) if p.is_file()}


def reserve(root, backend='file'):
    assert backend in ('file', 'postgresql', 'mssql')
    minimum = 15 if backend == 'file' else 20
    if shutil.disk_usage(root).free < minimum * 1024**3:
        raise RuntimeError(f'{backend}: free lab reserve below {minimum} GiB')


def control(root, manifest, profile, mode):
    entry = next(c for c in manifest['cases'] if c['profile'] == profile and c['mode'] == mode)
    assert entry['success']
    folder = root / profile / mode
    assert sha(folder / 'applied.1CD') == entry['applied_sha256']
    assert sha(folder / 'applied-rows.json') == entry['readback_sha256']
    assert tree(folder / 'source') == entry['source']
    return folder, entry


def replace_bytes_once(data, old, new):
    assert data.count(old) == 1, old
    return data.replace(old, new, 1)


def rename_reference(case, relative, data, old, new):
    data = replace_bytes_once(data, old, new)
    if case == 'rename-default' and relative == 'Configuration.xml':
        data = replace_bytes_once(data, f'>Role.{ROLE}<'.encode(), f'>Role.{RENAMED}<'.encode())
    return data


def planned_source(case, target, target_entry):
    """Validate the exact future source edits without creating directories."""
    expected = dict(target_entry['source'])
    if case in ('add-empty', 'remove-rights-body'):
        assert expected.pop(f'Roles/{ROLE}/Ext/Rights.xml')
    elif case in ('rename-rights', 'rename-default'):
        for path, marker, replacement, renamed in (
            ('Configuration.xml', f'<Role>{ROLE}</Role>', f'<Role>{RENAMED}</Role>', 'Configuration.xml'),
            (f'Roles/{ROLE}.xml', f'<Name>{ROLE}</Name>', f'<Name>{RENAMED}</Name>', f'Roles/{RENAMED}.xml'),
        ):
            data = (target / 'source' / path).read_bytes()
            expected.pop(path)
            expected[renamed] = hashlib.sha256(rename_reference(case, path, data, marker.encode(), replacement.encode())).hexdigest()
        expected[f'Roles/{RENAMED}/Ext/Rights.xml'] = expected.pop(f'Roles/{ROLE}/Ext/Rights.xml')
    return expected


def source_delta(before, expected):
    changed = sorted(k for k in before.keys() | expected.keys() if before.get(k) != expected.get(k))
    allowed = {'Configuration.xml', f'Roles/{ROLE}.xml', f'Roles/{ROLE}/Ext/Rights.xml', f'Roles/{RENAMED}.xml', f'Roles/{RENAMED}/Ext/Rights.xml'}
    assert changed and set(changed) <= allowed, changed
    return changed


def prepare_source(case, target, source):
    shutil.copytree(target / 'source', source)
    if case in ('add-empty', 'remove-rights-body'):
        # Only the new Role descriptor/member survives; omit its optional
        # rights sidecar. Delete only the exact file in this new owned copy.
        (source / f'Roles/{ROLE}/Ext/Rights.xml').unlink()
    elif case in ('rename-rights', 'rename-default'):
        root = source / 'Configuration.xml'
        root.write_bytes(rename_reference(case, 'Configuration.xml', root.read_bytes(), f'<Role>{ROLE}</Role>'.encode(), f'<Role>{RENAMED}</Role>'.encode()))
        descriptor = source / f'Roles/{ROLE}.xml'
        descriptor.write_bytes(rename_reference(case, f'Roles/{ROLE}.xml', descriptor.read_bytes(), f'<Name>{ROLE}</Name>'.encode(), f'<Name>{RENAMED}</Name>'.encode()))
        descriptor.rename(source / f'Roles/{RENAMED}.xml')
        (source / 'Roles' / ROLE).rename(source / 'Roles' / RENAMED)


def security_census(snapshot):
    """Record all tables that the reader exposes; do not infer empty user
    state from absent rows or a failed table decode."""
    data = json.loads(snapshot.read_bytes())
    result = {}
    for table in data['tables']:
        rows = table.get('data', {}).get('rows')
        result[table['name']] = {
            'rows': len(rows) if isinstance(rows, list) else None,
            'data_sha256': hashlib.sha256(json.dumps(table.get('data'), sort_keys=True, ensure_ascii=False).encode()).hexdigest(),
        }
    return result


def run_case(root, cache, native, reader, profile, case, before, target, before_entry, target_entry, record, save):
    reserve(root)
    work = root / profile / case
    work.mkdir(parents=True)
    base = work / 'base'
    base.mkdir()
    db = base / '1Cv8.1CD'
    shutil.copyfile(before / 'applied.1CD', db)
    assert sha(db) == before_entry['applied_sha256']
    source = work / 'source'
    prepare_source(case, target, source)
    source_hashes = tree(source)
    assert source_hashes == planned_source(case, target, target_entry)
    changed = source_delta(before_entry['source'], source_hashes)
    record.update({'profile': profile, 'case': case, 'source_hashes': source_hashes, 'changed_source_paths': changed, 'native_input_sha256': sha(db), 'steps': []})
    save()
    tmp = work / 'tmp'
    tmp.mkdir()
    env = dict(os.environ, TEMP=str(tmp), TMP=str(tmp), LANG='en_US.UTF-8')
    common = ['--db-path=' + str(base), '--data=' + str(cache)]

    def invoke(label, argv):
        reserve(root)
        start = time.monotonic()
        proc = subprocess.run([str(a) for a in argv], cwd=work, env=env, capture_output=True, timeout=900, creationflags=subprocess.CREATE_NO_WINDOW)
        (work / f'{label}.stdout').write_bytes(proc.stdout)
        (work / f'{label}.stderr').write_bytes(proc.stderr)
        record['steps'].append({'name': label, 'exit': proc.returncode, 'seconds': round(time.monotonic() - start, 3)})
        save()
        if proc.returncode:
            raise RuntimeError(f'{profile}/{case}/{label} refused; preserve evidence')

    def snapshot(label):
        copy = work / f'{label}.1CD'
        shutil.copyfile(db, copy)
        rows = work / f'{label}-rows.json'
        invoke('read-' + label, [reader, copy, rows])
        record[label] = {'file_sha256': sha(copy), 'rows_sha256': sha(rows), 'table_census': security_census(rows)}
        save()

    snapshot('before')
    # The first structural scope is deliberately without assigned users or
    # extension registrations. Missing/failed table reads are not zero.
    empty_security = ('V8USERPWDPLCS', 'V8USERS', 'V8USERSMATKEYS', '_USERSWORKHISTORY', '_EXTENSIONSINFO', '_EXTENSIONSINFONGS', '_EXTENSIONSRESTRUCT', '_EXTENSIONSRESTRUCTNGS')
    assert all(record['before']['table_census'].get(name, {}).get('rows') == 0 for name in empty_security)
    invoke('export-before', [native, 'infobase', 'config', 'export', *common, work / 'before-export'])
    invoke('import', [native, 'infobase', 'config', 'import', *common, source])
    snapshot('staged')
    invoke('apply', [native, 'infobase', 'config', 'apply', *common, '--dynamic=disable', '--force'])
    snapshot('applied')
    invoke('export-after', [native, 'infobase', 'config', 'export', *common, work / 'applied-export'])
    record['native_export'] = tree(work / 'applied-export')
    invoke('repeat', [native, 'infobase', 'config', 'apply', *common, '--dynamic=disable', '--force'])
    snapshot('repeat')
    assert sha(before / 'applied.1CD') == before_entry['applied_sha256']
    assert tree(before / 'source') == before_entry['source'] and tree(target / 'source') == target_entry['source']
    assert tree(source) == source_hashes
    record['success'] = True
    save()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--lab-root', type=Path, required=True)
    parser.add_argument('--controls', type=Path, required=True)
    parser.add_argument('--reader', type=Path, required=True)
    parser.add_argument('--reader-sha256', required=True)
    parser.add_argument('--native27', type=Path, required=True)
    parser.add_argument('--native85', type=Path, required=True)
    parser.add_argument('--execute', action='store_true', help='run native references; default is read-only plan')
    args = parser.parse_args()
    lab = args.lab_root.resolve(strict=True)
    assert os.name == 'nt' and lab.drive.upper() == 'F:' and lab.is_dir()
    controls = args.controls.resolve(strict=True)
    assert controls.is_relative_to(lab)
    manifest_path = controls / 'manifest.json'
    assert sha(manifest_path) == CONTROL_MANIFEST
    manifest = json.loads(manifest_path.read_bytes())
    reader = args.reader.resolve(strict=True)
    assert sha(reader) == args.reader_sha256
    executables = {PROFILES[0]: args.native27.resolve(strict=True), PROFILES[1]: args.native85.resolve(strict=True)}
    plans = []
    for profile in PROFILES:
        for case, before_mode, target_mode in CASES:
            old, old_entry = control(controls, manifest, profile, before_mode)
            new, new_entry = control(controls, manifest, profile, target_mode)
            changed = source_delta(old_entry['source'], planned_source(case, new, new_entry))
            print(profile, case, len(changed), 'controlled source paths')
            plans.append((profile, case, old, new, old_entry, new_entry))
    print('Validated controls; planned native existing stages:', len(plans), 'File reserve 15 GiB; SQL follow-up reserve 20 GiB')
    if not args.execute:
        return
    reserve(lab)
    root = lab / ('native-existing-role-lifecycle-' + uuid.uuid4().hex)
    root.mkdir()
    receipt = {'control_manifest_sha256': CONTROL_MANIFEST, 'reader_sha256': sha(reader), 'native_sha256': {p: sha(exe) for p, exe in executables.items()}, 'cases': []}

    def save():
        (root / 'manifest.json').write_text(json.dumps(receipt, indent=2, ensure_ascii=False), encoding='utf8')

    # One newly owned native cache per profile, no shared process or prior
    # lab cache. Retain all source/snapshot/log evidence even on a refusal.
    for profile in PROFILES:
        with tempfile.TemporaryDirectory(prefix='role-native-cache-', dir=root) as cache:
            for p, case, old, new, old_entry, new_entry in plans:
                if p != profile:
                    continue
                record = {}
                receipt['cases'].append(record)
                run_case(root, Path(cache), executables[p], reader, p, case, old, new, old_entry, new_entry, record, save)
    receipt['complete'] = True
    save()
    print('Manifest', root / 'manifest.json', sha(root / 'manifest.json'))


if __name__ == '__main__':
    main()
