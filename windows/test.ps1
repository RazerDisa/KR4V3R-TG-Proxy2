# Проверка на настоящей Windows: VPN работает, выбор программ действует, сбой не оставляет без интернета.
$ErrorActionPreference = 'Stop'
$dir = "$env:ProgramFiles\KR4V3R"
$svc = "$dir\kr4v3r-service.exe"
$curl = "$env:SystemRoot\System32\curl.exe"
$chosen = "$env:RUNNER_TEMP\curl-vpn.exe"
$script:failed = @()

function Ask($what) { (& $svc ask $what) | ConvertFrom-Json }
function Send($object) { ($object | ConvertTo-Json -Depth 6 -Compress) | & $svc ask - | ConvertFrom-Json }
# Большой файл должен прийти целиком. Сайт замера скорости иногда отказывает общим
# адресам WARP; только при явном отказе (4xx, 5xx) берём другой файл, обрыв не прощается.
function Check-Download($name, $exe) {
  $out = '%{http_code} %{size_download} %{speed_download}'
  $got = & $exe -4 -s -m 60 -o NUL -w $out 'https://speed.cloudflare.com/__down?bytes=50000000'
  $ok = $got -like '200 50000000 *'
  if ($got -match '^[45]\d\d ') {
    Write-Host "      сайт замера отказал: $got"
    $got = & $exe -4 -s -L -m 60 -o NUL -w $out 'https://github.com/RazerDisa/KR4V3R-TG-Proxy2/releases/download/v1.1.2/KR4V3R-1.1.2%2B4-arm64.apk'
    $ok = $got -like '200 31226101 *'
  }
  Check $name $ok $got
}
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

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
function Shot($name) {
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $image = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  [System.Drawing.Graphics]::FromImage($image).CopyFromScreen(0, 0, 0, 0, $image.Size)
  $image.Save("$PSScriptRoot\dist\$name.png")
  # Доля ярко-красных точек: по ней видно, что окно нарисовалось и затмение горит.
  $red = 0; $all = 0
  for ($x = 0; $x -lt $b.Width; $x += 4) { for ($y = 0; $y -lt $b.Height; $y += 4) {
    $p = $image.GetPixel($x, $y); $all++
    if ($p.R -gt 170 -and $p.G -lt 90 -and $p.B -lt 90) { $red++ }
  } }
  [math]::Round(1000 * $red / $all, 2)
}
function Run-Setup($file) {
  $p = Start-Process $file /S -PassThru
  if (-not $p.WaitForExit(120000)) { throw "$file завис" }
  $p.ExitCode
}
$setup = (Get-ChildItem "$PSScriptRoot\dist\*-Setup.exe").FullName

