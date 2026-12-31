# Builds the archive for people who do not have Rust: unpack, enter the keys, start.
# The result is target\package\live-interpreter-<version>-windows-x64.zip.
#
# It has its own target folder, because its compiler flags differ from the everyday build:
# - crt-static puts the C runtime inside the .exe, so no Visual C++ Redistributable is needed;
# - remap-path-prefix keeps this computer's folder names out of the .exe.
$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot -Parent
$manifest = Join-Path $project 'Cargo.toml'
$version = (Select-String -Path $manifest -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$out = Join-Path $project 'target\package'

$env:CARGO_ENCODED_RUSTFLAGS = @(
    '-Ctarget-feature=+crt-static'
    "--remap-path-prefix=$project=."
    "--remap-path-prefix=$env:USERPROFILE=~"
) -join [char]0x1f
$env:CARGO_PROFILE_RELEASE_STRIP = 'symbols'
cargo build --release --locked --manifest-path $manifest --target-dir $out
if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }

# Only files named here go into the archive, so keys, settings and recordings cannot slip in.
$stage = Join-Path $out 'live-interpreter'
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
foreach ($folder in '', 'scripts', 'assets') { New-Item -ItemType Directory -Force (Join-Path $stage $folder) | Out-Null }
$files = @{
    'target\package\release\live-interpreter-gui.exe' = ''
    'target\package\release\live-interpreter.exe'     = ''
    'packaging\README.txt'                            = ''
    'enter-keys.cmd'                                  = ''
    'create-shortcut.cmd'                             = ''
    'LICENSE'                                         = ''
    'scripts\set-key.ps1'                             = 'scripts'
    'assets\icon.ico'                                 = 'assets'
}
foreach ($file in $files.GetEnumerator()) {
    Copy-Item (Join-Path $project $file.Key) (Join-Path $stage $file.Value)
}

# The licenses of the libraries inside the .exe require their texts to travel with it.
$registry = Get-ChildItem "$env:USERPROFILE\.cargo\registry\src" -Directory | Select-Object -ExpandProperty FullName
$crates = cargo tree --locked --manifest-path $manifest --target x86_64-pc-windows-msvc -e normal --prefix none -f '{p}|{l}' |
    ForEach-Object { if ($_ -match '^(\S+) v([^\s|]+)[^|]*\|(.*?)( \(\*\))?$') { [pscustomobject]@{ Id = "$($Matches[1])-$($Matches[2])"; License = $Matches[3] } } } |
    Where-Object { $_.Id -notlike 'live-interpreter-*' } | Sort-Object Id -Unique
$texts = [ordered]@{}
foreach ($crate in $crates) {
    $folder = $registry | ForEach-Object { Join-Path $_ $crate.Id } | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $folder) { throw "no source for $($crate.Id)" }
    $found = @(Get-ChildItem $folder -File | Where-Object { $_.Name -match '^(LICEN[CS]E|COPYING|NOTICE|UNLICENSE)' })
    if (Test-Path "$folder\fonts") { $found += Get-ChildItem "$folder\fonts" -Filter *.txt }
    foreach ($file in $found) {
        $text = [IO.File]::ReadAllText($file.FullName).Trim()
        if (-not $texts.Contains($text)) { $texts[$text] = New-Object Collections.Generic.List[string] }
        if (-not $texts[$text].Contains($crate.Id)) { $texts[$text].Add($crate.Id) }
    }
}
$notice = New-Object Text.StringBuilder
[void]$notice.AppendLine("Libraries used in live-interpreter $version and their licenses").AppendLine()
foreach ($crate in $crates) { [void]$notice.AppendLine("$($crate.Id): $($crate.License)") }
foreach ($text in $texts.Keys) {
    [void]$notice.AppendLine().AppendLine('=' * 80).AppendLine($texts[$text] -join ', ').AppendLine('-' * 80).AppendLine($text)
}
[IO.File]::WriteAllText((Join-Path $stage 'THIRD-PARTY-LICENSES.txt'), $notice.ToString())

$zip = Join-Path $out "live-interpreter-$version-windows-x64.zip"
if (Test-Path $zip) { Remove-Item $zip }
# tar.exe cannot open a path with Cyrillic in it, so it works from inside the folder.
Push-Location $out
& "$env:SystemRoot\System32\tar.exe" -a -c -f (Split-Path $zip -Leaf) 'live-interpreter'
$packed = $LASTEXITCODE -eq 0
Pop-Location
if (-not $packed) { throw 'packing failed' }
Write-Host "$zip ($([math]::Round((Get-Item $zip).Length / 1MB, 1)) MB)" -ForegroundColor Green
