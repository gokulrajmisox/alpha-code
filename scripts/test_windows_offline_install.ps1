# Safe to run under pwsh on Linux or Windows. Use synthetic binaries, no network,
# no persistent environment writes, and a disposable profile.
$ErrorActionPreference = 'Stop'
$root = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString('N'))
$settings = @{ LOCALAPPDATA = $root; TEMP = $root; ALPHA_HOME = "$root/home"; ALPHA_INSTALL_PS1_IMPORT_ONLY = '1'; ALPHA_SKIP_SERVER_RELOAD = '1'; ALPHA_INSTALL_SKIP_BINARY_VALIDATION = '0' }
$original = @{}
try {
    foreach ($key in $settings.Keys) {
        $original[$key] = [Environment]::GetEnvironmentVariable($key)
        [Environment]::SetEnvironmentVariable($key, $settings[$key])
    }
    New-Item -ItemType Directory -Path $root | Out-Null
    $fixture = Join-Path $root 'local [fixture].exe'
    . (Join-Path $PSScriptRoot 'install.ps1') -Version 'v1.2.3' -ArtifactExePath $fixture
    function Get-ALPHA CODEReleaseDownloadBases { throw 'Local artifact attempted network lookup' }
    function Get-ALPHA CODEVersionFromBinary($BinaryPath) {
        if (Test-Path -LiteralPath $BinaryPath) { Get-Content -LiteralPath $BinaryPath -Raw }
    }
    function Test-AlacrittyInstalled { return $false }
    function Set-ALPHA CODEUserPath($InstallDir) { Resolve-ALPHA CODEPathUpdate $InstallDir '' }
    function Set-ALPHA CODEProcessPath($InstallDir) {}

    $unrelated = "${InstallDir}-extras"
    $pathUpdate = Resolve-ALPHA CODEPathUpdate $InstallDir $unrelated
    if ($pathUpdate.Path -ne "$InstallDir;$unrelated") { throw 'Unexpected PATH entry removal' }
    $parentEntry = Split-Path -Parent $InstallDir
    if ((Resolve-ALPHA CODEPathUpdate $InstallDir $parentEntry).Path -ne "$InstallDir;$parentEntry") { throw 'Installer removed parent directory from PATH' }

    Set-Content -LiteralPath $fixture -Value $Version -NoNewline
    Invoke-ALPHA CODEInstall
    $cache = Join-Path $root 'alpha/builds/versions/1.2.3/alpha.exe'
    Set-Content -LiteralPath $fixture -Value 'v9.9.9' -NoNewline
    try { Invoke-ALPHA CODEInstall; throw 'Wrong-version reinstall unexpectedly succeeded' }
    catch { if ($_.Exception.Message -notlike '*installer requested v1.2.3*') { throw } }
    foreach ($file in @($cache, (Join-Path $InstallDir 'alpha.exe'))) {
        if ((Get-Content -LiteralPath $file -Raw) -ne $Version) { throw "Failed reinstall damaged $file" }
    }
    $Version = 'v1.2.4'
    Set-Content -LiteralPath $fixture -Value $Version -NoNewline
    Invoke-ALPHA CODEInstall
    foreach ($file in @('bin/alpha.exe', 'builds/current/alpha.exe', 'builds/stable/alpha.exe', 'builds/versions/1.2.4/alpha.exe')) {
        if ((Get-Content -LiteralPath (Join-Path $root "alpha/$file") -Raw) -ne $Version) { throw "Upgrade missed $file" }
    }
} finally {
    foreach ($key in $original.Keys) { [Environment]::SetEnvironmentVariable($key, $original[$key]) }
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}
