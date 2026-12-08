use diesel::allow_tables_to_appear_in_same_query;
use diesel::joinable;
use diesel::table;

// 用户表
table! {
    users (id) {
        id -> Varchar,
        username -> Varchar,
        password_hash -> Varchar,
        name -> Nullable<Varchar>,
        contact -> Nullable<Varchar>,
        monthly_quota -> Nullable<BigInt>,
        used_quota -> Nullable<BigInt>,
        allow_remote_access -> Tinyint,
        parent_agent_id -> Nullable<Varchar>,
        role -> Varchar,
        status -> Varchar,
        created_at -> BigInt,
        updated_at -> BigInt,
    }
}

table! {
    devices (id) {
        id -> Varchar,
        serial -> Varchar,
        fingerprint -> Varchar,
        model -> Nullable<Varchar>,
        source -> Varchar,
        agent_id -> Nullable<Varchar>,
        bound_at -> Nullable<BigInt>,
        remark -> Nullable<Varchar>,
        created_at -> BigInt,
        updated_at -> BigInt,
        mac -> Nullable<Varchar>,
        last_seen_at -> Nullable<BigInt>,
        license_start -> Nullable<BigInt>,
        license_expiry -> Nullable<BigInt>,
        status -> Varchar,
        is_online -> Tinyint,
        lan_ip -> Nullable<Varchar>,
        web_port -> Nullable<Integer>,
        device_name -> Nullable<Varchar>,
        remote_port -> Nullable<Integer>,
        remote_url -> Nullable<Varchar>,
    }
}

table! {
    remote_account_devices (id) {
        id -> Varchar,
        remote_user_id -> Varchar,
        device_id -> Varchar,
        created_at -> BigInt,
    }
}

joinable!(devices -> users (agent_id));

// 素材管理系统表
table! {
    material_categories (id) {
        id -> Varchar,
        category_code -> Varchar,
        category_name -> Varchar,
        description -> Nullable<Varchar>,
        sort_order -> Integer,
        is_active -> Tinyint,
        created_at -> BigInt,
        updated_at -> BigInt,
    }
}

table! {
    device_models (id) {
        id -> Varchar,
        model_code -> Varchar,
        model_name -> Varchar,
        description -> Nullable<Varchar>,
        sort_order -> Integer,
        is_active -> Tinyint,
        created_at -> BigInt,
        updated_at -> BigInt,
    }
}

table! {
    industry_categories (id) {
        id -> Varchar,
        category_code -> Varchar,
        category_name -> Varchar,
        parent_code -> Nullable<Varchar>,
        description -> Nullable<Varchar>,
        sort_order -> Integer,
        is_active -> Tinyint,
        created_at -> BigInt,
        updated_at -> BigInt,
    }
}

table! {
    layer_type_configs (id) {
        id -> Varchar,
        layer_code -> Varchar,
        layer_name -> Varchar,
        description -> Nullable<Varchar>,
        sort_order -> Integer,
        is_active -> Tinyint,
        created_at -> BigInt,
        updated_at -> BigInt,
    }
}

table! {
    materials (id) {
        id -> Varchar,
        material_code -> Varchar,
        name -> Varchar,
        description -> Nullable<Text>,
        file_type -> Varchar,
        file_size -> BigInt,
        duration -> Integer,
        resolution -> Nullable<Varchar>,
        #[sql_name = "qiniu_key"]
        storage_key -> Varchar,
        #[sql_name = "qiniu_hash"]
        storage_sha256 -> Nullable<Varchar>,
        #[sql_name = "qiniu_bucket"]
        storage_backend -> Varchar,
        cdn_url -> Varchar,
        md5 -> Varchar,
        category_id -> Nullable<Varchar>,
        industry_tags -> Nullable<Json>,
        device_models -> Nullable<Json>,
        layer_types -> Nullable<Json>,
        download_count -> Integer,
        total_traffic -> BigInt,
        status -> Varchar,
        reviewed_by -> Nullable<Varchar>,
        reviewed_at -> Nullable<BigInt>,
        review_comment -> Nullable<Varchar>,
        created_by -> Varchar,
        created_at -> BigInt,
        updated_at -> BigInt,
    }
}

table! {
    merchant_groups (id) {
        id -> Varchar,
        agent_id -> Varchar,
        group_name -> Varchar,
        description -> Nullable<Varchar>,
        device_models -> Nullable<Json>,
        download_enabled -> Tinyint,
        traffic_quota -> Nullable<BigInt>,
        traffic_used -> BigInt,
        status -> Varchar,
        created_at -> BigInt,
        updated_at -> BigInt,
    }
}

table! {
    device_group_relations (id) {
        id -> Varchar,
        device_id -> Varchar,
        group_id -> Varchar,
        download_enabled -> Tinyint,
        traffic_quota -> Nullable<BigInt>,
        traffic_used -> BigInt,
        bound_at -> BigInt,
        bound_by -> Nullable<Varchar>,
    }
}

