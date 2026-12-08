#!/usr/bin/env bash
# 手动备份 license 库
# 用法: ./backup-license-db.sh [--rotate 7]
#   --rotate N  保留最近 N 天的备份，删除更早的（可选）

set -e
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(dirname "$SCRIPT_DIR")"
BACKUP_DIR="${BACKUP_DIR:-$PROJECT_DIR/backups}"
MYSQL_CONTAINER="${MYSQL_CONTAINER:-license-server-mysql-1}"
ROTATE_DAYS=0

# 从 .env 读取 MYSQL_ROOT_PASSWORD（若存在）
if [ -f "$PROJECT_DIR/.env" ]; then
  set -a
  # shellcheck source=/dev/null
  source "$PROJECT_DIR/.env" 2>/dev/null || true
  set +a
fi
MYSQL_PASSWORD="${MYSQL_ROOT_PASSWORD:-root}"

while [ $# -gt 0 ]; do
  case "$1" in
    --rotate)
      ROTATE_DAYS="${2:-7}"
      shift 2
      ;;
    *)
      shift
      ;;
  esac
done

mkdir -p "$BACKUP_DIR"
TIMESTAMP="$(date +%Y%m%d-%H%M%S)"
BACKUP_FILE="$BACKUP_DIR/license-$TIMESTAMP.sql"

echo "[$(date '+%Y-%m-%d %H:%M:%S')] 开始备份 license 库 -> $BACKUP_FILE"
docker exec "$MYSQL_CONTAINER" mysqldump -uroot -p"$MYSQL_PASSWORD" --single-transaction --routines --triggers license > "$BACKUP_FILE"
echo "[$(date '+%Y-%m-%d %H:%M:%S')] 备份完成: $BACKUP_FILE ($(wc -c < "$BACKUP_FILE") 字节)"

if [ "$ROTATE_DAYS" -gt 0 ]; then
  echo "[$(date '+%Y-%m-%d %H:%M:%S')] 保留最近 $ROTATE_DAYS 天，删除更早的备份..."
  find "$BACKUP_DIR" -maxdepth 1 -name "license-*.sql" -type f -mtime +$((ROTATE_DAYS - 1)) -delete
  echo "[$(date '+%Y-%m-%d %H:%M:%S')] 清理完成。当前备份列表:"
  ls -la "$BACKUP_DIR"/license-*.sql 2>/dev/null || echo "  (无)"
fi
