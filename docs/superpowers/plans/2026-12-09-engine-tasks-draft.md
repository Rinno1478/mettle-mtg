---
type: plan
status: superseded
tags: [engine, fork]
updated: 2026-12-09
---

# エンジンのタスクの下書き（保留）

> [!note] 置き換え済み（2026-12-09）：[[2026-12-09-engine-core-design]] の材料として使った。
>
> 保留（2026-12-09）
> 計画1の旧 Task 5〜13。ユーザーがエンジンのコアと周辺の切り分け、コアの抽象化と高速化、機能の整理、これから実装するものの準備を、大規模な書き換えとして求めたため、エンジンのコアの設計を先に行う。ここにある内容（上限、終わり方と脱落、状態のハッシュ、試合のカード集合、読み取り専用の窓など）は、その設計の材料として使い、そのまま実行しない。

### Task 5: 再生データにハッシュの形式の版を持たせる

**Files:**
- Modify: `crates/kiln-engine/src/replay.rs`、`crates/kiln-engine/src/lib.rs`、`crates/kiln-sim/tests/golden.rs`
- Create: `crates/kiln-engine/tests/replay_version.rs`

**Interfaces:**
- Produces:
  - `pub const STATE_HASH_VERSION: u32 = 1;`（`replay.rs`。`lib.rs` から re-export）
  - `Replay` に `#[serde(default = "legacy_hash_version")] pub hash_version: u32`（`legacy_hash_version()` は 1）。`Recorder` が作る再生データには `STATE_HASH_VERSION` を入れる。
  - `impl Replay { pub fn hashes_comparable(&self) -> bool }`：`hash_version == STATE_HASH_VERSION`。
  - `Replay::run` は、比べられないときは `Divergence::Pool` と `Divergence::FinalHash` を調べない。選択の確認はいつも行う。

- [ ] **Step 1: 落ちるテストを書く**

再生データは、エンジンのテストの中で、`CardPool::test_set()` と `kiln_engine::decks::test_deck` の2人戦を、`Recorder` で毎回選択肢0を選んで最後まで回して作る（`GameOptions` はまだないので、今の `GameRules` で `turn_limit: Some(40)`）。

```rust
#[test]
fn older_hash_format_still_checks_choices() {
    let (pool, mut replay) = record_passive_game(3);
    replay.hash_version = 0;
    replay.final_hash ^= 1;
    replay.pool_hash ^= 1;
    assert!(replay.run(Arc::clone(&pool)).is_ok());
    replay.choices[0].1 = 999;
    assert!(replay.run(pool).is_err());
}

#[test]
fn current_hash_format_checks_the_final_hash() {
    let (pool, mut replay) = record_passive_game(3);
    assert_eq!(replay.hash_version, STATE_HASH_VERSION);
    replay.final_hash ^= 1;
    assert!(matches!(replay.run(pool), Err(Divergence::FinalHash { .. })));
}
```

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p kiln-engine --test replay_version`
Expected: FAIL（`hash_version` がない）

- [ ] **Step 3: 実装する**

`golden.rs` は、`!replay.hashes_comparable()` のとき `eprintln!("{stem}: hash format changed (recorded v{}, engine v{}); choices and result reproduce. Re-bless at the end of the engine work.", ...)` と表示し、結果の一致は今までどおり確かめる。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p kiln-engine --test replay_version` と `cargo test -p kiln-sim --test golden`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/kiln-engine crates/kiln-sim/tests/golden.rs
git commit -m "Version the state-hash format in replays; goldens tell a format change from a divergence"
```

---

### Task 6: 状態とランタイムを分ける（`GameState` と `Runtime`）

振る舞いもハッシュも変えない作り直し。ゴールデンはハッシュまで比べて通り続ける（記録の版も engine の版も 1 のまま）。

**Files:**
- Modify: `crates/kiln-engine/src/engine.rs`（`Game`、新しい `GameState` と `Runtime`、コンストラクタ、`state_hash`、`fork`）、`crates/kiln-engine/src/builder.rs`、`crates/kiln-engine/src/determinize.rs`、`self.<項目>` で状態に触れているエンジンのすべてのモジュール（`self.state.<項目>` か `self.rt.<項目>` に書き換える）、エンジンの内部に触れている単体テスト
- Test: `crates/kiln-engine/src/engine.rs` の `#[cfg(test)]`

**Interfaces:**
- Produces:

```rust
/// この先の試合を決めるものすべて。値として複製でき、状態のハッシュはこれだけから取る。
#[derive(Debug, Clone)]
pub struct GameState { /* 今の Game の項目から、Runtime に移すものを除いたすべて。並びは今のまま */ }

/// 試合の値ではないもの。
#[derive(Debug, Clone)]
pub(crate) struct Runtime {
    pub(crate) pool: Arc<CardPool>,
    pub(crate) layer_epoch: u64,
    pub(crate) layer_cache: crate::layers::LayerCache,
    pub(crate) events: Vec<Event>,
    pub(crate) event_count: u64,
    pub(crate) loops: crate::loops::LoopTracker,
    /// 不変条件11の診断用の数。
    pub(crate) unasked_entering: u32,
}

#[derive(Debug, Clone)]
pub struct Game { pub(crate) state: GameState, pub(crate) rt: Runtime }

impl GameState { pub(crate) fn new(rules: GameRules, starting_player: PlayerId, rng: GameRng) -> GameState }  // ただ1つのコンストラクタ
impl Runtime { pub(crate) fn new(pool: Arc<CardPool>) -> Runtime }
impl Game {
    pub fn state(&self) -> &GameState;
    /// AI のための複製：状態とキャッシュを写し、ログは空にし、イベントの記録を止める。
    pub fn fork(&self) -> Game;
}
```

