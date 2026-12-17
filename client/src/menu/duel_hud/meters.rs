//! 画面ごとに照準を中心にした被弾方向と、体力・装填のゲージを描く。
use super::{INK, MINT};
use crate::{input::LookAngles, round::Round};
use bevy::prelude::*;
use edge_shared::duel::MAX_HEALTH;

#[derive(Component)]
pub(in crate::menu) struct Arc {
    seat: usize,
    offset: f32,
}

#[derive(Component)]
pub(in crate::menu) enum Gauge {
    Health(usize, u8),
    Reload(usize),
}

const WOUND: Color = Color::srgb(1., 0.29, 0.12);
const AMBER: Color = Color::srgb(1., 0.67, 0.2);

pub(super) fn danger(screen: &mut ChildSpawnerCommands, seat: usize) {
    // 同じ中心の9つの線分で円弧を描く。中央の照準は覆わない。
    for i in -4..=4 {
        let offset = i as f32 * 0.145;
        screen
            .spawn((
                Arc { seat, offset },
                Visibility::Hidden,
                UiTransform::IDENTITY,
                Node {
                    position_type: PositionType::Absolute,
                    width: vmin(25),
                    height: vmin(25),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|part| {
                let thickness = 1.12 - offset.abs() * 1.18;
                part.spawn((
                    Node {
                        width: vmin(1.92),
                        height: vmin(thickness),
                        border: UiRect::bottom(px(1)),
                        ..default()
                    },
                    BorderColor::all(Color::srgba(0.20, 0.01, 0., 0.8)),
                    BackgroundColor(WOUND),
                    Pickable::IGNORE,
                ));
            });
    }
}

pub(super) fn gauges(panel: &mut ChildSpawnerCommands, seat: usize) {
    panel
        .spawn((
            Node {
                width: percent(100),
                height: vmin(0.88),
                column_gap: vmin(0.5),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|bar| {
            for i in 0..5 {
                bar.spawn((
                    Node {
                        flex_grow: 1.,
                        flex_basis: px(0),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.20, 0.26, 0.31)),
                    Pickable::IGNORE,
                ))
                .with_children(|slot| {
                    slot.spawn((
                        Gauge::Health(seat, i),
                        Node {
                            width: percent(100),
                            height: percent(100),
                            ..default()
                        },
                        BackgroundColor(MINT),
                        Pickable::IGNORE,
                    ));
                });
            }
        });
    panel
        .spawn((
            Node {
                width: percent(100),
                height: vmin(0.43),
                ..default()
            },
            BackgroundColor(INK),
            Pickable::IGNORE,
        ))
        .with_children(|rail| {
            rail.spawn((
                Gauge::Reload(seat),
                Node {
                    width: percent(0),
                    height: percent(100),
                    ..default()
                },
                BackgroundColor(AMBER),
                Pickable::IGNORE,
            ));
        });
}

pub(in crate::menu) fn update(
    round: Res<Round>,
    look: Res<LookAngles>,
    mut arcs: Query<(&Arc, &mut UiTransform, &mut Visibility, &Children)>,
    mut fills: Query<&mut BackgroundColor, Without<Gauge>>,
    mut bars: Query<(&Gauge, &mut Node, &mut BackgroundColor)>,
) {
    let Some(session) = round.duel() else {
        return;
    };
    let players = session.game.fighters();
    let bearings = [0, 1].map(|seat| {
        let yaw = if seat == 0 {
            look.yaw
        } else {
            players[seat].yaw
        };
        session.damage_bearing(seat, yaw + players[seat].recoil.yaw)
    });
    for (arc, mut transform, mut visible, children) in &mut arcs {
        let Some((rotation, alpha)) = bearings[arc.seat] else {
            visible.set_if_neq(Visibility::Hidden);
            continue;
        };
        visible.set_if_neq(Visibility::Inherited);
        transform.set_if_neq(UiTransform::from_rotation(
            rotation * Rot2::radians(arc.offset),
        ));
        if let Some(child) = children.first()
            && let Ok(mut fill) = fills.get_mut(*child)
        {
            fill.set_if_neq(BackgroundColor(
                WOUND.with_alpha(alpha * (1. - arc.offset.abs() * 0.58)),
            ));
        }
    }
    for (gauge, mut node, mut color) in &mut bars {
        let percent_full = match *gauge {
            Gauge::Health(i, slot) => {
                let hp = players[i].health;
                color.set_if_neq(BackgroundColor(if hp <= 32 || session.hit_ticks[i] > 0 {
                    WOUND
                } else if hp <= 55 {
                    AMBER
                } else {
                    MINT
                }));
                (hp as f32 * 5. / MAX_HEALTH as f32 - f32::from(slot)).clamp(0., 1.)
            }
            Gauge::Reload(i) => players[i].weapon.reload_remaining.map_or(0., |t| {
                (1. - t / players[i].loadout.spec().reload_seconds).clamp(0., 1.)
            }),
        };
        let width = percent(percent_full * 100.);
        if node.width != width {
            node.width = width;
        }
    }
}
