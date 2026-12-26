# Brings what is installed in a Windows up to date. What is not there stays away. Each line that it prints is one answer:
#   new|<what>|<before>|<now>    same|<what>|<version>    failed|<what>|<why>    restart    busy|<what it does>
# "crucible" takes the programs that lie in the folder "crucible" here, else those of the newest release. "check" fails if
# something does not work, and clears up. "system" only starts the updates of Windows, which may take an hour. "system-said" tells how far they are.
param([Parameter(Mandatory)][ValidateSet('programs', 'agents', 'crucible', 'check', 'system', 'system-inside', 'system-said')][string]$Part, [switch]$Idle)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
[Net.ServicePointManager]::SecurityProtocol = 'Tls12'
$folder = Join-Path $env:ProgramData 'Crucible\renew'
New-Item -ItemType Directory -Force $folder | Out-Null
# Nothing is taken away from somebody who works here.
if ($Idle -and (Get-Process claude, codex, cargo, rustc, crucible-desktop -ErrorAction SilentlyContinue)) { 'busy|work'; return }

function Get-Number([string]$Text) { if ($Text -match '\d+(\.\d+)+') { $Matches[0] } else { '' } }
function Get-Version([string]$Program) {
    if (-not (Test-Path $Program)) { return '' }
    try { Get-Number ((& $Program --version) -join ' ') } catch { '' }
}
function Get-File([string]$Url, [string]$Name) {
    & curl.exe -fsSL --retry 3 -o "$folder\$Name" $Url
    if ($LASTEXITCODE) { throw "could not load $Url" }
    "$folder\$Name"
}
# The newest release of a project, by where its page leads. The API of GitHub only answers a few times each hour.
function Get-Tag([string]$Repository) {
    $to = & curl.exe -fsS -o NUL -w '%{redirect_url}' "https://github.com/$Repository/releases/latest"
    if ($to -notmatch '/tag/([^/]+)$') { throw "$Repository names no release" }
    $Matches[1]
}
# Only what its maker signed is run.
function Install-Signed([string]$File, [string[]]$Arguments, [string]$Signer) {
    $signature = Get-AuthenticodeSignature $File
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch $Signer) { throw "$File is not signed by $Signer" }
    $run = if ($File -like '*.msi') { Start-Process msiexec.exe -ArgumentList (@('/i', "`"$File`"", '/qn', '/norestart') + $Arguments) -Wait -PassThru }
    else { Start-Process $File -ArgumentList $Arguments -Wait -PassThru }
    if ($run.ExitCode -notin 0, 3010) { throw "$File ended with $($run.ExitCode)" }
}
# `Newest` gives a version, or nothing if the program finds out by itself.
function Step([string]$Name, [string]$Program, [scriptblock]$Newest, [scriptblock]$Do) {
    if (-not (Test-Path $Program)) { return }
    try {
        $before = Get-Version $Program
        $to = & $Newest
        if ($to -and $before -eq (Get-Number $to)) { "same|$Name|$before"; return }
        & $Do $to | Out-Null
        $now = Get-Version $Program
        if (-not $now) { throw 'it does not start any more' }
        if ($to -and $now -ne (Get-Number $to)) { throw "it is still $now" }
        if ($now -eq $before) { "same|$Name|$now" } else { "new|$Name|$before|$now" }
    } catch { "failed|$Name|$("$_" -replace '[\r\n|]+', ' ')" }
}

if ($Part -eq 'programs') {
    $git = 'C:\Program Files\Git\cmd\git.exe'
    # 2.52.0.windows.2 is called 2.52.0.2 in the name of its file, and .windows.1 has no number there.
    Step 'Git' $git { $script:tag = Get-Tag 'git-for-windows/git'; $tag -replace '^v|\.windows\.\d+$' } {
        $name = "Git-$($tag -replace '^v|\.windows\.1$' -replace '\.windows\.', '.')-64-bit.exe"
        Install-Signed (Get-File "https://github.com/git-for-windows/git/releases/download/$tag/$name" 'git.exe') @('/VERYSILENT', '/NORESTART', '/SUPPRESSMSGBOXES') 'Johannes Schindelin'
    }
    Step 'GitHub CLI' 'C:\Program Files\GitHub CLI\gh.exe' { (Get-Tag 'cli/cli') -replace '^v' } {
        param($to) Install-Signed (Get-File "https://github.com/cli/cli/releases/download/v$to/gh_${to}_windows_amd64.msi" 'gh.msi') @() 'GitHub'
    }
    Step 'CMake' 'C:\Program Files\CMake\bin\cmake.exe' { (Get-Tag 'Kitware/CMake') -replace '^v' } {
        param($to) Install-Signed (Get-File "https://github.com/Kitware/CMake/releases/download/v$to/cmake-$to-windows-x86_64.msi" 'cmake.msi') @() 'Kitware'
    }
    Step 'Node.js' 'C:\Program Files\nodejs\node.exe' {
        # In brackets, or Windows PowerShell passes the list on as one thing.
        ((Invoke-RestMethod https://nodejs.org/dist/index.json) | Where-Object { $_.lts } | Select-Object -First 1).version -replace '^v'
    } { param($to) Install-Signed (Get-File "https://nodejs.org/dist/v$to/node-v$to-x64.msi" 'node.msi') @() 'OpenJS' }
    $setup = 'C:\Program Files (x86)\Microsoft Visual Studio\Installer'
    if (Test-Path "$setup\vswhere.exe") {
        foreach ($it in (& "$setup\vswhere.exe" -products * -format json | ConvertFrom-Json)) {
            try {
                $run = Start-Process "$setup\setup.exe" -ArgumentList 'update', '--installPath', "`"$($it.installationPath)`"", '--quiet', '--norestart', '--nocache' -Wait -PassThru
                if ($run.ExitCode -notin 0, 3010) { throw "its setup ended with $($run.ExitCode)" }
                $now = & "$setup\vswhere.exe" -path $it.installationPath -property installationVersion
                if ($now -eq $it.installationVersion) { "same|$($it.displayName)|$now" } else { "new|$($it.displayName)|$($it.installationVersion)|$now" }
            } catch { "failed|$($it.displayName)|$("$_" -replace '[\r\n|]+', ' ')" }
        }
    }
}

