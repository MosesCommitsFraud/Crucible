# Shows that a copy can work at once: builds Crucible from its source and asks each program for its version.
$ErrorActionPreference = "Continue"
$to = "$HOME\check"
git clone -q --depth 1 https://github.com/MosesCommitsFraud/Crucible.git $to
Set-Location $to
$watch = [Diagnostics.Stopwatch]::StartNew()
cargo fetch --locked -q; "loaded after {0:n0} s, exit {1}" -f $watch.Elapsed.TotalSeconds, $LASTEXITCODE
$watch.Restart()
cargo build --locked 2>&1 | Select-Object -Last 4 | ForEach-Object { "$_" }
"build took {0:n0} s, exit {1}" -f $watch.Elapsed.TotalSeconds, $LASTEXITCODE
& .\target\debug\crucible.exe --version
foreach ($it in "git","gh","node","python","cmake","rustc","claude","codex") { "$it " + (& $it --version 2>&1 | Select-Object -First 1) }
# Nothing of it stays in the template.
Set-Location $HOME; Remove-Item $to -Recurse -Force
