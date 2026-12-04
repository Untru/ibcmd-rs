"""Compact own-only SQL FunctionalOption membership/Location lifecycle.

One generated configuration and one disposable DB per backend/profile;
reuse the existing strict SQL custody, executable, census and cleanup guards.
There is no native source I/O, frozen application base or external data source.
"""
import argparse
import base64
import importlib.util
import json
import os
import re
import shutil
import subprocess
import uuid
from pathlib import Path


def load(name, filename):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(filename))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


RUNNER = load('own_registry_custody', 'own-retained-registry-sql.py')
FO = load('generated_fo_source', 'own-functional-option-file.py')
SQL, LAB = RUNNER.SQL, RUNNER.LAB
REGISTER = 'InformationRegisters/CovNetworkOptions.xml'
LOCATION = 'InformationRegister.CovNetworkOptions.Resource.Enabled'
OPTION = FO.FO
SECOND_OPTION = 'FunctionalOptions/CovPrivilegedGetMode_false_FO.xml'
FIRST_MEMBER = b'<FunctionalOption>CovTemplate_FO</FunctionalOption>'
SECOND_MEMBER = b'<FunctionalOption>CovPrivilegedGetMode_false_FO</FunctionalOption>'


def generated_source(profile, root):
    authored = root / 'authored'
    FO.generate_source(profile, authored)
    # Start without FunctionalOptions, with both unchanged physical stores.
    seed = root / 'seed'
    seed.mkdir()
    for file in authored.rglob('*'):
        if not file.is_file() or file.relative_to(authored).as_posix() == OPTION:
            continue
        dest = seed / file.relative_to(authored)
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(file, dest)
    path = seed / 'Configuration.xml'
    config = path.read_bytes()
    config = FO.H.replace_bytes_once(config, b'\t\t\t<FunctionalOption>CovTemplate_FO</FunctionalOption>\r\n', b'')
    config = FO.H.replace_bytes_once(config, b'\t\t</ChildObjects>', b'\t\t\t<InformationRegister>CovNetworkOptions</InformationRegister>\r\n\t\t</ChildObjects>')
    path.write_bytes(config)
    public = FO.REPO / 'tests/fixtures/1c-fixtures/coverage' / profile / 'combined/native'
    descriptor = (public / REGISTER).read_bytes()
    start = descriptor.index(b'<Command uuid=')
    end = descriptor.index(b'</Command>', start) + len(b'</Command>')
    target = seed / REGISTER
    target.parent.mkdir()
    target.write_bytes(descriptor[:start] + descriptor[end:])
    option = (authored / OPTION).read_bytes()
    option = FO.H.replace_bytes_once(option, b'\t\t\t\t<xr:Object>Configuration</xr:Object>\r\n', b'')
    return seed, option


def order_source(profile, root):
    seed, option = generated_source(profile, root)
    target = seed / OPTION
    target.parent.mkdir()
    target.write_bytes(option)
    public = FO.REPO / 'tests/fixtures/1c-fixtures/coverage' / profile / 'combined/native'
    data = (public / SECOND_OPTION).read_bytes()
    (seed / SECOND_OPTION).write_bytes(FO.H.replace_bytes_once(data, b'<Content/>', b'<Content><xr:Object>Catalog.CovTemplate</xr:Object></Content>'))
    path = seed / 'Configuration.xml'
    marker = b'\t\t\t<Constant>CovFlag</Constant>'
    path.write_bytes(FO.H.replace_bytes_once(path.read_bytes(), marker, b'\t\t\t' + FIRST_MEMBER + b'\r\n\t\t\t' + SECOND_MEMBER + b'\r\n' + marker))
    return seed, option


