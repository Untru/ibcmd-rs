"""Own-only retained physical owner live matrix (#817).

One disposable database per backend/profile. Use public clean-room sources,
actual populated application relations, independently staged owner membership,
exact recovery, and custody/cleanup helpers from the retained reference runner.
Dry-run by default. No native platform process and no private source trees.
"""
import argparse
import base64
import difflib
import hashlib
import importlib.util
from itertools import islice
import io
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import uuid
import xml.etree.ElementTree as ET
import zlib

sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location(
    'retained_owners', Path(__file__).with_name('own-retained-reference-owners-sql.py'))
OWNER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(OWNER)
REF, PG, OWN, SQL, LAB, HELPER, REPO = (
    OWNER.REF, OWNER.PG, OWNER.OWN, OWNER.SQL, OWNER.LAB, OWNER.HELPER, OWNER.REPO)
require = REF.require

OWNERS = (
    ('ChartOfCharacteristicTypes', 'ChartsOfCharacteristicTypes', 'CovTemplate', 'Chrc'),
    ('ChartOfAccounts', 'ChartsOfAccounts', 'CovTemplate', 'Acc'),
    ('ChartOfCalculationTypes', 'ChartsOfCalculationTypes', 'CovTemplate', 'CKinds'),
    ('BusinessProcess', 'BusinessProcesses', 'CovTemplate', 'BPr'),
    ('Task', 'Tasks', 'CovTask', 'Task'),
)
REGISTER = ('InformationRegister', 'InformationRegisters', 'CovTemplate', 'InfoRg')
REGISTER_DIMENSION = ('CovDimension', uuid.UUID('bbfb1566-705e-5b54-9f04-5bd4a2f2e3ca'))
REGISTER_RESOURCE = ('StoredResource', uuid.UUID(int=0x81704001))
REGISTER_ANCHOR = ('StableRegisterReference', uuid.UUID(int=0x81704002))
REGISTER_ADDITION = ('NewRegisterReference', uuid.UUID(int=0x81704003))
ATTRIBUTES = tuple(('OwnerReference', uuid.UUID(int=0x87503101+i)) for i in range(len(OWNERS)))
ANCHOR = ('RetainedReference', uuid.UUID(int=0x87503110))
REGISTER_RELATION = re.compile(r'_inforg\d+',re.I)
RELATION = re.compile(r'(?:_(?:reference|chrc|acc|ckinds|ckindsdn|bpr|bprpoints|task)\d+(?:_(?:leadingck|displacedck))?|_inforg\d+)', re.I)
FIELD = re.compile(r'_[a-z][a-z0-9_]*', re.I)
DONOR_ID = '70c725c6-f28c-5078-aa6a-9abe0eac6aae'
TARGET = 'CatalogRef.CovTemplate'
EMPTY_REFERENCE = bytes(16)
# ibcmd-restructure-engine::storage's measured settled generation marker.
EMPTY_GENERATION = b'\xef\xbb\xbf{0,\r\n{0}\r\n}'
NAMES_TABLES = 'a07b62f0-1f01-484a-93d9-d42764cedac0.si'
CURRENT_CONFIG = 'http://v8.1c.ru/8.1/data/enterprise/current-config'
ENTERPRISE = 'http://v8.1c.ru/8.1/data/enterprise'
XML_SCHEMA = 'http://www.w3.org/2001/XMLSchema'
ATTRIBUTE_CLASSES = dict(zip((o[0] for o in OWNERS),(
    '31182525-9346-4595-81f8-6f91a72ebe06',
    '6e65cbf5-daa8-4d8d-bef8-59723f4e5777',
    '0dc22ad2-476a-4794-afae-cfa7ed251752',
    '87c988de-ecbf-413b-87b0-b9516df05e28',
    '8ddfb495-c5fc-46b9-bdc5-bcf58341bff0'),strict=True))
OWNER_CLASSES = dict(zip((o[0] for o in OWNERS),(
    '82a1b659-b220-4d94-a9bd-14d757b95a48',
    '238e7e88-3c5f-48b2-8a3b-81ebbecb20ed',
    '30b100d6-b29f-47ac-aec7-cb8ca8a54767',
    'fcd3404e-1523-48ce-9bc0-ecdb822684a1',
    '3e63355c-1378-4953-be9b-1deb5fb6bec5'),strict=True))
LAST_STANDARD = dict(zip((o[0] for o in OWNERS),(
    'PredefinedDataName','PredefinedDataName','PredefinedDataName','Started','Executed'),strict=True))
ATTRIBUTE_CLASSES[REGISTER[0]] = 'a2207540-1400-11d6-a3c7-0050bae0a776'
OWNER_CLASSES[REGISTER[0]] = '13134201-f60b-11d5-a3c7-0050bae0a776'
LAST_STANDARD[REGISTER[0]] = REGISTER_RESOURCE[0]
REGISTER_MEMBER_CLASSES = {'Resource':'13134202-f60b-11d5-a3c7-0050bae0a776',
                           'Attribute':ATTRIBUTE_CLASSES[REGISTER[0]],
                           'Dimension':'13134203-f60b-11d5-a3c7-0050bae0a776'}
XDTO_NS = '{http://v8.1c.ru/8.1/xdto}'
# Exact bootstrap CACHE_ORDER from ibcmd-restructure/service_cache.rs.
CACHE_ORDER = (
    '0b698dcd-501d-42d9-892d-5a9157bc996a.si','c4629235-4823-4320-b8b5-1d08f4c6d612.si',
    SQL.REGISTRY,'215d232c-9c9e-4f7c-8a87-142cd3797264.si',
    '2203278d-ef4f-4f68-98f1-feb257d53ecc.si','c40aafd6-c889-4229-807a-851d0bc5bc97.si',
    '42ed49cc-765d-4314-bc2d-af425af7bf13.si','59274b8d-4447-4bf4-9d29-bfa099a1de37.si',
    NAMES_TABLES,'c77bc206-5935-48ea-b32e-508a572d94f4.si',
    'cf8b5e0f-5e46-4cf4-bc6f-204eae2c4e8a.si','e05c0074-0404-4b7a-835e-9cacd405960e.si',
    PG.XDTO,'facbfffe-feb2-4d30-8930-a557b185e5c4.si',
    'fd1b2a86-b7df-4f32-84e2-befd4f3a2331.si','fe8acd6a-22c9-4b5a-aeae-232a1c8324cb.si',
)
CACHE_NAMES = frozenset(CACHE_ORDER)


def planned_targets(run_id, profiles, backends):
    """Names known before creation, distinct for every backend/profile.

    A fresh run UUID keeps the normal namespace; an explicit UUID permits
    a caller to register the exact disposable paths and database names in
    advance. The existing create/drop catalog and physical custody checks
    are still required and authoritative for actual ownership.
    """
    require(isinstance(run_id,uuid.UUID) and run_id.version==4, 'run id must be a UUIDv4')
    root=LAB/('own-retained-physical-sql-'+run_id.hex)
    result={}
    ids=set()
    for profile in profiles:
        require(profile in REF.PROFILES,'unknown planned profile')
        for backend in backends:
            require(backend in ('mssql','postgres'),'unknown planned backend')
            case_id=uuid.uuid5(run_id,backend+':'+profile).hex[:8]
            require(case_id not in ids,'duplicate proposed case identity')
            ids.add(case_id)
            prefix='ibcmd817_registry_' if backend=='postgres' else 'ibcmd_rs_autonomy_817_'
            result[backend,profile]={'id':case_id,'database':prefix+case_id,
                                     'directory':str(LAB/'sql'/case_id)}
    require(result,'empty case plan')
    return root,result


def verify_cache_schema():
    """Fail preflight for a hand-copied expectation that differs from the
    reviewed, typed native service schema. Never derive the expected value
    from a live database or silently relax a mismatching assertion."""
    schema=(Path(__file__).resolve().parents[1]/'crates/ibcmd-restructure/src/service_cache.rs').read_text(encoding='utf-8')
    declarations=dict(re.findall(r'pub const (\w+): &str = "([0-9a-f-]+\.si)";',schema))
    body=re.search(r'pub const CACHE_ORDER: &\[&str\] = &\[(.*?)\];',schema,re.S)
    require(body is not None,'typed service CACHE_ORDER declaration absent')
    keys=[part.strip().split('::')[-1] for part in body.group(1).split(',') if part.strip()]
    require(len(keys)==16 and len(set(keys))==16 and all(key in declarations for key in keys),
            'typed service CACHE_ORDER declaration differs')
    require(tuple(declarations[key] for key in keys)==CACHE_ORDER,
            'verifier cache names differ from the reviewed service schema')
    require(all(str(uuid.UUID(name[:-3]))==name[:-3] for name in CACHE_ORDER),
            'verifier cache identity is not a canonical UUID')


def path_for(owner):
    return f'{owner[1]}/{owner[2]}.xml'


def public_tree(fixtures, profile):
    return fixtures/'coverage'/profile/'combined/native'


def initial_source(fixtures, profile, register_only=False):
    require(profile in REF.PROFILES, 'unknown exact platform profile')
    scaffold = REPO/'tests/fixtures/file-infobase'/(
        'empty-xml-8.3.27' if profile == REF.PROFILES[0] else 'empty-xml-8.5.1')
    result = REF.source_tree(scaffold)
    public = public_tree(fixtures, profile)
    members = [('Catalog', 'Catalogs', 'CovTemplate', 'Reference'), *((REGISTER,) if register_only else OWNERS)]
    for owner in members:
        path = path_for(owner)
        descriptor = (public/path).read_bytes()
        if owner == REGISTER:
            require(descriptor.count(b'<Dimension uuid="'+str(REGISTER_DIMENSION[1]).encode()+b'">')==1,
                    'unexpected public register dimension')
        else:
            require(descriptor.count(b'<ChildObjects/>') == 1, 'unexpected public owner children')
        if owner[0] == 'ChartOfCalculationTypes':
            descriptor = HELPER.replace(descriptor, '<ActionPeriodUse>false</ActionPeriodUse>',
                                        '<ActionPeriodUse>true</ActionPeriodUse>', 'calculation action shape')
        result[path] = descriptor
    children = ''.join(f'<{kind}>{name}</{kind}>' for kind, _, name, _ in members)
    result['Configuration.xml'] = HELPER.replace(
        result['Configuration.xml'], '</ChildObjects>', children+'</ChildObjects>', 'owner membership')
    if register_only:
        # Seed one stable resource and one retained own attribute. The latter
        # is populated before the only added/retired member's lifecycle, so
        # the exact 1529 virgin ledger has no historical name reuse to guess.
        result=add_field(fixtures,profile,result,REGISTER,REGISTER_RESOURCE)
        path=path_for(REGISTER)
        descriptor=result[path]
        opening=f'<Attribute uuid="{REGISTER_RESOURCE[1]}">'.encode()
        require(descriptor.count(opening)==descriptor.count(b'</Attribute>')==1,'unexpected generated resource donor')
        result[path]=descriptor.replace(opening,opening.replace(b'Attribute',b'Resource')).replace(b'</Attribute>',b'</Resource>')
        result=add_field(fixtures,profile,result,REGISTER,REGISTER_ANCHOR)
        require_register_source(result)
    return result


def canonical_cct_attribute(attr,eol):
    # CharacteristicType Attribute uses the measured Indexing, Use order
    # (objects_export.rs), unlike the Catalog field used as a clean donor.
    pattern=rb'(?m)^([ \t]*<Use>ForItem</Use>)'+re.escape(eol)+rb'([ \t]*<Indexing>DontIndex</Indexing>)'+re.escape(eol)
    result,count=re.subn(pattern,lambda match:match[2]+eol+match[1]+eol,attr)
    require(count==1,'CCT donor property order differs from the measured translation')
    return result


def add_field(fixtures, profile, source, owner, attribute):
    name, identity = attribute
    require(re.fullmatch(r'[A-Za-z][A-Za-z0-9]+', name) and isinstance(identity, uuid.UUID),
            'unowned synthetic field')
    path = path_for(owner)
    original = source[path]
    donor = (public_tree(fixtures, profile)/'Catalogs/CovBindingProducts.xml').read_bytes()
    blocks = re.findall(rb'<Attribute uuid="'+DONOR_ID.encode()+rb'">.*?</Attribute>', donor, re.S)
    require(len(blocks) == 1, 'attribute donor differs')
    eol = b'\r\n' if b'\r\n' in original else b'\n'
    attr = blocks[0].replace(b'\r\n', b'\n').replace(b'\n', eol)
    attr = HELPER.replace(attr, DONOR_ID, str(identity), 'new attribute identity')
    attr = HELPER.replace(attr, '<Name>UnitOfMeasure</Name>', f'<Name>{name}</Name>', 'new attribute name')
    attr = HELPER.replace(attr, 'cfg:CatalogRef.CovBindingUnits', 'cfg:'+TARGET, 'reference target')
    if owner[0] != 'ChartOfCharacteristicTypes':
        attr = re.sub(rb'(?m)^\s*<Use>ForItem</Use>\r?\n', b'', attr)
        require(b'<Use>' not in attr, 'plain owner donor contains hierarchical usage')
    else:
        require(attr.count(b'<Use>ForItem</Use>') == 1, 'hierarchical attribute wrapper differs')
        attr=canonical_cct_attribute(attr,eol)
    require(attr.count(b'<Indexing>DontIndex</Indexing>') == 1 and str(identity).encode() not in original,
            'unexpected direct field index or identity')
    result = dict(source)
    if owner == REGISTER:
        # Register XML/registry order is Resource, Attribute, Dimension,
        # unlike its physical/XDTO-record order. The one pinned dimension
        # is the proved insertion anchor, not the end of ChildObjects.
        marker=eol+b'\t\t\t<Dimension uuid="'+str(REGISTER_DIMENSION[1]).encode()+b'">'
        require(original.count(marker)==1 and original.count(b'<ChildObjects>')==1,'unexpected register member group anchor')
        result[path]=original.replace(marker,eol+b'\t\t\t'+attr+marker)
    elif original.count(b'<ChildObjects/>') == 1:
        result[path] = original.replace(b'<ChildObjects/>',
            b'<ChildObjects>'+eol+b'\t\t\t'+attr+eol+b'\t\t</ChildObjects>')
    else:
        close = eol+b'\t\t</ChildObjects>'
        require(original.count(close) == 1 and original.count(b'<ChildObjects>') == 1,
                'unexpected own field collection')
        result[path] = original.replace(close, eol+b'\t\t\t'+attr+close)
    return result


def without_field(source, owner, attribute, original):
    """Use the exact preceding source image for this synthetic last-member edit."""
    path = path_for(owner)
    require(str(attribute[1]).encode() in source[path]
            and str(attribute[1]).encode() not in original[path], 'retired identity not in source')
    result = dict(source)
    result[path] = original[path]
    return result


