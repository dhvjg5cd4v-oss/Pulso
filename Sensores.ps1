param([Parameter(Mandatory=$true)][string]$Library, [int]$GameProcessId = 0, [string]$GpuId = "", [switch]$ReadCooler)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$culture = [Globalization.CultureInfo]::InvariantCulture
$assembly = [Reflection.Assembly]::LoadFrom($Library)
$computer = [LibreHardwareMonitor.Hardware.Computer]::new()
$computer.IsCpuEnabled = $true
$computer.IsGpuEnabled = $true
$pawnInstalled = [LibreHardwareMonitor.PawnIo.PawnIo]::IsInstalled
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = [Security.Principal.WindowsPrincipal]::new($identity)
$elevated = $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)

function Read-Sensor($sensors, $type, $names, [switch]$Positive, [switch]$Highest, [switch]$WithSensor) {
    $highestValue = $null
    foreach ($name in $names) {
        foreach ($sensor in $sensors) {
            if ($sensor.SensorType.ToString() -eq $type -and
                $sensor.Name -like $name -and $null -ne $sensor.Value) {
                $value = [double]$sensor.Value
                if (-not [double]::IsNaN($value) -and -not [double]::IsInfinity($value) -and $value -ge 0 -and (-not $Positive -or $value -gt 0)) {
                    if (-not $Highest) {
                        if ($WithSensor) { return $sensor }
                        return $value
                    }
                    if ($null -eq $highestValue -or $value -gt $highestValue) { $highestValue = $value }
                }
            }
        }
    }
    return $highestValue
}

function Format-Sensor($value) {
    if ($null -ne $value) { return $value.ToString('0.###', $culture) }
    return '-'
}

function Read-ThermalLimit($sensor) {
    if ($null -eq $sensor) { return $null }
    $tjmax = $sensor.Parameters | Where-Object { $_.Name -match '^TjMax\b' } | Select-Object -First 1
    foreach ($limit in @($tjmax.Value, $sensor.CriticalHighLimit, $sensor.HighLimit)) {
        if ($null -ne $limit -and $limit -ge 40 -and $limit -le 150) { return [double]$limit }
    }
    return $null
}

function Get-NvidiaThermalLimits($devices) {
    $limits = @{}
    $nvidia = @($devices | Where-Object { $_.HardwareType.ToString() -eq 'GpuNvidia' })
    if ($nvidia.Count -eq 0) { return $limits }
    try {
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class PulsoThermal {
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr GetModuleHandle(string name);
    [DllImport("kernel32.dll", ExactSpelling = true)]
    private static extern IntPtr GetProcAddress(IntPtr module, string name);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate int GetThreshold(IntPtr device, uint type, out uint value);

    public static double? Read(IntPtr device, uint type) {
        IntPtr module = GetModuleHandle("nvml.dll");
        if (module == IntPtr.Zero || device == IntPtr.Zero) return null;
        IntPtr function = GetProcAddress(module, "nvmlDeviceGetTemperatureThreshold");
        if (function == IntPtr.Zero) return null;
        var read = (GetThreshold)Marshal.GetDelegateForFunctionPointer(function, typeof(GetThreshold));
        uint limit;
        if (read(device, type, out limit) != 0 || limit < 40 || limit > 150) return null;
        return (double)limit;
    }
}
'@
        foreach ($device in $nvidia) {
            # Use the exact NVML adapter already opened by the bundled LibreHardwareMonitor.
            $field = $device.GetType().GetField('_nvmlDevice', [Reflection.BindingFlags]'Instance,NonPublic')
            if ($null -eq $field) { continue }
            $handle = $field.GetValue($device)
            if ($null -eq $handle) { continue }
            $limits[[string]$device.Identifier] = @{
                Core = [PulsoThermal]::Read($handle.Handle, 3) # NVML GPU_MAX
                Memory = [PulsoThermal]::Read($handle.Handle, 4) # NVML MEM_MAX
            }
        }
    } catch {
        # A driver or board without thresholds can still provide temperatures.
    }
    return $limits
}

