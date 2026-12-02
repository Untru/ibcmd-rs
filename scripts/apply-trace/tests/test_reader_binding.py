"""Exercise actual snapshot bindings with enumerable .NET DataTableReader.

The typed command supplies a real DbDataReader, not a PowerShell fake that lacks
IEnumerable. No SQL connection, server, native platform or new package is used.
"""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


PROVIDER = r"""
$ErrorActionPreference='Stop';. $env:IBCMD_READER_COMMON
Add-Type -TypeDefinition @'
public sealed class EnumerableReaderConnection {
 public System.Data.Common.DbDataReader LastReader;
 public System.Data.CommandBehavior LastBehavior;
 public EnumerableReaderCommand CreateCommand(){return new EnumerableReaderCommand(this);}
 public System.Data.Common.DbDataReader Open(System.Data.CommandBehavior behavior){
  LastBehavior=behavior;
  var table=new System.Data.DataTable();table.Columns.Add("number",typeof(int));
  table.Rows.Add(1);table.Rows.Add(2);LastReader=table.CreateDataReader();return LastReader;
 }
}
public sealed class EnumerableReaderCommand {
 readonly EnumerableReaderConnection owner;
 public string CommandText {get;set;} public int CommandTimeout {get;set;}
 public EnumerableReaderCommand(EnumerableReaderConnection owner){this.owner=owner;}
 public System.Data.Common.DbDataReader ExecuteReader(){return owner.Open(System.Data.CommandBehavior.Default);}
 public System.Data.Common.DbDataReader ExecuteReader(System.Data.CommandBehavior behavior){return owner.Open(behavior);}
}
'@
$tokens=$null;$errors=$null
$ast=[Management.Automation.Language.Parser]::ParseFile($env:IBCMD_READER_SNAPSHOT,[ref]$tokens,[ref]$errors)
if($errors.Count){throw 'snapshot syntax errors'}
"""


class ReaderBindingTest(unittest.TestCase):
    def run_provider(self, body):
        shell = shutil.which('pwsh') or shutil.which('powershell.exe')
        self.assertIsNotNone(shell)
        with tempfile.TemporaryDirectory(prefix='reader-binding-', dir=os.environ.get('TMPDIR')) as folder:
            source = Path(__file__).resolve().parents[1]
            env = dict(os.environ, IBCMD_READER_COMMON=str(source/'lib/common.ps1'),
                       IBCMD_READER_SNAPSHOT=str(source/'snapshot.ps1'), IBCMD_READER_OUT=folder)
            result = subprocess.run([shell, '-NoProfile', '-NonInteractive', '-Command', PROVIDER+body],
                                    env=env, capture_output=True, text=True, encoding='utf-8', errors='replace', timeout=90,
                                    creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
            self.assertEqual(result.returncode, 0, result.stderr)
            return json.loads(result.stdout)

    def test_actual_export_query_keeps_reader_and_sequential_access(self):
        facts = self.run_provider(r"""
$definition=$ast.Find({param($node) $node -is [Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq 'Export-Query'},$true)
. ([ScriptBlock]::Create($definition.Extent.Text))
$results=@()
foreach($strict in @($false,$true)){
 $StrictPhysical=$strict;$GenericRowMaxMB=32;$conn=[EnumerableReaderConnection]::new()
 $path=Join-Path $env:IBCMD_READER_OUT ('export-'+$strict+'.tsv')
 $count=Export-Query -Sql 'synthetic only' -Path $path -Columns @('number')
 $results+=@{strict=$strict;rows=$count;reader=$conn.LastReader.GetType().FullName;closed=$conn.LastReader.IsClosed;behavior=[int]$conn.LastBehavior;lines=@(Get-Content -LiteralPath $path).Count}
}
ConvertTo-Json -InputObject $results -Compress
""")
        for fact in facts:
            self.assertEqual(fact['reader'], 'System.Data.DataTableReader')
            self.assertTrue(fact['closed'])
            self.assertEqual((fact['rows'], fact['lines']), (2, 3))
            self.assertEqual(fact['behavior'], 16 if fact['strict'] else 0)

    def test_actual_generic_binding_does_not_enumerate_before_consumer(self):
        facts = self.run_provider(r"""
$text=[IO.File]::ReadAllText($env:IBCMD_READER_SNAPSHOT)
$marker='$cmd.CommandText = "SELECT * FROM [$sch].[$t]$orderBy"'
$start=$text.IndexOf($marker)
if($start -lt 0){throw 'generic query binding anchor missing'}
$fragment=$text.Substring($start+$marker.Length)
$bindingAst=[Management.Automation.Language.Parser]::ParseInput($fragment,[ref]$tokens,[ref]$errors)
$binding=$bindingAst.EndBlock.Statements[0].Extent.Text
$results=@()
foreach($strict in @($false,$true)){
 $StrictPhysical=$strict;$connection=[EnumerableReaderConnection]::new();$cmd=$connection.CreateCommand()
 . ([ScriptBlock]::Create($binding))
 $values=@();while($reader.Read()){$values+=$reader.GetInt32(0)}
 $reader.Close()
 $results+=@{strict=$strict;reader=$reader.GetType().FullName;values=$values;closed=$reader.IsClosed;behavior=[int]$connection.LastBehavior}
}
ConvertTo-Json -InputObject $results -Depth 5 -Compress
""")
        for fact in facts:
            self.assertEqual(fact['reader'], 'System.Data.DataTableReader')
            self.assertEqual(fact['values'], [1, 2])
            self.assertTrue(fact['closed'])
            self.assertEqual(fact['behavior'], 16 if fact['strict'] else 0)


if __name__ == '__main__':
    unittest.main()
