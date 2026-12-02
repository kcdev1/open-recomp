# Install the latest orc (open-recomp CLI + MCP server) on Windows.
#
#   irm https://raw.githubusercontent.com/leonardochappuis/open-recomp/main/scripts/install.ps1 | iex
#
# Downloads the prebuilt binary from the latest GitHub release, checks its
# SHA-256 against the release's SHA256SUMS, installs it to
# %LOCALAPPDATA%\orc\bin and adds that folder to your user PATH.
$ErrorActionPreference = 'Stop'
$Repo = if ($env:ORC_REPO) { $env:ORC_REPO } else { 'leonardochappuis/open-recomp' }
$Base = "https://github.com/$Repo/releases/latest/download"
$File = 'orc-x86_64-pc-windows-msvc.zip'
$Dir = Join-Path $env:LOCALAPPDATA 'orc\bin'
$Tmp = Join-Path ([IO.Path]::GetTempPath()) ("orc-" + [Guid]::NewGuid())
New-Item -ItemType Directory -Force -Path $Tmp, $Dir | Out-Null
try {
  Write-Host "Downloading $File from $Repo ..."
  Invoke-WebRequest "$Base/$File" -OutFile "$Tmp\$File" -UseBasicParsing
  Invoke-WebRequest "$Base/SHA256SUMS" -OutFile "$Tmp\SHA256SUMS" -UseBasicParsing
  $Expected = (Get-Content "$Tmp\SHA256SUMS" | Where-Object { $_ -match " $([regex]::Escape($File))$" }) -split ' ' | Select-Object -First 1
  $Actual = (Get-FileHash "$Tmp\$File" -Algorithm SHA256).Hash.ToLower()
  if (-not $Expected -or $Expected -ne $Actual) { throw "Checksum mismatch for $File; not installing." }
  Expand-Archive "$Tmp\$File" -DestinationPath $Dir -Force
} finally {
  Remove-Item -Recurse -Force $Tmp -ErrorAction SilentlyContinue
}
$UserPath = [Environment]::GetEnvironmentVariable('Path', 'User')
if (($UserPath -split ';') -notcontains $Dir) {
  [Environment]::SetEnvironmentVariable('Path', "$UserPath;$Dir", 'User')
  Write-Host "Added $Dir to your PATH (open a new terminal)."
}
Write-Host "Installed $(& "$Dir\orc.exe" --version) to $Dir\orc.exe"
if (-not (Get-Command gh -ErrorAction SilentlyContinue)) { Write-Host 'orc also needs the GitHub CLI: https://cli.github.com (then run: gh auth login)' }
