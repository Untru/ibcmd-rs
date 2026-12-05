"""Pure controls for the PostgreSQL extension-update replay; no SQL calls."""
import base64
import copy
import hashlib
import importlib.util
from pathlib import Path
import sys
import unittest
import uuid
import zlib

sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location(
    'extension_update_pg', Path(__file__).with_name('own-extension-update-pg.py'))
RUN = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(RUN)


def packed(value):
    encoder = zlib.compressobj(wbits=-15)
    return encoder.compress(value) + encoder.flush()


def cas_row(data):
    return {'filename': hashlib.sha1(data).hexdigest(), 'creation': '2026-12-03T00:00:00',
            'modified': '2026-12-03T00:00:00', 'attributes': 0, 'datasize': len(data),
            'binarydata': '\\x' + data.hex(), 'partno': 0}


def fixture(profile='8.3.27.2214'):
    registry, cas = [], []
    for i, (name, purpose) in enumerate((('CoverageListPatch', 0), ('ТестСписок', 2),
                                        ('AlphaCustom', 1)), 1):
        bodies = [cas_row(packed(f'generated {i}:{k}'.encode())) for k in (1, 2)]
        config = uuid.UUID(int=100+i)
        refs = ','.join(f'"{uuid.UUID(int=10*i+k)}",'+base64.b64encode(
            bytes.fromhex(body['filename'])).decode('ascii') for k, body in enumerate(bodies, 1))
        fmt = '80327' if profile == '8.3.27.2214' else '80501'
        root = cas_row(packed(f'{{0,{{216,0,{{{fmt},0}}}}}},{{2,{config},AA==}},{{2,{refs}}}'.encode()))
        cas += [root, *bodies]
        meta = f'{{"#",{config},\n{{0}}\n}}'.encode()
        prior = 2 if i == 1 else 1
        profile_bytes = b'\x9a\x13Probe "Quoted"\\Path' if i == 1 else b'\x81'
        data = (bytes.fromhex('43c29a14') + bytes.fromhex(root['filename'])
                + (b'\xa1\x9a\x08' if i == 1 else b'\xa2\x9a\x08')
                + prior.to_bytes(8, 'big') + b'\x82' + profile_bytes
                + bytes([0x9a, len(meta)]) + meta + b'\x81'
                + (b'\x81' if i == 1 else b'\x82') + b'\x82\x20')
        registry.append({'_idrref': '\\x'+bytes([i]*16).hex(), '_extensionorder': i,
                         '_extname': name, '_updatetime': '0001-01-01T00:00:00',
                         '_extensionusepurpose': purpose, '_extensionscope': 1,
                         '_extensionzippedinfo': '\\x'+data.hex(),
                         '_masternode': '0:'+'0'*32, '_usedindistributedinfobase': i==1,
                         '_version': prior+1})
    tables = {name: [] for name in (*RUN.EMPTY_TABLES,'params','files')}
    tables.update({'_extensionsinfo': registry, 'configcas': cas})
    return {'tables': tables, 'catalog': {'fixture': []}}