def source_difference(expected,actual):
    changed=sorted(path for path in expected.keys()&actual.keys() if expected[path]!=actual[path])
    report={'missing':sorted(expected.keys()-actual.keys()),'extra':sorted(actual.keys()-expected.keys()),
            'changed':[{'path':path,'expected_sha256':hashlib.sha256(expected[path]).hexdigest(),
                        'actual_sha256':hashlib.sha256(actual[path]).hexdigest()} for path in changed]}
    # These trees are small generated public/synthetic fixtures. Retain only
    # the first XML difference, bounded, not another full source tree or DB.
    path=next((path for path in changed if path.endswith('.xml')),None)
    if path is not None:
        lines=difflib.unified_diff(expected[path].decode('utf-8-sig','replace').splitlines(),
                                   actual[path].decode('utf-8-sig','replace').splitlines(),
                                   fromfile='expected',tofile='actual',n=2)
        report['first_xml_difference']={'path':path,'diff':'\n'.join(islice(lines,80))[:8192]}
    return report


def xdto_xml(snapshot):
    wire = SQL.param_plain(snapshot, PG.XDTO).decode('utf-8-sig')
    prefix,suffix = '{2,1,\r\n{\r\n{#base64:', '}\r\n}\r\n}'
    require(wire.startswith(prefix) and wire.endswith(suffix), 'invalid XDTO wire envelope')
    return base64.b64decode(wire[len(prefix):-len(suffix)].replace('\r\r\n',''), validate=True)


def xdto_owner(xml,owner):
    tree=ET.fromstring(xml)
    for element in tree.iter(XDTO_NS+'objectType'):
        properties=[p.get('name') for p in element.findall(XDTO_NS+'property')]
        require(all(properties) and len(set(properties))==len(properties),'duplicate or unnamed XDTO property')
    found = [el for el in tree.iter(XDTO_NS+'objectType') if el.get('name') == xdto_type(owner)]
    require(len(found) == 1, 'missing exact XDTO owner')
    return [el.get('name') for el in found[0].findall(XDTO_NS+'property')]


def xdto_type(owner):
    return ('InformationRegisterRecord.' if owner==REGISTER else owner[0]+'Object.')+owner[2]


def owner_members(source,owner):
    root=ET.fromstring(source[path_for(owner)])
    local=lambda node:node.tag.rsplit('}',1)[-1]
    require(len(root)==1 and local(root[0])==owner[0],'invalid owner XML')
    children=[node for node in root[0] if local(node)=='ChildObjects']
    require(len(children)==1,'missing owner ChildObjects')
    result=[]
    for child in children[0]:
        kind=local(child)
        require(kind=='Attribute' or (owner==REGISTER and kind in ('Resource','Dimension')),'unexpected owner member')
        props=[node for node in child if local(node)=='Properties']
        require(len(props)==1,'invalid Attribute properties')
        names=[node.text for node in props[0] if local(node)=='Name']
        syn=[node for node in props[0] if local(node)=='Synonym']
        require(len(names)==len(syn)==1,'missing Attribute name or synonym')
        pairs=[]
        for item in syn[0]:
            fields={local(node):node.text or '' for node in item}
            require(local(item)=='item' and set(fields)=={'lang','content'},'invalid synonym item')
            pairs.append((fields['lang'],fields['content']))
        result.append((kind,names[0],str(uuid.UUID(child.get('uuid'))),pairs,props[0]))
    require(len({a[1] for a in result})==len(result) and len({a[2] for a in result})==len(result),'duplicate owner member')
    return result


def owner_attributes(source,owner):
    return [(name,identity,pairs) for kind,name,identity,pairs,_ in owner_members(source,owner) if kind=='Attribute']


def require_register_source(source):
    local=lambda node:node.tag.rsplit('}',1)[-1]
    owner=ET.fromstring(source[path_for(REGISTER)])[0]
    props=next(node for node in owner if local(node)=='Properties')
    def text(node,tag):
        values=[child.text or '' for child in node if local(child)==tag]
        require(len(values)==1,f'expected one register property {tag}')
        return values[0]
    for tag,value in [('InformationRegisterPeriodicity','Nonperiodical'),('WriteMode','Independent'),
                      ('EnableTotalsSliceFirst','false'),('EnableTotalsSliceLast','false'),('DataHistory','DontUse')]:
        require(text(props,tag)==value,f'register scope differs: {tag}')
    members=owner_members(source,REGISTER)
    require([(kind,name,identity) for kind,name,identity,_,_ in members]==[
        ('Resource',REGISTER_RESOURCE[0],str(REGISTER_RESOURCE[1])),
        ('Attribute',REGISTER_ANCHOR[0],str(REGISTER_ANCHOR[1])),
        ('Dimension',REGISTER_DIMENSION[0],str(REGISTER_DIMENSION[1]))], 'register baseline source member census/order differs')
    for kind,_,_,_,member in members:
        require(text(member,'Indexing')=='DontIndex','unexpected register member index')
        types=[node for node in member if local(node)=='Type']
        require(len(types)==1,'missing register type')
        if kind=='Dimension':
            require(text(member,'Master')=='false' and text(types[0],'Type')=='xs:string','register dimension is not ordinary string key')
            qualifiers=[node for node in types[0] if local(node)=='StringQualifiers']
            require(len(qualifiers)==1 and text(qualifiers[0],'Length')=='10' and text(qualifiers[0],'AllowedLength')=='Variable','register dimension string qualifier differs')
        else:
            require(text(types[0],'Type')=='cfg:'+TARGET,'register retained value is not the bound Catalog reference')
    return members


def xdto_delta(before,after,owner,attr,before_members,adding):
    old,new=xdto_owner(before,owner),xdto_owner(after,owner)
    name=attr[0]
    prior=[member[0] for member in before_members]
    if adding:
        anchor=prior[-1] if prior else LAST_STANDARD[owner[0]]
        require(name not in old and anchor in old,'XDTO insertion anchor differs')
        position=old.index(anchor)+1
        require(new==old[:position]+[name]+old[position:],'XDTO property order or membership differs')
        changed,expected=after,before
    else:
        require(prior and prior[-1]==name and name in old and new==[p for p in old if p!=name],
                'XDTO retirement membership differs')
        changed,expected=before,after
    needle=('<objectType name="'+xdto_type(owner)+'">').encode()
    require(changed.count(needle)==1,'owner XDTO block is ambiguous')
    start=changed.index(needle)
    end=changed.index(b'</objectType>',start)
    block=changed[start:end]
    line=(f'\t\t\t<property xmlns:d4p1="{CURRENT_CONFIG}" name="{name}" '
          f'type="d4p1:{TARGET}"/>\r\n').encode()
    require(block.count(line)==1,'new/retired XDTO property wire type, namespace or flags differ')
    require(changed[:start]+block.replace(line,b'',1)+changed[end:]==expected,
            'unrelated XDTO bytes changed')


def atom(token):
    require(isinstance(token,tuple) and len(token)==2 and token[0]=='atom','invalid brace atom')
    return token[1]


def registry_projection(data):
    root=HELPER.brace_tree(data)
    require(isinstance(root,list) and len(root)==3 and atom(root[0])=='4','invalid registry envelope')
    classes,records=root[1:]
    require(int(atom(classes[0]))==len(classes)-1 and int(atom(records[0]))*7==len(records)-1,'invalid registry census')
    classes=[str(uuid.UUID(atom(kind))) for kind in classes[1:]]
    require(len(set(classes))==len(classes),'duplicate registry class')
    seen=set()
    result=[]
    for at in range(1,len(records),7):
        identity,parent,kind,name,synonyms,f1,f2=records[at:at+7]
        identity,parent=str(uuid.UUID(atom(identity))),str(uuid.UUID(atom(parent)))
        kind=int(atom(kind))
        require(0<=kind<len(classes) and identity not in seen and uuid.UUID(identity).int
                and (uuid.UUID(parent).int==0 if not result else parent in seen),
                'invalid registry identity/parent/class')
        require(isinstance(name,str) and name,'invalid registry member name')
        seen.add(identity)
        result.append((identity,parent,classes[kind],name,synonyms,atom(f1),atom(f2)))
    require(classes==list(dict.fromkeys(row[2] for row in result)),'registry class order is not first-use canonical')
    return result


def registry_delta(before,after,owner,attr,source,target,adding):
    old,new=registry_projection(before),registry_projection(after)
    parent=str(REF.metadata_id(source,owner[0],path_for(owner)))
    root_id=str(REF.metadata_id(source,'Configuration','Configuration.xml'))
    owners=[r for r in old if r[0]==parent]
    require(len(owners)==1 and owners[0][1:4]==(root_id,OWNER_CLASSES[owner[0]],owner[2]),'registry owner binding differs')
    descriptor=target if adding else source
    members=owner_attributes(descriptor,owner)
    selected=[m for m in members if m[0]==attr[0] and m[1]==str(attr[1])]
    require(len(selected)==1 and members[-1]==selected[0],'registry member is not selected last own attribute')
    expected=(str(attr[1]),parent,ATTRIBUTE_CLASSES[owner[0]],attr[0],
              [('atom','1'),('atom',str(len(selected[0][2]))),*[list(pair) for pair in selected[0][2]]],'0','0')
    if adding:
        prior=owner_attributes(source,owner)
        anchor=prior[-1][1] if prior else parent
        if not prior and owner==REGISTER:
            resources=[identity for kind,_,identity,_,_ in owner_members(source,owner) if kind=='Resource']
            require(resources,'register registry first-attribute insertion has no retained Resource anchor')
            anchor=resources[-1]
        positions=[i for i,row in enumerate(old) if row[0]==anchor]
        require(len(positions)==1 and not any(row[0]==expected[0] for row in old),'registry insertion binding differs')
        at=positions[0]+1
        require(new==old[:at]+[expected]+old[at:],'complete registry addition projection differs')
    else:
        require(old.count(expected)==1 and new==[row for row in old if row!=expected],
                'complete registry retirement projection differs')


def field_column(number):
    require(type(number) is int and number > 0, 'invalid field number')
    return '_fld'+str(number)+'rref'


def bind_relations(snapshot, source):
    tables = {}
    for owner in OWNERS:
        identity = REF.metadata_id(source, owner[0], path_for(owner))
        number = PG.allocation(snapshot, identity, owner[3])
        tables[owner[0]] = REF.relation(snapshot, '_'+owner[3]+str(number))
    calc = tables['ChartOfCalculationTypes']
    bp = OWNERS[3]
    tables['LeadingCK'] = REF.relation(snapshot, calc+'_LeadingCK')
    tables['DisplacedCK'] = REF.relation(snapshot, calc+'_DisplacedCK')
    tables['Displacement'] = REF.relation(snapshot, '_CKindsDN'+str(PG.allocation(
        snapshot, REF.metadata_id(source, OWNERS[2][0], path_for(OWNERS[2])), 'CKindsDN')))
    tables['RoutePoints'] = REF.relation(snapshot, '_BPrPoints'+str(PG.allocation(
        snapshot, REF.metadata_id(source, bp[0], path_for(bp)), 'BPrPoints')))
    catalog = ('Catalog','Catalogs','CovTemplate','Reference')
    tables['Catalog'] = REF.relation(snapshot, '_Reference'+str(PG.allocation(
        snapshot, REF.metadata_id(source,catalog[0],path_for(catalog)),catalog[3])))
    require(len(set(tables.values())) == len(tables) and all(RELATION.fullmatch(name) for name in tables.values()),
            'ambiguous or out-of-scope physical owner relation')
    return tables


def bind_register_relations(snapshot,source):
    require_register_source(source)
    catalog=('Catalog','Catalogs','CovTemplate','Reference')
    tables={owner[0]:REF.relation(snapshot,'_'+owner[3]+str(PG.allocation(
        snapshot,REF.metadata_id(source,owner[0],path_for(owner)),owner[3]))) for owner in (REGISTER,catalog)}
    require(len(set(tables.values()))==2 and REGISTER_RELATION.fullmatch(tables[REGISTER[0]])
            and re.fullmatch(r'_reference\d+',tables['Catalog'],re.I),'unbound register/Catalog relation')
    numbers={role:PG.allocation(snapshot,spec[1],'Fld') for role,spec in
             [('dimension',REGISTER_DIMENSION),('resource',REGISTER_RESOURCE),('anchor',REGISTER_ANCHOR)]}
    require(all(type(n) is int and n>0 for n in numbers.values()) and len(set(numbers.values()))==3,
            'register member allocation aliases')
    require(not any(re.fullmatch(r'_inforg(?:opt|sf|sl)\d+',name,re.I) for name in snapshot['tables']),
            'unexpected independent register companion relation')
    return tables,numbers


def register_columns(numbers):
    require(set(numbers)=={'dimension','resource','anchor'} and len(set(numbers.values()))==3
            and all(type(n) is int and n>0 for n in numbers.values()),'invalid register physical field census')
    return {'dimension':f'_fld{numbers["dimension"]}',
            'resource':field_column(numbers['resource']),'anchor':field_column(numbers['anchor'])}


def register_seed_records(numbers):
    columns=register_columns(numbers)
    return {'Catalog':[
        {'_idrref':bytes([8+i])*16,'_version':17+i,'_marked':i==2,
         '_predefinedid':EMPTY_REFERENCE,'_code':f'R{i}','_description':f'Reference{i}'} for i in (1,2)],
        REGISTER[0]:[{columns['dimension']:f'Key{i}',columns['resource']:bytes([8+i])*16,
                      columns['anchor']:bytes([11-i])*16} for i in (1,2)]}


def register_schema_entry(number,numbers,reference):
    require(type(number) is int and number>0 and re.fullmatch(r'Reference\d+',reference),
            'unbound serialized register/reference relation')
    register_columns(numbers)
    a=lambda n:('atom',str(n))
    def field(role,kind,first,table='',last=0):
        return [f'Fld{numbers[role]}',a(0),[a(1),[kind,a(first),a(0),table,a(last)]],'',a(0)]
    dimension=field('dimension','S',0x80000000|10)
    values=[field(role,'R',0,reference,3) for role in ('resource','anchor')]
    index=['ByDims',a(1),[a(1),dimension[0]],a(1),a(0),a(0),[a(0)],a(0),a(0)]
    return [f'InfoRg{number}','N',a(number),'',[a(3),dimension,*values],[a(0)],
            [a(1),index],a(1),'S',[a(0)],[a(0)],'',a(0),a(0)]


def require_register_schema(snapshot,table,catalog,numbers):
    entries,_,_=settled_schema(snapshot)
    owner=[entry for entry in entries if '_'+entry[0].lower()==table.lower()]
    target=[entry for entry in entries if '_'+entry[0].lower()==catalog.lower()]
    require(len(owner)==len(target)==1,'serialized register/Catalog relation binding differs')
    match=re.fullmatch(r'_inforg(\d+)',table,re.I)
    require(match is not None,'invalid register relation')
    number=int(match[1])
    require(owner==[register_schema_entry(number,numbers,target[0][0])],
            'baseline register typed fields or ByDims differ')


