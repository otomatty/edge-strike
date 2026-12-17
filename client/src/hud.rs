//! 照準、弾数、リロードとカーソル捕捉の案内を表示する。

use bevy::{prelude::*, ui::UiSystems};

use crate::{ClientSet, input::CursorGrab, target::TargetHit, weapon::Weapon};

const HIT_MARKER_SECONDS: f32 = 0.1;
const RETICLE_COLOR: Color = Color::WHITE;
const HIT_COLOR: Color = Color::srgb(1.0, 0.28, 0.20);

#[derive(Component)]
struct PracticeHud;

fn display_practice(
    round: Option<Res<crate::round::Round>>,
    mut roots: Query<&mut Visibility, With<PracticeHud>>,
) {
    let visible = round.is_none_or(|round| round.duel().is_none());
    for mut root in &mut roots {
        root.set_if_neq(if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_hud).add_systems(
            PostUpdate,
            (display_practice, present_weapon, present_reticle)
                .in_set(ClientSet::Present)
                .before(UiSystems::Prepare),
        );
    }
}

#[derive(Component)]
struct Reticle {
    center: bool,
}

#[derive(Component)]
struct AmmoText;

#[derive(Component)]
struct WeaponLabel;

#[derive(Component)]
enum HudNotice {
    Reloading,
    Capture,
}

fn spawn_hud(mut commands: Commands, weapon: Res<Weapon>) {
    const THICKNESS: f32 = 2.0;
    const ARM_LENGTH: f32 = 8.0;
    const CENTER_GAP: f32 = 5.0;
    const CENTER: f32 = CENTER_GAP + ARM_LENGTH;
    const AXIS: f32 = CENTER - THICKNESS / 2.0;
    const POSITIVE_ARM_START: f32 = CENTER + CENTER_GAP;

    commands
        .spawn((
            PracticeHud,
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: percent(100),
                height: percent(100),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|overlay| {
            overlay
                .spawn((
                    Node {
                        width: px(CENTER * 2.0),
                        height: px(CENTER * 2.0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|crosshair| {
                    // 中心の点と、中心座標から 5 px 離れた上下左右の線を置く。
                    for (left, top, width, height) in [
                        (AXIS, AXIS, THICKNESS, THICKNESS),
                        (AXIS, 0.0, THICKNESS, ARM_LENGTH),
                        (AXIS, POSITIVE_ARM_START, THICKNESS, ARM_LENGTH),
                        (0.0, AXIS, ARM_LENGTH, THICKNESS),
                        (POSITIVE_ARM_START, AXIS, ARM_LENGTH, THICKNESS),
                    ] {
                        crosshair.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(left),
                                top: px(top),
                                width: px(width),
                                height: px(height),
                                ..default()
                            },
                            BackgroundColor(RETICLE_COLOR),
                            Pickable::IGNORE,
                            Reticle {
                                center: left == AXIS && top == AXIS,
                            },
                        ));
                    }
                });
        });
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
            PracticeHud,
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
                WeaponLabel,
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
    round: Option<Res<crate::round::Round>>,
    mut ammo: Single<&mut Text, With<AmmoText>>,
    mut title: Single<&mut Text, (With<WeaponLabel>, Without<AmmoText>)>,
    mut last_ammo: Local<Option<(u32, u32)>>,
    mut notices: Query<(&HudNotice, &mut Visibility)>,
) {
    if title.0 != weapon.spec.name {
        title.0 = weapon.spec.name.to_string();
    }
    let counts = (weapon.state.magazine, weapon.state.reserve);
    if *last_ammo != Some(counts) {
        let (magazine, reserve) = counts;
        ammo.0 = format!("{magazine} / {reserve}");
        *last_ammo = Some(counts);
    }
    for (notice, mut visibility) in &mut notices {
        let visible = match notice {
            HudNotice::Reloading => weapon.state.reload_remaining.is_some(),
            // 通信対戦の操作案内は得点欄に出す。Esc の動作も練習時と異なる。
            HudNotice::Capture => !grab.0 && round.as_ref().is_none_or(|r| r.duel().is_none()),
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
    sights: Res<crate::weapon::Sights>,
    mut reticle: Query<(&Reticle, &mut BackgroundColor)>,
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
    for (shape, mut part) in &mut reticle {
        let hide = sights.raised(0) && !shape.center && *hit_remaining == 0.;
        part.set_if_neq(BackgroundColor(if hide { Color::NONE } else { color }));
    }
}
