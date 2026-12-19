#Requires -Version 7
# L99-FIRMWARE-RUNTIME-MIGRATE-R1 : copy-only migration of firmware build inputs into the runtime root.
# Default is dry run. -Apply copies missing files only, never overwrites, stops on conflicts,
# and rolls back everything it created if any later step fails.
param(
  [string]$RuntimeRoot = (Join-Path $env:APPDATA 'L99Live'),
  [string]$HistoricalBase = '',
  [string]$SourceRepoDir = '',
  [string]$SourceAssetsDir = '',
  [string]$FontSourceDir = '',
  [string]$ReportPath = '',
  [switch]$Apply
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$BaseSha = '77C3FAA688F17B769DD8A37F078BA7A9F03372F2BF16F6C3E7D0BC562451417B'
$BaseSize = 127599044
$BaseCrc = '1B424778'
$FontSha = @{ 'Inter-Variable.ttf' = '29160A80FF49DDCAB2C97711247E08B1FAB27A484A329CE8B813D820DC559031'; 'JetBrainsMono-Variable.ttf' = '48715A42EC242C21E9F02692891E147D022299A52E48D5E413E1A942193FFEDA' }
$created = [System.Collections.Generic.List[string]]::new()
$actions = [System.Collections.Generic.List[object]]::new()
$cfgBackup = ''
function Sha([string]$p) { (Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash.ToUpperInvariant() }
function Act([string]$kind, [string]$src, [string]$dst, [string]$state, [string]$sha) { $actions.Add([pscustomobject]@{ kind = $kind; source = $src; dest = $dst; state = $state; sha256 = $sha }) }
function CopyNew([string]$kind, [string]$src, [string]$dst) {
  $s = Sha $src
  if (Test-Path -LiteralPath $dst) {
    $d = Sha $dst
    if ($d -ne $s) { throw "CONFLICT $kind : $dst exists with different SHA ($d vs $s)" }
    Act $kind $src $dst 'ALREADY_PRESENT' $s; return
  }
  if ($Apply) {
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $dst) | Out-Null
    Copy-Item -LiteralPath $src -Destination $dst; $created.Add($dst)
    if ((Sha $dst) -ne $s) { throw "COPY_VERIFY_FAILED $dst" }
    Act $kind $src $dst 'COPIED' $s
  } else { Act $kind $src $dst 'WOULD_COPY' $s }
}
$result = 'BLOCKED'; $err = ''
try {
  if (-not (Test-Path -LiteralPath $RuntimeRoot)) { if ($Apply) { New-Item -ItemType Directory -Force -Path $RuntimeRoot | Out-Null } }
  $cfgPath = Join-Path $RuntimeRoot 'designer.json'
  $cfg = $null
  if (Test-Path -LiteralPath $cfgPath) { $cfg = Get-Content -Raw -LiteralPath $cfgPath | ConvertFrom-Json -AsHashtable }
  $rtProject = Join-Path $RuntimeRoot 'project'
  $rtAssets = Join-Path $RuntimeRoot 'assets'
  if ($SourceRepoDir -eq '') { $SourceRepoDir = if ($cfg -and $cfg.ContainsKey('repo_dir') -and $cfg['repo_dir']) { [string]$cfg['repo_dir'] } else { $rtProject } }
  if ($SourceAssetsDir -eq '') { $SourceAssetsDir = if ($cfg -and $cfg.ContainsKey('assets_dir') -and $cfg['assets_dir']) { [string]$cfg['assets_dir'] } else { $rtAssets } }
  # 1. BASE
  $baseDir = Join-Path $RuntimeRoot 'firmware\base'
  $baseBin = Join-Path $baseDir 'screen_base.bin'
  $baseMan = Join-Path $baseDir 'base_manifest.json'
  if (Test-Path -LiteralPath $baseBin) {
    $b = Sha $baseBin
    if ($b -ne $BaseSha) { throw "CONFLICT BASE: $baseBin SHA $b" }
    Act 'BASE' '' $baseBin 'ALREADY_PRESENT' $b
  } else {
    if ($HistoricalBase -eq '' -or -not (Test-Path -LiteralPath $HistoricalBase)) { throw "BASE missing and -HistoricalBase not found: $HistoricalBase" }
    $len = (Get-Item -LiteralPath $HistoricalBase).Length
    if ($len -ne $BaseSize) { throw "Historical BASE size $len != $BaseSize" }
    CopyNew 'BASE' $HistoricalBase $baseBin
  }
  if (-not (Test-Path -LiteralPath $baseMan)) {
    $man = [ordered]@{ schema = 1; file = 'screen_base.bin'; base_sha256 = $BaseSha; size = $BaseSize; screen_crc32 = $BaseCrc; provenance = 'L99 4x4 base (historical local_analysis); migrated by L99-FIRMWARE-RUNTIME-MIGRATE-R1' }
    if ($Apply) { ($man | ConvertTo-Json) | Set-Content -LiteralPath $baseMan -Encoding ascii; $created.Add($baseMan); Act 'BASE_MANIFEST' '' $baseMan 'WRITTEN' '' } else { Act 'BASE_MANIFEST' '' $baseMan 'WOULD_WRITE' '' }
  } else { Act 'BASE_MANIFEST' '' $baseMan 'ALREADY_PRESENT' '' }
  # 2. global skin assignments
  $skinSrc = Join-Path $SourceRepoDir 'assets\opendeck\global_skin_assignments.json'
  $skinDst = Join-Path $rtProject 'assets\opendeck\global_skin_assignments.json'
  if ([IO.Path]::GetFullPath($skinSrc) -ieq [IO.Path]::GetFullPath($skinDst)) { Act 'SKIN' $skinSrc $skinDst 'IN_PLACE' $(if (Test-Path -LiteralPath $skinDst) { Sha $skinDst } else { '' }) }
  elseif (Test-Path -LiteralPath $skinSrc) { CopyNew 'SKIN' $skinSrc $skinDst }
  else { Act 'SKIN' $skinSrc $skinDst 'SOURCE_MISSING' '' }
  # 3. custom assets (top-level files only)
  if ([IO.Path]::GetFullPath($SourceAssetsDir).TrimEnd('\') -ieq [IO.Path]::GetFullPath($rtAssets).TrimEnd('\')) { Act 'ASSETS' $SourceAssetsDir $rtAssets 'IN_PLACE' '' }
  elseif (Test-Path -LiteralPath $SourceAssetsDir) {
    $files = @(Get-ChildItem -LiteralPath $SourceAssetsDir -File)
    foreach ($f in $files) { CopyNew 'ASSET' $f.FullName (Join-Path $rtAssets $f.Name) }
    if ($files.Count -eq 0) { Act 'ASSETS' $SourceAssetsDir $rtAssets 'SOURCE_EMPTY' '' }
  } else { Act 'ASSETS' $SourceAssetsDir $rtAssets 'SOURCE_MISSING' '' }
  # 4. fonts
  $fontDir = Join-Path $RuntimeRoot 'runtime\fonts'
  foreach ($k in @($FontSha.Keys | Sort-Object)) {
    $dst = Join-Path $fontDir $k
    if (Test-Path -LiteralPath $dst) {
      $d = Sha $dst
      if ($d -ne $FontSha[$k]) { throw "CONFLICT FONT $dst SHA $d" }
      Act 'FONT' '' $dst 'ALREADY_PRESENT' $d
    } else {
      if ($FontSourceDir -eq '') { throw "FONT $k missing and -FontSourceDir not given" }
      $src = Join-Path $FontSourceDir $k
      if ((Sha $src) -ne $FontSha[$k]) { throw "FONT source SHA mismatch $src" }
      CopyNew 'FONT' $src $dst
    }
  }
  # 5. designer.json -> runtime paths
  $needCfg = $true
  if ($cfg -and $cfg.ContainsKey('repo_dir') -and $cfg.ContainsKey('assets_dir')) {
    $needCfg = -not (([string]$cfg['repo_dir']) -ieq $rtProject -and ([string]$cfg['assets_dir']) -ieq $rtAssets)
  }
  if ($needCfg) {
    if ($Apply) {
      if (Test-Path -LiteralPath $cfgPath) { $cfgBackup = "$cfgPath.pre-migrate-r1.bak"; if (Test-Path -LiteralPath $cfgBackup) { throw "Backup already exists: $cfgBackup" }; Copy-Item -LiteralPath $cfgPath -Destination $cfgBackup; $created.Add($cfgBackup) }
      if ($null -eq $cfg) { $cfg = @{} }
      $cfg['repo_dir'] = $rtProject; $cfg['assets_dir'] = $rtAssets
      New-Item -ItemType Directory -Force -Path $rtProject, $rtAssets | Out-Null
      ($cfg | ConvertTo-Json -Depth 20) | Set-Content -LiteralPath $cfgPath -Encoding utf8NoBOM
      Act 'DESIGNER_JSON' '' $cfgPath 'UPDATED' ''
    } else { Act 'DESIGNER_JSON' '' $cfgPath 'WOULD_UPDATE' '' }
  } else { Act 'DESIGNER_JSON' '' $cfgPath 'ALREADY_RUNTIME' '' }
  $result = if ($Apply) { 'APPLIED' } else { 'DRY_RUN' }
} catch {
  $err = $_.Exception.Message
  if ($Apply) {
    if ($cfgBackup -ne '' -and (Test-Path -LiteralPath $cfgBackup)) { Copy-Item -LiteralPath $cfgBackup -Destination $cfgPath -Force }
    foreach ($c in @($created.ToArray())) { if (Test-Path -LiteralPath $c) { Remove-Item -LiteralPath $c -Force } }
    $err = "$err (rolled back $(@($created.ToArray()).Count) created files)"
  }
}
$rep = [ordered]@{ tool = 'L99-FIRMWARE-RUNTIME-MIGRATE-R1'; runtime = $RuntimeRoot; apply = [bool]$Apply; result = $result; error = $err; actions = @($actions.ToArray()) }
$json = $rep | ConvertTo-Json -Depth 6
if ($ReportPath -ne '') { $json | Set-Content -LiteralPath $ReportPath -Encoding ascii }
@($actions.ToArray()) | ForEach-Object { '{0,-14} {1,-16} {2}' -f $_.kind, $_.state, $_.dest }
"RESULT=$result"
if ($err) { "ERROR=$err" }
if ($result -eq 'BLOCKED') { exit 2 }
