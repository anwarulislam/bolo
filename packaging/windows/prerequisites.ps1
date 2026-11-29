param([switch]$Install)
$ErrorActionPreference = 'Stop'

function Test-VcRuntime {
    $key = 'SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64'
    foreach ($view in 'Registry64', 'Registry32') {
        $base = [Microsoft.Win32.RegistryKey]::OpenBaseKey('LocalMachine', $view)
        try {
            $runtime = $base.OpenSubKey($key)
            if ($null -ne $runtime) {
                try {
                    if ($runtime.GetValue('Installed', 0) -eq 1) {
                        return ((Test-Path "$env:SystemRoot\System32\vcruntime140.dll") -and
                                (Test-Path "$env:SystemRoot\System32\vcruntime140_1.dll"))
                    }
                } finally { $runtime.Close() }
            }
        } finally { $base.Close() }
    }
    return $false
}

function Test-WebView {
    $key = 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
    foreach ($hive in 'LocalMachine', 'CurrentUser') {
        $base = [Microsoft.Win32.RegistryKey]::OpenBaseKey($hive, 'Registry32')
        try {
            $client = $base.OpenSubKey($key)
            if ($null -ne $client) {
                try {
                    $version = $null
                    if ([version]::TryParse([string]$client.GetValue('pv'), [ref]$version) -and
                        $version -gt [version]'0.0.0.0') { return $true }
                } finally { $client.Close() }
            }
        } finally { $base.Close() }
    }
    return $false
}

function Install-MicrosoftRuntime($component) {
    $path = Join-Path $PSScriptRoot $component.File
    try {
        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
        Invoke-WebRequest -UseBasicParsing -Uri $component.Url -OutFile $path
        $signature = Get-AuthenticodeSignature -LiteralPath $path
        if ($signature.Status -ne 'Valid' -or
            $signature.SignerCertificate.GetNameInfo('SimpleName', $false) -ne 'Microsoft Corporation') {
            throw 'Windows could not verify the Microsoft signature.'
        }
        $process = Start-Process -FilePath $path -ArgumentList $component.Arguments -PassThru -Wait
        return $process.ExitCode
    } finally {
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
    }
}

$components = @(
    @{ Name = 'Microsoft Visual C++ v14 Runtime (x64)'; Test = 'Test-VcRuntime'
       File = 'vc_redist.x64.exe'; Url = 'https://aka.ms/vc14/vc_redist.x64.exe'
       Arguments = '/install /passive /norestart' },
    @{ Name = 'Microsoft Edge WebView2 Runtime'; Test = 'Test-WebView'
       File = 'MicrosoftEdgeWebView2Setup.exe'; Url = 'https://go.microsoft.com/fwlink/p/?LinkId=2124703'
       Arguments = '/silent /install' }
)
function Resolve-BoloRuntimes([switch]$Install) {
    $restart = $false
    foreach ($component in $components) {
        try {
            if (& $component.Test) { continue }
            if (!$Install) { Write-Output $component.Name; continue }
            $code = Install-MicrosoftRuntime $component
            if ($code -eq 3010) { $restart = $true; continue }
            # A concurrent installer may have already satisfied this prerequisite.
            if (!(& $component.Test)) { throw "Installation did not complete (exit code $code)." }
        } catch {
            throw "$($component.Name): $($_.Exception.Message)"
        }
    }
    if ($Install) {
        if ($restart) { return 10 }
        return 0
    }
}

if ($MyInvocation.InvocationName -ne '.') {
    try {
        if ($Install) { exit (Resolve-BoloRuntimes -Install) }
        Resolve-BoloRuntimes
        exit 0
    } catch {
        Write-Output $_.Exception.Message
        exit 1
    }
}
