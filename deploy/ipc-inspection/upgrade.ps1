# The machine must be in operator hold. Keep the existing account, triggers and working directory.
[CmdletBinding()]
param([switch]$Rollback)
$ErrorActionPreference='Stop'
$base=Split-Path $PSScriptRoot -Parent
$backend='LIBS IPC Inspection'
$desktop='LIBS IPC Inspection UI'
$account=[System.Security.Principal.WindowsIdentity]::GetCurrent().Name
$ps=Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
function Query([string]$command) {
    $pipe=New-Object System.IO.Pipes.NamedPipeClientStream('.', 'libs-production', [System.IO.Pipes.PipeDirection]::InOut)
    try {
        $pipe.Connect(2500)
        $utf=New-Object Text.UTF8Encoding($false)
        $bytes=$utf.GetBytes((@{command=$command;args=@{action='read'}} | ConvertTo-Json -Compress)+"`n")
        $pipe.Write($bytes,0,$bytes.Length)
        $reader=[System.IO.StreamReader]::new($pipe,$utf)
        $read=$reader.ReadLineAsync()
        if (!$read.Wait(6000)){throw 'IPC response timed out'}
        $v=$read.Result | ConvertFrom-Json
        if (!$v.ok){throw "IPC failed: $command"}
        return $v.payload
    } finally {$pipe.Dispose()}
}
function Assert-Idle {
    $m=Query 'measurement_status';$d=Query 'device_diagnostics'
    if ($m.running -ne $false -or $m.stop_confirmation -eq 'unconfirmed' -or
        $d.laser.q_gate_open -ne $false -or $d.laser.work_state -ne 0 -or
        $d.motor.stopped -ne $true -or $d.motor.stop_pending -ne $false) {throw 'Device idle state not confirmed'}
}
function Close-Desktop {
    $name='LIBS IPC close for upgrade'
    $cmd='Get-Process -Name libs-spectrum-ui -ErrorAction SilentlyContinue | ForEach-Object { $null=$_.CloseMainWindow() }'
    $encoded=[Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($cmd))
    $a=New-ScheduledTaskAction -Execute $ps -Argument "-NoProfile -WindowStyle Hidden -EncodedCommand $encoded"
    $interactive=New-ScheduledTaskPrincipal -UserId $account -LogonType Interactive -RunLevel Limited
    $null=Register-ScheduledTask -TaskName $name -Principal $interactive -Action $a
    try {
        Start-ScheduledTask -TaskName $name
        for($i=0;$i -lt 50;$i++){
            Start-Sleep -Milliseconds 300
            if (!(Get-Process -Name libs-spectrum-ui -ErrorAction SilentlyContinue)){return}
        }
        throw 'Qt did not exit normally'
    } finally {Unregister-ScheduledTask -TaskName $name -Confirm:$false}
}
function Wait-BackendExit {
    for ($i=0;$i -lt 100;$i++) {
        if (!(Get-Process -Name businessd -ErrorAction SilentlyContinue)){return}
        Start-Sleep -Milliseconds 300
    }
    throw 'Backend has not exited; no replacement started'
}
$oldBackend=(Get-ScheduledTask -TaskName $backend).Actions[0]
$oldDesktop=(Get-ScheduledTask -TaskName $desktop).Actions[0]
$dest=if ($Rollback) {Join-Path $base 'ipc-inspection-v2'} else {$PSScriptRoot}
$exe=Join-Path $dest 'businessd.exe'
$gui=Join-Path $dest 'start-ui.ps1'
if($oldBackend.Execute -eq $exe){throw 'Version already selected'}
foreach($f in $exe,$gui,"$dest\ui\libs-spectrum-ui.exe","$base\data\inspection.hold","$base\site.json") {
    if(!(Test-Path -LiteralPath $f -PathType Leaf)){throw "Missing file: $f"}
}
function Check-Idle {
    Assert-Idle
    $current=Query 'status'
    if ($current.inspection.active -ne $false) {throw 'Stop inspection in the local UI first'}
    if (!(Test-Path -LiteralPath "$base\data\inspection.hold")){throw 'Operator hold required'}
}
function Set-Launch($serviceAction,$uiAction) {
    $null=Set-ScheduledTask -TaskName $backend -Action $serviceAction
    $null=Set-ScheduledTask -TaskName $desktop -Action $uiAction
    Start-ScheduledTask -TaskName $backend
    for($n=0;$n -lt 20;$n++) {
        Start-Sleep -Milliseconds 700
        try { $s=Query 'status' } catch {continue}
        if($s.inspection.active -ne $false){throw 'Unexpected inspection state'}
        $missing=@('motor','laser','spectrometer','rangefinder','indicator','air_conditioner') | Where-Object {$s.health.$_.configured -and !$s.health.$_.opened}
        if(!$missing) {
            Start-ScheduledTask -TaskName $desktop
            Start-Sleep -Seconds 3
            if(!(Get-Process -Name libs-spectrum-ui -ErrorAction SilentlyContinue)){throw 'UI unavailable'}
            Write-Output ('Backend selected: '+$serviceAction.Execute+' / '+$s.inspection.phase);return
        }
    }
    throw 'Service or devices unavailable'
}
Check-Idle
$a=New-ScheduledTaskAction -Execute $exe -WorkingDirectory $base -Argument $oldBackend.Arguments
$b=New-ScheduledTaskAction -Execute $ps -WorkingDirectory $base -Argument ('-NoProfile -WindowStyle Hidden -ExecutionPolicy RemoteSigned -File "'+$gui+'"')
if(Get-Process -Name libs-spectrum-ui -ErrorAction SilentlyContinue){Close-Desktop}
Check-Idle
$null=Query 'shutdown'
Wait-BackendExit
try {Set-Launch $a $b} catch {
    $failed=$_
    if(Get-Process -Name libs-spectrum-ui -ErrorAction SilentlyContinue){Close-Desktop}
    if(Get-Process -Name businessd -ErrorAction SilentlyContinue){Check-Idle;$null=Query 'shutdown';Wait-BackendExit}
    Set-Launch $oldBackend $oldDesktop
    throw $failed
}
