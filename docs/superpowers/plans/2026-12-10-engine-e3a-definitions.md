---
type: plan
status: complete
tags: [engine, fork]
updated: 2026-12-11
---

# エンジンのコアの作り直し E3a「定義と実行」 実装計画

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `mettle-core` がカードの IR をコンパイルして実行するようにし（`lower` による効果の木、再開できる効果のタスク、モード、カード専用の手続きの登録）、`mettle-library` の最初の部分を作り、E2 の最終レビューが E3 に回した課題（Q55）を片づけ、E2 の 13 枚に合成の IR カード 31 枚を加えた 44 枚のデッキで古いエンジンと判断ごとに一致させる。

**Architecture:** `lower` は IR（`mettle_cards::ir`）を、文字列を持たない効果の木 `Eff`（`card/effect.rs`）とフィルター `Filter`（`card/filter.rs`）にコンパイルする。解決すると、呪文の効果は1つのタスク `Task::Effect(EffectTask)` として動く。`EffectTask` は実行中の文脈 `EffectCtx` と、フレームのスタックを持つ。フレームは効果の木の中の位置を、古いエンジンと同じ子の番号の道（`Path`）で指す。状態を変える手順は、変えるのと一緒に次のフレームを積む。判断を出すフレームは自分を積み直してから聞き、選択肢を状態だけから作る。だから投了で一番上のタスクを回し直すと、聞いている手順だけが同じ判断を出し直す（Q55）。カード専用の手続き（Doomsday、Tainted Pact）は名前で引く登録表に置き、コアの列挙型にカード名を入れない。照合は古いエンジンの判断の順番、選択肢の並び、表示文字列、乱数の順番を写す（設計 §4.2 の B1）。古いエンジンが CR に反する3か所は説明済みの違い KD-3〜KD-5 にする。

**Tech Stack:** Rust 1.99.1 のワークスペース。mettle-core の依存は E2 から変えない（serde、smallvec、thiserror、rand_chacha 0.10、rand_core 0.10、mettle-types、mettle-cards）。新しい mettle-library は mettle-core、mettle-cards、mettle-data、mettle-types に依存する。mettle-parity は E2 の依存に mettle-library と mettle-data を足す。

**Spec:** `docs/superpowers/specs/2026-12-09-engine-core-design.md`（§5.10 の3。§5.1、§5.3、§5.4、§5.5、§5.9 と §7 に従う）。E2 の計画 `docs/superpowers/plans/2026-12-09-engine-e2-casting.md`（G1〜G12 と決めたことは引き続き有効）。E3 に回った課題は `docs/12 Open Questions.md` の Q53 と Q55。

## Global Constraints

- ADR-0004：判断の状態機械。エンジンは合法な選択肢だけを出す。CR がプレイヤーに与える選択を黙って自動で決めない。断る選択肢は 0 番（設計 §3、§5.5）。古いエンジンが選択肢 1 つの判断を出さずに進める所（H5 の自動で取る場合など）は、古いエンジンと同じに出さない。
- ADR-0005：試合の動きと出力のバイト列に、HashMap の反復順、浮動小数点、壁時計を使わない。BTreeMap か並べた Vec を使う。`mettle dev parity` の標準出力に時間を入れない。経過時間は標準エラーに `elapsed: <秒>s` と出す。
- CR の番号を引用し、`docs/_external/cr-lf.txt`（2026-06-19 版）で確かめる。`./target/release/mettle dev cr-check` が通ること。
- `unsafe` は使わない（ワークスペースで forbid）。
- ツールチェーンは 1.99.1。Windows（MSVC）と WSL の両方で通す。WSL では `CARGO_TARGET_DIR=$HOME/mettle-target` を使う。
- 手元のテストは `cargo test --workspace`。`cargo fmt --all --check` と `cargo clippy --workspace --all-targets -- -D warnings` も通す。公開の型はすべて `Debug` を持ち、テストでも `unwrap()` を使わない（`unwrap_or_else(|e| panic!("{e}"))`）。
- 古いエンジンは凍結する。`crates/kiln-engine` と `crates/mettle-policy` は変えない。`tests/fixtures/synthetic-ir-cards.yaml` も変えない（古いエンジンの `m3_test_set` とゴールデンが読む）。
- mettle-core が依存するのは mettle-types、mettle-cards、rand_chacha、rand_core、serde、smallvec、thiserror だけ。mettle-data、mettle-library、kiln-engine には dev-dependency でも依存しない（設計 §5.1）。
- 公開する API は、この計画の Interfaces に `pub` と書いたものと E1、E2 のものだけ（設計 §5.8）。状態の部品の項目は非公開にし、部品の外からは部品の `pub(crate)` の関数でしか変えない（設計 §5.2）。
- 実行中に文字列を比べない。カード名、サブタイプ、名前の保存先、マナ・コストは `lower` で整数か解析済みの値にする（設計 §5.3）。
- カードの書き方（IR、`cards/defs` の YAML、シナリオの形）は変えない。mettle-core のテストと mettle-parity は合成のカードだけを使う。WotC、Scryfall、MTGJSON の内容はコミットしない。
- 古いエンジンの振る舞いのうち CR に反し、照合で見えるものはまねず、`crates/mettle-parity/src/known.rs` に CR の根拠と再現するテストとともに載せる（設計 §5.9）。E3a で増えるのは KD-3、KD-4、KD-5（決めたことの6〜8）。照合で見えない違いは、まねるかどうかを決めたことの9と10に書き、Q54 に記録する。
- Accepted の ADR と矛盾させない。vault の文書は frontmatter（`type`、`status`、`tags`、`updated`）と `[[リンク]]` を守り、見つけたことは `docs/12 Open Questions.md` に書く。
- ブランチ `feat/engine-e3`（作成済み、`main` から切った）でタスクごとにコミットする。push は計画がすべて終わったときにコントローラーだけが行う。コミットメッセージの最後に `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` を付ける。

## Review Focus

- 自分が選んでいる途中で投了するプレイヤー。期待：Test Purge では、そのプレイヤーの生け贄の選択だけがなくなり、後の順番のプレイヤーは生け贄に捧げる（CR 800.4a、608.2c。KD-3）。効果の支払いの途中でほかのプレイヤーが投了したら、同じ支払いがもう一度聞かれる（KD-4）。→ Task 4 の `purge_goes_on_for_the_others_when_a_chooser_concedes`、Task 7 の `another_players_concession_asks_the_effect_payment_again`。
- ライブラリが足りない、または空のときのライブラリの効果。期待：できるだけのことをし（CR 609.3）、パニックしない。占術 2 で 1 枚なら 1 枚だけ見て、0 枚ならイベントも判断もない（CR 701.22b）。空のライブラリを探しても `Searched`（0 枚）が記録され、切り直す。→ Task 5 の `library_effects_do_what_they_can_with_a_short_library`。
- 効果の中で、先に動かしたオブジェクトを後で参照する。期待：Test Exile は、追放したクリーチャーの最後のパワーと最後のコントローラーを使う（CR 608.2h）。→ Task 6 の `exile_gains_life_from_the_power_the_creature_had`。
- スタックを離れた呪文を対象にした打ち消し。期待：対象がすべて不正になるので解決されない（CR 608.2b）。呪文は自分自身を対象にできない（CR 115.5）。→ Task 6 の `a_counterspell_whose_spell_left_does_not_resolve`、`counterspell_targets_spells_top_first_but_not_itself`。
- 2つのモードのうち一方の対象だけがなくなったモードの呪文。期待：もう一方のモードは行われる（CR 608.2b）。→ Task 8 の `command_still_draws_when_its_creature_is_gone`。

---

## 決めたこと（設計がこの段階について決めていないこと）

1. **E3 を2つの計画に分ける。** E3a（この計画）は「定義と実行」：IR のコンパイル、効果の実行、モード、カード専用の手続きの登録、mettle-library の最初の部分。E3b は「コストと起動」：マナ以外のコスト（CR 601.2h の他の部分）、X（CR 107.3a）、混成とファイレクシアの記号、代替コスト、追加コスト、キッカー、「最大 N 個」の対象、起動型能力とスタックに載る能力、コストや選択を持つマナ能力、分割秒、Q53。E3b は E3a の効果の実行の上に作る（起動型能力の解決もコストの選択も効果のタスクを使う）。それぞれ自分の照合のゲートで終わる（設計 §5.10 の「各計画はずれが 0 件で終わる」）。
2. **E3a のカードは 44 枚。** 新しいプールの DefId は次の順に 0〜43。
   - 0〜12：E2 の 13 枚（同じ順）。
   - 13〜41：`tests/fixtures/synthetic-ir-cards.yaml` の次の 29 枚を、ファイルの順に：Test Tutor、Test Land Seeker、Test Seal、Test Scry、Test Ponder、Test Brainstorm、Test Windfall、Test Exile、Test Ritual、Test Prism、Test Tax、Test Consult、Test Gamble、Test Purge、Test Mind Rot、Test Ascension、Test Reckoning、Test Bounce、Test Bargain、Test Seer、Test Sign、Test Charm、Test Command、Test Counterspell、Test Pierce、Test Enchantment、Test Blade、Test Reversal、Test Tuck。
   - 42〜43：照合だけのカード 2 枚（`crates/mettle-parity/cards/escapes.yaml`、`parse_synthetic` の形）。
     - Parity Doomsday（`{B}{B}{B}`、Instant）：`seq: [escape: {function: doomsday}, lose_life: {who: you, amount: {half_rounded_up: {life_of: you}}}]`。
     - Parity Pact（`{1}{B}`、Instant）：`escape: {function: tainted_pact}`。

   ほかの合成の IR カードは E3b か E4 に回す。攻撃できるクリーチャー、誘発、常在型能力、置換効果、トークン、カウンター、パンプ、統率者、コピー、遅延誘発を使うからである。Test Guardianship は統率者の条件を持ち、Test Tower は統率者の固有色を使う。古いエンジンのプールは `CardPool::new()` から作り、この順に `try_add` する。E2 の 13 枚は `CardPool::test_set()` の定義を複製し、YAML の 31 枚は `CardDef::new(synthetic(..), abilities)` で作る。E2 の組（`e2`、`e2-smoke`）は `test_set()` のまま変えない。
3. **IR は文字列のない効果の木にコンパイルする。** `lower` は E3a のカードが使う IR だけを `Eff`、`Qty`、`PlayerSel`、`ObjRef`、`ObjSet`、`Recipient`、`Dest`、`Cond`、`Filter`、`TargetSpec` にし、ほかはすべて `Unsupported` で拒否する。拒否の理由は `"ability {i}: {何} (plan E3b)"` か `"ability {i}: {何} (plan E4)"` の形で、入れる計画の名前を書く。振り分けの決まり：コストと起動に関わるもの（起動型能力、マナ以外のコスト、X、混成とファイレクシア、代替コスト、追加コスト、キッカー、最大 N 個の対象、分割秒）は E3b、それ以外（誘発、常在、置換、戦闘のキーワード、トークン、カウンター、パンプ、統率者、コピー、遅延誘発、層、プレインズウォーカー）は E4。`SpellEffect` はなくす。
   - **道の番号は古いエンジンと同じ**にする（`effects.rs:433-469`）：Seq は i 番目、Modal はモード m、May・Unless・ForEachPlayer は 0、IfDoes は 0 が行動・1 が then・2 が otherwise、If は 0 が then・1 が otherwise。
   - **名前の保存先**（`store: name`）は能力ごとに 0 から番号を振る。
   - **マナの袋**は `lower` で求めておく（H12）。
4. **効果は再開できるタスクで動く（Q55）。** `Task::Effect(EffectTask)` が、フレームを後入れ先出しで実行する。約束は2つ。
   - (a) 状態を変える手順は、変えるのと一緒に、次に動くフレームを積む。
   - (b) 判断を出すフレームは、自分を積み直してから `decide(.., Task::Effect(t))` で聞く。このときイベントを記録せず、状態も変えない。選択肢はそのときの状態から作る。

   だから回し直しは、聞いている手順だけを繰り返す（たとえば、引いた後で戻すカードを聞いているときに投了があっても、もう一度は引かない）。`check_rerun` が判断ごとにこれを確かめる。Task 1 で、イベントが記録されないことも確かめるようにする。
5. **解決の順は古いエンジンと同じ。** 対象の確かめ（G5）の後で `Resolved` を記録する。インスタントとソーサリーでは、`Task::FinishSpell { spell }` を積み、その上に効果のタスクを積む（`engine.rs:2450`、`2530`）。効果が終わると FinishSpell が動き、呪文がまだスタックにあればオーナーの墓地へ置く（CR 608.2n）。
6. **KD-3：効果の中で選んでいるプレイヤーが抜けたら、その手順だけを飛ばして効果を続ける。**
   - 古いエンジンは、回し直した判断の持ち主がいなければ効果のタスクを丸ごと捨てる（`engine.rs:1154-1159`）。このため、たとえば Test Purge の後の順番のプレイヤーは生け贄に捧げない。
   - 新しいコアの `ask_again` は、捨てる判断のタスクが `Task::Effect` のとき、聞いていたフレームだけを取り除いて効果を続ける（CR 800.4a、608.2c）。古いエンジンと同じく一度は聞くので、判断の ID はそろう。
   - 支払うかどうかの質問（`Optional{PayUnless}`）と、その支払いの途中で支払う人が抜けたら、コストは支払われない（CR 800.4f）。だから「〜しない限り」の効果が起きる（CR 118.12a）。
   - ほかの判断（する・しない、選ぶカード、マナの色、カード名）は飛ばす。E3a のカードがプレイヤーに選ばせるのは、そのプレイヤー自身のカードについてであり、それは本人と一緒にゲームを離れている（CR 800.4a）。ほかのプレイヤーが代わりに選ぶ CR 800.4g は、それが要る最初のカード（E4）で入れる（Q56 を新しく立てる）。
