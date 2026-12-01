"""Bounded synthetic part reader; never connects to SQL or uses ERP data."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


class PhysicalPartsTest(unittest.TestCase):
    def test_complete_headers_streaming_identity_and_refusals(self):
        shell = shutil.which('pwsh') or shutil.which('powershell.exe')
        self.assertIsNotNone(shell)
        scratch = tempfile.TemporaryDirectory(prefix='issue336-parts-', dir=os.environ.get('TMPDIR') or tempfile.gettempdir())
        self.addCleanup(scratch.cleanup)
        root = Path(scratch.name)
        env = dict(os.environ, IBCMD_TEST_PARTS=str(root),
                   IBCMD_TEST_COMMON=str(Path(__file__).resolve().parents[1] / 'lib/common.ps1'))
        script = r'''
            $ErrorActionPreference='Stop'; . $env:IBCMD_TEST_COMMON;
            Add-Type -TypeDefinition @'
            public sealed class SyntheticPart {
                readonly byte[] bytes; public int MaxRequest; public int Reads;
                public SyntheticPart(int length) { bytes=new byte[length]; for(int i=0;i<length;i++)bytes[i]=(byte)(i%251); }
                public bool IsDBNull(int ordinal) { return false; }
                public long GetBytes(int ordinal,long offset,byte[] buffer,int start,int count) {
                    if(buffer==null)return bytes.Length;
                    if(count>65536)throw new System.Exception("unbounded read");
                    MaxRequest=System.Math.Max(MaxRequest,count);Reads++;
                    int n=System.Math.Min(count,bytes.Length-(int)offset);
                    System.Array.Copy(bytes,(int)offset,buffer,start,n);return n;
                }
                public object GetValue(int ordinal) { throw new System.Exception("payload materialized"); }
            }
'@;
            function Execute-Case($name,$numbers,$rowLimit,$partLimit,$budget) {
                $dir=Join-Path $env:IBCMD_TEST_PARTS $name; [void][IO.Directory]::CreateDirectory($dir);
                $pack=[ApplyTraceKit.BlobPack]::new((Join-Path $dir 'blobs'));
                $physical=[IO.StringWriter]::new(); $logical=[IO.StringWriter]::new();
                $writer=[ApplyTraceKit.PhysicalFiles]::new($pack,$physical,$logical,$dir,$rowLimit,$partLimit,$budget,32768,32768);
                $reader=[SyntheticPart]::new(10001); $caught=$null;
                try {
                    foreach($part in $numbers) {
                        $writer.Append('name ',$part,[DateTime]::new(2026,12,1),[DateTime]::new(2026,12,1),10+$part,999+$part,$reader);
                    }
                    $writer.Finish();
                } catch { $caught=$_.Exception.Message }
                finally { $writer.Dispose();$pack.Dispose() }
                @{ physical=$physical.ToString(); logical=$logical.ToString(); error=$caught; max_request=$reader.MaxRequest; reads=$reader.Reads }
            }
            $ok=Execute-Case 'ok' @(0,1) 2 20000 50000;
            $duplicate=Execute-Case 'duplicate' @(0,0) 3 20000 50000;
            $gap=Execute-Case 'gap' @(0,2) 3 20000 50000;
            $rows=Execute-Case 'rows' @(0,1) 1 20000 50000;
            $part=Execute-Case 'part' @(0) 3 8000 50000;
            $budget=Execute-Case 'budget' @(0) 3 20000 0;
            $dir=Join-Path $env:IBCMD_TEST_PARTS 'reuse';[void][IO.Directory]::CreateDirectory($dir)
            $bytes=[byte[]]@(1,2,3,4);$sha=[ApplyTraceKit.Codec]::Sha256($bytes)
            $source=Join-Path $dir 'source.bin';[IO.File]::WriteAllBytes($source,$bytes)
            $store=Join-Path $dir 'blobs';$p=[ApplyTraceKit.BlobPack]::new($store)
            $exact=$p.AddFile($sha,$source,4);$p.Dispose()
            $p=[ApplyTraceKit.BlobPack]::new($store)
            $reused=$p.AddFile($sha,$source,0);$reusedBytes=$p.AddedBytes;$p.Dispose()
            $index=(Get-Content -LiteralPath (Join-Path $store 'index.tsv') -Raw).Trim() -split "`t"
            $packPath=Join-Path $store $index[1];$raw=[IO.File]::ReadAllBytes($packPath);$raw[0]=0;[IO.File]::WriteAllBytes($packPath,$raw)
            $p=[ApplyTraceKit.BlobPack]::new($store);$corruptError=$null
            try{$p.AddFile($sha,$source,0)|Out-Null}catch{$corruptError=$_.Exception.Message}finally{$p.Dispose()}
            @{ ok=$ok; duplicate=$duplicate; gap=$gap; rows=$rows; part=$part; budget=$budget; exact=$exact; reused=$reused; reused_bytes=$reusedBytes; corrupt_error=$corruptError } | ConvertTo-Json -Depth 6 -Compress
        '''
        result = subprocess.run([shell, '-NoProfile', '-NonInteractive', '-Command', script],
                                env=env, capture_output=True, text=True, encoding='utf-8', errors='replace',
                                timeout=90, creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
        self.assertEqual(result.returncode, 0, result.stderr)
        facts = json.loads(result.stdout)
        self.assertIsNone(facts['ok']['error'])
        self.assertIn('6e0061006d0065002000', facts['ok']['physical'])
        self.assertIn('\t1000\t', facts['ok']['physical'])  # preserve per-part DataSize, no guessed total
        self.assertGreater(facts['ok']['reads'], 0)
        self.assertLessEqual(facts['ok']['max_request'], 65536)
        self.assertTrue(facts['exact'])
        self.assertFalse(facts['reused'])
        self.assertEqual(facts['reused_bytes'], 0)
        self.assertIsNotNone(facts['corrupt_error'])
        for key in ('duplicate', 'gap', 'rows', 'part', 'budget'):
            self.assertIsNotNone(facts[key]['error'], key)
            self.assertIn(key if key != 'part' else 'limit', facts[key]['error'].lower())


if __name__ == '__main__':
    unittest.main()
