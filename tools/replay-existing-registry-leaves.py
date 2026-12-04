"""Read-only frozen native preimages, disposable own File lifecycle per leaf."""
from pathlib import Path
import argparse
from contextlib import contextmanager
import difflib
import hashlib
import importlib.util
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import uuid
import zlib
import xml.etree.ElementTree as ET

sys.dont_write_bytecode = True
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--lab-root', type=Path, required=True)
parser.add_argument('--binary', type=Path, required=True)
parser.add_argument('--binary-sha256', required=True)
parser.add_argument('--commit', help='require this exact clean candidate build commit')
parser.add_argument('--reader', type=Path, required=True)
parser.add_argument('--reader-sha256', required=True)
parser.add_argument('--execute', action='store_true', help='write disposable own File copies; default validates frozen inputs only')
parser.add_argument('--matrix', choices=('retained','membership','roles','styles','templates','pictures','modules','report-schemas','physical-templates','wide-templates','all'), default='retained',
                    help='select retained descriptor edits, isolated membership cohorts, Role, Style, CommonTemplate, CommonPicture or CommonModule controls')
parser.add_argument('--controls', type=Path, help='immutable first-state controls for the selected family')
parser.add_argument('--role-free-from-valid', action='store_true',
                    help='only first-Role cases, with a role-free preimage produced by own removal from a valid frozen empty-role control')
args = parser.parse_args()
lab = args.lab_root.resolve(strict=True)
assert lab.is_dir() and os.name == 'nt' and lab.drive.upper() == 'F:'
repo = Path(__file__).resolve().parents[1]
binary, reader = (p.resolve(strict=True) for p in (args.binary, args.reader))
driver = repo / 'tools/native-role-lifecycle.py'
spec = importlib.util.spec_from_file_location('lifecycle', driver)
native = importlib.util.module_from_spec(spec)
spec.loader.exec_module(native)
owned_spec = importlib.util.spec_from_file_location('owned_registry_custody', repo / 'tools/own-retained-registry-sql.py')
OWN = importlib.util.module_from_spec(owned_spec)
owned_spec.loader.exec_module(OWN)
assert native.sha(binary) == args.binary_sha256.lower()
assert native.sha(reader) == args.reader_sha256.lower()
reserve = 20 * 1024**3
allowance = 30 * 1024**2
registry = '1a621f0f-5568-4183-bd9f-f6ef670e7090.si'
style_descriptor = 'Styles/CovErpParityStyle.xml'
style_body = 'Styles/CovErpParityStyle/Ext/Style.xml'
style_empty = 'Styles/CovTemplate.xml'
template_assets = frozenset(f'CommonTemplates/{name}/Ext/Template.xml' for name in
    ('CovEnglishComposition','CovGraphicalSchemaBody','CovMxlFontValue06'))
dcs_template = 'CommonTemplates/CovEnglishComposition/Ext/Template.xml'
picture_members = frozenset(('PictureAppearance','PictureBoth','PictureChoice','PictureEmpty','ResourcePicture'))
picture_descriptors = frozenset(f'CommonPictures/{name}.xml' for name in picture_members)
picture_assets = frozenset(f'CommonPictures/{name}/Ext/{asset}' for name in picture_members-{'PictureEmpty'}
    for asset in ('Picture.xml','Picture/Picture.png'))
module_name='CovHandlers'
module_descriptor=f'CommonModules/{module_name}.xml'
module_body=f'CommonModules/{module_name}/Ext/Module.bsl'
report_paths=frozenset(('Reports/CovTemplate.xml','Reports/CovTemplate/Templates/MainSchema.xml','Reports/CovTemplate/Templates/MainSchema/Ext/Template.xml'))
report_controls={
    '8.3.27.2214':(('initial-nonpersistent-plain-8b5ab8d921','f0dcf99cc833aae45978f73838d261b0446a8d20d0807ba17c35d7499aac2a97'),('initial-nonpersistent-composition-schema-b03ecbcf12','87fc3011a883eca4cd87a32b4923fbc6a2461c3e4043b8b20dfdc55348461a82')),
    '8.5.1.1529':(('initial-nonpersistent-plain-95d1003404','86fb8392a9bc406863675d7660075f80d785f3cb8d938d3c28ca8329161baff8'),('initial-nonpersistent-composition-schema-db6dfcd12d','7a1252d99fbfc62e3a85b34140811a9c39176a0f16c900cfd12d40c417df8951')),
}
env = dict(os.environ, PATH='')
for key in list(env):
    if key.upper().startswith(('IBCMD_', 'V8', 'ONEC', 'JAVA_', 'JDK_', 'EDT_')):
        del env[key]

def check_space():
    if shutil.disk_usage(lab).free < reserve + allowance:
        raise RuntimeError('insufficient F reserve for one disposable 4 MB fixture')

def tables(snapshot):
    return {t['name']: t for t in snapshot['tables'] if t['name'] not in ('CONFIG','CONFIGSAVE','PARAMS','FILES')}

def registry_bytes(snapshot):
    parts = sorted((r for r in snapshot['services']['PARAMS'] if r['name'].lower() == registry), key=lambda row: row['part'])
    assert parts
    return ''.join(p['hex'] for p in parts)

def registry_plain(snapshot):
    encoded=bytes.fromhex(registry_bytes(snapshot))
    decoder=zlib.decompressobj(-15)
    plain=decoder.decompress(encoded)+decoder.flush()
    assert decoder.eof and not decoder.unused_data and not decoder.unconsumed_tail, 'registry does not contain exactly one complete raw-DEFLATE stream'
    return plain

