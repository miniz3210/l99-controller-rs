#requires -Version 7.0
<#
L99 PLUGIN DEPLOY R1: replaces the INSTALLED OpenDeck plugin executable with the one built by L99-RS-PLUGIN-R2, with a backup and a rollback.
It does exactly one thing to your system: it replaces com.aula.l99.exe inside the plugin folder of OpenDeck. It does NOT touch the manifest, %APPDATA%\L99Live,
firmware files, any device or COM port, and it does not start or stop any program. It never runs git. It never flashes.

Without -Confirm it only CHECKS and prints what it would do (STATUS=DRY_RUN).
To do it:      pwsh -NoProfile -ExecutionPolicy Bypass -File C:\temp\l99-work\L99-PLUGIN-DEPLOY-R1.ps1 -Confirm DEPLOY-PLUGIN
To undo it:    pwsh -NoProfile -ExecutionPolicy Bypass -File C:\temp\l99-work\L99-PLUGIN-DEPLOY-R1.ps1 -RollbackFrom <the evidence folder printed by the deploy> -Confirm ROLLBACK-PLUGIN

Conditions (all checked, any failure stops before anything is changed):
  * the new executable comes from a GREEN PLUGIN R2 run (summary.json next to it says all_green and deployed false) and is a 64-bit Windows program
  * OpenDeck and the plugin process are NOT running (a running program cannot be replaced: quit OpenDeck from its tray icon first)
  * the installed plugin folder and its manifest exist and the manifest points at x86_64-pc-windows-msvc/bin/com.aula.l99.exe
