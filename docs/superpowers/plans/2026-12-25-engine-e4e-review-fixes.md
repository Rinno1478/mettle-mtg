---
type: plan
status: complete
tags: [engine, fork]
updated: 2026-12-25
---

# E4e の Opus 見直しで見つかった問題の修正 実装計画

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 計画 E4e（[[2026-12-23-engine-e4e-player-rules-exile]]、main の 5b475c0）を Opus で見直した結果、直すべき問題 4 件と軽微な問題 15 件が見つかった。これを直す。

**Architecture:** 直す場所は四つある。
- `mettle-core`：追放から唱えた呪文を巻き戻すとリンクが切れる問題。ほかに軽微な 2 件を直す。
- `mettle-parity`：既知の差分（KD）の判定が広すぎるもの、狭すぎるもの、テストが足りないもの。
- 文書：Q54・Q55・Testing Strategy。
- ゲートの再実行：e4a〜e4e。

**Tech Stack:** Rust（`mettle-core`、`mettle-parity`）。新しい依存は足さない。

**Spec:** `docs/superpowers/specs/2026-12-09-engine-core-design.md`。計画 E4e は `docs/superpowers/plans/2026-12-23-engine-e4e-player-rules-exile.md`。

**見直しの記録（作業用）:**
- `C:\Users\rinno\AppData\Local\Temp\claude\s\882846466107\scratchpad\e4e-review-core.md`（core の指摘 I1、M1〜M3）
- `C:\Users\rinno\AppData\Local\Temp\claude\s\882846466107\scratchpad\e4e-review-parity.md`（parity の指摘 I-1〜I-3、M-1〜M-12）

各タスクに番号を書いてある。指摘の詳しい中身は記録で確かめること。

## Global Constraints

- `mettle-core` が依存してよいのは mettle-types、mettle-cards、rand_chacha、rand_core、serde、smallvec、thiserror だけ。
- ADR-0005：ゲームの処理と出力のバイト列に影響するところでは、HashMap の反復、時計、浮動小数点を使わない。BTreeMap か整列した Vec を使う。
- ADR-0004：engine は合法な選択肢だけを出す。CR がプレイヤーに与えている選択を黙って自動で決めない。
- `CR x.y` の引用は `docs/_external/cr-lf.txt`（2026-06-19 発効）で番号を確かめる。`mettle dev cr-check` が通ること。
- `crates/kiln-engine`、`crates/mettle-policy`、`tests/fixtures/synthetic-ir-cards.yaml` は変えない。
- テストで `unwrap()` と `expect()` を使わない。`Game` は Send + Sync のまま。
- `STATE_HASH_VERSION` は Task 1 で 10 にする。
- 作業木には、この計画と関係のない未追跡のファイル `docs/superpowers/plans/2026-12-25-engine-e4f-commander-real-cards.md` がある。`git add` はファイル名を指定して行う。`git add -A` と `git add .` は使わない。
- コミットの末尾には `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` を付ける。

## Review Focus

1. **追放から唱えた呪文の巻き戻し**
   - 巻き戻した後、カードがまたリンクされ、また唱えられること。
   - 手札から唱えた呪文の巻き戻しは今までどおりであること。
2. **判定を狭めたことで、前のゲートで説明できていた不一致が説明できなくなっていないこと**
   - 前回の e4e ゲートでの当たり：KD-21 9 回、KD-14 13 回、KD-24 1 回、KD-18 2 回、KD-23 1 回。
   - Task 5 のゲートで確かめる。
3. **`shows_only_triggers` の向き**
   - 余分な選択肢を持ってよいのは、誘発の少ない側だけ。
   - それはその側のスタックが空で、余分な選択肢がソーサリーの速さの行動である場合に限る。
4. **プールとの照合**
   - 新しく作る名前の表（青マナの出る発生源、マナの出る発生源）が e4e のプールと照合されていること。
   - プールにカードが増えても、表が古いまま残らないこと。
