//! 固定刻みで進む武器の状態と、発射順から決まる反動。

/// 値は対戦パケットの2ビット。未定義の値を既定の銃に読み替えない。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum WeaponKind {
    #[default]
    Kite = 0,
    Moth = 1,
    Wren = 2,
}

impl WeaponKind {
    pub const ALL: [Self; 3] = [Self::Kite, Self::Moth, Self::Wren];

    pub const fn spec(self) -> WeaponSpec {
        match self {
            Self::Kite => WeaponSpec::KESTREL,
            Self::Moth => WeaponSpec {
                kind: Self::Moth,
                name: "MT-9 Moth",
                rounds_per_minute: 900.,
                magazine_size: 36,
                reserve_ammo: 144,
                reload_seconds: 1.55,
                damage: 26.,
                recoil_pitch: 0.014,
                recoil_yaw: 0.008,
                recoil_recovery: 11.,
                recoil_max_pitch: 0.108,
                ..WeaponSpec::KESTREL
            },
            Self::Wren => WeaponSpec {
                kind: Self::Wren,
                name: "WR-2 Wren",
                rounds_per_minute: 360.,
                magazine_size: 12,
                reserve_ammo: 72,
                reload_seconds: 1.28,
                damage: 50.,
                recoil_pitch: 0.028,
                recoil_yaw: 0.006,
                recoil_recovery: 14.,
                recoil_max_pitch: 0.13,
                automatic: false,
                ..WeaponSpec::KESTREL
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct WeaponSpec {
    pub kind: WeaponKind,
    /// 武器の表示名。
    pub name: &'static str,
    /// 連射速度（発/分）。
    pub rounds_per_minute: f32,
    /// 弾倉容量（発）。
    pub magazine_size: u32,
    /// 初期予備弾数（発）。
    pub reserve_ammo: u32,
    /// リロードにかかる時間（秒）。
    pub reload_seconds: f32,
    /// 1 発が的の体力から引く値。
    pub damage: f32,
    /// 射撃の最大距離（m）。
    pub max_range: f32,
    /// 1 発ごとの上向きの反動（rad）。
    pub recoil_pitch: f32,
    /// 1 発ごとの左右の反動の最大値（rad）。
    pub recoil_yaw: f32,
    /// 反動が元に戻る速さ（1/s）。
    pub recoil_recovery: f32,
    /// 上向きの反動の累積上限（rad）。
    pub recoil_max_pitch: f32,
    /// 引き金を押している間に連射するか。
    pub automatic: bool,
}

impl WeaponSpec {
    pub const KESTREL: Self = Self {
        kind: WeaponKind::Kite,
        name: "VK-7 Kestrel",
        rounds_per_minute: 720.0,
        magazine_size: 30,
        reserve_ammo: 120,
        reload_seconds: 1.9,
        damage: 34.0,
        max_range: 200.0,
        recoil_pitch: 0.011,
        recoil_yaw: 0.004,
        recoil_recovery: 12.0,
        recoil_max_pitch: 0.09,
        automatic: true,
    };
}

#[derive(Debug, Clone, PartialEq)]
pub struct WeaponState {
    pub magazine: u32,
    pub reserve: u32,
    pub cooldown: f32,
    pub reload_remaining: Option<f32>,
    pub shots_fired: u64,
    pub(crate) trigger_was_held: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct WeaponInput {
    pub trigger_held: bool,
    /// 前の刻みから今回までに引き金を引いたか。刻みの前に離した押下も含む。
    pub trigger_pressed: bool,
    pub reload_pressed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponEvent {
    Fired { shot_index: u64 },
    DryFire,
    ReloadStarted,
    ReloadFinished,
}

impl WeaponState {
    pub fn new(spec: &WeaponSpec) -> Self {
        Self {
            magazine: spec.magazine_size,
            reserve: spec.reserve_ammo,
            cooldown: 0.0,
            reload_remaining: None,
            shots_fired: 0,
            trigger_was_held: false,
        }
    }

    pub fn tick(&mut self, spec: &WeaponSpec, input: WeaponInput, dt: f32) -> Vec<WeaponEvent> {
        let mut events = Vec::new();
        if !dt.is_finite() || dt <= 0.0 {
            return events;
        }
        let trigger_pressed =
            input.trigger_pressed || (input.trigger_held && !self.trigger_was_held);
        let trigger_active = input.trigger_held || trigger_pressed;
        // 刻みの前に離れた短い押下を、次の刻みまで保持した扱いにしない。
        self.trigger_was_held = input.trigger_held;

        // 連射の間隔を超えた分は次弾へ繰り越す。発射の境界では f32 の丸め誤差を許容する。
        if self.cooldown > 0.0 {
            self.cooldown -= dt;
        }
        if let Some(remaining) = self.reload_remaining.as_mut() {
            *remaining -= dt;
            // f32 の累積誤差で完了が 1 刻み遅れるのを防ぐ。
            if *remaining > 0.000_01 {
                self.cooldown = self.cooldown.max(0.0);
                return events;
            }
            let loaded = spec
                .magazine_size
                .saturating_sub(self.magazine)
                .min(self.reserve);
            self.magazine += loaded;
            self.reserve -= loaded;
            self.reload_remaining = None;
            events.push(WeaponEvent::ReloadFinished);
        }

        let can_reload = self.magazine < spec.magazine_size && self.reserve > 0;
        if can_reload && (input.reload_pressed || (trigger_active && self.magazine == 0)) {
            self.reload_remaining = Some(spec.reload_seconds);
            events.push(WeaponEvent::ReloadStarted);
        } else if self.magazine == 0 && self.reserve == 0 && trigger_pressed {
            events.push(WeaponEvent::DryFire);
        } else if self.magazine > 0
            && (trigger_pressed || (spec.automatic && input.trigger_held))
            && self.cooldown <= f32::EPSILON
        {
            self.magazine -= 1;
            self.shots_fired = self.shots_fired.wrapping_add(1);
            self.cooldown += 60.0 / spec.rounds_per_minute;
            events.push(WeaponEvent::Fired {
                shot_index: self.shots_fired,
            });
        }
        // 発射しなかった刻みの余りは次の射撃に持ち越さない。
        self.cooldown = self.cooldown.max(0.0);
        events
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Recoil {
    pub pitch: f32,
    pub yaw: f32,
}

impl Recoil {
    pub fn apply(&mut self, spec: &WeaponSpec, shot_index: u64) {
        let limit = spec.recoil_max_pitch;
        self.pitch = (self.pitch + spec.recoil_pitch).min(limit);
        self.yaw = (self.yaw + spec.recoil_yaw * yaw_recoil(shot_index)).clamp(-limit, limit);
    }

    pub fn recover(&mut self, spec: &WeaponSpec, dt: f32) {
        let decay = (-spec.recoil_recovery * dt).exp();
        self.pitch *= decay;
        self.yaw *= decay;
    }
}

fn yaw_recoil(shot_index: u64) -> f32 {
    // 発射番号を整数で混ぜ、上位 24 ビットを -1..=1 に対応させる。
    let mut bits = shot_index.wrapping_add(0x9e37_79b9_7f4a_7c15);
    bits = (bits ^ (bits >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    bits = (bits ^ (bits >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    bits ^= bits >> 31;
    (bits >> 40) as f32 * (2.0 / 16_777_215.0) - 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: WeaponSpec = WeaponSpec::KESTREL;
    const DT: f32 = 1.0 / 60.0;
    const FIRE: WeaponInput = WeaponInput {
        trigger_held: true,
        trigger_pressed: false,
        reload_pressed: false,
    };
    const RELOAD: WeaponInput = WeaponInput {
        trigger_held: false,
        trigger_pressed: false,
        reload_pressed: true,
    };

    #[test]
    fn fires_twelve_rounds_in_one_second() {
        let mut state = WeaponState::new(&SPEC);
        let firing_ticks: Vec<_> = (0..60)
            .filter(|_| !state.tick(&SPEC, FIRE, DT).is_empty())
            .collect();
        assert_eq!(firing_ticks, (0..60).step_by(5).collect::<Vec<_>>());
        assert_eq!(state.magazine, SPEC.magazine_size - 12);
    }

    #[test]
    fn carries_fractional_cooldown_without_rate_drift() {
        let spec = WeaponSpec {
            rounds_per_minute: 700.0,
            magazine_size: 1_000,
            ..SPEC
        };
        let mut state = WeaponState::new(&spec);
        for _ in 0..3_600 {
            state.tick(&spec, FIRE, DT);
        }
        assert!(state.shots_fired.abs_diff(700) <= 1);
    }

    #[test]
    fn empty_magazine_starts_automatic_reload_and_blocks_fire() {
        let mut state = WeaponState::new(&SPEC);
        state.magazine = 1;
        assert_eq!(
            state.tick(&SPEC, FIRE, DT),
            [WeaponEvent::Fired { shot_index: 1 }]
        );
        assert_eq!(state.tick(&SPEC, FIRE, DT), [WeaponEvent::ReloadStarted]);
        for _ in 0..60 {
            assert!(state.tick(&SPEC, FIRE, DT).is_empty());
        }
        assert_eq!(state.magazine, 0);
        assert_eq!(state.shots_fired, 1);
    }

    #[test]
    fn reload_moves_only_available_rounds_up_to_capacity() {
        for (reserve, expected_magazine, expected_reserve) in [(120, 30, 98), (3, 11, 0)] {
            let mut state = WeaponState::new(&SPEC);
            state.magazine = 8;
            state.reserve = reserve;
            assert_eq!(state.tick(&SPEC, RELOAD, DT), [WeaponEvent::ReloadStarted]);
            for _ in 0..113 {
                assert!(state.tick(&SPEC, RELOAD, DT).is_empty());
            }
            assert_eq!(
                state.tick(&SPEC, WeaponInput::default(), DT),
                [WeaponEvent::ReloadFinished]
            );
            assert_eq!(state.magazine, expected_magazine);
            assert_eq!(state.reserve, expected_reserve);
        }
    }

    #[test]
    fn reload_is_ignored_with_full_magazine_or_no_reserve() {
        let mut state = WeaponState::new(&SPEC);
        assert!(state.tick(&SPEC, RELOAD, DT).is_empty());
        state.magazine -= 1;
        state.reserve = 0;
        assert!(state.tick(&SPEC, RELOAD, DT).is_empty());
        assert!(state.reload_remaining.is_none());
    }

    #[test]
    fn dry_fire_only_occurs_on_trigger_press() {
        let mut state = WeaponState::new(&SPEC);
        state.magazine = 0;
        state.reserve = 0;
        assert_eq!(state.tick(&SPEC, FIRE, DT), [WeaponEvent::DryFire]);
        assert!(state.tick(&SPEC, FIRE, DT).is_empty());
        state.tick(&SPEC, WeaponInput::default(), DT);
        assert_eq!(state.tick(&SPEC, FIRE, DT), [WeaponEvent::DryFire]);
    }

    #[test]
    fn semiautomatic_mode_requires_a_new_press() {
        let spec = WeaponSpec {
            automatic: false,
            ..SPEC
        };
        let mut state = WeaponState::new(&spec);
        state.tick(&spec, FIRE, DT);
        for _ in 0..30 {
            assert!(state.tick(&spec, FIRE, DT).is_empty());
        }
        state.tick(&spec, WeaponInput::default(), DT);
        assert_eq!(
            state.tick(&spec, FIRE, DT),
            [WeaponEvent::Fired { shot_index: 2 }]
        );
    }

    #[test]
    fn buffered_press_fires_even_after_a_tick_with_the_trigger_held() {
        let spec = WeaponSpec {
            automatic: false,
            ..SPEC
        };
        let mut state = WeaponState::new(&spec);
        for _ in 0..5 {
            state.tick(&spec, FIRE, DT);
        }
        let tap = WeaponInput {
            trigger_pressed: true,
            ..WeaponInput::default()
        };
        assert_eq!(
            state.tick(&spec, tap, DT),
            [WeaponEvent::Fired { shot_index: 2 }]
        );
        assert!(!state.trigger_was_held);
    }

    #[test]
    fn identical_inputs_replay_identically() {
        let mut first = WeaponState::new(&SPEC);
        let mut second = WeaponState::new(&SPEC);
        for tick in 0..500 {
            let input = WeaponInput {
                trigger_held: tick % 57 < 32,
                trigger_pressed: false,
                reload_pressed: tick == 80,
            };
            let events = first.tick(&SPEC, input, DT);
            assert_eq!(events, second.tick(&SPEC, input, DT));
            assert_eq!(first, second);
            if let Some(WeaponEvent::Fired { shot_index }) = events.last() {
                let yaw = yaw_recoil(*shot_index);
                assert_eq!(yaw.to_bits(), yaw_recoil(second.shots_fired).to_bits());
                assert!((-1.0..=1.0).contains(&yaw));
            }
        }
        assert_ne!(yaw_recoil(1), yaw_recoil(2));
    }
}
