param(
    [string]$Repo = '',
    [string]$Tag = 'ocr-pack-v1'
)

$root = Split-Path $PSScriptRoot -Parent
Set-Location $root
$dist = Join-Path (Split-Path $root -Parent) 'pdfreader-dist'
$stage = Join-Path $dist 'pack-stage'
$zip = Join-Path $dist 'ocr-pack.zip'

if (-not $Repo) {
    $remote = (git remote get-url origin 2>$null | Out-String).Trim()
    if ($remote -match 'github\.com[:/]([^/\s]+)/([^/\s]+?)(\.git)?$') {
        $Repo = $Matches[1] + '/' + $Matches[2]
    }
}
if (-not $Repo) { throw 'Repo GitHub tidak ketemu. Jalankan dengan: -Repo pemilik/nama-repo' }

$files = @(
    'onnxruntime.dll',
    'models\det_v6_small.onnx',
    'models\rec_latin.onnx',
    'models\rec_latin_dict.txt',
    'models\rec_arabic.onnx',
    'models\rec_arabic_dict.txt'
)
foreach ($f in $files) {
    if (-not (Test-Path (Join-Path 'vendor' $f))) { throw "vendor\$f tidak ada" }
}

if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force (Join-Path $stage 'models') | Out-Null
foreach ($f in $files) { Copy-Item (Join-Path 'vendor' $f) (Join-Path $stage $f) }
if (Test-Path $zip) { Remove-Item $zip -Force }

tar.exe -a -c -f $zip -C $stage onnxruntime.dll models
if ($LASTEXITCODE -ne 0) { throw 'tar gagal membuat zip' }

$size = (Get-Item $zip).Length
$hash = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLower()
$url = "https://github.com/$Repo/releases/download/$Tag/ocr-pack.zip"

$lines = @(
    '// Dibuat oleh tools\make-pack.ps1. Jangan diubah tangan.',
    "pub const URL: &str = `"$url`";",
    "pub const SHA256: &str = `"$hash`";",
    "pub const BYTES: u64 = $size;"
)
$target = Join-Path $root 'crates\ocr\src\source.rs'
$text = ($lines -join "`n") + "`n"
[System.IO.File]::WriteAllText($target, $text, (New-Object System.Text.UTF8Encoding($false)))

Write-Host ''
Write-Host "Zip   : $zip ($([math]::Round($size / 1MB, 1)) MB)"
Write-Host "SHA256: $hash"
Write-Host "URL   : $url"
Write-Host ''
Write-Host 'Langkah berikut: buat Release di GitHub (publik, bukan draft) dengan tag dan zip di atas.'
if (Get-Command gh -ErrorAction SilentlyContinue) {
    Write-Host "Atau: gh release create $Tag `"$zip`" --repo $Repo --title `"OCR pack`" --notes `"Model OCR dan onnxruntime`""
}
Write-Host 'Bila skrip ini dijalankan ulang, hash berubah: unggah ulang zip-nya.'