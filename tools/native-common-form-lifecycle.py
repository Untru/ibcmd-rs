"""Replay frozen historical CommonForm references using only ibcmd-rs.

The default only verifies frozen inputs and the actual candidate identity.
Executing creates disposable File copies under F and uses the candidate for
every source import/export and apply. Historical native stages/postimages
are read-only. New edits are own roundtrips, not new native measurements.
"""

import argparse
import hashlib
import importlib.util
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import uuid
import zlib
from pathlib import Path
from xml.etree import ElementTree as ET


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
    'functional_options': 'cf8b5e0f-5e46-4cf4-bc6f-204eae2c4e8a.si',
}
NAME_ROWS = frozenset(('dbnames', 'dbnamesversion-dbnames'))
GIB = 1024**3
MIB = 1024**2


def source_tree(path):
    return {name: sha for name, sha in HARNESS.tree(path).items() if name != 'ConfigDumpInfo.xml'}


def source_delta(left, right):
    return sorted(name for name in left.keys() | right.keys() if left.get(name) != right.get(name))


def form_owner_ids(baseline):
    owners = {}
    for path in sorted((baseline / 'CommonForms').glob('*.xml')):
        obj, = ET.parse(path).getroot()
        assert obj.tag.rsplit('}', 1)[-1] == 'CommonForm'
        identity = str(uuid.UUID(obj.attrib['uuid']))
        assert path.stem not in owners and identity not in owners.values()
        owners[path.stem] = identity
    assert set(owners) == set(FORMS), 'unexpected generated CommonForm membership'
    return frozenset(owners.values())


def bound_own_physical_delta(before, after, removed_owners=frozenset()):
    """Do not confuse a verified row-key count with a physical table definition.

    Preserve the old full raw score and additionally require exact table schema,
    complete reader key verification, and the only authored owner removals.
    """
    delta = HARNESS.file_snapshot_delta(before, after)
    definitions = lambda snapshot: {
        table['name']: {key: value for key, value in table.items() if key not in ('data', 'keys')}
        for table in snapshot['tables']
    }
    def checked_keys(snapshot):
        tables = {table['name']: table for table in snapshot['tables']}
        result = {}
        for name, rows in snapshot['services'].items():
            keys = {(row['name'].lower(), row['part']) for row in rows}
            table = tables[name]
            assert len(keys) == len(rows) == len(table['data']['rows'])
            assert table['keys'] == {'verified': len(keys)}, 'incomplete physical service-key verification'
            result[name] = keys
        assert set(result) == {'CONFIG', 'CONFIGSAVE', 'PARAMS', 'FILES'}
        return result
    old, new = checked_keys(before), checked_keys(after)
    expected_removed = {
        key for key in old['CONFIG']
        if key[0].split('.', 1)[0] in removed_owners
    }
    assert all((owner, 0) in expected_removed for owner in removed_owners), 'unbound removed Form owner'
    expected = dict(old)
    expected['CONFIG'] = old['CONFIG'] - expected_removed
    delta['table_schema_equal'] = definitions(before) == definitions(after)
    delta['expected_removed_config_keys'] = sorted(expected_removed)
    delta['service_key_inventory_equal_to_plan'] = expected == new
    delta['unexpected_service_keys'] = {
        table: {'missing': sorted(expected[table] - new[table]), 'extra': sorted(new[table] - expected[table])}
        for table in expected if expected[table] != new[table]
    }
    return delta, (delta['table_schema_equal'] and not delta['nonservice_tables_changed']
                   and delta['service_key_inventory_equal_to_plan']
                   and dbnames_payloads(before) == dbnames_payloads(after))


def removed_reference_files(original):
    """Only the generated FunctionalOption's direct known Form references."""
    edits = {}
    for path in sorted((original / 'FunctionalOptions').glob('*.xml')):
        data = path.read_bytes()
        changed = data
        for form in FORMS:
            line = f'\t\t\t\t<xr:Object>CommonForm.{form}</xr:Object>\r\n'.encode()
            if line in changed:
                changed = HARNESS.replace_bytes_once(changed, line, b'')
        if changed != data:
            edits[path.relative_to(original).as_posix()] = changed
    return edits


def expected_edit_paths(original, stage):
    if stage == 'body':
        return {BODY}
    if stage == 'flags':
        return {BODY, DESCRIPTOR}
    assert stage in ('remove', 'remove-stale')
    result = {'Configuration.xml'} | {name for name in source_tree(original) if name.startswith('CommonForms/')}
    if stage == 'remove':
        result.update(removed_reference_files(original))
    return result


