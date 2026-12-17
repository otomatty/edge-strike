use bevy::prelude::*;
use clap::Parser;
use edge_client::{ClientPlugins, settings::Cli};

fn main() -> std::io::Result<()> {
    let cli = Cli::parse();
    let settings = cli.load_settings();
    let window = settings.graphics.window();
    let assets = cli.asset_plugin()?;

    let mut app = App::new();
    if let Some(room) = cli.realtime_room() {
        app.insert_resource(room);
    }
    app.insert_resource(cli.preferred_relay())
        .insert_resource(cli.arena)
        .insert_resource(edge_client::weapon::Loadout([cli.weapon, cli.weapon_p2]))
        .insert_resource(cli.preferences())
        .insert_resource(settings)
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(window),
                    ..default()
                })
                .set(assets),
        )
        .add_plugins(ClientPlugins)
        .run();
    Ok(())
}
