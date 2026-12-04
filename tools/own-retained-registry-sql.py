"""Verify platform-free Role/CommonForm SQL lifecycle on generated fixtures.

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
DBNAMES = frozenset(('dbnames', 'dbnamesversion-dbnames'))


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


class OwnCase(SQL.Case):
    def __init__(self, args, root, backend, plan):
        profile, case, old, new, old_entry, new_entry, donor = plan
        self.allowed_executables = frozenset(p.resolve(strict=True) for p in (args.binary, SQL.PG, SQL.PS, args.sqlcmd) if p is not None and p.is_file())
        super().__init__(args, root, None, backend, profile, case, old, old_entry, new, new_entry, donor)
        self.receipt.pop('native_sha256')
        self.receipt.update(comparison_mode='own_roundtrip', native_invocations=0)
        self.receipt['owned_targets'].pop('native')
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
        if self.receipt['cleanup'].get('candidate') != 'dropped verified owned database':
            if self.own_db.created:
                self.receipt['success'] = False
                self.record()
            return
        try:
            db = self.own_db
            if self.backend == 'postgres':
                self.bind_pg('post-drop-cluster', cleanup=True)
                absent = self.pg('post-drop-absence', 'postgres', f"SELECT count(*) FROM pg_database WHERE datname='{db.name}';", cleanup=True)
            else:
                absent = self.ms('post-drop-absence', f"SET NOCOUNT ON; SELECT count(*) FROM sys.databases WHERE name=N'{db.name}';", cleanup=True)
            SQL.require(absent == '0', 'owned DB absence not confirmed')
            self.receipt['cleanup']['candidate'] = 'dropped; verified absence'
        except Exception as error:
            self.receipt['cleanup']['candidate'] = f'absence not verified; {error}'
            self.receipt['success'] = False
        self.record()

    def canonical_seed(self):
        # Some old authored controls are deliberately accepted by the native
        # compiler but not canonical XML, and the strict native-free SQL
        # source verifier must not silently drop their redundant properties.
        # Export a byte-identical disposable File image with ibcmd-rs itself.
        frozen = self.source / 'applied.1CD'
        identity = self.entry['applied_sha256']
        SQL.require(SQL.fixture.sha(frozen) == identity, 'frozen generated File seed differs')
        rows = self.source / 'applied-rows.json'
        SQL.require(SQL.fixture.sha(rows) == self.entry['readback_sha256'], 'frozen File census differs')
        census = SQL.fixture.security_census(rows)
        empty = ('V8USERS', 'V8USERPWDPLCS', 'V8USERSMATKEYS', '_USERSWORKHISTORY', '_EXTENSIONSINFO', '_EXTENSIONSINFONGS', '_EXTENSIONSRESTRUCT', '_EXTENSIONSRESTRUCTNGS')
        SQL.require(all(census.get(name, {}).get('rows') == 0 for name in empty), 'frozen File seed does not have a complete empty-user/extension census')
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
        else:
            _, stage = SQL.COMMON_FORM_CASES[self.case]
            expected = SQL.common_form.create_source(baseline, edit, stage, self.profile)
            changed = SQL.common_form.source_delta(original, expected)
            paths = SQL.common_form.expected_edit_paths(baseline, stage)
            SQL.require(set(changed) == paths, 'unexpected CommonForm source delta')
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
        else:
            caches = {label: SQL.common_form_caches(snapshot) for label, snapshot in (('before', before), ('applied', applied), ('reversed', reverse))}
            self.receipt['cache_sha256'] = caches
            cache_restored = caches['before'] == caches['reversed']
            self.receipt['reverse_caches_plain_exact'] = cache_restored
            cache_name = SQL.common_form.CACHES['functional_options']
            self.receipt['functional_option_inverse_map_exact'] = SQL.common_form.functional_option_cache_transition(
                SQL.param_plain(before, cache_name), SQL.param_plain(applied, cache_name),
                SQL.common_form.form_owner_ids(baseline) if stage == 'remove' else frozenset())
        frozen = [(self.source, self.entry), (self.target, self.target_entry)]
        if self.donor is not None:
            frozen.append(self.donor)
        self.receipt['frozen_sources_unchanged'] = all(SQL.fixture.tree(folder / 'source') == entry['source'] and SQL.fixture.sha(folder / 'applied.1CD') == entry['applied_sha256'] and SQL.fixture.sha(folder / 'applied-rows.json') == entry['readback_sha256'] for folder, entry in frozen)
        self.receipt['success'] = (rights_witness_ok and (role or self.receipt['functional_option_inverse_map_exact']) and self.receipt['stage_empty'] and not self.receipt['semantic_differences'] and self.receipt['reverse_xml_exact'] and cache_restored and self.receipt['reverse_stage_empty'] and self.receipt['dbnames_exact'] and self.receipt['frozen_sources_unchanged'] and all(self.receipt[k]['catalog_equal'] and not self.receipt[k]['nonservice_tables_changed'] for k in ('applied_delta', 'reverse_delta', 'repeat_delta', 'reverse_stage_delta')) and not self.receipt['repeat_delta']['tables_changed'])
        self.record()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--matrix', required=True, choices=('roles', 'common-forms'))
    parser.add_argument('--controls', type=Path, default=ROLE_CONTROLS)
    parser.add_argument('--backend', choices=('mssql', 'postgres', 'all'), default='all')
    parser.add_argument('--profile', action='append', choices=SQL.fixture.PROFILES)
    parser.add_argument('--case', action='append', choices=sorted(ROLE_CASES | FORM_CASES))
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
    cases = ROLE_CASES if args.matrix == 'roles' else FORM_CASES
    SQL.require(not args.case or set(args.case) <= cases, 'case belongs to a different matrix')
    if args.matrix == 'roles':
        plans = role_plans(args.controls, not args.case or 'rights-edit' in args.case)
    else:
        plans = form_plans()
    selected = [p for p in plans if (not args.profile or p[0] in args.profile) and (not args.case or p[1] in args.case)]
    SQL.require(selected and (not args.case or set(args.case) <= {p[1] for p in selected}), 'no matching frozen fixture cases')
    count = len(selected) * len(backends)
    peak = 2 * SQL.GIB + 512 * SQL.MIB + count * 24 * SQL.MIB
    free = shutil.disk_usage(LAB).free
    print(json.dumps({'mode': 'own_roundtrip', 'native_invocations': 0, 'cases': count, 'reserve_bytes': SQL.RESERVE, 'estimated_peak_bytes': peak, 'free_bytes': free, 'eligible': free >= SQL.RESERVE + peak}, indent=2), flush=True)
    if not args.execute:
        return 0
    SQL.require(args.confirm_owned_targets and free >= SQL.RESERVE + peak, 'disposable target confirmation and SQL reserve required')
    root = LAB / ('own-retained-registry-sql-' + uuid.uuid4().hex)
    root.mkdir()
    index = {'comparison_mode': 'own_roundtrip', 'native_invocations': 0, 'build_info': build, 'binary_sha256': args.binary_sha256.lower(), 'matrix': args.matrix, 'cases': [], 'planned': count, 'complete': False}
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
    index['complete'] = True
    SQL.save(root / 'manifest.json', index)
    print('manifest', root / 'manifest.json', SQL.fixture.sha(root / 'manifest.json'), flush=True)
    return 0 if all(c['success'] for c in index['cases']) else 1


if __name__ == '__main__':
    raise SystemExit(main())
