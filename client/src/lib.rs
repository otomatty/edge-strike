//! 入力収集、固定刻みのシミュレーション、描画を組み立てる。

use bevy::{app::PluginGroupBuilder, input::InputSystems, prelude::*, transform::TransformSystems};

pub mod duel;
pub mod hit;
pub mod hud;
pub mod input;
mod livery;
pub mod map;
mod menu;
pub mod player;
pub mod round;
pub mod settings;
mod sound;
pub mod target;
pub mod weapon;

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
            .add(target::TargetPlugin)
            .add(weapon::WeaponPlugin)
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
            .add(livery::LiveryPlugin)
            .add(player::PlayerCameraPlugin)
            .add(target::TargetRenderPlugin)
            .add(hud::HudPlugin)
            .add(round::RoundPlugin)
            .add(duel::DuelViewPlugin)
            .add(weapon::WeaponViewPlugin)
            .add(menu::MenuPlugin)
            .add(sound::SoundPlugin)
            .add(settings::GraphicsApplyPlugin)
    }
}
