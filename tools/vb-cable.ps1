# Baixa o pacote oficial do VB-CABLE para ir junto do instalador, sem alterar nada.
# A soma do pacote e a de cada arquivo sao fixas: se a VB-Audio publicar outro, este script para.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$app = Join-Path (Split-Path $PSScriptRoot -Parent) 'app\src-tauri'
$dir = Join-Path $app 'vb-cable'
$url = 'https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack46.zip'
$sum = 'bc44e8974191a5a2427d6c979e2dab08dbb09925f3f435dfa2f0ba3e45b6eb90'

$zip = Join-Path ([IO.Path]::GetTempPath()) "vozen-$([guid]::NewGuid()).zip"
try {
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $zip
    if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $sum) { throw 'O pacote do VB-CABLE mudou. Confira antes de atualizar as somas.' }
    New-Item -ItemType Directory -Force $dir | Out-Null
    Expand-Archive $zip $dir -Force
} finally {
    if (Test-Path $zip) { Remove-Item $zip }
}
$want = Get-Content (Join-Path $app 'vb-cable.sha256') | Sort-Object
$have = Get-ChildItem $dir -File | ForEach-Object { "$((Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower())  $($_.Name)" } | Sort-Object
if (Compare-Object $want $have) { throw 'A pasta vb-cable nao confere com vb-cable.sha256.' }
Write-Host "Pronto: $dir ($($have.Count) arquivos conferidos)"
