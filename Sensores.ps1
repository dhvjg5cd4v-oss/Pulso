param([Parameter(Mandatory=$true)][string]$Library)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$culture = [Globalization.CultureInfo]::InvariantCulture
[void][Reflection.Assembly]::LoadFrom($Library)
$computer = [LibreHardwareMonitor.Hardware.Computer]::new()
$computer.IsCpuEnabled = $true
$computer.IsGpuEnabled = $true
$pawnInstalled = [LibreHardwareMonitor.PawnIo.PawnIo]::IsInstalled
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = [Security.Principal.WindowsPrincipal]::new($identity)
$elevated = $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)

function Read-Sensor($hardware, $type, $names, [switch]$Positive) {
    foreach ($name in $names) {
        foreach ($sensor in $hardware.Sensors) {
            if ($sensor.SensorType.ToString() -eq $type -and
                $sensor.Name -like $name -and $null -ne $sensor.Value) {
                $value = [double]$sensor.Value
                if (-not [double]::IsNaN($value) -and -not [double]::IsInfinity($value) -and $value -ge 0 -and (-not $Positive -or $value -gt 0)) {
                    return $value
                }
            }
        }
    }
    return $null
}

function Format-Sensor($value) {
    if ($null -ne $value) { return $value.ToString('0.###', $culture) }
    return '-'
}

try {
    $computer.Open()
    while ($true) {
        $cpuPower = $null
        $bestGpu = $null
        foreach ($device in $computer.Hardware) {
            try { $device.Update() } catch { continue }
            $kind = $device.HardwareType.ToString()
            if ($kind -eq 'Cpu') {
                $watts = Read-Sensor $device 'Power' @('CPU Package', 'Package', 'CPU Package Power', 'CPU PPT') -Positive
                if ($null -ne $watts) { $cpuPower += $watts }
            } elseif ($kind -like 'Gpu*') {
                $load = Read-Sensor $device 'Load' @('GPU Core', 'D3D 3D', 'D3D 3D *')
                $power = Read-Sensor $device 'Power' @('GPU Total Board Power', 'GPU Board Power', 'GPU Power', 'GPU Package', 'GPU PPT')
                $memory = Read-Sensor $device 'SmallData' @('GPU Memory Used', 'D3D Dedicated Memory Used')
                $memoryTotal = Read-Sensor $device 'SmallData' @('GPU Memory Total', 'D3D Dedicated Memory Total') -Positive
                $score = if ($null -eq $load) { -1 } else { $load }
                if ($null -eq $bestGpu -or $score -gt $bestGpu.Score) {
                    $bestGpu = @{ Name = $device.Name; Score = $score; Load = $load; Power = $power; Memory = $memory; MemoryTotal = $memoryTotal }
                }
            }
        }
        $name = if ($null -eq $bestGpu) { '' } else { $bestGpu.Name -replace '[\r\n|]', ' ' }
        $cpuState = if ($null -ne $cpuPower) { 'ready' }
            elseif (-not $pawnInstalled) { 'driver' }
            elseif (-not $elevated) { 'admin' }
            else { 'unsupported' }
        $message = @('PULSO', (Format-Sensor $cpuPower), (Format-Sensor $bestGpu.Load),
            (Format-Sensor $bestGpu.Power), (Format-Sensor $bestGpu.Memory), $name, $cpuState, (Format-Sensor $bestGpu.MemoryTotal))
        [Console]::WriteLine(($message -join '|'))
        Start-Sleep -Milliseconds 1000
    }
} finally {
    $computer.Close()
}
