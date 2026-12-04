"""Own-only retained ScheduledJob SQL controls in the disposable #817 lab.

Dry-run is read-only. All configuration I/O uses exactly the clean, sha-bound
ibcmd-rs binary. The frozen native File data is only a read-only seed donor;
the reviewed own custody helper never calls native configuration executables.
"""

import argparse
import base64
from decimal import Decimal
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time
import uuid
import zlib
from xml.etree import ElementTree

sys.dont_write_bytecode = True
LAB = Path('F:/ibcmd-autonomy-817')
FROZEN = LAB / 'native-existing-scheduledjob-2c906c4f78b8475f9cb1257766687f7a'
FROZEN_HASH = '27cb23fc61f506340d81b507c3046d271edb9f008228a28fdb9aed244c8c190e'
HELPERS = {
    'own-retained-registry-sql.py': 'cfe3762327df4caa2b59dd9ea1dc6323f3b4c635794cd11221007ad7b6de0027',
    'native-retained-registry-sql.py': '0f7ed4f6b52a2f517bd15776986a0a336e227653c2bc68fb562b4b015f854503',
    'native-role-lifecycle.py': '0efea399f10b246a8d1b06bcdb614331c9bc505f2c75aa3309235c202fa3d9ad',
    'native-common-form-lifecycle.py': '5373157176703a1721de1debc2c89b1a714ed170341f976f0e128e28512292a5',
}
PROFILES = ('8.3.27.2214', '8.5.1.1529')
DONOR = 'description-key-multiline'
JOB = 'ScheduledJobs/CovPredefined_true.xml'
SCHEDULE_BODY = 'ScheduledJobs/CovPredefined_true/Ext/Schedule.xml'
FIELDS = ('_id', '_description', '_jobkey', '_metadataid', '_predefined', '_parameters',
          '_username', '_activationcondition', '_use', '_restartcount', '_restartperiod',
          '_restartattemptnumber', '_state', '_starttime', '_finishtime', '_version')


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def sha(path):
    with path.open('rb') as handle:
        return hashlib.file_digest(handle, 'sha256').hexdigest()


def helper(directory):
    directory = directory.resolve(strict=True)
    for name, digest in HELPERS.items():
        path = directory / name
        require(path.is_file() and not path.is_symlink() and
                hashlib.sha256(path.read_bytes().replace(b'\r\n', b'\n')).hexdigest() == digest,
                'reviewed custody helper has drifted')
    spec = importlib.util.spec_from_file_location('own_job_custody', directory / 'own-retained-registry-sql.py')
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def frozen(profile):
    require(sha(FROZEN / 'manifest.json') == FROZEN_HASH, 'frozen ScheduledJob manifest drift')
    manifest = json.loads((FROZEN / 'manifest.json').read_bytes())
    entries = [x for x in manifest['cases'] if x['profile'] == profile and x['case'] == DONOR]
    require(len(entries) == 1 and entries[0]['status'] == 'completed_native_observation', 'missing frozen donor')
    entry = entries[0]
    folder = FROZEN / profile / DONOR
    require(sha(folder / 'before.1CD') == entry['before']['file_sha256'] and
            sha(folder / 'before-rows.json') == entry['before']['rows_sha256'], 'frozen donor differs')
    return folder, entry


def fields(row):
    result = {name.lower(): value for name, value in row.items()}
    require(set(result) == set(FIELDS) and len(row) == len(FIELDS), 'unexpected ScheduledJob row shape')
    return result


def binary(value):
    if isinstance(value, dict):
        return base64.b64decode(value['binary'], validate=True)
    require(isinstance(value, str) and value.startswith('\\x'), 'unexpected bytea representation')
    return bytes.fromhex(value[2:])


def predefined(row):
    return bool_value(fields(row)['_predefined'])


def bool_value(flag):
    if isinstance(flag, bool):
        return flag
    value = binary(flag)
    require(value in (b'\x00', b'\x01'), 'unexpected SQL binary boolean')
    return value == b'\x01'


def numeric(value):
    if isinstance(value, dict):
        value = value['$exact_decimal']
    return Decimal(value)


def rows(snapshot):
    matches = [(name, values) for name, values in snapshot['tables'].items()
               if re.fullmatch(r'_scheduledjobs[0-9]+', name, re.I)]
    require(len(matches) == 1, 'unexpected live ScheduledJob relation census')
    table, values = matches[0]
    for row in values:
        fields(row)
    return table, values


def job_inventory(snapshot, sql):
    result = {}
    for table, values in snapshot['tables'].items():
        if re.fullmatch(r'_scheduledjobs[0-9]+', table, re.I):
            for row in values:
                fields(row)
            result[table] = sorted(map(sql.canonical, values))
    return result


def ledger(snapshot, sql):
    text = sql.param_plain(snapshot, 'dbnames').decode('utf-8-sig')
    compact = re.sub(r'\s+', '', text)
    match = re.fullmatch(r'\{(\d+),\{(\d+)(.*)\}\}', compact)
    require(match is not None, 'invalid DBNames ledger')
    entry = r',\{([0-9a-fA-F-]{36}),"([^"{}]+)",(\d+)\}'
    records = re.findall(entry, match[3])
    require(len(records) == int(match[2]) and not re.sub(entry, '', match[3]), 'incomplete DBNames ledger')
    result = {(str(uuid.UUID(owner)), kind): int(number) for owner, kind, number in records}
    require(len(result) == len(records), 'duplicate DBNames identity')
    return int(match[1]), result


def metadata_identity(path):
    matches = re.findall(rb'<ScheduledJob uuid="([0-9a-fA-F-]{36})">', path.read_bytes())
    require(len(matches) == 1, 'incomplete generated ScheduledJob identity')
    return str(uuid.UUID(matches[0].decode()))


def storage_identity(identity):
    octets = uuid.UUID(identity).bytes
    return octets[8:] + octets[6:8] + octets[4:6] + octets[:4]


def descriptor_defaults(path):
    root=ElementTree.parse(path).getroot()
    matching=[element for element in root.iter() if element.tag.split('}')[-1]=='ScheduledJob']
    require(len(matching)==1,'incomplete ScheduledJob descriptor')
    properties=[element for element in matching[0] if element.tag.split('}')[-1]=='Properties']
    require(len(properties)==1,'incomplete ScheduledJob property census')
    wanted={'Description','Key','Use','RestartCountOnFailure','RestartIntervalOnFailure'}
    found={element.tag.split('}')[-1]:element.text or '' for element in properties[0] if element.tag.split('}')[-1] in wanted}
    require(set(found)==wanted and found['Use'] in ('true','false'),'incomplete ScheduledJob effective defaults')
    return found


