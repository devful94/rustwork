$ErrorActionPreference = "Stop"
Write-Host "=== Mizkar Rust Builder v3 (Auto MSVC / Multi-Version GNU / Low-Space Safe) ===" -ForegroundColor Cyan

function Sync-RustPath {
  $cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
  $machinePath = [System.Environment]::GetEnvironmentVariable("Path", "Machine")
  $userPath = [System.Environment]::GetEnvironmentVariable("Path", "User")
  $parts = @($cargoBin, $env:Path, $machinePath, $userPath) | Where-Object { -not [string]::IsNullOrWhiteSpace($_) }
  $env:Path = ($parts -join ";")
}

function Get-RustupHome {
  if (-not [string]::IsNullOrWhiteSpace($env:RUSTUP_HOME)) {
    return $env:RUSTUP_HOME
  }
  return (Join-Path $env:USERPROFILE ".rustup")
}

function Clear-RustupTempCache {
  $rh = Get-RustupHome
  foreach ($sub in @("downloads", "tmp")) {
    $dir = Join-Path $rh $sub
    if (Test-Path $dir) {
      Remove-Item -Path (Join-Path $dir "*") -Recurse -Force -ErrorAction SilentlyContinue
    }
  }
}

function Get-FreeGb {
  param([string]$DriveLetter = "C")
  try {
    $d = Get-PSDrive -Name $DriveLetter -ErrorAction Stop
    return [Math]::Round($d.Free / 1GB, 2)
  } catch {
    return 0
  }
}

function Get-BestInstallDrive {
  $best = "C"
  $bestFree = Get-FreeGb "C"
  foreach ($drv in (Get-PSDrive -PSProvider FileSystem | Where-Object { $_.Free -gt 0 })) {
    $fg = [Math]::Round($drv.Free / 1GB, 2)
    if ($drv.Name -ne "C" -and $fg -gt $bestFree -and $fg -ge 8) {
      $best = $drv.Name
      $bestFree = $fg
    }
  }
  return @{ Drive = $best; FreeGb = $bestFree }
}

function Test-CargoToolchain {
  Sync-RustPath
  if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    return $false
  }
  try {
    $ver = & cargo --version 2>$null
    return ($LASTEXITCODE -eq 0 -and [bool]$ver)
  } catch {
    return $false
  }
}

