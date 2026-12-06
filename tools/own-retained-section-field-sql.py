"""Own-only 8.3.27 retained Catalog/Document tabular-part field addition.

Exercises the already measured S1-E append-only operation, not 1529 allocation,
tabular-part deletion, arbitrary reference/composite fields or mixed edits.
All source operations use the sealed ibcmd-rs candidate. The existing strict
owned SQL custody and recovery helper is reused without changing its policy.
Dry run is the default; real execution needs explicit owned-target confirmation.
"""
import argparse
import copy
import importlib.util
import io
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
from typing import NamedTuple
import uuid
import xml.etree.ElementTree as ET

sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location('physical_owners', Path(__file__).with_name('own-retained-physical-owners-sql.py'))
PHYS = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PHYS)
REF, PG, OWN, SQL, LAB, HELPER, REPO = PHYS.REF, PHYS.PG, PHYS.OWN, PHYS.SQL, PHYS.LAB, PHYS.HELPER, PHYS.REPO
require = PHYS.require
PROFILE = '8.3.27.2214'
DONOR = 'Catalogs/CovBindingGoods.xml'
DONOR_SECTION = '117e8f9a-cf98-5224-b557-a36c061bf91d'
DONOR_ATTRIBUTE = 'cde0019e-63bb-5bee-921f-022e434e60bd'
DONOR_GENERATED = ('bf70a32c-3747-5320-8c24-b58be9577e80', 'ce78965c-5e3c-506e-aa71-84d4062d0de1',
                   '3cb4d230-9f2c-5004-ac04-e73dc17b62ec', '6bee3951-b74c-564e-8a16-163b4863165e')
MD = '{http://v8.1c.ru/8.3/MDClasses}'
SECTION_ATTRIBUTE_CLASS = '888744e1-b616-11d4-9436-004095e12fc7'
SECTION_CLASSES = {'Catalog': '932159f9-95b2-4e76-a8dd-8849fe5c5ded',
                   'Document': '21c53e09-8950-4b5e-a6a0-1054f1bbc274'}
OWNER_CLASSES = {'Catalog':'cf4abea6-37b2-11d4-940f-008048da11f9',
                 'Document':'061d872a-5787-460e-95ac-ed74ea3a3e84'}
RELATION = re.compile(r'_(?:reference|document)\d+(?:_vt\d+)?',re.I)


class Owner(NamedTuple):
    kind: str
    folder: str
    name: str
    stem: str
    section_name: str
    section_id: uuid.UUID
    stable_name: str
    stable_id: uuid.UUID
    new_name: str
    new_id: uuid.UUID


OWNERS = tuple(Owner(kind, kind+'s', 'CovTemplate', stem, 'Goods', uuid.UUID(int=base),
                     'StableText', uuid.UUID(int=base+1), 'NewText', uuid.UUID(int=base+2))
               for kind, stem, base in (('Catalog','Reference',0x81706000),('Document','Document',0x81706100)))


class Binding(NamedTuple):
    main: str
    section: str
    vt: int
    line: int
    stable: int

    @property
    def parent_column(self): return self.main.lower()+'_idrref'

    @property
    def line_column(self): return '_lineno'+str(self.line)

    @property
    def stable_column(self): return '_fld'+str(self.stable)


def owner_path(owner):
    return f'{owner.folder}/{owner.name}.xml'


def once(data, old, new):
    require(data.count(old)==1, 'nonunique synthetic section source anchor')
    return data.replace(old,new)


def one_block(data, tag, identity):
    blocks=re.findall(rb'<'+tag.encode()+rb' uuid="'+str(identity).encode()+rb'">[\s\S]*?</'+tag.encode()+rb'>',data)
    require(len(blocks)==1,'unbound synthetic member block')
    return blocks[0]


def initial_source(fixtures):
    result=REF.source_tree(REPO/'tests/fixtures/file-infobase/empty-xml-8.3.27')
    public=fixtures/'coverage'/PROFILE/'combined/native'
    donor=one_block((public/DONOR).read_bytes(),'TabularSection',DONOR_SECTION)
    for owner in OWNERS:
        original=(public/owner_path(owner)).read_bytes()
        require(original.count(b'<ChildObjects/>')==1,'unexpected public owner children')
        eol=b'\r\n' if b'\r\n' in original else b'\n'
        block=donor.replace(b'\r\n',b'\n').replace(b'\n',eol)
        block=once(block,DONOR_SECTION.encode(),str(owner.section_id).encode())
        block=once(block,DONOR_ATTRIBUTE.encode(),str(owner.stable_id).encode())
        for index,identity in enumerate(DONOR_GENERATED):
            block=once(block,identity.encode(),str(uuid.UUID(int=owner.section_id.int+10+index)).encode())
        require(block.count(b'CatalogTabularSection')==2 and block.count(b'CovBindingGoods.Goods')==2,'generated section type donor differs')
        block=block.replace(b'CatalogTabularSection', (owner.kind+'TabularSection').encode()).replace(b'CovBindingGoods.Goods',b'CovTemplate.Goods')
        block=once(block,b'<Name>Product</Name>',b'<Name>StableText</Name>')
        block=once(block,b'<LineNumberLength>9</LineNumberLength>',b'<LineNumberLength>5</LineNumberLength>')
        # Tabular-section property use belongs to Catalog only.
        if owner.kind=='Document':
            block=once(block,b'\t'*5+b'<Use>ForItem</Use>'+eol,b'')
        old=b'<v8:Type>cfg:CatalogRef.CovBindingProducts</v8:Type>'
        indent=b'\t'*8
        new=eol.join([b'<v8:Type>xs:string</v8:Type>',indent+b'<v8:StringQualifiers>',indent+b'\t<v8:Length>12</v8:Length>',
                      indent+b'\t<v8:AllowedLength>Variable</v8:AllowedLength>',indent+b'</v8:StringQualifiers>'])
        block=once(block,old,new)
        result[owner_path(owner)]=once(original,b'<ChildObjects/>',b'<ChildObjects>'+eol+b'\t\t\t'+block+eol+b'\t\t</ChildObjects>')
        section_members(result,owner)
    children=''.join(f'<{owner.kind}>{owner.name}</{owner.kind}>' for owner in OWNERS).encode()
    result['Configuration.xml']=once(result['Configuration.xml'],b'</ChildObjects>',children+b'</ChildObjects>')
    return result


