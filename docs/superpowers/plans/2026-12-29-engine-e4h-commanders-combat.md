---
type: plan
status: complete
tags: [engine, fork]
updated: 2026-12-29
---

# エンジンのコアの作り直し E4h「検証済みのデッキの統率者と戦闘」 実装計画

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `mettle-core` に、4つの検証済みのデッキの統率者と戦闘のカードの仕組みを入れる。10 枚のカードが受け付けられ、古いエンジンと判断ごとに一致する。
- 攻撃の誘発と、攻撃している状態で出るトークン、戦闘中の条件、追加の戦闘フェイズ（Najeela, the Blade-Blossom。CR 508.3a、508.4、500.8）
- プレイヤーへの戦闘ダメージの誘発、墓地のカードの対象、このターンに唱えてよい（Silas Renn, Seeker Adept。CR 510.3a、601.3）と、このターンに戦闘ダメージを与えられた相手の数（Tymna the Weaver）
- 公開と、ライブラリーの一番上の条件（Thrasios, Triton Hero。CR 701.20a）
- タップ、タップかアンタップ（Pestermite）、モードを持つ誘発（Deceiver Exarch。CR 603.3c、700.2b）、明滅（Displacer Kitten）
- 覚えたトークンのコピー（Kiki-Jiki, Mirror Breaker）、誘発型能力を持つコピーの例外（Heat Shimmer。CR 707.9a）、各ターンの2枚目を引いたとき（Faerie Mastermind）

照合は2つの材料で行う。
- 合成のカード：E4g の 156 枚に、E4h の仕組みを持つ作り物のカード 11 枚を加えた 167 枚。
- 実在のカード：E4g の実在の組と同じ作り方で、受け付けるカードが 128 枚から 138 枚に増える見込み。6体の統率者がすべて受け付けられ、2つのデッキがパートナーの組になる。

**Architecture:**
- **ターンの記録は `TurnState` が持つ。**
  - 追加の戦闘フェイズの数、このターンに戦闘ダメージを与えられたプレイヤー、プレイヤーごとの引いた枚数を足す。どれもターンの始めに消える。
  - ループの鍵は古いエンジンの選び方を写す（決めたことの 14）。
- **攻撃している状態で出ることは、宣言とは別の道にする**（S2）。
  - トークンを作ってから、新しい判断 `ChooseAttacked` で攻撃先を決め、`Event::EnteredAttacking` を記録する。宣言ではないので、攻撃の誘発は起きない（CR 508.3a、508.4）。
- **追加の戦闘フェイズは数で持ち、戦闘終了ステップの終わりに足す**（S3）。
  - 先に足すと、攻撃がないときにステップを飛ばす処理（`skip_steps`）が、追加の戦闘のステップまで消してしまう。
- **墓地の対象と「このターンに唱えてよい」は、今の対象と唱える流れを広げる**（S5）。
  - 対象の候補に墓地のカードを足す。許可は (カード, プレイヤー) の列で持ち、優先権の行動に墓地から唱えることを足す。
- **モードを持つ誘発、誘発を持つコピーの例外は、今の仕組みをつなぐ**（S8、S10）。
  - 呪文のモードの絞り込みを誘発の定義にも持たせる。コピーとして出ること（E4e）の、与えた能力の枠を、トークンのコピーにも使う。
- **照合は古いエンジンの順を写す**（設計 §4.2 の B1）。CR に反し、照合で見えるものは KD-30 以降にする（決めたことの 16）。

**Tech Stack:** Rust 1.99.1 のワークスペース。
- mettle-core の依存は変えない（serde、smallvec、thiserror、rand_chacha 0.10、rand_core 0.10、mettle-types、mettle-cards）。
- mettle-parity の依存も変えない。

**Spec:** `docs/superpowers/specs/2026-12-09-engine-core-design.md` の §5.10 の 4（残りの規則を、合成の IR カードと検証済みのデッキで一致させる）。次の節に従う。
- §5.9 の「比べるときのカードデータ」：DB と `cards/defs` を固定し、ゲートの数を DB の版とともに書く。
- §5.2 の部品の表と寿命の決まり：ターンの記録は `TurnState` の部品が持ち、外からは部品の関数で変える。
- §6 の 5：二重の実装をしない。攻撃している状態にする所、戦闘ダメージの記録、墓地から唱えられるかの判定は1つずつにする。

関係する計画は次のとおり。
- E4f の計画 `docs/superpowers/plans/2026-12-25-engine-e4f-commander-real-cards.md`：決めたことの 1 が E4h の範囲を決めた。決めたことの 11（外の「タップ状態で」）は、この計画で KD になる。
- E4g の計画 `docs/superpowers/plans/2026-12-27-engine-e4g-mana-lands.md`：形の手本。Execution notes の「持ち越し」の、E4h とした項目をこの計画の Task 1 と Task 2 で行う。
- E4e（P1〜P13）、E4d（N1〜N17）、E4c（M1〜M14）、E4b（L1〜L14）、E4a（K1〜K11）、E3b（J1〜J13）、E3a（H1〜H16）、E2（G1〜G12）の計画。

E4h に回った課題は `docs/12 Open Questions.md` の Q47 と Q55 の「E4h」の項目にある（決めたことの 1 で振り分ける）。

## Global Constraints

- ADR-0004：判断の状態機械。
  - エンジンは合法な選択肢だけを出し、CR がプレイヤーに与える選択を黙って自動で決めない。断る選択肢は 0 番（設計 §3、§5.5）。
  - 選択肢が1つの判断と、聞かない判断は、古いエンジンと同じにする。たとえば次のとおり。
    - 攻撃している状態で出るトークンの攻撃先は、相手が1人で、プレインズウォーカーがなければ聞かない（S2）。
    - モードを持つ誘発は、合法なモードが1つでも `ChooseMode` で聞く。墓地の対象は、候補が1枚でも `ChooseTarget` で聞く（S5、S8）。
    - 「タップかアンタップ」は、パーマネントの今の状態によらず、両方を出す（S8）。
    - Tymna の「X 点のライフを払ってもよい」は、X が 0 でも聞き、X がライフより大きければ聞かない（S6）。
  - 判断の CR の文字列は、古いエンジンと同じにする（照合が写しの `cr` を比べる）。`508.4`、`601.2c`、`603.3b`、`608.2d`、`700.2b`、`701.22a`。
- ADR-0005：試合の動きと出力のバイト列に、HashMap の反復順、浮動小数点、壁時計を使わない。
  - BTreeMap か並べた Vec を使う。
  - `mettle dev parity` の標準出力に時間を入れず、経過時間は標準エラーに `elapsed: <秒>s` と出す。
- CR の番号を引用し、`docs/_external/cr-lf.txt`（2026-06-19 版）で確かめる。`./target/release/mettle dev cr-check` が通ること。
- `unsafe` は使わない（ワークスペースで forbid）。
- ツールチェーンは 1.99.1。Windows（MSVC）と WSL の両方で通す。WSL では `CARGO_TARGET_DIR=$HOME/mettle-target` を使う。
- 手元のテストは `cargo test --workspace`。
  - `cargo fmt --all --check` と `cargo clippy --workspace --all-targets -- -D warnings` も通す。
  - 公開の型はすべて `Debug` を持つ。
  - テストでも `unwrap()` と `expect` を使わない（`unwrap_or_else(|e| panic!("{e}"))`）。
- 古いエンジンは凍結する。`crates/kiln-engine` と `crates/mettle-policy` は変えない。`tests/fixtures/synthetic-ir-cards.yaml` も変えない（古いエンジンの `m3_test_set` とゴールデンが読む）。
- mettle-core が依存するのは mettle-types、mettle-cards、rand_chacha、rand_core、serde、smallvec、thiserror だけ。mettle-data、mettle-library、kiln-engine には dev-dependency でも依存しない（設計 §5.1）。
- 公開する API は、この計画の Interfaces に `pub` と書いたものと、E1〜E4g のものだけ（設計 §5.8）。
  - 状態の部品の項目は非公開にし、部品の外からは部品の `pub(crate)` の関数でしか変えない（設計 §5.2）。
  - 状態のハッシュは derive で取る。
- `Game` は `Send + Sync` のまま（`SharedView` が `Arc<Game>` を持ち、テストが確かめている）。
- 実行中に文字列を比べない（設計 §5.3）。
- 二重の実装をしない（設計 §6 の 5）。
  - 特性を読むのは `Game::chars` だけ。
  - 攻撃している状態にするのは `declare_attacker` と、新しい `enter_attacking` の2つ。どちらも `Combat` の部品の関数を通す。
  - 戦闘ダメージを与えられたプレイヤーを記録するのは `deal_damage` の1か所（統率者ダメージの記録の横）。
  - 墓地から唱えられるかの判定は、手札と統率領域と同じ `cast_refusals` を通し、領域の許可だけを足す。
- カードの書き方（IR、`cards/defs` の YAML、シナリオの形）は変えない。
  - mettle-core のテストは合成のカードだけを使う。E4h の作り物のカードは、新しいファイル `tests/fixtures/synthetic-combat-cards.yaml` に置く（決めたことの 2）。
  - `testing.rs` は `#[cfg(test)]` なので、それを使う mettle-core のテストは `src/procs/*_tests.rs` と `src/card/lower_tests.rs` に置く（E4g の裁定 R-1a）。
  - 実在のカードの名前は、コードとテストで参照してよい（`docs/06 Card Data/Legal & Licensing.md`）。Oracle の文章は書かない。KD の再現テストは、作り物のカードで書く。
  - mettle-parity の実在のカードの組は、手元のカード DB（`METTLE_CARD_DB`、なければ `data/cache/current`）だけを読む。DB はコミットしない。DB がないときの振る舞いは E4f のまま（テストは `skipping: no card DB` で通り、CLI は終了コード 2）。
  - WotC、Scryfall、MTGJSON の内容はコミットしない。
- 古いエンジンの振る舞いのうち、CR に反し、照合で見えるものはまねない。
  - `crates/mettle-parity/src/known/` に、CR の根拠と再現するテストとともに載せる（設計 §5.9。Task 2 でファイルを分ける）。
  - 番号は KD-30 から。起こりうるものは決めたことの 16 に挙げる。ゲートで見つかったら、Task 9 の手順で足す。
  - 照合で見えない違いは、決めたことの 16 に書き、Q55 に、それが見えるようになる計画とともに記録する（Task 9）。
- Accepted の ADR と矛盾させない。
  - vault の文書は frontmatter（`type`、`status`、`tags`、`updated`）と `[[リンク]]` を守る。
  - 見つけたことは `docs/12 Open Questions.md` に書く。
- `lower` の拒否の理由は `(plan E4)` のままにする（E4f の決めたことの 1）。
- 速さ：E4h の終わりで、e2 の遅い設定（`p3-x100-land400-pass300-keep700-concede0-random`、`--threads 1`）が、同じ機械で測った E3b の終わりの木（64ea875）より 10% を超えて遅くならないこと（Task 9）。
- ブランチ `feat/engine-e4h` を `main` から切り、タスクごとにコミットする。
  - push と PR は、ユーザーが頼んだときだけ行う。
  - コミットメッセージの最後に `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` を付ける。

## Review Focus

- **4人の試合で、攻撃している状態で出るトークン。** P1 のターンで、P1 の Test Blossom（Najeela の形）が P2 を攻撃する。誘発の `May` に `Yes` と答える。
  - 期待：
    - Warrior のトークンが出て、P1 に `ChooseAttacked`（CR `508.4`）を聞く。選択肢は P2、P3、P4 の順。
    - トークンは宣言されていないので、Test Blossom はもう誘発しない（CR 508.3a）。
    - 2人の試合なら聞かずに P2 を攻撃する。P3 が投了していれば、P2 と P4 だけを出す。
  - テスト：Task 3 の `a_token_entering_attacking_asks_which_player_in_a_pod`、`a_token_entering_attacking_does_not_trigger_attacks`。
- **攻撃のない戦闘で起動した追加の戦闘。** P1 が戦闘開始ステップで Test Blossom の起動型能力を起動し、どのクリーチャーでも攻撃しない。
  - 期待：最初の戦闘はブロック・ステップとダメージ・ステップを飛ばす（CR 508.8）。追加の戦闘は、戦闘開始から戦闘終了まですべてのステップを持つ。その後にメイン・フェイズは1つだけ（IR に追加のメイン・フェイズがない。決めたことの 5）。
  - テスト：Task 3 の `an_extra_combat_survives_a_combat_with_no_attackers`。
- **墓地から唱えてよいカードの時期と終わり。** Test Seeker（Silas の形）が P2 に戦闘ダメージを与え、P1 の墓地の Test Lens を対象にする。
  - 期待：
    - 戦闘中は `Cast Test Lens` が出ない（ソーサリーの時期）。戦闘後のメイン・フェイズで、手札と統率領域のカードの後、戦場の能力の前に出る。
    - 次のターンには出ない（CR 514.2）。墓地を離れて戻ったカードには出ない（CR 400.7）。
    - アーティファクト・土地は対象にできるが、唱えられない（CR 305.9）。
  - テスト：Task 4 の `a_permitted_graveyard_card_is_cast_at_its_usual_time`、`the_permission_ends_with_the_turn_or_a_move`、`an_artifact_land_is_targeted_but_not_cast`。
- **戦闘ダメージを与えられた相手が 0 人の Tymna と、ライフが足りない Tymna。**
  - 期待：
    - X が 0 でも `Optional { kind: IfDoes }`（CR `608.2d`）を聞く。`Yes` でもライフは減らず、引かない。
    - X がライフより大きければ聞かず、引かない（CR 119.4）。
    - 戦闘ダメージを受けた後に投了した相手も数える（古いエンジンと同じ）。
  - テスト：Task 4 の `tymna_asks_even_when_no_opponent_was_dealt_damage`、`tymna_does_not_ask_when_the_life_is_short`、`a_departed_opponent_still_counts`。
- **合法なモードが1つか 0 の、モードを持つ誘発。**
  - 期待：
    - 相手がパーマネントを持たなければ、Test Exarch（Deceiver Exarch の形）の `ChooseMode`（CR `700.2b`）は、アンタップのモードだけを出して聞く。
    - どのモードにも合法な対象がなければ、`TriggerRemoved` を記録し、何も聞かない（CR 603.3c）。
  - テスト：Task 5 の `exarch_offers_only_modes_with_a_target`、`a_modal_trigger_with_no_legal_mode_is_removed`。

---

## 決めたこと（設計がこの段階について決めていないこと）

