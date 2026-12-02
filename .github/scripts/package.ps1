$ErrorActionPreference = 'Stop'

$root = Resolve-Path (Join-Path $PSScriptRoot '../..')
$manifest = Get-Content -LiteralPath (Join-Path $root 'Cargo.toml') -Raw
$match = [regex]::Match($manifest, '(?m)^version\s*=\s*"([0-9]+\.[0-9]+\.[0-9]+)"')
if (-not $match.Success) {
    throw 'Cargo.toml precisa conter uma versão no formato X.Y.Z.'
}
$version = $match.Groups[1].Value
if ($env:GITHUB_REF_TYPE -eq 'tag' -and $env:GITHUB_REF_NAME -ne "v$version") {
    throw "A tag $env:GITHUB_REF_NAME deve ser v$version para corresponder ao Cargo.toml."
}

$dist = Join-Path $root 'dist'
$stage = Join-Path ([IO.Path]::GetTempPath()) ("pulso-" + [guid]::NewGuid().ToString('N'))
$app = Join-Path $stage 'Pulso'
$source = Join-Path $app 'codigo-fonte'
$archive = Join-Path $dist "Pulso-$version-Windows-x64.zip"

New-Item -ItemType Directory -Path $dist, $source -Force | Out-Null
try {
    Copy-Item -LiteralPath (Join-Path $root 'target/release/pulso.exe') -Destination (Join-Path $app 'Pulso.exe')
    foreach ($file in 'Preparar.cmd', 'Preparar.ps1', 'Sensores.ps1', 'Demonstracao.cmd', 'Atualizar.ps1') {
        Copy-Item -LiteralPath (Join-Path $root $file) -Destination $app
    }
    Copy-Item -LiteralPath (Join-Path $root 'README.md') -Destination (Join-Path $app 'LEIA-ME.md')
    foreach ($file in 'Cargo.toml', 'Cargo.lock') {
        Copy-Item -LiteralPath (Join-Path $root $file) -Destination $source
    }
    Copy-Item -LiteralPath (Join-Path $root 'src') -Destination $source -Recurse
    Compress-Archive -LiteralPath $app -DestinationPath $archive -Force
} finally {
    Remove-Item -LiteralPath $stage -Recurse -Force
}