function Import-CmdEnvironment {
  param([string]$BatchFile)
  if (-not (Test-Path $BatchFile)) { return $false }
  $lines = & cmd.exe /d /s /c "`"$BatchFile`" >nul 2>&1 && set"
  if ($LASTEXITCODE -ne 0) { return $false }
  foreach ($line in $lines) {
    $idx = $line.IndexOf('=')
    if ($idx -gt 0) {
      $name = $line.Substring(0, $idx)
      $value = $line.Substring($idx + 1)
      [System.Environment]::SetEnvironmentVariable($name, $value, "Process")
    }
  }
  return $true
}

function Test-IsMsvcLinkExe {
  $cmd = Get-Command link.exe -ErrorAction SilentlyContinue
  if (-not $cmd) { return $false }
  $src = $cmd.Source
  if ($src -and ($src -match '\\VC\\Tools\\MSVC\\')) {
    return $true
  }
  try {
    $banner = (& $cmd.Source /? 2>&1 | Out-String)
    return ($banner -match 'Microsoft \(R\) Incremental Linker')
  } catch {
    return $false
  }
}

function Ensure-MsvcLinkerEnv {
  if (Test-IsMsvcLinkExe) { return $true }

  $vswherePaths = @(
    "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe",
    "${env:ProgramFiles}\Microsoft Visual Studio\Installer\vswhere.exe"
  )
  foreach ($vswhere in $vswherePaths) {
    if ($vswhere -and (Test-Path $vswhere)) {
      $installPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null
      if ($installPath) {
        $vcvars = Join-Path $installPath.Trim() "VC\Auxiliary\Build\vcvars64.bat"
        if (Import-CmdEnvironment -BatchFile $vcvars) {
          if (Test-IsMsvcLinkExe) { return $true }
        }
      }
    }
  }

  $roots = @(
    "${env:ProgramFiles}\Microsoft Visual Studio",
    "${env:ProgramFiles(x86)}\Microsoft Visual Studio",
    "D:\VSBuildTools",
    "E:\VSBuildTools"
  )
  foreach ($root in $roots) {
    if (-not ($root -and (Test-Path $root))) { continue }
    $found = Get-ChildItem -Path $root -Filter "vcvars64.bat" -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($found -and (Import-CmdEnvironment -BatchFile $found.FullName)) {
      if (Test-IsMsvcLinkExe) { return $true }
    }
  }

  return $false
}

function Build-WithMsvc {
  Write-Host "Using MSVC toolchain (link.exe detected)..." -ForegroundColor Green
  Write-Host "Building native Rust Mizkar Launcher (release, LTO, stripped, zero-browser)..." -ForegroundColor Cyan
  & cargo build --release
  $exe = Join-Path $PSScriptRoot "target\release\MizkarRust.exe"
  if ($LASTEXITCODE -eq 0 -and (Test-Path $exe)) {
    return $exe
  }
  return $null
}

function Try-InstallGnuToolchain {
  param([string]$Toolchain)
  Write-Host "Trying self-contained Rust GNU toolchain: $Toolchain ..." -ForegroundColor Cyan
  Clear-RustupTempCache
  $env:RUSTUP_IO_THREADS = "1"

  & rustup toolchain install $Toolchain --profile minimal
  if ($LASTEXITCODE -eq 0) {
    $check = & rustup run $Toolchain cargo --version 2>$null
    if ($LASTEXITCODE -eq 0 -and [bool]$check) {
      return $true
    }
  }

  Write-Host "Cleaning partial install for $Toolchain and clearing rustup cache..." -ForegroundColor Yellow
  & rustup toolchain uninstall $Toolchain 2>$null | Out-Null
  Clear-RustupTempCache
  return $false
}

function Build-WithGnuSelfContained {
  Write-Host ""
  Write-Host "Visual Studio C++ Build Tools (link.exe) were not found." -ForegroundColor Yellow
  Write-Host "Switching automatically to self-contained Rust GNU toolchain (lightweight, ~250 MB)..." -ForegroundColor Cyan

  if (-not (Get-Command rustup -ErrorAction SilentlyContinue)) {
    Write-Host "ERROR: rustup was not found. Install from https://rustup.rs" -ForegroundColor Red
    return $null
  }

  $candidates = @(
    "1.100.0-x86_64-pc-windows-gnu",
    "1.99.0-x86_64-pc-windows-gnu",
    "1.95.0-x86_64-pc-windows-gnu",
    "1.90.0-x86_64-pc-windows-gnu",
    "1.88.0-x86_64-pc-windows-gnu",
    "stable-x86_64-pc-windows-gnu"
  )

  $selectedToolchain = $null
  foreach ($tc in $candidates) {
    if (Try-InstallGnuToolchain -Toolchain $tc) {
      $selectedToolchain = $tc
      break
    }
  }

  if (-not $selectedToolchain) {
    Write-Host "Could not install a self-contained Rust GNU toolchain." -ForegroundColor Red
    return $null
  }

  Write-Host "Building native Rust Mizkar Launcher with $selectedToolchain (release, LTO, stripped)..." -ForegroundColor Cyan
  & rustup run $selectedToolchain cargo build --release --target x86_64-pc-windows-gnu
  $exe = Join-Path $PSScriptRoot "target\x86_64-pc-windows-gnu\release\MizkarRust.exe"

  if ($LASTEXITCODE -ne 0 -and (Test-Path (Join-Path $PSScriptRoot "Cargo.lock"))) {
    Write-Host "Retrying with regenerated Cargo.lock for toolchain compatibility..." -ForegroundColor Yellow
    Remove-Item (Join-Path $PSScriptRoot "Cargo.lock") -Force -ErrorAction SilentlyContinue
    & rustup run $selectedToolchain cargo build --release --target x86_64-pc-windows-gnu
  }

  if ($LASTEXITCODE -eq 0 -and (Test-Path $exe)) {
    return $exe
  }
  return $null
}

function Offer-InstallMsvcBuildTools {
  if (-not (Get-Command winget -ErrorAction SilentlyContinue)) {
    return $false
  }
  $cFree = Get-FreeGb "C"
  $best = Get-BestInstallDrive
  $targetDrive = $best.Drive
  $installDir = if ($cFree -ge 8) { "${env:ProgramFiles(x86)}\Microsoft Visual Studio\2022\BuildTools" } else { "$($targetDrive):\VSBuildTools" }

  Write-Host ""
  Write-Host "Free space on C:\ is $cFree GB (recommended >= 8 GB for Visual Studio on C:)." -ForegroundColor Yellow
  if ($targetDrive -ne "C") {
    Write-Host "Detected $($best.FreeGb) GB free on $($targetDrive):\ - will target $installDir if you install VS Build Tools." -ForegroundColor Cyan
  }

  $ans = Read-Host "Do you want to install Visual Studio 2022 C++ Build Tools to $installDir now? (Y/N)"
  if ($ans -notmatch '^[Yy]') {
    return $false
  }

  & winget install Microsoft.VisualStudio.2022.BuildTools --exact --accept-package-agreements --accept-source-agreements --override "--passive --wait --norestart --installPath `"$installDir`" --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
  Start-Sleep -Seconds 2
  return (Ensure-MsvcLinkerEnv)
}