7. **KD-4：効果の中の支払いは、ほかのプレイヤーの投了の後で聞き直す。** 古いエンジンの `pay_step` は、マナの支払いを聞く前に次の部分のフレームを積む（`effects.rs:4104-4121`）。そのため、聞いている間にほかの人が投了すると、回し直しが支払いを飛ばし、支払わずに支払ったことになる（CR 601.2h、118.12a に反する）。新しいコアは支払いの判断を聞き直す。
8. **KD-5：Tainted Pact は、聞いている間の投了でカードをもう1枚追放しない。** 古いエンジンは、聞いた手順を回し直してしまう（`effects.rs:3153` の `debug_assert` は、デバッグのビルドでは古いエンジンのパニック、リリースのビルドでは次のカードの追放になる）。新しいコアは、追放する手順と聞く手順を分ける（決めたことの4）。
9. **各プレイヤーへの繰り返しは、古いエンジンの順（1人ずつ選んでは行う）を写す。**
   - CR 101.4 では、選択をすべて APNAP の順にしてから同時に行う。古いエンジンはプレイヤーごとに選んで行う（H8）。
   - E3a のカードでは、判断の並びと効果の後の状態が同じで（後の人は前の人の選択を知っている、CR 101.4b）、違うのはイベントの順と途中の状態だけなので、照合では見えない。
   - 選択と実行を分けるには効果の実行の作りを変える必要があるので、いまは写して Q54 に記録する（乗り換えの後で直す）。
10. **占術 0 はイベントを記録しない（CR 701.22b）。** 古いエンジンは `Scried{count:0}` を記録する。イベントは照合で比べないので、新しいコアは CR に従う。乗り換えのイベントの対応表（Q54 の (b)）に足す。
11. **カード名の選択肢は、古いエンジンと同じく「プールの全部の定義を順に、最後に『このゲームにないカード』」。** 名前の一致は DefId で比べる（`effects.rs:2553-2562`）。E3a のプールにはトークンがない。知りうる名前に絞るのはプロジェクト4（設計 §5.5）。
12. **モード（CR 700.2a）は、唱える手続きの対象より前の段階 `CastStage::Modes` で選ぶ。** H13 のとおりに写す。選んだモードは `CastInfo` に昇順で持つ。モードの判断に選択肢が1つもない（投了で、必要な数のモードを選べなくなった）ときは、KD-2 と同じく唱えることを巻き戻す（CR 733.1）。古いエンジンは、モードが足りないまま次の段階へ進む。
13. **カード専用の手続きは、名前で引く登録表に置く（設計 §5.3）。**
    - `procs/escapes/` の表 `ESCAPES` は名前の順に並べ、`lookup(name) -> Option<EscapeId>` で引く。`EscapeId` は表の番号。
    - 各手続きは自分のモジュール（`doomsday.rs`、`tainted_pact.rs`）が持つ関数（始める、手順、答え、選び終わり）で表す。
    - フレームは、どの手続きでも同じ形 `Frame::Escape { id, defs, object }` にする。
    - Sylvan Library と待機の2つは誘発が要るので E4。
14. **mettle-library の最初の部分は、入力を作るだけ。**
    - 合成の YAML のカード（`SyntheticCard`）から作る `from_synthetic`。古い `synthetic()` と同じく、色はコストから取り、Oracle ID と忠誠度は持たない。
    - DB の記録と能力から作る `from_record`。拒否の理由は古い `Characteristics::from_record` と同じ。
    - DB と `cards/defs` から作る `from_db`。結び付けは名前の完全一致で、mettle-testkit の `add_real_cards` と同じ。
    - 卓ごとのプール、基本でない土地の一覧（`PLAIN_LANDS`）、パーサの IR との優先順は、使う計画（E4、計画3）で足す。
15. **ハッシュの版を 3 にする。** Task 3（`Task` に効果のタスクが入る）で `STATE_HASH_VERSION` を 3 に上げ、固定の値を書き直す。Task 8（`CastInfo` にモードが入る）では、同じ版のまま値を書き直す。
16. **照合が記録するもの。**
    - 要約のスタックの項目はモードを持つ（`StackSummary.modes`）。
    - 判断の詳細は呪文を名前と位置で持つ（`spell: ObjRef`、Q55）。
    - ずれの記録 `Divergence` は次を持つ。KD-3 と KD-4 を見分けるのに使う。
      - 最後の入力 `last_input`。
      - その入力の前の古いエンジンの判断 `previous`。
      - ずれた所の両方の判断 `old_decision`、`new_decision`。
17. **Q53 は E3b。** 1つの出どころが同じ種類のマナを2つ以上出す場合（Test Rock、Test Tomb）で起き、E3a のカードには出どころがない。Q55 の振り分けは次の表のとおり。

    | Q55 の項目 | 扱い |
    | --- | --- |
    | ハッシュの固定、release の3つの逃げ道、`check_rerun` のイベント、`Game::drive`、`check_action` の説明 | Task 1 |
    | `lower` のキーワードと拒否の道 | Task 2 |
    | 効果の実行の再開の約束、G6/G7 のイベントの順 | Task 3 |
    | 差分の監査の組を変える | Task 5 |
    | 判断の詳細の `spell: ObjRef`、`new_ability_index` の card と face、`printed_abilities` の守り | Task 11 |
    | 台本の `ConcedeSeat` の再生 | Task 12 |
    | `StackSummary.ability` | E3b |
    | `create_object` とスタック（呪文のコピー CR 707.10）、`move_object` の結果の型、CR 800.4a のコントロールだけのオブジェクト、公開の領域の監査 | E4 |
    | `CastInfo::face` と面の状態 | 複数の面のレイアウトを入れる計画（古いエンジンは複数の面を拒否するので、乗り換えの後） |
18. **ビューの「知っている」に、自分の判断が見せているオブジェクトを入れる。**
    - 探す（CR 701.23a）、占術（CR 701.22a）、見る（CR 701.20e）の判断は、決める人にライブラリのカードを見せる。
    - 知識の部品（E4）が来るまで、`audit_view` と `audit_differential` は「決める人の保留中の判断の選択肢に出ているオブジェクト」を、その人が知っているものとして扱う。
19. **フィルターは1つの形、1つの判定。** 対象（`legal_targets`、`target_ok`）も、効果の集合も、探すことも、数えることも、`Game::matches(&Filter, id, you, Option<&EffectCtx>)` 1つで調べる（設計 §5.3、§5.4。対象を選ぶときは文脈がないので None）。中身は古い `matches_filter`（`targets.rs:23-120`）と同じで、types・subtypes・supertypes は「どれか」、not_ は「どれでもない」。

## 古いエンジンの振る舞い（写すもの）

行番号は `crates/kiln-engine/src`（「E」は `effects.rs`、「V」は `view.rs`）。E2 の G1〜G12 は変わらない。ライブラリの Vec は一番上が最後（`library.last()` が一番上）。

**H1. 解決**（`engine.rs:2283-2533`、`1351-1356`）：対象の確かめと `DidNotResolve` は G5 のまま。`Resolved` を記録し、FinishSpell を積み、効果のタスクを積む（決めたことの5）。効果の文脈は、欄ごとに合法な対象だけ（CR 608.2b）、項目のモード、X（E3a では 0）。

**H2. 効果の実行**（E:31-142、382-534、832-1110、1127-2051）：`Path = SmallVec<[u8; 6]>` は根からの子の番号。フレームは後入れ先出し。`Seq` は子を逆順に積む（前の子が判断も含めて終わってから次）。`Modal` は解決では何も聞かず、項目のモードを逆順に積む（印刷の順に動く）。判断を出すフレームは自分を積み直してから聞き、答えは一番上のフレームを取って当てはめる。

**H3. 効果の途中の投了**（`engine.rs:1138-1163`）：`concede` は判断を消し、`players_lose` の後で `run` を回す。効果のタスクが一番上にあり、保存した一番上のフレームが回し直される。新しい判断の持ち主がいない、または選択肢が 0 個なら、効果のタスクを丸ごと取り除く（→ KD-3）。`player_ref` はゲームにいないプレイヤーを None にする（E:2122）ので、抜けた人への繰り返しの中身は何もしない。KD-4（E:4104-4121）と KD-5（E:3153）は決めたことの7と8。

**H4. 参照と量**（E:2056-2353）
- `amount` は `quantity` を 0 以上にした u32（CR 107.1b）。量：`Fixed(n)`、`X`、`PowerOf(r)`、`Count(f)`（f の領域、既定は戦場、のオブジェクトで `matches` を満たすものの数）、`MostDiscardedThisWay`（文脈の捨てた数の最大）、`LifeOf(p)`、`HalfRoundedUp(q)`。
- プレイヤー：`You` はコントローラー、`Target(n)` は欄 n の最初のプレイヤー、`ControllerOf(r)` は `known` 経由（最後の情報を使う）、`Each` は文脈の `each`。抜けた人は None。
- オブジェクト：`This` は発生源、`Target(n)` は欄 n のオブジェクト（合法なものだけ）。
- 集合：`One(r)`、`All(f)`（戦場の順に `matches`）、`TopOfLibrary{owner, count}`（上から）。`ChosenFrom` は選ぶこと（H5）になる。
- 受け手：`Target(n)` は欄全体（プレイヤーも含む）。
- 条件：E3a は `AtLeast(a, b)`（`quantity(a) >= quantity(b)`）だけ。
- `known(id)`（E:2126-2139）：オブジェクトがあれば今の値、なければ文脈の最後の情報、それもなければなし（量は 0）。効果がオブジェクトを動かす前に、パワー、タフネス、コントローラー、オーナー、定義を最後の情報として記録する（E:2692）。文脈の対象の ID は書き換えない。

**H5. 選ぶこと**（E:3650-3712、4272）
- 1つの判断で1つのオブジェクトを選び、終わるまで聞き直す。
- 毎回、なくなった候補を除き、max を残りの数以下に、min を max 以下にする。
- max が 0 なら聞かずに終わる。
- min が残りの数と同じで、順のない選び方か残りが1つなら、残りを全部聞かずに取る。順のある選び方は、then が「置く」か「占術で下へ」のもの。
- 選択肢は、min が 0 のときだけ先頭に None（「Stop」）、その後に候補を順に。None を選ぶと早く終わる。
- 1つ選ぶごとに max を 1 減らし、min を 1 減らす（0 で止まる）。
- `exact_pick(n)` は n = min(count, 候補の数) とし、min = max = n にする。
- 「置く」と「占術で下へ」は、選ぶたびにすぐ動かす。ほかの選び方（捨てる、生け贄、追放、探す、取る、Doomsday）は、選び終わったときにまとめて行う。

**H6. カードを選ぶ判断の CR と目的**：探す 701.23a、捨てる 701.9a、生け贄 701.21a、占術で下へ 701.22a、ほかは 608.2d（E:3693-3700。見ることの下への並べ替えは目的が「下へ置く」でも 608.2d）。行き先から目的を決める表 `purpose_for`（E:4291）：手札は ReturnToHand、戦場は PutOntoBattlefield、墓地は PutIntoGraveyard、一番上は PutOnTop、一番下は PutOnBottom、追放は Exile。

**H7. する・しない、もしそうしたら、〜しない限り**（E:1140-1178、3968）
- `May`：いつもコントローラーに `Optional{source, May}`（608.2d）を聞く。Yes なら子 0 を積む。
- `If`：条件で子 0 か 1 を動かす。何も聞かない。
- `IfDoes`：`who`（既定はコントローラー）がその行動をできないなら、聞かずに otherwise（子 2）へ。
  - できないとは：手札で選んで捨てる数より合う手札が少ない、手札を全部・無作為に捨てるのに手札がない、選んで生け贄に捧げる数より自分のパーマネントが少ない、支払えない。
  - できるなら `Optional{IfDoes}` を聞く。Yes なら then の印（`IfDoesThen`）を積み、その上に行動を積む（行動が先、then が後）。No なら otherwise。
- `Unless`：支払う人が分かり、支払えるなら、その人に `Optional{PayUnless}`（608.2d）を聞く。
  - Don't pay なら子 0 を動かす。Pay なら支払いのフレームを積み、子 0 は動かさない。
  - 支払えない、または支払う人がいない（対象が不正）なら、聞かずに子 0 を動かす。

**H8. 各プレイヤーへの繰り返し**（E:970、1180）：始めにプレイヤーの一覧を決める（アクティブ・プレイヤーからターンの順に、ゲームにいて関係を満たす人）。1人ずつ `each` にして中身を判断も含めて終わらせ、次へ。終わったら `each` を外側の値に戻す。

**H9. オブジェクト**（E:1201-1747、2824-2902）
- ダメージ：G6 のまま。
- 破壊：`All(f)` は戦場の順。戦場になければ何もしない。`Destroyed` の後でオーナーの墓地へ（ZoneChange）。
- 追放：追放にないものを1つずつ追放へ（ZoneChange）。
- 移動：手札、墓地、追放へは動かす（ZoneChange）。ライブラリの一番上か一番下へは、すでにそのライブラリにあれば並べ替えだけ（イベントなし）、なければ動かす。一番上は Vec の最後に足す。Tuck は切り直さない。
- 選んで生け贄：自分がコントロールし、フィルターに合う戦場のパーマネントを戦場の順に候補にし、`exact_pick`（Sacrifice）。1つずつ `Sacrificed{object}`、そして ZoneChange。
- 打ち消す：スタックにあれば `Countered{object}`、そしてオーナーの墓地へ（ZoneChange）。なければ何もしない。
- アンタップ：集合のうち戦場にあるものをアンタップし、変わったときだけ `Untapped`。
- 勝つ：`WonByEffect{player}`、状態を勝ちに、`end_game(Win{player, turn})`。ほかのプレイヤーの脱落は記録しない。

**H10. 手札**（E:1403、3038-3095、3207）
- 引く：E2 のまま。
- 手札を全部捨てる：手札の順に。
- 選んで捨てる：`exact_pick`（Discard）を捨てる人が決める。合う手札を手札の順に、Stop なし。
- 無作為に捨てる：n 回、手札が空なら止め、`i = rng.index(手札の数)` で選んで外す。
- どの捨て方も、選び終わってから選んだ順に1枚ずつ ZoneChange、そして `Discarded{player, object: 新しい ID}`。文脈の捨てた数に、捨てた枚数を足す（0 でも）。