5. **ハッシュの版**
   - 版を 10 に上げた理由がコミットに書いてあること。
   - 固定したハッシュの変更が説明されていること。

---

### Task 1: 追放から唱えた呪文の巻き戻しでリンクを保つ（core I1）、KD-2

**Files:**
- Modify: `crates/mettle-core/src/state/stack.rs`
  - `CastInfo` に `exiled_as: Option<ObjectId>` を足す。
  - 読む関数 `exiled_as(&self) -> Option<ObjectId>` と、書く関数 `set_exiled_as(&mut self, id: ObjectId)`（`pub(crate)`）を足す。
- Modify: `crates/mettle-core/src/state/links.rs`
  - `Links::replace(&mut self, old: ObjectId, new: ObjectId)` を足す。すべてのリンクで、覚えている `old` を `new` に置き換える。
- Modify: `crates/mettle-core/src/procs/cast.rs`
  - 追放から唱え始めるとき、カードが追放にあったときの id を `exiled_as` に入れる。今 `any_color` を読んでいる場所（約 140 行目）の近く。
  - `rewind_cast` で、`exiled_as` が `Some(old)` の呪文を追放に戻したら、`MoveOutcome::Moved(new)` の `new` で `links_mut().replace(old, new)` を呼ぶ。
- Modify: `crates/mettle-core/src/hash.rs`：`STATE_HASH_VERSION` を 10 にする。
- Modify: `crates/mettle-core/tests/fork.rs`：値の変わった固定ハッシュを固定し直す。
- Modify: `crates/mettle-parity/src/known.rs`：KD-2 の doc と `kd_2`。
- Test: `links.rs`、`cast.rs` の単体テスト、`crates/mettle-parity/tests/known.rs` か `known_e4e.rs`。

**Interfaces:**
- Produces: `Links::replace(old, new)`。計画 E4f も、覚えている id を書き換えるときに使う。

**決めたこと:**
- `exiled_as` は、追放から唱えた呪文にだけ入れる。許可があるかどうかは問わない。
- 解決中に唱えたカードのコピーを巻き戻す場合は直さない。コピーは追放に戻り、状況起因処理で消える（CR 704.5e）。Task 5 で Q55 に書く。
- 「どの色のマナでも」の印は、次に唱えるときに許可から読み直すので、戻す必要はない。
- KD-2 は、呪文のカードが手札の最後に戻る形に加えて、追放の最後に戻る形も受け入れる。ただし次の条件をすべて満たすときだけ。
  - 古い状態の戦場に Test Overseer がある。
  - 新しい状態の追放は、古い状態の追放の最後にそのカードが 1 枚増えたものに等しい。
  - それ以外はすべて等しい。
- KD-2 の doc の「mettle-core returns the card to the end of its owner's hand」は、「唱えた領域に戻す（手札なら手札の最後、追放なら追放の最後）」に直す。

- [ ] **Step 1: 失敗するテストを書く**
  - `links.rs` に `replace_rewrites_every_held_occurrence` を書く。二つのリンクが同じ `old` を覚えている。`replace` の後、どちらも `new` を覚えていて、`old` を覚えていない。ほかの id は変わらない。
  - `cast.rs` に `a_cast_from_exile_that_is_reversed_keeps_its_permission` を書く（CR 733.1、400.7、`testing.rs` の道具を使う）。
    - 3 人。P1 は Test Overseer と Island を 1 枚持つ。
    - Test Overseer にリンクされた 1 マナのインスタントが追放にある。対象は「対戦相手のクリーチャー 1 体」。
    - P3 は、ただ 1 体の対戦相手のクリーチャーを持つ。
    - P1 がそのインスタントを唱え、`ChooseTarget` で P3 が投了する。
    - その後、カードが追放にあり、`links().holds(overseer, card)` が真で、P1 の優先権の選択肢にそのカードを唱えるものが再びある。
