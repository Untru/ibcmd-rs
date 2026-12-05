"""Read-only re-score of a sealed own Role rights-edit receipt.

The original run and its strict authored XML diff remain immutable. A new
positive verdict is possible only when every original lifecycle check and an
independent exact measured native stored Rights/canonical-export witness hold.
No SQL connection or executable invocation is made here.
"""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path

SPEC = importlib.util.spec_from_file_location('own_registry_runner', Path(__file__).with_name('own-retained-registry-sql.py'))
OWN = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(OWN)
SQL = OWN.SQL


def reverify(index_path, expected_sha):
    SQL.require(__debug__, 'fixture assertions must remain enabled')
    index_path = index_path.resolve(strict=True)
    SQL.require(index_path.name == 'manifest.json' and index_path.parent.name.startswith('own-retained-registry-sql-')
                and index_path.parent.parent == OWN.LAB.resolve(strict=True), 'outside own sealed receipt root')
    SQL.require(SQL.fixture.sha(index_path) == expected_sha, 'run manifest SHA differs')
    index = json.loads(index_path.read_bytes())
    build = index['build_info']
    SQL.require(index['complete'] and index['native_invocations'] == 0 and index['matrix'] == 'roles'
                and build['package'] == 'ibcmd-rs' and build['dirty'] is False and len(index['cases']) == 1, 'not an exact own-only completed Roles run')
    entry = index['cases'][0]
    SQL.require(entry['case'] == 'rights-edit' and entry['profile'] in OWN.RIGHTS_CANONICAL_SHA
                and entry['backend'] in ('mssql', 'postgres'), 'unexpected fixture')
    folder = index_path.parent / f"{entry['backend']}-{entry['profile']}-rights-edit"
    case_path = folder / 'manifest.json'
    SQL.require(SQL.fixture.sha(case_path) == entry['receipt_sha256'], 'case receipt SHA differs')
    case = json.loads(case_path.read_bytes())
    SQL.require(case['native_invocations'] == 0 and case['cleanup'] == entry['cleanup'] and case['cleanup'].get('candidate') == 'dropped; verified absence'
                and case['profile'] == entry['profile'] and case['backend'] == entry['backend'] and case['case'] == 'rights-edit', 'own case or cleanup differs')
    steps = {step['label']: step for step in case['steps']}
    SQL.require(len(steps) == len(case['steps']) and all(step['exit'] == 0 for step in case['steps']), 'own command failed or duplicated')
    required = {'own-create', 'own-import-baseline', 'own-apply-baseline', 'own-export-baseline', 'own-import-edit', 'own-apply-edit', 'own-export-edit', 'own-repeat', 'own-reverse-import', 'own-reverse-apply', 'own-export-reverse', 'candidate-drop', 'post-drop-absence'}
    SQL.require(required <= steps.keys(), 'missing lifecycle command')
    for label in required:
        for stream in ('stdout', 'stderr'):
            log = folder / f'{label}.{stream}'
            SQL.require(SQL.fixture.sha(log) == steps[label][f'{stream}_sha256'], 'command log changed: ' + label)

    labels = ('baseline-staged', 'before', 'staged', 'applied', 'repeated', 'reverse-stage', 'reversed')
    SQL.require(set(case['snapshots']) == set(labels), 'incomplete snapshot census')
    states = {}
    for label in labels:
        path = folder / f'{label}.snapshot.json'
        SQL.require(SQL.fixture.sha(path) == case['snapshots'][label], 'snapshot hash differs: ' + label)
        state = states[label] = json.loads(path.read_bytes())
        SQL.require(SQL.no_assigned_users(state) == case[label + '_security'] and all(value == 0 for value in case[label + '_security'].values()), 'nonempty security state')
        for name in ('_extensionsinfo', '_extensionsinfongs', '_extensionsrestruct', '_extensionsrestructngs'):
            rows = [rows for relation, rows in state['tables'].items() if relation.lower() == name]
            SQL.require(len(rows) == 1 and rows[0] == [] and case[label + '_extensions'][name] == 0, 'nonempty extension state')
    before, staged, applied, repeated, reverse_stage, reverse = [states[label] for label in labels[1:]]
    for key, left, right in [('stage_delta', before, staged), ('applied_delta', before, applied), ('repeat_delta', applied, repeated), ('reverse_stage_delta', repeated, reverse_stage), ('reverse_delta', before, reverse)]:
        delta = SQL.differences(left, right)
        SQL.require(delta == case[key] and delta['catalog_equal'] and not delta['nonservice_tables_changed'], 'invalid physical transition: ' + key)
    SQL.require(not case['repeat_delta']['tables_changed'] and SQL.stage_empty(applied) and SQL.stage_empty(reverse)
                and case['stage_empty'] and case['reverse_stage_empty'], 'bad repeat or undrained stage')
    SQL.require(all(OWN.dbnames(state) == OWN.dbnames(before) for state in (staged, applied, repeated, reverse_stage, reverse)) and case['dbnames_exact'], 'DBNames changed')
    registry = hashlib.sha256(SQL.registry_plain(before)).hexdigest()
    SQL.require(all(hashlib.sha256(SQL.registry_plain(state)).hexdigest() == registry for state in (applied, reverse))
                and case['registry_before_sha256'] == case['registry_applied_sha256'] == case['registry_reversed_sha256'] == registry
                and case['reverse_registry_plain_exact'], 'Role Rights-only stage changed registry')

    controls_path = OWN.ROLE_CONTROLS / 'manifest.json'
    SQL.require(SQL.fixture.sha(controls_path) == SQL.fixture.CONTROL_MANIFEST, 'baseline fixture manifest changed')
    SQL.fixture.control(OWN.ROLE_CONTROLS, json.loads(controls_path.read_bytes()), entry['profile'], 'rights-role')
    SQL.require(case['frozen_sources_unchanged'], 'source custody failed')
    scratch = case['cleanup'].get('scratch')
    if scratch is None:
        SQL.require(case['cleanup'] == {'candidate': 'dropped; verified absence'}, 'unexpected legacy cleanup record')
        edited, exported, baseline, restored = [folder / name for name in ('edited', 'applied-export', 'baseline-export', 'reversed-export')]
        expected, actual, original, inverse = [SQL.fixture.canonical_role_tree(path) for path in (edited, exported, baseline, restored)]
    else:
        SQL.require(scratch['complete'] and set(scratch['planned']) == set(scratch['removed']), 'incomplete owned scratch cleanup')
        def hashes(name):
            return {path: digest for path, digest in scratch['planned']['case/' + name]['evidence_hashes'].items() if path != 'ConfigDumpInfo.xml'}
        expected, actual, original, inverse = [hashes(name) for name in ('edited', 'applied-export', 'baseline-export', 'reversed-export')]
        edited, exported = [folder / 'rights-evidence' / name for name in ('edited', 'applied-export')]
        for name, tree, expected_hashes in (('edited', edited, expected), ('applied-export', exported, actual)):
            for relative in ('Roles/CovObjectRights.xml', OWN.RIGHTS_RELATIVE):
                evidence = scratch['retained']['case/rights-evidence']['files']['rights-evidence/' + name + '/' + relative]
                SQL.require(SQL.fixture.sha(tree / relative) == evidence['sha256'] == expected_hashes[relative], 'compact Rights evidence changed')
    SQL.require(expected == case['expected_source_hashes'] and case['changed_source_paths'] == [OWN.RIGHTS_RELATIVE], 'authored source changed')
    SQL.require(inverse == original and case['reverse_xml_exact'], 'inverse XML changed')
    diff = sorted(key for key in expected.keys() | actual.keys() if expected.get(key) != actual.get(key))
    if scratch is not None:
        SQL.require(diff == [OWN.RIGHTS_RELATIVE], 'compact evidence cannot prove additional source differences')
    strict = SQL.fixture.role_export_differences(edited, exported, expected, actual, case['changed_source_paths'])
    recorded_strict = case.get('strict_authored_differences', case['semantic_differences'])
    SQL.require(diff == case['export_diff_paths'] and strict == recorded_strict, 'forward difference receipt changed')
    witness = OWN.measured_rights_edit(entry['profile'], edited, exported, before, staged, applied, reverse)
    verification = {'export_diff_paths': diff, 'semantic_differences': strict}
    success = OWN.accept_measured_rights_difference(verification, witness)
    SQL.require(success, 'measured Rights difference not proved')
    SQL.require(SQL.fixture.sha(index_path) == expected_sha and SQL.fixture.sha(case_path) == entry['receipt_sha256'], 'immutable manifest changed during verification')
    return {'success': True, 'original_success': entry['success'], 'run_manifest_sha256': expected_sha,
            'case_manifest_sha256': entry['receipt_sha256'], 'candidate_commit': build['commit'],
            'candidate_sha256': index['binary_sha256'], 'original_strict_authored_differences': strict,
            'measured_rights_witness': witness, 'physical_lifecycle_exact': True,
            'immutable_receipts_unchanged': True, 'native_invocations': 0, 'sql_invocations': 0}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('manifest', type=Path)
    parser.add_argument('--sha256', required=True)
    parser.add_argument('--output', type=Path, help='optional new attestation file; never overwrite')
    args = parser.parse_args()
    result = reverify(args.manifest, args.sha256.lower())
    rendered = (json.dumps(result, indent=2, sort_keys=True) + '\n').encode('utf-8')
    if args.output is not None:
        output = args.output.resolve()
        SQL.require(output.is_relative_to(OWN.LAB.resolve(strict=True)) and not output.is_relative_to(args.manifest.resolve(strict=True).parent), 'attestation must be a new lab artifact outside the original receipt')
        with output.open('xb') as handle:
            handle.write(rendered)
    print(rendered.decode('utf-8'), end='')


if __name__ == '__main__':
    main()
