//! ブラウザ版の起動。ページの URL の `?room=` で部屋を選ぶ。

use bevy::{asset::AssetMetaCheck, prelude::*};

use crate::{
    ClientPlugins,
    net::{NetConfig, NetPlugin},
    settings::Settings,
};

/// 既定の試合サーバー。ビルド時に `EDGE_SERVER_URL` で差し替えられる。
const DEFAULT_SERVER: &str = "wss://edge-strike-match.saedgewell.workers.dev";
const DEFAULT_ROOM: &str = "lobby";

/// サーバーの部屋名の規則（英数字、`_`、`-`、1〜64 文字）に合わせる。
pub fn sanitize_room(raw: &str) -> String {
    let room: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(64)
        .collect();
    if room.is_empty() {
        DEFAULT_ROOM.to_owned()
    } else {
        room
    }
}

#[cfg(target_arch = "wasm32")]
fn query_room() -> String {
    let search = web_sys::window()
        .and_then(|window| window.location().search().ok())
        .unwrap_or_default();
    let room = web_sys::UrlSearchParams::new_with_str(&search)
        .ok()
        .and_then(|params| params.get("room"))
        .unwrap_or_default();
    sanitize_room(&room)
}

#[cfg(not(target_arch = "wasm32"))]
fn query_room() -> String {
    DEFAULT_ROOM.to_owned()
}

pub fn run() {
    let room = query_room();
    let server = option_env!("EDGE_SERVER_URL").unwrap_or(DEFAULT_SERVER);
    let config = NetConfig {
        url: format!("{server}/room/{room}/ws"),
        room,
    };
    let settings = Settings::default();
    let window = Window {
        canvas: Some("#edge-strike".into()),
        fit_canvas_to_parent: true,
        prevent_default_event_handling: true,
        ..settings.graphics.window()
    };

    App::new()
        .insert_resource(settings)
        .insert_resource(config)
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(window),
                    ..default()
                })
                .set(AssetPlugin {
                    meta_check: AssetMetaCheck::Never,
                    ..default()
                }),
        )
        .add_plugins(ClientPlugins)
        .add_plugins(NetPlugin)
        .run();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_name_keeps_only_allowed_characters() {
        assert_eq!(sanitize_room("room-1_A"), "room-1_A");
        assert_eq!(sanitize_room("a b/c?d"), "abcd");
        assert_eq!(sanitize_room(""), "lobby");
        assert_eq!(sanitize_room(&"x".repeat(80)).len(), 64);
    }
}
