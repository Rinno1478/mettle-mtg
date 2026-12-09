---
type: plan
status: complete
tags: [engine, fork]
updated: 2026-12-09
---

# エンジンのコアの作り直し E1「骨組み」 実装計画

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 新しいコア `kiln-core` の骨組み（状態の部品、ID、領域の移動の流れと知識、ターンの予定表とステップ、準備とマリガン、優先権と土地、クリンナップ、試合の終わりと上限、判断と表示、ハッシュ、ビュー）と、新旧を並べて比べる `kiln-parity` を作り、合成の土地だけのデッキで古いエンジンと判断ごとに一致させる。

**Architecture:** `Game` は、ハッシュする `GameState`（設計 §5.2 の9つの部品）と、ハッシュしない `Runtime` からなる。規則の手続きは `procs/` の部品ごとのモジュールに置いてタスクのスタックで動かし、どの領域の移動も `procs/zone_move.rs` の1本の流れを通る。この段階では古いエンジンの判断の順番、選択肢の並び、表示文字列、乱数を引く順番をまね（設計 §4.2 の B1）、`kiln dev parity` が同じ種で両方を回し、最初のずれで止まる。

**Tech Stack:** Rust 1.99.1 のワークスペース。kiln-core は serde、smallvec、thiserror、rand_chacha 0.10、rand_core 0.10。kiln-parity は rayon、serde_json と、照合のために kiln-engine と kiln-policy。CLI は clap。

**Spec:** `docs/superpowers/specs/2026-12-09-engine-core-design.md`（§5.10 の1。§5.1〜§5.9 と §7 に従う）。調査は `docs/superpowers/specs/2026-12-09-engine-recon.md`。

## Global Constraints

- ADR-0004：判断の状態機械。エンジンは合法な選択肢だけを出す。CR がプレイヤーに与える選択を黙って自動で決めない。断る選択肢は 0 番（設計 §3、§5.5）。
- ADR-0005：試合の動きと出力のバイト列に、HashMap の反復順、浮動小数点、壁時計を使わない。BTreeMap か並べた Vec を使う。`kiln dev parity` の標準出力（文字の出力も `--json` も）には時間を入れない。経過時間は標準エラーに `elapsed: <秒>s` として出す。だから標準出力は、スレッドの数によらず同じになる。
- CR の番号を引用し、`docs/_external/cr-lf.txt`（2026-06-19 版）で確かめる。`./target/release/kiln dev cr-check` が通ること。
- `unsafe` は使わない（ワークスペースで forbid）。
- ツールチェーンは 1.99.1。Windows（MSVC）と WSL の両方で通す。WSL では `CARGO_TARGET_DIR=$HOME/kiln-target` を使い、Windows の `target/` と混ぜない。
- 手元のテストは `cargo test --workspace`（cargo-nextest は入っていない）。`cargo fmt --all --check` と `cargo clippy --workspace --all-targets -- -D warnings` も通す。ワークスペースの lint に従い、公開の型はすべて `Debug` を持ち、テストでも `unwrap()` を使わない（`unwrap_or_else(|e| panic!("{e}"))`）。
- 古いエンジンは凍結する（設計 §3）。`crates/kiln-engine` と `crates/kiln-policy` は変えない。kiln-types への変更は Task 1 の `CrRef::from_parts` の追加だけ。
- kiln-core が依存するのは kiln-types、kiln-cards、rand_chacha、rand_core、serde、smallvec、thiserror だけ。kiln-data と kiln-engine には dev-dependency でも依存しない（設計 §5.1）。
- 公開する API は、この計画の Interfaces に `pub` と書いたものだけ（設計 §5.8 の一部）。状態の部品の項目は非公開にし、部品の外からは部品の `pub(crate)` の関数でしか変えない（設計 §5.2）。
- カードの書き方（kiln-cards の IR、`cards/defs` の YAML、シナリオの形）は変えない。kiln-core のテストと kiln-parity は合成の土地だけを使う。WotC、Scryfall、MTGJSON の内容はコミットしない。
- kiln-parity は乗り換えで消す道具である。使うのは kiln-mtg の `kiln dev parity` とテストだけにする。
- 古いエンジンの振る舞いのうち CR に反するものはまねず、`crates/kiln-parity/src/known.rs` に CR の根拠と再現するテストとともに載せる（設計 §5.9）。E1 で該当するのは KD-1 だけ（下の「決めたこと」の6）。
- Accepted の ADR と矛盾させない。新しい ADR は proposed で書く。vault の文書は frontmatter（`type`、`status`、`tags`、`updated`）と `[[リンク]]` を守り、見つけたことは `docs/12 Open Questions.md` に書く。
- ブランチ `feat/foundations` でタスクごとにコミットする。push は、計画がすべて終わったときにコントローラーだけが行う（実装者は push しない）。コミットメッセージの最後に `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` を付ける。

## Review Focus

- 自分のターンの途中でアクティブ・プレイヤーがいなくなる（自分のドロー・ステップで引けずに負ける、自分のターンに投了する）。期待：そのターンはアクティブ・プレイヤーなしで最後まで進み、優先権は次のプレイヤーに行き、クリンナップで捨てる判断は出ず、次のターンは次の席のプレイヤーが行う（CR 800.4j、CR 800.4k）。→ Task 6 の `the_turn_continues_without_its_active_player`、Task 10 の `conceding_on_your_own_turn_hands_priority_on`。
- 優先権以外の判断の途中での投了（マリガンの宣言、下に置くカードの選択、クリンナップで捨てるカードの選択）。期待：去ったプレイヤーにはもう聞かず、残りのプレイヤーで手続きが続く。最初のターンの前に開始プレイヤーが去ったら、最初のターンは次のプレイヤーが行う（CR 104.3a、CR 800.4k）。→ Task 10 の `conceding_during_a_bottom_choice_moves_on`、`conceding_at_a_discard_ends_the_cleanup`、`starting_player_who_left_before_the_first_turn_takes_no_turn`。
- 最初の手札より少ないデッキ。期待：準備で引けなかったプレイヤーは、最初の状態起因処理の確認で同じ組としてそろって負け、全員なら理由付きの引き分けになる（CR 121.4、CR 704.5b、CR 104.4a）。→ Task 6 の `decks_smaller_than_a_hand_lose_together_at_the_first_check`、`everyone_losing_at_once_is_a_draw`。
- マリガンを続けて手札が0枚になる。期待：2人戦では7回、多人数戦では8回（最初の1回は数えない、CR 103.5c）のマリガンの後はもう聞かれず、0枚の手札で試合が始まる。→ Task 7 の `mulligans_continue_until_the_hand_would_be_empty`。
- 古い判断の ID、範囲外の番号、試合が終わった後の選択。期待：エラーを返し、状態のハッシュは変わらない（ADR-0004）。→ Task 5 の `apply_rejects_bad_choices_without_changing_the_game`。

---

## 決めたこと（設計がこの段階について決めていないこと）

1. **統率者は E1 に入れない。** 古いエンジンは、統率領域の統率者を、コストを払えるようになると唱える行動として優先権の選択肢に出す（`engine.rs:2127-2137`）。唱えることは E2、統率者の規則は E4（設計 §5.10 の4）なので、E1 の照合には統率者のオブジェクトを使わない。統率者戦の大きさ（100枚、ライフ 40、CR 103.4c）の試合は照合に入れる。
2. **`CardInput` と `lower` を E1 で最小の形で作る。** 設計 §5.10 では3番目の計画の仕事だが、E1 の新しいコアにも土地の定義が要る。`CardInput` は §5.1 の形（Oracle ID、レイアウト、面ごとの名前・コスト・タイプ・P/T・忠誠度・色・IR）で作り、`lower` は土地だけを受け付ける。名前を整数にする表がプールにあるので、`lower` は `pub(crate)` にし、公開の入口は `CardPool::from_inputs` とする。E3 が `lower` を広げる。
3. **オブジェクトがどの領域にいるかは、`Zones` だけが持つ。** 設計 §5.2 の「2重に持たない」を、`GameObject` に領域の項目を置かず、`Zones` が領域の並びとオブジェクトごとの居場所の表の両方を持ち、`Zones::insert` と `Zones::remove` だけが両方を同時に変える、と読む。
4. **知識の規則（設計 §5.7）。** 正体を知っているプレイヤー（`identity`）と、ライブラリでの位置を知っているプレイヤー（`position`）を、オブジェクトごとに `PlayerSet` で持つ。移動での更新は Task 4 の表のとおり。ライブラリに置かれたカードの `position` は、そのカードの `identity` と同じにする（何かを知っている人だけが、それがどこに置かれたかを知る）。切り直しで両方とも空にする。
5. **上限の既定はすべてなし。** 1人あたりのターン上限を既定にするのは乗り換えの後（設計 §5.9、土台 §5.8 の2）。
6. **KD-1：まねない癖。** 古いエンジンは、最初のターンを開始プレイヤーで始める（`engine.rs:1685-1686`）。開始プレイヤーが最初のターンの前に投了していると、アクティブ・プレイヤーのいないターン1が行われ、以後のターン番号が1つずれる。CR 800.4k（去ったプレイヤーのターンは始まらない）に反するので、新しいコアは最初のターンを、開始プレイヤーから順に見て最初の、まだ試合にいるプレイヤーで始める。照合では、この形のずれを「説明済み」として数える（Task 10）。
7. **ループは E1 にない。** 土地だけの試合では、1つのステップの中でパス以外の行動（土地のプレイ、タップ）はどれも元に戻らないので、状態が繰り返さない。ループの追跡（設計 §5.2 の手続き）は E4 で足す。
8. **CR 514.3a（クリンナップの中の状態起因処理と追加のクリンナップ）は E1 に入れない。** E1 の状態起因処理は引くことでしか起きず、クリンナップでは何も引かないので、起きえない。E4 で足す。
9. **イベントは最小の形で入れる。** 設計 §5.1 はイベントをコアに置き、`fork` を「ログなしの複製」とする。E1 では `GameOptions::log_events` が真のときだけ記録し、照合のずれの報告に最後のイベントを出す。誘発の索引に使うのは E4。
10. **ハッシュの版は 1 から始める。** Task 11 で決まった試合のハッシュの値をテストに固定し、以後 `GameState` の形を変えたときは `STATE_HASH_VERSION` を上げてその値を書き直す。

## 古いエンジンの振る舞い（写すもの）

行番号は `crates/kiln-engine/src` と、ほかのクレートは示したファイルのもの。

**F1. 乱数**（`rng.rs:18-58`）

| 操作 | 中身 |
| --- | --- |
| `new(seed)` | `ChaCha8Rng::seed_from_u64(seed)`、`draws = 0` |
| `next_u64` | `draws += 1` して内側の `next_u64` |
| `below(n)` | `threshold = n.wrapping_neg() % n`。`m = u128(next_u64()) * u128(n)` を `(m as u64) >= threshold` になるまで繰り返し、`(m >> 64) as u64` を返す |
| `index(len)` | `below(len as u64)` |
| `shuffle(items)` | `for i in (1..len).rev() { j = index(i + 1); items.swap(i, j) }`（長さ 0 と 1 では何も引かない） |

E1 の試合で乱数を引くのは、この順の3か所だけ。

| 順 | 呼び出し | 場所 |
| --- | --- | --- |
| 1 | `first_player` が `None` のとき `index(n)`（`n` は席の数）。`Some(p)` なら引かない | `engine.rs:333-339` |
| 2 | 席の順に、デッキの並び（`Vec<DefId>` を複製したもの）を `shuffle`。並べ替えた順にオブジェクトを作り、ライブラリの最後の要素が一番上 | `engine.rs:432-451`、`state.rs:222` |
| 3 | マリガンの各ラウンドで、マリガンした人をラウンドの順に：手札を手札の順に1枚ずつライブラリの一番上へ戻し、ライブラリ全体を `shuffle` | `engine.rs:1644-1651` |

優先権、捨てる、投了、状態起因処理では引かない。AI の乱数は別の列である：`RandomPolicy`（`kiln-policy/src/lib.rs:143-188`）は `begin_game(seat, seed)` で `GameRng::new(seed)` を作り、優先権では `below(1000) < pass_permille` ならパス（0）、マリガンでは `below(1000) >= keep_permille` なら 1、ほかは `index(n)`。選択肢が1つの判断では AI に聞かない（`kiln-sim/src/runner.rs:264-282`）。AI の種は `splitmix64(game_seed ^ splitmix64(0x00B0_11C1 + seat))`（`runner.rs:207-209`）、投了の抽選は判断の前ごとに `GameRng::new(splitmix64(seed ^ 0x00C0_4CED)).below(1000) < permille`（`runner.rs:247-262`）。

**F2. 準備**（`engine.rs:309-476`）

- 確かめる順：席が2未満 → `TooFewPlayers`、8より多い → `TooManyPlayers`、プールにない定義（席の順、デッキの中の順で最初のもの）→ `UnknownDef`、席にない `first_player` → `BadFirstPlayer`。
- 最初のタスク：最初の手札 → マリガンのラウンド →（プールに開始時の手札で使うカードがあるときだけ CR 103.6 の手続き。E1 にはない）→ ターンの始まり。
- 最初の手札（`engine.rs:1289-1295`）：開始プレイヤーからのターン順（試合にいる人）に、各自が `starting_hand_size` 枚を1枚ずつ引く。引く（`engine.rs:1056-1080`）：ライブラリの最後の要素を手札の最後へ。ライブラリが空なら何も動かさず `drew_from_empty = true`（CR 121.4）。

**F3. マリガン**（`engine.rs:1296-1326`、`1362-1396`、`1604-1680`）

```text
MulliganRound:   order = 開始プレイヤーからのターン順のうち、試合にいて kept でない人。空でなければ Declare{order, next: 0, takers: []} を積む
Declare{order, next, takers}:
  next < order.len() のとき p = order[next]：
    p が試合にいない → Declare{next + 1}
    starting_hand_size > bottom_count(p の mulligans) → Declare{order, next, takers} を積み直して判断 Mulligan{mulligans_taken}
    そうでなければ p を kept にし（判断なし）、Declare{next + 1}
  全員が宣言した後：takers が空なら終わり。そうでなければ MulliganRound を積み、takers の順に各自で
    手札を1枚ずつライブラリの上へ → 切り直す → starting_hand_size 枚引く → mulligans += 1
    → k = min(bottom_count(mulligans), 手札の枚数) で Bottom{p, k} を用意。用意した Bottom を逆順に積む（最初の taker から下に置く）
Mulligan の答え：1 なら takers に p を足す。0 なら p を kept にする。どちらも Declare{next + 1}
Bottom{p, remaining}：remaining == 0 か手札が空なら終わり。そうでなければ積み直して判断 BottomCard{remaining, cards: 手札}
BottomCard の答え：cards[i] をライブラリの一番下へ（Place::Bottom）。Bottom{p, remaining - 1}
bottom_count(m) = 席が3以上なら m.saturating_sub(1)、2なら m（CR 103.5c。試合にいる人数ではなく席の数）
```

**F4. ターンとステップ**（`engine.rs:1684-1892`）

