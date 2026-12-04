param(
    [string]$Destination = (Join-Path $PSScriptRoot 'dependencias'),
    [switch]$Package
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$destino = $Destination
$presentMon = Join-Path $destino 'PresentMon.exe'
$hardware = Join-Path $destino 'LibreHardwareMonitor'
$presentMonHash = 'b2a706bc6ad475749e3b7e3409263aa1e6906d45bdcf993f6dbc0f660188f1af'
$hardwareHash = '086d9f1b5a99e643edc2cfaaac16051685b551e4c5ac0b32a57c58c0e529c001'
$hardwareFiles = @(
    'LibreHardwareMonitorLib.dll', 'BlackSharp.Core.dll', 'DiskInfoToolkit.dll',
    'HidSharp.dll', 'RAMSPDToolkit-NDD.dll', 'System.Buffers.dll',
    'System.Memory.dll', 'System.Numerics.Vectors.dll', 'System.Runtime.CompilerServices.Unsafe.dll'
)

function Download-Verified([string]$url, [string]$file, [string]$expected) {
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $file
    if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $expected) {
        throw "O SHA-256 de $(Split-Path -Leaf $file) esta diferente do publicado."
    }
}

New-Item -ItemType Directory -Path $destino -Force | Out-Null
$stage = Join-Path $destino ([Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $stage | Out-Null

try {
    if ($Package -or -not (Test-Path -LiteralPath $presentMon -PathType Leaf) -or
        (Get-FileHash -LiteralPath $presentMon -Algorithm SHA256).Hash -ne $presentMonHash) {
        Write-Host 'Baixando Intel PresentMon 2.6.0...'
        $presentMonStage = Join-Path $stage 'PresentMon.exe'
        Download-Verified 'https://github.com/GameTechDev/PresentMon/releases/download/v2.6.0/PresentMon-2.6.0-x64.exe' $presentMonStage $presentMonHash
        Move-Item -LiteralPath $presentMonStage -Destination $presentMon -Force
    }

    $missing = $hardwareFiles | Where-Object { -not (Test-Path -LiteralPath (Join-Path $hardware $_) -PathType Leaf) }
    if ($Package -or $missing) {
        Write-Host 'Baixando LibreHardwareMonitor 0.9.6...'
        $archive = Join-Path $stage 'LibreHardwareMonitor.zip'
        Download-Verified 'https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/releases/download/v0.9.6/LibreHardwareMonitor.zip' $archive $hardwareHash
        $files = Join-Path $stage 'hardware'
        Expand-Archive -LiteralPath $archive -DestinationPath $files
        foreach ($file in $hardwareFiles) {
            if (-not (Test-Path -LiteralPath (Join-Path $files $file) -PathType Leaf)) {
                throw "Biblioteca não encontrada no pacote oficial: $file"
            }
        }
        New-Item -ItemType Directory -Path $hardware -Force | Out-Null
        foreach ($file in $hardwareFiles) {
            Copy-Item -LiteralPath (Join-Path $files $file) -Destination $hardware -Force
        }
    }

    if (-not $Package) {
        Write-Host ''
        Write-Host 'Pronto. Abra Pulso.exe e siga as instrucoes na tela.'
    }
} finally {
    Remove-Item -LiteralPath $stage -Recurse -Force
}