function Read-CoolerFans($devices) {
    foreach ($device in $devices) {
        try { $device.Update() } catch { continue }
        foreach ($sensor in $device.Sensors) {
            if ($sensor.SensorType.ToString() -ne 'Fan' -or $sensor.Name -match 'pump|bomba') { continue }
            $rpm = $null
            if ($null -ne $sensor.Value) {
                $value = [double]$sensor.Value
                if (-not [double]::IsNaN($value) -and -not [double]::IsInfinity($value) -and $value -ge 0) {
                    $rpm = $value
                }
            }
            $id = [string]$sensor.Identifier
            if (-not $id -or $id -match '[\r\n|]') { continue }
            [pscustomobject]@{
                Id = $id
                Label = "$($sensor.Name) - $($device.Name)" -replace '[\r\n|]', ' '
                Rpm = $rpm
                Radiator = $sensor.Name -match 'radiat(?:or|eur)|rad[ _-]?fan' -or
                    ($device.Name -like '*Kraken*' -and $sensor.Name -in @('Fan', 'Fans'))
            }
        }
    }
}

function Get-GpuBindings($devices) {
    $bindings = @{}
    if ($devices.Count -lt 2 -or $GameProcessId -le 0 -or $GpuId) { return $bindings }
    try {
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class PulsoAdapter {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct Open {
        [MarshalAs(UnmanagedType.LPWStr)] public string Device;
        public uint Handle, Low, High;
    }

    [DllImport("gdi32.dll")]
    private static extern int D3DKMTOpenAdapterFromDeviceName(ref Open adapter);

    [DllImport("gdi32.dll")]
    private static extern int D3DKMTCloseAdapter(ref uint handle);

    public static string Luid(string path) {
        Open adapter = new Open { Device = path };
        if (D3DKMTOpenAdapterFromDeviceName(ref adapter) != 0) return null;
        D3DKMTCloseAdapter(ref adapter.Handle);
        return String.Format("0x{0:x8}_0x{1:x8}", adapter.High, adapter.Low);
    }
}
'@
        $display = $assembly.GetType('LibreHardwareMonitor.Hardware.D3DDisplayDevice', $true)
        $enumerate = $display.GetMethod('GetDeviceIdentifiers')
        $actual = $display.GetMethod('GetActualDeviceIdentifier')
        $paths = @($enumerate.Invoke($null, $null))
        foreach ($device in $devices) {
            $id = [string]$device.DeviceId
            if (-not $id) { continue }
            $candidates = @($paths | Where-Object {
                $pathId = [string]$actual.Invoke($null, @($_))
                ($pathId -eq $id) -or
                    ($id -like 'PCI\*' -and
                        ($pathId.IndexOf($id, [StringComparison]::OrdinalIgnoreCase) -ge 0 -or
                         ($pathId -and $id.IndexOf($pathId, [StringComparison]::OrdinalIgnoreCase) -ge 0))) -or
                    ($id -match '^0x([a-f0-9]{4})$' -and $pathId -match "VEN_8086&DEV_$($Matches[1])(?:&|\\)")
            })
            if ($candidates.Count -eq 1) {
                $luid = [PulsoAdapter]::Luid($candidates[0])
                if ($luid -and -not $bindings.ContainsKey($luid)) {
                    $bindings[$luid] = [string]$device.Identifier
                }
            }
        }
    } catch {
        # Keep manual and activity-based selection available.
    }
    return $bindings
}