def dbnames_payloads(snapshot):
    rows = [row for row in snapshot['services']['PARAMS'] if row['name'].lower() in NAME_ROWS]
    by_key = {(row['name'].lower(), row['part']): (row['size'], row['attributes'], row['hex']) for row in rows}
    assert len(by_key) == len(rows) and {name for name, _ in by_key} == NAME_ROWS
    for name in NAME_ROWS:
        parts = sorted(part for key, part in by_key if key == name)
        assert parts == list(range(len(parts)))
    return by_key


def logical_initial_physical_delta(before, after):
    """Compare same-stage independent initial publications, not page addresses.

    The historical reader's Table Debug form has an exact physical-page
    suffix. Retain its entire field/index prefix, refuse any other spelling,
    and report all actual data differences. DBNames generation UUIDs and
    compression representation remain in the separate raw score.
    """
    layout = re.compile(r'^(Table \{.*), records_page: \d+, blob_page: \d+, index_page: \d+ \}$', re.S)
    def physical(snapshot):
        result = {}
        for table in snapshot['tables']:
            matched = layout.fullmatch(table['definition'])
            assert matched is not None, 'unknown physical snapshot table definition representation'
            assert table['name'] not in result and 'rows' in table['data'] and 'verified' in table['keys'], 'incomplete table readback'
            result[table['name']] = (matched.group(1), table['field_names'], table['data'], table['keys'])
        return result
    def dbnames_plain(snapshot):
        payloads = dbnames_payloads(snapshot)
        packed = bytes.fromhex(''.join(value[2] for key, value in sorted(payloads.items()) if key[0] == 'dbnames'))
        decoder = zlib.decompressobj(-15)
        plain = decoder.decompress(packed) + decoder.flush()
        assert decoder.eof and not decoder.unused_data and not decoder.unconsumed_tail
        return plain
    a, b = physical(before), physical(after)
    changed = sorted(name for name in a.keys() & b.keys() if a[name][:2] != b[name][:2])
    nonservice = (a.keys() & b.keys()) - {'CONFIG', 'CONFIGSAVE', 'PARAMS', 'FILES'}
    data_changed = sorted(name for name in nonservice if a[name][2:] != b[name][2:])
    return {
        'schema_equal': a.keys() == b.keys() and not changed,
        'schema_changed': changed, 'missing_tables': sorted(a.keys() - b.keys()), 'extra_tables': sorted(b.keys() - a.keys()),
        'nonservice_data_or_key_changes': data_changed,
        'dbnames_logical_equal': dbnames_plain(before) == dbnames_plain(after),
    }


def cache_plain(snapshot, name):
    parts = sorted((row for row in snapshot['services']['PARAMS'] if row['name'].lower() == name), key=lambda row: row['part'])
    assert parts and [p['part'] for p in parts] == list(range(len(parts)))
    packed = bytes.fromhex(''.join(p['hex'] for p in parts))
    assert all(p['size'] == len(packed) for p in parts), 'incomplete logical cache size'
    decoder = zlib.decompressobj(-15)
    plain = decoder.decompress(packed) + decoder.flush()
    assert decoder.eof and not decoder.unused_data and not decoder.unconsumed_tail
    return plain


def cache(snapshot, name):
    return hashlib.sha256(cache_plain(snapshot, name)).hexdigest()


def functional_option_inverse_map(plain):
    """Strict measured flat CF8B5E0F inverse-cache envelope, not a prefix parse."""
    match = re.fullmatch(rb'\xef\xbb\xbf\{0,\r\n\{([^{}\r\n]+)\}\r\n\}', plain)
    assert match is not None, 'invalid complete functional option cache envelope'
    tokens = iter(match.group(1).decode('ascii').split(','))
    def count():
        token = next(tokens)
        value = int(token)
        assert value >= 0 and str(value) == token, 'invalid functional option count'
        return value
    def identity():
        token = next(tokens)
        value = uuid.UUID(token)
        assert value.int != 0 and str(value) == token, 'invalid functional option identity'
        return token
    result = {}
    for _ in range(count()):
        target = identity()
        options = [identity() for _ in range(count())]
        assert target not in result and options and len(options) == len(set(options)), 'duplicate/empty functional option cache entry'
        result[target] = options
    assert next(tokens, None) is None, 'trailing functional option cache values'
    return result