- `Game::new` と `GameBuilder::build` は、どちらも `GameState::new` と `Runtime::new` から作る。全項目を並べる構造体リテラルは、この2つの `new` の中だけにする。
- `fork` は、今の `determinized` の最初の処理（複製、ログを空に、`rules.log_events = false`）と同じことをし、決定化はこれを使う。
- 手書きの `state_hash` は、項目の経路だけを直し、順番と条件は変えない。

- [ ] **Step 1: 落ちるテストを書く**

```rust
#[test]
fn fork_starts_with_an_empty_log_and_stops_logging() {
    let mut g = sample_game();   // GameBuilder で作る3人戦。戦場にパーマネントがあり、イベントを記録する
    g.log(Event::GameOver);
    let mut f = g.fork();
    assert!(f.events().is_empty());
    assert!(!g.events().is_empty());
    f.log(Event::GameOver);
    assert!(f.events().is_empty());
    assert_eq!(f.state().players, g.state().players);
}
```

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p kiln-engine --lib fork_starts`
Expected: FAIL（`fork` も `state` もない）

- [ ] **Step 3: 分ける**

項目を1つずつ移し、コンパイラのエラーに従って経路を直す。`Runtime` に移すのは上の7つだけで、ほかはすべて `GameState` に置く（今はハッシュに入っていない `next_decision`、`leaving_batch`、`tokens_off_field` も状態である）。

- [ ] **Step 4: テストを回す**

Run: `cargo test --workspace`
Expected: PASS。ゴールデンは版が同じなのでハッシュまで比べ、そのまま通る。

- [ ] **Step 5: 基準と比べる**

Run: `cargo build --release`、4つの spec を回して `compare.py` で比べる。
Expected: 4つとも違いなし。

- [ ] **Step 6: Commit**

```bash
git add -A
git commit -m "Split Game into GameState and Runtime (no behaviour or hash change)"
```

---

### Task 7: 状態の付随表を、寿命ごとの部品にまとめる

振る舞いもハッシュも変えない作り直し。

**Files:**
- Create: `crates/kiln-engine/src/records.rs`（部品の型と、その寿命の処理）
- Modify: `crates/kiln-engine/src/engine.rs`（`GameState` の項目を部品に入れる、`begin_turn`、`remove_from_game`、手書きの `state_hash` の経路）、`crates/kiln-engine/src/layers.rs`（クリンナップでの `player_rules_eot` の片付け）、`crates/kiln-engine/src/loops.rs`（ループのハッシュの経路）、付随表に触れているすべてのモジュール（経路の書き換え）、`crates/kiln-engine/src/lib.rs`

**Interfaces:**
- Produces（項目名は今のまま。変わるのは経路だけ）：

```rust
/// このターンに起きたこと。ターンの始めにすべて消える。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ThisTurn { activated_this_turn, cast_this_turn, drawn_this_turn, combat_damaged, drew_in_draw_step, extra_combats }
impl ThisTurn { pub(crate) fn reset(&mut self) }

/// 唱えている途中か、スタックにある呪文の印。
pub(crate) struct SpellMarks { any_color_spells, kicked, escaping, flashback, cost_paid, library_casts, graveyard_casts, uncounterable }

/// オブジェクトに付く記録。
pub(crate) struct ObjectRecords { counters, attachments, face_down, copies, linked, object_vars, phased_out, suspended, suspend_haste, entering_hosts, tokens_off_field, leaving_batch }
impl ObjectRecords { pub(crate) fn forget_missing(&mut self, objects: &Arena) }   // 今の remove_from_game の phased_out と object_vars の retain

/// プレイヤーに関わる規則、支配、マナの制限、唱える許可。
pub(crate) struct PlayerRecords { player_rules, player_rules_eot, player_control, controlled, restricted, cast_permissions }
impl PlayerRecords {
    pub(crate) fn end_of_turn(&mut self);                // player_rules_eot を空に（CR 514.2）
    pub(crate) fn forget_player(&mut self, p: PlayerId); // restricted、player_control、controlled（CR 800.4a）
}

/// 継続的効果、タイムスタンプ、スタックに置かれるのを待つ誘発、遅延誘発。
pub(crate) struct EffectRecords { effects, timestamp, pending_triggers, delayed }
impl EffectRecords { pub(crate) fn forget_controller(&mut self, p: PlayerId) }  // pending_triggers と delayed（CR 800.4a/d）