def help_props_plain(snapshot):
    parts=sorted((r for r in snapshot['services']['PARAMS'] if r['name'].lower()=='c4629235-4823-4320-b8b5-1d08f4c6d612.si'),key=lambda row:row['part'])
    assert parts
    decoder=zlib.decompressobj(-15)
    plain=decoder.decompress(bytes.fromhex(''.join(p['hex'] for p in parts)))+decoder.flush()
    assert decoder.eof and not decoder.unused_data and not decoder.unconsumed_tail
    return plain

def tree(root):
    return {p: h for p, h in native.tree(root).items() if p != 'ConfigDumpInfo.xml'}

def changed_paths(before,after):
    return {path for path in before.keys()|after.keys() if before.get(path)!=after.get(path)}

def style_plans(controls):
    controls = controls.resolve(strict=True)
    assert controls.is_relative_to(lab)
    manifest = controls/'manifest.json'
    assert native.sha(manifest) == 'd1d44ece2c47168901b469fa9b6d47fc3ca2c6df67357040661ba7402a371deb'
    evidence = json.loads(manifest.read_bytes())
    for profile in native.PROFILES:
        empty, a = native.control(controls,evidence,profile,'empty-style')
        body, b = native.control(controls,evidence,profile,'body-style')
        assert changed_paths(a['source'], b['source']) == {'Configuration.xml', style_descriptor, style_body}
        for case,old,target,old_entry,target_entry in (
            ('add-populated-style',empty,body,a,b),('remove-populated-style',body,empty,b,a),
            ('remove-optional-style-body',body,body,b,b),('remove-last-style',empty,empty,a,a),
        ):
            yield profile,case,old,target,old_entry,target_entry,None

def style_signature(folder):
    root,members,_ = native.role_root(folder)
    styles=[node.text for node in members if node.tag==native.MD+'Style']
    assert len(styles)==len(set(styles))
    for node in list(members):
        if node.tag==native.MD+'Style':
            members.remove(node)
    return styles,native.semantic_xml(root)

def prepare_style_edit(case, old, target, initial, source):
    shutil.copytree(initial,source)
    baseline = style_signature(initial)
    assert set(baseline[0]) == set(style_signature(old/'source')[0])
    desired = baseline[0].copy()
    if case == 'add-populated-style':
        desired.append('CovErpParityStyle')
        changes={style_descriptor:target/'source'/style_descriptor,style_body:target/'source'/style_body}
    elif case == 'remove-populated-style':
        desired.remove('CovErpParityStyle')
        changes={style_descriptor:None,style_body:None}
    elif case == 'remove-optional-style-body':
        changes={style_body:None}
    elif case == 'remove-last-style':
        assert desired==['CovTemplate']
        desired=[]
        changes={style_empty:None}
    else:
        raise AssertionError(case)
    if desired != baseline[0]:
        root=source/'Configuration.xml'
        data=root.read_bytes()
        lines=list(re.finditer(rb'(?m)^\t\t\t<Style>[^<]*</Style>\r?\n',data))
        assert lines and len(lines)==len(baseline[0])
        assert all(a.end()==b.start() for a,b in zip(lines,lines[1:]))
        eol=b'\r\n' if lines[0].group(0).endswith(b'\r\n') else b'\n'
        insert=b''.join(f'\t\t\t<Style>{name}</Style>'.encode()+eol for name in desired)
        root.write_bytes(data[:lines[0].start()]+insert+data[lines[-1].end():])
    for relative,donor in changes.items():
        edit=source/relative
        assert edit.resolve().is_relative_to(source.resolve())
        if donor is None:
            assert edit.is_file()
            edit.unlink()
        else:
            assert not edit.exists()
            edit.parent.mkdir(parents=True,exist_ok=True)
            shutil.copyfile(donor,edit)
    assert style_signature(source)==(desired,baseline[1])
    expected=tree(source)
    changed=changed_paths(tree(initial),expected)
    assert changed==set(changes)|({'Configuration.xml'} if desired!=baseline[0] else set())
    return expected,sorted(changed)

def style_export_differences(source,readback,expected,actual,changed):
    differences=[]
    for relative in sorted(expected.keys()|actual.keys()):
        if expected.get(relative)==actual.get(relative):
            continue
        if relative not in expected or relative not in actual:
            differences.append(relative)
        elif relative in changed and (relative=='Configuration.xml' or relative.startswith('Styles/')):
            if native.semantic_xml(ET.parse(source/relative).getroot()) != native.semantic_xml(ET.parse(readback/relative).getroot()):
                differences.append(relative)
        else:
            differences.append(relative)
    return differences

def template_plans(controls):
    controls=controls.resolve(strict=True)
    assert controls.is_relative_to(lab)
    manifest=controls/'manifest.json'
    assert native.sha(manifest)=='764e79c0a5b7daaa586c42e1965ef4b6db53f60ed2a49d3c882f5b34a1da13c1'
    evidence=json.loads(manifest.read_bytes())
    for profile in native.PROFILES:
        empty,a=native.control(controls,evidence,profile,'templates-empty')
        body,b=native.control(controls,evidence,profile,'templates-body')
        assert changed_paths(a['source'],b['source'])==template_assets
        yield profile,'add-template-bodies',empty,body,a,b,None
        yield profile,'remove-template-bodies',body,empty,b,a,None