**H11. ライブラリ**（E:1473-1740、3599、3735-3906、3930）
- **探す**
  - 候補はライブラリを上から、フィルターに合うもの。「性質がある」（フィルターが空でない）なら min は 0（Stop が出る、CR 701.23b）、空なら min = n。n = min(count, 候補の数)。順はない。表示は `Find X`、決めるのは探す人。
  - 選び終わったら、`Searched{player, found}`（0 でも）、表示するなら選んだものがあるときに `Revealed{player, objects}`（動かす前の ID）、そして置く。
  - 一番上へ（Test Seal）は、選んだものをライブラリから外し、残りを切り直し（`Shuffled`）、選んだものを選んだ順に一番上へ戻す（ZoneChange なし。CR 701.24b）。
  - ほかは選んだ順に行き先へ（ZoneChange）。戦場へはアンタップで、探した人のコントロールで。
- **切り直す**
  - Vec の上で `for i in (1..len).rev() { j = index(i+1); swap(i, j) }`。0 枚か 1 枚なら乱数を引かず、それでも `Shuffled` を記録する。
  - Vec の向きは E1 の開始時の切り直しと同じ（一番下が先頭）。
- **占術**
  - n = min(量, ライブラリの枚数)。n = 0 なら何もしない（決めたことの10）。
  - それ以外は `Scried{player, count: n}` を記録する。
  - 次に下へ置く選択：目的 PutOnBottom、701.22a、Stop が先頭、上から。1枚でも聞く。選ぶたびに一番下へ動かすので、後で選んだものほど下になる。
  - 次に残りを上へ置く選択：PutOnTop、608.2d、Stop なし。選ぶたびに一番上へ動かすので、最後に選んだものが一番上になる。
- **上を見る**：見ることのイベントはない。
  - 取らない場合（Test Ponder、残りは好きな順で上へ）：PutOnTop の選択で、min = max = n、順がある。
  - 取る場合（Test Seer）：候補は見たカードのうちフィルターに合うもの（上から）。max = min(up_to, 候補の数)、min = 0、目的 Take、608.2d、Stop が先頭。
  - 選び終わったら、取ったものを選んだ順に行き先へ（ZoneChange）。次に残り（見たカードから取ったものを除いた、上からの順）を並べる。
  - 残りを無作為に下へ置くときは、残りを `rng.shuffle` し（残りの数 − 1 回引く。何も取らなくても引く）、その順に1枚ずつ一番下へ置く（シャッフル後の順の最後のものが一番下）。
- **カードを動かす**（Test Brainstorm）：候補は手札（の順）。`purpose_for(to)`、min = max = n、順があり、選ぶたびにすぐ置く（最初に選んだものが下、最後が上）。
- **公開しながら探す**：判断はない。一番上から、最初に合うカードまで（合うものがなければライブラリ全部）を公開し、`Revealed{player, objects}`（上から、空でも）を記録する。見つけたカードを行き先へ。残りは、行き先がライブラリの一番下なら切り直してから、そうでなければ公開した順に、行き先へ（ZoneChange）。名前の一致は DefId で、選んだ名前が「このゲームにないカード」なら何にも合わない。
- **選ぶ（カード名）**：`ChooseName{names}`（決めたことの11）を `each` かコントローラーに、608.2d。答えを文脈に保存し、`Chose{player, name}` を記録する。
- **ライブラリの一番上から追放**：上から順に。

**H12. 効果の中のマナと支払い**（E:1432-1472、3489、3585、4093-4121。`card.rs:266`、`756`）
- マナを加える：加える人は `to`、`each`、コントローラーの順に決まる。袋の作り方：固定なら1つ。好きな色 n 個なら色の組み合わせの全部（n = 1 なら 5 つ）。どれも [W, U, B, R, G, C] の辞書順で降順に並べる（1 色なら W、U、B、R、G の順）。
  - 袋が 0 個なら何もしない。1 個ならそれを加える。2 個以上なら `ChooseMana{source, options}` を加える人に（106.4）。
  - 加えるときは、1 単位ずつ W U B R G C の順に `ManaAdded`。
- 「〜しない限り」の支払い：`PayMana{spell: 発生源, plans}`（601.2h）を支払う人に。計画は、その人のプールと出どころ（除外なし）で作り、最後が「手動で払う」。手動は E2 の手動の支払いのタスクを使う。

**H13. モード**（`cast.rs:836-879`、`442-461`、`551-556`、`1328-1340`。V:417-420。`card.rs:355`、`604`）
- 唱える段階の順は「モード、（E3b の段階）、対象、支払い、唱え終わり」。モードの効果でない呪文では、この段階を飛ばす。
- 選択肢の並び：選んだ数が min 以上なら先頭に None。選んだ数が max より少なければ、続いて「使えるモード」を昇順に、選んだものを除いて。
- 選択肢がすべて None（空の場合も含む）なら、聞かずに次へ進む（空の場合は決めたことの12で巻き戻す）。
- 使えるモードとは、そのモードの対象の欄（モードの効果が `{target: n}` で参照する欄の集合）のどれにも合法な対象があるモード。
- 答え：None なら次の段階へ。モード m なら、m を足して昇順に並べ、同じ段階を聞き直す（3 の後に 1 も選べる）。
- 唱えられるかの判定：使えるモードの数が min 以上であること。モードの呪文の対象の欄は、ここでは個別に調べない。
- 対象の段階は、選んだモードの欄の集合に入っていない欄を飛ばす。
- 表示は `Mode {m+1}` と `No more modes`。CR は 700.2a。

**H14. 呪文を対象にする**（`targets.rs:214-221`、`332-337`）：スタックを上から、唱えている呪文自身を除き（CR 115.5）、フィルターに合う呪文。表示は `Target {名前}`（戦場にないのでコントローラーを付けない）。解決のときの確かめは、同じ ID でスタックにあり、フィルターに合うこと。

**H15. カード専用の手続き**（`escapes.rs:17-31`。E:3103-3190、3749-3765、735-748）
- **doomsday**
  - 候補：ライブラリを一番下から一番上へ、続けて墓地を古い順に。
  - `exact_pick`（目的 Search、701.23a、`Find X`、Stop なし）で 5 枚。候補が 5 枚以下なら聞かずに全部取る。`Searched` も `Revealed` も記録しない。
  - 選び終わったら、残り（候補から選んだものを除いた、候補の順）をすぐに1枚ずつ追放し（ZoneChange）、その後で選んだものを一番上へ置く順を聞く（PutOnTop、608.2d、選んだ順の候補、最後に選んだものが一番上）。
  - 乱数は使わない。墓地から一番上へ動くカードは ZoneChange、ライブラリにあったカードは並べ替えだけ。
- **tainted_pact**
  - ライブラリが空なら終わる。一番上を追放し（ZoneChange）、その名前を前に追放した名前と比べる。同じなら終わる（追放のまま、何も聞かない）。
  - 違えば名前を覚え、コントローラーに `Optional{source: そのカード, May}`（608.2d）を聞く。Yes なら手札へ（ZoneChange）で終わる。No なら次の一番上へ。
  - 乱数は使わない。

**H16. 表示文字列**（V:195-438）

| 判断 | 表示 |
| --- | --- |
| `ChooseMode` | `Mode {m+1}`、None は `No more modes` |
| `ChooseCard` | `{動詞} {who}`、None は `Stop`。who は名前で、戦場にあれば ` ({コントローラー})` を足す。動詞：Search `Find`、Discard `Discard`、Sacrifice `Sacrifice`、Exile `Exile`、PutOnTop `Put on top`、PutOnBottom `Put on bottom`、Take `Take`、ReturnToHand `Return to hand`、PutOntoBattlefield `Put onto the battlefield`、PutIntoGraveyard `Put into graveyard` |
| `Optional` | May と IfDoes は `No`、`Yes`。PayUnless は `Don't pay`、`Pay`（0 番が断る） |
| `ChooseMana` | `Add ` に続けて W U B R G C の順に記号を数だけ（`Add {W}`、`Add {B}{B}{B}`） |
| `ChooseName` | `Name {名前}`、最後は `Name a card not in this game` |
| 呪文を対象に | `Target {名前}` |

断る選択肢（`has_decline`）を持つのは、`Optional`、先頭が None の `ChooseCard` と `ChooseMode`。選択肢の数は、`Optional` が 2、ほかは並びの長さ。

## ファイルの構成

`crates/mettle-core/src/`

| ファイル | 責任 |
| --- | --- |
| `card/effect.rs`（新） | 効果の木 `Eff` と量、参照、集合、行き先、条件、道の番号 `child`、対象の欄の集合 `target_mask` |
| `card/filter.rs`（新） | `Filter`、`Rel`、`TargetSpec`、`TargetKind`（`card/mod.rs` から移す） |
| `card/lower.rs` | カード全体の lower（型、キーワード、能力の振り分け）と拒否の理由 |
| `card/lower_effect.rs`（新） | IR の効果、量、参照、フィルター、対象を `Eff` に |
| `card/mod.rs` | `SpellDef { targets, effect, mode_masks }`、`SpellEffect` をなくす |
| `card/pool.rs` | `nameable` |
| `state/stack.rs` | `CastInfo` のモード |
| `state/zones.rs` | ライブラリの一番上と一番下、ライブラリの中の並べ替え |
| `engine.rs` | `Task::Effect`、`Task::FinishSpell`、`CastStage::Modes` |
| `procs/effect/mod.rs`（新） | `EffectTask`、`EffectCtx`、`Frame`、`Known`、手順と答え、抜けた人の手順を飛ばす |
| `procs/effect/refs.rs`（新） | 量、参照、集合、条件、`known`、`matches` |
| `procs/effect/pick.rs`（新） | 選ぶこと（H5） |
| `procs/effect/objects.rs`（新） | ダメージ、破壊、追放、移動、生け贄、打ち消し、アンタップ、勝つ |
| `procs/effect/hands.rs`（新） | 引く、捨てる、カードを動かす |
| `procs/effect/library.rs`（新） | 探す、切り直す、占術、上を見る、公開しながら探す、カード名 |
| `procs/effect/mana.rs`（新） | マナを加える、「〜しない限り」の支払い |
| `procs/escapes/{mod.rs, doomsday.rs, tainted_pact.rs}`（新） | 登録表と2つの手続き |
| `procs/resolve.rs` | 効果のタスクを始める、FinishSpell |
| `procs/cast.rs` | モードの段階、モードの呪文の唱えられるか、巻き戻し |
| `procs/targets.rs` | 呪文の対象、`matches` による判定 |
| `procs/ending.rs` | `ask_again` が効果の手順を飛ばす |
| `decision.rs` | `ChooseMode`、`ChooseCard`、`Optional`、`ChooseMana`、`ChooseName`、`Purpose`、`OptionalKind` |
| `label.rs`、`cr.rs`、`events.rs` | H16、新しい CR の定数、新しいイベント |
| `invariants.rs` | `check_rerun` のイベントの確かめ |
| `view.rs` | 決める人が見ているオブジェクト、監査の組を変える |
| `testing.rs` | E3a の 44 枚のプールと、テストだけのカード、ライブラリを積む道具 |

`crates/mettle-library/`（新）：`Cargo.toml`、`src/lib.rs`（`from_synthetic`、`from_record`、`from_db`）。

`crates/mettle-parity/`：`cards/escapes.yaml`（新）、`src/cards.rs`（E3a の組）、`src/decks.rs`（`e3_deck`）、`src/snapshot.rs`（新しい判断、`spell`、モード）、`src/run.rs`（`DeckKind::E3`、`Divergence` の項目）、`src/known.rs`（KD-3〜KD-5）、`src/suite.rs`（`e3`、`e3-smoke`）、`tests/known.rs`、`tests/library.rs`（新）。`crates/mettle-mtg/src/main.rs`（`--suite e3`、`--suite e3-smoke`）。

## E3a で入れないもの

E3b：起動型能力とスタックに載る能力、マナ以外のコスト、X、混成とファイレクシアの記号、代替コスト、追加コスト、キッカー、最大 N 個の対象、コストや選択を持つマナ能力、マナの出どころの中の効果（`forced_mana`）、分割秒、Q53、`StackSummary.ability`。E4：誘発、置換効果、常在型能力、特性と層、戦闘、召喚酔い、キーワードの働き、トークン、カウンター、パンプ、統率者、コピー、遅延誘発、CR 800.4g、知識、`follow_source` と覚えたオブジェクト（E3a のカードは使わない）、伝説のルール、決定化。E5：キャッシュとベンチマーク。卓ごとのプールとパーサの IR（計画3）。

---

### Task 1: E2 から持ち越した小さな課題（Q55 の前半）

**Files:**
- Modify: `crates/mettle-core/tests/fork.rs`、`crates/mettle-core/tests/common/mod.rs`
- Modify: `crates/mettle-core/src/procs/{cast.rs, resolve.rs, priority.rs}`、`crates/mettle-core/src/invariants.rs`、`crates/mettle-core/src/engine.rs`、`crates/mettle-core/src/game.rs`

**Interfaces:**
- Consumes: E2 の `Game::{check_rerun, fork, drive, check_action}`、`rewind_cast`、`Stack::forget`
- Produces:

```rust
// procs/cast.rs
impl Game {
    /// The total cost (CR 601.2f); None when the spell has no mana cost (CR 118.6).
    fn mana_cost(&self, spell: ObjectId) -> Option<CostReq>;
}
// engine.rs (test only): logs Event::Shuffled { player: P1 }, then asks Priority.
#[cfg(test)] Task::TestLogThenAsk
```

- [x] **Step 1: 落ちるテストを書く**

`tests/fork.rs` に3つの固定のハッシュを足す（`STATE_HASH_VERSION` は 2 のまま）。局面は公開の判断だけで作る（`tests/common` の道具を足してよい）。
- `state_hash_with_cast_and_tap_actions_pending_is_pinned`：P1 のメイン・フェイズで、手札に Test Bolt、戦場にアンタップの Test Mountain。保留中の Priority の表示が `["Pass", "Cast Test Bolt", "Tap Test Mountain for {R}"]` であることを確かめてから、ハッシュを固定する。
- `state_hash_with_a_bolt_on_the_stack_and_a_damaged_wall_is_pinned`：P2 の Test Wall に Test Bolt が解決して 3 点のダメージ。その後で P1 がもう1つの Test Bolt を P2 に唱え、P2 の優先権が保留中。
- `state_hash_in_the_middle_of_a_manual_payment_is_pinned`：Test Blast を「Pay manually」で払い始め、1 手（Mountain を起動）の後の保留中の ManaStep。

