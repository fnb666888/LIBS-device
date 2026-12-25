# Use the loopback-only viewer. No credentials on the shortcut or in browser history.
$ErrorActionPreference='Stop'
$local='http://127.0.0.1:8792/'
$edge=Join-Path ${env:ProgramFiles(x86)} 'Microsoft\Edge\Application\msedge.exe'
for($try=0;$try -lt 45;$try++){
    try {
        $res=Invoke-WebRequest -UseBasicParsing -Uri $local -TimeoutSec 2
        if($res.StatusCode -eq 200){break}
    }catch{Start-Sleep -Seconds 2}
}
if(Test-Path -LiteralPath $edge){Start-Process -FilePath $edge -ArgumentList @("--app=$local",'--start-maximized','--no-first-run')}
else {Start-Process $local}
