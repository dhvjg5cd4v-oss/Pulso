$ErrorActionPreference = 'Stop'

$download = Join-Path $env:RUNNER_TEMP 'pulso-inno-7.1.1.exe'
$directory = Join-Path $env:RUNNER_TEMP 'pulso-inno'
$url = 'https://github.com/jrsoftware/issrc/releases/download/is-7_1_1/innosetup-7.1.1-x64.exe'
$digest = '8a5a6711c3766a6e5fb74f280ba0e3551e719ce94538d901fdbd1f8f9920b3f0'
Invoke-WebRequest -Uri $url -OutFile $download
if ((Get-FileHash -LiteralPath $download -Algorithm SHA256).Hash -ne $digest) {
    throw 'O instalador do Inno Setup não passou na verificação SHA-256.'
}
$arguments = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-', ('/DIR="' + $directory + '"'))
$process = Start-Process -FilePath $download -ArgumentList $arguments -Wait -PassThru
$compiler = Join-Path $directory 'ISCC.exe'
if ($process.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $compiler -PathType Leaf)) {
    throw "Não foi possível instalar o Inno Setup. Código de saída $($process.ExitCode)."
}
"PULSO_ISCC=$compiler" | Out-File -FilePath $env:GITHUB_ENV -Encoding utf8 -Append