def prepare_template_edit(case,target,initial,source):
    shutil.copytree(initial,source)
    for relative in sorted(template_assets):
        edit=source/relative
        assert edit.resolve().is_relative_to(source.resolve())
        if case=='add-template-bodies':
            assert not edit.exists()
            edit.parent.mkdir(parents=True,exist_ok=True)
            shutil.copyfile(target/'source'/relative,edit)
        else:
            assert case=='remove-template-bodies' and edit.is_file()
            edit.unlink()
    authored=tree(source)
    assert changed_paths(tree(initial),authored)==template_assets
    expected=authored.copy()
    # This is the single measured DCS spelling change in the pinned public
    # control, not a comparison rule for unknown XML. Leave authored input
    # untouched and record the expected canonical export hash separately.
    if case=='add-template-bodies':
        root=ET.parse(source/'Configuration.xml').getroot()
        variant=root.find(native.MD+'Configuration').find(native.MD+'Properties').find(native.MD+'ScriptVariant').text
        assert variant in ('Russian','English')
        if variant=='Russian':
            body=(source/dcs_template).read_bytes()
            marker=b'>Title</dcscor:parameter>'
            assert body.count(marker)==1
            native_bytes=body.replace(marker,'>Заголовок</dcscor:parameter>'.encode())
            expected[dcs_template]=hashlib.sha256(native_bytes).hexdigest()
    return expected,sorted(template_assets),sorted(changed_paths(authored,expected))

def picture_plans(controls):
    controls=controls.resolve(strict=True)
    assert controls.is_relative_to(lab)
    manifest=controls/'manifest.json'
    assert native.sha(manifest)=='764e79c0a5b7daaa586c42e1965ef4b6db53f60ed2a49d3c882f5b34a1da13c1'
    evidence=json.loads(manifest.read_bytes())
    for profile in native.PROFILES:
        base,entry=native.control(controls,evidence,profile,'templates-body')
        assert {p for p in entry['source'] if p.startswith('CommonPictures/')}==picture_descriptors|picture_assets
        for case in ('remove-picture-bodies','remove-all-picture-members'):
            yield profile,case,base,base,entry,entry,None

def prepare_picture_edit(case,initial,source):
    shutil.copytree(initial,source)
    baseline=tree(initial)
    assert {p for p in baseline if p.startswith('CommonPictures/')}==picture_descriptors|picture_assets
    remove=set(picture_assets)
    if case=='remove-all-picture-members':
        root=source/'Configuration.xml'
        data=root.read_bytes()
        matches=list(re.finditer(rb'(?m)^\t\t\t<CommonPicture>([^<]+)</CommonPicture>\r?\n',data))
        assert {m.group(1).decode() for m in matches}==picture_members and len(matches)==len(picture_members)
        for match in reversed(matches):
            data=data[:match.start()]+data[match.end():]
        root.write_bytes(data)
        remove.update(picture_descriptors)
    else:
        assert case=='remove-picture-bodies'
    for relative in sorted(remove):
        edit=source/relative
        assert edit.resolve().is_relative_to(source.resolve()) and edit.is_file()
        edit.unlink()
    expected=tree(source)
    changed=changed_paths(baseline,expected)
    assert changed==remove|({'Configuration.xml'} if case=='remove-all-picture-members' else set())
    return expected,sorted(changed)

def module_plans(controls):
    controls=controls.resolve(strict=True)
    assert controls.is_relative_to(lab)
    manifest=controls/'manifest.json'
    assert native.sha(manifest)=='764e79c0a5b7daaa586c42e1965ef4b6db53f60ed2a49d3c882f5b34a1da13c1'
    evidence=json.loads(manifest.read_bytes())
    for profile in native.PROFILES:
        base,entry=native.control(controls,evidence,profile,'templates-body')
        assert {module_descriptor,module_body} <= entry['source'].keys()
        # This public control has no external reference to the selected module.
        for relative in entry['source']:
            if relative not in ('Configuration.xml',module_descriptor,module_body) and relative.endswith(('.xml','.bsl')):
                assert module_name.encode() not in (base/'source'/relative).read_bytes()
        for case in ('remove-module-body','remove-module-member','edit-module-property'):
            yield profile,case,base,base,entry,entry,None


def prepare_module_edit(case,initial,source):
    shutil.copytree(initial,source)
    baseline=tree(initial)
    assert {module_descriptor,module_body} <= baseline.keys()
    if case=='edit-module-property':
        descriptor=source/module_descriptor
        prior=b'<ClientManagedApplication>false</ClientManagedApplication>'
        next_value=b'<ClientManagedApplication>true</ClientManagedApplication>'
        descriptor.write_bytes(native.replace_bytes_once(descriptor.read_bytes(),prior,next_value))
        changed={module_descriptor}
    elif case=='remove-module-body':
        (source/module_body).unlink()
        changed={module_body}
    else:
        assert case=='remove-module-member'
        config=source/'Configuration.xml'
        data=config.read_bytes()
        pattern=rb'(?m)^\t\t\t<CommonModule>'+module_name.encode()+rb'</CommonModule>\r?\n'
        data,count=re.subn(pattern,b'',data)
        assert count==1
        config.write_bytes(data)
        for relative in (module_descriptor,module_body):
            (source/relative).unlink()
        changed={'Configuration.xml',module_descriptor,module_body}
    expected=tree(source)
    assert changed_paths(baseline,expected)==changed
    return expected,sorted(changed)


