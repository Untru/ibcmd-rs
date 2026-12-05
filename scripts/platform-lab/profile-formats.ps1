# Exact build -> effective XML format for lab tools that accept --source-version.
function Get-PlatformXmlFormats {
    $profiles = @{}
    $directory = Join-Path $PSScriptRoot '../../profiles/platform'
    foreach ($file in Get-ChildItem -LiteralPath $directory -Filter '*.json' -File -ErrorAction Stop) {
        $profile = Get-Content -Raw -LiteralPath $file.FullName | ConvertFrom-Json -ErrorAction Stop
        $profiles.Add($profile.id, $profile)
    }
    $formats = @{}
    foreach ($profile in $profiles.Values) {
        $entry = $profile
        $seen = @{}
        while ($true) {
            if ($seen.ContainsKey($entry.id)) { throw "Cyclic platform profile: $($entry.id)" }
            $seen[$entry.id] = $true
            if ($entry.PSObject.Properties['constants'] -and $entry.constants.PSObject.Properties['platform.xml_format']) {
                $formats.Add($profile.platform_build, $entry.constants.'platform.xml_format')
                break
            }
            if (-not $entry.PSObject.Properties['extends']) { break }
            $entry = $profiles[$entry.extends]
            if ($null -eq $entry) { throw "Missing parent of platform profile $($profile.id)" }
        }
    }
    return $formats
}
