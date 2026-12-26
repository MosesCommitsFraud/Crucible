# Installs what work needs into a new template, over SSH after first-logon.ps1. It can run again: what is there stays.
# Nobody is signed in to anything here, and nothing secret belongs in a template.
#   provision.ps1 [-Only <step>]
param([string]$Only)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = 'Tls12'
$downloads = 'C:\Template\downloads'
New-Item -ItemType Directory -Force $downloads | Out-Null
$failed = @()

function Update-Path {
    $env:Path = [Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' + [Environment]::GetEnvironmentVariable('Path', 'User')
}
function Add-UserPath([string]$Folder) {
    $now = [Environment]::GetEnvironmentVariable('Path', 'User')
    if (($now -split ';') -notcontains $Folder) { [Environment]::SetEnvironmentVariable('Path', "$now;$Folder".Trim(';'), 'User') }
}
function Get-File([string]$Url, [string]$Name) {
    $to = "$downloads\$Name"
    & curl.exe -fsSL --retry 3 -o $to $Url
    if ($LASTEXITCODE) { throw "could not load $Url" }
    $to
}
function Get-Asset([string]$Repository, [string]$Pattern) {
    $release = Invoke-RestMethod "https://api.github.com/repos/$Repository/releases/latest" -Headers @{ 'User-Agent' = 'template' }
    $asset = $release.assets | Where-Object name -match $Pattern | Select-Object -First 1
    if (-not $asset) { throw "$Repository has no $Pattern" }
    Get-File $asset.browser_download_url $asset.name
}
# Only what its maker signed is run.
function Install-Signed([string]$File, [string[]]$Arguments, [string]$Signer) {
    $signature = Get-AuthenticodeSignature $File
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch $Signer) {
        throw "$File is not signed by $Signer"
    }
    $run = if ($File -like '*.msi') { Start-Process msiexec.exe -ArgumentList (@('/i', $File, '/qn', '/norestart') + $Arguments) -Wait -PassThru }
    else { Start-Process $File -ArgumentList $Arguments -Wait -PassThru }
    if ($run.ExitCode -notin 0, 3010) { throw "$File ended with $($run.ExitCode)" }
}
function Step([string]$Name, [scriptblock]$There, [scriptblock]$Do) {
    if ($Only -and $Only -ne $Name) { return }
    Update-Path
    if (& $There) { Write-Output "there   $Name"; return }
    $watch = [Diagnostics.Stopwatch]::StartNew()
    try { & $Do | Out-Null; Update-Path; if (-not (& $There)) { throw 'it is not there afterwards' }
        Write-Output ("done    {0} ({1:n0} s)" -f $Name, $watch.Elapsed.TotalSeconds) }
    catch { $script:failed += $Name; Write-Output "FAILED  ${Name}: $_" }
}
function Test-Command([string]$Name) { [bool](Get-Command $Name -ErrorAction SilentlyContinue) }

Step 'git' { Test-Command git } {
    Install-Signed (Get-Asset 'git-for-windows/git' '^Git-[\d.]+-64-bit\.exe$') @('/VERYSILENT', '/NORESTART', '/SUPPRESSMSGBOXES') 'Johannes Schindelin'
    & 'C:\Program Files\Git\cmd\git.exe' config --system core.longpaths true
}
Step 'gh' { Test-Command gh } { Install-Signed (Get-Asset 'cli/cli' 'windows_amd64\.msi$') @() 'GitHub' }
Step 'node' { Test-Command node } {
    # In brackets, or Windows PowerShell passes the list on as one thing.
    $version = ((Invoke-RestMethod https://nodejs.org/dist/index.json) | Where-Object { $_.lts } | Select-Object -First 1).version
    Install-Signed (Get-File "https://nodejs.org/dist/$version/node-$version-x64.msi" 'node.msi') @() 'OpenJS'
}
Step 'python' { Test-Path 'C:\Program Files\Python313\python.exe' } {
    Install-Signed (Get-File 'https://www.python.org/ftp/python/3.13.9/python-3.13.9-amd64.exe' 'python.exe') `
        @('/quiet', 'InstallAllUsers=1', 'PrependPath=1', 'Include_test=0') 'Python Software Foundation'
}
Step 'cmake' { Test-Path 'C:\Program Files\CMake\bin\cmake.exe' } {
    Install-Signed (Get-Asset 'Kitware/CMake' 'windows-x86_64\.msi$') @('ADD_CMAKE_TO_PATH=System') 'Kitware'
}
$where = 'C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe'
Step 'cpp' { (Test-Path $where) -and (& $where -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath) } {
    Install-Signed (Get-File 'https://aka.ms/vs/17/release/vs_BuildTools.exe' 'vs_BuildTools.exe') `
        @('--quiet', '--wait', '--norestart', '--nocache', '--add', 'Microsoft.VisualStudio.Workload.VCTools', '--includeRecommended') 'Microsoft Corporation'
}
Step 'rust' { Test-Path "$HOME\.cargo\bin\cargo.exe" } {
    $setup = Get-File 'https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe' 'rustup-init.exe'
    $sum = (& curl.exe -fsSL 'https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe.sha256') -split '\s+'
    if ((Get-FileHash $setup).Hash -ne $sum[0]) { throw 'rustup-init.exe is not what its maker published' }
    $run = Start-Process $setup -ArgumentList '-y', '--profile', 'default' -Wait -PassThru -WindowStyle Hidden
    if ($run.ExitCode) { throw "rustup ended with $($run.ExitCode)" }
}
Step 'claude' { Test-Path "$HOME\.local\bin\claude.exe" } {
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -Command 'irm https://claude.ai/install.ps1 | iex'
    Add-UserPath "$HOME\.local\bin"
}
Step 'codex' { Test-Command codex } {
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "`$env:CODEX_NON_INTERACTIVE='1'; irm https://chatgpt.com/codex/install.ps1 | iex"
}
Step 'crucible' { [bool](Get-ChildItem "$env:LOCALAPPDATA\Programs", 'C:\Program Files' -Recurse -Depth 3 -Filter crucibled.exe -ErrorAction SilentlyContinue) } {
    $setup = Get-Asset 'MosesCommitsFraud/Crucible' 'windows-x86_64-setup\.exe$'
    $sums = Get-Content (Get-Asset 'MosesCommitsFraud/Crucible' '^SHA256SUMS$')
    if (-not ($sums -match (Get-FileHash $setup).Hash)) { throw 'the setup is not what the release says' }
    $run = Start-Process $setup -ArgumentList '--quiet', '--no-launch' -Wait -PassThru
    if ($run.ExitCode) { throw "the setup ended with $($run.ExitCode)" }
}
if ($failed) { Write-Output "failed: $($failed -join ', ')"; exit 1 }
Write-Output 'all there'