class Controls(unittest.TestCase):
    def test_frozen_graph_requires_complete_hash_and_profile(self):
        for profile in RUN.PROFILES:
            data = fixture(profile)
            proof = RUN.validate_graph(data['tables'], profile)
            self.assertEqual(proof['cas_records'], 9)
            for change in ('omitted', 'wrong_hash', 'wrong_size', 'nonzero_part', 'foreign_scope', 'stale_epoch'):
                bad = copy.deepcopy(data['tables'])
                if change == 'omitted': bad['configcas'].pop()
                elif change == 'wrong_hash': bad['configcas'][0]['filename'] = 'f'*40
                elif change == 'wrong_size': bad['configcas'][0]['datasize'] += 1
                elif change == 'nonzero_part': bad['configcas'][0]['partno'] = 1
                elif change == 'foreign_scope': bad['_extensionsinfo'][0]['_extensionscope'] = 0
                elif change == 'stale_epoch': bad['_extensionsinfo'][0]['_version'] = 2
                with self.subTest(change=change), self.assertRaises(RuntimeError):
                    RUN.validate_graph(bad, profile)
            with self.assertRaises(RuntimeError):
                RUN.validate_graph(data['tables'], next(p for p in RUN.PROFILES if p != profile))

    def test_transition_preserves_complete_nonselected_bytes_and_advances_previous_epoch(self):
        before = fixture()
        row = before['tables']['_extensionsinfo'][0]
        old = bytes.fromhex(row['_extensionzippedinfo'][2:])
        after = copy.deepcopy(before)
        changed = after['tables']['_extensionsinfo'][0]
        expected = old[:24] + b'\xa2\x9a\x08' + (3).to_bytes(8, 'big') + old[35:]
        changed.update(_extensionzippedinfo='\\x'+expected.hex(), _version=4)
        proof = RUN.require_transition(before, after, 'unsafe-action-protection', True)
        self.assertEqual(proof['version_after'], 4)
        for table, field, value in (('_extensionsinfo','_version',5),
                                     ('_extensionsinfo','_extname','Other'),
                                     ('configcas','modified','2026-12-04T00:00:00')):
            bad = copy.deepcopy(after)
            bad['tables'][table][0][field] = value
            with self.assertRaises(RuntimeError):
                RUN.require_transition(before, bad, 'unsafe-action-protection', True)
        bad = copy.deepcopy(after)
        bad['tables']['_extensionsinfo'][1]['_version'] += 1
        with self.assertRaises(RuntimeError):
            RUN.require_transition(before, bad, 'unsafe-action-protection', True)
        bad = copy.deepcopy(after)
        bad['tables']['_extensionsinfo'][0]['_extensionzippedinfo'] = '\\x'+(expected[:-1]+b'\x21').hex()
        with self.assertRaises(RuntimeError):
            RUN.require_transition(before, bad, 'unsafe-action-protection', True)

    def test_unicode_ascii_and_clear_profile_are_canonical(self):
        data = fixture()['tables']['_extensionsinfo'][0]
        for profile,wire in (
                ('ТестПрофиль',bytes.fromhex('970b22043504410442041f0440043e04440438043b044c04')),
                ('Probe "Quoted"\\Path',b'\x9a\x13Probe "Quoted"\\Path'),('',b'\x81')):
            before_blob=RUN.bytea(data['_extensionzippedinfo'])
            before_model=RUN.decode_envelope(before_blob)
            next_row = RUN.project_row(data, 'security-profile-name', profile)
            observed=RUN.bytea(next_row['_extensionzippedinfo'])
            decoded = RUN.decode_envelope(observed)
            self.assertEqual(decoded['profile'], profile)
            self.assertEqual(observed[RUN.PROFILE:decoded['profile_end']],wire)
            self.assertEqual(observed[decoded['profile_end']:],before_blob[before_model['profile_end']:])
            self.assertEqual(decoded['prior'], data['_version'])
            self.assertEqual(next_row['_version'], data['_version']+1)
            data = next_row
        self.assertEqual(RUN.project_row(data, 'security-profile-name', ''), data)

    def test_snapshot_parser_and_exact_row_census(self):
        raw = 'catalog|1|2|r\n{"column_name":"anything"}\nconfig|\nconfigcas|{"a":1}\n{"a":2}\nparams|\n'
        self.assertEqual(RUN.parse_snapshot(raw), {'config': [], 'configcas': [{'a':1},{'a':2}], 'params':[]})
        for bad in (raw+'config|\n', raw+'lost\n', raw+'{"a":3}garbage\n'):
            with self.assertRaises(RuntimeError): RUN.parse_snapshot(bad)

    def test_noop_refusal_and_seed_compare_all_rows_and_catalog(self):
        original=fixture()
        empty=copy.deepcopy(original)
        for table in RUN.SEED_TABLES: empty['tables'][table]=[]
        RUN.seed_difference(empty,original,original['tables'])
        RUN.exact_snapshot(original,copy.deepcopy(original))
        for table in ('configcas','_extensionsinfo'):
            bad=copy.deepcopy(original); bad['tables'][table].pop()
            with self.assertRaises(RuntimeError): RUN.seed_difference(empty,bad,original['tables'])
            with self.assertRaises(RuntimeError): RUN.exact_snapshot(original,bad)
        bad=copy.deepcopy(original); bad['catalog']['extra']=[]
        with self.assertRaises(RuntimeError): RUN.exact_snapshot(original,bad)

    def test_query_updates_only_selected_field_and_peer_bytes(self):
        block=(b'name : "CoverageListPatch"\r\nactive : no\r\nsecurity-profile-name : \r\n\r\n'
               b'name : "AlphaCustom"\r\nactive : yes\r\nsecurity-profile-name : \r\n')
        changed=RUN.update_query(block,'active',True)
        self.assertEqual(changed,block.replace(b'active : no',b'active : yes',1))
        changed=RUN.update_query(changed,'security-profile-name','Probe "Quoted"\\Path')
        self.assertIn(b'"Probe ""Quoted""\\Path"',changed)
        self.assertEqual(RUN.update_query(changed,'security-profile-name',''),RUN.update_query(block,'active',True))
        with self.assertRaises(RuntimeError): RUN.update_query(block+block,'active',True)

    def test_pending_and_broken_graph_control_exact_census(self):
        initial=fixture()
        selected=initial['tables']['_extensionsinfo'][0]
        pending=copy.deepcopy(initial); pending['tables']['_extensionsinfongs']=[selected]
        root=RUN.decode_envelope(RUN.bytea(selected['_extensionzippedinfo']))['root']
        missing=copy.deepcopy(initial)
        missing['tables']['configcas']=[r for r in missing['tables']['configcas'] if r['filename']!=root]
        RUN.require_pending_control(initial,pending,selected)
        RUN.require_missing_control(initial,missing,root)
        with self.assertRaises(RuntimeError): RUN.validate_graph(pending['tables'],'8.3.27.2214')
        with self.assertRaises(RuntimeError): RUN.validate_graph(missing['tables'],'8.3.27.2214')
        pending['tables']['_extensionsinfo'][1]['_version']+=1
        with self.assertRaises(RuntimeError): RUN.require_pending_control(initial,pending,selected)
        missing['tables']['configcas'].pop()
        with self.assertRaises(RuntimeError): RUN.require_missing_control(initial,missing,root)


if __name__ == '__main__':
    unittest.main()