try {
  Check 'установщик' ((Run-Setup $setup) -eq 0)
  Check 'служба работает' ((Get-Service KR4V3RVPN).Status -eq 'Running')
  Start-Sleep 12
  $app = Get-Process KR4V3R -ErrorAction SilentlyContinue
  Check 'окно открылось после тихой установки' ([bool]$app)
  if (-not $app) { Start-Process "$dir\KR4V3R.exe"; Start-Sleep 10 }
  $dark = Shot '1-start'
  Start-Process "$dir\KR4V3R.exe"; Start-Sleep 3
  Check 'вторая копия не запускается' (@(Get-Process KR4V3R -ErrorAction SilentlyContinue).Count -eq 1)
  $rights = (icacls "$env:ProgramData\KR4V3R") -join ' '
  Check 'папка с ключом закрыта от обычных пользователей' ($rights -notmatch 'Users|Everyone')
  Copy-Item $curl $chosen -Force
  $before = Trace $curl
  Check 'интернет без VPN' ($before.warp -eq 'off')

  Ask connect | Out-Null
  $s = Wait-On 90
  Check 'VPN подключился' ($s.phase -eq 'on') "$($s.phase) $($s.transport) $($s.rtt_ms) мс $($s.error)"
  $t = Trace $curl
  Check 'трафик идёт через WARP' ($t.warp -eq 'on')
  Check 'адрес сменился' ($t.ip -and $t.ip -ne $before.ip)
  # Умный DNS намеренно отдаёт сайты только по IPv4, поэтому IPv6 проверяется по адресу.
  $v6 = (& $curl -s -m 15 'https://[2606:4700:4700::1111]/cdn-cgi/trace') -join ' '
  Check 'IPv6 через WARP' ($v6 -match 'warp=on')
  $dns = Resolve-DnsName example.com -Type A -DnsOnly -ErrorAction SilentlyContinue
  Check 'имена сайтов находятся' ([bool]$dns)
  Check-Download 'большая загрузка через VPN' $curl

  Start-Sleep 3; $lit = Shot '2-on'
  Check 'окно нарисовано, затмение загорается' ($lit -gt $dark + 2) "$dark -> $lit"
  # Выбираем одну программу: VPN остаётся только у неё.
  $settings = (Ask get_settings).settings
  $settings.programs = @(@{ name = 'curl'; path = $chosen })
  Send @{ cmd = 'set_settings'; settings = $settings } | Out-Null
  $t = Trace $chosen
  Check 'выбранная программа идёт через VPN' ($t.warp -eq 'on') "warp=$($t.warp)"
  $t = Trace $curl
  Check 'остальные идут напрямую' ($t.warp -eq 'off' -and $t.ip -eq $before.ip) "warp=$($t.warp)"
  Check-Download 'большая загрузка выбранной программы' $chosen
  Check-Download 'большая загрузка напрямую' $curl
  # Сервер Google отвечает адресом, с которого пришёл запрос UDP.
  $lookup = "$env:RUNNER_TEMP\nslookup-vpn.exe"
  Copy-Item "$env:SystemRoot\System32\nslookup.exe" $lookup -Force
  $settings.programs = @(@{ name = 'curl'; path = $chosen }, @{ name = 'nslookup'; path = $lookup })
  Send @{ cmd = 'set_settings'; settings = $settings } | Out-Null
  $ask = '-type=txt', 'o-o.myaddr.l.google.com', '216.239.32.10'
  $seen = (& nslookup.exe @ask 2>$null) -join ' '
  Check 'UDP остальных программ идёт напрямую' ($seen -match [regex]::Escape($before.ip))
  $seen = (& $lookup @ask 2>$null) -join ' '
  Check 'UDP выбранной программы не выдаёт адрес' ($seen -and $seen -notmatch [regex]::Escape($before.ip))
  $settings.only_selected = $false
  Send @{ cmd = 'set_settings'; settings = $settings } | Out-Null
  Check 'переключатель возвращает VPN всем' ((Trace $curl).warp -eq 'on')
  $settings.only_selected = $true
  Send @{ cmd = 'set_settings'; settings = $settings } | Out-Null

  Stop-Process -Name kr4v3r-service -Force
  Start-Sleep -Milliseconds 700
  $t = Trace $curl
  Check 'после сбоя службы интернет есть' ([bool]$t.ip) "warp=$($t.warp)"
  $s = Wait-On 60
  Check 'служба поднялась и вернула VPN' ($s.phase -eq 'on' -and (Trace $chosen).warp -eq 'on') $s.phase

  # Обновление поверх включённого VPN
  Check 'установка поверх' ((Run-Setup $setup) -eq 0)
  $kept = (Ask get_settings).settings.programs
  Check 'настройки сохранились' (@($kept).Count -eq 2)
  Ask connect | Out-Null
  $s = Wait-On 60
  Check 'VPN работает после обновления' ($s.phase -eq 'on' -and (Trace $chosen).warp -eq 'on') $s.phase

  Ask disconnect | Out-Null
  Start-Sleep 4
  $t = Trace $curl
  Check 'после отключения всё как было' ($t.warp -eq 'off' -and $t.ip -eq $before.ip)
  Check 'адаптер убран' (-not (Get-NetAdapter -Name KR4V3R -ErrorAction SilentlyContinue))
} finally {
  try { Ask disconnect | Out-Null } catch { Write-Host "служба не отвечает: $_" }
  Get-Content "$env:ProgramData\KR4V3R\service.log" -ErrorAction SilentlyContinue
}
# Копия удалятора NSIS работает отдельно, поэтому ждём исчезновения папки.
Start-Process "$dir\uninstall.exe" /S -Wait
for ($i = 0; $i -lt 40 -and (Test-Path $dir); $i++) { Start-Sleep 1 }
Check 'удаление убирает файлы' (-not (Test-Path $dir) -and -not (Test-Path "$env:ProgramData\KR4V3R"))
Check 'удаление убирает службу' (-not (Get-Service KR4V3RVPN -ErrorAction SilentlyContinue))
Check 'интернет после удаления' ([bool](Trace $curl).ip)
if ($script:failed) { throw "Не прошло: $($script:failed -join '; ')" }
