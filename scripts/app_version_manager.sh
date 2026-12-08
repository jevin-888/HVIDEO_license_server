#!/bin/bash
# App版本管理工具脚本

set -e

API_BASE="http://localhost:8080"

echo "====================================="
echo "  HSVJEngine App版本管理工具"
echo "====================================="
echo ""

# 1. 查看所有版本
list_versions() {
    echo "📋 版本列表:"
    echo ""
    curl -s "${API_BASE}/api/admin/versions?page=1&page_size=100" | python3 -m json.tool
    echo ""
}

# 2. 查看版本统计
show_statistics() {
    echo "📊 版本统计:"
    echo ""
    curl -s "${API_BASE}/api/admin/versions/statistics" | python3 -m json.tool
    echo ""
}

# 3. 创建新版本
create_version() {
    echo "➕ 创建新版本"
    echo ""
    read -p "版本名称 (如 1.2.0): " VERSION_NAME
    read -p "版本号 (整数): " VERSION_CODE
    read -p "APK下载地址: " DOWNLOAD_URL
    read -p "文件大小 (字节): " FILE_SIZE
    read -p "MD5校验值: " MD5
    read -p "更新说明: " RELEASE_NOTES
    read -p "是否强制更新? (y/n): " FORCE_UPDATE
    
    if [ "$FORCE_UPDATE" = "y" ] || [ "$FORCE_UPDATE" = "Y" ]; then
        FORCE_UPDATE_JSON="true"
    else
        FORCE_UPDATE_JSON="false"
    fi
    
    echo ""
    echo "正在创建版本..."
    
    curl -s -X POST "${API_BASE}/api/admin/versions" \
        -H "Content-Type: application/json" \
        -d "{
            \"version_name\": \"${VERSION_NAME}\",
            \"version_code\": ${VERSION_CODE},
            \"download_url\": \"${DOWNLOAD_URL}\",
            \"file_size\": ${FILE_SIZE:-0},
            \"md5\": \"${MD5}\",
            \"release_notes\": \"${RELEASE_NOTES}\",
            \"force_update\": ${FORCE_UPDATE_JSON},
            \"created_by\": \"admin\"
        }" | python3 -m json.tool
    
    echo ""
    echo "✅ 版本创建成功！"
    echo ""
}

# 4. 发布版本
publish_version() {
    echo "🚀 发布版本"
    echo ""
    read -p "版本ID: " VERSION_ID
    
    echo ""
    echo "正在发布版本..."
    
    curl -s -X POST "${API_BASE}/api/admin/versions/${VERSION_ID}/publish" \
        -H "Content-Type: application/json" \
        -d "{
            \"operator_name\": \"admin\",
            \"remark\": \"通过脚本发布\"
        }" | python3 -m json.tool
    
    echo ""
    echo "✅ 版本发布成功！"
    echo ""
}

# 5. 归档版本
archive_version() {
    echo "📦 归档版本"
    echo ""
    read -p "版本ID: " VERSION_ID
    
    echo ""
    echo "正在归档版本..."
    
    curl -s -X POST "${API_BASE}/api/admin/versions/${VERSION_ID}/archive" \
        -H "Content-Type: application/json" \
        -d "{
            \"operator_name\": \"admin\",
            \"remark\": \"通过脚本归档\"
        }" | python3 -m json.tool
    
    echo ""
    echo "✅ 版本归档成功！"
    echo ""
}

# 6. 查看发布日志
show_logs() {
    echo "📝 发布日志"
    echo ""
    read -p "版本ID (留空查看所有): " VERSION_ID
    
    echo ""
    
    if [ -z "$VERSION_ID" ]; then
        curl -s "${API_BASE}/api/admin/versions/logs" | python3 -m json.tool
    else
        curl -s "${API_BASE}/api/admin/versions/logs?version_id=${VERSION_ID}" | python3 -m json.tool
    fi
    
    echo ""
}

# 主菜单
while true; do
    echo "请选择操作:"
    echo "1. 查看版本列表"
    echo "2. 查看版本统计"
    echo "3. 创建新版本"
    echo "4. 发布版本"
    echo "5. 归档版本"
    echo "6. 查看发布日志"
    echo "0. 退出"
    echo ""
    read -p "请输入选项 (0-6): " CHOICE
    
    case $CHOICE in
        1)
            list_versions
            ;;
        2)
            show_statistics
            ;;
        3)
            create_version
            ;;
        4)
            publish_version
            ;;
        5)
            archive_version
            ;;
        6)
            show_logs
            ;;
        0)
            echo "退出"
            exit 0
            ;;
        *)
            echo "❌ 无效选项"
            ;;
    esac
    
    echo ""
    read -p "按回车键继续..."
    clear
done