- [ ] **Step 2: 失敗を確かめる**
  - 実行：`cargo test -p mettle-core -- replace_rewrites_every_held_occurrence a_cast_from_exile_that_is_reversed_keeps_its_permission`
  - 期待：最初はコンパイルエラーか、二つ目の assert で失敗する。
- [ ] **Step 3: 上の Files のとおり実装し、`STATE_HASH_VERSION` を 10 にする**
  - `cargo test -p mettle-core --test fork` で値の変わった固定ハッシュを固定し直す。
  - コミットメッセージに理由を書く：`CastInfo` に欄が増え、ハッシュの入力の形が変わった。
- [ ] **Step 4: KD-2 を直してテストを書く**
  - `kd_2_explains_a_cast_from_exile_rewound_into_exile`：作り物の不一致でよい。古い状態はスタックの一番上にその呪文があり、戦場に Test Overseer がある。新しい状態はそのカードが追放の最後にある。
  - `kd_2_not_into_exile_without_an_overseer`：同じものから Test Overseer を除くと、説明されない。
- [ ] **Step 5: テストを回す**
  - 実行：`cargo test -p mettle-core` と `cargo test -p mettle-parity`
  - 期待：すべて通る。
- [ ] **Step 6: コミット**
  - 例：`mettle-core: a cast from exile that is reversed keeps its link; KD-2 for a card back in exile; state hash version 10 (CR 733.1, 400.7)`

### Task 2: core の軽微な修正（core M1、M3、M-10 の core 側）

**Files:**
- Modify: 次の 3 か所で、「自分のパーマネント」を領域で判定しているところを `self.on_battlefield(..)` に変える（CR 702.26b）。
  - `crates/mettle-core/src/procs/activate.rs`（約 30 行目、`check_action`）
  - `crates/mettle-core/src/procs/priority.rs`（約 116 行目）
  - `crates/mettle-core/src/procs/mana.rs`（約 39 行目、`payable`）
- Modify: `crates/mettle-core/src/card/mod.rs`（約 879〜889 行目、`records_casts_of` の doc）
  - 古い engine はプール全体で判定し、mettle-core はゲームのカードだけで判定する、と正しく書く。
- Modify: `crates/mettle-core/src/decision.rs`（約 217 行目）：「plan E4e まで出さない」という古い説明を今の状態に直す。
- Test: `crates/mettle-core/src/procs/activate.rs`（または `effect/costs.rs` の `a_phased_out_hoarder_is_not_asked_for` の隣）。

**決めたこと:**
- core M2（`Eff::Cast` が集合の最初の 1 枚しか唱えない）は、コードを変えずに Q55 に書く（Task 5）。
  - `lower` で拒むと、リンクの集合（Test Scepter）まで拒むことになる。
  - 1 枚ずつ唱える実装は、古い engine（同じく最初の 1 枚）と違う振る舞いを足すことになる。
- 3 か所の変更で、出す選択肢が一つでも変わってはいけない。位相の外にあるパーマネントは、もともと戦場の一覧から外れているため。

- [ ] **Step 1: 失敗するテストを書く**
  - `a_phased_out_permanents_ability_is_refused`：位相の外にあるパーマネントの起動型能力について、`check_action` が空でない拒否を返す（CR 702.26b）。
- [ ] **Step 2: 失敗を確かめる**
  - 実行：`cargo test -p mettle-core -- a_phased_out_permanents_ability_is_refused`
  - 期待：FAIL（拒否が空）。
- [ ] **Step 3: 3 か所を直し、doc を 2 か所直す**
- [ ] **Step 4: テストを回す**
  - 実行：`cargo test -p mettle-core` と `cargo test -p mettle-parity --test suite`
  - 期待：すべて通る。smoke の数は変わらない。
- [ ] **Step 5: コミット**

### Task 3: 不一致を隠しうる KD の判定を狭める（parity I-1、I-3、M-1、M-2、M-5）