table! {
    playlists (id) {
        id -> Varchar,
        group_id -> Varchar,
        playlist_name -> Varchar,
        layer_type -> Varchar,
        description -> Nullable<Varchar>,
        created_by -> Nullable<Varchar>,
        sort_order -> Integer,
        status -> Varchar,
        created_at -> BigInt,
        updated_at -> BigInt,
    }
}

table! {
    playlist_materials (id) {
        id -> Varchar,
        playlist_id -> Varchar,
        material_id -> Varchar,
        sort_index -> Integer,
        play_mode -> Nullable<Varchar>,
        start_time -> Nullable<Time>,
        end_time -> Nullable<Time>,
        created_at -> BigInt,
    }
}

table! {
    device_playlist_bindings (id) {
        id -> Varchar,
        device_id -> Varchar,
        playlist_id -> Varchar,
        layer_type -> Varchar,
        bound_at -> BigInt,
        bound_by -> Nullable<Varchar>,
    }
}

table! {
    group_playlist_bindings (id) {
        id -> Varchar,
        group_id -> Varchar,
        playlist_id -> Varchar,
        layer_type -> Varchar,
        device_model -> Nullable<Varchar>,
        bound_at -> BigInt,
    }
}

table! {
    download_records (id) {
        id -> Varchar,
        device_id -> Varchar,
        material_id -> Varchar,
        file_size -> BigInt,
        download_status -> Varchar,
        download_ip -> Nullable<Varchar>,
        completed_at -> BigInt,
        created_at -> BigInt,
    }
}

table! {
    agent_traffic_quotas (id) {
        id -> Varchar,
        agent_id -> Varchar,
        total_quota -> BigInt,
        used_quota -> BigInt,
        quota_period -> Nullable<Varchar>,
        period_start -> Nullable<BigInt>,
        period_end -> Nullable<BigInt>,
        download_enabled -> Tinyint,
        created_at -> BigInt,
        updated_at -> BigInt,
    }
}

table! {
    vod_update_packages (id) {
        id -> Varchar,
        package_name -> Varchar,
        package_type -> Varchar,
        version_code -> BigInt,
        status -> Varchar,
        description -> Nullable<Text>,
        source_file_count -> Integer,
        video_file_count -> Integer,
        song_count -> Integer,
        total_size -> BigInt,
        published_at -> Nullable<BigInt>,
        created_by -> Nullable<Varchar>,
        created_at -> BigInt,
        updated_at -> BigInt,
        target_scope -> Varchar,
        target_machines -> Nullable<Json>,
    }
}

table! {
    vod_update_files (id) {
        id -> Varchar,
        package_id -> Nullable<Varchar>,
        file_role -> Varchar,
        file_name -> Varchar,
        storage_path -> Varchar,
        download_url -> Varchar,
        file_size -> BigInt,
        md5 -> Varchar,
        sha256 -> Nullable<Varchar>,
        import_status -> Varchar,
        imported_at -> Nullable<BigInt>,
        created_at -> BigInt,
        updated_at -> BigInt,
    }
}

table! {
    cloud_vod_songs (id) {
        id -> Varchar,
        package_id -> Varchar,
        source_file_id -> Varchar,
        song_no -> Varchar,
        song_name -> Varchar,
        singer_name -> Nullable<Varchar>,
        song_path -> Nullable<Varchar>,
        video_file_name -> Nullable<Varchar>,
        raw_line -> Nullable<Text>,
        created_at -> BigInt,
        updated_at -> BigInt,
    }
}
// App版本控制表
table! {
    app_versions (id) {
        id -> Varchar,
        version_name -> Varchar,
        version_code -> Integer,
        hardware -> Varchar,
        signing_sha256 -> Nullable<Varchar>,
        target_scope -> Varchar,
        target_id -> Nullable<Varchar>,
        target_ids -> Nullable<Json>,
        device_model -> Nullable<Varchar>,
        download_url -> Varchar,
        file_size -> BigInt,
        md5 -> Varchar,
        sha256 -> Nullable<Varchar>,
        release_notes -> Nullable<Text>,
        force_update -> Tinyint,
        min_supported_version -> Nullable<Integer>,
        status -> Varchar,
        published_at -> Nullable<BigInt>,
        created_by -> Nullable<Varchar>,
        created_at -> BigInt,
        updated_at -> BigInt,
    }
}

joinable!(merchant_groups -> users (agent_id));
joinable!(device_group_relations -> devices (device_id));
joinable!(device_group_relations -> merchant_groups (group_id));
joinable!(playlists -> merchant_groups (group_id));
joinable!(playlist_materials -> playlists (playlist_id));
joinable!(playlist_materials -> materials (material_id));
joinable!(device_playlist_bindings -> devices (device_id));
joinable!(device_playlist_bindings -> playlists (playlist_id));
joinable!(download_records -> devices (device_id));
joinable!(download_records -> materials (material_id));

allow_tables_to_appear_in_same_query!(
    users,
    devices,
    remote_account_devices,
    material_categories,
    materials,
    merchant_groups,
    device_group_relations,
    playlists,
    playlist_materials,
    device_playlist_bindings,
    group_playlist_bindings,
    download_records,
    agent_traffic_quotas,
    app_versions,
    vod_update_packages,
    vod_update_files,
    cloud_vod_songs,
);