def section_members(source,owner):
    root=ET.fromstring(source[owner_path(owner)])
    obj=root.find(MD+owner.kind)
    children=obj.find(MD+'ChildObjects') if obj is not None else None
    require(children is not None and len(children)==1,'unrepresented root member cohort')
    section=children[0]
    require(section.tag==MD+'TabularSection' and section.attrib=={'uuid':str(owner.section_id)},'section identity differs')
    props=section.find(MD+'Properties')
    require(props is not None and props.findtext(MD+'Name')==owner.section_name
            and props.findtext(MD+'LineNumberLength')=='5','section name or line length differs')
    require((props.findtext(MD+'Use')=='ForItem') if owner.kind=='Catalog' else props.find(MD+'Use') is None,'section Use differs')
    members=section.find(MD+'ChildObjects')
    require(members is not None and len(members) in (1,2),'unrepresented section membership')
    result=[]
    v8='{http://v8.1c.ru/8.1/data/core}'
    for child in members:
        require(child.tag==MD+'Attribute','unexpected section collection')
        p=child.find(MD+'Properties')
        typ=p.find(MD+'Type')
        qualification=typ.find(v8+'StringQualifiers')
        require(typ.findtext(v8+'Type')=='xs:string' and len(typ)==2 and qualification is not None
                and qualification.findtext(v8+'Length')=='12' and qualification.findtext(v8+'AllowedLength')=='Variable'
                and p.findtext(MD+'Indexing')=='DontIndex' and p.find(MD+'Synonym') is not None
                and len(p.find(MD+'Synonym'))==0,'not the measured primitive attribute scope')
        result.append((p.findtext(MD+'Name'),str(uuid.UUID(child.attrib['uuid']))))
    expected=[(owner.stable_name,str(owner.stable_id)),(owner.new_name,str(owner.new_id))]
    require(result==expected[:len(result)],'unexpected retained or new section identity')
    return result


def add_field(source,owner):
    require(len(section_members(source,owner))==1,'selected section already contains added field')
    path=owner_path(owner)
    original=source[path]
    section=one_block(original,'TabularSection',owner.section_id)
    attribute=one_block(section,'Attribute',owner.stable_id)
    add=once(once(attribute,str(owner.stable_id).encode(),str(owner.new_id).encode()),
             f'<Name>{owner.stable_name}</Name>'.encode(),f'<Name>{owner.new_name}</Name>'.encode())
    eol=b'\r\n' if b'\r\n' in section else b'\n'
    result=dict(source)
    result[path]=once(original,section,once(section,attribute,attribute+eol+b'\t'*5+add))
    require(len(section_members(result,owner))==2,'new section member is not bound')
    return result


def verify_pin(fixtures):
    fixtures=fixtures.resolve(strict=True)
    OWN.path_identity(fixtures)
    pointer=subprocess.check_output(['git','-C',str(REPO),'ls-tree','HEAD','tests/fixtures/1c-fixtures'],text=True,timeout=30).split()
    require(len(pointer)==4 and pointer[:2]==['160000','commit'],'source gitlink absent')
    pin=subprocess.check_output(['git','-C',str(fixtures),'rev-parse','HEAD'],text=True,timeout=30).strip()
    require(pin==pointer[2],'read-only public fixture pin differs')
    paths=[f'coverage/{PROFILE}/combined/native/{name}' for name in [DONOR,*map(owner_path,OWNERS)]]
    require(not subprocess.check_output(['git','-C',str(fixtures),'diff','--name-only','HEAD','--',*paths],text=True,timeout=30).strip(),
            'read-only selected fixture differs from pin')
    for path in paths:
        require(OWN.path_identity(fixtures/path)[0].is_relative_to(fixtures),'selected fixture escaped pin')
    return pin


def string_field(number):
    return field(f'Fld{number}','S',0x80000000|12)


def field(name,kind,first):
    a=lambda n:('atom',str(n))
    return [name,a(0),[a(1),[kind,a(first),a(0),'',a(0)]],'',a(0)]


def section_entry(binding):
    a=lambda n:('atom',str(n))
    main=binding.main[1:].lower()
    # SQL identifiers have lower-case spelling in binding; the native
    # schema stores case-sensitive allocation words, not SQL identifier text.
    owner=main.replace('reference','Reference').replace('document','Document')
    return [f'VT{binding.vt}','I',a(0),owner,[a(2),field(f'LineNo{binding.line}','N',5),string_field(binding.stable)],
            [a(0)],[a(0)],a(1),'S',[a(0)],[a(0)],'',a(0),a(0)]


def project_schema(old,binding,number):
    selected=[(i,t) for i,t in enumerate(old) if '_'+str(t[0]).lower()==binding.main.lower()]
    require(len(selected)==1,'unbound serialized section owner')
    at,entry=selected[0]
    require(entry[1]=='N' and len(entry)>5 and entry[5]==[('atom','1'),section_entry(binding)],'stored tabular section definition differs')
    require(number>max(binding.vt,binding.line,binding.stable),'new field is not append-only')
    edited=copy.deepcopy(entry)
    edited[5][1][4][0]=('atom','3')
    edited[5][1][4].append(string_field(number))
    result=old[:at]+old[at+1:]
    result.insert(len(result)-int(bool(result) and result[-1][0]=='ConfigChngR'),edited)
    return result