1. **E4h の範囲。**
   - 入れるもの：Goal の 10 枚の仕組み。カードごとの、今の mettle-core の拒否は次のとおり（2026-12-29 に読んだもの。最初の拒否の後に当たるものも、順に書く）。

     | カード | 今の拒否 |
     | --- | --- |
     | Thrasios, Triton Hero | ability 0：効果「公開する」、条件「ライブラリーの一番上が〜なら」 |
     | Tymna the Weaver | ability 1：量「このターンに戦闘ダメージを与えられた相手の数」 |
     | Silas Renn, Seeker Adept | ability 1：誘発「プレイヤーに戦闘ダメージを与えたとき」、戦場の外のカードの対象、効果「このターンに唱えてよい」 |
     | Najeela, the Blade-Blossom | ability 0：誘発「攻撃したとき」、攻撃している状態で出るトークン。ability 1：絞り込み「攻撃している」、効果「追加の戦闘フェイズ」、条件「戦闘中」 |
     | Pestermite | ability 2：効果「タップかアンタップ」 |
     | Deceiver Exarch | ability 1：モードを持つ誘発、効果「タップ」 |
     | Displacer Kitten | ability 0：効果「明滅」 |
     | Kiki-Jiki, Mirror Breaker | ability 1：トークンのコピーを覚えること |
     | Heat Shimmer | ability 0：キーワードでないコピーの例外（誘発型能力） |
     | Faerie Mastermind | ability 2：誘発「各ターンの2枚目を引いたとき」 |

   - E4h の終わりで受け付ける実在のカードは、159 枚のうち 138 枚の見込み（128 枚に 10 枚を足す）。受け付けた数は Task 8 で測り、Execution notes に書く。
   - E4g の Execution notes の「持ち越し」の、E4h とした項目（決めたことの 17）。
   - 入れないもの：
     - E4i の仕組み（E4f の決めたことの 1）。
     - **R-a（CR 614.6）は、乗り換えの後へ移す**（Q47 と Q55 は E4h としていた）。効果が戦場に出すカードの「代わりに」を、移動の場所で行うこと。
       - E4h のカードは要らない。Displacer Kitten の明滅と Thrasios の移動は、どちらも効果の最後の指示なので、その場で行っても後で行っても、判断の順と終わりの状態は同じ。
       - 照合では説明できない。フェッチランド（E4f の実在の組、E4h の合成の組の Test Fetch と Test Shock Grave）では、古いエンジンはショックランドをライブラリーに残したまま切り直し、その後で「代わりに」が戦場に出す。その場で行うと、切り直すライブラリーの枚数が変わり、乱数の消え方が変わる。だから、後に引くカードがすべて違ってくる。KD で狭く説明できない。
       - 今の、外の効果の後で行う形（両方のエンジンが同じ）のままにし、Q47 と Q55 に乗り換えの後の課題として書く（Task 9）。
     - Najeela の IR の追加の戦闘フェイズには、追加のメイン・フェイズがない（カードの文章と CR 500.8、505.1a にはある）。両方のエンジンが IR のとおりに動くので、照合では見えない。IR を直すのはカードの書き方の変更なので、乗り換えの後の課題として Q55 に書く。
     - プレインズウォーカーを攻撃先にすること。プレインズウォーカーは E4i（Jace, Wielder of Mysteries）。`ChooseAttacked` はプレイヤーだけを持つ。
     - 誘発の絞り込みの中の「攻撃している」「タップ状態の」（決めたことの 3）。
     - 墓地のカードの「このターンに唱えてよい」以外の、墓地から唱える許可（フラッシュバック、脱出の類）と、追放から唱えてよい（Eternal Scourge は E4i）。
2. **E4h の合成のカードは 11 枚。** 新しいファイル `tests/fixtures/synthetic-combat-cards.yaml` に、`parse_synthetic` の形で、下の順に置く。新しいプールの DefId は 0〜155 が E4g の 156 枚（同じ順）、156〜166 がこの 11 枚、167 以降がトークンの定義（E4g と同じ作り方）。
   - 名前は作り物。能力の IR は、表の実在のカードの `cards/defs` の YAML をそのまま写す（Oracle の文章は書かない）。コスト、型、P/T は表のとおり。
   - それぞれのカードは、その仕組みを入れる課題でファイルに足す。ファイルにあるカードは、いつも mettle-core と古いエンジンの両方が受け付ける。

     | DefId | 名前 | コスト | 型 | P/T | IR の元 | 課題 |
     | --- | --- | --- | --- | --- | --- | --- |
     | 156 | Test Blossom | `{2}{R}` | Legendary Creature — Human Warrior | 3/2 | `najeela-the-blade-blossom.yaml` | 3 |
     | 157 | Test Weaver | `{1}{W}{B}` | Legendary Creature — Human Cleric | 2/2 | `tymna-the-weaver.yaml` | 4 |
     | 158 | Test Seeker | `{1}{U}{B}` | Legendary Creature — Human Wizard | 2/2 | `silas-renn-seeker-adept.yaml` | 4 |
     | 159 | Test Triton | `{G}{U}` | Legendary Creature — Merfolk Soldier | 1/3 | `thrasios-triton-hero.yaml` | 5 |
     | 160 | Test Pester | `{2}{U}` | Creature — Faerie Rogue | 2/1 | `pestermite.yaml` | 5 |
     | 161 | Test Exarch | `{2}{U}` | Creature — Phyrexian Cleric | 1/4 | `deceiver-exarch.yaml` | 5 |
     | 162 | Test Kitten | `{3}{U}` | Creature — Cat Nightmare | 2/2 | `displacer-kitten.yaml` | 5 |
     | 163 | Test Shock Grave | — | Land — Island Swamp | — | `watery-grave.yaml` | 5 |
     | 164 | Test Breaker | `{2}{R}{R}{R}` | Legendary Creature — Goblin Shaman | 2/2 | `kiki-jiki-mirror-breaker.yaml` | 6 |
     | 165 | Test Shimmer | `{2}{R}` | Sorcery | — | `heat-shimmer.yaml` | 6 |
     | 166 | Test Mastermind | `{1}{U}` | Creature — Faerie Rogue | 2/1 | `faerie-mastermind.yaml` | 6 |

   - Test Shock Grave は、Thrasios とショックランドの違い（決めたことの 8、KD-30）を合成の組でも起こし、Test Fetch で探せるようにするために足す。
   - E4g までの組（`e3`〜`e4g`）は今のカードのまま変えない。
3. **攻撃の誘発**（S1）。
   - `TriggerWhen::Attacks(Filter)` を足す（CR 508.3a）。`Event::AttackerDeclared` のときにだけ、攻撃したクリーチャーごとに1回誘発する（CR 603.2c）。`EnteredAttacking` では誘発しない（CR 508.4）。
   - 絞り込みは攻撃したクリーチャーの今の特性で判じる。`this` なら、攻撃したものが源のとき。コントローラーは問わない（古いエンジンと同じ）。
   - 誘発の情報：物は攻撃したクリーチャー、プレイヤーはそれが攻撃したプレイヤー。
   - 絞り込みに「攻撃している」か「タップ状態の」を読むものがあれば拒否する（E5）。理由：古いエンジンは宣言の途中で誘発を判じる（その時、どのクリーチャーもまだ攻撃していない）。mettle-core は1体ごとに攻撃している状態にする（`procs/combat/attack.rs`）。CR 508.1k、508.1m では、すべてが攻撃している状態になってから誘発する。読まない絞り込みなら、3つとも同じ結果になる。
4. **攻撃している状態で出るトークン**（S2）。
   - `Eff::CreateToken` に `attacking: bool` を持たせる（CR 508.4）。
   - トークンはアンタップ状態で作り、`TokenCreated` を記録し（出たときの誘発はここで判じる）、その後で `Tapped` を記録せずにタップ状態にする（古いエンジンと同じ。CR 508.4 の「出るに際して」とは違うが、照合では見えない。Q55）。
   - 作った順に、トークンごとに攻撃先を決める（`Frame::EnterAttacking`）。
     - 飛ばす（攻撃していない、記録なし）：トークンが戦場を離れた、コントローラーがアクティブ・プレイヤーでない（CR 506.3b）、戦闘がない。
     - 攻撃先の候補：アクティブ・プレイヤーの相手で、試合に残っている者を、ターンの順に。0 人なら飛ばす。1 人なら聞かずにそのプレイヤー。2 人以上なら `ChooseAttacked { creature, players }`（CR `508.4`）をアクティブ・プレイヤーに聞く。表示は `<トークンの名前> attacks P<n>`（古いエンジンの `view.rs` の形）。
     - 攻撃している状態にする：`Combat` の攻撃しているものの列の後に、ブロックされていないものとして足し、`Event::EnteredAttacking { object, defending }` を記録する。宣言ではないので、攻撃の誘発は起きない。
   - `controller_of: triggering` は今の `known` を通す。攻撃したクリーチャーが解決の前に戦場を離れていたら、トークンを作らない（古いエンジンと同じ。CR 608.2h では最後の情報のコントローラーが作る。両方が作らないので照合では見えない。Q55）。`May` はそれでも聞く。
   - CR 508.8 の飛ばし：今の「宣言されたか」をやめ、「攻撃しているクリーチャーがいるか」にする（CR 508.8 と古いエンジンの `!attackers.is_empty()`）。
5. **戦闘中、攻撃している、追加の戦闘フェイズ**（S3）。
   - `Cond::InCombat`：今のステップが戦闘開始から戦闘終了まで（CR 506.1）。どのプレイヤーのターンでもよい。起動型能力の条件として、起動のときにだけ確かめる（今の `condition` のまま）。
   - 絞り込みの「攻撃している」（`Filter` の `attacking: bool`）：`Combat` の攻撃しているものの列にあること。コントローラーは問わない。効果の物の集まりと対象で受け付け、誘発の絞り込みでは拒否する（決めたことの 3）。
   - `Eff::AdditionalCombatPhase`：`TurnState` の追加の戦闘の数を1増やす（255 で止める。古いエンジンは `u8` の `+= 1`）。
     - 戦闘終了ステップが終わるとき、数が 0 より大きければ1減らし、次のステップを戦闘開始にする（新しい `Combat`）。それからの戦闘は普通のステップを持つ（CR 508.8 の飛ばしと先制攻撃のステップも今のまま）。数が 0 なら戦闘後のメイン・フェイズへ。
     - 先にステップを並べない。`skip_steps` は合うステップをすべて消すので、最初の戦闘に攻撃がないとき、追加の戦闘のステップまで消してしまう（Review Focus）。
     - 追加のメイン・フェイズは足さない（決めたことの 1）。
     - 数はターンの始めと、ターンを終える効果（`procs/ending.rs`）で 0 にする。
   - Najeela の「攻撃しているクリーチャーをすべてアンタップする」と「トランプル、絆魂、速攻を得る」は今の `Untap` と `GainKeywords` で動く（集まりは解決のときに決まる。CR 611.2c）。
6. **プレイヤーへの戦闘ダメージの誘発と、ターンの記録**（S4、S6）。
   - `TriggerWhen::DealsCombatDamageToPlayer(Filter)` を足し、`this` の絞り込みだけを受け付ける（ほかは拒否のまま。E5）。`Event::Damage { combat: true }` で、対象がプレイヤーで、源が源のときに誘発する。誘発の情報：物は源、プレイヤーはダメージを受けたプレイヤー。ダメージのイベントごとに1回（先制攻撃のステップと普通のステップで、それぞれ。CR 510.3a、603.2c）。
   - `TurnState` に、このターンに戦闘ダメージを与えられたプレイヤーを持たせる（並べたプレイヤーの集まり）。
     - `deal_damage` で記録する。戦闘ダメージで、受けるのがプレイヤーで、量が 0 より大きく、そのプレイヤーが試合に残っていて、すべてからのプロテクションで防がれないとき（古いエンジンの順）。源とそのコントローラーは問わない。
     - ターンの始めにだけ消す（ターンの中のすべての戦闘にわたる）。
     - 古いエンジンは、プールが誘発を持つときだけ記録する（速さのため）。誘発のないプールは E1 の土地だけの組で、戦闘ダメージがない。だから mettle-core はいつも記録してよい（ループの鍵も同じになる）。
   - `Qty::OpponentsDealtCombatDamageThisTurn`：記録のプレイヤーのうち、能力のコントローラーでない者の数。試合を去ったプレイヤーも数える（古いエンジンと同じ。CR 800.4a に反しない）。
   - Tymna の効果は今の `IfDoes`、`Pay` の `PayLife(Qty)`、`Draw(Qty)` で動く。量は解決のときに読む（古いエンジンは3回読むが、間で変わらない）。
7. **墓地の対象と「このターンに唱えてよい」**（S5）。
   - 対象の絞り込みの `zone: graveyard` を受け付ける（今の「戦場の外のカードの対象」の拒否を、墓地だけ外す）。
     - 候補：各プレイヤーの墓地を席の順に、それぞれの墓地は下から（古いものから）。絞り込みは、カードのオーナーを「コントローラー」として判じる。呪禁とプロテクションは見ない（古いエンジンと同じ）。
     - 判断は今の `ChooseTarget`（CR `601.2c`）。候補が1枚でも聞き、`None` はない。候補がなければ、誘発は `TriggerRemoved`（今のまま。CR 603.3d）。
     - 解決のときの確かめ（CR 608.2b）：まだ墓地にあり、絞り込みに合うこと。カードが動けば新しいオブジェクトなので外れる（CR 400.7）。
     - 照合の要約の対象は、墓地のカードを名前と領域で表す（Task 7 で確かめる）。
   - `Eff::MayCastThisTurn(ObjSet)`：集まりのカードごとに、(カード, 効果のコントローラー) の許可を足す（重なりは除かない。古いエンジンと同じ）。CR 601.3 の「唱えてよい」。
     - 許可は、カードが移動したとき（移動の流れで外す）と、クリンナップ・ステップの「ターン終了時まで」の効果とともに消える（CR 514.2）。
     - 優先権の行動：手札のカード（とその手札の能力）、統率領域の統率者の後、追放から唱えてよいカードの前に、そのプレイヤー自身の墓地の、許可のあるカード（墓地の順）の `Cast` を足す。土地は出さない（CR 305.9）。時期とコストは手札から唱えるのと同じ（今の `cast_refusals` に、墓地の許可を領域として足す）。表示は `Cast <name>`。
     - 唱え始めたときに、墓地から許可で唱えたことを記録し、コストの段がそれを読む（古いエンジンの `graveyard_casts`）。唱えた後は普通の呪文。
