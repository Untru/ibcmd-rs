#!/usr/bin/env python3
"""Prepare synthetic inputs for the #840 SQL first-install acceptance.

Reads the already proven public combined-real-world coverage set (requires
the #577 corpus pin). Generates an independent intended 1.2.0.8 update,
without invoking any platform, SQL connection, or native source tool.
The generated update is an input, not a newly measured native oracle.
"""

import argparse
import base64
import hashlib
import json
from pathlib import Path
import re
import shutil
import sys

PLATFORMS = ('8.3.27.2214', '8.5.1.1150', '8.5.1.1529')


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read(path):
    return path.read_text(encoding='utf-8-sig')


def write(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(value.rstrip('\r\n'), encoding='utf-8-sig', newline='\r\n')


def tree(root):
    return {p.relative_to(root).as_posix(): p.read_bytes()
            for p in root.rglob('*') if p.is_file() and p.name != 'ConfigDumpInfo.xml'}


def prepare(source, output, build, rename):
    platform = source / 'coverage' / build
    set_dir = platform / 'extensions/combined-real-world'
    donor = platform / 'extensions/restructuring/input/update'
    if not donor.exists() and build == '8.5.1.1529':
        donor = source / 'coverage/8.5.1.1150/extensions/restructuring/input/update'
    manifest = json.loads((set_dir / 'manifest.json').read_text(encoding='utf-8'))
    require(manifest['evidence']['platform_version'] == build, 'wrong oracle platform')
    variant = manifest['variants'][0]
    require(variant['status'] == 'platform_proven', 'baseline is not platform-proven')
    before_cfe = base64.b64decode((set_dir / variant['file']['path']).read_bytes())
    require(hashlib.sha256(before_cfe).hexdigest() == variant['file']['decoded_sha256'],
            'baseline CFE hash mismatch')
    dest = output / build
    shutil.copytree(set_dir / 'input/base', dest / 'base')
    shutil.copytree(set_dir / 'native/CovCombined', dest / 'before')
    shutil.copytree(dest / 'before', dest / 'after-input')
    (dest / 'before.cfe').write_bytes(before_cfe)
    original = tree(dest / 'before')
    expected = {item['path'].removeprefix('CovCombined/'): item['sha256']
                for item in variant['files']}
    require({p: hashlib.sha256(data).hexdigest() for p, data in original.items()} == expected,
            'baseline XML inventory/hash mismatch')

    after = dest / 'after-input'
    config = after / 'Configuration.xml'
    text = read(config)
    require(text.count('<Version>1.2.0.7</Version>') == 1, 'unexpected baseline version')
    text = text.replace('<Version>1.2.0.7</Version>', '<Version>1.2.0.8</Version>')
    for kind, folder, old, new in (
        ('Catalog', 'Catalogs', 'Cov_Routes', 'Cov_VerifiedAddition'),
        ('InformationRegister', 'InformationRegisters', 'Cov_Existing', 'Cov_VerifiedRegister'),
    ):
        descriptor = rename(read(donor / folder / f'{old}.xml'), old, new,
                            seed='sql-restructure/' + new)
        if kind == 'InformationRegister':
            # The existing document is a distinct referenced object; the
            # generic donor renamer must not rename it as part of the register.
            descriptor = descriptor.replace('cfg:DocumentRef.Cov_VerifiedRegisterDoc',
                                            'cfg:DocumentRef.Cov_ExistingDoc')
            require('cfg:DocumentRef.Cov_ExistingDoc' in descriptor, 'lost document reference')
        write(after / folder / f'{new}.xml', descriptor)
        entries = list(re.finditer(rf'\t\t\t<{kind}>[^<]+</{kind}>', text))
        require(bool(entries), f'missing {kind} roster')
        end = entries[-1].end()
        text = text[:end] + f'\n\t\t\t<{kind}>{new}</{kind}>' + text[end:]
    write(config, text)

    doc = after / 'Documents/Cov_ExistingDoc.xml'
    text = read(doc)
    attrs = re.findall(r'\t\t\t<Attribute uuid=".*?</Attribute>', text, re.S)
    donor_attr = [a for a in attrs if '<Name>Note</Name>' in a]
    require(len(donor_attr) == 1, 'missing or ambiguous document attribute donor')
    extra = rename(donor_attr[0], 'Note', 'RegressionTag',
                   seed='sql-restructure/Cov_ExistingDoc/RegressionTag')
    require(text.count('\t\t</ChildObjects>') == 1, 'ambiguous document children')
    write(doc, text.replace('\t\t</ChildObjects>', extra + '\n\t\t</ChildObjects>'))

    edited = tree(after)
    changed = sorted(p for p in original if original[p] != edited.get(p))
    added = sorted(edited.keys() - original.keys())
    require(changed == ['Configuration.xml', 'Documents/Cov_ExistingDoc.xml'], changed)
    require(added == ['Catalogs/Cov_VerifiedAddition.xml',
                      'InformationRegisters/Cov_VerifiedRegister.xml'], added)
    require(len(original) == 55 and len(edited) == 57, 'unexpected source inventory')
    return {'platform': build, 'old_version': '1.2.0.7', 'new_version': '1.2.0.8',
            'before_files': len(original), 'after_files': len(edited), 'changed': changed,
            'added': added, 'before_cfe_sha256': variant['file']['decoded_sha256'],
            'after_input_sha256': {p: hashlib.sha256(data).hexdigest() for p, data in edited.items()}}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--corpus', required=True, type=Path)
    parser.add_argument('--output', required=True, type=Path)
    args = parser.parse_args()
    source, output = args.corpus.resolve(), args.output.resolve()
    require(not output.exists(), 'output must be a new directory')
    require(not output.is_relative_to(source), 'must not write into the public corpus')
    sys.path.insert(0, str(source / 'tools/coverage'))
    from generate import rename
    output.mkdir(parents=True)
    records = [prepare(source, output, build, rename) for build in PLATFORMS]
    report = {'schema_version': 1, 'kind': 'synthetic-intended-input', 'records': records}
    (output / 'manifest.json').write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8')
    print('Prepared three native-oracle baselines and own intended update inputs; no SQL was changed.')


if __name__ == '__main__':
    main()