def require_section_rows(before,after,binding,number):
    keys={binding.parent_column,'_keyfield',binding.line_column,binding.stable_column}
    def mapped(rows,added):
        require_section_key_cohort(rows,(binding.parent_column,'_keyfield'))
        result={}
        for row in rows:
            require(set(row)==keys|({f'_fld{number}'} if added else set()),'section physical column membership differs')
            key=SQL.canonical([row[binding.parent_column],row['_keyfield']])
            require(key not in result,'duplicate section composite row key')
            if added: require(row[f'_fld{number}']=='','added string empty default differs')
            result[key]={name:row[name] for name in keys}
        require(len(result)==3,'section row census differs')
        return result
    require(mapped(before,False)==mapped(after,True),'retained section keys/line/values changed')


def require_xdto_properties(xml,owner,names):
    """Resolve QName values against the *actual* in-scope declarations.

    ElementTree resolves element names but deliberately leaves type attribute
    values untouched; checking the lexical value alone cannot establish its
    schema namespace. Check both original and projected property scopes.
    """
    target=f'{owner.kind}TabularSectionRow.{owner.name}.{owner.section_name}'
    root_tag=PHYS.XDTO_NS+'model'
    package_tag=PHYS.XDTO_NS+'package'
    object_tag=PHYS.XDTO_NS+'objectType'
    property_tag=PHYS.XDTO_NS+'property'
    scopes=[{}]
    path=[]
    pending={}
    found=[]
    selected=0
    try:
        for event, item in ET.iterparse(io.BytesIO(xml),events=('start-ns','start','end')):
            if event=='start-ns':
                prefix,uri=item
                require(prefix not in pending,'duplicate XDTO namespace declaration')
                pending[prefix]=uri
                continue
            if event=='start':
                scopes.append({**scopes[-1],**pending}); pending={}
                if not path:
                    require(item.tag==root_tag,'XDTO document has the wrong root namespace')
                if item.tag==object_tag and item.get('name')==target:
                    require(len(path)==2 and path[-1].tag==package_tag,'section object type outside XDTO package')
                    selected+=1
                if path and path[-1].tag==object_tag and path[-1].get('name')==target:
                    require(item.tag==property_tag and item.attrib=={'name':item.get('name'),'type':'xs:string'}
                            and scopes[-1].get('xs')==PHYS.XML_SCHEMA,'section property is not the scoped XML Schema string type')
                    found.append(item.get('name'))
                path.append(item)
            else:
                if len(path)>=2 and path[-2].tag==object_tag and path[-2].get('name')==target:
                    require(len(item)==0,'section XDTO property has nested content')
                path.pop(); scopes.pop()
    except ET.ParseError as error:
        raise RuntimeError('invalid complete XDTO XML') from error
    require(selected==1 and not path and found==names,'section XDTO owner/property census differs')


def project_xdto(before,owner):
    require_xdto_properties(before,owner,[owner.stable_name])
    needle=f'<objectType name="{owner.kind}TabularSectionRow.{owner.name}.{owner.section_name}">'.encode()
    require(before.count(needle)==1,'section XDTO owner is missing or ambiguous')
    start=before.index(needle)
    end=before.find(b'</objectType>',start)
    require(end>start,'unclosed section XDTO block')
    block=before[start:end]
    stable=f'\t\t\t<property name="{owner.stable_name}" type="xs:string"/>\r\n'.encode()
    added=f'\t\t\t<property name="{owner.new_name}" type="xs:string"/>\r\n'.encode()
    require(block.count(b'<property ')==1 and block.count(stable)==1,'section XDTO prior property differs')
    projected=before[:start]+once(block,stable,stable+added)+before[end:]
    require_xdto_properties(projected,owner,[owner.stable_name,owner.new_name])
    return projected


def project_registry(old,source,owner):
    owner_id=str(REF.metadata_id(source,owner.kind,owner_path(owner)))
    root=str(REF.metadata_id(source,'Configuration','Configuration.xml'))
    owners=[row for row in old if row[0]==owner_id]
    require(len(owners)==1 and owners[0][1:4]==(root,OWNER_CLASSES[owner.kind],owner.name),'retained root registry owner differs')
    sec=[row for row in old if row[0]==str(owner.section_id)]
    require(len(sec)==1 and sec[0][1:4]==(owner_id,SECTION_CLASSES[owner.kind],owner.section_name),'section registry owner differs')
    require([row for row in old if row[1]==owner_id]==sec,'unexpected root owner registry members')
    children=[row for row in old if row[1]==str(owner.section_id)]
    expected=(str(owner.stable_id),str(owner.section_id),SECTION_ATTRIBUTE_CLASS,owner.stable_name,[('atom','1'),('atom','0')],'0','0')
    require(children==[expected] and not any(row[0]==str(owner.new_id) for row in old),'section registry prior member differs')
    at=old.index(expected)+1
    require(not any(row[1]==str(owner.stable_id) for row in old),'section member is not a leaf')
    added=(str(owner.new_id),*expected[1:3],owner.new_name,*expected[4:])
    return old[:at]+[added]+old[at:]


def cdi_delta(before,after,owner,snapshot):
    ids,versions=before
    new_ids,new_versions=after
    root=owner.kind+'.'+owner.name
    parent=root+'.TabularSection.'+owner.section_name
    key=parent+'.Attribute.'+owner.new_name
    require(key not in ids and ids.get(parent)==(str(owner.section_id),root,False),'section CDI identity differs')
    # ConfigDumpInfo lists both inline section and section attribute as
    # children of the root descriptor; its dotted name binds the section.
    stable=parent+'.Attribute.'+owner.stable_name
    require(ids.get(stable)==(str(owner.stable_id),root,False),'section CDI stable member differs')
    expected=dict(ids); expected[key]=(str(owner.new_id),root,False)
    require(new_ids==expected,'unrelated CDI identities changed')
    require(new_versions[root] is not None and new_versions[root]!=versions[root]
            and all(new_versions[name]==value for name,value in versions.items() if name!=root),'unrelated CDI generation changed')
    PHYS.check_cdi_bindings(after,snapshot)


