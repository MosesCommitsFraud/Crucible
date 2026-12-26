# Runs once at the first sign-in of a new template: the drivers of the virtual hardware, and the way in over SSH.
# Everything else comes afterwards over SSH, see provision.ps1.
$ErrorActionPreference = 'Continue'
New-Item -ItemType Directory -Force C:\Template | Out-Null
Start-Transcript C:\Template\first-logon.log
$disc = (Get-Volume -FileSystemLabel TEMPLATE).DriveLetter + ':'

foreach ($drive in (Get-Volume | Where-Object DriveType -eq 'CD-ROM').DriveLetter) {
    $tools = "${drive}:\virtio-win-guest-tools.exe"
    if (Test-Path $tools) { Start-Process $tools -ArgumentList '/install', '/quiet', '/norestart' -Wait }
}

powercfg /change standby-timeout-ac 0
powercfg /change monitor-timeout-ac 0
powercfg /hibernate off
reg add 'HKLM\SOFTWARE\Policies\Microsoft\Windows\Personalization' /v NoLockScreen /t REG_DWORD /d 1 /f
reg add 'HKLM\SYSTEM\CurrentControlSet\Control\FileSystem' /v LongPathsEnabled /t REG_DWORD /d 1 /f

# The account has no password. SSH takes keys only, so nobody comes in without one.
Add-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0
Start-Service sshd
Stop-Service sshd
$settings = "$env:ProgramData\ssh\sshd_config"
$rest = Get-Content $settings | Where-Object { $_ -notmatch '^\s*#?\s*(PasswordAuthentication|PermitEmptyPasswords)\b' }
Set-Content $settings -Encoding ascii -Value (@('PasswordAuthentication no', 'PermitEmptyPasswords no') + $rest)
$keys = "$env:ProgramData\ssh\administrators_authorized_keys"
Copy-Item "$disc\keys.pub" $keys -Force
icacls $keys /inheritance:r /grant '*S-1-5-32-544:F' /grant '*S-1-5-18:F'
New-Item HKLM:\SOFTWARE\OpenSSH -Force | Out-Null
New-ItemProperty HKLM:\SOFTWARE\OpenSSH -Name DefaultShell -PropertyType String -Force `
    -Value 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' | Out-Null
Set-Service sshd -StartupType Automatic
Remove-NetFirewallRule -Name sshd, OpenSSH-Server-In-TCP -ErrorAction SilentlyContinue
New-NetFirewallRule -Name sshd -DisplayName 'OpenSSH Server' -Protocol TCP -LocalPort 22 -Action Allow -Direction Inbound | Out-Null
Start-Service sshd
Stop-Transcript
Set-Content C:\Template\first-logon.done (Get-Date -Format o)