def report_schema_plans(controls):
    assert controls.resolve(strict=True)==lab
    for profile, entries in report_controls.items():
        pair=[]
        for (folder,digest), mode in zip(entries,('plain','composition-schema')):
            path=lab/folder
            manifest=path/'manifest.json'
            assert native.sha(manifest)==digest
            pair.append(native.control(path,json.loads(manifest.read_bytes()),profile,mode))
        (plain,a),(composed,b)=pair
        assert changed_paths(a['source'],b['source'])==report_paths
        yield profile,'add-report-schema',plain,composed,a,b,None
        yield profile,'remove-report-schema',composed,plain,b,a,None


def prepare_report_schema_edit(initial,donor,source):
    shutil.copytree(initial,source)
    baseline=tree(initial)
    for relative in sorted(report_paths):
        edit,reference=source/relative,donor/relative
        assert edit.resolve().is_relative_to(source.resolve())
        if reference.is_file():
            edit.parent.mkdir(parents=True,exist_ok=True)
            shutil.copyfile(reference,edit)
        else:
            assert edit.is_file()
            edit.unlink()
    expected=tree(source)
    assert changed_paths(baseline,expected)==report_paths
    return expected,sorted(report_paths)


def physical_template_plans(controls):
    controls=controls.resolve(strict=True)
    assert controls.is_relative_to(lab)
    manifest=controls/'manifest.json'
    assert native.sha(manifest)=='764e79c0a5b7daaa586c42e1965ef4b6db53f60ed2a49d3c882f5b34a1da13c1'
    evidence=json.loads(manifest.read_bytes())
    for profile in native.PROFILES:
        folder,entry=native.control(controls,evidence,profile,'templates-body')
        # The native preimage already contains attributes, tabular sections,
        # managed forms, and independent root Template resources.
        for kind in ('Catalogs','Documents'):
            assert f'{kind}/CovTemplate/Forms/OwnedManaged.xml' in entry['source']
        yield profile,'add-owned-templates',folder,folder,entry,entry,None


def wide_template_plans(controls):
    assert controls.resolve(strict=True)==lab
    enums={
        '8.3.27.2214':('initial-constant-enum-composition-4e90ee64dd','d543a1297f81f36bce5b56c78c1c27cd9006b7fb75e9824f7c0f4849b2dfbd32'),
        '8.5.1.1529':('initial-constant-enum-composition-67186d8b2a','afae8a5d373da67d3fcf07088560962ef4981c7b414278fc011454803eeabefe'),
    }
    exchange=lab/'initial-exchange-plan-extra-b5516d089f'
    m=exchange/'manifest.json'
    assert native.sha(m)=='0d70da5228a1bb2b2bff5da87ac975eff3a63c9b6f47b9d1bfef6f9ea3e42194'
    evidence=json.loads(m.read_bytes())
    for profile in native.PROFILES:
        folder,entry=native.control(exchange,evidence,profile,'owned-fields')
        assert 'ExchangePlans/CovTemplate.xml' in entry['source']
        yield profile,'add-exchange-templates',folder,folder,entry,entry,None
        directory,digest=enums[profile]
        root=lab/directory
        manifest=root/'manifest.json'
        assert native.sha(manifest)==digest
        folder,entry=native.control(root,json.loads(manifest.read_bytes()),profile,'composition')
        assert all(f'Enums/{name}.xml' in entry['source'] for name in ('AutonomyEmptyEnum','AutonomyValueEnum'))
        yield profile,'add-enum-templates',folder,folder,entry,entry,None


def prepare_physical_template_edit(profile,case,initial,source):
    shutil.copytree(initial,source)
    changes=set()
    if case=='add-owned-templates':
        owners=(
            ('Catalogs','Catalog','CovTemplate','TextDocument','OwnedText','Template.txt',b'\xef\xbb\xbfOwned catalog text\r\n'),
            ('Documents','Document','CovTemplate','BinaryData','OwnedBinary','Template.bin',b'\x00\xff\x01\x02'),
        )
    elif case=='add-exchange-templates':
        owners=(('ExchangePlans','ExchangePlan','CovTemplate','TextDocument','OwnedText','Template.txt',b'\xef\xbb\xbfOwned exchange text\r\n'),)
    elif case=='add-enum-templates':
        owners=tuple(('Enums','Enum',owner,'TextDocument','OwnedText','Template.txt',b'\xef\xbb\xbfOwned enum text\r\n') for owner in ('AutonomyEmptyEnum','AutonomyValueEnum'))
    else:
        raise AssertionError(case)
    for kind,owner_tag,owner_name,template_type,name,body_name,body in owners:
        owner=f'{kind}/{owner_name}.xml'
        raw=(source/owner).read_bytes()
        old=b'\n\t\t</ChildObjects>'
        line_end=b'\r\n' if b'\r\n' in raw else b'\n'
        member=f'\t\t\t<Template>{name}</Template>'.encode()
        if raw.count(old)==1:
            edited=native.replace_bytes_once(raw,old,b'\n'+member+line_end+old[1:])
        else:
            edited=native.replace_bytes_once(raw,b'\n\t\t<ChildObjects/>',b'\n\t\t<ChildObjects>'+line_end+member+line_end+b'\t\t</ChildObjects>')
        (source/owner).write_bytes(edited)
        donor=f'CovTemplateType_{template_type}'
        reference=initial/f'CommonTemplates/{donor}.xml'
        if not reference.is_file():
            reference=repo/f'tests/fixtures/1c-fixtures/coverage/{profile}/combined/native/CommonTemplates/{donor}.xml'
        xml=reference.read_bytes()
        scope=owner_tag if case=='add-owned-templates' else f'{owner_tag}/{owner_name}'
        ident=str(uuid.uuid5(uuid.NAMESPACE_URL,f'ibcmd-rs/817/{profile}/{scope}/OwnedTemplate')).encode()
        pattern=rb'<CommonTemplate uuid="[0-9a-f-]{36}">'
        xml,n=re.subn(pattern,b'<Template uuid="'+ident+b'">',xml)
        assert n==1
        xml=native.replace_bytes_once(xml,b'</CommonTemplate>',b'</Template>')
        xml=native.replace_bytes_once(xml,f'<Name>{donor}</Name>'.encode(),f'<Name>{name}</Name>'.encode())
        descriptor=f'{kind}/{owner_name}/Templates/{name}.xml'
        asset=f'{kind}/{owner_name}/Templates/{name}/Ext/{body_name}'
        assert not (source/descriptor).exists() and not (source/asset).exists()
        (source/asset).parent.mkdir(parents=True)
        (source/descriptor).write_bytes(xml)
        (source/asset).write_bytes(body)
        changes.update((owner,descriptor,asset))
    expected=tree(source)
    assert changed_paths(tree(initial),expected)==changes
    return expected,sorted(changes)