def functional_option_cache_transition(before, after, removed_owners=frozenset()):
    """Only the controlled Form deletion removes target identities.

    Preserve every other target's ordered option list and compare unchanged
    maps byte-exactly. The runtime's hash-table iteration order can change
    when the target set changes; the engine test separately proves the full
    first-writer byte projection.
    """
    previous = functional_option_inverse_map(before)
    expected = {target: options for target, options in previous.items() if target not in removed_owners}
    effective = functional_option_inverse_map(after)
    return effective == expected and (expected != previous or before == after)


def create_source(original, target, stage, profile):
    assert not target.exists()
    for path in original.rglob('*'):
        if not path.is_file():
            continue
        relative = path.relative_to(original)
        if relative.as_posix() == 'ConfigDumpInfo.xml' or (stage in ('remove', 'remove-stale') and relative.parts[0] == 'CommonForms'):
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
    if stage in ('remove', 'remove-stale'):
        path = target / 'Configuration.xml'
        data = path.read_bytes()
        for form in FORMS:
            line = f'\t\t\t<CommonForm>{form}</CommonForm>\r\n'.encode()
            data = HARNESS.replace_bytes_once(data, line, b'')
        path.write_bytes(data)
        if stage == 'remove':
            for name, content in removed_reference_files(original).items():
                (target / name).write_bytes(content)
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
    # Keep the three independent forward/inverse candidate bases, historical
    # stage/applied copies, write backups, exports, complete snapshots, logs
    # and own work dirs. No native platform process or cache is created.
    retained = 0
    for _, _, folder, _ in plans:
        db = (folder / 'applied.1CD').stat().st_size
        rows = (folder / 'applied-rows.json').stat().st_size
        source = sum(path.stat().st_size for path in (folder / 'source').rglob('*') if path.is_file())
        retained += 40 * db + 20 * rows + 20 * source + 32 * MIB
    estimated = retained + 2 * GIB
    free = shutil.disk_usage(lab).free
    return {'retained_allowance_bytes': retained, 'own_work_allowance_bytes': 2 * GIB,
            'estimated_peak_bytes': estimated, 'free_bytes': free, 'reserve_bytes': 15 * GIB,
            'eligible': free >= 15 * GIB + estimated}


