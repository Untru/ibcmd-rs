"""Real BlobPack round trips for empty, non-NULL payloads; no database connection."""
import csv
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import blobstore  # noqa: E402
import verify_physical  # noqa: E402


EMPTY_SHA = hashlib.sha256(b'').hexdigest()
SHELLS = list(dict.fromkeys(p for p in (shutil.which('pwsh'), shutil.which('powershell.exe')) if p))


class EmptyPayloadTest(unittest.TestCase):
    def setUp(self):
        self.assertTrue(SHELLS, 'PowerShell is required for the production writer test')
        temp = tempfile.TemporaryDirectory(prefix='empty-payload-', dir=os.environ.get('TMPDIR'))
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)

    def run_case(self, shell, root, script):
        root.mkdir()
        env = dict(os.environ, IBCMD_EMPTY_ROOT=str(root),
                   IBCMD_EMPTY_COMMON=str(Path(__file__).resolve().parents[1] / 'lib/common.ps1'))
        result = subprocess.run([shell, '-NoProfile', '-NonInteractive', '-Command',
                                 "$ErrorActionPreference='Stop'; . $env:IBCMD_EMPTY_COMMON;\n" + script],
                                env=env, capture_output=True, text=True, encoding='utf-8', errors='replace', timeout=90,
                                creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout)

    def test_empty_members_are_stored_and_verified_on_reuse(self):
        for number, shell in enumerate(SHELLS):
            with self.subTest(shell=Path(shell).name):
                root = self.root/str(number)
                facts = self.run_case(shell, root, r'''
$r=$env:IBCMD_EMPTY_ROOT
$empty=[byte[]]::new(0);$prefix=[byte[]]@(1,2,3);$suffix=[byte[]]@(4,5,6)
$emptySha=[ApplyTraceKit.Codec]::Sha256($empty)
$prefixSha=[ApplyTraceKit.Codec]::Sha256($prefix);$suffixSha=[ApplyTraceKit.Codec]::Sha256($suffix)
$source=Join-Path $r 'empty.bin';[IO.File]::WriteAllBytes($source,$empty)
$facts=@{}
foreach($mode in @('spool','bounded')) {
  $store=Join-Path $r $mode;$p=[ApplyTraceKit.BlobPack]::new($store)
  try {
    $null=$p.AddBounded($prefixSha,$prefix,3)
    $added=if($mode -eq 'spool'){$p.AddFile($emptySha,$source,3)}else{$p.AddBounded($emptySha,$empty,3)}
    $bytesAfterEmpty=$p.AddedBytes
    $null=$p.AddBounded($suffixSha,$suffix,6)
    $reuseError=$null;$reuse=$null
    try{$reuse=$p.AddFile($emptySha,$source,6)}catch{$reuseError=$_.Exception.Message}
  }finally{$p.Dispose()}
  $p=[ApplyTraceKit.BlobPack]::new($store);$reopenError=$null;$reopened=$null
  try{$reopened=$p.AddFile($emptySha,$source,0)}catch{$reopenError=$_.Exception.Message}finally{$p.Dispose()}
  $facts[$mode]=@{added=$added;bytes_after_empty=$bytesAfterEmpty;reuse=$reuse;reuse_error=$reuseError;
                  reopened=$reopened;reopen_error=$reopenError}
}
$facts|ConvertTo-Json -Depth 5 -Compress
''')
                for mode in ('spool', 'bounded'):
                    with self.subTest(mode=mode):
                        store = root/mode
                        entries = blobstore.read_index(store)
                        self.assertEqual(set(entries), {hashlib.sha256(p).hexdigest() for p in (b'\x01\x02\x03', b'', b'\x04\x05\x06')})
                        pack, offset, length, size = entries[EMPTY_SHA]
                        self.assertGreater(length, 0, 'empty payload must occupy a real gzip member')
                        self.assertEqual(size, 0)
                        for digest, entry in entries.items():
                            blobstore.verify_entry(store, entry, digest, entry[3])
                        self.assertEqual(list(blobstore.iter_members(store/pack)), [
                            (0, offset, b'\x01\x02\x03'), (offset, length, b''),
                            (offset+length, entries[hashlib.sha256(b'\x04\x05\x06').hexdigest()][2], b'\x04\x05\x06')])
                        self.assertTrue(facts[mode]['added'])
                        self.assertEqual(facts[mode]['bytes_after_empty'], 3)
                        self.assertIsNone(facts[mode]['reuse_error'])
                        self.assertFalse(facts[mode]['reuse'])
                        self.assertIsNone(facts[mode]['reopen_error'])
                        self.assertFalse(facts[mode]['reopened'])

    def test_physical_empty_and_null_parts_remain_distinct(self):
        for number, shell in enumerate(SHELLS):
            with self.subTest(shell=Path(shell).name):
                root = self.root/str(number)
                facts = self.run_case(shell, root, r'''
Add-Type -TypeDefinition @'
public sealed class EmptyPart {
    readonly bool isNull;
    public EmptyPart(bool isNull){this.isNull=isNull;}
    public bool IsDBNull(int i){return isNull;}
    public long GetBytes(int i,long offset,byte[] buffer,int start,int count){
        if(isNull || buffer!=null)throw new System.Exception("unexpected binary read");
        return 0;
    }
}
'@
$r=$env:IBCMD_EMPTY_ROOT;$p=[ApplyTraceKit.BlobPack]::new((Join-Path $r 'blobs'))
$physical=[IO.StringWriter]::new();$logical=[IO.StringWriter]::new()
$w=[ApplyTraceKit.PhysicalFiles]::new($p,$physical,$logical,$r,2,0,0,0,0)
$errorText=$null
try {
  $time=[DateTime]::new(2026,12,1)
  $w.Append('empty ',0,$time,$time,10,0,[EmptyPart]::new($false))
  $w.Append('null ',0,$time,$time,10,0,[EmptyPart]::new($true))
  $w.Finish()
}catch{$errorText=$_.Exception.Message}finally{$w.Dispose();$p.Dispose()}
$data=@{error=$errorText;physical=$physical.ToString();logical=$logical.ToString();rows=$w.Rows;files=$w.Files;bytes=$w.PayloadBytes}
$data|ConvertTo-Json -Depth 5 -Compress
''')
                self.assertIsNone(facts['error'])
                rows = list(csv.DictReader(facts['physical'].splitlines(), delimiter='\t'))
                self.assertEqual([(r['FileName'], r['BinaryData_is_null'], r['stored'], r['sha256'], r['blob']) for r in rows],
                                 [('empty ', '0', '0', EMPTY_SHA, 'Y'), ('null ', '1', '0', '', 'N')])
                self.assertNotEqual(rows[0]['row_sha256'], rows[1]['row_sha256'])
                self.assertEqual((facts['rows'], facts['files'], facts['bytes']), (2, 2, 0))
                entries = blobstore.read_index(root/'blobs')
                self.assertEqual(set(entries), {EMPTY_SHA})
                self.assertGreater(entries[EMPTY_SHA][2], 0)
                blobstore.verify_entry(root/'blobs', entries[EMPTY_SHA], EMPTY_SHA, 0)
                (root/'physical').mkdir()
                (root/'physical/Config.tsv').write_text(facts['physical'], encoding='utf-8')
                (root/'columns.tsv').write_text('schema\ttable\tcolumn\n' + ''.join(
                    'dbo\tConfig\t'+column+'\n' for column in ['FileName', 'PartNo', 'Creation', 'Modified', 'Attributes', 'DataSize', 'BinaryData']), encoding='utf-8')
                meta = dict(strict_physical=True, physical_format='file-parts-v1', blob_store=str(root/'blobs'),
                            physical_tables={'Config': dict(rows=2, files=2, payload_bytes=0)})
                (root/'meta.json').write_text(json.dumps(meta), encoding='utf-8')
                checked = verify_physical.verify_snapshot(root)
                self.assertEqual((checked['physical_rows'], checked['payload_bytes'], checked['unique_payloads_verified']), (2, 0, 1))


if __name__ == '__main__':
    unittest.main()