def project_dbnames(before,identity,number):
    require(isinstance(before,list) and len(before)==2 and PHYS.atom(before[0])==str(number-1),
            'invalid append-only DBNames header')
    entries=before[1]
    require(isinstance(entries,list) and entries and PHYS.atom(entries[0])==str(len(entries)-1)
            and all(isinstance(entry,list) and len(entry)==3 for entry in entries[1:]),'invalid full DBNames ledger')
    require(not any(PHYS.atom(entry[0]).lower()==str(identity) and entry[1]=='Fld' for entry in entries[1:]),'new field already allocated')
    expected=copy.deepcopy(before)
    expected[0]=('atom',str(number))
    expected[1][0]=('atom',str(len(entries)))
    expected[1].append([('atom',str(identity)),'Fld',('atom',str(number))])
    return expected


def bind(snapshot,source,owner):
    identity=REF.metadata_id(source,owner.kind,owner_path(owner))
    main='_'+owner.stem.lower()+str(PG.allocation(snapshot,identity,owner.stem))
    vt=PG.allocation(snapshot,owner.section_id,'VT')
    line=PG.allocation(snapshot,owner.section_id,'LineNo')
    stable=PG.allocation(snapshot,owner.stable_id,'Fld')
    require(line==vt+1 and stable>line,'section allocation order differs')
    result=Binding(REF.relation(snapshot,main),REF.relation(snapshot,main+'_vt'+str(vt)),vt,line,stable)
    require(result.main.lower()==main and result.section.lower()==main+'_vt'+str(vt),'unbound physical section table')
    tables,_,_=PHYS.settled_schema(snapshot)
    # Project a hypothetical field just to validate the complete old nested
    # section shape. Do not use candidate postimages as the expectation.
    project_schema(tables,result,REF.allocation_rows(snapshot)[0]+1)
    return result


def seed_records(owner,binding):
    main,part=[],[]
    for i in (1,2):
        identity=bytes([i+16*(owner.kind=='Document')])*16
        record={'_idrref':identity,'_version':17+i,'_marked':i==2}
        if owner.kind=='Catalog':
            record.update(_code=f'C{i}',_description=f'Catalog{i}',_predefinedid=bytes(16))
        else:
            record.update(_date_time=f'4026-12-0{i}T01:02:03',_number=f'D{i}',_posted=i==2)
        main.append(record)
        # Identical local row key on two distinct owner identities proves
        # that the row copy binds the complete composite key, not key alone.
        part.append({binding.parent_column:identity,'_keyfield':bytes.fromhex('00000001'),
                     binding.line_column:i*2,binding.stable_column:f'Cell{i}'})
    # Also keep a second line under the first owner, with a distinct local
    # key. Either parent-only or key-only indexing would collapse one row.
    part.append({binding.parent_column:main[0]['_idrref'],'_keyfield':bytes.fromhex('00000002'),
                 binding.line_column:6,binding.stable_column:'Cell3'})
    return {binding.main:main,binding.section:part}


def require_section_key_cohort(rows,keys):
    require(len(keys)==2 and keys[1]=='_keyfield' and keys[0]!='_idrref' and keys[0].endswith('_idrref'),
            'section census requires both composite key columns')
    require(all(set(keys)<=set(row) for row in rows),'section composite key column missing')
    def canonical(value):
        return ('bytes',value.hex()) if isinstance(value,bytes) else ('sql',SQL.canonical(value))
    pairs=[tuple(canonical(row[key]) for key in keys) for row in rows]
    require(len(pairs)==len(set(pairs))==3 and len({pair[0] for pair in pairs})==2
            and len({pair[1] for pair in pairs})==2,'section seed composite key cohort differs')


def seed_wire_value(name,value,backend):
    if name=='_date_time':
        require(isinstance(value,str) and re.fullmatch(r'\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}',value),'unsupported seed timestamp')
        # The pinned MSSQL helper emits DateTime as an object containing all
        # seven fractional digits, while PostgreSQL row_to_json emits text.
        return {'datetime':value+'.0000000'} if backend=='mssql' else value
    if isinstance(value,bytes): return PHYS.row_bytes(value,backend)
    if isinstance(value,bool) and backend=='mssql': return PHYS.row_bytes(bytes([int(value)]),backend)
    return value


def require_seed_value(name,value,observed,backend):
    if name=='_version' and backend=='mssql':
        require(len(PHYS.binary_value(observed))==8,'seeded generated rowversion differs')
        return
    expected=seed_wire_value(name,value,backend)
    if type(expected) is int:
        # The helper serializes numeric/Decimal values directly as JSON
        # numbers, not an extra wrapper. An integral JSON number is exact.
        require(type(observed) in (int,float) and observed==expected,'seeded numeric value differs: '+name)
    else:
        require(type(observed) is type(expected) and observed==expected,'seeded typed value differs: '+name)


def require_seed_readback(actual,expected,keys,backend):
    if keys==('_idrref',): count=2
    else:
        require_section_key_cohort(expected,keys)
        require_section_key_cohort(actual,keys)
        count=3
    require(len(expected)==len(actual)==count,'seeded row census differs')
    require(all(set(row)==set(expected[0]) for row in [*expected,*actual]),'seeded row column census differs')
    expected_keys={SQL.canonical([seed_wire_value(k,row[k],backend) for k in keys]) for row in expected}
    observed={SQL.canonical([row[k] for k in keys]):row for row in actual}
    require(len(expected_keys)==len(observed)==count and set(observed)==expected_keys,'seeded identity census differs')
    for record in expected:
        row=observed[SQL.canonical([seed_wire_value(k,record[k],backend) for k in keys])]
        for name,value in record.items(): require_seed_value(name,value,row[name],backend)


