# Runs the actual strict comparison control flow against mocked SQL rows.
# No SQL connection or platform executable is opened.
$ErrorActionPreference = 'Stop'
$original = Join-Path $PSScriptRoot 'compare_config.ps1'
$source = Get-Content -LiteralPath $original -Raw
$tokens = $null
$errors = $null
$ast = [System.Management.Automation.Language.Parser]::ParseInput($source, [ref]$tokens, [ref]$errors)
if ($errors.Count) { throw 'compare_config.ps1 does not parse' }
$reader = $ast.Find({param($node) $node -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq 'Invoke-Rows'}, $false)
if (!$reader) { throw 'No isolated comparison row reader' }
$mock = @'
function Invoke-Rows([string]$Db, [string]$Sql, [string]$Peer) {
    if (!$Peer) { throw 'Missing distinct peer binding' }
    $total = 2
    $count = 0
    switch ($env:IBCMD_COMPARE_CONFIG_EXACT_TEST_CASE) {
        'unequal-count' { if ($Db -eq 'twin-a') { $total = 3 } }
        'duplicate-key' {
            # Emulate SQL's uniqueness refusal only if both exact-key
            # checks are present. A set EXCEPT alone hides duplicates.
            $checks = [regex]::Matches($Sql, 'GROUP BY\s+CONVERT\(varbinary\(max\), FileName\), DATALENGTH\(FileName\), PartNo\s+HAVING COUNT_BIG\(\*\) > 1')
            if ($checks.Count -eq 2) { throw 'Duplicate exact key' }
        }
        'different-row' { if ($Db -eq 'twin-a') { $count = 1 } }
    }
    return , @([long]$count, [long]$total)
}
'@
$copy = $source.Substring(0, $reader.Extent.StartOffset) + $mock + $source.Substring($reader.Extent.EndOffset)
$scratch = Join-Path ([IO.Path]::GetTempPath()) ('ibcmd-compare-exact-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $scratch | Out-Null
$candidate = Join-Path $scratch 'compare.ps1'
try {
    Set-Content -LiteralPath $candidate -Value $copy -Encoding UTF8
    $powershell = (Get-Process -Id $PID).Path
    foreach ($case in @('equal', 'unequal-count', 'duplicate-key', 'different-row')) {
        $env:IBCMD_COMPARE_CONFIG_EXACT_TEST_CASE = $case
        $expected = if ($case -eq 'equal') { 0 } else { 1 }
        & $powershell -NoLogo -NoProfile -File $candidate -A twin-a -B twin-b -ExactSummary 2>&1 | Out-Null
        if ($LASTEXITCODE -ne $expected) { throw "${case}: expected exit $expected, got $LASTEXITCODE" }
    }
    Write-Output 'Four exact comparison controls passed.'
} finally {
    Remove-Item Env:\IBCMD_COMPARE_CONFIG_EXACT_TEST_CASE -ErrorAction SilentlyContinue
    $bytes = (Get-Item -LiteralPath $candidate).Length
    Remove-Item -LiteralPath $candidate
    Remove-Item -LiteralPath $scratch
    if (Test-Path -LiteralPath $scratch) { throw 'Comparison test scratch remains' }
    Write-Output "Removed synthetic script $scratch ($bytes B)."
}