8. **公開と、ライブラリーの一番上の条件**（S7）。
   - `Eff::Reveal(ObjSet)`：集まりのカード（Thrasios では、オーナーのライブラリーの一番上の1枚）について、`Event::Revealed { player: 最初のカードのオーナー, objects }` を記録する。状態は変えない。集まりが空なら記録しない。
   - `Cond::TopOfLibraryMatches { who, filter }`：`who` のライブラリーの一番上のカードの表の面が、絞り込みに合うか（CR 712.8a は今の判じ方のまま）。ライブラリーが空なら偽。`If` が走るときに1回読む。
   - 一番上のカードをタップ状態で戦場に出すのは、今の `Move` と `Dest::BattlefieldTapped` で動く。土地のプレイではない（`LandPlayed` はなく、プレイした土地の数は変わらない）。`Tapped` は記録しない。
   - **ショックランドのとき**：一番上が自身の「代わりに」を持つショックランドなら、今の流れのとおり、Thrasios の効果の後で、`IfDoes` の2点のライフを聞く。mettle-core は外の「タップ状態で」を覚えていて、払ってもタップ状態で出す（E4f の決めたことの 11。CR 614.1c、616.1f）。古いエンジンはそれを忘れ、払うとアンタップ状態で出す。照合で見える（KD-30。Task 7 で足す）。
9. **タップと、タップかアンタップ**（S8）。
   - `Eff::Tap(ObjSet)`：戦場の（フェイズ・インしている）物を、集まりの順にタップする。アンタップ状態だったときだけ `Tapped` を記録する（CR 701.26a）。
   - `Eff::TapOrUntap(ObjSet)`：戦場の物が1つ以上残っていれば、`Optional { source: その最初の物, kind: TapOrUntap }`（CR `608.2d`）を効果のコントローラーに聞く。0 番がタップ（表示 `Tap`）、1 番がアンタップ（表示 `Untap`）。答えを集まりのすべてに当てる。パーマネントの今の状態によらず、両方を出す。何も変わらない選択は何も記録しない（CR 701.26a、701.26b）。
10. **モードを持つ誘発**（S8）。
    - `TriggeredDef` に、呪文と同じ `mode_masks` を持たせる（モードごとに、使う対象の枠）。今は `triggered()` が捨て、`procs/cast.rs` が空を渡している所をつなぐ。
    - 積めるか：合法なモード（そのモードの枠のすべてが `up_to` か、合法な対象を持つ）の数が `max(min, 1)` 以上。足りなければ `TriggerRemoved`（CR 603.3c、700.2b）。
    - 積む段：最初にモード。`ChooseMode`（CR `700.2b`）は、合法なモードだけを印刷の順に出し、1つでも聞く。次に、選んだモードの枠だけの対象を聞く（CR 601.2c）。
    - 誰かの投了で、選んだモードの対象がなくなったら、mettle-core は誘発を取り除く（CR 603.3d）。古いエンジンは対象のないまま積む（KD-10 の形。照合で見えたら Task 9 で KD-10 をモードの形に広げる）。
11. **明滅**（S9）。
    - `Eff::Flicker(ObjSet)`：集まりの物のうち、戦場に（フェイズ・インして）あるものを、集まりの順に追放する（今の移動。最後の情報と `follow_source` も今のまま）。その後、追放した新しい物ごとに、オーナーをコントローラーとして戦場に置く `Frame::Place`（集まりの順に処理されるよう積む）。
    - 戻すのは今の置く流れを通す：「出るに際して」の選択、オーラの付け先、自身の「代わりに」（Mox Diamond の形。外の効果の後で行う。決めたことの 1 の R-a）、タップ状態で出ること。カウンターを置いて出ることは、古いエンジンと同じく呪文の解決だけ（Q55 のまま）。
    - トークンは追放に移ったまま戻らず、状態起因処理で消える（CR 111.8）。統率者は戻るので、CR 903.9a の申し出はない。
    - Displacer Kitten の「最大1つの対象」は今の `up_to` で動く。候補があれば `ChooseTarget` の 0 番が `None`、候補がなければ聞かずに対象なしで積む。
12. **覚えたトークンのコピーと、誘発を持つコピーの例外**（S10）。
    - `Eff::CreateTokenCopy` の `keywords: Keywords` を、例外 `except: CopyExcept` と `remember: Option<名前>` に替える。
    - 例外の能力（キーワードも誘発型能力も）は、E4e のコピーとして出ることと同じく、与える面の `granted` の枠（`AbilitySlot::Granted(first + j)`、キーワードも数える）に置き、トークンのコピーの値に足す（CR 707.9a）。常在型能力の例外は拒否のまま（今のテストの `CantBeCountered` の例）。
    - Heat Shimmer の形：与えた誘発（終了ステップの開始時、これを追放する）は、トークンが戦場にある間、どのプレイヤーの終了ステップでも誘発する。源はトークン。そのトークンのコピーも、コピーの値として与えた能力を持つ（CR 707.9b）。
    - `remember`：作ったトークンを効果の文脈の覚えたもの（`ctx.remembered`）にだけ入れる。`Links` には書かない（2回起動したとき、2つ目が1つ目を上書きしないため。古いエンジンも文脈だけ）。
    - Kiki-Jiki の遅れた誘発は今の `Delayed` と `BeginningOf { End, Any }` で動く。作るときに文脈を写すので、覚えたトークンの ID はそこで決まる。次の、どのプレイヤーのものでもよい終了ステップで1回だけ誘発する（CR 603.7b）。生け贄にするのは、まだ戦場にあり、能力のコントローラーがコントロールするものだけ（CR 701.21a）。明滅したトークンは戻らないので、生け贄にされない。
    - フェイズ・アウトした覚えたトークン：mettle-core は生け贄にしない（CR 702.26b。E4g の Task 6c の `on_battlefield`）。古いエンジンは生け贄にする。4つのデッキでフェイズ・アウトさせるのは Teferi's Protection だけで、検証済みのデッキにない。照合では見えない（Q55）。
13. **各ターンの2枚目を引いたとき**（S11）。
    - `TurnState` に、プレイヤーごとのこのターンに引いた枚数を持たせる。ターンの始め（最初のターンも）に 0 にするので、開始時の手札は数えない。
    - `draw` が、カードを実際に引いたとき（置換された引くことと、空のライブラリーからの引くことは数えない）、`Drew` を記録する前に1増やす。CR 903.9b で統率領域へ行った引くことも数える（古いエンジンと同じ。CR 121.1 と 614.6 に反するが、両方が同じなので照合では見えない。Q55 の E4f の項目のまま）。
    - `TriggerWhen::Draws` に `second_each_turn: bool` を足す。真なら、引いたプレイヤーの数がちょうど 2 になった `Drew` でだけ誘発する。「3枚引く」は1回だけ誘発する（CR 121.2）。
    - Faerie Mastermind の起動型能力（各プレイヤーが1枚引く）は今の `ForEachPlayer` で動く。順はアクティブ・プレイヤーからのターンの順（CR 121.2c、101.4）。Task 6 のテストで確かめる。
14. **ターンの記録、状態のハッシュ、ループの鍵。**
    - `TurnState` に足すもの：追加の戦闘の数（決めたことの 5）、戦闘ダメージを与えられたプレイヤー（決めたことの 6）、引いた枚数（決めたことの 13）。「このターンに唱えてよい」の許可（決めたことの 7）は、クリンナップで消えるので、`TurnState` の `begin` ではなくクリンナップで消す。
    - **状態のハッシュの版は 13。** 状態の形を最初に変える課題（Task 3）が版を 13 にし、固定したハッシュ（`tests/fork.rs`）を書き直す。後の課題は同じ版で書き直してよい（E4g と同じ）。
    - **ループの鍵**（`hash_loop_key`）は古いエンジンの `loops.rs` の選び方を写す：戦闘ダメージを与えられたプレイヤーは入れる。引いた枚数、追加の戦闘の数、唱えてよい許可は入れない。Task 4 の実装の前に、古いエンジンの `loops.rs` を読んで確かめ、報告に書く。
15. **照合の組**（Task 7、8）。
    - 合成：`e4h` は E2 の 84 行で、E4h のデッキと E4h の統率者。
      - 統率者は席ごとに `e4h_commanders`：なし、Test Blossom（156）、Test Triton と Test Weaver（159、157。パートナー）、Test Seeker と Test Partner Red（158、138。パートナー）を、`splitmix64(game_seed ^ (0xC480_0000 + seat))` の流れの index(4) で選ぶ。
      - デッキは `e4h_deck`（席の流れ `0xDE48_0000`）。土地は `E4H_LANDS`（E4G_LANDS と 163）。呪文は E4g の呪文と 156〜162、164〜166。
    - 実在：`real_cards` は受け付けるカードを実行時に求めるので、`e4f-real` と `e4g-real` のプールも変わる。
      - `e4f-real` と `e4g-real` は行と種を変えず、数を測り直す（Task 9 で、E4g の終わりの数と違ってよい）。
      - 新しい組 `e4h-real` を足す。行は `e4f-real` と同じ5行で、種だけを変える。
      - 統率者がすべて受け付けられ、thrasios-tymna と rograkh-silas はパートナーの組になる。実在の組で初めてパートナーが動く。
    - `tests/real.rs` の `a_refused_commander_still_counts_for_the_identity` は、Silas が受け付けられると落ちる仕掛け（Q55）。`real_cards` の第2引数（`CardFile` の列）で、Silas の IR を「mettle-core が拒否し、古いエンジンが受け付ける」形（たとえば `discards` の誘発）に替えて、拒否された統率者の固有色が残ることを確かめ続ける。
16. **照合で見えるかもしれない違いと、見えない違い。**
    - KD になりうるもの（ゲートで見えたら Task 9 で KD-31 から足す。KD-30 は Task 7 で先に足す）：
      - **KD-30**（見える見込みが大きい）：Thrasios の形の効果がショックランドをタップ状態で出し、コントローラーが2点払うと、古いエンジンはアンタップ状態で出す（決めたことの 8。CR 614.1c、616.1f）。4つのデッキの thrasios-tymna にショックランドがあり、合成の組にも Test Triton と Test Shock Grave がある。
      - 決めたことの 10：モードを持つ誘発の対象が投了でなくなったとき（KD-10 のモードの形。CR 603.3d、700.2b）。
      - 実在のカードの組で、E4g までの合成のカードが届かなかった古いエンジンのずれ。
    - 見えないもの（Q55 に書く）：
      - 攻撃の誘発を宣言の途中で判じる（CR 508.1k、508.1m）。決めたことの 3 の拒否で、見える絞り込みはない。
      - 攻撃している状態で出るトークンが、出てから攻撃先を決める（CR 508.4）。
      - 去った攻撃クリーチャーの最後の情報のコントローラーがトークンを作らない（CR 608.2h）。
      - Najeela の IR に追加のメイン・フェイズがない（CR 500.8、505.1a。カードの書き方）。
      - 効果が戦場に出すカードの「代わりに」を、外の効果の後で行う（CR 614.6。R-a、乗り換えの後へ）。
      - フェイズ・アウトした覚えたトークンを古いエンジンが生け贄にする（CR 702.26b）。
      - 統率領域へ行った引くことを、各ターンの2枚目の数に入れる（CR 121.1、614.6。E4f の項目の続き）。
    - 実行中に分かった、見えないものと KD の限界（Q55。括弧の中は見えるようになるか直る所）：
      - 上の「フェイズ・アウトした覚えたトークン」は、フェイズ・インすれば見えるので、KD-32 になった。
      - 古いエンジンは、宣言の前に攻撃している状態で出たものを攻撃の列から落とす（宣言の前に攻撃しているトークンを作るカードが入る E5）。
      - 戻るオーラの付け先の適法性を、付けるプレイヤーでなく今のコントローラーで判じ、オーラ・クリーチャーは扱わない（CR 303.4f、303.4d。E5）。
      - KD-26 の広げた形は、「色のあるコストなら認める」という死角が、プレイヤーのパーマネントの起動型能力すべてに及ぶ（乗り換えで KD ごと消える）。
      - KD-31 は、どの戦士が誘発させたかを要約から読めない。状態の形は、トークンがただ1人の相手を攻撃するときだけ（同）。
      - 計画が上限（`MAX_PLANS`）のとき、KD-26 の6つ目の形の「すべての計画」の守りが効かない（同）。
      - KD-30 の支払いの探りの限界は2つ：上限より下では計画の一覧を信じる（古いエンジンの `MAX_NODES` が切ると fail open）、`pays_without` は最初の `Spend` だけを取る。支払いの前のほかの質問（対象など）には 0 番を答える（同）。
      - 明滅の網羅：e4h-smoke は何も明滅させず、固定した 0 は CR 400.7 の網羅ではない。単体テストと照合の試合（種 1063）と e4h-real-smoke（8）が確かめる。ゲートの CLI は `GameReport` の数を出さない（E4i）。
17. **E4g の持ち越しの整え**（Task 1、2）。E4g の計画の Execution notes の「持ち越し」の、E4h とした項目を行う。
    - mettle-core（Task 1）：M1-2（試していない端と `Times` の 255 を超えるシンボル）、M1-3（`DynMana` の doc の CR）、M2-7（`activation_tests.rs` の不変条件）、M2-9（`lower.rs` のテストを外へ）、M3-1（`spend_mana_for` が呪文だけに印を付ける）、M3-3（`restricted_tests.rs` の doc）、M5-2（テストの助けを `testing.rs` へ）、M6c-3、M6c-4（フェイズ・アウトのテストが効果の腕を通る、CR 502.3 のコメント）、m-5（`CantActivate` の絞り込みの `zone` と `named` を拒否する）。
    - mettle-parity（Task 2）：M6-1、M6-4、M6-5、M6-2、M6-3、M6b-6、M7b-1、M8a-5、M7b-2、M8a-6（`known.rs` を `known/` に分け、テストの写しをまとめる）、M6b-3、M6b-4、M6b-5、M8a-3。
    - どれも試合の動きを変えない（m-5 と `Times` の拒否は、どのプールのカードも当たらない）。

## 古いエンジンの振る舞い（写すもの）

道筋は `crates/kiln-engine/src/` の中。行の番号は目安で、実装の前に読んで確かめる。