| 時点 | すること |
| --- | --- |
| ターンの始まり | 次のプレイヤー：最初のターンは開始プレイヤー（新しいコアは KD-1 のとおり）、以後は今のアクティブ・プレイヤーの次の、試合にいる席。全体の上限：`number >= L` なら `Aborted { TurnLimit, turn: number }`。`number += 1`、ステップを Untap に、優先権なし、パス 0、全員の土地のプレイ数 0。 |
| ステップの始まり | 優先権なし、パス 0 にしてから、下の表 |
| Untap | アクティブ・プレイヤーが試合にいれば、その人がコントロールするタップ状態のパーマネントを戦場の順にアンタップ（CR 502.3）。優先権なし（CR 502.4）。すぐステップの終わり |
| Draw | 優先権を積み、その前に、アクティブ・プレイヤーが試合にいて、かつ「2席の試合のターン1の開始プレイヤー」（CR 103.8a）でなければ1枚引く（CR 504.1） |
| Cleanup | クリンナップの手続き（F6） |
| ほかのステップ | 優先権を積む |
| ステップの終わり | 全員のマナ・プールを空にする（CR 500.5）。次のステップ：Untap→Upkeep→Draw→PrecombatMain→BeginCombat→DeclareAttackers→（攻撃クリーチャーがいなければ EndCombat、CR 508.8。E1 ではいつもそう）→EndCombat→PostcombatMain→End→Cleanup→ターンの始まり |

**F5. 優先権**（`engine.rs:1971-2007`、`2067-2278`）

- 優先権の前（`checked: false`）：`checked: true` の優先権を積み、その上に状態起因処理を積む（CR 117.5、704.3）。
- 優先権を持つ人：記録された優先権が試合にいればその人、去っていればその次の試合にいる人。記録がなければ、アクティブ・プレイヤーが試合にいればその人、いなければその次の人（CR 117.3a、800.4j）。
- 選択肢の並び：`Pass`、手札の土地（手札の順。持つ人がアクティブ・プレイヤーで、メイン・フェイズで、スタックが空で、このターンの土地のプレイ数が 0 のとき。CR 305.1、305.2）、戦場のパーマネント（戦場の順）のうち持つ人がコントロールするものの、各マナ能力（定義の順）で、起動できるもの。土地のマナ能力 `{T}` は、アンタップ状態なら起動できる（土地はクリーチャーではないので CR 302.6 は関係しない）。
- 答え：
  - `Pass`：パスを1増やす。試合にいる人数以上なら 0 に戻し、スタックが空なのでステップの終わり（CR 117.4、500.2）。そうでなければ優先権を次の試合にいる人へ移し、`checked: false` の優先権を積む（CR 117.3d）。
  - `PlayLand(id)`：パス 0、`checked: false` の優先権を積む、土地のプレイ数 +1、戦場の一番上（最後）へ動かし、コントローラーはプレイした人（CR 116.2a、117.3c）。
  - `ActivateMana { source, ability }`：パス 0、`checked: false` の優先権を積む、タップしてマナをコントローラーのプールへ（CR 605.3b、106.4）。
  - どちらの行動でも、記録された優先権は持つ人のまま。

**F6. クリンナップ**（`engine.rs:1926-1967`、`1425-1429`）：アクティブ・プレイヤーが試合にいて、手札が最大の手札の枚数（7）を超えていれば、判断 `Discard { remaining: 超えた枚数, cards: 手札 }`。答えで `cards[i]` をその人の墓地の一番上へ動かし、もう一度クリンナップ（CR 514.1、701.9a）。超えていなければステップの終わり。

**F7. 状態起因処理、負け、去る、試合の終わり**（`sba.rs:94-109`、`205-208`、`241-247`、`engine.rs:1115-1273`）

- 負ける人：試合にいる人を席の順に、ライフ 0 以下なら `ZeroLife`（CR 704.5a）、そうでなく `drew_from_empty` なら `DrewFromEmptyLibrary`（CR 704.5b）。全員の `drew_from_empty` を消してから、負ける人がいれば `players_lose`。何か行ったら、試合が続いていればもう一度確かめる（CR 704.3）。
- `players_lose`：まだ試合にいる人だけを、順に `Lost(reason)` にして記録し、その後で順に試合から除き、最後に試合の終わりを確かめる。
- 試合から除く（CR 800.4a）：その人がオーナーのオブジェクトをすべて取り除き、マナ・プールを空にし、パスを 0 に、その人が優先権を持っていれば次の試合にいる人へ。
- 試合の終わり：試合にいる人が0人なら引き分け（CR 104.4a）、1人ならその人の勝ち（CR 104.2a）。終わりでは保留中の判断を消し、タスクをすべて捨てる。

**F8. 投了**（`engine.rs:1137-1162`）

```text
concede(p)：試合が終わっているか p がいなければ false
  保留中の判断を消し、players_lose([(p, Conceded)])（CR 104.3a）
  試合が続く間：一番上のタスクが優先権なら checked = false にする（CR 117.5）→ タスクを回す
    → 保留中の判断があり、その人が試合にいないか選択肢が 0 個なら、判断を消し一番上のタスクを捨てて繰り返す。そうでなければ抜ける
  true
```

**F9. 判断と表示**（`decision.rs`、`view.rs:182-219`）

| 判断（`tag()`） | 決める人 | 選択肢の並び | 表示文字列 | CR |
| --- | --- | --- | --- | --- |
| `Mulligan` | 宣言する人 | キープ、マリガン | `Keep`、`Mulligan` | 103.5 |
| `BottomCard` | マリガンした人 | 手札の順 | `Bottom {名前}` | 103.5 |
| `Priority` | 優先権を持つ人 | F5 の並び | `Pass`、`Play {名前}`、`{動詞} {名前} for {マナ}` | 117.1 |
| `Discard` | アクティブ・プレイヤー | 手札の順 | `Discard {名前}` | 514.1 |

マナ能力の動詞は、能力が `tap_only` なら `Tap`、そうでなければ `Activate`。`{マナ}` は、起動の結果が1通りなら W U B R G C の順に記号を並べたもの（`{G}`、`{C}{C}`）、そうでなければ `mana`。土地は常に `Tap {名前} for {X}`。決める人は、E1 では判断のプレイヤーと同じ（コントロールの奪取は後の計画）。

**F10. 照合に使う合成の土地**（`card.rs:391-396`、`1478-1495`、`851-866`）：`CardPool::test_set()` の最初の6つ。DefId 0〜5 の順に `Test Plains`（`Basic Land — Plains`）、`Test Island`、`Test Swamp`、`Test Mountain`、`Test Forest`、`Test Wastes`（`Land`、印刷された `{T}: Add {C}` は `card::tap_for(ManaType::Colorless)`）。基本土地タイプのマナ能力は、印刷された能力の後に `BASIC_LAND_TYPES` の順（Plains、Island、Swamp、Mountain、Forest）で足される（CR 305.6）。テスト用のプールには誘発、置換効果、常在型能力がないので、プール全体の印による分かれ道（`has_triggers` など）はすべて通らない。

## ファイルの構成

`crates/kiln-core/src/`

| ファイル | 責任 |
| --- | --- |
| `lib.rs` | モジュールと、公開する名前の re-export |
| `ids.rs` | `DefId`、`NameId`、`TurnId`、`DecisionId`、`PlayerSet`（`ObjectId` と `PlayerId` は kiln-types のもの） |
| `hash.rs` | 安定したハッシュ（FNV-1a、リトル・エンディアン）、`STATE_HASH_VERSION` |
| `rng.rs` | 試合の乱数（F1） |
| `cr.rs` | 判断に付ける CR の定数 |
| `card/mod.rs` | コンパイル済みの定義：`CardDef`、`FaceDef`、`ManaAbilityDef`、`AbilityRef`、`AbilitySlot`、`ManaType` |
| `card/input.rs` | `CardInput`、`FaceInput`、`Layout` |
| `card/lower.rs` | `CardInput` → `CardDef`（E1 は土地だけ） |
| `card/pool.rs` | `CardPool`（名前とサブタイプの表を含む）、`GameCards` |
| `options.rs` | `GameRules`、`GameOptions`、`GameLimits`、`GameSetup`、`SetupError` |
| `state/mod.rs` | `GameState`（部品をまとめ、`Hash` を derive）、読み取りの関数、唯一のコンストラクタ |
| `state/objects.rs` | アリーナ、`GameObject`、`FaceState`、`Knowledge` |
| `state/zones.rs` | `ZoneId`、`Place`、領域の並びとオブジェクトの居場所 |
| `state/stack.rs` | スタック（E1 ではいつも空） |
| `state/turn.rs` | `Step`、`TurnState`、ターンの予定表（追加ターンの列）、自分のターン数 |
| `state/players.rs` | `PlayerState`、`ManaPool`、`PlayerStatus`、`LossReason`、`Elimination` |
| `state/continuous.rs` | 継続的効果（E1 ではタイムスタンプを出す数だけ） |
| `state/triggers.rs` | 誘発（E1 では項目のない構造体。E4 で足す） |
| `state/commander.rs` | 統率者（E1 では項目のない構造体。E4 で足す） |
| `state/procedure.rs` | タスクのスタック、保留中の判断、次の判断の ID、結果、乱数。`GameResult`、`DrawReason`、`AbortReason` |
| `runtime.rs` | `Runtime`（プール、`GameCards`、キャッシュ（E1 では空）、イベント、設定、適用した判断の数） |
| `events.rs` | `Event` |
| `decision.rs` | `Action`、`DecisionKind`、`PendingDecision`、`Choice`、`ChoiceError` |
| `label.rs` | 互換の形の表示文字列（F9） |
| `engine.rs` | `Task`、タスクを回す処理、判断を出す処理、答えを各手続きへ渡す振り分け |
| `game.rs` | `Game` と公開の関数 |
| `view.rs` | `PlayerView`、`SharedView`、`VisibleObject`、`PublicPlayer` |
| `invariants.rs` | 不変条件とビューの監査 |
| `procs/setup.rs` | 準備：席、ライブラリ、最初の手札 |
| `procs/zone_move.rs` | 領域の移動の1本の流れ、引く、切り直す、知識の規則 |
| `procs/mulligan.rs` | ロンドン・マリガン（F3） |
| `procs/turn.rs` | ターンとステップの始まりと終わり、アンタップ、ドロー、ターンの上限 |
| `procs/priority.rs` | 優先権を持つ人、行動の候補、答え |
| `procs/mana.rs` | マナ能力の起動 |
| `procs/cleanup.rs` | クリンナップで捨てる |
| `procs/sba.rs` | 状態起因処理（CR 704.5a、704.5b） |
| `procs/ending.rs` | 負け、脱落の記録、試合から除く、投了、試合の終わり |

`procs/` の各モジュールは、自分のタスクを実行する関数と、自分の判断の答えを受け取る関数を持つ。`engine.rs` の振り分けはタスクの種類で渡すだけにする（設計 §5.4）。

`crates/kiln-parity/src/`：`cards.rs`（両方のエンジンの土地）、`decks.rs`（種からデッキと AI の種）、`snapshot.rs`（判断、公開の要約、終わりの写し）、`run.rs`（1試合を並べて回す）、`known.rs`（説明済みの違い）、`suite.rs`（試合の組と並列の実行）、`report.rs`（文字と JSON の出力）。

## E1 で入れないもの

呪文、スタックの解決、コスト、対象、行動の候補のキャッシュ（E2）。IR の実行、カード専用の手続き、kiln-library、能力の使用の記録（E3）。誘発、置換効果、特性と層、戦闘、統率者、ループ、決定化、知識の残りの更新（公開、見る、探す）、CR 514.3a（E4）。キャッシュの中身とベンチマーク（E5）。`Game::from_layout` と `GameBuilder`（kiln-tools を作る計画）。

---

### Task 1: クレートの骨組み、ID、安定したハッシュ、乱数

**Files:**
- Modify: `Cargo.toml`（`[workspace.dependencies]` に `kiln-core` と `kiln-parity`）、`crates/kiln-types/src/cr.rs`
- Create: `crates/kiln-core/Cargo.toml`、`crates/kiln-core/src/{lib.rs, ids.rs, hash.rs, rng.rs, cr.rs}`
- Create: `crates/kiln-parity/Cargo.toml`（依存：kiln-core、kiln-engine、kiln-policy、kiln-types、kiln-cards、rayon、serde、serde_json）、`crates/kiln-parity/src/lib.rs`、`crates/kiln-parity/tests/rng.rs`

**Interfaces:**
- Produces:

```rust
// kiln_types::cr
impl CrRef { pub const fn from_parts(rule: u16, sub: Option<u16>, letter: Option<char>) -> CrRef } // 検証しない。定数専用

// kiln_core::ids（Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize）
pub use kiln_types::{ObjectId, PlayerId};
pub struct DefId(pub u32);        // CardPool の中の番号
pub struct NameId(pub u32);       // 名前の表の番号
pub struct TurnId(pub u32);       // そのターンの番号（1 から）
pub struct DecisionId(pub u64);
pub struct PlayerSet(u8);         // 席の集合（8席まで）
impl PlayerSet {
    pub const fn empty() -> PlayerSet;
    pub fn all(seats: usize) -> PlayerSet;
    pub fn with(self, p: PlayerId) -> PlayerSet;
    pub fn contains(self, p: PlayerId) -> bool;
    pub fn union(self, other: PlayerSet) -> PlayerSet;
    pub fn is_empty(self) -> bool;
    pub fn iter(self) -> impl Iterator<Item = PlayerId>;   // 席の順
}
// kiln_core::hash
pub const STATE_HASH_VERSION: u32 = 1;
pub struct StableHasher;            // Default と Hasher。古いエンジンの state.rs:399-441 と同じバイト列
pub fn stable_hash<T: std::hash::Hash + ?Sized>(value: &T) -> u64;
// kiln_core::rng（pub mod）
pub struct GameRng { /* ChaCha8Rng、seed、draws */ }   // Debug, Clone, PartialEq, Eq
impl GameRng {
    pub fn new(seed: u64) -> GameRng;
    pub fn next_u64(&mut self) -> u64;
    pub fn draws(&self) -> u64;
    pub fn below(&mut self, n: u64) -> u64;
    pub fn index(&mut self, len: usize) -> usize;
    pub fn shuffle<T>(&mut self, items: &mut [T]);
}
impl std::hash::Hash for GameRng { /* (seed, draws) を書く。これで列の位置が決まる */ }
// kiln_core::cr（pub(crate)）
pub(crate) const MULLIGAN: CrRef;        // CR 103.5
pub(crate) const PRIORITY: CrRef;        // CR 117.1
pub(crate) const CLEANUP_DISCARD: CrRef; // CR 514.1
```

- [x] **Step 1: 落ちるテストを書く**

kiln-core の各モジュールの `#[cfg(test)] mod tests` に：

```rust
#[test] // hash.rs
fn stable_hash_is_the_old_fnv1a() {
    assert_eq!(stable_hash(&0u8), 0xaf63_bd4c_8601_b7df);
}

#[test] // ids.rs
fn player_sets() {
    let s = PlayerSet::empty().with(PlayerId(0)).with(PlayerId(2));
    assert!(s.contains(PlayerId(2)) && !s.contains(PlayerId(1)));
    assert_eq!(s.iter().collect::<Vec<_>>(), vec![PlayerId(0), PlayerId(2)]);
    assert_eq!(PlayerSet::all(3), s.with(PlayerId(1)));
    assert_eq!(PlayerSet::all(8).iter().count(), 8);
    assert!(PlayerSet::empty().is_empty());
}

#[test] // cr.rs
fn cr_constants_are_real_references() {
    for (c, text) in [(MULLIGAN, "103.5"), (PRIORITY, "117.1"), (CLEANUP_DISCARD, "514.1")] {
        assert_eq!(text.parse::<CrRef>().ok(), Some(c));
        assert_eq!(c.to_string(), text);
    }
}

#[test] // rng.rs
fn rng_hash_follows_the_stream_position() {
    let a = GameRng::new(7);
    let mut b = a.clone();
    assert_eq!(stable_hash(&a), stable_hash(&b));
    b.next_u64();
    assert_ne!(stable_hash(&a), stable_hash(&b));
    assert_eq!(b.draws(), 1);
}
```

