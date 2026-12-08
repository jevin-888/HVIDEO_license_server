use actix_web::{web, HttpResponse, Result};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};

use crate::db::DbPool;
use crate::schema::{device_models, industry_categories, layer_type_configs, material_categories};

// ==========================================
// 数据模型
// ==========================================

#[derive(Queryable, Selectable, Serialize, Clone)]
#[diesel(table_name = device_models)]
#[diesel(check_for_backend(diesel::mysql::Mysql))]
pub struct DeviceModel {
    pub id: String,
    pub model_code: String,
    pub model_name: String,
    pub description: Option<String>,
    pub sort_order: i32,
    pub is_active: i8,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Insertable)]
#[diesel(table_name = device_models)]
pub struct NewDeviceModel {
    pub id: String,
    pub model_code: String,
    pub model_name: String,
    pub description: Option<String>,
    pub sort_order: i32,
    pub is_active: i8,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Queryable, Selectable, Serialize, Clone)]
#[diesel(table_name = industry_categories)]
#[diesel(check_for_backend(diesel::mysql::Mysql))]
pub struct IndustryCategory {
    pub id: String,
    pub category_code: String,
    pub category_name: String,
    pub parent_code: Option<String>,
    pub description: Option<String>,
    pub sort_order: i32,
    pub is_active: i8,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Insertable)]
#[diesel(table_name = industry_categories)]
pub struct NewIndustryCategory {
    pub id: String,
    pub category_code: String,
    pub category_name: String,
    pub parent_code: Option<String>,
    pub description: Option<String>,
    pub sort_order: i32,
    pub is_active: i8,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Queryable, Selectable, Serialize, Clone)]
#[diesel(table_name = layer_type_configs)]
#[diesel(check_for_backend(diesel::mysql::Mysql))]
pub struct LayerTypeConfig {
    pub id: String,
    pub layer_code: String,
    pub layer_name: String,
    pub description: Option<String>,
    pub sort_order: i32,
    pub is_active: i8,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Insertable)]
#[diesel(table_name = layer_type_configs)]
pub struct NewLayerTypeConfig {
    pub id: String,
    pub layer_code: String,
    pub layer_name: String,
    pub description: Option<String>,
    pub sort_order: i32,
    pub is_active: i8,
    pub created_at: i64,
    pub updated_at: i64,
}

// ==========================================
// 请求体
// ==========================================

#[derive(Deserialize)]
pub struct CreateDeviceModelReq {
    pub model_code: String,
    pub model_name: String,
    pub description: Option<String>,
    pub sort_order: Option<i32>,
}

#[derive(Deserialize)]
pub struct UpdateDeviceModelReq {
    pub model_name: Option<String>,
    pub description: Option<String>,
    pub sort_order: Option<i32>,
    pub is_active: Option<i8>,
}

#[derive(Deserialize)]
pub struct CreateIndustryCategoryReq {
    pub category_code: String,
    pub category_name: String,
    pub parent_code: Option<String>,
    pub description: Option<String>,
    pub sort_order: Option<i32>,
}

#[derive(Deserialize)]
pub struct UpdateIndustryCategoryReq {
    pub category_name: Option<String>,
    pub parent_code: Option<String>,
    pub description: Option<String>,
    pub sort_order: Option<i32>,
    pub is_active: Option<i8>,
}

#[derive(Deserialize)]
pub struct CreateLayerTypeReq {
    pub layer_code: String,
    pub layer_name: String,
    pub description: Option<String>,
    pub sort_order: Option<i32>,
}

#[derive(Deserialize)]
pub struct UpdateLayerTypeReq {
    pub layer_name: Option<String>,
    pub description: Option<String>,
    pub sort_order: Option<i32>,
    pub is_active: Option<i8>,
}

// ==========================================
// 工具函数
// ==========================================

fn now_ts() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn new_uuid() -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut h = DefaultHasher::new();
    now_ts().hash(&mut h);
    std::thread::current().id().hash(&mut h);
    format!(
        "{:016x}{:016x}",
        h.finish(),
        h.finish().wrapping_mul(0x9e3779b97f4a7c15)
    )
}

// ==========================================
// 读取接口（公开，前端上传时使用）
// ==========================================

