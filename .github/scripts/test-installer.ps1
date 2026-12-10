$ErrorActionPreference = 'Stop'

$setup = Get-Item -Path './dist/Pulso-*-Windows-x64-Setup.exe'
$directory = Join-Path $env:ProgramFiles 'Pulso'
$arguments = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-')
$registry = 'HKLM:\Software\Pulso'
$taskName = 'Pulso - Iniciar como administrador'
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$setupLog = Join-Path $env:RUNNER_TEMP 'pulso-installer-test.log'
$sentinel = Join-Path $directory 'dependencias\preservar.txt'

function Install([string[]]$extra = @()) {
    $logging = '/LOG="' + $setupLog + '"'
    $process = Start-Process -FilePath $setup.FullName -ArgumentList ($arguments + $extra + $logging) -PassThru -Wait
    if ($process.ExitCode -ne 0) { throw "A instalação falhou com código $($process.ExitCode)." }
}

if (Test-Path -LiteralPath $directory) { throw 'A instalação de teste exige uma pasta do Pulso nova.' }
try {
    Install
    $installed = Get-Item -LiteralPath (Join-Path $directory 'Pulso.exe')
    if (Get-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue) {
        throw 'A instalação padrão criou uma tarefa sem que a opção fosse selecionada.'
    }
    foreach ($unused in 'Preparar.cmd', 'Preparar.ps1', 'Demonstracao.cmd', 'codigo-fonte') {
        if (Test-Path -LiteralPath (Join-Path $directory $unused)) {
            throw "O instalador incluiu o arquivo desnecessário $unused."
        }
    }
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
    $programs = [Environment]::GetFolderPath([Environment+SpecialFolder]::CommonPrograms)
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
    Set-Content -LiteralPath (Join-Path $directory 'Demonstracao.cmd') -Value 'arquivo legado'
    if (-not (Test-Path -LiteralPath $runKey)) { New-Item -Path $runKey | Out-Null }
    Set-ItemProperty -LiteralPath $runKey -Name Pulso -Value ('"' + $installed.FullName + '" --tray')
    Install @('/TASKS=elevatedstartup')
    $task = [xml](Export-ScheduledTask -TaskName $taskName -TaskPath '\')
    if ($task.Task.Principals.Principal.RunLevel -ne 'HighestAvailable' -or
        $task.Task.Principals.Principal.LogonType -ne 'InteractiveToken' -or
        -not $task.Task.Triggers.LogonTrigger.UserId -or
        $task.Task.Actions.Exec.Command -ne $installed.FullName -or
        $task.Task.Actions.Exec.Arguments -ne '--tray' -or
        $task.Task.Actions.Exec.WorkingDirectory -ne $directory -or
        (Get-ItemPropertyValue -LiteralPath $registry -Name StartupTask) -ne $installed.FullName -or
        (Get-ItemProperty -LiteralPath $runKey -ErrorAction SilentlyContinue).Pulso -or
        (Test-Path -LiteralPath (Join-Path $directory 'Demonstracao.cmd'))) {
        throw 'A reinstalação não configurou corretamente a tarefa e a migração do início automático.'
    }
    Install
    if ((Get-Content -LiteralPath $sentinel -Raw) -ne 'manter') {
        throw 'A reinstalação não preservou os arquivos existentes.'
    }
    if (-not (Get-ScheduledTask -TaskName $taskName -TaskPath '\' -ErrorAction SilentlyContinue)) {
        throw 'A atualização silenciosa removeu a tarefa existente.'
    }

    $uninstaller = Get-ChildItem -LiteralPath $directory -Filter 'unins*.exe' -File | Select-Object -First 1
    $process = Start-Process -FilePath $uninstaller.FullName -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait -PassThru
    if ($process.ExitCode -ne 0 -or (Test-Path -LiteralPath $installed.FullName) -or
        (Test-Path -LiteralPath $presentMon) -or (Test-Path -LiteralPath $library) -or
        (Test-Path -LiteralPath $shortcut) -or (Get-ItemProperty -LiteralPath $registry -ErrorAction SilentlyContinue).InstallDir) {
        throw 'A desinstalação não removeu os arquivos e registros gerenciados.'
    }
    if ((Get-Content -LiteralPath $sentinel -Raw) -ne 'manter') {
        throw 'A desinstalação removeu um arquivo alheio ao instalador.'
    }
    if ((Get-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue) -or
        (Get-ItemProperty -LiteralPath $registry -ErrorAction SilentlyContinue).StartupTask) {
        throw 'A desinstalação deixou a tarefa de início automático registrada.'
    }
} catch {
    if (Test-Path -LiteralPath $setupLog) { Get-Content -LiteralPath $setupLog -Tail 80 }
    throw
} finally {
    Unregister-ScheduledTask -TaskName $taskName -TaskPath '\' -Confirm:$false -ErrorAction SilentlyContinue
    if ((Get-ItemProperty -LiteralPath $runKey -ErrorAction SilentlyContinue).Pulso) {
        Remove-ItemProperty -LiteralPath $runKey -Name Pulso -ErrorAction SilentlyContinue
    }
    if (Test-Path -LiteralPath $directory) {
        Remove-Item -LiteralPath $directory -Recurse -Force -ErrorAction SilentlyContinue
    }
}