`crates/kiln-parity/tests/rng.rs`：

```rust
#[test]
fn rng_streams_match_old_engine() {
    for seed in [0, 1, 42, 20_261_209, u64::MAX] {
        let mut o = kiln_engine::rng::GameRng::new(seed);
        let mut n = kiln_core::rng::GameRng::new(seed);
        for _ in 0..64 { assert_eq!(o.next_u64(), n.next_u64()); }
        for len in [1usize, 2, 3, 5, 7, 100] { assert_eq!(o.index(len), n.index(len)); }
        for len in [0usize, 1, 2, 40, 100] {
            let (mut a, mut b): (Vec<usize>, Vec<usize>) = ((0..len).collect(), (0..len).collect());
            o.shuffle(&mut a);
            n.shuffle(&mut b);
            assert_eq!(a, b);
        }
        assert_eq!(o.draws(), n.draws());
    }
}

#[test]
fn stable_hash_matches_old_engine() {
    for v in [0u64, 1, 42, u64::MAX] {
        assert_eq!(kiln_engine::state::stable_hash(&v), kiln_core::hash::stable_hash(&v));
    }
}
```

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p kiln-core -p kiln-parity`
Expected: FAIL（クレートと型がない）

- [x] **Step 3: クレートと `CrRef::from_parts` を作り、ID、ハッシュ、乱数、CR の定数を実装する**

乱数は F1 の表のとおりに書く（`rand` のサンプリングは使わない）。`lib.rs` は `#![forbid(unsafe_code)]` を持たなくてよい（ワークスペースの lint）。両方の `Cargo.toml` に `[lints] workspace = true`。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p kiln-core -p kiln-parity -p kiln-types`、`cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add Cargo.toml crates/kiln-types/src/cr.rs crates/kiln-core crates/kiln-parity
git commit -m "Add the kiln-core and kiln-parity crates: ids, stable hash, a game RNG matching the old engine"
```

---

### Task 2: カードの定義（土地だけの lower）とカードプール

**Files:**
- Create: `crates/kiln-core/src/card/{mod.rs, input.rs, lower.rs, pool.rs}`、`crates/kiln-core/src/testing.rs`（`#[cfg(test)]`。6つの土地のプール）、`crates/kiln-core/tests/cards.rs`
- Create: `crates/kiln-parity/src/cards.rs`、`crates/kiln-parity/tests/cards.rs`
- Modify: `crates/kiln-core/src/lib.rs`、`crates/kiln-parity/src/lib.rs`

**Interfaces:**
- Produces:

```rust
pub enum ManaType { White, Blue, Black, Red, Green, Colorless }  // const ALL（この順）、fn index()、fn symbol() -> "{W}"〜"{C}"
pub type ManaBag = [u8; 6];                                      // ManaType の順の個数
pub enum Layout { Normal }                                       // E3 がほかのレイアウトを足す
pub struct FaceInput {
    pub name: String, pub mana_cost: Option<kiln_types::ManaCost>, pub type_line: kiln_types::TypeLine,
    pub colors: kiln_types::Colors, pub power: Option<i32>, pub toughness: Option<i32>,
    pub loyalty: Option<i32>, pub abilities: Vec<kiln_cards::ir::Ability>,
}
pub struct CardInput { pub oracle_id: Option<kiln_types::OracleId>, pub layout: Layout, pub faces: Vec<FaceInput> }
#[error("{name}: not supported by kiln-core yet: {reason}")]
pub struct Unsupported { pub name: String, pub reason: String }
pub enum EngineAbility { BasicLandMana(ManaType) }               // CR 305.6
pub enum AbilitySlot { Printed(u16), Keyword(u16), Engine(EngineAbility) }
pub struct AbilityRef { pub card: DefId, pub face: u8, pub slot: AbilitySlot }
pub struct ManaAbilityDef { pub slot: AbilitySlot, pub bags: SmallVec<[ManaBag; 1]>, pub tap_only: bool }
pub struct FaceDef { /* 非公開 */ }
impl FaceDef { pub fn name(&self) -> NameId; pub fn is_land(&self) -> bool; pub fn mana_abilities(&self) -> &[ManaAbilityDef] }
pub struct CardDef { /* 非公開 */ }
impl CardDef { pub fn layout(&self) -> Layout; pub fn faces(&self) -> &[FaceDef]; pub fn front(&self) -> &FaceDef }
pub struct CardPool { /* 非公開 */ }
impl CardPool {
    pub fn from_inputs(inputs: &[CardInput]) -> Result<CardPool, Unsupported>; // DefId は入力の順
    pub fn get(&self, def: DefId) -> &CardDef;
    pub fn len(&self) -> usize;
    pub fn is_empty(&self) -> bool;
    pub fn name(&self, id: NameId) -> &str;
    pub fn card_name(&self, def: DefId) -> &str;                              // 表の面の名前
    pub fn by_name(&self, name: &str) -> Option<DefId>;
}
pub(crate) fn lower(input: &CardInput, names: &mut Names) -> Result<CardDef, Unsupported>; // Names は pool.rs の名前とサブタイプの表
pub(crate) struct GameCards { /* デッキの定義（並べて重複なし）、席ごとのデッキの枚数 */ }
impl GameCards { pub(crate) fn from_decks(decks: &[Vec<DefId>]) -> GameCards; pub(crate) fn contains(&self, def: DefId) -> bool; pub(crate) fn deck_size(&self, seat: PlayerId) -> usize }

// kiln_parity::cards
pub const LANDS: [(&str, &str); 6];   // F10 の名前とタイプ行
pub struct CardSets { pub old: Arc<kiln_engine::CardPool>, pub new: Arc<kiln_core::CardPool> }
pub fn new_land_inputs() -> Vec<kiln_core::CardInput>;   // Test Wastes の能力は kiln_engine::card::tap_for(ManaType::Colorless)
pub fn land_sets() -> Result<CardSets, String>;          // old = CardPool::test_set()。DefId 0〜5 の名前が両方で LANDS と同じでなければ Err
```

`lower` の E1 の規則（ほかはすべて `Unsupported`）：

| 入力 | 結果 |
| --- | --- |
| 面が1つで `Layout::Normal` でない | reason に `only single-face cards before plan E3` |
| タイプ行に Land がない | reason に `only lands before plan E2` |
| 印刷された能力 i が、コスト `[CostPart::Tap]`、対象なし、効果 `AddMana { mana: ManaSpec::Fixed(記号1つ), spend_only_on: None, uncounterable: false, to: None }`、`timing: Any`、`once_per_turn: false`、条件・領域・コスト減少なし | `ManaAbilityDef { slot: Printed(i), bags: [その1マナ], tap_only: true }` |
| それ以外の印刷された能力 | reason に `ability {i}: only "{T}: Add one mana" before plan E3` |
| 基本土地タイプ（`TypeLine::basic_land_types()` の順） | 印刷された能力の後に `ManaAbilityDef { slot: Engine(BasicLandMana(その色)), bags: [その色の1マナ], tap_only: true }`（CR 305.6） |
| プールの中で名前が重なる | reason に `duplicate card name` |

- [x] **Step 1: 落ちるテストを書く**

`crates/kiln-core/tests/cards.rs`（`land(name, type_line, abilities) -> CardInput` と、`kiln_engine::card::tap_for` と同じ形の `tap_for(symbol) -> ir::Ability` をこのファイルに置く）：

```rust
#[test]
fn basic_land_gets_its_intrinsic_mana_ability() {
    let pool = pool(&[land("Test Forest", "Basic Land — Forest", vec![])]);
    let face = pool.get(DefId(0)).front();
    assert!(face.is_land());
    let m = face.mana_abilities();
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].slot, AbilitySlot::Engine(EngineAbility::BasicLandMana(ManaType::Green)));
    assert_eq!(m[0].bags.as_slice(), &[[0, 0, 0, 0, 1, 0]]);
    assert!(m[0].tap_only);
}

#[test]
fn printed_mana_abilities_come_before_intrinsic_ones() {
    let pool = pool(&[land("Test Dual", "Land — Forest Island", vec![tap_for("{C}")])]);
    let slots: Vec<AbilitySlot> = pool.get(DefId(0)).front().mana_abilities().iter().map(|m| m.slot).collect();
    assert_eq!(slots, vec![
        AbilitySlot::Printed(0),
        AbilitySlot::Engine(EngineAbility::BasicLandMana(ManaType::Blue)),
        AbilitySlot::Engine(EngineAbility::BasicLandMana(ManaType::Green)),
    ]);
}

#[test]
fn non_lands_and_other_abilities_are_unsupported_naming_the_plan() {
    let bear = CardInput { faces: vec![FaceInput { type_line: "Creature — Bear".parse().unwrap_or_default(), ..face("Test Bear") }], ..input() };
    let err = CardPool::from_inputs(&[bear]).err().map(|e| e.to_string()).unwrap_or_default();
    assert!(err.contains("Test Bear") && err.contains("only lands"), "{err}");
    let flying = land("Test Sky Land", "Land", vec![ir::Ability::Keyword(ir::Keyword::Flying)]);
    let err = CardPool::from_inputs(&[flying]).err().map(|e| e.to_string()).unwrap_or_default();
    assert!(err.contains("ability 0"), "{err}");
}

#[test]
fn pool_ids_follow_input_order_and_names_resolve() {
    let pool = pool(&[land("Test Plains", "Basic Land — Plains", vec![]), land("Test Island", "Basic Land — Island", vec![])]);
    assert_eq!(pool.by_name("Test Island"), Some(DefId(1)));
    assert_eq!(pool.card_name(DefId(1)), "Test Island");
    assert_eq!(pool.name(pool.get(DefId(0)).front().name()), "Test Plains");
    assert_eq!(pool.len(), 2);
}

#[test]
fn duplicate_names_are_rejected() {
    let p = land("Test Plains", "Basic Land — Plains", vec![]);
    let err = CardPool::from_inputs(&[p.clone(), p]).err().map(|e| e.reason).unwrap_or_default();
    assert!(err.contains("duplicate card name"));
}
```

`crates/kiln-parity/tests/cards.rs`：

```rust
#[test]
fn land_sets_share_ids_names_and_mana() {
    let sets = land_sets().unwrap_or_else(|e| panic!("{e}"));
    for (i, (name, _)) in LANDS.iter().enumerate() {
        let i = u32::try_from(i).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(sets.old.by_name(name), Some(kiln_engine::DefId(i)));
        assert_eq!(sets.new.by_name(name), Some(kiln_core::DefId(i)));
        let old: Vec<(Vec<[u8; 6]>, bool)> = sets.old.get(kiln_engine::DefId(i)).mana_abilities.iter()
            .map(|m| (m.bags.to_vec(), m.tap_only)).collect();
        let new: Vec<(Vec<[u8; 6]>, bool)> = sets.new.get(kiln_core::DefId(i)).front().mana_abilities().iter()
            .map(|m| (m.bags.to_vec(), m.tap_only)).collect();
        assert_eq!(old, new, "{name}");
    }
}
```

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p kiln-core --test cards`、`cargo test -p kiln-parity --test cards`
Expected: FAIL（型がない）

- [x] **Step 3: 定義、`lower`、`CardPool::from_inputs`、`GameCards`、`kiln_parity::cards` を実装する**

`FaceDef` はタイプをビット集合、サブタイプを `Names` の整数の ID で持ち、名前は `NameId` で持つ（設計 §5.3）。実行中に文字列を比べない。`testing.rs` には `pub(crate) fn lands() -> Arc<CardPool>`（F10 の6つ、同じ順）を置く。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p kiln-core -p kiln-parity`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add crates/kiln-core crates/kiln-parity
git commit -m "kiln-core: card inputs, a lands-only lower, the card pool and the game's card set"
```

---

### Task 3: 状態の部品、Runtime、版の付いたハッシュ

**Files:**
- Create: `crates/kiln-core/src/options.rs`、`crates/kiln-core/src/state/{mod.rs, objects.rs, zones.rs, stack.rs, turn.rs, players.rs, continuous.rs, triggers.rs, commander.rs, procedure.rs}`、`crates/kiln-core/src/runtime.rs`、`crates/kiln-core/src/events.rs`、`crates/kiln-core/src/game.rs`
- Modify: `crates/kiln-core/src/lib.rs`
- Test: 各ファイルの `#[cfg(test)] mod tests`

**Interfaces:**
- Consumes: Task 1 の ID、`GameRng`、`stable_hash`。Task 2 の `CardPool`、`GameCards`、`ManaBag`。
- Produces（すべての状態の型は `Debug, Clone, PartialEq, Eq, Hash`。公開の値の型は `Serialize, Deserialize` も）：

