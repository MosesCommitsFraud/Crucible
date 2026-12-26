# Lets the user of a copy in over RDP, with the password that is given. Only from the copy itself, where SSH ends: no port is opened.
$ErrorActionPreference = 'Stop'
$word = [Console]::In.ReadLine()
$logon = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'
# Kept here before it counts, since the connection may be lost before anybody hears of it. Then this one is told the next time.
$kept = (Get-ItemProperty $logon).DefaultPassword
if ($kept) { $word = $kept } else { Set-ItemProperty $logon DefaultPassword $word }
# Changed rather than set, since Windows forgets what it keeps for a user whose password is set.
try { ([ADSI]"WinNT://$env:COMPUTERNAME/$env:USERNAME,user").ChangePassword('', $word) } catch {
    if (-not $kept) { Remove-ItemProperty $logon DefaultPassword; throw }
}
Set-LocalUser $env:USERNAME -PasswordNeverExpires $true
Set-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Terminal Server' fDenyTSConnections 0
Start-Service TermService
# Once nobody is connected any more, its own screen shows the desktop again and not where to sign in: agents see that one.
$back = 'if (-not (Get-NetTCPConnection -LocalPort 3389 -State Established -ErrorAction 0)) { Get-Process explorer | select -First 1 | % { tscon $_.SessionId /dest:console } }'
$back = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($back))
$kind = Get-CimClass -Namespace Root/Microsoft/Windows/TaskScheduler -ClassName MSFT_TaskSessionStateChangeTrigger
$when = New-CimInstance -CimClass $kind -ClientOnly -Property @{ Enabled = $true; StateChange = 4 }
$run = New-ScheduledTaskAction -Execute powershell.exe -Argument "-NoProfile -NonInteractive -EncodedCommand $back"
Register-ScheduledTask CrucibleScreen -Trigger $when -Action $run -User SYSTEM -RunLevel Highest -Force | Out-Null
"port|3389"
"user|$env:USERNAME"
"word|$word"