**Files:**
- Modify: `crates/mettle-parity/src/known.rs`（`kd_21`、`shows_only_triggers`、`kd_18` の Drew 形、`kd_23`）
- Modify: `crates/mettle-parity/src/run.rs`（`new_departed_sentinel` に LKI のパワーを持たせる。`copy_left_first` のコメント）
- Test: `crates/mettle-parity/tests/known_e4e.rs`、`known.rs` の単体テスト

**Interfaces:**
- Produces: `pub const BLUE_SOURCES: &[&str]` と `pub const MANA_SOURCES: &[(&str, u32)]`（名前と、1 回の起動で出る最大のマナの量）。どちらも `known.rs` に置き、`PHYREXIAN_SPELLS` と同じようにプールと照合するテストを付ける。
- Changes: `Divergence::new_departed_sentinel` の型を `Option<(u8, u32)>`（コントローラーと LKI のパワー）にする。

**決めたこと:**
- **KD-21（I-1）**：Priority 形に、次の二つの条件を足す（`old` は `new` と等しい）。
  - そのプレイヤーのマナ・プールに青が 0。
  - そのプレイヤーが `BLUE_SOURCES` のパーマネントをアンタップ状態でコントロールしていない。マナ能力にタップが要らない発生源は、タップ状態でもコントロールしていないこと。

  ChooseSymbolPay 形はそのまま。
- **`shows_only_triggers`（I-3）**：Priority どうしの場合、ラベルの比較を、誘発の多い側（`old_has`）が決まった後に移す。受け入れるのは次のどちらかだけ。
  - ラベルが等しい。
  - 誘発の少ない側のスタックが空で、`priority_with_more_sorcery_actions(多い側, 少ない側)` が真。
- **KD-18 の Drew 形（M-1）**：次の二つを足す。
  - `source.name == SENTINEL` を確かめる。
  - 払う人が出せるマナが LKI のパワーより少ないことを要る。出せるマナは、プールの合計に、アンタップ状態の `MANA_SOURCES` の量を足したもの。
- **KD-23（M-2）**：mettle-core の Priority の `(player, decider)` を確かめる。
  - その下のスタックが空なら、アクティブ・プレイヤーであること。
  - そうでなければ、古い側の `(o.player, o.decider)` と等しいこと。
- **`copy_left_first`（M-5）**：コードは変えない。一度の同時の離脱と、続けて行われた状況起因処理の二つのパスとを区別できないことを、コメントに正しく書く。Testing Strategy にも書く（Task 5）。

- [ ] **Step 1: 失敗するテストを書く**（すべて、狭める前は誤って説明されてしまう例）
  - `kd_21_not_with_an_untapped_blue_source`：`probe_game` の不一致の、そのプレイヤーの戦場にアンタップの Island を足す → 説明されない。
  - `kd_21_not_with_blue_in_the_pool`：同じく、プールに青 1 → 説明されない。
  - `shows_only_triggers_refuses_extra_options_on_the_side_with_more_triggers`：作り物。誘発の多い側に起動のラベルが 1 つ多い → KD-14 にも KD-24 にも説明されない。
  - `kd_18_drew_not_when_the_payer_could_pay`：払う人に LKI のパワー以上のマナがある → 説明されない。
  - `kd_23_not_when_priority_goes_to_another_player`：mettle-core の Priority の player を変える → 説明されない。
  - `blue_sources_are_the_pools` と `mana_sources_are_the_pools`：e4e のプールでマナ能力を持つカードと表とを照合する。
- [ ] **Step 2: 失敗を確かめる**
  - 実行：`cargo test -p mettle-parity --test known_e4e` と `cargo test -p mettle-parity --lib`
- [ ] **Step 3: 上の決めたことのとおり実装する**
- [ ] **Step 4: テストを回す**
  - 実行：`cargo test -p mettle-parity`
  - 期待：すべて通る。今までの KD-14、KD-18、KD-21、KD-23、KD-24 の、実際のゲームを使ったテストも通る。
- [ ] **Step 5: コミット**

