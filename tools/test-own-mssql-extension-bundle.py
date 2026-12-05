"""Offline controls for the own-only cross-backend bundle projection."""
import copy
import importlib.util
from pathlib import Path
import sys
import unittest
from unittest import mock
from types import SimpleNamespace

sys.dont_write_bytecode=True
spec=importlib.util.spec_from_file_location('bundle',Path(__file__).with_name('own-mssql-extension-bundle.py'))
RUN=importlib.util.module_from_spec(spec); spec.loader.exec_module(RUN)


def sample(profile):
    u=RUN.UPDATE
    original=u.read_oracle(profile)
    before={'tables':copy.deepcopy(original['tables']),'catalog':{}}
    after=copy.deepcopy(before)
    for i,row in enumerate(after['tables']['_extensionsinfo']):
        if row['_extname']==u.SELECTED:
            after['tables']['_extensionsinfo'][i]=u.project_row(row,'used-in-distributed-infobase',False)
    # The prior proof here is an in-memory test witness, not a live transfer.
    selected=u.registry_rows(after['tables']['_extensionsinfo'])[u.SELECTED]
    return original,dict(profile=profile,build_info={'package':'ibcmd-rs','commit':'a'*40,'dirty':False},
             binary_sha256='b'*64,witness_proof=original['proof'],
             seed_proof=u.validate_graph(original['tables'],profile),
             update_proof={'property':'used-in-distributed-infobase','version_before':selected['_version']-1,
                           'version_after':selected['_version'],'inner_prior_exact':True,
                           'selected_sha256':u.digest(u.bytea(selected['_extensionzippedinfo'])),'unrelated_exact':True},
             post_update_snapshot_sha256='c'*64,post_update_scope_catalog_sha256='d'*64,
             graph_proof=u.validate_graph(after['tables'],profile,initial=False),restored_exact=True,
             comparison_mode=RUN.TRANSFER_MODE,native_raw_or_rowversion_parity_claimed=False,
             tables={name:after['tables'][name] for name in u.SEED_TABLES})


class TestProjection(unittest.TestCase):
    def test_empty_only_never_seeds_a_graph(self):
        case=mock.Mock()
        case.args=SimpleNamespace(empty_only=True)
        case.transfer={'proof':{},'expected':{},'sha':None}
        case.receipt={}
        case.config.return_value=SimpleNamespace(returncode=0,stdout=b'',stderr=b'')
        case.capture.return_value={}
        with mock.patch.object(RUN,'initializer'),mock.patch.object(RUN.UPDATE,'exact_snapshot'):
            RUN.Case.run_case(case)
        case.seed.assert_not_called()
        self.assertEqual([call.args[0] for call in case.bundle.call_args_list],
                         ['empty-bundle-absent','empty-bundle-existing','occupied'])
        self.assertEqual(case.receipt['comparison_mode'],RUN.EMPTY_MODE)
        self.assertEqual(case.receipt['children'],0)

    def test_reopened_transfer_requires_same_file_and_parent_even_with_same_bytes(self):
        original={'identity':('file',1),'parent':('directory',2),'sha':'a'*64,
                  'proof':{'name':'same'},'frozen':{'descriptor':'same'}}
        RUN.require_same_transfer(original,copy.deepcopy(original))
        for key,value in (('identity',('file',3)),('parent',('directory',4)),
                          ('sha','b'*64),('proof',{'name':'changed'}),('frozen',{'descriptor':'changed'})):
            with self.subTest(key=key),self.assertRaises(RuntimeError):
                RUN.require_same_transfer(original,dict(original,**{key:value}))

    def test_exact_post_update_projection(self):
        for profile in RUN.UPDATE.PROFILES:
            original,transfer=sample(profile)
            result=RUN.validate_transfer(transfer,original,profile,'a'*40,'b'*64)
            self.assertEqual(result['tables'],transfer['tables'])
            self.assertEqual(len(result['expected']),3)

    def test_transfer_refuses_wrong_binding_or_changed_graph(self):
        profile=RUN.UPDATE.PROFILES[0]
        original,transfer=sample(profile)
        for field,value in (('restored_exact',False),('native_raw_or_rowversion_parity_claimed',True),
                            ('binary_sha256','a'*64),('post_update_snapshot_sha256','short')):
            bad=dict(transfer,**{field:value})
            with self.subTest(field=field),self.assertRaises(RuntimeError):
                RUN.validate_transfer(bad,original,profile,'a'*40,'b'*64)
        for kind in ('peer','cas','extra'):
            bad=copy.deepcopy(transfer)
            if kind=='peer': bad['tables']['_extensionsinfo'][1]['_version']+=1
            elif kind=='cas': bad['tables']['configcas'][0]['attributes']=1
            else: bad['tables']['params']=[]
            with self.subTest(kind=kind),self.assertRaises(RuntimeError):
                RUN.validate_transfer(bad,original,profile,'a'*40,'b'*64)

    def test_mssql_projection_omits_rowversion_and_preserves_graph(self):
        _,transfer=sample(RUN.UPDATE.PROFILES[0])
        projected=RUN.project_rows(transfer['tables'],2000)
        self.assertEqual(len(projected['_extensionsinfo']),3)
        self.assertEqual(len(projected['configcas']),9)
        for row in projected['_extensionsinfo']:
            self.assertNotIn('_version',row)
            self.assertEqual(RUN.binary(row['_usedindistributedinfobase']),b'\0')
        selected=next(row for row in projected['_extensionsinfo'] if row['_extname']==RUN.UPDATE.SELECTED)
        self.assertEqual(selected['_updatetime'],{'datetime':'2001-01-01T00:00:00.0000000'})
        original=next(row for row in transfer['tables']['_extensionsinfo'] if row['_extname']==RUN.UPDATE.SELECTED)
        self.assertEqual(RUN.binary(selected['_extensionzippedinfo']),RUN.UPDATE.bytea(original['_extensionzippedinfo']))
        with self.assertRaises(RuntimeError): RUN.project_rows(transfer['tables'],4000)

    def test_seed_census_exact_with_database_allocated_rowversion(self):
        _,transfer=sample(RUN.UPDATE.PROFILES[0]); projected=RUN.project_rows(transfer['tables'],2000)
        tables={name:[] for name in ('config','configsave','params','files','_extensionsinfo','configcas')}
        before={'tables':tables,'catalog':{}}
        after=copy.deepcopy(before); after['tables'].update(copy.deepcopy(projected))
        for i,row in enumerate(after['tables']['_extensionsinfo'],1): row['_version']=RUN.binary_json(i.to_bytes(8,'big'))
        proof=RUN.verify_seed(before,after,projected)
        self.assertTrue(proof['only_two_relations_changed'])
        for kind in ('wrong-blob','duplicate-epoch','unrelated','catalog'):
            bad=copy.deepcopy(after)
            if kind=='wrong-blob': bad['tables']['_extensionsinfo'][0]['_extensionzippedinfo']=RUN.binary_json(b'changed')
            elif kind=='duplicate-epoch': bad['tables']['_extensionsinfo'][1]['_version']=bad['tables']['_extensionsinfo'][0]['_version']
            elif kind=='unrelated': bad['tables']['extra']=[{'id':1}]
            else: bad['catalog']={'drift':True}
            with self.subTest(kind=kind),self.assertRaises(RuntimeError): RUN.verify_seed(before,bad,projected)


if __name__=='__main__': unittest.main()
