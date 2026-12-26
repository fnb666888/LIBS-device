$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$qt=Join-Path $PSScriptRoot 'ui'
$env:PATH="$qt;$env:PATH"
$env:QT_QPA_PLATFORM_PLUGIN_PATH=Join-Path $qt 'platforms'
$env:QT_QPA_PLATFORM='windows'
$env:LIBS_BUSINESSD_PIPE='\\.\pipe\libs-production'
$ui=Start-Process -FilePath (Join-Path $qt 'libs-spectrum-ui.exe') -WorkingDirectory $root -PassThru
$ui.WaitForExit()
exit $ui.ExitCode
