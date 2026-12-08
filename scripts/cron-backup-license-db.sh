#!/usr/bin/env bash
# 供 crontab 调用的自动备份脚本：备份 license 库并保留最近 7 天
# 建议 crontab: 0 3 * * * /opt/license-server/scripts/cron-backup-license-db.sh >> /var/log/license-backup.log 2>&1

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
exec "$SCRIPT_DIR/backup-license-db.sh" --rotate 7
