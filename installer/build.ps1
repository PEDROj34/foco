# Compila o Foco em release e gera o instalador dist\FocoSetup-<versão>.exe.
# Precisa de: Rust (rustup) e Inno Setup 6 (winget install JRSoftware.InnoSetup).
# Não usamos ErrorActionPreference=Stop: no Windows PowerShell 5.1 o progresso que o cargo
# escreve no stderr seria tratado como erro. Verificamos o $LASTEXITCODE de cada passo.
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
Write-Host "A compilar o Foco $version..."
cargo build --release
if ($LASTEXITCODE -ne 0) { throw 'cargo build falhou' }

# A pasta de compilação pode estar noutro sítio (ex.: .cargo/config.toml); o cargo diz-nos qual é.
$targetDir = (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory
New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item (Join-Path $targetDir 'release\foco.exe') dist\foco.exe -Force -ErrorAction Stop

$iscc = @(
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Não encontrei o Inno Setup 6 (winget install JRSoftware.InnoSetup)' }

& $iscc "/DAppVersion=$version" installer\foco.iss
if ($LASTEXITCODE -ne 0) { throw 'O Inno Setup falhou' }
Write-Host "Pronto: dist\FocoSetup-$version.exe"