`PINNED_WITH_ACTIONS`、`PINNED_WITH_STACK`、`PINNED_MID_PAYMENT` の値は、最初の実行が表示した値を書く（まず `0` にして落とし、表示を写す）。

`procs/cast.rs` の `mod tests` に：
- `a_cast_without_a_mana_cost_is_rewound`：マナ・コストのないインスタント（テストだけの入力）を `begin_cast` で唱え、`run` すると、呪文は手札の最後に戻り、判断は出ず、`CastRewound` が記録される。
- `an_unpayable_manual_payment_is_rewound`：`Task::ManualPay`（残りは払えないコスト `{5}`、支払う人はゲームにいる）を積んで `run` すると、呪文は手札に戻り、判断は出ない。
- `check_action_reports_independent_reasons_together`：テストだけの入力 Test Smite（`{R}` Sorcery、`destroy_creature()`）を手札に持つ P1 が、戦場にクリーチャーのない P2 のターンに唱えようとすると、`check_action` は `[Refusal::SorceryTiming, Refusal::NoLegalTarget { slot: 0 }]` をこの順に返す。

`procs/resolve.rs` の `mod tests` に：
- `an_item_without_its_object_is_dropped`：スタックの部品に、オブジェクトがスタックにない項目をテストの中で直接入れて `Resolve` を動かすと、その項目が消え、イベントは記録されない。

`invariants.rs` の `mod tests` に：
- `rerun_catches_a_procedure_that_logs_before_asking`：`Task::TestLogThenAsk` を積んで `run` すると、`check_rerun` が `Err` を返し、その説明に `event` を含む。

`game.rs` の `mod tests` に：
- `drive_plays_a_game_to_its_end`：2 人の土地だけの試合（ターンの上限 20）を、いつも 0 番を選ぶ決め手で `drive` すると `result()` が `Some`。決め手が受け取るビューのプレイヤーは、いつも `decider()` と同じ。

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core`
Expected: FAIL（固定の値が 0、`TestLogThenAsk` がない、3つの逃げ道がまだ `debug_assert` に頼っている）

- [x] **Step 3: 実装する**

- 3つの逃げ道を、release でも決まった振る舞いにする。それぞれの `debug_assert` は消す。
  - `mana_cost` は `Option` を返す。支払いの段階で None なら `rewind_cast`。
  - `resolve_top` は、オブジェクトのない項目を `Stack::forget` で消して終わる。
  - 手動の支払いで、ゲームにいる支払う人に手がなければ `rewind_cast`。すでに使ったマナは戻らない。届かない道なので、これを doc に書く。
- `check_rerun`：複製に空のイベントの記録先を付けてから回し直し、イベントが1つでもあれば `Err("… logged an event before asking: …")` を返す。
- `check_action` の doc を実際の振る舞いに合わせる：「互いに独立した理由はすべて返す。手札にない、土地である、マナ・コストがない、のときはそれだけを返す。支払えるかは費用のかかる確かめなので、ほかの理由がないときだけ調べる」。設計 §5.4 の「結果が空かどうかで唱えられるかが決まる」はこれで保たれる。
- `Refusal::Face` の doc の「another face is plan E3」は、「another face comes with multi-face layouts, after the switch」に直す。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`、`cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: pinned hashes for casting states, explicit outcomes for three unreachable paths, check_rerun sees events, a drive test (Q55)"
```

---

### Task 2: 効果の木とフィルター、IR の lower

**Files:**
- Create: `crates/mettle-core/src/card/{effect.rs, filter.rs, lower_effect.rs}`
- Modify: `crates/mettle-core/src/card/{mod.rs, lower.rs, pool.rs}`、`crates/mettle-core/src/procs/{targets.rs, cast.rs, resolve.rs}`、`crates/mettle-core/src/chars.rs`、`crates/mettle-core/src/testing.rs`

**Interfaces:**
- Consumes: E2 の `lower(&CardInput, &mut Names)`、`Names::{name, subtype}`、`CostReq::from_cost`、`ManaBag`
- Produces:

```rust
// card/filter.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Rel { Any, You, Opponent }
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub(crate) struct Filter {
    pub(crate) types: u16,          // any of; 0 = no restriction
    pub(crate) not_types: u16,
    pub(crate) supertypes: u8,      // any of
    pub(crate) not_supertypes: u8,
    pub(crate) subtypes: SmallVec<[u32; 2]>, // any of
    pub(crate) controller: Option<Rel>,
    pub(crate) owner: Option<Rel>,
    pub(crate) zone: Option<FilterZone>, // None = the battlefield
    pub(crate) named: Option<u8>,   // a name store of the ability
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum FilterZone { Battlefield, Library, Graveyard, Hand }
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum TargetKind { Any, Player(Rel), Object(Filter), Spell(Filter) }
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct TargetSpec { pub(crate) kind: TargetKind }

// card/effect.rs
pub(crate) type Path = SmallVec<[u8; 6]>;
pub(crate) enum Eff {
    Seq(Box<[Eff]>),
    May(Box<Eff>),
    If { cond: Cond, then: Box<Eff>, otherwise: Option<Box<Eff>> },
    IfDoes { who: PlayerSel, action: Box<Eff>, then: Box<Eff>, otherwise: Option<Box<Eff>> },
    Unless { payer: PlayerSel, cost: CostReq, effect: Box<Eff> },
    ForEachPlayer { players: Rel, effect: Box<Eff> },
    Modal { min: u8, max: u8, modes: Box<[Eff]> },
    DealDamage { to: Recipient, amount: Qty },
    Destroy(ObjSet), Exile(ObjSet), Untap(ObjSet), Counter(ObjSet),
    Move { what: ObjSet, to: Dest },
    Sacrifice { who: PlayerSel, what: ObjSet },
    Draw { who: PlayerSel, amount: Qty },
    Discard { who: PlayerSel, what: DiscardSel },
    GainLife { who: PlayerSel, amount: Qty },
    LoseLife { who: PlayerSel, amount: Qty },
    AddMana { to: Option<PlayerSel>, bags: SmallVec<[ManaBag; 1]> },
    Search { who: PlayerSel, filter: Filter, count: u8, to: Dest, reveal: bool },
    Shuffle(PlayerSel),
    Scry { who: PlayerSel, amount: Qty },
    LookAtTop { who: PlayerSel, count: Qty, take: Option<Take>, rest: RestOrder },
    MoveCards { who: PlayerSel, from: FilterZone, count: Qty, to: Dest },
    RevealUntil { who: PlayerSel, filter: Filter, found_to: Dest, rest_to: Dest },
    ChooseName { store: u8 },
    WinGame(PlayerSel),
    Escape(EscapeId),
}
pub(crate) enum Qty { Fixed(i64), X, PowerOf(ObjRef), Count(Filter), MostDiscarded, LifeOf(PlayerSel), HalfRoundedUp(Box<Qty>) }
pub(crate) enum PlayerSel { You, Each, Target(u8), ControllerOf(ObjRef) }
pub(crate) enum ObjRef { This, Target(u8) }
pub(crate) enum ObjSet { One(ObjRef), All(Filter), TopOfLibrary { owner: PlayerSel, count: Qty }, ChosenFrom { who: PlayerSel, filter: Filter, count: u8 } }
pub(crate) enum Recipient { Target(u8), Player(PlayerSel), Object(ObjRef) }
pub(crate) enum Dest { Hand, Battlefield, Graveyard, Exile, LibraryTop, LibraryBottom }
pub(crate) enum DiscardSel { Hand, Chosen { count: Qty, filter: Filter }, Random(Qty) }
pub(crate) struct Take { pub(crate) filter: Filter, pub(crate) up_to: u8, pub(crate) to: Dest }
pub(crate) enum RestOrder { TopAnyOrder, BottomAnyOrder, BottomRandom }
pub(crate) enum Cond { AtLeast(Qty, Qty) }
impl Eff {
    /// Child `i` by the old engine's numbering (decided 3).
    pub(crate) fn child(&self, i: u8) -> Option<&Eff>;
    /// The target slots this effect refers to, as a bit mask (H13).
    pub(crate) fn target_mask(&self) -> u32;
}
// (every type above derives Debug, Clone, PartialEq, Eq, Hash)

// card/mod.rs
pub(crate) struct SpellDef {
    pub(crate) targets: SmallVec<[TargetSpec; 1]>,
    pub(crate) effect: Eff,
    /// Per mode, the target slots it uses; empty unless the effect is Modal.
    pub(crate) mode_masks: SmallVec<[u32; 3]>,
}
// card/pool.rs
impl CardPool {
    /// Definitions a player may name (decided 11): all of them, in DefId order.
    pub(crate) fn nameable(&self) -> impl Iterator<Item = DefId> + '_;
}
// procs/escapes/mod.rs: until Task 9 the name list is empty
// (`const NAMES: &[&str] = &[]`, binary search, `EscapeId(i)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct EscapeId(pub(crate) u8);
pub(crate) fn lookup(name: &str) -> Option<EscapeId>;
// procs/targets.rs: one signature from this task on; TargetKind::Spell has no
// candidates until Task 6.
impl Game {
    pub(crate) fn legal_targets(&self, spec: &TargetSpec, you: PlayerId, casting: Option<ObjectId>) -> Vec<Target>;
    pub(crate) fn target_ok(&self, spec: &TargetSpec, target: Target, you: PlayerId) -> bool;
}
// testing.rs
pub(crate) fn e3() -> Arc<CardPool>;    // decided 2's cards in that order (42 until Task 9 adds the two escapes)
pub(crate) fn def(name: &str) -> DefId; // by name in e3(); panics if absent
pub(crate) fn extra() -> Arc<CardPool>; // e3() plus test-only cards (Tasks 1-9 add them)
```

- [x] **Step 1: 落ちるテストを書く**

`testing.rs` の `e3()` は、E2 の 13 枚の入力と、`include_str!("../../../tests/fixtures/synthetic-ir-cards.yaml")` を `mettle_cards::defs::parse_synthetic` で読んだうちの 29 枚（決めたことの2の順）と、Parity Doomsday と Parity Pact（同じ YAML を `testing.rs` の文字列に持つ）から作る。合成のカードの入力は、テストだけの関数 `synthetic_input(&SyntheticCard) -> CardInput` で作る（古い `synthetic()` と同じく、色はコストから取る）。Doomsday と Pact は Task 9 まで lower できないので、`e3()` は Task 9 までは 42 枚とし、Task 9 で足す。

`card/lower.rs` の `mod tests`（E2 のテストは新しい理由の文字列に合わせて書き直す）：
- `every_e3_card_lowers`：`e3()` が作れる。Test Enchantment と Test Blade は呪文を持たないパーマネント。
- `lowering_compiles_strings_away`：
  - Test Land Seeker の探すフィルターは、`types` が土地のビット、`supertypes` が基本のビット。
  - Test Consult の `ChooseName { store: 0 }` と `RevealUntil` のフィルターが `named: Some(0)`。
  - Test Tax の `Unless` のコストが総量 `{2}` の `CostReq`。
  - Test Ritual の袋が `[[0,0,3,0,0,0]]`、Test Prism の袋が W、U、B、R、G の 5 つでこの順。
  - Test Pierce の対象が `TargetKind::Spell` で `not_types` が呪文のクリーチャーのビット。
- `child_numbering_follows_the_old_engine`：Test Bargain の `IfDoes` の子 0 が `Discard`、子 1 が `Draw`、子 2 がない。Test Ascension の `If` の子 0 が `WinGame`。Test Command の子 1 が `Draw`。
- `mode_masks_name_the_slots_each_mode_uses`：Test Command が `[0b01, 0b10, 0]`、Test Charm が `[0b1, 0]`、Test Bolt が空。
- `unsupported_ir_names_the_plan_that_brings_it`（合成の YAML から1枚ずつ lower する）。
  - E3b が要るもの：
    - Test Rock の能力は `"ability 0: activated ability (plan E3b)"`。
    - Test Volley は `"(plan E3b)"` で終わり、`up to` を含む。
    - Test Will は `"(plan E3b)"` で終わり、`alternative cost` を含む。
    - Test Kicker Bolt は `"ability 0: keyword kicker (plan E3b)"`。
    - Test Fireball は `"(plan E3b)"` で終わる（X）。
  - E4 が要るもの：
    - Test Growth は `"(plan E4)"` で終わり、`pump` を含む。
    - Test Watcher は `"ability 0: triggered ability (plan E4)"`。
    - Test Hexproof Bear は `"ability 0: keyword hexproof (plan E4)"`。
    - Test Decay は `"ability 0: static ability (plan E4)"`。
- `card_level_rejections_are_named`（Q55）：
  - 面が 2 つは `"only single-face cards (multi-face layouts come after the switch)"`。
  - プレインズウォーカーは `"card type planeswalker (plan E4)"`。
  - 固定でない P/T のクリーチャーは `"creature needs a fixed power and toughness (plan E4)"`。
  - 呪文の能力のないインスタントは `"an instant or sorcery needs one spell ability"`。
  - クリーチャーのマナ能力は `"ability 0: a creature's mana ability needs summoning sickness (plan E4)"`。
  - 防衛は、どの種類のカードでも受け付ける（古いエンジンと同じ）。

`card/pool.rs` の `mod tests`：
- `nameable_lists_every_definition_in_order`：`e3()` の `nameable` が 0..len。

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core card::`
Expected: FAIL（`effect.rs` がない）

- [x] **Step 3: 実装する**

