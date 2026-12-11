#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::io::Result<()> {
    use bevy::prelude::*;
    use clap::Parser;
    use edge_client::{ClientPlugins, settings::Cli};

    let cli = Cli::parse();
    let settings = cli.load_settings();
    let window = settings.graphics.window();
    let assets = cli.asset_plugin()?;

    App::new()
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

#[cfg(target_arch = "wasm32")]
fn main() {
    edge_client::web::run();
}