def seed_statement(snapshot,table,records,backend,db):
    require(RELATION.fullmatch(table) and not REF.rows(snapshot,table),'section seed target is not an empty bound relation')
    require((backend=='postgres' and re.fullmatch(r'ibcmd817_registry_[0-9a-f]{8}',db))
            or (backend=='mssql' and re.fullmatch(r'ibcmd_rs_autonomy_817_[0-9a-f]{8}',db)), 'unbound owned seed database')
    columns=REF.catalog_for(snapshot['catalog'],table,True)['columns']
    key='column' if backend=='mssql' else 'column_name'
    names=[c[key] for c in columns]
    if '_vt' in table.lower():
        parent=table.lower().rsplit('_vt',1)[0]+'_idrref'
        require_section_key_cohort(records,(parent,'_keyfield'))
    else: require(len(records)==2,'main seed row census differs')
    require(all(set(r)=={n.lower() for n in names} for r in records),'section seed column census differs')
    if backend=='mssql' and '_version' in records[0]:
        versions=[c for c in columns if c[key].lower()=='_version']
        require(len(versions)==1 and versions[0]['type'].lower() in ('timestamp','rowversion'),'invalid main rowversion type')
        names=[n for n in names if n.lower()!='_version']
    target=f'[{db}].dbo.{PHYS.ident(table,backend)}' if backend=='mssql' else 'public.'+PHYS.ident(table,backend)
    return ('INSERT INTO '+target+' ('+','.join(PHYS.ident(n,backend) for n in names)+') VALUES '
            +','.join('('+','.join(PHYS.literal(r[n.lower()],backend) for n in names)+')' for r in records)+';')


def require_index(entries,binding,backend):
    expected=binding.section.lower()+'_sk'
    keys=[binding.parent_column,'_keyfield']
    if backend=='mssql':
        require(len(entries)==2,'unexpected subtable index census')
        actual=sorted(entries,key=lambda item:item['key_ordinal'])
        require([e['column'].lower() for e in actual]==keys and [e['key_ordinal'] for e in actual]==[1,2]
                and all(e['name'].lower()==expected and e['unique'] is True and e['kind']=='CLUSTERED'
                        and not e['primary'] and not e['included'] and not e['descending'] for e in actual),
                'subtable unique clustered composite key differs')
    else:
        require(len(entries)==1 and entries[0]['indexname']==expected and entries[0]['indexdef']==
                f'CREATE UNIQUE INDEX {expected} ON public.{binding.section} USING btree ({", ".join(keys)})',
                'subtable PostgreSQL composite index differs')


def require_pg_index_facts(entries,binding):
    require_index(entries,binding,'postgres')
    key=entries[0]
    # schema::implicit_indexes for the section emits _SK as unique and
    # clustered; the production PG physical verifier checks both attributes.
    require(set(key)=={'indexname','indexdef','unique','clustered','primary','valid','plain','keys','columns'}
            and key['unique'] is True and key['clustered'] is True and key['primary'] is False
            and key['valid'] is True and key['plain'] is True
            and type(key['keys']) is int and key['keys']==2 and type(key['columns']) is int and key['columns']==2,
            'PostgreSQL section index must be clustered, non-primary, complete and valid')


def require_added_column(before,after,number,backend):
    key='column' if backend=='mssql' else 'column_name'
    require(len(after)==len(before)+1 and after[:-1]==before,'retained section physical definition differs')
    col=after[-1]
    require(col[key].lower()==f'_fld{number}','new section field is not the last physical field')
    if backend=='mssql':
        require(col['type'].lower()=='nvarchar' and col['max_length']==24 and not col['nullable'], 'new section string type differs')
    else:
        require(col['udt_name']=='mvarchar' and col['udt_schema']=='public' and col['is_nullable']=='NO'
                and col['column_default'] is None and col['ordinal_position']==len(after)
                and col['is_identity']=='NO' and col['is_generated']=='NEVER','new PostgreSQL section field definition differs')


def require_source_section_columns(columns,binding,backend):
    key='column' if backend=='mssql' else 'column_name'
    require([column[key].lower() for column in columns]==[binding.parent_column,'_keyfield',binding.line_column,binding.stable_column],
            'source section column order differs')
    if backend=='mssql':
        require(all(not col['nullable'] for col in columns)
                and [(col['type'].lower(),col['max_length']) for col in columns[:2]]==[('binary',16),('binary',4)]
                and (columns[2]['type'].lower(),columns[2]['precision'],columns[2]['scale'])==('numeric',5,0)
                and (columns[3]['type'].lower(),columns[3]['max_length'])==('nvarchar',24),'source section physical type differs')
    else:
        require(all(col['is_nullable']=='NO' for col in columns)
                and [col['udt_name'] for col in columns]==['bytea','bytea','numeric','mvarchar']
                and columns[2]['numeric_precision']==5 and columns[2]['numeric_scale']==0,'source PostgreSQL section field types differ')


def require_main_rows(before,after,backend):
    key=lambda row:SQL.canonical(row['_idrref'])
    old,new=sorted(before,key=key),sorted(after,key=key)
    require(len(old)==len(new)==2 and len({key(r) for r in old})==2,'main owner row census differs')
    for a,b in zip(old,new,strict=True):
        require(set(a)==set(b) and all(b[k]==v for k,v in a.items() if k!='_version'), 'retained main owner data changed')
        require(b['_version']!=a['_version'] if backend=='mssql' else b['_version']==0,'main owner rebuild version differs')


