$ErrorActionPreference='Stop'
$exe=Join-Path $PSScriptRoot 'desktop\libs-dx-monitor.exe'
if(!(Test-Path -LiteralPath $exe)){throw 'Native Qt desktop is not installed'}
Start-Process -FilePath $exe -WorkingDirectory (Split-Path $exe)