- **S1 攻撃の誘発**（combat.rs:70-170、triggers.rs:502-509、611-660）
  1. 宣言：アクティブ・プレイヤーの候補ごとに `DeclareAttacker`。答えをすべて集めてから、宣言した順（戦場の順）に、各クリーチャーの `Tapped`（警戒なら無し）と `AttackerDeclared { object, defending }` を交互に記録し、最後にまとめて攻撃している状態にする。
  2. `Trigger::Attacks(f)` は `AttackerDeclared` でだけ合う。絞り込みは今の特性で `matches_filter`。誘発の情報は、物が攻撃したもの、プレイヤーが攻撃されたプレイヤー。最後の情報は持たない。
  3. 積む：次の優先権の前、状態起因処理の後に、APNAP の順。2つ以上なら `OrderTriggers`（CR `603.3b`）。同じ形の誘発が並ぶ。
- **S2 攻撃している状態で出るトークン**（effects.rs:1997-2018、841-881、750-763、counters.rs:107-137、combat.rs:50-66、view.rs:339-349）
  1. コントローラーは `player_ref(ControllerOf(Triggering))`。同じ物がまだあれば今のコントローラー、なければ `ctx.lki`（攻撃の誘発では空）なので、トークンを作らない。プレイヤーが去っていても作らない。
  2. `create_tokens`：アンタップ状態で作り、`TokenCreated { player, object, def }` を記録する（置換効果なし。KD-11）。その後に記録なしでタップ状態にし、作った順に `Frame::EnterAttacking` を積む。
  3. `EnterAttacking`：トークンが離れた、コントローラーがアクティブ・プレイヤーでない、戦闘がない、のどれかなら飛ばす。候補はアクティブ・プレイヤーの相手で試合に残っている者（ターンの順）と、相手のプレインズウォーカー（戦場の順）。どちらもなければ何もしない。プレイヤー1人でプレインズウォーカーがなければ聞かない。ほかは `ChooseAttacked { creature, players, planeswalkers }`（CR `508.4`）、表示 `<name> attacks <player>`。
  4. `enter_attacking`：攻撃しているものの列の後に足し、`EnteredAttacking { object, defending }`（CR `508.4`）を記録する。
  5. CR 508.8 の飛ばしは `!attackers.is_empty()`（engine.rs:1846-1856）。
- **S3 戦闘中、攻撃している、追加の戦闘フェイズ**（effects.rs:2320-2331、targets.rs:42-49、effects.rs:1654-1660、1801-1814、2020、engine.rs:291、726、1717、1804-1807、1868-1878、1915）
  1. `InCombat`：ステップが BeginCombat、DeclareAttackers、DeclareBlockers、FirstStrikeDamage、CombatDamage、EndCombat のどれか。
  2. 絞り込みの `attacking`：`combat.attacker(id).is_some()`。
  3. `AdditionalCombatPhase`：`extra_combats += 1`。戦闘終了ステップの後、0 より大きければ1減らして戦闘開始へ（新しい `Combat`）、0 なら戦闘後のメイン・フェイズへ。ターンの始めとターンを終える効果で 0。状態のハッシュには 0 より大きいときだけ入る。
- **S4 戦闘ダメージの誘発と記録**（combat.rs:460-585、engine.rs:254、1716、2566-2617、triggers.rs:510-524、effects.rs:2289-2291）
  1. `deal_damage` がプレイヤーに：量が 0 か去ったプレイヤーなら何もしない。すべてからのプロテクションなら `DamagePrevented` で終わり。それ以外なら、戦闘ダメージで（プールが誘発を持つとき）`combat_damaged` に印を付け、統率者ダメージを記録し、`Damage { source, target, amount, combat }`、`LifeLost`、絆魂の `LifeGained`。
  2. `DealsCombatDamageToPlayer(this)`：`Damage { target: Player(p), combat: true }` で源が源のとき。情報は物が源、プレイヤーが p。
  3. 量：印のうちコントローラーでないものの数。去ったプレイヤーの印も残る。
- **S5 墓地の対象と「このターンに唱えてよい」**（targets.rs:197-204、367-372、engine.rs:275、978-980、2029、2151-2165、2328-2346、layers.rs:1056-1060、effects.rs:1892-1896、cast.rs:466-538、665-680）
  1. 候補：各プレイヤーの墓地を席の順に、墓地の中は記録の順（古いものが先）。`matches_filter`（墓地のカードのコントローラーはその墓地のプレイヤー）。
  2. 積む：候補がなければ `TriggerRemoved`。ほかは `ChooseTarget { spell, slot, targets }`（CR `601.2c`）、候補1枚でも聞く。
  3. 解決：まだ墓地にあり合うこと。だめなら `DidNotResolve`。
  4. `MayCastThisTurn`：`cast_permissions` に `(card, ctx.controller)` を足す。カードが動くと外れ、クリンナップの「ターン終了時まで」とともに消える。
  5. 優先権の行動の順：`Pass`、手札のカード（とその手札の能力）、統率領域、ライブラリーの一番上（Bolas's Citadel。E4i）、**自分の墓地の許可のあるカード（墓地の順、土地を除く）**、追放のカード、戦場。墓地のカードは `cast_permitted` と `can_cast`（普通の時期、`CantCast`、払えるコスト）を通る。表示は `Cast <name>`。
  6. コスト：手札からと同じ（マナ・コストと代替コスト）。`begin_cast` が `graveyard_casts` に記録する。
- **S6 Tymna の「払ってもよい」**（effects.rs:602-610、1147-1160、4021-4027、4123-4127）
  - `IfDoes`：`can_pay` なら `Optional { kind: IfDoes }`（CR `608.2d`）。`PayLife(X)` は X ≤ 0 なら払える、ほかはライフが X 以上で、ライフが変われること（CR 119.4、119.8）。払えなければ聞かずに何もしない。
  - `Yes`：`lose_life(X)`（0 なら記録なし）、その後 `Draw X`（0 なら何もない）。`No` なら何もしない。
- **S7 Thrasios**（effects.rs:1237-1276、1304-1310、1562-1582、2346-2349、3650、3735-3746、replacement.rs:243-276）
  1. 占術：`Scried { player, count }` を先に記録し、`ChooseCard { purpose: PutOnBottom, cards: [None, Some(top)…] }`（CR `701.22a`）。1枚なら判断は1回。統率者が一番上でも CR 903.9b は聞かない（領域が変わらない）。
  2. 公開：`Revealed { player: 最初のカードのオーナー, objects }`。状態は変えない。空なら記録なし。
  3. 条件：`library.last()` を `matches_card`。空なら偽で、引く方へ（空のライブラリーから引けば、状態起因処理で負け）。
  4. 移動：`Frame::Place { to: BattlefieldTapped }`。`ZoneChange` だけで `Tapped` はない。土地のプレイではない。
  5. ショックランド：`Replaced` を記録してその効果を積み、土地はライブラリーに残る。Thrasios の効果の後で `IfDoes`（CR `608.2d`）。`Yes` なら2点を失い、`Move this → Battlefield` で**アンタップ状態**で出る（外の「タップ状態で」を忘れる）。`No` か払えなければタップ状態。
- **S8 Pestermite と Deceiver Exarch**（effects.rs:807-817、931-942、1647-1660、1730-1738、view.rs:312-313、card.rs:470-489、604-612、cast.rs:442、836-880、1006-1075、triggers.rs:697-733）
  1. `TapOrUntap`：戦場にある物があれば `Optional { source: ids[0]（対象）, kind: TapOrUntap }`（CR `608.2d`）、0 番 `Tap`、1 番 `Untap`。いつも両方。
  2. `Tap`、`Untap`：戦場にあるときだけ、変わったときだけ記録する。
  3. モードを持つ誘発：`trigger_mode_slots` がモードごとの枠を作る。`ok_modes` が `max(min, 1)` 以上なら積み、段は Modes から。`ChooseMode`（CR `700.2b`）は合法なモードだけ（1つでも聞く）。対象は選んだモードの枠だけ。足りなければ `TriggerRemoved`。
- **S9 Displacer Kitten**（triggers.rs:417-448、cast.rs:1040-1065、effects.rs:1665-1686、2744-2799、engine.rs:909-919）
  1. 唱えたときの誘発：`SpellCast` で、`Triggered` が先に記録される。
  2. `up_to`：候補がなければ聞かない。あれば `ChooseTarget` の 0 番が `None`、続けて戦場の順の候補（Kitten 自身とトークンも）。
  3. `Flicker`：戦場にある物ごとに追放へ移し、新しい物ごとに `Frame::Place { to: Battlefield, who: オーナー }`（目標の順に処理されるよう逆順に積む）。トークンは戻らない。
  4. Mox Diamond：置く所で `Replaced` を記録してその効果を積み、Mox は追放に残る。Kitten の効果の後、`FinishAbility` の前に、`IfDoes`（土地カードがなければ聞かずに墓地へ）。`Yes` で土地が1枚なら聞かずに、2枚以上なら `ChooseCard { purpose: Discard }`（CR `701.9a`）で捨て、戦場へ。`No` なら墓地へ。
- **S10 Kiki-Jiki と Heat Shimmer**（card.rs:343-347、436-443、1025-1056、effects.rs:1321-1345、1835-1854、1966-1972、2869、3264、3300、triggers.rs:273-291、layers.rs:53-60、479-508）
  1. コピーの例外の能力は、与えるカードの定義の隠れた能力（印刷の能力の後）。トークンのコピーの値に `AbilityRef { 与えるカード, 隠れた番号 }` を足す。
  2. `remember: token`：作ったトークンを `ctx.remembered` に入れる。
  3. `Delayed`：`DelayedTrigger { trigger, path, ctx: 写し }` を足す。作るときの記録はない。最初に合う終了ステップで誘発して取り除かれる。
  4. 生け贄：覚えた ID のうち、戦場にあり、能力のコントローラーがコントロールするもの。
  5. Heat Shimmer の与えた誘発は、トークンがある間、どの終了ステップでも誘発する。源はトークン。
- **S11 Faerie Mastermind**（engine.rs:301、1056-1080、1715、triggers.rs:448-467、effects.rs:970-988、1180-1193、replacement.rs:180）
  1. `drawn_this_turn` に、`draw` が `Drew` を記録する前に足す。置換された引くことと空のライブラリーからの引くことは足さない。統率領域へ行った引くことは足す。ターンの始めに消す。
  2. `second_each_turn`：引いたプレイヤーの数がちょうど 2 の `Drew` で、相手なら誘発する。
  3. 各プレイヤーが引く：アクティブ・プレイヤーからのターンの順。各プレイヤーの引くことを終えてから次へ。

## ファイルの構成

- `crates/mettle-core/src/`
  - `testing.rs`、`procs/*_tests.rs`、`card/lower.rs`、`card/lower_tests.rs`（新）、`card/effect.rs`、`card/lower_effect.rs`、`card/lower_static.rs`、`procs/pay.rs`：E4g の持ち越しの整え（Task 1）
  - `card/mod.rs`、`card/effect.rs`、`card/lower_effect.rs`、`procs/triggers/detect.rs`、`procs/combat/attack.rs`、`procs/effect/objects.rs`、`procs/turn.rs`、`procs/ending.rs`、`state/turn.rs`、`state/combat.rs`、`state/mod.rs`、`decision.rs`、`events.rs`、`label.rs`、`view.rs`、`hash.rs`、`invariants.rs`：攻撃の誘発、攻撃している状態で出るトークン、戦闘中、追加の戦闘（Task 3）
  - `procs/damage.rs`、`procs/targets.rs`、`procs/priority.rs`、`procs/cast.rs`、`procs/effect/mod.rs`、`state/turn.rs`、`procs/zone_move.rs`：戦闘ダメージの誘発と記録、墓地の対象、唱えてよい（Task 4）
  - `procs/effect/library.rs`、`procs/effect/refs.rs`、`procs/effect/objects.rs`、`procs/effect/pick.rs`、`procs/triggers/put.rs`、`procs/cast.rs`、`decision.rs`：公開、一番上の条件、タップ、タップかアンタップ、モードを持つ誘発、明滅（Task 5）
  - `procs/copy.rs`、`procs/effect/mod.rs`、`procs/links.rs`、`procs/zone_move.rs`（`draw`）、`state/turn.rs`：覚えたトークンのコピー、誘発を持つ例外、2枚目を引いたとき（Task 6）
  - 新しいテスト：`procs/attack_tests.rs`（Task 3）、`procs/combat_damage_tests.rs`（Task 4）、`procs/permanent_tests.rs`（Task 5）、`procs/copy_draw_tests.rs`（Task 6）
- `tests/fixtures/synthetic-combat-cards.yaml`（新）：E4h の作り物のカード（Task 3〜6 で足していく）
- `crates/mettle-core/tests/fork.rs`：版 13 の固定したハッシュ（Task 3〜6）
- `crates/mettle-parity/`
  - `src/known/mod.rs`、`src/known/e4g.rs`（`src/known.rs` を分ける）、`tests/common/mod.rs`（新）、`tests/known_*.rs`、`src/cards.rs`、`src/decks.rs`、`src/run.rs`：整え（Task 2）
  - `src/cards.rs`、`src/decks.rs`、`src/run.rs`、`src/snapshot.rs`、`src/known/mod.rs`、`src/known/e4h.rs`（新）、`tests/known_e4h.rs`（新）、`tests/known_e4e.rs`、`tests/lockstep.rs`：合成の組の材料、要約、名前の一覧、KD-30（Task 7）
  - `src/suite.rs`、`tests/suite.rs`、`tests/real.rs`：組（Task 8）
  - `src/known/e4h.rs`、`tests/known_e4h.rs`：ゲートで足す KD（Task 9）
- `crates/mettle-mtg/src/main.rs`：`--suite e4h`、`e4h-smoke`、`e4h-real`、`e4h-real-smoke`（Task 8）

## E4h で入れないもの

- 決めたことの 1 の「入れないもの」。
- プレイヤーとプレインズウォーカー以外の攻撃先（バトル）。宣言の外で攻撃している状態にする、トークン以外の効果。
- 戦闘ダメージの誘発の `this` 以外の絞り込みと、クリーチャーへの戦闘ダメージの誘発。
- 墓地と追放にあるカードの、「このターンに唱えてよい」以外の許可。墓地のカードを対象にする呪文の、戦場に戻す効果（Animate Dead は E4i）。
- 常在型能力のコピーの例外。
- E5 へ移すもの（決めたことの 1、3）。

---

### Task 1: mettle-core の整え（E4g の持ち越し）

試合の動きを変えない課題。後の課題が使うテストの助けを先にそろえる。

