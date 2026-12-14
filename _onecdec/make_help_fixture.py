"""Build the clean-room `help_links` fixture with the platform and capture the
native dump the Rust test compares against.

    python make_help_fixture.py [8.3.27.2214]

`fixture_src/ТестСправка` is `ТестОбработка` renamed, with an authored help
page (`Ext/Help.xml`, `Ext/Help/ru.html`, one attachment). The page links to
the object itself with the readable `DataProcessor.ТестСправка/Help` spelling,
to a configuration object the tree does not have (`Catalog.Нет/Help`), and to
one attachment the help set holds and one it does not. It is also an old,
unclosed HTML document, so the platform's canonical form is part of the
fixture.

The platform's `ibcmd infobase config import --out` builds the .epf and
`ibcmd config export --file` writes the expected tree; the round trip is the
same one `docs/epf-roundtrip.md` uses. The checked-in fixture was read back
from 8.3.27.2170, the platform available on the development machine; the
default below stays the corpus version.
"""
import os, shutil, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)
SOURCE = os.path.join(HERE, 'fixture_src', 'ТестСправка')
NAME = 'ТестСправка'
DST = os.path.join(REPO, 'tests', 'fixtures', 'external', 'help_links')


def run(exe, args):
    result = subprocess.run([exe] + args, capture_output=True)
    if result.returncode != 0:
        sys.stderr.buffer.write(result.stdout + result.stderr)
        raise SystemExit('command failed: %s' % ' '.join(args))


def main():
    ver = sys.argv[1] if len(sys.argv) > 1 else '8.3.27.2214'
    exe = r'C:\Program Files\1cv8\%s\bin\ibcmd.exe' % ver
    work = os.path.join(HERE, '.help-fixture-work')
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    data, db = os.path.join(work, 'data'), os.path.join(work, 'db')
    os.makedirs(data)
    built, expected_root = os.path.join(work, 'built.epf'), os.path.join(work, 'out')
    os.makedirs(expected_root)

    run(exe, ['infobase', 'create', '--db-path=%s' % db, '--data=%s' % data])
    run(exe, ['infobase', 'config', 'import', SOURCE, '--out=%s' % built,
              '--db-path=%s' % db, '--data=%s' % data])
    run(exe, ['config', 'export', '--file=%s' % built,
              os.path.join(expected_root, NAME),
              '--db-path=%s' % db, '--data=%s' % data])

    shutil.rmtree(DST, ignore_errors=True)
    os.makedirs(os.path.join(DST, 'expected'))
    shutil.copyfile(built, os.path.join(DST, 'input.epf'))
    shutil.copyfile(os.path.join(expected_root, NAME + '.xml'),
                    os.path.join(DST, 'expected', NAME + '.xml'))
    for entry in os.listdir(os.path.join(expected_root, NAME)):
        shutil.copytree(os.path.join(expected_root, NAME, entry),
                        os.path.join(DST, 'expected', NAME, entry))
    shutil.rmtree(work, ignore_errors=True)
    print('ok help_links')


if __name__ == '__main__':
    main()
