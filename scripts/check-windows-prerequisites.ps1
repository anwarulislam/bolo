# Exercise first-install and recovery decisions without altering the runner's system runtimes.
. "$PSScriptRoot/../packaging/windows/prerequisites.ps1"
$installed = @{}
$called = [System.Collections.Generic.List[string]]::new()
function Test-VcRuntime { return $installed['vc_redist.x64.exe'] }
function Test-WebView { return $installed['MicrosoftEdgeWebView2Setup.exe'] }
function Install-MicrosoftRuntime($component) {
    $called.Add($component.File)
    if ($resultCode -eq 0) { $installed[$component.File] = $true }
    return $resultCode
}

$resultCode = 0
if (@(Resolve-BoloRuntimes).Count -ne 2 -or $called.Count -ne 0) { throw 'The check must list both missing runtimes without installing' }
$installed['vc_redist.x64.exe'] = $true
if ((Resolve-BoloRuntimes) -ne 'Microsoft Edge WebView2 Runtime') { throw 'Incorrect missing runtime' }
if ((Resolve-BoloRuntimes -Install) -ne 0 -or $called.Count -ne 1) { throw 'Installation must skip the existing runtime' }
if (@(Resolve-BoloRuntimes).Count -ne 0) { throw 'Both runtimes should now be available' }
if ((Resolve-BoloRuntimes -Install) -ne 0 -or $called.Count -ne 1) { throw 'Repeat installation should skip downloads' }
$installed.Clear()
$resultCode = 3010
if ((Resolve-BoloRuntimes -Install) -ne 10) { throw 'Setup must report that Windows needs a restart' }
$resultCode = 1602
try {
    Resolve-BoloRuntimes -Install
    throw 'Cancellation was lost'
} catch {
    if ($_.Exception.Message -notlike '*Visual C++*1602*') { throw }
}