if args.matrix=='roles':
    if not args.controls:
        parser.error('--controls is required for the Role matrix')
    plans=list(native.role_cohort_plans(lab,args.controls,valid_first=args.role_free_from_valid))
    if args.role_free_from_valid:
        # The independent historical roles-all preimages have a malformed
        # ordinary versions count. Keep their strict refusal as separate
        # evidence; obtain a role-free image by a real reversible removal.
        plans=[plan for plan in plans if plan[1] in native.FIRST_CASES]
elif args.matrix=='styles':
    if not args.controls or args.role_free_from_valid:
        parser.error('styles requires --controls and does not accept --role-free-from-valid')
    plans=list(style_plans(args.controls))
elif args.matrix=='templates':
    if not args.controls or args.role_free_from_valid:
        parser.error('templates requires --controls and does not accept --role-free-from-valid')
    plans=list(template_plans(args.controls))
elif args.matrix=='pictures':
    if not args.controls or args.role_free_from_valid:
        parser.error('pictures requires --controls and does not accept --role-free-from-valid')
    plans=list(picture_plans(args.controls))
elif args.matrix=='modules':
    if not args.controls or args.role_free_from_valid:
        parser.error('modules requires --controls and does not accept --role-free-from-valid')
    plans=list(module_plans(args.controls))
elif args.matrix=='report-schemas':
    if not args.controls or args.role_free_from_valid:
        parser.error('report-schemas requires the frozen lab root as --controls')
    plans=list(report_schema_plans(args.controls))
elif args.matrix=='physical-templates':
    if not args.controls or args.role_free_from_valid:
        parser.error('physical-templates requires --controls and does not accept --role-free-from-valid')
    plans=list(physical_template_plans(args.controls))
elif args.matrix=='wide-templates':
    if not args.controls or args.role_free_from_valid:
        parser.error('wide-templates requires the frozen lab root as --controls')
    plans=list(wide_template_plans(args.controls))
else:
    if args.role_free_from_valid:
        parser.error('--role-free-from-valid requires --matrix roles')
    selected = set(native.RETAINED_DESCRIPTORS if args.matrix != 'membership' else ())
    if args.matrix != 'retained':
        selected.update(native.REGISTRY_ONLY_CASES)
    plans = [p for p in native.registry_cohort_plans(lab) if p[1] in selected]
build_info = subprocess.run([str(binary), 'build-info'], env=env, capture_output=True, check=True, timeout=30)
build = json.loads(build_info.stdout)
if args.commit is not None:
    assert build.get('commit') == args.commit and build.get('dirty') is False, 'sealed candidate commit differs'
if not args.execute:
    print('Validated', len(plans), 'frozen source cases; no writes')
    raise SystemExit(0)
check_space()
run = lab / ('own-'+args.matrix+('-from-valid' if args.role_free_from_valid else '')+'-registry-matrix-' + uuid.uuid4().hex)
run.mkdir()
receipt = {'build_info': build, 'binary_sha256': native.sha(binary), 'reader_sha256': native.sha(reader), 'driver_sha256': native.sha(driver), 'replay_sha256': native.sha(Path(__file__).resolve()), 'own_helper_sha256': native.sha(repo / 'tools/own-retained-registry-sql.py'), 'role_free_from_valid':args.role_free_from_valid, 'fixture_cases': len(plans), 'cases': []}

def save():
    OWN.SQL.save(run/'manifest.json', receipt)


