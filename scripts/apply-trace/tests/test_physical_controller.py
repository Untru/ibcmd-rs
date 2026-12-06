"""Synthetic offline controller integration; no SQL/native children or private data."""
import csv
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import verify_physical as V  # noqa: E402
import diff as D  # noqa: E402


class PhysicalControllerTest(unittest.TestCase):
    def test_streamed_controller_keeps_later_header_and_bounds(self):
        shell = shutil.which('pwsh') or shutil.which('powershell.exe')
        self.assertIsNotNone(shell)
        with tempfile.TemporaryDirectory(prefix='physical-controller-', dir=os.environ.get('TMPDIR')) as folder:
            root = Path(folder)
            env = dict(os.environ, IBCMD_PARTS_ROOT=str(root),
                       IBCMD_PARTS_COMMON=str(Path(__file__).resolve().parents[1] / 'lib/common.ps1'))
            script = r"""
$ErrorActionPreference='Stop'; . $env:IBCMD_PARTS_COMMON
Add-Type -TypeDefinition @'
public sealed class SyntheticFileRows {
    int row=-1; readonly int second; public int MaxRequest; public int Reads;
    public SyntheticFileRows(int second){this.second=second;}
    public int FieldCount { get { return 7; } }
    public string GetName(int i){return new string[]{"FileName","PartNo","Creation","Modified","Attributes","DataSize","BinaryData"}[i];}
    public bool Read(){row++;return row<2;}
    public string GetString(int i){return "case ";}
    public int GetInt32(int i){return row;}
    public object GetValue(int i){
        if(i==6)throw new System.Exception("payload materialized");
        if(i==2 || i==3)return new System.DateTime(2026,12,1);
        if(i==4)return row==0?10:second;
        if(i==5)return row==0?999:123;
        throw new System.Exception("unexpected header");
    }
    public bool IsDBNull(int i){return false;}
    public long GetBytes(int i,long offset,byte[] buffer,int start,int count){
        long length=row==0?200001:300004;
        if(buffer==null)return length;
        if(count>65536)throw new System.Exception("unbounded payload request");
        MaxRequest=System.Math.Max(MaxRequest,count);Reads++;
        int n=(int)System.Math.Min(count,length-offset);
        for(int j=0;j<n;j++)buffer[start+j]=(byte)((offset+j)%251);
        return n;
    }
}
'@
$names=@('FileName','PartNo','Creation','Modified','Attributes','DataSize','BinaryData')
$query=Get-PhysicalFileQuery -Schema 'dbo' -Table 'Config' -ColumnNames $names
$extraError=$null
try { Get-PhysicalFileQuery -Schema 'dbo' -Table 'Config' -ColumnNames ($names+@('Extra')) | Out-Null } catch { $extraError=$_.Exception.Message }
$facts=@{}
foreach($label in @('before','after')){
 $dir=Join-Path $env:IBCMD_PARTS_ROOT $label;[void][IO.Directory]::CreateDirectory($dir)
 $pack=[ApplyTraceKit.BlobPack]::new((Join-Path $dir 'blobs'))
 $reader=[SyntheticFileRows]::new($(if($label -eq 'before'){20}else{21}))
 try {
  $stats=Write-PhysicalFileRows -Reader $reader -Pack $pack -PhysicalPath (Join-Path $dir 'physical.tsv') -LogicalPath (Join-Path $dir 'logical.tsv') -Scratch $dir -RowLimit 2 -PartLimit 400000 -BlobBudget 600000 -LogicalLimit 100 -DecodeLimit 100
  $facts[$label]=@{stats=$stats;physical=[IO.File]::ReadAllText((Join-Path $dir 'physical.tsv'));logical=[IO.File]::ReadAllText((Join-Path $dir 'logical.tsv'));max_request=$reader.MaxRequest;reads=$reader.Reads;spools=@(Get-ChildItem $dir -Filter '*spool*').Count}
 } finally {$pack.Dispose()}
}
$facts['query']=$query;$facts['extra_error']=$extraError
$facts | ConvertTo-Json -Depth 7 -Compress
"""
            result = subprocess.run([shell, '-NoProfile', '-NonInteractive', '-Command', script],
                                    env=env, capture_output=True, text=True, encoding='utf-8', errors='replace', timeout=90,
                                    creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
            self.assertEqual(result.returncode, 0, result.stderr)
            facts = json.loads(result.stdout)
            self.assertIn('CONVERT(varbinary(max),[FileName])', facts['query'])
            self.assertIsNotNone(facts['extra_error'])
            self.assertEqual(facts['before']['logical'], facts['after']['logical'])
            before = list(csv.DictReader(io.StringIO(facts['before']['physical']), delimiter='\t'))
            after = list(csv.DictReader(io.StringIO(facts['after']['physical']), delimiter='\t'))
            self.assertEqual([r['DataSize'] for r in before], ['999', '123'])
            self.assertEqual([r['Attributes'] for r in before], ['10', '20'])
            self.assertEqual([r['Attributes'] for r in after], ['10', '21'])
            self.assertEqual(before[0], after[0])
            self.assertNotEqual(before[1]['row_sha256'], after[1]['row_sha256'])
            for number, row in enumerate(before):
                length = [200001, 300004][number]
                self.assertEqual(row['sha256'], hashlib.sha256(bytes(i % 251 for i in range(length))).hexdigest())
            for label in ['before', 'after']:
                self.assertEqual(facts[label]['stats']['rows'], 2)
                self.assertGreater(facts[label]['reads'], 6)
                self.assertLessEqual(facts[label]['max_request'], 65536)
                self.assertEqual(facts[label]['spools'], 0)
                logical = list(csv.DictReader(io.StringIO(facts[label]['logical']), delimiter='\t'))[0]
                self.assertEqual(logical['blob'], 'N')
                # Verify the actual C# writer's complete per-part bytes offline.
                snapshot = root / label
                (snapshot / 'physical').mkdir()
                sidecar = snapshot / 'physical/Config.tsv'
                shutil.copyfile(snapshot/'physical.tsv', sidecar)
                meta = dict(strict_physical=True, physical_format='file-parts-v1',
                            blob_store=str(snapshot/'blobs'), physical_tables={'Config': facts[label]['stats']})
                (snapshot/'meta.json').write_text(json.dumps(meta), encoding='utf-8')
                (snapshot/'columns.tsv').write_text('schema\ttable\tcolumn\n' + ''.join(
                    'dbo\tConfig\t'+column+'\n' for column in ['FileName', 'PartNo', 'Creation', 'Modified', 'Attributes', 'DataSize', 'BinaryData']), encoding='utf-8')
                checked = V.verify_snapshot(snapshot)
                self.assertEqual(checked['physical_rows'], 2)
                self.assertEqual(checked['unique_payloads_verified'], 2)
                original = sidecar.read_text(encoding='utf-8')
                sidecar.write_text(original.replace('\t20\t123\t', '\t22\t123\t') if label == 'before'
                                   else original.replace('\t21\t123\t', '\t22\t123\t'), encoding='utf-8')
                with self.assertRaisesRegex(ValueError, 'witness hash mismatch'):
                    V.verify_snapshot(snapshot)
                sidecar.write_text(original, encoding='utf-8')
                sidecar.write_text(original + original.splitlines(keepends=True)[-1], encoding='utf-8')
                with self.assertRaisesRegex(ValueError, 'duplicate or missing physical part'):
                    V.verify_snapshot(snapshot)
                sidecar.write_text(original, encoding='utf-8')
                index = snapshot/'blobs/index.tsv'
                original_index = index.read_text(encoding='utf-8')
                lines = original_index.splitlines()
                fields = lines[0].split('\t'); fields[2] = '-1'
                index.write_text('\t'.join(fields)+'\n'+'\n'.join(lines[1:])+'\n', encoding='utf-8')
                with self.assertRaisesRegex(ValueError, 'invalid required blob range'):
                    V.verify_snapshot(snapshot)
                index.write_text(original_index, encoding='utf-8')
                pack = snapshot/'blobs'/lines[0].split('\t')[1]
                original_pack = pack.read_bytes()
                pack.write_bytes(b'\0'+original_pack[1:])
                with self.assertRaises((OSError, ValueError, EOFError)):
                    V.verify_snapshot(snapshot)
                pack.write_bytes(original_pack)
                broken = dict(meta, physical_tables={'Config': False})
                (snapshot/'meta.json').write_text(json.dumps(broken), encoding='utf-8')
                with self.assertRaisesRegex(ValueError, 'counters must be an object'):
                    V.verify_snapshot(snapshot)
                (snapshot/'meta.json').write_text(json.dumps(meta), encoding='utf-8')
                (snapshot/'incomplete.json').write_text('{}')
                with self.assertRaisesRegex(ValueError, 'incomplete'):
                    V.verify_snapshot(snapshot)
            differences = D.physical_rows_diff(
                {'path': str(root/'before'), 'meta': {'physical_tables': {'Config': facts['before']['stats']}}},
                {'path': str(root/'after'), 'meta': {'physical_tables': {'Config': facts['after']['stats']}}}, 'Config')
            self.assertEqual(len(differences['updated']), 1)
            self.assertEqual(differences['updated'][0]['PartNo'], '1')
            self.assertEqual(differences['updated'][0]['fields']['Attributes'], ['20', '21'])


if __name__ == '__main__':
    unittest.main()
