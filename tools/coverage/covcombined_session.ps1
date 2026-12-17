# One process per phase. The registered COM connector must match the private server.
param(
    [Parameter(Mandatory)][string]$Build,
    [Parameter(Mandatory)][ValidatePattern('^ibcmd1204_[0-9a-f]{32}$')][string]$Database,
    [Parameter(Mandatory)][ValidateRange(10001,34951)][int]$Port,
    [Parameter(Mandatory)][ValidateSet('seed','update','verify')][string]$Phase
)
$ErrorActionPreference = 'Stop'
function Read-CovProperty($Object, [string]$Name) {
    [System.__ComObject].InvokeMember($Name, 'GetProperty', $null, $Object, $null)
}
function Set-CovProperty($Object, [string]$Name, $Value) {
    [void][System.__ComObject].InvokeMember($Name, 'SetProperty', $null, $Object, @($Value))
}
function Invoke-CovMethod($Object, [string]$Name, [object[]]$Arguments = @()) {
    [System.__ComObject].InvokeMember($Name, 'InvokeMethod', $null, $Object, $Arguments)
}
function Read-CovId($Reference) {
    ([guid](Invoke-CovMethod $connection 'XMLString' @((Invoke-CovMethod $Reference 'UUID')))).ToString()
}
function Assert-CovValue($Actual, $Expected) {
    if ($Actual -cne $Expected) { throw 'CovCombined session value mismatch' }
}
function Read-CovRecord($Manager, [string]$Key) {
    $record = Invoke-CovMethod $Manager 'CreateRecordManager'
    Set-CovProperty $record 'Key' $Key
    Invoke-CovMethod $record 'Read'
    return $record
}
function Write-CovRecord($Manager, [string]$Key, $Catalog, $Document) {
    $record = Invoke-CovMethod $Manager 'CreateRecordManager'
    Set-CovProperty $record 'Key' $Key
    Set-CovProperty $record 'Value' "saved-$Key"
    Set-CovProperty $record 'OriginalCatalog' $Catalog
    Set-CovProperty $record 'OriginalDocument' $Document
    Invoke-CovMethod $record 'Write'
}
$connector = New-Object -ComObject V83.COMConnector
$module = @((Get-Process -Id $PID).Modules | Where-Object ModuleName -eq 'comcntr.dll')
if ($module.Count -ne 1 -or $module[0].FileVersionInfo.FileVersion -ne $Build) {
    throw 'COM connector build mismatch'
}
$connection = $connector.Connect(('Srvr="localhost:{0}";Ref="{1}";' -f $Port, $Database))
$catalogs = Read-CovProperty $connection 'Catalogs'
$registers = Read-CovProperty $connection 'InformationRegisters'
$existing = Read-CovProperty $registers 'Cov_Existing'
if ($Phase -eq 'seed') {
    $item = Invoke-CovMethod (Read-CovProperty $catalogs 'Cov_Own') 'CreateItem'
    Set-CovProperty $item 'Description' 'before-update'
    Invoke-CovMethod $item 'Write'
    $documents = Read-CovProperty $connection 'Documents'
    $doc = Invoke-CovMethod (Read-CovProperty $documents 'Cov_ExistingDoc') 'CreateDocument'
    Set-CovProperty $doc 'Date' ([datetime]'2026-01-02')
    Set-CovProperty $doc 'Note' 'before-update'
    Invoke-CovMethod $doc 'Write'
    Write-CovRecord $existing 'before' (Read-CovProperty $item 'Ref') (Read-CovProperty $doc 'Ref')
}
$old = Read-CovRecord $existing 'before'
Assert-CovValue (Read-CovProperty $old 'Value') 'saved-before'
$catRef = Read-CovProperty $old 'OriginalCatalog'
$docRef = Read-CovProperty $old 'OriginalDocument'
Assert-CovValue (Read-CovProperty $catRef 'Description') 'before-update'
Assert-CovValue (Read-CovProperty $docRef 'Note') 'before-update'
$ids = @{catalog=(Read-CovId $catRef); document=(Read-CovId $docRef)}
if ($Phase -ne 'seed') {
    $added = Read-CovProperty $catalogs 'Cov_VerifiedAddition'
    $newReg = Read-CovProperty $registers 'Cov_VerifiedRegister'
    if ($Phase -eq 'update') {
        $newItem = Invoke-CovMethod $added 'CreateItem'
        Set-CovProperty $newItem 'Code' '1204'
        Set-CovProperty $newItem 'Description' 'after-update'
        Set-CovProperty $newItem 'Endpoint' 'session-test'
        Invoke-CovMethod $newItem 'Write'
        $changed = Invoke-CovMethod $docRef 'GetObject'
        Set-CovProperty $changed 'RegressionTag' 'after-update'
        Invoke-CovMethod $changed 'Write'
        Write-CovRecord $newReg 'after' $catRef $docRef
    }
    $newRef = Invoke-CovMethod $added 'FindByCode' @('1204')
    $ids.addition = Read-CovId $newRef
    Assert-CovValue (Read-CovProperty $newRef 'Endpoint') 'session-test'
    Assert-CovValue (Read-CovProperty (Invoke-CovMethod $docRef 'GetObject') 'RegressionTag') 'after-update'
    $newRecord = Read-CovRecord $newReg 'after'
    Assert-CovValue (Read-CovProperty $newRecord 'Value') 'saved-after'
    Assert-CovValue (Read-CovId (Read-CovProperty $newRecord 'OriginalCatalog')) $ids.catalog
    Assert-CovValue (Read-CovId (Read-CovProperty $newRecord 'OriginalDocument')) $ids.document
}
$ids | ConvertTo-Json -Compress