pub struct GameState {
    // 核：rules、players、objects、battlefield、stack、exile、turn、starting_player、combat、rng、tasks、pending、next_decision、result
    pub(crate) this_turn: ThisTurn,
    pub(crate) spell_marks: SpellMarks,
    pub(crate) object_records: ObjectRecords,
    pub(crate) player_records: PlayerRecords,
    pub(crate) effect_records: EffectRecords,
    pub(crate) cmd: crate::commander::CommanderState,
}
```

- 表の置き場所は上を案とする。実際の寿命が違う表は、合う部品に移し、部品の doc コメントに寿命（いつ入り、いつ消えるか）を CR の番号つきで書く。
- `begin_turn` の6つの片付けは `this_turn.reset()` の1回に、クリンナップでの `player_rules_eot.clear()` は `player_records.end_of_turn()` にする。`remove_from_game` は CR 800.4a の手順の順番を変えず、同じ位置で `forget_missing`、`forget_player`、`forget_controller` を呼ぶ。
- 手書きの `state_hash` とループのハッシュは、経路だけを直し、順番と条件は変えない。

- [ ] **Step 1: 落ちるテストを書く**（`records.rs` の `#[cfg(test)]`）

```rust
#[test]
fn this_turn_reset_clears_everything() {
    let mut t = ThisTurn { combat_damaged: 0b101, drew_in_draw_step: true, extra_combats: 2, ..ThisTurn::default() };
    t.reset();
    assert_eq!(t, ThisTurn::default());
}

#[test]
fn forget_player_ends_their_control_and_mana() {
    let mut r = player_records_with_control_by(PlayerId(2));   // player_control と controlled と restricted に PlayerId(2) が入っている
    r.forget_player(PlayerId(2));
    assert!(r.player_control.iter().all(|(_, c)| *c != PlayerId(2)));
    assert!(r.controlled.is_none());
    assert!(r.restricted.iter().all(|m| m.player != PlayerId(2)));
}
```

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p kiln-engine --lib records`
Expected: FAIL（`records` モジュールがない）

- [ ] **Step 3: 部品にまとめる**

1つの部品ずつ移し、そのたびにビルドを通す。

- [ ] **Step 4: テストを回す**

Run: `cargo test --workspace`
Expected: PASS。ゴールデンはハッシュまで一致する。

- [ ] **Step 5: 基準と比べる**

Run: `cargo build --release`、4つの spec を回して `compare.py` で比べる。
Expected: 4つとも違いなし。

- [ ] **Step 6: Commit**

```bash
git add -A
git commit -m "Group GameState's side tables into lifecycle components (no behaviour or hash change)"
```

---

### Task 8: 上限をエンジンへ：`GameOptions`、`GameLimits`、自分のターン数

**Files:**
- Modify: `crates/kiln-engine/src/engine.rs`（`GameRules`、新しい `GameOptions` と `GameLimits`、`AbortReason`、`GameSetup`、`Runtime`、`begin_turn`、`apply`、`fork`）、`crates/kiln-engine/src/state.rs`（`Player::turns_taken`）、`crates/kiln-engine/src/builder.rs`、`crates/kiln-engine/src/determinize.rs`、`crates/kiln-engine/src/describe.rs`、`crates/kiln-engine/src/replay.rs`（`STATE_HASH_VERSION` を 2 に）、`crates/kiln-engine/src/lib.rs`
- Modify（呼び出し側）：`crates/kiln-engine/benches/engine.rs`、`crates/kiln-engine/tests/{determinize,m3_random_games,random_games,replay_version}.rs`、`crates/kiln-sim/src/experiment/play.rs`、`crates/kiln-sim/src/runner.rs`、`crates/kiln-sim/tests/{golden,greedy}.rs`、`crates/kiln-mtg/src/main.rs`（ファジングの引数）、`crates/kiln-testkit/src/`（`GameRules` を作っている所）
- Modify: `tests/golden/*.json`（`setup.rules` の `turn_limit` と `log_events` を `setup.options` へ移す。中身は変えない）
- Create: `crates/kiln-engine/tests/limits.rs`、`crates/kiln-engine/tests/common/mod.rs`（Task 8 と Task 9 のテストが使う関数）

**Interfaces:**
- Produces:

```rust
/// CR とフォーマットが決める値（状態に入り、ハッシュされる）。
pub struct GameRules { pub starting_life: i64, pub starting_hand_size: u32, pub max_hand_size: u32 }

/// ハーネスの設定（Runtime に置き、ハッシュしない。準備と再生データには残す）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameOptions { pub log_events: bool, pub limits: GameLimits }
// Default: log_events true, limits { max_turns: Some(500), max_turns_per_player: None, max_decisions: None }

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameLimits {
    pub max_turns: Option<u32>,
    pub max_turns_per_player: Option<u32>,
    pub max_decisions: Option<u64>,
}

pub enum AbortReason { TurnLimit, OwnTurnLimit, DecisionLimit }

pub struct GameSetup { pub rules: GameRules, #[serde(default)] pub options: GameOptions, /* 残りは今のまま */ }

pub struct Player { /* 今の項目 */, pub turns_taken: u32 }   // 始めた自分のターンの数
impl Game { pub fn decisions_applied(&self) -> u64 }        // apply した選択の数（選択肢が1つのものも数える）

