param(
  [Parameter(Mandatory=$true)][string]$Database,
  [Parameter(Mandatory=$true)][string]$Directory,
  [Parameter(Mandatory=$true)][string]$Helper,
  [Parameter(Mandatory=$true)][string]$HelperSha256
)
# Read-only census of one newly owned compact local SQL lab database.
# Raw cells never reach the receipt: they are passed in memory to the graph
# reader, which emits only digests, lengths, and non-secret graph identities.
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
if($Database -notmatch '^ibcmd_rs_autonomy_817_([0-9a-f]{8})$'){throw 'Unexpected owned database'}
$expected=[IO.Path]::GetFullPath("F:\ibcmd-autonomy-817\sql\$($Matches[1])")
if([IO.Path]::GetFullPath($Directory) -ne $expected){throw 'Wrong storage directory'}
if((Get-FileHash -Algorithm SHA256 -LiteralPath $Helper).Hash -ne $HelperSha256){throw 'Helper identity differs'}
function Hash([string]$Value){
  $h=[Security.Cryptography.SHA256]::Create()
  try { [BitConverter]::ToString($h.ComputeHash([Text.Encoding]::UTF8.GetBytes($Value))).Replace('-','').ToLowerInvariant() } finally {$h.Dispose()}
}
function Hex([byte[]]$Bytes){ [BitConverter]::ToString($Bytes).Replace('-','').ToLowerInvariant() }
$master=New-Object Data.SqlClient.SqlConnection('Server=localhost;Database=master;Integrated Security=True;Connect Timeout=15;Application Name=ibcmd817-ext-lifecycle')
$master.Open()
try {
  $q=$master.CreateCommand();$q.CommandText='SELECT physical_name FROM sys.master_files WHERE database_id=DB_ID(@db)';[void]$q.Parameters.AddWithValue('@db',$Database)
  $r=$q.ExecuteReader();$paths=@();while($r.Read()){$paths+=$r.GetString(0)};$r.Close()
  if($paths.Count -ne 2 -or (Join-Path $expected 'data.mdf') -notin $paths -or (Join-Path $expected 'log.ldf') -notin $paths){throw 'Physical database identity differs'}
} finally {$master.Dispose()}
$db=New-Object Data.SqlClient.SqlConnection("Server=localhost;Database=$Database;Integrated Security=True;Connect Timeout=15;Application Name=ibcmd817-ext-lifecycle-census")
$db.Open();$tx=$db.BeginTransaction([Data.IsolationLevel]::Serializable)
try {
  $q=$db.CreateCommand();$q.Transaction=$tx;$q.CommandTimeout=120
  $q.CommandText='SELECT SCHEMA_NAME(schema_id),name FROM sys.tables ORDER BY schema_id,name'
  $r=$q.ExecuteReader();$names=@();while($r.Read()){if($r.GetString(0) -ne 'dbo'){throw 'Unexpected non-dbo relation'};$names+=$r.GetString(1)};$r.Close()
  $tables=[ordered]@{};$registry=@();$cas=@()
  foreach($name in $names){
    $q.CommandText="SELECT * FROM dbo.[$($name.Replace(']',']]'))]"
    $r=$q.ExecuteReader();$cols=@();$hashes=@()
    for($i=0;$i -lt $r.FieldCount;$i++){$cols+=@($r.GetName($i),$r.GetDataTypeName($i)) -join ':'}
    while($r.Read()){
      $values=@();$map=@{}
      for($i=0;$i -lt $r.FieldCount;$i++){
        $v=$r.GetValue($i);$map[$r.GetName($i)]=$v
        if($v -is [DBNull]){$values+= $null}
        elseif($v -is [byte[]]){$values+=@{binary=[Convert]::ToBase64String($v)}}
        elseif($v -is [datetime]){$values+=@{datetime=$v.ToString('yyyy-MM-ddTHH:mm:ss.fffffff')}}
        else{$values+= $v}
      }
      $rowHash=Hash (ConvertTo-Json -InputObject $values -Depth 12 -Compress);$hashes+=$rowHash
      if($name -in '_ExtensionsInfo','_ExtensionsInfoNGS'){
        $registry+=@{table=$(if($name -eq '_ExtensionsInfo'){'active'}else{'ngs'});name=[string]$map['_ExtName'];id_hex=(Hex $map['_IDRRef']);zipped_hex=(Hex $map['_ExtensionZippedInfo']);row_sha256=$rowHash}
      }elseif($name -in 'ConfigCAS','ConfigCASSave'){
        $cas+=@{table=$(if($name -eq 'ConfigCAS'){'active'}else{'stage'});name=[string]$map['FileName'];part_no=[uint32]$map['PartNo'];data_size=[uint64]$map['DataSize'];attributes=[uint32]$map['Attributes'];packed_hex=(Hex $map['BinaryData'])}
      }
    }
    $r.Close();$tables[$name]=@{rows=$hashes.Count;row_hashes=@($hashes|Sort-Object);layout_sha256=(Hash (ConvertTo-Json -InputObject $cols -Compress))}
  }
  $catalog=[ordered]@{}
  $queries=[ordered]@{
    tables='SELECT SCHEMA_NAME(t.schema_id) [schema],t.name,t.object_id,t.temporal_type,t.lock_escalation FROM sys.tables t ORDER BY [schema],t.name FOR JSON PATH,INCLUDE_NULL_VALUES';
    columns='SELECT SCHEMA_NAME(t.schema_id) [schema],t.name [table],c.column_id,c.name,TYPE_NAME(c.user_type_id) [type],c.max_length,c.precision,c.scale,c.collation_name,c.is_nullable,c.is_identity,c.is_computed,c.default_object_id FROM sys.tables t JOIN sys.columns c ON t.object_id=c.object_id ORDER BY [schema],[table],c.column_id FOR JSON PATH,INCLUDE_NULL_VALUES';
    indexes='SELECT t.name [table],i.index_id,i.name,i.type,i.is_unique,i.is_primary_key,i.is_disabled,i.filter_definition FROM sys.tables t JOIN sys.indexes i ON t.object_id=i.object_id ORDER BY [table],i.index_id FOR JSON PATH,INCLUDE_NULL_VALUES';
    index_columns='SELECT t.name [table],ic.index_id,ic.index_column_id,ic.key_ordinal,c.name [column],ic.is_descending_key,ic.is_included_column FROM sys.tables t JOIN sys.index_columns ic ON t.object_id=ic.object_id LEFT JOIN sys.columns c ON ic.object_id=c.object_id AND ic.column_id=c.column_id ORDER BY [table],ic.index_id,ic.index_column_id FOR JSON PATH,INCLUDE_NULL_VALUES';
    objects='SELECT SCHEMA_NAME(o.schema_id) [schema],o.name,o.type,p.name [parent],OBJECT_DEFINITION(o.object_id) definition FROM sys.objects o LEFT JOIN sys.tables p ON o.parent_object_id=p.object_id WHERE o.is_ms_shipped=0 AND o.type NOT IN (''U'',''S'',''IT'') ORDER BY [schema],o.name FOR JSON PATH,INCLUDE_NULL_VALUES'
  }
  foreach($key in $queries.Keys){$q.CommandText=$queries[$key];$r=$q.ExecuteReader();$s=[Text.StringBuilder]::new();while($r.Read()){[void]$s.Append($r.GetString(0))};$r.Close();$catalog[$key]=Hash $s.ToString()}
  $tx.Commit()
  $graphInput=ConvertTo-Json -InputObject @{registry=$registry;cas=$cas} -Depth 12 -Compress
  # Do not echo the graph input or spool it to an intermediate file.
  $start=[Diagnostics.ProcessStartInfo]::new();$start.FileName=$Helper;$start.Arguments='graph-json';$start.UseShellExecute=$false;$start.CreateNoWindow=$true;$start.RedirectStandardInput=$true;$start.RedirectStandardOutput=$true;$start.RedirectStandardError=$true
  $process=[Diagnostics.Process]::Start($start)
  try{
    $bytes=[Text.Encoding]::UTF8.GetBytes($graphInput);$process.StandardInput.BaseStream.Write($bytes,0,$bytes.Length);$process.StandardInput.Close()
    $out=$process.StandardOutput.ReadToEnd();$err=$process.StandardError.ReadToEnd();$process.WaitForExit()
    if($process.ExitCode -ne 0){throw 'Hash-only graph reader failed; no raw row data retained'}
    $graph=ConvertFrom-Json -InputObject $out
  }finally{$process.Dispose()}
  ConvertTo-Json -InputObject @{tables=$tables;catalog=$catalog;extension_graph=$graph} -Depth 30 -Compress
} finally {$tx.Dispose();$db.Dispose()}