if ($Part -eq 'agents') {
    $ErrorActionPreference = 'Continue'
    Step 'Rust' "$HOME\.cargo\bin\rustc.exe" { } { & "$HOME\.cargo\bin\rustup.exe" update 2>&1; if ($LASTEXITCODE) { throw 'rustup could not update' } }
    Step 'Claude Code' "$HOME\.local\bin\claude.exe" { } { & "$HOME\.local\bin\claude.exe" update 2>&1; if ($LASTEXITCODE) { throw 'it could not update itself' } }
    $codex = (Get-Command codex -ErrorAction SilentlyContinue).Source
    if ($codex) { Step 'Codex' $codex { } {
        & powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "`$env:CODEX_NON_INTERACTIVE='1'; irm https://chatgpt.com/codex/install.ps1 | iex" 2>&1
        if ($LASTEXITCODE) { throw 'its installer failed' }
    } }
}

$own = "$env:LOCALAPPDATA\Programs\Crucible"
if ($Part -eq 'crucible' -and (Test-Path "$own\crucibled.exe")) {
    try {
        $before = Get-Version "$own\crucible.exe"
        $new = "$folder\crucible"
        if (Test-Path $new) {
            $differs = Get-ChildItem $new -File | Where-Object { $there = Get-Item "$own\$($_.Name)" -ErrorAction SilentlyContinue
                -not $there -or $there.Length -ne $_.Length -or $there.LastWriteTimeUtc -ne $_.LastWriteTimeUtc }
            if ($differs) {
                Get-Process | Where-Object { $_.Path -like "$own\*" } | Stop-Process -Force
                Start-Sleep 1
                Copy-Item "$new\*" $own -Force
            }
        } else {
            $tag = Get-Tag 'MosesCommitsFraud/Crucible'
            if ((Get-Number $tag) -ne $before) {
                $from = "https://github.com/MosesCommitsFraud/Crucible/releases/download/$tag"
                $sums = Get-Content (Get-File "$from/SHA256SUMS" 'sums.txt')
                $name = (($sums -match 'windows-x86_64-setup\.exe$')[0] -split '\s+')[1].TrimStart('*')
                $setup = Get-File "$from/$name" 'crucible.exe'
                if (-not ($sums -match (Get-FileHash $setup).Hash)) { throw 'the setup is not what the release says' }
                $run = Start-Process $setup -ArgumentList '--quiet', '--no-launch' -Wait -PassThru
                if ($run.ExitCode) { throw "the setup ended with $($run.ExitCode)" }
                $differs = $true
            }
        }
        $now = Get-Version "$own\crucible.exe"
        if (-not $now) { throw 'it does not start any more' }
        if ($differs) { "new|Crucible|$before|$now" } else { "same|Crucible|$now" }
    } catch { "failed|Crucible|$("$_" -replace '[\r\n|]+', ' ')" }
}