Order: backup the installed executable (hash checked) -> write the new one next to it under a temporary name (hash checked) -> replace -> hash checked -> a rollback script is written.
After it: start OpenDeck, open http://127.0.0.1:47099/ . Live sending stays OFF until you switch it on in the Live tab. The embedded font is written to %APPDATA%\L99Live\runtime\fonts at the first preview.
#>
[CmdletBinding()]
param(
    [string]$Repo = 'C:\temp\aula-l99-controller',
    [string]$NewExe = '',
    [string]$Confirm = '',
    [string]$RollbackFrom = ''
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$la = Join-Path $Repo 'local_analysis'
if (-not (Test-Path -LiteralPath $la -PathType Container)) { throw "Not the project folder (no local_analysis): $Repo" }
$pluginDir = Join-Path $env:APPDATA 'opendeck\plugins\com.aula.l99.sdPlugin'
$installed = Join-Path $pluginDir 'x86_64-pc-windows-msvc\bin\com.aula.l99.exe'
$manifest = Join-Path $pluginDir 'manifest.json'

$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$hex = (New-Guid).ToString('N').Substring(0, 8)
$mode = 'DEPLOY'
if ($RollbackFrom) { $mode = 'ROLLBACK' }
$runId = 'L99-PLUGIN-' + $mode + '-R1-' + $stamp + '-' + $hex
$ev = Join-Path $la $runId
New-Item -ItemType Directory -Path $ev | Out-Null
$log = Join-Path $ev 'console-deploy.log'
function Say([string]$t) { Write-Host $t; Add-Content -LiteralPath $log -Value $t -Encoding utf8NoBOM }
function Stop-Here([string]$t) { Say ('STOPPED: ' + $t); Say 'NOTHING WAS CHANGED.'; Say ('EVIDENCE=' + $ev); exit 1 }
function Sha([string]$p) { return (Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash }
Say ('RUN_ID=' + $runId)
Say ('MODE=' + $mode)
Say ('INSTALLED=' + $installed)

# ---- common checks
if (-not (Test-Path -LiteralPath $installed -PathType Leaf)) { Stop-Here 'the installed plugin executable was not found' }
if (-not (Test-Path -LiteralPath $manifest -PathType Leaf)) { Stop-Here 'the plugin manifest was not found' }
$mj = Get-Content -LiteralPath $manifest -Raw
if ($mj -notmatch 'x86_64-pc-windows-msvc/bin/com\.aula\.l99\.exe') { Stop-Here 'the manifest does not point at x86_64-pc-windows-msvc/bin/com.aula.l99.exe' }
$running = @(Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -match '^(opendeck|com\.aula\.l99)' })
if ($running.Count -gt 0) { Stop-Here ('still running: ' + (($running | ForEach-Object { $_.ProcessName + ' (' + $_.Id + ')' }) -join ', ') + '. Quit OpenDeck from its tray icon, wait a few seconds, and run this again.') }
$installedHash = Sha $installed
Say ('INSTALLED_SHA256=' + $installedHash + ' size=' + (Get-Item -LiteralPath $installed).Length)

function Test-Exe64([string]$p) {
    $fs = [System.IO.File]::OpenRead($p)
    try {
        $b = New-Object byte[] 4096
        $n = $fs.Read($b, 0, 4096)
        if ($n -lt 256 -or $b[0] -ne 0x4D -or $b[1] -ne 0x5A) { return $false }
        $pe = [BitConverter]::ToInt32($b, 0x3C)
        if ($pe -lt 0 -or ($pe + 6) -ge $n) { return $false }
        if ($b[$pe] -ne 0x50 -or $b[$pe + 1] -ne 0x45) { return $false }
        return ([BitConverter]::ToUInt16($b, $pe + 4) -eq 0x8664)
    }
    finally { $fs.Dispose() }
}

if ($mode -eq 'ROLLBACK') {
    if ($Confirm -ne 'ROLLBACK-PLUGIN') { Say 'DRY_RUN: add -Confirm ROLLBACK-PLUGIN to restore the backup'; }
    $backup = Join-Path $RollbackFrom 'backup\com.aula.l99.exe'
    $info = Join-Path $RollbackFrom 'deploy-info.json'
    if (-not (Test-Path -LiteralPath $backup -PathType Leaf) -or -not (Test-Path -LiteralPath $info -PathType Leaf)) { Stop-Here 'the folder given to -RollbackFrom has no backup\com.aula.l99.exe and deploy-info.json' }
    $di = Get-Content -LiteralPath $info -Raw | ConvertFrom-Json
    if ((Sha $backup) -ne [string]$di.backup_sha256) { Stop-Here 'the backup file does not have the hash recorded at the deploy; it was not used' }
    Say ('BACKUP=' + $backup + ' SHA-256 ' + (Sha $backup))
    Say ('THE_RESTORE_WOULD_REPLACE_THE_INSTALLED_FILE (now ' + $installedHash + ') WITH THE BACKUP')
    if ($Confirm -ne 'ROLLBACK-PLUGIN') { Say 'STATUS=DRY_RUN (nothing changed)'; Say ('EVIDENCE=' + $ev); exit 0 }
    $tmp = $installed + '.restore'
    Copy-Item -LiteralPath $backup -Destination $tmp -Force
    if ((Sha $tmp) -ne [string]$di.backup_sha256) { Remove-Item -LiteralPath $tmp -Force; Stop-Here 'the temporary copy did not match; the installed file was not touched' }
    Move-Item -LiteralPath $tmp -Destination $installed -Force
    $after = Sha $installed
    Say ('INSTALLED_AFTER=' + $after + ' equals the backup: ' + ($after -eq [string]$di.backup_sha256))
    Say ('STATUS=' + $(if ($after -eq [string]$di.backup_sha256) { 'ROLLBACK_DONE' } else { 'ROLLBACK_FAILED_CHECK_THE_FILE' }))
    Say 'Start OpenDeck again. Nothing else was changed.'
    Say ('EVIDENCE=' + $ev)
    exit 0
}

# ---- deploy: find and check the new executable
if (-not $NewExe) {
    $cand = @(Get-ChildItem -LiteralPath $la -Directory -Filter 'L99-RS-PLUGIN-R2-*' -ErrorAction SilentlyContinue |
        Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'artifacts\com.aula.l99.NEW.exe') } | Sort-Object LastWriteTime)
    if ($cand.Count -eq 0) { Stop-Here 'no L99-RS-PLUGIN-R2-* evidence folder with artifacts\com.aula.l99.NEW.exe was found (pass -NewExe)' }
    $NewExe = Join-Path $cand[$cand.Count - 1].FullName 'artifacts\com.aula.l99.NEW.exe'
}
if (-not (Test-Path -LiteralPath $NewExe -PathType Leaf)) { Stop-Here ('the new executable was not found: ' + $NewExe) }
$newHash = Sha $NewExe
$newSize = (Get-Item -LiteralPath $NewExe).Length
Say ('NEW_EXE=' + $NewExe)
Say ('NEW_SHA256=' + $newHash + ' size=' + $newSize)
$sumPath = Join-Path (Split-Path -Parent (Split-Path -Parent $NewExe)) 'summary.json'
if (-not (Test-Path -LiteralPath $sumPath -PathType Leaf)) { Stop-Here 'summary.json of the build run was not found next to the artifacts' }
$sj = Get-Content -LiteralPath $sumPath -Raw | ConvertFrom-Json
if (-not [bool]$sj.all_green) { Stop-Here 'the build run was not green' }
if ([string]$sj.deployed -ne 'NO') { Stop-Here 'the build run says it was deployed already' }
try { $recorded = [string]$sj.new_exe.sha256 } catch { $recorded = '' }
if ($recorded -ne $newHash) { Stop-Here 'the executable does not have the hash that the green run recorded' }
if ($newSize -lt 3MB) { Stop-Here 'the new executable is smaller than 3 MB; it does not look like the plugin' }
if (-not (Test-Exe64 $NewExe)) { Stop-Here 'the new file is not a 64-bit Windows program' }
if ($newHash -eq $installedHash) { Stop-Here 'the installed plugin already is this executable' }
$engine = ''
try { $engine = [string]$sj.new_exe.engine + ', inproc ' + [string]$sj.new_exe.inproc } catch { }
Say ('BUILD_RUN_GREEN=YES engine=' + $engine)
Say 'CHECKS_PASSED=YES'
Say ('WOULD: back up the installed file, then replace it with ' + $newHash.Substring(0, 12) + '...')
if ($Confirm -ne 'DEPLOY-PLUGIN') {
    Say 'STATUS=DRY_RUN (nothing changed). To do it, run again with: -Confirm DEPLOY-PLUGIN'
    Say ('EVIDENCE=' + $ev)
    exit 0
}