**Files:**
- Modify: `crates/mettle-core/src/testing.rs`、`procs/activation_tests.rs`、`procs/mana_tests.rs`、`procs/restricted_tests.rs`、`procs/tapped_tests.rs`、`procs/commander_tests.rs`、`procs/shock_tests.rs`（助けを `testing.rs` から使う）
- Modify: `crates/mettle-core/src/card/lower.rs`（`mod tests` を外へ）、`card/mod.rs`
- Create: `crates/mettle-core/src/card/lower_tests.rs`
- Modify: `crates/mettle-core/src/card/effect.rs`（`DynMana::Times` と `ColorsAmong` の doc）、`card/lower_effect.rs`（`ManaSpec::Times` の 255 を超えるシンボル）、`card/lower_static.rs`（`CantActivate` の `zone` と `named`）、`procs/pay.rs`（`spend_mana_for`）
- Test: 同じファイル

**Interfaces:**
- Consumes: E4g のすべて
- Produces:

```rust
// testing.rs (#[cfg(test)]): the helpers the procs tests copied (M5-2)
pub(crate) fn answer(g: &mut Game, label: &str);                 // choose, then the rerun check
pub(crate) fn asked(g: &Game) -> (String, PlayerId, String);     // the decision's tag, player and CR
pub(crate) fn mana_pool(g: &Game, p: PlayerId) -> [u32; 6];      // W, U, B, R, G, C
pub(crate) fn offered(g: &Game) -> Vec<String>;                  // the labels of the pending decision
pub(crate) fn tapped(g: &Game, id: ObjectId) -> bool;
pub(crate) fn life(g: &Game, p: PlayerId) -> i64;
pub(crate) fn pass_until(g: &mut Game, stop: impl Fn(&Game) -> bool);  // with the rerun check
```

シグネチャは今の写しに合わせてよい（写しどうしで形が違うものは、呼び手がすべて通る1つの形にまとめる）。

- [ ] **Step 1: 落ちるテストを書く**

`card/lower_tests.rs`（今の `lower.rs` の `mod tests` をそのまま移し、次を足す）：
- `times_over_255_symbols_is_refused`（M1-2）：一つの種類のシンボルが 255 を超える `ManaSpec::Times` は、0 にせず `(plan E4)` で拒否する。
- `cant_activate_with_a_zone_or_name_filter_is_refused`（m-5）：`CantActivate` の `sources` に `zone` か `named` があれば拒否する。

`procs/mana_tests.rs`（M1-2）：
- `times_saturates_at_255`：`Times` の掛け算が 255 で止まる。
- `colors_among_skips_phased_out_permanents`：フェイズ・アウトした伝説のクリーチャーの色は、Test Amber の色に入らない。
- `a_departed_opponents_lands_add_no_colors`：投了した P2 の土地の色は、Test Orchard に入らない。

`procs/tapped_tests.rs`、`procs/activation_tests.rs`、ほか（M2-7、M6c-3）：
- `activation_tests.rs` の4つのテストが、各判断の後に `check_invariants` を確かめる。
- フェイズ・アウトしたパーマネントの、修整、キーワード、コントロールのテストが、`Eff` の腕（解決の流れ）を通る。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core`
Expected: FAIL（2つの拒否のテスト）

- [ ] **Step 3: 実装する**

- M5-2：5つの `*_tests.rs` の写しの助けを、上の名前で `testing.rs` に移す。`pass_until` は確かめの再実行つきの1つにまとめ、今の呼び手がすべて通ること。
- M2-9：`lower.rs` の `mod tests` を `card/lower_tests.rs` へ（中身は変えない）。
- M1-2、m-5：上の2つの拒否。
- M1-3：`DynMana::Times` と `ColorsAmong` の doc に CR を引く（マナを加えることの CR 106.4 など。`cr-lf.txt` で確かめる）。
- M3-1：`spend_mana_for` は、スタックの一番上の項目が呪文のときだけ印を付ける。
- M3-3：`restricted_tests.rs` のモジュールの doc を、`answer()` の助けだけが確かめの再実行をすると直す。
- M6c-4：`tapped_tests.rs` の CR 502.3 のコメントに、Test Strongbox 自身の「アンタップしない」を書く。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core && cargo test -p mettle-parity`
Expected: PASS（e4g の smoke の数も変わらない）

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: plan E4g's carry-overs: the procs tests' helpers in testing.rs, lower.rs's tests in their own file, edge tests of varying mana, and refusals of over-large Times and of zone-filtered CantActivate"
```

---

### Task 2: mettle-parity の整え（KD のファイルの分割と、持ち越しのテスト）

照合の振る舞いを変えない課題。E4h の KD を入れる場所を先に作る。

**Files:**
- Delete: `crates/mettle-parity/src/known.rs`
- Create: `crates/mettle-parity/src/known/mod.rs`（`KNOWN`、`explain`、KD-1〜KD-25 と共通の助け）、`src/known/e4g.rs`（KD-26〜KD-29 とその助け）、`tests/common/mod.rs`
- Modify: `crates/mettle-parity/tests/known_*.rs`、`src/cards.rs`、`src/run.rs`（M6-5）
- Test: 同じファイル

**Interfaces:**
- Consumes: E4g のすべて
- Produces:

```rust
// crates/mettle-parity/src/known/mod.rs: the public paths stay (mettle_parity::known::*)
pub mod e4g;                                                      // KD-26 to KD-29 (M7b-2, M8a-6)
// crates/mettle-parity/tests/common/mod.rs: shared by the known_*.rs tests (M6b-6)
pub fn deck(/* as known_e4g.rs has it */) -> /* ... */;
pub fn refused_from(/* ... */) -> /* ... */;
pub fn plan_label(/* ... */) -> /* ... */;
// crates/mettle-parity/src/run.rs (M6-5)
pub struct Activation { pub manual: bool, pub from_hand: bool }   // replaces activation's (bool, bool); field names as its callers mean them
```

- [ ] **Step 1: 落ちるテストを書く（足すテスト）**

- M6-1：E4g の仕組みの数のテストが、0 より大きいことでなく、測った数を固定する。
- M6-4：`the_pool_walks_reach_nested_effects` が `mana_specs` と `per_creature` も歩く。
- M6-2：`kd_18` の Cradle のテストに、タップ状態の Cradle と KD-21 の Overseer の場合を足す。
- M6b-3：KD-26 の `source == same` を留めるテスト。
- M6b-4：`CONDITIONAL_MANA_LANDS` の一覧のテストが、条件が運カウンターであることを確かめる。Moon の確かめは `MOON` の一覧のすべての名前を使う。
- M6b-5：KD-26 の形 (a) と (b) の再現を、4人のランダムの種でなく、作った状態から行う。
- M8a-3：KD-26 の6つ目の形の「古い方が 32、mettle-core がそれ未満」の再現（e4g の `p4-x100-land400-concede0-greedy` game 8 の形）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: 足したテストのうち、助けがまだないものが FAIL

- [ ] **Step 3: 実装する**

- M7b-2、M8a-6：`known.rs` を `known/mod.rs` と `known/e4g.rs` に分ける。中身は移すだけで、照合の判じ方を変えない。外から見える名前は今のまま（`pub use`）。
- M6-3、M6b-6、M7b-1、M8a-5：`known_e4e.rs`、`known_e4f.rs`、`known_e4g.rs`、`known_layers.rs`、`known_replacement.rs`、`known_triggers.rs` の `deck`、`refused_from`、`plan_label` の写しを `tests/common/mod.rs` にまとめる。`e4g_sets_line_up_156_cards` は E4f のテストと同じ助けを使う。kd_27 と kd_28 は KD-26 の始めの確かめを1つの助けで行う。
- M6-5：`activation` の戻り値に名前を付ける。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: PASS

Run: `cargo build --release -p mettle-mtg && ./target/release/mettle dev parity --suite e4g --threads 16`（バックグラウンドで）
Expected: E4g の終わりと同じ数（3,460 試合、3,335,094 判断、説明のついたずれ 425、上限 0）。分けた KD の判じ方が変わっていないことの確かめ。

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-parity
git commit -m "mettle-parity: plan E4g's carry-overs: known.rs split into known/ with KD-26 to KD-29 in known/e4g.rs, the known tests' shared helpers, and the missing reproductions and pins of KD-18 and KD-26"
```

---

### Task 3: 攻撃の誘発、攻撃している状態で出るトークン、戦闘中、追加の戦闘フェイズ

**Files:**
- Modify: `crates/mettle-core/src/card/mod.rs`（`TriggerWhen::Attacks`）、`card/effect.rs`、`card/lower_effect.rs`、`procs/triggers/detect.rs`、`procs/effect/objects.rs`（トークン）、`procs/effect/mod.rs`（`Frame::EnterAttacking`）、`procs/effect/refs.rs`（`InCombat`、`attacking`）、`procs/combat/attack.rs`（`enter_attacking`）、`procs/turn.rs`（CR 508.8、追加の戦闘）、`procs/ending.rs`、`state/turn.rs`、`state/combat.rs`、`state/mod.rs`、`decision.rs`、`events.rs`、`label.rs`、`view.rs`、`hash.rs`、`invariants.rs`、`testing.rs`
- Create: `tests/fixtures/synthetic-combat-cards.yaml`（Test Blossom）、`crates/mettle-core/src/procs/attack_tests.rs`
- Test: `card/lower_tests.rs`、`procs/attack_tests.rs`、`crates/mettle-core/tests/fork.rs`

**Interfaces:**
- Consumes: Task 1 の `testing.rs` の助け
- Produces:

```rust
// card/mod.rs
pub(crate) enum TriggerWhen { /* ... */ Attacks(Filter) }                  // CR 508.3a (decided 3)
// card/effect.rs
pub(crate) enum Eff { /* ... */
    CreateToken { token: DefId, count: Qty, controller: PlayerSel, attacking: bool },  // CR 508.4 (decided 4)
    AdditionalCombatPhase,                                                  // CR 500.8 (decided 5)
}
pub(crate) enum Cond { /* ... */ InCombat }                                // CR 506.1
// Filter: attacking: bool (object sets and targets; refused in trigger filters)
// decision.rs
pub enum DecisionKind { /* ... */ ChooseAttacked { creature: ObjectId, players: Vec<PlayerId> } }  // CR 508.4
// events.rs
pub enum Event { /* ... */ EnteredAttacking { object: ObjectId, defending: PlayerId } }          // CR 508.4
// state/turn.rs
impl TurnState { pub(crate) fn extra_combats(&self) -> u8; pub(crate) fn add_extra_combat(&mut self); pub(crate) fn take_extra_combat(&mut self) -> bool; }
// procs/combat/attack.rs
impl Game { pub(crate) fn enter_attacking(&mut self, creature: ObjectId, defending: PlayerId); }
// hash.rs
pub const STATE_HASH_VERSION: u32 = 13;
// testing.rs
pub(crate) fn e4h() -> Arc<CardPool>;                       // the E4g pool and synthetic-combat-cards.yaml, DefIds as decided 2
pub(crate) fn e4h_with(extra: Vec<CardInput>) -> Arc<CardPool>;
pub(crate) fn def_e4h(name: &str) -> DefId;
```

- [ ] **Step 1: 落ちるテストを書く**

`card/lower_tests.rs`：
- `blossom_lowers`：Test Blossom が通る。ability 0 は `TriggerWhen::Attacks`、効果は `May` の中の `CreateToken { attacking: true }`。ability 1 は条件 `InCombat` を持つ。
- `an_attacks_trigger_reading_attacking_or_tapped_is_refused`：誘発の絞り込みに `attacking` か `tapped` があれば `(plan E4)` で拒否する。
- 今の `trigger attacks` の拒否のテスト（今の `lower.rs` の 2829 と、遅れた誘発の 3167）は、まだ拒否する別の種類（`discards` など）に替える。

`procs/attack_tests.rs`（作り物の Warrior は `e4h_with` で足す。たとえば `Test Brawler`、Creature — Human Warrior 2/2）：
- `a_warrior_attacking_triggers_blossom`：2人。P1 が Test Blossom と Test Brawler で P2 を攻撃する。誘発が2つで、P1 に `OrderTriggers`（CR `603.3b`）。1つを解決すると `Optional { kind: May }`（CR `608.2d`）。`Yes` で白の 1/1 Warrior のトークンがタップ状態で出て、聞かずに P2 を攻撃している。記録は `TokenCreated` の後に `EnteredAttacking`。トークンの `Tapped` はない。
- `a_token_entering_attacking_asks_which_player_in_a_pod`（Review Focus）：4人。`ChooseAttacked`（CR `508.4`）を P1 に、選択肢は `… attacks P2`、`… attacks P3`、`… attacks P4` の順。P3 が投了していれば P2 と P4。
- `a_token_entering_attacking_does_not_trigger_attacks`（Review Focus）：トークンが攻撃している状態で出ても、Test Blossom は誘発しない（CR 508.3a）。
- `blossom_on_an_opponents_side_triggers_for_its_controller`：P2 の Test Blossom が、P1 の Test Brawler の攻撃で誘発する。`May` は P2 に聞き、トークンは P1（Warrior のコントローラー）のもので攻撃している。
- `a_departed_warrior_makes_no_token`：誘発がスタックにある間に Test Brawler が戦場を離れると、`May` は聞くが、`Yes` でもトークンは出ない（決めたことの 4）。
- `blockers_are_declared_for_a_token_that_entered_attacking`：戦闘開始ステップに攻撃しているトークンを出す作り物のカードで、宣言されたクリーチャーがなくても、ブロック・ステップは飛ばない（CR 508.8）。
- `in_combat_limits_blossom`：Test Blossom の起動型能力は、戦闘開始から戦闘終了までの各ステップで出て、メイン・フェイズでは出ない。相手のターンの戦闘でも出る。
- `blossom_untaps_attackers_and_grants_keywords`：起動の解決で、攻撃しているクリーチャー（コントローラーを問わない）だけがアンタップし（`Untapped`）、トランプル、絆魂、速攻を得る。クリンナップの後には失っている。
- `an_extra_combat_follows_the_combat`：ブロック・ステップで起動すると、戦闘終了の後にもう一度戦闘開始（`StepBegan`）が来て、普通のステップを持つ。その後のメイン・フェイズは1つで、次は終了ステップ。2回起動すれば戦闘は3回続く。
- `an_extra_combat_survives_a_combat_with_no_attackers`（Review Focus）
- `extra_combats_are_cleared_with_the_turn`：数はターンの始めに 0。ターンを終える効果で 0。

