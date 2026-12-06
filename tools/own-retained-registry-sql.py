"""Verify platform-free retained registry SQL lifecycle on generated fixtures.

Dry-run is read-only. With explicit confirmation, the only configuration
executable is the hash/commit-bound ibcmd-rs. SQL setup, census and cleanup
reuse the custody guards of the historical oracle; its native routes and
stage cloning are never called. Results are own roundtrips, not native parity.
"""

import argparse
import base64
import hashlib
import importlib.util
import json
import os
import re
import shutil
import stat
import subprocess
import uuid
import xml.etree.ElementTree as ET
import zlib
from pathlib import Path


SPEC = importlib.util.spec_from_file_location('registry_sql_custody', Path(__file__).with_name('native-retained-registry-sql.py'))
SQL = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SQL)
LAB = SQL.ROOT
ROLE_CONTROLS = LAB / 'initial-role-first-apply-680d3012eb'
ROLE_RIGHTS = LAB / 'initial-roles-extended-4ddf47ce07'
ROLE_RIGHTS_SHA = '15c2d024253af03949dcdf363629be62013203a5473fda34ee6edaf4cfe9cb7f'
RIGHTS_RELATIVE = 'Roles/CovObjectRights/Ext/Rights.xml'
# Existing independent native *stored* Role restriction controls, and the
# separately captured canonical own export of those exact native rows.
# See evidence/existing-role-source-intake-20261203.md. Do not normalize
# unrestricted rights generally in this test harness.
RIGHTS_CANONICAL_SHA = {
    '8.3.27.2214': 'cb13fb61e056bb03b95623c7a8d4ad06bd1d8a6e90e435e3813772da1a8ca652',
    '8.5.1.1529': '216f9bf6e9b239300c603913bfd5618b45f509bd65222c85646f386f530827af',
}
ROLE_CASES = SQL.ROLE_CASES | {'rights-edit'}
FORM_CASES = frozenset(SQL.COMMON_FORM_CASES)
RETAINED_CASES = frozenset(SQL.fixture.RETAINED_DESCRIPTORS)
MEMBERSHIP_CASES = frozenset(SQL.fixture.REGISTRY_ONLY_CASES)
REGISTRY_CASES = RETAINED_CASES | MEMBERSHIP_CASES
MATRIX_CASES = {
    'roles': ROLE_CASES, 'common-forms': FORM_CASES,
    'retained': RETAINED_CASES, 'membership': MEMBERSHIP_CASES,
    'registry': REGISTRY_CASES,
}
DBNAMES = frozenset(('dbnames', 'dbnamesversion-dbnames'))
SCRATCH_NAMES = frozenset(('tmp', 'candidate-data', 'seed-file', 'seed-data', 'seed-export-data',
                           'canonical-seed', 'authored', 'authored-seed', 'seed-author',
                           'add-author', 'first-role-setup', 'edited'))
SCRATCH_SUFFIXES = ('-source', '-export', '-canonical', '-donor', '-file-data', '-rehearsal', '-rehearsal-recovery')


def dbnames(snapshot):
    rows = {key: value for key, value in SQL.service_payloads(snapshot)['params'].items() if key[0] in DBNAMES}
    SQL.require({name for name, _ in rows} == DBNAMES, 'incomplete DBNames census')
    return rows


def complete_rights_stream(parts):
    """Prove the complete physical row, not a successful prefix inflate."""
    parts = sorted(parts, key=lambda item: item[0])
    SQL.require(parts and [part for part, _, _, _ in parts] == list(range(len(parts))), 'missing or duplicate Role Rights parts')
    packed = b''.join(data for _, data, _, _ in parts)
    SQL.require(all(size == len(packed) and attributes == 0 for _, _, size, attributes in parts), 'invalid Role Rights size/attributes')
    decoder = zlib.decompressobj(-15)
    plain = decoder.decompress(packed) + decoder.flush()
    SQL.require(decoder.eof and not decoder.unused_data and not decoder.unconsumed_tail, 'incomplete Role Rights stream')
    return plain


def sql_role_rights_plain(snapshot, table, identity):
    relations = [rows for name, rows in snapshot['tables'].items() if name.lower() == table.lower()]
    SQL.require(len(relations) == 1, 'missing or ambiguous Role Rights table')
    parts = []
    for row in relations[0]:
        fields = {name.lower(): value for name, value in row.items()}
        if fields['filename'].lower() != identity:
            continue
        binary = fields['binarydata']
        if isinstance(binary, dict):
            data = base64.b64decode(binary['binary'], validate=True)
        else:
            SQL.require(isinstance(binary, str) and binary.startswith('\\x'), 'invalid Role Rights bytea')
            data = bytes.fromhex(binary[2:])
        parts.append((fields['partno'], data, fields['datasize'], fields['attributes']))
    return complete_rights_stream(parts)


def measured_rights_edit(profile, source, exported, before, staged, applied, reverse):
    """Only the exact authored compact donor has this independent witness.

    Its two explicit View denials expand to measured dependent Edit denials.
    Require full native stored plaintext (including flags, conditions, order,
    templates and every right) and the separately sealed canonical export;
    no arbitrary semantic equality or general rights suppression is used.
    """
    manifest_path = ROLE_RIGHTS / 'manifest.json'
    SQL.require(__debug__ and SQL.fixture.sha(manifest_path) == ROLE_RIGHTS_SHA, 'Rights donor manifest differs')
    donor, entry = SQL.fixture.control(ROLE_RIGHTS, json.loads(manifest_path.read_bytes()), profile, 'role-restrictions')
    descriptor = 'Roles/CovObjectRights.xml'
    md = SQL.fixture.MD

    def owner(folder):
        role = ET.parse(folder / descriptor).getroot().find(md + 'Role')
        SQL.require(role is not None and role.find(md + 'Properties').findtext(md + 'Name') == 'CovObjectRights', 'unbound measured Rights owner')
        identity = uuid.UUID(role.attrib['uuid'])
        SQL.require(identity.int != 0, 'nil Rights owner')
        return str(identity)

    identity = owner(donor / 'source') + '.0'
    SQL.require(owner(source) + '.0' == identity and owner(exported) + '.0' == identity, 'measured Rights owner changed')
    input_sha = SQL.fixture.sha(source / RIGHTS_RELATIVE)
    SQL.require(input_sha == entry['source'][RIGHTS_RELATIVE], 'Rights source is not the exact measured authored donor')
    native = json.loads((donor / 'applied-rows.json').read_bytes())
    native_plain = complete_rights_stream([
        (row['part'], bytes.fromhex(row['hex']), row['size'], row['attributes'])
        for row in native['services']['CONFIG'] if row['name'].lower() == identity
    ])
    old_plain = sql_role_rights_plain(before, 'Config', identity)
    staged_plain = sql_role_rights_plain(staged, 'ConfigSave', identity)
    active_plain = sql_role_rights_plain(applied, 'Config', identity)
    restored_plain = sql_role_rights_plain(reverse, 'Config', identity)
    xml_sha = SQL.fixture.sha(exported / RIGHTS_RELATIVE)
    digest = lambda data: hashlib.sha256(data).hexdigest()
    exact = native_plain == staged_plain == active_plain and old_plain == restored_plain and old_plain != active_plain and xml_sha == RIGHTS_CANONICAL_SHA[profile]
    return {'exact': exact, 'native_donor_manifest_sha256': ROLE_RIGHTS_SHA,
            'native_donor_readback_sha256': entry['readback_sha256'], 'authored_xml_sha256': input_sha,
            'native_plain_sha256': digest(native_plain), 'staged_plain_sha256': digest(staged_plain),
            'applied_plain_sha256': digest(active_plain), 'before_plain_sha256': digest(old_plain),
            'reversed_plain_sha256': digest(restored_plain), 'canonical_export_sha256': xml_sha,
            'expected_canonical_export_sha256': RIGHTS_CANONICAL_SHA[profile],
            'plain_bytes': len(native_plain)}


