# Narrow, disposable test graph projection. SQL Server generates rowversion.
# The caller binds the exact PG transfer and physical owned target before
# invocation. This helper rechecks custody in the same ordinary transaction.
param(
  [Parameter(Mandatory=$true)][string]$Database,
  [Parameter(Mandatory=$true)][int]$ExpectedDbId,
  [Parameter(Mandatory=$true)][string]$ExpectedDbDate,
  [Parameter(Mandatory=$true)][string]$DataPath,
  [Parameter(Mandatory=$true)][string]$LogPath,
  [Parameter(Mandatory=$true)][int]$Offset,
  [Parameter(Mandatory=$true)][string]$GraphSha,
  [Parameter(Mandatory=$true)][string]$Profile
)
$ErrorActionPreference='Stop'
if ($Database -cnotmatch '^ibcmd_rs_autonomy_817_[0-9a-f]{8}$' -or $ExpectedDbId -le 4 -or
    $ExpectedDbDate -cnotmatch '^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,3})?$' -or
    $Offset -notin @(0,2000) -or $GraphSha -cnotmatch '^[0-9a-f]{64}$' -or
    $Profile -notin @('8.3.27.2214','8.5.1.1529')) { throw 'Unexpected projection binding' }
$id=$Database.Substring($Database.Length-8)
$root=[IO.Path]::GetFullPath("F:\ibcmd-autonomy-817\sql\$id")
if ([IO.Path]::GetFullPath($DataPath) -ine (Join-Path $root 'data.mdf') -or
    [IO.Path]::GetFullPath($LogPath) -ine (Join-Path $root 'log.ldf')) { throw 'Unowned physical seed paths' }
$raw=[Convert]::FromBase64String([Console]::In.ReadToEnd().Trim())
$hash=[Security.Cryptography.SHA256]::Create()
try { $actual=[BitConverter]::ToString($hash.ComputeHash($raw)).Replace('-','').ToLowerInvariant() }
finally { $hash.Dispose() }
if ($actual -cne $GraphSha) { throw 'Graph transfer SHA differs' }
$graph=(New-Object Text.UTF8Encoding($false,$true)).GetString($raw) | ConvertFrom-Json
if ($graph.profile -cne $Profile -or -not $graph.restored_exact -or $graph.native_raw_or_rowversion_parity_claimed -or
    $graph.comparison_mode -cne 'synthetic_pg_to_mssql_read_only_projection' -or
    @($graph.tables._extensionsinfo).Count -ne 3 -or @($graph.tables.configcas).Count -ne 9 -or
    @($graph.tables.PSObject.Properties).Count -ne 2) { throw 'Unbound synthetic transfer graph' }

function Decode-Bytea([string]$value) {
  if ($value -cnotmatch '^\\x(?:[0-9a-f]{2})*$') { throw 'Invalid graph bytea' }
  $bytes=New-Object byte[] (($value.Length-2)/2)
  for($i=0;$i -lt $bytes.Length;$i++) { $bytes[$i]=[Convert]::ToByte($value.Substring(2+2*$i,2),16) }
  return ,$bytes
}
function Storage-Date([string]$value) {
  if($value -cnotmatch '^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}$'){throw 'Unexpected graph date'}
  return [datetime]::ParseExact($value,'yyyy-MM-ddTHH:mm:ss',[Globalization.CultureInfo]::InvariantCulture).AddYears($Offset)
}
function Bind($cmd,[string]$name,[Data.SqlDbType]$type,[int]$size,$value,[int]$precision=0) {
  $p=$cmd.Parameters.Add($name,$type)
  if($size -ne 0){$p.Size=$size}
  if($precision -ne 0){$p.Precision=[byte]$precision;$p.Scale=0}
  if($type -eq [Data.SqlDbType]::DateTime2){$p.Scale=0}
  $p.Value=$value
}