class Case(PHYS.Case):
    def __init__(self,*args,**kwargs):
        super().__init__(*args,**kwargs)
        self.receipt['scope']='retained-section-primitive-27'

    def seed(self,initial,bindings):
        records={table:rows for owner,binding in zip(OWNERS,bindings,strict=True) for table,rows in seed_records(owner,binding).items()}
        self.custody('section-seed-custody',self.own_db)
        sql='\n'.join(seed_statement(initial,table,rows,self.backend,self.own_db.name) for table,rows in records.items())
        if self.backend=='mssql': self.ms('section-seed','SET NOCOUNT ON; '+sql)
        else: self.pg('section-seed',self.own_db.name,sql)
        seeded=self.capture('section-seeded')
        for table,expected in records.items():
            rows=REF.rows(seeded,table)
            keys=('_idrref',) if '_idrref' in expected[0] else (table.lower().rsplit('_vt',1)[0]+'_idrref','_keyfield')
            require_seed_readback(rows,expected,keys,self.backend)
        return seeded

    def main_primary(self,label,binding):
        if binding.main.lower().startswith('_document'):
            return PHYS.OWNER.Case.owner_primary(self,label,binding.main)
        return self.primary(label,binding.main)

    def pg_check_section(self,label,binding,number):
        if self.backend!='postgres': return
        self.custody(label+'-custody',self.own_db)
        require(RELATION.fullmatch(binding.section) and binding.section==binding.section.lower() and type(number) is int and number>0,'unbound section check')
        indexes=json.loads(self.pg(label+'-index',self.own_db.name,
            "SELECT coalesce(json_agg(json_build_object('indexname',k.relname,'indexdef',pg_get_indexdef(i.indexrelid),"
            "'unique',i.indisunique,'clustered',i.indisclustered,'primary',i.indisprimary,"
            "'valid',i.indisvalid AND i.indisready AND i.indislive,'plain',i.indpred IS NULL AND i.indexprs IS NULL,"
            "'keys',i.indnkeyatts,'columns',i.indnatts)),'[]'::json) FROM pg_index i JOIN pg_class k ON k.oid=i.indexrelid "
            f"WHERE i.indrelid='public.{binding.section}'::regclass;"))
        require_pg_index_facts(indexes,binding)
        data=self.pg(label+'-typmod',self.own_db.name,'SELECT format_type(a.atttypid,a.atttypmod) FROM pg_attribute a '
            f"WHERE a.attrelid='public.{binding.section}'::regclass AND a.attname='_fld{number}' AND a.attnum>0 AND NOT a.attisdropped AND a.attnotnull;")
        require(data in ('mvarchar(12)','public.mvarchar(12)'),'section physical string typmod differs')
        self.receipt[label]={'index':indexes[0],'string_typmod':data}
        self.record()

    def verify_transition(self,label,before,staged,after,source,owner,binding,pk):
        require(SQL.stage_empty(after),'section publication retained ConfigSave')
        touched={binding.main.lower(),binding.section.lower()}
        delta=SQL.differences(before,after)
        require({n.lower() for n in delta['nonservice_tables_changed']}<=touched|{'dbschema','schemastorage'},'unrelated application relation changed')
        require(PHYS.OWNER.other_catalog(before['catalog'],touched)==PHYS.OWNER.other_catalog(after['catalog'],touched),'unrelated observed catalog changed')
        maximum,old,_=REF.allocation_rows(before)
        new_max,new,_=REF.allocation_rows(after)
        number=maximum+1
        require(new_max==number and new==old+[(str(owner.new_id),'Fld',number)],'section append-only allocation differs')
        old_ledger,new_ledger=[HELPER.brace_tree(SQL.param_plain(snapshot,'dbnames')) for snapshot in (before,after)]
        require(new_ledger==project_dbnames(old_ledger,owner.new_id,number),'complete DBNames ledger/order differs')
        old_models,old_storage,old_sha=PHYS.settled_schema(before)
        new_models,new_storage,new_sha=PHYS.settled_schema(after)
        require(old_storage==new_storage and new_models==project_schema(old_models,binding,number),'complete serialized schema delta differs')
        require_main_rows(REF.rows(before,binding.main),REF.rows(after,binding.main),self.backend)
        require_section_rows(REF.rows(before,binding.section),REF.rows(after,binding.section),binding,number)
        a,b=[REF.catalog_for(s['catalog'],binding.main,True) for s in (before,after)]
        require(a['columns']==b['columns'] and self.index_semantics(a['indexes'],binding.main,pk)==
                self.index_semantics(b['indexes'],binding.main,self.main_primary(label+'-main-pk',binding)), 'retained main catalog changed')
        a,b=[REF.catalog_for(s['catalog'],binding.section,True) for s in (before,after)]
        require_source_section_columns(a['columns'],binding,self.backend)
        require_added_column(a['columns'],b['columns'],number,self.backend)
        require_index(a['indexes'],binding,self.backend); require_index(b['indexes'],binding,self.backend)
        self.pg_check_section(label+'-section',binding,number)
        require(PHYS.registry_projection(SQL.registry_plain(after))==project_registry(PHYS.registry_projection(SQL.registry_plain(before)),source,owner),'complete registry projection differs')
        actual_xdto=PHYS.xdto_xml(after)
        require(actual_xdto==project_xdto(PHYS.xdto_xml(before),owner),'complete XDTO projection differs')
        require_xdto_properties(actual_xdto,owner,[owner.stable_name,owner.new_name])
        service=PHYS.service_delta(before,staged,after,owner,source)
        self.receipt[label]={'number':number,'main_rows':2,'section_rows':3,'stored_schema_before_sha256':old_sha,'stored_schema_after_sha256':new_sha,
                             'complete_schema_index_registry_xdto_and_nonservice_exact':True,'service':service}
        self.record()
        return number

    def export_check(self,label,expected,ids,owner,snapshot):
        out=self.run/(label+'-export')
        self.export(label+'-export',out)
        require(REF.source_tree(out)==expected,'canonical source differs from independently authored section edit')
        current=OWN.dump_info((out/'ConfigDumpInfo.xml').read_bytes(),self.profile)
        cdi_delta(ids,current,owner,snapshot)
        self.receipt[label+'-source']={'source_hashes':HELPER.hashes(expected),'metadata_identities':len(current[0]),'exact_cdi':True}
        self.record()
        self.clean_owned(label+'-export-cleanup',out,source=True)
        return current

    def transition(self,source,ids,before,owner,binding):
        label=owner.kind.lower()+'-section-add'
        target=add_field(source,owner)
        authored=self.run/(label+'-source')
        REF.write_tree(authored,target)
        pk=self.main_primary(label+'-pre-pk',binding)
        self.pg_check_section(label+'-prior',binding,binding.stable)
        self.import_source(label+'-import',authored)
        staged=self.capture(label+'-staged')
        self.stage_change(label+'-stage-only',before,staged)
        self.clean_owned(label+'-source-cleanup',authored,source=True)
        backup=self.own_db.directory/(label+'.bak') if self.backend=='mssql' else None
        if self.backend=='postgres':
            root,prior=self.checked_pg_artifact_paths()
            self.require_pg_artifact_census(root,set(),prior)
        else:
            root,prior=self.artifact_paths()
        self.structural_apply(label+'-apply',staged,backup)
        if self.backend=='postgres':
            _,artifacts=self.checked_pg_artifact_paths()
            current_pg=self.bind_pg_artifact(label+'-initial-artifact',artifacts)
        else:
            artifacts=set(root.iterdir())-prior if root.is_dir() else set()
        applied=self.capture(label+'-applied')
        number=self.verify_transition(label+'-verified',before,staged,applied,source,owner,binding,pk)
        after_ids=self.export_check(label,target,ids,owner,applied)
        self.apply(label+'-repeat',applied)
        self.exact(label+'-repeat-exact',applied,self.capture(label+'-repeated'))
        if backup:
            self.restore_backup(backup,prefix=label+'-restore')
        else:
            self.verify_pg_artifact(current_pg)
            self.require_pg_namespace(label+'-restore-present',current_pg,True)
            self.recover(label+'-restore',current_pg['artifact'])
        self.exact(label+'-recovered-stage',staged,self.capture(label+'-recovered'))
        if self.backend=='postgres':
            self.require_pg_namespace(label+'-recovered-namespace',current_pg,False)
            self.clean_pg_artifact(label+'-recovered-artifact-cleanup',current_pg)
            artifacts.remove(current_pg['artifact'])
        replay_backup=self.own_db.directory/(label+'-replay.bak') if backup else None
        if self.backend=='postgres':
            root,earlier=self.checked_pg_artifact_paths()
            self.require_pg_artifact_census(root,set(),earlier)
        else:
            root,earlier=self.artifact_paths()
        self.structural_apply(label+'-replay',staged,replay_backup)
        if self.backend=='postgres':
            _,replay_artifacts=self.checked_pg_artifact_paths()
            current_pg=self.bind_pg_artifact(label+'-replay-artifact',replay_artifacts)
            artifacts|=replay_artifacts
        replay=self.capture(label+'-replayed')
        require(self.verify_transition(label+'-replay-verified',before,staged,replay,source,owner,binding,pk)==number,'recovery replay allocation differs')
        replay_ids=self.export_check(label+'-replay',target,ids,owner,replay)
        require(replay_ids[0]==after_ids[0],'recovery replay changed source identities')
        if self.backend=='postgres':
            expected={current_pg['artifact']}
            self.require_pg_artifact_census(root,expected,artifacts)
            _,observed=self.checked_pg_artifact_paths()
            self.require_pg_artifact_census(root,expected,observed)
            self.finalize_pg_generation(label+'-finalize',current_pg,replay)
        else:
            artifacts|=set(root.iterdir())-earlier if root.is_dir() else set()
            self.clean_owned(label+'-backup-cleanup',backup)
            self.clean_owned(label+'-replay-backup-cleanup',replay_backup)
            for index,artifact in enumerate(sorted(artifacts)):
                self.clean_owned(label+f'-artifact-{index}-cleanup',artifact)
        self.receipt[label+'-recovery']={'exact_recovery_repeat_and_replay':True}
        self.record()
        return target,replay_ids,replay

    def run_case(self):
        require(self.profile==PROFILE,'27 section field route only')
        authored=self.run/'baseline-source'
        initial_authored=initial_source(self.args.fixtures)
        REF.write_tree(authored,initial_authored)
        self.create(self.own_db)
        self.config('create',self.own_db,'create','--create-database','--locale=en_US')
        self.import_source('initial-import',authored)
        self.apply('initial-apply',self.capture('initial-stage'))
        initial=self.capture('initial-applied')
        self.clean_owned('initial-source-cleanup',authored,source=True)
        output=self.run/'baseline-export'
        self.export('baseline-export',output)
        source=REF.source_tree(output)
        require(set(source)==set(initial_authored),'initial canonical source inventory differs')
        for owner in OWNERS:
            require(len(section_members(source,owner))==1 and
                    REF.metadata_id(source,owner.kind,owner_path(owner))==REF.metadata_id(initial_authored,owner.kind,owner_path(owner)),
                    'canonical initial owner/section differs')
        ids=OWN.dump_info((output/'ConfigDumpInfo.xml').read_bytes(),PROFILE)
        PHYS.check_cdi_bindings(ids,initial)
        self.clean_owned('baseline-export-cleanup',output,source=True)
        _,artifacts=self.artifact_paths()
        for index,artifact in enumerate(sorted(artifacts)): self.clean_owned(f'initial-artifact-{index}-cleanup',artifact)
        bindings=tuple(bind(initial,source,owner) for owner in OWNERS)
        current=self.seed(initial,bindings)
        for owner,binding in zip(OWNERS,bindings,strict=True):
            source,ids,current=self.transition(source,ids,current,owner,binding)
        self.receipt.update(success=True,native_invocations=0,owner_families=2,recovery_scope='all')
        self.record()


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',required=True,type=Path)
    parser.add_argument('--binary-sha256',required=True)
    parser.add_argument('--commit',required=True)
    parser.add_argument('--fixtures',required=True,type=Path)
    parser.add_argument('--backend',choices=('mssql','postgres','all'),default='all')
    parser.add_argument('--profile',choices=(PROFILE,),default=PROFILE)
    parser.add_argument('--sqlcmd',type=Path,default=shutil.which('sqlcmd'))
    parser.add_argument('--execute',action='store_true')
    parser.add_argument('--confirm-owned-targets',action='store_true')
    args=parser.parse_args()
    # The existing case uses these options when managing the initial
    # physical state and its owned recovery artifacts.
    args.recovery_scope='all'
    args.register_only=args.same_owner=False
    require(__debug__ and os.name=='nt' and LAB.resolve(strict=True).drive.upper()=='F:','owned F lab required')
    PHYS.verify_cache_schema()
    args.binary=args.binary.resolve(strict=True)
    require(args.binary.name=='ibcmd-rs.exe' and HELPER.sha(args.binary)==args.binary_sha256.lower(),'sealed candidate differs')
    env={k:v for k,v in os.environ.items() if not k.upper().startswith(('IBCMD_','V8','ONEC','JAVA_','JDK_','EDT_'))}
    env['PATH']=''
    build=json.loads(subprocess.check_output([str(args.binary),'build-info'],env=env,timeout=30))
    require(build.get('package')=='ibcmd-rs' and build.get('commit')==args.commit and build.get('dirty') is False,'sealed build differs')
    args.native27=args.native85=args.binary
    args.fixtures=args.fixtures.resolve(strict=True)
    pin=verify_pin(args.fixtures)
    backends=('mssql','postgres') if args.backend=='all' else (args.backend,)
    if 'mssql' in backends:
        require(args.sqlcmd and args.sqlcmd.is_file(),'MSSQL custody tool unavailable')
        args.sqlcmd=args.sqlcmd.resolve(strict=True)
        for name,digest in SQL.SQL_HELPERS.items(): require(HELPER.sha(LAB/name)==digest,'MSSQL custody helper differs')
    else: args.sqlcmd=None
    if 'postgres' in backends:
        require(SQL.PG.is_file() and SQL.PG_ROOT.resolve(strict=True).is_relative_to(LAB.resolve()),'owned PostgreSQL unavailable')
    source=initial_source(args.fixtures)
    hashes=HELPER.hashes(source)
    peak=3*SQL.GIB
    eligible=shutil.disk_usage(LAB).free>=SQL.RESERVE+peak
    print(json.dumps({'cases':len(backends),'owners':2,'profile':PROFILE,'native_invocations':0,'eligible':eligible,'recovery_scope':'all'}),flush=True)
    if not args.execute: return 0
    require(args.confirm_owned_targets and eligible,'owned confirmation and reserve required')
    root=LAB/('own-retained-section-sql-'+uuid.uuid4().hex)
    root.mkdir()
    root_identity=OWN.path_identity(root)
    require(root_identity[0].parent==OWN.path_identity(LAB)[0],'run escaped owned lab root')
    print(root,flush=True)
    manifest={'build_info':build,'binary_sha256':args.binary_sha256.lower(),'runner_sha256':HELPER.sha(Path(__file__)),
              'custody_runner_sha256':HELPER.sha(Path(PHYS.__file__)),'fixture_commit':pin,'native_invocations':0,
              'scope':'retained-section-primitive-27','complete':False,'reserve_bytes':SQL.RESERVE,'peak_bytes':peak,'cases':[]}
    SQL.save(root/'manifest.json',manifest)
    for backend in backends:
        entry={'backend':backend,'profile':PROFILE,'success':False,'free_before_case':shutil.disk_usage(LAB).free,
               'peak_bytes':peak,'reserve_bytes':SQL.RESERVE}
        manifest['cases'].append(entry)
        SQL.save(root/'manifest.json',manifest)
        case=None
        cleanup_ok=False
        interrupted=False
        try:
            require(entry['free_before_case']>=SQL.RESERVE+peak,'next independent case exceeds reserve')
            case=Case(args,root,root_identity,backend,PROFILE,hashes,peak)
            entry.update(owned_targets=case.receipt['owned_targets'],case_path=str(case.run))
            SQL.save(root/'manifest.json',manifest)
            case.prepare()
            case.run_case()
        except (Exception,KeyboardInterrupt) as error:
            interrupted=isinstance(error,KeyboardInterrupt)
            entry['error']=str(error) or type(error).__name__
            if case is not None:
                case.receipt.update(success=False,error=entry['error'])
                if case.prepared: case.record()
        finally:
            try:
                if case is None:
                    entry['cleanup']={'status':'no resources created'}
                    cleanup_ok=True
                elif not case.prepared:
                    def persist_partial(receipt):
                        entry['cleanup']=receipt
                        SQL.save(root/'manifest.json',manifest)
                    cleanup_ok=case.cleanup_partial(persist_partial)
                else:
                    case.cleanup()
                    entry.update(success=case.receipt.get('success',False),cleanup=case.receipt['cleanup'],
                                 receipt_sha256=HELPER.sha(case.run/'manifest.json'))
                    cleanup_ok=OWN.cleanup_complete(case.receipt)
            except Exception as error:
                entry.update(success=False,cleanup_error=str(error))
            entry['free_after_case']=shutil.disk_usage(LAB).free
            SQL.save(root/'manifest.json',manifest)
        print(backend,PROFILE,entry['success'],entry.get('error'),flush=True)
        if not cleanup_ok or interrupted or not entry['success']:
            manifest['stopped_reason']='unconfirmed cleanup' if not cleanup_ok else 'case stopped; no retry'
            SQL.save(root/'manifest.json',manifest)
            print('manifest',root/'manifest.json',HELPER.sha(root/'manifest.json'),flush=True)
            return 1
    manifest['complete']=True
    SQL.save(root/'manifest.json',manifest)
    print('manifest',root/'manifest.json',HELPER.sha(root/'manifest.json'),flush=True)
    return 0


if __name__=='__main__':
    raise SystemExit(main())
