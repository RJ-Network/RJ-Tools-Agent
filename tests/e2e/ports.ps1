# Which TCP ports of a process and all its descendants accept a connection?
# On this PC Windows reports a real listener as "Listen" under PID 0 (or not at all), while the owning process
# only gets a row with an empty state. Filtering on State=Listen therefore finds nothing, ever. So: take every
# socket of the tree that has no remote peer and try to connect to it.
# LIMITS: one snapshot (a short-lived or later port is missed); a connect error or 700 ms timeout counts as
# "not accepting"; a grandchild whose parent already exited is not walked; a socket with no row under its owner
# is invisible; named pipes are not looked at here (the agent pipe is checked in agent-tests.mjs with
# pipe-acl.ps1; the web engine's own internal pipes are not audited). UDP endpoints are listed, not probed.
# Needs node on PATH for the control.
param([int]$root)
function Get-Tree([int]$from, $all) {
  $ids = [System.Collections.Generic.List[int]]@($from)
  for ($i = 0; $i -lt $ids.Count; $i++) {
    # A real child is never older than its parent (Windows reuses process ids and keeps dead parent ids).
    $born = ($all | Where-Object { $_.ProcessId -eq $ids[$i] }).CreationDate
    foreach ($p in $all) { if ($p.ParentProcessId -eq $ids[$i] -and $p.CreationDate -ge $born -and $p.ProcessId -ne $PID -and -not $ids.Contains([int]$p.ProcessId)) { $ids.Add([int]$p.ProcessId) } }
  }
  ,$ids
}
function Test-Accepts([string]$address, [int]$port) {
  $target = if ($address -in '0.0.0.0', '127.0.0.1') { '127.0.0.1' } elseif ($address -in '::', '::1') { '::1' } else { $address }
  $client = [Net.Sockets.TcpClient]::new([Net.IPAddress]::Parse($target).AddressFamily)
  try { return ($client.ConnectAsync($target, $port).Wait(700) -and $client.Connected) } catch { return $false } finally { $client.Dispose() }
}
function Get-Accepting($ids) {
  $mine = @(Get-NetTCPConnection -ErrorAction SilentlyContinue | Where-Object { $ids -contains [int]$_.OwningProcess -and $_.RemotePort -eq 0 })
  $candidates = @($mine | Sort-Object LocalAddress, LocalPort -Unique)
  [pscustomobject]@{ candidates = $candidates.Count; accepting = @($candidates | Where-Object { Test-Accepts $_.LocalAddress $_.LocalPort }) }
}

# Built-in positive control: a CHILD process of this script listening on 127.0.0.1 and on ::1. It proves the
# tree walk, IPv4 and IPv6. If either is not found the result below means nothing.
$info = [Diagnostics.ProcessStartInfo]::new('node')
$info.UseShellExecute = $false; $info.RedirectStandardOutput = $true; $info.CreateNoWindow = $true
$info.ArgumentList.Add('-e')
$info.ArgumentList.Add("const n=require('net');const a=n.createServer().listen(0,'127.0.0.1',()=>{const b=n.createServer().listen(0,'::1',()=>console.log(a.address().port+' '+b.address().port))});setTimeout(()=>process.exit(0),60000)")
$detectorOk = $false
$controlProcess = [Diagnostics.Process]::Start($info)
try {
  $ports = $controlProcess.StandardOutput.ReadLine() -split ' ' | ForEach-Object { [int]$_ }
  $snapshot = Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,CreationDate
  $controlTree = Get-Tree $PID $snapshot
  $hits = (Get-Accepting $controlTree).accepting
  $v4 = [bool]($hits | Where-Object { $_.LocalPort -eq $ports[0] -and $_.LocalAddress -eq '127.0.0.1' })
  $v6 = [bool]($hits | Where-Object { $_.LocalPort -eq $ports[1] -and $_.LocalAddress -eq '::1' })
  $detectorOk = $controlTree.Contains($controlProcess.Id) -and $v4 -and $v6
} finally { if (-not $controlProcess.HasExited) { $controlProcess.Kill() }; $controlProcess.WaitForExit(5000) | Out-Null }

$all = Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,Name,CommandLine,CreationDate
$ids = Get-Tree $root $all
$tree = $all | Where-Object { $ids.Contains([int]$_.ProcessId) }
$found = Get-Accepting $ids
[pscustomobject]@{
  processes = @($tree | Group-Object Name | ForEach-Object { "$($_.Name) x$($_.Count)" })
  detector_ok = $detectorOk
  sockets_without_peer_tried = $found.candidates
  tcp_listen = @($found.accepting | ForEach-Object { $o = $_.OwningProcess; "$($_.LocalAddress):$($_.LocalPort) pid $o $(($tree | Where-Object { $_.ProcessId -eq $o }).Name)" })
  udp = @(Get-NetUDPEndpoint -ErrorAction SilentlyContinue | Where-Object { $ids.Contains([int]$_.OwningProcess) } | ForEach-Object { "$($_.LocalAddress):$($_.LocalPort) pid $($_.OwningProcess)" })
  remote_debugging_flag = [bool]($tree | Where-Object { $_.CommandLine -match 'remote-debugging' })
  webview2_args_env = "$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"
} | ConvertTo-Json -Compress
exit 0
