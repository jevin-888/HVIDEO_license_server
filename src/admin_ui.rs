//! Compose the two server panels into the existing admin navigation and layout.
pub fn render() -> String {
    include_str!("admin.html")
        .replace(
            "/* VOD_SHA256 */",
            include_str!("vendor/sha256-0.11.1.min.js"),
        )
        .replace("<!-- H265_PANEL -->", include_str!("h265-ui/panel.html"))
        .replace(
            "<!-- SERVER_LICENSE_PANEL -->",
            include_str!("server-license-ui/panel.html"),
        )
        .replace(
            "<!-- PLAYER_LICENSE_PANEL -->",
            include_str!("player-license-ui/panel.html"),
        )
        .replace("<!-- MATRIX_NODE_LICENSE_PANEL -->", include_str!("matrix-node-license-ui/panel.html"))
        .replace(
            "<!-- SERVER_UPDATE_PANEL -->",
            include_str!("server-update-ui/panel.html"),
        )
        .replace(
            "/* SERVER_PANEL_STYLES */",
            &format!(
                "{}\n{}\n{}",
                include_str!("server-license-ui/main.css"),
                include_str!("player-license-ui/main.css"),
                include_str!("server-update-ui/main.css")
            ),
        )
        .replace(
            "/* SERVER_PANEL_SCRIPTS */",
            &format!(
                "{}\n{}\n{}\n{}\n{}\n{}\n{}",
                include_str!("server-license-ui/app.js"),
                include_str!("player-license-ui/downloads.js"),
                include_str!("player-license-ui/batch.js"),
                include_str!("player-license-ui/app.js"),
                include_str!("server-update-ui/app.js"),
                include_str!("h265-ui/app.js"),
                include_str!("matrix-node-license-ui/app.js")
            ),
        )
}