def require_register_columns(entries,numbers,backend):
    columns=register_columns(numbers)
    key='column' if backend=='mssql' else 'column_name'
    require([entry[key].lower() for entry in entries]==list(columns.values()),'register physical field census/order differs')
    dimension=entries[0]
    if backend=='mssql':
        require(dimension['type'].lower()=='nvarchar' and dimension['max_length']==20
                and not dimension['nullable'],'MSSQL dimension string definition differs')
    else:
        require(dimension['data_type']=='USER-DEFINED' and dimension['udt_name']=='mvarchar'
                and dimension['udt_schema']=='public'
                and dimension['is_nullable']=='NO' and dimension['ordinal_position']==1
                and dimension['column_default'] is None and dimension['domain_name'] is None
                and dimension['domain_schema'] is None and dimension['is_identity']=='NO'
                and dimension['is_generated']=='NEVER' and dimension['generation_expression'] is None,
                'PostgreSQL dimension string definition differs')
    for at,column in enumerate(entries[1:],2):
        verify_reference_column(column,backend,at)


def require_register_index(entries,table,dimension,backend):
    require(REGISTER_RELATION.fullmatch(table) and re.fullmatch(r'_fld\d+',dimension)
            and len(entries)==1,'register exact one-index census differs')
    index=entries[0]
    if backend=='mssql':
        require(index['name'].lower()==table.lower()+'_1' and index['column'].lower()==dimension
                and index['unique'] is True and index['kind']=='CLUSTERED' and not index['primary']
                and not index['included'] and not index['descending'] and index['key_ordinal']==1,
                'MSSQL register ByDims is not the unique clustered dimension key')
    else:
        name=table.lower()+'_1'
        require(index['indexname']==name and index['indexdef']==
                f'CREATE UNIQUE INDEX {name} ON public.{table} USING btree ({dimension})',
                'PostgreSQL register ByDims physical definition differs')


def require_pg_register_index(facts,table,dimension):
    require(len(facts)==1,'unexpected PostgreSQL register index count')
    fact=facts[0]
    name=table+'_1'
    require(fact=={'name':name,'definition':f'CREATE UNIQUE INDEX {name} ON public.{table} USING btree ({dimension})',
                   'unique':True,'clustered':True,'primary':False,'valid':True},
            'PostgreSQL register key is not unique, clustered and valid')


def require_pg_register_dimension(facts,dimension):
    # 1C's mvarchar is an extension type, so information_schema's character
    # length is not a typmod witness. Match format_type as the apply adapter does.
    require(facts==[{'name':dimension,'type':'mvarchar(10)','not_null':True}],
            'PostgreSQL register dimension typmod or nullability differs')


def require_register_caches(snapshot,source):
    root=str(REF.metadata_id(source,'Configuration','Configuration.xml'))
    owner=str(REF.metadata_id(source,REGISTER[0],path_for(REGISTER)))
    registry=registry_projection(SQL.registry_plain(snapshot))
    declared=[row for row in registry if row[0]==owner]
    require(len(declared)==1 and declared[0][1:4]==(root,OWNER_CLASSES[REGISTER[0]],REGISTER[2]),
            'register registry owner binding differs')
    expected=[(identity,owner,REGISTER_MEMBER_CLASSES[kind],name,
               [('atom','1'),('atom',str(len(pairs))),*[list(pair) for pair in pairs]],'0','0')
              for kind,name,identity,pairs,_ in require_register_source(source)]
    require([row for row in registry if row[1]==owner]==expected,'register registry member order or identity differs')
    # QName-valued attributes remain lexical strings in ElementTree. Collect
    # scoped declarations so that sibling properties can rebind d4p1 to
    # different namespaces (Filter uses ENTERPRISE, Record CURRENT_CONFIG).
    namespaces={}
    scopes=[{}]
    pending={}
    parser=ET.iterparse(io.BytesIO(xdto_xml(snapshot)),events=('start-ns','start','end'))
    for event,element in parser:
        if event=='start-ns':
            prefix,uri=element
            pending[prefix]=uri
        elif event=='start':
            scopes.append({**scopes[-1],**pending} if pending else scopes[-1])
            pending.clear()
            if element.tag==XDTO_NS+'property':
                namespaces[element]=scopes[-1]
        else:
            scopes.pop()
    tree=parser.root
    def properties(category):
        found=[element for element in tree.iter(XDTO_NS+'objectType') if element.get('name')==
               f'InformationRegister{category}.{REGISTER[2]}']
        require(len(found)==1,'missing exact register XDTO type')
        result=[]
        for element in found[0].findall(XDTO_NS+'property'):
            prefix,separator,name=element.get('type','').partition(':')
            uri=namespaces[element].get(prefix)
            require(separator and prefix and name and ':' not in name and uri,
                    'register XDTO property QName is not bound')
            result.append((element.attrib,uri))
        return result
    require(properties('Record')==[
        ({'name':REGISTER_DIMENSION[0],'type':'xs:string'},XML_SCHEMA),
        ({'name':REGISTER_RESOURCE[0],'type':'d4p1:'+TARGET},CURRENT_CONFIG),
        ({'name':REGISTER_ANCHOR[0],'type':'d4p1:'+TARGET},CURRENT_CONFIG)], 'register Record XDTO differs')
    require(properties('RecordKey')==[({'name':REGISTER_DIMENSION[0],'type':'xs:string','lowerBound':'0'},XML_SCHEMA)],
            'register RecordKey XDTO differs')
    require(properties('RecordSet')==[({'name':'Filter','type':'d4p1:Filter'},ENTERPRISE),
            ({'name':'Record','type':'d4p1:InformationRegisterRecord.'+REGISTER[2],'lowerBound':'0','upperBound':'999999999'},CURRENT_CONFIG)],
            'register RecordSet XDTO differs')


def seed_records(tables):
    """Two linked, deterministic rows in each verified synthetic application relation."""
    calc_number = int(re.fullmatch(r'_ckinds(\d+)', tables['ChartOfCalculationTypes'], re.I)[1])
    calc_parent = tables['ChartOfCalculationTypes'].lower()+'_idrref'
    result = {kind: [] for kind in tables}
    for i in (1,2):
        ref = {kind: bytes([16*n+i])*16 for n,kind in enumerate(tables,1)}
        common = lambda kind: {'_idrref':ref[kind], '_version':17+i, '_marked':i==2}
        result['ChartOfCharacteristicTypes'].append({
            **common('ChartOfCharacteristicTypes'), '_predefinedid':EMPTY_REFERENCE,
            '_code':f'C{i}', '_description':f'Characteristic{i}', '_type':None})
        result['ChartOfAccounts'].append({
            **common('ChartOfAccounts'), '_predefinedid':EMPTY_REFERENCE,
            '_parentidrref':EMPTY_REFERENCE, '_code':f'A{i}', '_description':f'Account{i}',
            '_kind':i-1, '_offbalance':i==2})
        result['ChartOfCalculationTypes'].append({
            **common('ChartOfCalculationTypes'), '_predefinedid':EMPTY_REFERENCE,
            '_code':f'K{i}', '_description':f'Calculation{i}', '_baseasact':i==1})
        result['BusinessProcess'].append({
            **common('BusinessProcess'), '_date_time':f'4026-12-0{i}T01:02:03',
            '_number':f'P{i}', '_completed':i==2, '_headtaskrref':ref['Task'], '_started':True})
        result['Task'].append({
            **common('Task'), '_businessprocessrref':ref['BusinessProcess'],
            '_pointrref':ref['RoutePoints'], '_date_time':f'4026-12-0{i}T02:03:04',
            '_number':f'T{i}', '_name':f'Task{i}', '_executed':i==2})
        result['RoutePoints'].append({'_idrref':ref['RoutePoints'], '_routepointorder':i})
        result['Displacement'].append({'_ckrefrref':ref['ChartOfCalculationTypes'], '_displnumber':i})
        implicit = {calc_parent:ref['ChartOfCalculationTypes'], '_keyfield':i.to_bytes(4,'big')}
        result['LeadingCK'].append({**implicit, '_leadingcklineno':i,
            '_leadingckleadingck_type':b'\x07', '_leadingckleadingck_rtref':calc_number.to_bytes(4,'big'),
            '_leadingckleadingck_rrref':ref['ChartOfCalculationTypes'], '_predefinedleadingcktableline':False})
        result['DisplacedCK'].append({**implicit,'_displacedcklineno':i,
            '_displacedckdisplckrref':ref['ChartOfCalculationTypes'],'_predefineddisplcktableline':False})
        # A later populated own reference points to a real test object, not
        # an arbitrary nonexistent identifier.
        result['Catalog'].append({
            **common('Catalog'), '_idrref':bytes([8+i])*16,
            '_predefinedid':EMPTY_REFERENCE, '_code':f'R{i}', '_description':f'Reference{i}'})
    return result


def ident(name, backend):
    require(backend in ('mssql','postgres') and FIELD.fullmatch(name) is not None, 'unbound physical identifier')
    return '['+name+']' if backend == 'mssql' else '"'+name+'"'


def literal(value, backend):
    if value is None:
        return 'NULL'
    if isinstance(value, bool):
        return ('0x01' if value else '0x00') if backend == 'mssql' else str(value).lower()
    if type(value) is int:
        return str(value)
    if isinstance(value, bytes):
        return '0x'+value.hex() if backend == 'mssql' else "decode('"+value.hex()+"','hex')"
    require(isinstance(value,str) and re.fullmatch(r'[A-Za-z0-9:.-]+',value), 'unbound seed value')
    return ('N' if backend == 'mssql' else '')+"'"+value+"'"


def seed_statement(snapshot, table, records, backend, db):
    require(RELATION.fullmatch(table) is not None and not REF.rows(snapshot,table), 'seed relation is not empty and owned')
    require((backend=='mssql' and re.fullmatch(r'ibcmd_rs_autonomy_817_[0-9a-f]{8}',db))
            or (backend=='postgres' and re.fullmatch(r'ibcmd817_registry_[0-9a-f]{8}',db)),
            'unbound synthetic seed database')
    columns = REF.catalog_for(snapshot['catalog'],table,True)['columns']
    key = 'column' if backend == 'mssql' else 'column_name'
    names = [c[key] for c in columns]
    expected = set(records[0])
    require(set(name.lower() for name in names) == expected, f'{table}: unexpected seed column census')
    if backend == 'mssql' and '_version' in expected:
        versions = [c for c in columns if c[key].lower()=='_version']
        require(len(versions)==1 and versions[0]['type'].lower() in ('timestamp','rowversion'), 'invalid rowversion source')
        names = [name for name in names if name.lower()!='_version']
    target = '['+db+'].dbo.'+ident(table,backend) if backend=='mssql' else 'public.'+ident(table,backend)
    values = ['('+','.join(literal(record[name.lower()],backend) for name in names)+')' for record in records]
    return f'INSERT INTO {target} ('+','.join(ident(name,backend) for name in names)+') VALUES '+','.join(values)+';'


def row_bytes(value, backend):
    return {'binary':base64.b64encode(value).decode('ascii')} if backend=='mssql' else '\\x'+value.hex()


def binary_value(value):
    if isinstance(value,dict):
        require(set(value)=={'binary'},'unrecognized serialized SQL binary')
        return base64.b64decode(value['binary'],validate=True)
    require(isinstance(value,str) and value.startswith('\\x'),'unrecognized serialized SQL bytea')
    return bytes.fromhex(value[2:])


def settled_schema(snapshot):
    # The native idle protocol binds the main DBSchema bytes exactly to the
    # CurrentSchema of SchemaID 0. The other storage rows are not ours to edit.
    raw=REF.rows(snapshot,REF.relation(snapshot,'dbschema'))
    require(len(raw)==1 and set(raw[0])=={'serializeddata'},'unexpected DBSchema census')
    data=binary_value(raw[0]['serializeddata'])
    storage=REF.rows(snapshot,REF.relation(snapshot,'schemastorage'))
    rows={}
    for row in storage:
        require(set(row)=={'schemaid','status','currentschema','newgencreated','newgendropped'},
                'unknown SchemaStorage row shape')
        identity=row['schemaid']
        require(type(identity) is int and identity>=0 and identity not in rows,'ambiguous schema id')
        require(row['status']==100 and binary_value(row['newgencreated'])==EMPTY_GENERATION
                and binary_value(row['newgendropped'])==EMPTY_GENERATION,'schema generation not settled')
        rows[identity]=row
    require(0 in rows and binary_value(rows[0]['currentschema'])==data,
            'main CurrentSchema differs from DBSchema')
    root=HELPER.brace_tree(data)
    require(isinstance(root,list) and len(root)==2 and atom(root[0])=='0', 'unknown DBSchema envelope')
    tables=root[1]
    require(isinstance(tables,list) and tables and int(atom(tables[0]))==len(tables)-1,'invalid DBSchema table census')
    names=set()
    for table in tables[1:]:
        # Mirror the native TableView core, retaining every unparsed slot in
        # the exact comparison below. The field list is its documented slot.
        require(isinstance(table,list) and len(table)>=14 and isinstance(table[0],str)
                and table[0].lower() not in names and isinstance(table[4],list)
                and table[4] and int(atom(table[4][0]))==len(table[4])-1,
                'invalid or aliased serialized table/field census')
        names.add(table[0].lower())
    return tables[1:],{k:v for k,v in rows.items() if k!=0},hashlib.sha256(data).hexdigest()


def stored_schema_delta(before,after,main,catalog,number,adding):
    old,old_storage,old_digest=settled_schema(before)
    new,new_storage,new_digest=settled_schema(after)
    require(old_storage==new_storage,'unrelated settled SchemaStorage row changed')
    match=lambda table,relation:'_'+table[0].lower()==relation.lower()
    selected=[(i,t) for i,t in enumerate(old) if match(t,main)]
    refs=[t for t in old if match(t,catalog)]
    require(len(selected)==len(refs)==1,'stored schema does not bind the exact owner/reference target')
    at,entry=selected[0]
    require(entry[1]=='N' and refs[0][1]=='N','stored reference table class differs')
    # The retained single-reference FieldEntry has one typed reference and a
    # NOT NULL marker, as checked independently against the actual SQL DDL.
    field=[f'Fld{number}',('atom','0'),[('atom','1'),['R',('atom','0'),('atom','0'),refs[0][0],('atom','3')]],'',('atom','0')]
    old_fields=entry[4][1:]
    if adding:
        require(not any(f[0]==field[0] for f in old_fields),'stored own field already exists')
        fields=old_fields+[field]
    else:
        require(bool(old_fields) and old_fields[-1]==field,'stored retired own field type/order differs')
        fields=old_fields[:-1]
    edited=list(entry)
    edited[4]=[('atom',str(len(fields))),*fields]
    expected=old[:at]+old[at+1:]
    # DbSchema::insert_rebuilt moves the sole rebuilt owner just before the
    # final ConfigChngR, or to the end. Companion entries remain byte-typed exact.
    position=len(expected)-int(bool(expected) and expected[-1][0]=='ConfigChngR')
    expected.insert(position,edited)
    require(new==expected,'stored schema contains a change outside the exact selected physical field/rebuild')
    return {'before_sha256':old_digest,'after_sha256':new_digest,'idle_schema_storage_exact':True,
            'typed_field_and_unrelated_schema_exact':True}


