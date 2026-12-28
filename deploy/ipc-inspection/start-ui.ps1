$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$qt=Join-Path $PSScriptRoot 'ui'
$env:PATH="$qt;$env:PATH"
$env:QT_QPA_PLATFORM_PLUGIN_PATH=Join-Path $qt 'platforms'
$env:QT_QPA_PLATFORM='windows'
$env:LIBS_BUSINESSD_PIPE='\\.\pipe\libs-production'
$launch=@{FilePath=(Join-Path $qt 'libs-spectrum-ui.exe');WorkingDirectory=$root;PassThru=$true}
$preview=Join-Path $root 'data\feed-preview.once'
if ((Test-Path -LiteralPath $preview) -and (Test-Path -LiteralPath (Join-Path $root 'data\inspection.hold'))) {
    Remove-Item -LiteralPath $preview
    $launch.ArgumentList='--preview-feed'
}
$ui=Start-Process @launch
$ui.WaitForExit()
exit $ui.ExitCode
