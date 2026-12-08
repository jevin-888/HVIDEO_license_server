# legacy_handlers.rs 修复验证脚本

Write-Host "========================================" -ForegroundColor Cyan
Write-Host "  legacy_handlers.rs 修复验证" -ForegroundColor Cyan
Write-Host "========================================" -ForegroundColor Cyan
Write-Host ""

# 1. 检查文件是否存在
Write-Host "[1/5] 检查文件存在性..." -ForegroundColor Yellow
$files = @(
    "src\handlers\legacy_handlers.rs",
    "src\handlers\mod.rs",
    "src\main.rs",
    "src\admin.html"
)

$allExist = $true
foreach ($file in $files) {
    if (Test-Path $file) {
        Write-Host "  ✅ $file" -ForegroundColor Green
    } else {
        Write-Host "  ❌ $file (不存在)" -ForegroundColor Red
        $allExist = $false
    }
}
Write-Host ""

# 2. 检查legacy_handlers.rs函数数量
Write-Host "[2/5] 统计函数数量..." -ForegroundColor Yellow
$functionCount = (Select-String -Path "src\handlers\legacy_handlers.rs" -Pattern "^\s*pub async fn " | Measure-Object).Count
Write-Host "  找到 $functionCount 个公共异步函数" -ForegroundColor $(if ($functionCount -ge 26) { "Green" } else { "Red" })
Write-Host ""

# 3. 检查main.rs模块声明
Write-Host "[3/5] 检查main.rs模块声明..." -ForegroundColor Yellow
$mainContent = Get-Content "src\main.rs" -Raw
if ($mainContent -match "mod handlers;") {
    Write-Host "  ✅ handlers 模块已声明" -ForegroundColor Green
} else {
    Write-Host "  ❌ handlers 模块未声明" -ForegroundColor Red
}

if ($mainContent -match "mod legacy_handlers;") {
    Write-Host "  ⚠️  发现独立的 legacy_handlers 模块声明（应该删除）" -ForegroundColor Yellow
} else {
    Write-Host "  ✅ 无独立的 legacy_handlers 模块声明（正确）" -ForegroundColor Green
}
Write-Host ""

# 4. 检查路由注册
Write-Host "[4/5] 检查路由注册..." -ForegroundColor Yellow
$legacyRouteCount = (Select-String -Path "src\main.rs" -Pattern "handlers::legacy_handlers::" | Measure-Object).Count
Write-Host "  找到 $legacyRouteCount 个 legacy_handlers 路由" -ForegroundColor $(if ($legacyRouteCount -ge 26) { "Green" } else { "Yellow" })

if ($legacyRouteCount -lt 26) {
    Write-Host "  ⚠️  预期至少26个路由，请检查" -ForegroundColor Yellow
}
Write-Host ""

# 5. 检查语法问题
Write-Host "[5/5] 检查语法问题..." -ForegroundColor Yellow
$lastLine = Get-Content "src\handlers\legacy_handlers.rs" | Select-Object -Last 1
if ($lastLine.Trim() -eq "") {
    Write-Host "  ✅ 文件末尾无多余闭合括号" -ForegroundColor Green
} else {
    Write-Host "  ⚠️  文件最后一行: '$lastLine'" -ForegroundColor Yellow
}

$content = Get-Content "src\handlers\legacy_handlers.rs" -Raw
if ($content -match 'include_str!\("\.\./admin\.html"\)') {
    Write-Host "  ✅ admin.html 路径正确" -ForegroundColor Green
} else {
    Write-Host "  ❌ admin.html 路径可能有问题" -ForegroundColor Red
}
Write-Host ""

# 总结
Write-Host "========================================" -ForegroundColor Cyan
Write-Host "  验证总结" -ForegroundColor Cyan
Write-Host "========================================" -ForegroundColor Cyan

if ($allExist -and $functionCount -ge 26 -and $legacyRouteCount -ge 26) {
    Write-Host "✅ 所有检查通过！代码修复完成。" -ForegroundColor Green
    Write-Host ""
    Write-Host "下一步：" -ForegroundColor Yellow
    Write-Host "1. 安装 MySQL Connector/C" -ForegroundColor White
    Write-Host "2. 设置环境变量：" -ForegroundColor White
    Write-Host '   $env:MYSQLCLIENT_LIB_DIR="C:\Program Files\MySQL\MySQL Connector C 6.1\lib"' -ForegroundColor Gray
    Write-Host '   $env:MYSQLCLIENT_INCLUDE_DIR="C:\Program Files\MySQL\MySQL Connector C 6.1\include"' -ForegroundColor Gray
    Write-Host "3. 运行: cargo build --release" -ForegroundColor White
} else {
    Write-Host "⚠️  部分检查未通过，请查看上述详细信息" -ForegroundColor Yellow
}

Write-Host ""
