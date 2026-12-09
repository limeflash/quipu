# Install Quipu on Windows:
#   irm https://raw.githubusercontent.com/limeflash/quipu/main/install.ps1 | iex
# Downloads the latest release, checks it against SHA256SUMS.txt, puts the
# program and its page in %USERPROFILE%\.local\bin and creates the space
# `personal`. $env:QUIPU_VERSION = 'v0.2.0' picks a release.
$ErrorActionPreference = 'Stop'

$repo = 'limeflash/quipu'
$binDir = if ($env:QUIPU_BIN_DIR) { $env:QUIPU_BIN_DIR } else { Join-Path $env:USERPROFILE '.local\bin' }
$version = if ($env:QUIPU_VERSION) { $env:QUIPU_VERSION } else { 'latest' }
$asset = 'quipu-windows-x64.zip'
$base = if ($version -eq 'latest') { "https://github.com/$repo/releases/latest/download" } else { "https://github.com/$repo/releases/download/$version" }

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("quipu-" + [guid]::NewGuid())
New-Item -ItemType Directory $tmp | Out-Null
try {
    Write-Host "Downloading $asset ($version)"
    Invoke-WebRequest "$base/$asset" -OutFile "$tmp\$asset" -UseBasicParsing
    Invoke-WebRequest "$base/SHA256SUMS.txt" -OutFile "$tmp\SHA256SUMS.txt" -UseBasicParsing

    $line = Get-Content "$tmp\SHA256SUMS.txt" | Where-Object { $_ -match " $([regex]::Escape($asset))$" }
    $expected = if ($line) { ($line -split ' ')[0].ToLower() } else { '' }
    $actual = (Get-FileHash "$tmp\$asset" -Algorithm SHA256).Hash.ToLower()
    if (-not $expected -or $expected -ne $actual) {
        throw 'The download does not match SHA256SUMS.txt; nothing was installed.'
    }
    Write-Host "SHA-256 matches: $actual"

    Expand-Archive "$tmp\$asset" -DestinationPath $tmp
    New-Item -ItemType Directory -Force $binDir | Out-Null
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    # A running quipu.exe (an agent's MCP server) cannot be replaced, but it
    # can be renamed: the new one goes in beside it.
    if (Test-Path "$binDir\quipu.exe") { Rename-Item "$binDir\quipu.exe" "quipu.old-$stamp.exe" }
    Copy-Item "$tmp\quipu\quipu.exe" "$binDir\quipu.exe"
    if (Test-Path "$binDir\ui") { Rename-Item "$binDir\ui" "ui.old-$stamp" }
    Copy-Item -Recurse "$tmp\quipu\ui" "$binDir\ui"
    Get-ChildItem $binDir -Filter 'quipu.old-*.exe' | ForEach-Object { Remove-Item $_.FullName -ErrorAction SilentlyContinue }
    Get-ChildItem $binDir -Directory -Filter 'ui.old-*' | ForEach-Object { Remove-Item $_.FullName -Recurse -ErrorAction SilentlyContinue }
    Write-Host "Installed $binDir\quipu.exe"
} finally {
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
}

& "$binDir\quipu.exe" init --space personal *> $null

$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
if (($userPath -split ';') -notcontains $binDir) {
    [Environment]::SetEnvironmentVariable('Path', "$userPath;$binDir", 'User')
    Write-Host "Added $binDir to your PATH; open a new terminal to use it."
}
Write-Host ''
Write-Host 'Next:'
Write-Host '  quipu ui --space personal                     open the page; press Install for your agents'
Write-Host '  quipu install claude-code --space personal    or connect an agent from the terminal'
