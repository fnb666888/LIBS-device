$ErrorActionPreference='Stop'
$exe=Join-Path $PSScriptRoot 'desktop\libs-dx-agent.exe'
if(!(Test-Path -LiteralPath $exe)){throw 'Agent desktop is not installed'}
Start-Process -FilePath $exe -WorkingDirectory (Split-Path $exe)
