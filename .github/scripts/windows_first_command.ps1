$ErrorActionPreference = 'Stop'
$progressPreference = 'SilentlyContinue'
# Exercise the same script-text invocation as the documented one-liner,
# but use the checked-out installer so changes are tested before release.
$installer = [scriptblock]::Create((Get-Content scripts/install.ps1 -Raw))
& $installer
$expected = Join-Path $env:LOCALAPPDATA 'alpha\bin\alpha.exe'
if ((Get-Command alpha -CommandType Application).Source -ne $expected) {
  throw 'The freshly installed launcher did not win command resolution'
}
& alpha --version
if ($LASTEXITCODE -ne 0) { throw 'Installed CLI failed to start' }
& alpha --help
if ($LASTEXITCODE -ne 0) { throw 'Installed CLI failed to display help' }
$persisted = [Environment]::GetEnvironmentVariable('Path', 'User') -split ';'
if ($persisted -notcontains (Split-Path $expected)) { throw 'Launcher missing from persistent PATH' }