def programmatic_source(profile, root):
    seed, _ = generated_source(profile, root)
    public = FO.REPO / 'tests/fixtures/1c-fixtures/coverage' / profile / 'combined/native'
    target = seed / OPTION
    target.parent.mkdir()
    option = (public / OPTION).read_bytes()
    assert b'<Content/>' in option
    target.write_bytes(option)
    path = seed / 'Configuration.xml'
    marker = b'\t\t\t<Constant>CovFlag</Constant>'
    path.write_bytes(FO.H.replace_bytes_once(path.read_bytes(), marker, b'\t\t\t' + FIRST_MEMBER + b'\r\n' + marker))
    path = seed / FO.CONSTANT
    data = path.read_bytes()
    start, end = data.index(b'<Type>'), data.index(b'</Type>') + len(b'</Type>')
    pattern = b'<Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>10</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers></Type>'
    path.write_bytes(data[:start] + pattern + data[end:])
    path = seed / FO.CATALOG
    template = (public / 'Catalogs/CovOwnedProducts.xml').read_bytes()
    start = template.index(b'<Attribute uuid=')
    end = template.index(b'</Attribute>', start) + len(b'</Attribute>')
    attribute = FO.H.replace_bytes_once(template[start:end], b'UnitOfMeasure', b'StoreFlag')
    start, end = attribute.index(b'<Type>'), attribute.index(b'</Type>') + len(b'</Type>')
    attribute = attribute[:start] + b'<Type><v8:Type>xs:boolean</v8:Type></Type>' + attribute[end:]
    path.write_bytes(FO.H.replace_bytes_once(path.read_bytes(), b'<ChildObjects/>', b'<ChildObjects>' + attribute + b'</ChildObjects>'))
    return seed, option


def tree(folder):
    return SQL.common_form.source_tree(folder)


def cache(snapshot):
    return SQL.common_form.functional_option_inverse_map(SQL.param_plain(snapshot, SQL.common_form.CACHES['functional_options']))


def preserved(before, after):
    delta = SQL.differences(before, after)
    SQL.require(delta['catalog_equal'] and not delta['nonservice_tables_changed'] and RUNNER.dbnames(before) == RUNNER.dbnames(after), 'existing Boolean or unrelated application relation data/schema changed')
    return delta