### Task 4: parity の判定とテストの残り（parity M-3、M-4、M-6〜M-12）

**Files:**
- Modify: `crates/mettle-parity/src/run.rs`（`died` の判定、`held_attachments`、`rejoined`）
- Modify: `crates/mettle-parity/src/known.rs`（KD-20、KD-22、`first_entered_since`、`left_since`、`cr` 欄）
- Modify: `crates/mettle-parity/src/cards.rs`（`e4e_pools_line_up`、モジュールの doc）
- Modify: `crates/mettle-parity/src/decks.rs`（doc）、`crates/mettle-parity/src/snapshot.rs`（約 805 行目のコメント）
- Modify（必要なときだけ）: `crates/mettle-core/src/game.rs` などに、読むだけの公開の関数 `pub fn attached_to(&self, id: ObjectId) -> Option<ObjectId>` を足す。
- Test: `crates/mettle-parity/tests/known_e4e.rs`、`cards.rs` のテスト

**決めたこと:**
- **M-6**：`died` は「クリーチャーだったか」を、`toughness > 0` ではなく、離れる前の要約の `power.is_some()`（要約と同じ判定）で決める。
- **M-7**：`held_attachments` と `rejoined` は、最後の `Attached` イベントではなく、mettle-core の状態の「何についているか」を読む。公開の関数がなければ、上の `attached_to` を足す。
- **M-3**：
  - KD-22 のラベルが等しい形は、再び加わった付けられているものの番号を除いた後の detail が等しいことを要る。
  - KD-20 にも、同じ形のラベルが等しい場合を足す。
- **M-8**：`first_entered_since` と `left_since` の「何も位相に出入りしない」という説明を直す。
  - `cleanup_phased` と同じやり方で mettle-core の位相の出入りを渡し、それらのパーマネントを数えないようにする。
  - そのやり方が KD の判定の形を大きく変えるなら、doc を直すだけにして、Testing Strategy に限界として書く（Task 5）。
- **M-9**：KD-21 の `cr` を `"119.8, 107.4f"`、KD-23 の `cr` を `"702.24a, 603.4, 702.26b"` にする。
- **M-10**：`cards.rs` と `decks.rs` のモジュールの doc を E4e まで、`snapshot.rs` の「plan E4e まで」を今の状態に直す。
- **M-11**：`e4e_pools_line_up` に、`e4d_pools_line_up` と同じトークンの確認を足す（トークンの名前と順序、古いプールのトークン、Copy トークンの位置）。

- [ ] **Step 1: テストを書く**
  - `kd_20_an_option_for_the_held_attachment_is_explained` と `kd_20_not_an_option_for_another_card`（M-4、作り物）
  - `kd_20_equal_labels_at_shifted_places_are_explained`（M-3）
  - `kd_22_not_with_a_different_detail`（M-3）
  - `kd_24_a_reflection_copy_of_a_mourner_is_explained`（M-12、ゲームか作り物）
  - `died` のテスト `a_creature_that_dies_at_zero_toughness_is_a_creature`（M-6）
- [ ] **Step 2: 失敗を確かめる**
  - 実行：`cargo test -p mettle-parity`
- [ ] **Step 3: 上の決めたことのとおり実装する**
- [ ] **Step 4: テストを回す**
  - 実行：`cargo test -p mettle-parity` と `cargo test -p mettle-core`
  - 期待：すべて通る。e4e-smoke の固定した数（62/52/6/3/6）は変わらない。
- [ ] **Step 5: コミット**

### Task 5: ゲートと文書

**Files:**
- Modify: `docs/12 Open Questions.md`
- Modify: `docs/08 Testing/Testing Strategy.md`
- Modify: `docs/superpowers/plans/2026-12-23-engine-e4e-player-rules-exile.md`（Execution notes に、この計画への一行）
- Modify: この計画の Execution notes

