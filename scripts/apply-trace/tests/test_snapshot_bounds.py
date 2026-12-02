"""Offline LOB allocation and strict publication controls."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


class SnapshotBoundsTest(unittest.TestCase):
    def test_generic_reader_checks_lengths_before_materializing(self):
        shell = shutil.which('pwsh') or shutil.which('powershell.exe')
        env = dict(os.environ, IBCMD_BOUND_COMMON=str(Path(__file__).resolve().parents[1]/'lib/common.ps1'))
        script = r"""
$ErrorActionPreference='Stop';. $env:IBCMD_BOUND_COMMON
Add-Type -TypeDefinition @'
public sealed class GenericLob {
 public int Reads; public int MaxRequest; readonly int size;
 public GenericLob(int size){this.size=size;}
 public int FieldCount {get{return 1;}}
 public System.Type GetFieldType(int i){return typeof(byte[]);}
 public bool IsDBNull(int i){return false;}
 public object GetValue(int i){throw new System.Exception("LOB was materialized");}
 public long GetBytes(int i,long offset,byte[] buffer,int start,int count){
  if(buffer==null)return size;
  if(count>65536)throw new System.Exception("unbounded LOB request");
  MaxRequest=System.Math.Max(MaxRequest,count);Reads++;
  int n=System.Math.Min(count,size-(int)offset);return n;
 }
}
'@
$ok=[GenericLob]::new(200001);$values=[ApplyTraceKit.BoundedValues]::Read($ok,200001)
$bad=[GenericLob]::new(200001);$errorMessage=$null
try{[ApplyTraceKit.BoundedValues]::Read($bad,200000)|Out-Null}catch{$errorMessage=$_.Exception.Message}
@{fields=$values.Length;bytes=$values[0].Length;max_request=$ok.MaxRequest;reads=$ok.Reads;bad_reads=$bad.Reads;error=$errorMessage}|ConvertTo-Json -Compress
"""
        result = subprocess.run([shell, '-NoProfile', '-NonInteractive', '-Command', script], env=env,
                                capture_output=True, text=True, encoding='utf-8', errors='replace', timeout=90,
                                creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
        self.assertEqual(result.returncode, 0, result.stderr)
        facts = json.loads(result.stdout)
        self.assertEqual((facts['fields'], facts['bytes']), (1, 200001))
        self.assertEqual(facts['max_request'], 65536)
        self.assertEqual(facts['reads'], 4)
        self.assertEqual(facts['bad_reads'], 0)
        self.assertIn('budget', facts['error'])

    def test_invalid_strict_budget_refuses_before_output_or_connection(self):
        shell = shutil.which('pwsh') or shutil.which('powershell.exe')
        with tempfile.TemporaryDirectory(dir=os.environ.get('TMPDIR')) as root:
            target = Path(root)/'must-not-exist'
            result = subprocess.run([shell, '-NoProfile', '-NonInteractive', '-File',
                                     str(Path(__file__).resolve().parents[1]/'snapshot.ps1'),
                                     '-Database', 'not-a-real-database', '-Out', str(target),
                                     '-StrictPhysical', '-DecodeMaxMB', '33'], capture_output=True, text=True,
                                    encoding='utf-8', errors='replace', timeout=90,
                                    creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('strict snapshot budgets', result.stderr)
            self.assertFalse(target.exists())


if __name__ == '__main__':
    unittest.main()