`tests/fork.rs`：版 13 の固定したハッシュ。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core`
Expected: FAIL（`synthetic-combat-cards.yaml` がない、`def_e4h` がない）

- [ ] **Step 3: 実装する**

- 決めたことの 3〜5、14 と S1〜S3 のとおり。`lower`：`Trigger::Attacks`、`create_token` の `attacking`、絞り込みの `attacking`、`Condition::InCombat`、`Effect::AdditionalCombatPhase`。
- `ChooseAttacked` の答えは、効果のフレームに戻って `enter_attacking` を呼ぶ。表示は `label.rs` に、`view.rs` の写しの形を合わせる。
- 不変条件：攻撃しているクリーチャーは、戦場にあり、アクティブ・プレイヤーがコントロールする（今の確かめを、入った道によらず当てる）。
- `def_e4h` と `e4h()` は、`def_e4g` と同じ作り方で、E4g のプールと新しいファイルのカードのプールを作る。
- 版 13（決めたことの 14）。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core && cargo test -p mettle-parity`
Expected: PASS（e4g の smoke も変わらない）

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core tests/fixtures/synthetic-combat-cards.yaml
git commit -m "mettle-core: attack triggers, tokens put onto the battlefield attacking with the choice of the player they attack, the in-combat condition and the attacking filter, and additional combat phases; state hash version 13 (CR 500.8, 506.1, 508.3a, 508.4, 508.8)"
```

---

### Task 4: 戦闘ダメージの誘発、ターンの記録、墓地の対象、このターンに唱えてよい

**Files:**
- Modify: `crates/mettle-core/src/card/mod.rs`（`TriggerWhen::DealsCombatDamageToPlayer`）、`card/effect.rs`、`card/lower_effect.rs`、`procs/triggers/detect.rs`、`procs/damage.rs`（記録）、`state/turn.rs`、`procs/targets.rs`（墓地の候補と確かめ）、`procs/effect/mod.rs`（`MayCastThisTurn`）、`procs/priority.rs`（墓地から唱える行動）、`procs/cast.rs`（`cast_refusals` と唱え始めの記録）、`procs/zone_move.rs`（移動で許可を外す）、`procs/turn.rs`（クリンナップ）、`hash.rs`、`testing.rs`
- Modify: `tests/fixtures/synthetic-combat-cards.yaml`（Test Weaver、Test Seeker）
- Create: `crates/mettle-core/src/procs/combat_damage_tests.rs`
- Test: `card/lower_tests.rs`、`procs/combat_damage_tests.rs`、`tests/fork.rs`

**Interfaces:**
- Consumes: Task 3 の `def_e4h`、`e4h_with`、`TurnState`
- Produces:

```rust
// card/mod.rs
pub(crate) enum TriggerWhen { /* ... */ DealsCombatDamageToPlayer(Filter) }  // only `this` (decided 6)
// card/effect.rs
pub(crate) enum Qty { /* ... */ OpponentsDealtCombatDamageThisTurn }        // decided 6
pub(crate) enum Eff { /* ... */ MayCastThisTurn(ObjSet) }                    // CR 601.3 (decided 7)
// state/turn.rs
impl TurnState {
    pub(crate) fn combat_damaged(&self) -> &[PlayerId];                      // sorted, this turn
    pub(crate) fn mark_combat_damaged(&mut self, p: PlayerId);
}
// the permissions (decided 7, 14): a state part with its own functions
impl Game {
    pub(crate) fn may_cast_this_turn(&self, card: ObjectId, p: PlayerId) -> bool;
}
```

- [ ] **Step 1: 落ちるテストを書く**

`card/lower_tests.rs`：
- `weaver_and_seeker_lower`：Test Weaver と Test Seeker が通る。
- `other_combat_damage_triggers_are_still_refused`：`this` でない絞り込みの戦闘ダメージの誘発は拒否する。今の 2838 のテストは別の種類に替える。
- `graveyard_targets_lower_but_other_zones_do_not`：`zone: graveyard` の対象は通り、`zone: exile` と `zone: hand` は拒否のまま。

`procs/combat_damage_tests.rs`：
- `seeker_triggers_on_combat_damage_to_a_player`：ブロックされない Test Seeker が P2 に戦闘ダメージを与えると誘発する。対象は P1 の墓地のアーティファクト・カード（墓地の順）、`ChooseTarget`（CR `601.2c`）は1枚でも聞く。候補がなければ `TriggerRemoved` で何も聞かない。ブロックされてクリーチャーにだけダメージを与えたら誘発しない。
- `seeker_targets_only_its_controllers_graveyard`：P2 の墓地のアーティファクト・カードは候補にならない。
- `a_permitted_graveyard_card_is_cast_at_its_usual_time`（Review Focus）：戦闘中は出ない。戦闘後のメイン・フェイズで `Cast Test Lens` が、手札と統率領域のカードの後、戦場の能力の前に出る。唱えると `PayMana` でマナ・コストを払い、解決で戦場に出る。
- `the_permission_ends_with_the_turn_or_a_move`（Review Focus）：次のターンには出ない。墓地から手札に戻し、また墓地に置いたカードには出ない。
- `an_artifact_land_is_targeted_but_not_cast`（Review Focus）：作り物のアーティファクト・土地は対象にできるが、`Cast` は出ない（CR 305.9）。
- `combat_damage_marks_each_player_once_a_turn`：2つの戦闘で P2 に、1つで P3 にダメージを与えると記録は P2、P3。戦闘でないダメージ、クリーチャーへのダメージ、すべてからのプロテクションで防がれたダメージは記録しない。次のターンの始めに消える。
- `weaver_draws_for_each_opponent_dealt_damage`：3人で P2 と P3 に戦闘ダメージ。P1 の戦闘後のメイン・フェイズで Test Weaver が誘発し、`Optional { kind: IfDoes }`（CR `608.2d`）。`Yes` で `LifeLost` 2 の後に `Drew` が2つ。
- `tymna_asks_even_when_no_opponent_was_dealt_damage`（Review Focus）
- `tymna_does_not_ask_when_the_life_is_short`（Review Focus）
- `a_departed_opponent_still_counts`（Review Focus）

`tests/fork.rs`：版 13 の固定したハッシュを書き直す。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core`
Expected: FAIL

- [ ] **Step 3: 実装する**

- 決めたことの 6、7、14 と S4〜S6 のとおり。
- 実装の前に、古いエンジンの `loops.rs` のループの鍵を読み、戦闘ダメージの記録が入り、引いた枚数、追加の戦闘の数、唱えてよい許可が入らないことを確かめて、報告に書く。違えば、古いエンジンの選び方に合わせる（決めたことの 14）。
- 墓地のカードの対象は、今の `legal_targets` と `target_ok` に墓地の領域を足す。戦場の物の呪禁とプロテクションの確かめは、墓地のカードには当てない。
- 許可は `cast_refusals` の領域の判定に足す（手札、統率領域と同じ1つの判定）。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core && cargo test -p mettle-parity`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core tests/fixtures/synthetic-combat-cards.yaml
git commit -m "mettle-core: combat damage to a player triggers, the turn's record of players dealt combat damage, targets in a graveyard, and permission to cast a card from a graveyard this turn (CR 305.9, 510.3a, 514.2, 601.3, 608.2b)"
```

---

### Task 5: 公開と一番上の条件、タップとタップかアンタップ、モードを持つ誘発、明滅

**Files:**
- Modify: `crates/mettle-core/src/card/mod.rs`（`TriggeredDef.mode_masks`）、`card/effect.rs`、`card/lower_effect.rs`、`procs/effect/library.rs`（公開）、`procs/effect/refs.rs`（条件）、`procs/effect/objects.rs`（タップ、タップかアンタップ、明滅）、`procs/effect/mod.rs`（`Frame::TapOrUntap`）、`procs/effect/pick.rs`（明滅の置く所）、`procs/triggers/put.rs`、`procs/cast.rs`（誘発のモード）、`decision.rs`（`OptionalKind::TapOrUntap`）、`label.rs`、`view.rs`
- Modify: `tests/fixtures/synthetic-combat-cards.yaml`（Test Triton、Test Pester、Test Exarch、Test Kitten、Test Shock Grave）
- Create: `crates/mettle-core/src/procs/permanent_tests.rs`
- Test: `card/lower_tests.rs`、`procs/permanent_tests.rs`、`tests/fork.rs`

**Interfaces:**
- Consumes: Task 3 の `def_e4h`、`e4h_with`
- Produces:

```rust
// card/mod.rs
pub struct TriggeredDef { /* ... */ pub(crate) mode_masks: Vec<u32> }      // decided 10
// card/effect.rs
pub(crate) enum Eff { /* ... */
    Reveal(ObjSet),                                                         // CR 701.20a (decided 8)
    Tap(ObjSet),                                                            // CR 701.26a (decided 9)
    TapOrUntap(ObjSet),
    Flicker(ObjSet),                                                        // decided 11
}
pub(crate) enum Cond { /* ... */ TopOfLibraryMatches { who: PlayerSel, filter: Filter } }  // decided 8
// decision.rs
pub enum OptionalKind { /* ... */ TapOrUntap }                              // option 0 taps, 1 untaps
```

- [ ] **Step 1: 落ちるテストを書く**

`card/lower_tests.rs`：
- `the_permanent_effect_cards_lower`：Test Triton、Test Pester、Test Exarch、Test Kitten、Test Shock Grave が通る。Test Exarch の ability 1 の `mode_masks` は `[0b01, 0b10]`。
- 今の 2880 の「モードを持つ誘発」の拒否のテストを除く（受け付けるため）。

`procs/permanent_tests.rs`：
- `triton_puts_a_land_from_the_top_tapped`：一番上が Test Island。起動すると占術の `ChooseCard { purpose: PutOnBottom }`（CR `701.22a`）。残すと `Revealed`（P1、[Test Island]）、Test Island がタップ状態で戦場に出る。`Tapped` と `LandPlayed` はなく、プレイした土地の数は変わらない。
- `triton_draws_a_nonland`：一番上が Test Bear なら公開してから引く。
- `triton_with_an_empty_library_reveals_nothing_and_draws`：`Revealed` はなく、空のライブラリーから引いて、状態起因処理で負ける。
- `triton_keeps_a_shock_grave_tapped_when_life_is_paid`（決めたことの 8）：一番上が Test Shock Grave。Thrasios の効果の後で `Optional { kind: IfDoes }`（CR `608.2d`）。`Yes` で2点を失い、タップ状態で出る。`No` でもタップ状態。
- `triton_drawing_a_commander_asks_first`：一番上が土地でない統率者なら、引く方で `CommanderZone`（CR `903.9b`）を聞く。
- `pester_taps_or_untaps_its_target`：Test Pester が出て誘発、`ChooseTarget`、解決で `May`、`Yes` で `Optional { source: 対象, kind: TapOrUntap }`（CR `608.2d`）、選択肢 `Tap`、`Untap`。タップ状態のものにも両方を出し、`Tap` を選ぶと何も記録しない。
- `exarch_asks_the_mode_then_its_target`：両方のモードが合法なら `ChooseMode`（CR `700.2b`）を聞き、タップのモードを選ぶと、相手のパーマネントだけを候補に枠 1 の `ChooseTarget` を聞く。枠 0 は聞かない。
- `exarch_offers_only_modes_with_a_target`（Review Focus）
- `a_modal_trigger_with_no_legal_mode_is_removed`（Review Focus。両方のモードが相手のパーマネントを対象にする作り物の、出たときのモードを持つ誘発で）
- `kitten_flickers_up_to_one_permanent`：P1 がクリーチャーでない呪文（Test Petal など）を唱えると Test Kitten が誘発し、`ChooseTarget` の 0 番が `None`、続けて P1 の土地でないパーマネント（Test Kitten 自身も）を戦場の順に。戦場の Test Rock を選ぶと、追放されて新しいオブジェクトとしてアンタップ状態で戻る。`None` なら何もしない。クリーチャー呪文では誘発しない。
- `kitten_returns_a_permanent_to_its_owner`：P1 がコントロールを得た P2 のパーマネントは、P2 のコントロールで戻る（E4d のコントロールを得る作り物のカードで）。
- `kitten_cannot_return_a_token`：トークンは追放に残り、状態起因処理で消える（CR 111.8）。
- `kitten_flickering_a_diamond_runs_its_instead_after_the_effect`：Test Diamond を明滅すると、Kitten の効果の後で `IfDoes`。手札の土地が1枚なら聞かずに捨てて戦場へ、2枚なら `ChooseCard { purpose: Discard }`、`No` か土地がなければ墓地へ。
- `a_flickered_commander_returns_without_an_offer`：明滅した統率者は戦場に戻り、CR 903.9a の申し出はない。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core`
Expected: FAIL

- [ ] **Step 3: 実装する**

- 決めたことの 8〜11 と S7〜S9 のとおり。
- `lower`：`Effect::Reveal`、`Condition::TopOfLibraryMatches`、`Effect::Tap`、`Effect::TapOrUntap`、`Effect::Flicker`、モードを持つ誘発（`body()` のモードの絞り込みを `TriggeredDef` に残す）。
- 誘発を積む段（`put_trigger`）は、`mode_masks` があれば段 Modes から始め、合法なモードの数で積めるかを判じる。`procs/cast.rs` は誘発の `mode_masks` を渡す。
- 明滅は今の `place_or_defer` と `Frame::Place` を使う。新しい置く道を作らない。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core && cargo test -p mettle-parity`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core tests/fixtures/synthetic-combat-cards.yaml
git commit -m "mettle-core: revealing the top of a library and its condition, tap and tap-or-untap, modal triggered abilities, and flicker under the owner's control (CR 603.3c, 700.2b, 701.20a, 701.26a, 111.8)"
```

---

### Task 6: 覚えたトークンのコピー、誘発を持つコピーの例外、2枚目を引いたとき

**Files:**
- Modify: `crates/mettle-core/src/card/mod.rs`（`TriggerWhen::Draws`）、`card/effect.rs`（`CreateTokenCopy`）、`card/lower_effect.rs`、`card/lower.rs`（与えた能力の枠の数）、`procs/copy.rs`、`procs/effect/mod.rs`、`procs/triggers/detect.rs`、`procs/zone_move.rs`（`draw` の数）、`state/turn.rs`
- Modify: `tests/fixtures/synthetic-combat-cards.yaml`（Test Breaker、Test Shimmer、Test Mastermind）
- Create: `crates/mettle-core/src/procs/copy_draw_tests.rs`
- Test: `card/lower_tests.rs`、`card/lower_static.rs` の `mod tests`、`procs/copy_draw_tests.rs`、`tests/fork.rs`

**Interfaces:**
- Consumes: Task 3〜5
- Produces:

```rust
// card/effect.rs
pub(crate) enum Eff { /* ... */
    CreateTokenCopy { of: ObjSet, except: CopyExcept, remember: Option</* the name type ObjRef::Remembered uses */> },  // decided 12
}
// card/mod.rs
pub(crate) enum TriggerWhen { /* ... */ Draws { by: Rel, except_first_in_draw_step: bool, second_each_turn: bool } }  // decided 13
// state/turn.rs
impl TurnState { pub(crate) fn drawn(&self, p: PlayerId) -> u32; pub(crate) fn count_draw(&mut self, p: PlayerId); }
```

- [ ] **Step 1: 落ちるテストを書く**

`card/lower_tests.rs`、`card/lower_static.rs` の `mod tests`：
- `the_copy_and_draw_cards_lower`：Test Breaker、Test Shimmer、Test Mastermind が通る。Test Shimmer の与えた能力の枠は、速攻が `Granted(1)`、誘発が `Granted(2)`（印刷の能力が1つなので。古いエンジンの番号）。
- `a_static_copy_exception_is_still_refused`：今の 1546 のテスト（`CantBeCountered` の例）はそのまま拒否する。1551（覚えること）と 2863（2枚目）の拒否のテストは除く。

`procs/copy_draw_tests.rs`：
- `breaker_copies_and_sacrifices_at_the_next_end_step`：Test Breaker で Test Bear のコピーのトークン（速攻）を作る。次の終了ステップの始めに遅れた誘発が積まれ、トークンを生け贄にする（`Sacrificed`）。次のターンの終了ステップには何もない。
- `breaker_activated_in_the_end_step_waits_for_the_next_one`：終了ステップの始めの後に起動すると、次のターンの終了ステップで生け贄にする。
- `breaker_leaves_a_flickered_or_stolen_token_alone`：明滅したトークン（戻らない）と、ほかのプレイヤーがコントロールを得たトークンは、生け贄にしない。誘発はそれでも解決する。
- `breaker_twice_remembers_each_token_apart`：2回起動すると、2つの遅れた誘発がそれぞれ自分のトークンを生け贄にする。`Links` に何も書かない。
- `shimmer_token_exiles_itself_at_each_end_step`：Test Shimmer のトークンは速攻と与えた誘発を持ち、次の終了ステップで自身を追放する。源はトークン。Test Breaker でそのトークンをコピーしたトークンも、両方の与えた能力を持つ（CR 707.9b）。
- `mastermind_draws_on_an_opponents_second_card`：P2 が引くステップで1枚目、効果で2枚目を引くと、P1 の Test Mastermind が誘発し、P1 が1枚引く。3枚目では誘発しない。P1 自身の2枚目では誘発しない。Test Mastermind が出る前の引くことも数える。
- `drawing_three_triggers_once`：そのターン初めての「3枚引く」で、誘発は1回。
- `a_replaced_or_empty_draw_does_not_count`：置換された引くことと、空のライブラリーからの引くことは数えない。
- `a_command_zone_draw_counts`：CR 903.9b で統率領域へ行った引くことは数える（古いエンジンと同じ。決めたことの 13）。
- `each_player_draws_in_turn_order_from_the_active_player`：Test Mastermind の起動型能力を P2 のターンに P1 が起動すると、P2、P3、P1 の順に引く（CR 121.2c）。

`tests/fork.rs`：版 13 の固定したハッシュを書き直す。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core`
Expected: FAIL