def frozen_readback(lab, profile, mode, folder, entry):
    root = lab / 'common-form-final-readback-7f188296'
    manifest = root / 'manifest.json'
    assert HARNESS.sha(manifest) == 'f773fb788c764d8a39fad456ba8ec42a39a55d6e1d7bdd0bbf5a3794e81076bd'
    case = next(row for row in json.loads(manifest.read_bytes())['cases']
                if (row['profile'], row['mode']) == (profile, mode))
    assert case['exact']
    native_step = next(step for step in case['steps'] if step['kind'] == 'native')
    assert native_step['exit'] == 0 and native_step['source_sha256'] == entry['applied_sha256']
    control = root / folder.parents[1].name
    reference = control / 'native/xml'
    assert HARNESS.tree(reference) == HARNESS.tree(control / 'own/xml')
    assert len(HARNESS.tree(reference)) == case['files']
    assert HARNESS.sha(folder / 'staged.1CD') == entry['staged_sha256']
    return reference


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--lab-root', required=True, type=Path)
    parser.add_argument('--candidate', required=True, type=Path)
    parser.add_argument('--candidate-sha256', required=True)
    parser.add_argument('--commit', required=True)
    parser.add_argument('--reader', required=True, type=Path)
    parser.add_argument('--reader-sha256', required=True)
    parser.add_argument('--profile', action='append', choices=tuple(CONTROLS))
    parser.add_argument('--mode', action='append', choices=('composition', 'presentation'))
    parser.add_argument('--execute', action='store_true')
    args = parser.parse_args()
    lab = args.lab_root.resolve(strict=True)
    assert os.name == 'nt' and lab.drive.upper() == 'F:' and lab.is_dir()
    candidate, reader = (path.resolve(strict=True) for path in (args.candidate, args.reader))
    assert HARNESS.sha(candidate) == args.candidate_sha256.lower()
    assert HARNESS.sha(reader) == args.reader_sha256.lower()
    own_env = dict(os.environ, PATH='', LANG='en_US.UTF-8')
    for key in list(own_env):
        if key.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_')):
            del own_env[key]
    info = json.loads(subprocess.check_output([str(candidate), 'build-info'], env=own_env, timeout=30))
    assert info.get('package') == 'ibcmd-rs' and info.get('commit') == args.commit and info.get('dirty') is False
    plans = [plan for plan in frozen_controls(lab)
             if (not args.profile or plan[0] in args.profile) and (not args.mode or plan[1] in args.mode)]
    assert plans
    references = {(p, m): frozen_readback(lab, p, m, f, e) for p, m, f, e in plans}
    disk = disk_preflight(lab, plans)
    if not args.execute:
        print(f'Validated {len(plans)} frozen native stages, postimages and historical readbacks; no writes')
        print(json.dumps(disk))
        return
    assert disk['eligible'], 'F reserve plus retained compact case allowance insufficient'
    run = lab / ('own-existing-common-form-' + uuid.uuid4().hex)
    run.mkdir()
    receipt = {'candidate': info, 'candidate_sha256': HARNESS.sha(candidate),
               'reader_sha256': HARNESS.sha(reader), 'driver_sha256': HARNESS.sha(Path(__file__).resolve()),
               'preflight': disk, 'native_processes': 0, 'scope': 'frozen native initial-stage replay and own-only existing source roundtrips',
               'cases': []}
    manifest = run / 'manifest.json'

    def save():
        temporary = manifest.with_suffix('.tmp')
        temporary.write_text(json.dumps(receipt, indent=2), encoding='utf-8')
        temporary.replace(manifest)

    for profile, mode, folder, entry in plans:
        case = run / profile / mode
        case.mkdir(parents=True)
        reference = references[profile, mode]
        reference_tree = HARNESS.tree(reference)
        record = {'profile': profile, 'mode': mode, 'input_sha256': entry['applied_sha256'],
                  'historical_native_export_sha256': hashlib.sha256(json.dumps(reference_tree,sort_keys=True).encode()).hexdigest(),
                  'steps': [], 'edits': []}
        receipt['cases'].append(record)
        save()
        tmp = case / 'tmp'
        tmp.mkdir()
        candidate_env = dict(own_env, TEMP=str(tmp), TMP=str(tmp))

        def invoke(label, argv, accepted=(0,)):
            HARNESS.reserve(lab)
            assert Path(argv[0]).resolve(strict=True) in (candidate, reader)
            start = time.monotonic()
            result = subprocess.run([str(value) for value in argv], cwd=case, env=candidate_env,
                                    capture_output=True, timeout=900, creationflags=subprocess.CREATE_NO_WINDOW)
            (case / f'{label}.stdout').write_bytes(result.stdout)
            (case / f'{label}.stderr').write_bytes(result.stderr)
            record['steps'].append({'name': label, 'exit': result.returncode, 'seconds': round(time.monotonic()-start, 3)})
            save()
            if accepted is not None and result.returncode not in accepted:
                raise RuntimeError(f'{profile}/{mode}/{label}: exit {result.returncode}')
            return result.returncode

        def config(label, base, command, *tail, accepted=(0,)):
            return invoke(label, [candidate, 'infobase', 'config', command, f'--db-path={base}',
                                  f'--data={case/("data-"+base.name)}', f'--platform={profile}', *tail], accepted)

        def copy_base(label, source_image, expected_sha):
            base = case / label
            base.mkdir()
            shutil.copyfile(source_image, base / '1Cv8.1CD')
            assert HARNESS.sha(base / '1Cv8.1CD') == expected_sha
            return base

        def read(label, base):
            out = case / f'{label}.json'
            invoke('read-' + label, [reader, base / '1Cv8.1CD', out])
            return json.loads(out.read_bytes())

        try:
            # Historical native ConfigSave and applied postimage are immutable,
            # already recorded. The candidate is the only configuration tool.
            initial_base = copy_base('frozen-stage', folder/'staged.1CD', entry['staged_sha256'])
            historical_base = copy_base('frozen-applied', folder/'applied.1CD', entry['applied_sha256'])
            historical_rows = read('historical-applied-current-reader', historical_base)
            historical_cache = {kind: cache(historical_rows, name) for kind, name in CACHES.items()}
            baseline = case/'baseline-own-export'
            config('baseline-export', historical_base, 'export', baseline)
            own_baseline_tree = HARNESS.tree(baseline)
            record['baseline_xml_delta'] = source_delta(reference_tree, own_baseline_tree)
            # An export regression must remain visible in the frozen-native
            # score, but must not prevent independent own-only apply evidence.
            assert HARNESS.sha(historical_base/'1Cv8.1CD') == entry['applied_sha256'], 'baseline export changed its source DB'
            before_sha = HARNESS.sha(initial_base/'1Cv8.1CD')
            rc = config('frozen-stage-apply', initial_base, 'apply', '--dynamic=disable', '--force', accepted=None)
            initial_receipt = {'exit': rc}
            if rc:
                initial_receipt['refusal_preserved_preimage'] = HARNESS.sha(initial_base/'1Cv8.1CD') == before_sha
                initial_receipt['logical_pass'] = initial_receipt['strict_pass'] = False
            else:
                initial_rows = read('frozen-stage-applied', initial_base)
                initial_out = case/'frozen-stage-export'
                config('frozen-stage-export', initial_base, 'export', initial_out)
                initial_receipt['full_xml_delta'] = source_delta(reference_tree, HARNESS.tree(initial_out))
                initial_receipt['same_candidate_export_delta'] = source_delta(own_baseline_tree, HARNESS.tree(initial_out))
                initial_receipt['physical_delta'] = HARNESS.file_snapshot_delta(historical_rows,initial_rows)
                initial_receipt['dbnames_equal'] = dbnames_payloads(historical_rows)==dbnames_payloads(initial_rows)
                initial_receipt['cache_equal'] = historical_cache=={kind:cache(initial_rows,name) for kind,name in CACHES.items()}
                initial_receipt['logical_physical_delta'] = logical_initial_physical_delta(historical_rows, initial_rows)
                measured = initial_receipt['logical_physical_delta']
                initial_receipt['logical_pass'] = (not initial_receipt['full_xml_delta']
                    and measured['schema_equal'] and not measured['nonservice_data_or_key_changes']
                    and measured['dbnames_logical_equal'] and initial_receipt['cache_equal']
                    and not initial_rows['services']['CONFIGSAVE'])
                initial_receipt['strict_pass'] = (initial_receipt['logical_pass']
                    and initial_receipt['dbnames_equal'] and initial_receipt['physical_delta']['table_definitions_equal']
                    and not initial_receipt['physical_delta']['nonservice_tables_changed']
                    and not any(initial_receipt['physical_delta']['service_raw_differences'].values()))
            record['historical_initial_replay'] = initial_receipt
            save()
            # An authored deletion that leaves another descriptor pointing at
            # the missing Form is invalid, not a positive lifecycle case.
            # Preserve the negative control; exercise the valid combined source
            # separately with the referring declarations explicitly edited.
            stale_refs = removed_reference_files(baseline)
            if stale_refs:
                invalid_base = copy_base('remove-stale-base', folder/'applied.1CD', entry['applied_sha256'])
                invalid_source = case/'source-remove-stale'
                create_source(baseline, invalid_source, 'remove-stale', profile)
                original_sha = HARNESS.sha(invalid_base/'1Cv8.1CD')
                invalid_rc = config('remove-stale-import', invalid_base, 'import', invalid_source, accepted=None)
                record['invalid_remove_control'] = {
                    'referring_files': sorted(stale_refs), 'exit': invalid_rc,
                    'preimage_unchanged': HARNESS.sha(invalid_base/'1Cv8.1CD') == original_sha,
                }
                save()
            for stage in ('body', 'flags', 'remove'):
                base = copy_base(stage+'-base', folder/'applied.1CD', entry['applied_sha256'])
                source = case/('source-'+stage)
                authored = create_source(baseline, source, stage, profile)
                row = {'stage': stage, 'source_delta': source_delta(source_tree(baseline), authored)}
                assert set(row['source_delta']) == expected_edit_paths(baseline, stage), 'unexpected authored Form edit paths'
                record['edits'].append(row)
                before_sha = HARNESS.sha(base/'1Cv8.1CD')
                rc = config(stage+'-import', base, 'import', source, accepted=None)
                if rc:
                    row.update({'refused_operation':'import','exit':rc,'refusal_preserved_preimage':HARNESS.sha(base/'1Cv8.1CD')==before_sha,'logical_pass':False})
                    save()
                    continue
                staged_sha = HARNESS.sha(base/'1Cv8.1CD')
                rc = config(stage+'-apply', base, 'apply', '--dynamic=disable','--force',accepted=None)
                if rc:
                    row.update({'refused_operation':'apply','exit':rc,'refusal_preserved_preimage':HARNESS.sha(base/'1Cv8.1CD')==staged_sha,'logical_pass':False})
                    save()
                    continue
                after = read(stage+'-applied',base)
                out = case/(stage+'-export')
                config(stage+'-export',base,'export',out)
                row['xml_delta'] = source_delta(authored, source_tree(out))
                row['physical_delta'], row['physical_unchanged'] = bound_own_physical_delta(
                    historical_rows, after, form_owner_ids(baseline) if stage == 'remove' else frozenset())
                row['caches'] = {kind:cache(after,name) for kind,name in CACHES.items()}
                row['functional_option_inverse_map_exact'] = functional_option_cache_transition(
                    cache_plain(historical_rows, CACHES['functional_options']),
                    cache_plain(after, CACHES['functional_options']),
                    form_owner_ids(baseline) if stage == 'remove' else frozenset())
                row['body_caches_unchanged'] = stage!='body' or row['caches']==historical_cache
                row['stage_empty'] = not after['services']['CONFIGSAVE']
                settled_sha = HARNESS.sha(base/'1Cv8.1CD')
                config(stage+'-repeat',base,'apply','--dynamic=disable','--force')
                row['repeat_unchanged'] = HARNESS.sha(base/'1Cv8.1CD')==settled_sha
                reverse = case/(stage+'-reverse-source')
                expected_reverse = create_source(baseline,reverse,'restore',profile)
                config(stage+'-reverse-import',base,'import',reverse)
                config(stage+'-reverse-apply',base,'apply','--dynamic=disable','--force')
                reverted = read(stage+'-reverted',base)
                reverse_out = case/(stage+'-reverse-export')
                config(stage+'-reverse-export',base,'export',reverse_out)
                row['inverse_xml_delta'] = source_delta(expected_reverse,source_tree(reverse_out))
                row['inverse_delta'],row['inverse_physical_unchanged'] = bound_own_physical_delta(historical_rows,reverted)
                row['inverse_cache_equal'] = historical_cache=={kind:cache(reverted,name) for kind,name in CACHES.items()}
                row['inverse_stage_empty'] = not reverted['services']['CONFIGSAVE']
                row['source_unchanged'] = source_tree(source)==authored
                row['logical_pass'] = (not row['xml_delta'] and row['physical_unchanged'] and row['body_caches_unchanged']
                    and row['functional_option_inverse_map_exact']
                    and row['stage_empty'] and row['repeat_unchanged'] and not row['inverse_xml_delta']
                    and row['inverse_physical_unchanged'] and row['inverse_cache_equal'] and row['inverse_stage_empty'] and row['source_unchanged'])
                save()
            record['frozen_inputs_unchanged'] = (HARNESS.sha(folder/'applied.1CD') == entry['applied_sha256']
                and HARNESS.sha(folder/'staged.1CD') == entry['staged_sha256']
                and HARNESS.sha(folder/'applied-rows.json') == entry['readback_sha256']
                and HARNESS.tree(folder/'source') == entry['source'] and HARNESS.tree(reference)==reference_tree)
            record['own_edit_logical_pass'] = (len(record['edits'])==3 and all(e['logical_pass'] for e in record['edits'])
                                                and record['frozen_inputs_unchanged']
                                                and (not stale_refs or (record['invalid_remove_control']['exit'] != 0
                                                    and record['invalid_remove_control']['preimage_unchanged'])))
        except Exception as error:
            record['error'] = f'{type(error).__name__}: {error}'
            record['own_edit_logical_pass'] = False
        save()
        print(profile, mode, 'own edits PASS' if record['own_edit_logical_pass'] else 'own edits FAIL', flush=True)
    receipt['own_edit_logical_pass'] = all(record['own_edit_logical_pass'] for record in receipt['cases'])
    receipt['historical_initial_logical_pass'] = all(record.get('historical_initial_replay',{}).get('logical_pass',False) for record in receipt['cases'])
    receipt['historical_initial_strict_pass'] = all(record.get('historical_initial_replay',{}).get('strict_pass',False) for record in receipt['cases'])
    save()
    print(manifest, HARNESS.sha(manifest), flush=True)
    if not receipt['own_edit_logical_pass'] or not receipt['historical_initial_logical_pass']:
        raise SystemExit(1)


if __name__ == '__main__':
    main()