def accept_measured_rights_difference(receipt, witness):
    """Preserve the original strict authored diff in the receipt."""
    receipt['strict_authored_differences'] = list(receipt['semantic_differences'])
    receipt['measured_rights_witness'] = witness
    if (witness['exact'] and receipt['export_diff_paths'] == [RIGHTS_RELATIVE]
            and receipt['strict_authored_differences'] == [RIGHTS_RELATIVE]):
        receipt['semantic_differences'] = []
        return True
    return False


def role_plans(controls, rights_edit):
    yield from SQL.fixture.role_cohort_plans(LAB, controls, valid_first=True)
    if rights_edit:
        SQL.require(SQL.fixture.sha(ROLE_RIGHTS / 'manifest.json') == ROLE_RIGHTS_SHA, 'Rights donor manifest differs')
        before = json.loads((controls / 'manifest.json').read_bytes())
        after = json.loads((ROLE_RIGHTS / 'manifest.json').read_bytes())
        for profile in SQL.fixture.PROFILES:
            old, old_entry = SQL.fixture.control(controls, before, profile, 'rights-role')
            new, new_entry = SQL.fixture.control(ROLE_RIGHTS, after, profile, 'role-restrictions')
            delta = SQL.fixture.source_delta(old_entry['source'], SQL.fixture.planned_source('rights-edit', new, new_entry))
            SQL.require(delta == ['Roles/CovObjectRights/Ext/Rights.xml'], 'Rights-only donor changed more than its body')
            yield profile, 'rights-edit', old, new, old_entry, new_entry, None


def form_plans():
    for profile, mode, folder, entry in SQL.common_form.frozen_controls(LAB):
        for case, (selected_mode, _) in SQL.COMMON_FORM_CASES.items():
            if mode == selected_mode:
                yield profile, case, folder, folder, entry, entry, None


def retained_edit(case, original, descriptor, frozen_hash):
    """Pure exact single-descriptor edit; no unrelated canonicalization."""
    relative, prior, next_value = SQL.fixture.RETAINED_DESCRIPTORS[case]
    digest = hashlib.sha256(descriptor).hexdigest()
    SQL.require(original.get(relative) == digest == frozen_hash,
                f'{relative}: selected descriptor differs from frozen preimage')
    SQL.require(descriptor.count(prior) == 1, f'{relative}: old property is absent or ambiguous')
    replacement = descriptor.replace(prior, next_value, 1)
    expected = dict(original)
    expected[relative] = hashlib.sha256(replacement).hexdigest()
    changed = SQL.fixture.verified_delta(case, original, expected)
    return relative, replacement, expected, changed


def verify_frozen_seed(folder, entry):
    SQL.require(SQL.fixture.tree(folder / 'source') == entry['source'], 'frozen source drift')
    SQL.require(SQL.fixture.sha(folder / 'applied.1CD') == entry['applied_sha256'], 'frozen generated File seed differs')
    rows = folder / 'applied-rows.json'
    SQL.require(SQL.fixture.sha(rows) == entry['readback_sha256'], 'frozen File census differs')
    census = SQL.fixture.security_census(rows)
    empty = ('V8USERS', 'V8USERPWDPLCS', 'V8USERSMATKEYS', '_USERSWORKHISTORY', '_EXTENSIONSINFO', '_EXTENSIONSINFONGS', '_EXTENSIONSRESTRUCT', '_EXTENSIONSRESTRUCTNGS')
    SQL.require(all(census.get(name, {}).get('rows') == 0 for name in empty), 'frozen File seed does not have a complete empty-user/extension census')


def dump_info(data, profile):
    """Keep ConfigDumpInfo's complete hierarchy and physical identities.

    Generation bytes can legitimately change on a new publication; compare
    them independently rather than removing the whole document from evidence.
    """
    ns = '{http://v8.1c.ru/8.3/xcf/dumpinfo}'
    root = ET.fromstring(data)
    dialect = '2.20' if profile == SQL.fixture.PROFILES[0] else '2.21'
    SQL.require(root.tag == ns + 'ConfigDumpInfo' and root.attrib == {'format': 'Hierarchical', 'version': dialect}, 'unexpected ConfigDumpInfo dialect')
    SQL.require(len(root) == 1 and root[0].tag == ns + 'ConfigVersions' and not root[0].attrib, 'unexpected ConfigDumpInfo root')
    identities, versions, seen_ids = {}, {}, set()

    def visit(node, parent):
        SQL.require(node.tag == ns + 'Metadata' and set(node.attrib) in ({'name', 'id'}, {'name', 'id', 'configVersion'}), 'unknown ConfigDumpInfo metadata shape')
        name, identity = node.attrib['name'], node.attrib['id']
        version = node.get('configVersion')
        SQL.require(name and name not in identities and identity not in seen_ids, 'duplicate or empty ConfigDumpInfo identity')
        SQL.require(re.fullmatch(r'[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}(?:\.\d+)*', identity), 'invalid ConfigDumpInfo metadata id')
        SQL.require(version is None or re.fullmatch(r'[0-9a-fA-F]{40}', version), 'invalid ConfigDumpInfo generation')
        SQL.require(parent is None or name.startswith(parent + '.'), 'unbound ConfigDumpInfo child')
        identities[name] = (identity, parent, version is not None)
        versions[name] = version
        seen_ids.add(identity)
        for child in node:
            visit(child, name)

    for node in root[0]:
        visit(node, None)
    SQL.require(identities, 'empty ConfigDumpInfo metadata census')
    return identities, versions


def identity_digest(identities):
    return hashlib.sha256(json.dumps(identities, sort_keys=True, separators=(',', ':')).encode()).hexdigest()


