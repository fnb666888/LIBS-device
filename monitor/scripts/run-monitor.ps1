[CmdletBinding()]
param([Parameter(Mandatory=$true)][ValidateSet('watch','send')][string]$Role)
$ErrorActionPreference='Stop'
Set-Location -LiteralPath $PSScriptRoot
$conf=Get-Content -Raw -Encoding UTF8 -LiteralPath '.\station.local.json' | ConvertFrom-Json
foreach($item in $conf.PSObject.Properties){
    if ($item.Name -notmatch '^LIBS_(DX_(SERVER|STATION|TOKEN|VIEW_TOKEN|LISTEN|LOCAL_UI|WIRE|IPC_HEARTBEAT|CAPTURES|SITE)|BUSINESSD_PIPE)$'){throw 'Unknown station setting'}
    [Environment]::SetEnvironmentVariable($item.Name,[string]$item.Value,'Process')
}
$log=Join-Path $PSScriptRoot 'logs'
New-Item -ItemType Directory -Force -Path $log | Out-Null
foreach($suffix in 'log','err'){
    $p=Join-Path $log "$Role.$suffix"
    if((Test-Path $p) -and (Get-Item $p).Length -gt 5MB){Move-Item -Force $p "$p.old"}
}
$exe=Join-Path $PSScriptRoot 'libs-dx.exe'
$p=Start-Process -FilePath $exe -ArgumentList "telemetry-$Role" -WorkingDirectory $PSScriptRoot -WindowStyle Hidden -PassThru -Wait -RedirectStandardOutput "$log\$Role.log" -RedirectStandardError "$log\$Role.err"
exit $p.ExitCode
