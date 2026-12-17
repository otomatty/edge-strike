//! Wrangler とローカルの中継を別途起動して行う通信対戦の結合試験。
use anyhow::{Result, bail, ensure};
use edge_realtime::{Link, Mode};
use edge_shared::{
    duel::{Input, Outcome, SCORE_LIMIT},
    movement::MoveInput,
    protocol::{
        ClientMessage, ServerMessage,
        duel::{Command, Phase, State, VERSION},
    },
    weapon::WeaponInput,
};
use std::time::Duration;
use tokio::time::timeout;

async fn join(url: &str) -> Result<(Link, usize)> {
    let mut link = Link::connect_for(url, Mode::Duel).await?;
    let mut bytes = Vec::new();
    ClientMessage::Hello {
        protocol_version: VERSION,
    }
    .encode(&mut bytes);
    link.send(&bytes).await?;
    let ServerMessage::Welcome { player_id, .. } = ServerMessage::decode(&link.recv().await?)?
    else {
        bail!("Welcome がありません")
    };
    Ok((link, usize::from(player_id.0)))
}

async fn play(mut link: Link, seat: usize) -> Result<State> {
    let mut cmd = Command::default();
    let mut input = Input::default();
    loop {
        cmd.sample(input);
        link.send(&cmd.encode()).await?;
        let state = State::decode(&link.recv().await?)?;
        ensure!(state.phase != Phase::Abandoned, "対戦が中断されました");
        if state.game.outcome().is_some() {
            link.close().await;
            return Ok(state);
        }
        let fighters = state.game.fighters();
        let x = fighters[seat].body.position.x;
        let direction = if seat == 0 { 1.0 } else { -1.0 };
        // 中央の障害物を避け、両者が同じ通路にいるときだけ入力する。
        let aligned = fighters
            .iter()
            .all(|f| f.alive() && f.shield_ticks == 0 && (2.5..2.8).contains(&f.body.position.x));
        input = Input {
            loadout: Default::default(),
            movement: MoveInput {
                right: direction * ((2.65 - x) * 3.0).clamp(-1.0, 1.0),
                yaw: if seat == 0 { 0.0 } else { std::f32::consts::PI },
                ..Default::default()
            },
            weapon: WeaponInput {
                trigger_held: seat == 0 && aligned,
                ..Default::default()
            },
        };
    }
}

#[tokio::test]
#[ignore = "ローカルの Wrangler と edge-relay が必要"]
async fn two_players_receive_the_same_final_score_over_webrtc() -> Result<()> {
    let url = format!(
        "ws://127.0.0.1:8790/room/duel-test-{}/ws?map=duel&tick_hz=60&timer=timeout",
        std::process::id()
    );
    timeout(Duration::from_secs(90), async {
        let (one, first) = join(&url).await?;
        assert_eq!(first, 0);
        let (a, b) = tokio::try_join!(play(one, first), async {
            // 切断判定の5秒を超えても先着者の入力が続くことを確認する。
            tokio::time::sleep(Duration::from_secs(6)).await;
            let (two, second) = join(&url).await?;
            assert_eq!(second, 1);
            play(two, second).await
        })?;
        for state in [&a, &b] {
            assert_eq!(state.game.outcome(), Some(Outcome::First));
            assert_eq!(state.game.fighters()[0].score, SCORE_LIMIT);
            assert_eq!(state.game.fighters()[1].score, 0);
            assert!(state.ack[..2].iter().all(|seq| *seq > 0));
            assert_eq!(u32::from(state.cues[1].respawned), SCORE_LIMIT - 1);
        }
        assert_eq!(a.ack, b.ack);
        assert_eq!(a.cues, b.cues);
        Ok(())
    })
    .await?
}
