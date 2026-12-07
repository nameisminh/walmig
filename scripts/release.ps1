<#
.SYNOPSIS
  Build bộ cài walmig và (tuỳ chọn) đăng lên GitHub Releases để các máy đang chạy walmig tự cập nhật.

.DESCRIPTION
  1. Đổi phiên bản trong Cargo.toml.
  2. cargo build --release, rồi Inno Setup đóng gói installer\Output\walmig-Setup.exe.
  3. Với -Publish: commit, gắn tag vX.Y.Z, push, tạo GitHub Release kèm walmig-Setup.exe.

  walmig hỏi https://api.github.com/repos/nameisminh/walmig/releases/latest lúc mở và mỗi 12 giờ.

.EXAMPLE
  .\scripts\release.ps1 -Version 0.2.0 -Notes "Thêm hiệu ứng mới"            # chỉ build, xem trước
  .\scripts\release.ps1 -Version 0.2.0 -Notes "Thêm hiệu ứng mới" -Publish   # build và đăng
#>
param(
    [Parameter(Mandatory)] [ValidatePattern('^\d+\.\d+\.\d+$')] [string] $Version,
    [string] $Notes = "",
    [switch] $Publish
)
$ErrorActionPreference = 'Stop'

# Chạy lệnh ngoài (cargo, iscc, git, gh): dòng in ra stderr không phải lỗi, chỉ mã thoát khác 0 mới là lỗi.
function Invoke-Native([string] $Exe, [string[]] $Args_) {
    $old = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        & $Exe @Args_ 2>&1 | ForEach-Object {
            if ($_ -is [System.Management.Automation.ErrorRecord]) { $_.Exception.Message } else { "$_" }
        } | Out-Host
    }
    finally { $ErrorActionPreference = $old }
    if ($LASTEXITCODE) { throw "$Exe $($Args_ -join ' ') lỗi (mã $LASTEXITCODE)" }
}

$root = Split-Path $PSScriptRoot -Parent
$repo = 'nameisminh/walmig'

# Inno Setup: trên PATH hoặc chỗ cài mặc định
$iscc = (Get-Command iscc.exe -ErrorAction SilentlyContinue).Source
if (-not $iscc) {
    $iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe") |
        Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $iscc) { throw "Không thấy Inno Setup 6 (ISCC.exe). Cài bằng: winget install JRSoftware.InnoSetup" }

# 1. Phiên bản
$cargo = Join-Path $root 'Cargo.toml'
$text = [IO.File]::ReadAllText($cargo)
$text = [regex]::Replace($text, '(?m)^(version\s*=\s*")[^"]*(")', "`${1}$Version`${2}", 1)
[IO.File]::WriteAllText($cargo, $text, (New-Object Text.UTF8Encoding $false))
Write-Host "Phiên bản: $Version"

# 2. Build + đóng gói (target\release mặc định, không theo CARGO_TARGET_DIR)
Push-Location $root
try {
    Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
    Invoke-Native cargo @('build', '--release')
    Invoke-Native $iscc @("/DAppVersion=$Version", 'installer\setup.iss')
}
finally { Pop-Location }
$setup = Join-Path $root 'installer\Output\walmig-Setup.exe'
if (-not (Test-Path $setup)) { throw "Không thấy $setup" }
Write-Host "Đã tạo: $setup"

if (-not $Publish) {
    Write-Host "`nChưa đăng. Chạy lại với -Publish để commit, gắn tag v$Version và tạo GitHub Release."
    return
}

# 3. Đăng
Push-Location $root
try {
    Invoke-Native git @('add', 'Cargo.toml', 'Cargo.lock')
    git diff --cached --quiet
    if ($LASTEXITCODE) { Invoke-Native git @('commit', '-m', "Release v$Version") }
    Invoke-Native git @('tag', "v$Version")
    Invoke-Native git @('push')
    Invoke-Native git @('push', 'origin', "v$Version")
    if (-not $Notes) { $Notes = "walmig $Version" }
    Invoke-Native gh @('release', 'create', "v$Version", $setup, '--repo', $repo, '--title', "walmig $Version", '--notes', $Notes)
    Write-Host "Đã đăng v$Version. Các máy đang chạy walmig sẽ tự nhận bản mới."
}
finally { Pop-Location }
