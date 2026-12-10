このファイルは `tools/gemini/build_gallery.py` が生成する。手で編集しない

# 音声素材

## 決定事項

- 2026-12-10(本人): 世界観は A案(潮汐港湾都市)に決定。数分の曲のモデルは lyria-3.5 を使う。

| ID | タイトル | ファイル | モデル | 長さ | 生成日時 |
| --- | --- | --- | --- | --- | --- |
| `menu_theme_draft` | メニュー曲の試作(30 秒) | [menu_theme_draft.mp3](music/menu_theme_draft.mp3) | lyria-3-clip-preview | 30.77 秒 | 2026-12-10T08:49:16.145938+00:00 |
| `jingle_victory` | 勝利ジングル(冒頭 8 秒を切り出す) | [jingle_victory.ogg](music/jingle_victory.ogg) | lyria-3-clip-preview | 8.00 秒 | 2026-12-10T08:49:28.054943+00:00 |
| `jingle_defeat` | 敗北ジングル(冒頭 8 秒を切り出す) | [jingle_defeat.ogg](music/jingle_defeat.ogg) | lyria-3-clip-preview | 8.00 秒 | 2026-12-10T08:49:38.567809+00:00 |
| `match_theme_a` | 試合中の曲 A(約 2 分、世界観 A) | [match_theme_a.mp3](music/match_theme_a.mp3) | lyria-3.5 | 119.41 秒 | 2026-12-10T09:17:37.370315+00:00 |
| `match_theme_final_minute` | 残り 1 分の曲(30 秒のループ、世界観 A) | [match_theme_final_minute.mp3](music/match_theme_final_minute.mp3) | lyria-3-clip-preview | 30.77 秒 | 2026-12-10T09:17:46.570381+00:00 |
| `ann_match_start` | 試合開始 | [ann_match_start.ogg](voice/ann_match_start.ogg) | gemini-3.8-flash-tts | 2.99 秒 | 2026-12-10T08:48:47.613201+00:00 |
| `ann_one_minute` | 残り 1 分 | [ann_one_minute.ogg](voice/ann_one_minute.ogg) | gemini-3.8-flash-tts | 2.02 秒 | 2026-12-10T08:48:50.637627+00:00 |
| `ann_ten_seconds` | 残り 10 秒 | [ann_ten_seconds.ogg](voice/ann_ten_seconds.ogg) | gemini-3.8-flash-tts | 1.83 秒 | 2026-12-10T08:48:53.672429+00:00 |
| `ann_victory` | 勝利 | [ann_victory.ogg](voice/ann_victory.ogg) | gemini-3.8-flash-tts | 4.19 秒 | 2026-12-10T08:48:57.165884+00:00 |
| `ann_defeat` | 敗北 | [ann_defeat.ogg](voice/ann_defeat.ogg) | gemini-3.8-flash-tts | 3.37 秒 | 2026-12-10T08:49:00.398918+00:00 |
| `ann_round_won` | ラウンド獲得(予備) | [ann_round_won.ogg](voice/ann_round_won.ogg) | gemini-3.8-flash-tts | 2.33 秒 | 2026-12-10T09:17:12.903242+00:00 |
| `ann_overtime` | 延長戦(予備) | [ann_overtime.ogg](voice/ann_overtime.ogg) | gemini-3.8-flash-tts | 2.92 秒 | 2026-12-10T09:17:16.105009+00:00 |

## プロンプトと読み上げ文

### メニュー曲の試作(30 秒) (`menu_theme_draft`)

```
A 30-second loopable main menu theme for a near-future tactical shooter game. Tense but restrained and atmospheric, 92 BPM, D minor. A slow pulsing analog synth bass, sparse low taiko-like drum hits, a distant metallic percussion pattern like a ship hull being struck, soft evolving pads, and a simple four-note motif on a muted electric piano that repeats and resolves. Steady energy from start to end with no big build-up, so it can loop cleanly.

Instrumental only, no vocals, no spoken words. Original composition; do not imitate any existing song, soundtrack, or artist.
```

### 勝利ジングル(冒頭 8 秒を切り出す) (`jingle_victory`)

```
A short triumphant victory sting for a near-future tactical shooter game. It must start immediately on the first beat with no intro: a bold rising four-note brass and synth fanfare in D major at 110 BPM, punchy hybrid orchestral drums, a bright final chord that lands within the first six seconds and then rings out and decays.

Instrumental only, no vocals, no spoken words. Original composition; do not imitate any existing song, soundtrack, or artist.
```

