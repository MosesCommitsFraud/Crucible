//! What runs on another computer with Windows. Its SSH server hands the line to the Command Prompt or to PowerShell, as
//! somebody set it up. Both can start PowerShell with a script that is written so that neither finds anything to read
//! in it.

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;

use super::SHELL;

/// The one that Crucible put there comes first, then the one of its setup.
const FIND: &str = r#"$p = "$env:LOCALAPPDATA\Crucible\bin\crucibled.exe", "$env:LOCALAPPDATA\Programs\Crucible\crucibled.exe", (Get-Command crucibled.exe -ErrorAction SilentlyContinue).Source | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
"#;

/// What a program says about its version, or nothing if it does not run. The daemon has no console, and PowerShell would
/// neither wait for it nor hear it.
const ASK: &str = r#"function Get-Said($program) {
    $how = New-Object Diagnostics.ProcessStartInfo $program, '--version'
    $how.UseShellExecute = $false; $how.RedirectStandardOutput = $true
    try { $it = [Diagnostics.Process]::Start($how) } catch { return }
    $said = $it.StandardOutput.ReadToEnd().Trim(); $it.WaitForExit()
    if (-not $it.ExitCode) { $said }
}
"#;

/// Reads from the handle itself: the stream that `[Console]` gives waits for good when the shell of the SSH server is
/// PowerShell too.
const INPUT: &str = r#"$api = Add-Type -PassThru -Namespace Crucible -Name Api -MemberDefinition '[DllImport("kernel32.dll")] public static extern IntPtr GetStdHandle(int which);'
$handle = New-Object Microsoft.Win32.SafeHandles.SafeFileHandle $api::GetStdHandle(-10), $false
$from = New-Object IO.FileStream $handle, 'Read', 65536
"#;

fn script(what: &str) -> String {
    let whole = format!(
        "$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'\n\
         [Console]::OutputEncoding = New-Object Text.UTF8Encoding $false\n\
         [Console]::WriteLine('{SHELL}')\n\
         try {{\n{what}\nexit 0\n}} catch {{ [Console]::Error.WriteLine($_.Exception.Message); exit 1 }}\n"
    );
    let units: Vec<u8> = whole.encode_utf16().flat_map(u16::to_le_bytes).collect();
    format!("powershell -NoProfile -NonInteractive -EncodedCommand {}", BASE64_STANDARD.encode(units))
}

/// One call of a program.
pub fn line(call: &str) -> String {
    // What it complains about is no error of the script.
    script(&format!("$ErrorActionPreference = 'Continue'\n{call}\nexit $LASTEXITCODE"))
}

pub fn probe() -> String {
    script(&format!(
        r#"{ASK}{FIND}
$free = [math]::Floor([IO.DriveInfo]::new($HOME).AvailableFreeSpace / 1KB)
"crucible=1", "system=Windows", "machine=$env:PROCESSOR_ARCHITECTURE", "free=$free"
if ($p) {{ "daemon=$(Get-Said $p)" }}"#
    ))
}

/// PowerShell would read what a program says as text, so the program gets its own hands on both ends.
pub fn relay() -> String {
    script(&format!(
        r#"{FIND}
if (-not $p) {{ throw 'there is no daemon on this computer' }}
$how = New-Object Diagnostics.ProcessStartInfo $p, 'relay'
$how.UseShellExecute = $false
$it = [Diagnostics.Process]::Start($how)
$it.WaitForExit()
exit $it.ExitCode"#
    ))
}

/// The old file stays until the new one has shown that it runs there. One that runs cannot be replaced, but it can be
/// put aside.
pub fn upload(name: &str) -> String {
    script(&format!(
        r#"{ASK}{INPUT}$folder = "$env:LOCALAPPDATA\Crucible\bin"; $part = "$folder\part-$PID.exe"; $old = "$folder\old-$PID.exe"; $to = "$folder\{name}.exe"
[void](New-Item -ItemType Directory -Force $folder)
try {{
    $file = [IO.File]::Create($part)
    try {{ $from.CopyTo($file, 1MB) }} finally {{ $file.Dispose() }}
    if (-not (Get-Said $part)) {{ throw 'the program does not run on this computer' }}
    if (Test-Path $to) {{ Move-Item $to $old }}
    try {{ Move-Item $part $to }} catch {{ if (Test-Path $old) {{ Move-Item $old $to }}; throw }}
}} finally {{ Remove-Item "$folder\part-*.exe", "$folder\old-*.exe" -Force -ErrorAction SilentlyContinue }}"#
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_has_nothing_that_a_shell_reads_and_is_not_too_long() {
        for line in [probe(), relay(), upload("crucibled"), line("ssh-keyscan -p 22 -- server")] {
            assert!(line.chars().all(|it| it.is_ascii_alphanumeric() || " -+/=".contains(it)), "{line}");
            assert!(line.len() < 8191, "the Command Prompt takes no more, and this has {}", line.len());
        }
    }

    /// In a folder of its own instead of the one of the user.
    #[cfg(windows)]
    #[tokio::test]
    async fn the_lines_work_in_powershell() {
        use super::super::{ended, found, spoken};
        let home = tempfile::tempdir().unwrap();
        let bin = home.path().join(r"Crucible\bin");
        let here = async |line: String, input: Option<Vec<u8>>| {
            let to = format!("set \"LOCALAPPDATA={}\"&& {line}", home.path().display());
            let folder = home.path().join("line.cmd");
            std::fs::write(&folder, format!("@{to}\r\n@exit /b %ERRORLEVEL%\r\n")).unwrap();
            let call = ["cmd".into(), "/c".into(), folder.into_os_string()];
            ended(&spoken(&call, input, super::super::PATIENCE).await.unwrap())
        };
        // Any program does that says a version. This one of Windows does not, and is refused.
        let refused = std::fs::read(r"C:\Windows\System32\where.exe").unwrap();
        here(upload("crucibled"), Some(refused)).await.unwrap_err();
        assert_eq!(std::fs::read_dir(&bin).unwrap().count(), 0, "nothing stays behind");
        let good = std::fs::read(r"C:\Windows\System32\curl.exe").unwrap();
        for _ in 0..2 {
            here(upload("crucibled"), Some(good.clone())).await.unwrap();
        }
        assert_eq!(std::fs::read_dir(&bin).unwrap().count(), 1);
        assert_eq!(std::fs::read(bin.join("crucibled.exe")).unwrap(), good);
        let there = found(&here(probe(), None).await.unwrap()).unwrap();
        assert_eq!((there.system.as_str(), there.machine.as_str()), ("windows", std::env::consts::ARCH));
        assert!(there.free.is_some());
    }
}