/// 一次性获取所有配置（前端上传 Modal 使用）
pub async fn get_all_configs(pool: web::Data<DbPool>) -> Result<HttpResponse> {
    let mut conn = pool.get().map_err(|e| {
        actix_web::error::ErrorInternalServerError(format!("数据库连接失败: {}", e))
    })?;

    let models = device_models::table
        .filter(device_models::is_active.eq(1i8))
        .order(device_models::sort_order.asc())
        .select(DeviceModel::as_select())
        .load::<DeviceModel>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询设备型号失败: {}", e))
        })?;

    let categories = industry_categories::table
        .filter(industry_categories::is_active.eq(1i8))
        .order(industry_categories::sort_order.asc())
        .select(IndustryCategory::as_select())
        .load::<IndustryCategory>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询行业分类失败: {}", e))
        })?;

    let layers = layer_type_configs::table
        .filter(layer_type_configs::is_active.eq(1i8))
        .order(layer_type_configs::sort_order.asc())
        .select(LayerTypeConfig::as_select())
        .load::<LayerTypeConfig>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询图层类型失败: {}", e))
        })?;

    let mat_cats = material_categories::table
        .filter(material_categories::is_active.eq(1i8))
        .order(material_categories::sort_order.asc())
        .select(MaterialCategory::as_select())
        .load::<MaterialCategory>(&mut conn)
        .map_err(|e| {
            actix_web::error::ErrorInternalServerError(format!("查询素材分类失败: {}", e))
        })?;

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "code": 0,
        "data": {
            "device_models": models,
            "industry_categories": categories,
            "layer_types": layers,
            "material_categories": mat_cats
        }
    })))
}

// ==========================================
// 设备型号 CRUD
// ==========================================

pub async fn list_device_models(pool: web::Data<DbPool>) -> Result<HttpResponse> {
    let mut conn = pool
        .get()
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    let list = device_models::table
        .order(device_models::sort_order.asc())
        .select(DeviceModel::as_select())
        .load::<DeviceModel>(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"data":list})))
}

pub async fn create_device_model(
    pool: web::Data<DbPool>,
    body: web::Json<CreateDeviceModelReq>,
) -> Result<HttpResponse> {
    let mut conn = pool
        .get()
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    let now = now_ts();
    let new = NewDeviceModel {
        id: new_uuid(),
        model_code: body.model_code.clone(),
        model_name: body.model_name.clone(),
        description: body.description.clone(),
        sort_order: body.sort_order.unwrap_or(0),
        is_active: 1,
        created_at: now,
        updated_at: now,
    };
    diesel::insert_into(device_models::table)
        .values(&new)
        .execute(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"message":"创建成功"})))
}

pub async fn update_device_model(
    pool: web::Data<DbPool>,
    path: web::Path<String>,
    body: web::Json<UpdateDeviceModelReq>,
) -> Result<HttpResponse> {
    let id = path.into_inner();
    let mut conn = pool
        .get()
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    let now = now_ts();
    if let Some(name) = &body.model_name {
        diesel::update(device_models::table.filter(device_models::id.eq(&id)))
            .set(device_models::model_name.eq(name))
            .execute(&mut conn)
            .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    }
    if let Some(desc) = &body.description {
        diesel::update(device_models::table.filter(device_models::id.eq(&id)))
            .set(device_models::description.eq(desc))
            .execute(&mut conn)
            .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    }
    if let Some(order) = body.sort_order {
        diesel::update(device_models::table.filter(device_models::id.eq(&id)))
            .set(device_models::sort_order.eq(order))
            .execute(&mut conn)
            .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    }
    if let Some(active) = body.is_active {
        diesel::update(device_models::table.filter(device_models::id.eq(&id)))
            .set(device_models::is_active.eq(active))
            .execute(&mut conn)
            .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    }
    diesel::update(device_models::table.filter(device_models::id.eq(&id)))
        .set(device_models::updated_at.eq(now))
        .execute(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"message":"更新成功"})))
}

pub async fn delete_device_model(
    pool: web::Data<DbPool>,
    path: web::Path<String>,
) -> Result<HttpResponse> {
    let id = path.into_inner();
    let mut conn = pool
        .get()
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    diesel::delete(device_models::table.filter(device_models::id.eq(&id)))
        .execute(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"message":"删除成功"})))
}

// ==========================================
// 行业分类 CRUD
// ==========================================

pub async fn list_industry_categories(pool: web::Data<DbPool>) -> Result<HttpResponse> {
    let mut conn = pool
        .get()
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    let list = industry_categories::table
        .order(industry_categories::sort_order.asc())
        .select(IndustryCategory::as_select())
        .load::<IndustryCategory>(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"data":list})))
}