# ---- backup, replace, verify
$bdir = Join-Path $ev 'backup'
New-Item -ItemType Directory -Path $bdir | Out-Null
$backup = Join-Path $bdir 'com.aula.l99.exe'
Copy-Item -LiteralPath $installed -Destination $backup
if ((Sha $backup) -ne $installedHash) { Stop-Here 'the backup copy does not match the installed file; the installed file was not touched' }
Say ('BACKUP=' + $backup + ' verified')
$tmp = $installed + '.new'
if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Force }
Copy-Item -LiteralPath $NewExe -Destination $tmp
if ((Sha $tmp) -ne $newHash) { Remove-Item -LiteralPath $tmp -Force; Stop-Here 'the temporary copy does not match the new executable; the installed file was not touched' }
Move-Item -LiteralPath $tmp -Destination $installed -Force
$after = Sha $installed
$okAfter = ($after -eq $newHash)
Say ('INSTALLED_AFTER=' + $after + ' equals the new executable: ' + $okAfter)
[ordered]@{ run_id = $runId; installed_path = $installed; backup_sha256 = $installedHash; new_sha256 = $newHash; new_exe = $NewExe; time = (Get-Date -Format 'o') } |
    ConvertTo-Json | Set-Content -LiteralPath (Join-Path $ev 'deploy-info.json') -Encoding utf8NoBOM
$rb = 'pwsh -NoProfile -ExecutionPolicy Bypass -File "' + $PSCommandPath + '" -RollbackFrom "' + $ev + '" -Confirm ROLLBACK-PLUGIN'
Set-Content -LiteralPath (Join-Path $ev 'ROLLBACK.txt') -Value ('Quit OpenDeck first, then run:' + "`n" + $rb) -Encoding utf8NoBOM
Say ('STATUS=' + $(if ($okAfter) { 'DEPLOYED' } else { 'DEPLOY_CHECK_FAILED_RUN_THE_ROLLBACK' }))
Say 'NEXT: start OpenDeck, open http://127.0.0.1:47099/ and look at the tabs (Layout, Home, Skin, Settings, Firmware, Live). Live sending is OFF until you switch it on.'
Say ('ROLLBACK: ' + $rb)
Say ('EVIDENCE=' + $ev)
Say 'DEVICE_IO=NONE FLASH=NONE GIT=NONE L99LIVE_TOUCHED=NO MANIFEST_TOUCHED=NO'
