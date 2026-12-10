param([string]$Version = '0.1.0')

$root = Split-Path $PSScriptRoot -Parent
Set-Location $root
$dist = Join-Path (Split-Path $root -Parent) 'pdfreader-dist'
$name = "pdfreader-$Version-win64"
$stage = Join-Path $dist $name

if (Select-String -Path 'crates\ocr\src\source.rs' -Pattern 'BYTES: u64 = 0;' -Quiet) {
    throw 'Alamat unduhan OCR pack belum diatur. Jalankan tools\make-pack.ps1 dulu.'
}

cmd /c "cargo build --release -p pdfreader 2>&1" | Out-Host
if ($LASTEXITCODE -ne 0) { throw 'build release gagal' }

if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item 'target\release\pdfreader.exe' $stage
Copy-Item 'vendor\pdfium.dll' $stage
Copy-Item 'README.md', 'THIRD-PARTY.md' $stage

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
    Write-Host 'Inno Setup belum terpasang, installer dilewati. Pasang: winget install --id JRSoftware.InnoSetup -e'
}

Get-ChildItem $dist -File |
    Select-Object Name, @{ n = 'MB'; e = { [math]::Round($_.Length / 1MB, 1) } } |
    Format-Table -AutoSize | Out-Host