- `lower_effect.rs` は、決めたことの3の振り分けで IR の効果を `Eff` にする。マナ・コストの文字列は `ManaCost` を経て `CostReq` に、型とサブタイプの名前は `CardType::ALL`、`Supertype::ALL`、`Names::subtype` で整数にし、名前の保存先には能力の中で出てきた順に番号を振る。
- 呪文の対象の欄は `TargetSpec` に、`mode_masks` は各モードの `target_mask` にする。
- `Filter` の判定は Task 3 の `matches` が持つ。この Task では、`legal_targets` と `target_ok` は `TargetKind::Any`、`Player`、`Object` を E2 と同じに扱い、`Spell` は Task 6 まで候補を返さない（E3a のプールの打ち消しは Task 6 までテストしない）。
- `resolve.rs` は、Task 3 までのつなぎとして、E2 の 4 つの形（対象 0 に固定のダメージ、対象 0 を破壊、あなたが固定の枚数を引く、あなたが固定のライフを得る）を `Eff` から読んで E2 と同じに行う。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS（E2 の照合のテストも通る）

- [x] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: lower compiles card IR to an effect tree and one filter form; unsupported IR names the plan that brings it"
```

---

### Task 3: 効果のタスク、解決、手順の組み立て

**Files:**
- Create: `crates/mettle-core/src/procs/effect/{mod.rs, refs.rs}`
- Modify: `crates/mettle-core/src/engine.rs`、`crates/mettle-core/src/procs/{resolve.rs, ending.rs, damage.rs, targets.rs}`、`crates/mettle-core/src/{decision.rs, label.rs, cr.rs, hash.rs}`、`crates/mettle-core/tests/fork.rs`、`crates/mettle-core/src/testing.rs`

**Interfaces:**
- Consumes: Task 2 の `Eff`、`Path`、`Filter`、`SpellDef`。E2 の `decide`、`deal_damage`、`destroy`、`draw`、`gain_life`、`lose_life`、`ask_again`
- Produces:

```rust
// procs/effect/mod.rs
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct EffectTask { pub(crate) ctx: EffectCtx, pub(crate) frames: SmallVec<[Frame; 4]> }
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct EffectCtx {
    pub(crate) source: ObjectId,
    pub(crate) controller: PlayerId,
    pub(crate) ability: AbilityRef,
    pub(crate) targets: SmallVec<[(u8, Target); 2]>, // (slot, target), legal ones only
    pub(crate) modes: SmallVec<[u8; 2]>,
    pub(crate) x: u32,
    pub(crate) each: Option<PlayerId>,
    pub(crate) names: SmallVec<[(u8, Option<DefId>); 1]>,
    pub(crate) lki: SmallVec<[(ObjectId, Known); 2]>,
    pub(crate) discarded: SmallVec<[u32; 8]>, // by seat
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Known { pub(crate) power: i32, pub(crate) toughness: i32, pub(crate) controller: PlayerId, pub(crate) owner: PlayerId, pub(crate) card: DefId }
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Frame {
    Run(Path),
    ForEach { path: Path, players: SmallVec<[PlayerId; 8]>, next: u8, outer: Option<PlayerId> },
    Ask { path: Path, who: PlayerId, kind: OptionalKind },
    IfDoesThen { path: Path, did: bool },
    // Tasks 4-9 add: Pick(Pick), Mana {..}, ChooseName {..}, PayUnless {..}, UnlessPaid {..}, Escape(EscapeFrame)
}
/// What running one frame did. `Asked`: the frame pushed itself back and
/// handed the task to `decide` (decided 4), so `effect_step` stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flow { Continue, Asked }
impl Game {
    pub(crate) fn effect_step(&mut self, t: EffectTask);
    /// Runs one popped frame; every frame kind's code (Tasks 4-9, escapes) returns Flow.
    fn run_frame(&mut self, t: &mut EffectTask, frame: Frame) -> Flow;
    pub(crate) fn effect_answer(&mut self, t: EffectTask, decision: PendingDecision, option: usize);
    /// Decided 6: the asking frame's player left; drop that step, go on.
    pub(crate) fn skip_effect_step(&mut self, t: EffectTask);
}
// procs/effect/refs.rs
impl Game {
    pub(crate) fn quantity(&self, ctx: &EffectCtx, q: &Qty) -> i64;
    pub(crate) fn amount(&self, ctx: &EffectCtx, q: &Qty) -> u32;
    pub(crate) fn player_ref(&self, ctx: &EffectCtx, p: &PlayerSel) -> Option<PlayerId>;
    pub(crate) fn object_refs(&self, ctx: &EffectCtx, r: &ObjRef) -> SmallVec<[ObjectId; 2]>;
    pub(crate) fn set_now(&self, ctx: &EffectCtx, s: &ObjSet) -> Vec<ObjectId>;
    pub(crate) fn condition(&self, ctx: &EffectCtx, c: &Cond) -> bool;
    pub(crate) fn known(&self, ctx: &EffectCtx, id: ObjectId) -> Option<Known>;
    /// The one filter judge (decided 19).
    pub(crate) fn matches(&self, f: &Filter, id: ObjectId, you: PlayerId, ctx: Option<&EffectCtx>) -> bool;
}
// engine.rs
Task::Effect(EffectTask), Task::FinishSpell { spell: ObjectId }
// decision.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OptionalKind { May, IfDoes, PayUnless }
DecisionKind::Optional { source: ObjectId, kind: OptionalKind }   // tag "Optional", 2 options, declines
// cr.rs
pub(crate) const RESOLUTION_CHOICE: CrRef; // 608.2d
// hash.rs
pub const STATE_HASH_VERSION: u32 = 3;
```

テストだけのカード（`testing::extra()`。照合には入れない）：Test Maybe（`{U}` Instant、`may: draw 1`）、Test Offer（`{B}` Sorcery、`if_does: {who: you, action: {lose_life: {who: you, amount: 2}}, then: {draw: {who: you, amount: 2}}}`）、Test Round（`{G}` Sorcery、`for_each_player: {players: any, effect: {draw: {who: each, amount: 1}}}`）。

- [x] **Step 1: 落ちるテストを書く**

`procs/effect/mod.rs` の `mod tests`：
- `sign_makes_its_target_draw_then_lose_life`：P1 が Test Sign を P2 に唱えて解決する。P2 の手札が 2 枚増え、ライフが 2 減り、イベントは `Resolved`、ZoneChange・Drew が 2 回、`LifeLost`、呪文の墓地への ZoneChange の順。
- `may_asks_the_controller_and_yes_runs_it`：Test Maybe の解決で `Optional{May}`、表示 `["No", "Yes"]`、CR 608.2d、決めるのは P1。Yes で 1 枚引く。No では何もしない。どちらも呪文は墓地へ。
- `if_does_runs_then_after_the_action`：Test Offer で Yes なら、ライフが 2 減ってから 2 枚引く（`LifeLost` が `Drew` より前）。No なら何も起きない。
- `for_each_player_goes_in_turn_order_from_the_active_player`：3 人で P2 がアクティブのとき、P2 が Test Round を解決すると、`Drew` の持ち主が P2、P3、P1 の順。
- `an_effect_question_is_asked_again_after_another_player_concedes`：Test Maybe の質問の間に P3 が投了すると、同じ `Optional{May}` が新しい ID で出直し、P1 の手札とライブラリは変わらない。各判断で `check_rerun` が `Ok`。
- `a_controller_who_leaves_at_a_may_ends_the_effect`：Test Maybe の質問で P1 が投了すると、判断は優先権に移り、P1 のオブジェクトはなく、効果は何もしない（決めたことの6）。
- `damage_logs_damage_before_life_lost` と `state_based_actions_log_destroyed_before_the_zone_change`（Q55、G6/G7）：
  - Test Bolt を P2 に撃つと、`Damage` の直後に `LifeLost`。
  - 致死のダメージの Test Wall は、`Destroyed` の直後に ZoneChange。

`tests/fork.rs`：E2 の固定の値と Task 1 の3つを、版 3 で書き直す（値は最初の実行の表示を写す）。

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core effect`
Expected: FAIL

- [x] **Step 3: 実装する**

- `resolve_top` は H1 と決めたことの5のとおり。文脈は、項目の合法な対象（欄つき）とモードから作り、`ability` は呪文の能力の `AbilityRef`（`AbilitySlot::Printed(呪文の能力の番号)`）。Task 2 のつなぎと `SpellEffect` をなくす。
- `effect_step`：一番上のフレームを取って行う。フレームが残っていれば積み直す。判断を出したフレームは自分を積み直してから `decide(.., Task::Effect(t))`（決めたことの4）。効果の木は `Arc<CardPool>` を複製して借りる（木の節を複製しない）。
- `Seq`、`May`、`If`、`IfDoes`、`ForEachPlayer`、`Modal`（解決では項目のモードを逆順に積む）、`DealDamage`、`Destroy(One)`、`Draw`、`GainLife`、`LoseLife` を H2〜H4、H7、H8、G6 のとおりに。`IfDoes` の「できるか」は、この Task の行動ではいつも「できる」。Task 4 で捨てることと生け贄を足す。
- `ask_again`：捨てる判断のタスクが `Task::Effect(t)` なら `skip_effect_step(t)`。聞いていた一番上のフレームを取り除いて残りを積み直す（決めたことの6）。取り除いたのが `Ask { kind: PayUnless }` なら、さらに子 0 を積む（Task 7 のテストで確かめる。支払いの途中の `Frame::PayUnless` を取り除いたときは、下の `UnlessPaid` が子 0 を積む）。
- `label.rs` に `Optional` の表示（H16）を足す。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS（E2 の解決のテストと照合のテストも通る）

- [x] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: spells resolve through a resumable effect task; may, if, if-does, for-each-player and modal run as the old engine does (hash version 3)"
```

---

### Task 4: 選ぶこと、手札と戦場から選ぶ効果

**Files:**
- Create: `crates/mettle-core/src/procs/effect/{pick.rs, hands.rs}`
- Modify: `crates/mettle-core/src/procs/effect/{mod.rs, refs.rs}`、`crates/mettle-core/src/state/zones.rs`、`crates/mettle-core/src/procs/zone_move.rs`、`crates/mettle-core/src/{decision.rs, label.rs, cr.rs, events.rs}`

**Interfaces:**
- Consumes: Task 3 の `EffectTask`、`Frame`、`set_now`、`matches`、`skip_effect_step`
- Produces:

```rust
// procs/effect/pick.rs
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Pick {
    pub(crate) who: PlayerId,
    pub(crate) purpose: Purpose,
    pub(crate) candidates: SmallVec<[ObjectId; 8]>,
    pub(crate) picked: SmallVec<[ObjectId; 4]>,
    pub(crate) max: u8,
    pub(crate) min: u8,
    pub(crate) then: AfterPick,
}
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum AfterPick { Place(Dest), ScryBottom, Discard, Sacrifice, Exile, Search { to: Dest, reveal: bool }, Take { to: Dest, rest: RestOrder, looked: SmallVec<[ObjectId; 8]> }, Escape(EscapeId) }
impl Pick {
    /// H5: min = max = min(n, candidates).
    pub(crate) fn exact(who: PlayerId, purpose: Purpose, candidates: SmallVec<[ObjectId; 8]>, n: u32, then: AfterPick) -> Pick;
    /// Place and ScryBottom picks are ordered (H5).
    pub(crate) fn ordered(&self) -> bool;
}
Frame::Pick(Pick)
// decision.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Purpose { Search, Discard, Sacrifice, Exile, PutOnTop, PutOnBottom, Take, ReturnToHand, PutOntoBattlefield, PutIntoGraveyard }
DecisionKind::ChooseCard { source: ObjectId, purpose: Purpose, cards: Vec<Option<ObjectId>> } // tag "ChooseCard"
// cr.rs
pub(crate) const SEARCH: CrRef;      // 701.23a
pub(crate) const DISCARD: CrRef;     // 701.9a
pub(crate) const SACRIFICE: CrRef;   // 701.21a
pub(crate) const SCRY_BOTTOM: CrRef; // 701.22a
// events.rs
Event::Discarded { player: PlayerId, object: ObjectId }, Event::Sacrificed { object: ObjectId }
// state/zones.rs, procs/zone_move.rs: MoveRequest positions LibraryTop and
// LibraryBottom; a card already in that library is reordered without an event (H9).
```

- [x] **Step 1: 落ちるテストを書く**

`procs/effect/hands.rs` と `pick.rs` の `mod tests`：
- `purge_asks_each_player_with_a_choice_in_turn_order`：3 人、P1 がアクティブ。P1 の Test Wall は 2 つ、P2 は 1 つ、P3 は 0。P1 が Test Purge を解決する。
  - P1 に `ChooseCard{Sacrifice}`、表示 `["Sacrifice Test Wall (P1)", "Sacrifice Test Wall (P1)"]`、CR 701.21a、Stop なし。
  - P2 の Wall は聞かずに生け贄になり、P3 には何も聞かない。
  - イベントは生け贄ごとに `Sacrificed`、ZoneChange の順で、P1 のものが P2 のものより前（決めたことの9）。
- `purge_goes_on_for_the_others_when_a_chooser_concedes`（Review Focus、KD-3）：P1 が Test Purge を解決し、2 つの Wall を持つ P2 が自分の選択で投了する。2 つの Wall を持つ P3 に `ChooseCard{Sacrifice}` が出て、P3 は 1 つを生け贄に捧げる。
- `mind_rot_asks_one_card_at_a_time_and_discards_both_at_the_end`：P2 の手札 3 枚（Bolt、Island、Wall の順）。
  - 1 回目は `["Discard Test Bolt", "Discard Test Island", "Discard Test Wall"]`、CR 701.9a、決めるのは P2。
  - 2 回目は 2 つ。
  - 2 回目の答えの後で初めて、ZoneChange・`Discarded` が 2 組、選んだ順に記録される。
  - 手札が 2 枚なら聞かずに 2 枚とも捨てる。
- `windfall_discards_every_hand_then_draws_the_most_discarded`：P1 は Windfall のほかに手札 3 枚、P2 は 1 枚。解決の後、どちらも手札 3 枚。
- `bargain_with_an_empty_hand_does_not_ask`：手札が Test Bargain だけなら、解決で何も聞かず、何も引かない。
- `bargain_yes_discards_then_draws_two`：手札 2 枚で Yes を選ぶ。手札が 1 枚なら聞かずに捨て、その後で 2 枚引く。
- `brainstorm_puts_the_last_chosen_card_on_top`：3 枚引いた後、手札の数の `Put on top X`（CR 608.2d）。1 回目に A、2 回目に B を選ぶと、ライブラリの一番上が B、その下が A。手札が 2 枚なら 1 回だけ聞く。
- `a_rerun_after_drawing_does_not_draw_again`（Q55）：Test Brainstorm の「戻すカード」の質問で P3 が投了すると、同じ質問が出直し、手札とライブラリの枚数は変わらない。

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core effect`
Expected: FAIL

- [x] **Step 3: 実装する**

- 選ぶことは H5 のとおり、`ChooseCard` の CR と目的は H6 のとおり、表示は H16 のとおりにする。
- 捨てる（3 種類）、選んで生け贄、カードを動かす、`Sacrifice(One)` は H9 と H10 のとおりにする。
- `IfDoes` の「できるか」に、捨てると生け贄を足す（H7）。
- `MostDiscarded` を量に足す。
- 抜けた人の `Pick` のフレームは、`skip_effect_step` が取り除くだけでよい（Task 3 のまま）。
- 無作為に捨てるときは、試合の乱数から `index` を引く（H10）。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: picks one object per decision; discard, sacrifice and moving cards from hand as the old engine does"
```

---

### Task 5: ライブラリの効果とカード名、ビューの監査

**Files:**
- Create: `crates/mettle-core/src/procs/effect/library.rs`
- Modify: `crates/mettle-core/src/procs/effect/{mod.rs, pick.rs}`、`crates/mettle-core/src/{decision.rs, label.rs, events.rs, view.rs}`、`crates/mettle-core/src/state/zones.rs`

**Interfaces:**
- Consumes: Task 4 の `Pick`、`AfterPick`、`Purpose`、ライブラリの位置。E1 の乱数の `shuffle`
- Produces:

```rust
// decision.rs
DecisionKind::ChooseName { names: Vec<Option<DefId>> } // tag "ChooseName"; the last is None
// procs/effect/mod.rs
Frame::ChooseName { who: PlayerId, store: u8 }
// events.rs
Event::Searched { player: PlayerId, found: u32 }
Event::Revealed { player: PlayerId, objects: Vec<ObjectId> }
Event::Scried { player: PlayerId, count: u32 }
Event::Chose { player: PlayerId, name: Option<DefId> }
// testing.rs
/// Puts cards of these names on top of `p`'s library, the first one on top.
pub(crate) fn stack_library(g: &mut Game, p: PlayerId, top_first: &[&str]);
```

- [x] **Step 1: 落ちるテストを書く**

`procs/effect/library.rs` の `mod tests`（ライブラリの上を `stack_library` で決める）：
- `tutor_finds_any_card_without_a_stop_and_shuffles`：ライブラリが上から Bolt、Wall、Island。
  - 表示が `["Find Test Bolt", "Find Test Wall", "Find Test Island"]`、CR 701.23a。
  - Wall を選ぶと、`Searched{found:1}`、Wall の手札への ZoneChange、`Shuffled` の順。
  - ライブラリが 1 枚なら聞かずに取る。
- `land_seeker_may_find_nothing_and_reveals_what_it_finds`：
  - 表示の先頭が `Stop`、続いて基本土地だけが上から。
  - 選ぶと、`Searched`、`Revealed`、戦場への ZoneChange、`Shuffled` の順で、土地はアンタップ。
  - Stop なら `Searched{found:0}` と `Shuffled`。
- `seal_puts_the_card_on_top_after_shuffling_the_rest`：選んだカードがライブラリの一番上にあり、`Shuffled` が 1 回、そのカードの ZoneChange はない。
- `scry_two_puts_chosen_cards_on_the_bottom_then_orders_the_rest`：上から A、B、C。
  - 1 回目は `["Stop", "Put on bottom A", "Put on bottom B"]`（CR 701.22a）で、A を選ぶ。
  - 2 回目は `["Stop", "Put on bottom B"]` で、Stop を選ぶ。
  - 残りは B だけなので聞かずに上へ。ライブラリは上から B、C、…、一番下が A。
  - `Scried{count:2}` が最初のイベント。
- `ponder_orders_three_then_may_shuffle_then_draws`：
  - `Put on top` の質問が 2 回（3 つ、2 つ）。1 回目に A、2 回目に B を選ぶと、上から C、B、A。
  - `Optional{May}` で No を選び、C を引く。
- `seer_takes_up_to_one_creature_and_puts_the_rest_on_the_bottom_at_random`：上の 4 枚にクリーチャーが 1 枚。
  - 表示は `["Stop", "Take Test Wall"]`。
  - 取ったときも Stop のときも、乱数を（残りの数 − 1）回引く。同じ種なら、2 つのテストの試合で、一番下の 3 枚（または 4 枚）の順が `rng.shuffle` の結果と一致する。
- `consult_names_a_card_and_reveals_until_it`：
  - `ChooseName` の表示は、`e3()` の 44 の名前を DefId の順に `Name {名前}` にし、最後に `Name a card not in this game`（CR 608.2d）。
  - Test Bolt を選ぶと `Chose`。上の 2 枚が追放され、その下を Bolt まで公開し、Bolt は手札、残りは追放。
  - 「このゲームにないカード」を選ぶと、ライブラリが全部追放される。
- `gamble_discards_at_random_after_the_search`：探して手札へ入れ、無作為に 1 枚捨て、切り直す。乱数は、捨てる `index` が切り直しより先。
- `library_effects_do_what_they_can_with_a_short_library`（Review Focus）：
  - ライブラリ 1 枚で Test Scry：`Scried{count:1}`、質問は `["Stop", "Put on bottom X"]`。
  - ライブラリ 0 枚で Test Scry：イベントも判断もない（決めたことの10）。その後で引けなかった印が付く。
  - 空のライブラリで Test Tutor：`Searched{found:0}` と `Shuffled`、判断なし。
  - ライブラリ 2 枚で Test Ponder：`Put on top` の質問が 1 回。

`view.rs` の `mod tests`：
- `a_library_choice_is_seen_only_by_its_decider`：P1 の Test Tutor の質問の間、P1 のビューに表示があり、P2 のビューには保留中の判断がない。P1 と P2 の `audit_view` も、`audit_differential(p, |g| g.view(p).snapshot())` も `Ok`。表示に出ている P1 のライブラリのカードは、P1 が知っているものとして扱われる（決めたことの18）。
- `the_differential_audit_tries_three_pairs`（Q55）：
  - `main_phase(2, vec![MURDER; 20])` で、P1 の手札に Bolt、続いて Wall を置く。Wall がアリーナの最後のオブジェクトになる。
  - 漏れのある写しは `|g| (g.view(P2).snapshot(), P2 が知らないアリーナの最後のオブジェクトのカード名)`。
  - `audit_differential(P2, leaky)` は `Err`。最初の組（最初の Murder と Bolt）だけでは Wall が動かないので、今の監査ではこのテストが落ちる。
  - 試す組は最大3つで、この順に重複を除く：(最初、それより後で最初と別のカード)、(最初、最後から数えて最初と別のカード)、(最後、それより前で最後と別のカード)。

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core library`
Expected: FAIL

- [x] **Step 3: 実装する**

- 探す、切り直す、占術、上を見る、公開しながら探す、カード名、ライブラリの一番上からの追放を H11 のとおりにする。
- 残りを無作為に下へ置くときと、公開しながら探して残りを下へ置くときは、上からの順の Vec を `shuffle` してから順に一番下へ置く。乱数を引く順と Vec の向きを古いエンジンと同じにする。
- 決めたことの18を `audit_view` の `allowed` と `audit_differential` の「知らない」の両方に入れる。`audit_differential` は3つの組を試し、最初に見つかった漏れを返す。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: search, shuffle, scry, look at the top, reveal until and naming a card; the view audit knows what a decision shows and tries three pairs"
```

---

### Task 6: 戦場とスタックの効果、最後の情報、呪文の対象

**Files:**
- Create: `crates/mettle-core/src/procs/effect/objects.rs`
- Modify: `crates/mettle-core/src/procs/effect/{mod.rs, refs.rs}`、`crates/mettle-core/src/procs/{targets.rs, zone_move.rs}`、`crates/mettle-core/src/events.rs`、`crates/mettle-core/src/testing.rs`

**Interfaces:**
- Consumes: Task 3 の `known`、`set_now`、`matches`。Task 2 の `legal_targets`、`target_ok`（署名は変えない）。E2 の `destroy`
- Produces:

```rust
// events.rs
Event::Countered { object: ObjectId }, Event::WonByEffect { player: PlayerId }
// procs/targets.rs (bodies only): TargetKind::Spell lists the stack top first
// without `casting` (CR 115.5); target_ok checks it is still on the stack (H14).
```

テストだけのカード：Test Ogre（`{2}{R}` Creature — Ogre、3/3、能力なし）。

- [x] **Step 1: 落ちるテストを書く**

`procs/effect/objects.rs` の `mod tests`：
- `reckoning_destroys_every_creature_in_battlefield_order`：P1 と P2 の Wall を戦場の順に、各々 `Destroyed` の後で ZoneChange。
- `exile_gains_life_from_the_power_the_creature_had`（Review Focus）：P1 が P2 の Test Ogre に Test Exile を撃つ。Ogre は追放され、P2 がライフを 3 得る（`LifeGained{player: P2, amount: 3}`）。
- `bounce_returns_and_tuck_puts_on_top_without_shuffling`：
  - Test Bounce で Wall がオーナーの手札へ。
  - Test Tuck で Wall がオーナーのライブラリの一番上へ行き、`Shuffled` はない。
- `reversal_untaps_your_nonland_permanents_only`：P1 のタップした Wall と Test Blade と Mountain、P2 のタップした Wall。Wall と Blade だけがアンタップし、`Untapped` は 2 つ。
- `counterspell_targets_spells_top_first_but_not_itself`：スタックが下から Bolt、Insight。
  - P2 が Test Counterspell を唱える。対象の表示は `["Target Test Insight", "Target Test Bolt"]`。
  - Insight を対象にして解決すると、`Countered`、Insight のオーナーの墓地への ZoneChange の順。
- `pierce_cannot_target_a_creature_spell`：スタックに Test Wall だけがあるとき、Test Pierce は唱えられない（`NoLegalTarget { slot: 0 }`）。
- `a_counterspell_whose_spell_left_does_not_resolve`（Review Focus）：Counterspell の対象の Bolt のコントローラーが投了すると、Counterspell は `DidNotResolve`。
- `ascension_wins_with_three_creatures`：
  - Wall 3 つで解決すると、`WonByEffect{player: P1}`、`result()` が P1 の勝ち、脱落の記録はない。
  - Wall が 2 つなら何も起きない。
- `enchantment_and_blade_are_permanents`：どちらも解決して、唱えた人のコントロールで戦場に出る。

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core objects`
Expected: FAIL

- [x] **Step 3: 実装する**

- 破壊（`All`）、追放、移動、打ち消す、アンタップ、勝つ、`Count`、`PowerOf`、`ControllerOf`、`AtLeast` を、H4、H9、H14 のとおりにする。
- 効果の移動の前に、最後の情報を文脈に記録する（H4）。
- 唱える手続きの対象の段階では、`casting` に唱えている呪文を渡す。唱えられるかの判定では None を渡す（そのとき呪文は手札にある）。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: destroy all, exile with last known information, bounce, tuck, untap, counter target spell, win the game"
```

---

### Task 7: 効果の中のマナと支払い

**Files:**
- Create: `crates/mettle-core/src/procs/effect/mana.rs`
- Modify: `crates/mettle-core/src/procs/effect/mod.rs`、`crates/mettle-core/src/procs/{cast.rs, pay.rs}`、`crates/mettle-core/src/engine.rs`、`crates/mettle-core/src/{decision.rs, label.rs, cr.rs}`、`crates/mettle-core/src/testing.rs`

**Interfaces:**
- Consumes: Task 3 の `Ask`、`skip_effect_step`。E2 の `enumerate_plans`、`payable`、`pay_with_plan`、`ManualPayTask`、`manual_pay_step`
- Produces:

```rust
// procs/effect/mod.rs
Frame::Mana { who: PlayerId, options: SmallVec<[ManaBag; 5]> }
/// Asks PayMana for an Unless cost; asked again after a concession (decided 7).
Frame::PayUnless { path: Path, who: PlayerId, cost: CostReq }
/// After paying: if `payer` left before paying in full, the cost was not paid (CR 800.4f) and child 0 runs.
Frame::UnlessPaid { path: Path, payer: PlayerId }
// decision.rs
DecisionKind::ChooseMana { source: ObjectId, options: Vec<ManaBag> } // tag "ChooseMana"
// cr.rs
pub(crate) const ADD_MANA: CrRef; // 106.4
// procs/pay.rs: one place for "the answer to a PayMana" used by casting and by effects
impl Game {
    pub(crate) fn pay_mana_answer(&mut self, payer: PlayerId, spell: ObjectId, plans: &[PaymentPlan], option: usize, remaining: CostReq);
}
```

テストだけのカード：Test Toll（`{1}{U}` Instant、対象のプレイヤー 1 人、`unless: {payer: {target: 0}, cost: [{mana: "{1}"}], effect: {draw: {who: you, amount: 2}}}`）。

- [x] **Step 1: 落ちるテストを書く**

`procs/effect/mana.rs` の `mod tests`：
- `ritual_adds_three_black`：解決で P1 のプールに B が 3、`ManaAdded` が 3 つ。
- `prism_asks_a_color_in_wubrg_order`：`ChooseMana` の表示が `["Add {W}", "Add {U}", "Add {B}", "Add {R}", "Add {G}"]`、CR 106.4、決めるのは P1。`Add {G}` で G が 1。
- `tax_asks_the_target_whether_to_pay_then_how`：P1 が Test Tax を P2 に撃つ。
  - P2 に `Optional{PayUnless}`、表示 `["Don't pay", "Pay"]`、CR 608.2d。
  - Pay なら P2 に `PayMana{spell: Test Tax}`。最後の選択肢は `Pay manually`。計画で払うと P2 のライフは変わらない。
  - Don't pay なら P2 のライフが 3 減る。
- `tax_against_a_player_who_cannot_pay_does_not_ask`：P2 にマナがなければ、聞かずにライフが 3 減る。
- `pierce_asks_the_controller_of_the_target_spell`：P2 の Test Insight に P1 が Test Pierce を撃つと、P2 に PayUnless が出る。Don't pay なら Insight が打ち消される。
- `paying_by_hand_in_an_effect_finishes_the_effect`：Test Tax で Pay と `Pay manually` を選び、`ManaStep` で払い終えると効果が終わり、Tax は墓地へ、P2 のライフは変わらない。
- `a_payer_who_leaves_does_not_pay_so_the_effect_happens`（決めたことの6）：
  - Test Toll の PayUnless で P2 が投了すると、P1 が 2 枚引く。
  - Pay を選んだ後の `PayMana` で P2 が投了しても、P1 が 2 枚引く。
- `another_players_concession_asks_the_effect_payment_again`（Review Focus、KD-4）：3 人。Test Tax で P2 が Pay を選び、`PayMana` の間に P3 が投了すると、同じ `PayMana{spell: Test Tax}` が出直す。P2 のプールと土地は変わっていない。

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core mana`
Expected: FAIL

- [x] **Step 3: 実装する**

- マナを加えることと「〜しない限り」の支払いを、H7 と H12 のとおりにする。
- PayUnless の Pay は、`UnlessPaid` を積み、その上に `PayUnless` を積む。`PayUnless` は自分を積み直して `PayMana` を聞く。
- `PayMana` の答えは、唱える手続きと同じ `pay_mana_answer` で処理する。計画なら払う、手動なら手動の支払いのタスクを積む。
- `UnlessPaid` は、支払う人がまだゲームにいれば何もしない。いなければ子 0 を積む。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: mana from spells and unless-payments in effects; a payment is asked again after a concession and a departed payer pays nothing"
```

---

### Task 8: モード

**Files:**
- Modify: `crates/mettle-core/src/procs/{cast.rs, priority.rs, targets.rs}`、`crates/mettle-core/src/engine.rs`、`crates/mettle-core/src/state/stack.rs`、`crates/mettle-core/src/{decision.rs, label.rs, cr.rs}`、`crates/mettle-core/tests/fork.rs`

**Interfaces:**
- Consumes: Task 2 の `mode_masks`、Task 3 の解決（文脈のモード）、E2 の `rewind_cast`
- Produces:

```rust
// engine.rs
CastStage::Modes // before Targets
// state/stack.rs
impl CastInfo {
    /// The chosen modes, ascending (CR 700.2a).
    pub fn modes(&self) -> &[u8];
    pub(crate) fn add_mode(&mut self, m: u8);
}
// decision.rs
DecisionKind::ChooseMode { spell: ObjectId, modes: Vec<Option<u8>> } // tag "ChooseMode"
// procs/priority.rs
Refusal::NotEnoughModes // CR 700.2a: fewer usable modes than the minimum
// cr.rs
pub(crate) const MODES: CrRef; // 700.2a
```

- [x] **Step 1: 落ちるテストを書く**

`procs/cast.rs` の `mod tests`：
- `charm_asks_one_mode_and_skips_the_unused_target`：
  - Test Charm を唱えると、最初の判断が `ChooseMode`、表示 `["Mode 1", "Mode 2"]`、CR 700.2a。
  - `Mode 2` を選ぶと、対象を聞かずに支払いへ進み、解決で 1 枚引く。
  - `Mode 1` なら対象を聞く。
- `command_chooses_two_modes_in_any_order`：
  - Wall のある Test Command で、表示は `["Mode 1", "Mode 2", "Mode 3"]`。
  - `Mode 3` を選ぶと次は `["Mode 1", "Mode 2"]`（min 2 に届かないので None はない）。`Mode 1` を選ぶと、モードはもう選べないので聞かずに対象へ進む。
  - 項目のモードは `[0, 2]`。
- `a_mode_without_a_legal_target_is_not_offered`：戦場にクリーチャーがなければ、Test Command の表示は `["Mode 2", "Mode 3"]`。
- `command_is_not_castable_with_too_few_usable_modes`：テストだけの入力（min 2 で、2 つのモードがクリーチャーを対象にする）は、クリーチャーがないと `Refusal::NotEnoughModes`。
- `command_still_draws_when_its_creature_is_gone`（Review Focus）：Mode 1（P2 の Wall を破壊）と Mode 2（P2 が引く）で唱え、解決の前に Wall が Test Murder で死ぬ。解決すると P2 が 2 枚引く。
- `a_modal_cast_that_can_no_longer_be_completed_is_rewound`（決めたことの12）：テストだけの入力（min 2、モード 1 は P3 の Wall を対象、モード 2 はプレイヤーを対象）。モード 1 を選んだ後で P3 が投了すると、モードの判断に選択肢がなくなる。唱えることが巻き戻されて呪文は手札の最後に戻り、`CastRewound` が記録される。
- `modes_run_in_printed_order`：Mode 3 の後で Mode 1 を選んだ Test Command は、解決で破壊（`Destroyed`）が先、ライフを得る（`LifeGained`）が後。

`tests/fork.rs`：固定の値を版 3 のまま書き直す。

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core cast`
Expected: FAIL

- [x] **Step 3: 実装する**

H13 と決めたことの12のとおりにする。`cast_refusals` は、モードの呪文の欄ごとの `NoLegalTarget` の代わりに、使えるモードの数を調べる。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: modal spells choose their modes before targets (CR 700.2a); a modal cast that can't be completed is rewound"
```

---

### Task 9: カード専用の手続きの登録、Doomsday と Tainted Pact

**Files:**
- Create: `crates/mettle-core/src/procs/escapes/{doomsday.rs, tainted_pact.rs}`
- Modify: `crates/mettle-core/src/procs/escapes/mod.rs`、`crates/mettle-core/src/procs/effect/{mod.rs, pick.rs}`、`crates/mettle-core/src/card/lower_effect.rs`、`crates/mettle-core/src/testing.rs`

**Interfaces:**
- Consumes: Task 2 の `EscapeId`、`lookup`。Task 4 の `Pick`、`AfterPick::Escape`
- Produces:

```rust
// procs/escapes/mod.rs
/// One card-specific procedure (design 5.3). The table is sorted by name.
pub(crate) struct Escape {
    pub(crate) name: &'static str,
    pub(crate) start: fn(&mut Game, &mut EffectTask),
    pub(crate) step: fn(&mut Game, &mut EffectTask, EscapeFrame) -> Flow,
    pub(crate) answer: fn(&mut Game, &mut EffectTask, EscapeFrame, &PendingDecision, usize),
    pub(crate) after_pick: fn(&mut Game, &mut EffectTask, Pick),
}
pub(crate) static ESCAPES: [Escape; 2]; // doomsday, tainted_pact
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct EscapeFrame { pub(crate) id: EscapeId, pub(crate) defs: SmallVec<[DefId; 4]>, pub(crate) object: Option<ObjectId> }
Frame::Escape(EscapeFrame)
```

`Flow` は Task 3 の `Flow`（`Continue`／`Asked`）。`run_frame` は `Frame::Escape(f)` を `ESCAPES[f.id.0].step` に渡す。

- [x] **Step 1: 落ちるテストを書く**

`procs/escapes/doomsday.rs` の `mod tests`：
- `doomsday_keeps_five_from_library_and_graveyard_on_top_and_exiles_the_rest`：ライブラリ 6 枚（下から L1〜L6）、墓地 2 枚（古い順に G1、G2）。
  - 1 回目の表示は L1、L2、…、L6、G1、G2 の順に `Find X`。CR 701.23a、Stop なし。
  - 5 枚選ぶと、残りの 3 枚が先に追放される（ZoneChange が 3 つ、候補の順）。
  - その後で `Put on top` の質問が 4 回（5、4、3、2 の選択肢）。最後に選んだカードが一番上。
  - 最後に、ライフ 20 なら 10 を失う。
  - `Searched` も `Revealed` もない。
- `doomsday_with_five_or_fewer_cards_asks_only_the_order`：候補が 4 枚なら探す質問はなく、並べる質問が 3 回。

`procs/escapes/tainted_pact.rs` の `mod tests`：
- `tainted_pact_exiles_until_a_repeated_name_or_a_yes`：
  - ライブラリが上から Bolt、Wall、Bolt。
  - 1 枚目の Bolt を追放して `Optional{source: Bolt, May}`（608.2d）。No を選ぶと Wall を追放して聞く。No を選ぶと 2 枚目の Bolt を追放し、名前が重なるので聞かずに終わる。
  - Yes を選んだ場合は、そのカードが手札へ行き、終わる。
- `tainted_pact_asked_again_after_a_concession_exiles_nothing_more`（KD-5）：質問の間に P3 が投了すると、同じ質問が出直し、追放の枚数は変わらない。

`card/lower.rs` の `mod tests`：
- `an_unknown_escape_is_unsupported`：`escape: {function: sylvan_library}` は `"ability 0: escape sylvan_library (plan E4)"`。`escape: {function: nope}` は `"ability 0: escape nope (not registered)"`。

`testing::e3()` に Parity Doomsday と Parity Pact を足して 44 枚にする（`every_e3_card_lowers` が 44 を確かめる）。

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core escapes`
Expected: FAIL

- [x] **Step 3: 実装する**

- H15 と決めたことの13のとおりにする。
- Tainted Pact は2つの手順に分ける。`object` が None の手順は追放する。`object` が Some の手順は聞くだけにする（決めたことの4と8）。
- `lookup` は表を二分探索する。escape の名前は、`suspend_haste`、`suspend_upkeep`、`sylvan_library` を E4、ほかの未登録を「not registered」として lower が拒否する。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: a registry of card-specific procedures with Doomsday and Tainted Pact; asking never exiles another card"
```

---

### Task 10: mettle-library の最初の部分

**Files:**
- Create: `crates/mettle-library/Cargo.toml`、`crates/mettle-library/src/lib.rs`
- Modify: `docs/03 Architecture/Crate Layout.md`

**Interfaces:**
- Consumes: `mettle_core::{CardInput, FaceInput, Layout, Unsupported}`、`mettle_cards::defs::{SyntheticCard, CardFile}`、`mettle_cards::ir::Ability`、`mettle_data::{CardDb, CardRecord, NameMatch}`
- Produces:

```rust
/// A synthetic card (`parse_synthetic`): colors from the cost (CR 202.2), no
/// Oracle ID, no loyalty; the old engine's `card::synthetic`.
pub fn from_synthetic(card: &SyntheticCard) -> CardInput;
/// A database record with its abilities. Refuses, with the old engine's reasons
/// (`Characteristics::from_record`): "multi-face layouts", "non-standard type
/// line", "mana cost with snow or non-tournament symbols", "printed stat {s}",
/// "creature without fixed power/toughness".
pub fn from_record(rec: &CardRecord, abilities: &[Ability]) -> Result<CardInput, Unsupported>;
/// One input per card file, in file order, joined to its record by exact name
/// (Commander names, as `mettle_testkit::real::add_real_cards`); the refused
/// ones with their reasons. A name the database doesn't have exactly is
/// refused as "not in the card database".
pub fn from_db(db: &CardDb, files: &[CardFile]) -> (Vec<CardInput>, Vec<Unsupported>);
```

`Cargo.toml`：`mettle-core`、`mettle-cards`、`mettle-data`、`mettle-types` に path で依存する。ワークスペースの lint を継ぐ。

- [x] **Step 1: 落ちるテストを書く**

`src/lib.rs` の `mod tests`：
- `synthetic_cards_take_their_colors_from_the_cost`：Test Flare（`{R/G}`）の色が赤と緑、Test Wall の P/T が `(0, 4)`、土地の Oracle ID と色が空。
- `records_are_refused_for_the_old_reasons`：テストの中で作った `CardRecord` で、拒否の理由を確かめる。
  - 面が 2 つ → `multi-face layouts`。
  - P/T が `*` のクリーチャー → `printed stat *` で始まる。
  - snow の記号 → `mana cost with snow or non-tournament symbols`。
  - 受け付けるものは、名前、Oracle ID、コスト、タイプ、色、P/T、能力を写す。
- `cards_are_joined_to_records_by_exact_name`：2 枚のテストの DB で、名前が完全に一致する方だけが入力になり、もう一方は `not in the card database`。

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-library`
Expected: FAIL（クレートがない）

- [x] **Step 3: 実装する**

決めたことの14のとおりにする。`Crate Layout.md` に mettle-library の行（持つもの、依存、乗り換えの後の使い手）を足す。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add crates/mettle-library "docs/03 Architecture/Crate Layout.md" Cargo.lock
git commit -m "mettle-library: card inputs for mettle-core from synthetic cards, database records and card files"
```

---

### Task 11: 照合の道具：E3a のカード、デッキ、写し、ライブラリの確かめ

**Files:**
- Create: `crates/mettle-parity/cards/escapes.yaml`、`crates/mettle-parity/tests/library.rs`
- Modify: `crates/mettle-parity/Cargo.toml`、`crates/mettle-parity/src/{cards.rs, decks.rs, snapshot.rs, run.rs}`

**Interfaces:**
- Consumes: Task 10 の `from_synthetic`、`from_db`。E2 の `CardSets`、`new_input`、`printed_abilities`、`DecisionSnapshot`、`PublicSummary`
- Produces:

```rust
// cards.rs
pub const E3_CARDS: [&str; 44];          // decided 2, in DefId order
pub fn card_sets_e3() -> Result<CardSets, String>;
// decks.rs
/// Per card: below(1000) < land_permille picks index(6), else 6 + index(38).
/// Its own stream per seat: splitmix64(game_seed ^ (0xDEC3_0000 + seat)).
pub fn e3_deck(game_seed: u64, seat: usize, size: usize, land_permille: u64) -> Vec<u32>;
// run.rs
DeckKind::E3 { land_permille: u64 }
// snapshot.rs
StackSummary { .., pub modes: Vec<u8> }
DecisionDetail: ChooseTarget/PayMana/ManaStep gain `spell: ObjRef`; new
  ChooseMode { spell: ObjRef, modes: Vec<Option<u8>> },
  ChooseCard { source: ObjRef, purpose: String, cards: Vec<Option<ObjRef>> },
  Optional { source: ObjRef, kind: String },
  ChooseMana { options: Vec<[u8; 6]> },
  ChooseName { names: Vec<Option<String>> }
```

`ObjRef` のライブラリの位置は、一番上を 0 として数える。

- [x] **Step 1: 落ちるテストを書く**

`src/cards.rs` の `mod tests`：
- `e3_card_sets_match_in_order`：
  - 両方のプールが 44 枚。新しいプールの DefId i の名前は `E3_CARDS[i]`。
  - 古いプールの DefId も同じ順（古いプールに隠れた定義やトークンが増えていない）。
- `old_definitions_add_nothing_to_the_yaml_abilities`（Q55 の `printed_abilities` の守りを広げる）：YAML の 31 枚では、古い定義の `abilities` が YAML の能力と等しい。

`src/decks.rs` の `mod tests`：
- `e3_decks_mix_lands_and_spells_per_seat`：E2 の `spell_decks_mix_lands_and_spells_per_seat` と同じ形で、範囲は 0..44、式は上のとおり。

`src/snapshot.rs` の `mod tests`：
- `new_decision_kinds_are_compared_by_place`：同じ試合の局面（Test Command のモード、Test Tutor の探す質問、Test Tax の PayUnless、Test Prism の色、Test Consult の名前）で、古いエンジンと新しいコアの `DecisionSnapshot` が等しい。
- `new_ability_index_checks_the_card_and_face`（Q55）：違う定義を指す `AbilityRef` では `u8::MAX`。

`tests/library.rs`（実データ。`METTLE_CARD_DB` か `data/cache/current` がなければ何もせず通る）：
- `library_inputs_agree_with_the_old_characteristics`：`cards/defs` の各ファイルについて、古い `Characteristics::from_record` と `mettle_library::from_record` が、受け付けるか（拒否の理由の文字列も）で一致する。受け付けるなら、名前、Oracle ID、コスト、タイプ、色、P/T、忠誠度が等しい。
- 同じテストで、`mettle_core::CardPool::from_inputs` を1枚ずつ試し、lower の結果を理由ごとに数えて `--nocapture` で表示する（確かめるのは、どの理由も `(plan E3b)`、`(plan E4)`、`(not registered)`、`(multi-face layouts come after the switch)` のどれかで終わるか、カード全体の理由であること）。

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: FAIL

- [x] **Step 3: 実装する**

- `card_sets_e3` は決めたことの2のとおりに作る。
  - 古い側：E2 の 13 枚は `test_set()` の定義の複製、YAML の 29 枚と照合だけの 2 枚は `CardDef::new(synthetic(..), abilities)` で作り、`try_add` する。
  - 新しい側：E2 の 13 枚は E2 の `new_input`、ほかは `mettle_library::from_synthetic` で作る。
- 写しは、新しい判断の種類と、モードと、呪文の `ObjRef` を、両方のエンジンから同じ形に写す。古いエンジンの判断の種類の名前（`old_tag`）は、その変種の名前。
- `run.rs` は `DeckKind::E3` で `e3_deck` を使う。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS（E1 と E2 の照合のテストも通る）

- [x] **Step 5: Commit**

```bash
git add crates/mettle-parity Cargo.lock
git commit -m "mettle-parity: the E3a card set built from the synthetic YAML on both sides, e3 decks, snapshots of the new decisions, a real-data check of mettle-library"
```

---

### Task 12: 照合の道具：説明済みの違い KD-3〜KD-5、ずれの記録、台本の再生

**Files:**
- Modify: `crates/mettle-parity/src/{run.rs, known.rs, report.rs}`、`crates/mettle-parity/tests/known.rs`

**Interfaces:**
- Consumes: Task 11 の写しと `DeckKind::E3`。E2 の `Divergence`、`run_game`、`explain`
- Produces:

```rust
// run.rs
pub struct Divergence {
    // E2's fields, and:
    pub last_input: Option<Input>,
    /// The old engine's decision that `last_input` answered or conceded at.
    pub previous: Option<DecisionSnapshot>,
    pub old_decision: Option<DecisionSnapshot>,
    pub new_decision: Option<DecisionSnapshot>,
}
// known.rs
pub const KNOWN: &[KnownDifference] = &[KD_1, KD_2, KD_3, KD_4, KD_5];
```

KD-2 と KD-5 は状態で、KD-3 と KD-4 は文脈で見分ける。
- **KD-3**（CR 800.4a）：`last_input` が `Concede`、`previous` の種類が `ChooseCard`、`Optional`、`ChooseMana`、`ChooseName` のどれか。E3a ではこれらは効果の中でしか聞かれないので、効果の中で選んでいる人が抜けた所にあたる（E3b でコストの選ぶことが `ChooseCard` を使うようになったら見直す、と doc に書く）。状態の形で見分けないのは、新しいコアが続けた効果の結果（どのプレイヤーの何がなくなるか）が効果ごとに違うからである。
- **KD-4**（CR 601.2h、118.12a）：`last_input` が `ConcedeSeat`、`previous` の種類が `PayMana`、`new_decision` が同じ呪文の `PayMana`、`old_decision` はそうでない。
- **KD-5**（CR 608.2c）：`last_input` が `ConcedeSeat`、`previous` が `Optional`（May）、その発生源が追放にある。そして、古い要約の追放の最後のカードを、そのオーナーのライブラリの一番上に戻すと、新しい要約と等しい。デバッグのビルドでは、古いエンジンのパニックで、文に `an asked Tainted Pact frame is answered, not run` を含むものも KD-5 にする。

- [x] **Step 1: 落ちるテストを書く**

`tests/known.rs` に、台本（`run_game` の `script`）で再現する3つを足す。各テストは、最初に台本の長さと種を探して見つけた値を固定し、その試合の `GameReport` の `divergence.explained` を確かめる。
- `kd_3_purge_goes_on_after_a_chooser_concedes`：`DeckKind::E3`、3 人。Test Purge の生け贄の質問で、決めている人が `Concede`。期待は `Some("KD-3")`。
- `kd_4_an_effect_payment_is_asked_again`：Test Tax の `PayMana` で `ConcedeSeat`。期待は `Some("KD-4")`。
- `kd_5_tainted_pact_exiles_nothing_more`：Parity Pact の質問で `ConcedeSeat`。期待は `Some("KD-5")`（デバッグのビルドでも同じ）。

台本の探し方：E2 の KD-2 のテストと同じく、種と台本の長さを小さく探す道具を `#[ignore]` のテストとして置き、見つけた値を固定する。

`src/run.rs` の `mod tests`：
- `a_scripted_concede_seat_replays_to_the_same_report`（Q55）：`ConcedeSeat` を含む台本で `run_game` を2回回すと、同じ `GameReport` になる。`inputs` を台本にしてもう一度回しても同じになる。
- `divergence_records_the_last_input_and_both_decisions`：わざとずれさせた試合（E2 の既存のずれのテストの形）で、新しい4つの項目が埋まる。

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: FAIL

- [x] **Step 3: 実装する**

`diverge` に、最後の入力と、その前の古い判断と、ずれた所の両方の判断を渡す。`report.rs` の文字の出力は、説明済みの違いの一覧に KD-3〜KD-5 を出す。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add crates/mettle-parity
git commit -m "mettle-parity: KD-3 (a chooser who leaves ends the old engine's effect), KD-4 (an effect payment skipped), KD-5 (Tainted Pact exiles again); divergences record the last input"
```

---

### Task 13: 組 e3、`mettle dev parity --suite e3`、出口のゲート、文書

**Files:**
- Modify: `crates/mettle-parity/src/suite.rs`、`crates/mettle-mtg/src/main.rs`
- Modify: `docs/12 Open Questions.md`、`docs/08 Testing/Testing Strategy.md`、`CLAUDE.md`、`docs/00 Home.md`、`docs/09 Roadmap/Roadmap.md`、この計画の frontmatter

**Interfaces:**
- Consumes: Task 11 と 12 のすべて
- Produces:

```rust
// suite.rs
/// The E3a gate: E2's 84 rows with E3 decks; seeds splitmix64(0x2026_E3A0 ^ i).
pub fn e3() -> Vec<Config>;
/// 3 games in each of E2-smoke's four rows, with E3 decks and the same seed formula.
pub fn e3_smoke() -> Vec<Config>;
```

- [x] **Step 1: 落ちるテストを書く**

`src/suite.rs` の `mod tests`：
- `e3_has_the_e2_rows_with_e3_decks`：84 個の設定で、試合は 3,460。どれも `DeckKind::E3`。名前と行の値は E2 と同じで、種だけが `splitmix64(0x2026_E3A0 ^ i)`。

`crates/mettle-parity/tests/` の照合のテストに：
- `e3_smoke_has_no_unexplained_divergence`：`e3_smoke` の 12 試合で、説明のつかないずれが 0。

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity suite`
Expected: FAIL

- [x] **Step 3: 組と CLI を実装する**

`mettle dev parity --suite e3`、`--suite e3-smoke` は `card_sets_e3()` を使う。ほかの組は今のカードのまま。

- [x] **Step 4: 出口のゲートを回す**

Run（Windows、11〜14 分。バックグラウンドで）：`cargo build --release && ./target/release/mettle dev parity --suite e3 --threads 22`
Expected: 3,460 試合、`unexplained: 0`。説明済みの数は KD ごとに報告に出る。説明のつかないずれが出たら、`--only` と `--game` で1つの試合に絞り、superpowers:systematic-debugging で根本の原因を見つけて直す。古いエンジンが CR に反しているなら、known.rs に足す前に CR の根拠をこの計画の決めたことに書き足す。

Run：`./target/release/mettle dev parity --suite e2 --threads 22` と `--suite e1`
Expected: どちらも `unexplained: 0`（E2 と E1 は変わらない）。

Run（WSL）：`CARGO_TARGET_DIR=$HOME/mettle-target cargo test --workspace`
Expected: PASS

Run：`cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`./target/release/mettle dev cr-check`、`py -3 -I tools/vault/check_links.py docs`
Expected: すべて通る（リンクの確かめは出力が空）

- [x] **Step 5: 文書を直す**

- `docs/12 Open Questions.md`：
  - Q53 の行き先を E3b にする。
  - Q54 に足す：(c) 各プレイヤーへの繰り返しの選んでは行う順（CR 101.4、決めたことの9）、(d) 占術 0 の `Scried`（CR 701.22b、決めたことの10）をイベントの対応表に、(e) 効果の手動の支払いでも、抜けた支払う人に空の ManaStep を聞くこと（E2 の R12 と同じ）。
  - Q55 を、残った項目だけに書き直す（決めたことの17の表の E3b、E4、乗り換えの後の行）。
  - Q56 を立てる：CR 800.4g（抜けた人の選択をほかの人がする）、E4 の最初のそのようなカードで。
- `docs/08 Testing/Testing Strategy.md`：組 e3 と e3-smoke、KD-3〜KD-5 とその見分け方（KD-3 と KD-4 は文脈で見分ける理由）、決めたことの18の監査の扱い。
- `CLAUDE.md`、`docs/00 Home.md`、`docs/09 Roadmap/Roadmap.md`：E3a が終わり、次は E3b（コストと起動）。
- この計画の frontmatter を `status: complete` にする。

- [x] **Step 6: Commit**

```bash
git add crates/mettle-parity crates/mettle-mtg docs CLAUDE.md
git commit -m "mettle dev parity: the E3a gate (44 synthetic cards, IR execution) matches the old engine decision by decision"
```

---

## Execution notes

実行が計画の文から離れた所。R の番号は実行中の裁定。

- R3：Task 10 の `synthetic_cards_take_their_colors_from_the_cost` は、Test Wall（合成の YAML にない）の代わりに Test Hexproof Bear を、土地に Test Tomb を使う。
- R9、R19：選んでいる人が抜けたときの違い（決めたことの6）は、E3a のカードでは照合に見えない。抜けた人の候補は本人と一緒にゲームを離れる（CR 800.4a）ので、両方のエンジンが聞かずにその手順を終える。だから KD にせず、Q54 の (f) に書いた。見える違いは番号を詰めた。効果の支払いの聞き直し（決めたことの7）が KD-3、Tainted Pact（決めたことの8）が KD-4 で、KD-5 はない。
- R14：決めたことの12の巻き戻しも、E3a のモードのカードでは起きない（どれも対象のないモードを持つ）。KD にせず、Q54 の (f) に書いた。
- R17：Tainted Pact の「Yes」と Doomsday の移動での統率者の領域の質問（CR 903.9b）は E4 に回した（Q55）。照合の試合に統率者はない。
- R20：`DecisionKind::ChooseName` に `source` を足した。照合の写しは ChooseMana と ChooseName を発生源つきで比べる。
- R22〜R25：KD-3 と KD-4 は次のように入れた（Testing Strategy）。
  - KD-3 は文脈で見分ける。同じ支払う人と表示で、呪文は投了の後の位置にあるか、投了した人の呪文なら `gone`（R23）。mettle-core の状態には、ほかの席が変わらないことの部分的な確かめをする（R25）。
  - KD-4 は状態で見分ける。古いエンジンの余分の追放を戻し、終わった Pact も戻す（R22）。デバッグのビルドでは、Pact の質問でのどの投了でも古いエンジンのアサートのパニックを KD-4 とする（R24）。
  - `Divergence` に、`previous` の時の古いエンジンの状態 `previous_summary` を足した（R23）。
  - コアの Tainted Pact は、聞く人が自分の質問で抜けたら聞かずに終わる。古いエンジンと判断の ID がそろう（R24）。
- Task 13 のゲート（リリースのビルド、16 スレッド）：e3 は 3,460 試合、8,164,813 の判断で、説明のつかないずれは 0。説明済みは 12 試合で、KD-1 が 10、KD-2 が 1（Test Pierce の対象の呪文のコントローラーが、唱えている途中で投了）、KD-3 が 0、KD-4 が 1。458 秒。e2 と e1 は変わらない：e2 は 3,460 試合、13,573,681 の判断、KD-1 が 15、説明のつかないずれは 0（1,001 秒）。e1 は 3,740 試合、16,730,467 の判断、KD-1 が 8、説明のつかないずれは 0（1,224 秒）。