**決めたこと:**
- ゲートは controller が回す。release でビルドし、e4a、e4b、e4c、e4d、e4e を `--threads 16` で一つずつ、バックグラウンドで回す。
- 期待：どれも説明のない不一致は 0 で、上限で止まるゲームは前と同じ（e4b 1、e4c 4、e4d 4、e4e 2）。決定の数と KD の数が変わったら、その数で文書を直し、変わった理由を Execution notes に書く。
- 文書の変更：
  - **Q54(c)**（parity I-2）：次の文を足す。「E4b から（Test Purge と Test Mourner）、効果の後の状態も違う。先のプレイヤーが生け贄に捧げたパーマネントの、戦場を離れたときの誘発は、後のプレイヤーの生け贄を見ない（CR 101.4、603.10a）。」
  - **Q55 の E4e の節**：次の三つを足す。
    1. 解決中に唱えたカードのコピーを巻き戻すと、唱える機会が失われる（CR 733.1、707.12、704.5e）。
    2. その turn に唱えた呪文の記録が、mettle-core ではゲーム単位、古い engine ではプール単位である（core M1、項目 (11) の隣）。
    3. `Eff::Cast` が集合の最初の 1 枚しか唱えない（CR 707.12a、core M2）。
  - **Testing Strategy**：
    - KD-2 の項に、追放に戻る形を足す。
    - KD-21 の項に、青マナの確認を足す。
    - KD-14 のログの経路に、向きの規則を足す。
    - 作り物の不一致でしか試していない形の一覧（KD-18 Paid、KD-21 ChooseSymbolPay、KD-22 の選択肢、KD-20 の Decision）を足す。
    - `copy_left_first` の限界（M-5）と、M-8 で doc だけにした場合はその限界を書く。
    - ゲートの数が変わったらその数を書く。
- `mettle dev cr-check` と `py -3 -I tools/vault/check_links.py docs` が通ること。