def stable_rows(rows, *, omit_version=False):
    return sorted(SQL.canonical({key:value for key,value in row.items() if not(omit_version and key=='_version')})
                  for row in rows)


def cdi_key(owner, attribute):
    return owner[0]+'.'+owner[2]+'.Attribute.'+attribute[0]


def service_data(snapshot,table,name,required=True):
    rows=REF.rows(snapshot,REF.relation(snapshot,table))
    parts=[]
    for row in rows:
        if row['filename'].lower()!=name.lower():
            continue
        value=row['binarydata']
        if isinstance(value,dict):
            data=base64.b64decode(value['binary'],validate=True)
        else:
            require(isinstance(value,str) and value.startswith('\\x'),'unknown bytea spelling')
            data=bytes.fromhex(value[2:])
        require(len(data)==row['datasize'],'service row size differs')
        parts.append((row['partno'],data))
    if not parts and not required:
        return None
    parts.sort()
    require(parts and [n for n,_ in parts]==list(range(len(parts))),'incomplete service row')
    return b''.join(data for _,data in parts)


def inflate_complete(data):
    decoder=zlib.decompressobj(-15)
    value=decoder.decompress(data)+decoder.flush()
    require(decoder.eof and not decoder.unused_data and not decoder.unconsumed_tail,'invalid complete service stream')
    return value


