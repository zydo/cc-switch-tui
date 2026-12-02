# Windows installer. Uses only PowerShell/.NET and never changes assistant config.
param([string]$Version = 'latest')
$ErrorActionPreference = 'Stop'
$base = if ($env:CC_SWITCH_TUI_RELEASES_URL) { $env:CC_SWITCH_TUI_RELEASES_URL.TrimEnd('/') } else { 'https://github.com/zydo/cc-switch-tui/releases' }
$uri = [Uri]$base
if ($uri.Scheme -ne 'https' -and -not ($uri.Scheme -eq 'http' -and $uri.IsLoopback)) { throw 'Release URLs require HTTPS or loopback.' }
if ($Version -ne 'latest' -and $Version -notmatch '^v') { $Version = "v$Version" }
if ($Version -ne 'latest' -and $Version -notmatch '^v[0-9]+\.[0-9]+\.[0-9]+(?:-[A-Za-z0-9.-]+)?$') { throw 'Invalid version.' }
$asset = 'cc-switch-tui-windows-x64.zip'
if ([Runtime.InteropServices.RuntimeInformation]::OSArchitecture -ne [Runtime.InteropServices.Architecture]::X64) { throw 'The Windows installer currently requires x64 Windows.' }
$directory = if ($env:CC_SWITCH_TUI_INSTALL_DIR) { $env:CC_SWITCH_TUI_INSTALL_DIR } else { Join-Path $HOME '.local/bin' }
$target = Join-Path $directory 'cc-switch-tui.exe'
if ((Test-Path -LiteralPath $target) -and $env:CC_SWITCH_TUI_FORCE -ne '1') { throw 'Nothing overwritten. Set CC_SWITCH_TUI_FORCE=1 to replace an existing installation.' }
$prefix = if ($Version -eq 'latest') { "$base/latest/download" } else { "$base/download/$Version" }
$temporary = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName())
$staged = $null
try {
    New-Item -ItemType Directory -Path $temporary | Out-Null
    $archive = Join-Path $temporary $asset
    Invoke-WebRequest -UseBasicParsing -Uri "$prefix/$asset" -OutFile $archive
    $checksumPath = Join-Path $temporary 'checksums.txt'
    Invoke-WebRequest -UseBasicParsing -Uri "$prefix/checksums.txt" -OutFile $checksumPath
    $checksums = [IO.File]::ReadAllText($checksumPath)
    $matches = [regex]::Matches($checksums, ('(?m)^([a-fA-F0-9]{64})  ' + [regex]::Escape($asset) + '\r?$'))
    if ($matches.Count -ne 1) { throw 'Missing or ambiguous SHA-256; nothing installed.' }
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $archive).Hash -ne $matches[0].Groups[1].Value) { throw 'SHA-256 verification failed; nothing installed or replaced.' }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead($archive)
    try {
        $entries = @($zip.Entries | Where-Object { $_.FullName -ceq 'cc-switch-tui.exe' })
        if ($entries.Count -ne 1 -or $entries[0].Length -le 0) { throw 'Archive must contain one root cc-switch-tui.exe.' }
        New-Item -ItemType Directory -Force -Path $directory | Out-Null
        $staged = Join-Path $directory ([IO.Path]::GetRandomFileName())
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entries[0], $staged, $false)
    } finally { $zip.Dispose() }
    if (Test-Path -LiteralPath $target) {
        [IO.File]::Replace($staged, $target, $null)
    } else {
        [IO.File]::Move($staged, $target)
    }
    $staged = $null
    Write-Output "Installed $target. Add $directory to PATH if needed."
} finally {
    if ($staged -and (Test-Path -LiteralPath $staged)) { Remove-Item -LiteralPath $staged -Force }
    if (Test-Path -LiteralPath $temporary) { Remove-Item -LiteralPath $temporary -Recurse -Force }
}