def split_brace(text):
    require(text.startswith('{') and text.endswith('}'), 'invalid brace list')
    items, start, depth, quoted, i = [], 1, 0, False, 1
    while i < len(text)-1:
        char = text[i]
        if char == '"':
            if quoted and i + 1 < len(text) and text[i+1] == '"':
                i += 2
                continue
            quoted = not quoted
        elif not quoted:
            if char == '{':
                depth += 1
            elif char == '}':
                depth -= 1
                require(depth >= 0, 'unbalanced brace list')
            elif char == ',' and depth == 0:
                items.append(text[start:i].strip())
                start = i+1
        i += 1
    require(depth == 0 and not quoted, 'incomplete brace list')
    items.append(text[start:-1].strip())
    return items


def schema_generation(snapshot):
    def table(name):
        matches = [rows for key, rows in snapshot['tables'].items() if key.lower() == name]
        require(len(matches) == 1 and len(matches[0]) == 1, 'incomplete physical schema generation')
        return {key.lower():value for key,value in matches[0][0].items()}
    old, current = table('dbschema'), table('schemastorage')
    require(set(old) == {'serializeddata'} and binary(old['serializeddata']) == binary(current['currentschema']), 'published schema and schema storage differ')
    schema = split_brace(binary(old['serializeddata']).decode('utf-8-sig'))
    require(len(schema) == 2 and schema[0] == '0', 'unexpected active DBSchema header')
    relations = split_brace(schema[1])
    require(int(relations[0]) == len(relations)-1, 'DBSchema count differs')
    named = {}
    for relation in relations[1:]:
        fields = split_brace(relation)
        require(fields[0].startswith('"') and fields[0].endswith('"'), 'invalid DBSchema relation name')
        name = fields[0][1:-1].lower()
        require(name not in named, 'duplicate DBSchema relation name')
        named[name] = relation
    del current['currentschema']
    return named, current


def stored_schedule(snapshot, owner):
    config = [rows for key, rows in snapshot['tables'].items() if key.lower() == 'config']
    require(len(config) == 1, 'ambiguous active Config')
    parts = []
    for row in config[0]:
        values = {key.lower(): value for key,value in row.items()}
        if values['filename'].lower() == owner.lower() + '.0':
            parts.append((values['partno'], binary(values['binarydata'])))
    if not parts:
        return None
    parts.sort()
    require([index for index,_ in parts] == list(range(len(parts))), 'incomplete Schedule body parts')
    decoder = zlib.decompressobj(-15)
    plain = decoder.decompress(b''.join(part for _,part in parts)) + decoder.flush()
    require(decoder.eof and not decoder.unused_data and not decoder.unconsumed_tail and plain.startswith(b'\xef\xbb\xbf{'), 'invalid complete Schedule body')
    return plain


def require_activation_matches_body(row, body):
    require(body is not None, 'expected Schedule body missing')
    activation = binary(fields(row)['_activationcondition'])
    payload = b'\xef\xbb\xbf{"#",28193e3e-c6a3-4d30-b4e7-9f8ff23b3931,\r\n' + body[3:] + b'\r\n}'
    require(activation.count(payload) == 1 and activation.endswith(payload + b'\x00'*(len(activation)-activation.index(payload)-len(payload))), 'predefined activation schedule differs from effective body')


def unique(values, want):
    found = [row for row in values if predefined(row) is want]
    require(len(found) == 1, 'unexpected predefined/ordinary runtime cardinality')
    return found[0]


def field_replace(xml, name, value):
    # Preserve the exact readable namespace, EOLs and all unrelated content.
    tag = name.encode('ascii')
    pattern = rb'<' + tag + rb'(?:/>|>.*?</' + tag + rb'>)'
    replacement = b'<' + tag + b'>' + value.encode('ascii') + b'</' + tag + b'>'
    changed, count = re.subn(pattern, lambda _: replacement, xml, flags=re.S)
    require(count == 1, 'ScheduledJob source field absent or ambiguous: ' + name)
    return changed


