"""Native-free File Role Rights replay against immutable synthetic controls.

The raw Rights and 17 service oracle is two independent native first applies,
not a native existing-state postimage. Expected Rights.xml is the known own
export of the exact independent native NEW donor. Do not equate generated
noncanonical input XML with that canonical projection. Default: read-only
preflight; --execute deliberately creates fresh disposable F: directories.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import uuid
import xml.etree.ElementTree as ET
import zlib


GIB = 1024**3
MIB = 1024**2
RESERVE = 15 * GIB
PROFILES = ('8.3.27.2214', '8.5.1.1529')
ROLE_PATH = 'Roles/CovObjectRights/Ext/Rights.xml'
OLD_MANIFEST = 'ffe301d03a7b96cc4fae7baf14b7f43cbb329142929a3c5f39b4fd5fa8668b02'
NEW_MANIFEST = '15c2d024253af03949dcdf363629be62013203a5473fda34ee6edaf4cfe9cb7f'
PRIOR_SCRIPT = '88ab7283009973934df695c2060aa0be75632d5e34c1dc5fe122bda212199c0d'
PRIOR_RED_MANIFEST = '15f8423ba88c53ebef0d1a2902e12b99a086307c68bc3468da5e27b59c7458f2'
READER_SHA = 'f4379ece166d8247d779a96483122c6a7b37252c259c444cf2c55e350ce30df9'
ROLE_RECEIPT_SHA = '20e201937c7852b21225e3b5c6b471b93dc1381eba07c8738f723a375872241b'
CANONICAL_EXPORTER = '91fd16f26ee1ae3080594686a7d80678d20982df'
CANONICAL_EXPORTER_SHA = 'c867a8b8d9d976c5cb7b86e634f2fc5774cd535f0589a6b801564275e99e213b'
EXPECTED = {
    PROFILES[0]: {
        'old_rights': '1350cc768544679e71d3bfec74838c94ca42687f0652b6cbdd6a972c3de92dfd',
        'new_rights': 'da58a059b0f3c53e4e2115c527b2c85c512b1d5c7014d11121b0552eedb8d60c',
        'canonical_xml': 'cb13fb61e056bb03b95623c7a8d4ad06bd1d8a6e90e435e3813772da1a8ca652',
    },
    PROFILES[1]: {
        'old_rights': '723254925714d2d08a1df79db3233dfbe4e6e55f45eef546f96790d2ecbdf871',
        'new_rights': '6dad8c081f5fc598a4a1f71a2f6d3deaae55a7d4e83296fdf0410b2660a80bfb',
        'canonical_xml': '216f9bf6e9b239300c603913bfd5618b45f509bd65222c85646f386f530827af',
    },
}


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def digest(blob):
    return hashlib.sha256(blob).hexdigest()


def sha(path):
    with path.open('rb') as handle:
        return hashlib.file_digest(handle, 'sha256').hexdigest()


def tree(root):
    return {p.relative_to(root).as_posix(): sha(p) for p in sorted(root.rglob('*')) if p.is_file()}


def tree_bytes(root):
    return sum(p.stat().st_size for p in root.rglob('*') if p.is_file())


def read_json(path):
    return json.loads(path.read_bytes())


def own_env(base):
    env = {k: v for k, v in base.items() if not k.upper().startswith(('V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_', 'IBCMD_'))}
    env['PATH'] = ''
    return env


def inflate_complete(raw):
    decoder = zlib.decompressobj(-15)
    plain = decoder.decompress(raw) + decoder.flush()
    require(decoder.eof and not decoder.unused_data and not decoder.unconsumed_tail, 'incomplete raw deflate')
    return plain


def logical_value(raw):
    # Preserve the earlier service oracle's treatment of raw service streams.
    try:
        return inflate_complete(raw)
    except (zlib.error, RuntimeError):
        return raw


def keyed(snapshot, table):
    result = {}
    for row in snapshot['services'][table]:
        key = (row['name'].lower(), int(row['part']))
        require(key not in result, f'duplicate {table} physical part {key}')
        result[key] = row
    return result


def stored(snapshot, table, name):
    parts = sorted((part, value) for (key, part), value in keyed(snapshot, table).items() if key == name.lower())
    require(parts and [part for part, _ in parts] == list(range(len(parts))), f'missing or noncontiguous {table}.{name}')
    payload = b''.join(bytes.fromhex(value['hex']) for _, value in parts)
    require(all(int(value['size']) == len(payload) for _, value in parts), f'wrong {table}.{name} total size')
    return payload


def physical_other(snapshot):
    excluded = {'CONFIG', 'CONFIGSAVE', 'PARAMS', 'FILES'}
    return {table['name']: table if table['name'].upper() not in excluded else table['definition'] for table in snapshot['tables']}


def physical_unrelated_stage(snapshot):
    # ConfigSave itself may allocate pages while the import is staged.
    return {key: value for key, value in physical_other(snapshot).items() if key.upper() != 'CONFIGSAVE'}


def schema_hash(snapshot):
    schema = next(table for table in snapshot['tables'] if table['name'].lower() == 'dbschema')
    column = next(i for i, field in enumerate(schema['field_names']) if field.lower() == 'serializeddata')
    require(len(schema['data']['rows']) == 1, 'unexpected DBSchema cardinality')
    return digest(bytes.fromhex(schema['data']['rows'][0][column]['hex']))


def service_hashes(snapshot):
    names = {name for name, _ in keyed(snapshot, 'PARAMS') if name == 'dbnames' or name.endswith('.si')}
    return {name: digest(logical_value(stored(snapshot, 'PARAMS', name))) for name in sorted(names)}


def compare_services(native, actual):
    want, have = service_hashes(native), service_hashes(actual)
    different = [key for key in sorted(want.keys() & have.keys()) if want[key] != have[key]]
    return {
        'native_dbschema': schema_hash(native), 'candidate_dbschema': schema_hash(actual),
        'dbschema_equal': schema_hash(native) == schema_hash(actual),
        'service_expected': len(want), 'service_equal': len(want.keys() & have.keys()) - len(different),
        'service_different': different, 'service_missing': sorted(want.keys() - have.keys()),
        'service_extra': sorted(have.keys() - want.keys()),
    }


def frozen_control(root, profile, mode, expected_manifest):
    manifest = root / 'manifest.json'
    require(sha(manifest) == expected_manifest, 'frozen control manifest drift')
    case = next(c for c in read_json(manifest)['cases'] if c['profile'] == profile and c['mode'] == mode)
    folder = root / profile / mode
    require(case['success'] and tree(folder / 'source') == case['source'], 'frozen source drift')
    require(sha(folder / 'applied.1CD') == case['applied_sha256'], 'frozen donor database drift')
    require(sha(folder / 'applied-rows.json') == case['readback_sha256'], 'frozen donor snapshot drift')
    return folder, case


def semantic_receipt(stdout, expected, source_sha):
    values = dict(line.split(' sha256 ', 1) for line in stdout.decode('utf8').splitlines() if ' sha256 ' in line)
    require(values.get('Plaintext') == expected['new_rights'], 'typed source writer differs from native Rights plaintext')
    require(values.get('XML') == source_sha, 'typed receipt did not bind the exact original edited Rights.xml')
    require(values.get('Canonical export') == expected['canonical_xml'], 'typed receipt did not bind canonical export bytes')
    require('Typed read-back accepted' in stdout.decode('utf8').splitlines(), 'typed semantic source projection not accepted')
    return values


def preflight(args):
    lab = args.lab_root.resolve(strict=True)
    require(os.name == 'nt' and lab.drive.upper() == 'F:' and lab.is_dir(), 'only F: laboratory output is supported')
    old_root = (lab / 'initial-role-first-apply-680d3012eb').resolve(strict=True)
    new_root = (lab / 'initial-roles-extended-4ddf47ce07').resolve(strict=True)
    require(old_root.is_relative_to(lab) and new_root.is_relative_to(lab), 'control folder escaped lab')
    require(sha(lab / 'replay-existing-role-rights-file-20261203.py') == PRIOR_SCRIPT, 'prior immutable probe script changed')
    prior_red = lab / 'existing-role-rights-file-91fd16f26-b612e49b' / 'manifest.json'
    require(sha(prior_red) == PRIOR_RED_MANIFEST, 'prior red receipt drift')
    reader = (lab / 'bootstrap/common-resources-4297a47a81/service-reader.exe').resolve(strict=True)
    require(sha(reader) == READER_SHA, 'frozen reader drift')
    helper = args.role_receipt.resolve(strict=True)
    require(sha(helper) == args.role_receipt_sha256.lower() == ROLE_RECEIPT_SHA, 'typed receipt helper hash mismatch')
    canonical = {PROFILES[0]: args.canonical27.resolve(strict=True), PROFILES[1]: args.canonical85.resolve(strict=True)}
    requested = tuple(args.profile or PROFILES)
    require(len(requested) == len(set(requested)), 'duplicate requested profile')
    plans, retained, transient = [], 0, 0
    for profile in requested:
        old, before = frozen_control(old_root, profile, 'rights-role', OLD_MANIFEST)
        new, after = frozen_control(new_root, profile, 'role-restrictions', NEW_MANIFEST)
        a, b = before['source'], after['source']
        require(a.keys() == b.keys() and [k for k in a if a[k] != b[k]] == [ROLE_PATH], 'control source delta not Rights-only')
        owner = ET.parse(new / 'source/Roles/CovObjectRights.xml').getroot()[0].attrib['uuid']
        role_key = str(uuid.UUID(owner)) + '.0'
        native_before = read_json(old / 'applied-rows.json')
        native_after = read_json(new / 'applied-rows.json')
        expected = EXPECTED[profile]
        require(digest(inflate_complete(stored(native_before, 'CONFIG', role_key))) == expected['old_rights'], 'old native Rights hash drift')
        require(digest(inflate_complete(stored(native_after, 'CONFIG', role_key))) == expected['new_rights'], 'new native Rights hash drift')
        require(sha(canonical[profile]) == expected['canonical_xml'], 'canonical own export of native new donor drift')
        require(service_hashes(native_before) == service_hashes(native_after) and len(service_hashes(native_after)) == 17 and schema_hash(native_before) == schema_hash(native_after), 'frozen native Role service/schema controls not invariant')
        result = subprocess.run([str(helper), str(new / 'source'), ROLE_PATH, str(canonical[profile])], env=own_env(os.environ), capture_output=True, timeout=60)
        require(result.returncode == 0, f'{profile}: frozen typed receipt failed')
        semantic_receipt(result.stdout, expected, b[ROLE_PATH])
        db = max((old / 'applied.1CD').stat().st_size, (new / 'applied.1CD').stat().st_size)
        rows = max((old / 'applied-rows.json').stat().st_size, (new / 'applied-rows.json').stat().st_size)
        source = max(tree_bytes(old / 'source'), tree_bytes(new / 'source'))
        # This runner keeps one working 1CD and its replaced-in-place backup;
        # the completed 27 control actually retained two database images.
        # Reserve a third complete image for retained growth. The before,
        # staged and applied readbacks are JSON, not extra 1CD copies; allow
        # twice their control sizes and twice the three source trees, plus
        # 8 MiB logs/manifest. Four simultaneous temporary database images
        # and 16 MiB scratch remain separately budgeted before every command.
        # This is a conservative plan, not a product bound or measured peak.
        case_retained = 3 * db + 6 * rows + 6 * source + 8 * MIB
        case_transient = 4 * db + 16 * MIB
        retained += case_retained
        transient = max(transient, case_transient)
        plans.append({'profile': profile, 'old': old, 'new': new, 'before': before, 'after': after, 'key': role_key,
                      'native_before': native_before, 'native_after': native_after, 'canonical': canonical[profile],
                      'db_bytes': db, 'snapshot_bytes': rows, 'source_bytes': source,
                      'retained_budget': case_retained, 'transient_budget': case_transient})
    free = shutil.disk_usage(lab).free
    estimate = retained + transient
    disk = {'free_bytes': free, 'required_reserve_bytes': RESERVE, 'selected_profiles': list(requested),
            'all_required_profiles': set(requested) == set(PROFILES), 'estimated_retained_selected_bytes': retained,
            'estimated_peak_temporary_bytes': transient, 'estimated_total_peak_bytes': estimate,
            'margin_after_estimate_bytes': free - RESERVE - estimate, 'eligible': free >= RESERVE + estimate,
            'profiles': [{k: p[k] for k in ('profile', 'db_bytes', 'snapshot_bytes', 'source_bytes', 'retained_budget', 'transient_budget')} for p in plans]}
    print(json.dumps(disk, indent=2))
    return lab, reader, helper, plans, disk


def guard_space(lab, temporary=0):
    require(shutil.disk_usage(lab).free >= RESERVE + temporary, 'F: compact File reserve insufficient for the next operation')


def unaffected_service_rows(before, after):
    for table, mutable in (('PARAMS', {'siversions'}), ('FILES', {'mobileversions.dat'})):
        old, new = keyed(before, table), keyed(after, table)
        require(old.keys() == new.keys(), f'{table} inventory changed during Role apply')
        for key, value in old.items():
            if key[0] in mutable:
                continue
            actual = new[key]
            if table == 'PARAMS' and key[0].endswith('.si'):
                # The previously measured ordinary epoch renews only timestamps.
                require(all(value.get(field) == actual.get(field) for field in ('name', 'part', 'hex', 'size', 'attributes')), f'changed SI payload/header {key[0]}')
            else:
                require(value == actual, f'unrelated {table} row changed: {key[0]}')
    return True


def epoch_vectors(before, after):
    def fields(snapshot, table, name):
        text = stored(snapshot, table, name).decode('utf-8-sig').strip()
        require(text.startswith('{') and text.endswith('}'), f'invalid {name} envelope')
        return text[1:-1].split(',')

    old, new = (fields(state, 'PARAMS', 'siVersions') for state in (before, after))
    require(old[:2] == new[:2] == ['0', '16'] and len(old) == len(new) == 34 and old[2::2] == new[2::2], 'SI version inventory changed')
    prior = {uuid.UUID(value) for value in old[3::2]}
    renewed = [uuid.UUID(value) for value in new[3::2]]
    require(len(prior) == len(set(renewed)) == 16 and not prior.intersection(renewed) and all(value.version == 4 for value in renewed), 'SI epoch was not renewed exactly once')
    old, new = (fields(state, 'FILES', 'MobileVersions.dat') for state in (before, after))
    capacity = min(max(int(old[0]), len(old)), 1000)
    require(int(new[0]) == capacity and new[2:] == old[1:capacity], 'mobile version history changed beyond its new head')
    fresh = uuid.UUID(new[1])
    require(fresh.version == 4 and fresh not in {uuid.UUID(value) for value in old[1:]}, 'mobile version head not fresh')
    return {'si_renewed': 16, 'mobile_new_head': True, 'mobile_prior_entries_preserved': len(new) - 2}


def run_case(lab, root, plan, binary, reader, helper, row, save):
    profile = plan['profile']
    old, new, expected = plan['old'], plan['new'], EXPECTED[profile]
    native_before, native_after = plan['native_before'], plan['native_after']
    guard_space(lab, plan['retained_budget'] + plan['transient_budget'])
    work = root / profile
    work.mkdir()
    base = work / 'base'
    base.mkdir()
    db = base / '1Cv8.1CD'
    shutil.copyfile(old / 'applied.1CD', db)
    require(sha(db) == plan['before']['applied_sha256'], 'candidate donor copy mismatch')
    src = work / 'source'
    env = own_env(dict(os.environ, LANG='en_US.UTF-8', TEMP=str(work), TMP=str(work)))
    row.update({'profile': profile, 'role_body_key': plan['key'], 'old_manifest_sha256': OLD_MANIFEST,
                'new_manifest_sha256': NEW_MANIFEST, 'native_new_source_hashes': plan['after']['source'], 'steps': {}})
    save()

    def run(label, argv):
        guard_space(lab, plan['transient_budget'])
        try:
            result = subprocess.run([str(arg) for arg in argv], cwd=work, env=env, capture_output=True, timeout=240, creationflags=subprocess.CREATE_NO_WINDOW)
        except subprocess.TimeoutExpired as error:
            for stream in ('stdout', 'stderr'):
                (work / f'{label}.{stream}').write_bytes(getattr(error, stream) or b'')
            row['steps'][label] = {'exit': 'timeout', 'stdout_sha256': sha(work / f'{label}.stdout'), 'stderr_sha256': sha(work / f'{label}.stderr')}
            save()
            raise
        for stream in ('stdout', 'stderr'):
            (work / f'{label}.{stream}').write_bytes(getattr(result, stream))
        row['steps'][label] = {'exit': result.returncode, 'stdout_sha256': sha(work / f'{label}.stdout'), 'stderr_sha256': sha(work / f'{label}.stderr')}
        save()
        print(profile, label, result.returncode, flush=True)
        require(result.returncode == 0, f'{profile} {label} refused; preserved logs')
        guard_space(lab)
        return result.stdout

    def snapshot(label):
        dest = work / f'{label}.json'
        run('snapshot-' + label, [reader, db, dest])
        row[label + '_sha256'] = sha(dest)
        return read_json(dest)

    before = snapshot('before')
    require(before['services'] == native_before['services'] and physical_other(before) == physical_other(native_before), 'native donor copy physical snapshot drift')
    conn = ['--db-path=' + str(base), '--platform=' + profile, '--data=' + str(work / 'data')]
    original = work / 'old-exported'
    run('export-before', [binary, 'infobase', 'config', 'export', *conn, original])
    require(sha(db) == plan['before']['applied_sha256'], 'read-only donor export changed database')
    shutil.copytree(original, src, ignore=shutil.ignore_patterns('ConfigDumpInfo.xml'))
    baseline = tree(src)
    shutil.copyfile(new / 'source' / ROLE_PATH, src / ROLE_PATH)
    edited = tree(src)
    row['source_hashes'] = edited
    require(baseline.keys() == edited.keys() and [k for k in baseline if baseline[k] != edited[k]] == [ROLE_PATH], 'candidate edit is not Rights-only')
    require(edited[ROLE_PATH] == plan['after']['source'][ROLE_PATH], 'edited Rights source differs from the frozen native input')
    try:
        run('import', [binary, 'infobase', 'config', 'import', *conn, src])
    except RuntimeError:
        row['refusal_preserved'] = sha(db) == plan['before']['applied_sha256']
        raise
    staged = snapshot('staged')
    require(all(keyed(staged, table) == keyed(before, table) for table in ('CONFIG', 'PARAMS', 'FILES')) and physical_unrelated_stage(staged) == physical_unrelated_stage(before), 'import changed active or unrelated physical state')
    pending = keyed(staged, 'CONFIGSAVE')
    require(pending and inflate_complete(stored(staged, 'CONFIGSAVE', 'deleted')).decode('utf-8-sig').strip() == '0', 'nonempty deletion during Rights edit')
    staged_names = {key[0] for key in pending if key[0] != 'deleted'}
    promoted = {**{k: v for k, v in keyed(before, 'CONFIG').items() if k[0] not in staged_names}, **{k: v for k, v in pending.items() if k[0] != 'deleted'}}
    row['staged_rights_sha256'] = digest(inflate_complete(stored(staged, 'CONFIGSAVE', plan['key'])))
    require(row['staged_rights_sha256'] == expected['new_rights'], 'candidate staging differs from frozen native Rights plaintext')
    run('apply', [binary, 'infobase', 'config', 'apply', *conn, '--force', '--dynamic=disable'])
    post = snapshot('applied')
    row['exact_stage_promotion'] = keyed(post, 'CONFIG') == promoted and not keyed(post, 'CONFIGSAVE')
    row['old_rights_sha256'] = digest(inflate_complete(stored(before, 'CONFIG', plan['key'])))
    row['candidate_rights_sha256'] = digest(inflate_complete(stored(post, 'CONFIG', plan['key'])))
    row['native_expected_rights_sha256'] = digest(inflate_complete(stored(native_after, 'CONFIG', plan['key'])))
    row['native_rights_equal'] = row['old_rights_sha256'] == expected['old_rights'] and row['candidate_rights_sha256'] == row['native_expected_rights_sha256'] == expected['new_rights'] != row['old_rights_sha256']
    row['stored_rights_sha256'] = {'old': digest(stored(before, 'CONFIG', plan['key'])), 'candidate': digest(stored(post, 'CONFIG', plan['key'])), 'native_new': digest(stored(native_after, 'CONFIG', plan['key']))}
    row['service_comparison'] = compare_services(native_after, post)
    row['all_nonservice_data_equal'] = physical_other(before) == physical_other(post)
    old_config, new_config = keyed(before, 'CONFIG'), keyed(post, 'CONFIG')
    row['old_config_unrelated_payloads_equal'] = old_config.keys() == new_config.keys() and all(v['hex'] == new_config[k]['hex'] for k, v in old_config.items() if k[0] not in (plan['key'].lower(), 'versions'))
    row['license_preserved'] = {k: v for k, v in keyed(before, 'PARAMS').items() if k[0].endswith('.ui')} == {k: v for k, v in keyed(post, 'PARAMS').items() if k[0].endswith('.ui')}
    row['unrelated_service_rows_unchanged'] = unaffected_service_rows(before, post)
    row['ordinary_epoch'] = epoch_vectors(before, post)
    exported = work / 'exported'
    settled = sha(db)
    run('export', [binary, 'infobase', 'config', 'export', *conn, exported])
    require(sha(db) == settled, 'read-only post-apply export changed database')
    actual = tree(exported)
    # The generated original Rights source is not the expected XML bytes.
    # All other files must stay exactly as the initial own export. Its
    # ConfigDumpInfo generation ID bytes alone are deliberately not an oracle.
    actual_without_generation = {k: v for k, v in actual.items() if k != 'ConfigDumpInfo.xml'}
    row['output_comparison'] = {'missing': sorted(edited.keys() - actual_without_generation.keys()),
                                'extra': sorted(actual_without_generation.keys() - edited.keys()),
                                'byte_different': sorted(k for k in edited.keys() & actual_without_generation.keys() if edited[k] != actual_without_generation[k]),
                                'actual_tree': actual}
    row['rights_xml_oracle_scope'] = 'canonical own export of exact independent native NEW donor; not independent native XML export'
    row['rights_xml_expected_sha256'] = expected['canonical_xml']
    row['rights_xml_actual_sha256'] = sha(exported / ROLE_PATH)
    row['rights_xml_equal'] = row['rights_xml_actual_sha256'] == expected['canonical_xml'] == sha(plan['canonical'])
    row['typed_source_receipt'] = semantic_receipt(run('rights-semantic-receipt', [helper, src, ROLE_PATH, exported / ROLE_PATH]), expected, edited[ROLE_PATH])
    run('repeat', [binary, 'infobase', 'config', 'apply', *conn, '--force', '--dynamic=disable'])
    row['repeat_exact'] = settled == sha(db)
    cmp = row['service_comparison']
    row['strict_pass'] = all((row['exact_stage_promotion'], row['native_rights_equal'], row['all_nonservice_data_equal'], cmp['dbschema_equal'],
        cmp['service_equal'] == cmp['service_expected'] == 17, not cmp['service_missing'], not cmp['service_extra'], row['old_config_unrelated_payloads_equal'],
        row['license_preserved'], row['unrelated_service_rows_unchanged'], row['rights_xml_equal'], row['repeat_exact'],
        not row['output_comparison']['missing'], not row['output_comparison']['extra'], row['output_comparison']['byte_different'] == [ROLE_PATH]))
    require(tree(src) == edited, 'candidate edited source mutated')
    save()
    print(profile, 'PASS', row['strict_pass'], flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--lab-root', type=Path, required=True)
    parser.add_argument('--role-receipt', type=Path, required=True)
    parser.add_argument('--role-receipt-sha256', required=True)
    parser.add_argument('--canonical27', type=Path, required=True)
    parser.add_argument('--canonical85', type=Path, required=True)
    parser.add_argument('--profile', choices=PROFILES, action='append', help='select one or both exact profiles; default both, each selected profile retains the same reserve')
    parser.add_argument('--binary', type=Path)
    parser.add_argument('--commit')
    parser.add_argument('--binary-sha256')
    parser.add_argument('--execute', action='store_true', help='native-free File replay; default is read-only preflight')
    args = parser.parse_args()
    lab, reader, helper, plans, disk = preflight(args)
    if not args.execute:
        return 0
    require(disk['eligible'], 'F: reserve plus estimated selected-profile peak is insufficient')
    require(args.binary and args.commit and args.binary_sha256, '--execute requires sealed binary, full commit and SHA-256')
    binary = args.binary.resolve(strict=True)
    require(sha(binary) == args.binary_sha256.lower(), 'sealed candidate SHA mismatch')
    info = json.loads(subprocess.run([str(binary), 'build-info'], env=own_env(os.environ), capture_output=True, timeout=60, check=True).stdout)
    require(info['commit'] == args.commit and not info['dirty'] and len(args.commit) == 40, 'candidate is not the requested clean complete commit')
    guard_space(lab, disk['estimated_total_peak_bytes'])
    root = lab / ('existing-role-rights-file-v2-' + args.commit[:9] + '-' + uuid.uuid4().hex[:8])
    root.mkdir()
    receipt = {'build_info': info, 'binary_sha256': sha(binary), 'script_sha256': sha(Path(__file__)), 'reader_sha256': sha(reader),
               'role_receipt_sha256': sha(helper), 'prior_script_sha256': PRIOR_SCRIPT, 'prior_red_manifest_sha256': PRIOR_RED_MANIFEST,
               'native_raw_scope': 'independent native first applies; actual existing-state execution candidate-only',
               'canonical_xml_scope': {'own_exporter_commit': CANONICAL_EXPORTER, 'own_exporter_sha256': CANONICAL_EXPORTER_SHA,
                                       'source': 'own read-only export of exact native NEW donor, not native XML oracle'},
               'preflight': disk, 'cases': []}

    def save():
        (root / 'manifest.json').write_text(json.dumps(receipt, indent=2, ensure_ascii=False), encoding='utf8')

    for plan in plans:
        row = {'profile': plan['profile'], 'strict_pass': False}
        receipt['cases'].append(row)
        save()
        try:
            run_case(lab, root, plan, binary, reader, helper, row, save)
        except Exception as error:
            row['failure'] = f'{type(error).__name__}: {error}'
            row['strict_pass'] = False
            save()
            print(plan['profile'], 'FAIL', str(error), flush=True)
        finally:
            for folder, entry in ((plan['old'], plan['before']), (plan['new'], plan['after'])):
                require(sha(folder / 'applied.1CD') == entry['applied_sha256'] and sha(folder / 'applied-rows.json') == entry['readback_sha256'] and tree(folder / 'source') == entry['source'], 'immutable donor drift after case')
            require(sha(plan['canonical']) == EXPECTED[plan['profile']]['canonical_xml'], 'canonical XML witness changed')
            save()
    receipt['status'] = 'complete'
    save()
    print('MANIFEST', root / 'manifest.json', sha(root / 'manifest.json'), flush=True)
    return 0 if all(row['strict_pass'] for row in receipt['cases']) else 1


if __name__ == '__main__':
    raise SystemExit(main())
