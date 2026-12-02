param(
    [Parameter(Mandatory=$true)][string]$CurrentVersion,
    [Parameter(Mandatory=$true)][int]$ParentPid,
    [switch]$Demo
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$env:GH_PROMPT_DISABLED = '1'
$env:GH_NO_UPDATE_NOTIFIER = '1'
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

try {
    $parent = Get-Process -Id $ParentPid
    $null = $parent.Handle
    $gh = Get-Command gh.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -eq $gh) {
        throw 'Instale o GitHub CLI, execute gh auth login no Terminal e reabra o Pulso.'
    }

    $response = & $gh.Source api "repos/$repository/releases/latest" 2>$null
    if ($LASTEXITCODE -ne 0) {
        throw 'Acesse o GitHub pelo Terminal com gh auth login. Use a conta que tem acesso ao repositório privado do Pulso.'
    }
    $release = $response | ConvertFrom-Json
    if ($release.draft -or $release.prerelease -or $release.tag_name -cnotmatch '^v([0-9]+\.[0-9]+\.[0-9]+)$') {
        throw 'O GitHub não retornou uma versão estável do Pulso.'
    }
    $version = $Matches[1]
    if ([version]$version -le [version]$CurrentVersion) {
        Send-Result 'current' $CurrentVersion
        return
    }

    $assetName = "Pulso-$version-Windows-x64.zip"
    $asset = @($release.assets | Where-Object { $_.name -ceq $assetName })
    if ($asset.Count -ne 1 -or $asset[0].digest -cnotmatch '^sha256:([a-f0-9]{64})$' -or
        $asset[0].size -le 0 -or $asset[0].size -gt 40MB) {
        throw 'O ZIP da versão está ausente ou não tem um SHA-256 verificável.'
    }
    $digest = $Matches[1]
    $stage = Join-Path $root ('.pulso-update-' + [guid]::NewGuid().ToString('N'))
    $incoming = Join-Path $stage 'incoming'
    $backup = Join-Path $stage 'backup'
    New-Item -ItemType Directory -Path $incoming, $backup | Out-Null
    $archive = Join-Path $stage $assetName
    & $gh.Source release download $release.tag_name --repo $repository --pattern $assetName --output $archive 2>$null
    if ($LASTEXITCODE -ne 0) { throw 'Não foi possível baixar o ZIP do GitHub.' }
    if ((Get-Item -LiteralPath $archive).Length -ne $asset[0].size -or
        (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $digest) {
        throw 'O ZIP baixado não passou na verificação de integridade.'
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
                $relative -cnotmatch '^codigo-fonte/(?:Cargo\.(?:toml|lock)|src/[a-z0-9_]+\.rs)$') { continue }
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

    Send-Result 'ready' $version
    if ([Console]::ReadLine() -cne 'install') { return }
    $closing = $true
    if (-not $parent.WaitForExit(60000)) {
        Show-InstallError 'O Pulso ainda está aberto. Encerre o programa e tente novamente.'
        return
    }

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