- [ ] **Step 1: release でビルドし、ゲートを一つずつ回す**（controller）
- [ ] **Step 2: 文書を直す**
- [ ] **Step 3: 確認**
  - 実行：`cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`./target/release/mettle dev cr-check`、`py -3 -I tools/vault/check_links.py docs`
  - 期待：すべて通る。リンクの確認は出力が空。
- [ ] **Step 4: コミット**

## Execution notes

subagent で 1 タスクずつ実装とレビューを回した。ブランチは `fix/engine-e4e-review`（main の 5b475c0 から）、計画のコミットは de71fd0。

### タスクとコミット

- Task 1（追放から唱えた呪文の巻き戻しとリンク、KD-2、状態ハッシュの版 10）：30f0e44、2c3301d
- Task 2（フェイズ・アウトしたパーマネントの能力の拒否、doc）：2ab404a
- Task 3（KD-18、KD-21、KD-23、誘発の余分の形、ソーサリーの速さの規則）：7005bf4、e44ab06、6907bae
- Task 4（parity の残りの軽微な指摘とテスト）：3f7479e、8ce1f3a
- Task 5（ゲートと文書）：572d3d5、7b47763。ゲートの数はこの節に書き足したコミット
- 最終レビュー（Opus、Critical 0、Important 0、Minor 4）の修正：114ec03

### 裁定

- 状態ハッシュの版はここで 10 にし、未着手の E4f の計画は 11 に書き直した。`CastInfo` に `exiled_as` が増えたため。
- KD-2 の追放に戻る形は、Test Overseer に加えて、最後の入力が投了であることも求める（レビューの指摘で狭めた）。投了のない巻き戻しは説明のつかないずれになる。
- mettle-core に読み取り専用の `StackItem::source_lki_power` を足した。parity が KD-18 で最後の情報のパワーを読む方法がほかにないため。
- KD-18 の `source.name` の確認はやめた。去った発生源の名前は `?` で、Sentinel であることは能力のカードから分かるため。
- KD-21 は、本人の Test Overseer の下ではマナがまったくないことを求める。どの色のマナでも {U/P} を払えるため。
- KD-23 の優先権は、スタックに何があってもアクティブ・プレイヤー（CR 117.3b）。計画の「スタックが空でなければ古い側」を置き換えた。
- 計画が指示した `priority_with_more_sorcery_actions` は、`PlayLand` と `Cast` だけを許していた。ソーサリーの速さの起動型能力（CR 602.5d、702.6a）を拒み、インスタントと瞬速の呪文を受け入れるので、本当のソーサリーの速さの規則に直した。余分の少ない側がアクティブ・プレイヤーのメイン・フェイズの優先権で、スタックが空であることも求める。KD-14 の状態の道と KD-10 にも同じ規則を使う。
- インスタントの速さの呪文の拒否リストは、IR から導くソーサリーの速さの許可リストに替えた。プールの外のカードで開いたままにならないため。
- M-6（去ったクリーチャーの判定）は、計画の「`power.is_some()`」だけにせず、古い側の toughness > 0 との OR にした。Test Opal がクリーチャーにしたエンチャントは、要約にパワーが出ないため。
- M-7 は、付き先を今の状態から読む形にした。古い付き先の場合そのものは、`crates/mettle-parity/src/run.rs` の `an_unattached_equipment_has_no_host` がテストする（8ce1f3a で追加）。
- M-8 は doc だけにせず直した。フェイズ・インしたものは入ったと数えず、フェイズ・アウトしたものは離れたと数えない。名前は最後に一致した判断の時点の見え方で取る。
- 最終レビューの Minor 4 件は 114ec03 でまとめて直した。KD-2 の追放に戻る形は、Test Overseer の操作者が呪文の操作者と同じであることも求める。KD-14 の状態の道は、最後に一致した判断のあとでフェイズ・アウトした見張り役（Test Mourner、Test Opal、Test Humbler）を数えない。どちらも判定を狭めるだけなので、e4e と e4d をこのコミットで回し直した。

### ゲート

release でビルドし、`--threads 16` で一つずつ回した。どれも 3,460 局、説明のつかないずれは 0 で、E4e の終わりと同じ数になった。

- 8ce1f3a（Task 4 の終わり）で回した組：
  - e4e：5,208,801 判断、説明のついたずれ 235、上限で止まった局 2（264.6 秒）
  - e4d：5,237,105 判断、259、4（375.4 秒）
  - e4c：4,798,504 判断、89、4（169.8 秒）
  - e4b：4,441,992 判断、41、1（289.1 秒）
  - e4a：4,749,739 判断、45、0（145.5 秒）
  - e3b：5,168,439 判断、8、0（178.0 秒）
  - e3：8,164,813 判断、12、0（365.4 秒）
  - e2：13,573,681 判断、15、0（1,117.6 秒）
- 114ec03（最終レビューの修正）で回し直した組：
  - e4e：5,208,801 判断、235、2（264.3 秒）
  - e4d：5,237,105 判断、259、4（361.0 秒）
- e4e の KD ごとの当たり：KD-1 7、KD-5 39、KD-11 52、KD-14 13、KD-15 93、KD-16 6、KD-17 7、KD-18 2、KD-20 4、KD-21 9、KD-22 1、KD-23 1、KD-24 1。判定を狭めた KD-14、KD-18、KD-21、KD-23、KD-24 の当たりは、前の e4e ゲートと同じ。
- E1 は回していない。土地だけの組で、この修正はそこに触れないため。

### E4f への引き継ぎ

- プールと突き合わせるリスト（`BLUE_SOURCES`、`MANA_SOURCES` など）と、ソーサリーの速さの許可リスト（`SORCERY_SPEED_SPELLS`、`SORCERY_ABILITIES`）は E4e のプールから導いている。E4f の新しい組は、自分のプールから導くか、これを広げる。
- E4f で記憶した id を書き換えるときは、`Links::replace` が使える（CR 400.7j）。
- 照合で見えない振る舞いは Q54 (c) と Q55 に書いた。
