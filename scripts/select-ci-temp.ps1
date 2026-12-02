# Windows file-infobase custody tests require a local fixed NTFS volume.
# Hosted Windows runners can put RUNNER_TEMP on a ReFS Dev Drive.
[CmdletBinding()]
param([switch]$SelfTest)

$ErrorActionPreference = 'Stop'

function Select-WindowsTempBase {
    param([string[]]$Candidates, [scriptblock]$GetVolume)

    foreach ($candidate in $Candidates) {
        if (-not $candidate) { continue }
        $volume = & $GetVolume $candidate
        if ($volume -and $volume.DriveType -eq 'Fixed' -and $volume.FileSystem -eq 'NTFS') {
            return $candidate
        }
    }
    throw 'Windows CI requires a writable temporary directory on a local fixed NTFS volume.'
}

if ($SelfTest) {
    $probe = {
        param($candidate)
        switch ($candidate) {
            'dev-drive' { @{ DriveType = 'Fixed'; FileSystem = 'ReFS' } }
            'remote' { @{ DriveType = 'Network'; FileSystem = 'NTFS' } }
            'profile' { @{ DriveType = 'Fixed'; FileSystem = 'NTFS' } }
        }
    }
    $selected = Select-WindowsTempBase @('dev-drive', 'remote', 'profile') $probe
    if ($selected -ne 'profile') { throw "Expected NTFS profile fallback, got: $selected" }
    $selected = Select-WindowsTempBase @('profile', 'dev-drive') $probe
    if ($selected -ne 'profile') { throw "Expected original NTFS directory, got: $selected" }
    $refused = $false
    try { Select-WindowsTempBase @('dev-drive', 'remote', 'missing') $probe | Out-Null }
    catch { $refused = $true }
    if (-not $refused) { throw 'Expected refusal without a local fixed NTFS volume' }
    Write-Host 'CI temporary volume self-test: PASS'
    return
}

if (-not $env:RUNNER_TEMP -or -not $env:GITHUB_ENV) {
    throw 'RUNNER_TEMP and GITHUB_ENV are required.'
}

if ($IsWindows) {
    $candidates = @($env:RUNNER_TEMP)
    if ($env:LOCALAPPDATA) { $candidates += Join-Path $env:LOCALAPPDATA 'Temp' }
    if ($env:SystemRoot) { $candidates += Join-Path $env:SystemRoot 'Temp' }
    $probe = {
        param($candidate)
        $path = [IO.Path]::GetFullPath($candidate)
        if ($path -notmatch '^[A-Za-z]:\\' -or -not [IO.Directory]::Exists($path)) { return }
        try { $volume = Get-Volume -FilePath $path -ErrorAction Stop }
        catch { Write-Host "Cannot query the volume for $path"; return }
        Write-Host "CI temp candidate $path : $($volume.DriveType) $($volume.FileSystem)"
        return $volume
    }
    $base = Select-WindowsTempBase $candidates $probe
    $leaf = 'ibcmd-tmp-' + [Guid]::NewGuid().ToString('N').Substring(0, 8)
    $physicalTemp = Join-Path $base $leaf
} else {
    $physicalTemp = Join-Path $env:RUNNER_TEMP 'ibcmd-physical-tmp'
}

$physicalTemp = (New-Item -ItemType Directory -Path $physicalTemp).FullName
Write-Host "CI temporary directory: $physicalTemp"
foreach ($name in @('TEMP', 'TMP', 'TMPDIR')) {
    "$name=$physicalTemp" >> $env:GITHUB_ENV
}
