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
    $manifestTool = Get-ChildItem -Path (Join-Path ${env:ProgramFiles(x86)} 'Windows Kits/10/bin/*/x64/mt.exe') -File |
        Sort-Object FullName -Descending | Select-Object -First 1
    $manifestPath = Join-Path $directory 'pulso-test.manifest'
    & $manifestTool.FullName -nologo "-inputresource:$($installed.FullName);#1" "-out:$manifestPath"
    if ($LASTEXITCODE -ne 0) { throw 'O executável instalado não tem um manifesto válido.' }
    $manifest = [xml](Get-Content -LiteralPath $manifestPath -Raw)
    $executionLevel = $manifest.SelectSingleNode('//*[local-name()="requestedExecutionLevel"]')
    if ($executionLevel.level -ne 'asInvoker' -or $executionLevel.uiAccess -ne 'false') {
        throw 'O Pulso deve abrir com as permissões do usuário.'
    }
    Remove-Item -LiteralPath $manifestPath
    if ((Get-ItemProperty -LiteralPath $registry -Name InstallDir).InstallDir -ne $directory) {
        throw 'O caminho da instalação não foi registrado.'
    }
    $programs = [Environment]::GetFolderPath([Environment+SpecialFolder]::Programs)
    $shortcut = Join-Path $programs 'Pulso.lnk'
    if (-not (Test-Path -LiteralPath $shortcut -PathType Leaf)) {
        throw 'O atalho do menu Iniciar não foi criado.'
    }

    $dependencies = Join-Path $directory 'dependencias'
    $presentMon = Join-Path $dependencies 'PresentMon.exe'
    $library = Join-Path $dependencies 'LibreHardwareMonitor/LibreHardwareMonitorLib.dll'
    if ((Get-FileHash -LiteralPath $presentMon).Hash -ne 'b2a706bc6ad475749e3b7e3409263aa1e6906d45bdcf993f6dbc0f660188f1af' -or
        -not (Test-Path -LiteralPath (Join-Path $directory 'licencas/Fontes.md') -PathType Leaf)) {
        throw 'A instalação deve incluir o PresentMon original e as licenças.'
    }
    $env:PULSO_TEST_LIBRARY = $library
    $desktopPowerShell = Join-Path $env:SystemRoot 'System32/WindowsPowerShell/v1.0/powershell.exe'
    $loadLibrary = @'
$ErrorActionPreference = 'Stop'
[void][Reflection.Assembly]::LoadFrom($env:PULSO_TEST_LIBRARY)
[void][LibreHardwareMonitor.Hardware.Computer]::new()
'@
    $encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($loadLibrary))
    & $desktopPowerShell -NoProfile -NonInteractive -EncodedCommand $encoded
    if ($LASTEXITCODE -ne 0) {
        throw 'A biblioteca de sensores não pôde ser carregada na instalação limpa.'
    }

    New-Item -ItemType Directory -Path (Split-Path $sentinel) -Force | Out-Null
    Set-Content -LiteralPath $sentinel -Value 'manter' -NoNewline
    Install
    if ((Get-Content -LiteralPath $sentinel -Raw) -ne 'manter') {
        throw 'A reinstalação não preservou os arquivos existentes.'
    }

    $uninstaller = Get-ChildItem -LiteralPath $directory -Filter 'unins*.exe' -File | Select-Object -First 1
    $process = Start-Process -FilePath $uninstaller.FullName -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait -PassThru
    if ($process.ExitCode -ne 0 -or (Test-Path -LiteralPath $installed.FullName) -or
        (Test-Path -LiteralPath $presentMon) -or (Test-Path -LiteralPath $library) -or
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