@contextmanager
def owned_scratch(row):
    path = Path(tempfile.mkdtemp(prefix='root-leaf-owned-', dir=lab))
    parent_identity = OWN.path_identity(lab)
    identity = OWN.path_identity(path)
    assert identity[0].parent == parent_identity[0]
    try:
        yield path
    finally:
        # Preserve the result even when a refusal or cleanup error follows.
        row['cleanup'] = {'removed': False}
        save()
        try:
            assert not row.get('retain_scratch_reason'), row.get('retain_scratch_reason')
            guard = subprocess.run([str(OWN.SQL.PS), '-NoProfile', '-NonInteractive', '-Command', OWN.scratch_process_guard_script([identity[0]])], capture_output=True, timeout=30)
            assert guard.returncode == 0, 'owned case scratch still referenced'
            verified, inventory = OWN.scratch_inventory(path, parent_identity)
            assert verified == identity, 'owned scratch identity changed'
            row['cleanup']['inventory'] = inventory
            save()
            OWN.remove_verified_scratch(path, parent_identity, verified)
            row['cleanup']['removed'] = True
            row['cleanup']['free_after'] = shutil.disk_usage(lab).free
        except Exception as error:
            row['cleanup']['error'] = str(error)
            row['strict_pass'] = False
            row['logical_pass'] = False
        save()

