//! キー割り当ての選択、入力待ち、キーボードでのメニュー移動。
use super::{Action, MINT, ROW};
use crate::{
    round::Screen,
    settings::{Bindings, Control},
};
use bevy::{ecs::system::SystemParam, input::keyboard::Key, picking::hover::Hovered, prelude::*};

#[derive(Resource, Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum Editor {
    #[default]
    Closed,
    List,
    Waiting(Control),
    Rejected(Control),
}

impl Editor {
    pub fn pending(self) -> Option<Control> {
        match self {
            Self::Waiting(c) | Self::Rejected(c) => Some(c),
            _ => None,
        }
    }

    pub fn menu(
        self,
        rows: &mut Vec<(Action, String)>,
        keys: &Bindings,
        failed: bool,
    ) -> (&'static str, String) {
        for c in Control::ALL {
            let text = if self.pending() == Some(c) {
                "[ PRESS KEY ]"
            } else {
                keys.label(c)
            };
            rows.push((Action::Assign(c), format!("{:<17}{text}", c.title())));
        }
        rows.push((Action::ResetKeys, "RESTORE DEFAULT KEYS".into()));
        rows.push((Action::Back, "BACK".into()));
        let note = match self {
            Self::Waiting(_) => "PRESS A KEY    /    ESC TO CANCEL",
            Self::Rejected(_) => "UNAVAILABLE   /   TRY ANOTHER KEY",
            _ if failed => "SAVE FAILED   /   SESSION ONLY",
            _ => "SELECT A ROW   /   USED KEYS SWAP",
        };
        ("KEY BINDINGS", note.to_owned())
    }
}

pub(super) fn hint(keys: &Bindings, editor: Editor) -> String {
    use Control::*;
    if editor != Editor::Closed {
        return "LETTERS  /  0-9  /  SPACE  /  LEFT CTRL OR SHIFT\nP2 KEYS RESERVED      ESC  BACK"
            .to_owned();
    }
    let movement = [Forward, Left, Back, Right].map(|c| keys.label(c));
    let movement = if movement.iter().all(|k| k.len() == 1) {
        movement.concat()
    } else {
        movement.join("/")
    };
    format!(
        "{movement} MOVE    LMB FIRE    RMB AIM    {} RELOAD\n{}  JUMP     {}  RUN     ESC PAUSE",
        keys.label(Reload),
        keys.label(Jump),
        keys.label(Sprint)
    )
}

// UI を再構築しても同じ行を選択したままにする。ECS のクエリ順には依存しない。
#[derive(Component)]
pub(super) struct Row(pub usize);

#[derive(Default)]
struct Focus {
    page: Option<(Screen, bool)>,
    row: Option<usize>,
}

#[derive(SystemParam)]
pub(super) struct Navigation<'w, 's> {
    pub keys: Res<'w, ButtonInput<KeyCode>>,
    logical: Res<'w, ButtonInput<Key>>,
    mouse: Res<'w, ButtonInput<MouseButton>>,
    focus: Local<'s, Focus>,
    buttons: Query<
        'w,
        's,
        (
            &'static Action,
            &'static Row,
            &'static Hovered,
            &'static mut BackgroundColor,
        ),
    >,
}

impl Navigation<'_, '_> {
    pub fn enter(&self) -> bool {
        self.keys.just_pressed(KeyCode::Enter) || self.logical.just_pressed(Key::Enter)
    }

    pub fn cancel(&self) -> bool {
        self.keys.just_pressed(KeyCode::Escape) || self.logical.just_pressed(Key::Escape)
    }

