[CmdletBinding()]
param([switch]$Open)
$ErrorActionPreference='Stop'
$dir=$PSScriptRoot
$me=[Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$parameters='-NoLogo -NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy RemoteSigned -File "'+$dir+'\open-monitor.ps1"'
$task='LIBS-DX Monitor UI'
$act=New-ScheduledTaskAction -Execute 'powershell.exe' -Argument $parameters -WorkingDirectory $dir
$principal=New-ScheduledTaskPrincipal -UserId $me -LogonType Interactive -RunLevel Limited
$trigger=New-ScheduledTaskTrigger -AtLogOn -User $me
$settings=New-ScheduledTaskSettingsSet -MultipleInstances IgnoreNew -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable
Register-ScheduledTask -TaskName $task -Action $act -Settings $settings -Principal $principal -Trigger $trigger -Force | Out-Null
$caption='LIBS-DX '+[char]0x6574+[char]0x673a+[char]0x76d1+[char]0x63a7
$link=Join-Path ([Environment]::GetFolderPath('Desktop')) ($caption+'.lnk')
$sc=(New-Object -ComObject WScript.Shell).CreateShortcut($link)
$sc.TargetPath=Join-Path $env:WINDIR 'System32\WindowsPowerShell\v1.0\powershell.exe'
$sc.Arguments=$parameters;$sc.WorkingDirectory=$dir;$sc.IconLocation="$env:WINDIR\System32\perfmon.exe,0";$sc.Description=$caption;$sc.WindowStyle=7;$sc.Save()
if($Open){Start-ScheduledTask -TaskName $task}
Get-Item -LiteralPath $link | Select-Object Name,Length
