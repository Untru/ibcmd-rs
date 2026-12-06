param([Parameter(Mandatory=$true)][string]$Database,
      [Parameter(Mandatory=$true)][string]$Directory,
      [Parameter(Mandatory=$true)][string]$Output)
$ErrorActionPreference='Stop'
if ($Database -notmatch '^ibcmd_rs_autonomy_817_[0-9a-f]{8}$') { throw 'Unexpected disposable database' }
$root=[IO.Path]::GetFullPath('F:\ibcmd-autonomy-817\sql')
$dir=[IO.Path]::GetFullPath($Directory)
$out=[IO.Path]::GetFullPath($Output)
if (-not $dir.StartsWith($root+'\',[StringComparison]::OrdinalIgnoreCase) -or
    -not $out.StartsWith($dir+'\',[StringComparison]::OrdinalIgnoreCase) -or
    (Test-Path -LiteralPath $out)) { throw 'Unexpected destination' }
$sql=New-Object System.Data.SqlClient.SqlConnection("Server=localhost;Database=$Database;Integrated Security=True;Application Name=ibcmd817-enum-dbo-snapshot")
$sql.Open()
try {
  $cmd=$sql.CreateCommand()
  $cmd.CommandText='SELECT physical_name FROM sys.database_files WHERE type IN (0,1)'
  $r=$cmd.ExecuteReader(); $files=@(); while($r.Read()){$files+=$r.GetString(0)}; $r.Close()
  if($files.Count -ne 2){throw 'Unexpected file count'}
  foreach($file in $files){if(-not [IO.Path]::GetFullPath($file).StartsWith($dir+'\',[StringComparison]::OrdinalIgnoreCase)){throw 'Non-owned SQL file'}}
  # Private recovery relations deliberately do not belong to the public
  # configuration/data census. Their identities and records are proved separately.
  $cmd.CommandText="SELECT name FROM sys.tables WHERE schema_id=SCHEMA_ID(N'dbo') ORDER BY name"
  $r=$cmd.ExecuteReader(); $names=@(); while($r.Read()){$names+=$r.GetString(0)}; $r.Close()
  $tables=@()
  foreach($name in $names) {
    $escaped=$name.Replace(']',']]')
    $cmd.CommandText="SELECT * FROM dbo.[$escaped]"
    $r=$cmd.ExecuteReader(); $columns=@(); $rows=@()
    for($i=0;$i -lt $r.FieldCount;$i++) {$columns+=@{name=$r.GetName($i);type=$r.GetDataTypeName($i)}}
    while($r.Read()) {
      $values=@()
      for($i=0;$i -lt $r.FieldCount;$i++) {
        $v=$r.GetValue($i)
        if($v -is [DBNull]) {$values+=$null}
        elseif($v -is [byte[]]) {$values+=@{binary=[Convert]::ToBase64String($v)}}
        elseif($v -is [datetime]) {$values+=@{datetime=$v.ToString('yyyy-MM-ddTHH:mm:ss.fffffff')}}
        else {$values+=$v}
      }
      $rows+=,$values
    }
    $r.Close(); $tables+=@{name=$name;columns=$columns;rows=$rows}
  }
  [IO.File]::WriteAllText($out,(ConvertTo-Json -InputObject $tables -Depth 30),(New-Object Text.UTF8Encoding($false)))
} finally {$sql.Dispose()}
