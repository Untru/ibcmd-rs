"""Derive old-layout variants of the clean-room processor and capture the
platform's own dump of each as the expected tree.

    python make_legacy_metadata_fixtures.py [8.3.27.2214]

Variants (tests/fixtures/external/legacy/<name>/input.epf):

  versions    the `versions` row names the object id and the main row
              separately, the older container layout
  header_v3   the main row header is the pre-8.3 data-processor v3
              (no AuxiliaryForm, the old names tuple)
  attributes  the own attribute and the tabular-section attribute/record use
              the 8.2 bodies (`{10,{2,…}}` / `{2,…}` and the six-member
              tabular section)

The platform reads each and writes the current 8.3 form. `versions` and
`header_v3` round-trip to the base tree byte for byte, so they reuse
`test_processor/expected`; `attributes` loses the tabular section's standard
attributes and its own number attribute's fill value, so it keeps its own
`expected/`. The base object is `tests/fixtures/external/test_processor`.
"""
import os, shutil, subprocess, sys

import local_paths  # noqa: E402
sys.path.insert(0, local_paths.ONECDEC_TOOLS)
import v8c

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)
BASE = os.path.join(REPO, 'tests', 'fixtures', 'external', 'test_processor', 'input.epf')
OUT = os.path.join(REPO, 'tests', 'fixtures', 'external')
NAME = 'ТестОбработка'
MAIN = 'dc0e1582-2d76-4880-ba01-3711da6f4448'
OBJECT = '80ba9317-3805-45ad-950d-e4cab1dd642b'


def spans(text, start):
    """Top-level `{…}` members of the list at `start`, as (start, end)."""
    while text[start].isspace():
        start += 1
    assert text[start] == '{', repr(text[start:start + 20])
    i, depth, items, item = start + 1, 0, [], None
    while i < len(text) and text[i].isspace():
        i += 1
    item = i if i < len(text) and text[i] != '}' else None
    while i < len(text):
        c = text[i]
        if c == '"':
            i += 1
            while i < len(text):
                if text[i] == '"':
                    if i + 1 < len(text) and text[i + 1] == '"':
                        i += 2
                        continue
                    break
                i += 1
            i += 1
            continue
        if c == '{':
            depth += 1
        elif c == '}':
            if depth == 0:
                if item is not None:
                    items.append((item, i))
                return items, i + 1
            depth -= 1
        elif c == ',' and depth == 0:
            if item is not None:
                items.append((item, i))
            i += 1
            while i < len(text) and text[i].isspace():
                i += 1
            item = i
            continue
        i += 1
    raise ValueError('unbalanced brace list')


def member(text, span):
    return text[span[0]:span[1]]


def header_v3(text):
    top, _ = spans(text, 0)
    wrap, _ = spans(text, top[3][0])
    body, _ = spans(text, wrap[1][0])
    header = body[1]
    fields, _ = spans(text, header[0])
    revision, type_id, value_id, names, default_form = map(
        lambda index: member(text, fields[index]), range(5))
    names_fields, _ = spans(text, fields[3][0])
    named, _ = spans(text, names_fields[1][0])
    old = '{0,\r\n{0,\r\n{0,0,%s},%s,\r\n%s,""}\r\n}' % (
        member(text, named[1]).split(',')[-1].rstrip('}'),
        member(text, named[2]), member(text, named[3]))
    old_header = '{%s,%s,%s,%s,%s,""}' % (
        '3', type_id, value_id, old, default_form)
    return text[:header[0]] + old_header + text[header[1]:]


def versions_old(text):
    fields, _ = spans(text, 0)
    count = int(member(text, fields[1]))
    at = next(index for index in range(2, len(fields) - 1, 2)
              if member(text, fields[index]).strip('"') == MAIN)
    version = member(text, fields[at + 1])
    pair = '"%s",%s,' % (OBJECT, version)
    out = text[:fields[at][0]] + pair + text[fields[at][0]:]
    return out.replace('{1,%d,' % count, '{1,%d,' % (count + 1), 1)


def attributes_old(text):
    edits = []
    for marker, replacement in (
        ('{27,\r\n{2,\r\n{3,\r\n{1,0,27d488af', 'number'),
        ('{27,\r\n{2,\r\n{3,\r\n{1,0,eeedbb74', 'string'),
    ):
        at = text.find(marker)
        if at < 0:
            raise SystemExit('attribute marker not found: %s' % marker)
        fields, close = spans(text, at)
        typed = member(text, fields[1])
        if replacement == 'number':
            # `{10,{2,…}}`: the platform re-serializes an undefined fill value.
            new = '{10,%s}' % typed
        else:
            # `{2,<md header>,<pattern>}`: an empty string fill value.
            new = typed
        edits.append((at, close, new))
    # The tabular section `{11,…}` becomes the six-member `{2,…}`.
    at = text.find('{11,5d4df331')
    if at < 0:
        raise SystemExit('tabular section marker not found')
    fields, close = spans(text, at)
    old = '{2,%s}' % ','.join(member(text, fields[index]) for index in range(1, 6))
    edits.append((at, close, old))
    out = text
    for at, close, new in sorted(edits, reverse=True):
        out = out[:at] + new + out[close:]
    return out


def build(exe, work, label, target, transform, keep_expected):
    entries = dict(v8c.read(BASE))
    entries[target] = b'\xef\xbb\xbf' + transform(
        entries[target].decode('utf-8-sig')).encode('utf-8')
    built = os.path.join(work, label + '.epf')
    open(built, 'wb').write(v8c.write15(entries, deflate_all=True))
    expected_root = os.path.join(work, label)
    os.makedirs(expected_root)
    result = subprocess.run(
        [exe, 'config', 'export', '--file=%s' % built,
         os.path.join(expected_root, NAME),
         '--db-path=%s' % os.path.join(work, 'db'),
         '--data=%s' % os.path.join(work, 'data')],
        capture_output=True)
    if result.returncode != 0:
        sys.stderr.buffer.write(result.stdout + result.stderr)
        raise SystemExit('native export failed for %s' % label)
    dst = os.path.join(OUT, 'legacy', label)
    shutil.rmtree(dst, ignore_errors=True)
    os.makedirs(dst)
    shutil.copyfile(built, os.path.join(dst, 'input.epf'))
    if keep_expected:
        os.makedirs(os.path.join(dst, 'expected'))
        shutil.copyfile(os.path.join(expected_root, NAME + '.xml'),
                        os.path.join(dst, 'expected', NAME + '.xml'))
        for entry in os.listdir(os.path.join(expected_root, NAME)):
            shutil.copytree(os.path.join(expected_root, NAME, entry),
                            os.path.join(dst, 'expected', NAME, entry))
    print('ok', label)


def main():
    ver = sys.argv[1] if len(sys.argv) > 1 else '8.3.27.2214'
    exe = r'C:\Program Files\1cv8\%s\bin\ibcmd.exe' % ver
    work = os.path.join(HERE, '.legacy-metadata-work')
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(os.path.join(work, 'data'))
    subprocess.run([exe, 'infobase', 'create',
                    '--db-path=%s' % os.path.join(work, 'db'),
                    '--data=%s' % os.path.join(work, 'data')],
                   check=True, capture_output=True)
    for label, target, transform, keep_expected in (
        ('versions', 'versions', versions_old, False),
        ('header_v3', MAIN, header_v3, False),
        ('attributes', MAIN, attributes_old, True),
    ):
        build(exe, work, label, target, transform, keep_expected)
    shutil.rmtree(work, ignore_errors=True)


if __name__ == '__main__':
    main()
