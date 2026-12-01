#Requires -Version 5.1
<#
.SYNOPSIS
    安装 uvv（uv 项目终端管理器）到用户目录并加入 PATH。

.DESCRIPTION
    从 GitHub Releases 下载当前平台的最新产物，解压到 %LOCALAPPDATA%\uvv，
    并把该目录写入用户级 PATH。优先使用 gh-proxy.com 镜像，失败后回退源站。

.EXAMPLE
    irm https://raw.githubusercontent.com/iibeibei/uvv/main/install.ps1 | iex

.EXAMPLE
    # 国内加速
    irm https://gh-proxy.com/https://raw.githubusercontent.com/iibeibei/uvv/main/install.ps1 | iex

.EXAMPLE
    # 指定安装目录
    $env:UVV_INSTALL_DIR = 'D:\tools\uvv'; .\install.ps1
#>
param(
    [string]$InstallDir = $env:UVV_INSTALL_DIR
)

$ErrorActionPreference = 'Stop'

$Repo   = 'iibeibei/uvv'
$Mirror = 'https://gh-proxy.com/'
$Name   = 'uvv'

function Write-Step([string]$msg) { Write-Host "==> $msg" -ForegroundColor Cyan }
function Write-Ok([string]$msg)   { Write-Host "  ok  $msg" -ForegroundColor Green }
function Write-Note([string]$msg) { Write-Host "  !   $msg" -ForegroundColor Yellow }

# PowerShell 5.1 默认可能不启用 TLS 1.2
try {
    [Net.ServicePointManager]::SecurityProtocol =
        [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
} catch {
    Write-Note '无法设置 TLS 1.2，若下载失败请先升级 PowerShell'
}

if (-not [Environment]::Is64BitOperatingSystem) {
    throw 'uvv 目前只提供 64 位 Windows 产物'
}

$asset = "uvv-windows-x86_64.zip"
$url   = "https://github.com/$Repo/releases/latest/download/$asset"

if ([string]::IsNullOrWhiteSpace($InstallDir)) {
    $InstallDir = Join-Path $env:LOCALAPPDATA $Name
}
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null

$tmp = Join-Path ([IO.Path]::GetTempPath()) $asset
Remove-Item $tmp -Force -ErrorAction SilentlyContinue

Write-Step "下载 $asset"
$downloaded = $false
foreach ($src in @("$Mirror$url", $url)) {
    $label = if ($src.StartsWith($Mirror)) { '镜像 gh-proxy' } else { '源站' }
    Write-Host "    尝试 $label ..." -ForegroundColor DarkGray
    try {
        Invoke-WebRequest -Uri $src -OutFile $tmp -UseBasicParsing -TimeoutSec 180
        if (Test-Path $tmp) { $downloaded = $true; Write-Ok $label; break }
    } catch {
        Write-Note "$label 失败：$($_.Exception.Message)"
    }
}
if (-not $downloaded) {
    throw "下载失败。请检查网络，或从 https://github.com/$Repo/releases 手动下载 $asset 后解压到 $InstallDir"
}

Write-Step '解压'
Expand-Archive -Path $tmp -DestinationPath $InstallDir -Force
Remove-Item $tmp -Force -ErrorAction SilentlyContinue

$exe = Join-Path $InstallDir "$Name.exe"
if (-not (Test-Path $exe)) { throw "解压后未找到 $Name.exe（目录：$InstallDir）" }
Write-Ok $exe

Write-Step '配置 PATH'
if ($env:UVV_NO_PATH -eq '1') {
    Write-Note '已设置 UVV_NO_PATH=1，跳过 PATH 修改'
} else {
    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    if ([string]::IsNullOrEmpty($userPath)) { $userPath = '' }
    $segments = $userPath -split ';' | Where-Object { $_ -ne '' }
    if ($segments -contains $InstallDir) {
        Write-Ok 'PATH 中已存在'
    } else {
        $trimmed = $userPath.TrimEnd(';')
        $newPath = if ($trimmed -eq '') { $InstallDir } else { "$trimmed;$InstallDir" }
        [Environment]::SetEnvironmentVariable('Path', $newPath, 'User')
        Write-Ok "已写入用户 PATH（新开终端后生效）"
    }
}

Write-Step '验证'
& $exe --version

Write-Host ''
Write-Host "安装完成：$exe" -ForegroundColor Green
Write-Host '新开一个终端，然后在项目目录里输入 uvv 即可。' -ForegroundColor Green
Write-Host "仓库：https://github.com/$Repo" -ForegroundColor DarkGray
