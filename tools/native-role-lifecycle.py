"""Compact, opt-in native File oracle for Role and root-leaf membership changes.

The inputs are the three generated, immutable first-apply Role controls.
No production databases or typical configuration corpus is used. The output
is local evidence only, never a fixture commit. Run serially in the native
reference lane after confirming sufficient lab space on F.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import time
import uuid
import xml.etree.ElementTree as ET
import zlib


PROFILES = ('8.3.27.2214', '8.5.1.1529')
GIB = 1024**3
MIB = 1024**2
FILE_RESERVE = 15 * GIB
CONTROL_MANIFEST = 'ffe301d03a7b96cc4fae7baf14b7f43cbb329142929a3c5f39b4fd5fa8668b02'
REGISTRY_COHORT = ('registry-family-native-cohort-30026a003d', '1e7885aca063e88f99a46a7dc48a8656e387c81aa3e0350b2fd241dbf5d3867b')
REGISTRY_AUX27 = ('registry-family-native-cohort-37336d2ea3', 'bf2f182585a37d6ad8661db584c187e180dac93e32a9db82fc33c34d490a7e0e')
REGISTRY_CASES = ('root-leaf-add', 'root-leaf-remove')
REGISTRY_ONLY_CASES = ('root-leaf-registry-only-add', 'root-leaf-registry-only-remove')
REGISTRY_ONLY_KINDS = {
    'EventSubscriptions':'EventSubscription', 'FunctionalOptionsParameters':'FunctionalOptionsParameter',
    'HTTPServices':'HTTPService', 'Interfaces':'Interface', 'StyleItems':'StyleItem',
    'WebServices':'WebService', 'XDTOPackages':'XDTOPackage', 'PaletteColors':'PaletteColor',
}
OTHER_REGISTRY_KINDS = {'DocumentNumerators':'DocumentNumerator', 'SessionParameters':'SessionParameter', 'WebSocketClients':'WebSocketClient'}
RETAINED_DESCRIPTORS = {
    'retain-event-change': ('EventSubscriptions/CovEvent_OnWrite.xml', b'<Event>OnWrite</Event>', b'<Event>BeforeWrite</Event>'),
    'retain-style-item-change': ('StyleItems/CovStyleColorTomato.xml', b'web:Tomato', b'web:Linen'),
    'retain-http-service-change': ('HTTPServices/CovRootURL_billing.xml', b'<RootURL>billing</RootURL>', b'<RootURL>billing-v2</RootURL>'),
    'retain-web-service-change': ('WebServices/CovTemplate.xml', b'<SessionMaxAge>20</SessionMaxAge>', b'<SessionMaxAge>21</SessionMaxAge>'),
    'retain-interface-change': ('Interfaces/CovTemplate.xml', b'<Switchable>true</Switchable>', b'<Switchable>false</Switchable>'),
    'retain-functional-parameter-change': ('FunctionalOptionsParameters/CovTemplate.xml', b'<Use>\r\n\t\t\t\t<xr:Item xsi:type="xr:MDObjectRef">Document.CovRecorder</xr:Item>\r\n\t\t\t</Use>', b'<Use/>'),
    'retain-xdto-change': ('XDTOPackages/CovTemplate.xml', b'<Namespace>http://www.sample-package.org</Namespace>', b'<Namespace>http://www.sample-package.org/v2</Namespace>'),
    'retain-session-parameter-change': ('SessionParameters/CovTemplate.xml', b'<v8:Length>10</v8:Length>', b'<v8:Length>11</v8:Length>'),
    'retain-numerator-change': ('DocumentNumerators/CovNumberLength_11.xml', b'<NumberLength>11</NumberLength>', b'<NumberLength>12</NumberLength>'),
    'retain-palette-change': ('PaletteColors/CovTemplate.xml', b'<Color>#000000</Color>', b'<Color>#123456</Color>'),
}
REGISTRY_FOLDERS = frozenset(('DocumentNumerators', 'EventSubscriptions', 'FunctionalOptionsParameters', 'HTTPServices', 'Interfaces', 'SessionParameters', 'StyleItems', 'WebServices', 'WebSocketClients', 'XDTOPackages', 'PaletteColors'))
ROLE = 'CovObjectRights'
RENAMED = 'RoleLifecycleRenamed'
SCAFFOLD_ROLE = 'CovTemplate'
FIRST_ROLE_CONTROLS = {
    PROFILES[0]: ('initial-nonpersistent-roles-all-e0fd606aee', '82725a62dc6c79118e2ab972aa68ff893a2592dd640e20bf416441d9e6222dd4'),
    PROFILES[1]: ('initial-nonpersistent-roles-all-69fdb96785', '8be74114ce30c231482101839adf7a3d3f119c66648369a8d1fa981c83e957c8'),
}
FIRST_CASES = ('add-first-empty', 'add-first-rights', 'add-first-default')
LAST_CASES = ('remove-last-role', 'remove-all-roles')
RETAINED_BODY_CASE = 'add-body-to-retained-role'
CASES = (
    ('add-empty', 'empty-role', 'rights-role'),
    ('add-rights', 'empty-role', 'rights-role'),
    ('remove-rights', 'rights-role', 'empty-role'),
    ('rename-rights', 'rights-role', 'rights-role'),
    ('remove-default', 'default-role', 'empty-role'),
    ('clear-default', 'default-role', 'rights-role'),
    ('set-default', 'rights-role', 'default-role'),
    ('rename-default', 'default-role', 'default-role'),
    ('remove-rights-body', 'rights-role', 'rights-role'),
    ('remove-last-role', 'empty-role', 'empty-role'),
    ('remove-all-roles', 'default-role', 'default-role'),
)


def sha(path):
    with path.open('rb') as handle:
        return hashlib.file_digest(handle, 'sha256').hexdigest()


def tree(root):
    return {p.relative_to(root).as_posix(): sha(p) for p in sorted(root.rglob('*')) if p.is_file()}


def reserve(root, backend='file'):
    assert backend in ('file', 'postgresql', 'mssql')
    minimum = 15 if backend == 'file' else 20
    if shutil.disk_usage(root).free < minimum * 1024**3:
        raise RuntimeError(f'{backend}: free lab reserve below {minimum} GiB')


def estimated_peak(root, plans, candidate=False):
    """Conservative preflight, not a product size or actual peak ceiling."""
    retained = 0
    transient = 0
    for _, _, old, new, _, _, donor in plans:
        folders = {old, new}
        if donor is not None:
            folders.add(donor[0])
        db = max((folder / 'applied.1CD').stat().st_size for folder in folders)
        rows = max((folder / 'applied-rows.json').stat().st_size for folder in folders)
        sources = sum(sum(path.stat().st_size for path in (folder / 'source').rglob('*') if path.is_file()) for folder in folders)
        # Base, four retained database snapshots, possible native backup,
        # source/before/after exports, snapshot JSON and log allowance.
        retained += 8 * db + 4 * rows + 3 * sources + 8 * MIB
        if candidate:
            retained += 6 * db + 4 * rows + 3 * sources + 2 * MIB
        transient = max(transient, 4 * db + 2 * rows + 2 * sources)
    # Only one fresh native cache is live at a time. Keep an allowance above
    # the observed previous sub-GiB native rebuild caches, and recheck the
    # real reserve before every invocation.
    cache = 2 * GIB
    total = retained + transient + cache
    free = shutil.disk_usage(root).free
    return {'free_bytes': free, 'reserve_bytes': FILE_RESERVE, 'retained_allowance_bytes': retained,
            'serial_temporary_allowance_bytes': transient, 'serial_native_cache_allowance_bytes': cache,
            'estimated_peak_bytes': total, 'margin_bytes': free - FILE_RESERVE - total,
            'eligible': free >= FILE_RESERVE + total}


def control(root, manifest, profile, mode):
    entry = next(c for c in manifest['cases'] if c['profile'] == profile and c['mode'] == mode)
    assert entry['success']
    folder = root / profile / mode
    assert sha(folder / 'applied.1CD') == entry['applied_sha256']
    assert sha(folder / 'applied-rows.json') == entry['readback_sha256']
    assert tree(folder / 'source') == entry['source']
    return folder, entry


def role_cohort_plans(lab, controls, valid_first=False):
    controls = controls.resolve(strict=True)
    assert controls.is_relative_to(lab)
    manifest_path = controls / 'manifest.json'
    assert sha(manifest_path) == CONTROL_MANIFEST
    manifest = json.loads(manifest_path.read_bytes())
    for profile in PROFILES:
        for case, before_mode, target_mode in CASES:
            old, old_entry = control(controls, manifest, profile, before_mode)
            new, new_entry = control(controls, manifest, profile, target_mode)
            changed = source_delta(old_entry['source'], planned_source(case, new, new_entry))
            print(profile, case, len(changed), 'controlled source paths')
            yield profile, case, old, new, old_entry, new_entry, None
        first_folder, first_manifest_sha = FIRST_ROLE_CONTROLS[profile]
        first_root = (lab / first_folder).resolve(strict=True)
        assert first_root.is_relative_to(lab)
        first_manifest = first_root / 'manifest.json'
        assert sha(first_manifest) == first_manifest_sha
        old, old_entry = control(first_root, json.loads(first_manifest.read_bytes()), profile, 'roles-all')
        donor = control(controls, manifest, profile, 'rights-role')
        # The historical roles-all preimages have a malformed ordinary
        # versions count. For a positive first-Role oracle, initialize from
        # this valid seed and derive the role-free image by remove-last-role.
        seed, seed_entry = control(controls, manifest, profile, 'empty-role')
        for case in FIRST_CASES:
            changed = source_delta(old_entry['source'], planned_source(case, old, old_entry, donor))
            print(profile, case, len(changed), 'controlled source paths')
            if valid_first:
                yield profile, case, seed, seed, seed_entry, seed_entry, donor
            else:
                yield profile, case, old, old, old_entry, old_entry, donor
        old, old_entry = control(controls, manifest, profile, 'empty-role')
        changed = source_delta(old_entry['source'], planned_source(RETAINED_BODY_CASE, old, old_entry, donor))
        print(profile, RETAINED_BODY_CASE, len(changed), 'controlled source paths')
        yield profile, RETAINED_BODY_CASE, old, old, old_entry, old_entry, donor


def registry_cohort_plans(lab):
    root = (lab / REGISTRY_COHORT[0]).resolve(strict=True)
    assert root.is_relative_to(lab)
    manifest = root / 'manifest.json'
    assert sha(manifest) == REGISTRY_COHORT[1]
    entries = json.loads(manifest.read_bytes())['cases']

    def checked(profile, mode):
        entry = next(c for c in entries if c['profile'] == profile and c['mode'] == mode)
        assert entry['success']
        folder = root / (profile + '-' + mode)
        if profile == PROFILES[0] and mode == 'aux-only':
            parent = (lab / REGISTRY_AUX27[0]).resolve(strict=True)
            assert parent.is_relative_to(lab) and sha(parent / 'manifest.json') == REGISTRY_AUX27[1]
            folder = parent / (profile + '-' + mode)
            reference = entry['reused_immutable_control']
            assert reference['manifest_sha256'] == REGISTRY_AUX27[1]
            assert Path(reference['directory']).resolve(strict=True) == folder.resolve(strict=True)
        folder = folder.resolve(strict=True)
        assert folder.is_relative_to(lab)
        assert sha(folder / 'applied.1CD') == entry['applied_sha256']
        assert sha(folder / 'applied-rows.json') == entry['readback_sha256']
        assert tree(folder / 'source') == entry['source']
        return folder, entry

    for profile in PROFILES:
        auxiliary, a = checked(profile, 'aux-only')
        mixed, b = checked(profile, 'mixed-cohort')
        for case, old, new, old_entry, new_entry in ((REGISTRY_CASES[0], auxiliary, mixed, a, b), (REGISTRY_CASES[1], mixed, auxiliary, b, a)):
            changed = verified_delta(case, old_entry['source'], new_entry['source'])
            print(profile, case, len(changed), 'controlled source paths')
            yield profile, case, old, new, old_entry, new_entry, None
        for case,old,old_entry in ((REGISTRY_ONLY_CASES[0],auxiliary,a),(REGISTRY_ONLY_CASES[1],mixed,b)):
            expected=planned_source(case,mixed,b)
            changed=verified_delta(case,old_entry['source'],expected)
            _,_,_,_,canonical_changed=planned_membership_export(case,old,old_entry,mixed,b)
            assert canonical_changed==changed, 'canonical membership changed a different descriptor census'
            print(profile,case,len(changed),'controlled source paths')
            yield profile,case,old,mixed,old_entry,b,None
        for case, (relative, _, _) in RETAINED_DESCRIPTORS.items():
            if case == 'retain-palette-change' and profile == PROFILES[0]:
                assert relative not in b['source']
                continue
            changed = verified_delta(case, b['source'], planned_source(case, mixed, b))
            print(profile, case, len(changed), 'controlled source paths')
            yield profile, case, mixed, mixed, b, b, None


def replace_bytes_once(data, old, new):
    assert data.count(old) == 1, old
    return data.replace(old, new, 1)


def filtered_registry_source(case,target,expected,source_folder='source'):
    """Isolate only registry-only kinds with existing harmless checker rules.
    The other descriptor families and WebSocket runtime remain independent.
    Never claim this filtered tree is a previously applied native state."""
    assert case in REGISTRY_ONLY_CASES
    omitted=OTHER_REGISTRY_KINDS if case==REGISTRY_ONLY_CASES[0] else REGISTRY_ONLY_KINDS
    root=(target/source_folder/'Configuration.xml').read_bytes()
    removed=[]
    for relative in sorted(expected):
        parts=Path(relative).parts
        if parts[0] not in omitted: continue
        assert len(parts)==2 and Path(relative).suffix=='.xml'
        kind=omitted[parts[0]]
        member=Path(relative).stem
        root=replace_bytes_once(root,f'\t\t\t<{kind}>{member}</{kind}>\r\n'.encode(),b'')
        removed.append(relative)
    assert removed
    return root,removed


def canonical_source_hashes(path):
    return {name:digest for name,digest in tree(path).items() if name!='ConfigDumpInfo.xml'}


def planned_membership_export(case,before,before_entry,target,target_entry):
    """Use independently frozen native exports, not their noncanonical build inputs."""
    for folder,entry in ((before,before_entry),(target,target_entry)):
        assert tree(folder/'native-export')==entry['export'], 'native control export drifted'
    old={name:digest for name,digest in before_entry['export'].items() if name!='ConfigDumpInfo.xml'}
    expected={name:digest for name,digest in target_entry['export'].items() if name!='ConfigDumpInfo.xml'}
    root,removed=filtered_registry_source(case,target,expected,'native-export')
    expected['Configuration.xml']=hashlib.sha256(root).hexdigest()
    for relative in removed:
        assert expected.pop(relative)
    changed=verified_delta(case,old,expected)
    return old,expected,root,removed,changed


def prepare_membership_export(case,before,before_entry,target,target_entry,source,before_export,allow_retained_baseline_drift=False):
    old,expected,root,removed,changed=planned_membership_export(case,before,before_entry,target,target_entry)
    actual=canonical_source_hashes(before_export)
    different=sorted(name for name in old.keys()|actual.keys() if old.get(name)!=actual.get(name))
    assert not different or (allow_retained_baseline_drift and actual.keys()==old.keys() and set(different).isdisjoint(changed)), f'before export differs from frozen native control: {different}'
    # Overlay the exact native-vouched membership delta on the actual
    # baseline; never overwrite unrelated XML with a different exporter.
    shutil.copytree(before_export,source)
    removed_from_before=set(actual)-set(expected)
    for relative in sorted(removed_from_before|{'ConfigDumpInfo.xml'}):
        path=source/relative
        assert path.resolve().is_relative_to(source.resolve()) and path.is_file()
        path.unlink()
    (source/'Configuration.xml').write_bytes(root)
    for relative in sorted(set(expected)-set(actual)):
        path=source/relative
        assert path.resolve().is_relative_to(source.resolve()) and not path.exists()
        path.parent.mkdir(parents=True,exist_ok=True)
        shutil.copyfile(target/'native-export'/relative,path)
    projected={name:actual.get(name,digest) if name not in changed else digest for name,digest in expected.items()}
    assert tree(source)==projected, 'materialized canonical membership differs from frozen plan'
    assert verified_delta(case,actual,projected)==changed
    return projected,changed,different


def rename_reference(case, relative, data, old, new):
    data = replace_bytes_once(data, old, new)
    if case == 'rename-default' and relative == 'Configuration.xml':
        data = replace_bytes_once(data, f'>Role.{ROLE}<'.encode(), f'>Role.{RENAMED}<'.encode())
    return data


def root_members(source):
    ns = '{http://v8.1c.ru/8.3/MDClasses}'
    root = ET.parse(source / 'Configuration.xml').getroot().find(ns + 'Configuration')
    assert root is not None
    return root.find(ns + 'ChildObjects')


def first_role_root(case, target, donor):
    assert case in FIRST_CASES
    source = target / 'source'
    role_source = donor / 'source'
    members = root_members(source)
    assert members is not None
    ns = '{http://v8.1c.ru/8.3/MDClasses}'
    assert not any(x.tag == ns + 'Role' for x in members)
    assert sum(x.tag == ns + 'Catalog' and x.text == SCAFFOLD_ROLE for x in members) == 1
    role = ET.parse(role_source / f'Roles/{ROLE}.xml').getroot().find(ns + 'Role')
    assert role is not None and role.find(ns + 'Properties').find(ns + 'Name').text == ROLE
    role_id = str(uuid.UUID(role.attrib['uuid']))
    # This is a fresh owner in the entire closed source, not an adopted or
    # unrelated descriptor reusing the fixture's identity.
    for path in source.rglob('*.xml'):
        meta = ET.parse(path).getroot()
        if meta.tag == ns + 'MetaDataObject':
            assert all(str(uuid.UUID(x.attrib['uuid'])) != role_id for x in meta if 'uuid' in x.attrib)
    rights = ET.parse(role_source / f'Roles/{ROLE}/Ext/Rights.xml').getroot()
    rights_ns = '{http://v8.1c.ru/8.2/roles}'
    assert {obj.find(rights_ns + 'name').text for obj in rights.findall(rights_ns + 'object')} == {f'Catalog.{SCAFFOLD_ROLE}'}
    data = (source / 'Configuration.xml').read_bytes()
    data = replace_bytes_once(data, b'</ChildObjects>', f'<Role>{ROLE}</Role></ChildObjects>'.encode())
    if case == 'add-first-default':
        data = replace_bytes_once(data, b'<DefaultRoles/>', f'<DefaultRoles><xr:Item xsi:type="xr:MDObjectRef">Role.{ROLE}</xr:Item></DefaultRoles>'.encode())
    return data


def last_role_root(case, target):
    assert case in LAST_CASES
    source = target / 'source'
    members = root_members(source)
    ns = '{http://v8.1c.ru/8.3/MDClasses}'
    roles = {x.text for x in members if x.tag == ns + 'Role'}
    expected = {SCAFFOLD_ROLE} if case == 'remove-last-role' else {SCAFFOLD_ROLE, ROLE}
    assert roles == expected
    data = (source / 'Configuration.xml').read_bytes()
    for role in sorted(roles):
        data = replace_bytes_once(data, f'<Role>{role}</Role>'.encode(), b'')
    if case == 'remove-all-roles':
        data = replace_bytes_once(data, f'<DefaultRoles><xr:Item xsi:type="xr:MDObjectRef">Role.{ROLE}</xr:Item></DefaultRoles>'.encode(), b'<DefaultRoles/>')
    return data, roles


def retained_empty_role_body(target, donor):
    ns = '{http://v8.1c.ru/8.3/MDClasses}'
    source = target / 'source'
    members = root_members(source)
    assert [x.text for x in members if x.tag == ns + 'Role'] == [SCAFFOLD_ROLE]
    assert sum(x.tag == ns + 'Catalog' and x.text == SCAFFOLD_ROLE for x in members) == 1
    role = ET.parse(source / f'Roles/{SCAFFOLD_ROLE}.xml').getroot().find(ns + 'Role')
    owner = str(uuid.UUID(role.attrib['uuid']))
    rows = json.loads((target / 'applied-rows.json').read_bytes())['services']['CONFIG']
    assert any(row['name'].lower() == owner for row in rows)
    assert not any(row['name'].lower() == owner + '.0' for row in rows)
    relative = f'Roles/{SCAFFOLD_ROLE}/Ext/Rights.xml'
    assert not (source / relative).exists()
    data = (donor / 'source' / f'Roles/{ROLE}/Ext/Rights.xml').read_bytes()
    rights_ns = '{http://v8.1c.ru/8.2/roles}'
    rights = ET.fromstring(data)
    assert {obj.find(rights_ns + 'name').text for obj in rights.findall(rights_ns + 'object')} == {f'Catalog.{SCAFFOLD_ROLE}'}
    return relative, data


def planned_source(case, target, target_entry, role_donor=None):
    """Validate the exact future source edits without creating directories."""
    expected = dict(target_entry['source'])
    if case in REGISTRY_ONLY_CASES:
        root,removed=filtered_registry_source(case,target,expected)
        expected['Configuration.xml']=hashlib.sha256(root).hexdigest()
        for relative in removed:
            assert expected.pop(relative)
    elif case in RETAINED_DESCRIPTORS:
        relative, old, new = RETAINED_DESCRIPTORS[case]
        data = (target / 'source' / relative).read_bytes()
        expected[relative] = hashlib.sha256(replace_bytes_once(data, old, new)).hexdigest()
    elif case in ('add-empty', 'remove-rights-body'):
        assert expected.pop(f'Roles/{ROLE}/Ext/Rights.xml')
    elif case in ('rename-rights', 'rename-default'):
        for path, marker, replacement, renamed in (
            ('Configuration.xml', f'<Role>{ROLE}</Role>', f'<Role>{RENAMED}</Role>', 'Configuration.xml'),
            (f'Roles/{ROLE}.xml', f'<Name>{ROLE}</Name>', f'<Name>{RENAMED}</Name>', f'Roles/{RENAMED}.xml'),
        ):
            data = (target / 'source' / path).read_bytes()
            expected.pop(path)
            expected[renamed] = hashlib.sha256(rename_reference(case, path, data, marker.encode(), replacement.encode())).hexdigest()
        expected[f'Roles/{RENAMED}/Ext/Rights.xml'] = expected.pop(f'Roles/{ROLE}/Ext/Rights.xml')
    elif case in FIRST_CASES:
        donor, donor_entry = role_donor
        expected['Configuration.xml'] = hashlib.sha256(first_role_root(case, target, donor)).hexdigest()
        descriptor = f'Roles/{ROLE}.xml'
        assert descriptor not in expected
        expected[descriptor] = donor_entry['source'][descriptor]
        if case != 'add-first-empty':
            rights = f'Roles/{ROLE}/Ext/Rights.xml'
            assert rights not in expected
            expected[rights] = donor_entry['source'][rights]
    elif case in LAST_CASES:
        data, roles = last_role_root(case, target)
        expected['Configuration.xml'] = hashlib.sha256(data).hexdigest()
        for role in roles:
            assert expected.pop(f'Roles/{role}.xml')
            for path in list(expected):
                if path.startswith(f'Roles/{role}/'):
                    assert path == f'Roles/{ROLE}/Ext/Rights.xml'
                    expected.pop(path)
    elif case == RETAINED_BODY_CASE:
        donor, donor_entry = role_donor
        relative, data = retained_empty_role_body(target, donor)
        assert relative not in expected
        expected[relative] = hashlib.sha256(data).hexdigest()
        assert expected[relative] == donor_entry['source'][f'Roles/{ROLE}/Ext/Rights.xml']
    return expected


def source_delta(before, expected):
    changed = sorted(k for k in before.keys() | expected.keys() if before.get(k) != expected.get(k))
    allowed = {'Configuration.xml', f'Roles/{ROLE}.xml', f'Roles/{ROLE}/Ext/Rights.xml', f'Roles/{RENAMED}.xml', f'Roles/{RENAMED}/Ext/Rights.xml', f'Roles/{SCAFFOLD_ROLE}.xml', f'Roles/{SCAFFOLD_ROLE}/Ext/Rights.xml'}
    assert changed and set(changed) <= allowed, changed
    return changed


def verified_delta(case, before, expected):
    if case in RETAINED_DESCRIPTORS:
        changed = sorted(k for k in before.keys() | expected.keys() if before.get(k) != expected.get(k))
        assert before.keys() == expected.keys() and changed == [RETAINED_DESCRIPTORS[case][0]], changed
        return changed
    if case not in REGISTRY_CASES and case not in REGISTRY_ONLY_CASES:
        return source_delta(before, expected)
    assert before['Configuration.xml'] != expected['Configuration.xml']
    old = set(before) - {'Configuration.xml'}
    new = set(expected) - {'Configuration.xml'}
    assert all(before[path] == expected[path] for path in old & new)
    added, removed = new - old, old - new
    if case in (REGISTRY_CASES[0],REGISTRY_ONLY_CASES[0]):
        assert added and not removed
    else:
        assert removed and not added
    paths = added | removed
    folders=REGISTRY_ONLY_KINDS if case in REGISTRY_ONLY_CASES else REGISTRY_FOLDERS
    assert all(len(Path(path).parts) == 2 and Path(path).parts[0] in folders and Path(path).suffix == '.xml' for path in paths)
    return sorted(paths | {'Configuration.xml'})


def prepare_source(case, target, source, role_donor=None):
    shutil.copytree(target / 'source', source)
    if case in REGISTRY_ONLY_CASES:
        root,removed=filtered_registry_source(case,target,tree(source))
        (source/'Configuration.xml').write_bytes(root)
        for relative in removed:
            path=source/relative
            assert path.resolve().is_relative_to(source.resolve()) and path.is_file()
            path.unlink()
    elif case in RETAINED_DESCRIPTORS:
        relative, old, new = RETAINED_DESCRIPTORS[case]
        path = source / relative
        path.write_bytes(replace_bytes_once(path.read_bytes(), old, new))
    elif case in ('add-empty', 'remove-rights-body'):
        # Keep the Role descriptor/member and omit its optional rights
        # sidecar. Delete only the exact file in this new owned copy.
        (source / f'Roles/{ROLE}/Ext/Rights.xml').unlink()
    elif case in ('rename-rights', 'rename-default'):
        root = source / 'Configuration.xml'
        root.write_bytes(rename_reference(case, 'Configuration.xml', root.read_bytes(), f'<Role>{ROLE}</Role>'.encode(), f'<Role>{RENAMED}</Role>'.encode()))
        descriptor = source / f'Roles/{ROLE}.xml'
        descriptor.write_bytes(rename_reference(case, f'Roles/{ROLE}.xml', descriptor.read_bytes(), f'<Name>{ROLE}</Name>'.encode(), f'<Name>{RENAMED}</Name>'.encode()))
        descriptor.rename(source / f'Roles/{RENAMED}.xml')
        (source / 'Roles' / ROLE).rename(source / 'Roles' / RENAMED)
    elif case in FIRST_CASES:
        donor, _ = role_donor
        (source / 'Configuration.xml').write_bytes(first_role_root(case, target, donor))
        role_root = source / 'Roles'
        role_root.mkdir(exist_ok=True)
        shutil.copyfile(donor / 'source' / f'Roles/{ROLE}.xml', role_root / f'{ROLE}.xml')
        if case != 'add-first-empty':
            rights = role_root / ROLE / 'Ext' / 'Rights.xml'
            rights.parent.mkdir(parents=True)
            shutil.copyfile(donor / 'source' / f'Roles/{ROLE}/Ext/Rights.xml', rights)
    elif case in LAST_CASES:
        data, roles = last_role_root(case, target)
        (source / 'Configuration.xml').write_bytes(data)
        for role in roles:
            (source / f'Roles/{role}.xml').unlink()
        if case == 'remove-all-roles':
            (source / f'Roles/{ROLE}/Ext/Rights.xml').unlink()
    elif case == RETAINED_BODY_CASE:
        relative, data = retained_empty_role_body(target, role_donor[0])
        path = source / relative
        path.parent.mkdir(parents=True)
        path.write_bytes(data)


MD = '{http://v8.1c.ru/8.3/MDClasses}'


def role_root(folder):
    root = ET.parse(folder/'Configuration.xml').getroot()
    config = root.find(MD+'Configuration')
    assert config is not None
    members = config.find(MD+'ChildObjects')
    defaults = config.find(MD+'Properties').find(MD+'DefaultRoles')
    assert members is not None and defaults is not None
    return root, members, defaults


def semantic_xml(node):
    text=node.text or ''
    tail=node.tail or ''
    return (node.tag,sorted(node.attrib.items()),text if text.strip() else '',
            tail if tail.strip() else '',[semantic_xml(child) for child in node])


def role_root_signature(folder):
    root,members,defaults=role_root(folder)
    roles=[node.text for node in members if node.tag==MD+'Role']
    assert len(roles)==len(set(roles))
    refs=[semantic_xml(node) for node in defaults]
    for node in list(members):
        if node.tag==MD+'Role':
            members.remove(node)
    for node in list(defaults):
        defaults.remove(node)
    return sorted(roles),refs,semantic_xml(root)


def canonical_role_tree(root):
    return {p:h for p,h in tree(root).items() if p!='ConfigDumpInfo.xml'}


def prepare_role_edit(case, old, old_entry, target, target_entry, donor, initial, source, scratch):
    """Overlay only the authored Role edits onto an actual canonical export."""
    desired=scratch/'authored'
    prepare_source(case,target,desired,donor)
    expected=planned_source(case,target,target_entry,donor)
    assert tree(desired)==expected
    changed=source_delta(old_entry['source'],expected)
    shutil.copytree(initial,source)
    baseline=role_root_signature(initial)
    authored_before=role_root_signature(old/'source')
    authored_after=role_root_signature(desired)
    assert baseline[:2]==authored_before[:2], 'baseline Role membership/default references differ'
    root=source/'Configuration.xml'
    data=root.read_bytes()
    if authored_before[0]!=authored_after[0] or authored_before[1]!=authored_after[1]:
        _,desired_members,_=role_root(desired)
        ordered=[node.text for node in desired_members if node.tag==MD+'Role']
        m=re.search(rb'<ChildObjects>(.*?)</ChildObjects>',data,re.S)
        assert m is not None
        children=m.group(1)
        if authored_before[0]!=authored_after[0]:
            # Canonical XML emitter: one member per line. Group order comes
            # from the configuration schema, not the authored whitespace.
            lines=list(re.finditer(rb'(?m)^\t\t\t<Role>[^<]*</Role>\r?\n',children))
            assert len(lines)==len(baseline[0])
            insert=b''.join(f'\t\t\t<Role>{name}</Role>\r\n'.encode() for name in ordered)
            if lines:
                assert all(a.end()==b.start() for a,b in zip(lines,lines[1:]))
                children=children[:lines[0].start()]+insert+children[lines[-1].end():]
            else:
                earlier={b'Language',b'Subsystem',b'StyleItem',b'Style',b'CommonPicture',b'Interface',b'SessionParameter'}
                following=next((line for line in re.finditer(rb'(?m)^\t\t\t<(\w+)>[^<]*</\1>\r?\n',children) if line.group(1) not in earlier),None)
                assert following is not None, 'first Role fixture lacks a following root member'
                children=children[:following.start()]+insert+children[following.start():]
            data=data[:m.start(1)]+children+data[m.end(1):]
        if authored_before[1]!=authored_after[1]:
            pattern=rb'<DefaultRoles(?:\s*/>|>.*?</DefaultRoles>)'
            _,_,desired_defaults=role_root(desired)
            refs=[node.text for node in desired_defaults]
            if refs:
                assert all(ref and ref.startswith('Role.') for ref in refs)
                content=b''.join(f'\t\t\t\t<xr:Item xsi:type="xr:MDObjectRef">{ref}</xr:Item>\r\n'.encode() for ref in refs)
                desired_default=b'<DefaultRoles>\r\n'+content+b'\t\t\t</DefaultRoles>'
            else:
                desired_default=b'<DefaultRoles/>'
            data,count=re.subn(pattern,lambda _:desired_default,data,flags=re.S)
            assert count==1
        root.write_bytes(data)
    for relative in changed:
        if relative=='Configuration.xml':
            continue
        assert Path(relative).parts[0]=='Roles'
        edit=source/relative
        assert edit.resolve().is_relative_to(source.resolve())
        if relative not in expected:
            assert edit.is_file()
            edit.unlink()
        else:
            edit.parent.mkdir(parents=True,exist_ok=True)
            shutil.copyfile(desired/relative,edit)
    after=role_root_signature(source)
    assert after[:2]==authored_after[:2]
    assert after[2]==baseline[2], 'unrelated root properties or objects changed'
    return canonical_role_tree(source),changed


def role_export_differences(source,readback,expected,actual,changed):
    differences=[]
    for relative in sorted(expected.keys()|actual.keys()):
        if expected.get(relative)==actual.get(relative):
            continue
        if relative not in expected or relative not in actual:
            differences.append(relative)
        elif relative=='Configuration.xml' and relative in changed:
            if role_root_signature(source)!=role_root_signature(readback):
                differences.append(relative)
        elif relative in changed and relative.startswith('Roles/'):
            if semantic_xml(ET.parse(source/relative).getroot())!=semantic_xml(ET.parse(readback/relative).getroot()):
                differences.append(relative)
        else:
            differences.append(relative)
    return differences


def security_census(snapshot):
    """Record all tables that the reader exposes; do not infer empty user
    state from absent rows or a failed table decode."""
    data = json.loads(snapshot.read_bytes())
    result = {}
    for table in data['tables']:
        rows = table.get('data', {}).get('rows')
        result[table['name']] = {
            'rows': len(rows) if isinstance(rows, list) else None,
            'data_sha256': hashlib.sha256(json.dumps(table.get('data'), sort_keys=True, ensure_ascii=False).encode()).hexdigest(),
        }
    return result


def file_snapshot_delta(left,right):
    """Complete reader census; report every raw service/header difference."""
    a={table['name']:table for table in left['tables']}
    b={table['name']:table for table in right['tables']}
    assert len(a)==len(left['tables']) and len(b)==len(right['tables'])
    nonservice=set(a)|set(b)
    nonservice.difference_update(('CONFIG','CONFIGSAVE','PARAMS','FILES'))
    schema=lambda table:{key:value for key,value in table.items() if key!='data'}
    def service_map(snapshot,table):
        rows=snapshot['services'][table]
        mapped={(row['name'].lower(),row['part']):row for row in rows}
        assert len(mapped)==len(rows), 'duplicate physical service identity'
        return mapped
    return {
        'nonservice_tables_changed':sorted(name for name in nonservice if a.get(name)!=b.get(name)),
        'table_definitions_equal':a.keys()==b.keys() and all(schema(a[name])==schema(b[name]) for name in a),
        'service_raw_differences':{
            table:sorted(key for key in x.keys()|y.keys() if x.get(key)!=y.get(key))
            for table in ('CONFIG','CONFIGSAVE','PARAMS','FILES')
            for x,y in [(service_map(left,table),service_map(right,table))]
        },
    }


def file_registry_plain(snapshot):
    identity='1a621f0f-5568-4183-bd9f-f6ef670e7090.si'
    parts=sorted((row['part'],row['hex']) for row in snapshot['services']['PARAMS'] if row['name'].lower()==identity)
    assert parts and [part for part,_ in parts]==list(range(len(parts)))
    decoder=zlib.decompressobj(-15)
    plain=decoder.decompress(bytes.fromhex(''.join(data for _,data in parts)))+decoder.flush()
    assert decoder.eof and not decoder.unused_data and not decoder.unconsumed_tail
    return plain


def run_case(root, cache, native, reader, profile, case, before, target, before_entry, target_entry, donor, record, save, candidate=None):
    reserve(root)
    work = root / profile / case
    work.mkdir(parents=True)
    base = work / 'base'
    base.mkdir()
    db = base / '1Cv8.1CD'
    shutil.copyfile(before / 'applied.1CD', db)
    assert sha(db) == before_entry['applied_sha256']
    source = work / 'source'
    role_case = case in {c for c,*_ in CASES}|set(FIRST_CASES)|{RETAINED_BODY_CASE}
    if case in REGISTRY_ONLY_CASES:
        _,source_hashes,_,_,changed=planned_membership_export(case,before,before_entry,target,target_entry)
    elif role_case:
        source_hashes,changed=None,None
    else:
        prepare_source(case, target, source, donor)
        source_hashes = tree(source)
        assert source_hashes == planned_source(case, target, target_entry, donor)
        changed = verified_delta(case, before_entry['source'], source_hashes)
    record.update({'profile': profile, 'case': case, 'source_hashes': source_hashes, 'changed_source_paths': changed, 'native_input_sha256': sha(db), 'steps': []})
    if case in REGISTRY_CASES:
        record['independent_first_state_control'] = {'file_sha256': target_entry['applied_sha256'], 'rows_sha256': target_entry['readback_sha256']}
    save()
    tmp = work / 'tmp'
    tmp.mkdir()
    env = dict(os.environ, TEMP=str(tmp), TMP=str(tmp), LANG='en_US.UTF-8')
    common = ['--db-path=' + str(base), '--data=' + str(cache)]

    def invoke(label, argv, own=False, accepted=(0,)):
        if not own and any(str(arg).lower() in ('import', 'export', 'load', 'save') for arg in argv[1:]):
            raise RuntimeError('Native source I/O is disabled; only ibcmd-rs may import/export sources')
        reserve(root)
        start = time.monotonic()
        run_env=env.copy()
        if own:
            run_env['PATH']=''
            for key in list(run_env):
                if key.upper().startswith(('IBCMD_','V8','ONEC','JAVA_','JDK_','EDT_')):
                    del run_env[key]
        proc = subprocess.run([str(a) for a in argv], cwd=work, env=run_env, capture_output=True, timeout=900, creationflags=subprocess.CREATE_NO_WINDOW)
        (work / f'{label}.stdout').write_bytes(proc.stdout)
        (work / f'{label}.stderr').write_bytes(proc.stderr)
        record['steps'].append({'name': label, 'exit': proc.returncode, 'seconds': round(time.monotonic() - start, 3)})
        save()
        if accepted is not None and proc.returncode not in accepted:
            raise RuntimeError(f'{profile}/{case}/{label} refused; preserve evidence')
        return proc.returncode

    def snapshot(label,image=None):
        copy = work / f'{label}.1CD'
        shutil.copyfile(db if image is None else image, copy)
        rows = work / f'{label}-rows.json'
        invoke('read-' + label, [reader, copy, rows])
        record[label] = {'file_sha256': sha(copy), 'rows_sha256': sha(rows), 'table_census': security_census(rows)}
        save()
        return json.loads(rows.read_bytes())

    role_source,role_entry,role_target,role_target_entry=before,before_entry,target,target_entry
    before_export=work/'before-export'
    empty_security = ('V8USERPWDPLCS', 'V8USERS', 'V8USERSMATKEYS', '_USERSWORKHISTORY', '_EXTENSIONSINFO', '_EXTENSIONSINFONGS', '_EXTENSIONSRESTRUCT', '_EXTENSIONSRESTRUCTNGS')
    if case in FIRST_CASES:
        snapshot('seed')
        assert all(record['seed']['table_census'].get(name,{}).get('rows')==0 for name in empty_security)
        setup=work/'first-role-setup'
        setup.mkdir()
        seed_export=setup/'seed-export'
        invoke('export-seed',[native,'infobase','config','export',*common,seed_export])
        removal=setup/'remove-last'
        expected_setup,changed_setup=prepare_role_edit('remove-last-role',before,before_entry,before,before_entry,None,seed_export,removal,setup)
        invoke('import-remove-last',[native,'infobase','config','import',*common,removal])
        invoke('apply-remove-last',[native,'infobase','config','apply',*common,'--dynamic=disable','--force'])
        role_source=work/'role-free'
        role_source.mkdir()
        before_export=role_source/'source'
    before_rows=snapshot('before')
    # The first structural scope is deliberately without assigned users or
    # extension registrations. Missing/failed table reads are not zero.
    assert all(record['before']['table_census'].get(name, {}).get('rows') == 0 for name in empty_security)
    invoke('export-before', [native, 'infobase', 'config', 'export', *common, before_export])
    if case in FIRST_CASES:
        assert role_root_signature(before_export)[:2]==([],[])
        assert not role_export_differences(removal,before_export,expected_setup,canonical_role_tree(before_export),changed_setup)
        nonservice=lambda label:{name:value for name,value in record[label]['table_census'].items() if name not in ('CONFIG','CONFIGSAVE','PARAMS','FILES')}
        assert nonservice('seed')==nonservice('before'), 'native last Role removal changed retained data'
        role_entry={'source':tree(before_export)}
        role_target,role_target_entry=role_source,role_entry
        record['role_free_setup']=True
    if role_case:
        expected,changed=prepare_role_edit(case,role_source,role_entry,role_target,role_target_entry,donor,before_export,source,work)
        source_hashes=tree(source)
        actual_changed=source_delta(canonical_role_tree(before_export),expected)
        assert actual_changed==changed, 'canonical Role edit changed a different path census'
        record.update({'source_hashes':source_hashes,'changed_source_paths':changed})
        save()
    if case in REGISTRY_ONLY_CASES:
        actual_hashes,actual_changed,_=prepare_membership_export(case,before,before_entry,target,target_entry,source,work/'before-export')
        assert actual_hashes==source_hashes and actual_changed==changed
    invoke('import', [native, 'infobase', 'config', 'import', *common, source])
    staged_rows=snapshot('staged')
    invoke('apply', [native, 'infobase', 'config', 'apply', *common, '--dynamic=disable', '--force'])
    native_rows=snapshot('applied')
    invoke('export-after', [native, 'infobase', 'config', 'export', *common, work / 'applied-export'])
    record['native_export'] = tree(work / 'applied-export')
    if role_case:
        record['native_role_semantic_differences']=role_export_differences(source,work/'applied-export',expected,canonical_role_tree(work/'applied-export'),changed)
    invoke('repeat', [native, 'infobase', 'config', 'apply', *common, '--dynamic=disable', '--force'])
    native_repeat=snapshot('repeat')
    record['native_repeat_delta']=file_snapshot_delta(native_rows,native_repeat)
    record['native_reference_complete']=True
    save()
    if candidate is not None:
        candidate_base=work/'candidate-base'
        candidate_base.mkdir()
        candidate_db=candidate_base/'1Cv8.1CD'
        shutil.copyfile(work/'staged.1CD',candidate_db)
        assert sha(candidate_db)==record['staged']['file_sha256']
        own_common=['--db-path='+str(candidate_base),'--data='+str(work/'candidate-data'),'--platform='+profile]
        def own(label,command,*args,accepted=(0,)):
            return invoke(label,[candidate,'infobase','config',command,*own_common,*args],own=True,accepted=accepted)
        result=own('candidate-apply','apply','--dynamic=disable','--force',accepted=None)
        record['candidate_apply_exit']=result
        candidate_rows=snapshot('candidate-applied',candidate_db)
        if result:
            record['candidate_refusal_preserved_stage']=sha(candidate_db)==record['staged']['file_sha256']
            record['candidate_refusal_delta']=file_snapshot_delta(staged_rows,candidate_rows)
            record['candidate_strict_pass']=False
        else:
            own('candidate-export','export',work/'candidate-export')
            own_image=sha(candidate_db)
            own('candidate-repeat','apply','--dynamic=disable','--force')
            record['candidate_repeat_file_exact']=sha(candidate_db)==own_image
            repeated=snapshot('candidate-repeat',candidate_db)
            comparison=file_snapshot_delta(native_rows,candidate_rows)
            record['candidate_vs_native']=comparison
            record['candidate_repeat_delta']=file_snapshot_delta(candidate_rows,repeated)
            native_tree=record['native_export']
            own_tree=tree(work/'candidate-export')
            record['candidate_export_diff_paths']=sorted(path for path in native_tree.keys()|own_tree.keys() if native_tree.get(path)!=own_tree.get(path))
            record['candidate_registry_plain_equal']=file_registry_plain(native_rows)==file_registry_plain(candidate_rows)
            record['candidate_stage_empty']=not candidate_rows['services']['CONFIGSAVE']
            own('candidate-reverse-import','import',before_export)
            own('candidate-reverse-apply','apply','--dynamic=disable','--force')
            reverted=snapshot('candidate-reverted',candidate_db)
            own('candidate-reverse-export','export',work/'candidate-reverse-export')
            record['candidate_reverse_delta']=file_snapshot_delta(before_rows,reverted)
            record['candidate_reverse_registry_plain_equal']=file_registry_plain(before_rows)==file_registry_plain(reverted)
            record['candidate_reverse_source_equal']=canonical_role_tree(before_export)==canonical_role_tree(work/'candidate-reverse-export')
            record['candidate_strict_pass']=(not record['candidate_export_diff_paths'] and not comparison['nonservice_tables_changed'] and comparison['table_definitions_equal']
                and not any(comparison['service_raw_differences'].values()) and record['candidate_registry_plain_equal']
                and record['candidate_stage_empty'] and record['candidate_repeat_file_exact']
                and record['candidate_reverse_source_equal'] and record['candidate_reverse_registry_plain_equal']
                and not record['candidate_reverse_delta']['nonservice_tables_changed'] and record['candidate_reverse_delta']['table_definitions_equal']
                and not reverted['services']['CONFIGSAVE'])
        save()
    assert sha(before / 'applied.1CD') == before_entry['applied_sha256']
    assert tree(before / 'source') == before_entry['source'] and tree(target / 'source') == target_entry['source']
    if donor is not None:
        folder, entry = donor
        assert sha(folder / 'applied.1CD') == entry['applied_sha256'] and tree(folder / 'source') == entry['source']
    assert tree(source) == source_hashes
    record['success'] = True
    save()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--lab-root', type=Path, required=True)
    parser.add_argument('--controls', type=Path, required=True)
    parser.add_argument('--reader', type=Path, required=True)
    parser.add_argument('--reader-sha256', required=True)
    parser.add_argument('--native27', type=Path, required=True)
    parser.add_argument('--native85', type=Path, required=True)
    parser.add_argument('--candidate',type=Path,help='also replay the own binary on a byte-exact clone of each actual native stage')
    parser.add_argument('--candidate-sha256')
    parser.add_argument('--execute', action='store_true', help='run native references; default is read-only plan')
    parser.add_argument('--matrix', choices=('roles', 'registry', 'all'), default='roles', help='choose Role, descriptor-only registry cohort, or both')
    parser.add_argument('--case', action='append', choices=sorted({case for case, *_ in CASES} | set(FIRST_CASES) | {RETAINED_BODY_CASE} | set(REGISTRY_CASES) | set(REGISTRY_ONLY_CASES) | set(RETAINED_DESCRIPTORS)), help='run only these isolated cases (repeatable); default is the complete selected matrix')
    parser.add_argument('--profile', action='append', choices=PROFILES, help='select one or both exact profiles; default is both')
    args = parser.parse_args()
    if args.execute:
        parser.error('Native source import/export is disabled: replay frozen stages and references using ibcmd-rs only.')
    lab = args.lab_root.resolve(strict=True)
    assert os.name == 'nt' and lab.drive.upper() == 'F:' and lab.is_dir()
    controls = args.controls.resolve(strict=True)
    assert controls.is_relative_to(lab)
    manifest_path = controls / 'manifest.json'
    assert sha(manifest_path) == CONTROL_MANIFEST
    reader = args.reader.resolve(strict=True)
    assert sha(reader) == args.reader_sha256
    executables = {PROFILES[0]: args.native27.resolve(strict=True), PROFILES[1]: args.native85.resolve(strict=True)}
    for profile,exe in executables.items():
        assert exe.name.lower()=='ibcmd.exe' and exe.parent.parent.name==profile
    if args.candidate:
        args.candidate=args.candidate.resolve(strict=True)
        assert args.candidate_sha256 and sha(args.candidate)==args.candidate_sha256.lower()
    plans = []
    if args.matrix != 'registry':
        plans.extend(role_cohort_plans(lab, controls, valid_first=True))
    if args.matrix != 'roles':
        plans.extend(registry_cohort_plans(lab))
    if args.profile:
        plans = [plan for plan in plans if plan[0] in args.profile]
    if args.case:
        absent = set(args.case) - {plan[1] for plan in plans}
        if absent:
            parser.error('cases absent from the selected matrix/profiles: ' + ', '.join(sorted(absent)))
        plans = [plan for plan in plans if plan[1] in args.case]
    if not plans:
        parser.error('selection leaves no native cases')
    print('Validated controls; planned native existing stages:', len(plans), 'File reserve 15 GiB; SQL follow-up reserve 20 GiB')
    disk = estimated_peak(lab, plans,candidate=args.candidate is not None)
    print(json.dumps(disk, indent=2))
    if not args.execute:
        return
    if not disk['eligible']:
        raise RuntimeError('F: reserve plus conservative planned native peak is insufficient; no run directory created')
    reserve(lab)
    lane = 'role' if args.matrix == 'roles' else 'registry' if args.matrix == 'registry' else 'role-registry'
    root = lab / ('native-existing-' + lane + '-lifecycle-' + uuid.uuid4().hex)
    root.mkdir()
    receipt = {'control_manifest_sha256': CONTROL_MANIFEST, 'first_role_control_manifests': {p: pair[1] for p, pair in FIRST_ROLE_CONTROLS.items()}, 'reader_sha256': sha(reader), 'native_sha256': {p: sha(exe) for p, exe in executables.items()}, 'preflight': disk, 'planned_cases': [{'profile': p, 'case': case} for p, case, *_ in plans], 'cases': []}
    if args.candidate:
        info=json.loads(subprocess.check_output([str(args.candidate),'build-info'],timeout=30))
        assert info.get('commit') and info.get('dirty') is False
        receipt['candidate_build']=info
        receipt['candidate_sha256']=sha(args.candidate)
    if args.matrix != 'roles':
        receipt['registry_control_manifests'] = [REGISTRY_COHORT[1], REGISTRY_AUX27[1]]

    def save():
        (root / 'manifest.json').write_text(json.dumps(receipt, indent=2, ensure_ascii=False), encoding='utf8')

    # One newly owned native cache per profile, no shared process or prior
    # lab cache. Retain all source/snapshot/log evidence even on a refusal.
    for profile in PROFILES:
        if not any(p == profile for p, *_ in plans):
            continue
        with tempfile.TemporaryDirectory(prefix='role-native-cache-', dir=root) as cache:
            for p, case, old, new, old_entry, new_entry, donor in plans:
                if p != profile:
                    continue
                record = {}
                receipt['cases'].append(record)
                reserve(lab)
                try:
                    run_case(root, Path(cache), executables[p], reader, p, case, old, new, old_entry, new_entry, donor, record, save,args.candidate)
                except Exception as error:
                    record.update({'profile':p,'case':case,'error':str(error),'success':False})
                    save()
                    reserve(lab)
                finally:
                    assert sha(old/'applied.1CD')==old_entry['applied_sha256']
                    assert tree(old/'source')==old_entry['source'] and tree(new/'source')==new_entry['source']
                    if donor is not None:
                        folder,entry=donor
                        assert sha(folder/'applied.1CD')==entry['applied_sha256'] and tree(folder/'source')==entry['source']
    receipt['complete'] = True
    save()
    print('Manifest', root / 'manifest.json', sha(root / 'manifest.json'))
    return 0 if all(c.get('success') and (args.candidate is None or c.get('candidate_strict_pass')) for c in receipt['cases']) else 1


if __name__ == '__main__':
    raise SystemExit(main())