function Get-GameGpu($bindings) {
    if ($bindings.Count -eq 0) { return $null }
    $engines = Get-CimInstance -ClassName Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine -Filter "Name LIKE 'pid_${GameProcessId}_%'" -OperationTimeoutSec 2 -ErrorAction Stop
    $best3D = 0.0
    $bestCompute = 0.0
    $renderGpu = $null
    $computeGpu = $null
    foreach ($engine in $engines) {
        if ($engine.Name -notmatch "^pid_${GameProcessId}_luid_(0x[0-9a-f]{8}_0x[0-9a-f]{8})_.*_engtype_(3D|Compute.*)$") { continue }
        $gpu = $bindings[$Matches[1]]
        if (-not $gpu) { continue }
        $usage = [double]$engine.UtilizationPercentage
        if ($Matches[2] -eq '3D' -and $usage -gt $best3D) {
            $best3D = $usage
            $renderGpu = $gpu
        } elseif ($Matches[2] -ne '3D' -and $usage -gt $bestCompute) {
            $bestCompute = $usage
            $computeGpu = $gpu
        }
    }
    if ($renderGpu) { return $renderGpu }
    return $computeGpu
}

try {
    $computer.Open()
    $coolerDevices = @()
    if ($ReadCooler) {
        try { $computer.IsMotherboardEnabled = $true } catch { }
        try { $computer.IsControllerEnabled = $true } catch { }
        $coolerDevices = @(foreach ($device in $computer.Hardware) {
            switch ($device.HardwareType.ToString()) {
                'Motherboard' { $device.SubHardware }
                'Cooler' { $device }
            }
        })
    }
    $devices = @($computer.Hardware | Where-Object { $_.HardwareType.ToString() -like 'Gpu*' })
    $bindings = Get-GpuBindings $devices
    $gpuLimits = Get-NvidiaThermalLimits $devices
    $gameGpu = $null
    $nextGpuQuery = [DateTime]::MinValue
    while ($true) {
        if ($bindings.Count -gt 0 -and [DateTime]::UtcNow -ge $nextGpuQuery) {
            try {
                $identified = Get-GameGpu $bindings
                if ($identified) { $gameGpu = $identified }
            } catch {
                $bindings.Clear()
                $gameGpu = $null
            }
            $nextGpuQuery = [DateTime]::UtcNow.AddSeconds(2)
        }
        $cpuPower = $null
        $cpuTemperature = $null
        $cpuThermalLimit = $null
        $cpuClock = $null
        $bestGpu = $null
        $gpus = @{}
        $choices = @()
        foreach ($device in $computer.Hardware) {
            $kind = $device.HardwareType.ToString()
            if ($kind -ne 'Cpu' -and $kind -notlike 'Gpu*') { continue }
            try { $device.Update() } catch { continue }
            $sensors = $device.Sensors
            if ($kind -eq 'Cpu') {
                $watts = Read-Sensor $sensors 'Power' @('CPU Package', 'Package', 'CPU Package Power', 'CPU PPT') -Positive
                if ($null -ne $watts) { $cpuPower += $watts }
                $temperature = Read-Sensor $sensors 'Temperature' @('CPU Package', 'Core (Tctl/Tdie)', 'Core (Tdie)', 'Core (Tctl)', 'CPU Core', 'Core Max', 'Core Average', 'CPU CCD*') -Positive -WithSensor
                if ($null -ne $temperature -and ($null -eq $cpuTemperature -or $temperature.Value -gt $cpuTemperature)) {
                    $cpuTemperature = [double]$temperature.Value
                    $cpuThermalLimit = Read-ThermalLimit $temperature
                }
                $cores = @($sensors | Where-Object { $_.Name -match '^(?:(?:CPU )?Core|[PE]-Core)(?: #[0-9]+)?$' })
                $clock = Read-Sensor $cores 'Clock' @('*') -Positive -Highest
                if ($null -ne $clock -and ($null -eq $cpuClock -or $clock -gt $cpuClock)) { $cpuClock = $clock }
            } elseif ($kind -like 'Gpu*') {
                $load = Read-Sensor $sensors 'Load' @('GPU Core', 'D3D 3D', 'D3D 3D *')
                $score = if ($null -eq $load) { -1 } else { $load }
                $id = [string]$device.Identifier
                $label = $device.Name -replace '[\r\n|]', ' '
                $hardwareKey = "$id $($device.DeviceId)" -replace '[\r\n|\t]', ' '
                $gpu = @{ Id = $id; Key = $hardwareKey; Name = $label; Score = $score; Load = $load; Sensors = $sensors }
                $gpus[$id] = $gpu
                $choices += @($id, $label)
                if ($null -eq $bestGpu -or $score -gt $bestGpu.Score) { $bestGpu = $gpu }
            }
        }
        $source = 'activity'
        if ($GpuId -and $gpus.ContainsKey($GpuId)) {
            $bestGpu = $gpus[$GpuId]
            $source = 'manual'
        } elseif ($gameGpu -and $gpus.ContainsKey($gameGpu)) {
            $bestGpu = $gpus[$gameGpu]
            $source = 'game'
        }
        $name = if ($null -eq $bestGpu) { '' } else { $bestGpu.Name }
        $sensors = $bestGpu.Sensors
        $power = Read-Sensor $sensors 'Power' @('GPU Total Board Power', 'GPU Board Power', 'GPU Power', 'GPU Package', 'GPU PPT')
        $temperature = Read-Sensor $sensors 'Temperature' @('GPU Core', 'GPU Temperature', 'GPU Package') -Positive -WithSensor
        $memory = Read-Sensor $sensors 'SmallData' @('GPU Memory Used', 'D3D Dedicated Memory Used')
        $memoryTotal = Read-Sensor $sensors 'SmallData' @('GPU Memory Total', 'D3D Dedicated Memory Total') -Positive
        $hotspot = Read-Sensor $sensors 'Temperature' @('GPU Hot Spot', 'GPU Hotspot', 'GPU Junction') -Positive -WithSensor
        $memoryTemperature = Read-Sensor $sensors 'Temperature' @('GPU Memory Junction', 'GPU Memory') -Positive -WithSensor
        $gpuThermal = if ($bestGpu) { $gpuLimits[$bestGpu.Id] }
        $coreLimit = Read-ThermalLimit $temperature
        if ($null -eq $coreLimit) { $coreLimit = $gpuThermal.Core }
        $memoryLimit = Read-ThermalLimit $memoryTemperature
        if ($null -eq $memoryLimit) { $memoryLimit = $gpuThermal.Memory }
        $coreClock = Read-Sensor $sensors 'Clock' @('GPU Core')
        $memoryClock = Read-Sensor $sensors 'Clock' @('GPU Memory')
        $fanRpm = Read-Sensor $sensors 'Fan' @('*') -Highest
        $fans = @(Read-CoolerFans $coolerDevices)
        $radiator = $fans | Where-Object { $_.Radiator -and $null -ne $_.Rpm } | Select-Object -First 1
        $fanFields = @(foreach ($fan in $fans) { $fan.Id; $fan.Label; Format-Sensor $fan.Rpm })
        $cpuState = if ($null -ne $cpuPower) { 'ready' }
            elseif (-not $pawnInstalled) { 'driver' }
            elseif (-not $elevated) { 'admin' }
            else { 'unsupported' }
        $message = @('PULSO5', (Format-Sensor $cpuPower), (Format-Sensor $bestGpu.Load),
            (Format-Sensor $power), (Format-Sensor $memory), $name, $cpuState, (Format-Sensor $memoryTotal), $source,
            (Format-Sensor $cpuTemperature), (Format-Sensor $temperature.Value), (Format-Sensor $hotspot.Value),
            (Format-Sensor $memoryTemperature.Value), (Format-Sensor $coreClock), (Format-Sensor $memoryClock),
            (Format-Sensor $fanRpm), (Format-Sensor $cpuClock), [string]$radiator.Id,
            (Format-Sensor $cpuThermalLimit), (Format-Sensor $coreLimit), (Format-Sensor (Read-ThermalLimit $hotspot)),
            (Format-Sensor $memoryLimit), [string]$bestGpu.Key, [int]($choices.Count / 2)) + $choices + $fanFields
        [Console]::WriteLine(($message -join '|'))
        Start-Sleep -Milliseconds 1000
    }
} finally {
    $computer.Close()
}
