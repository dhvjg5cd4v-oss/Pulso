$ErrorActionPreference = 'Stop'

$setup = Get-Item -Path './dist/Pulso-*-Windows-x64-Setup.exe'
$directory = Join-Path $env:RUNNER_TEMP ('pulso-test-' + [guid]::NewGuid().ToString('N'))
$arguments = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-', ('/DIR="' + $directory + '"'))
$registry = 'HKCU:\Software\Pulso'
$sentinel = Join-Path $directory 'dependencias\preservar.txt'

function Install {
    $process = Start-Process -FilePath $setup.FullName -ArgumentList $arguments -PassThru -Wait
    if ($process.ExitCode -ne 0) { throw "A instalação falhou com código $($process.ExitCode)." }
}

try {
    Install
    $installed = Get-Item -LiteralPath (Join-Path $directory 'Pulso.exe')
    if ((Get-FileHash $installed.FullName).Hash -ne (Get-FileHash './target/release/pulso.exe').Hash) {
        throw 'O executável instalado difere do compilado.'
    }
    if ((Get-ItemProperty -LiteralPath $registry -Name InstallDir).InstallDir -ne $directory) {
        throw 'O caminho da instalação não foi registrado.'
    }
    $programs = [Environment]::GetFolderPath([Environment+SpecialFolder]::Programs)
    $shortcut = Join-Path $programs 'Pulso.lnk'
    if (-not (Test-Path -LiteralPath $shortcut -PathType Leaf)) {
        throw 'O atalho do menu Iniciar não foi criado.'
    }

    New-Item -ItemType Directory -Path (Split-Path $sentinel) | Out-Null
    Set-Content -LiteralPath $sentinel -Value 'manter' -NoNewline
    Install
    if ((Get-Content -LiteralPath $sentinel -Raw) -ne 'manter') {
        throw 'A reinstalação não preservou os arquivos existentes.'
    }

    $uninstaller = Get-ChildItem -LiteralPath $directory -Filter 'unins*.exe' -File | Select-Object -First 1
    $process = Start-Process -FilePath $uninstaller.FullName -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait -PassThru
    if ($process.ExitCode -ne 0 -or (Test-Path -LiteralPath $installed.FullName) -or
        (Test-Path -LiteralPath $shortcut) -or (Get-ItemPropertyValue -LiteralPath $registry -Name InstallDir -ErrorAction SilentlyContinue)) {
        throw 'A desinstalação não removeu os arquivos e registros gerenciados.'
    }
    if ((Get-Content -LiteralPath $sentinel -Raw) -ne 'manter') {
        throw 'A desinstalação removeu um arquivo alheio ao instalador.'
    }
} finally {
    if (Test-Path -LiteralPath $directory) {
        Remove-Item -LiteralPath $directory -Recurse -Force -ErrorAction SilentlyContinue
    }
}