// crates/kiln-engine/tests/common/mod.rs（Task 9 も使う）
/// CardPool::test_set() と 60枚の test_deck で、毎回選択肢0を選んで終わりまで回す。
pub fn play_passive(players: usize, limits: GameLimits) -> Game;
/// 同じだが、全体のターン番号が `turn` になった最初の判断の前に `who` が投了する（CR 104.3a）。
pub fn play_passive_conceding(players: usize, limits: GameLimits, turn: u32, who: PlayerId) -> Game;
```

- 置き場所：`GameOptions` と `decisions_applied` は `Runtime` に、`turns_taken` は `GameState` の `Player` に置く。`fork` は `rt.options.log_events = false` にしてログを空にする。`turns_taken` が状態に入り、`GameRules` から項目が抜けるので、このタスクで `STATE_HASH_VERSION` を 2 にする。
- 振る舞い：
  - `begin_turn`：次のプレイヤーを決める処理を1つの関数（`fn next_turn_owner(&self) -> PlayerId`）にする。追加ターン（CR 500.7）を作るときに変えるのはこの関数だけにする。その後、まず `max_turns`（`turn.number >= L` なら `Aborted { TurnLimit, turn: L }`、今と同じ）、次に `max_turns_per_player`（次のプレイヤーの `turns_taken >= N` なら `Aborted { OwnTurnLimit, turn: turn.number }`）を調べる。始めたターンでは、アクティブ・プレイヤーの `turns_taken` を1増やす。
  - `apply`：選択を適用して `run()` が戻った後、`decisions_applied` を1増やし、上限に達していて、試合が終わっておらず、まだ判断が残っていれば `Aborted { DecisionLimit, turn }` で終える。
- kiln-sim の `play.rs`：`setup.options.limits = GameLimits { max_turns: Some(spec.limits.max_turns), max_turns_per_player: None, max_decisions: Some(spec.limits.max_decisions) }`、`setup.options.log_events = spec.metrics.needs_events()`。ハーネスでの判断の数の確認は消す（壁時計とキャンセルは残す）。打ち切りの理由は `TurnLimit` → `"max_turns"`、`OwnTurnLimit` → `"max_turns_per_player"`、`DecisionLimit` → `"max_decisions"` と記録する。

- [ ] **Step 1: 落ちるテストを書く**（`crates/kiln-engine/tests/limits.rs`）

```rust
#[test]
fn turn_limit_keeps_its_meaning() {
    let g = play_passive(2, GameLimits { max_turns: Some(3), ..GameLimits::default() });
    assert_eq!(g.result(), Some(&GameResult::Aborted { reason: AbortReason::TurnLimit, turn: 3 }));
}

#[test]
fn own_turn_limit_stops_before_a_players_next_turn() {
    let g = play_passive(3, GameLimits { max_turns_per_player: Some(2), ..GameLimits::default() });
    assert_eq!(g.result(), Some(&GameResult::Aborted { reason: AbortReason::OwnTurnLimit, turn: 6 }));
    let taken: Vec<u32> = (0..3).map(|p| g.player_state(PlayerId(p)).turns_taken).collect();
    assert_eq!(taken, vec![2, 2, 2]);
}

#[test]
fn own_turn_limit_counts_only_players_still_in_the_game() {
    // seat 1 concedes during game turn 1, before its first turn: turns go 0, 2, 0, 2.
    let g = play_passive_conceding(3, GameLimits { max_turns_per_player: Some(2), ..GameLimits::default() }, 1, PlayerId(1));
    assert_eq!(g.result(), Some(&GameResult::Aborted { reason: AbortReason::OwnTurnLimit, turn: 4 }));
    assert_eq!(g.player_state(PlayerId(1)).turns_taken, 0);
}

#[test]
fn decision_limit_aborts_after_the_last_allowed_choice() {
    let g = play_passive(2, GameLimits { max_decisions: Some(5), ..GameLimits::default() });
    assert_eq!(g.decisions_applied(), 5);
    assert!(matches!(g.result(), Some(GameResult::Aborted { reason: AbortReason::DecisionLimit, .. })));
}

#[test]
fn decision_limit_reached_on_the_final_choice_keeps_the_real_result() {
    let free = play_passive(2, GameLimits::default());
    let n = free.decisions_applied();
    let capped = play_passive(2, GameLimits { max_decisions: Some(n), ..GameLimits::default() });
    assert_eq!(capped.result(), free.result());
    assert!(matches!(free.result(), Some(GameResult::Win { .. })));
}
```

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p kiln-engine --test limits`
Expected: FAIL（コンパイルできない）

- [ ] **Step 3: 実装し、呼び出し側を直し、ゴールデンの準備の形を移す**

`tests/golden/*.json` は使い捨てのスクリプトで `setup.rules.turn_limit` → `setup.options.limits.max_turns`、`setup.rules.log_events` → `setup.options.log_events` に移す（選択はそのまま）。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS。ゴールデンは「hash format changed (recorded v1, engine v2)」と表示しつつ通る。

- [ ] **Step 5: 基準と比べる**

Run: `cargo build --release` の後、4つとも回して `compare.py` で比べる。
Expected: 4つとも違いなし（全体の上限100は今と同じ意味で、判断の数の上限も同じ数え方）。

- [ ] **Step 6: Commit**

```bash
git add -A
git commit -m "Engine owns the limits: GameOptions/GameLimits, own-turn counting, decision limit (M2 D10)"
```

---

