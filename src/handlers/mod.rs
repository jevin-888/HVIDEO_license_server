pub mod app_version_handlers;
pub mod config_handlers;
pub mod device_sync_handlers;
pub mod legacy_handlers;
pub mod material_handlers;
pub mod merchant_group_handlers;
pub mod playlist_handlers;
pub mod vod_update_handlers;

pub use app_version_handlers::*;
pub use config_handlers::*;
pub use device_sync_handlers::*;
pub use material_handlers::*;
pub use merchant_group_handlers::*;
pub use playlist_handlers::*;
pub use vod_update_handlers::*;