if ($Part -eq 'check') {
    $all = 'C:\Program Files\Git\cmd\git.exe', 'C:\Program Files\GitHub CLI\gh.exe', 'C:\Program Files\CMake\bin\cmake.exe',
        'C:\Program Files\nodejs\node.exe', "$HOME\.local\bin\claude.exe", "$own\crucible.exe"
    foreach ($it in $all) { if ((Test-Path $it) -and -not (Get-Version $it)) { "failed|$(Split-Path $it -Leaf)|it does not start" } }
    if (Test-Path "$HOME\.cargo\bin\rustc.exe") {
        # It needs the linker and the libraries of Windows too.
        $ErrorActionPreference = 'Continue'
        Set-Content "$folder\check.rs" 'fn main() { println!("it works"); }' -Encoding ASCII
        $said = (& "$HOME\.cargo\bin\rustc.exe" -o "$folder\check.exe" "$folder\check.rs" 2>&1) -join ' '
        if (-not (Test-Path "$folder\check.exe") -or (& "$folder\check.exe") -ne 'it works') { "failed|Rust|it builds nothing: $($said -replace '[\r\n|]+', ' ')" }
    }
    Set-Location $env:SystemDrive\
    Remove-Item $folder -Recurse -Force -ErrorAction SilentlyContinue
    'checked'
}

# Windows lets nobody install its updates who came in from afar. So a task of the system does it and writes down what it did.
$said = "$folder\system.txt"
$task = 'Crucible renew'
if ($Part -eq 'system') {
    if ((Get-ScheduledTask $task -ErrorAction SilentlyContinue).State -eq 'Running') { return }
    Remove-Item $said, "$said.part", "$said.busy" -ErrorAction SilentlyContinue
    $run = New-ScheduledTaskAction -Execute powershell.exe -Argument "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$PSCommandPath`" system-inside"
    Register-ScheduledTask -TaskName $task -User SYSTEM -RunLevel Highest -Force -Action $run `
        -Settings (New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -ExecutionTimeLimit (New-TimeSpan -Hours 2)) | Out-Null
    Start-ScheduledTask $task
}

if ($Part -eq 'system-said') {
    $runs = (Get-ScheduledTask $task -ErrorAction SilentlyContinue).State -in 'Running', 'Queued'
    if (Test-Path $said) { Get-Content $said -Encoding UTF8; if (-not $runs) { Unregister-ScheduledTask $task -Confirm:$false -ErrorAction SilentlyContinue } }
    elseif ($runs) { "busy|$(Get-Content "$said.busy" -Encoding UTF8 -ErrorAction SilentlyContinue)" }
    else { 'failed|Windows|its updates ended early' }
}

if ($Part -eq 'system-inside') {
    $answers = @()
    try {
        Set-Content "$said.busy" 'search' -Encoding UTF8
        $session = New-Object -ComObject Microsoft.Update.Session
        $found = $session.CreateUpdateSearcher().Search("IsInstalled=0 and IsHidden=0 and Type='Software'").Updates
        $wanted = New-Object -ComObject Microsoft.Update.UpdateColl
        # Previews and what somebody has to choose are left out, and so is what asks questions.
        foreach ($it in $found) { if ($it.AutoSelectOnWebSites -and -not $it.InstallationBehavior.CanRequestUserInput) { if (-not $it.EulaAccepted) { $it.AcceptEula() }; [void]$wanted.Add($it) } }
        if ($wanted.Count) {
            Set-Content "$said.busy" "load $($wanted.Count)" -Encoding UTF8
            $loader = $session.CreateUpdateDownloader(); $loader.Updates = $wanted; [void]$loader.Download()
            Set-Content "$said.busy" "install $($wanted.Count)" -Encoding UTF8
            $installer = $session.CreateUpdateInstaller(); $installer.Updates = $wanted
            $done = $installer.Install()
            for ($at = 0; $at -lt $wanted.Count; $at++) {
                $title = $wanted.Item($at).Title -replace '[\r\n|]+', ' '
                $one = $done.GetUpdateResult($at)
                $answers += if ($one.ResultCode -in 2, 3) { "new|$title||" } else { "failed|$title|0x{0:x8}" -f $one.HResult }
            }
            if ($done.RebootRequired) { $answers += 'restart' }
        }
        $version = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
        if (-not $wanted.Count) { $answers += "same|Windows|$($version.CurrentBuild).$($version.UBR)" }
    } catch { $answers += "failed|Windows|$("$_" -replace '[\r\n|]+', ' ')" }
    # Read only once it is whole.
    $answers | Set-Content "$said.part" -Encoding UTF8
    Move-Item "$said.part" $said -Force
}