    pub fn choose(&mut self, screen: Screen, editor: Editor) -> Option<Action> {
        let page = Some((screen, editor != Editor::Closed));
        if self.focus.page != page {
            self.focus.page = page;
            self.focus.row = None;
        }
        let n = self.buttons.iter().len();
        if n == 0 {
            return None;
        }
        let click = self.mouse.just_pressed(MouseButton::Left);
        let enter = self.enter();
        let selection = self.focus.row;
        // 参加画面では Tab は入力欄を移動し、Enter は常に参加する。
        if click || screen == Screen::Network {
            self.focus.row = None;
        } else if self
            .keys
            .any_just_pressed([KeyCode::ArrowDown, KeyCode::Tab])
            || self.logical.just_pressed(Key::ArrowDown)
        {
            self.focus.row = Some(selection.map_or(0, |i| (i + 1) % n));
        } else if self.keys.just_pressed(KeyCode::ArrowUp)
            || self.logical.just_pressed(Key::ArrowUp)
        {
            self.focus.row = Some((selection.unwrap_or(0) + n - 1) % n);
        }
        let mut action = None;
        for (&a, &Row(index), hovered, mut color) in &mut self.buttons {
            let selected = self.focus.row == Some(index);
            if (click && hovered.0) || (enter && selected) {
                action = Some(a);
            }
            let highlight = selected || (self.focus.row.is_none() && hovered.0);
            let primary = a.primary();
            color.set_if_neq(BackgroundColor(match (primary, highlight) {
                (true, true) => Color::WHITE,
                (true, false) => MINT,
                (false, true) => Color::srgb(0.15, 0.38, 0.42),
                _ => ROW,
            }));
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        input::CursorGrab,
        menu::actions,
        round::{Round, Start},
        settings::Settings,
    };

    fn press(app: &mut App, key: KeyCode) {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(key);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
    }

    fn menu() -> App {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<Key>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<Settings>()
            .init_resource::<Round>()
            .init_resource::<CursorGrab>()
            .add_message::<Start>()
            .add_message::<crate::menu::rooms::Submit>()
            .init_resource::<Editor>()
            .add_systems(Update, actions);
        app
    }

    #[test]
    fn keyboard_selects_visible_rows_and_escape_cancels_without_leaving_the_editor() {
        let mut app = menu();
        app.insert_resource(Editor::List);
        app.world_mut().resource_mut::<Round>().screen = Screen::Options;
        // エンティティ追加順を逆にして、目に見える行の順で移動することを確認する。
        for (index, action) in [(1, Action::ResetKeys), (0, Action::Assign(Control::Jump))] {
            app.world_mut()
                .spawn((action, Row(index), Hovered::default(), BackgroundColor(ROW)));
        }
        press(&mut app, KeyCode::ArrowDown);
        press(&mut app, KeyCode::Enter);
        assert_eq!(
            *app.world().resource::<Editor>(),
            Editor::Waiting(Control::Jump)
        );
        press(&mut app, KeyCode::KeyU);
        assert_eq!(
            *app.world().resource::<Editor>(),
            Editor::Rejected(Control::Jump)
        );
        press(&mut app, KeyCode::Escape);
        assert_eq!(*app.world().resource::<Editor>(), Editor::List);
        assert_eq!(
            app.world().resource::<Settings>().controls.bindings,
            Bindings::default()
        );
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::KeyF);
        let keys = &app.world().resource::<Settings>().controls.bindings;
        assert_eq!(keys.key(Control::Jump), KeyCode::KeyF);
        assert!(hint(keys, Editor::Closed).contains("F  JUMP"));
        press(&mut app, KeyCode::Tab);
        press(&mut app, KeyCode::Enter);
        assert_eq!(
            app.world().resource::<Settings>().controls.bindings,
            Bindings::default()
        );
        press(&mut app, KeyCode::Escape);
        assert_eq!(*app.world().resource::<Editor>(), Editor::Closed);
        assert_eq!(app.world().resource::<Round>().screen, Screen::Options);
        press(&mut app, KeyCode::Escape);
        assert_eq!(app.world().resource::<Round>().screen, Screen::Home);
    }

    #[test]
    fn network_form_validates_both_inputs_before_joining() {
        use crate::{
            duel::Room,
            menu::{
                DIM,
                rooms::{self, Field, Hint},
            },
        };
        use bevy::{input_focus::InputFocus, text::EditableText};
        let mut app = menu();
        app.init_resource::<InputFocus>()
            .add_systems(PostUpdate, rooms::update);
        let open = app
            .world_mut()
            .spawn((
                Action::Rooms,
                Row(0),
                Hovered::default(),
                BackgroundColor(ROW),
            ))
            .id();
        press(&mut app, KeyCode::ArrowDown);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.world().resource::<Round>().screen, Screen::Network);
        assert!(app.world().resource::<Messages<Start>>().is_empty());
        app.world_mut().despawn(open);
        let hint = app
            .world_mut()
            .spawn((Hint, Text::default(), TextColor(DIM)))
            .id();
        let mut field = |field, value| {
            app.world_mut()
                .spawn((field, EditableText::new(value), BorderColor::all(ROW)))
                .id()
        };
        let relay = field(Field::Relay, "ws://example.com");
        let code = field(Field::Code, "invalid/code");
        app.world_mut().spawn((
            rooms::Size(false),
            Hovered::default(),
            Text::default(),
            BackgroundColor(ROW),
        ));
        press(&mut app, KeyCode::F2);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(code));
        assert!(
            app.world()
                .get::<Text>(hint)
                .unwrap()
                .0
                .contains("ROOM CODE")
        );
        assert!(!app.world().contains_resource::<Room>());
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(relay));
        app.world_mut()
            .entity_mut(code)
            .insert(EditableText::new("port-01"));
        press(&mut app, KeyCode::Enter);
        assert!(app.world().get::<Text>(hint).unwrap().0.contains("WSS"));
        assert!(!app.world().contains_resource::<Room>());
        assert!(app.world().resource::<Messages<Start>>().is_empty());
        app.world_mut()
            .entity_mut(relay)
            .insert(EditableText::new("ws://127.0.0.1:9100/"));
        app.update();
        assert!(!app.world().contains_resource::<Room>());
        press(&mut app, KeyCode::Enter);
        let room = app.world().resource::<Room>();
        assert_eq!(room.name(), "port-01");
        assert!(room.teams());
        assert_eq!(room.relay().as_str(), "ws://127.0.0.1:9100");
        assert_eq!(app.world().resource::<Messages<Start>>().len(), 1);
        assert_eq!(app.world().resource::<InputFocus>().get(), None);
    }

    #[test]
    fn escape_in_network_form_never_starts_a_match() {
        let mut app = menu();
        app.world_mut().resource_mut::<Round>().screen = Screen::Network;
        press(&mut app, KeyCode::Escape);
        assert_eq!(app.world().resource::<Round>().screen, Screen::Home);
        assert!(app.world().resource::<Messages<Start>>().is_empty());
        assert!(!app.world().contains_resource::<crate::duel::Room>());
    }
}
