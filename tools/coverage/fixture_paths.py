"""Validate the pinned public corpus and converter-owned expectations."""
from collections import Counter
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
SUBMODULE = 'tests/fixtures/1c-fixtures'
URL = 'https://github.com/Untru/1c-fixtures.git'


def fixture_root(root=ROOT):
    return root / SUBMODULE


def git(root, *args):
    return subprocess.check_output(['git', '-C', str(root), *args], stderr=subprocess.PIPE).decode('utf-8').strip()


def check_identity(root):
    module = fixture_root(root)
    if not (module / '.git').exists():
        raise ValueError('1c-fixtures is missing: run git submodule update --init --recursive')
    entries = git(root, 'ls-files', '--stage', '--', SUBMODULE).splitlines()
    if len(entries) != 1:
        raise ValueError('1c-fixtures must have exactly one indexed gitlink')
    metadata, path = entries[0].split('\t', 1)
    mode, revision, stage = metadata.split()
    if mode != '160000' or stage != '0' or path != SUBMODULE:
        raise ValueError('1c-fixtures must be a pinned, resolved gitlink')
    if git(module, 'rev-parse', 'HEAD') != revision:
        raise ValueError('1c-fixtures HEAD differs from the pinned gitlink; run git submodule update --init --recursive')
    if git(root, 'config', '-f', '.gitmodules', '--get', 'submodule.1c-fixtures.url') != URL:
        raise ValueError('1c-fixtures must use the public HTTPS repository URL')
    if git(module, 'status', '--porcelain', '--untracked-files=all'):
        raise ValueError('1c-fixtures has modified or untracked files')
    return module


def load(path):
    return json.loads(path.read_text(encoding='utf-8'))


def check_baselines(root, module):
    corpus = module / 'coverage'
    expectations = root / 'tests/fixtures/coverage'
    baselines = sorted(expectations.rglob('*baseline.json'))
    if not baselines:
        raise ValueError('converter coverage baselines are missing')
    variants_checked = 0
    for path in baselines:
        relative = path.parent.relative_to(expectations)
        source = corpus / relative
        manifest_path = source / 'manifest.json'
        if not manifest_path.is_file():
            raise ValueError(f'orphaned baseline set: {relative.as_posix()}')
        manifest = load(manifest_path)
        equal = load(path)['equal']
        if not isinstance(equal, list) or any(not isinstance(v, str) for v in equal) or len(set(equal)) != len(equal):
            raise ValueError(f'invalid equality list: {path}')
        if path.name == 'baseline.json':
            names = {v['name'] for v in manifest['variants'] if v['status'] == 'platform_proven'}
        elif path.name == 'storage-baseline.json':
            names = {p.relative_to(source / 'native').as_posix() for p in (source / 'native').rglob('*') if p.is_file()}
        else:
            raise ValueError(f'unknown baseline kind: {path.name}')
        missing = set(equal) - names
        if missing:
            raise ValueError(f'orphaned baseline entries in {relative.as_posix()}/{path.name}: {sorted(missing)}')
        variants_checked += len(equal)
    probes = load(module / 'coverage-records/source-probes.json')['cases']
    expected = load(root / 'tests/fixtures/coverage-records/source-probe-expectations.json')['cases']
    ids = [p['id'] for p in probes]
    if not ids or len(set(ids)) != len(ids) or set(ids) != set(expected):
        raise ValueError('source probe IDs and converter refusal expectations differ')
    for probe in probes:
        if 'expected_failure' in probe or 'reader_platform' in probe:
            raise ValueError('converter-specific refusal/profile leaked into the corpus')
        contract = expected[probe['id']]
        failure = contract.get('expected_failure')
        parity = contract.get('expected_parity')
        if bool(failure) == bool(parity):
            raise ValueError(f'exactly one refusal or parity expectation is required: {probe["id"]}')
        if failure and not isinstance(failure, str):
            raise ValueError(f'invalid refusal expectation: {probe["id"]}')
        if parity and not (
            parity == 'native_interface_descriptor'
            and probe.get('native_behavior') == 'native_cf'
            and probe.get('operation', {}).get('kind') == 'identity'
            and probe.get('target', '').startswith('Interfaces/')
        ):
            raise ValueError(f'unsupported parity contract: {probe["id"]}')
    return len(baselines), variants_checked, len(ids)