```rust
// options.rs
pub struct GameRules { pub starting_life: i64, pub starting_hand_size: u32, pub max_hand_size: u32 }
// Default は 20 / 7 / 7（CR 103.4、103.5、402.2）。GameRules::commander() は 40 / 7 / 7（CR 103.4c）
pub struct GameLimits { pub max_turns: Option<u32>, pub max_turns_per_player: Option<u32>, pub max_decisions: Option<u64> } // Default：すべて None
pub struct GameOptions { pub log_events: bool, pub limits: GameLimits }                                                      // Default：false、すべて None
pub struct GameSetup { pub rules: GameRules, pub options: GameOptions, pub decks: Vec<Vec<DefId>>, pub seed: u64, pub first_player: Option<PlayerId> }
pub enum SetupError { TooFewPlayers(usize), TooManyPlayers(usize), UnknownDef { seat: usize, def: DefId }, BadFirstPlayer(PlayerId) } // thiserror

// state/zones.rs
pub enum ZoneId { Library(PlayerId), Hand(PlayerId), Graveyard(PlayerId), Battlefield, Stack, Exile, Command }
impl ZoneId { pub fn is_public(self) -> bool }          // CR 400.2：Library と Hand 以外
pub(crate) enum Place { Top, Bottom }                   // Top は並びの最後
pub(crate) struct Zones;  // insert(ObjectId, ZoneId, Place)、remove(ObjectId) -> Option<ZoneId>、list(ZoneId) -> &[ObjectId]、
                          // zone_of(ObjectId) -> Option<ZoneId>、shuffle_library(PlayerId, &mut GameRng)
// state/objects.rs
pub struct Knowledge { pub identity: PlayerSet, pub position: PlayerSet }   // Default は両方空
pub struct FaceState { pub face: u8, pub face_down: bool }                  // Default は第1面が表
pub struct GameObject { /* 非公開 */ }
impl GameObject { pub fn card(&self) -> DefId; pub fn owner(&self) -> PlayerId; pub fn controller(&self) -> PlayerId;
                  pub fn tapped(&self) -> bool; pub fn timestamp(&self) -> u64; pub fn face(&self) -> FaceState; pub fn knowledge(&self) -> Knowledge }
pub(crate) struct Objects; // alloc(GameObject) -> ObjectId、free(ObjectId) -> Option<GameObject>、get、get_mut、iter()（枠の順）
                           // GameObject の pub(crate)：new(card, owner, controller, timestamp, knowledge)、set_tapped(bool)、set_knowledge(Knowledge)
// state/turn.rs
pub enum Step { Untap, Upkeep, Draw, PrecombatMain, BeginCombat, DeclareAttackers, DeclareBlockers,
                FirstStrikeDamage, CombatDamage, EndCombat, PostcombatMain, End, Cleanup }    // fn is_main(self) -> bool
pub struct TurnState { /* 非公開 */ }
impl TurnState { pub fn number(&self) -> u32; pub fn id(&self) -> TurnId; pub fn active(&self) -> PlayerId;
                 pub fn starting_player(&self) -> PlayerId; pub fn step(&self) -> Step;
                 pub fn priority(&self) -> Option<PlayerId>; pub fn own_turns(&self, p: PlayerId) -> u32 }
// pub(crate)：set_starting(PlayerId)、begin(next: PlayerId)（number+1、active、Untap、優先権なし、パス 0、own_turns[next]+1）、
// set_step(Step)、set_priority(Option<PlayerId>)、passes() -> u32、add_pass()、reset_passes()、
// next_turn_owner(&mut self, in_game: impl Fn(PlayerId) -> bool) -> Option<PlayerId>、push_extra_turn(PlayerId)
// state/players.rs
pub enum LossReason { ZeroLife, DrewFromEmptyLibrary, Poison, CommanderDamage, Conceded, Effect }
pub enum PlayerStatus { Playing, Lost(LossReason), Won }
pub struct ManaPool(pub [u32; 6]);
pub struct PlayerState { /* 非公開 */ }
impl PlayerState { pub fn life(&self) -> i64; pub fn status(&self) -> PlayerStatus; pub fn in_game(&self) -> bool;
                   pub fn mana_pool(&self) -> ManaPool; pub fn lands_played(&self) -> u32; pub fn mulligans(&self) -> u32; pub fn kept(&self) -> bool }
pub struct Elimination { pub player: PlayerId, pub reason: LossReason, pub turn: u32, pub own_turn: u32, pub group: u32 }
pub(crate) struct Players; // get(p)、get_mut(p)、seats()、eliminations()、record(&[(PlayerId, LossReason)], turn, own_turn: impl Fn(PlayerId) -> u32)
                           // （組の番号を1つ使い、席の順に記録する）。PlayerState の pub(crate)：set_status、add_mana(ManaBag)、empty_pool、
                           // play_land、reset_lands、flag_empty_draw、clear_empty_draw、drew_from_empty、add_mulligan、keep
// state/procedure.rs
pub enum DrawReason { AllLost, Loop }                   // CR 104.4a、104.4b
pub enum AbortReason { TurnLimit, OwnTurnLimit, DecisionLimit }
pub enum GameResult { Win { winner: PlayerId, turn: u32 }, Draw { reason: DrawReason, turn: u32 }, Aborted { reason: AbortReason, turn: u32 } }
pub(crate) struct Procedure;  // E1 のこのタスクでは result と rng。Task 5 が tasks、pending、next_decision を足す
// state/stack.rs、continuous.rs、triggers.rs、commander.rs
pub(crate) struct Stack;       // items: Vec<StackItem { object, controller }>（E1 ではいつも空）、is_empty()
pub(crate) struct Continuous;  // next_timestamp(&mut self) -> u64（CR 613.7d）
pub(crate) struct Triggers;    // 項目なし（E4）
pub(crate) struct Commanders;  // 項目なし（E4）
// 部品の空の状態：Objects::default()、Zones::new(seats)、TurnState::new(seats)（ターン 0、Untap）、Players::new(seats, starting_life)
// state/mod.rs
pub struct GameState { rules, objects, zones, stack, turn, players, continuous, triggers, commander, procedure } // 項目は非公開
impl GameState {
    pub(crate) fn new(rules: GameRules, seats: usize, rng: GameRng) -> GameState; // 唯一のコンストラクタ
    pub fn rules(&self) -> &GameRules; pub fn player_count(&self) -> usize; pub fn player(&self, p: PlayerId) -> &PlayerState;
    pub fn turn(&self) -> &TurnState; pub fn zone(&self, z: ZoneId) -> &[ObjectId]; pub fn zone_of(&self, id: ObjectId) -> Option<ZoneId>;
    pub fn object(&self, id: ObjectId) -> Option<&GameObject>; pub fn result(&self) -> Option<&GameResult>; pub fn eliminations(&self) -> &[Elimination];
}
// events.rs
pub enum Event { GameStarted { starting_player }, Mulligan { player, count }, Kept { player, hand_size }, TurnBegan { number, active, own_turn },
                 StepBegan { step }, ZoneChange { card, owner, from, to, old, new }, Drew { player, object }, Shuffled { player },
                 LandPlayed { player, object }, Tapped { object }, Untapped { object }, ManaAdded { player, mana: ManaBag },
                 PlayerLost { player, reason }, PlayerLeft { player }, GameOver }
// runtime.rs
pub(crate) struct Runtime { pool: Arc<CardPool>, cards: GameCards, caches: Caches /* E1 では空 */, events: Option<Vec<Event>>, options: GameOptions, decisions_applied: u64 }
// game.rs
pub struct Game { state: GameState, rt: Runtime }
impl Game { pub fn state(&self) -> &GameState; pub fn state_hash(&self) -> u64; pub fn pool(&self) -> &CardPool }
// state_hash = stable_hash(&(STATE_HASH_VERSION, &self.state))
```

- [x] **Step 1: 落ちるテストを書く**

```rust
#[test] // objects.rs（CR 400.7）
fn freed_slot_is_reused_with_a_new_generation() {
    let mut a = Objects::default();
    let x = a.alloc(obj());
    assert!(a.free(x).is_some());
    let y = a.alloc(obj());
    assert_eq!(x.index, y.index);
    assert_ne!(x, y);
    assert!(a.get(x).is_none() && a.free(x).is_none());
}

#[test] // zones.rs
fn zone_of_follows_insert_and_remove() {
    let mut z = Zones::new(2);
    let (a, b, c) = (id(0), id(1), id(2));
    z.insert(a, ZoneId::Hand(P1), Place::Top);
    z.insert(b, ZoneId::Hand(P1), Place::Top);
    z.insert(c, ZoneId::Hand(P1), Place::Bottom);
    assert_eq!(z.list(ZoneId::Hand(P1)), &[c, a, b]);
    assert_eq!(z.remove(a), Some(ZoneId::Hand(P1)));
    assert_eq!(z.zone_of(a), None);
    assert_eq!(z.zone_of(b), Some(ZoneId::Hand(P1)));
    assert_eq!(z.list(ZoneId::Hand(P1)), &[c, b]);
}

#[test] // turn.rs（CR 800.4k）
fn regular_turns_skip_players_who_left() {
    let mut t = TurnState::new(3);
    t.set_starting(P1);
    assert_eq!(t.next_turn_owner(|_| true), Some(P1));
    t.begin(P1);
    assert_eq!(t.next_turn_owner(|p| p != P2), Some(P3));
}

#[test] // turn.rs（CR 500.7）
fn extra_turns_are_last_in_first_out_then_regular_order_resumes() {
    let mut t = TurnState::new(4);
    t.set_starting(P1);
    assert_eq!(t.next_turn_owner(|_| true), Some(P1));
    t.begin(P1);
    t.push_extra_turn(P3);
    t.push_extra_turn(P2);
    let mut order = Vec::new();
    for _ in 0..3 { let p = t.next_turn_owner(|_| true).unwrap_or(P4); order.push(p); t.begin(p); }
    assert_eq!(order, vec![P2, P3, P2]);  // 2つの追加ターンの後、P1 の次の通常のターン
}

#[test] // turn.rs
fn own_turns_count_started_turns() {
    let mut t = TurnState::new(2);
    for p in [P1, P2, P1] { t.begin(p); }
    assert_eq!((t.own_turns(P1), t.own_turns(P2), t.number(), t.id()), (2, 1, 3, TurnId(3)));
}

#[test] // players.rs
fn losses_in_one_call_share_a_group() {
    let mut ps = Players::new(3, 20);
    ps.record(&[(P2, LossReason::DrewFromEmptyLibrary), (P3, LossReason::DrewFromEmptyLibrary)], 4, |_| 1);
    ps.record(&[(P1, LossReason::Conceded)], 5, |_| 2);
    let g: Vec<(PlayerId, u32)> = ps.eliminations().iter().map(|e| (e.player, e.group)).collect();
    assert_eq!(g, vec![(P2, 0), (P3, 0), (P1, 1)]);
}

#[test] // state/mod.rs
fn hash_covers_every_subsystem_but_not_the_runtime() {
    // 新しい GameState（GameRules::default()、3席、GameRng::new(1)）から、部品ごとに1つ、部品の API で変える：
    // players のライフ、objects の alloc、zones の insert、turn の begin、continuous の next_timestamp、
    // procedure の rng の next_u64 と結果。そのたびに state_hash が前と違う。
    // Runtime の options と decisions_applied を変えても state_hash は変わらない。
    // game.state_hash() == stable_hash(&(STATE_HASH_VERSION, game.state()))
}
```

（`P1`〜`P4` は `PlayerId(0)`〜`PlayerId(3)`。最後のテストは `crate::testing::lands()` で `Game` を crate の中で組み立てる。）

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p kiln-core`
Expected: FAIL（型がない）

- [x] **Step 3: 部品、`GameState::new`、`Runtime`、`Game` の骨組み、`Event` を実装する**

`TurnState::next_turn_owner`：追加ターンの列（後入れ先出し）から、試合にいる人を取り出す（去った人は捨てる）。列が空なら、通常のターンの持ち主がまだいなければ開始プレイヤーから、いれば最後の通常のターンの持ち主の次から、席の順に最初の試合にいる人を返し、それを通常のターンの持ち主として覚える。誰もいなければ `None`。古いエンジンとは、列が空で開始プレイヤーが試合にいる限り同じ人を返す（違いは KD-1 だけ）。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p kiln-core`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add crates/kiln-core
git commit -m "kiln-core: state subsystems with owned data, the runtime, and a derived versioned state hash"
```

---

### Task 4: 準備（ライブラリ）と、領域の移動の流れと知識

**Files:**
- Create: `crates/kiln-core/src/procs/{mod.rs, setup.rs, zone_move.rs}`
- Modify: `crates/kiln-core/src/lib.rs`、`crates/kiln-core/src/game.rs`
- Test: `crates/kiln-core/src/procs/setup.rs` と `zone_move.rs` の `#[cfg(test)] mod tests`

**Interfaces:**
- Consumes: Task 3 の部品の API、`GameState::new`。
- Produces（すべて `pub(crate)`）：

```rust
impl Game {
    /// F2 の確かめと、F1 の乱数の1と2。タスクは積まない（Task 5 の Game::new が積んで回す）。
    pub(crate) fn setup(pool: Arc<CardPool>, setup: &GameSetup) -> Result<Game, SetupError>;
    /// 領域の移動の唯一の流れ（CR 400.7：新しい ID を返す）。controller は戦場へ入るときだけ使う（None ならオーナー）。
    pub(crate) fn move_object(&mut self, id: ObjectId, to: ZoneId, place: Place, controller: Option<PlayerId>) -> Option<ObjectId>;
    /// CR 121.1：一番上を手札の最後へ。空なら drew_from_empty を立てて None（CR 121.4）。
    pub(crate) fn draw(&mut self, p: PlayerId) -> Option<ObjectId>;
    /// CR 701.24a：GameRng::shuffle で並べ替え、そのライブラリのオブジェクトの知識を両方とも空にする。
    pub(crate) fn shuffle_library(&mut self, p: PlayerId);
    pub(crate) fn log(&mut self, e: Event);   // options.log_events のときだけ記録
}
```

`move_object` の流れ（この順。E2 以降の置換効果、最後の情報、誘発は、この関数の決まった場所に足す）：オブジェクトを読む（なければ `None`）→ `Zones::remove` → `Objects::free` → 新しいコントローラー（戦場へは引数かオーナー、ほかはオーナー）→ 知識（下の表）→ `Objects::alloc`（アンタップ、`Continuous::next_timestamp()`、`FaceState::default()`）→ `Zones::insert(new, to, place)` → `Event::ZoneChange`。

知識の規則（`all` は席全部の集合）：

| 移動 | `identity` | `position` |
| --- | --- | --- |
| 準備でライブラリに入る | 空 | 空 |
| 公開領域から、または公開領域へ（土地のプレイ CR 305.1、捨てる CR 701.9a） | `all` | ライブラリへなら `all`、ほかは空 |
| 非公開から非公開へ：ライブラリ → 手札（引く） | 前の `identity` に手札の持ち主を足す | 空 |
| 非公開から非公開へ：手札 → ライブラリ（マリガンで戻す、下に置く CR 103.5） | 前の `identity` | 移動の後の `identity` |
| 切り直す（CR 701.24a） | そのライブラリの全オブジェクトで空 | 空 |

- [x] **Step 1: 落ちるテストを書く**

```rust
#[test] // setup.rs（F1 の1と2）
fn setup_draws_the_first_player_then_shuffles_each_seat_in_order() {
    let decks = vec![mixed(12), mixed(9)];
    let g = Game::setup(lands(), &setup(decks.clone(), None)).unwrap_or_else(|e| panic!("{e}"));
    let mut rng = GameRng::new(7);
    let first = rng.index(2);
    let (mut d0, mut d1) = (decks[0].clone(), decks[1].clone());
    rng.shuffle(&mut d0);
    rng.shuffle(&mut d1);
    assert_eq!(g.state().turn().starting_player(), PlayerId(u8::try_from(first).unwrap_or(9)));
    assert_eq!(cards_in(&g, ZoneId::Library(P1)), d0);
    assert_eq!(cards_in(&g, ZoneId::Library(P2)), d1);
    assert!(g.state().zone(ZoneId::Library(P1)).iter().all(|id| knowledge(&g, *id) == Knowledge::default()));
}

#[test] // setup.rs
fn fixed_first_player_takes_no_random_draw() {
    // first_player: Some(P2) → starting_player が P2。乱数の位置は、2つのデッキの shuffle だけを
    // 同じ種の GameRng で行ったときの draws() と同じ
}

#[test] // setup.rs（F2）
fn setup_errors() {
    assert_eq!(err(vec![mixed(5)], None), SetupError::TooFewPlayers(1));
    assert_eq!(err(vec![mixed(5); 9], None), SetupError::TooManyPlayers(9));
    assert_eq!(err(vec![mixed(5), vec![DefId(99)]], None), SetupError::UnknownDef { seat: 1, def: DefId(99) });
    assert_eq!(err(vec![mixed(5), mixed(5)], Some(PlayerId(5))), SetupError::BadFirstPlayer(PlayerId(5)));
}

#[test] // zone_move.rs（CR 121.1、400.7）
fn draw_moves_the_top_card_and_tells_only_its_owner() {
    let mut g = two_player_game();
    let top = *g.state().zone(ZoneId::Library(P1)).last().unwrap_or_else(|| panic!("empty"));
    let card = g.state().object(top).map(GameObject::card);
    let new = g.draw(P1).unwrap_or_else(|| panic!("no card"));
    assert_ne!(new, top);
    assert_eq!(g.state().zone_of(new), Some(ZoneId::Hand(P1)));
    assert_eq!(g.state().object(new).map(GameObject::card), card);
    assert_eq!(knowledge(&g, new), Knowledge { identity: PlayerSet::empty().with(P1), position: PlayerSet::empty() });
}

#[test] // zone_move.rs（CR 121.4）
fn drawing_from_an_empty_library_flags_the_player() {
    // デッキ1枚：1回目は Some、2回目は None で drew_from_empty が立ち、手札は1枚のまま
}

#[test] // zone_move.rs
fn public_moves_tell_everyone() {
    // 手札の1枚を Battlefield へ（controller Some(P1)）：identity == PlayerSet::all(2)、controller P1、アンタップ。
    // もう1枚を Graveyard(P1) の Top へ：identity == all、position 空
}

#[test] // zone_move.rs（CR 103.5）
fn a_card_put_on_the_bottom_is_known_to_those_who_knew_it() {
    // 引いた1枚を Library(P1) の Bottom へ：zone(Library(P1))[0] がそれで、identity == position == {P1}
}

#[test] // zone_move.rs（CR 701.24a）
fn shuffling_forgets_identity_and_position() {
    // 上の後で shuffle_library(P1)：Library(P1) のどのオブジェクトも Knowledge::default()。
    // 乱数の draws() は少なくともライブラリの枚数 - 1 だけ進む
}

#[test] // zone_move.rs（CR 613.7d）
fn each_move_takes_a_later_timestamp() {
    // 3回動かしたオブジェクトのタイムスタンプが、動かした順に大きくなる
}
```

