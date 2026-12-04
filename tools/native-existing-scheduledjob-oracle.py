"""Measure native existing ScheduledJob changes on frozen synthetic File donors.

Read-only preflight by default. A live run creates only a new owned lab on F,
retains all raw evidence locally, and invokes native ibcmd only as an oracle.
It does not write to the donor, a shared cache, or a production database.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import time
import uuid


PROFILES = ('8.3.27.2214', '8.5.1.1529')
CONTROL = (
    ('initial-scheduledjob-standalone-42a1a72c23', '2915eda5dc741ed99f8e7aecfa6c481b5c6cd6fa8450166008d43642c0692cdb'),
    ('initial-scheduledjob-standalone-multiline-497b28e463', '314c061fd642efffd98e7a3020a7526a610d9a4cb47a7d3f222ab211bc5659d0'),
    ('initial-scheduledjob-standalone-textshape-5c2a6bdb52', '81457c4afe5a2000a91bdb417e72acd9f8748c1a2a6cbe056e8fb07cccf692e6'),
)
READER = 'bootstrap/common-resources-4297a47a81/service-reader.exe'
READER_SHA = 'f4379ece166d8247d779a96483122c6a7b37252c259c444cf2c55e350ce30df9'
NATIVE_SHA = {
    PROFILES[0]: '11c77778927faef858fa4ab544ed627b9b6824a623ee7e5d6e6d5a0cf732d02b',
    PROFILES[1]: '4dde71c1d061cc14c619255ec524b4ca8aca1f9bc38a92d1d766eb7d57721d20',
}
RESERVE = 15 * 1024**3
# Previous actual isolated native runtime caches were about 805.7 MB
# per profile. Allocate 1.5 GiB per NEW serial profile cache and retain it;
# compact snapshots/exports/temp allowance is additional per selected case.
CACHE_ALLOWANCE = 1536 * 1024**2
CASE_ALLOWANCE = 64 * 1024**2
CASES = ('description-key-multiline', 'description-textshape', 'retry-defaults',
         'predefined-off', 'ordinary-to-disabled-predefined')


def require(condition, reason):
    if not condition:
        raise RuntimeError(reason)


def sha(path):
    with path.open('rb') as handle:
        return hashlib.file_digest(handle, 'sha256').hexdigest()


def digest(data):
    return hashlib.sha256(data).hexdigest()


def json_hash(value):
    return digest(json.dumps(value, sort_keys=True, ensure_ascii=False, separators=(',', ':')).encode())


def tree(path):
    return {p.relative_to(path).as_posix(): sha(p) for p in sorted(path.rglob('*')) if p.is_file()}


def read_json(path):
    return json.loads(path.read_bytes())


def reserve(lab):
    require(shutil.disk_usage(lab).free >= RESERVE, 'F reserve below 15 GiB')


def donor(lab, profile, cohort, mode):
    name, expected = CONTROL[cohort]
    root = (lab / name).resolve(strict=True)
    require(root.parent == lab, 'donor escaped laboratory')
    manifest = root / 'manifest.json'
    require(sha(manifest) == expected, 'frozen donor manifest drift')
    entries = [e for e in read_json(manifest)['cases'] if (e['profile'], e['mode']) == (profile, mode)]
    require(len(entries) == 1 and entries[0]['success'], 'missing unique successful control')
    entry = entries[0]
    folder = root / profile / mode
    require(sha(folder / 'applied.1CD') == entry['applied_sha256'], 'frozen donor database drift')
    require(sha(folder / 'applied-rows.json') == entry['readback_sha256'], 'frozen donor snapshot drift')
    require(tree(folder / 'source') == entry['source'], 'frozen donor source drift')
    require(entry['native_sha256'] == NATIVE_SHA[profile], 'frozen native binary identity drift')
    return folder, entry


def edit_once(data, old, new):
    require(data.count(old) == 1, f'expected one exact synthetic source token: {old!r}')
    return data.replace(old, new, 1)


def case_plan(lab, profile, case):
    mode = 'ordinary' if case == 'ordinary-to-disabled-predefined' else 'predefined'
    old, entry = donor(lab, profile, 0, mode)
    rel = 'ScheduledJobs/CovTemplate.xml' if mode == 'ordinary' else 'ScheduledJobs/CovPredefined_true.xml'
    raw = (old / 'source' / rel).read_bytes()
    witness = None
    if case.startswith('description-'):
        cohort = 1 if case == CASES[0] else 2
        new, new_entry = donor(lab, profile, cohort, 'predefined')
        wanted = (new / 'source' / rel).read_bytes()
        changed = {k for k in entry['source'].keys() | new_entry['source'].keys()
                   if entry['source'].get(k) != new_entry['source'].get(k)}
        require(changed == {rel}, 'first-apply donors differ outside single job descriptor')
        witness = (cohort, new, new_entry)
    elif case == 'retry-defaults':
        wanted = edit_once(raw, b'<RestartCountOnFailure>7</RestartCountOnFailure>',
                           b'<RestartCountOnFailure>8</RestartCountOnFailure>')
        wanted = edit_once(wanted, b'<RestartIntervalOnFailure>25</RestartIntervalOnFailure>',
                           b'<RestartIntervalOnFailure>30</RestartIntervalOnFailure>')
    elif case == 'predefined-off':
        wanted = edit_once(raw, b'<Predefined>true</Predefined>', b'<Predefined>false</Predefined>')
    else:
        require(case == 'ordinary-to-disabled-predefined', 'unknown case')
        wanted = edit_once(raw, b'<Predefined>false</Predefined>', b'<Predefined>true</Predefined>')
        wanted = edit_once(wanted, b'<Use>true</Use>', b'<Use>false</Use>')
    require(wanted != raw, 'empty descriptor edit')
    expected = dict(entry['source'])
    expected[rel] = digest(wanted)
    return {'profile': profile, 'case': case, 'mode': mode, 'old': old, 'entry': entry,
            'rel': rel, 'wanted': wanted, 'source': expected, 'witness': witness}


def physical_census(snapshot):
    snapshot = read_json(snapshot)
    tables = {}
    jobs = {}
    for table in snapshot['tables']:
        name, fields = table['name'], table['field_names']
        rows = table['data'].get('rows')
        require(name not in tables, 'duplicate physical table')
        # Some row sets are explicitly unreadable by this historical reader.
        # Record that state, never silently turn an error into an empty set.
        tables[name] = {'definition_sha256': json_hash(table['definition']),
                        'data_sha256': json_hash(table['data']),
                        'row_count': len(rows) if isinstance(rows, list) else None}
        if name.lower().startswith('_scheduledjobs'):
            require(isinstance(rows, list) and len(set(fields)) == len(fields) and '_ID' in fields,
                    'unreadable or malformed job relation')
            by_id = {}
            for row in rows:
                require(len(row) == len(fields), 'job row arity drift')
                cells = dict(zip(fields, row))
                identity = json_hash(cells['_ID'])
                require(identity not in by_id, 'duplicate job identity')
                by_id[identity] = {k: json_hash(v) for k, v in cells.items()}
            jobs[name] = by_id
    require(jobs, 'job relation missing')
    services = {k: json_hash(v) for k, v in snapshot['services'].items()}
    return {'tables': tables, 'jobs': jobs, 'services': services}


def compare(old, new):
    changed = {key: sorted(k for k in old[key].keys() | new[key].keys()
                           if old[key].get(k) != new[key].get(k)) for key in ('tables', 'services')}
    changes = {}
    for name in sorted(old['jobs'].keys() | new['jobs'].keys()):
        a, b = old['jobs'].get(name, {}), new['jobs'].get(name, {})
        changes[name] = {'removed_ids': sorted(a.keys() - b.keys()), 'added_ids': sorted(b.keys() - a.keys()),
                         'retained_ids': {identity: sorted(k for k in a[identity].keys() | b[identity].keys()
                                                          if a[identity].get(k) != b[identity].get(k))
                                          for identity in sorted(a.keys() & b.keys())}}
    changed['job_relation_changes'] = changes
    return changed


def run_case(lab, root, cache, native, reader, plan, record, save):
    reserve(lab)
    profile, case, old = plan['profile'], plan['case'], plan['old']
    work = root / profile / case
    work.mkdir(parents=True)
    base = work / 'base'
    base.mkdir()
    db = base / '1Cv8.1CD'
    shutil.copyfile(old / 'applied.1CD', db)
    require(sha(db) == plan['entry']['applied_sha256'], 'donor copy drift')
    source = work / 'source'
    shutil.copytree(old / 'source', source)
    (source / plan['rel']).write_bytes(plan['wanted'])
    require(tree(source) == plan['source'], 'prepared source drift')
    tmp = work / 'tmp'
    tmp.mkdir()
    env = dict(os.environ, TEMP=str(tmp), TMP=str(tmp), LANG='en_US.UTF-8')
    common = ['--db-path=' + str(base), '--data=' + str(cache)]
    record.update({'profile': profile, 'case': case, 'source_hashes': plan['source'],
                   'changed_source_paths': [plan['rel']], 'steps': [], 'status': 'running'})
    save()

    def invoke(label, argv):
        if Path(argv[0]) == native and any(str(arg).lower() in ('import', 'export', 'load', 'save') for arg in argv[1:]):
            raise RuntimeError('Native source I/O is disabled; use frozen evidence and ibcmd-rs only')
        reserve(lab)
        started = time.monotonic()
        result = subprocess.run([str(a) for a in argv], cwd=work, env=env, capture_output=True,
                                timeout=900, creationflags=subprocess.CREATE_NO_WINDOW)
        stdout, stderr = work / f'{label}.stdout', work / f'{label}.stderr'
        stdout.write_bytes(result.stdout)
        stderr.write_bytes(result.stderr)
        record['steps'].append({'name': label, 'exit': result.returncode,
                                'seconds': round(time.monotonic() - started, 3),
                                'stdout_sha256': sha(stdout), 'stderr_sha256': sha(stderr)})
        save()
        require(result.returncode == 0, f'{profile}/{case}/{label} refused; preserve evidence')

    def snapshot(label):
        reserve(lab)
        image, rows = work / f'{label}.1CD', work / f'{label}-rows.json'
        shutil.copyfile(db, image)
        invoke('read-' + label, [reader, image, rows])
        census = physical_census(rows)
        record[label] = {'file_sha256': sha(image), 'rows_sha256': sha(rows), 'census': census}
        save()
        return census, rows

    try:
        before, raw_before = snapshot('before')
        require(read_json(raw_before) == read_json(old / 'applied-rows.json'), 'donor readback differs')
        require(all(len(rows) == (1 if plan['mode'] == 'predefined' else 0)
                    for rows in before['jobs'].values()), 'unmeasured initial runtime job state')
        invoke('export-before', [native, 'infobase', 'config', 'export', *common, work / 'before-export'])
        invoke('import', [native, 'infobase', 'config', 'import', *common, source])
        staged, _ = snapshot('staged')
        invoke('apply', [native, 'infobase', 'config', 'apply', *common, '--dynamic=disable', '--force'])
        after, _ = snapshot('applied')
        invoke('export-after', [native, 'infobase', 'config', 'export', *common, work / 'applied-export'])
        record['native_export'] = tree(work / 'applied-export')
        invoke('repeat', [native, 'infobase', 'config', 'apply', *common, '--dynamic=disable', '--force'])
        repeat, _ = snapshot('repeat')
        record['changes'] = {'stage': compare(before, staged), 'apply': compare(staged, after),
                             'overall': compare(before, after), 'repeat': compare(after, repeat)}
        record['status'] = 'completed_native_observation'
    finally:
        try:
            donor(lab, profile, 0, plan['mode'])
            require(tree(source) == plan['source'], 'edited source modified by native operation')
            if plan['witness']:
                donor(lab, profile, plan['witness'][0], 'predefined')
            record['donors_and_source_unchanged'] = True
        finally:
            save()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--lab-root', type=Path, required=True)
    parser.add_argument('--native27', type=Path, required=True)
    parser.add_argument('--native85', type=Path, required=True)
    parser.add_argument('--profile', action='append', choices=PROFILES)
    parser.add_argument('--case', action='append', choices=CASES)
    parser.add_argument('--execute', action='store_true')
    args = parser.parse_args()
    if args.execute:
        parser.error('Native source import/export is disabled: use ibcmd-rs for all source I/O and read frozen native receipts instead.')
    lab = args.lab_root.resolve(strict=True)
    require(os.name == 'nt' and lab.is_dir() and lab.drive.upper() == 'F:', 'expected F laboratory on Windows')
    profiles, cases = tuple(args.profile or PROFILES), tuple(args.case or CASES)
    require(len(profiles) == len(set(profiles)) and len(cases) == len(set(cases)), 'duplicate selection')
    reader = (lab / READER).resolve(strict=True)
    require(reader.is_relative_to(lab) and sha(reader) == READER_SHA, 'read-only snapshot helper drift')
    binaries = {PROFILES[0]: args.native27.resolve(strict=True), PROFILES[1]: args.native85.resolve(strict=True)}
    require(all(sha(binaries[p]) == NATIVE_SHA[p] for p in profiles), 'native executable identity drift')
    plans = [case_plan(lab, p, c) for p in profiles for c in cases]
    free = shutil.disk_usage(lab).free
    estimated = len(profiles) * CACHE_ALLOWANCE + len(plans) * CASE_ALLOWANCE
    disk = {'free_bytes': free, 'reserve_bytes': RESERVE, 'estimated_peak_bytes': estimated,
            'margin_bytes': free - estimated - RESERVE, 'eligible': free >= RESERVE + estimated}
    receipt = {'profiles': list(profiles), 'selected_cases': list(cases),
               'all_first_phase_cases_selected': set(profiles) == set(PROFILES) and set(cases) == set(CASES),
               'reader_sha256': READER_SHA, 'native_sha256': {p: NATIVE_SHA[p] for p in profiles},
               'control_manifest_sha256': dict(CONTROL), 'disk': disk, 'cases': []}
    print(json.dumps({**receipt, 'cases': [{'profile': p['profile'], 'case': p['case'],
                                           'changed_path': p['rel']} for p in plans]}, indent=2))
    if not args.execute:
        return
    require(disk['eligible'], 'F reserve plus selected native cache and snapshot allowance insufficient')
    root = lab / ('native-existing-scheduledjob-' + uuid.uuid4().hex)
    root.mkdir()

    def save():
        (root / 'manifest.json').write_text(json.dumps(receipt, indent=2, ensure_ascii=False), encoding='utf8')

    receipt['status'] = 'running'
    save()
    try:
        for p in profiles:
            cache = root / p / 'native-data'
            cache.mkdir(parents=True)
            for plan in plans:
                if plan['profile'] == p:
                    record = {}
                    receipt['cases'].append(record)
                    run_case(lab, root, cache, binaries[p], reader, plan, record, save)
        receipt['status'] = 'completed_native_observations'
    except BaseException as error:
        receipt['status'] = 'failed'
        receipt['error'] = str(error)
        raise
    finally:
        save()
        print('Manifest', root / 'manifest.json', sha(root / 'manifest.json'))


if __name__ == '__main__':
    main()
