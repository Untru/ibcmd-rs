"""Derive the configinfo-mismatch fixture from `test_extension`: the same
extension container plus one entry its `configinfo` does not list. No
platform run. Export must reject the unlisted entry before publication.

    python make_configinfo_mismatch_fixture.py

Output: tests/fixtures/external/configinfo_mismatch/input.cfe
"""
import os, struct, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import v8c
from make_closed_module_fixture import refresh_manifest

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)
EXTRA = '11111111-1111-4111-8111-111111111111'


def build_fixture():
    src = os.path.join(REPO, 'tests', 'fixtures', 'external', 'test_extension', 'input.cfe')
    raw = open(src, 'rb').read()
    storage_version = struct.unpack_from('<I', raw, 8)[0]
    entries = v8c.read(src)
    assert EXTRA not in entries
    # Hash the packed rows, including the outer DEFLATE layer of the module.
    # Only after checking the complete manifest add the unlisted row.
    packed = v8c.write15(entries, storage_version, deflate_all=True)
    entries['configinfo'] = refresh_manifest(entries, packed)
    entries[EXTRA] = '﻿{0}'.encode('utf-8')
    container = v8c.write15(entries, storage_version, deflate_all=True)
    del entries[EXTRA]
    assert refresh_manifest(entries, container) == entries['configinfo']
    return container


def main():
    container = build_fixture()
    dst = os.path.join(REPO, 'tests', 'fixtures', 'external', 'configinfo_mismatch')
    os.makedirs(dst, exist_ok=True)
    open(os.path.join(dst, 'input.cfe'), 'wb').write(container)
    print('ok', len(container), 'bytes')


if __name__ == '__main__':
    main()