（このタスクで `crate::testing` に `setup(decks, first) -> GameSetup`（`GameRules::default()`、`log_events: true`、上限なし、種 7）と `mixed(n) -> Vec<DefId>`（`DefId(i % 6)` の並び）を足す。`cards_in`、`knowledge`、`err`、`two_player_game` はテストの中の小さな関数。）

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p kiln-core procs::`
Expected: FAIL

- [x] **Step 3: `Game::setup`、`move_object`、`draw`、`shuffle_library`、`log` を実装する**

`Game::setup` は `GameState::new` を1回呼び、席の順に F1 の2のとおり並べたデッキの順でオブジェクトを作り、`Zones::insert(id, Library(seat), Place::Top)` で積む。開始プレイヤーを `TurnState::set_starting` で覚え、`Runtime` に `GameCards::from_decks` を入れ、`Event::GameStarted` を記録する。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p kiln-core`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add crates/kiln-core
git commit -m "kiln-core: setup builds libraries; one zone-change pipeline with per-object knowledge"
```

---

### Task 5: タスクのスタック、判断と表示、最初の手札、ターンとステップ、優先権（パス）

**Files:**
- Create: `crates/kiln-core/src/{engine.rs, decision.rs, label.rs, view.rs}`、`crates/kiln-core/src/procs/{turn.rs, priority.rs}`
- Modify: `crates/kiln-core/src/{game.rs, lib.rs}`、`crates/kiln-core/src/procs/setup.rs`（最初の手札のタスク）、`crates/kiln-core/src/state/procedure.rs`（`tasks`、`pending`、`next_decision`）
- Create: `crates/kiln-core/tests/common/mod.rs`、`crates/kiln-core/tests/turns.rs`
- Create: `crates/kiln-parity/src/decks.rs`、`crates/kiln-parity/tests/opening.rs`

**Interfaces:**
- Consumes: Task 4 の `setup`、`draw`、`log`。
- Produces:

```rust
pub struct Choice { pub decision: DecisionId, pub option: u32 }
pub enum Action { Pass, PlayLand(ObjectId), ActivateMana { source: ObjectId, ability: u8 } } // ability はその物のマナ能力の番号
pub enum DecisionKind {
    Mulligan { mulligans_taken: u32 },
    BottomCard { remaining: u32, cards: Vec<ObjectId> },
    Priority { actions: Vec<Action> },
    Discard { remaining: u32, cards: Vec<ObjectId> },
}
impl DecisionKind { pub fn tag(&self) -> &'static str }  // "Mulligan" | "BottomCard" | "Priority" | "Discard"（古い変種名と同じ）
pub struct PendingDecision { pub id: DecisionId, pub player: PlayerId, pub kind: DecisionKind, pub cr: kiln_types::CrRef }
impl PendingDecision { pub fn option_count(&self) -> usize; pub fn has_decline(&self) -> bool } // Mulligan は 2。断るのは Mulligan と Priority の 0 番
pub enum ChoiceError { NoDecision, WrongDecision { expected: DecisionId, got: DecisionId }, OutOfRange { decision: DecisionId, option: u32, count: usize } }
pub struct PlayerView<'g> { /* game と me */ }
impl<'g> PlayerView<'g> { pub fn me(&self) -> PlayerId; pub fn pending(&self) -> Option<&'g PendingDecision> } // 決める人が me のときだけ
impl Game {
    pub fn new(pool: Arc<CardPool>, setup: &GameSetup) -> Result<Game, SetupError>; // setup → タスクを積む → 最初の判断まで回す
    pub fn pending(&self) -> Option<&PendingDecision>;
    pub fn decider(&self) -> Option<PlayerId>;
    pub fn apply(&mut self, choice: Choice) -> Result<(), ChoiceError>;
    pub fn apply_option(&mut self, option: u32) -> Result<(), ChoiceError>;
    pub fn result(&self) -> Option<&GameResult>;
    pub fn decisions_applied(&self) -> u64;
    pub fn option_label(&self, i: usize) -> Option<String>;
    pub fn option_labels(&self) -> Vec<String>;
    pub fn events(&self) -> &[Event];                       // 記録していなければ空
    pub fn view(&self, me: PlayerId) -> PlayerView<'_>;
    /// 判断を回す1つの関数（設計 §5.8）。選択肢が1つなら決める関数を呼ばずに 0 を選ぶ。
    pub fn drive<F>(&mut self, decide: F) -> Result<(), ChoiceError> where F: FnMut(&PlayerView<'_>, &PendingDecision) -> u32;
}
pub(crate) enum Task { OpeningHands, BeginTurn, BeginStep, EndStep, Priority { checked: bool } } // Task 6、7 が足す
impl Game { pub(crate) fn run(&mut self); pub(crate) fn decide(&mut self, player: PlayerId, kind: DecisionKind, cr: CrRef);
            pub(crate) fn end_game(&mut self, result: GameResult); pub(crate) fn turn_order_from(&self, from: PlayerId) -> SmallVec<[PlayerId; 8]>;
            pub(crate) fn next_in_game(&self, p: PlayerId) -> PlayerId }
// kiln_parity::decks
pub fn land_deck(game_seed: u64, seat: usize, size: usize) -> Vec<u32>; // GameRng::new(splitmix64(game_seed ^ (0xDEC0_0000 + seat)))、1枚ごとに index(6)
```

- `Game::new`：`setup` の後、`BeginTurn`、`OpeningHands` の順に積み（`OpeningHands` が先に動く）、`run`。Task 7 がこの間に `MulliganRound` を入れる。
- `apply`：F の順で確かめ（判断がない → `NoDecision`、ID が違う → `WrongDecision`、番号が範囲外 → `OutOfRange`）、どれかなら状態を変えずに返す。保留中の判断を取り出し、一番上のタスク（判断を出したタスクがいつも一番上にある）を取り出して、その手続きの答えの関数へ渡し、`run`、`decisions_applied += 1`。
- `decide`：`DecisionId(next_decision)` を付けて `next_decision += 1`。
- 手続き：`OpeningHands` は F2、`BeginTurn` / `BeginStep` / `EndStep` は F4（Cleanup のステップは、このタスクではすぐステップの終わり。Task 6 が置き換える）、`Priority` は F5 のうち状態起因処理を除いたもの（Task 6 が足す）と、選択肢 `[Pass]` だけ（Task 8 が足す）。ターンの始まりの全体の上限は `end_game(GameResult::Aborted { reason: AbortReason::TurnLimit, turn: number })`。最初のターンの持ち主は `TurnState::next_turn_owner`（KD-1）。
- 表示（`label.rs`）は F9 の4つ。名前は `CardPool::name(face.name())`。面は `pub(crate) fn printed_face(&self, id: ObjectId) -> Option<&FaceDef>`（`FaceState` の面を返す1つの関数、設計 §5.7）から取る。

- [x] **Step 1: テストの道具と落ちるテストを書く**

`crates/kiln-core/tests/common/mod.rs`：`P1`〜`P5`、`PLAINS`〜`WASTES`（`DefId(0)`〜`DefId(5)`）、`lands() -> Arc<CardPool>`（F10 の6つ）、`same(card, n)`、`mixed(n)`、`setup(decks, first, limits) -> GameSetup`（`GameRules::default()`、`log_events: true`、種 7）、`new_game(&GameSetup) -> Game`、`passive(&mut Game)`（`drive(|_, _| 0)`）、`until(&mut Game, stop: impl Fn(&Game) -> bool)`（止まる条件か試合の終わりまで 0 を選ぶ）、`labels(&Game) -> Vec<String>`、`hand_names(&Game, PlayerId) -> Vec<String>`、`priority_in(step, turn) -> impl Fn(&Game) -> bool`。

`crates/kiln-core/tests/turns.rs`：

```rust
#[test]
fn first_priority_is_the_starting_players_upkeep() {
    let mut g = new_game(&setup(vec![mixed(40), mixed(40), mixed(40)], Some(P2), GameLimits::default()));
    until(&mut g, |g| g.pending().is_some_and(|d| d.kind.tag() == "Priority"));
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    assert_eq!((d.player, g.state().turn().number(), g.state().turn().step()), (P2, 1, Step::Upkeep));
    assert_eq!(d.cr.to_string(), "117.1");
    assert_eq!(labels(&g), vec!["Pass"]);
}

#[test]
fn opening_hands_are_drawn_in_turn_order_from_the_starting_player() {
    let g = new_game(&setup(vec![mixed(40), mixed(40), mixed(40)], Some(P2), GameLimits::default()));
    let drawers: Vec<PlayerId> = g.events().iter().filter_map(|e| match e { Event::Drew { player, .. } => Some(*player), _ => None }).collect();
    assert_eq!(drawers, [vec![P2; 7], vec![P3; 7], vec![P1; 7]].concat());
}

#[test]
fn every_step_but_untap_and_cleanup_gives_priority() {
    let mut g = new_game(&setup(vec![mixed(40), mixed(40)], Some(P1), GameLimits { max_turns: Some(1), ..GameLimits::default() }));
    passive(&mut g);
    let steps: Vec<Step> = g.events().iter().filter_map(|e| match e { Event::StepBegan { step } => Some(*step), _ => None }).collect();
    assert_eq!(steps, vec![Step::Untap, Step::Upkeep, Step::Draw, Step::PrecombatMain, Step::BeginCombat,
                           Step::DeclareAttackers, Step::EndCombat, Step::PostcombatMain, Step::End, Step::Cleanup]);
}

#[test]
fn every_player_passing_in_succession_ends_the_step() {
    let mut g = new_game(&setup(vec![mixed(40), mixed(40), mixed(40)], Some(P1), GameLimits::default()));
    let mut seen = Vec::new();
    while seen.len() < 4 {
        if let Some(d) = g.pending().filter(|d| d.kind.tag() == "Priority") { seen.push((d.player, g.state().turn().step())); }
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    }
    assert_eq!(seen, vec![(P1, Step::Upkeep), (P2, Step::Upkeep), (P3, Step::Upkeep), (P1, Step::Draw)]);
}

#[test]
fn only_the_two_player_starting_player_skips_the_first_draw() {
    // 2人（開始 P1）：ターン1の Draw ステップの最初の優先権で P1 の手札は 7（CR 103.8a）。
    // 3人（開始 P1）：同じ時点で 8（CR 103.8c）
}

#[test]
fn turn_limit_ends_before_the_next_turn() {
    for (limit, turn) in [(0, 0), (3, 3)] {
        let mut g = new_game(&setup(vec![mixed(60), mixed(60)], None, GameLimits { max_turns: Some(limit), ..GameLimits::default() }));
        passive(&mut g);
        assert_eq!(g.result(), Some(&GameResult::Aborted { reason: AbortReason::TurnLimit, turn }));
    }
}

#[test]
fn apply_rejects_bad_choices_without_changing_the_game() {
    let mut g = new_game(&setup(vec![mixed(40), mixed(40)], None, GameLimits { max_turns: Some(1), ..GameLimits::default() }));
    let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
    let h = g.state_hash();
    assert_eq!(g.apply(Choice { decision: DecisionId(d.id.0 + 1), option: 0 }),
               Err(ChoiceError::WrongDecision { expected: d.id, got: DecisionId(d.id.0 + 1) }));
    let n = d.option_count();
    assert_eq!(g.apply_option(99), Err(ChoiceError::OutOfRange { decision: d.id, option: 99, count: n }));
    assert_eq!(g.state_hash(), h);
    passive(&mut g);
    let h = g.state_hash();
    assert_eq!(g.apply_option(0), Err(ChoiceError::NoDecision));
    assert_eq!(g.state_hash(), h);
}
```

`crates/kiln-parity/tests/opening.rs`：

```rust
#[test]
fn starting_player_libraries_and_opening_hands_match_old_engine() {
    // players 2..=5、seed 0..40、デッキは land_deck(seed, seat, 40)。
    // 古いエンジン（GameRules { starting_life: 20, starting_hand_size: 7, max_hand_size: 7, turn_limit: Some(10), log_events: false }、
    // first_player: None、commanders: []）と新しいコア（同じ規則、limits.max_turns: Some(10)）を Game::new で作り、
    // starting_player の席、各席の手札の名前の並び、ライブラリの名前の並び（下から）が同じ。
}
```

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p kiln-core --test turns`、`cargo test -p kiln-parity --test opening`
Expected: FAIL

- [x] **Step 3: タスクのスタック、判断、表示、手続き、`drive`、最小の `PlayerView`、`land_deck` を実装する**

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p kiln-core -p kiln-parity`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add crates/kiln-core crates/kiln-parity
git commit -m "kiln-core: task stack, decision form and labels, opening hands, turns and steps, passing priority"
```

---

### Task 6: クリンナップで捨てる、引けない負け、脱落、試合の終わり

**Files:**
- Create: `crates/kiln-core/src/procs/{cleanup.rs, sba.rs, ending.rs}`、`crates/kiln-core/tests/endings.rs`
- Modify: `crates/kiln-core/src/engine.rs`（`Task::Cleanup`、`Task::Sba`）、`crates/kiln-core/src/procs/{turn.rs, priority.rs}`、`crates/kiln-core/src/label.rs`（Discard）、`crates/kiln-core/src/game.rs`

**Interfaces:**
- Consumes: Task 5 の `decide`、`end_game`、`next_in_game`、`move_object`。
- Produces:

```rust
impl Game { pub fn eliminations(&self) -> &[Elimination] }
impl Game {
    pub(crate) fn players_lose(&mut self, losers: &[(PlayerId, LossReason)]); // F7：記録（組は1つ）→ 順に除く → 終わりを確かめる
    pub(crate) fn remove_from_game(&mut self, p: PlayerId);                    // CR 800.4a
    pub(crate) fn check_game_over(&mut self);                                  // CR 104.2a、104.4a
}
// Task::Cleanup、Task::Sba を足す。Priority { checked: false } は Priority { checked: true } の上に Sba を積む（CR 117.5）
```

- 脱落の記録：`Elimination { player, reason, turn: 今のターン番号, own_turn: TurnState::own_turns(player), group }`。`Event::PlayerLost` を順に記録してから除き、除くごとに `Event::PlayerLeft`。
- 引き分けは `GameResult::Draw { reason: DrawReason::AllLost, turn }`、勝ちは `Win { winner, turn }` で、勝った人の状態を `Won` にする。すべての終わりは `end_game` を通り、`end_game` は `Event::GameOver` を記録し、保留中の判断とタスクを捨てる。

- [x] **Step 1: 落ちるテストを書く**（`crates/kiln-core/tests/endings.rs`）

```rust
fn e(player: PlayerId, reason: LossReason, turn: u32, own_turn: u32, group: u32) -> Elimination {
    Elimination { player, reason, turn, own_turn, group }
}
const EMPTY: LossReason = LossReason::DrewFromEmptyLibrary;

#[test]
fn two_player_deck_out() {
    let mut g = new_game(&setup(vec![same(FOREST, 10), same(FOREST, 10)], Some(P1), GameLimits::default()));
    passive(&mut g);
    assert_eq!(g.result(), Some(&GameResult::Win { winner: P1, turn: 8 }));
    assert_eq!(g.eliminations(), &[e(P2, EMPTY, 8, 4, 0)]);
}

#[test]
fn four_player_deck_out_order() {
    let mut g = new_game(&setup(vec![same(FOREST, 10); 4], Some(P1), GameLimits::default()));
    passive(&mut g);
    assert_eq!(g.eliminations(), &[e(P1, EMPTY, 13, 4, 0), e(P2, EMPTY, 14, 4, 1), e(P3, EMPTY, 15, 4, 2)]);
    assert_eq!(g.result(), Some(&GameResult::Win { winner: P4, turn: 15 }));
}

#[test]
fn decks_smaller_than_a_hand_lose_together_at_the_first_check() {
    let mut g = new_game(&setup(vec![same(FOREST, 5), same(ISLAND, 5), same(SWAMP, 20)], Some(P1), GameLimits::default()));
    passive(&mut g);
    assert_eq!(g.eliminations(), &[e(P1, EMPTY, 1, 1, 0), e(P2, EMPTY, 1, 0, 0)]);
    assert_eq!(g.result(), Some(&GameResult::Win { winner: P3, turn: 1 }));
}

#[test]
fn everyone_losing_at_once_is_a_draw() {
    let mut g = new_game(&setup(vec![same(FOREST, 5), same(ISLAND, 5)], Some(P1), GameLimits::default()));
    passive(&mut g);
    assert_eq!(g.result(), Some(&GameResult::Draw { reason: DrawReason::AllLost, turn: 1 }));
    assert_eq!(g.eliminations(), &[e(P1, EMPTY, 1, 1, 0), e(P2, EMPTY, 1, 0, 0)]);
}

#[test]
fn cleanup_discards_down_to_seven_one_card_at_a_time() {
    let mut g = new_game(&setup(vec![mixed(20), mixed(20)], Some(P1), GameLimits::default()));
    until(&mut g, |g| g.pending().is_some_and(|d| d.kind.tag() == "Discard"));
    let d = g.pending().cloned().unwrap_or_else(|| panic!("over"));
    assert_eq!((d.player, g.state().turn().number(), d.cr.to_string()), (P2, 2, "514.1".to_owned()));
    assert!(matches!(d.kind, DecisionKind::Discard { remaining: 1, .. }));
    let hand = hand_names(&g, P2);
    assert_eq!(labels(&g), hand.iter().map(|n| format!("Discard {n}")).collect::<Vec<_>>());
    g.apply_option(7).unwrap_or_else(|e| panic!("{e}"));
    let top = *g.state().zone(ZoneId::Graveyard(P2)).last().unwrap_or_else(|| panic!("empty graveyard"));
    assert_eq!(g.pool().card_name(g.state().object(top).map_or(DefId(9), GameObject::card)), hand[7]);
    assert_eq!(g.state().zone(ZoneId::Hand(P2)).len(), 7);
}

#[test]
fn the_turn_continues_without_its_active_player() {
    let mut g = new_game(&setup(vec![same(FOREST, 10); 4], Some(P1), GameLimits::default()));
    until(&mut g, priority_in(Step::Draw, 13));
    assert_eq!(g.state().player(P1).status(), PlayerStatus::Lost(EMPTY));
    assert_eq!(g.state().turn().active(), P1);
    assert_eq!(g.pending().map(|d| d.player), Some(P2));               // CR 800.4j
    let mut deciders = Vec::new();
    while g.state().turn().number() == 13 {
        deciders.extend(g.pending().map(|d| d.player));
        g.apply_option(0).unwrap_or_else(|e| panic!("{e}"));
    }
    assert!(!deciders.contains(&P1));                                   // クリンナップで捨てる判断も出ない
    assert_eq!(g.state().turn().active(), P2);                          // CR 800.4k
}
```

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p kiln-core --test endings`
Expected: FAIL

- [x] **Step 3: クリンナップ（F6）、状態起因処理（F7）、負け・除く・終わり（F7）を実装する**

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p kiln-core`
Expected: PASS（Task 5 のテストも通る）

- [x] **Step 5: Commit**

```bash
git add crates/kiln-core
git commit -m "kiln-core: cleanup discards, drawing from an empty library, eliminations with groups and own turns, game end"
```

---

### Task 7: マリガン

**Files:**
- Create: `crates/kiln-core/src/procs/mulligan.rs`、`crates/kiln-core/tests/mulligan.rs`
- Modify: `crates/kiln-core/src/engine.rs`（`Task::MulliganRound`、`Task::MulliganDeclare { order, next, takers }`、`Task::MulliganBottom { player, remaining }`）、`crates/kiln-core/src/game.rs`（`Game::new` が `OpeningHands` と `BeginTurn` の間に `MulliganRound` を積む）、`crates/kiln-core/src/label.rs`

**Interfaces:**
- Consumes: Task 4 の `move_object`、`shuffle_library`、`draw`。Task 5 の `decide`。
- Produces: 判断 `Mulligan`、`BottomCard`（F3、F9）。`Event::Mulligan { player, count }` と `Event::Kept { player, hand_size }`。

- [x] **Step 1: 落ちるテストを書く**（`crates/kiln-core/tests/mulligan.rs`。`script(&mut g, f)` は、判断ごとに `f(&PendingDecision) -> u32` で選んで終わりまたは `max_turns` まで回すテストの中の関数）

```rust
#[test]
fn declarations_go_in_turn_order_from_the_starting_player() {
    let g = new_game(&setup(vec![mixed(40); 3], Some(P2), GameLimits::default()));
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    assert_eq!((d.kind.tag(), d.player, d.cr.to_string()), ("Mulligan", P2, "103.5".to_owned()));
    assert_eq!(labels(&g), vec!["Keep", "Mulligan"]);
    // 0 を選ぶと次は P3、その次は P1 の Mulligan
}

#[test]
fn first_mulligan_is_free_in_multiplayer() {
    // 4人、P1 だけが1回マリガン（最初の宣言で 1）：BottomCard は出ず、P1 の手札は 7、
    // 次の判断は P1 の Mulligan { mulligans_taken: 1 }（2ラウンド目は P1 だけ）（CR 103.5c）
}

#[test]
fn two_player_mulligan_bottoms_one_card() {
    // 2人（開始 P1）、P1 が1回マリガン、P2 はキープ：次の判断は P1 の BottomCard { remaining: 1 }、
    // 表示は P1 の手札の順の "Bottom {名前}" 7つ。3 を選ぶと、それが zone(Library(P1))[0] になり、
    // identity と position が {P1}、手札は 6 枚
}

#[test]
fn bottoms_come_after_every_declaration() {
    // 2人、最初のラウンドで2人ともマリガン：判断の (tag, player) が
    // (Mulligan,P1) (Mulligan,P2) (BottomCard,P1) (BottomCard,P2) (Mulligan,P1) (Mulligan,P2) の順
}

#[test]
fn mulligans_continue_until_the_hand_would_be_empty() {
    for (seats, asked) in [(2usize, 7u32), (4, 8)] {
        let mut g = new_game(&setup(vec![mixed(40); seats], Some(P1), GameLimits { max_turns: Some(1), ..GameLimits::default() }));
        let mut mulligans = 0;
        let mut bottoms = 0;
        script(&mut g, |d| match (&d.kind, d.player) {
            (DecisionKind::Mulligan { .. }, p) if p == P1 => { mulligans += 1; 1 }
            (DecisionKind::BottomCard { .. }, p) if p == P1 => { bottoms += 1; 0 }
            _ => 0,
        });
        assert_eq!((mulligans, bottoms), (asked, 28));              // 下に置く枚数の合計は 0+1+…+7 か 1+…+7
        assert_eq!(g.state().player(P1).mulligans(), asked);
        // ターン1の終わりの時点で P1 の手札は 0 枚（2人戦は開始プレイヤーが引かない。4人戦は1枚引く：1 枚）
    }
}
```

（4人戦の最後の確認は、`mulligans_continue...` の中で `seats == 2` なら手札 0、`4` なら 1 とする。）

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p kiln-core --test mulligan`
Expected: FAIL

- [x] **Step 3: F3 のとおりに実装する**

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p kiln-core`
Expected: PASS（それまでのテストは、0 がキープなので変わらない）

- [x] **Step 5: Commit**

```bash
git add crates/kiln-core
git commit -m "kiln-core: London mulligan with the multiplayer free mulligan, matching the old engine's order"
```

---

### Task 8: 土地のプレイとマナ能力

**Files:**
- Create: `crates/kiln-core/src/procs/mana.rs`、`crates/kiln-core/tests/lands.rs`
- Modify: `crates/kiln-core/src/procs/priority.rs`（選択肢と答え）、`crates/kiln-core/src/label.rs`（`Play`、`Tap`）

**Interfaces:**
- Consumes: Task 2 の `FaceDef::mana_abilities`、Task 4 の `move_object`、Task 5 の優先権。
- Produces: F5 の選択肢の並びと答え。`pub(crate) fn activate_mana(&mut self, source: ObjectId, ability: u8)`（タップしてマナを足す。E3 で IR の実行に置き換える）。`Event::LandPlayed`、`Event::Tapped`、`Event::ManaAdded`、`Event::Untapped`。

- [x] **Step 1: 落ちるテストを書く**（`crates/kiln-core/tests/lands.rs`）

```rust
#[test]
fn main_phase_offers_land_plays_then_untapped_lands() {
    let mut g = new_game(&setup(vec![mixed(40), mixed(40)], Some(P1), GameLimits::default()));
    until(&mut g, priority_in(Step::PrecombatMain, 1));
    let hand = hand_names(&g, P1);
    let mut want = vec!["Pass".to_owned()];
    want.extend(hand.iter().map(|n| format!("Play {n}")));
    assert_eq!(labels(&g), want);
    g.apply_option(1).unwrap_or_else(|e| panic!("{e}"));                 // 最初の土地をプレイ
    let played = hand[0].clone();
    let sym = match played.as_str() { "Test Plains" => "{W}", "Test Island" => "{U}", "Test Swamp" => "{B}",
                                      "Test Mountain" => "{R}", "Test Forest" => "{G}", _ => "{C}" };
    assert_eq!(g.pending().map(|d| d.player), Some(P1));                  // CR 117.3c
    assert_eq!(labels(&g), vec!["Pass".to_owned(), format!("Tap {played} for {sym}")]); // 1ターンに1つ（CR 305.2）
}

#[test]
fn only_the_active_player_plays_lands_and_only_in_a_main_phase() {
    // 2人（開始 P1）：ターン1の Upkeep の P1 の選択肢は ["Pass"]。ターン1の PrecombatMain の P2 の選択肢に "Play" で始まるものはない
}

#[test]
fn tapping_for_mana_fills_the_pool_and_keeps_priority() {
    // 土地をプレイしてタップ：判断は P1 のまま、P1 のマナ・プールのその色が 1、パーマネントはタップ状態、選択肢は ["Pass"]
}

#[test]
fn mana_empties_between_steps() {
    // 上の後で全員がパス：BeginCombat の最初の優先権で P1 のマナ・プールは [0; 6]（CR 500.5）
}

#[test]
fn untap_step_untaps_only_the_active_players_permanents() {
    // P1 と P2 がそれぞれ自分のターンに土地をプレイしてタップしたまま：P1 のターン3の最初の優先権で、
    // P1 の土地はアンタップ、P2 の土地はタップのまま（CR 502.3）
}

#[test]
fn wastes_taps_for_colorless() {
    // same(WASTES, 40) で土地をプレイ：2つ目の選択肢が "Tap Test Wastes for {C}"
}
```

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p kiln-core --test lands`
Expected: FAIL

- [x] **Step 3: F5 の選択肢と答え、`activate_mana`、表示を実装する**

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p kiln-core`
Expected: PASS（それまでのテストは、0 がパスなので変わらない）

- [x] **Step 5: Commit**

```bash
git add crates/kiln-core
git commit -m "kiln-core: playing lands and land mana abilities in the old engine's option order"
```

---

### Task 9: 並べて比べる道具（1試合）とスモークのテスト

**Files:**
- Create: `crates/kiln-parity/src/{snapshot.rs, run.rs, known.rs, suite.rs}`、`crates/kiln-parity/tests/lockstep.rs`
- Modify: `crates/kiln-parity/src/{lib.rs, decks.rs}`

**Interfaces:**
- Consumes: `kiln_core::Game` の Task 5〜8 の関数、`kiln_engine::Game`、`kiln_policy::{Policy, RandomPolicy}`、`kiln_engine::rng::{GameRng, game_seed, splitmix64}`。
- Produces:

```rust
// decks.rs
pub fn policy_seed(game_seed: u64, seat: usize) -> u64;  // F1 の式（kiln_sim::runner::policy_seed と同じ値）
// snapshot.rs（Debug, Clone, PartialEq, Eq, Serialize）
pub struct DecisionSnapshot { pub tag: String, pub player: u8, pub decider: u8, pub cr: String, pub labels: Vec<String> }
impl DecisionSnapshot { pub fn of_old(g: &kiln_engine::Game) -> Option<Self>; pub fn of_new(g: &kiln_core::Game) -> Option<Self> }
pub fn old_tag(k: &kiln_engine::DecisionKind) -> &'static str;   // 古い 29 の変種の名前を網羅した match（Debug を解析しない）
pub struct PlayerSummary { pub in_game: bool, pub life: i64, pub hand: usize, pub library: usize, pub graveyard: Vec<String>, pub mana_pool: [u32; 6] }
pub struct PermanentSummary { pub name: String, pub owner: u8, pub controller: u8, pub tapped: bool }
pub struct PublicSummary { pub turn: u32, pub active: u8, pub step: String, pub players: Vec<PlayerSummary>,
                           pub battlefield: Vec<PermanentSummary>, pub exile: Vec<String>, pub stack: usize }
impl PublicSummary { pub fn of_old(g: &kiln_engine::Game) -> Self; pub fn of_new(g: &kiln_core::Game) -> Self } // step は "{:?}"
pub struct EliminationSnapshot { pub player: u8, pub reason: String, pub turn: u32, pub own_turn: u32, pub group: u32 } // reason は "{:?}"
pub fn old_eliminations(events: &[kiln_engine::Event]) -> Vec<EliminationSnapshot>;
pub struct EndSnapshot { pub result: String, pub eliminations: Vec<EliminationSnapshot> }
impl EndSnapshot { pub fn of_old(g: &kiln_engine::Game) -> Self; pub fn of_new(g: &kiln_core::Game) -> Self }
// run.rs
pub struct GameSpec { pub players: usize, pub deck_size: usize, pub starting_life: i64, pub max_turns: u32,
                      pub pass_permille: u64, pub keep_permille: u64, pub seed: u64 }        // Task 10、11 が項目を足す
pub enum Input { Choose(u32) }                                                              // Task 10 が Concede を足す
pub enum DivergenceKind { Setup, Decision, Summary, Ending, Invariant, Panic }   // Debug, Clone, Copy, PartialEq, Eq, Serialize
pub struct Divergence { pub kind: DivergenceKind, pub decision: u64, pub turn: u32, pub old: String, pub new: String,
                        pub old_summary: Option<PublicSummary>, pub new_summary: Option<PublicSummary>,
                        pub old_events: Vec<String>, pub new_events: Vec<String>, pub explained: Option<&'static str> }
pub struct GameReport { pub seed: u64, pub decks: Vec<Vec<String>>, pub inputs: Vec<Input>, pub decisions: u64, pub turns: u32,
                        pub tags: BTreeMap<String, u64>, pub end: Option<EndSnapshot>, pub divergence: Option<Divergence> }
pub fn run_game(cards: &CardSets, spec: &GameSpec, script: &[Input]) -> GameReport;
// known.rs
pub struct KnownDifference { pub id: &'static str, pub cr: &'static str, pub summary: &'static str, pub matches: fn(&Divergence) -> bool }
pub const KNOWN: &[KnownDifference] = &[];                       // Task 10 が KD-1 を足す
pub fn explain(d: &Divergence) -> Option<&'static str>;          // 最初に合う項目の id
// suite.rs
pub struct Config { pub name: String, pub players: usize, pub deck_size: usize, pub starting_life: i64, pub max_turns: u32,
                    pub pass_permille: u64, pub keep_permille: u64, pub games: u64, pub seed: u64 }
impl Config { pub fn spec(&self, index: u64) -> GameSpec }      // seed = game_seed(self.seed, index)
pub struct GameEntry { pub config: String, pub index: u64, pub report: GameReport }
pub struct SuiteReport { pub games: Vec<GameEntry> }            // 設定の順、その中は試合の番号の順
impl SuiteReport { pub fn decisions(&self) -> u64; pub fn tags(&self) -> BTreeMap<String, u64>; pub fn results(&self) -> BTreeMap<String, u64>;
                   pub fn eliminations(&self) -> BTreeMap<String, u64>; pub fn explained(&self) -> usize; pub fn unexplained(&self) -> usize }
// results() の鍵は結果の種類（"win"、"draw"、"aborted {reason:?}"、"none"）、eliminations() の鍵は理由（"{:?}"）。
// explained() と unexplained() は、ずれで止まった試合の数

pub fn smoke() -> Vec<Config>;
pub fn run_suite(cards: &CardSets, configs: &[Config], threads: Option<usize>) -> SuiteReport; // rayon。スレッド数で結果が変わらない
```

`run_game` の手順（この順に決める。台本 `script` がある間は、その入力を使い、AI と投了の乱数は引かない）：

```text
seed = spec.seed、decks[s] = land_deck(seed, s, spec.deck_size)
old = kiln_engine::Game::new(cards.old, GameSetup { rules: GameRules { starting_life, starting_hand_size: 7, max_hand_size: 7,
        turn_limit: Some(max_turns), log_events: true }, decks, seed, first_player: None, commanders: vec![] })
new = kiln_core::Game::new(cards.new, GameSetup { rules: GameRules { starting_life, 7, 7 },
        options: GameOptions { log_events: true, limits: GameLimits { max_turns: Some(max_turns), ..Default } }, decks, seed, first_player: None })
片方だけ Err → Setup のずれ
policies[s] = RandomPolicy::new(pass_permille)（keep_permille を設定）、begin_game(PlayerId(s), policy_seed(seed, s))
loop:
  DecisionSnapshot::of_old と of_new が違う → Decision のずれ
  判断がなければ抜ける
  古いエンジンのターン番号が前に比べたときと違う → PublicSummary を比べ、違えば Summary のずれ
  入力：台本の次、なければ Choose(選択肢が1つなら 0、そうでなければ policies[決める人].decide(&old.view(決める人), 判断))
  両方に apply_option。どちらかが Err → Decision のずれ。tags[tag] += 1、decisions += 1
終わり：PublicSummary と EndSnapshot を比べ、違えば Summary か Ending のずれ
ずれには、両方の最後の 12 のイベント（Debug）と、その時点の要約を付け、explain で説明済みかを決める。全体を catch_unwind で包み、panic は Panic のずれ
```

結果の文字列：勝ちは `win P{n} turn {t}`、引き分けは理由に関わらず `draw turn {t}`（古いエンジンは理由を持たない）、打ち切りは `aborted {reason:?} turn {t}`、終わっていなければ `none`。古いエンジンの脱落：イベントを順に見て、`TurnBegan { number, active }` でターン番号と、その人の自分のターン数（それまでの `TurnBegan` の数）を数え、続けて並んだ `PlayerLost` を1つの組とする（`players_lose` は組の `PlayerLost` を続けて記録し、その後で `PlayerLeft` を記録する。`engine.rs:1124-1130`）。

`smoke()`（設定の種は `splitmix64(0x2026_1209 ^ 並びの番号)`）：

| 名前 | 席 | デッキ | ライフ | 上限 | パス | キープ | 試合 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `p{2,4}-s60-pass{500,950}-keep500` | 2、4 | 60 | 20 | 30 | 500、950 | 500 | 各2 |
| `p{2,4}-c40-pass{500,950}-keep500` | 2、4 | 40 | 20 | 200 | 500、950 | 500 | 各2 |
| `p{2,4}-s60-pass800-keep0` | 2、4 | 60 | 20 | 30 | 800 | 0 | 各1 |
| `p{2,3}-t5-pass500-keep850` | 2、3 | 5 | 20 | 10 | 500 | 850 | 各1 |

- [x] **Step 1: 落ちるテストを書く**（`crates/kiln-parity/tests/lockstep.rs`）

```rust
#[test]
fn smoke_games_match_old_engine() {
    let cards = land_sets().unwrap_or_else(|e| panic!("{e}"));
    let report = run_suite(&cards, &smoke(), Some(2));
    assert_eq!(report.games.len(), 20);
    assert_eq!(report.unexplained(), 0, "{:?}", report.games.iter().find(|g| g.report.divergence.is_some()));
    let tags = report.tags();
    for t in ["Mulligan", "BottomCard", "Priority", "Discard"] { assert!(tags.get(t).copied().unwrap_or(0) > 0, "{t}"); }
    let results = report.results();
    for r in ["win", "draw", "aborted"] { assert!(results.keys().any(|k| k.starts_with(r)), "{r}: {results:?}"); }
}

#[test]
fn old_eliminations_are_grouped_by_consecutive_player_lost_events() {
    use kiln_engine::{Event, LossReason};
    let p = kiln_types::PlayerId;
    let events = vec![
        Event::TurnBegan { number: 1, active: p(0) },
        Event::PlayerLost { player: p(0), reason: LossReason::DrewFromEmptyLibrary },
        Event::PlayerLost { player: p(1), reason: LossReason::DrewFromEmptyLibrary },
        Event::PlayerLeft { player: p(0) }, Event::PlayerLeft { player: p(1) },
        Event::TurnBegan { number: 2, active: p(2) },
        Event::PlayerLost { player: p(2), reason: LossReason::Conceded },
    ];
    let got: Vec<(u8, u32, u32, u32)> = old_eliminations(&events).iter().map(|e| (e.player, e.turn, e.own_turn, e.group)).collect();
    assert_eq!(got, vec![(0, 1, 1, 0), (1, 1, 0, 0), (2, 2, 1, 1)]);
}

#[test]
fn a_scripted_game_reports_its_inputs_and_matches() {
    // p2-s60 相当の GameSpec に script = [Choose(1)]（開始プレイヤーが最初にマリガン）：divergence が None、
    // inputs の最初が Choose(1)、tags["Mulligan"] >= 2
}
```

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p kiln-parity --test lockstep`
Expected: FAIL

- [x] **Step 3: 写し、`run_game`、`known.rs`（空の一覧）、`smoke` と `run_suite` を実装する**

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p kiln-parity`
Expected: PASS。ずれが出たら、ずれの報告から新しいコアの誤りを直す（古いエンジンが CR に反している場合だけ、Task 10 の KD-1 と同じ形で `known.rs` に載せる）。

- [x] **Step 5: Commit**

```bash
git add crates/kiln-parity
git commit -m "kiln-parity: run the old engine and kiln-core in lockstep and stop at the first divergence"
```

---

### Task 10: 投了、自分のターン数の上限、判断の数の上限、KD-1

**Files:**
- Modify: `crates/kiln-core/src/procs/{ending.rs, turn.rs}`、`crates/kiln-core/src/game.rs`
- Create: `crates/kiln-core/tests/{concede.rs, limits.rs}`
- Modify: `crates/kiln-parity/src/{run.rs, known.rs, suite.rs}`
- Create: `crates/kiln-parity/tests/known.rs`

**Interfaces:**
- Consumes: Task 6 の `players_lose`、`end_game`。
- Produces:

```rust
impl Game { pub fn concede(&mut self, p: PlayerId) -> bool }   // F8。apply ではないので decisions_applied に数えない
// ターンの始まり：max_turns の次に、max_turns_per_player が Some(k) で次の人の own_turns >= k なら
//   end_game(Aborted { reason: OwnTurnLimit, turn: number })
// apply：decisions_applied += 1 の後、max_decisions が Some(m) で decisions_applied >= m、試合が続いていて判断が残っていれば
//   end_game(Aborted { reason: DecisionLimit, turn: number })
// kiln_parity
pub enum Input { Choose(u32), Concede }                         // Concede は「今の判断のプレイヤーが投了する」
// GameSpec と Config に pub concede_permille: u64。判断の前ごとに、台本がなく concede_permille > 0 なら
//   concede_rng.below(1000) < concede_permille で Concede（concede_rng = GameRng::new(splitmix64(seed ^ 0x00C0_4CED))）
// KNOWN に KD-1 を足す
```

KD-1（`known.rs`）：`id: "KD-1"`、`cr: "800.4k"`、`summary: "old engine begins turn 1 for a starting player who left before it"`、`matches`：`kind == Summary` で、古い側の要約の `turn == 1`、かつ古い側のアクティブ・プレイヤーが `in_game == false`。

- [x] **Step 1: 落ちるテストを書く**

`crates/kiln-core/tests/concede.rs`（`concede_when(&mut g, stop, who)`：止まる条件まで 0 を選んでから `who` が投了するテストの中の関数）：

```rust
#[test]
fn concession_records_group_turn_and_own_turn() {
    let mut g = new_game(&setup(vec![mixed(60); 3], Some(P1), GameLimits { max_turns: Some(8), ..GameLimits::default() }));
    concede_when(&mut g, |g| g.state().turn().number() == 5, P3);
    assert_eq!(g.eliminations(), &[Elimination { player: P3, reason: LossReason::Conceded, turn: 5, own_turn: 1, group: 0 }]);
}

#[test]
fn conceding_on_your_own_turn_hands_priority_on() {
    let mut g = new_game(&setup(vec![mixed(60); 3], Some(P1), GameLimits::default()));
    concede_when(&mut g, priority_in(Step::PrecombatMain, 4), P1);
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    assert_eq!((d.kind.tag(), d.player, g.state().turn().step()), ("Priority", P2, Step::PrecombatMain)); // CR 800.4j
    // ターン4の残りに P1 の判断はなく、ターン5のアクティブ・プレイヤーは P2（CR 800.4k）
}

#[test]
fn conceding_during_a_bottom_choice_moves_on() {
    // 3人（開始 P1）。P2 だけが2ラウンド続けてマリガンし、P2 の最初の BottomCard で P2 が投了：
    // 次の判断は P1 の Priority（ターン1、Upkeep）。P2 がオーナーのオブジェクトはどの領域にもない（CR 800.4a）
}

#[test]
fn conceding_at_a_discard_ends_the_cleanup() {
    // 3人（開始 P1）、mixed(20)：ターン1のクリンナップの P1 の Discard で P1 が投了：
    // 次の判断は P2 の Priority（ターン2、Upkeep）
}

#[test]
fn starting_player_who_left_before_the_first_turn_takes_no_turn() {
    let mut g = new_game(&setup(vec![mixed(60); 3], Some(P1), GameLimits::default()));
    assert!(g.concede(P1));                                             // 最初の Mulligan の判断で（CR 104.3a）
    assert_eq!(g.pending().map(|d| (d.kind.tag(), d.player)), Some(("Mulligan", P2)));
    until(&mut g, |g| g.pending().is_some_and(|d| d.kind.tag() == "Priority"));
    let t = g.state().turn();
    assert_eq!((t.number(), t.active(), t.own_turns(P1), t.own_turns(P2)), (1, P2, 0, 1)); // CR 800.4k（KD-1）
}

#[test]
fn concession_after_the_end_or_by_a_departed_player_does_nothing() {
    // 2人：P1 が投了 → true、Win { winner: P2, turn: 0 }。もう一度 P1 や P2 が投了 → false、状態のハッシュは変わらない
}
```

`crates/kiln-core/tests/limits.rs`：

```rust
#[test]
fn own_turn_limit_stops_before_a_players_next_turn() {
    let mut g = new_game(&setup(vec![mixed(60); 3], Some(P1), GameLimits { max_turns_per_player: Some(2), ..GameLimits::default() }));
    passive(&mut g);
    assert_eq!(g.result(), Some(&GameResult::Aborted { reason: AbortReason::OwnTurnLimit, turn: 6 }));
    assert_eq!([P1, P2, P3].map(|p| g.state().turn().own_turns(p)), [2, 2, 2]);
}

#[test]
fn own_turn_limit_counts_only_turns_taken() {
    // 同じ設定で、ターン1の最初の判断で P2 が投了：ターンは P1、P3、P1、P3 と進み、Aborted { OwnTurnLimit, turn: 4 }、own_turns(P2) == 0
}

#[test]
fn decision_limit_aborts_after_the_last_allowed_choice() {
    let mut g = new_game(&setup(vec![mixed(60); 2], None, GameLimits { max_decisions: Some(5), ..GameLimits::default() }));
    passive(&mut g);
    assert_eq!(g.decisions_applied(), 5);
    assert!(matches!(g.result(), Some(GameResult::Aborted { reason: AbortReason::DecisionLimit, .. })));
}

#[test]
fn decision_limit_reached_on_the_final_choice_keeps_the_real_result() {
    let decks = vec![same(FOREST, 10), same(FOREST, 10)];
    let mut free = new_game(&setup(decks.clone(), Some(P1), GameLimits::default()));
    passive(&mut free);
    let n = free.decisions_applied();
    let mut capped = new_game(&setup(decks, Some(P1), GameLimits { max_decisions: Some(n), ..GameLimits::default() }));
    passive(&mut capped);
    assert_eq!(capped.result(), free.result());
    assert_eq!(free.result(), Some(&GameResult::Win { winner: P1, turn: 8 }));
}
```

`crates/kiln-parity/tests/known.rs`：

```rust
#[test]
fn starting_player_leaving_before_turn_one_is_explained() {
    let cards = land_sets().unwrap_or_else(|e| panic!("{e}"));
    let spec = GameSpec { players: 3, deck_size: 60, starting_life: 20, max_turns: 30, pass_permille: 500,
                          keep_permille: 850, concede_permille: 0, seed: 11 };
    let r = run_game(&cards, &spec, &[Input::Concede]);
    let d = r.divergence.unwrap_or_else(|| panic!("the old engine's ghost turn 1 must show up"));
    assert_eq!((d.kind, d.turn, d.explained), (DivergenceKind::Summary, 1, Some("KD-1")));
}

#[test]
fn kd1_does_not_explain_other_divergences() {
    // 古い側の要約で turn 1 でもアクティブ・プレイヤーが試合にいる Summary のずれ、および Decision のずれ → explain は None
}
```

`suite.rs` の `smoke()` に `p{2,4}-s60-pass500-keep700-concede5`（各2試合）を足し、`smoke_games_match_old_engine` の試合数を 24 にして、`eliminations()` に `Conceded` があることも確かめる。

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p kiln-core --test concede --test limits`、`cargo test -p kiln-parity`
Expected: FAIL

- [x] **Step 3: 投了（F8）、2つの上限、kiln-parity の投了と KD-1 を実装する**

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p kiln-core -p kiln-parity`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add crates/kiln-core crates/kiln-parity
git commit -m "kiln-core: concession, own-turn and decision limits; parity counts the old ghost first turn as KD-1 (CR 800.4k)"
```

---

### Task 11: ビュー、SharedView、fork、不変条件

**Files:**
- Modify: `crates/kiln-core/src/{view.rs, game.rs, lib.rs}`
- Create: `crates/kiln-core/src/invariants.rs`、`crates/kiln-core/tests/{views.rs, fork.rs}`
- Modify: `crates/kiln-parity/src/{run.rs, suite.rs}`（不変条件とビューの監査）

**Interfaces:**
- Consumes: Task 3〜10 のすべて。
- Produces:

```rust
pub struct PublicPlayer { pub id: PlayerId, pub in_game: bool, pub life: i64, pub hand_count: usize, pub library_count: usize, pub mana_pool: [u32; 6] }
pub struct VisibleObject<'g> { pub id: ObjectId, pub card: DefId, pub name: &'g str, pub owner: PlayerId, pub controller: PlayerId, pub zone: ZoneId, pub tapped: bool }
impl<'g> PlayerView<'g> {
    pub fn option_label(&self, i: usize) -> Option<String>;      // pending() が Some のときだけ
    pub fn turn(&self) -> &'g TurnState;
    pub fn player(&self, p: PlayerId) -> PublicPlayer;
    pub fn hand(&self) -> &'g [ObjectId];                        // 自分の手札
    pub fn zone(&self, z: ZoneId) -> Option<&'g [ObjectId]>;     // 公開領域と自分の手札。ほかは None
    pub fn can_see(&self, id: ObjectId) -> bool;                 // 公開領域（CR 400.2）か、identity に me がある
    pub fn object(&self, id: ObjectId) -> Option<VisibleObject<'g>>;
    pub fn result(&self) -> Option<&'g GameResult>;
}
pub struct SharedView { /* Arc<Game>、me */ }                    // Send + Sync + 'static
impl SharedView { pub fn view(&self) -> PlayerView<'_>; pub fn me(&self) -> PlayerId }
impl Game {
    pub fn share(&self, me: PlayerId) -> SharedView;             // Arc::new(self.fork())
    pub fn fork(&self) -> Game;                                  // 状態と Runtime を写し、イベントは写さない（None）
    pub fn audit_view(&self, me: PlayerId) -> Result<(), String>;
    pub fn check_invariants(&self) -> Result<(), String>;
}
// kiln_parity：GameSpec と Config に pub checks: bool。真なら入力のたびに new.check_invariants() と各席の new.audit_view(p)、違反は Invariant のずれ
```

不変条件（`invariants.rs`）：(1) 生きているオブジェクトはどれもちょうど1つの領域の並びにあり、`zone_of` と一致する。(2) どのオブジェクトの定義も `GameCards` にある。(3) `Hand(p)` のオブジェクトの `identity` に p がある。公開領域のオブジェクトの `identity` は全席。`position` は `identity` に含まれ、ライブラリの外では空。(4) 試合にいる人がオーナーのオブジェクトの数は、その人のデッキの枚数。(5) 試合にいない人がオーナーのオブジェクトはない（CR 800.4a）。(6) 結果がなければ判断があり、判断の人は試合にいる。ビューの監査：`zone`、`hand`、`object` で見える物が、公開領域にあるか `identity` に me を含む。

- [x] **Step 1: 落ちるテストを書く**

`crates/kiln-core/tests/views.rs`：

```rust
#[test]
fn other_hands_and_libraries_are_hidden() {
    let g = new_game(&setup(vec![mixed(40), mixed(40)], Some(P1), GameLimits::default()));
    let v = g.view(P1);
    assert!(v.zone(ZoneId::Hand(P2)).is_none() && v.zone(ZoneId::Library(P1)).is_none());
    assert!(g.state().zone(ZoneId::Hand(P2)).iter().all(|id| !v.can_see(*id)));
    assert!(g.state().zone(ZoneId::Hand(P1)).iter().all(|id| v.can_see(*id)));
    assert!(g.state().zone(ZoneId::Library(P1)).iter().all(|id| !v.can_see(*id)));
    assert_eq!(v.player(P2).hand_count, 7);
    assert!(g.audit_view(P1).is_ok() && g.audit_view(P2).is_ok());
}

#[test]
fn a_bottomed_card_is_known_to_its_owner_until_the_next_shuffle() {
    // 2人、P1 が1回マリガンして1枚を下に置く：view(P1).can_see(その物) は真、view(P2) は偽。
    // P1 がもう一度マリガンし2枚を下に置いた後：P1 から見える Library(P1) の物は、ちょうどその2枚（切り直しで前の知識は消える）
}

#[test]
fn shared_view_is_portable_and_reads_like_the_borrowed_view() {
    fn portable<T: Send + Sync + 'static>(_: &T) {}
    let g = new_game(&setup(vec![mixed(40), mixed(40)], Some(P1), GameLimits::default()));
    let s = g.share(P1);
    portable(&s);
    assert_eq!(s.view().player(P2), g.view(P1).player(P2));
    assert_eq!(s.view().hand().len(), g.view(P1).hand().len());
}

#[test]
fn invariants_hold_through_games() {
    // 2〜5人、mixed(40)、選択は「判断の ID を選択肢の数で割った余り」で終わりまで回し、apply のたびに check_invariants と全席の audit_view が Ok
}
```

`crates/kiln-core/tests/fork.rs`：

```rust
#[test]
fn fork_copies_the_state_but_not_the_events() {
    let g = new_game(&setup(vec![mixed(40), mixed(40)], None, GameLimits::default()));
    let f = g.fork();
    assert_eq!(f.state_hash(), g.state_hash());
    assert!(f.events().is_empty() && !g.events().is_empty());
}

#[test]
fn forks_evolve_independently_and_deterministically() {
    // g から f1、f2 を作り、両方を passive で終わりまで：f1 と f2 の最後のハッシュが同じ、g のハッシュは変わらない
}

#[test]
fn state_hash_of_a_fixed_game_is_pinned() {
    // 2人、mixed(40) と mixed(40)、first_player: None、種 7、上限なし。passive で、ターン番号が 3 になった最初の判断の時点の
    // state_hash を定数と比べる。定数は最初に通したときの値を書き込む。以後 GameState の形を変えたら
    // STATE_HASH_VERSION を上げ、この値を書き直す（決めたことの10）
}
```

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p kiln-core --test views --test fork`
Expected: FAIL

- [x] **Step 3: ビュー、`share`、`fork`、不変条件、kiln-parity の確認を実装する**

`smoke()` の全部の設定で `checks: true` にする。それまでのテストの `GameSpec` の書き方（Task 9、10）に `checks` を足す。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p kiln-core -p kiln-parity`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add crates/kiln-core crates/kiln-parity
git commit -m "kiln-core: knowledge-driven player views, SharedView, fork without the log, invariants"
```

---

### Task 12: 試合の組 e1、`kiln dev parity`、出口のゲート、文書

**Files:**
- Modify: `crates/kiln-parity/src/suite.rs`（`e1()`、絞り込み）、Create: `crates/kiln-parity/src/report.rs`、`crates/kiln-parity/tests/suite.rs`
- Modify: `crates/kiln-mtg/Cargo.toml`（kiln-parity）、`crates/kiln-mtg/src/main.rs`（`DevCmd::Parity(ParityArgs)` と `fn parity`）
- Modify: `CLAUDE.md`、`docs/03 Architecture/Crate Layout.md`、`docs/08 Testing/Testing Strategy.md`、`docs/12 Open Questions.md`、`docs/10 Decisions/ADR Index.md`
- Create: `docs/10 Decisions/ADR-0016 New Engine Core (kiln-core).md`（`docs/_templates/ADR Template.md` から、status: proposed）

**Interfaces:**
- Consumes: Task 9〜11 の `run_suite`、`SuiteReport`、`Config`。
- Produces:

```rust
pub fn e1() -> Vec<Config>;
pub fn select(configs: Vec<Config>, only: Option<&str>, game: Option<u64>) -> Result<Vec<Config>, String>; // game は only と一緒のときだけ。その試合1つに絞る
pub fn render_text(report: &SuiteReport, suite: &str, show: usize) -> String;
pub fn render_json(report: &SuiteReport, suite: &str) -> serde_json::Value;   // 時間を入れない
```

`e1()`（設定の種は `splitmix64(0x2026_1209 ^ 並びの番号)`、すべて `checks: true`）：

| 組 | 席 | デッキ／ライフ／上限 | パス | キープ | 投了 | 試合 |
| --- | --- | --- | --- | --- | --- | --- |
| `p{n}-{c40,x100,s60}-pass{p}-keep700-concede{c}` | 2、3、4、5 | c40：40／20／200、x100：100／40／500、s60：60／20／30 | 500、800、950 | 700 | 0、2 | 各50（72 の設定、3,600 試合） |
| `p{n}-t5-pass500-keep850-concede0` | 2〜5 | 5／20／10 | 500 | 850 | 0 | 各10（40 試合） |
| `p{n}-c40-pass800-keep0-concede0` | 2〜5 | 40／20／200 | 800 | 0 | 0 | 各25（100 試合） |

合計 80 の設定、3,740 試合。x100 は統率者戦の大きさ（統率者のオブジェクトなし、決めたことの1）。

CLI：`kiln dev parity [--suite e1|smoke] [--threads N] [--only CONFIG] [--game INDEX] [--show N（既定 10）] [--json]`。終了コードは、説明のつかないずれがなければ 0、あれば 1、知らない組や設定、`--only` なしの `--game` は 2。文字の出力：組の名前と試合数、設定ごとの1行（試合、判断、一致、説明済み、説明なし）、合計、判断の種類ごとの数、結果ごとの数、脱落の理由ごとの数、そして最大 `--show` 件のずれ（説明なしを先に）。経過時間は文字の出力に入れず、標準エラーに `elapsed: <秒>s` として出す。ずれ1件には、設定、試合の番号、種（16進）、種類、判断の番号、ターン、古い側と新しい側、入力の列（`Choose(i)` は `i`、投了は `c`）、デッキ、両方の最後のイベント、`reproduce: kiln dev parity --suite <組> --only <設定> --game <番号>` を出す。

- [x] **Step 1: 落ちるテストを書く**（`crates/kiln-parity/tests/suite.rs`）

```rust
#[test]
fn e1_has_the_planned_shape() {
    let c = e1();
    assert_eq!(c.len(), 80);
    assert_eq!(c.iter().map(|c| c.games).sum::<u64>(), 3_740);
    let names: std::collections::BTreeSet<&str> = c.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names.len(), 80);
    assert!(names.contains("p5-x100-pass950-keep700-concede2") && names.contains("p3-t5-pass500-keep850-concede0"));
}

#[test]
fn suite_reports_do_not_depend_on_the_thread_count() {
    let cards = land_sets().unwrap_or_else(|e| panic!("{e}"));
    let one = render_json(&run_suite(&cards, &smoke(), Some(1)), "smoke");
    let three = render_json(&run_suite(&cards, &smoke(), Some(3)), "smoke");
    assert_eq!(one, three);
}

#[test]
fn select_narrows_to_one_game_and_rejects_unknown_names() {
    let one = select(smoke(), Some("p2-s60-pass500-keep500"), Some(1)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((one.len(), one[0].games), (1, 1));
    assert!(select(smoke(), Some("nope"), None).is_err());
    assert!(select(smoke(), None, Some(1)).is_err());
}
```

`--game i` に絞った設定でも、試合の種は元の番号 i の種（`game_seed(config.seed, i)`）になるようにする（`Config` に `pub first_game: u64` を足し、`spec(index)` は `first_game + index` の種を使う。既定は 0）。

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p kiln-parity --test suite`
Expected: FAIL

- [x] **Step 3: `e1`、`select`、出力、CLI を実装する**

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo fmt --all --check`
Expected: PASS

- [x] **Step 5: 出口のゲートを回す**

Run: `cargo build --release` の後、`./target/release/kiln dev parity --suite e1 --threads 22`
Expected: 終了コード 0。合計 3,740 試合、説明なし 0。説明済みは KD-1 だけ（投了ありの設定で、開始プレイヤーが最初のターンの前に投了した試合。数件の見込み）。判断の種類 `Mulligan`、`BottomCard`、`Priority`、`Discard` がどれも 1 以上。結果に `win`、`draw`（t5 の 40 試合はすべて引き分け）、`aborted TurnLimit`（s60 の投了なしの 600 試合）がある。脱落の理由に `DrewFromEmptyLibrary` と `Conceded` がある。所要時間の目安は、この PC（i7-13700F）のリリース・ビルドで 22 スレッドなら 1〜3 分（1 スレッドなら 15〜40 分。x100 の5人戦が1試合 3〜4 万判断で、時間の大半を占める）。実測の時間、判断の総数、KD-1 の件数をコミットメッセージに書く。

- [x] **Step 6: 残りの確認**

Run: `./target/release/kiln dev cr-check`。WSL でも `CARGO_TARGET_DIR=$HOME/kiln-target cargo test --workspace`。
Expected: どちらも通る。

- [x] **Step 7: 文書を直す**

- `CLAUDE.md`：「Where things are」に kiln-core（作り直し中の新しいコア。設計 `docs/superpowers/specs/2026-12-09-engine-core-design.md`）と kiln-parity（乗り換えまでの照合の道具）。「Build, test, check」に `./target/release/kiln dev parity --suite e1 --threads 22   # old engine vs kiln-core, decision by decision (E1: lands-only games)`。
- `docs/03 Architecture/Crate Layout.md`：kiln-core と kiln-parity の行（依存と、乗り換えで kiln-engine と kiln-parity が消えること）。
- `docs/08 Testing/Testing Strategy.md`：表に「Parity（新旧の照合）」の層を足し、`kiln dev parity` と説明済みの違いの一覧（`crates/kiln-parity/src/known.rs`）を書く。`updated` を直す。
- `docs/10 Decisions/ADR-0016 New Engine Core (kiln-core).md`（proposed）：方式 B、`GameState` と `Runtime`、derive した版付きのハッシュ（ADR-0005 のハッシュの形式を置き換える）、`CardInput` を `lower` でコンパイルする定義（ADR-0007 の定義の扱いの一部）、隠れた札のモデルのつなぎ目（ADR-0014 の決定化の一部）。M2 の D1（N 個から1つ）と D10（上限はエンジン）を守ること（設計 §5.11）。`ADR Index.md` に足す。
- `docs/12 Open Questions.md`：KD-1（古いエンジンの、開始プレイヤーが去った後の空のターン1）を見つけたことと、新しいコアでの扱い（CR 800.4k）を記録する。

- [x] **Step 8: Commit**

```bash
git add crates/kiln-parity crates/kiln-mtg CLAUDE.md docs
git commit -m "kiln dev parity: the E1 gate (3,740 lands-only games) matches the old engine decision by decision"
```