### Task 9: 終わり方と脱落をエンジンが記録する

**Files:**
- Modify: `crates/kiln-engine/src/engine.rs`（`DrawReason`、`GameResult::Draw`、`players_lose`、`check_game_over`、`eliminations()`）、`crates/kiln-engine/src/state.rs`（`Elimination`）、`crates/kiln-engine/src/events.rs`（`Event::TurnBegan` に `own_turn`）、`crates/kiln-engine/src/loops.rs`（`finish_shortcut` を `end_game` に通す）、`crates/kiln-engine/src/lib.rs`
- Modify（`GameResult::Draw` を照合している所）：`crates/kiln-search/src/lib.rs`、`crates/kiln-sim/src/runner.rs`、`crates/kiln-testkit/src/{judge,puzzle,scenario}.rs`、`crates/kiln-engine/tests/random_games.rs`
- Modify: `crates/kiln-protocol/src/record.rs`、`crates/kiln-protocol/schemas/`、`crates/kiln-sim/src/experiment/play.rs`（`note_eliminations` を消す、`win_type`、`own_turns`、`draw`）、`crates/kiln-sim/src/experiment/report.rs`（`own_turn()` を消す、順位の同着）、`crates/kiln-sim/src/experiment/facts.rs`（自分のターン数を数えるのをやめ、イベントの値を使う）
- Create: `crates/kiln-engine/tests/endings.rs`

**Interfaces:**
- Produces:

```rust
pub enum DrawReason { AllLost /* CR 104.4a */, Loop /* CR 104.4b */ }
pub enum GameResult { Win { player: PlayerId, turn: u32 }, Draw { reason: DrawReason, turn: u32 }, Aborted { reason: AbortReason, turn: u32 } }

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Elimination {
    pub player: PlayerId,
    pub reason: LossReason,
    pub turn: u32,      // 全体のターン番号
    pub own_turn: u32,  // そのプレイヤーの turns_taken
    pub group: u32,     // 同じ players_lose で負けた人は同じ番号（0 から）
}
impl Game { pub fn eliminations(&self) -> &[Elimination] }  // GameState の核に置く。組の中は席の順
```

- `Event::TurnBegan` に `own_turn: u32`（そのターンを始めたプレイヤーの `turns_taken`）を足す。
- 記録（`kiln-protocol`）：`Elimination` に `own_turn: u32` と `group: u32` を足す。`GameRecord` に `own_turns: Vec<u32>`（試合の終わりの各席の `turns_taken`）と `draw: Option<String>`（`"all_lost"` か `"loop"`）を足す。新しい項目は `#[serde(default)]`。
- `win_type`：ほかのプレイヤーが残っているのに勝った → `"alt_win"`。それ以外は、最後の組の負け方の名前（今の `loss_name` の名前）を `LossReason` の宣言順に並べて重複を除き、`+` でつなぐ。脱落がなければ `"last_standing"`。
- 順位：勝者が1位。後の組ほど上位で、同じ組は同着（例：A が先に脱落、B と C が同時、D が勝ち → D 1位、B と C 2位、A 4位）。

- [ ] **Step 1: 落ちるテストを書く**（`crates/kiln-engine/tests/endings.rs`）

```rust
#[test]
fn simultaneous_losses_share_a_group() {
    let g = GameBuilder::new(test_pool(), 3).life(PlayerId(1), 0).life(PlayerId(2), 0).build();
    assert_eq!(g.result(), Some(&GameResult::Win { player: PlayerId(0), turn: g.turn().number }));
    let e: Vec<(u8, LossReason, u32)> = g.eliminations().iter().map(|e| (e.player.0, e.reason, e.group)).collect();
    assert_eq!(e, vec![(1, LossReason::ZeroLife, 0), (2, LossReason::ZeroLife, 0)]);
}

#[test]
fn everyone_losing_at_once_is_a_draw_with_a_reason() {
    let g = GameBuilder::new(test_pool(), 2).life(PlayerId(0), 0).life(PlayerId(1), 0).build();
    assert!(matches!(g.result(), Some(GameResult::Draw { reason: DrawReason::AllLost, .. })));
}

#[test]
fn concession_records_the_players_own_turn() {
    // 3 players passing; seat 2 concedes during game turn 5 (it has taken one own turn: turn 3).
    let g = play_passive_conceding(3, GameLimits { max_turns: Some(8), ..GameLimits::default() }, 5, PlayerId(2));
    let e = &g.eliminations()[0];
    assert_eq!((e.player, e.reason, e.turn, e.own_turn, e.group), (PlayerId(2), LossReason::Conceded, 5, 1, 0));
}
```

`kiln-testkit` のシナリオの実行で、試合が終わったシナリオでは「イベントを記録していれば最後のイベントが `Event::GameOver`」を確かめる（`tests/scenarios/loop-mandatory-draw.yaml` が今は落ちる）。

kiln-sim の単体テスト：

