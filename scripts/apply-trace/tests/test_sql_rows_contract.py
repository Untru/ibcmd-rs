"""Production Invoke-SqlRows and its actual consumer over a real .NET reader."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


PROVIDER = r"""
$ErrorActionPreference='Stop';. $env:IBCMD_ROWS_COMMON
Add-Type -TypeDefinition @'
public sealed class RowsParameters {
 public object AddWithValue(string name,object value){return null;}
}
public sealed class RealRowsConnection {
 readonly string[] names; public System.Data.Common.DbDataReader LastReader;
 public RealRowsConnection(string[] names){this.names=names ?? new string[0];}
 public RealRowsCommand CreateCommand(){return new RealRowsCommand(this);}
 public System.Data.Common.DbDataReader Open(){
  var table=new System.Data.DataTable();table.Columns.Add("name",typeof(string));
  foreach(string name in names)table.Rows.Add(name);
  LastReader=table.CreateDataReader();return LastReader;
 }
}
public sealed class RealRowsCommand {
 readonly RealRowsConnection owner;
 public string CommandText {get;set;} public int CommandTimeout {get;set;}
 public RowsParameters Parameters {get{return new RowsParameters();}}
 public RealRowsCommand(RealRowsConnection owner){this.owner=owner;}
 public System.Data.Common.DbDataReader ExecuteReader(){return owner.Open();}
}
'@
$known=@('FileName','PartNo','Creation','Modified','Attributes','DataSize','BinaryData')
"""


class SqlRowsContractTest(unittest.TestCase):
    def run_provider(self, body):
        shell = shutil.which('pwsh') or shutil.which('powershell.exe')
        self.assertIsNotNone(shell)
        source = Path(__file__).resolve().parents[1]
        env = dict(os.environ, IBCMD_ROWS_COMMON=str(source/'lib/common.ps1'),
                   IBCMD_ROWS_SNAPSHOT=str(source/'snapshot.ps1'))
        result = subprocess.run([shell, '-NoProfile', '-NonInteractive', '-Command', PROVIDER+body],
                                env=env, capture_output=True, text=True, encoding='utf-8', errors='replace', timeout=90,
                                creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout)

    def test_actual_helper_retains_list_shape_for_zero_one_many_rows(self):
        facts = self.run_provider(r"""
$results=@()
foreach($count in @(0,1,7)){
 $names=if($count -eq 0){[string[]]@()}elseif($count -eq 1){[string[]]@('FileName')}else{[string[]]$known}
 $connection=[RealRowsConnection]::new($names)
 $rows=Invoke-SqlRows $connection 'synthetic only'
 $values=@();foreach($row in $rows){$values+=$row['name']}
 $results+=@{count=$rows.Count;type=$rows.GetType().FullName;values=$values;closed=$connection.LastReader.IsClosed}
}
ConvertTo-Json -InputObject $results -Depth 5 -Compress
""")
        for count, fact in zip([0, 1, 7], facts):
            self.assertEqual(fact['count'], count)
            self.assertTrue(fact['type'].startswith('System.Collections.Generic.List`1'))
            self.assertEqual(len(fact['values']), count)
            self.assertTrue(fact['closed'])

    def test_actual_strict_column_consumer_enumerates_returned_rows(self):
        facts = self.run_provider(r"""
$text=[IO.File]::ReadAllText($env:IBCMD_ROWS_SNAPSHOT)
$anchor='$path = Join-Path $Out "rows\$t.tsv"'
$start=$text.IndexOf($anchor);if($start -lt 0){throw 'file table anchor missing'}
$branch='if ($StrictPhysical) {'
$start=$text.IndexOf($branch,$start)+$branch.Length
$end=$text.IndexOf('$cmd = $conn.CreateCommand(); $cmd.CommandTimeout = 0',$start)
if($end -lt $start){throw 'strict column consumer boundary missing'}
$consumer=$text.Substring($start,$end-$start)
$conn=[RealRowsConnection]::new([string[]]$known);$sch='dbo';$t='Config'
. ([ScriptBlock]::Create($consumer))
$query=Get-PhysicalFileQuery -Schema $sch -Table $t -ColumnNames $columns
@{columns=$columns;count=$columns.Count;reader_closed=$conn.LastReader.IsClosed;query=$query}|ConvertTo-Json -Depth 5 -Compress
""")
        self.assertEqual(facts['columns'], ['FileName', 'PartNo', 'Creation', 'Modified', 'Attributes', 'DataSize', 'BinaryData'])
        self.assertEqual(facts['count'], 7)
        self.assertTrue(facts['reader_closed'])
        self.assertIn('CONVERT(varbinary(max),[FileName])', facts['query'])


if __name__ == '__main__':
    unittest.main()