- [ ] **Step 3: 実装する**

- 決めたことの 12〜14 と S10、S11 のとおり。
- 与えた能力の枠は、`lower.rs` の `granted_base` と `exception_abilities` が今も `CreateTokenCopy` の例外（キーワードも）を数えている。その数え方を変えずに、誘発型能力を枠に置く。
- `create_token_copy` は、与える面を `copy_values_with` に渡す（今のキーワードだけの道をまとめる）。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core && cargo test -p mettle-parity`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core tests/fixtures/synthetic-combat-cards.yaml
git commit -m "mettle-core: token copies that remember their tokens, copy exceptions with a triggered ability, and the turn's draw count with triggers on a player's second card each turn (CR 603.7b, 707.9a, 707.9b, 121.2)"
```

---

### Task 7: 照合の道具（合成）：E4h のカード、デッキ、統率者、名前の一覧、要約、KD-30

**Files:**
- Modify: `crates/mettle-parity/src/cards.rs`（`E4H_ADDED`、`E4H_CARDS`、`card_sets_e4h`、`synthetic_cards` が新しいファイルを読む）、`src/decks.rs`（`E4H_LANDS`、`e4h_deck`、`e4h_commanders`）、`src/run.rs`（`DeckKind::E4h`、`GameReport` の数）、`src/snapshot.rs`（`ChooseAttacked` の中身、墓地の対象）、`src/known/mod.rs`（名前の一覧）
- Create: `crates/mettle-parity/src/known/e4h.rs`（KD-30）、`tests/known_e4h.rs`
- Test: 同じファイルの `mod tests`、`tests/known_e4e.rs`（プールのテストを `card_sets_e4h()` に移す）、`tests/lockstep.rs`、`tests/known_e4h.rs`

**Interfaces:**
- Consumes: Task 2〜6
- Produces:

```rust
// crates/mettle-parity/src/cards.rs
pub const E4H_CARDS: [&str; 167];                     // E4G_CARDS then the 11 cards of decided 2
pub fn card_sets_e4h() -> Result<CardSets, String>;
// crates/mettle-parity/src/decks.rs
pub const E4H_LANDS: [u32; 19];                       // E4G_LANDS then 163
pub fn e4h_deck(game_seed: u64, seat: usize, size: usize, land_permille: u64) -> Vec<u32>;  // seat stream 0xDE48_0000
pub fn e4h_commanders(game_seed: u64, seat: usize) -> Vec<u32>;  // decided 15, stream 0xC480_0000
// crates/mettle-parity/src/run.rs
DeckKind::E4h { land_permille: u64 }
// crates/mettle-parity/src/known/e4h.rs
// KD-30: a shockland an effect puts onto the battlefield tapped enters untapped in the old engine once its life is paid (CR 614.1c, 616.1f)
```

名前の一覧（それぞれの一覧の文書の決まりのとおり、プールから導くテストが決める。見込みは次のとおり）：
- `MANA_SOURCES` と `BLUE_SOURCES`：Test Shock Grave。
- `SORCERY_SPEED_SPELLS`：Test Blossom、Test Weaver、Test Seeker、Test Triton、Test Kitten、Test Breaker、Test Shimmer（瞬速のない呪文）。
- `TYPELESS_LANDS`、`LIFE_COST_SOURCES`、`SORCERY_ABILITIES`：足すものはない見込み（Test Shock Grave の2点はコストでなく置換の中の支払い）。
- 一覧の文書の「E4g の pool」を「E4h の pool」にする。

- [ ] **Step 1: 落ちるテストを書く**

`src/cards.rs`：
- `e4h_sets_line_up_167_cards`：両方のプールで、DefId 0〜166 の名前、特性、印刷の能力の並びが同じ。156〜166 は決めたことの 2 の順（Task 2 の共通の助けを使う）。

`src/decks.rs`：
- `e4h_decks_are_deterministic_and_use_the_new_cards`：呪文は E4g の呪文と 156〜162、164〜166、土地は `E4H_LANDS`。
- `e4h_commanders_cover_the_four_shapes`：決めたことの 15 の4つの形が、決まった種で出る。

`src/snapshot.rs`：
- `a_choose_attacked_decision_has_the_same_detail_on_both_sides`：古い `ChooseAttacked` と新しい `ChooseAttacked` が同じ中身（トークンの名前とプレイヤーの列）になる。
- `a_graveyard_target_has_the_same_detail_on_both_sides`：スタックの項目の墓地のカードの対象が、両方で名前と領域で同じになる。
- `a_tap_or_untap_decision_has_the_same_detail_on_both_sides`：`Optional` の `kind` が両方で `TapOrUntap`。

`tests/known_e4e.rs`：名前の一覧をプールと比べるテストを `card_sets_e4h()` で読む。

`tests/known_e4h.rs`：
- `kd_30_reproduces`：作り物のカード（Test Triton と Test Shock Grave）で、P1 が Test Triton を起動し、一番上の Test Shock Grave に2点を払う。古いエンジンではアンタップ状態、mettle-core ではタップ状態で、最初のずれを KD-30 が説明する。
- `kd_30_negatives`：払わなかったとき（両方タップ状態、ずれなし）、外の「タップ状態で」のない移動（Test Fetch が出した Test Shock Grave に払う。両方アンタップ状態）、別の土地のタップ状態の違い、の3つを KD-30 が説明しない。

`tests/lockstep.rs`：
- `an_e4h_game_agrees_to_the_end`：e4h のデッキで1試合を最後まで回し、説明のつかないずれがない。攻撃の誘発、追加の戦闘、墓地から唱えること、明滅のどれかが起きる種を選んで固定する。

`src/run.rs`：`GameReport` に E4h の仕組みの数を足す。攻撃の誘発を積んだ数、攻撃している状態で出たトークンの数、追加の戦闘の数、墓地から唱えた数、明滅した物の数、`TapOrUntap` と、モードを持つ誘発の `ChooseMode` の数、2枚目を引いたときの誘発の数。E4g の数と同じく、mettle-core の記録か選んだ行動から数える。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: FAIL

- [ ] **Step 3: 実装する**

- `synthetic_cards` は、凍結したファイル、parity のファイル、`synthetic-mana-cards.yaml` に加えて、`tests/fixtures/synthetic-combat-cards.yaml` を読む。
- KD-30：観測した形だけを認める。ずれは、その土地のタップ状態の違いだけ（と、その違いから出る次の判断の、その土地のマナ能力の有無）で、古いエンジンの記録にその土地の `Replaced` と、その後の2点の `LifeLost` があり、その移動が `BattlefieldTapped` への効果の移動であること。判じ方の細部は再現と否定のテストで決め、doc に CR 614.1c と 616.1f を引く。
- 名前の一覧と `mana_to_hand` を上のとおりにする。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-parity
git commit -m "mettle-parity: the E4h card set, decks and commanders, the attacked-player and graveyard-target details in the snapshots, the name lists for the E4h pool, and KD-30 (a shockland put onto the battlefield tapped; CR 614.1c, 616.1f)"
```

---

### Task 8: 組と CLI

**Files:**
- Modify: `crates/mettle-parity/src/suite.rs`（`e4h()`、`e4h_smoke()`、`e4h_real()`、`e4h_real_smoke()`）、`tests/suite.rs`、`tests/real.rs`、`crates/mettle-mtg/src/main.rs`

**Interfaces:**
- Consumes: Task 7
- Produces:

```rust
// crates/mettle-parity/src/suite.rs
pub fn e4h() -> Vec<Config>;              // E2's 84 rows, E4h decks with commanders, seeds splitmix64(0x2026_E480 ^ i), cap E4H_MAX_DECISIONS
pub fn e4h_smoke() -> Vec<Config>;        // E2-smoke's 4 rows, 30 games each, cap E4H_SMOKE_MAX_DECISIONS
pub fn e4h_real() -> Vec<Config>;         // e4f_real's five rows, seeds splitmix64(0x2026_E488 ^ i), cap E4H_REAL_MAX_DECISIONS
pub fn e4h_real_smoke() -> Vec<Config>;   // the same five rows, 8 games each
pub const E4H_MAX_DECISIONS: u64 = E4G_MAX_DECISIONS;
pub const E4H_SMOKE_MAX_DECISIONS: u64 = E4G_SMOKE_MAX_DECISIONS;
pub const E4H_REAL_MAX_DECISIONS: u64 = E4G_REAL_MAX_DECISIONS;
```

- [ ] **Step 1: 落ちるテストを書く**

`src/suite.rs` の `mod tests`：
- `e4h_has_the_e2_rows_with_e4h_decks`（`assert_derived_from_e2`）
- `e4h_real_has_the_five_real_rows`：名前と試合の数（合わせて 800）が `e4f_real()` と同じで、種と上限が上のとおり。
- `every_suite_row_has_its_decision_cap` を広げる。

`tests/suite.rs`：
- `e4h_smoke_has_no_unexplained_divergence`（`run_smoke`）：説明のつかないずれが 0。上限で止めた試合の数は測った数に固定する。Task 7 の E4h の仕組みの数のうち、0 より多いものを固定する。

`tests/real.rs`：
- `e4h_real_smoke_has_no_unexplained_divergence`（DB がなければ通る）：説明のつかないずれが 0。数は固定しない（`run_real_smoke`）。
- `the_accepted_count_is_printed`：受け付けた数を出す（見込みは 138）。10 枚のどれも拒否の理由に出ないことを確かめる（E4g の 15 枚の一覧に足す）。
- `the_real_decks_have_their_partners`：thrasios-tymna の統率者は Thrasios と Tymna、rograkh-silas は Rograkh と Silas（`the_real_decks_keep_their_size` と同じ読み方）。
- `a_refused_commander_still_counts_for_the_identity`：決めたことの 15 のとおり、`real_cards` の第2引数で Silas の IR を mettle-core だけが拒否する形に替え、rograkh-silas の置き換えに Island と Swamp が残ることを確かめる。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity suite real`
Expected: FAIL

- [ ] **Step 3: 組と CLI を作る**

