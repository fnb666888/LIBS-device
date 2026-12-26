# Run as the instrument's existing Windows account, elevated, after staging the two binaries.
# This installer does not stop an active acquisition or replace site.json.
[CmdletBinding()]
param([string]$OriginalTask='LIBS-DX Instrument Session', [switch]$Rollback)
$ErrorActionPreference='Stop'
$base=Split-Path $PSScriptRoot -Parent
$exe=Join-Path $PSScriptRoot 'businessd.exe'
$gui=Join-Path $PSScriptRoot 'start-ui.ps1'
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
function Restore-Session {
    foreach ($t in $desktop,$backend){
        if(Get-ScheduledTask -TaskName $t -ErrorAction SilentlyContinue){$null=Disable-ScheduledTask -TaskName $t}
    }
    if(Get-Process -Name libs-spectrum-ui -ErrorAction SilentlyContinue){Close-Desktop}
    if(Get-Process -Name businessd -ErrorAction SilentlyContinue){$null=Query 'shutdown';Wait-BackendExit}
    $null=Enable-ScheduledTask -TaskName $OriginalTask
    Start-ScheduledTask -TaskName $OriginalTask
}
Assert-Idle
if($Rollback){Restore-Session;return}
foreach($f in $exe,$gui,"$PSScriptRoot\ui\libs-spectrum-ui.exe","$PSScriptRoot\ui\platforms\qwindows.dll","$base\site.json") {
    if(!(Test-Path -LiteralPath $f -PathType Leaf)){throw "Missing file: $f"}
}
if((Get-Process -Name businessd).Path -ne (Join-Path $base 'businessd.exe')){throw 'Unexpected active backend; check previous deployment'}
$settings=New-ScheduledTaskSettingsSet -MultipleInstances IgnoreNew -StartWhenAvailable -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1)
$principal=New-ScheduledTaskPrincipal -UserId $account -LogonType S4U -RunLevel Limited
$interactive=New-ScheduledTaskPrincipal -UserId $account -LogonType Interactive -RunLevel Limited
$a=New-ScheduledTaskAction -Execute $exe -WorkingDirectory $base -Argument '--config .\site.json --data-dir .\data --pipe \\.\pipe\libs-production'
$b=New-ScheduledTaskAction -Execute $ps -WorkingDirectory $base -Argument ('-NoProfile -WindowStyle Hidden -ExecutionPolicy RemoteSigned -File "'+$gui+'"')
$cfg=Join-Path $base 'data\inspection.json'
if(!(Test-Path -LiteralPath $cfg)){Copy-Item -LiteralPath "$PSScriptRoot\inspection.example.json" -Destination $cfg}
$null=Get-ScheduledTask -TaskName $OriginalTask
$null=Register-ScheduledTask -TaskName $backend -Action $a -Principal $principal -Settings $settings -Trigger (New-ScheduledTaskTrigger -AtStartup)
$null=Register-ScheduledTask -TaskName $desktop -Action $b -Principal $interactive -Settings $settings -Trigger (New-ScheduledTaskTrigger -AtLogOn -User $account)
$null=Disable-ScheduledTask -TaskName $OriginalTask
try {
    Assert-Idle
    Close-Desktop
    Wait-BackendExit
    Start-ScheduledTask -TaskName $backend
    $ready=$false
    for($i=0;$i -lt 20;$i++) {
        Start-Sleep -Milliseconds 500
        try { $status=Query 'status'; if ($status.inspection.phase) {$ready=$true;break} } catch {continue}
    }
    if(!$ready){throw 'New inspection service unavailable'}
    foreach($name in 'motor','laser','spectrometer','rangefinder','indicator','air_conditioner') {
        if($status.health.$name.configured -and !$status.health.$name.opened){throw "Failed to reconnect: $name"}
    }
    Start-ScheduledTask -TaskName $desktop
    Start-Sleep -Seconds 4
    if(!(Get-Process -Name libs-spectrum-ui -ErrorAction SilentlyContinue)){throw 'New Qt client did not start'}
    Write-Output ('Inspection running: '+$status.inspection.phase)
} catch {
    $failure=$_
    $null=Enable-ScheduledTask -TaskName $OriginalTask
    if(!(Get-Process -Name businessd -ErrorAction SilentlyContinue) -or (Get-Process -Name businessd).Path -eq $exe){Restore-Session}
    throw $failure
}