if (-not (Test-CargoToolchain)) {
  Write-Host "Rust (cargo) toolchain was not found on this machine." -ForegroundColor Yellow
  if (Get-Command winget -ErrorAction SilentlyContinue) {
    Write-Host "Attempting automatic install of Rustup via winget..." -ForegroundColor Cyan
    & winget install Rustlang.Rustup --exact --accept-package-agreements --accept-source-agreements
    Start-Sleep -Seconds 2
    Sync-RustPath
  }
  if (-not (Test-CargoToolchain)) {
    Write-Host "ERROR: Rust toolchain (cargo + rustc) is required. Install from https://rustup.rs" -ForegroundColor Red
    exit 1
  }
}

Push-Location $PSScriptRoot
try {
  $builtExe = $null

  if (Ensure-MsvcLinkerEnv) {
    $builtExe = Build-WithMsvc
  } else {
    $builtExe = Build-WithGnuSelfContained
    if (-not $builtExe -and (Offer-InstallMsvcBuildTools)) {
      $builtExe = Build-WithMsvc
    }
  }

  if (-not $builtExe) {
    Write-Host ""
    Write-Host "Build failed. MizkarRust.exe was NOT created." -ForegroundColor Red
    Write-Host "TIP: Exit code 2147942512 (0x80070070) in Visual Studio installer means insufficient disk space on C:\." -ForegroundColor Yellow
    Write-Host "Free at least 6-8 GB on C:\ OR reboot Windows once if a previous VS install is pending." -ForegroundColor Cyan
    exit 1
  }

  $publishDir = Join-Path $PSScriptRoot "publish"
  if (-not (Test-Path $publishDir)) {
    New-Item -ItemType Directory -Path $publishDir -Force | Out-Null
  }
  $finalExe = Join-Path $publishDir "MizkarRust.exe"
  Copy-Item -Path $builtExe -Destination $finalExe -Force

  $sizeMb = [Math]::Round((Get-Item $finalExe).Length / 1MB, 2)
  Write-Host ""
  Write-Host "Done! Standalone native Rust executable created ($sizeMb MB):" -ForegroundColor Green
  Write-Host $finalExe -ForegroundColor Yellow
} finally {
  Pop-Location
}