```rust
#[test]
fn win_type_names_every_reason_of_the_last_group() { /* 最後の組が life と poison → "life+poison" */ }

#[test]
fn finish_positions_tie_within_a_group() { /* 作った記録で [D 勝ち, B と C 同じ組, A 先] → 1, 2, 2, 4 */ }
```

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p kiln-engine --test endings`、`cargo test -p kiln-testkit`、`cargo test -p kiln-sim`
Expected: FAIL

- [ ] **Step 3: 実装する**

`players_lose` は、負けた人を席の順に `Elimination` として記録し、組の番号を1つ進める。ループの引き分けは `Event::LoopDraw` を記録してから `end_game(GameResult::Draw { reason: DrawReason::Loop, turn })` を呼ぶ。`facts.rs` は自分のターン数を数えるのをやめ、`Event::TurnBegan` の `own_turn` を使う。`report.rs` の `own_turn()` の4つの使い道は、`e.own_turn`、`r.own_turns[w]`、facts が記録する自分のターンに置き換え、関数を消す。スキーマを作り直す。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `KILN_BLESS=1 cargo test -p kiln-protocol --test schemas`、`cargo test --workspace`
Expected: PASS

- [ ] **Step 5: 基準と比べる**

Run: 4つとも回し、`compare.py ... --ignore own_turns,draw` で比べる。
Expected: 勝者、結果、ターン数、脱落の席・ターン・理由、マリガン、判断の数は同じ。違ってよいのは、複数の負け方が混ざった組の `win_type` と、`cards` の唱えたターン（自分のターンになった）だけ（設計 §5.8 の4）。それぞれの件数をコミットメッセージに書く。

- [ ] **Step 6: Commit**

```bash
git add -A
git commit -m "Engine records eliminations (group, own turn) and draw reasons; every ending goes through end_game"
```

---

### Task 10: 状態を丸ごとハッシュする

**Files:**
- Modify: `crates/kiln-engine/src/engine.rs`（`GameState` に `#[derive(Hash)]`、`state_hash`）、`crates/kiln-engine/src/records.rs`（部品に `#[derive(Hash)]`）、`crates/kiln-engine/src/rng.rs`（`GameRng` の `Hash`）、`crates/kiln-engine/src/state.rs`（`Arena` の枠単位のハッシュ）、`crates/kiln-engine/src/loops.rs`（ループの鍵、`Monotonic`）

**Interfaces:**
- Produces:
  - `GameState` とすべての部品と、その要素の型に `#[derive(Hash)]`。`impl Hash for GameRng` は今と同じく `draws()` だけを入れる。
  - `pub fn state_hash(&self) -> u64`：`StableHasher` で `self.state` のハッシュを取る。`Runtime` は入らない。
  - `impl GameState { pub(crate) fn mask_for_loop(&mut self) }`：消すのは、各プレイヤーのライフ、毒、マナ・プール、カウンターの個数（0 の項目は捨て、残りは 1 に）、ゲームとオブジェクトと継続的効果のタイムスタンプ、`next_decision` と保留中の判断の ID、統率者ダメージと統率者税、いなくなったオブジェクトへの付け先の記録、`cast_this_turn`（`(player, def)` に直して並べ、重複を除く）。
  - `fn loop_hash(&self) -> u64`：`self.state.clone()` に `mask_for_loop()` をかけたものを、`kiln_types::hash_ids_by_slot` の中でハッシュする。`Arena` は、ID を枠で数える間は世代番号と空き枠の一覧をハッシュしない。
  - `Monotonic` に、統率者ダメージ（統率者 × プレイヤー）と統率者税（統率者ごとの唱えた回数）を足す。
  - 手書きの `state_hash` と `loop_hash_by_slot` は消す。

- [ ] **Step 1: 落ちるテストを書く**（`engine.rs` の `#[cfg(test)]`）

```rust
#[test]
fn state_hash_covers_fields_added_after_m2() {
    let mut g = sample_game();
    let h = g.state_hash();
    g.state.this_turn.extra_combats += 1;
    assert_ne!(g.state_hash(), h);
    g.state.this_turn.extra_combats -= 1;
    let id = g.state.battlefield[0];
    g.state.object_records.leaving_batch.push((id, DefId(0), PlayerId(0)));
    assert_ne!(g.state_hash(), h);
}

#[test]
fn state_hash_ignores_the_runtime() {
    let mut g = sample_game();
    let h = g.state_hash();
    g.rt.layer_epoch += 1;
    g.log(Event::GameOver);
    assert_eq!(g.state_hash(), h);
}

#[test]
fn loop_hash_ignores_growing_quantities() {
    let g = sample_game();
    let mut h = g.clone();
    h.state.players[1].life -= 3;
    h.state.effect_records.timestamp += 5;
    assert_eq!(g.loop_hash(), h.loop_hash());
}
```

