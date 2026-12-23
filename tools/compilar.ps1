# Compila o app para Windows sem levar o nome do usuario ou o caminho das pastas para o .exe,
# e confere isso no arquivo pronto. Uso: powershell -File tools\compilar.ps1
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }

# A ultima regra que combina vence: da mais geral para a mais especifica.
$flags = @(
    "--remap-path-prefix=$env:USERPROFILE=~",
    "--remap-path-prefix=$cargoHome=/cargo",
    "--remap-path-prefix=$repo=/vozen",
    "-Clink-arg=/PDBALTPATH:%_PDB%"
)
$env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
# Codigo em C de dependencias grava o caminho dos fontes por __FILE__.
$env:CFLAGS = "/d1trimfile:$env:USERPROFILE\"
cargo build --release -j 4 --manifest-path (Join-Path $repo 'app\src-tauri\Cargo.toml')
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$exe = Join-Path $repo 'app\src-tauri\target\release\vozen-app.exe'
$bytes = [IO.File]::ReadAllBytes($exe)
# Procura em ASCII/UTF-8 e em UTF-16 (nas duas paridades).
$texts = [Text.Encoding]::GetEncoding(28591).GetString($bytes),
    [Text.Encoding]::Unicode.GetString($bytes),
    [Text.Encoding]::Unicode.GetString($bytes, 1, $bytes.Length - 1)
# Como palavra inteira: o identificador publico do app (io.github.<apelido>) pode conter o nome.
$name = [regex]::Escape($env:USERNAME)
$pattern = "(?<![A-Za-z0-9])$name(?![A-Za-z0-9])"
foreach ($text in $texts) {
    if ([regex]::IsMatch($text, $pattern, 'IgnoreCase')) {
        Write-Error "O .exe contem o nome do usuario do Windows. Nao publique este arquivo."
    }
}
Write-Host "Pronto: $exe"
Write-Host "Conferido: o nome do usuario do Windows nao aparece no arquivo."
