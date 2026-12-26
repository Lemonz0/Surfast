# Collects the licenses of everything that is built into the browser, as most of them ask for.
$ErrorActionPreference = 'Stop'
$out = Join-Path $PSScriptRoot 'output'
New-Item -ItemType Directory -Force $out | Out-Null
$all = cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc | ConvertFrom-Json
if ($LASTEXITCODE) { throw 'cargo metadata failed' }
$text = foreach ($p in $all.packages | Where-Object name -ne 'surfast' | Sort-Object name, version) {
    "==== $($p.name) $($p.version) - $($p.license) - $($p.repository)"
    Get-ChildItem (Split-Path $p.manifest_path) -File |
        Where-Object Name -match '^(licen[cs]e|copying|notice|unlicense)' |
        ForEach-Object { Get-Content $_.FullName -Raw -Encoding UTF8 }
}
$text | Out-File (Join-Path $out 'Third-party licenses.txt') -Encoding utf8
