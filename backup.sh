#!/bin/bash
echo "=== 开始备份云端代码 ==="
TIMESTAMP=$(date +%Y%m%d_%H%M%S)
BACKUP_NAME="license-server-backup-$TIMESTAMP"
BACKUP_DIR="/opt/license-server-backups"
SOURCE_DIR="/opt/license-server"

echo "备份时间: $TIMESTAMP"
echo "源目录: $SOURCE_DIR"
echo "备份目录: $BACKUP_DIR"
echo ""

# 创建备份目录
mkdir -p $BACKUP_DIR

# 检查源目录
if [ ! -d "$SOURCE_DIR" ]; then
    echo "错误: 源目录不存在"
    exit 1
fi

# 执行备份
echo "正在备份..."
cd $SOURCE_DIR
tar --exclude=target --exclude=.env --exclude=.env.host-mysql --exclude=backups -cf $BACKUP_DIR/$BACKUP_NAME.tar .

# 验证备份
if [ -f "$BACKUP_DIR/$BACKUP_NAME.tar" ]; then
    BACKUP_SIZE=$(ls -lh $BACKUP_DIR/$BACKUP_NAME.tar | awk '{print $5}')
    echo "✓ 备份成功: $BACKUP_DIR/$BACKUP_NAME.tar ($BACKUP_SIZE)"
    echo ""
    echo "备份内容预览:"
    tar -tf $BACKUP_DIR/$BACKUP_NAME.tar | head -n 10
    echo "..."
    echo ""
    
    # 清理旧备份（保留最近5个）
    echo "清理旧备份（保留最近5个）..."
    cd $BACKUP_DIR
    ls -t license-server-backup-*.tar 2>/dev/null | tail -n +6 | xargs -r rm -f
    echo "✓ 旧备份清理完成"
else
    echo "✗ 备份失败"
    exit 1
fi

echo ""
echo "=== 备份完成 ==="
echo "备份文件: $BACKUP_DIR/$BACKUP_NAME.tar"