pub async fn create_industry_category(
    pool: web::Data<DbPool>,
    body: web::Json<CreateIndustryCategoryReq>,
) -> Result<HttpResponse> {
    let mut conn = pool
        .get()
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    let now = now_ts();
    let new = NewIndustryCategory {
        id: new_uuid(),
        category_code: body.category_code.clone(),
        category_name: body.category_name.clone(),
        parent_code: body.parent_code.clone(),
        description: body.description.clone(),
        sort_order: body.sort_order.unwrap_or(0),
        is_active: 1,
        created_at: now,
        updated_at: now,
    };
    diesel::insert_into(industry_categories::table)
        .values(&new)
        .execute(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"message":"创建成功"})))
}

pub async fn update_industry_category(
    pool: web::Data<DbPool>,
    path: web::Path<String>,
    body: web::Json<UpdateIndustryCategoryReq>,
) -> Result<HttpResponse> {
    let id = path.into_inner();
    let mut conn = pool
        .get()
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    let now = now_ts();
    if let Some(name) = &body.category_name {
        diesel::update(industry_categories::table.filter(industry_categories::id.eq(&id)))
            .set(industry_categories::category_name.eq(name))
            .execute(&mut conn)
            .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    }
    if let Some(pc) = &body.parent_code {
        diesel::update(industry_categories::table.filter(industry_categories::id.eq(&id)))
            .set(industry_categories::parent_code.eq(pc))
            .execute(&mut conn)
            .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    }
    if let Some(desc) = &body.description {
        diesel::update(industry_categories::table.filter(industry_categories::id.eq(&id)))
            .set(industry_categories::description.eq(desc))
            .execute(&mut conn)
            .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    }
    if let Some(order) = body.sort_order {
        diesel::update(industry_categories::table.filter(industry_categories::id.eq(&id)))
            .set(industry_categories::sort_order.eq(order))
            .execute(&mut conn)
            .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    }
    if let Some(active) = body.is_active {
        diesel::update(industry_categories::table.filter(industry_categories::id.eq(&id)))
            .set(industry_categories::is_active.eq(active))
            .execute(&mut conn)
            .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    }
    diesel::update(industry_categories::table.filter(industry_categories::id.eq(&id)))
        .set(industry_categories::updated_at.eq(now))
        .execute(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"message":"更新成功"})))
}

pub async fn delete_industry_category(
    pool: web::Data<DbPool>,
    path: web::Path<String>,
) -> Result<HttpResponse> {
    let id = path.into_inner();
    let mut conn = pool
        .get()
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    diesel::delete(industry_categories::table.filter(industry_categories::id.eq(&id)))
        .execute(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"message":"删除成功"})))
}

// ==========================================
// 图层类型 CRUD
// ==========================================

pub async fn list_layer_types(pool: web::Data<DbPool>) -> Result<HttpResponse> {
    let mut conn = pool
        .get()
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    let list = layer_type_configs::table
        .order(layer_type_configs::sort_order.asc())
        .select(LayerTypeConfig::as_select())
        .load::<LayerTypeConfig>(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"data":list})))
}

pub async fn create_layer_type(
    pool: web::Data<DbPool>,
    body: web::Json<CreateLayerTypeReq>,
) -> Result<HttpResponse> {
    let mut conn = pool
        .get()
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    let now = now_ts();
    let new = NewLayerTypeConfig {
        id: new_uuid(),
        layer_code: body.layer_code.clone(),
        layer_name: body.layer_name.clone(),
        description: body.description.clone(),
        sort_order: body.sort_order.unwrap_or(0),
        is_active: 1,
        created_at: now,
        updated_at: now,
    };
    diesel::insert_into(layer_type_configs::table)
        .values(&new)
        .execute(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"message":"创建成功"})))
}

pub async fn update_layer_type(
    pool: web::Data<DbPool>,
    path: web::Path<String>,
    body: web::Json<UpdateLayerTypeReq>,
) -> Result<HttpResponse> {
    let id = path.into_inner();
    let mut conn = pool
        .get()
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    let now = now_ts();
    if let Some(name) = &body.layer_name {
        diesel::update(layer_type_configs::table.filter(layer_type_configs::id.eq(&id)))
            .set(layer_type_configs::layer_name.eq(name))
            .execute(&mut conn)
            .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    }
    if let Some(desc) = &body.description {
        diesel::update(layer_type_configs::table.filter(layer_type_configs::id.eq(&id)))
            .set(layer_type_configs::description.eq(desc))
            .execute(&mut conn)
            .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    }
    if let Some(order) = body.sort_order {
        diesel::update(layer_type_configs::table.filter(layer_type_configs::id.eq(&id)))
            .set(layer_type_configs::sort_order.eq(order))
            .execute(&mut conn)
            .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    }
    if let Some(active) = body.is_active {
        diesel::update(layer_type_configs::table.filter(layer_type_configs::id.eq(&id)))
            .set(layer_type_configs::is_active.eq(active))
            .execute(&mut conn)
            .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    }
    diesel::update(layer_type_configs::table.filter(layer_type_configs::id.eq(&id)))
        .set(layer_type_configs::updated_at.eq(now))
        .execute(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"message":"更新成功"})))
}

