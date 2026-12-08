# Ported from the legacy UX34 native test; runs only on an empty disposable Windows CI profile.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$logDir = Join-Path $env:RUNNER_TEMP 'mirror-cloud-native-acceptance'
New-Item -ItemType Directory -Force -Path $logDir | Out-Null
$log = Join-Path $logDir 'native-results.txt'
function Report([string]$message) {
  Write-Host $message
  Add-Content -LiteralPath $log -Value $message -Encoding utf8
}
$dataDir = Join-Path $env:APPDATA 'dev.multicloud.publisher'
$dbPath = Join-Path $dataDir 'publisher.sqlite3'
# An earlier workflow step launches the same executable to prove the window appears, and that run
# creates this data directory. This script needs a clean profile to prove first-run DB creation, so
# it must reset the directory rather than refuse: refusing here made the gate fail 7 seconds in on
# a disposable runner that had never persisted anything the operator cared about. The runner is
# labelled disposable by the workflow, so deleting this state cannot destroy user data.
if (Test-Path -LiteralPath $dataDir) {
  Remove-Item -LiteralPath $dataDir -Recurse -Force -ErrorAction Stop
  Report "RESET_EXISTING_APP_DATA: removed $dataDir left by an earlier launch step"
}
if (Test-Path -LiteralPath $dataDir) { throw "Refusing to test against existing app data: $dataDir" }
$binDir = Join-Path $env:GITHUB_WORKSPACE 'target\release'
$exe = @(Get-ChildItem -LiteralPath $binDir -File -Filter '*.exe' |
  Where-Object { $_.Name -like '*image-hosting-platform*' -or $_.Name -like '*multicloud*' })
