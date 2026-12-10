//! 照準、弾数、リロードとカーソル捕捉の案内を表示する。

use bevy::{prelude::*, ui::UiSystems};

use crate::{ClientSet, input::CursorGrab, target::TargetHit, weapon::Weapon};

const HIT_MARKER_SECONDS: f32 = 0.1;
const RETICLE_COLOR: Color = Color::WHITE;
const HIT_COLOR: Color = Color::srgb(1.0, 0.28, 0.20);

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_hud).add_systems(
            PostUpdate,
            (present_weapon, present_reticle)
                .in_set(ClientSet::Present)
                .before(UiSystems::Prepare),
        );
    }
}

#[derive(Component)]
struct Reticle;

#[derive(Component)]
struct AmmoText;

#[derive(Component)]
enum HudNotice {
    Reloading,
    Capture,
}

fn spawn_hud(mut commands: Commands, weapon: Res<Weapon>) {
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            width: px(6),
            height: px(6),
            left: px(0),
            right: px(0),
            top: px(0),
            bottom: px(0),
            margin: UiRect::all(auto()),
            ..default()
        },
        BackgroundColor(RETICLE_COLOR),
        Reticle,
    ));
    commands.spawn((
        Text::new("CLICK TO PLAY / ESC TO RELEASE"),
        TextFont::from_font_size(16.0),
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            left: px(20),
            top: px(18),
            padding: UiRect::axes(px(10), px(6)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.03, 0.05, 0.08, 0.76)),
        HudNotice::Capture,
    ));
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: px(20),
                bottom: px(18),
                padding: UiRect::axes(px(13), px(8)),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::End,
                ..default()
            },
            BackgroundColor(Color::srgba(0.03, 0.05, 0.08, 0.76)),
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new(weapon.spec.name),
                TextFont::from_font_size(14.0),
                TextColor(Color::srgb(0.83, 0.89, 0.94)),
            ));
            panel.spawn((Text::default(), TextFont::from_font_size(28.0), AmmoText));
            panel.spawn((
                Text::new("RELOADING"),
                TextFont::from_font_size(14.0),
                TextColor(Color::srgb(1.0, 0.72, 0.34)),
                Visibility::Hidden,
                HudNotice::Reloading,
            ));
        });
}

fn present_weapon(
    weapon: Res<Weapon>,
    grab: Res<CursorGrab>,
    mut ammo: Single<&mut Text, With<AmmoText>>,
    mut last_ammo: Local<Option<(u32, u32)>>,
    mut notices: Query<(&HudNotice, &mut Visibility)>,
) {
    let counts = (weapon.state.magazine, weapon.state.reserve);
    if *last_ammo != Some(counts) {
        let (magazine, reserve) = counts;
        ammo.0 = format!("{magazine} / {reserve}");
        *last_ammo = Some(counts);
    }
    for (notice, mut visibility) in &mut notices {
        let visible = match notice {
            HudNotice::Reloading => weapon.state.reload_remaining.is_some(),
            HudNotice::Capture => !grab.0,
        };
        visibility.set_if_neq(if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

fn present_reticle(
    time: Res<Time>,
    mut reticle: Single<&mut BackgroundColor, With<Reticle>>,
    mut hits: MessageReader<TargetHit>,
    mut hit_remaining: Local<f32>,
) {
    if hits.read().last().is_some() {
        *hit_remaining = HIT_MARKER_SECONDS;
    } else {
        *hit_remaining = (*hit_remaining - time.delta_secs()).max(0.0);
    }
    let color = if *hit_remaining > 0.0 {
        HIT_COLOR
    } else {
        RETICLE_COLOR
    };
    reticle.set_if_neq(BackgroundColor(color));
}
