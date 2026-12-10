param(
    [Parameter(Mandatory=$true)][string]$CurrentVersion,
    [Parameter(Mandatory=$true)][int]$ParentPid,
    [switch]$Demo,
    [switch]$CheckOnly
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
$repository = 'dhvjg5cd4v-oss/Pulso'
$root = $PSScriptRoot
$stage = $null
$closing = $false
$preserveBackup = $false

function Send-Result([string]$kind, [string]$detail) {
    [Console]::WriteLine("PULSO|$kind|" + ($detail -replace '[\r\n]+', ' '))
    [Console]::Out.Flush()
}

function Start-Pulso {
    $options = @{ FilePath = (Join-Path $root 'Pulso.exe'); WorkingDirectory = $root }
    if ($Demo) { $options.ArgumentList = '--demo' }
    Start-Process @options
}

function Show-InstallError([string]$detail) {
    Add-Type -AssemblyName System.Windows.Forms
    [void][Windows.Forms.MessageBox]::Show($detail, 'Atualização do Pulso')
}

function Wait-ForUpdateConsent([string]$version, [Diagnostics.Process]$parent) {
    Send-Result 'ready' $version
    if ([Console]::ReadLine() -cne 'install') { return $false }
    $script:closing = $true
    if (-not $parent.WaitForExit(60000)) {
        Show-InstallError 'O Pulso ainda está aberto. Encerre o programa e tente novamente.'
        return $false
    }
    return $true
}

function Get-InstalledDirectory {
    if ($env:OS -ne 'Windows_NT') { return $null }
    foreach ($key in 'HKLM:\Software\Pulso', 'HKCU:\Software\Pulso') {
        $directory = Get-ItemPropertyValue -LiteralPath $key -Name InstallDir -ErrorAction SilentlyContinue
        if ($directory -and [IO.Path]::GetFullPath($directory).TrimEnd('\') -eq [IO.Path]::GetFullPath($root).TrimEnd('\')) {
            return $directory
        }
    }
}

try {
    if (-not $CheckOnly) {
        $parent = Get-Process -Id $ParentPid
        $null = $parent.Handle
    }
    try {
        $release = Invoke-RestMethod -UseBasicParsing -TimeoutSec 20 -Uri "https://api.github.com/repos/$repository/releases/latest" -Headers @{
            Accept = 'application/vnd.github+json'
            'User-Agent' = 'Pulso'
        }
    } catch {
        throw "Não foi possível consultar as versões no GitHub. $($_.Exception.Message)"
    }
    if ($release.draft -or $release.prerelease -or $release.tag_name -cnotmatch '^v([0-9]+\.[0-9]+\.[0-9]+)$') {
        throw 'O GitHub não retornou uma versão estável do Pulso.'
    }
    $version = $Matches[1]
    if ([version]$version -le [version]$CurrentVersion) {
        Send-Result 'current' $CurrentVersion
        return
    }

    $installedDirectory = Get-InstalledDirectory
    $installed = $installedDirectory -and [IO.Path]::GetFullPath($installedDirectory).TrimEnd('\') -eq
        [IO.Path]::GetFullPath($root).TrimEnd('\')
    $assetName = if ($installed) { "Pulso-$version-Windows-x64-Setup.exe" } else { "Pulso-$version-Windows-x64.zip" }
    $asset = @($release.assets | Where-Object { $_.name -ceq $assetName })
    if ($asset.Count -ne 1 -or $asset[0].digest -cnotmatch '^sha256:([a-f0-9]{64})$' -or
        $asset[0].size -le 0 -or $asset[0].size -gt 40MB) {
        throw 'O pacote da versão está ausente ou não tem um SHA-256 verificável.'
    }
    if ($CheckOnly) {
        Send-Result 'available' $version
        return
    }
    $digest = $Matches[1]
    $elevate = $installed -and $env:OS -eq 'Windows_NT' -and
        -not ([Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
    $stageParent = if ($elevate) { [IO.Path]::GetTempPath() } else { $root }
    $stage = Join-Path $stageParent ('.pulso-update-' + [guid]::NewGuid().ToString('N'))
    $incoming = Join-Path $stage 'incoming'
    $backup = Join-Path $stage 'backup'
    New-Item -ItemType Directory -Path $incoming, $backup | Out-Null
    $archive = Join-Path $stage $assetName
    try {
        Invoke-WebRequest -UseBasicParsing -TimeoutSec 90 -Uri "https://github.com/$repository/releases/download/v$version/$assetName" -OutFile $archive
    } catch {
        throw "Não foi possível baixar o pacote do GitHub. $($_.Exception.Message)"
    }
    if ((Get-Item -LiteralPath $archive).Length -ne $asset[0].size -or
        (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $digest) {
        throw 'O pacote baixado não passou na verificação de integridade.'
    }

    if ($installed) {
        if (-not (Wait-ForUpdateConsent $version $parent)) { return }
        $protectedDownload = $null
        try {
            $arguments = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-', ('/DIR="' + $root + '"'))
            $options = @{ FilePath = $archive; ArgumentList = $arguments; Wait = $true; PassThru = $true }
            if ($elevate) {
                $protectedDownload = [IO.File]::Open($archive, 'Open', 'Read', 'Read')
                if ((Get-FileHash -InputStream $protectedDownload -Algorithm SHA256).Hash -ne $digest) {
                    throw 'O instalador baixado foi alterado antes da atualização.'
                }
                $options.Verb = 'RunAs'
            }
            $process = Start-Process @options
            if ($process.ExitCode -ne 0) { throw "O instalador encerrou com código $($process.ExitCode)." }
        } finally {
            if ($protectedDownload) { $protectedDownload.Dispose() }
            Start-Pulso
        }
        return
    }

    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $required = @('Pulso.exe', 'Preparar.cmd', 'Preparar.ps1', 'Sensores.ps1', 'Demonstracao.cmd', 'LEIA-ME.md', 'Atualizar.ps1')
    $files = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    $zip = [IO.Compression.ZipFile]::OpenRead($archive)
    $totalBytes = 0L
    try {
        foreach ($entry in $zip.Entries) {
            if ($entry.FullName -cnotmatch '^Pulso/(.+)$') { continue }
            $relative = $Matches[1]
            if ($relative -cnotin $required -and
                $relative -cnotmatch '^codigo-fonte/(?:Cargo\.(?:toml|lock)|src/[a-z0-9_]+\.rs)$' -and
                $relative -cnotmatch '^dependencias/(?:PresentMon\.exe|LibreHardwareMonitor/[a-zA-Z0-9.\-]+\.dll)$' -and
                $relative -cnotmatch '^licencas/[a-zA-Z0-9.\-]+\.(?:txt|md)$') { continue }
            $totalBytes += $entry.Length
            if ($totalBytes -gt 40MB -or -not $files.Add($relative)) { throw 'Estrutura inválida no ZIP do Pulso.' }
            $stagedFile = Join-Path $incoming $relative
            [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($stagedFile))
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $stagedFile)
        }
    } finally {
        $zip.Dispose()
    }
    foreach ($file in $required) {
        if (-not $files.Contains($file)) { throw "Arquivo ausente no ZIP: $file." }
    }

    if (-not (Wait-ForUpdateConsent $version $parent)) { return }

    $changed = [Collections.Generic.List[string]]::new()
    try {
        foreach ($file in $files) {
            $destination = Join-Path $root $file
            $stagedFile = Join-Path $incoming $file
            $oldFile = Join-Path $backup $file
            [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($destination))
            if ([IO.File]::Exists($destination)) {
                [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($oldFile))
                [IO.File]::Replace($stagedFile, $destination, $oldFile)
            } else {
                [IO.File]::Move($stagedFile, $destination)
            }
            $changed.Add($file)
        }
        Start-Pulso
    } catch {
        for ($index = $changed.Count - 1; $index -ge 0; $index--) {
            $file = $changed[$index]
            $destination = Join-Path $root $file
            $oldFile = Join-Path $backup $file
            try {
                if ([IO.File]::Exists($oldFile)) {
                    [IO.File]::Replace($oldFile, $destination, [NullString]::Value)
                } else {
                    [IO.File]::Delete($destination)
                }
            } catch {
                $preserveBackup = $true
            }
        }
        if ($preserveBackup) {
            throw "A restauração ficou incompleta. A cópia dos arquivos originais está em $backup."
        }
        Start-Pulso
        throw 'A atualização falhou. Os arquivos da versão anterior foram restaurados.'
    }
} catch {
    $detail = $_.Exception.Message
    if ($closing) { Show-InstallError $detail } else { Send-Result 'error' $detail }
} finally {
    if ($stage -and -not $preserveBackup -and (Test-Path -LiteralPath $stage)) {
        Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    }
}