$builder=New-Object Data.SqlClient.SqlConnectionStringBuilder
$builder.DataSource='localhost';$builder.InitialCatalog=$Database;$builder.IntegratedSecurity=$true
$builder.ConnectTimeout=15;$builder.ApplicationName='ibcmd817-own-bundle-seed'
$sql=New-Object Data.SqlClient.SqlConnection($builder.ConnectionString)
$sql.Open();$tx=$null
try {
  $tx=$sql.BeginTransaction([Data.IsolationLevel]::Serializable)
  $cmd=$sql.CreateCommand();$cmd.Transaction=$tx;$cmd.CommandTimeout=60
  $cmd.CommandText=@'
SET NOCOUNT ON; SET XACT_ABORT ON; SET LOCK_TIMEOUT 0;
IF DB_ID()<>@dbid OR DB_NAME()<>@dbname OR NOT EXISTS(SELECT 1 FROM sys.databases WHERE database_id=@dbid AND CONVERT(varchar(33),create_date,126)=@created) THROW 50000,'Owned database identity changed',1;
IF (SELECT COUNT(*) FROM sys.database_files)<>2 OR NOT EXISTS(SELECT 1 FROM sys.database_files WHERE type=0 AND UPPER(physical_name)=UPPER(@data)) OR NOT EXISTS(SELECT 1 FROM sys.database_files WHERE type=1 AND UPPER(physical_name)=UPPER(@log)) THROW 50000,'Owned database files changed',1;
IF EXISTS(SELECT 1 FROM sys.dm_exec_sessions WHERE is_user_process=1 AND database_id=DB_ID() AND session_id<>@@SPID) THROW 50000,'Owned seed target has another session',1;
IF ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW DEFINITION'),0)<>1 OR (EXISTS(SELECT 1 FROM sys.fn_builtin_permissions(N'DATABASE') WHERE permission_name=N'VIEW SECURITY DEFINITION') AND ISNULL(HAS_PERMS_BY_NAME(DB_NAME(),N'DATABASE',N'VIEW SECURITY DEFINITION'),0)<>1) THROW 50000,'Owned projection requires ordinary metadata visibility',1;
IF OBJECT_ID(N'dbo._ExtensionsInfo',N'U') IS NULL OR OBJECT_ID(N'dbo.ConfigCAS',N'U') IS NULL THROW 50000,'Missing ordinary graph relation',1;
IF (SELECT COUNT_BIG(*) FROM dbo._ExtensionsInfo WITH (TABLOCKX,HOLDLOCK))<>0 OR (SELECT COUNT_BIG(*) FROM dbo.ConfigCAS WITH (TABLOCKX,HOLDLOCK))<>0 THROW 50000,'Owned graph target not empty',1;
IF (SELECT COUNT(*) FROM dbo._YearOffset WITH (TABLOCK,HOLDLOCK))<>1 OR NOT EXISTS(SELECT 1 FROM dbo._YearOffset WHERE Offset=@offset) THROW 50000,'YearOffset differs',1;
IF EXISTS(SELECT 1 FROM sys.triggers WHERE parent_id IN (OBJECT_ID(N'dbo._ExtensionsInfo'),OBJECT_ID(N'dbo.ConfigCAS')) AND is_disabled=0) THROW 50000,'Unclassified graph trigger',1;
IF OBJECT_ID(N'sys.security_predicates') IS NOT NULL AND EXISTS(SELECT 1 FROM sys.security_predicates p JOIN sys.security_policies s ON s.object_id=p.object_id WHERE s.is_enabled=1 AND p.target_object_id IN (OBJECT_ID(N'dbo._ExtensionsInfo'),OBJECT_ID(N'dbo.ConfigCAS'))) THROW 50000,'Unclassified graph row security',1;
SELECT 1;
'@
  Bind $cmd '@dbid' Int 0 $ExpectedDbId; Bind $cmd '@dbname' NVarChar 128 $Database
  Bind $cmd '@created' VarChar 33 $ExpectedDbDate; Bind $cmd '@data' NVarChar 4000 $DataPath; Bind $cmd '@log' NVarChar 4000 $LogPath
  Bind $cmd '@offset' Int 0 $Offset
  if($cmd.ExecuteScalar() -ne 1){throw 'Unable to bind owned graph target'}
  $cmd.Dispose()
  foreach($row in $graph.tables._extensionsinfo){
    if($row._usedindistributedinfobase -ne $false -or $row._extensionscope -ne 1 -or $row._masternode -cne ('0:'+('0'*32))){throw 'Unclassified local graph row'}
    $cmd=$sql.CreateCommand();$cmd.Transaction=$tx;$cmd.CommandTimeout=60
    # _Version deliberately absent: SQL Server allocates its own rowversion.
    $cmd.CommandText='SET NOCOUNT OFF; INSERT INTO dbo._ExtensionsInfo (_IDRRef,_ExtensionOrder,_ExtName,_UpdateTime,_ExtensionUsePurpose,_ExtensionScope,_ExtensionZippedInfo,_MasterNode,_UsedInDistributedInfoBase) VALUES (@id,@order,@name,@updated,@purpose,@scope,@blob,@master,@distributed);'
    Bind $cmd '@id' Binary 16 (Decode-Bytea $row._idrref)
    Bind $cmd '@order' Decimal 0 ([decimal]$row._extensionorder) 9;Bind $cmd '@name' NVarChar 255 ([string]$row._extname)
    Bind $cmd '@updated' DateTime2 0 (Storage-Date $row._updatetime)
    Bind $cmd '@purpose' Decimal 0 ([decimal]$row._extensionusepurpose) 2;Bind $cmd '@scope' Decimal 0 ([decimal]$row._extensionscope) 2
    Bind $cmd '@blob' VarBinary -1 (Decode-Bytea $row._extensionzippedinfo);Bind $cmd '@master' NVarChar -1 ([string]$row._masternode)
    Bind $cmd '@distributed' Binary 1 ([byte[]]@(0))
    if($cmd.ExecuteNonQuery() -ne 1){throw 'Registry insert census differs'};$cmd.Dispose()
  }
  foreach($row in $graph.tables.configcas){
    if($row.filename -cnotmatch '^[0-9a-f]{40}$' -or $row.partno -ne 0 -or $row.attributes -ne 0){throw 'Unclassified CAS seed row'}
    $bytes=Decode-Bytea $row.binarydata
    if($bytes.Length -ne $row.datasize){throw 'CAS seed length differs'}
    $cmd=$sql.CreateCommand();$cmd.Transaction=$tx;$cmd.CommandTimeout=60
    $cmd.CommandText='SET NOCOUNT OFF; INSERT INTO dbo.ConfigCAS (FileName,Creation,Modified,Attributes,DataSize,BinaryData,PartNo) VALUES (@name,@created,@modified,@attrs,@size,@blob,@part);'
    Bind $cmd '@name' NVarChar 128 ([string]$row.filename);Bind $cmd '@created' DateTime2 0 (Storage-Date $row.creation)
    Bind $cmd '@modified' DateTime2 0 (Storage-Date $row.modified);Bind $cmd '@attrs' SmallInt 0 ([int16]$row.attributes)
    Bind $cmd '@size' BigInt 0 ([int64]$row.datasize);Bind $cmd '@blob' VarBinary -1 $bytes;Bind $cmd '@part' Int 0 ([int]$row.partno)
    if($cmd.ExecuteNonQuery() -ne 1){throw 'CAS insert census differs'};$cmd.Dispose()
  }
  $cmd=$sql.CreateCommand();$cmd.Transaction=$tx
  $cmd.CommandText='SELECT CASE WHEN (SELECT COUNT(*) FROM dbo._ExtensionsInfo)=3 AND (SELECT COUNT(*) FROM dbo.ConfigCAS)=9 THEN 1 ELSE 0 END;'
  if($cmd.ExecuteScalar() -ne 1){throw 'Seed census not exact'};$cmd.Dispose()
  $tx.Commit();$tx.Dispose();$tx=$null
  Write-Output 'registry=3 cas=9 rowversion=server-owned'
} finally {
  if($null -ne $tx){try{$tx.Rollback()}finally{$tx.Dispose()}}
  $sql.Dispose()
}
