# App版本控制 - API地址配置脚本
# 用于快速修改MainActivity中的API地址

param(
    [string]$ServerIP = "60.205.127.117",
    [string]$ServerPort = "8080",
    [string]$ProjectRoot = "d:\Hvideo"
)

$ErrorActionPreference = "Stop"

Write-Host "=====================================" -ForegroundColor Cyan
Write-Host "  HSVJEngine App API地址配置工具" -ForegroundColor Cyan
Write-Host "=====================================" -ForegroundColor Cyan
Write-Host ""

$MainActivityPath = Join-Path $ProjectRoot "app\src\main\java\com\hsvj\engine\MainActivity.java"
$ApiUrl = "http://${ServerIP}:${ServerPort}/api/version/check"

Write-Host "配置信息:" -ForegroundColor Green
Write-Host "  服务器IP: $ServerIP" -ForegroundColor Yellow
Write-Host "  服务器端口: $ServerPort" -ForegroundColor Yellow
Write-Host "  API地址: $ApiUrl" -ForegroundColor Yellow
Write-Host ""

if (-not (Test-Path $MainActivityPath)) {
    Write-Host "错误: 找不到 MainActivity.java" -ForegroundColor Red
    Write-Host "路径: $MainActivityPath" -ForegroundColor Red
    exit 1
}

Write-Host "正在修改 $MainActivityPath ..." -ForegroundColor Green

# 读取文件内容
$content = Get-Content $MainActivityPath -Raw -Encoding UTF8

# 替换API地址
$oldPatterns = @(
    "https://your-server.com/api/version/check",
    "http://your-server.com/api/version/check",
    "your-server.com"
)

$modified = $false

foreach ($pattern in $oldPatterns) {
    if ($content -match [regex]::Escape($pattern)) {
        $content = $content -replace [regex]::Escape($pattern), "${ServerIP}:${ServerPort}"
        $modified = $true
        Write-Host "  ✓ 已替换: $pattern -> ${ServerIP}:${ServerPort}" -ForegroundColor Green
    }
}

if (-not $modified) {
    Write-Host "  ℹ 未找到需要替换的模式，手动检查以下位置:" -ForegroundColor Yellow
    Write-Host "    - initUpdateManager() 方法" -ForegroundColor Yellow
    Write-Host "    - checkAppUpdate() 方法" -ForegroundColor Yellow
}

# 写回文件
$content | Out-File -FilePath $MainActivityPath -Encoding UTF8 -NoNewline

Write-Host ""
Write-Host "✅ API地址修改完成！" -ForegroundColor Green
Write-Host ""

# 显示修改后的关键代码
Write-Host "修改后的代码片段:" -ForegroundColor Cyan
Write-Host "-----------------------------------" -ForegroundColor DarkGray

$lines = Get-Content $MainActivityPath
$foundInit = $false
$foundCheck = $false
$lineCount = 0

for ($i = 0; $i -lt $lines.Length; $i++) {
    $line = $lines[$i]
    
    if ($line -match "initUpdateManager" -and $line -match "private void") {
        $foundInit = $true
        $lineCount = 0
    }
    
    if ($line -match "checkAppUpdate" -and $line -match "private void") {
        $foundCheck = $true
        $lineCount = 0
    }
    
    if ($foundInit -or $foundCheck) {
        Write-Host $line
        $lineCount++
        
        if ($lineCount -gt 15) {
            Write-Host "..." -ForegroundColor DarkGray
            if ($foundInit) { $foundInit = $false }
            if ($foundCheck) { $foundCheck = $false }
            Write-Host ""
        }
    }
}

Write-Host "-----------------------------------" -ForegroundColor DarkGray
Write-Host ""

# 提示下一步
Write-Host "下一步操作:" -ForegroundColor Cyan
Write-Host "  1. 重新编译APK: .\gradlew assembleDebug" -ForegroundColor White
Write-Host "  2. 安装到设备: adb install -r app\build\outputs\apk\debug\app-debug.apk" -ForegroundColor White
Write-Host "  3. 启动App测试更新功能" -ForegroundColor White
Write-Host ""

Write-Host "提示: 如果服务器使用HTTPS，请将 http:// 改为 https://" -ForegroundColor Yellow
Write-Host ""