（`leaving_batch` は今のハッシュに入っていないので、最初のテストは今は落ちる。）

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p kiln-engine --lib state_hash`
Expected: FAIL

- [ ] **Step 3: 実装する**

- [ ] **Step 4: ループのシナリオとテストを回す**

Run: `cargo test --workspace`。実カードの DB があるので、`cargo test -p kiln-testkit` で `tests/scenarios-real/` のループのシナリオ（Underworld Breach、Worldgorger Dragon など）も回る。
Expected: PASS。ループが検出されなくなったシナリオがあれば、毎回変わる項目を `mask_for_loop` に足し、その理由（CR の番号）をコメントに書く。

- [ ] **Step 5: ファジングと基準の比較**

Run: `cargo build --release`、`./target/release/kiln dev fuzz --games 500 --invariants --views --replay-every 25`、`./target/release/kiln dev fuzz --commander --concede 1 --games 500 --invariants --views --replay-every 25`、4つの基準の比較（`--ignore own_turns,draw,win_type,cards`）
Expected: ファジングで違反なし。基準とは違いなし（ループの省略の終わり方が変わったら、設計 §5.8 の11として説明する）。

- [ ] **Step 6: Commit**

```bash
git add -A
git commit -m "Hash the whole GameState by derive; the loop key comes from the same state"
```

---

### Task 11: 試合のカード集合から、速い道の判定とカード名の選択肢を作る

**Files:**
- Modify: `crates/kiln-engine/src/card.rs`（`DefFlags`。プール全体のフラグは、エンジンの外で使われていなければ消す）、`crates/kiln-engine/src/engine.rs`（`Runtime` に `GameCards`、`check_card_set`）、`crates/kiln-engine/src/builder.rs`（置いたカードから集合を作る）、`crates/kiln-engine/src/effects.rs`（`nameable`）、`self.rt.pool.has_*()` と `self.rt.pool.tracks_spells()` を呼んでいる所（`attach.rs`、`cast.rs`、`effects.rs`、`engine.rs`、`layers.rs`、`replacement.rs`、`sba.rs` など）、`crates/kiln-sim/src/runner.rs`（`--invariants` で `check_card_set` を確かめる）
- Create: `crates/kiln-engine/tests/game_cards.rs`

**Interfaces:**
- Produces:

```rust
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct DefFlags { triggers: bool, replacements: bool, auras: bool, layer_statics: bool, rule_statics: bool, zone_replacements: bool, tracks_spells: bool }
impl DefFlags { pub(crate) fn of(def: &CardDef) -> DefFlags; pub(crate) fn union(self, other: DefFlags) -> DefFlags }

pub(crate) struct GameCards { defs: Vec<DefId> /* 並べて重複なし */, flags: DefFlags, names: Vec<Option<DefId>> }
impl GameCards {
    /// roots（デッキと統率者）から、作りうるトークンをたどって閉じる。トークンのコピーを作るカードがあれば
    /// プールの copy token を、土地タイプを与えるカードがあればその内部定義（CR 305.6）を入れる。
    pub(crate) fn collect(pool: &CardPool, roots: impl IntoIterator<Item = DefId>) -> GameCards;
    pub(crate) fn contains(&self, def: DefId) -> bool;
    pub(crate) fn has_triggers(&self) -> bool; /* has_replacements, has_auras, has_layer_statics, has_rule_statics, has_zone_replacements, tracks_spells も同じ名前で */
}
impl Game { pub fn check_card_set(&self) -> Result<(), String> }  // どのオブジェクトの定義も集合に入っているか
```

- `DefFlags::of` は、今の `CardPool::push` のフラグの計算をそのまま1枚分に移したもの。
- `names`：集合の中のトークンでも内部定義（intrinsic、copy token）でもないカードを、名前の順に並べ、最後に `None`（この試合にない名前、CR 201.4）。
- `GameCards` は試合の準備から決まるので `Runtime` に置く（ハッシュしない）。

- [ ] **Step 1: 落ちるテストを書く**（`crates/kiln-engine/tests/game_cards.rs`）

```rust
#[test]
fn flags_come_from_the_games_cards() {
    // プールには誘発能力を持つ定義があるが、どのデッキにも入っていない。
    let (pool, vanilla, trigger_card) = pool_with_unused_trigger_card();
    let g = new_game(&pool, &[vanilla, vanilla]);
    assert!(!g.card_set_has_triggers());   // 誘発の監視は切れる
    let g = new_game(&pool, &[vanilla, trigger_card]);
    assert!(g.card_set_has_triggers());
}

#[test]
fn naming_offers_the_games_card_names_sorted_then_other() {
    // デッキに "Beta" と "Alpha"、プールにだけ "Gamma"。
    let names = name_choice_labels(&["Beta", "Alpha"], &["Gamma"]);
    assert_eq!(names, vec!["Alpha".to_owned(), "Beta".to_owned(), "a name not in this game".to_owned()]);
}

#[test]
fn token_makers_bring_their_tokens_and_the_tokens_tokens() {
    let (pool, maker) = pool_with_token_that_makes_a_token();
    let g = new_game(&pool, &[maker, maker]);
    assert!(g.check_card_set().is_ok());
    assert_eq!(g.card_set_len(), 3);   // maker、作るトークン、そのトークンが作るトークン
}
```

公開 API で足りない確認（`card_set_has_triggers`、`card_set_len`、名前の選択肢のラベル）は、`#[doc(hidden)] pub` のテスト用の読み取り関数として `Game` に足すか、`engine.rs` の `#[cfg(test)]` に移す（実装者が選ぶ）。カードは IR で作った合成のもの（`tests/fixtures/synthetic-ir-cards.yaml` か `CardPool::test_set()` から選ぶ）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p kiln-engine --test game_cards`
Expected: FAIL

- [ ] **Step 3: 実装する**

`Runtime::new` は空の `GameCards` を持ち、`Game::new` はデッキと統率者から、`GameBuilder::build` は置いたすべてのカードから集合を作る。

