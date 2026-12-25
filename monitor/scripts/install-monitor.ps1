[CmdletBinding()]
param([Parameter(Mandatory=$true)][ValidateSet('watch','send')][string]$Role)
$ErrorActionPreference='Stop'
$base=$PSScriptRoot
$task="LIBS-DX Monitor $Role"
$sid=[Security.Principal.WindowsIdentity]::GetCurrent().User.Value
foreach ($file in 'libs-dx.exe','run-monitor.ps1','config\libs-dx.toml','station.local.json'){
    if (!(Test-Path -LiteralPath (Join-Path $base $file))){throw "Missing $file"}
}
$act=New-ScheduledTaskAction -Execute 'powershell.exe' -Argument ('-NoLogo -NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy RemoteSigned -File "'+$base+'\run-monitor.ps1" -Role '+$Role) -WorkingDirectory $base
$principal=New-ScheduledTaskPrincipal -UserId $sid -LogonType S4U -RunLevel Limited
$triggers=@((New-ScheduledTaskTrigger -AtStartup),(New-ScheduledTaskTrigger -AtLogOn -User $sid))
$settings=New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1) -MultipleInstances IgnoreNew -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable
Register-ScheduledTask -TaskName $task -Action $act -Settings $settings -Principal $principal -Trigger $triggers -Force | Out-Null
Start-ScheduledTask -TaskName $task
Get-ScheduledTask -TaskName $task | Select-Object TaskName,State