pub async fn delete_layer_type(
    pool: web::Data<DbPool>,
    path: web::Path<String>,
) -> Result<HttpResponse> {
    let id = path.into_inner();
    let mut conn = pool
        .get()
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    diesel::delete(layer_type_configs::table.filter(layer_type_configs::id.eq(&id)))
        .execute(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"message":"删除成功"})))
}

// ==========================================
// 素材分类 CRUD
// ==========================================

#[derive(Queryable, Selectable, Serialize, Clone)]
#[diesel(table_name = material_categories)]
#[diesel(check_for_backend(diesel::mysql::Mysql))]
pub struct MaterialCategory {
    pub id: String,
    pub category_code: String,
    pub category_name: String,
    pub description: Option<String>,
    pub sort_order: i32,
    pub is_active: i8,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Insertable)]
#[diesel(table_name = material_categories)]
pub struct NewMaterialCategory {
    pub id: String,
    pub category_code: String,
    pub category_name: String,
    pub description: Option<String>,
    pub sort_order: i32,
    pub is_active: i8,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Deserialize)]
pub struct CreateMaterialCategoryReq {
    pub category_code: String,
    pub category_name: String,
    pub description: Option<String>,
    pub sort_order: Option<i32>,
}

#[derive(Deserialize)]
pub struct UpdateMaterialCategoryReq {
    pub category_name: Option<String>,
    pub description: Option<String>,
    pub sort_order: Option<i32>,
    pub is_active: Option<i8>,
}

pub async fn list_material_categories(pool: web::Data<DbPool>) -> Result<HttpResponse> {
    let mut conn = pool
        .get()
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    let list = material_categories::table
        .order(material_categories::sort_order.asc())
        .select(MaterialCategory::as_select())
        .load::<MaterialCategory>(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"data":list})))
}

pub async fn create_material_category(
    pool: web::Data<DbPool>,
    body: web::Json<CreateMaterialCategoryReq>,
) -> Result<HttpResponse> {
    let mut conn = pool
        .get()
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    let now = now_ts();
    let new = NewMaterialCategory {
        id: new_uuid(),
        category_code: body.category_code.clone(),
        category_name: body.category_name.clone(),
        description: body.description.clone(),
        sort_order: body.sort_order.unwrap_or(0),
        is_active: 1,
        created_at: now,
        updated_at: now,
    };
    diesel::insert_into(material_categories::table)
        .values(&new)
        .execute(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"message":"创建成功"})))
}

pub async fn update_material_category(
    pool: web::Data<DbPool>,
    path: web::Path<String>,
    body: web::Json<UpdateMaterialCategoryReq>,
) -> Result<HttpResponse> {
    let id = path.into_inner();
    let mut conn = pool
        .get()
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    let now = now_ts();
    if let Some(name) = &body.category_name {
        diesel::update(material_categories::table.filter(material_categories::id.eq(&id)))
            .set(material_categories::category_name.eq(name))
            .execute(&mut conn)
            .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    }
    if let Some(desc) = &body.description {
        diesel::update(material_categories::table.filter(material_categories::id.eq(&id)))
            .set(material_categories::description.eq(desc))
            .execute(&mut conn)
            .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    }
    if let Some(order) = body.sort_order {
        diesel::update(material_categories::table.filter(material_categories::id.eq(&id)))
            .set(material_categories::sort_order.eq(order))
            .execute(&mut conn)
            .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    }
    if let Some(active) = body.is_active {
        diesel::update(material_categories::table.filter(material_categories::id.eq(&id)))
            .set(material_categories::is_active.eq(active))
            .execute(&mut conn)
            .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    }
    diesel::update(material_categories::table.filter(material_categories::id.eq(&id)))
        .set(material_categories::updated_at.eq(now))
        .execute(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"message":"更新成功"})))
}

pub async fn delete_material_category(
    pool: web::Data<DbPool>,
    path: web::Path<String>,
) -> Result<HttpResponse> {
    let id = path.into_inner();
    let mut conn = pool
        .get()
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    diesel::delete(material_categories::table.filter(material_categories::id.eq(&id)))
        .execute(&mut conn)
        .map_err(|e| actix_web::error::ErrorInternalServerError(e.to_string()))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({"code":0,"message":"删除成功"})))
}