if ($exe.Count -ne 1) { throw "Expected exactly one native app EXE, found $($exe.Count)" }
Report "APP_PATH: $($exe[0].FullName)"
Report "DB_PATH: $dbPath"
$procs = @()
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class MirrorWindowBounds {
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
  [StructLayout(LayoutKind.Sequential)] public struct MonitorInfo { public int Size; public Rect Monitor, Work; public uint Flags; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Rect rect);
  [DllImport("user32.dll")] public static extern IntPtr MonitorFromWindow(IntPtr window, uint flags);
  [DllImport("user32.dll", CharSet=CharSet.Auto)] public static extern bool GetMonitorInfo(IntPtr monitor, ref MonitorInfo info);
  [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
}
'@
function Assert-InitialWindowBounds([IntPtr]$handle, [string]$name) {
  $previous = [MirrorWindowBounds]::SetThreadDpiAwarenessContext([IntPtr](-4))
  try {
    $rect = [MirrorWindowBounds+Rect]::new()
    $info = [MirrorWindowBounds+MonitorInfo]::new()
    $info.Size = [Runtime.InteropServices.Marshal]::SizeOf($info)
    $monitor = [MirrorWindowBounds]::MonitorFromWindow($handle, 2)
    if (-not [MirrorWindowBounds]::GetWindowRect($handle, [ref]$rect) -or -not [MirrorWindowBounds]::GetMonitorInfo($monitor, [ref]$info)) { throw 'Native window/monitor bounds unavailable' }
    $work = $info.Work
    $rw = ($rect.Right - $rect.Left) / [double]($work.Right - $work.Left)
    $rh = ($rect.Bottom - $rect.Top) / [double]($work.Bottom - $work.Top)
    if ($rect.Left -lt $work.Left -or $rect.Top -lt $work.Top -or $rect.Right -gt $work.Right -or $rect.Bottom -gt $work.Bottom) { throw 'Initial native window exceeds monitor work area' }
    if ([Math]::Abs($rw - 0.8) -gt 0.03 -or [Math]::Abs($rh - 0.8) -gt 0.03) { throw "Initial window ratio differs from 80%: $rw / $rh" }
    Report "NATIVE_WINDOW_BOUNDS_$($name): within_work_area=1 width_ratio=$rw height_ratio=$rh"
  } finally {
    if ($previous -ne [IntPtr]::Zero) { [void][MirrorWindowBounds]::SetThreadDpiAwarenessContext($previous) }
  }
}
function Stop-Native($p) {
  if ($null -eq $p) { return }
  $live = Get-Process -Id $p.Id -ErrorAction SilentlyContinue
  if ($null -ne $live) {
    Stop-Process -Id $live.Id -Force -ErrorAction SilentlyContinue
    Wait-Process -Id $live.Id -Timeout 10 -ErrorAction SilentlyContinue
  }
  # The app installs `tauri_plugin_single_instance`, which makes a second launch exit immediately
  # while the first instance still owns the instance lock. Force-killing the process does not free
  # that lock instantly, so a relaunch issued right after a kill is refused and dies before it can
  # create a window - which reads as "process exited before readiness". Wait for the process object
  # to actually disappear, then give the OS a moment to release the name, before starting the next
  # instance.
  for ($i = 0; $i -lt 40; $i++) {
    if ($null -eq (Get-Process -Id $p.Id -ErrorAction SilentlyContinue)) { break }
    Start-Sleep -Milliseconds 250
  }
  Start-Sleep -Milliseconds 1500
}
function Start-Native([string]$name) {
  $p = Start-Process -FilePath $exe[0].FullName -PassThru
  $script:procs += $p
  $window = $false
  $dbCreated = $false
  for ($i=0; $i -lt 80; $i++) {
    Start-Sleep -Milliseconds 500
    $live = Get-Process -Id $p.Id -ErrorAction SilentlyContinue
    if ($null -eq $live) {
      # Carry the observation that distinguishes the plausible causes: whether the process exited on
      # its own (code present -> it chose to quit, e.g. a single-instance refusal or a startup error)
      # or disappeared after creating a database, and whether the DB existed at that moment.
      $p.Refresh()
      $exitCode = if ($p.HasExited) { $p.ExitCode } else { 'unknown' }
      $dbAtExit = Test-Path -LiteralPath $script:dbPath
      throw "$name native process exited before readiness after $($i + 1) polls (exitCode=$exitCode, dbPresent=$dbAtExit, exe=$($exe[0].Name))"
    }
    $dbCreated = Test-Path -LiteralPath $script:dbPath
    if ($live.MainWindowHandle -ne [IntPtr]::Zero -and $live.MainWindowTitle -like '*Mirror Cloud*') {
      $window = $true
    }
    if ($dbCreated -and $window) { break }
  }
  if (-not $dbCreated) {
    $found = @(Get-ChildItem -Path $env:APPDATA -File -Filter 'publisher.sqlite3' -Recurse -ErrorAction SilentlyContinue | Select-Object -ExpandProperty FullName)
    throw "$name DB not created at expected path; other matches: $($found -join ',')"
  }
  if (-not $window) { throw "$name SQLite created but native UI window was not observed; cannot claim GUI launch" }
  Assert-InitialWindowBounds $live.MainWindowHandle $name
  Report "NATIVE_WINDOW_$($name): pass"
  Report "NATIVE_DB_$($name): pass"
  return $p
}
$py = Join-Path $logDir 'sqlite_marker.py'
@'
import sqlite3,sys
path,action=sys.argv[1:3]
with sqlite3.connect(path,timeout=10) as con:
    if con.execute("PRAGMA integrity_check").fetchone()[0] != "ok":
        raise SystemExit("SQLite failed integrity_check")
    if action=="write":
        con.execute("CREATE TABLE IF NOT EXISTS qa_native_smoke(key TEXT PRIMARY KEY,value TEXT NOT NULL)")
        con.execute("INSERT OR REPLACE INTO qa_native_smoke VALUES('restart','native-main-ci')")
        con.commit()
    elif action=="read":
        row=con.execute("SELECT value FROM qa_native_smoke WHERE key='restart'").fetchone()
        if row != ('native-main-ci',):
            raise SystemExit("SQLite marker not preserved across restart: "+str(row))
    else: raise SystemExit("unknown action")
print("SQLITE_"+action.upper()+"_PASS")
'@ | Set-Content -LiteralPath $py -Encoding utf8
try {
  $first = Start-Native 'FIRST'
  Stop-Native $first
  & python $py $dbPath write 2>&1 | Tee-Object -FilePath (Join-Path $logDir 'sqlite-write.log')
  if ($LASTEXITCODE -ne 0) { throw 'SQLite fixture insert failed' }
  $second = Start-Native 'SECOND'
  Stop-Native $second
  & python $py $dbPath read 2>&1 | Tee-Object -FilePath (Join-Path $logDir 'sqlite-read.log')
  if ($LASTEXITCODE -ne 0) { throw 'SQLite integrity or persistence check failed' }
  Report 'NATIVE_TAURI_GATE windows=2 sqlite=2 persisted=1 failed=0'
} catch {
  # The failure text used to live only in an uploaded artifact, while the check run carried nothing
  # but "Process completed with exit code 1." — so diagnosing this gate required repository read
  # access to download the artifact. Emit the reason as a workflow command instead: it becomes a
  # check-run annotation that any reader of the public API can see, and it names the step that threw.
  $reason = $_.Exception.Message
  # A startup panic in a release build has no console to write to; the app records it here so the
  # actual cause travels with the failure instead of being inferred from the exit code. The app and
  # this script do not necessarily agree on which temp directory is "$env:TEMP": on GitHub Actions
  # RUNNER_TEMP is D:\a\_temp while a process inherits TEMP from the user profile, so check both
  # instead of assuming one.
  $panicCandidates = @(
    (Join-Path $logDir 'startup-panic.txt'),
    (Join-Path (Join-Path $env:TEMP 'mirror-cloud-native-acceptance') 'startup-panic.txt'),
    (Join-Path (Join-Path $env:LOCALAPPDATA 'Temp\mirror-cloud-native-acceptance') 'startup-panic.txt')
  ) | Where-Object { $_ } | Select-Object -Unique
  foreach ($panicFile in $panicCandidates) {
    if (-not (Test-Path -LiteralPath $panicFile)) { continue }
    $panic = (Get-Content -LiteralPath $panicFile -Raw).Trim()
    Report "NATIVE_STARTUP_PANIC: $panic (from $panicFile)"
    # Workflow commands need one line: a multi-line payload truncates the annotation.
    $flat = $panic -replace "`r?`n", ' | '
    Write-Host "::error title=native startup panic::$flat"
    break
  }
  $progress = @($procs | ForEach-Object { $_.Id }) -join ','
  Report "NATIVE_TAURI_FAILURE: $reason"
  Write-Host "::error title=native acceptance failed::NATIVE_TAURI_FAILURE: $reason (pids=$progress)"
  throw
} finally {
  foreach ($p in $procs) { Stop-Native $p }
}
