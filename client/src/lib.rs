//! 入力収集、固定刻みのシミュレーション、描画を組み立てる。

use bevy::{app::PluginGroupBuilder, input::InputSystems, prelude::*, transform::TransformSystems};

pub mod input;
pub mod map;
pub mod player;
pub mod settings;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum ClientSet {
    CollectInput,
    Present,
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum SimSet {
    Advance,
}

struct ClientSchedulesPlugin;

impl Plugin for ClientSchedulesPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(PreUpdate, ClientSet::CollectInput.after(InputSystems))
            .configure_sets(FixedUpdate, SimSet::Advance)
            .configure_sets(
                PostUpdate,
                ClientSet::Present.before(TransformSystems::Propagate),
            );
    }
}

/// MinimalPlugins と InputPlugin を使う App に追加する。
pub struct HeadlessClientPlugins;

impl PluginGroup for HeadlessClientPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(ClientSchedulesPlugin)
            .add(settings::SettingsPlugin)
            .add(input::ClientInputPlugin)
            .add(map::MapPlugin)
            .add(player::PlayerPlugin)
    }
}

/// DefaultPlugins を使う App に追加する。
pub struct ClientPlugins;

impl PluginGroup for ClientPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add_group(HeadlessClientPlugins)
            .add(input::CursorWindowPlugin)
            .add(map::MapRenderPlugin)
            .add(player::PlayerCameraPlugin)
            .add(settings::GraphicsApplyPlugin)
    }
}
