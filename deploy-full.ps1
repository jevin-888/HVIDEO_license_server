# License Server — 全量部署（宿主机 MySQL）
# 用途：首次部署或整目录替换后重启服务。将当前项目打包上传到服务器，替换目标目录并启动。
# 用法: .\deploy-full.ps1 -Server "root@你的公网IP"
# 可选: .\deploy-full.ps1 -Server "root@1.2.3.4" -TargetDir "/opt/license-server"

param(
    [Parameter(Mandatory = $true, HelpMessage = "SSH 连接串，如 root@你的公网IP")]
    [string]$Server,
    [string]$TargetDir = "/opt/license-server"
)

$ErrorActionPreference = "Stop"
$ProjectRoot = $PSScriptRoot

Write-Host "=== 全量部署：打包（排除 target、.env、.env.host-mysql）==="
$tarPath = Join-Path $ProjectRoot "..\license-server-deploy.tar"
$parentDir = Split-Path $ProjectRoot -Parent
Push-Location $parentDir
if (Test-Path "license-server-deploy.tar") { Remove-Item "license-server-deploy.tar" -Force }
& tar --exclude=license-server/target --exclude=license-server/.env --exclude=license-server/.env.host-mysql -cf license-server-deploy.tar license-server
if ($LASTEXITCODE -ne 0) { Pop-Location; throw "tar failed" }
Pop-Location

Write-Host "=== 上传到 $Server ==="
scp $tarPath "${Server}:/tmp/license-server-deploy.tar"

Write-Host "=== 在服务器解压并启动（宿主机 MySQL 模式）==="
$remoteCmd = @"
set -e
mkdir -p $TargetDir
[ -f $TargetDir/.env.host-mysql ] && cp -a $TargetDir/.env.host-mysql /tmp/license-server-env-host-mysql.bak
[ -d $TargetDir/backups ] && cp -a $TargetDir/backups /tmp/license-server-backups.bak
cd /tmp && tar -xf license-server-deploy.tar
rm -rf $TargetDir
mv license-server $TargetDir
[ -f /tmp/license-server-env-host-mysql.bak ] && mv /tmp/license-server-env-host-mysql.bak $TargetDir/.env.host-mysql
[ -d /tmp/license-server-backups.bak ] && rm -rf $TargetDir/backups 2>/dev/null; mv /tmp/license-server-backups.bak $TargetDir/backups
cd $TargetDir
if [ ! -f .env.host-mysql ]; then
  cp -f .env.host-mysql.example .env.host-mysql 2>/dev/null || true
  echo '已从示例创建 .env.host-mysql，请 SSH 登录编辑 DATABASE_URL 和 JWT_SECRET 后重新执行全量或增量部署'
fi
if ! command -v docker &>/dev/null; then
  echo 'Docker 未安装，尝试安装...'
  curl -fsSL https://get.docker.com | sh
  systemctl enable docker && systemctl start docker
fi
docker compose -f docker-compose.host-mysql.yml --env-file .env.host-mysql up -d --build
echo 'Done.'
"@
$remoteCmd = $remoteCmd -replace "`r`n", "`n"
ssh $Server $remoteCmd

$hostPart = ($Server -split '@')[-1]
Write-Host "=== 全量部署完成 ==="
Write-Host "服务: http://${hostPart}:8080  管理后台: http://${hostPart}:8080/admin"
Write-Host "详见 license-server/docs/部署说明.md"
