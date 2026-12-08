param(
    [Parameter(Mandatory)][string]$PlatformBin,
    [Parameter(Mandatory)][ValidateRange(1, 65535)][int]$Port,
    [Parameter(Mandatory)][ValidatePattern('^ibcmd_(rs_)?409_[a-z0-9_]+$')][string]$Database,
    [Parameter(Mandatory)][string]$RunDirectory,
    [Parameter(Mandatory)][uint32]$Expected,
    [ValidateRange(1, 120)][int]$TimeoutSeconds = 25
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $RunDirectory).Path
if ($root -match '[\s"]') {
    throw 'Use an existing run directory without spaces or quotes.'
}
$client = Join-Path (Resolve-Path -LiteralPath $PlatformBin).Path '1cv8c.exe'
$id = [guid]::NewGuid().ToString('N')
$result = Join-Path $root "observer-$id.result.txt"
$log = Join-Path $root "observer-$id.client.txt"
$argsList = @(
    'ENTERPRISE', "/Slocalhost:${Port}\$Database", "/C$result",
    '/DisableStartupMessages', '/DisableStartupDialogs', "/Out$log"
)
$process = Start-Process -FilePath $client -ArgumentList $argsList -WindowStyle Hidden -PassThru
if (-not $process.WaitForExit($TimeoutSeconds * 1000)) {
    $process.Kill()
    $process.WaitForExit()
    throw "Observer timed out. Client log: $log"
}
if ($process.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $result -PathType Leaf)) {
    throw "Client exit $($process.ExitCode) without an observer result. Client log: $log"
}
$observed = (Get-Content -LiteralPath $result -Raw) -replace '\s', ''
if ($observed -ne $Expected.ToString([Globalization.CultureInfo]::InvariantCulture)) {
    throw "Expected $Expected, received '$observed'. Result: $result"
}
[pscustomobject]@{ Database = $Database; ExitCode = $process.ExitCode; Value = $Expected; Result = $result; Log = $log }
