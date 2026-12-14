param([string]$Version = '3.0.1')

$root = Split-Path $PSScriptRoot -Parent
Set-Location $root
$dist = Join-Path $root 'target\release'
$name = "pdfreader-$Version-win64"
$stage = Join-Path $dist $name

$pack = @(
    'onnxruntime.dll',
    'models\det_v6_small.onnx',
    'models\rec_latin.onnx',
    'models\rec_latin_dict.txt',
    'models\rec_arabic.onnx',
    'models\rec_arabic_dict.txt'
)
$required = @('vendor\pdfium.dll', 'README.md', 'THIRD-PARTY.md', 'assets\app.ico') +
    ($pack | ForEach-Object { Join-Path 'vendor' $_ })
$missing = $required | Where-Object { -not (Test-Path $_) }
if ($missing) { throw ('File tidak ada: ' + ($missing -join ', ')) }

Get-Process pdfreader -ErrorAction SilentlyContinue | Stop-Process -Force

cmd /c "cargo build --release -p pdfreader 2>&1" | Out-Host
if ($LASTEXITCODE -ne 0) { throw 'build release gagal' }

if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force (Join-Path $stage 'models') | Out-Null
Copy-Item 'target\release\pdfreader.exe' $stage
Copy-Item 'vendor\pdfium.dll' $stage
Copy-Item 'README.md', 'THIRD-PARTY.md' $stage
foreach ($f in $pack) { Copy-Item (Join-Path 'vendor' $f) (Join-Path $stage $f) }

$tree = cargo tree -p pdfreader -e normal --prefix none --format '{p} | {l}' 2>$null
$tree | ForEach-Object { $_ -replace ' \(\*\)$', '' } | Sort-Object -Unique |
    Set-Content -Encoding UTF8 (Join-Path $stage 'crates-licenses.txt')

$zip = Join-Path $dist "$name.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
tar.exe -a -c -f $zip -C $dist $name
if ($LASTEXITCODE -ne 0) { throw 'tar gagal membuat zip' }

$iscc = @(
    "${env:LOCALAPPDATA}\Programs\Inno Setup 6\ISCC.exe",
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "${env:ProgramFiles}\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1

if ($iscc) {
    & $iscc "/DAppVersion=$Version" "/DSourceDir=$stage" "/O$dist" 'installer\pdfreader.iss' | Out-Host
    if ($LASTEXITCODE -ne 0) { throw 'ISCC gagal' }
} else {
    Write-Host 'Inno Setup belum terpasang, installer dilewati.'
}

Get-ChildItem $dist -File |
    Where-Object { $_.Name -match '^pdfreader-(setup-)?\d+\.\d+\.\d+(-win64)?\.(zip|exe)$' -and $_.Name -notmatch [regex]::Escape($Version) } |
    Remove-Item -Force
Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue

Get-ChildItem $dist -File |
    Select-Object Name, @{ n = 'MB'; e = { [math]::Round($_.Length / 1MB, 1) } } |
    Format-Table -AutoSize | Out-Host