- [ ] **Step 4: テストとファジングを回す**

Run: `cargo test --workspace`、`cargo build --release`、`./target/release/kiln dev fuzz --games 500 --invariants --views --replay-every 25`、`./target/release/kiln dev fuzz --library --games 300 --invariants`、`./target/release/kiln dev fuzz --verified --decks tests/fixtures/decks/{kinnan-verified,thrasios-tymna,najeela,rograkh-silas}.txt --policy mixed --games 200 --invariants`
Expected: PASS、違反なし（`check_card_set` を含む）。

- [ ] **Step 5: 基準と比べる**

Run: 4つの比較（`--ignore own_turns,draw,win_type,cards`）
Expected: 違ってよいのは「名前の選択あり」と付いた試合だけ（設計 §5.8 の1）。その件数をコミットメッセージに書く。印のない違いが出たら、判定が狭すぎる不具合として直す。

- [ ] **Step 6: Commit**

```bash
git add -A
git commit -m "Fast-path flags and card-name choices come from the game's own cards (CR 201.4)"
```

---

### Task 12: AI には読み取り専用の窓だけを渡す

**Files:**
- Modify: `crates/kiln-engine/src/view.rs`（`game_copy` を消し、`SharedView` を足す）、`crates/kiln-engine/src/lib.rs`、`crates/kiln-playbook/src/lib.rs`（`ScriptView` を `SharedView` に）
- Test: `crates/kiln-engine/src/view.rs` の `#[cfg(test)]`

**Interfaces:**
- Produces:

```rust
/// 'static が要る AI（playbook）のための、持ち運べる読み取り専用の窓。中の Game には view からしか届かない。
#[derive(Clone)]
pub struct SharedView { game: Arc<Game>, me: PlayerId }
impl SharedView { pub fn view(&self) -> PlayerView<'_>; pub fn me(&self) -> PlayerId }
impl PlayerView<'_> { pub fn share(&self) -> SharedView }   // Game::fork() を Arc に入れる
```

- [ ] **Step 1: 落ちるテストを書く**

```rust
#[test]
fn shared_view_hides_what_the_view_hides() {
    let g = GameBuilder::new(test_pool(), 2).hand(PlayerId(1), vec![DefId(0)]).build();
    let opp_card = g.player_state(PlayerId(1)).hand[0];
    let shared = g.view(PlayerId(0)).share();
    assert!(shared.view().object(opp_card).is_none());
    assert_eq!(shared.me(), PlayerId(0));
}
```

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p kiln-engine --lib shared_view`
Expected: FAIL

- [ ] **Step 3: 実装し、playbook を切り替える**

- [ ] **Step 4: テストが通り、`game_copy` が残っていないことを確かめる**

Run: `cargo test --workspace`、`git grep -n "game_copy" -- crates`
Expected: PASS、grep は出力なし。

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "Policies get a read-only SharedView instead of a full game copy"
```

---

### Task 13: ゴールデンの作り直し、全体の確認、基準との違いの報告、文書

**Files:**
- Modify: `tests/golden/*.json`（作り直し）
- Create: `docs/superpowers/reports/2026-12-09-plan1-baseline.md`（frontmatter：`type: research`、`status: complete`）
- Modify: `docs/03 Architecture/Game State Model.md`（`GameState`、`Runtime`、部品とその寿命）、`docs/08 Testing/Golden Replays.md`、`docs/13 Simulation/Output Formats & Report Schema.md`（記録の新しい項目）、`CLAUDE.md`（エンジンの構造、上限、`GameOptions`、削除したもの）、`docs/12 Open Questions.md`

- [ ] **Step 1: ゴールデンを作り直す**

Run: `cargo test -p kiln-sim --test golden`（「choices and result reproduce」と出ることを確かめる）の後、`KILN_BLESS=1 cargo test -p kiln-sim --test golden`、もう一度 `cargo test -p kiln-sim --test golden`
Expected: 最後の実行で、ハッシュも比べて PASS。

- [ ] **Step 2: Commit（理由を書く）**

```bash
git add tests/golden
git commit -m "Re-bless goldens: state-hash format v2 (GameState derive, GameOptions, own-turn counts); every choice and result reproduced before re-blessing"
```

- [ ] **Step 3: Windows で全体を確かめる**

Run: `cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`cargo build --release`、`./target/release/kiln dev cr-check`、Task 10 と Task 11 のファジングのコマンド
Expected: すべて通る。

- [ ] **Step 4: WSL で全体を確かめる**

Run（WSL）：`cd /mnt/c/Users/rinno/lab/playground/commander-lab && CARGO_TARGET_DIR=$HOME/kiln-target cargo test --workspace`、同じく clippy と fmt
Expected: すべて通る。

- [ ] **Step 5: 基準との違いを報告にまとめる**

Run: 4つの比較を `--ignore` なしで行い、出力を報告に貼る。
Expected: 報告には、設計 §5.8 の項目ごとに、違った試合の数と理由を書く。どの項目にも当たらない違いが0件であることを書く。

- [ ] **Step 6: 文書を直して Commit**

```bash
git add -A
git commit -m "Document the engine changes and the baseline comparison for plan 1"
```
