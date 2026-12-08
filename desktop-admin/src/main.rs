#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

const DEFAULT_ADMIN_URL: &str = "http://60.205.127.117:8080/admin";

fn admin_url(value: Option<&str>) -> Result<tauri::Url, String> {
    let value = value.unwrap_or(DEFAULT_ADMIN_URL).trim();
    let url: tauri::Url = value.parse().map_err(|_| "后台地址格式无效".to_string())?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none()
        || !url.username().is_empty() || url.password().is_some() {
        return Err("后台地址必须是 HTTP/HTTPS 地址，且不能含账号密码".into());
    }
    Ok(url)
}

fn main() {
    let configured = std::env::var("HVIDEO_LICENSE_ADMIN_URL").ok();
    let url = match admin_url(configured.as_deref()) {
        Ok(url) => url,
        Err(error) => {
            tauri::api::dialog::blocking::message(None::<&tauri::Window>, "HVIDEO管理后台", error);
            return;
        }
    };
    // Set the initial URL before WebView creation; setup-time eval races document loading.
    let mut context = tauri::generate_context!();
    context.config_mut().tauri.windows[0].url = tauri::WindowUrl::External(url);
    if let Err(error) = tauri::Builder::default().run(context) {
        tauri::api::dialog::blocking::message(
            None::<&tauri::Window>, "HVIDEO管理后台启动失败",
            format!("无法创建管理窗口。请使用安装包安装 Microsoft Edge WebView2 Runtime 后重试。\n\n{error}"),
        );
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn default_and_custom_http_urls_are_preserved() {
        assert_eq!(super::admin_url(None).unwrap().as_str(), super::DEFAULT_ADMIN_URL);
        assert_eq!(super::admin_url(Some(" https://example.com/admin#devices ")).unwrap().as_str(),
                   "https://example.com/admin#devices");
    }

    #[test]
    fn invalid_or_executable_urls_are_rejected() {
        for value in ["", "broken", "javascript:alert(1)", "file:///C:/test.html", "https://user:secret@example.com/admin"] {
            assert!(super::admin_url(Some(value)).is_err());
        }
    }
}
