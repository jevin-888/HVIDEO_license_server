#!/bin/bash
echo "=== 恢复云端代码备份 ==="
cd /opt/license-server

# 获取最新备份
LATEST_BACKUP=$(ls -t /opt/license-server-backups/license-server-backup-*.tar 2>/dev/null | head -n1)

if [ -z "$LATEST_BACKUP" ]; then
    echo "错误: 没有找到备份文件"
    exit 1
fi

echo "恢复备份: $LATEST_BACKUP"

# 解压备份
tar -xf $LATEST_BACKUP

echo "✓ 备份恢复完成"

# 重新构建并启动Docker
echo ""
echo "=== 重新构建Docker服务 ==="
cd /opt/license-server
docker compose -f docker-compose.host-mysql.yml --env-file .env.host-mysql up -d --build

echo ""
echo "=== 恢复完成 ==="
echo "等待服务启动..."
sleep 5

# 检查服务状态
docker compose -f docker-compose.host-mysql.yml ps

echo ""
echo "健康检查:"
curl -s http://localhost:8080/health || echo "服务启动中..."
