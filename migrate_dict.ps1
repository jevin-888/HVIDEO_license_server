param(
    [string]$Server = "root@60.205.127.117"
)

Write-Host "上传迁移SQL到服务器..." -ForegroundColor Cyan
scp scripts/migrate_dict_tables.sql "${Server}:/tmp/migrate_dict_tables.sql"

Write-Host "在服务器上执行迁移..." -ForegroundColor Cyan
ssh $Server @'
mysql -u root -p$(grep MYSQL_ROOT_PASSWORD /opt/license-server/.env.host-mysql 2>/dev/null | cut -d= -f2 | tr -d '"' || echo "root") license < /tmp/migrate_dict_tables.sql 2>&1 || \
mysql -u license_app -pLicenseAppPass license < /tmp/migrate_dict_tables.sql 2>&1
'@

Write-Host "完成！" -ForegroundColor Green