class OptionCase(RUNNER.OwnCase):
    def populate_programmatic_stores(self, initial):
        """Populate only the compact, owned string/Catalog fixture relations.

        Bind their complete measured catalog before writing, then prove that
        the seeded state differs only in these two application relations.
        """
        def relation(prefix, count):
            matches = [(name, rows) for name, rows in initial['tables'].items()
                       if re.fullmatch(prefix + r'[0-9]+', name, re.I)]
            SQL.require(len(matches) == 1 and len(matches[0][1]) == count,
                        'unexpected generated FunctionalOption store relation')
            return matches[0]

        def columns(table):
            rows = [row for row in initial['catalog']['columns']
                    if row.get('table', row.get('table_name')) == table]
            result = {row.get('column', row.get('column_name')).lower(): row for row in rows}
            SQL.require(len(result) == len(rows), 'duplicate generated store column')
            return result

        def field_of(rows):
            fields = [name for name in rows if re.fullmatch(r'_fld[0-9]+', name)]
            SQL.require(len(fields) == 1, 'ambiguous generated store field')
            return fields[0]

        def identifier(name):
            SQL.require(re.fullmatch(r'_[A-Za-z0-9]+', name) is not None,
                        'invalid generated store identifier')
            return '[' + name + ']' if self.backend == 'mssql' else '"' + name + '"'

        def qualified(name):
            return ('dbo.' if self.backend == 'mssql' else 'public.') + identifier(name)

        def spelling(rows, name):
            row = rows[name]
            return row.get('column', row.get('column_name'))

        def literal(data):
            return '0x' + data.hex() if self.backend == 'mssql' else "decode('" + data.hex() + "','hex')"

        def boolean(value):
            return literal(bytes([int(value)])) if self.backend == 'mssql' else ('TRUE' if value else 'FALSE')

        def string(value):
            SQL.require(re.fullmatch(r'[a-z0-9-]+', value) is not None, 'invalid generated fixture text')
            return ('N' if self.backend == 'mssql' else '') + "'" + value + "'"

        constant, constant_rows = relation(r'_const', 1)
        catalog, _ = relation(r'_reference', 0)
        c, r = columns(constant), columns(catalog)
        cf, rf = field_of(c), field_of(r)
        SQL.require(set(c) == {cf, '_recordkey'} and
                    set(r) == {rf, '_idrref', '_version', '_marked', '_predefinedid', '_code', '_description'},
                    'generated store schema differs from measured fixture')
        string_columns = (c[cf], r['_code'], r['_description'])
        binary_columns = (c['_recordkey'], r['_idrref'], r['_predefinedid'])
        flag_columns = (r['_marked'], r[rf])
        if self.backend == 'mssql':
            SQL.require(all(col['type'] == 'nvarchar' for col in string_columns)
                        and [col['max_length'] for col in string_columns] == [20, 18, 50]
                        and [(col['type'], col['max_length']) for col in binary_columns] == [('binary', 1), ('binary', 16), ('binary', 16)]
                        and all(col['type'] == 'binary' and col['max_length'] == 1 for col in flag_columns)
                        and r['_version']['type'] == 'timestamp',
                        'MSSQL generated store types differ')
        else:
            SQL.require(all(col['udt_name'] == 'mvarchar' for col in string_columns)
                        and all(col['udt_name'] == 'bytea' for col in binary_columns)
                        and all(col['udt_name'] == 'bool' for col in flag_columns)
                        and r['_version']['udt_name'] == 'int4',
                        'PostgreSQL generated store types differ')

        key = spelling(c, '_recordkey')
        value = spelling(c, cf)
        statement = f'UPDATE {qualified(constant)} SET {identifier(value)}={string("probe-text")};'
        fields = ['_idrref', '_marked', '_predefinedid', '_code', '_description', rf]
        if self.backend == 'postgres':
            fields.append('_version')
        field_list = ','.join(identifier(spelling(r, name)) for name in fields)
        for index in range(2):
            values = [literal(bytes([0x61 + index]) * 16), boolean(False),
                      literal(bytes(16)), string(str(index + 1)), string(f'probe-{index}'),
                      boolean(index == 1)]
            if self.backend == 'postgres':
                values.append(str(index + 10))
            statement += f' INSERT INTO {qualified(catalog)} ({field_list}) VALUES ({",".join(values)});'

        db = self.own_db
        self.custody('populate-stores-custody', db)
        if self.backend == 'mssql':
            self.ms('populate-stores', f'USE [{db.name}]; SET XACT_ABORT ON; BEGIN TRANSACTION; {statement} COMMIT;')
        else:
            self.pg('populate-stores', db.name, f'BEGIN; {statement} COMMIT;')
        populated = self.capture('before')
        delta = SQL.differences(initial, populated)
        SQL.require(delta['catalog_equal'] and set(delta['tables_changed']) == {constant, catalog}
                    and RUNNER.dbnames(initial) == RUNNER.dbnames(populated),
                    'populating fixture changed an unrelated relation or schema')
        actual_constant = populated['tables'][constant]
        SQL.require(len(actual_constant) == 1 and actual_constant[0][key] == constant_rows[0][key]
                    and actual_constant[0][value] == 'probe-text', 'string Constant probe differs')

        def binary_value(data):
            if self.backend == 'mssql':
                return base64.b64decode(data['binary'], validate=True)
            SQL.require(isinstance(data, str) and data.startswith('\\x'),
                        'invalid generated store bytea')
            return bytes.fromhex(data[2:])

        actual_catalog = populated['tables'][catalog]
        actual_flags = {}
        for row in actual_catalog:
            reference = binary_value(row[spelling(r, '_idrref')])
            flag = row[spelling(r, rf)]
            if self.backend == 'mssql':
                flag = binary_value(flag)
                SQL.require(flag in (b'\x00', b'\x01'), 'invalid generated Boolean value')
                flag = flag == b'\x01'
            else:
                SQL.require(isinstance(flag, bool), 'invalid generated Boolean value')
            actual_flags[reference] = flag
        SQL.require(len(actual_catalog) == 2 and actual_flags == {b'a' * 16: False, b'b' * 16: True},
                    'Boolean Catalog attribute probes differ')
        self.receipt['populated_stores'] = {'constant_rows': 1, 'catalog_rows': 2,
                                            'different_boolean_values': True,
                                            'unrelated_relations_unchanged': True,
                                            'schema_unchanged': True}
        self.record()
        return populated

    def run_case(self, seed, option):
        target = self.own_db
        self.create(target)
        self.config('own-create', target, 'create', '--create-database', '--locale=en_US')
        self.import_source('own-import-baseline', seed)
        self.apply('own-apply-baseline', self.capture('baseline-staged'))
        before = self.capture('before')
        SQL.require(SQL.stage_empty(before) and cache(before) == {}, 'baseline is not a complete zero-option generation')
        baseline = self.run / 'baseline-export'
        self.export('own-export-baseline', baseline)
        original = tree(baseline)
        catalog = FO.identity(baseline, FO.CATALOG, 'Catalog')
        constant = FO.identity(baseline, FO.CONSTANT, 'Constant')
        self.receipt['transitions'] = []

        def publish(label, source, prior, expected_cache):
            expected = tree(source)
            self.import_source('own-import-' + label, source)
            staged = self.capture(label + '-staged')
            self.stage_change(label + '_stage_delta', prior, staged)
            self.apply('own-apply-' + label, staged)
            applied = self.capture(label + '-applied')
            delta = preserved(before, applied)
            exported = self.run / (label + '-export')
            self.export('own-export-' + label, exported)
            actual = tree(exported)
            missing_or_changed = sorted(path for path in expected.keys() | actual.keys() if expected.get(path) != actual.get(path))
            SQL.require(not missing_or_changed, f'{label} full XML differs: {missing_or_changed}')
            SQL.require(SQL.stage_empty(applied) and cache(applied) == expected_cache, f'{label} inverse cache or stage differs')
            self.apply('own-repeat-' + label, applied)
            repeated = self.capture(label + '-repeat')
            repeat = preserved(applied, repeated)
            SQL.require(not repeat['tables_changed'], f'{label} repeat was not a complete no-op')
            self.receipt['transitions'].append({'label': label, 'full_xml_exact': True, 'inverse_cache_exact': True, 'stage_empty': True, 'physical_delta': delta, 'repeat_noop': True})
            self.record()
            return repeated, exported

        add = self.run / 'add-source'
        shutil.copytree(baseline, add)
        marker = b'\t\t\t<Constant>CovFlag</Constant>'
        root = add / 'Configuration.xml'
        root.write_bytes(FO.H.replace_bytes_once(root.read_bytes(), marker, b'\t\t\t<FunctionalOption>CovTemplate_FO</FunctionalOption>\r\n' + marker))
        (add / OPTION).parent.mkdir()
        (add / OPTION).write_bytes(option)
        identity = FO.identity(add, OPTION, 'FunctionalOption')
        SQL.require(set(SQL.common_form.source_delta(original, tree(add))) == {'Configuration.xml', OPTION}, 'unexpected option addition files')
        added, added_source = publish('add-first', add, before, {catalog: [identity]})

        move = self.run / 'move-source'
        shutil.copytree(added_source, move)
        descriptor = move / OPTION
        data = FO.H.replace_bytes_once(descriptor.read_bytes(), b'<Location>Constant.CovFlag</Location>', f'<Location>{LOCATION}</Location>'.encode())
        reference = b'<xr:Object>Catalog.CovTemplate</xr:Object>'
        data = FO.H.replace_bytes_once(data, reference, reference + b'\r\n\t\t\t\t<xr:Object>Constant.CovFlag</xr:Object>')
        descriptor.write_bytes(data)
        SQL.require(set(SQL.common_form.source_delta(tree(added_source), tree(move))) == {OPTION}, 'unexpected Location/Content source files')
        moved, _ = publish('move-location-and-content', move, added, {catalog: [identity], constant: [identity]})

        removed, restored = publish('remove-last', baseline, moved, {})
        SQL.require(tree(restored) == original and SQL.registry_plain(removed) == SQL.registry_plain(before) and SQL.param_plain(removed, SQL.common_form.CACHES['functional_options']) == SQL.param_plain(before, SQL.common_form.CACHES['functional_options']), 'complete inverse registry/cache was not restored')
        self.receipt['success'] = len(self.receipt['transitions']) == 3
        self.record()

    def run_order_case(self, seed):
        target = self.own_db
        self.create(target)
        self.config('own-create', target, 'create', '--create-database', '--locale=en_US')
        self.import_source('own-import-baseline', seed)
        self.apply('own-apply-baseline', self.capture('baseline-staged'))
        before = self.capture('before')
        baseline = self.run / 'baseline-export'
        self.export('own-export-baseline', baseline)
        first, second = (FO.identity(baseline, path, 'FunctionalOption') for path in (OPTION, SECOND_OPTION))
        catalog = FO.identity(baseline, FO.CATALOG, 'Catalog')
        ids = [first, second]
        SQL.require(SQL.stage_empty(before) and cache(before) == {catalog: ids}, 'baseline visibility order differs')

        def registry_order(snapshot, order):
            data = SQL.registry_plain(snapshot)
            markers = [identity.encode('ascii') for identity in order]
            SQL.require(all(data.count(marker) == 1 for marker in markers), 'option SI identities are not unique leaves')
            SQL.require(data.index(markers[0]) < data.index(markers[1]), 'option SI order differs')
        registry_order(before, ids)
        self.receipt['transitions'] = []

        def publish(label, source, prior, order):
            self.import_source('own-import-' + label, source)
            staged = self.capture(label + '-staged')
            self.stage_change(label + '_stage_delta', prior, staged)
            self.apply('own-apply-' + label, staged)
            applied = self.capture(label + '-applied')
            delta = preserved(before, applied)
            exported = self.run / (label + '-export')
            self.export('own-export-' + label, exported)
            SQL.require(tree(source) == tree(exported), label + ' full source differs')
            SQL.require(SQL.stage_empty(applied) and cache(applied) == {catalog: order}, label + ' inverse cache differs')
            registry_order(applied, order)
            self.apply('own-repeat-' + label, applied)
            repeated = self.capture(label + '-repeat')
            SQL.require(not preserved(applied, repeated)['tables_changed'], label + ' repeat differs')
            self.receipt['transitions'].append({'label': label, 'full_xml_exact': True, 'inverse_cache_exact': True, 'registry_order_exact': True, 'physical_delta': delta, 'repeat_noop': True})
            self.record()
            return repeated, exported

        privilege = self.run / 'privileged-source'
        shutil.copytree(baseline, privilege)
        descriptor = privilege / OPTION
        descriptor.write_bytes(FO.H.replace_bytes_once(descriptor.read_bytes(), b'<PrivilegedGetMode>true</PrivilegedGetMode>', b'<PrivilegedGetMode>false</PrivilegedGetMode>'))
        changed, changed_source = publish('privilege-only', privilege, before, ids)
        SQL.require(SQL.registry_plain(changed) == SQL.registry_plain(before), 'privilege bit changed SI bytes')

        reorder = self.run / 'ordered-source'
        shutil.copytree(changed_source, reorder)
        path = reorder / 'Configuration.xml'
        data = path.read_bytes()
        SQL.require(data.count(FIRST_MEMBER) == data.count(SECOND_MEMBER) == 1, 'duplicate root markers')
        start, end = data.index(FIRST_MEMBER), data.index(SECOND_MEMBER)
        SQL.require(start < end, 'unexpected prior option order')
        path.write_bytes(data[:start] + SECOND_MEMBER + data[start + len(FIRST_MEMBER):end] + FIRST_MEMBER + data[end + len(SECOND_MEMBER):])
        permuted, _ = publish('order-only', reorder, changed, ids[::-1])
        restored, _ = publish('inverse-combined', baseline, permuted, ids)
        SQL.require(SQL.registry_plain(restored) == SQL.registry_plain(before) and SQL.param_plain(restored, SQL.common_form.CACHES['functional_options']) == SQL.param_plain(before, SQL.common_form.CACHES['functional_options']), 'inverse did not restore exact prior SI/cache')
        self.receipt['success'] = len(self.receipt['transitions']) == 3
        self.record()

    def run_programmatic_case(self, seed):
        target = self.own_db
        self.create(target)
        self.config('own-create', target, 'create', '--create-database', '--locale=en_US')
        self.import_source('own-import-baseline', seed)
        self.apply('own-apply-baseline', self.capture('baseline-staged'))
        before = self.populate_programmatic_stores(self.capture('empty-generated-stores'))
        SQL.require(SQL.stage_empty(before) and cache(before) == {}, 'programmatic option has visibility cache entries')
        baseline = self.run / 'baseline-export'
        self.export('own-export-baseline', baseline)
        option = FO.identity(baseline, OPTION, 'FunctionalOption')
        catalog = FO.identity(baseline, FO.CATALOG, 'Catalog')
        visible = b'<Content>\r\n\t\t\t\t<xr:Object>Catalog.CovTemplate</xr:Object>\r\n\t\t\t</Content>'
        wrong = self.run / 'wrong-source'
        shutil.copytree(baseline, wrong)
        descriptor = wrong / OPTION
        descriptor.write_bytes(FO.H.replace_bytes_once(descriptor.read_bytes(), b'<Content/>', visible))
        self.import_source('own-import-nonboolean-activation', wrong)
        staged = self.capture('wrong-staged')
        self.stage_change('wrong_stage_delta', before, staged)
        refused = self.config('own-apply-nonboolean-activation', target, 'config', 'apply', '--dynamic=disable', '--force', accepted=None)
        after_refusal = self.capture('wrong-refused')
        delta = SQL.differences(staged, after_refusal)
        SQL.require(refused.returncode != 0 and delta['catalog_equal'] and not delta['tables_changed'], 'nonboolean activation was admitted or changed its preimage')
        self.config('own-reset-refused-stage', target, 'config', 'reset')
        reset = self.capture('wrong-reset')
        SQL.require(not SQL.differences(before, reset)['tables_changed'], 'reset did not restore exact baseline')
        self.receipt['nonboolean_activation_refused_unchanged'] = True
        self.receipt['transitions'] = []

        def publish(label, source, prior, expected_cache):
            self.import_source('own-import-' + label, source)
            pending = self.capture(label + '-staged')
            self.stage_change(label + '_stage_delta', prior, pending)
            self.apply('own-apply-' + label, pending)
            applied = self.capture(label + '-applied')
            physical = preserved(before, applied)
            exported = self.run / (label + '-export')
            self.export('own-export-' + label, exported)
            SQL.require(tree(source) == tree(exported) and SQL.stage_empty(applied) and cache(applied) == expected_cache, label + ' full XML/cache differs')
            self.apply('own-repeat-' + label, applied)
            repeated = self.capture(label + '-repeat')
            SQL.require(not preserved(applied, repeated)['tables_changed'], label + ' repeat differs')
            self.receipt['transitions'].append({'label': label, 'full_xml_exact': True, 'inverse_cache_exact': True, 'physical_delta': physical, 'repeat_noop': True})
            self.record()
            return repeated

        moved = self.run / 'catalog-location-source'
        shutil.copytree(wrong, moved)
        path = moved / OPTION
        path.write_bytes(FO.H.replace_bytes_once(path.read_bytes(), b'<Location>Constant.CovFlag</Location>', b'<Location>Catalog.CovTemplate.Attribute.StoreFlag</Location>'))
        applied = publish('catalog-location', moved, reset, {catalog: [option]})
        restored = publish('programmatic-inverse', baseline, applied, {})
        SQL.require(SQL.registry_plain(restored) == SQL.registry_plain(before) and SQL.param_plain(restored, SQL.common_form.CACHES['functional_options']) == SQL.param_plain(before, SQL.common_form.CACHES['functional_options']), 'inverse did not restore exact prior SI/cache')
        self.receipt['success'] = self.receipt['nonboolean_activation_refused_unchanged'] and len(self.receipt['transitions']) == 2
        self.record()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--backend', choices=('postgres', 'mssql', 'all'), default='all')
    parser.add_argument('--scenario', choices=('membership-location', 'order-privilege', 'programmatic-catalog'), default='membership-location')
    parser.add_argument('--profile', action='append', choices=SQL.fixture.PROFILES)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--binary-sha256', required=True)
    parser.add_argument('--commit', required=True)
    parser.add_argument('--sqlcmd', type=Path, default=shutil.which('sqlcmd'))
    parser.add_argument('--execute', action='store_true')
    parser.add_argument('--confirm-owned-targets', action='store_true')
    args = parser.parse_args()
    SQL.require(__debug__ and os.name == 'nt' and LAB.resolve(strict=True).drive.upper() == 'F:', 'owned laboratory and active assertions required')
    args.binary = args.binary.resolve(strict=True)
    SQL.require(args.binary.name.lower().startswith('ibcmd-rs') and args.binary.suffix.lower() == '.exe' and SQL.fixture.sha(args.binary) == args.binary_sha256.lower(), 'exact sealed binary hash required')
    env = {key: value for key, value in os.environ.items() if not key.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_'))}
    env['PATH'] = ''
    build = json.loads(subprocess.check_output([str(args.binary), 'build-info'], timeout=30, env=env))
    SQL.require(build.get('package') == 'ibcmd-rs' and build.get('commit') == args.commit and build.get('dirty') is False, 'exact clean build identity required')
    # The inherited native identity field is unused; OwnCase restricts all
    # calls to this same candidate and the verified SQL administration tools.
    args.native27 = args.native85 = args.binary
    backends = ('mssql', 'postgres') if args.backend == 'all' else (args.backend,)
    if 'mssql' in backends:
        SQL.require(args.sqlcmd is not None and args.sqlcmd.is_file() and SQL.PS.is_file(), 'MSSQL administration unavailable')
        args.sqlcmd = args.sqlcmd.resolve(strict=True)
        for name, digest in SQL.SQL_HELPERS.items():
            SQL.require(SQL.fixture.sha(LAB / name) == digest, 'MSSQL custody helper changed')
    else:
        args.sqlcmd = None
    if 'postgres' in backends:
        SQL.require(SQL.PG.is_file() and SQL.PG_ROOT.resolve(strict=True).is_relative_to(LAB.resolve()), 'owned PG cluster unavailable')
    profiles = args.profile or SQL.fixture.PROFILES
    SQL.require(len(set(profiles)) == len(profiles), 'duplicate platform selection')
    count = len(profiles) * len(backends)
    peak = 2 * SQL.GIB + 512 * SQL.MIB + count * 32 * SQL.MIB
    free = shutil.disk_usage(LAB).free
    print(json.dumps({'mode': 'own_option_stores', 'scenario': args.scenario, 'native_invocations': 0, 'cases': count, 'reserve_bytes': SQL.RESERVE, 'estimated_peak_bytes': peak, 'free_bytes': free, 'eligible': free >= SQL.RESERVE + peak}, indent=2), flush=True)
    if not args.execute:
        return 0
    SQL.require(args.confirm_owned_targets and free >= SQL.RESERVE + peak, 'confirmation and disk reserve required')
    root = LAB / ('own-functional-option-stores-sql-' + uuid.uuid4().hex)
    root.mkdir()
    root_identity = RUNNER.path_identity(root)
    manifest = {'comparison_mode': 'own_roundtrip', 'scenario': args.scenario, 'native_invocations': 0, 'build_info': build, 'binary_sha256': args.binary_sha256.lower(), 'cases': [], 'planned': count, 'complete': False, 'generated_seed_cleanup': {}}
    print(root, flush=True)
    SQL.save(root / 'manifest.json', manifest)
    for profile in profiles:
        place = root / ('generated-' + profile)
        place.mkdir()
        jobs = []
        try:
            seed, option = {'order-privilege': order_source,'programmatic-catalog': programmatic_source,'membership-location': generated_source}[args.scenario](profile, place)
            entry = {'source': SQL.fixture.tree(seed)}
            for backend in backends:
                job = OptionCase(args, root, backend, (profile, args.scenario, seed, seed, entry, entry, None))
                jobs.append(job)
                try:
                    if args.scenario == 'order-privilege':
                        job.run_order_case(seed)
                    elif args.scenario == 'programmatic-catalog':
                        job.run_programmatic_case(seed)
                    else:
                        job.run_case(seed, option)
                    SQL.require(SQL.fixture.tree(seed) == entry['source'], 'generated source changed')
                except Exception as error:
                    job.receipt.update(success=False, error=str(error))
                    job.record()
                finally:
                    job.cleanup()
                manifest['cases'].append({'backend': backend, 'profile': profile, 'success': job.receipt.get('success', False), 'error': job.receipt.get('error'), 'cleanup': job.receipt['cleanup'], 'receipt_sha256': SQL.fixture.sha(job.run / 'manifest.json')})
                SQL.save(root / 'manifest.json', manifest)
        finally:
            cleanup = manifest['generated_seed_cleanup'][profile] = {'removed': False}
            try:
                SQL.require(all(job.receipt['cleanup'].get('candidate') in ('dropped; verified absence', 'no SQL database created', 'creation incomplete; verified absence') for job in jobs), 'generated seed retained for an unresolved database recovery')
                identity, details = RUNNER.scratch_inventory(place, root_identity, source=True)
                cleanup['evidence'] = details
                SQL.save(root / 'manifest.json', manifest)
                guard = subprocess.run([str(SQL.PS), '-NoProfile', '-NonInteractive', '-Command', RUNNER.scratch_process_guard_script([identity[0]])], capture_output=True, timeout=30)
                SQL.require(guard.returncode == 0, 'generated seed still in use')
                RUNNER.remove_verified_scratch(place, root_identity, identity)
                cleanup['removed'] = True
            except Exception as error:
                cleanup['error'] = str(error)
            SQL.save(root / 'manifest.json', manifest)
    manifest['complete'] = True
    SQL.save(root / 'manifest.json', manifest)
    print('manifest', root / 'manifest.json', SQL.fixture.sha(root / 'manifest.json'), flush=True)
    return 0 if all(case['success'] for case in manifest['cases']) and all(seed['removed'] for seed in manifest['generated_seed_cleanup'].values()) else 1


if __name__ == '__main__':
    raise SystemExit(main())
