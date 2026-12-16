//! タイトルの右側は対戦地区の選択専用。上下キーの種目選択とは独立に操作する。
use super::{DIM, INK, MINT, ROW, Round, Screen, label};
use crate::map::SelectedArena;
use bevy::{input::keyboard::Key, picking::hover::Hovered, prelude::*};
use edge_shared::duel::Arena;

#[derive(Component)]
pub(super) struct Tab(Arena);

fn index(arena: Arena) -> usize {
    Arena::ALL.iter().position(|&a| a == arena).unwrap()
}

fn info(arena: Arena) -> (&'static str, &'static str) {
    match arena {
        Arena::Basin => ("PORT", "Container yard  /  Twin gantries"),
        Arena::Market => ("MARKET", "Fish market  /  Clock square"),
        Arena::Grove => ("GROVE", "Glasshouses  /  Canopy walk"),
        Arena::Plant => ("PLANT", "Power station  /  Split levels"),
    }
}

pub(super) fn artwork(arena: SelectedArena) -> &'static str {
    match arena.0 {
        Arena::Basin => "desktop/port.png",
        Arena::Market => "desktop/market.png",
        Arena::Grove => "desktop/grove.png",
        Arena::Plant => "desktop/plant.png",
    }
}

pub(super) fn pick(
    round: Res<Round>,
    (keys, logical): (Res<ButtonInput<KeyCode>>, Res<ButtonInput<Key>>),
    mouse: Res<ButtonInput<MouseButton>>,
    mut area: ResMut<SelectedArena>,
    mut tabs: Query<(&Tab, &Hovered, &mut BackgroundColor)>,
) {
    if round.screen != Screen::Home {
        return;
    }
    let i = index(area.0);
    let n = Arena::ALL.len();
    if keys.just_pressed(KeyCode::ArrowLeft) || logical.just_pressed(Key::ArrowLeft) {
        area.0 = Arena::ALL[(i + n - 1) % n];
    } else if keys.just_pressed(KeyCode::ArrowRight) || logical.just_pressed(Key::ArrowRight) {
        area.0 = Arena::ALL[(i + 1) % n];
    }
    for (&Tab(arena), hovered, mut bg) in &mut tabs {
        if hovered.0 && mouse.just_pressed(MouseButton::Left) {
            area.set_if_neq(SelectedArena(arena));
        }
        let fill = if arena == area.0 {
            MINT
        } else if hovered.0 {
            Color::srgb(0.15, 0.38, 0.42)
        } else {
            ROW
        };
        bg.set_if_neq(BackgroundColor(fill));
    }
}

pub(super) fn picker(root: &mut ChildSpawnerCommands, area: SelectedArena) {
    let bounds = area.0.site().floor();
    let span = bounds.max - bounds.min;
    let number = format!(
        "DUEL MAP   {:02} / {:02}",
        index(area.0) + 1,
        Arena::ALL.len()
    );
    let dimensions = format!("{:.0} x {:.0} m", span.x, span.z);
    let row = || Node {
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::Center,
        flex_wrap: FlexWrap::Wrap,
        column_gap: vmin(1.1),
        row_gap: vmin(1.1),
        ..default()
    };
    let column = Node {
        min_width: px(0),
        flex_grow: 1.,
        flex_basis: px(0),
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::End,
        align_items: AlignItems::End,
        padding: UiRect::axes(vmin(3.6), vmin(5.2)),
        ..default()
    };
    let card = Node {
        width: percent(100),
        max_width: vmin(76),
        flex_direction: FlexDirection::Column,
        padding: UiRect::all(vmin(2.5)),
        row_gap: vmin(1.25),
        ..default()
    };
    root.spawn(column).with_children(|space| {
        space
            .spawn((
                card,
                BackgroundColor(Color::srgba(0.013, 0.053, 0.09, 0.94)),
            ))
            .with_children(|panel| {
                panel.spawn(row()).with_children(|top| {
                    top.spawn(label(number, 2.1, MINT));
                    top.spawn(label("<  LEFT / RIGHT  >", 1.95, DIM));
                });
                panel.spawn(row()).with_children(|title| {
                    title.spawn(label(area.title(), 4.1, Color::WHITE));
                    title.spawn(label(dimensions, 2.4, MINT));
                });
                panel.spawn(label(info(area.0).1, 2.1, DIM));
                panel
                    .spawn(Node {
                        margin: UiRect::top(vmin(0.6)),
                        ..row()
                    })
                    .with_children(|tabs| {
                        for arena in Arena::ALL {
                            let chosen = area.0 == arena;
                            let tab = Node {
                                flex_basis: vmin(11.8),
                                flex_grow: 1.,
                                height: vmin(5.75),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                ..default()
                            };
                            tabs.spawn((
                                Tab(arena),
                                Hovered::default(),
                                tab,
                                BackgroundColor(if chosen { MINT } else { ROW }),
                            ))
                            .with_child(label(
                                info(arena).0,
                                2.2,
                                if chosen { INK } else { Color::WHITE },
                            ));
                        }
                    });
            });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_once_wraps_and_ignores_gameplay_inputs() {
        let mut app = App::new();
        app.init_resource::<Round>()
            .init_resource::<SelectedArena>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<Key>>()
            .add_systems(Update, pick);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowLeft);
        app.world_mut()
            .resource_mut::<ButtonInput<Key>>()
            .press(Key::ArrowLeft);
        app.update();
        assert_eq!(app.world().resource::<SelectedArena>().0, Arena::Plant);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        let mut logical = app.world_mut().resource_mut::<ButtonInput<Key>>();
        logical.reset_all();
        logical.press(Key::ArrowRight);
        app.update();
        assert_eq!(app.world().resource::<SelectedArena>().0, Arena::Basin);
        app.world_mut()
            .resource_mut::<ButtonInput<Key>>()
            .reset_all();
        app.world_mut()
            .spawn((Tab(Arena::Grove), Hovered(true), BackgroundColor::default()));
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        assert_eq!(app.world().resource::<SelectedArena>().0, Arena::Grove);
        app.world_mut().resource_mut::<Round>().screen = Screen::Playing;
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowRight);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .reset_all();
        app.update();
        assert_eq!(app.world().resource::<SelectedArena>().0, Arena::Grove);
    }
}
