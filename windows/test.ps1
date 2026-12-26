# Проверка на настоящей Windows: VPN работает, исключения идут мимо, сбой не оставляет без интернета.
$ErrorActionPreference = 'Stop'
$dir = "$env:ProgramFiles\KR4V3R"
$svc = "$dir\kr4v3r-service.exe"
$curl = "$env:SystemRoot\System32\curl.exe"
$direct = "$env:RUNNER_TEMP\curl-direct.exe"
$script:failed = @()

function Ask($what) { (& $svc ask $what) | ConvertFrom-Json }
function Send($object) { ($object | ConvertTo-Json -Depth 6 -Compress) | & $svc ask - | ConvertFrom-Json }
function Trace($exe, $family = '-4') {
  $text = & $exe $family -s -m 15 https://www.cloudflare.com/cdn-cgi/trace
  $t = @{}; foreach ($line in $text) { $k, $v = $line -split '=', 2; $t[$k] = $v }
  $t
}
function Check($name, $ok, $note = '') {
  if ($ok) { Write-Host "OK    $name $note" } else { Write-Host "FAIL  $name $note"; $script:failed += $name }
}
function Wait-On($seconds) {
  $until = (Get-Date).AddSeconds($seconds)
  do { Start-Sleep -Milliseconds 500; try { $s = (Ask status).status } catch { $s = $null } } while ($s.phase -ne 'on' -and (Get-Date) -lt $until)
  $s
}

try {
  Copy-Item $curl $direct -Force
  $before = Trace $curl
  Check 'интернет без VPN' ($before.warp -eq 'off')

  Ask connect | Out-Null
  $s = Wait-On 90
  Check 'VPN подключился' ($s.phase -eq 'on') "$($s.phase) $($s.transport) $($s.rtt_ms) мс $($s.error)"
  $t = Trace $curl
  Check 'трафик идёт через WARP' ($t.warp -eq 'on')
  Check 'адрес сменился' ($t.ip -and $t.ip -ne $before.ip)
  $t = Trace $curl '-6'
  Check 'IPv6 через WARP' ($t.warp -eq 'on')
  $dns = Resolve-DnsName example.com -Type A -DnsOnly -ErrorAction SilentlyContinue
  Check 'имена сайтов находятся' ([bool]$dns)
  $speed = & $curl -4 -s -m 60 -o NUL -w '%{size_download} %{speed_download}' 'https://speed.cloudflare.com/__down?bytes=50000000'
  Check 'большая загрузка через VPN' ($speed -like '50000000 *') $speed

  $settings = (Ask get_settings).settings
  $settings.exclusions = @(@{ name = 'curl'; path = $direct })
  Send @{ cmd = 'set_settings'; settings = $settings } | Out-Null
  $t = Trace $direct
  Check 'исключённая программа идёт мимо VPN' ($t.warp -eq 'off' -and $t.ip -eq $before.ip) "warp=$($t.warp)"
  $t = Trace $curl
  Check 'остальные остались в VPN' ($t.warp -eq 'on')
  $speed = & $direct -4 -s -m 60 -o NUL -w '%{size_download} %{speed_download}' 'https://speed.cloudflare.com/__down?bytes=50000000'
  Check 'большая загрузка мимо VPN' ($speed -like '50000000 *') $speed
  $h3 = & $direct --version | Select-String HTTP3
  Write-Host "curl HTTP3: $([bool]$h3)"

  Stop-Process -Name kr4v3r-service -Force
  Start-Sleep -Milliseconds 700
  $t = Trace $curl
  Check 'после сбоя службы интернет есть' ([bool]$t.ip) "warp=$($t.warp)"
  $s = Wait-On 60
  Check 'служба поднялась и вернула VPN' ($s.phase -eq 'on') $s.phase

  Ask disconnect | Out-Null
  Start-Sleep 4
  $t = Trace $curl
  Check 'после отключения всё как было' ($t.warp -eq 'off' -and $t.ip -eq $before.ip)
  Check 'адаптер убран' (-not (Get-NetAdapter -Name KR4V3R -ErrorAction SilentlyContinue))
} finally {
  try { Ask disconnect | Out-Null; (Ask logs).lines } catch { Write-Host "служба не отвечает: $_" }
}
if ($script:failed) { throw "Не прошло: $($script:failed -join '; ')" }