def configuration_versions(snapshot):
    root=HELPER.brace_tree(inflate_complete(service_data(snapshot,'config','versions')))
    require(atom(root[0])=='1' and len(root)%2==0 and int(atom(root[1]))<=((len(root)-2)//2),'invalid configuration versions census')
    result={}
    for name,value in zip(root[2::2],root[3::2],strict=True):
        require(isinstance(name,str) and name.lower() not in result,'duplicate configuration version')
        result[name.lower()]=uuid.UUID(atom(value)).bytes_le.hex()+'00000000'
    require('' in result,'missing configuration generation')
    return result


def check_cdi_bindings(cdi,snapshot):
    identities,versions=cdi
    stored=configuration_versions(snapshot)
    for name,(identity,_,versioned) in identities.items():
        expected=stored.get(identity.lower()) if versioned else None
        require((not versioned or expected is not None) and versions[name]==expected,
                'ConfigDumpInfo generation is not its stored descriptor version')


def cdi_delta(before,after,owner,attr,adding,snapshot):
    ids,versions=before
    next_ids,next_versions=after
    key=cdi_key(owner,attr)
    owner_key=owner[0]+'.'+owner[2]
    expected=dict(ids)
    if adding:
        require(key not in expected,'unexpected existing CDI member')
        expected[key]=(str(attr[1]),owner_key,False)
    else:
        require(expected.get(key)==(str(attr[1]),owner_key,False),'retired CDI member differs')
        del expected[key]
    require(next_ids==expected,'complete ConfigDumpInfo identity/parent/version-presence differs')
    require(all(next_versions[name]==versions[name] for name in set(ids)&set(next_ids) if name!=owner_key),
            'unrelated ConfigDumpInfo generation changed')
    require(next_versions[owner_key]!=versions[owner_key] and next_versions[owner_key] is not None,
            'changed owner generation did not advance')
    check_cdi_bindings(after,snapshot)


def epoch_map(data,diagnostics=None):
    root=HELPER.brace_tree(data)
    require(atom(root[0])=='0' and len(root)==2+2*int(atom(root[1])),'invalid service epoch')
    pairs=[(name.lower(),uuid.UUID(atom(value))) for name,value in zip(root[2::2],root[3::2],strict=True)]
    names=[name for name,_ in pairs]
    if diagnostics is not None:
        diagnostics.update(ordered_names=names,missing=sorted(CACHE_NAMES-set(names)),
                           unexpected=sorted(set(names)-CACHE_NAMES),distinct_versions=len({v for _,v in pairs}),
                           nil_versions=sum(not v.int for _,v in pairs))
    require(tuple(names)==CACHE_ORDER
            and len(set(value for _,value in pairs))==16 and all(value.int for _,value in pairs),'service epoch census differs')
    return pairs


def mobile_delta(before,after):
    def read(data):
        fields=HELPER.brace_tree(data)
        count=int(atom(fields[0]))
        values=[uuid.UUID(atom(value)) for value in fields[1:]]
        require(len(values)<=count<=1000,'invalid mobile version census')
        return count,values
    count,old=read(before)
    new_count,new=read(after)
    capacity=min(max(count,len(old)+1),1000)
    require(new_count==capacity and len(new)==min(capacity,len(old)+1)
            and new[0].int and new[0] not in old and new[1:]==old[:capacity-1],'unrelated mobile version changed')


def service_delta(before,staged,after,owner,source,epoch_receipt=None):
    old,stage,new=map(SQL.service_payloads,(before,staged,after))
    require(old['config']==stage['config'] and old['params']==stage['params'] and old['files']==stage['files'],
            'staging changed active service payloads')
    promoted={key:value for key,value in stage['configsave'].items() if key[0]!='deleted'}
    replaced={name for name,_ in stage['configsave']}
    expected={key:value for key,value in old['config'].items() if key[0] not in replaced and key[0]!='deleted'}
    expected.update(promoted)
    require(new['config']==expected and not new['configsave'],'published Config is not the exact staged promotion')
    identity=str(REF.metadata_id(source,owner[0],path_for(owner)))
    changed={key[0] for key in expected.keys()|old['config'].keys() if expected.get(key)!=old['config'].get(key)}
    require(identity in changed and changed<={identity,'root','version','versions'},'unrelated Config payload changed')
    permitted={'dbnames','dbnamesversion-dbnames',SQL.REGISTRY,PG.XDTO,'siversions'}
    param_changes={key[0] for key in old['params'].keys()|new['params'].keys()
                   if old['params'].get(key)!=new['params'].get(key)}
    require({SQL.REGISTRY,PG.XDTO,'siversions','dbnamesversion-dbnames'}<=param_changes<=permitted,
            'unexpected Params payload changes')
    require(service_data(before,'params',NAMES_TABLES)==service_data(after,'params',NAMES_TABLES),'NamesTables stored bytes changed')
    def checked_epoch(side,snapshot):
        facts={}
        try:
            return epoch_map(service_data(snapshot,'params','siversions'),facts)
        finally:
            if epoch_receipt is not None:
                epoch_receipt(side,facts)
    pre,post=(checked_epoch(side,snapshot) for side,snapshot in (('before',before),('after',after)))
    renewed=not ({v for _,v in pre}&{v for _,v in post})
    if epoch_receipt is not None:
        epoch_receipt('renewal',{'same_order':[n for n,_ in pre]==[n for n,_ in post],'disjoint_generations':renewed})
    require([n for n,_ in pre]==[n for n,_ in post] and renewed,'service epoch not exactly renewed')
    name_versions=[HELPER.brace_tree(service_data(snapshot,'params','dbnamesversion-dbnames')) for snapshot in (before,after)]
    require(all(len(v)==2 and atom(v[0])=='0' and uuid.UUID(atom(v[1])).int for v in name_versions)
            and name_versions[0]!=name_versions[1],'DBNames generation did not renew')
    file_changes={key[0] for key in old['files'].keys()|new['files'].keys()
                  if old['files'].get(key)!=new['files'].get(key)}
    require(file_changes<={'mobileversions.dat'},'unrelated Files payload changed')
    old_mobile=service_data(before,'files','mobileversions.dat',required=False)
    new_mobile=service_data(after,'files','mobileversions.dat',required=False)
    require((old_mobile is None)==(new_mobile is None),'mobile versions presence changed')
    if old_mobile is not None:
        mobile_delta(old_mobile,new_mobile)
    return {'config':sorted(changed),'params':sorted(param_changes),'files':sorted(file_changes)}


def verify_reference_column(column,backend,expected_position):
    if backend=='mssql':
        require(column['type'].lower()=='binary' and column['max_length']==16 and not column['nullable']
                and column['precision']==column['scale']==0,'invalid observed MSSQL reference column')
    else:
        require(column['data_type']=='bytea' and column['udt_name']=='bytea' and column['udt_schema']=='pg_catalog'
                and column['is_nullable']=='NO' and column['column_default'] is None
                and column['domain_schema'] is None and column['domain_name'] is None
                and column['is_identity']=='NO' and column['is_generated']=='NEVER'
                and column['generation_expression'] is None and column['ordinal_position']==expected_position,
                'invalid PostgreSQL reference column definition or position')


def bound_route_point_drift_key(snapshot,table,backend):
    require(table.lower().startswith('_bprpoints') and RELATION.fullmatch(table),'unbound route point relation')
    catalog=REF.catalog_for(snapshot['catalog'],table,True)
    name_field='column' if backend=='mssql' else 'column_name'
    columns=[column for column in catalog['columns'] if column[name_field].lower()=='_idrref']
    require(len(columns)==1,'route point identity column missing or ambiguous')
    verify_reference_column(columns[0],backend,1)
    require(len(sorted_record_map(snapshot,table,'_idrref'))==2,'route point key census differs')
    return columns[0][name_field]


def drift_index_statements(target,index,key,backend):
    add=f'CREATE INDEX {ident(index,backend)} ON {target} ({ident(key,backend)});'
    drop=(f'DROP INDEX {ident(index,backend)} ON {target};' if backend=='mssql'
          else f'DROP INDEX public.{ident(index,backend)};')
    return add,drop


def sorted_record_map(snapshot,table,key_column='_idrref'):
    rows=REF.rows(snapshot,table)
    require(all(key_column in row for row in rows),'expected bound owner key column')
    result={SQL.canonical(row[key_column]):row for row in rows}
    require(len(rows)==len(result)==2,'expected two distinct populated owner rows')
    return result


def bound_fill_values(snapshot,table,catalog,number,backend,key_column='_idrref'):
    rows=sorted_record_map(snapshot,table,key_column)
    targets=sorted_record_map(snapshot,catalog)
    expected=[row_bytes(bytes([n])*16,backend) for n in (9,10)]
    require(set(targets)=={SQL.canonical(value) for value in expected},'synthetic target Catalog reference identities differ')
    column=field_column(number)
    keys=sorted(rows)
    if all(rows[key][column]==value for key,value in zip(keys,expected,strict=True)):
        expected.reverse()
    return dict(zip(keys,expected,strict=True))


def verify_fill_delta(before,after,table,number,mapping,backend,key_column='_idrref'):
    delta=SQL.differences(before,after)
    require(delta['catalog_equal'] and {n.lower() for n in delta['tables_changed']}=={table.lower()},
            'field population changed unrelated relations or catalog')
    old,new=sorted_record_map(before,table,key_column),sorted_record_map(after,table,key_column)
    require(set(old)==set(new)==set(mapping) and len(set(map(SQL.canonical,mapping.values())))==2,'field population identity mapping differs')
    column=field_column(number)
    for key in old:
        a,b=old[key],new[key]
        require(set(a)==set(b) and b[column]==mapping[key]
                and all(b[k]==v for k,v in a.items() if k not in (column,'_version')),
                'field population changed another retained cell or value mapping')
        if key_column=='_idrref':
            require(b['_version']!=a['_version'] if backend=='mssql' else b['_version']==a['_version'],
                    'field population rowversion mismatch')
        else:
            require('_version' not in a and '_version' not in b,'register unexpectedly has a rowversion')


def require_register_seed(snapshot,table,numbers,backend):
    columns=register_columns(numbers)
    records=register_seed_records(numbers)[REGISTER[0]]
    actual=sorted_record_map(snapshot,table,columns['dimension'])
    expected={SQL.canonical(row[columns['dimension']]):{
        key:row_bytes(value,backend) if isinstance(value,bytes) else value for key,value in row.items()}
        for row in records}
    require(actual==expected,'register key/resource/retained attribute seed differs')


def require_register_deleted(staged,attr,adding):
    row=service_data(staged,'configsave','deleted',required=not adding)
    if row is None:
        require(adding,'retirement is missing the staged inline deleted row')
        return
    actual=inflate_complete(row).decode('utf-8-sig').strip()
    expected='0' if adding else f'1,"{attr[1]}",1'
    require(actual==expected,'register staging deleted census or flag differs')


def absent(path):
    try:
        path.lstat()
    except FileNotFoundError:
        return True
    return False


def contained_directory(path,parent_identity):
    # Validate every component of a path below the saved lab root. Resolving
    # only the last directory can follow an intermediate junction unnoticed.
    root=parent_identity[0]
    path=Path(path).absolute()
    require(path!=root and path.is_relative_to(root),'directory outside owned lab root')
    require(OWN.path_identity(root)==parent_identity,'saved lab parent identity changed')
    cursor=root
    for part in path.relative_to(root).parts:
        require(part not in ('','.','..'),'ambiguous lab directory path')
        cursor=cursor/part
        identified=OWN.path_identity(cursor)
        require(identified[0]==cursor and cursor.is_dir(),'unsafe lab directory component')
    return identified


def valid_oid(value):
    return isinstance(value,str) and re.fullmatch(r'[1-9][0-9]*',value) and int(value)<=0xffffffff


def pg_artifact_binding(manifest,postimage,db,db_oid):
    # The sealed resident recovery format binds the database name/OID and the
    # actual closed namespace name/OID to one publication. Never infer the
    # finalization target from a directory or from a generic schema prefix.
    require(isinstance(manifest,dict) and isinstance(postimage,dict)
            and manifest.get('format')=='ibcmd-postgres-retained-recovery-v3',
            'not a retained PostgreSQL structural recovery artifact')
    populated=manifest.get('populated')
    require(isinstance(populated,dict) and isinstance(populated.get('lease'),dict),
            'retained PostgreSQL artifact has no lease')
    lease=populated['lease']
    database=lease.get('database')
    require(isinstance(database,dict) and database.get('name')==db and type(database.get('oid')) is int
            and str(database['oid'])==db_oid and valid_oid(db_oid)
            and database.get('address') in ('127.0.0.1','127.0.0.1/32')
            and database.get('port')==int(SQL.PG_PORT),'retained PostgreSQL artifact database identity differs')
    generation=lease.get('generation')
    require(isinstance(generation,list) and len(generation)==16
            and all(type(v) is int and 0<=v<=255 for v in generation),
            'invalid retained PostgreSQL generation identity')
    identity=uuid.UUID(bytes=bytes(generation))
    require(identity.int,'nil retained PostgreSQL generation identity')
    namespace=postimage.get('namespace')
    require(isinstance(namespace,dict) and namespace.get('lease')==lease and isinstance(namespace.get('seal'),dict),
            'retained PostgreSQL namespace is not bound to its sealed lease')
    seal=namespace['seal']
    require(set(seal)=={'postimage','public_generation'} and all(isinstance(value,list) and len(value)==32
            and all(type(v) is int and 0<=v<=255 for v in value) for value in seal.values()),
            'invalid retained PostgreSQL namespace seal')
    metadata=namespace.get('metadata')
    name='ibcmd_recovery_'+identity.hex
    require(isinstance(metadata,dict) and metadata.get('name')==name
            and type(metadata.get('oid')) is int and valid_oid(str(metadata['oid']))
            and type(lease.get('owner')) is int and valid_oid(str(lease['owner']))
            and metadata.get('owner')==lease['owner'] and metadata.get('closed') is True,
            'retained PostgreSQL namespace identity differs')
    return {'name':name,'oid':metadata['oid'],'owner':lease['owner']}


def pg_db_identity(rows,default):
    require(isinstance(rows,list) and len(rows)==1,'owned PostgreSQL database missing or ambiguous')
    row=rows[0]
    require(set(row)=={'oid','tablespace','occupied'} and valid_oid(row['oid'])
            and row['tablespace']==default and row['occupied']==[default],
            'PostgreSQL database is not confined to its exact pg_default occupancy')
    return row['oid']


def ms_db_identity(text):
    match=re.fullmatch(r'([1-9][0-9]*)\|(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{3})?)',text)
    require(match and int(match[1])>4,'MSSQL database creation identity absent or ambiguous')
    return int(match[1]),match[2]


class Case(OWNER.Case):
    def __init__(self,args,root,root_identity,backend,profile,source_hashes,peak):
        # Construction is non-mutating. prepare() records the newly owned
        # case identity immediately after mkdir, even if later work fails.
        self.args,self.backend,self.profile=args,backend,profile
        self.root_identity,self.peak=root_identity,peak
        self.case='register-fields' if getattr(args,'register_only',False) else 'physical-owner-fields'
        self.run=root/f'{backend}-{profile}-{self.case}'
        self.temp=self.run/'tmp'
        self.case_identity=None
        self.temp_identity=None
        self.lab_identity=OWN.path_identity(LAB)
        self.db_identity=None
        self.db_parent_identity=None
        self.db_catalog_identity=None
        self.pg_scope=None
        self.prepared=False
        self.create_attempted=False
        self.native_db,self.own_db=SQL.Owned(backend),SQL.Owned(backend)
        target=args.owned_targets[backend,profile]
        self.own_db.id=target['id']
        self.own_db.name=target['database']
        self.own_db.directory=Path(target['directory'])
        self.source,self.target,self.entry,self.target_entry,self.donor,self.cache=REPO,REPO,{'source':source_hashes},{'source':source_hashes},None,None
        self.native=args.binary
        self.allowed_executables=frozenset(p.resolve(strict=True) for p in (args.binary,SQL.PG,SQL.PS,args.sqlcmd)
                                           if p is not None and p.is_file())
        self.env=dict(os.environ,TEMP=str(self.temp),TMP=str(self.temp),LANG='en_US.UTF-8',
                      PGPORT=SQL.PG_PORT,PGCONNECTTIMEOUT='5',PGCLIENTENCODING='UTF8')
        self.receipt={'backend':backend,'profile':profile,'case':self.case,'source_identities':source_hashes,
                      'comparison_mode':'own_roundtrip','native_invocations':0,'steps':[],'snapshots':{},
                      'cleanup':{},'reserve_bytes':SQL.RESERVE,'peak_bytes':peak,
                      'free_before_case':shutil.disk_usage(LAB).free,
                      'owned_targets':{'candidate':{'database':self.own_db.name,
                        'directory':str(self.own_db.directory) if backend=='mssql' else None}}}

    def prepare(self):
        require(OWN.path_identity(self.run.parent)==self.root_identity
                and self.root_identity[0].parent==OWN.path_identity(LAB)[0],'case escaped owned lab run')
        require(absent(self.run) and absent(self.own_db.directory),'owned case path exists')
        require(shutil.disk_usage(LAB).free>=SQL.RESERVE+self.peak,'case exceeds reserve plus peak')
        self.run.mkdir()
        self.case_identity=OWN.path_identity(self.run)
        require(self.case_identity[0].parent==self.root_identity[0],'case identity escaped run')
        self.temp.mkdir()
        self.temp_identity=OWN.path_identity(self.temp)
        self.record()
        self.prepared=True

    def create(self,db):
        require(self.prepared and OWN.path_identity(self.run)==self.case_identity
                and OWN.path_identity(self.run.parent)==self.root_identity,'case identity changed before create')
        require(shutil.disk_usage(LAB).free>=SQL.RESERVE+self.peak,'case creation exceeds reserve plus peak')
        require(db is self.own_db and not self.create_attempted,'unexpected repeated database creation')
        if self.backend=='postgres':
            default=self.bind_pg('pg-cluster-create')
            # Explicit template/default storage; a template with foreign
            # occupied tablespaces is not an admissible disposable source.
            self.pg_catalog_identity('pg-template-custody','template0',default)
            require(self.pg('pg-absent','postgres',f"SELECT count(*) FROM pg_database WHERE datname='{db.name}';")=='0','PG base exists')
            self.create_attempted=True
            self.pg('pg-create','postgres',f'CREATE DATABASE {db.name} TEMPLATE template0 TABLESPACE pg_default;')
            db.created=True
            self.db_catalog_identity=self.pg_catalog_identity('pg-created-identity',db.name,default)
            self.db_identity=contained_directory(SQL.PG_ROOT/'base'/self.db_catalog_identity,self.pg_scope[0])
        else:
            require(self.ms('ms-absent',f"SET NOCOUNT ON; SELECT count(*) FROM sys.databases WHERE name=N'{db.name}';")=='0','MSSQL base exists')
            self.db_parent_identity=contained_directory(db.directory.parent,self.lab_identity)
            require(absent(db.directory),'MSSQL disposable directory already exists')
            self.create_attempted=True
            db.directory.mkdir()
            self.db_identity=contained_directory(db.directory,self.db_parent_identity)
            self.ms_helper('ms-create',db,'create')
            db.created=True
            self.db_catalog_identity=self.ms_catalog_identity('ms-created-identity',db)
        self.receipt['owned_targets']['candidate'].update(catalog_identity=self.db_catalog_identity,
                                                           physical_identity=list(map(str,self.db_identity)))
        self.record()
        self.custody('created-custody',db)

    def bind_pg(self,label,cleanup=False):
        super().bind_pg(label+'-data-directory',cleanup)
        cluster=contained_directory(SQL.PG_ROOT,self.lab_identity)
        base=contained_directory(SQL.PG_ROOT/'base',cluster)
        global_space=contained_directory(SQL.PG_ROOT/'global',cluster)
        links=contained_directory(SQL.PG_ROOT/'pg_tblspc',cluster)
        rows=json.loads(self.pg(label+'-tablespaces','postgres',
            "SELECT coalesce(json_agg(json_build_object('oid',oid::text,'name',spcname,'location',pg_tablespace_location(oid)) ORDER BY oid),'[]'::json) FROM pg_tablespace;",cleanup=cleanup))
        names=set()
        locations={}
        default=None
        for row in rows:
            oid,name,location=row['oid'],row['name'],row['location']
            require(valid_oid(oid) and oid not in locations and name not in names,'ambiguous PostgreSQL tablespace')
            names.add(name)
            if name in ('pg_default','pg_global'):
                require(location=='','unexpected built-in tablespace location')
                locations[oid]=base if name=='pg_default' else global_space
                if name=='pg_default':
                    default=oid
            else:
                require(isinstance(location,str) and Path(location).is_absolute(),'unresolved PostgreSQL tablespace location')
                physical=contained_directory(Path(location),self.lab_identity)
                link=links[0]/oid
                require(link.resolve(strict=True)==physical[0],'PostgreSQL tablespace link differs from catalog')
                locations[oid]=physical
        require({'pg_default','pg_global'}<=names and default is not None,'missing built-in tablespaces')
        # Detect orphan/extra tablespace mappings without ever deleting any.
        custom={row['oid'] for row in rows if row['name'] not in ('pg_default','pg_global')}
        require({path.name for path in links[0].iterdir()}==custom,'unclassified PostgreSQL tablespace link')
        scope=(cluster,base,global_space,links,locations,default)
        if self.pg_scope is None:
            self.pg_scope=scope
            self.receipt['pg_tablespace_custody']={oid:list(map(str,identity)) for oid,identity in locations.items()}
            self.record()
        require(self.pg_scope==scope,'saved PostgreSQL cluster/tablespace identities changed')
        return default

    def pg_catalog_identity(self,label,name,default,cleanup=False):
        require(name in ('template0',self.own_db.name),'unowned PostgreSQL database identity query')
        rows=json.loads(self.pg(label,'postgres',
            "SELECT coalesce(json_agg(json_build_object('oid',d.oid::text,'tablespace',d.dattablespace::text,"
            "'occupied',coalesce((SELECT json_agg(t.oid::text ORDER BY t.oid) FROM pg_tablespace t "
            "WHERE t.spcname<>'pg_global' AND d.oid IN (SELECT pg_tablespace_databases(t.oid))),'[]'::json))),'[]'::json) "
            f"FROM pg_database d WHERE d.datname='{name}';",cleanup=cleanup))
        return pg_db_identity(rows,default)

    def ms_catalog_identity(self,label,db,cleanup=False):
        return ms_db_identity(self.ms(label,
            "SET NOCOUNT ON; SELECT CONVERT(varchar(12),database_id)+'|'+CONVERT(varchar(33),create_date,126) "
            f"FROM sys.databases WHERE name=N'{db.name}';",cleanup=cleanup))

    def custody(self,label,db,cleanup=False):
        self.require_case_identity()
        require(db is self.own_db and db.created and self.db_identity is not None
                and self.db_catalog_identity is not None,'unbound owned SQL database')
        if self.backend=='postgres':
            default=self.bind_pg(label+'-cluster',cleanup)
            require(self.pg_catalog_identity(label+'-database',db.name,default,cleanup)==self.db_catalog_identity
                    and contained_directory(SQL.PG_ROOT/'base'/self.db_catalog_identity,self.pg_scope[0])==self.db_identity,
                    'PostgreSQL database OID or physical directory identity changed')
            if not cleanup:
                settings=json.loads(self.pg(label+'-default-settings',db.name,
                    "SELECT json_build_object('default',current_setting('default_tablespace'),'temp',current_setting('temp_tablespaces'));"))
                require(set(settings)=={'default','temp'} and all(value in ('','pg_default') for value in settings.values()),
                        'non-default effective PostgreSQL storage settings')
        else:
            require(contained_directory(db.directory,self.db_parent_identity)==self.db_identity,
                    'MSSQL directory identity changed')
            require(self.ms_catalog_identity(label+'-database',db,cleanup)==self.db_catalog_identity,
                    'MSSQL database id or creation time changed')
            return super().custody(label,db,cleanup)

    def call(self,label,argv,**kwargs):
        self.require_case_identity()
        if not kwargs.get('cleanup') or not absent(self.temp):
            require(self.temp_identity is not None and OWN.path_identity(self.temp)==self.temp_identity,
                    'saved case temporary directory identity changed')
        if self.backend=='mssql' and self.db_identity is not None and not absent(self.own_db.directory):
            require(contained_directory(self.own_db.directory,self.db_parent_identity)==self.db_identity,
                    'MSSQL directory identity changed before command')
        return super().call(label,argv,**kwargs)

    def pg(self,label,db,sql,*,cleanup=False,hash_only=False):
        require(db in ('postgres',self.own_db.name),'unowned PostgreSQL command target')
        if label=='candidate-drop':
            require(cleanup and db=='postgres' and sql==f'DROP DATABASE {self.own_db.name};','unexpected PostgreSQL drop')
            self.custody(label+'-recheck',self.own_db,cleanup=True)
            oid=self.db_catalog_identity
            default=self.pg_scope[-1]
            # Recheck the exact bound database/OID and active sessions in the
            # drop connection immediately before the ordinary DROP command.
            sql=("DO $$ BEGIN IF NOT EXISTS (SELECT 1 FROM pg_database "
                 f"WHERE datname='{self.own_db.name}' AND oid={oid} AND dattablespace={default}) "
                 f"OR EXISTS (SELECT 1 FROM pg_tablespace t WHERE t.spcname<>'pg_global' AND t.oid<>{default} "
                 f"AND {oid} IN (SELECT pg_tablespace_databases(t.oid))) "
                 f"OR EXISTS (SELECT 1 FROM pg_stat_activity WHERE datid={oid}) "
                 "THEN RAISE EXCEPTION 'owned PostgreSQL drop custody changed'; END IF; END $$;\n"+sql)
        return super().pg(label,db,sql,cleanup=cleanup,hash_only=hash_only)

    def ms_bound_guard(self,db):
        database_id,date=self.db_catalog_identity
        paths=[str(self.db_identity[0]/name).replace("'","''") for name in ('data.mdf','log.ldf')]
        # Recheck the exact file paths and saved creation identity in the
        # destructive command's own connection, not just a prior query.
        return ("SET NOCOUNT ON; "
             f"IF NOT EXISTS (SELECT 1 FROM sys.databases WHERE database_id={database_id} AND name=N'{db.name}' "
             f"AND CONVERT(varchar(33),create_date,126)='{date}') THROW 50000,'Owned database identity changed',1; "
             f"IF (SELECT COUNT(*) FROM sys.master_files WHERE database_id={database_id})<>2 OR NOT EXISTS (SELECT 1 FROM sys.master_files "
             f"WHERE database_id={database_id} AND type=0 AND UPPER(physical_name)=UPPER(N'{paths[0]}')) OR NOT EXISTS (SELECT 1 FROM sys.master_files "
             f"WHERE database_id={database_id} AND type=1 AND UPPER(physical_name)=UPPER(N'{paths[1]}')) THROW 50000,'Owned files changed',1; "
             f"IF EXISTS (SELECT 1 FROM sys.dm_exec_sessions WHERE is_user_process=1 AND database_id={database_id}) "
             "THROW 50000,'Owned database still has sessions',1; ")

    def ms_helper(self,label,db,operation,cleanup=False):
        if operation!='drop':
            return super().ms_helper(label,db,operation,cleanup)
        require(cleanup and db is self.own_db,'unexpected MSSQL drop')
        self.custody(label+'-recheck',db,cleanup=True)
        sql=self.ms_bound_guard(db)+f'DROP DATABASE [{db.name}];'
        return self.ms(label,sql,cleanup=True)

    def ms(self,label,sql,*,cleanup=False):
        if sql.startswith('RESTORE DATABASE '):
            require(sql.startswith(f'RESTORE DATABASE [{self.own_db.name}] FROM DISK='),'unowned MSSQL restore target')
            self.custody(label+'-final-custody',self.own_db,cleanup=cleanup)
            sql=self.ms_bound_guard(self.own_db)+sql
        return super().ms(label,sql,cleanup=cleanup)

    def restore_backup(self,backup,*,prefix='restore'):
        super().restore_backup(backup,prefix=prefix)
        self.custody(prefix+'-post-custody',self.own_db)

    def cleanup_partial(self,persist):
        receipt={'case_path':str(self.run),'database':self.own_db.name,'database_created':False,
                 'status':'not_created','free_before_cleanup':shutil.disk_usage(LAB).free}
        try:
            require(not self.prepared and not self.create_attempted,'partial cleanup cannot encompass a SQL operation')
            if self.case_identity is None:
                require(absent(self.run),'unproven partial case path retained')
            else:
                identity,details=OWN.scratch_inventory(self.run,self.root_identity)
                require(identity==self.case_identity,'partial case identity changed')
                receipt.update(status='planned',bytes=details['bytes'])
                persist(receipt)
                guard=subprocess.run([str(SQL.PS),'-NoProfile','-NonInteractive','-Command',
                    OWN.scratch_process_guard_script([identity[0]])],stdin=subprocess.DEVNULL,
                    capture_output=True,timeout=60,creationflags=subprocess.CREATE_NO_WINDOW)
                require(guard.returncode==0,'partial case process guard refused')
                OWN.remove_verified_scratch(self.run,self.root_identity,identity)
                receipt['status']='removed_verified'
        except Exception as error:
            receipt.update(status='retained_blocked',error=str(error))
            if 'bytes' not in receipt:
                receipt.update(bytes=None,size_unverified='path custody not established')
        finally:
            receipt['free_after_cleanup']=shutil.disk_usage(LAB).free
            persist(receipt)
        return receipt['status'] in ('not_created','removed_verified')

    def require_case_identity(self):
        require(self.case_identity is not None and OWN.path_identity(self.run)==self.case_identity
                and OWN.path_identity(self.run.parent)==self.root_identity
                and OWN.path_identity(LAB)==self.lab_identity,'saved owned case identity changed')

    def record(self):
        self.require_case_identity()
        return super().record()

    def cleanup_root(self,target):
        self.require_case_identity()
        roots=[self.case_identity]
        if self.backend=='mssql' and not absent(self.own_db.directory):
            require(self.db_identity is not None and OWN.path_identity(self.own_db.directory)==self.db_identity,
                    'saved SQL directory identity unavailable or changed')
            roots.append(self.db_identity)
        normalized=target.absolute()
        root=next((identity for identity in roots if normalized.is_relative_to(identity[0]) and normalized!=identity[0]),None)
        require(root is not None,'unowned cleanup target')
        cursor=normalized.parent
        while cursor!=root[0]:
            identity=OWN.path_identity(cursor)
            require(identity[0]==cursor and identity[0].is_relative_to(root[0]),'nested cleanup path changed or escaped')
            cursor=cursor.parent
        return root

    def clean_owned(self, label, target, *, source=False):
        self.cleanup_root(target)
        if absent(target):
            self.receipt.setdefault('cycle_cleanup',{})[label] = {
                'path':str(target),'bytes':0,'status':'already absent; verified absence',
                'free_after':shutil.disk_usage(LAB).free}
            self.record()
            return
        resolved = target.resolve(strict=True)
        parent = OWN.path_identity(target.parent)
        identity, details = OWN.scratch_inventory(target,parent,source=source)
        entry = {'path':str(resolved),'bytes':details['bytes'],'free_before':shutil.disk_usage(LAB).free,
                 'evidence_hashes':details['evidence_hashes'],'status':'planned'}
        self.receipt.setdefault('cycle_cleanup',{})[label] = entry
        self.record()
        try:
            self.call(label+'-idle',[SQL.PS,'-NoProfile','-NonInteractive','-Command',OWN.scratch_process_guard_script([resolved])],cleanup=True)
            OWN.remove_verified_scratch(target,parent,identity)
            entry['status']='removed; verified absence'
        except Exception as error:
            entry.update(status='blocked',error=str(error))
            self.record()
            raise
        finally:
            entry['free_after']=shutil.disk_usage(LAB).free
            self.record()

    def prune_scratch(self, *, retain_database=False):
        self.require_case_identity()
        if self.backend=='mssql' and not absent(self.own_db.directory):
            require(self.db_identity is not None and OWN.path_identity(self.own_db.directory)==self.db_identity,
                    'SQL scratch directory lacks original identity')
        blocked=[Path(entry['path']) for entry in self.receipt.get('cycle_cleanup',{}).values()
                 if entry['status']=='blocked']
        if not blocked:
            return super().prune_scratch(retain_database=retain_database)
        # Do not retry a denied exact deletion through its containing
        # directory. Drop custody has already been checked independently;
        # clean only disjoint owned targets and report the remaining scope.
        receipt={'complete':False,'retained':{},'free_before':shutil.disk_usage(LAB).free}
        self.receipt['cleanup']['scratch']=receipt
        targets=[entry for entry in self.run.iterdir() if OWN.disposable_case_entry(entry)]
        if self.backend=='mssql' and not absent(self.own_db.directory) and not retain_database:
            targets.extend(entry for entry in self.own_db.directory.iterdir() if entry.is_file()
                           and (entry.suffix.lower() in ('.json','.bak') or entry.name in ('data.mdf','log.ldf')))
        for index,target in enumerate(sorted(targets,key=lambda path:(path==self.temp,path))):
            resolved=target.resolve(strict=True)
            if any(resolved.is_relative_to(path) or path.is_relative_to(resolved) for path in blocked):
                _,details=OWN.scratch_inventory(target,OWN.path_identity(target.parent))
                receipt['retained'][str(resolved)]={'bytes':details['bytes'],'reason':'blocked exact deletion; not retried'}
            else:
                try:
                    self.clean_owned(f'final-disjoint-{index}',target)
                except Exception as error:
                    receipt['retained'][str(resolved)]={'reason':'disjoint cleanup blocked','error':str(error)}
        receipt['free_after']=shutil.disk_usage(LAB).free
        self.receipt['success']=False
        self.record()

    def capture(self,label):
        snapshot = super().capture(label)
        # The normalized census is hashed and discarded by PG.Case. The
        # raw MSSQL snapshot helper copies are no longer needed either.
        if self.backend=='mssql':
            for suffix in ('rows','catalog'):
                self.clean_owned(label+'-raw-'+suffix,self.own_db.directory/(label+'-'+suffix+'.json'))
        return snapshot

    def seed_all(self,snapshot,tables,records=None):
        records = seed_records(tables) if records is None else records
        self.custody('seed-all-custody',self.own_db)
        statements=[seed_statement(snapshot,tables[kind],rows,self.backend,self.own_db.name) for kind,rows in records.items()]
        sql='\n'.join(statements)
        if self.backend=='mssql':
            self.ms('seed-all','SET NOCOUNT ON; '+sql)
        else:
            self.pg('seed-all',self.own_db.name,sql)
        actual=self.capture('seeded')
        for kind,table in tables.items():
            rows=REF.rows(actual,table)
            require(len(rows)==len(records[kind]), f'{kind}: seeded row census differs')
            for name,value in records[kind][0].items():
                if isinstance(value,bytes):
                    require({SQL.canonical(row[name]) for row in rows}=={
                        SQL.canonical(row_bytes(entry[name],self.backend)) for entry in records[kind]},
                        f'{kind}: retained reference seed differs')
        return actual

    def primary(self,label,table):
        if self.backend!='postgres':
            return None
        require(RELATION.fullmatch(table) and table==table.lower(),'unbound primary key relation')
        self.custody(label+'-custody',self.own_db)
        if REGISTER_RELATION.fullmatch(table):
            require(table==self.register_table,'unbound register index relation')
            dimension=self.register_columns['dimension']
            require(re.fullmatch(r'_fld\d+',dimension),'unbound register dimension')
            facts=json.loads(self.pg(label,self.own_db.name,
                "SELECT coalesce(json_agg(json_build_object('name',k.relname,'definition',pg_get_indexdef(i.indexrelid),'unique',i.indisunique,'clustered',i.indisclustered,'primary',i.indisprimary,'valid',i.indisvalid AND i.indisready AND i.indislive AND i.indpred IS NULL AND i.indexprs IS NULL)),'[]'::json) FROM pg_index i JOIN pg_class k ON k.oid=i.indexrelid "
                f"WHERE i.indrelid='public.{table}'::regclass;"))
            require_pg_register_index(facts,table,dimension)
            column=json.loads(self.pg(label+'-dimension',self.own_db.name,
                "SELECT coalesce(json_agg(json_build_object('name',a.attname,'type',format_type(a.atttypid,a.atttypmod),'not_null',a.attnotnull)),'[]'::json) FROM pg_attribute a "
                f"WHERE a.attrelid='public.{table}'::regclass AND a.attname='{dimension}' AND a.attnum>0 AND NOT a.attisdropped;"))
            require_pg_register_dimension(column,dimension)
            self.receipt[label]={'index':facts[0],'dimension':column[0]}
            self.record()
            return None
        rows=json.loads(self.pg(label,self.own_db.name,
            "SELECT coalesce(json_agg(json_build_object('constraint',c.conname,'index',k.relname,'definition',pg_get_constraintdef(c.oid),'valid',c.convalidated AND i.indisvalid AND i.indisready,'primary',i.indisprimary,'unique',i.indisunique)),'[]'::json) FROM pg_constraint c JOIN pg_class k ON k.oid=c.conindid JOIN pg_index i ON i.indexrelid=k.oid "
            f"WHERE c.conrelid='public.{table}'::regclass AND c.contype='p';"))
        require(len(rows)<=1,'ambiguous primary constraint')
        if not rows:
            require('_' in table[1:], 'main reference relation lacks primary key')
            return None
        fact=rows[0]
        require(fact['definition']=='PRIMARY KEY (_idrref)' and fact['valid'] and fact['primary'] and fact['unique']
                and fact['constraint']==fact['index'] and re.fullmatch(re.escape(table)+r'(?:ng)?_pkey[0-9]*',fact['index']),
                'unmeasured primary key identity or semantics')
        self.receipt[label]=fact
        self.record()
        return fact['index']

    def index_semantics(self,entries,table,primary):
        if self.backend=='postgres':
            if primary is not None:
                primary_rows=[e for e in entries if e['indexname']==primary]
                require(len(primary_rows)==1 and primary_rows[0]['indexdef']==
                        f'CREATE UNIQUE INDEX {primary} ON public.{table} USING btree (_idrref)','physical PK differs')
            return sorted(SQL.canonical(entry) for entry in entries if entry['indexname']!=primary)
        return OWNER.Case.owner_indexes(self,entries,table,primary)

    def fill(self,label,table,number,before,catalog):
        require(RELATION.fullmatch(table) and re.fullmatch(r'_fld\d+rref',field_column(number)),
                'unbound populated field')
        self.custody(label+'-custody',self.own_db)
        field=ident(field_column(number),self.backend)
        key_column='_idrref'
        if REGISTER_RELATION.fullmatch(table):
            require(table==self.register_table,'unbound register field population')
            key_column=self.register_columns['dimension']
        mapping=bound_fill_values(before,table,catalog,number,self.backend,key_column)
        def binary_value(value):
            return base64.b64decode(value['binary'],validate=True) if isinstance(value,dict) else bytes.fromhex(value[2:])
        relation=(f'[{self.own_db.name}].dbo.' if self.backend=='mssql' else 'public.')+ident(table,self.backend)
        ref=ident(key_column,self.backend)
        def key_value(key):
            value=json.loads(key)
            return binary_value(value) if key_column=='_idrref' else value
        sql=' '.join(f'UPDATE {relation} SET {field}={literal(binary_value(value),self.backend)} '
                     f'WHERE {ref}={literal(key_value(key),self.backend)};'
                     for key,value in mapping.items())
        if self.backend=='mssql':
            self.ms(label,'SET NOCOUNT ON; '+sql)
        else:
            self.pg(label,self.own_db.name,sql)
        snapshot=self.capture(label+'-after')
        verify_fill_delta(before,snapshot,table,number,mapping,self.backend,key_column)
        self.receipt[label+'-proof']={'mapping':mapping,'rows':2,'only_selected_cells_changed':True}
        self.record()
        return snapshot

    def verify_transition(self,label,before,staged,after,owner,attr,source,target,tables,pk_before,adding):
        require(SQL.stage_empty(after),'publication left ConfigSave')
        main=tables[owner[0]]
        register=owner==REGISTER
        key_column=self.register_columns['dimension'] if register else '_idrref'
        if register:
            require(main==self.register_table,'unbound register transition')
            require_register_deleted(staged,attr,adding)
        touched=[main] + ([tables['LeadingCK'],tables['DisplacedCK']] if owner[0]=='ChartOfCalculationTypes' else [])
        touched_names={t.lower() for t in touched}
        delta=SQL.differences(before,after)
        require({name.lower() for name in delta['nonservice_tables_changed']}<=touched_names|{'dbschema','schemastorage'},
                'unrelated relation data changed')
        require(OWNER.other_catalog(before['catalog'],touched_names)==OWNER.other_catalog(after['catalog'],touched_names),
                'unrelated physical catalog changed')
        max_before,old_entries,holes=REF.allocation_rows(before)
        max_after,new_entries,_=REF.allocation_rows(after)
        if adding:
            number=(holes[0] if self.profile=='8.5.1.1529' and holes else max_before+1)
            require(set(new_entries)==set(old_entries)|{(str(attr[1]),'Fld',number)}
                    and max_after==max(max_before,number),'actual own-field global allocation differs')
        else:
            number=PG.allocation(before,attr[1],'Fld')
            require((max_before,old_entries,holes)==REF.allocation_rows(after),'retirement changed retained DBNames allocations')
            expected_values={SQL.canonical(row['_idrref']) for row in REF.rows(before,tables['Catalog'])}
            require({SQL.canonical(row[field_column(number)]) for row in REF.rows(before,main)}==expected_values
                    and len(expected_values)==2,'retirement not populated with both bound Catalog references')
        column=field_column(number)
        for table in touched:
            old=REF.rows(before,table)
            new=REF.rows(after,table)
            require(len(old)==len(new)==2,'expected populated owner/standard section rows')
            if table==main:
                old=sorted(old,key=lambda row:SQL.canonical(row[key_column]))
                new=sorted(new,key=lambda row:SQL.canonical(row[key_column]))
                if register:
                    require(len({row[key_column] for row in old})==2,'register dimension key is not distinct')
                for a,b in zip(old,new,strict=True):
                    require(set(b)==(set(a)|{column} if adding else set(a)-{column}),'owner column membership differs')
                    require((b[column]==row_bytes(EMPTY_REFERENCE,self.backend) if adding
                             else SQL.canonical(a[column]) in expected_values),'default/populated retired field differs')
                    require(all(b[k]==v for k,v in a.items() if k not in (column,'_version')),
                            'retained owner cells changed')
                    if register:
                        require('_version' not in a and '_version' not in b and '_idrref' not in a and '_idrref' not in b,
                                'register unexpectedly has reference-owner standard fields')
                    else:
                        require(b['_version']!=a['_version'] if self.backend=='mssql' else b['_version']==0,
                                'unexpected rebuilt rowversion policy')
            else:
                require(stable_rows(old)==stable_rows(new),'standard calculation subtable values changed')
            old_def=REF.catalog_for(before['catalog'],table,True)
            new_def=REF.catalog_for(after['catalog'],table,True)
            key='column' if self.backend=='mssql' else 'column_name'
            if table==main:
                newer,earlier=(new_def,old_def) if adding else (old_def,new_def)
                require([c for c in newer['columns'] if c[key].lower()!=column]==earlier['columns'],
                        'retained owner column definitions differ')
                selected=[c for c in newer['columns'] if c[key].lower()==column]
                require(len(selected)==1,'missing exact physical reference column')
                c=selected[0]
                require(newer['columns'][-1]==c,'field not in measured last own-field position')
                verify_reference_column(c,self.backend,len(earlier['columns'])+1)
            else:
                require(old_def['columns']==new_def['columns'],'calculation companion columns differ')
            primary_after=self.primary(label+'-pk-'+table.lower(),table)
            if register:
                require_register_index(old_def['indexes'],table,key_column,self.backend)
                require_register_index(new_def['indexes'],table,key_column,self.backend)
            require(self.index_semantics(old_def['indexes'],table,pk_before[table])==
                    self.index_semantics(new_def['indexes'],table,primary_after),'retained index semantics differ')
        xdto_delta(xdto_xml(before),xdto_xml(after),owner,attr,owner_attributes(source,owner),adding)
        registry_delta(SQL.registry_plain(before),SQL.registry_plain(after),owner,attr,source,target,adding)
        def epoch_receipt(side,facts):
            self.receipt[label+'-epoch-'+side]=facts
            self.record()
        service=service_delta(before,staged,after,owner,source,epoch_receipt)
        stored_schema=stored_schema_delta(before,after,main,tables['Catalog'],number,adding)
        # Unchanged companion data and indexes are included in complete
        # unrelated snapshots, also explicitly assert the expected row census.
        for kind in (() if register else ('LeadingCK','DisplacedCK','Displacement','RoutePoints')):
            table=tables[kind]
            require(len(REF.rows(after,table))==2,'companion rows lost')
        self.receipt[label]={'field':str(attr[1]),'number':number,'adding':adding,'touched':touched,
                             'rows':2,'unrelated_data_and_observed_catalog_exact':True,
                             'registry_xdto_exact_projection':True,'service_delta':service,
                             'stored_schema':stored_schema}
        self.record()
        return number

    def verify_export(self,label,target,cdi,owner,attr,adding,snapshot):
        out=self.run/(label+'-export')
        self.export(label+'-export',out)
        actual=REF.source_tree(out)
        if actual!=target:
            self.receipt[label+'-source-difference']=source_difference(target,actual)
            self.record()
        require(actual==target,'canonical owner source differs from the independently prepared edit')
        next_cdi=OWN.dump_info((out/'ConfigDumpInfo.xml').read_bytes(),self.profile)
        cdi_delta(cdi,next_cdi,owner,attr,adding,snapshot)
        self.receipt[label+'-source']={'source_sha256':HELPER.hashes(actual),'metadata_identities':len(next_cdi[0]),
                                      'exact_identities_and_generations':True}
        self.record()
        self.clean_owned(label+'-export-cleanup',out,source=True)
        return next_cdi

    def artifact_paths(self):
        root=(self.run/'candidate-data/config-apply-recovery' if self.backend=='postgres'
              else self.run/'tmp/ibcmd-rs/config-apply-recovery')
        return root,set(root.iterdir()) if root.is_dir() else set()

    def checked_pg_artifact_paths(self):
        root=self.run/'candidate-data/config-apply-recovery'
        try:
            self.require_case_identity()
            # Prove the ancestors even when the expected direct directory
            # is absent; an intermediate reparse must not fake emptiness.
            self.cleanup_root(root)
            if absent(root):
                return root,set()
            require(OWN.path_identity(root)[0]==root and root.is_dir(),
                    'unresolved PostgreSQL recovery directory identity')
            return root,set(root.iterdir())
        except Exception as error:
            self.block_pg_artifact(root,error)
            raise

    def block_pg_artifact_census(self,root,unexpected,reason):
        error=RuntimeError(reason)
        # Record the containing root first: even a failure persisting an
        # individual path must stop the outer cleanup reaching this scope.
        self.block_pg_artifact(root,error)
        for artifact in sorted(unexpected-{root}):
            self.block_pg_artifact(artifact,error)
        raise error

    def require_pg_artifact_census(self,root,expected,actual):
        if actual!=expected:
            self.block_pg_artifact_census(root,actual^expected,
                'unexpected PostgreSQL recovery artifact census')

    def inspect_pg_artifact(self,artifact):
        require(self.backend=='postgres' and self.own_db.created,'unowned PostgreSQL recovery target')
        root=self.run/'candidate-data/config-apply-recovery'
        require(artifact.parent==root and re.fullmatch(r'postgres-publication-[0-9a-f]{32}',artifact.name),
                'unowned PostgreSQL recovery artifact path')
        self.cleanup_root(artifact)
        parent=OWN.path_identity(root)
        identity,details=OWN.scratch_inventory(artifact,parent,source=True)
        hashes=details['evidence_hashes']
        require({'manifest.json','populated-postimage.json','rows.pack','postimage.json'}<=set(hashes),
                'retained PostgreSQL recovery artifact is incomplete')
        manifest=json.loads((artifact/'manifest.json').read_text(encoding='utf8'))
        postimage=json.loads((artifact/'populated-postimage.json').read_text(encoding='utf8'))
        namespace=pg_artifact_binding(manifest,postimage,self.own_db.name,self.db_catalog_identity)
        return {'artifact':artifact,'parent_identity':parent,'identity':identity,'details':details,'namespace':namespace}

    def bind_pg_artifact(self,label,artifacts):
        if len(artifacts)!=1:
            self.block_pg_artifact_census(self.run/'candidate-data/config-apply-recovery',artifacts,
                'missing sole retained generation recovery artifact')
        artifact=next(iter(artifacts))
        try:
            bound=self.inspect_pg_artifact(artifact)
        except Exception as error:
            self.block_pg_artifact(artifact,error)
            raise
        self.receipt[label]={'path':str(bound['artifact']),'identity':list(map(str,bound['identity'])),
                             'namespace':bound['namespace'],'files':bound['details']['evidence_hashes'],
                             'bytes':bound['details']['bytes']}
        self.record()
        self.require_pg_namespace(label+'-present',bound,True)
        return bound

    def verify_pg_artifact(self,bound):
        try:
            require(self.inspect_pg_artifact(bound['artifact'])==bound,'bound PostgreSQL recovery artifact changed')
        except Exception as error:
            self.block_pg_artifact(bound['artifact'],error,bound.get('details',{}).get('bytes'))
            raise

    def block_pg_artifact(self,artifact,error,bound_size=None):
        # The final containing-directory cleanup must not bypass a rejected
        # exact artifact identity, even if the owned database is later dropped.
        self.receipt.setdefault('cycle_cleanup',{})['pg-artifact-custody-'+artifact.name]={
            'path':str(artifact),'bytes':None,'previously_bound_bytes':bound_size,
            'status':'blocked','error':str(error),'size_unverified':'artifact custody changed or unavailable'}
        self.record()

    def require_pg_namespace(self,label,bound,exists):
        facts=bound['namespace']
        require(re.fullmatch(r'ibcmd_recovery_[0-9a-f]{32}',facts['name'])
                and type(facts['oid']) is int and valid_oid(str(facts['oid'])),
                'invalid bound PostgreSQL recovery namespace')
        self.custody(label+'-custody',self.own_db)
        actual=json.loads(self.pg(label,self.own_db.name,
            "SELECT coalesce(json_agg(json_build_object('name',nspname::text,'oid',oid::bigint,'owner',nspowner::bigint) "
            "ORDER BY oid),'[]'::json) FROM pg_namespace WHERE starts_with(nspname::text,'ibcmd_recovery_') "
            f"OR oid={facts['oid']};"))
        self.receipt[label+'-namespace']={'expected':[facts] if exists else [],'actual':actual}
        self.record()
        require(actual==([facts] if exists else []),'retained PostgreSQL namespace census differs')

    def clean_pg_artifact(self,label,bound):
        self.verify_pg_artifact(bound)
        artifact=bound['artifact']
        details=bound['details']
        entry={'path':str(artifact),'bytes':details['bytes'],'free_before':shutil.disk_usage(LAB).free,
               'evidence_hashes':details['evidence_hashes'],'status':'planned'}
        self.receipt.setdefault('cycle_cleanup',{})[label]=entry
        self.record()
        try:
            self.call(label+'-idle',[SQL.PS,'-NoProfile','-NonInteractive','-Command',
                      OWN.scratch_process_guard_script([bound['identity'][0]])],cleanup=True)
            # Recheck the original parent, artifact and every content hash
            # after the process guard. Never mint a fresh deletion identity.
            self.verify_pg_artifact(bound)
            OWN.remove_verified_scratch(artifact,bound['parent_identity'],bound['identity'])
            require(absent(artifact),'bound PostgreSQL artifact absence not verified')
            entry['status']='removed; verified absence'
        except Exception as error:
            entry.update(status='blocked',error=str(error))
            self.block_pg_artifact(artifact,error,details['bytes'])
            raise
        finally:
            entry['free_after']=shutil.disk_usage(LAB).free
            self.record()

    def finalize_pg_generation(self,label,bound,after):
        require(self.backend=='postgres','PostgreSQL finalization on a different backend')
        self.verify_pg_artifact(bound)
        self.require_pg_namespace(label+'-before',bound,True)
        self.custody(label+'-custody',self.own_db)
        self.call(label,[self.args.binary,'postgres-config-finalize',bound['artifact'],
                         '--db-server=127.0.0.1:'+SQL.PG_PORT,'--db-name='+self.own_db.name,
                         '--db-user=postgres'],own=True)
        self.exact(label+'-public-unchanged',after,self.capture(label+'-after'))
        self.require_pg_namespace(label+'-absent',bound,False)
        # The command deliberately removes the database-resident generation
        # but keeps the artifact as an audit record. Only now may we remove
        # the identified, no-longer-recoverable local artifact.
        self.clean_pg_artifact(label+'-artifact-cleanup',bound)

    def transition(self,label,source,target,ids,owner,attr,tables,before,adding):
        authored=self.run/(label+'-source')
        REF.write_tree(authored,target)
        touched=[tables[owner[0]]]+([tables['LeadingCK'],tables['DisplacedCK']] if owner[0]=='ChartOfCalculationTypes' else [])
        pk_before={table:self.primary(label+'-pk-before-'+table.lower(),table) for table in touched}
        self.import_source(label+'-import',authored)
        staged=self.capture(label+'-staged')
        self.stage_change(label+'-only-stage',before,staged)
        self.clean_owned(label+'-source-cleanup',authored,source=True)
        if adding and owner[0]=='Task' and attr==ATTRIBUTES[4]:
            self.companion_drift(label+'-drift',staged,tables['RoutePoints'])
        if adding and owner==REGISTER and attr==REGISTER_ADDITION:
            self.companion_drift(label+'-key-drift',staged,tables[REGISTER[0]])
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
        after=self.capture(label+'-applied')
        number=self.verify_transition(label+'-verified',before,staged,after,owner,attr,source,target,tables,pk_before,adding)
        ids_after=self.verify_export(label,target,ids,owner,attr,adding,after)
        self.apply(label+'-repeat',after)
        self.exact(label+'-repeat-exact',after,self.capture(label+'-repeated'))
        recover=(self.args.recovery_scope=='all' or
                 (self.args.recovery_scope=='representative' and
                  ((adding and owner[0]=='ChartOfCalculationTypes') or (not adding and owner[0]=='Task'))))
        if recover:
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
            # A resumed stage must itself publish correct data and schema.
            replay_backup=self.own_db.directory/(label+'-replay.bak') if backup else None
            if self.backend=='postgres':
                root,existing=self.checked_pg_artifact_paths()
                self.require_pg_artifact_census(root,set(),existing)
            else:
                root,existing=self.artifact_paths()
            self.structural_apply(label+'-replay',staged,replay_backup)
            if self.backend=='postgres':
                # Bind immediately; capture/verification/export may refuse.
                _,replay_artifacts=self.checked_pg_artifact_paths()
                current_pg=self.bind_pg_artifact(label+'-replay-artifact',replay_artifacts)
                artifacts |= replay_artifacts
            replay=self.capture(label+'-replayed')
            actual_number=self.verify_transition(label+'-replay-verified',before,staged,replay,owner,attr,source,target,tables,pk_before,adding)
            require(actual_number==number,'recovery replay allocated a different field')
            require(self.verify_export(label+'-replay',target,ids,owner,attr,adding,replay)==ids_after,
                    'replay changed configuration identities')
            after=replay
            if self.backend=='mssql':
                artifacts |= set(root.iterdir())-existing if root.is_dir() else set()
            if replay_backup:
                self.clean_owned(label+'-replay-backup-cleanup',replay_backup)
        if backup:
            self.clean_owned(label+'-backup-cleanup',backup)
        if self.backend=='postgres':
            expected={current_pg['artifact']}
            self.require_pg_artifact_census(root,expected,artifacts)
            _,observed=self.checked_pg_artifact_paths()
            self.require_pg_artifact_census(root,expected,observed)
            self.finalize_pg_generation(label+'-finalize',current_pg,after)
        else:
            for index,artifact in enumerate(sorted(artifacts)):
                self.clean_owned(label+f'-artifact-{index}-cleanup',artifact)
        self.receipt[label+'-recovery']={'exact_recovery_and_replay':recover,
                                       'scope':self.args.recovery_scope}
        self.record()
        return after,ids_after,number

    def companion_drift(self,label,staged,point):
        register=REGISTER_RELATION.fullmatch(point) is not None
        require(RELATION.fullmatch(point) and (point==self.register_table if register else point.lower().startswith('_bprpoints')),
                'unbound retained source-relation drift control')
        self.custody(label+'-custody',self.own_db)
        if self.backend=='mssql':
            target=f'[{self.own_db.name}].dbo.{ident(point,self.backend)}'
            run=lambda step,sql:self.ms(step,sql)
        else:
            target='public.'+ident(point,self.backend)
            run=lambda step,sql:self.pg(step,self.own_db.name,sql)
        if register:
            # An extraneous index exercises the changed register's complete
            # physical source-key proof without leaving a dropped-column
            # ordinal behind in PostgreSQL's old physical generation.
            key=self.register_columns['dimension']
            require_register_index(REF.catalog_for(staged['catalog'],point,True)['indexes'],point,key,self.backend)
        else:
            # Route points have a stable schema-owned reference identity.
            # Avoid a PG attisdropped tombstone from ALTER ADD/DROP, which
            # would not restore the exact physical source for this control.
            key=bound_route_point_drift_key(staged,point,self.backend)
        index=point+'_retained_witness_control'
        require(all(str(row.get('name',row.get('indexname',''))).lower()!=index.lower() for row in staged['catalog']['indexes']),
                'retained drift control index already exists')
        add,drop=drift_index_statements(target,index,key,self.backend)
        run(label+'-alter',add)
        try:
            corrupted=self.capture(label+'-corrupt')
            backup=self.own_db.directory/(label+'.bak') if self.backend=='mssql' else None
            root,prior=self.artifact_paths()
            result=self.config(label+'-refuse',self.own_db,'config','apply','--dynamic=disable','--force',
                               *(['--recovery-backup='+str(backup)] if backup else []),accepted=None)
            require(result.returncode!=0,'mismatched retained actual shape was accepted')
            diagnostic=(result.stdout+result.stderr).decode('utf8','replace').lower()
            require(any(word in diagnostic for word in (('inforg','register','index','physical','structure') if register
                                                        else ('companion','bprpoints','physical','structure','index','columns'))),
                    'retained refusal diagnostic not tied to physical source')
            self.exact(label+'-refused-exact',corrupted,self.capture(label+'-refused'))
            if backup:
                self.clean_owned(label+'-backup-cleanup',backup)
            for index,artifact in enumerate(sorted(set(root.iterdir())-prior if root.is_dir() else set())):
                self.clean_owned(label+f'-artifact-{index}-cleanup',artifact)
        finally:
            self.custody(label+'-restore-custody',self.own_db)
            run(label+'-restore',drop)
            self.exact(label+'-restored-exact',staged,self.capture(label+'-restored'))
        self.receipt[label+'-proof']={'refused':True,'exact_preimage_restored':True}
        self.record()

    def run_case(self):
        authored=self.run/'initial-source'
        register_only=getattr(self.args,'register_only',False)
        REF.write_tree(authored,initial_source(self.args.fixtures,self.profile,register_only))
        self.create(self.own_db)
        self.config('create',self.own_db,'create','--create-database','--locale=en_US')
        self.import_source('initial-import',authored)
        self.apply('initial-apply',self.capture('initial-stage'))
        initial=self.capture('initial-applied')
        self.clean_owned('initial-source-cleanup',authored,source=True)
        original=self.run/'baseline-export'
        self.export('baseline-export',original)
        source=REF.source_tree(original)
        ids=OWN.dump_info((original/'ConfigDumpInfo.xml').read_bytes(),self.profile)
        check_cdi_bindings(ids,initial)
        original_ids=ids
        registry_before=SQL.registry_plain(initial)
        xdto_before=xdto_xml(initial)
        names_before=service_data(initial,'params',NAMES_TABLES)
        original_source=dict(source)
        self.clean_owned('baseline-export-cleanup',original,source=True)
        _,initial_artifacts=self.artifact_paths()
        for index,artifact in enumerate(sorted(initial_artifacts)):
            self.clean_owned(f'initial-artifact-{index}-cleanup',artifact)
        if register_only:
            return self.run_register_case(initial,source,ids,registry_before,xdto_before,names_before)
        tables=bind_relations(initial,source)
        self.receipt['physical_relations']=tables
        current=self.seed_all(initial,tables)
        additions=[]
        # The same DB is reused; each staged edit changes only one owner.
        # Add all before retirement to keep the distinct mixed-family field
        # counter proof separate from historical vacancy eviction.
        for owner,attr in zip(OWNERS,ATTRIBUTES,strict=True):
            if self.args.same_owner and owner[0]=='Task':
                anchor_target=add_field(self.args.fixtures,self.profile,source,owner,ANCHOR)
                current,ids,number=self.transition('add-task-anchor',source,anchor_target,ids,owner,ANCHOR,tables,current,True)
                additions.append((owner,ANCHOR,source,number))
                source=anchor_target
                current=self.fill('populate-task-anchor',tables[owner[0]],number,current,tables['Catalog'])
            target=add_field(self.args.fixtures,self.profile,source,owner,attr)
            current,ids,number=self.transition('add-'+owner[0],source,target,ids,owner,attr,tables,current,True)
            additions.append((owner,attr,source,number))
            source=target
        for owner,attr,prior_source,number in reversed(additions):
            label='retire-task-anchor' if attr==ANCHOR else 'retire-'+owner[0]
            current=self.fill(label+'-populate',tables[owner[0]],number,current,tables['Catalog'])
            target=without_field(source,owner,attr,prior_source)
            current,ids,_=self.transition(label,source,target,ids,owner,attr,tables,current,False)
            source=target
        require(source==original_source and ids[0]==original_ids[0], 'complete owner retirement did not restore original source/identity census')
        owner_names={o[0]+'.'+o[2] for o in OWNERS}
        require(all(ids[1][k]==v for k,v in original_ids[1].items() if k not in owner_names),'unrelated final CDI generation differs')
        require(registry_projection(SQL.registry_plain(current))==registry_projection(registry_before)
                and xdto_xml(current)==xdto_before and service_data(current,'params',NAMES_TABLES)==names_before,
                'complete restored registry/XDTO/NamesTables differs')
        self.receipt['restored_caches']={'registry_canonical_semantic_equal':True,
            'registry_raw_equal':SQL.registry_plain(current)==registry_before,'xdto_xml_exact':True,'names_tables_raw_exact':True}
        self.receipt.update(success=True,native_invocations=0,owner_families=len(OWNERS),exact_source=True,
                            recovery_scope=self.args.recovery_scope,same_owner_anchor=self.args.same_owner)
        self.record()

    def run_register_case(self,initial,source,ids,registry_before,xdto_before,names_before):
        require(self.args.recovery_scope=='all','register-only requires complete add and retire recovery/replay')
        tables,numbers=bind_register_relations(initial,source)
        self.register_table=tables[REGISTER[0]]
        self.register_columns=register_columns(numbers)
        original_ids=ids
        original_source=dict(source)
        require_register_schema(initial,self.register_table,tables['Catalog'],numbers)
        require_register_caches(initial,source)
        definition=REF.catalog_for(initial['catalog'],self.register_table,True)
        require_register_columns(definition['columns'],numbers,self.backend)
        require_register_index(definition['indexes'],self.register_table,self.register_columns['dimension'],self.backend)
        self.primary('register-initial-key',self.register_table)
        self.receipt.update(physical_relations=tables,register_fields=numbers,register_columns=self.register_columns)
        self.record()
        current=self.seed_all(initial,tables,register_seed_records(numbers))
        require_register_seed(current,self.register_table,numbers,self.backend)
        target=add_field(self.args.fixtures,self.profile,source,REGISTER,REGISTER_ADDITION)
        current,ids,number=self.transition('add-InformationRegister',source,target,ids,REGISTER,REGISTER_ADDITION,tables,current,True)
        source=target
        current=self.fill('populate-retired-register-field',self.register_table,number,current,tables['Catalog'])
        target=without_field(source,REGISTER,REGISTER_ADDITION,original_source)
        current,ids,retired=self.transition('retire-InformationRegister',source,target,ids,REGISTER,REGISTER_ADDITION,tables,current,False)
        require(retired==number and target==original_source and ids[0]==original_ids[0],
                'retired register did not restore original source and identity census')
        owner_key=REGISTER[0]+'.'+REGISTER[2]
        require(all(ids[1][key]==value for key,value in original_ids[1].items() if key!=owner_key),
                'unrelated register CDI generation differs')
        require_register_seed(current,self.register_table,numbers,self.backend)
        require_register_schema(current,self.register_table,tables['Catalog'],numbers)
        require_register_caches(current,original_source)
        require(registry_projection(SQL.registry_plain(current))==registry_projection(registry_before)
                and xdto_xml(current)==xdto_before and service_data(current,'params',NAMES_TABLES)==names_before,
                'restored register registry/XDTO/NamesTables differs')
        self.receipt['restored_caches']={'registry_canonical_semantic_equal':True,
            'registry_raw_equal':SQL.registry_plain(current)==registry_before,'xdto_xml_exact':True,'names_tables_raw_exact':True}
        self.receipt.update(success=True,native_invocations=0,owner_families=1,exact_source=True,
                            recovery_scope='all',same_owner_anchor=True,register_key_resource_anchor_exact=True)
        self.record()


def verify_pin(fixtures,register_only=False):
    pointer=subprocess.check_output(['git','-C',str(REPO),'ls-tree','HEAD','tests/fixtures/1c-fixtures'],text=True,timeout=30).split()
    require(len(pointer)==4 and pointer[:2]==['160000','commit'],'source gitlink absent')
    actual=subprocess.check_output(['git','-C',str(fixtures),'rev-parse','HEAD'],text=True,timeout=30).strip()
    require(actual==pointer[2], 'read-only public fixture pin differs')
    OWN.path_identity(fixtures)
    owners=[('Catalog','Catalogs','CovTemplate','Reference'),*((REGISTER,) if register_only else OWNERS)]
    relevant=[f'coverage/{profile}/combined/native/{path_for(owner)}'
              for profile in REF.PROFILES for owner in owners]
    relevant += [f'coverage/{profile}/combined/native/Catalogs/CovBindingProducts.xml'
                 for profile in REF.PROFILES]
    changed=subprocess.check_output(['git','-C',str(fixtures),'diff','--name-only','HEAD','--',*relevant],
                                    text=True,timeout=30)
    require(not changed.strip(),'read-only public fixture differs from pin')
    return actual


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--binary',required=True,type=Path)
    p.add_argument('--binary-sha256',required=True)
    p.add_argument('--commit',required=True)
    p.add_argument('--fixtures',required=True,type=Path)
    p.add_argument('--backend',choices=('mssql','postgres','all'),default='all')
    p.add_argument('--profile',action='append',choices=REF.PROFILES)
    p.add_argument('--sqlcmd',type=Path,default=shutil.which('sqlcmd'))
    p.add_argument('--recovery-scope',choices=('all','representative'),default='all')
    p.add_argument('--same-owner',action='store_true',help='preserve a second populated Task field during independent add/remove')
    p.add_argument('--register-only',action='store_true',help='one nonperiodic independent register per database; complete add/retire recovery')
    p.add_argument('--run-id',type=uuid.UUID,help='fresh UUIDv4 for a preregistered exact disposable namespace (also reported in dry-run)')
    p.add_argument('--execute',action='store_true')
    p.add_argument('--confirm-owned-targets',action='store_true')
    args=p.parse_args()
    require(not args.register_only or (args.recovery_scope=='all' and not args.same_owner),
            'register-only has its own populated anchor and requires full recovery')
    require(__debug__ and os.name=='nt' and LAB.resolve(strict=True).drive.upper()=='F:','owned F lab required')
    verify_cache_schema()
    args.binary=args.binary.resolve(strict=True)
    require(args.binary.name=='ibcmd-rs.exe' and HELPER.sha(args.binary)==args.binary_sha256.lower(),'sealed binary differs')
    env={k:v for k,v in os.environ.items() if not k.upper().startswith(('IBCMD_','V8','ONEC','JAVA_','JDK_','EDT_'))}
    env['PATH']=''
    build=json.loads(subprocess.check_output([str(args.binary),'build-info'],env=env,timeout=30))
    require(build.get('package')=='ibcmd-rs' and build.get('commit')==args.commit and build.get('dirty') is False,'sealed build differs')
    args.fixtures=args.fixtures.resolve(strict=True)
    pin=verify_pin(args.fixtures,args.register_only)
    backends=('mssql','postgres') if args.backend=='all' else (args.backend,)
    if 'mssql' in backends:
        require(args.sqlcmd and args.sqlcmd.is_file(),'MSSQL custody tool unavailable')
        args.sqlcmd=args.sqlcmd.resolve(strict=True)
        for name,digest in SQL.SQL_HELPERS.items():
            require(HELPER.sha(LAB/name)==digest,'MSSQL custody helper differs')
    else:
        args.sqlcmd=None
    if 'postgres' in backends:
        require(SQL.PG.is_file() and SQL.PG_ROOT.resolve(strict=True).is_relative_to(LAB.resolve()),'owned PostgreSQL unavailable')
    args.native27=args.native85=args.binary
    profiles=args.profile or REF.PROFILES
    require(len(set(profiles))==len(profiles),'duplicate profile')
    plans={profile:HELPER.hashes(initial_source(args.fixtures,profile,args.register_only)) for profile in profiles}
    root,args.owned_targets=planned_targets(args.run_id or uuid.uuid4(),profiles,backends)
    require(absent(root) and all(absent(Path(target['directory'])) for target in args.owned_targets.values()),
            'predeclared disposable run or database directory already exists')
    peak=3*SQL.GIB
    eligible=shutil.disk_usage(LAB).free>=SQL.RESERVE+peak
    print(json.dumps({'cases':len(profiles)*len(backends),'owners':1 if args.register_only else len(OWNERS),'register_only':args.register_only,'native_invocations':0,
                      'eligible':eligible,'recovery_scope':args.recovery_scope,'run_root':str(root),
                      'planned_targets':[{'backend':backend,'profile':profile,**target}
                                         for (backend,profile),target in args.owned_targets.items()]}),flush=True)
    if not args.execute:
        return 0
    require(args.confirm_owned_targets and eligible,'owned confirmation and reserve required')
    root.mkdir()
    root_identity=OWN.path_identity(root)
    require(root_identity[0].parent==OWN.path_identity(LAB)[0],'run escaped owned lab root')
    print(root,flush=True)
    manifest={'build_info':build,'binary_sha256':args.binary_sha256.lower(),'runner_sha256':HELPER.sha(Path(__file__)),
              'fixture_commit':pin,'native_invocations':0,'recovery_scope':args.recovery_scope,'register_only':args.register_only,'complete':False,
              'reserve_bytes':SQL.RESERVE,'peak_bytes':peak,'cases':[]}
    SQL.save(root/'manifest.json',manifest)
    for profile in profiles:
        for backend in backends:
            entry={'backend':backend,'profile':profile,'success':False,
                   'free_before_case':shutil.disk_usage(LAB).free,'peak_bytes':peak,'reserve_bytes':SQL.RESERVE}
            manifest['cases'].append(entry)
            SQL.save(root/'manifest.json',manifest)
            case=None
            cleanup_ok=False
            interrupted=False
            try:
                require(entry['free_before_case']>=SQL.RESERVE+peak,'next independent case exceeds reserve')
                case=Case(args,root,root_identity,backend,profile,plans[profile],peak)
                entry['owned_targets']=case.receipt['owned_targets']
                entry['case_path']=str(case.run)
                SQL.save(root/'manifest.json',manifest)
                case.prepare()
                case.run_case()
            except (Exception,KeyboardInterrupt) as error:
                interrupted=isinstance(error,KeyboardInterrupt)
                entry['error']=str(error) or type(error).__name__
                if case is not None:
                    case.receipt.update(success=False,error=entry['error'])
                    if case.prepared:
                        case.record()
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
            if not cleanup_ok or interrupted:
                print('cleanup incomplete; stopping',root/'manifest.json',flush=True)
                return 1
    manifest['complete']=True
    SQL.save(root/'manifest.json',manifest)
    print('manifest',root/'manifest.json',HELPER.sha(root/'manifest.json'),flush=True)
    return 0 if all(case['success'] for case in manifest['cases']) else 1


if __name__=='__main__':
    raise SystemExit(main())