def check_reproductions(classes, matches):
    """A path in a proven set must still witness the same measured diagnostic."""
    measured = {item['class']: item for item in matches}
    if len(measured) != len(matches) or measured.keys() != {case['id'] for case in classes}:
        raise ValueError('coverage matrix and measured diagnostic IDs differ')
    for case in classes:
        match = measured[case['id']]
        witnesses = []
        for link in case['coverage']:
            if link['scope'] == 'native_cf':
                item = {'set': link['set'], 'source': link['source']}
                if 'probe' in link:
                    item['route'] = 'unchanged_native_cf_xml'
            else:
                item = {'probe': link['probe'], 'native_behavior': link['scope']}
            witnesses.append(item)
        scope = 'native_cf' if case['coverage'][0]['scope'] == 'native_cf' else 'xml_probe'
        if (match['diagnostic'] != case['signature'] or match['scope'] != scope
                or Counter(frozenset(w.items()) for w in witnesses)
                != Counter(frozenset(w.items()) for w in match['reproductions'])):
            raise ValueError(f'measured reproduction differs for {case["id"]}')


def check_matrix(root, module, matrix):
    """Resolve historical XML import failures against the current pinned witnesses."""
    cases = matrix['classes']
    if not cases or len({case['id'] for case in cases}) != len(cases):
        raise ValueError('missing or duplicate coverage matrix classes')
    if (any(type(case['occurrences']) is not int or case['occurrences'] <= 0 for case in cases)
            or sum(case['occurrences'] for case in cases) != matrix['failed_xml_rows']
            or dict(Counter(case['coverage_status'] for case in cases)) != matrix['class_counts']):
        raise ValueError('coverage matrix totals differ from its classes')

    scope_by_status = {
        'same_failure_cf': 'native_cf',
        'same_failure_xml_normalized': 'accepted_then_normalized_away',
        'same_failure_legacy_xml': 'refused_by_current_native',
    }
    probes = {p['id']: p for p in load(module / 'coverage-records/source-probes.json')['cases']}
    expected = load(root / 'tests/fixtures/coverage-records/source-probe-expectations.json')['cases']
    native, probe_ids = set(), set()
    for case in cases:
        scope = scope_by_status.get(case['coverage_status'])
        if not scope or not case['coverage']:
            raise ValueError(f'no supported witness for {case["id"]}')
        for link in case['coverage']:
            source = (link['set'], link['source'])
            if link['scope'] != scope:
                raise ValueError(f'wrong witness scope for {case["id"]}: {source}')
            if scope == 'native_cf':
                native.add(source)
                if 'probe' not in link:
                    continue
            probe_id = link.get('probe')
            probe = probes.get(probe_id)
            contract = expected.get(probe_id, {})
            if (not probe or (probe['set'], probe['failure_source']) != source
                    or probe['native_behavior'] != scope):
                raise ValueError(f'unmatched XML probe for {case["id"]}: {probe_id}')
            if scope == 'native_cf':
                if (probe['target'] != link['source']
                        or contract.get('expected_parity') != 'native_interface_descriptor'):
                    raise ValueError(f'unmatched identity probe: {probe_id}')
            elif not contract.get('expected_failure'):
                raise ValueError(f'missing probe refusal: {probe_id}')
            probe_ids.add(probe_id)

    # The snapshot contains older manifest digests. Resolve paths in the pinned
    # corpus without treating those historical hashes as current baselines.
    corpus = module / 'coverage'
    sets = {name for name, _ in native}
    missing = native.copy()
    for path in corpus.glob('*/*/manifest.json'):
        name = path.parent.relative_to(corpus).as_posix()
        if name in sets:
            for variant in load(path)['variants']:
                if variant['status'] == 'platform_proven':
                    missing.difference_update((name, f['path']) for f in variant['files'])
    if missing:
        raise ValueError(f'orphaned native CF witnesses: {sorted(missing)}')
    return len(cases), len(native), len(probe_ids)


def validate(root=ROOT):
    module = check_identity(root)
    subprocess.run([sys.executable, str(module / 'tools/verify_corpus.py')], check=True)
    counts = check_baselines(root, module)
    matrix = load(root / 'docs/evidence/coverage-corpus-matrix.json')
    classes, native, probes = check_matrix(root, module, matrix)
    matches = load(root / 'docs/evidence/coverage-current.json')['class_matches']
    check_reproductions(matrix['classes'], matches)
    print(f'XML import matrix: {classes} classes, {native} native CF paths, {probes} XML probes')
    print(f'1c-fixtures pinned checkout: PASS; {counts[0]} baseline files, {counts[1]} equal entries, {counts[2]} source probes')


if __name__ == '__main__':
    try:
        validate()
    except (ValueError, KeyError, OSError, subprocess.SubprocessError) as error:
        raise SystemExit(f'Coverage corpus validation failed: {error}') from error
