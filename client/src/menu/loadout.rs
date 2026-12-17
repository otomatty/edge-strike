//! 対戦地区の上で各自の装備を選ぶ。モードと地区のフォーカスは動かさない。
use super::{DIM, INK, MINT, ROW, Round, Screen, label};
use crate::weapon::{Loadout, armory::name};
use bevy::{picking::hover::Hovered, prelude::*};

#[derive(Component)]
pub(super) struct Slot(usize);

pub(super) fn pick(
    round: Res<Round>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut choice: ResMut<Loadout>,
    mut rows: Query<(&Slot, &Hovered, &mut BackgroundColor)>,
) {
    if round.screen != Screen::Home {
        return;
    }
    for (&Slot(i), hover, mut color) in &mut rows {
        if keys.just_pressed([KeyCode::Digit1, KeyCode::Digit2][i])
            || hover.0 && mouse.just_pressed(MouseButton::Left)
        {
            choice.next(i);
        }
        color.set_if_neq(BackgroundColor(if hover.0 {
            Color::srgb(0.13, 0.36, 0.43)
        } else {
            ROW
        }));
    }
}

pub(super) fn panel(parent: &mut ChildSpawnerCommands, loadout: Loadout) {
    parent
        .spawn((
            Node {
                width: percent(100),
                max_width: vmin(76),
                padding: UiRect::all(vmin(2.5)),
                margin: UiRect::bottom(vmin(1.6)),
                flex_direction: FlexDirection::Column,
                row_gap: vmin(1.2),
                ..default()
            },
            BackgroundColor(INK),
        ))
        .with_children(|panel| {
            panel
                .spawn((
                    Node {
                        justify_content: JustifyContent::SpaceBetween,
                        flex_wrap: FlexWrap::Wrap,
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|bar| {
                    bar.spawn(label("LOADOUT", 2.1, MINT));
                    bar.spawn(label("1 / 2   CHANGE WEAPON", 1.9, DIM));
                });
            for (i, kind) in loadout.0.into_iter().enumerate() {
                let spec = kind.spec();
                let mode = if spec.automatic { "AUTO" } else { "SEMI" };
                let owner = ["P1", "P2 / CPU"][i];
                panel
                    .spawn((
                        Slot(i),
                        Hovered::default(),
                        Node {
                            padding: UiRect::axes(vmin(1.5), vmin(1.1)),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::SpaceBetween,
                            column_gap: vmin(1.2),
                            flex_wrap: FlexWrap::Wrap,
                            ..default()
                        },
                        BackgroundColor(ROW),
                    ))
                    .with_children(|row| {
                        row.spawn(label(
                            format!("{}  {owner:<8}  {}", i + 1, name(kind)),
                            2.15,
                            Color::WHITE,
                        ));
                        row.spawn(label(
                            format!(
                                "{mode}  /  {} RPM  /  {} RDS",
                                spec.rounds_per_minute, spec.magazine_size
                            ),
                            1.83,
                            MINT,
                        ));
                    });
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weapon::WeaponKind::{Kite, Moth, Wren};

    #[test]
    fn each_slot_changes_only_on_the_title_screen() {
        let mut app = App::new();
        app.init_resource::<Round>()
            .init_resource::<Loadout>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, pick);
        for i in 0..2 {
            app.world_mut()
                .spawn((Slot(i), Hovered(i == 1), BackgroundColor(ROW)));
        }
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Digit1);
        app.update();
        assert_eq!(app.world().resource::<Loadout>().0, [Moth, Kite]);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        assert_eq!(app.world().resource::<Loadout>().0, [Moth, Moth]);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Digit2);
        app.update();
        assert_eq!(app.world().resource::<Loadout>().0, [Moth, Wren]);
        app.world_mut().resource_mut::<Round>().screen = Screen::Playing;
        app.update();
        assert_eq!(app.world().resource::<Loadout>().0, [Moth, Wren]);
    }
}