def dump_info_plan(profile, case, old_xml, target_xml, changed, expected):
    before, _ = dump_info(old_xml, profile)
    target, _ = dump_info(target_xml, profile)
    projected = dict(before)
    kinds = SQL.fixture.REGISTRY_ONLY_KINDS | SQL.fixture.OTHER_REGISTRY_KINDS
    for path in changed:
        if path == 'Configuration.xml':
            continue
        folder, descriptor = Path(path).parts
        prefix = kinds[folder] + '.' + Path(descriptor).stem
        if case in RETAINED_CASES:
            SQL.require(prefix in before and before[prefix] == target.get(prefix), 'selected retained descriptor missing from ConfigDumpInfo')
        else:
            donor = target if expected.get(path) is not None else before
            SQL.require(prefix in donor, 'controlled membership descriptor missing from ConfigDumpInfo')
            names = {name: item for name, item in donor.items() if name == prefix or name.startswith(prefix + '.')}
            if expected.get(path) is not None:
                SQL.require(not names.keys() & projected.keys(), 'added ConfigDumpInfo identity already exists')
                projected.update(names)
            else:
                for name in names:
                    SQL.require(projected.pop(name, None) == names[name], 'removed ConfigDumpInfo identity differs')
    SQL.require(len({item[0] for item in projected.values()}) == len(projected), 'projected ConfigDumpInfo has duplicate physical ids')
    return {'before_identity_count': len(before), 'after_identity_count': len(projected),
            'before_identity_sha256': identity_digest(before), 'after_identity_sha256': identity_digest(projected)}


def registry_preflight(plan):
    """Check authored and independent canonical edits without a new base."""
    profile, case, old, target, old_entry, target_entry, donor = plan
    SQL.require(case in REGISTRY_CASES and donor is None, 'unexpected registry plan')
    for folder, entry in ((old, old_entry), (target, target_entry)):
        verify_frozen_seed(folder, entry)
        SQL.require(SQL.fixture.tree(folder / 'native-export') == entry['export'], 'frozen native export drift')
    if case in RETAINED_CASES:
        prior = {k: v for k, v in old_entry['export'].items() if k != 'ConfigDumpInfo.xml'}
        relative = SQL.fixture.RETAINED_DESCRIPTORS[case][0]
        _, _, expected, changed = retained_edit(case, prior, (old / 'native-export' / relative).read_bytes(), old_entry['export'][relative])
        authored = SQL.fixture.planned_source(case, target, target_entry)
        SQL.require(expected[relative] == authored[relative], 'authored and canonical controlled edits disagree')
    else:
        _, expected, _, _, changed = SQL.fixture.planned_membership_export(case, old, old_entry, target, target_entry)
    dump_plan = dump_info_plan(profile, case, (old / 'native-export' / 'ConfigDumpInfo.xml').read_bytes(),
                               (target / 'native-export' / 'ConfigDumpInfo.xml').read_bytes(), changed, expected)
    return {'profile': profile, 'case': case, 'controlled_paths': changed,
            'family_folders': sorted({Path(path).parts[0] for path in changed if path != 'Configuration.xml'}),
            'expected_changed_hashes': {path: expected.get(path) for path in changed}, 'dump_info': dump_plan}


def registry_plans():
    return (plan for plan in SQL.fixture.registry_cohort_plans(LAB) if plan[1] in REGISTRY_CASES)


def registry_cache_proof(before, applied, reverse, membership):
    """Prove retained packed rows or reversible membership plaintext;
    record the packed inverse independently, never hide recompression."""
    states = {'before': before, 'applied': applied, 'reversed': reverse}
    plain = {label: SQL.registry_plain(snapshot) for label, snapshot in states.items()}
    packed = {label: {key: value for key, value in SQL.service_payloads(snapshot)['params'].items() if key[0] == SQL.REGISTRY}
              for label, snapshot in states.items()}
    reverse_exact = plain['before'] == plain['reversed']
    packed_reverse = packed['before'] == packed['reversed']
    forward = plain['before'] != plain['applied'] if membership else packed['before'] == packed['applied'] and plain['before'] == plain['applied']
    return {
        'registry_plain_sha256': {label: hashlib.sha256(value).hexdigest() for label, value in plain.items()},
        'forward_registry_exact_or_membership_changed': forward,
        'reverse_registry_plain_exact': reverse_exact,
        'reverse_registry_packed_exact': packed_reverse,
        'success': forward and reverse_exact and (membership or packed_reverse),
    }


def dump_info_proof(profile, preflight, seed, before, applied, reversed):
    paths = {'seed': seed, 'before': before, 'applied': applied, 'reversed': reversed}
    contents = {label: (path / 'ConfigDumpInfo.xml').read_bytes() for label, path in paths.items()}
    parsed = {label: dump_info(data, profile) for label, data in contents.items()}
    identities = {label: identity_digest(data[0]) for label, data in parsed.items()}
    expected = preflight['dump_info']
    previous = parsed['before'][1]
    deltas = {label: sorted(name for name in previous.keys() | data[1].keys() if previous.get(name) != data[1].get(name))
              for label, data in parsed.items() if label in ('applied', 'reversed')}
    return {'identity_sha256': identities, 'raw_sha256': {label: hashlib.sha256(data).hexdigest() for label, data in contents.items()},
            'changed_generations_from_before': deltas,
            'success': identities['seed'] == identities['before'] == identities['reversed'] == expected['before_identity_sha256']
            and identities['applied'] == expected['after_identity_sha256']}


def path_identity(path):
    info = path.lstat()
    SQL.require(not stat.S_ISLNK(info.st_mode) and not (getattr(info, 'st_file_attributes', 0) & getattr(stat, 'FILE_ATTRIBUTE_REPARSE_POINT', 0)), f'unsafe scratch link: {path}')
    return path.resolve(strict=True), info.st_dev, info.st_ino


def scratch_inventory(target, parent_identity, source=False):
    """Resolve an exact direct child and reject links before recursive work."""
    parent = target.parent
    SQL.require(path_identity(parent) == parent_identity, 'owned scratch parent identity changed')
    identity = path_identity(target)
    SQL.require(identity[0].parent == parent_identity[0], 'scratch target escaped its owned parent')
    pending = [target]
    num_files, size, hashes = 0, 0, {}
    while pending:
        path = pending.pop()
        resolved, _, _ = path_identity(path)
        SQL.require(resolved == identity[0] or resolved.is_relative_to(identity[0]), 'scratch descendant escaped')
        if path.is_dir():
            pending.extend(path.iterdir())
        else:
            num_files += 1
            size += path.stat().st_size
            if source or path.name == 'manifest.json':
                hashes[path.relative_to(target).as_posix()] = SQL.fixture.sha(path)
    return identity, {'files': num_files, 'bytes': size, 'evidence_hashes': hashes}


def disposable_case_entry(path):
    return (path.name in SCRATCH_NAMES or path.name.startswith('invalid-') or path.name.endswith(SCRATCH_SUFFIXES)
            or (path.is_file() and path.suffix.lower() in ('.cf', '.1cd', '.bak')))