for profile, case, old, target, old_entry, target_entry, donor in plans:
    check_space()
    row = {'profile': profile, 'case': case, 'input_sha256': old_entry['applied_sha256'], 'steps': [], 'strict_pass': False}
    receipt['cases'].append(row)
    with owned_scratch(row) as temporary:
        root = Path(temporary).resolve(strict=True)
        assert root.parent == lab
        base = root/'base'
        base.mkdir()
        temp_dir = root/'tmp'
        temp_dir.mkdir()
        case_env = dict(env, TEMP=str(temp_dir), TMP=str(temp_dir))
        db = base/'1Cv8.1CD'
        shutil.copyfile(old/'applied.1CD',db)
        assert native.sha(db) == old_entry['applied_sha256']
        log = run / f'{profile}-{case}.log'
        def call(name, argv):
            st = time.monotonic()
            result = subprocess.run([str(a) for a in argv],env=case_env,cwd=root,capture_output=True,timeout=180)
            with log.open('ab') as handle:
                handle.write((name+f': {result.returncode}\n').encode())
                handle.write(result.stdout + result.stderr + b'\n')
            row['steps'].append({'name':name,'argv':[str(a) for a in argv],'exit':result.returncode,'seconds':round(time.monotonic()-st,3)})
            if result.returncode:
                raise RuntimeError(name+': '+(result.stderr or result.stdout).decode('utf-8','replace')[-700:])
        def config(command,*args):
            call(command,[binary,'infobase','config',command,f'--platform={profile}',f'--db-path={base}',f'--data={root / "data"}',*args])
        def snapshot(label):
            path=root/(label+'.json')
            call('snapshot-'+label,[reader,db,path])
            row[label+'_snapshot_sha256']=native.sha(path)
            return json.loads(path.read_bytes())
        try:
            before=snapshot('before')
            source=root/'edit'
            initial_source=root/'initial'
            config('export',initial_source)
            role_source,role_entry,role_target,role_target_entry=old,old_entry,target,target_entry
            if args.role_free_from_valid:
                assert case in native.FIRST_CASES
                setup=root/'setup'
                setup.mkdir()
                setup_edit=root/'setup-edit'
                expected_setup,changed_setup=native.prepare_role_edit('remove-last-role',old,old_entry,old,old_entry,None,initial_source,setup_edit,setup)
                config('import',setup_edit)
                config('apply','--force','--dynamic=disable')
                role_free=snapshot('role-free')
                assert tables(before)==tables(role_free) and not role_free['services']['CONFIGSAVE']
                role_source=root/'derived'
                role_source.mkdir()
                initial_source=role_source/'source'
                config('export',initial_source)
                assert not native.role_root_signature(initial_source)[0] and not native.role_root_signature(initial_source)[1]
                assert not native.role_export_differences(setup_edit,initial_source,expected_setup,tree(initial_source),changed_setup)
                before=role_free
                role_entry={'source':native.tree(initial_source)}
                role_target,role_target_entry=role_source,role_entry
                row['role_free_input_sha256']=native.sha(db)
                row['role_free_setup']=True
            initial=tree(initial_source)
            membership=case in native.REGISTRY_ONLY_CASES
            retained_case=case in native.RETAINED_DESCRIPTORS
            role_case=args.matrix=='roles'
            style_case=args.matrix=='styles'
            template_case=args.matrix=='templates'
            picture_case=args.matrix=='pictures'
            module_case=args.matrix=='modules'
            report_case=args.matrix=='report-schemas'
            physical_template_case=args.matrix in ('physical-templates','wide-templates')
            if report_case:
                donor_db=root/'donor-base'
                donor_db.mkdir()
                shutil.copyfile(target/'applied.1CD',donor_db/'1Cv8.1CD')
                assert native.sha(donor_db/'1Cv8.1CD')==target_entry['applied_sha256']
                donor_source=root/'donor-source'
                call('export-donor',[binary,'infobase','config','export',f'--platform={profile}',f'--db-path={donor_db}',f'--data={root/"donor-data"}',donor_source])
                donor_snapshot=root/'donor-snapshot.json'
                call('snapshot-donor',[reader,donor_db/'1Cv8.1CD',donor_snapshot])
                oracle=json.loads((target/'applied-rows.json').read_bytes())
                oracle_current=json.loads(donor_snapshot.read_bytes())
                row['donor_snapshot_sha256']=native.sha(donor_snapshot)
                row['frozen_oracle_cache_exact']=registry_plain(oracle_current)==registry_plain(oracle) and help_props_plain(oracle_current)==help_props_plain(oracle)
                frozen_tables,fresh_tables=tables(oracle),tables(oracle_current)
                row['oracle_snapshot_reader_difference_tables']={name:sorted(k for k in frozen_tables.get(name,{}).keys()|fresh_tables.get(name,{}).keys() if frozen_tables.get(name,{}).get(k)!=fresh_tables.get(name,{}).get(k)) for name in sorted(frozen_tables.keys()|fresh_tables.keys()) if frozen_tables.get(name)!=fresh_tables.get(name)}
                expected,changed=prepare_report_schema_edit(initial_source,donor_source,source)
                row['changed_source_paths']=changed
                row['donor_export_sha256']=hashlib.sha256(json.dumps(tree(donor_source),sort_keys=True).encode()).hexdigest()
                row['baseline_native_available']=False
                assert native.sha(donor_db/'1Cv8.1CD')==target_entry['applied_sha256']
            elif physical_template_case:
                expected,changed=prepare_physical_template_edit(profile,case,initial_source,source)
                row['changed_source_paths']=changed
                row['baseline_native_available']=False
            elif module_case:
                expected,changed=prepare_module_edit(case,initial_source,source)
                row['changed_source_paths']=changed
                native_export=old/'native-export'
                row['baseline_native_available']=(native_export/'Configuration.xml').is_file()
                if row['baseline_native_available']:
                    row['baseline_native_diff_paths']=sorted(changed_paths(tree(native_export),initial))
                    row['baseline_native_equal']=not row['baseline_native_diff_paths']
                else:
                    row['baseline_native_equal']=False
                authored=tree(old/'source')
                row['authored_module_diff_paths']=sorted(p for p in changed_paths(authored,initial) if p.startswith('CommonModules/'))
            elif picture_case:
                expected,changed=prepare_picture_edit(case,initial_source,source)
                row['changed_source_paths']=changed
            elif template_case:
                expected,changed,canonicalized=prepare_template_edit(case,target,initial_source,source)
                row['changed_source_paths']=changed
                row['native_canonicalized_paths']=canonicalized
            elif style_case:
                expected,changed=prepare_style_edit(case,old,target,initial_source,source)
                row['changed_source_paths']=changed
            elif role_case:
                security=('V8USERS','V8USERPWDPLCS','V8USERSMATKEYS','_USERSWORKHISTORY')
                counts={name:len(tables(before)[name]['data']['rows']) for name in security}
                assert all(count==0 for count in counts.values())
                row['security_counts']=counts
                expected,changed=native.prepare_role_edit(case,role_source,role_entry,role_target,role_target_entry,donor,initial_source,source,root)
                row['changed_source_paths']=changed
                row['before_source_sha256']=hashlib.sha256(json.dumps(initial,sort_keys=True).encode()).hexdigest()
            elif membership:
                expected,changed,baseline_diff=native.prepare_membership_export(case,old,old_entry,target,target_entry,source,initial_source,allow_retained_baseline_drift=True)
                row['changed_source_paths']=changed
                row['baseline_native_diff_paths']=baseline_diff
                row['baseline_native_equal']=not baseline_diff
                if baseline_diff:
                    diff_file=run/f'{profile}-{case}-baseline-diffs.txt'
                    with diff_file.open('x',encoding='utf-8',newline='\n') as handle:
                        for relative in baseline_diff:
                            native_xml=(old/'native-export'/relative).read_text(encoding='utf-8-sig').splitlines(keepends=True)
                            own_xml=(initial_source/relative).read_text(encoding='utf-8-sig').splitlines(keepends=True)
                            handle.writelines(difflib.unified_diff(native_xml,own_xml,fromfile='native/'+relative,tofile='own/'+relative))
                    row['baseline_diff_sha256']=native.sha(diff_file)
            else:
                shutil.copytree(initial_source,source)
                relative,prior,next_value=native.RETAINED_DESCRIPTORS[case]
                path=source/relative
                path.write_bytes(native.replace_bytes_once(path.read_bytes(),prior,next_value))
                expected=tree(source)
                changed=native.verified_delta(case,initial,expected)
                assert changed == [relative]
                row['changed_source_paths']=changed
            if membership or retained_case:
                registry_preflight=OWN.registry_preflight((profile,case,old,target,old_entry,target_entry,donor))
                assert changed==registry_preflight['controlled_paths']
                assert all(expected.get(path)==digest for path,digest in registry_preflight['expected_changed_hashes'].items())
                row['registry_preflight']=registry_preflight
            config('import',source)
            staged_image=native.sha(db)
            try:
                config('apply','--force','--dynamic=disable')
            except Exception:
                row['apply_refusal_preserved_stage'] = native.sha(db) == staged_image
                raise
            after=snapshot('after')
            row['data_and_schema_exact']=tables(before)==tables(after)
            changed_membership=membership or report_case or physical_template_case or ((style_case or picture_case or module_case) and 'Configuration.xml' in changed)
            registry_check='registry_transition' if changed_membership else 'registry_exact'
            row[registry_check]=registry_plain(before)!=registry_plain(after) if changed_membership else registry_bytes(before)==registry_bytes(after)
            row['stage_empty']=not after['services']['CONFIGSAVE']
            if report_case:
                row['native_forward_registry_plain_exact']=registry_plain(after)==registry_plain(oracle)
                row['native_forward_help_plain_exact']=help_props_plain(after)==help_props_plain(oracle)
                # Read both images with the same pinned independent reader.
                # Frozen snapshots from earlier readers retain their original
                # representation; compare their two measured cache rows too.
                row['native_forward_data_schema_exact']=tables(after)==tables(oracle_current)
            if physical_template_case:
                row['forward_help_plain_exact']=help_props_plain(after)==help_props_plain(before)
            config('export',root/'readback')
            actual=tree(root/'readback')
            row['xml_exact']=actual==expected
            row['xml_diff_paths']=sorted(k for k in actual.keys()|expected.keys() if actual.get(k)!=expected.get(k))
            if role_case:
                row['semantic_diff_paths']=native.role_export_differences(source,root/'readback',expected,actual,changed)
                row['semantic_export_equal']=not row['semantic_diff_paths']
            elif style_case:
                row['semantic_diff_paths']=style_export_differences(source,root/'readback',expected,actual,changed)
                row['semantic_export_equal']=not row['semantic_diff_paths']
            applied_image=native.sha(db)
            config('apply','--force','--dynamic=disable')
            row['repeat_exact']=native.sha(db)==applied_image
            required=['data_and_schema_exact',registry_check,'stage_empty','xml_exact','repeat_exact']
            if report_case:
                required.extend(['frozen_oracle_cache_exact','native_forward_registry_plain_exact','native_forward_help_plain_exact','native_forward_data_schema_exact'])
            if physical_template_case:
                required.append('forward_help_plain_exact')
            if role_case:
                # The authored controls are not canonical native exports.
                # Record byte differences and separately compare semantics.
                required=['data_and_schema_exact','semantic_export_equal','stage_empty','repeat_exact']
            elif style_case:
                required=['data_and_schema_exact',registry_check,'semantic_export_equal','stage_empty','repeat_exact']
            if membership or retained_case or role_case or style_case or template_case or picture_case or module_case or report_case or physical_template_case:
                config('import',initial_source)
                config('apply','--force','--dynamic=disable')
                reverse=snapshot('reverse')
                row['reverse_data_schema_exact']=tables(before)==tables(reverse)
                row['reverse_registry_exact']=registry_bytes(before)==registry_bytes(reverse)
                before_plain,reverse_plain=registry_plain(before),registry_plain(reverse)
                row['reverse_registry_plain_exact']=before_plain==reverse_plain
                row['before_registry_plain_sha256']=hashlib.sha256(before_plain).hexdigest()
                row['reverse_registry_plain_sha256']=hashlib.sha256(reverse_plain).hexdigest()
                if before_plain!=reverse_plain:
                    diff_file=run/f'{profile}-{case}-reverse-registry-diff.txt'
                    with diff_file.open('x',encoding='utf-8',newline='\n') as handle:
                        handle.writelines(difflib.unified_diff(before_plain.decode('utf-8-sig').splitlines(keepends=True),reverse_plain.decode('utf-8-sig').splitlines(keepends=True),fromfile='before',tofile='reverse'))
                    row['reverse_registry_diff_sha256']=native.sha(diff_file)
                row['reverse_stage_empty']=not reverse['services']['CONFIGSAVE']
                config('export',root/'reverse-export')
                row['reverse_xml_exact']=tree(root/'reverse-export')==initial
                reverse_image=native.sha(db)
                config('apply','--force','--dynamic=disable')
                row['reverse_repeat_exact']=native.sha(db)==reverse_image
                required.extend(['reverse_data_schema_exact','reverse_registry_exact','reverse_stage_empty','reverse_xml_exact','reverse_repeat_exact'])
                if membership or retained_case:
                    row['dump_info_proof']=OWN.dump_info_proof(profile,registry_preflight,initial_source,initial_source,root/'readback',root/'reverse-export')
                    row['dump_info_exact']=row['dump_info_proof']['success']
                    required.append('dump_info_exact')
                if report_case or physical_template_case:
                    row['reverse_help_plain_exact']=help_props_plain(reverse)==help_props_plain(before)
                    required.append('reverse_help_plain_exact')
            row['strict_pass']=all(row[name] for name in required)
            if membership or retained_case or role_case or style_case or template_case or picture_case or module_case or report_case or physical_template_case:
                row['logical_pass']=all(row[name] for name in required if name!='reverse_registry_exact') and row['reverse_registry_plain_exact']
                row['native_source_complete']=row['strict_pass'] and row.get('baseline_native_equal',False)
        except Exception as e:
            row['strict_pass']=False
            row['error']=str(e)
        finally:
            try:
                assert native.sha(old/'applied.1CD')==old_entry['applied_sha256']
                assert native.sha(target/'applied.1CD')==target_entry['applied_sha256']
                assert native.tree(old/'source')==old_entry['source'] and native.tree(target/'source')==target_entry['source']
                if donor is not None:
                    folder,entry=donor
                    assert native.sha(folder/'applied.1CD')==entry['applied_sha256'] and native.tree(folder/'source')==entry['source']
            except Exception:
                row['retain_scratch_reason']='immutable File control identity changed or could not be verified'
                raise
    save()
    print(profile,case,'PASS' if row['strict_pass'] else 'FAIL',row.get('error','')[-250:],flush=True)
receipt['complete']=True
receipt['passed']=sum(c['strict_pass'] for c in receipt['cases'])
save()
print('manifest',run/'manifest.json',native.sha(run/'manifest.json'), 'passed',receipt['passed'],'/',len(plans),flush=True)
raise SystemExit(0 if receipt['passed'] == len(plans) else 1)