### 敗北ジングル(冒頭 8 秒を切り出す) (`jingle_defeat`)

```
A short somber defeat sting for a near-future tactical shooter game. It must start immediately on the first beat with no intro: a descending four-note phrase on low strings and a dark synth in D minor at 70 BPM, one heavy muffled drum hit, a final low unresolved chord that lands within the first six seconds and then fades away.

Instrumental only, no vocals, no spoken words. Original composition; do not imitate any existing song, soundtrack, or artist.
```

### 試合中の曲 A(約 2 分、世界観 A) (`match_theme_a`)

```
A two-minute in-match background track for a near-future tactical shooter game set in a vast tidal container port at dawn. Driving but not distracting, 124 BPM, D minor. Tight dry electronic drums; a gritty sequenced analog synth bass; metallic percussion that sounds like wrenches and chains striking a steel ship hull; short low brass swells like a distant foghorn; a watery, slightly detuned pad; and a simple four-note minor motif on a muted electric piano that appears sparingly. Keep the melody sparse and the mid-range uncluttered so that gunfire and footsteps remain audible. [Intro] 8 bars of bass and hull percussion only. [Main] full groove. [Breakdown] drums drop out, foghorn swells and pad, tension. [Main] the groove returns with an added counter-line. [Outro] a short tail that can loop back to the intro.

Instrumental only, no vocals, no spoken words. Original composition; do not imitate any existing song, soundtrack, or artist.
```

世界観 A(潮汐港湾都市)。メニュー曲と同じ D マイナー、船体を叩くような金属の打楽器を共通の音色にする

### 残り 1 分の曲(30 秒のループ、世界観 A) (`match_theme_final_minute`)

```
A 30-second loopable high-tension track for the final minute of a match in a near-future tactical shooter game set in a vast tidal container port. 140 BPM, D minor. Urgent ticking hi-hats, a pounding four-on-the-floor kick, a rising sequenced analog synth arpeggio, fast metallic percussion like chains and wrenches striking a steel ship hull, and short alarm-like low brass stabs. Constant high energy from the first beat with no intro and no ending, so it can loop cleanly.

Instrumental only, no vocals, no spoken words. Original composition; do not imitate any existing song, soundtrack, or artist.
```

世界観 A。試合中の曲 A と同じ音色で、速く切迫した版

### 試合開始 (`ann_match_start`)

読み上げ文

```
全隊、展開。交戦を開始せよ。
```

話し方

```
calm, firm military operations announcer over a clean public-address system; clear, measured Japanese; no emotion in the voice except quiet authority
```

声: Kore

### 残り 1 分 (`ann_one_minute`)

読み上げ文

```
残り時間、六十秒。
```

話し方

```
calm, firm military operations announcer over a clean public-address system; clear, measured Japanese; no emotion in the voice except quiet authority
```

声: Kore

### 残り 10 秒 (`ann_ten_seconds`)

読み上げ文

```
終了まで、あと十秒。
```

話し方

```
firm, urgent military operations announcer over a clean public-address system; clear Japanese, slightly faster
```

声: Kore

### 勝利 (`ann_victory`)

読み上げ文

```
作戦完了。この区画は、我々が確保した。
```

話し方

```
calm, satisfied military operations announcer over a clean public-address system; clear, measured Japanese
```

声: Kore

### 敗北 (`ann_defeat`)

読み上げ文

```
作戦失敗。全隊、撤収せよ。
```

話し方

```
calm, grave military operations announcer over a clean public-address system; clear, measured Japanese
```

声: Kore

### ラウンド獲得(予備) (`ann_round_won`)

読み上げ文

```
この局面は、我々が制した。
```

話し方

```
calm, firm military operations announcer over a clean public-address system; clear, measured Japanese; no emotion in the voice except quiet authority
```

声: Kore

予備。ルール(ラウンド制・延長の有無)が決まるまでゲームには組み込まない

### 延長戦(予備) (`ann_overtime`)

読み上げ文

```
決着はまだだ。延長戦に入る。
```

話し方

```
calm, firm military operations announcer over a clean public-address system; clear, measured Japanese; no emotion in the voice except quiet authority
```

声: Kore

予備。ルール(ラウンド制・延長の有無)が決まるまでゲームには組み込まない