def cleanup_complete(receipt):
    cleanup = receipt.get('cleanup') or {}
    scratch = cleanup.get('scratch')
    return (isinstance(scratch, dict) and scratch.get('complete') is True
            and cleanup.get('candidate') in ('dropped; verified absence',
                                            'creation incomplete; verified absence',
                                            'no SQL database created'))


def remove_verified_scratch(target, parent_identity, identity):
    # Only these inventoried direct children are ever removed; never the
    # case receipt directory, shared lab root, or previously saved controls.
    SQL.require(path_identity(target.parent) == parent_identity and path_identity(target) == identity, 'scratch identity changed before cleanup')
    SQL.require(identity[0].parent == parent_identity[0], 'scratch target is not a direct owned child')
    if target.is_dir():
        shutil.rmtree(target)
    else:
        target.unlink()
    SQL.require(not target.exists() and not target.is_symlink(), 'scratch removal incomplete')


def scratch_process_guard_script(roots):
    literals = ','.join("'" + str(path).replace("'", "''") + "'" for path in roots)
    return (f'$paths=@({literals}); $ErrorActionPreference="Stop"; '
            '$hits=@(Get-CimInstance Win32_Process | Where-Object { '
            'if($_.ProcessId -eq $PID){return $false}; $proc=$_; '
            'foreach($path in $paths){ $forward=$path.Replace("\\","/"); '
            'if(($proc.CommandLine -and ($proc.CommandLine.IndexOf($path,[StringComparison]::OrdinalIgnoreCase) -ge 0 -or '
            '$proc.CommandLine.IndexOf($forward,[StringComparison]::OrdinalIgnoreCase) -ge 0)) -or '
            '($proc.ExecutablePath -and $proc.ExecutablePath.StartsWith($path+"\\",[StringComparison]::OrdinalIgnoreCase))){return $true} }; $false }); '
            'if($hits.Count -ne 0){throw "Owned scratch still referenced by a running process"}; "idle"')