- `--suite e4h`、`e4h-smoke`、`e4h-real`、`e4h-real-smoke` を、ヘルプと知らない組の文言に足す。実在の組は E4f と同じく DB の識別子と受け付けた枚数を標準エラーと `--json` に出す。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-parity crates/mettle-mtg
git commit -m "mettle dev parity: the e4h, e4h-smoke, e4h-real and e4h-real-smoke suites, the real decks' partner pairs, and the refused-commander identity test kept with a substituted definition"
```

---

### Task 9: 出口のゲート、KD、速さ、文書

E4g の Task 8 と同じく、1つの課題の下で3回に分けて順に出す：9a が Step 1〜2（ゲートと、そこで見つかったものの直し）、9b が Step 3〜4（速さと、WSL を含む確かめ）、9c が Step 5〜6（文書。9a と 9b の数を使う）。

**Files:**
- Modify: `crates/mettle-parity/src/known/e4h.rs`、`tests/known_e4h.rs`（KD を足すとき）、ゲートで見つかった mettle-core の誤りの所
- Modify（文書）：`CLAUDE.md`、`docs/00 Home.md`、`docs/09 Roadmap/Roadmap.md`、`docs/08 Testing/Testing Strategy.md`、`docs/12 Open Questions.md`（Q47、Q55）、この計画（frontmatter と Execution notes）

- [ ] **Step 1: ゲートを回す**（どれもバックグラウンドで、1つずつ）

Run: `./target/release/mettle dev parity --suite e4h --threads 16`
Expected: 3,460 試合、説明のつかないずれ 0。

Run: `./target/release/mettle dev parity --suite e4h-real --threads 16`
Expected: 800 試合、説明のつかないずれ 0。受け付けた数は 159 枚のうち 138 枚の見込み。

Run: `./target/release/mettle dev parity --suite e4g-real --threads 16` と `--suite e4f-real --threads 16`
Expected: どちらも 800 試合、説明のつかないずれ 0。判断の数は E4g の終わりと違ってよい（決めたことの 15）。

- 説明のつかないずれが出たら、次のどれかにする。
  - mettle-core の誤りなら直す。作り物のカードの単体テストとともに別のコミットにする。
  - 古いエンジンの CR からのずれなら、決めたことの 16 に書き足し、KD-31 以降を、再現するテストと否定のテストとともに `tests/known_e4h.rs` に載せる。再現は作り物のカード（E4h の作り物のカードか、実在のカードと同じ IR を持つもの）で書く。観測した形だけを認める。
  - 実在のカードの仕組みを mettle-core が誤って動かし、直すのが E4h の範囲を大きく超えるなら、その IR の形を `lower` で `(plan E4)` の理由で拒否する（構築による正しさ）。そのカードは組の中で基本土地に替わる。どの計画で入れるかを Execution notes と Q55 に書く。
- 上限で止めた試合は、その数と、それがどれも両方のエンジンで同じ終わらないループか、同じ長い試合であることを確かめて書く。
- 実在の組の数は、使った DB の識別子とともに書く。

Run: e4g、e4f、e4e、e4d、e4c、e4b、e4a、e3b、e3、e2、e1 のゲートを `--threads 16` で。
Expected: どれも説明のつかないずれ 0。判断の数と上限で止めた試合の数は、E4g の終わりと同じ。

- e4g：3,335,094 判断、上限 0
- e4f：3,730,300 判断、上限 2
- e4e：5,208,801 判断、上限 2
- e4d：5,237,105 判断、上限 4
- e4c：4,798,504 判断、上限 4
- e4b：4,441,992 判断、上限 1
- e4a：4,749,739 判断
- e3b：5,168,439 判断
- e3：8,164,813 判断
- e2：13,573,681 判断
- e1：16,730,467 判断（3,740 試合）

数が変わったら、その原因（たとえばループの鍵や CR 508.8 の飛ばしの変更）を確かめ、両方のエンジンが一致したまま変わったことを Execution notes に書く。

- [ ] **Step 2: ゲートの直しを Commit**

```bash
git add crates/mettle-parity crates/mettle-mtg
git commit -m "mettle dev parity: the E4h gates (167 synthetic cards, and the four verified decks with their commanders and combat) match the old engine decision by decision"
```

- [ ] **Step 3: 速さを測る**

- e2 の遅い設定を `--threads 1` で、論理 CPU 4（マスク 0x10）に固定し、E3b の終わりの木（64ea875）と交互に2回ずつ測る。静かな機械で。
- 比が 1.10 以下であること（E4g の終わりは 0.838）。超えたら、大きい所から直してから先へ進む。
- e4h、e4h-real、e4g-real、e4f-real のゲートの時間も書く（予算はない）。

- [ ] **Step 4: 確かめる**

Run: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
Run: WSL で `CARGO_TARGET_DIR=$HOME/mettle-target cargo test --workspace`（WSL に DB がなければ、実在のテストは何もせずに通る）
Run: `./target/release/mettle dev cr-check && py -3 -I tools/vault/check_links.py docs`
Expected: すべて通る。リンクの確かめの出力は空。E4h が足した `expect(dead_code)` と `allow(dead_code)` が残っていない。

- [ ] **Step 5: 文書**

- `CLAUDE.md`：
  - 段階の段落を「E4h done、E4i next」にし、E4h のゲートの数（実在の組は DB の識別子と受け付けた数とともに）を入れる。
  - 「Where things are」に E4h（攻撃の誘発と攻撃している状態で出るトークン、追加の戦闘、戦闘ダメージの誘発とターンの記録、墓地の対象と唱えてよい、公開、タップかアンタップ、モードを持つ誘発、明滅、覚えたトークンのコピー、2枚目を引いたとき）と、新しい作り物のカードのファイルを書く。コマンドに `--suite e4h` と `--suite e4h-real` を足す。
- `docs/00 Home.md`、`docs/09 Roadmap/Roadmap.md`：E4h done、E4i next。
- `docs/08 Testing/Testing Strategy.md`：E4h の組の段落（ゲート、上限、速さ、`e4f-real` と `e4g-real` が受け付けるカードとともに変わること、実在の組のパートナー）と、KD-30 とゲートで足した KD。
- `docs/12 Open Questions.md`：
  - Q47：R-a を乗り換えの後へ移す（決めたことの 1 の理由とともに）。
  - Q55：E4h の項目を閉じる（攻撃と戦闘ダメージの誘発、攻撃している状態で出るトークン、モードを持つ誘発、Heat Shimmer の例外、`second_each_turn`、Thrasios の外の「タップ状態で」の KD、パートナーの組、仕掛けたテスト、`CantActivate` の領域）。決めたことの 16 の見えないものを書く。統率領域へ行った引くことの項目に、E4h で両方が同じく数えることを書く。
- この計画：frontmatter を `status: complete` にし、Execution notes に、実行中の判断と、ゲートと速さの数と、受け付けた実在のカードの数を書く。

- [ ] **Step 6: Commit**

```bash
git add CLAUDE.md docs
git commit -m "docs: plan E4h done; the E4h gates, the verified decks' commanders and combat, and the behaviours parity cannot see in Testing Strategy, Q47, Q55 and the plan's Execution notes"
```

---

## Execution notes

実行中の裁定と、計画の文から離れた所。日付は 2026-12-29。

### 実行中の裁定

- **R-0a**：T3〜T6 が行番号で引く `lower.rs` の拒否テストは、T1 で移した `card/lower_tests.rs` の同じテスト。
- **R-0b**：プールにないカードが要るテストは、同じ IR を持つ既存の作り物か、`e4h_with` の作り物を使う。IR で書けなければ、同じエンジンの道で状態を作り、報告に書く。
- **R-0c**：T3 以降、実在のカードは実行時に受け付けられる。実在の smoke の説明のつかないずれは、mettle-core の誤りなら直し、古いエンジンの CR からのずれなら記録して、T7 か T9 の KD まで赤のままでよい。合成の smoke は変えてはならない。
- **R-0d**：Silas が受け付けられると落ちる `a_refused_commander_still_counts_for_the_identity` の書き換え（決めたことの 15）は、T8 でなく T4 に前倒しする。
- **R-2a**：「MOON の一覧のすべての名前」は、MOON が定数1つなので、どの照合の組にも Moon のようなカードがほかにないことを固定するテストで行う。
- **R-2b**：`Activation { restricted, from_hand }` は、ブリーフの `manual` の代わりの名前でよい。
- **R-3a**：攻撃の誘発の源（Najeela）が解決の前に去ったら、mettle-core は源の最後の情報でトークンを作る（CR 608.2h、113.7a）。古いエンジンは作らないので、写さず KD-31 にする（T7）。
- **R-3b**：**計画の誤り。** 決めたことの 4 の CR 508.8 の飛ばし（`!attackers.is_empty()`）は、KD-5 が説明する古いエンジンのずれを写すことになる。「宣言されたか、攻撃している状態で出たか」の印を残し、KD-5 はそのまま。
- **R-3c**：mettle-core にはターンを終える効果がない（`(plan E4)` で拒否）。`procs/ending.rs` は変えず、テストはターンの始めの戻しと拒否を確かめる。**持ち越し**：その効果を入れる計画は、`extra_combats` をそこで戻す（決めたことの 5）。
- **R-5a**：明滅で戻るオーラは、古いエンジンと同じく付け先を聞く（CR 303.4f、303.4g）。mettle-core の追放に残す形は CR から離れていたので、KD にせず、今の `Frame::Place` の道に入れた。
- **R-6a**：DefId 164 の名前は「Test Mirror Breaker」（「Test Breaker」は E4b のカードの名）。
- **R-6b**：古いエンジンが、運カウンターのない相手の Gemstone Caverns の両方の分かれ道を Fellwar Stone に数え、Najeela の能力を出す（CR 106.7）。mettle-core の誤りではないので、KD-26 を広げる。
- **R-7a**：入るときにコピーになったもの（Test Mimic）の色も、古いエンジンは自身のカードで判じる（CR 702.16e、707.2）。KD-13 を、ダメージと死亡の形に広げる。
- **R-9a**：出口のゲートは、コントローラーが背景で1つずつ回し、9a の実装者には見つかったものだけを渡す。
- **R-9b**：T5 m-3（置くたびの `aura_hosts`）の守りは、速さの比が 1.10 を超えるか、プロファイルに出るときだけ入れる。超えなかったので入れない。

### 出口のゲートで直したもの（Task 9a）

892bfd2 の4つのゲート（`--threads 16`）は、説明のつかないずれが 41（e4h 11、e4h-real 15、e4g-real 8、e4f-real 7）。

- **mettle-core の誤り1つ**（35e7309）：フェイズ・アウトしたパーマネントを生け贄にできないのに、`Sacrificed` を記録していた（CR 702.26b、701.21a）。
- **照合の道具の誤り2つ**：KD-31 の判断の形の相手の順（ターンの順）と、同時に敗れた者の一覧の順（席の順にそろえる）。
- **KD**：KD-32（新）と、KD-11、KD-14、KD-26（6つ目の形の新しい形）、KD-27（Metal Mox の形）、KD-29、KD-30、KD-31 を広げた。
- **レビューの直し**（36cd7c5）：KD-30 と KD-27 の支払いの探りが、コストと混成・ファイレクシアのシンボルの払い方をすべて試す（CR 118.9、107.4e、107.4f）。前は 0 番だけを選び、mettle-core の支払いの誤りを覆いえた。
- `known_layers.rs` の KD-16 のトークンの否定は、同じ原因の KD-11 の期待に変わった。

Task 7 でも道具を1つ直している：KD-27 が数えるクリーチャーに、フェイズ・アウトしたトークンも入れた（seed 821）。

E4h の全体で KD-30、KD-31、KD-32 を足し、KD-13（R-7a）、KD-26（R-6b、9a）、KD-11、KD-14、KD-27、KD-29、KD-30、KD-31（9a）を広げた。

### 出口のゲート

4dfc0c1（release、`--threads 16`、1つずつ、静かな機械）。DB は `scryfall-2026-12-24#dd87b7fe`、実在のカードは 159 枚のうち **138 枚**を受け付けた（E4g の終わりは 128。見込みのとおり）。

| 組 | 試合 | 判断 | 説明のついたずれ | 説明のつかないずれ | 上限で止めた試合 | 秒 |
| --- | --- | --- | --- | --- | --- | --- |
| e4h | 3,460 | 4,221,359 | 479 | 0 | 1 | 186.9 |
| e4h-real | 800 | 2,570,394 | 186 | 0 | 0 | 142.7 |
| e4g-real | 800 | 2,589,142 | 187 | 0 | 0 | 143.3 |
| e4f-real | 800 | 2,546,713 | 223 | 0 | 0 | 134.0 |

- e4h の上限の試合は `p5-x100-land600-pass700-keep700-concede0-random` game 7（seed 0x6f0451e83d74d564）。30,000 判断までずれがなく、両方のエンジンが一致する終わらない Test Mirror のループ（Q55）。
- e4f-real と e4g-real は、受け付けるカードが増えたので、判断の数が E4g の終わりと違う（決めたことの 15）。E4g の終わりに上限だった e4f-real の試合（Kinnan と Basalt Monolith のループ）はもうない。
- 古いゲート（95c0f86 で回した。mettle-core の振る舞いは 35e7309 が最後）は、どれも説明のつかないずれが 0 で、判断の数と上限の数が E4g の終わりと同じ：e4g 3,335,094（0）、e4f 3,730,300（2）、e4e 5,208,801（2）、e4d 5,237,105（4）、e4c 4,798,504（4）、e4b 4,441,992（1）、e4a 4,749,739、e3b 5,168,439、e3 8,164,813、e2 13,573,681、e1 16,730,467（3,740 試合）。

### 速さと確かめ（Task 9b）

- e2 の遅い設定（`p3-x100-land400-pass300-keep700-concede0-random`、`--threads 1`、論理 CPU 4 のマスク 0x10、交互、静かな機械）：E4h（36cd7c5。4dfc0c1 との違いはテスト用の cfg だけ）は 89.95 s と 90.35 s、64ea875 は 105.72 s と 104.46 s。どれも 313,251 判断。**比 0.858**（予算は 1.10 以下。E4g の終わりは 0.838）。
- `cargo test --workspace` は Windows と WSL で 1,470 通過、0 失敗、4 無視。`cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、cr-check、リンクの確かめは通る。E4h が足した `expect(dead_code)` は `TurnState::extra_combats()` の1つで、`#[cfg(test)]` にした（4dfc0c1）。

### 持ち越し

照合で見えないものと KD の限界は、決めたことの 16 と Q55 の **From plan E4h** にある。

### 最終レビュー

ブランチ全体（019e35b..88e591d）を Opus がレビューした。Critical はなく、誤った裁定もない。判定は「直せばマージできる」。

修正の一括（文書、コメント、テストの追加だけ）で直したもの：

- **コメント**：`attack_tests.rs` の能力の番号、`Combat::enter` の CR 508.4 と 508.4d、CR 508.8 の飛ばし（R-3b）、`Filter.attacking` が降りる先、覚えたトークンに引いていた CR 607.2a（603.7c に）。
- **文書**：[[Testing Strategy]] の KD-27、KD-30 の条件と、KD-31、KD-32 の再現テストとゲートの回数。この Task 9a の節の読みにくい項目。
- **テスト**：`known_layers.rs` で KD-16 の照合そのものがトークンを断ること。`run.rs` で `Walk::needs_land` のコストの選び（CR 118.9）と、2通りのシンボルのどちらも土地が要る場合（CR 107.4e）。
- **持ち越し**：台帳にしかなかったものを [[12 Open Questions]] の Q55（From plan E4h (carried)）に記録した。

修正の裁定：

- **R-F1**：Task 4 m-1（`MayCastThisTurn` がどの対象の枠でも降りる）は、降ろしを直さず Q55 に記録する。直すと全ゲートの回し直しになり、受け付けるカードは届かない。
- **R-F2**：この一括は振る舞いを変えない（mettle-core と mettle-parity のテスト以外はコメントだけ）ので、ゲートは回し直さない。
