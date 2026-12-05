"""In-memory controls for the retained 27 section-field verifier."""
import copy
import importlib.util
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import Mock, patch

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location('section_runner', Path(__file__).with_name('own-retained-section-field-sql.py'))
section = importlib.util.module_from_spec(spec)
spec.loader.exec_module(section)


class SectionTests(unittest.TestCase):
    def test_clean_room_sources_change_only_the_bound_section(self):
        fixtures = Path(os.environ.get('IBCMD_SECTION_FIXTURES', section.REPO / 'tests/fixtures/1c-fixtures'))
        section.verify_pin(fixtures)
        source = section.initial_source(fixtures)
        for owner in section.OWNERS:
            target = section.add_field(source, owner)
            path = section.owner_path(owner)
            self.assertEqual({name for name in source if source[name] != target[name]}, {path})
            self.assertEqual(section.section_members(source, owner), [(owner.stable_name, str(owner.stable_id))])
            self.assertEqual(section.section_members(target, owner), [(owner.stable_name, str(owner.stable_id)), (owner.new_name, str(owner.new_id))])
            with self.assertRaises(RuntimeError):
                section.add_field(target, owner)

    def test_exact_nested_schema_and_main_rebuild(self):
        binding = section.Binding('_reference10', '_reference10_vt12', 12, 13, 14)
        sub = section.section_entry(binding)
        untouched = ['Other', 'N', ('atom', '0')]
        tail = ['ConfigChngR', 'N', ('atom', '0')]
        owner = ['Reference10', 'N', ('atom', '0'), '', [('atom', '0')], [('atom', '1'), sub]]
        old = [owner, untouched, tail]
        target = section.project_schema(old, binding, 15)
        self.assertEqual(target[0], untouched)
        self.assertEqual(target[-1], tail)
        self.assertEqual(target[1][5][1][4][-1], section.string_field(15))
        self.assertEqual(old[0], owner)
        invalid = copy.deepcopy(old)
        invalid[0][5][1][4][0] = ('atom', '99')
        with self.assertRaises(RuntimeError):
            section.project_schema(invalid, binding, 15)

    def test_section_row_copy_preserves_composite_keys_and_line_values(self):
        binding = section.Binding('_reference10', '_reference10_vt12', 12, 13, 14)
        records = [
            {binding.parent_column: '\\x' + '01'*16, '_keyfield': '\\x00000001', binding.line_column: 1, binding.stable_column: 'before-1'},
            {binding.parent_column: '\\x' + '02'*16, '_keyfield': '\\x00000001', binding.line_column: 9, binding.stable_column: 'before-2'},
            {binding.parent_column: '\\x' + '01'*16, '_keyfield': '\\x00000002', binding.line_column: 4, binding.stable_column: 'before-3'},
        ]
        after = [{**row, '_fld15': ''} for row in reversed(records)]
        section.require_section_rows(records, after, binding, 15)
        for changed in ('_keyfield', binding.line_column, binding.stable_column, '_fld15'):
            bad = copy.deepcopy(after)
            bad[0][changed] = 'drift'
            with self.assertRaises(RuntimeError):
                section.require_section_rows(records, bad, binding, 15)
        with self.assertRaises(RuntimeError):
            section.require_section_rows(records, [after[0], after[0], after[1]], binding, 15)
        collapsed = copy.deepcopy(after)
        collapsed[0]['_keyfield'] = collapsed[2]['_keyfield']
        with self.assertRaises(RuntimeError):
            section.require_section_rows(records, collapsed, binding, 15)

    def test_xdto_uses_exact_section_row_not_owner_or_other_type(self):
        owner = section.OWNERS[0]
        section_tag = f'{owner.kind}TabularSectionRow.{owner.name}.{owner.section_name}'
        source = ('<model xmlns="http://v8.1c.ru/8.1/xdto" xmlns:xs="http://www.w3.org/2001/XMLSchema">\r\n'
                  '\t<package>\r\n'
                  f'\t\t<objectType name="{section_tag}">\r\n'
                  f'\t\t\t<property name="{owner.stable_name}" type="xs:string"/>\r\n'
                  '\t\t</objectType>\r\n\t</package>\r\n</model>').encode()
        expected = source.replace(b'\t\t</objectType>', f'\t\t\t<property name="{owner.new_name}" type="xs:string"/>\r\n\t\t</objectType>'.encode())
        self.assertEqual(section.project_xdto(source, owner), expected)
        with self.assertRaises(RuntimeError):
            section.project_xdto(source + source, owner)
        with self.assertRaises(RuntimeError):
            section.project_xdto(source.replace(b'xs:string', b'xs:boolean'), owner)
        for invalid in (
            source.replace(b' xmlns:xs="http://www.w3.org/2001/XMLSchema"', b''),
            source.replace(b'http://www.w3.org/2001/XMLSchema', b'urn:not-schema'),
            source.replace(b'<package>', b'<package xmlns:xs="urn:not-schema">'),
        ):
            with self.assertRaises(RuntimeError):
                section.project_xdto(invalid, owner)
        with self.assertRaises(RuntimeError):
            section.require_xdto_properties(expected.replace(b'http://www.w3.org/2001/XMLSchema',b'urn:not-schema'), owner, [owner.stable_name,owner.new_name])

    def test_registry_insertion_is_bound_to_existing_section_leaf(self):
        fixtures = Path(os.environ.get('IBCMD_SECTION_FIXTURES', section.REPO / 'tests/fixtures/1c-fixtures'))
        source = section.initial_source(fixtures)
        owner = section.OWNERS[0]
        owner_id = str(section.REF.metadata_id(source, owner.kind, section.owner_path(owner)))
        root = str(section.REF.metadata_id(source, 'Configuration', 'Configuration.xml'))
        syn = [('atom','1'),('atom','0')]
        old = [(owner_id,root,section.OWNER_CLASSES[owner.kind],owner.name,syn,'0','0'),
               (str(owner.section_id),owner_id,section.SECTION_CLASSES[owner.kind],owner.section_name,syn,'0','0'),
               (str(owner.stable_id),str(owner.section_id),section.SECTION_ATTRIBUTE_CLASS,owner.stable_name,syn,'0','0')]
        result = section.project_registry(old, source, owner)
        self.assertEqual(result[:-1], old)
        self.assertEqual(result[-1], (str(owner.new_id),str(owner.section_id),section.SECTION_ATTRIBUTE_CLASS,owner.new_name,syn,'0','0'))
        with self.assertRaises(RuntimeError):
            section.project_registry([*old[:-1],(str(owner.stable_id),owner_id,section.SECTION_ATTRIBUTE_CLASS,owner.stable_name,syn,'0','0')], source, owner)
        with self.assertRaises(RuntimeError):
            section.project_registry(result, source, owner)

    def test_physical_section_key_and_new_column_are_exact(self):
        binding = section.Binding('_reference10','_reference10_vt12',12,13,14)
        fields = [{'column':column,'key_ordinal':i,'name':'_Reference10_VT12_SK','unique':True,
                   'kind':'CLUSTERED','primary':False,'included':False,'descending':False}
                  for i,column in enumerate((binding.parent_column,'_keyfield'),1)]
        section.require_index(fields,binding,'mssql')
        with self.assertRaises(RuntimeError):
            section.require_index([dict(fields[0],descending=True),fields[1]],binding,'mssql')
        pg=[{'indexname':binding.section+'_sk','indexdef':f'CREATE UNIQUE INDEX {binding.section}_sk ON public.{binding.section} USING btree ({binding.parent_column}, _keyfield)'}]
        section.require_index(pg,binding,'postgres')
        with self.assertRaises(RuntimeError):
            section.require_index([dict(pg[0],indexdef=pg[0]['indexdef'].replace('UNIQUE ',''))],binding,'postgres')
        old=[{'column':'_Fld14','type':'nvarchar','max_length':24,'nullable':False}]
        new=old+[dict(old[0],column='_Fld15')]
        section.require_added_column(old,new,15,'mssql')
        with self.assertRaises(RuntimeError):
            section.require_added_column(old,[*old,dict(new[-1],max_length=12)],15,'mssql')

    def test_config_dump_info_member_is_inline_root_child(self):
        owner=section.OWNERS[0]
        root=owner.kind+'.'+owner.name
        parent=root+'.TabularSection.'+owner.section_name
        stable=parent+'.Attribute.'+owner.stable_name
        added=parent+'.Attribute.'+owner.new_name
        ids={root:('owner-identity',None,True),parent:(str(owner.section_id),root,False),stable:(str(owner.stable_id),root,False)}
        versions={root:'old',parent:None,stable:None}
        new_ids={**ids,added:(str(owner.new_id),root,False)}
        new_versions={**versions,root:'new',added:None}
        with patch.object(section.PHYS,'check_cdi_bindings') as bind:
            section.cdi_delta((ids,versions),(new_ids,new_versions),owner,{})
            bind.assert_called_once()
        with self.assertRaises(RuntimeError):
            section.cdi_delta((ids,versions),({**new_ids,added:(str(owner.new_id),parent,False)},new_versions),owner,{})

    def test_seed_records_use_exact_composite_owner_keys_and_bound_table(self):
        binding=section.Binding('_Reference10','_Reference10_VT12',12,13,14)
        records=section.seed_records(section.OWNERS[0],binding)
        part=records[binding.section]
        self.assertEqual(len(part),3)
        self.assertEqual(part[0]['_keyfield'],part[1]['_keyfield'])
        self.assertNotEqual(part[0][binding.parent_column],part[1][binding.parent_column])
        self.assertEqual(part[0][binding.parent_column],part[2][binding.parent_column])
        self.assertNotEqual(part[0]['_keyfield'],part[2]['_keyfield'])
        snapshot={'tables':{binding.section:[]},'catalog':{'columns':[
            {'table':binding.section,'column':name} for name in part[0]]}}
        sql=section.seed_statement(snapshot,binding.section,part,'mssql','ibcmd_rs_autonomy_817_12345678')
        self.assertIn('[ibcmd_rs_autonomy_817_12345678].dbo.[_Reference10_VT12]',sql)
        with self.assertRaises(RuntimeError):
            section.seed_statement(snapshot,binding.section,part,'mssql','unowned_real_db')
        with self.assertRaises(RuntimeError):
            section.seed_statement(snapshot,'_users',part,'mssql','ibcmd_rs_autonomy_817_12345678')

    def test_seed_readback_binds_both_key_components(self):
        binding=section.Binding('_Reference10','_Reference10_VT12',12,13,14)
        records=section.seed_records(section.OWNERS[0],binding)[binding.section]
        encoded=[{key:section.PHYS.row_bytes(value,'postgres') if isinstance(value,bytes) else value
                  for key,value in row.items()} for row in records]
        section.require_seed_readback(list(reversed(encoded)),records,(binding.parent_column,'_keyfield'),'postgres')
        with self.assertRaises(RuntimeError):
            section.require_seed_readback([encoded[0],encoded[1],encoded[0]],records,(binding.parent_column,'_keyfield'),'postgres')
        with self.assertRaises(RuntimeError):
            section.require_seed_readback(encoded,records,(binding.parent_column,),'postgres')

    def test_pg_section_key_requires_clustered_nonprimary_exact_index(self):
        binding=section.Binding('_reference10','_reference10_vt12',12,13,14)
        name=binding.section+'_sk'
        index={'indexname':name,'indexdef':f'CREATE UNIQUE INDEX {name} ON public.{binding.section} USING btree ({binding.parent_column}, _keyfield)',
               'unique':True,'clustered':True,'primary':False,'valid':True,'plain':True,'keys':2,'columns':2}
        section.require_pg_index_facts([index],binding)
        for changed in ({'clustered':False},{'primary':True},{'valid':False},{'plain':False},{'keys':1},{'columns':3}):
            with self.assertRaises(RuntimeError):
                section.require_pg_index_facts([{**index,**changed}],binding)
        with self.assertRaises(RuntimeError):
            section.require_pg_index_facts([index,index],binding)

    def test_seed_timestamp_snapshot_shape_is_exact(self):
        value='4026-12-01T01:02:03'
        section.require_seed_value('_date_time',value,{'datetime':value+'.0000000'},'mssql')
        section.require_seed_value('_date_time',value,value,'postgres')
        for observed in (value,{'datetime':value},{'datetime':value+'.0000001'},{'datetime':value+'.0000000','extra':True}):
            with self.assertRaises(RuntimeError):
                section.require_seed_value('_date_time',value,observed,'mssql')
        with self.assertRaises(RuntimeError):
            section.require_seed_value('_date_time',value,value+'.000001','postgres')
        section.require_seed_value('_lineno13',2,2,'mssql')
        with self.assertRaises(RuntimeError):
            section.require_seed_value('_lineno13',2,{'decimal':'2'},'mssql')

    def test_dbnames_append_preserves_complete_prior_order(self):
        owner=section.OWNERS[0]
        ledger=[('atom','14'),[('atom','2'),[('atom',str(owner.section_id)),'VT',('atom','12')],
                                [('atom',str(owner.stable_id)),'Fld',('atom','14')]]]
        new=section.project_dbnames(ledger,owner.new_id,15)
        self.assertEqual(new[1][1:-1],ledger[1][1:])
        self.assertEqual(new[1][-1],[('atom',str(owner.new_id)),'Fld',('atom','15')])
        with self.assertRaises(RuntimeError):
            section.project_dbnames(ledger,owner.new_id,13)
        with self.assertRaises(RuntimeError):
            section.project_dbnames(ledger,owner.stable_id,15)

    def test_pg_section_finalizes_current_replay_before_next_transition(self):
        # No filesystem/SQL work: this is the inherited custody-call contract.
        case=Mock()
        case.backend='postgres'
        case.run=section.LAB/'synthetic-section-flow-not-created'
        recovery=case.run/'candidate-data/config-apply-recovery'
        previous=recovery/'postgres-publication-'/'previous'
        replay=recovery/'postgres-publication-'/'replay'
        old_bound={'artifact':previous}
        new_bound={'artifact':replay}
        case.artifact_paths.return_value=(recovery,set())
        case.checked_pg_artifact_paths.side_effect=[
            (recovery,set()),(recovery,{previous}),(recovery,set()),
            (recovery,{replay}),(recovery,{replay})]
        case.bind_pg_artifact.side_effect=[old_bound,new_bound]
        case.require_pg_artifact_census.side_effect=lambda root,expected,actual: self.assertEqual(expected,actual)
        case.verify_transition.return_value=65
        case.export_check.return_value=({'source':'id'},{'source':'version'})
        case.capture.return_value={'public':'same'}
        case.receipt={}
        owner=section.OWNERS[0]
        binding=section.Binding('_Reference10','_Reference10_VT12',12,13,14)
        with patch.object(section,'add_field',return_value={'new':b'xml'}),patch.object(section.REF,'write_tree'):
            section.Case.transition(case,{},({},{}),{},owner,binding)
        case.recover.assert_called_once_with('catalog-section-add-restore',previous)
        case.clean_pg_artifact.assert_called_once_with('catalog-section-add-recovered-artifact-cleanup',old_bound)
        case.finalize_pg_generation.assert_called_once_with('catalog-section-add-finalize',new_bound,{'public':'same'})
        self.assertEqual(case.bind_pg_artifact.call_count,2)
        # Never bind a new artifact after reading/verifying replay postimage.
        names=[(call[0],call.args[0] if call.args else None) for call in case.method_calls]
        self.assertLess(names.index(('bind_pg_artifact','catalog-section-add-replay-artifact')),
                        names.index(('capture','catalog-section-add-replayed')))


if __name__ == '__main__':
    unittest.main()