class OwnCase(SQL.Case):
    def __init__(self, args, root, backend, plan):
        profile, case, old, new, old_entry, new_entry, donor = plan
        self.allowed_executables = frozenset(p.resolve(strict=True) for p in (args.binary, SQL.PG, SQL.PS, args.sqlcmd) if p is not None and p.is_file())
        super().__init__(args, root, None, backend, profile, case, old, old_entry, new, new_entry, donor)
        self.receipt.pop('native_sha256')
        self.receipt.update(comparison_mode='own_roundtrip', native_invocations=0)
        self.receipt['owned_targets'].pop('native')
        self.case_identity = path_identity(self.run)
        SQL.require(self.case_identity[0].parent == root.resolve(strict=True) and root.resolve(strict=True).parent == LAB.resolve(strict=True), 'case is outside the unique lab run')
        SQL.require(not self.own_db.directory.exists(), 'disposable SQL directory already exists')
        self.create_attempted = False
        self.record()

    def call(self, label, argv, **kwargs):
        # The inherited helpers may call only these exact executable paths:
        # the sealed candidate and verified SQL administration/snapshot tools.
        SQL.require(Path(argv[0]).resolve(strict=True) in self.allowed_executables, 'unapproved executable in own-only SQL runner')
        return super().call(label, argv, **kwargs)

    def config(self, label, db, *args, own=True, accepted=(0,)):
        SQL.require(own is True and db is self.own_db, 'own-only command target required')
        return super().config(label, db, *args, own=True, accepted=accepted)

    def clone_stage(self):
        raise RuntimeError('native stage cloning is not an own roundtrip')

    def create(self, db):
        SQL.require(db is self.own_db and not self.create_attempted, 'unexpected repeated database creation')
        self.create_attempted = True
        return super().create(db)

    def custody(self, label, db, cleanup=False):
        if self.backend != 'mssql':
            return super().custody(label, db, cleanup)
        # The historical helper's inspect also queries Config; a genuinely
        # new database has no Config before ibcmd-rs create. Bind the exact
        # physical identity independently, including during that interval.
        SQL.require(db is self.own_db and db.created and re.fullmatch(r'ibcmd_rs_autonomy_817_[0-9a-f]{8}', db.name), 'unowned MSSQL target')
        directory = db.directory.resolve(strict=True)
        SQL.require(directory.parent == (LAB / 'sql').resolve(strict=True), 'MSSQL directory outside the lab')
        rows = self.ms(label, f"SET NOCOUNT ON; SELECT CONVERT(varchar(10),type)+'|'+physical_name FROM sys.master_files WHERE database_id=DB_ID(N'{db.name}') ORDER BY type;", cleanup=cleanup).splitlines()
        actual = []
        for row in rows:
            kind, separator, physical = row.partition('|')
            SQL.require(separator and kind.strip() in ('0', '1'), 'unexpected MSSQL physical file identity')
            actual.append((kind.strip(), os.path.normcase(str(Path(physical.strip()).resolve()))))
        expected = [('0', os.path.normcase(str((directory / 'data.mdf').resolve()))), ('1', os.path.normcase(str((directory / 'log.ldf').resolve())))]
        SQL.require(sorted(actual) == expected, 'MSSQL database physical files differ from owned target')

    def cleanup(self):
        super().cleanup()
        if self.own_db.created and self.receipt['cleanup'].get('candidate') != 'dropped verified owned database':
            self.receipt['cleanup']['scratch'] = 'retained for recovery: database absence not verified'
            self.receipt['success'] = False
            self.record()
            return
        try:
            db = self.own_db
            if self.create_attempted:
                if self.backend == 'postgres':
                    self.bind_pg('post-drop-cluster', cleanup=True)
                    absent = self.pg('post-drop-absence', 'postgres', f"SELECT count(*) FROM pg_database WHERE datname='{db.name}';", cleanup=True)
                else:
                    absent = self.ms('post-drop-absence', f"SET NOCOUNT ON; SELECT count(*) FROM sys.databases WHERE name=N'{db.name}';", cleanup=True)
                SQL.require(absent == '0', 'owned DB absence not confirmed')
                self.receipt['cleanup']['candidate'] = 'dropped; verified absence' if db.created else 'creation incomplete; verified absence'
            else:
                SQL.require(not db.created and not db.directory.exists(), 'unexpected source-only SQL target')
                self.receipt['cleanup']['candidate'] = 'no SQL database created'
        except Exception as error:
            self.receipt['cleanup']['candidate'] = f'absence not verified; {error}'
            self.receipt['success'] = False
            self.record()
            return
        self.record()
        try:
            self.prune_scratch()
        except Exception as error:
            self.receipt['cleanup']['scratch_error'] = str(error)
            self.receipt['success'] = False
            self.record()

    def prune_scratch(self, *, retain_database=False):
        # All configuration and SQL subprocesses are synchronous and have
        # exited. Confirm that no other running process references the exact
        # unique run or SQL directory before touching owned filesystem data.
        SQL.require(path_identity(self.run) == self.case_identity, 'owned case path changed')
        db_dir = self.own_db.directory
        roots = [self.case_identity[0]]
        if db_dir.exists() and not retain_database:
            SQL.require(self.backend == 'mssql' and db_dir.name == self.own_db.id
                        and db_dir.resolve(strict=True).parent == (LAB / 'sql').resolve(strict=True), 'unexpected SQL scratch directory')
            roots.append(db_dir.resolve(strict=True))
        self.call('scratch-process-guard', [SQL.PS, '-NoProfile', '-NonInteractive', '-Command', scratch_process_guard_script(roots)], cleanup=True)
        scratch = {'free_before': shutil.disk_usage(LAB).free, 'planned': {}, 'removed': [], 'retained': {}}
        if retain_database:
            scratch['retained']['database'] = 'registered owned database; absence not verified'
        self.receipt['cleanup']['scratch'] = scratch
        targets = []
        rights_evidence = {}
        rights_root = self.run / 'rights-evidence'
        SQL.require(not rights_root.exists() and not rights_root.is_symlink(), 'unexpected previous Rights evidence directory')
        for entry in sorted(self.run.iterdir()):
            if disposable_case_entry(entry):
                classify_source = entry.is_dir() and (entry.name.endswith(('-source', '-export', '-canonical')) or entry.name in ('edited', 'authored', 'canonical-seed', 'authored-seed', 'seed-author', 'add-author'))
                identity, details = scratch_inventory(entry, self.case_identity, source=classify_source)
                key = 'case/' + entry.name
                scratch['planned'][key] = details
                targets.append((key, entry, self.case_identity, identity))
                if self.case == 'rights-edit' and entry.name in ('edited', 'applied-export'):
                    for relative in ('Roles/CovObjectRights.xml', RIGHTS_RELATIVE):
                        if relative not in details['evidence_hashes']:
                            continue
                        original = entry / relative
                        keep = rights_root / entry.name / relative
                        SQL.require(not keep.exists() and not keep.is_symlink(), 'Rights evidence destination exists')
                        keep.parent.mkdir(parents=True, exist_ok=True)
                        shutil.copyfile(original, keep)
                        digest = SQL.fixture.sha(keep)
                        SQL.require(digest == details['evidence_hashes'][relative], 'Rights evidence copy differs')
                        rights_evidence[keep.relative_to(self.run).as_posix()] = {'bytes': keep.stat().st_size, 'sha256': digest}
            elif entry.is_dir():
                scratch['retained']['case/' + entry.name] = 'unclassified directory; retained pending evidence/ownership review'
        if rights_evidence:
            scratch['retained']['case/rights-evidence'] = {'reason': 'minimal exact Rights/header pair required for read-only independent re-verification', 'files': rights_evidence}
        if db_dir.exists() and not retain_database:
            sql_parent = path_identity(db_dir.parent)
            db_identity = path_identity(db_dir)
            SQL.require(db_identity[0].parent == sql_parent[0], 'SQL scratch escaped lab parent')
            for entry in db_dir.iterdir():
                SQL.require(entry.is_file() and (entry.suffix.lower() in ('.json', '.bak') or entry.name in ('data.mdf', 'log.ldf')), 'unclassified SQL scratch contents')
                path_identity(entry)
                # A failed snapshot parse may have no normalized receipt.
                # Keep just its raw diagnostics, not the entire SQL folder.
                match = re.fullmatch(r'(.+)-(rows|catalog)\.json', entry.name)
                if match and match[1] not in self.receipt['snapshots']:
                    destination = self.run / ('diagnostic-' + entry.name)
                    SQL.require(not destination.exists() and not destination.is_symlink() and destination.parent.resolve(strict=True) == self.case_identity[0], 'diagnostic destination already exists or escaped')
                    entry.rename(destination)
                    scratch['retained']['case/' + destination.name] = {'reason': 'raw snapshot has no normalized evidence', 'bytes': destination.stat().st_size, 'sha256': SQL.fixture.sha(destination)}
            identity, details = scratch_inventory(db_dir, sql_parent)
            key = 'sql/' + db_dir.name
            scratch['planned'][key] = details
            targets.append((key, db_dir, sql_parent, identity))
        # Receipt is durable before deleting anything. Each successful removal
        # is read back and recorded, including a partially completed cleanup.
        self.record()
        for key, path, parent_identity, identity in targets:
            remove_verified_scratch(path, parent_identity, identity)
            scratch['removed'].append(key)
            self.record()
        scratch['free_after'] = shutil.disk_usage(LAB).free
        scratch['removed_bytes'] = sum(scratch['planned'][key]['bytes'] for key in scratch['removed'])
        scratch['complete'] = not any(isinstance(reason, str) for reason in scratch['retained'].values())
        if not scratch['complete']:
            self.receipt['success'] = False
        self.record()

    def canonical_seed(self):
        # Some old authored controls are deliberately accepted by the native
        # compiler but not canonical XML, and the strict native-free SQL
        # source verifier must not silently drop their redundant properties.
        # Export a byte-identical disposable File image with ibcmd-rs itself.
        frozen = self.source / 'applied.1CD'
        identity = self.entry['applied_sha256']
        verify_frozen_seed(self.source, self.entry)
        folder = self.run / 'seed-file'
        folder.mkdir()
        copy = folder / '1Cv8.1CD'
        shutil.copyfile(frozen, copy)
        SQL.require(SQL.fixture.sha(copy) == identity, 'seed copy differs')
        output = self.run / 'canonical-seed'
        self.call('own-export-file-seed', [self.args.binary, 'infobase', 'config', 'export', '--db-path=' + str(folder), '--platform=' + self.profile, '--data=' + str(self.run / 'seed-export-data'), output], own=True)
        SQL.require(SQL.fixture.sha(copy) == SQL.fixture.sha(frozen) == identity, 'read-only File seed changed')
        hashes = SQL.fixture.tree(output)
        SQL.require('Configuration.xml' in hashes and SQL.fixture.tree(self.source / 'source') == self.entry['source'], 'incomplete canonical seed or source drift')
        self.receipt.update(seed_mode='own_export_of_frozen_file_fixture', seed_file_sha256=identity, canonical_seed_hashes=hashes)
        self.record()
        return output

    def capture(self, label):
        result = self.snapshot(label, self.own_db)
        self.receipt[label + '_security'] = SQL.no_assigned_users(result)
        extensions = {}
        for table in ('_extensionsinfo', '_extensionsinfongs', '_extensionsrestruct', '_extensionsrestructngs'):
            rows = [rows for name, rows in result['tables'].items() if name.lower() == table]
            SQL.require(len(rows) == 1 and not rows[0], f'nonempty or unread extension relation: {table}')
            extensions[table] = 0
        self.receipt[label + '_extensions'] = extensions
        self.record()
        return result

    def apply(self, label, preimage):
        result = self.config(label, self.own_db, 'config', 'apply', '--dynamic=disable', '--force', accepted=None)
        if result.returncode != 0:
            refused = self.capture(label + '-refused')
            delta = SQL.differences(preimage, refused)
            self.receipt['refused_apply'] = {'label': label, 'exit': result.returncode, 'delta': delta, 'unchanged': delta['catalog_equal'] and not delta['tables_changed']}
            self.record()
            SQL.require(self.receipt['refused_apply']['unchanged'], f'{label}: refusal changed database')
            raise RuntimeError(f'{label} refused; exact preimage preserved; inspect local receipt')

    def export(self, label, directory):
        self.config(label, self.own_db, 'config', 'export', directory)

    def import_source(self, label, directory):
        self.config(label, self.own_db, 'config', 'import', directory)

    def stage_change(self, label, before, after):
        delta = SQL.differences(before, after)
        self.receipt[label] = delta
        self.record()
        SQL.require(delta['catalog_equal'] and {n.lower() for n in delta['tables_changed']} == {'configsave'}, f'{label}: source import changed more than ConfigSave')

    def verify_stale_plan(self, before, staged, edit):
        """Exercise the real captured SQL guard against a different valid
        own-prepared stage, then restore the intended edit via ibcmd-rs.
        No source operation uses a native tool or unverified import.
        """
        db = self.own_db
        SQL.require(self.backend == 'mssql' and self.profile == '8.5.1.1529' and self.case == 'add-rights', 'stale-plan control is confined to the exact owned 1529 Role case')
        script = self.run / 'captured-stale-plan.sql'
        SQL.require(not script.exists(), 'captured SQL script already exists')
        self.custody('stale-plan-custody', db)
        self.call('own-capture-stale-plan', [self.args.binary, 'mssql-config-apply', '--platform-profile=platform-8.5.1.1529', '--server=localhost', '--database=' + db.name, '--dry-run', '--script-output=' + str(script)], own=True)
        planned = self.capture('stale-plan-readback')
        unchanged = SQL.differences(staged, planned)
        SQL.require(unchanged['catalog_equal'] and not unchanged['tables_changed'], 'dry plan mutated the prepared source')
        text = script.read_text(encoding='utf-8-sig')
        target = re.findall(r'(?im)^\s*USE\s+([^;\r\n]+);', text)
        SQL.require(target == [f'[{db.name}]'] and 'BEGIN TRANSACTION;' in text and 'ConfigSave changed since the plan was made' in text and not re.search(r'(?m)^\s*(?::|!!)', text), 'captured plan is not exclusively bound to the owned staged DB')
        digest = SQL.fixture.sha(script)

        alternate = self.run / 'alternate-stale-source'
        shutil.copytree(edit, alternate)
        role_path = f'Roles/{SQL.fixture.ROLE}.xml'
        descriptor = alternate / role_path
        descriptor.write_bytes(SQL.fixture.replace_bytes_once(descriptor.read_bytes(), b'<Comment/>', b'<Comment>StalePlanWitness</Comment>'))
        changed = SQL.fixture.source_delta(SQL.fixture.canonical_role_tree(edit), SQL.fixture.canonical_role_tree(alternate))
        SQL.require(changed == [role_path], 'alternate stale control changed unrelated source')
        self.import_source('own-import-alternate-stale-stage', alternate)
        drifted = self.capture('stale-alternate-stage')
        self.stage_change('stale_alternate_delta', staged, drifted)
        SQL.require(SQL.fixture.sha(script) == digest, 'captured plan changed')
        self.custody('stale-execution-custody', db)
        response = self.call('execute-captured-stale-guard', [self.args.sqlcmd, '-S', 'localhost', '-E', '-C', '-b', '-f', '65001', '-d', db.name, '-i', script], accepted=None)
        after = self.capture('stale-refused-readback')
        delta = SQL.differences(drifted, after)
        output = response.stdout + response.stderr
        self.receipt['stale_plan_control'] = {'script_sha256': digest, 'dry_run_unchanged': True, 'controlled_source_paths': changed, 'exit': response.returncode, 'refusal_precise': response.returncode != 0 and b'57303' in output and b'ConfigSave changed since the plan was made' in output, 'unchanged': delta['catalog_equal'] and not delta['tables_changed'], 'delta': delta}
        self.record()
        SQL.require(self.receipt['stale_plan_control']['refusal_precise'] and self.receipt['stale_plan_control']['unchanged'], 'stale guard did not precisely refuse before publication')
        self.import_source('own-restore-intended-stage', edit)
        restored = self.capture('stale-restored-stage')
        self.stage_change('stale_restored_delta', before, restored)
        return restored

    def run_case(self):
        db = self.own_db
        role = self.case in ROLE_CASES
        form = self.case in FORM_CASES
        registry = self.case in REGISTRY_CASES
        SQL.require(sum((role, form, registry)) == 1, 'unclassified own SQL case')
        seed = self.canonical_seed()
        self.create(db)
        self.config('own-create', db, 'create', '--create-database', '--locale=en_US')
        self.import_source('own-import-baseline', seed)
        first_stage = self.capture('baseline-staged')
        self.apply('own-apply-baseline', first_stage)
        before = self.capture('before')
        SQL.require(SQL.stage_empty(before), 'baseline still staged')
        baseline = self.run / 'baseline-export'
        self.export('own-export-baseline', baseline)
        if registry:
            self.receipt['baseline_seed_exact'] = SQL.fixture.canonical_role_tree(baseline) == SQL.fixture.canonical_role_tree(seed)
            self.record()
            SQL.require(self.receipt['baseline_seed_exact'], 'SQL baseline export differs from complete canonical File seed')
        role_source, role_entry, role_target, role_target_entry = self.source, self.entry, self.target, self.target_entry
        if self.case in SQL.fixture.FIRST_CASES:
            # Derive a valid, role-free baseline with our own tool. Do not use
            # a historical malformed version census as an ordinary database.
            setup = self.run / 'first-role-setup'
            setup.mkdir()
            removal = setup / 'remove-last'
            expected_setup, changed_setup = SQL.fixture.prepare_role_edit('remove-last-role', self.source, self.entry, self.source, self.entry, None, baseline, removal, setup)
            self.import_source('own-remove-last-import', removal)
            prepared = self.capture('setup-stage')
            self.stage_change('setup_preparation', before, prepared)
            self.apply('own-remove-last-apply', prepared)
            role_free = self.capture('role-free')
            setup_delta = SQL.differences(before, role_free)
            SQL.require(SQL.stage_empty(role_free) and setup_delta['catalog_equal'] and not setup_delta['nonservice_tables_changed'] and dbnames(before) == dbnames(role_free), 'role-free setup changed unrelated data or schema')
            role_source = self.run / 'role-free-source'
            role_source.mkdir()
            baseline = role_source / 'source'
            self.export('own-role-free-export', baseline)
            SQL.require(SQL.fixture.role_root_signature(baseline)[:2] == ([], []), 'role-free setup retains Role references')
            SQL.require(not SQL.fixture.role_export_differences(removal, baseline, expected_setup, SQL.fixture.canonical_role_tree(baseline), changed_setup), 'role-free setup differs from controlled source')
            before = role_free
            role_entry = {'source': SQL.fixture.tree(baseline)}
            role_target, role_target_entry = role_source, role_entry
            self.receipt['role_free_setup'] = setup_delta

        edit = self.run / 'edited'
        original = SQL.fixture.canonical_role_tree(baseline)
        if role:
            expected, changed = SQL.fixture.prepare_role_edit(self.case, role_source, role_entry, role_target, role_target_entry, self.donor, baseline, edit, self.run)
            SQL.require(changed == SQL.fixture.source_delta(original, expected), 'unexpected Role source delta')
        elif form:
            _, stage = SQL.COMMON_FORM_CASES[self.case]
            expected = SQL.common_form.create_source(baseline, edit, stage, self.profile)
            changed = SQL.common_form.source_delta(original, expected)
            paths = SQL.common_form.expected_edit_paths(baseline, stage)
            SQL.require(set(changed) == paths, 'unexpected CommonForm source delta')
        elif self.case in RETAINED_CASES:
            relative = SQL.fixture.RETAINED_DESCRIPTORS[self.case][0]
            relative, replacement, expected, changed = retained_edit(
                self.case, original, (baseline / relative).read_bytes(), self.entry['export'][relative])
            shutil.copytree(baseline, edit)
            (edit / relative).write_bytes(replacement)
            SQL.require(SQL.fixture.canonical_role_tree(edit) == expected, 'materialized retained source differs from plan')
        else:
            expected, changed, native_diff = SQL.fixture.prepare_membership_export(
                self.case, self.source, self.entry, self.target, self.target_entry,
                edit, baseline, allow_retained_baseline_drift=True)
            self.receipt['baseline_native_diff_paths'] = native_diff
            self.receipt['baseline_native_equal'] = not native_diff
        if registry:
            preflight = registry_preflight((self.profile, self.case, self.source, self.target, self.entry, self.target_entry, self.donor))
            SQL.require(changed == preflight['controlled_paths'], 'live registry source path census differs from preflight')
            SQL.require(all(expected.get(path) == digest for path, digest in preflight['expected_changed_hashes'].items()), 'live changed source differs from frozen controlled plan')
            self.receipt['registry_preflight'] = preflight
        self.receipt['changed_source_paths'] = changed
        self.receipt['expected_source_hashes'] = expected
        self.record()

        self.import_source('own-import-edit', edit)
        staged = self.capture('staged')
        self.stage_change('stage_delta', before, staged)
        if getattr(self.args, 'verify_stale_plan', False) and self.case == 'add-rights':
            staged = self.verify_stale_plan(before, staged, edit)
        self.apply('own-apply-edit', staged)
        applied = self.capture('applied')
        self.receipt['applied_delta'] = SQL.differences(before, applied)
        self.receipt['stage_empty'] = SQL.stage_empty(applied)
        after = self.run / 'applied-export'
        self.export('own-export-edit', after)
        actual = SQL.fixture.canonical_role_tree(after)
        self.receipt['export_diff_paths'] = sorted(k for k in expected.keys() | actual.keys() if expected.get(k) != actual.get(k))
        self.receipt['semantic_differences'] = SQL.fixture.role_export_differences(edit, after, expected, actual, changed) if role else self.receipt['export_diff_paths']

        self.apply('own-repeat', applied)
        repeated = self.capture('repeated')
        self.receipt['repeat_delta'] = SQL.differences(applied, repeated)
        self.import_source('own-reverse-import', baseline)
        reverse_stage = self.capture('reverse-stage')
        self.stage_change('reverse_stage_delta', repeated, reverse_stage)
        self.apply('own-reverse-apply', reverse_stage)
        reverse = self.capture('reversed')
        self.receipt['reverse_delta'] = SQL.differences(before, reverse)
        restored = self.run / 'reversed-export'
        self.export('own-export-reverse', restored)
        self.receipt['reverse_xml_exact'] = SQL.fixture.canonical_role_tree(restored) == original
        self.receipt['reverse_stage_empty'] = SQL.stage_empty(reverse)
        self.receipt['dbnames_exact'] = dbnames(before) == dbnames(staged) == dbnames(applied) == dbnames(repeated) == dbnames(reverse_stage) == dbnames(reverse)
        rights_witness_ok = True
        if self.case == 'rights-edit':
            witness = measured_rights_edit(self.profile, edit, after, before, staged, applied, reverse)
            rights_witness_ok = accept_measured_rights_difference(self.receipt, witness)
        if role:
            self.receipt['registry_before_sha256'] = hashlib.sha256(SQL.registry_plain(before)).hexdigest()
            self.receipt['registry_applied_sha256'] = hashlib.sha256(SQL.registry_plain(applied)).hexdigest()
            self.receipt['registry_reversed_sha256'] = hashlib.sha256(SQL.registry_plain(reverse)).hexdigest()
            cache_restored = SQL.registry_plain(before) == SQL.registry_plain(reverse)
            self.receipt['reverse_registry_plain_exact'] = cache_restored
        elif form:
            caches = {label: SQL.common_form_caches(snapshot) for label, snapshot in (('before', before), ('applied', applied), ('reversed', reverse))}
            self.receipt['cache_sha256'] = caches
            cache_restored = caches['before'] == caches['reversed']
            self.receipt['reverse_caches_plain_exact'] = cache_restored
            cache_name = SQL.common_form.CACHES['functional_options']
            self.receipt['functional_option_inverse_map_exact'] = SQL.common_form.functional_option_cache_transition(
                SQL.param_plain(before, cache_name), SQL.param_plain(applied, cache_name),
                SQL.common_form.form_owner_ids(baseline) if stage == 'remove' else frozenset())
        else:
            self.receipt['registry_cache_proof'] = registry_cache_proof(before, applied, reverse, self.case in MEMBERSHIP_CASES)
            self.receipt['dump_info_proof'] = dump_info_proof(self.profile, preflight, seed, baseline, after, restored)
            cache_restored = self.receipt['registry_cache_proof']['success'] and self.receipt['dump_info_proof']['success']
        frozen = [(self.source, self.entry), (self.target, self.target_entry)]
        if self.donor is not None:
            frozen.append(self.donor)
        self.receipt['frozen_sources_unchanged'] = all(SQL.fixture.tree(folder / 'source') == entry['source'] and SQL.fixture.sha(folder / 'applied.1CD') == entry['applied_sha256'] and SQL.fixture.sha(folder / 'applied-rows.json') == entry['readback_sha256'] for folder, entry in frozen)
        if registry:
            self.receipt['frozen_sources_unchanged'] &= all(SQL.fixture.tree(folder / 'native-export') == entry['export'] for folder, entry in frozen)
        self.receipt['success'] = (rights_witness_ok and (not form or self.receipt['functional_option_inverse_map_exact']) and self.receipt['stage_empty'] and not self.receipt['semantic_differences'] and self.receipt['reverse_xml_exact'] and cache_restored and self.receipt['reverse_stage_empty'] and self.receipt['dbnames_exact'] and self.receipt['frozen_sources_unchanged'] and all(self.receipt[k]['catalog_equal'] and not self.receipt[k]['nonservice_tables_changed'] for k in ('applied_delta', 'reverse_delta', 'repeat_delta', 'reverse_stage_delta')) and not self.receipt['repeat_delta']['tables_changed'])
        self.record()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--matrix', required=True, choices=tuple(MATRIX_CASES))
    parser.add_argument('--controls', type=Path, default=ROLE_CONTROLS)
    parser.add_argument('--backend', choices=('mssql', 'postgres', 'all'), default='all')
    parser.add_argument('--profile', action='append', choices=SQL.fixture.PROFILES)
    parser.add_argument('--case', action='append', choices=sorted(ROLE_CASES | FORM_CASES | REGISTRY_CASES))
    parser.add_argument('--binary', required=True, type=Path)
    parser.add_argument('--binary-sha256', required=True)
    parser.add_argument('--commit', required=True)
    parser.add_argument('--sqlcmd', type=Path, default=shutil.which('sqlcmd'))
    parser.add_argument('--execute', action='store_true')
    parser.add_argument('--confirm-owned-targets', action='store_true')
    parser.add_argument('--verify-stale-plan', action='store_true', help='execute a captured dry-run guard only against a changed owned MSSQL 1529 add-rights stage')
    args = parser.parse_args()
    SQL.require(__debug__, 'the frozen fixture guards require Python assertions enabled (do not use -O)')
    SQL.require(os.name == 'nt' and LAB.resolve(strict=True).drive.upper() == 'F:', 'expected owned F SQL laboratory')
    if args.verify_stale_plan:
        SQL.require(args.matrix == 'roles' and args.backend == 'mssql' and args.profile == ['8.5.1.1529'] and args.case and 'add-rights' in args.case, 'stale-plan control requires explicit MSSQL 1529 Role add-rights selection')
    args.binary = args.binary.resolve(strict=True)
    SQL.require(args.binary.name.lower().startswith('ibcmd-rs') and args.binary.suffix.lower() == '.exe' and SQL.fixture.sha(args.binary) == args.binary_sha256.lower(), 'sealed candidate executable hash required')
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_'))}
    env['PATH'] = ''
    build = json.loads(subprocess.check_output([str(args.binary), 'build-info'], timeout=30, env=env))
    SQL.require(build.get('commit') == args.commit and build.get('dirty') is False, 'candidate build-info differs from exact clean commit')
    # The historical custody class stores a native executable identity in
    # its constructor. Supply the *same candidate* as a placeholder; our
    # overridden config/call and clone_stage never select a native runtime.
    args.native27 = args.native85 = args.binary
    backends = ('mssql', 'postgres') if args.backend == 'all' else (args.backend,)
    if 'mssql' in backends:
        SQL.require(args.sqlcmd is not None and args.sqlcmd.is_file() and SQL.PS.is_file(), 'MSSQL administration tools unavailable')
        args.sqlcmd = args.sqlcmd.resolve(strict=True)
        for name, digest in SQL.SQL_HELPERS.items():
            SQL.require(SQL.fixture.sha(LAB / name) == digest, 'MSSQL helper changed')
    else:
        args.sqlcmd = None
    if 'postgres' in backends:
        SQL.require(SQL.PG.is_file() and SQL.PG_ROOT.resolve(strict=True).is_relative_to(LAB.resolve()), 'owned PG cluster unavailable')
    cases = MATRIX_CASES[args.matrix]
    SQL.require(not args.case or set(args.case) <= cases, 'case belongs to a different matrix')
    if args.matrix == 'roles':
        plans = role_plans(args.controls, not args.case or 'rights-edit' in args.case)
    elif args.matrix == 'common-forms':
        plans = form_plans()
    else:
        plans = registry_plans()
    selected = [p for p in plans if p[1] in cases and (not args.profile or p[0] in args.profile) and (not args.case or p[1] in args.case)]
    SQL.require(selected and (not args.case or set(args.case) <= {p[1] for p in selected}), 'no matching frozen fixture cases')
    SQL.require(len({(p[0], p[1]) for p in selected}) == len(selected), 'duplicate selected profile/case')
    preflight = [registry_preflight(p) for p in selected if p[1] in REGISTRY_CASES]
    count = len(selected) * len(backends)
    peak = 2 * SQL.GIB + 512 * SQL.MIB + count * 24 * SQL.MIB
    free = shutil.disk_usage(LAB).free
    print(json.dumps({'mode': 'own_roundtrip', 'native_invocations': 0, 'matrix': args.matrix, 'cases': count, 'reserve_bytes': SQL.RESERVE, 'estimated_peak_bytes': peak, 'free_bytes': free, 'eligible': free >= SQL.RESERVE + peak, 'registry_preflight': preflight}, indent=2), flush=True)
    if not args.execute:
        return 0
    SQL.require(args.confirm_owned_targets and free >= SQL.RESERVE + peak, 'disposable target confirmation and SQL reserve required')
    root = LAB / ('own-retained-registry-sql-' + uuid.uuid4().hex)
    root.mkdir()
    index = {'comparison_mode': 'own_roundtrip', 'native_invocations': 0, 'build_info': build, 'binary_sha256': args.binary_sha256.lower(), 'matrix': args.matrix, 'cases': [], 'planned': count, 'registry_preflight': preflight, 'complete': False}
    print(root, flush=True)
    SQL.save(root / 'manifest.json', index)
    for plan in selected:
        for backend in backends:
            job = OwnCase(args, root, backend, plan)
            try:
                job.run_case()
            except Exception as error:
                job.receipt['error'] = str(error)
                job.receipt['success'] = False
                job.record()
            finally:
                job.cleanup()
            index['cases'].append({'backend': backend, 'profile': plan[0], 'case': plan[1], 'success': job.receipt.get('success', False), 'error': job.receipt.get('error'), 'cleanup': job.receipt['cleanup'], 'receipt_sha256': SQL.fixture.sha(job.run / 'manifest.json')})
            SQL.save(root / 'manifest.json', index)
            if not cleanup_complete(job.receipt):
                index['stopped_reason'] = 'previous owned cleanup not confirmed; no further cases started'
                SQL.save(root / 'manifest.json', index)
                print('manifest', root / 'manifest.json', SQL.fixture.sha(root / 'manifest.json'), flush=True)
                return 1
    index['complete'] = True
    SQL.save(root / 'manifest.json', index)
    print('manifest', root / 'manifest.json', SQL.fixture.sha(root / 'manifest.json'), flush=True)
    return 0 if all(c['success'] for c in index['cases']) else 1


if __name__ == '__main__':
    raise SystemExit(main())
