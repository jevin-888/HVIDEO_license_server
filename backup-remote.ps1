# License Server — 备份云端代码
# 用途：在部署前备份服务器上的现有代码
# 用法: .\backup-remote.ps1 -Server "root@60.205.127.117"

param(
    [Parameter(Mandatory = $true, HelpMessage = "SSH 连接串，如 root@60.205.127.117")]
    [string]$Server,
    [string]$TargetDir = "/opt/license-server",
    [string]$BackupDir = "/opt/license-server-backups"
)

$ErrorActionPreference = "Stop"

$timestamp = Get-Date -Format "yyyyMMdd_HHmmss"
$backupName = "license-server-backup-$timestamp"

Write-Host "=== 备份云端代码 ==="
Write-Host "服务器: $Server"
Write-Host "源目录: $TargetDir"
Write-Host "备份目录: $BackupDir"
Write-Host "备份名称: $backupName"
Write-Host ""

# 步骤1：创建备份目录
Write-Host "步骤1: 创建备份目录..."
ssh $Server "mkdir -p $BackupDir"

# 步骤2：检查源目录
Write-Host "步骤2: 检查源目录..."
$checkResult = ssh $Server "test -d $TargetDir && echo 'OK' || echo 'FAIL'"
if ($checkResult -ne 'OK') {
    Write-Host "错误: 源目录 $TargetDir 不存在" -ForegroundColor Red
    exit 1
}

# 步骤3：执行备份
Write-Host "步骤3: 执行备份..."
$backupCmd = "cd $TargetDir && tar --exclude=target --exclude=.env --exclude=.env.host-mysql --exclude=backups -cf $BackupDir/$backupName.tar ."
ssh $Server $backupCmd

# 步骤4：验证备份
Write-Host "步骤4: 验证备份..."
$verifyResult = ssh $Server "test -f $BackupDir/$backupName.tar && echo 'OK' || echo 'FAIL'"
if ($verifyResult -ne 'OK') {
    Write-Host "错误: 备份文件创建失败" -ForegroundColor Red
    exit 1
}

# 获取备份文件大小
$backupSize = ssh $Server "ls -lh $BackupDir/$backupName.tar | awk '{print `$5}'"
Write-Host ""
Write-Host "=== 云端代码备份完成 ===" -ForegroundColor Green
Write-Host "备份文件: $BackupDir/$backupName.tar ($backupSize)" -ForegroundColor Green
Write-Host ""
Write-Host "备份内容预览:"
ssh $Server "tar -tf $BackupDir/$backupName.tar | head -n 10"
Write-Host "..."
Write-Host ""

# 步骤5：清理旧备份
Write-Host "步骤5: 清理旧备份（保留最近5个）..."
ssh $Server "cd $BackupDir && ls -t license-server-backup-*.tar 2>/dev/null | tail -n +6 | xargs -r rm -f"
Write-Host "旧备份清理完成"
Write-Host ""
Write-Host "如需恢复，执行以下命令:" -ForegroundColor Yellow
Write-Host "ssh $Server" -ForegroundColor Yellow
Write-Host "cd $TargetDir && tar -xf $BackupDir/$backupName.tar" -ForegroundColor Yellow