def case_type(own, definition_membership=False, schedule_body=False):
    sql = own.SQL

    class Case(own.OwnCase):
        def __init__(self, args, root, backend, profile):
            folder, entry = frozen(profile)
            self.frozen_entry = entry
            identity = {'source': {'before.1CD': entry['before']['file_sha256'],
                                   'before-rows.json': entry['before']['rows_sha256']}}
            super().__init__(args, root, backend, (profile, 'scheduled-job', folder, folder, identity, identity, None))

        def seed(self):
            original = self.source / 'before.1CD'
            identity = self.frozen_entry['before']['file_sha256']
            folder = self.run / 'seed-file'
            folder.mkdir()
            copy = folder / '1Cv8.1CD'
            shutil.copyfile(original, copy)
            require(sha(copy) == sha(original) == identity, 'frozen seed copy differs')
            target = self.run / 'own-file-source'
            self.call('own-file-seed-export', [self.args.binary, 'infobase', 'config', 'export',
                      '--db-path=' + str(folder), '--platform=' + self.profile,
                      '--data=' + str(self.run / 'seed-export-data'), target], own=True)
            require(sha(copy) == sha(original) == identity and (target / JOB).is_file(), 'seed export changed donor or lost job')
            if self.args.combined_disable:
                # First publication seeds an enabled instance. The later
                # ordinary→disabled-predefined source pair is independent;
                # the frozen donor and all other source files stay immutable.
                descriptor=target/JOB
                descriptor.write_bytes(field_replace(descriptor.read_bytes(),'Use','true'))
                (target/'ConfigDumpInfo.xml').unlink(missing_ok=True)
            return target

        def tree(self, folder):
            return {name: digest for name, digest in sql.fixture.tree(folder).items() if name != 'ConfigDumpInfo.xml'}

        def equivalent(self, a, b, label):
            delta = sql.differences(a, b)
            self.receipt[label] = delta
            self.record()
            require(delta['catalog_equal'] and not delta['tables_changed'], label + ' changed exact database preimage')

        def apply(self, label, preimage):
            # PG's NOWAIT scope can encounter an unrelated maintenance lock
            # between committed stages. Only a no-stage repeat rejected with
            # the exact lock-conflict code and unchanged full preimage can be
            # retried. Do not obscure a publication failure or kill sessions.
            for attempt in range(3):
                attempt_label = label if attempt == 0 else f'{label}-lock-retry-{attempt}'
                try:
                    return super().apply(attempt_label, preimage)
                except RuntimeError:
                    failure = self.receipt.get('refused_apply', {})
                    stderr = self.run / (attempt_label + '.stderr')
                    transient = (self.backend == 'postgres' and label.endswith('-repeat') and
                                 failure.get('label') == attempt_label and failure.get('unchanged') is True and
                                 stderr.is_file() and 'ERROR 55P03: could not obtain lock on relation' in stderr.read_text(encoding='utf8',errors='replace'))
                    if not transient or attempt == 2:
                        raise
                    self.receipt.setdefault('transient_repeat_lock_retries',[]).append(failure.copy())
                    self.record()
                    time.sleep(1.5)

        def relation(self, snapshot):
            table, values = rows(snapshot)
            require(values, 'initial predefined instance absent')
            actual = {name.lower(): name for name in values[0]}
            require(set(actual) == set(FIELDS), 'runtime relation columns differ')
            identifier = lambda name: ('[' + name + ']') if self.backend == 'mssql' else ('"' + name + '"')
            require(all(re.fullmatch(r'_[A-Za-z0-9]+', name) for name in [table, *actual.values()]), 'invalid measured physical identifier')
            self.job_table = ('dbo.' if self.backend == 'mssql' else 'public.') + identifier(table)
            self.cols = {name: identifier(actual[name]) for name in FIELDS}
            return table, values

        def literal(self, data):
            require(isinstance(data, bytes), 'runtime binary literal must be bytes')
            return '0x' + data.hex() if self.backend == 'mssql' else "decode('" + data.hex() + "','hex')"

        def flag(self, value):
            return self.literal(bytes([value])) if self.backend == 'mssql' else ('TRUE' if value else 'FALSE')

        def write_runtime(self, label, statement):
            db = self.own_db
            self.custody(label + '-custody', db)
            if self.backend == 'mssql':
                self.ms(label, f"USE [{db.name}]; SET NOCOUNT ON; SET XACT_ABORT ON; BEGIN TRANSACTION; {statement}; COMMIT TRANSACTION;")
            else:
                self.pg(label, db.name, f'BEGIN; {statement}; COMMIT;')

        def update(self, label, identity, column, value):
            id_col, target = self.cols['_id'], self.cols[column]
            statement = f'UPDATE {self.job_table} SET {target}={value} WHERE {id_col}={self.literal(identity)}'
            if self.backend == 'mssql':
                statement += "; IF @@ROWCOUNT<>1 THROW 50000,'unexpected runtime test write count',1"
            else:
                statement = "DO $$ BEGIN " + statement + "; IF NOT FOUND THEN RAISE EXCEPTION 'missing runtime test row'; END IF; END $$"
            self.write_runtime(label, statement)

        def customize(self, baseline):
            _, initial = self.relation(baseline)
            require(len(initial) == 1, 'unexpected first runtime census')
            self.initial = unique(initial, True)
            self.original_id = binary(fields(self.initial)['_id'])
            self.ordinary_id = bytes.fromhex('81701234567849ab8cdef01234567890')
            require(self.ordinary_id != self.original_id, 'synthetic instance ID collided')
            c = self.cols
            prefix = 'N' if self.backend == 'mssql' else ''
            expression = f"{c['_description']}={prefix}'User override  ', {c['_jobkey']}={prefix}'user-key ', {c['_username']}={prefix}'Operator', {c['_restartcount']}=13, {c['_restartperiod']}=61"
            statement = f"UPDATE {self.job_table} SET {expression} WHERE {c['_id']}={self.literal(self.original_id)};"
            columns = ','.join(c[name] for name in FIELDS)
            values = ','.join(self.literal(self.ordinary_id) if name == '_id' else
                              self.flag(False) if name == '_predefined' else c[name] for name in FIELDS)
            statement += f" INSERT INTO {self.job_table} ({columns}) SELECT {values} FROM {self.job_table} WHERE {c['_id']}={self.literal(self.original_id)}"
            self.write_runtime('own-customize-runtime-test-rows', statement)
            prepared = self.capture('customized')
            table, observed = rows(prepared)
            require(len(observed) == 2, 'custom runtime census incomplete')
            self.custom = unique(observed, True)
            self.ordinary = unique(observed, False)
            require(binary(fields(self.custom)['_id']) == self.original_id and
                    binary(fields(self.ordinary)['_id']) == self.ordinary_id and
                    fields(self.custom)['_description'] == 'User override  ' and fields(self.custom)['_jobkey'] == 'user-key ',
                    'custom runtime setup failed exact readback')
            delta = sql.differences(baseline, prepared)
            require(delta['catalog_equal'] and delta['tables_changed'] == [table], 'runtime setup changed unrelated state')
            return prepared

        def make_source(self, baseline, label, edited, on, enabled=None):
            target = self.run / (label + '-source')
            shutil.copytree(baseline, target)
            index = target / 'ConfigDumpInfo.xml'
            if index.exists():
                index.unlink()
            path = target / JOB
            xml = path.read_bytes()
            if edited:
                for name, value in [('Description', 'Metadata description'), ('Key', 'metadata-key'),
                                    ('RestartCountOnFailure', '9'), ('RestartIntervalOnFailure', '50')]:
                    xml = field_replace(xml, name, value)
            xml = field_replace(xml, 'Predefined', 'true' if on else 'false')
            if enabled is not None:
                xml=field_replace(xml,'Use','true' if enabled else 'false')
            path.write_bytes(xml)
            return target

        def check_negative_preimages(self, staged):
            before = fields(self.custom)
            challenges = [('_metadataid', self.literal(bytes([0x77]) * 16), self.literal(binary(before['_metadataid'])), 'ScheduledJob runtime record belongs to a different metadata identity'),
                          ('_activationcondition', self.literal(b'\x01\x02\x03'), self.literal(binary(before['_activationcondition'])), 'container is too short'),
                          ('_predefined', self.flag(False), self.flag(True), 'ScheduledJob predefined-instance census differs')]
            for number, (column, bad, good, expected) in enumerate(challenges):
                label = 'negative-' + str(number)
                self.update(label + '-corrupt', self.original_id, column, bad)
                pre = self.capture(label + '-preimage')
                result = self.config(label + '-apply', self.own_db, 'config', 'apply', '--dynamic=disable', '--force', accepted=None)
                require(result.returncode != 0 and expected in result.stderr.decode('utf8', 'replace'), 'malformed runtime preimage was not refused for the expected reason')
                self.equivalent(pre, self.capture(label + '-refused'), label + '-unchanged')
                self.update(label + '-restore', self.original_id, column, good)
                self.equivalent(staged, self.capture(label + '-restored'), label + '-source-restored')

        def apply_stage(self, label, staged, *, membership=False):
            db = self.own_db
            extra = []
            backup = None
            if self.backend == 'mssql':
                self.custody(label + '-rehearsal-custody', db)
                rehearsal = self.call(label + '-rehearse', [self.args.binary, 'mssql-config-apply',
                          '--platform-profile=platform-' + self.profile, '--server=localhost',
                          '--database=' + db.name, '--allow-non-lab', '--rehearse',
                          '--recovery-dir=' + str(self.run / (label+'-rehearsal-recovery'))], own=True, accepted=None)
                self.equivalent(staged, self.capture(label + '-rehearsed'), label + '-rollback')
                require(rehearsal.returncode == 0, label + ' rehearsal refused unchanged; inspect local receipt')
                if membership:
                    backup = db.directory / (label + '.bak')
                    require(not backup.exists(), 'backup path already exists')
                    extra = ['--recovery-backup=' + str(backup)]
            recovery_root = self.run / 'candidate-data' / 'config-apply-recovery'
            previous = set(recovery_root.iterdir()) if recovery_root.is_dir() else set()
            result = self.config(label + '-apply', db, 'config', 'apply', '--dynamic=disable', '--force', *extra, accepted=None)
            if result.returncode:
                self.equivalent(staged, self.capture(label + '-refused'), label + '-refusal')
                raise RuntimeError(label + ' refused unchanged; inspect local receipt')
            applied = self.capture(label + '-applied')
            require(sql.stage_empty(applied), 'stage not consumed')
            if backup is not None:
                # A complete backup is produced by the candidate. Recovery
                # is restricted to this exact owned DB and its original files.
                require(backup.is_file() and backup.resolve(strict=True).parent == db.directory.resolve(strict=True), 'backup outside owned DB directory')
                self.receipt[label + '-backup-sha256'] = sha(backup)
                self.custody(label + '-restore-custody', db)
                q = str(backup).replace("'", "''")
                self.ms(label + '-verify-backup', f"RESTORE VERIFYONLY FROM DISK=N'{q}';")
                require(self.ms(label + '-restore-no-clients', f"SET NOCOUNT ON; SELECT COUNT_BIG(*) FROM sys.dm_exec_sessions WHERE database_id=DB_ID(N'{db.name}');") == '0', 'owned restore target still has clients')
                self.ms(label + '-restore', f"RESTORE DATABASE [{db.name}] FROM DISK=N'{q}' WITH REPLACE, RECOVERY;")
                self.equivalent(staged, self.capture(label + '-restored-backup'), label + '-backup-rollback')
                self.config(label + '-reapply', db, 'config', 'apply', '--dynamic=disable', '--force', '--i-have-a-backup')
                reapplied = self.capture(label + '-reapplied')
                require(job_inventory(reapplied, sql) == job_inventory(applied, sql), 'replayed runtime identity/value differs')
                if self.args.definition_membership or self.args.schedule_body:
                    require(reapplied['catalog']==applied['catalog'] and schema_generation(reapplied)==schema_generation(applied) and own.dbnames(reapplied)==own.dbnames(applied) and sql.registry_plain(reapplied)==sql.registry_plain(applied),'MSSQL reapply changed physical/registry/allocation postimage')
                if self.args.schedule_body:
                    require(stored_schedule(reapplied,self.schedule_owner)==stored_schedule(applied,self.schedule_owner),'MSSQL reapply changed stored Schedule asset')
                applied = reapplied
            elif self.backend == 'postgres':
                created = set(recovery_root.iterdir()) - previous
                require(len(created) == 1, 'ambiguous retained recovery artifact')
                artifact = created.pop().resolve(strict=True)
                require(artifact.parent == recovery_root.resolve(strict=True) and (artifact/'manifest.json').is_file(), 'recovery artifact outside owned root')
                self.receipt[label + '-recovery-sha256'] = sha(artifact/'manifest.json')
                self.custody(label + '-recover-custody', db)
                self.call(label + '-recover', [self.args.binary, 'postgres-config-recover', artifact,
                          '--db-server=127.0.0.1:' + sql.PG_PORT, '--db-name=' + db.name, '--db-user=postgres'], own=True)
                self.equivalent(staged, self.capture(label + '-recovered'), label + '-recovery-exact')
                self.config(label + '-reapply', db, 'config', 'apply', '--dynamic=disable', '--force')
                reapplied = self.capture(label + '-reapplied')
                require(job_inventory(reapplied, sql) == job_inventory(applied, sql), 'PG replan changed runtime value/identity')
                if self.args.definition_membership or self.args.schedule_body:
                    require(reapplied['catalog']==applied['catalog'] and schema_generation(reapplied)==schema_generation(applied) and own.dbnames(reapplied)==own.dbnames(applied) and sql.registry_plain(reapplied)==sql.registry_plain(applied),'PG reapply changed physical/registry/allocation postimage')
                if self.args.schedule_body:
                    require(stored_schedule(reapplied,self.schedule_owner)==stored_schedule(applied,self.schedule_owner),'PG reapply changed stored Schedule asset')
                applied = reapplied
            return applied

        def run_case(self):
            db = self.own_db
            seed = self.seed()
            self.create(db)
            # Custody pre-creates the transport database, with explicit F
            # files for MSSQL. Do not permit the initializer to silently
            # fall back to the server-default data/log volume if it vanishes.
            self.config('own-create', db, 'create', '--locale=en_US')
            self.import_source('baseline-import', seed)
            self.apply('baseline-apply', self.capture('baseline-staged'))
            baseline = self.capture('baseline')
            source = self.run / 'baseline-export'
            self.export('baseline-export', source)
            original = self.tree(source)
            old_registry = sql.registry_plain(baseline)
            current = self.customize(baseline)
            custom_rows = sorted(map(sql.canonical, rows(current)[1]))
            self.receipt['lifecycle'] = []
            self.receipt['combined_disable'] = self.args.combined_disable
            for label, edit, on in [('defaults', True, True), ('off', True, False), ('on', True, True), ('inverse-defaults', False, True)]:
                enabled = label not in ('on','inverse-defaults') if self.args.combined_disable else None
                target = self.make_source(source, label, edit, on, enabled)
                expected = self.tree(target)
                require({name for name in original.keys() | expected.keys() if original.get(name) != expected.get(name)} <= {JOB}, 'source edit changed unrelated paths')
                self.import_source(label + '-import', target)
                staged = self.capture(label + '-staged')
                self.stage_change(label + '-source-stage', current, staged)
                if label == 'defaults':
                    self.check_negative_preimages(staged)
                applied = self.apply_stage(label, staged, membership=label in ('off', 'on'))
                delta = sql.differences(current, applied)
                table, actual = rows(applied)
                expected_tables = [table] if label in ('off', 'on') else []
                require(delta['catalog_equal'] and delta['nonservice_tables_changed'] == expected_tables and
                        own.dbnames(baseline) == own.dbnames(applied) and sql.registry_plain(applied) == old_registry,
                        'publication changed unrelated schema/runtime/cache allocation')
                require(self.ordinary in actual, 'ordinary customized runtime row changed')
                if label == 'defaults':
                    require(sorted(map(sql.canonical, actual)) == custom_rows, 'retained runtime values changed')
                elif label == 'off':
                    require(actual == [self.ordinary], 'predefined-off removed more or less than designated instance')
                elif label == 'on':
                    new = unique(actual, True)
                    value = fields(new)
                    require(len(actual) == 2 and binary(value['_id']) not in (self.ordinary_id, self.original_id) and
                            value['_description'] == 'Metadata description' and value['_jobkey'] == 'metadata-key' and
                            numeric(value['_restartcount']) == 9 and numeric(value['_restartperiod']) == 50 and
                            binary(value['_metadataid']) == binary(fields(self.initial)['_metadataid']) and
                            binary(value['_activationcondition']) == binary(fields(self.initial)['_activationcondition']),
                            'predefined seed does not bind the exact effective defaults')
                    if self.args.combined_disable:
                        require(not bool_value(value['_use']) and bool_value(fields(self.ordinary)['_use']), 'combined disable changed existing ordinary Use or seeded enabled instance')
                    self.new_runtime = sorted(map(sql.canonical, actual))
                else:
                    require(sorted(map(sql.canonical, actual)) == self.new_runtime, 'inverse metadata defaults changed runtime values')
                exported = self.run / (label + '-export')
                self.export(label + '-export', exported)
                actual_tree = self.tree(exported)
                require(actual_tree == expected, 'own applied SQL XML export differs from edited source')
                self.apply(label + '-repeat', applied)
                repeat = self.capture(label + '-repeated')
                self.equivalent(applied, repeat, label + '-repeat-exact')
                self.receipt['lifecycle'].append({'stage': label, 'delta': delta, 'runtime_rows': len(actual), 'source_exact': True, 'repeat_exact': True})
                self.record()
                current = repeat
            expected_inverse=dict(original)
            if self.args.combined_disable:
                expected_inverse[JOB]=hashlib.sha256(field_replace((source/JOB).read_bytes(),'Use','false')).hexdigest()
            require(self.tree(self.run / 'inverse-defaults-export') == expected_inverse, 'inverse source differs')
            frozen(self.profile)
            self.receipt['success'] = True
            self.record()

    class Membership(Case):
        ordinary_name = 'CovTemplate'
        first_name = 'CovPredefined_true'

        def membership_tree(self, source, target, name, descriptor):
            shutil.copytree(source, target)
            (target / 'ConfigDumpInfo.xml').unlink(missing_ok=True)
            config = target / 'Configuration.xml'
            path = target / 'ScheduledJobs' / (name + '.xml')
            raw = config.read_bytes()
            child = b'<ScheduledJob>' + name.encode() + b'</ScheduledJob>'
            if descriptor is None:
                require(raw.count(child) == 1 and path.is_file(), 'source ScheduledJob member absent')
                # Preserve canonical source whitespace around all other children.
                raw, n = re.subn(rb'(?m)^\t+?' + re.escape(child) + rb'\r?\n', b'', raw)
                require(n == 1, 'unexpected ScheduledJob child formatting')
                path.unlink()
                if not any(path.parent.iterdir()):
                    path.parent.rmdir()
            else:
                require(raw.count(child) == 0 and not path.exists(), 'defined ScheduledJob member collision')
                newline = b'\r\n' if b'\r\n' in raw else b'\n'
                suffix = b'\t\t</ChildObjects>'
                require(raw.count(suffix) == 1, 'unexpected child summary formatting')
                raw = raw.replace(suffix, b'\t\t\t' + child + newline + suffix)
                path.parent.mkdir(exist_ok=True)
                path.write_bytes(descriptor)
            config.write_bytes(raw)

        def canonical(self, label, source):
            archive = self.run / (label + '.cf')
            target = self.run / (label + '-canonical')
            self.call(label + '-bootstrap', [self.args.binary, 'cf', 'bootstrap', '--base-free',
                      '--platform=' + self.profile, source, archive], own=True)
            self.call(label + '-canonical-export', [self.args.binary, 'cf', 'export',
                      '--platform=' + self.profile, archive, target], own=True)
            return target

        def relation_name(self, snapshot, owner):
            _, entries = ledger(snapshot, sql)
            number = entries.get((owner, 'ScheduledJobs'))
            require(number is not None, 'owner allocation missing')
            relation = '_scheduledjobs' + str(number)
            matching = [table for table in job_inventory(snapshot, sql) if table.lower() == relation]
            require(len(matching) <= 1, 'duplicate physical ScheduledJob relation')
            return matching[0] if matching else None

        def verify_membership(self, before, after, *, owner, added, seeded, allocation_new):
            old_max, old = ledger(before, sql)
            new_max, new = ledger(after, sql)
            require(all(new.get(key) == value for key, value in old.items()), 'existing DBNames allocation changed')
            change = new.keys() - old.keys()
            if allocation_new:
                require((owner, 'ScheduledJobs') in change and change <= {(owner, 'ScheduledJobs'), ('00000000-0000-0000-0000-000000000000', 'Consts')}, 'unexpected new DBNames identities')
                require(sorted(new[key] for key in change) == list(range(old_max + 1, old_max + len(change) + 1)) and new_max == old_max + len(change), 'nonmonotonic ScheduledJob allocation')
            else:
                require(not change and new_max == old_max and own.dbnames(before) == own.dbnames(after), 'retained allocation ledger changed')
            old_jobs, new_jobs = job_inventory(before, sql), job_inventory(after, sql)
            named = self.relation_name(after if added else before, owner)
            require(named is not None and (named in new_jobs) == added and (named in old_jobs) != added, 'physical membership differs')
            require({name: value for name, value in old_jobs.items() if name != named} ==
                    {name: value for name, value in new_jobs.items() if name != named}, 'unrelated runtime inventory changed')
            delta = sql.differences(before, after)
            require({name.lower() for name in delta['nonservice_tables_changed']} == {named.lower(), 'dbschema', 'schemastorage'}, 'unrelated application data changed')
            old_schema, old_storage = schema_generation(before)
            new_schema, new_storage = schema_generation(after)
            logical = named[1:].lower()
            require((logical in new_schema) == added and (logical in old_schema) != added and
                    {key:value for key,value in old_schema.items() if key != logical} ==
                    {key:value for key,value in new_schema.items() if key != logical} and old_storage == new_storage, 'unrelated published schema changed')
            def relation_of(row):
                candidates = [row[key] for key in ('table','table_name','tablename') if key in row]
                require(len(candidates) == 1, 'unrecognized catalog row shape')
                return candidates[0].lower()
            def unrelated(catalog):
                return {kind: [row for row in records if relation_of(row) != named.lower()]
                        for kind, records in catalog.items()}
            require(unrelated(before['catalog']) == unrelated(after['catalog']), 'unrelated physical schema changed')
            if added:
                table_fields = split_brace(split_brace(new_schema[logical])[4])
                require(int(table_fields[0]) == len(FIELDS) and
                        {'_' + split_brace(value)[0][1:-1].lower() for value in table_fields[1:]} == set(FIELDS), 'published job schema field census differs')
                physical_columns = [row for row in after['catalog']['columns'] if relation_of(row) == named.lower()]
                require(len(physical_columns) == len(FIELDS) and
                        {row.get('column',row.get('column_name')).lower() for row in physical_columns} == set(FIELDS), 'physical job column census differs')
                indexes = [row for row in after['catalog']['indexes'] if relation_of(row)==named.lower()]
                require(len(indexes)==1, 'physical job index census differs')
                if self.backend=='mssql':
                    index = indexes[0]
                    require(index['column'].lower()=='_id' and index['unique'] is True and index['kind']=='CLUSTERED' and not index['included'] and not index['descending'] and index['key_ordinal']==1, 'MSSQL job identity index differs')
                else:
                    index = indexes[0]
                    expected = f'CREATE UNIQUE INDEX {named.lower()}_1 ON public.{named.lower()} USING btree (_id)'
                    require(index['indexdef'].lower()==expected.lower(), 'PG job identity index differs')
                values = after['tables'][named]
                require(len(values) == int(seeded), 'wrong first runtime instance census')
                if seeded:
                    row = fields(values[0])
                    require(predefined(values[0]) and binary(row['_metadataid']) == storage_identity(owner), 'new predefined row owner differs')
                    effective=self.expected_seed_defaults
                    require(row['_description']==effective['Description'] and row['_jobkey']==effective['Key'] and bool_value(row['_use'])==(effective['Use']=='true') and numeric(row['_restartcount'])==int(effective['RestartCountOnFailure']) and numeric(row['_restartperiod'])==int(effective['RestartIntervalOnFailure']), 'new predefined row defaults differ')
                    identity=binary(row['_id'])
                    require(identity not in self.predefined_ids,'reintroduced definition reused retired runtime instance')
                    self.predefined_ids.add(identity)
            registry_before = sql.registry_plain(before).lower()
            registry_after = sql.registry_plain(after).lower()
            identity = owner.encode()
            require((identity in registry_after) == added and (identity in registry_before) != added, 'registry membership differs')
            return named, delta

        def fill_ordinary(self, snapshot, first, ordinary):
            table = self.relation_name(snapshot, first)
            target = self.relation_name(snapshot, ordinary)
            require(table is not None and target is not None and not snapshot['tables'][target], 'ordinary setup census differs')
            self.relation({'tables': {table:snapshot['tables'][table]}})
            identifier = lambda name: ('[' + name + ']') if self.backend == 'mssql' else ('"' + name + '"')
            require(re.fullmatch(r'_[A-Za-z0-9]+', target), 'invalid ordinary relation identifier')
            qualified = ('dbo.' if self.backend == 'mssql' else 'public.') + identifier(target)
            columns = ','.join(self.cols[name] for name in FIELDS)
            values = ','.join(self.literal(bytes.fromhex('81781234567849ab8cdef01234567890')) if name == '_id' else
                              self.literal(storage_identity(ordinary)) if name == '_metadataid' else
                              self.flag(False) if name == '_predefined' else self.cols[name] for name in FIELDS)
            self.write_runtime('populate-unrelated-ordinary', f'INSERT INTO {qualified} ({columns}) SELECT {values} FROM {self.job_table}')
            prepared = self.capture('ordinary-populated')
            delta = sql.differences(snapshot, prepared)
            require(delta['catalog_equal'] and delta['tables_changed'] == [target] and len(prepared['tables'][target]) == 1 and not predefined(prepared['tables'][target][0]), 'ordinary fixture write not exact')
            return prepared

        def reject_wrong_retained_owner(self, staged, ordinary):
            table = self.relation_name(staged, ordinary)
            values = staged['tables'][table]
            require(len(values) == 1 and not predefined(values[0]), 'retained ordinary instance missing')
            self.relation({'tables': {table:values}})
            row = fields(values[0])
            identity = binary(row['_id'])
            self.update('negative-retained-owner-corrupt', identity, '_metadataid', self.literal(bytes([0x77])*16))
            failed = self.capture('negative-retained-owner-before')
            result = self.config('negative-retained-owner-apply', self.own_db, 'config', 'apply', '--dynamic=disable', '--force', accepted=None)
            require(result.returncode != 0 and 'ScheduledJob runtime record belongs to a different metadata identity' in result.stderr.decode('utf8','replace'), 'retained wrong owner not explicitly refused')
            self.equivalent(failed, self.capture('negative-retained-owner-refused'), 'negative-retained-owner-exact')
            self.update('negative-retained-owner-restore', identity, '_metadataid', self.literal(binary(row['_metadataid'])))
            self.equivalent(staged, self.capture('negative-retained-owner-restored'), 'negative-retained-owner-restored-exact')

        def reject_unrepresented_pg_catalog(self, staged, dropped):
            table = self.relation_name(staged, dropped)
            require(table is not None and re.fullmatch(r'_scheduledjobs[0-9]+', table, re.I), 'unbound negative catalog relation')
            db = self.own_db
            relation = 'public."' + table + '"'
            def comment(label, value):
                self.custody(label+'-custody', db)
                self.pg(label, db.name, f'COMMENT ON TABLE {relation} IS {value};')
            def read_comment(label):
                self.custody(label+'-custody', db)
                return self.pg(label, db.name, f"SELECT coalesce(obj_description('{relation}'::regclass),'')")
            require(not read_comment('negative-catalog-original'), 'generated catalog comment already present')
            comment('negative-catalog-customize', "'Synthetic retained job DDL proof'")
            before = self.capture('negative-catalog-before')
            result = self.config('negative-catalog-apply', db, 'config', 'apply', '--dynamic=disable', '--force', accepted=None)
            require(result.returncode != 0 and 'unrepresented PostgreSQL physical properties' in result.stderr.decode('utf8','replace'), 'unrepresented dropped relation catalog was not explicitly refused')
            require(read_comment('negative-catalog-readback') == 'Synthetic retained job DDL proof', 'catalog refusal lost the old comment')
            self.equivalent(before, self.capture('negative-catalog-refused'), 'negative-catalog-exact')
            comment('negative-catalog-restore', 'NULL')
            require(not read_comment('negative-catalog-restored-readback'), 'catalog test setup not restored')
            self.equivalent(staged, self.capture('negative-catalog-restored'), 'negative-catalog-restored-exact')

        def run_case(self):
            db = self.own_db
            donor = self.seed()
            first_path = donor / JOB
            first = metadata_identity(first_path)
            self.expected_seed_defaults=descriptor_defaults(first_path)
            self.predefined_ids=set()
            fixture = (Path(__file__).resolve().parents[1] / 'tests' / 'fixtures' / '1c-fixtures' / 'coverage' /
                       self.profile / 'combined' / 'native' / 'ScheduledJobs' / (self.ordinary_name + '.xml'))
            ordinary = metadata_identity(fixture)
            require(first != ordinary, 'generated owner collision')
            seed = self.run / 'job-free-source'
            self.membership_tree(donor, seed, self.first_name, None)
            seed = self.canonical('job-free', seed)
            self.create(db)
            self.config('own-create', db, 'create', '--locale=en_US')
            self.import_source('baseline-import', seed)
            self.apply('baseline-apply', self.capture('baseline-staged'))
            current = self.capture('baseline')
            require(not job_inventory(current, sql), 'job-free seed contains runtime relation')
            source = self.run / 'baseline-export'
            self.export('baseline-export', source)
            self.receipt['lifecycle'] = []
            for label, name, owner, body, new, seed_row in [
                ('first-add', self.first_name, first, first_path.read_bytes(), True, True),
                ('ordinary-add', self.ordinary_name, ordinary, fixture.read_bytes(), True, False),
                ('populated-drop', self.first_name, first, None, False, False),
                ('same-owner-readd', self.first_name, first, first_path.read_bytes(), False, True),
                ('ordinary-drop', self.ordinary_name, ordinary, None, False, False),
                ('last-drop', self.first_name, first, None, False, False),
            ]:
                target = self.run / (label + '-source')
                self.membership_tree(source, target, name, body)
                target = self.canonical(label, target)
                self.import_source(label + '-import', target)
                staged = self.capture(label + '-staged')
                self.stage_change(label + '-source-stage', current, staged)
                if label == 'populated-drop':
                    self.reject_wrong_retained_owner(staged, ordinary)
                    if self.backend == 'postgres':
                        self.reject_unrepresented_pg_catalog(staged, first)
                applied = self.apply_stage(label, staged, membership=True)
                relation, delta = self.verify_membership(current, applied, owner=owner, added=body is not None, seeded=seed_row, allocation_new=new)
                source = self.run / (label + '-export')
                self.export(label + '-export', source)
                require(self.tree(source) == self.tree(target), 'published source differs from own canonical source')
                self.apply(label + '-repeat', applied)
                repeat = self.capture(label + '-repeated')
                self.equivalent(applied, repeat, label + '-repeat-exact')
                current = self.fill_ordinary(repeat, first, ordinary) if label == 'ordinary-add' else repeat
                self.receipt['lifecycle'].append({'stage':label, 'physical':relation, 'source_exact':True, 'repeat_exact':True, 'delta':delta})
                self.record()
            require(not job_inventory(current, sql) and self.tree(source) == self.tree(seed), 'inverse definition membership differs')
            frozen(self.profile)
            self.receipt['success'] = True
            self.record()

    class Schedule(Membership):
        def body_xml(self, period):
            return f'''<?xml version="1.0" encoding="UTF-8"?>
<JobSchedule xmlns="http://v8.1c.ru/8.3/xcf/extrnprops" xmlns:ent="http://v8.1c.ru/8.1/data/enterprise" version="2.20">
  <Schedule BeginDate="0001-01-01" EndDate="0001-01-01" BeginTime="08:00:00" EndTime="17:00:00" CompletionTime="00:00:00" CompletionInterval="0" RepeatPeriodInDay="{period}" RepeatPause="0" WeekDayInMonth="0" DayInMonth="-1" WeeksPeriod="1" DaysRepeatPeriod="0">
    <ent:WeekDays>6 7</ent:WeekDays><ent:Months>1 12</ent:Months>
    <ent:DetailedDailySchedules BeginDate="0001-01-01" EndDate="0001-01-01" BeginTime="10:00:00" EndTime="12:00:00" CompletionTime="00:00:00" CompletionInterval="0" RepeatPeriodInDay="30" RepeatPause="0" WeekDayInMonth="0" DayInMonth="0" WeeksPeriod="1" DaysRepeatPeriod="0"/>
  </Schedule>
</JobSchedule>'''.encode()

        def run_case(self):
            db = self.own_db
            donor = self.seed()
            owner = metadata_identity(donor/JOB)
            self.schedule_owner=owner
            seed = self.run/'body-initial-source'
            shutil.copytree(donor, seed)
            (seed/'ConfigDumpInfo.xml').unlink(missing_ok=True)
            path = seed/SCHEDULE_BODY
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(self.body_xml(60))
            seed = self.canonical('body-initial', seed)
            self.create(db)
            self.config('own-create', db, 'create', '--locale=en_US')
            self.import_source('baseline-import', seed)
            self.apply('baseline-apply', self.capture('baseline-staged'))
            baseline = self.capture('baseline')
            require_activation_matches_body(unique(rows(baseline)[1], True), stored_schedule(baseline, owner))
            source = self.run/'baseline-export'
            self.export('baseline-export', source)
            require(self.tree(source) == self.tree(seed), 'initial Schedule source export differs')
            current = self.customize(baseline)
            original_rows = sorted(map(sql.canonical, rows(current)[1]))
            self.receipt['lifecycle'] = []
            for label, period, toggle in [('replace-body',120,None),('remove-body',None,None),('readd-body',180,None),('off',180,False),('on',180,True)]:
                target = self.run/(label+'-source')
                shutil.copytree(source,target)
                (target/'ConfigDumpInfo.xml').unlink(missing_ok=True)
                path = target/SCHEDULE_BODY
                if period is None:
                    path.unlink()
                else:
                    path.parent.mkdir(parents=True,exist_ok=True)
                    path.write_bytes(self.body_xml(period))
                if toggle is not None:
                    descriptor=target/JOB
                    descriptor.write_bytes(field_replace(descriptor.read_bytes(),'Predefined','true' if toggle else 'false'))
                target=self.canonical(label,target)
                self.import_source(label+'-import',target)
                staged=self.capture(label+'-staged')
                self.stage_change(label+'-source-stage',current,staged)
                if label=='replace-body':
                    bad=self.literal(b'\x01\x02\x03')
                    good=self.literal(binary(fields(self.custom)['_activationcondition']))
                    self.update('negative-activation-corrupt',self.original_id,'_activationcondition',bad)
                    before=self.capture('negative-activation-before')
                    result=self.config('negative-activation-apply',db,'config','apply','--dynamic=disable','--force',accepted=None)
                    require(result.returncode != 0 and 'container is too short' in result.stderr.decode('utf8','replace'),'malformed activation refusal missing')
                    self.equivalent(before,self.capture('negative-activation-refused'),'negative-activation-exact')
                    self.update('negative-activation-restore',self.original_id,'_activationcondition',good)
                    self.equivalent(staged,self.capture('negative-activation-restored'),'negative-activation-restored-exact')
                # Even metadata-only Schedule changes have a disposable full
                # backup/restore witness in SQL Server; PG always verifies
                # the actual staged journal before deterministic replay.
                applied=self.apply_stage(label,staged,membership=True)
                table,instance_rows=rows(applied)
                delta=sql.differences(current,applied)
                require(delta['catalog_equal'] and delta['nonservice_tables_changed']==([table] if toggle is not None else []) and own.dbnames(applied)==own.dbnames(baseline) and sql.registry_plain(applied)==sql.registry_plain(baseline),'Schedule publication changed unrelated schema/data/allocation')
                body=stored_schedule(applied,owner)
                require((body is not None)==(period is not None),'Schedule body physical membership differs')
                if toggle is None:
                    require(sorted(map(sql.canonical,instance_rows))==original_rows,'retained Schedule rewrote independent runtime state')
                elif toggle is False:
                    require(instance_rows==[self.ordinary],'predefined-off changed ordinary instance')
                else:
                    require(len(instance_rows)==2 and self.ordinary in instance_rows,'predefined-on changed unrelated runtime state')
                    inserted=unique(instance_rows,True)
                    require(binary(fields(inserted)['_id'])!=self.original_id,'new predefined reused retired instance')
                    require_activation_matches_body(inserted,body)
                source=self.run/(label+'-export')
                self.export(label+'-export',source)
                require(self.tree(source)==self.tree(target),'Schedule body own source roundtrip differs')
                self.apply(label+'-repeat',applied)
                repeat=self.capture(label+'-repeated')
                self.equivalent(applied,repeat,label+'-repeat-exact')
                self.receipt['lifecycle'].append({'stage':label,'source_exact':True,'repeat_exact':True,'delta':delta,'body_sha256':None if body is None else hashlib.sha256(body).hexdigest()})
                self.record()
                current=repeat
            frozen(self.profile)
            self.receipt['success']=True
            self.record()

    return Membership if definition_membership else Schedule if schedule_body else Case


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--custody-dir', type=Path, default=Path(__file__).parent)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--binary-sha256', required=True)
    parser.add_argument('--commit', required=True)
    parser.add_argument('--backend', required=True, choices=('mssql', 'postgres'))
    parser.add_argument('--profile', required=True, choices=PROFILES)
    parser.add_argument('--combined-disable', action='store_true', help='test measured Use true->false with Predefined false->true; inverse only metadata defaults')
    parser.add_argument('--definition-membership', action='store_true', help='test physical definition add/drop and retained allocation')
    parser.add_argument('--schedule-body', action='store_true', help='test retained Schedule add/replace/remove and effective seed')
    parser.add_argument('--sqlcmd', type=Path, default=shutil.which('sqlcmd'))
    parser.add_argument('--execute', action='store_true')
    parser.add_argument('--confirm-owned-targets', action='store_true')
    args = parser.parse_args()
    require(sum((args.combined_disable,args.definition_membership,args.schedule_body)) <= 1, 'choose a single lifecycle')
    own = helper(args.custody_dir)
    sql = own.SQL
    require(os.name == 'nt' and LAB.resolve(strict=True).drive.upper() == 'F:', 'owned F lab required')
    args.binary = args.binary.resolve(strict=True)
    require(args.binary.name.lower().startswith('ibcmd-rs') and args.binary.suffix.lower() == '.exe' and
            sha(args.binary) == args.binary_sha256.lower(), 'sealed candidate binary required')
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_'))}
    env['PATH'] = ''
    build = json.loads(subprocess.check_output([str(args.binary), 'build-info'], timeout=30, env=env))
    require(build.get('commit') == args.commit and build.get('dirty') is False, 'candidate build-info differs')
    frozen(args.profile)
    if args.backend == 'mssql':
        require(args.sqlcmd is not None and args.sqlcmd.is_file() and sql.PS.is_file(), 'MSSQL custody tools unavailable')
        args.sqlcmd = args.sqlcmd.resolve(strict=True)
        for name, digest in sql.SQL_HELPERS.items():
            require(sha(LAB / name) == digest, 'SQL helper drift')
    else:
        args.sqlcmd = None
        require(sql.PG.is_file() and sql.PG_ROOT.resolve(strict=True).is_relative_to(LAB.resolve()), 'owned PG cluster unavailable')
    free = shutil.disk_usage(LAB).free
    peak = 4 * sql.GIB
    print(json.dumps({'native_invocations': 0, 'backend': args.backend, 'profile': args.profile,
                      'reserve_bytes': sql.RESERVE, 'peak_allowance': peak, 'free_bytes': free,
                      'eligible': free >= sql.RESERVE + peak}), flush=True)
    if not args.execute:
        return 0
    require(args.confirm_owned_targets and free >= sql.RESERVE + peak, 'owned targets and reserve required')
    args.native27 = args.native85 = args.binary
    root = LAB / ('own-scheduled-job-sql-' + uuid.uuid4().hex)
    root.mkdir()
    print(root, flush=True)
    index = {'native_invocations': 0, 'build_info': build, 'binary_sha256': args.binary_sha256.lower(),
             'script_sha256': sha(Path(__file__)), 'backend': args.backend, 'profile': args.profile, 'combined_disable': args.combined_disable,
             'definition_membership': args.definition_membership, 'schedule_body': args.schedule_body, 'complete': False}
    sql.save(root / 'manifest.json', index)
    case = case_type(own, args.definition_membership, args.schedule_body)(args, root, args.backend, args.profile)
    try:
        case.run_case()
    except Exception as error:
        case.receipt.update(error=str(error), success=False)
        case.record()
    finally:
        case.cleanup()
    index.update(complete=True, success=case.receipt.get('success', False), cleanup=case.receipt['cleanup'],
                 receipt_sha256=sha(case.run/'manifest.json'), error=case.receipt.get('error'))
    sql.save(root/'manifest.json', index)
    print('manifest', root/'manifest.json', sha(root/'manifest.json'), flush=True)
    return 0 if index['success'] else 1


if __name__ == '__main__':
    raise SystemExit(main())
