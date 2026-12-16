---
type: plan
status: complete
tags: [engine, fork]
updated: 2026-12-15
---

# エンジンのコアの作り直し E3b「コストと起動」 実装計画

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** E3a で遅くなった照合を元の速さに戻す。そのうえで `mettle-core` に次のものを入れる。
- コストの部品（設計 §5.4）
- 唱えるときのコストの選択：代替コスト、キッカー、追加コスト、X、混成とファイレクシアの記号
- 最大 N 個の対象と分割秒
- 起動型能力とスタックに載る能力
- コストや選択を持つマナ能力

E3a の 44 枚に合成の IR カード 15 枚を加えた 59 枚のデッキで、古いエンジンと判断ごとに一致させる。

**Architecture:**
- **コストは1つの部品にする。** `CostShape` はマナの記号の並びと、マナ以外の部分の並びを持つ。唱える、起動する、マナ能力、効果の中の支払いのすべてがこれを使う。次の4つもこの部品に置く。
  - 支払えるかの判定 `shape_payable`
  - X の上限 `max_x`
  - 混成とファイレクシアの記号の払い方 `symbol_options`
  - 払うマナ `requirement`
- **唱える手続きは古いエンジンの段階を写す。** 段階の順は「モード、コスト、キッカー、X、記号、対象、マナ、ほかのコスト、終わり」。起動型能力も同じ手続きで動き、コストとキッカーの段階を飛ばす（CR 602.2b）。
- **マナ以外のコストは、E3a の効果の実行に足す支払いのフレームで払う。**
- **スタックの項目は呪文か能力。** 能力の項目はスタックの領域に置かず、発生源の ID と能力の参照を持つ。
- **マナ能力は効果のタスクで動く。** コストを払ってから効果が動く。支払いの計画と手動の支払いで出どころになるのは、{T} だけのマナ能力に限る（古いエンジンと同じ）。
- **照合は古いエンジンの順を写す。** 判断の順番、選択肢の並び、表示文字列、乱数の順番を写す（設計 §4.2 の B1）。

**Tech Stack:** Rust 1.99.1 のワークスペース。mettle-core の依存は E3a から変えない（serde、smallvec、thiserror、rand_chacha 0.10、rand_core 0.10、mettle-types、mettle-cards）。mettle-parity の依存も変えない。

**Spec:** `docs/superpowers/specs/2026-12-09-engine-core-design.md`（§5.10 の3 の後半。§5.2 の `CastInfo`、§5.3 の `AbilityRef`、§5.4 のコストの部品、§5.5、§5.9、§7 に従う）。E3a の計画 `docs/superpowers/plans/2026-12-10-engine-e3a-definitions.md`（決めたことの1 が E3 を分けた。H1〜H16 は引き続き有効）。E2 の計画 `docs/superpowers/plans/2026-12-09-engine-e2-casting.md`（G1〜G12）。E3b に回った課題は `docs/12 Open Questions.md` の Q53 と Q55（E3b の項目）。照合の遅さは E3a の Task 5 の差分の監査から来る（決めたことの16）。

## Global Constraints

- ADR-0004：判断の状態機械。エンジンは合法な選択肢だけを出し、CR がプレイヤーに与える選択を黙って自動で決めない。断る選択肢は 0 番（設計 §3、§5.5）。選択肢が 1 つの判断は古いエンジンと同じにする：古いエンジンが聞かずに進める所（記号の払い方が 1 つ、コストの選び方が 1 つ、全部を取る選び方）では聞かず、聞く所（X の「Choose 0」だけ）では聞く。
- ADR-0005：試合の動きと出力のバイト列に、HashMap の反復順、浮動小数点、壁時計を使わない。BTreeMap か並べた Vec を使う。`mettle dev parity` の標準出力に時間を入れず、経過時間は標準エラーに `elapsed: <秒>s` と出す。
- CR の番号を引用し、`docs/_external/cr-lf.txt`（2026-06-19 版）で確かめる。`./target/release/mettle dev cr-check` が通ること。
- `unsafe` は使わない（ワークスペースで forbid）。
- ツールチェーンは 1.99.1。Windows（MSVC）と WSL の両方で通す。WSL では `CARGO_TARGET_DIR=$HOME/mettle-target` を使う。
- 手元のテストは `cargo test --workspace`。`cargo fmt --all --check` と `cargo clippy --workspace --all-targets -- -D warnings` も通す。公開の型はすべて `Debug` を持ち、テストでも `unwrap()` を使わない（`unwrap_or_else(|e| panic!("{e}"))`）。
- 古いエンジンは凍結する。`crates/kiln-engine` と `crates/mettle-policy` は変えない。`tests/fixtures/synthetic-ir-cards.yaml` も変えない（古いエンジンの `m3_test_set` とゴールデンが読む）。
- mettle-core が依存するのは mettle-types、mettle-cards、rand_chacha、rand_core、serde、smallvec、thiserror だけ。mettle-data、mettle-library、kiln-engine には dev-dependency でも依存しない（設計 §5.1）。
- 公開する API は、この計画の Interfaces に `pub` と書いたものと、E1〜E3a のものだけ（設計 §5.8）。状態の部品の項目は非公開にし、部品の外からは部品の `pub(crate)` の関数でしか変えない（設計 §5.2）。
- 実行中に文字列を比べない。マナの記号とコストは `lower` で解析済みの値にする（設計 §5.3）。
- コストの扱いは1つの部品にする（設計 §5.4、§6 の5）。唱える、起動する、マナ能力、効果の中の支払いが、同じ形 `CostShape` と同じ判定 `shape_payable`、`can_pay_parts` を使う。
- カードの書き方（IR、`cards/defs` の YAML、シナリオの形）は変えない。mettle-core のテストと mettle-parity は合成のカードだけを使う。WotC、Scryfall、MTGJSON の内容はコミットしない。
- 古いエンジンの振る舞いのうち CR に反し、照合で見えるものはまねない。`crates/mettle-parity/src/known.rs` に、CR の根拠と再現するテストとともに載せる（設計 §5.9）。例外は決めたことの7（{T} だけでないマナ能力を支払いの途中に起動できないこと）だけで、直すと判断の形が変わるので、乗り換えの後の判断の形の変更（設計 §5.5）で直す。ほかに E3b のカードで見えると分かっているものはない（決めたことの13）。ゲートで見つかったら、Task 10 の手順で足す。照合で見えない違いは、まねるかどうかを決めたことに書き、Q54 に記録する。
- Accepted の ADR と矛盾させない。vault の文書は frontmatter（`type`、`status`、`tags`、`updated`）と `[[リンク]]` を守り、見つけたことは `docs/12 Open Questions.md` に書く。
- ブランチ `feat/engine-e3b`（作成済み、`main` から切った）で、タスクごとにコミットする。push と PR は、ユーザーが頼んだときだけ行う。コミットメッセージの最後に `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` を付ける。

## Review Focus

- **支払いや選択の途中の投了。** 期待：
  - ほかのプレイヤーが投了したら、同じ判断がもう一度出る。効果の支払いのフレームは KD-3 の形のまま。
  - 唱えている人や起動している人が投了したら、その呪文や能力はスタックから消える（CR 800.4a）。
  - テスト：Task 4 の `conceding_while_choosing_the_sacrifice_asks_it_again`、Task 7 の `an_activators_abilities_leave_the_stack_with_them`。
- **発生源が、能力の解決の前に離れる**（Test Fetch は自分を生け贄に捧げる）。期待：能力はそのまま解決し、土地を探す（CR 113.7a）。→ Task 7 の `fetch_resolves_after_sacrificing_itself`。
- **X が 0 しか選べない。** 期待：選択肢 1 つの「Choose 0」を聞く（古いエンジンが聞く）。X = 0 の Test Fireball のダメージは 0 で、何も起きない。→ Task 5 の `fireball_with_no_spare_mana_asks_for_x_0`。
- **払えないコストを持つ選択肢。** 期待：出ない。例は次の3つ。
  - 別の青いカードがないときの Test Will の代替コスト
  - ライフ 0 の Test Confluence（CR 119.4）
  - ほかにマナがないときの Test Signet
  - テスト：Task 4 の `will_offers_its_alternative_cost_only_with_another_blue_card`、Task 8 の `mana_abilities_with_unpayable_costs_are_not_offered`。
- **最大 N 個の対象の一部が、解決の前になくなる。** 期待：
  - Test Volley は、残ったクリーチャーにダメージを与える（CR 608.2b）。
  - クリーチャーが1体もなくても、対象なしで唱えられる。古いエンジンでは「最大 N 個」の欄はいつも満たせる。
  - テスト：Task 5 の `volley_hits_the_creature_that_is_left`、`volley_can_be_cast_without_a_creature`。

---

## 決めたこと（設計がこの段階について決めていないこと）

1. **E3b の範囲は、E3b だけで動く合成のカード 15 枚が使うものと、それと同じ部品で動くもの。**
   - 入れるもの：
     - コストの部品
     - 代替コスト（条件付きも含む。条件は `lower` が扱えるものだけ）、キッカー、追加コスト、X、混成とファイレクシアの記号
     - マナ以外のコスト：{T}、{Q}、ライフ、生け贄、捨てる、手札から追放、墓地から追放、アンタップのパーマネントをタップ
     - 効果の中の一般のコスト：「〜しない限り」と「支払ったら」
     - 最大 N 個の対象、分割秒、条件「キッカーした」、量の X（数と、加えるマナ）
     - 戦場の、クリーチャーでないパーマネントの起動型能力（ソーサリーの時機、1ターンに1回、条件）とスタックに載る能力
     - コストや選択を持つマナ能力
   - E4 に回すもの：E4 の仕組みが要るものと、最初に使うのが検証済みのデッキの実在のカードであるもの（E4 の照合が検証済みのデッキを入れる、設計 §5.10 の4）。今 `(plan E3b)` で拒否しているもののうち、次のものの理由を `(plan E4)` に書き換える。
     - フラッシュバック、ダッシュ、召集
     - 対象が増えるたびのコスト（strive）、コストの軽減（呪文と能力）
     - 代替コストの効果（overload）
     - 色の制限のあるマナ、能力を対象にすること、条件「この能力をこのターンに使っていない」
     - 戦場以外の領域で働く起動型能力
     - クリーチャーの {T} か {Q} を含む起動型能力（召喚酔い、CR 302.6）
     - 忠誠度、カウンターを取り除くコスト、繰り返すマナのコスト、覚える追放
   - E3b が終わると、`lower` の拒否の理由から `plan E3b` がなくなり、`Plan::E3b` を消す（Task 8）。
2. **E3b のカードは 59 枚。** 新しいプールの DefId は次の順に 0〜58。
   - 0〜43：E3a の 44 枚（同じ順。42 と 43 は照合だけのカード）。
   - 44〜58：`tests/fixtures/synthetic-ir-cards.yaml` の次の 15 枚を、ファイルの順に：Test Will、Test Probe、Test Flare、Test Fireball、Test Offering、Test Volley、Test Rock、Test Petal、Test Tomb、Test Confluence、Test Signet、Test Fetch、Test Totem、Test Kicker Bolt、Test Split Second。
   - 古いエンジンのプールは E3a と同じ作り方（`CardPool::new()` に E3a の 44 枚を `try_add` し、続けて 15 枚を `CardDef::new(synthetic(..), abilities)` で足す）。
   - ほかの合成の IR カードは E4。E3a の組（`e3`、`e3-smoke`）は 44 枚のまま変えない。
3. **コストの部品**（設計 §5.4）。
   - 純粋な部分は `cost.rs` に置く。マナの記号 `ManaSym`、記号の払い方 `SymbolPay`、コストの形 `CostShape`、マナ以外の部分 `CostPart`、`requirement`、`symbol_options` と、E2 からある `CostReq`、`payable`、`enumerate_plans`。
   - 試合の状態を読む部分は `procs/costs.rs` に置く。`can_pay_parts`、`shape_payable`、`max_x`、呪文と能力の形 `spell_shape`、`ability_shape`。
   - 唱える、起動する、マナ能力、効果の中の支払いは、すべてこれを使う。
4. **唱える段階は古いエンジンと同じ順**（J1）。
   - 呪文：モード、コスト、キッカー、X、記号、対象、マナ、ほかのコスト、終わり。起動型能力はコストとキッカーを飛ばす。これは CR 601.2b〜h の順に合う。
   - モードの後に動く段階は、1つの関数 `after_modes` で決める（Q55 の CF11）。今 `cast.rs` の3か所に書いてある次の段階は、すべてこれを呼ぶ。
5. **マナ以外のコストは、マナの後で、効果の実行の支払いのフレームで払う**（J7）。
   - CR 601.2h は好きな順を許す。古いエンジンの順に固定する。
   - フレームはマナの部分を先、ほかを印刷の順に積む。呪文では、ほかの部分の後にファイレクシアのライフを1つの「ライフを払う」として足す。
6. **スタックの能力**（J11）。
   - `StackItem` は `StackItemKind::{Spell, Ability { ability }}` を持つ。能力の項目の `object` は発生源の ID で、発生源が離れた後も残る。
   - 能力の項目はスタックの領域に置かない。不変条件は「スタックの領域は呪文の項目と同じものを同じ順に持つ」にする。
   - 起動している項目は、同じ発生源を持つ項目のうち一番上のもの（`item_mut` は上から探す）。
   - 能力はオブジェクトである（CR 109.1）。能力を対象にする、能力をコピーするための能力の ID は、それが要る E4 で入れる。
7. **{T} だけのマナ能力だけが、支払いの出どころになる**（J12）。
   - {T} だけとは：コストがちょうど {T} で、効果が「マナを加える」と、加えた人へのダメージかライフの増減だけ。
   - ほかのマナ能力（Test Petal、Confluence、Signet）は、優先権のときに `ActivateMana` で起動するだけ。古いエンジンと同じで、支払いの途中には起動できない。
   - これは CR 605.3a と 601.2g に反する。照合では選択肢の違いとして見えるが、直すことは判断の形を変えることになる。判断の形は、乗り換えの後に一度だけ「マナ能力をまとめる」変更で変える（設計 §5.5）ので、そこで直す。Q54 に (h) として記録する。
   - 多くの場合、プレイヤーは唱える前に起動してマナを浮かせることができる。それができない所（解決の途中の「〜しない限り」の支払い）も (h) に書く。
8. **支払いの計画は、タスクとして実行する**（J12）。
   - `Task::SpendMana` を先に積み、その上に計画の起動を逆順に積む。起動は前から動き、最後にプールから使う。
   - {T} だけのマナ能力の効果（Test Tomb のダメージ）は、加えたマナと同じ起動の中で動く。
   - 呼ぶ側は、支払いの後に動くものを先に積む（E2 と同じ約束）。
9. **Q53 は直さず、古いエンジンを写したまま閉じる。**
   - Test Rock と Test Tomb で起きうる。計画が 0 個でも、手動の支払い（CR 601.2g）で払えるので、CR に反するのではなく選択肢が少ないだけである。
   - 乗り換えで捨てる項目として Q54 の (a) にすでに載っている。
   - Task 8 で、起きる形をテストで固定する。
10. **手動の支払いのタスクは、何のための支払いかを持つ**（Q55 の CF10）。
    - `ManualPayTask.for_cast` が true（呪文や能力の総コスト）なら、手順が尽きたとき唱えることを巻き戻す（KD-2）。
    - false（効果やマナ能力の支払い）なら巻き戻さない。手順が尽きることは手の届かない所なので、`debug_assert!` にする。
    - 今の `debug_assert`（解決中の呪文を巻き戻さない）は、この印で置き換える。
    - `ask_payment` の、抜けた支払う人の近道（Q55）は、部分ごとの支払いのフレームに置き換える。抜けた支払う人への扱いは J7 のとおり古いエンジンを写す。
11. **ハッシュの版を 4 にする。** Task 4（`CastInfo` と `CastStage` が変わる）で `STATE_HASH_VERSION` を 4 に上げ、固定の値を書き直す。後のタスク（スタックの項目、ターンの記録、タスクの種類）では、同じ版のまま値を書き直す。
12. **起動型能力の表示の番号は、IR の能力の並びの番号 + 1**（J10。`Activate Test Totem ability 2`）。
    - キーワードと常在型能力も数に入る（Test Kicker Bolt のキッカーは能力 1）。
    - 古いエンジンの `abilities_of` の番号と同じ。層で能力が変わる場合の違いは E4。
13. **E3b のカードで見えると分かっている KD はない。** 古いエンジンの CR からのずれのうち、E3b のカードで起きうるものは調べた。
    - 決めたことの7と9は写す。
    - 能力の発生源の最後の情報がないこと（CR 113.7a、608.2h）は、E3b のカードの効果が発生源を参照しないので見えない。写して Q56 に記録する。
    - 「その他の」と「これ」の対象のフィルターが発生源を除かないこと、コストの軽減が X に効かないこと、召集の {C}、分割秒のときに手札のマナ能力が出ないこと、ファイレクシアのライフと「ライフが変わらない」は、E3b のカードにない。それぞれを入れる計画で扱う（Q55 に記録する）。
    - KD-2（唱えることの巻き戻し）は起動にも使う。KD-3（効果の支払いの聞き直し）は、効果の中の一般のコストとマナ能力のコストの支払いにも使う（Task 9）。
14. **起動のための状態**：このターンに起動した「1ターンに1回」の能力の記録（発生源、能力の番号）は、ターンの部品の「このターンの記録」に置き、ターンの始めに消す（CR 602.5b）。
15. **照合が記録するもの。**
    - 要約のスタックの項目の `ability` に、能力の番号を入れる（Q55）。
    - 新しい判断（`ChooseCost`、`ChooseNumber`、`ChooseSymbolPay`）を写しで比べる。古いエンジンの写しが `Other` にまとめていたもの（`ChooseNumber`、`ChooseSymbolPay`）も、種類ごとに分ける。
16. **照合の遅さは E3b の最初に直す（Task 1）。**
    - E2 の照合の1つの設定は、`main` a105881 で 96.2 秒、E3a の Task 3 で 100.0 秒、Task 5 で 139.9 秒、E3a の最後で 132.2 秒だった。
    - 原因の見込みは、差分の監査（`view.rs` の `audit_view`、`audit_differential`）で、1つの席の1つの判断ごとにビューを最大 7 回作っていること（E2 は 3 回）。
    - 測ってから直す。目標は 105 秒以下（E2 の 1.1 倍）。監査が見つけるもの（3つの組、同じ誤り）は変えない。

## 古いエンジンの振る舞い（写すもの）

行番号は `crates/kiln-engine/src`（「C」は `cast.rs`、「E」は `effects.rs`、「M」は `mana.rs`、「V」は `view.rs`）。E2 の G1〜G12 と E3a の H1〜H16 は変わらない。古いエンジンの唱える手続きと起動の手続きは、乱数を使わない（無作為に捨てるコストだけが `rng.index` を使う、E:3061-3073）。

**J1. 段階**（C:23-51、772-820、823-1154、1326-1407）
- `CastStage` は Modes、Cost、X、Symbols、Targets、Pay、PayOther、Done、Kicker。Kicker は Cost と X の間で動く。
- 呪文は Modes → Cost → Kicker → X → Symbols → Targets → Pay → PayOther → Done。起動型能力は Cost から X へ直接進む（C:883-885）。
- `after_modes`（C:772-788）は、誘発型能力なら Targets、それ以外は Cost を返す。誘発は E4 なので、E3b では Cost だけ。
- Done（C:1115-1152）：
  - 呪文は `SpellCast` を記録する。
  - 能力は、「1ターンに1回」なら（発生源、能力の番号）を記録し、`AbilityActivated{player, source, ability}` を記録する（CR 602.2b）。
  - `became_targets` は誘発があるときだけなので、E3b では何もしない。

**J2. コストの選択**（`cost_options` C:466-534、Cost の段階 C:880-910、V:421-429）
- 候補の並び：手札からは `Normal`、続けて `Alternative(0..n)`。E4 のもの（Dash、Escape、Flashback、ライブラリから）は入れない。
- 次のものを除く：
  - 条件が偽の代替コスト（C:513-521）。
  - 対象を満たせないとき、overload 以外のすべて（C:522-526）。E3b では overload がないので、すべてを除く。
  - X = 0、記号の選び方を決めずに `shape_payable` が偽のもの（C:527-531）。
  - マナ・コストのないカードの `Normal`（C:239）。
- 唱えられるか（`can_cast` C:538-564）は、候補が1つ以上あること。優先権の行動は、カードごとに1つの `Cast`（`Cast {name}`）で、どのコストかは唱える中で選ぶ。
- Cost の段階：候補が1つなら聞かずに決める。2つ以上なら `ChooseCost{spell, options}`（CR 601.2b）。答えを `CastInfo` に入れ、Kicker へ（C:1341-1349）。
- 表示：`Pay the mana cost`、`Pay alternative cost {a+1}`。

**J3. キッカー**（C:911-934、125-131、1250-1256、1350-1358。E:2334）
- キーワードのうち最初のキッカーだけを使う。
- 唱えるのに使うコストの形にキッカーを足しても、X = 0、記号の選び方を決めずに払えるときだけ、`Optional{source: spell, kind: Kicker}`（CR 702.33a）を聞く。
- 1 番（`Kick`）なら、キッカーしたことを `CastInfo` に入れる。0 番は `Don't kick`。どちらでも X へ進む。
- キッカーした呪文の形にはキッカーのコストが入る（マナは記号に、ほかは他の部分に）。
- 条件「キッカーした」は、効果の発生源の呪文がキッカーされたかを見る（CR 702.33d）。

**J4. X**（C:935-962、396-422、87-113、292-300）
- X の段階は、形に `{X}` があるか、他の部分に「X のライフを払う」があるときだけ聞く。なければ Symbols へ進む。
- 判断：`ChooseNumber{source: spell, min: 0, max}`（CR 107.3a）。選択肢は 0 から max の昇順で、i 番は X = i。max が 0 でも「Choose 0」の1つだけで聞く。
- 答えを `CastInfo.x` に入れ、Symbols へ。
- `max_x`：0 から数え上げ、`shape_payable(x+1)` が真の間は増やす。上限は min(1000, プールの合計 + 16 × 出どころの数)。X がライフのコストにあるときは 1000。キッカーは入るが、対象の数で増えるコストは入らない。
- 払うマナ：`{X}` 1つにつき X の不特定マナ（`{X}{X}` は 2X）。
- 効果の X は `CastInfo.x`（解決の文脈、engine.rs:2488）。
- 表示：`Choose {n}`。

**J5. 混成とファイレクシアの記号**（C:70-81、963-1005、360-394。V:430-436）
- 払い方の並び：

  | 記号 | 払い方の並び |
  | --- | --- |
  | `{a/b}` | `Mana(a)`、`Mana(b)` |
  | `{2/c}` | `Mana(c)`、`TwoGeneric` |
  | `{C/c}` | `Mana(Colorless)`、`Mana(c)` |
  | `{c/P}` | `Mana(c)`、`TwoLife` |
  | `{a/b/P}` | `Mana(a)`、`Mana(b)`、`TwoLife` |

- 記号は1つずつ決める。次に決める記号は、形の中の開いた記号（混成かファイレクシア）のうち `pays.len()` 番目。
- 払い方は、それを選んでも形が払えるものだけ。1つなら聞かずに入れ、2つ以上なら `ChooseSymbolPay{spell, symbol, options}`（CR 601.2b）。答えを `pays` に足し、同じ段階を繰り返す。
- `requirement`：`Mana(C)` は `{C}`、`Mana(t)` は色、`TwoGeneric` は不特定 2、`TwoLife` はライフ 2。`pays` のない開いた記号は何も足さない。
- `shape_payable`（C:332-394）：
  - ほかの部分が払えること（`can_pay_parts`）。
  - 開いた記号のどれかの決め方で、マナが払え（`payable`）、ライフが払えること。ライフの判定は、ライフのコストとファイレクシアのライフの合計を n として、`n == 0 || life >= n`（CR 119.4、119.4b）。
- 表示：`Pay {W/U} with {W}`、`Pay {2/W} with {2}`、`Pay {W/P} with 2 life`（記号は `mettle_types::ManaSymbol` の Display、マナは `{W}`〜`{C}`）。

**J6. 総コストの形**（`spell_shape` C:1184-1317 のうち E3b の部分、`cost_shape` C:192-267）
- 呪文の形は次の4つを、この順に並べたもの。
  - 選んだコスト（`Normal` はマナ・コスト、`Alternative(i)` はその代替コスト）
  - 追加コスト（すべての選び方に足す）
  - キッカーしたならキッカー
  - ファイレクシアのライフ（PayOther で最後）
- 能力の形は、起動のコストだけ。
- マナの部分は記号の並びに、ほかは他の部分の並びに、印刷の順で入れる。

**J7. マナ以外のコストを払う**（PayOther C:1097-1114。E:144-153、4010-4091、4093-4239、4255-4289）
- PayOther：Done を積み、その上に `EffectTask::paying(ctx, caster, 他の部分 + ファイレクシアのライフ)` を積む。払うものがなければ何も聞かない。
- `pay_frame`：マナの部分を先に、ほかを印刷の順に並べる。
- `pay_step`：
  - 次の部分のフレーム（`next + 1`）を先に積んでから、今の部分を行う。マナの部分の `PayMana` もこの後に聞くので、ほかの人の投了で回し直すと支払いを飛ばす。これが KD-3 の形である。
  - `except`：コストに {T} か {Q} があるとき、マナの出どころから発生源を除く。

| 部分 | 払い方 |
| --- | --- |
| マナ | `PayMana{spell: 発生源, plans}`（601.2h）、手動は `ManualPay` |
| ライフを払う | `lose_life`（`LifeLost`） |
| {T}、{Q} | 発生源をタップ、アンタップ（`Tapped`、`Untapped`） |
| 生け贄（選ぶ） | `exact_pick`（Sacrifice、701.21a） |
| 生け贄（これ、ほかの集合） | 選ばずに生け贄（`Sacrificed`、ZoneChange） |
| 捨てる | 選ぶなら `exact_pick`（Discard、701.9a）。手札全部、無作為（乱数）は H10 のまま |
| 手札から追放 | 1枚を `exact_pick`（Exile、608.2d） |
| 墓地から追放 | `count` 枚を `exact_pick`（Exile、608.2d）。`other` なら発生源を除く |
| アンタップのパーマネントをタップ | `count` 個を `exact_pick`（Tap、701.26a）。コストに {T} があれば発生源を除く。選んだものを `Tapped` |

- `exact_pick`：min = max = min(count, 候補の数)。Stop はない。全部を取るなら聞かない（H5）。
- `can_pay`（E:4010-4091）：部分ごとに独立に調べる。
  - ライフは CR 119.4。
  - 選ぶものは、候補の数が足りること。
  - {T} は、発生源がアンタップで戦場にあること。
- 抜けた支払う人：古いエンジンの `pay_step` は支払う人が試合にいるかを見ない。部分ごとの振る舞いを写す。
  - ライフは何もしない。
  - 候補は本人と一緒に消える。
  - マナの部分は E3a の Q54 の (e) のとおり。

**J8. 最大 N 個の対象**（C:1006-1074、427-438。V:220-229）
- 欄の max は `up_to` か 1、min は `up_to` がなければ 1、あれば 0。
- 候補は `legal_targets` から、同じ欄で選んだものを除いたもの（CR 115.3）。
- 次の場合は聞かずに次の欄へ進む：選んだ数が max 以上、または選んだ数が min 以上で候補がない。
- それ以外は、選んだ数が min 以上のときだけ先頭に None を置き、続けて候補を並べる。判断は `ChooseTarget`（601.2c）。
- None は次の欄へ進む。対象を選んだら足して、同じ欄を繰り返す。
- 唱えられるか（`slot_ok`）では、「最大 N 個」の欄をいつも満たせるものとする。
- 表示：None は `No more targets`。

**J9. 分割秒**（engine.rs:2055-2088。C:1534-1539）
- スタックの呪文のどれかが分割秒を持つ間、優先権の行動は `Pass` と、自分がコントロールする戦場のパーマネントの `ActivateMana` だけ（CR 702.61a）。
- `check_action` の拒否は CR 702.61a。

**J10. 起動型能力の行動と、起動できるか**（engine.rs:2066-2221。C:576-652。V:195-219）
- 優先権の行動の並び：
  - `Pass`
  - 手札を手札の順に（E2 のまま。手札の能力は E4）
  - 戦場を戦場の順に、自分がコントロールするパーマネントごとに、まずそのすべての `ActivateMana`、続けてそのすべての `Activate`
- `can_activate` は次の順に調べる。
  1. オブジェクトがある。
  2. コントローラーが本人（CR 602.2）。
  3. 番号が能力を指し、それが起動型（マナ能力でない）。
  4. 戦場にある（E3b の能力の働く領域）。
  5. ソーサリーの時機（CR 602.5d）。
  6. 「1ターンに1回」はこのターンに使っていない（CR 602.5b）。
  7. どの対象の欄も満たせる（「最大 N 個」の欄はいつも満たせる）。
  8. 条件が真。
  9. 起動のコストの形が、X = 0、記号を決めずに払える。{T} か {Q} があるときは、マナの出どころから発生源を除く。
- `begin_activate`：
  - 優先権を本人に渡す。
  - 能力の項目をすぐにスタックに積む（CR 602.2a）。
  - Modes から段階を始める。
- 起動型能力の判断の CR は、呪文と同じもの（601.2c、601.2h、601.2g、700.2a）を写す（CR 602.2b）。
- 表示：`Activate {name} ability {i+1}`（決めたことの12）。

**J11. スタックの能力**（engine.rs:2283-2545、1217-1220 付近）
- 解決：
  - 能力は、発生源がなくても解決する（「呪文のオブジェクトがない」の確かめは呪文だけ）。
  - 対象の欄は定義の能力から取る。
  - 対象があり、すべてが不正なら、`DidNotResolve` を記録し、すぐに項目を取り除く。
  - そうでなければ `Resolved` を記録し、`FinishAbility` を積み、その上に効果のタスクを積む。効果の文脈は AbilityRef、発生源、コントローラー、合法な対象、モード、X。支払ったコストの最後の情報は持たない。
- `finish_ability`：同じ（発生源、能力）の項目のうち一番上のものを取り除く（CR 608.2n）。
- プレイヤーが抜けたら、その人がコントロールする能力の項目を取り除く（CR 800.4a）。
- `ObjectRef::This` は発生源の ID を指し、発生源がなくなった後は最後の情報もない（決めたことの13）。

**J12. マナ能力**（`card.rs:231-245`、`444-468`、`637-681`。M:413-454、619-716。C:1410-1494）
- マナ能力とは、対象がなく、効果がマナを加えうる起動型能力（CR 605.1a）。
- {T} だけ（`tap_only`）：コストがちょうど `[Tap]` で、効果が `AddMana` と、加えた人へのダメージかライフの増減だけで、マナに制限がない。
  - Test Rock と Test Tomb は {T} だけ。
  - Test Petal、Confluence、Signet は {T} だけではない。
- 支払いの出どころ（`mana_sources`）：
  - 自分がコントロールする、アンタップの戦場のパーマネントのうち、{T} だけの能力で、条件が真で、マナを出すものを持つもの。
  - 組の鍵は（定義、ダメージ）。
- 優先権の `ActivateMana` は、すべてのマナ能力に出る。`can_activate_mana` は、コントローラー、働く領域、条件、コストが払えること（`can_pay`）を調べる。ソーサリーの時機と「1ターンに1回」は見ない。
- `activate_mana(source, ability, forced)`：
  - 効果のタスクを作り、コストのフレームを効果の上に積む（マナの部分が先）。スタックは使わない（CR 605.3b）。`AbilityActivated` は記録しない。
  - 加えるマナは、`forced` があればそれ、なければ袋が2つ以上のとき `ChooseMana`（106.4、H12）。
  - コストのマナは、入れ子の `PayMana`（601.2h）。
- `execute_plan`：`SpendMana` を積み、その上に計画の起動を逆順に積む（決めたことの8）。手動の支払いの `Activate` の手順は `activate_mana(.., Some(bag))`。
- 表示：`{動詞} {name} for {what}`。
  - 動詞は、{T} だけなら `Tap`、それ以外は `Activate`。
  - what は、袋が1つならその記号（`{C}{C}`）、2つ以上なら `mana`。

**J13. 新しい表示文字列**

| 判断 | 表示 |
| --- | --- |
| `ChooseCost` | `Pay the mana cost`、`Pay alternative cost {a+1}` |
| `Optional{Kicker}` | `Don't kick`、`Kick`（0 番が断る） |
| `ChooseNumber` | `Choose {n}` |
| `ChooseSymbolPay` | `Pay {s} with {t}`、`Pay {s} with {2}`、`Pay {s} with 2 life` |
| `ChooseTarget` の None | `No more targets` |
| `ChooseCard` の Tap | `Tap {who}`（戦場のものは ` ({コントローラー})` を足す、H16） |
| `Activate` | `Activate {name} ability {i+1}` |
| `ActivateMana` | `Tap {name} for {what}`、`Activate {name} for {what}` |

断る選択肢（`has_decline`）を持つものは次のとおり。
- 新しく加わるもの：`Optional{Kicker}`、先頭が None の `ChooseTarget`。
- 持たないもの：`ChooseCost`、`ChooseNumber`、`ChooseSymbolPay`。

## ファイルの構成

`crates/mettle-core/src/`

| ファイル | 責任 |
| --- | --- |
| `cost.rs` | `ManaSym`、`SymbolPay`、`CostShape`、`CostPart`、`requirement`、`symbol_options`（純粋な部分）。E2 の `CostReq`、`payable`、`enumerate_plans` |
| `procs/costs.rs`（新） | `can_pay_parts`、`shape_payable`、`max_x`、`spell_shape`、`ability_shape`、`cost_options` |
| `card/mod.rs` | `ActivatedDef`、`AltCostDef`、`ManaAbilityDef` のコストと効果、`SpellDef` の代替コスト・追加コスト・キッカー、分割秒、`FaceDef.cost` の形 |
| `card/lower.rs`、`card/lower_effect.rs` | マナの記号、コストの部分、代替コスト、追加コスト、キッカー、起動型能力、マナ能力、最大 N 個、X の量、条件「キッカーした」。E4 に回すものの理由の書き換え |
| `card/filter.rs` | `TargetSpec.up_to` |
| `state/stack.rs` | `CastCost`、`CastInfo` のコスト・キッカー・X・払い方、`StackItemKind` |
| `state/turn.rs` | このターンに起動した「1ターンに1回」の能力 |
| `engine.rs` | `CastStage` の新しい段階、`ManualPayTask.for_cast`、`Task::SpendMana`、`Task::FinishAbility` |
| `procs/cast.rs` | 段階 Cost、Kicker、X、Symbols、PayOther、`after_modes`、最大 N 個の対象、起動の手続き |
| `procs/activate.rs`（新） | 起動できるか、`begin_activate`、能力の行動 |
| `procs/resolve.rs` | 能力の解決、`finish_ability` |
| `procs/priority.rs` | `Action::Activate`、分割秒、新しい `Refusal` |
| `procs/mana.rs`、`procs/pay.rs` | マナ能力を効果のタスクで、出どころ、計画をタスクで実行 |
| `procs/effect/mod.rs`、`procs/effect/costs.rs`（新） | 支払いのフレーム、`EffectTask::paying`、部分ごとの支払い、`forced_mana` |
| `procs/effect/mana.rs` | 「〜しない限り」と「支払ったら」の一般のコスト |
| `procs/ending.rs` | 抜けた人の能力の項目を取り除く |
| `decision.rs` | `ChooseCost`、`ChooseNumber`、`ChooseSymbolPay`、`OptionalKind::Kicker`、`Purpose::Tap`、`Action::Activate` |
| `label.rs`、`cr.rs`、`events.rs` | J13、新しい CR の定数、`AbilityActivated` |
| `view.rs` | 監査の速さ（Task 1）、スタックの能力、新しい判断の見せるもの |
| `hash.rs` | 版 4 |
| `testing.rs` | E3b の 59 枚のプール `e3b()`、テストだけのカード |

`crates/mettle-parity/`：`src/cards.rs`（`card_sets_e3b`）、`src/decks.rs`（`e3b_deck`）、`src/snapshot.rs`（新しい判断、`StackSummary.ability`）、`src/run.rs`（`DeckKind::E3b`）、`src/known.rs`（KD-2 と KD-3 の広げ方）、`src/suite.rs`（`e3b`、`e3b-smoke`）、`tests/known.rs`。`crates/mettle-mtg/src/main.rs`（`--suite e3b`、`--suite e3b-smoke`）。

## E3b で入れないもの

- **E4**：決めたことの1の「E4 に回すもの」、支払ったコストの最後の情報（覚えるオブジェクトと一緒に。E3b のカードの効果は参照しない）、誘発、置換効果、常在型能力、特性と層、戦闘、召喚酔い、トークン、カウンター、統率者、コピー、能力の ID、CR 800.4g、知識。
- **乗り換えの後**：マナ能力をまとめる判断の形（決めたことの7）。
- **E5**：キャッシュとベンチマーク。
- **計画3**：卓ごとのプールとパーサの IR。

---

### Task 1: 照合の速さ（差分の監査）

**Files:**
- Modify: `crates/mettle-core/src/view.rs`
- Test: `crates/mettle-core/src/view.rs` の `mod tests`

**Interfaces:**
- Consumes: なし
- Produces: `Game::audit_view(&self, me: PlayerId) -> Result<(), String>` と `audit_differential` の形は変えない。

- [ ] **Step 1: 今の時間を測る**

Run: `cargo build --release && ./target/release/mettle dev parity --suite e2 --only p3-x100-land400-pass300-keep700-concede0-random --threads 1`
Expected: `unexplained: 0`。標準エラーの `elapsed` は 130 秒前後（決めたことの16）。

次に、どこに時間を使っているかを測る。この測りのためだけに一時的に手を入れ、コミットしない。
- `check_new`（`crates/mettle-parity/src/run.rs`）から `audit_view` を外した時間
- `audit_differential` だけを外した時間

3つの数をタスクの報告に書く。

- [ ] **Step 2: 落ちるテストを書く**

`view.rs` の `mod tests`：
- `shown_to_is_what_the_deciders_pending_decision_shows`：
  - 選ぶ判断を聞かれている人の `shown_to` は、その判断の選択肢のオブジェクト（`option_objects`）と同じ。
  - ほかの席の `shown_to` は空。
  - 判断がないときも空。
  - 例：Test Tutor で探す判断を出した状態。
- 既存の監査のテスト（漏れを見つける2つのテストを含む）は変えずに通す。

- [ ] **Step 3: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core view`
Expected: 新しいテストが FAIL（作る前なので、ほかの席でも空でない、またはコンパイルできない）

- [ ] **Step 4: 監査を速くする**

`shown_to` は、ビューを作らずに `self.pending()` と `self.decider()` から求める。

`audit_view` は次のようにする。
- 自分が作ったビュー `v` と、求めた `shown` を差分の監査に渡す。
- 入れ替える前のスナップショットは `v` から作る。

これでビューを作る回数は、1つの席の1つの判断ごとに「1 + 組の数」になる。組の数（最大3）、組の選び方、誤りの文は変えない。

Step 1 で、ほかの所が大きいと分かったら、そこも同じ決まりで直す。同じ決まりとは、監査が見つけるものを変えないことである。

- [ ] **Step 5: テストを通し、もう一度測る**

Run: `cargo test -p mettle-core view`
Expected: PASS

Run: Step 1 と同じ照合
Expected: `unexplained: 0`、`elapsed` は 105 秒以下。

届かないときは、もう一度測って原因を探す。組を減らすなど監査の力を落とす変更は、その数と理由を報告に書き、コントローラーの裁定を待つ。前後の時間は、この計画の Execution notes に書く。

- [ ] **Step 6: Commit**

```bash
git add crates/mettle-core/src/view.rs
git commit -m "mettle-core: the view audit builds one view per seat and one snapshot per swapped pair (parity back to E2's speed)"
```

---

### Task 2: コストの部品

**Files:**
- Modify: `crates/mettle-core/src/cost.rs`、`crates/mettle-core/src/card/mod.rs`、`crates/mettle-core/src/card/lower.rs`、`crates/mettle-core/src/card/lower_effect.rs`、`crates/mettle-core/src/procs/mod.rs`、`crates/mettle-core/src/procs/cast.rs`（`mana_cost` を形から求める）、`crates/mettle-core/src/testing.rs`（テストだけのカード）
- Create: `crates/mettle-core/src/procs/costs.rs`
- Test: 各ファイルの `mod tests`

**Interfaces:**
- Consumes: E2 の `CostReq`、`payable`、`enumerate_plans`、`Source`。E3a の `Qty`、`ObjSet`、`Filter`、捨てる形。
- Produces:

```rust
// cost.rs
/// One mana symbol of a cost, parsed at lowering (CR 107.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ManaSym {
    Generic(u32),
    Colored(ManaType),
    Colorless,
    X,
    Hybrid(ManaType, ManaType),
    TwoHybrid(ManaType),
    ColorlessHybrid(ManaType),
    Phyrexian(ManaType),
    HybridPhyrexian(ManaType, ManaType),
}
pub(crate) type ManaShape = SmallVec<[ManaSym; 4]>;

/// How one hybrid or Phyrexian symbol is paid (CR 107.4e, 107.4f).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SymbolPay {
    Mana(ManaType),
    TwoGeneric,
    TwoLife,
}

/// A cost component other than mana (J7).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum CostPart {
    Tap,
    Untap,
    PayLife(Qty),
    Sacrifice(ObjSet),
    Discard(DiscardSel),
    ExileFromHand(Filter),
    ExileFromGraveyard { count: u32, other: bool },
    TapUntapped { what: Filter, count: u32 },
}

/// The total cost of a spell or ability: mana symbols, then the other
/// parts in printed order (J6).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct CostShape {
    pub(crate) mana: ManaShape,
    pub(crate) parts: SmallVec<[CostPart; 2]>,
}
impl CostShape {
    pub(crate) fn append(&mut self, other: &CostShape);
    pub(crate) fn has_x(&self) -> bool;          // {X}, or X life (J4)
    pub(crate) fn taps_source(&self) -> bool;    // {T} or {Q}
    pub(crate) fn open_symbols(&self) -> impl Iterator<Item = ManaSym>;
}
pub(crate) fn symbol_options(s: ManaSym) -> SmallVec<[SymbolPay; 3]>;
/// CR 601.2f: the mana `mana` asks for with X = `x` and `pays`, and the
/// life its Phyrexian symbols ask for (J5).
pub(crate) fn requirement(mana: &[ManaSym], x: u32, pays: &[SymbolPay]) -> (CostReq, u32);

// procs/costs.rs
impl Game {
    pub(crate) fn can_pay_parts(&self, payer: PlayerId, source: ObjectId, parts: &[CostPart], x: u32) -> bool;
    pub(crate) fn shape_payable(&self, payer: PlayerId, source: ObjectId, shape: &CostShape, x: u32, pays: &[SymbolPay]) -> bool;
    pub(crate) fn max_x(&self, payer: PlayerId, source: ObjectId, shape: &CostShape) -> u32;
}
```

`FaceDef.cost` は `Option<ManaShape>` になる（マナ・コストの記号、CR 202.1）。E2 の `mana_cost(spell) -> Option<CostReq>` は `requirement(&shape, 0, &[])` で求める。`lower` の関数 `lower_cost(&[ir::CostPart]) -> Result<CostShape, String>` を、後のタスクが代替コスト、追加コスト、キッカー、起動のコストに使う。

- [ ] **Step 1: 落ちるテストを書く**

`cost.rs` の `mod tests`：
- `symbol_options_are_in_the_old_engines_order`：J5 の表のとおり。`{W/U}` → `[Mana(W), Mana(U)]`、`{2/W}` → `[Mana(W), TwoGeneric]`、`{C/W}` → `[Mana(Colorless), Mana(W)]`、`{W/P}` → `[Mana(W), TwoLife]`、`{W/U/P}` → `[Mana(W), Mana(U), TwoLife]`。
- `requirement_counts_x_and_the_chosen_halves`：
  - `{X}{X}{R}` に x = 3 なら、不特定 6、赤 1、ライフ 0。
  - `{R/G}` に `[Mana(G)]` なら緑 1。
  - `{U/P}` に `[TwoLife]` ならマナなし、ライフ 2。
  - `{2/W}` に `[TwoGeneric]` なら不特定 2。
  - `{R/G}` に払い方がなければ何もない。

`procs/costs.rs` の `mod tests`（`e3b()` のプールは Task 4 で作るので、ここではテストだけのカード `Test Hybrid Bolt {R/G}`、`Test Mite {U/P}`、`Test Burn {X}{R}` を `testing.rs` の `TEST_ONLY_YAML` に足して使う）：
- `shape_payable_tries_every_way_to_pay_the_open_symbols`：
  - `{R/G}` は、Forest だけでも Mountain だけでも払え、Island だけでは払えない。
  - `{U/P}` は、青の出どころがなくライフ 2 なら払え（CR 119.4）、ライフ 1 なら払えない。
- `max_x_is_the_largest_x_that_can_be_paid`：
  - `{X}{R}` は、アンタップの Mountain 4 枚なら 3、1 枚なら 0。
  - プールに {R}{R} が浮いていて Mountain 1 枚なら 2。

`card/lower.rs` の `mod tests`：
- `costs_lower_to_parts_in_printed_order`：Test Fetch のコストは `parts == [Tap, PayLife(1), Sacrifice(This)]`、マナなし。Test Signet は `mana == [Generic(1)]`、`parts == [Tap]`。
- `cost_parts_for_e4_name_plan_e4`：忠誠度、カウンターを取り除く、繰り返すマナ、覚える追放のコストは `(plan E4)` で拒否される。
- `moved_refusals_name_plan_e4`：フラッシュバック、ダッシュ、召集、strive、コストの軽減、overload、色の制限のあるマナ、能力を対象にすること、条件「この能力をこのターンに使っていない」は `(plan E4)`（決めたことの1）。
- 既存の `unsupported_ir_names_the_plan_that_brings_it` は、Test Fireball の「X (plan E3b)」を外す（X は通る）。ほかの E3b の行は、それぞれのタスクで外す。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core cost`
Expected: FAIL（コンパイルできない）

- [ ] **Step 3: 部品を作る**

次のものを作る。
- `ManaSym` への解析（`mettle_types::ManaSymbol` から。Snow は今のまま E4）
- `CostPart` への `lower_cost`。ほかの集合の生け贄と「これ」は E3a の `ObjSet` で表す。
- `symbol_options`、`requirement`、`CostShape` の関数
- `can_pay_parts`：E:4010-4091 の部分ごと。ライフは CR 119.4。
- `shape_payable`：C:332-394。開いた記号の決め方を全部試す。`except` は `shape.taps_source()` のとき `source`。
- `max_x`：C:396-422。

E3a の `CostReq::from_cost` は `requirement` に置き換える。決めたことの1の理由の書き換えもここで行う。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS（E3a のテストも変わらず通る）

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: the cost component (mana symbols with X, hybrid and Phyrexian, the other cost parts, payability, max X)"
```

---

### Task 3: 効果の中の支払い（マナ以外のコスト、CF10）

**Files:**
- Create: `crates/mettle-core/src/procs/effect/costs.rs`
- Modify: `crates/mettle-core/src/procs/effect/mod.rs`、`procs/effect/mana.rs`、`procs/effect/hands.rs`、`card/effect.rs`、`card/lower_effect.rs`、`engine.rs`、`procs/cast.rs`、`decision.rs`、`label.rs`、`cr.rs`、`testing.rs`
- Test: 各ファイルの `mod tests`

**Interfaces:**
- Consumes: Task 2 の `CostShape`、`CostPart`、`can_pay_parts`
- Produces:

```rust
// procs/effect/mod.rs
impl EffectTask {
    /// A task that pays `shape` for `payer` (J7): mana first, then the
    /// other parts in printed order. Casting's PayOther, activation and
    /// mana abilities push it.
    pub(crate) fn paying(ctx: EffectCtx, payer: PlayerId, shape: &CostShape) -> EffectTask;
}
// card/effect.rs: Eff::Unless and the IfDoes "pay" action carry a CostShape (not a CostReq).
// decision.rs
pub enum Purpose { /* E3a's */ Tap }   // CR 701.26a, label "Tap"
// engine.rs
pub(crate) struct ManualPayTask {
    pub(crate) spell: ObjectId,
    pub(crate) payer: PlayerId,
    pub(crate) remaining: CostReq,
    /// The total cost of a spell or ability being cast or activated: running
    /// out of steps rewinds it (KD-2). An effect's or a mana ability's
    /// payment never does (decided 10).
    pub(crate) for_cast: bool,
}
```

- [ ] **Step 1: 落ちるテストを書く**

テストだけのカードを `TEST_ONLY_YAML` に足す。
- Test Life Toll（`{1}{U}` Instant）：対象の呪文を、そのコントローラーが 2 点のライフを払わない限り打ち消す。
- Test Bargainer（`{B}` Sorcery）：クリーチャーを1体生け贄に捧げてよい。そうしたら 2 枚引く。
- Test Tithe（`{B}` Sorcery）：1 点のライフと {1} を払い、カードを1枚捨ててもよい。そうしたら 2 枚引く（「支払ったら」の行動の形は `[PayLife(1), {1}, 選んで捨てる 1 枚]`）。
- Test Tapper（`{U}` Sorcery）：自分のアンタップのクリーチャーを1体タップしてもよい。そうしたら 1 枚引く。

`procs/effect/costs.rs` の `mod tests`：
- `an_unless_cost_of_life_is_paid_with_life`：
  - P2 が `Pay` を選ぶと、ライフが 2 減り（`LifeLost`）、呪文は打ち消されない。
  - P2 のライフが 1 なら聞かれず、打ち消される（CR 119.4、118.12a）。
- `a_sacrifice_paid_in_an_effect_asks_which_creature`：Test Bargainer で `Yes` を選ぶと、`ChooseCard{purpose: Sacrifice}` が出る。
  - CR は 701.21a、表示は `Sacrifice Test Wall (P1)`。
  - 選んだら `Sacrificed`、そして 2 枚引く。
  - 候補が1体なら聞かずに生け贄に捧げる（H5）。
- `parts_are_paid_mana_first_then_in_printed_order`：Test Tithe で `Yes` を選ぶと、`PayMana`（{1}）が最初に聞かれる。払った後で `LifeLost` 1、続けて捨てるカードの `ChooseCard{purpose: Discard}`（手札が2枚以上のとき）。
- `tapping_untapped_creatures_asks_with_purpose_tap`：Test Tapper で `Yes` を選ぶと、自分のアンタップのクリーチャーが2体なら `ChooseCard{purpose: Tap}`（701.26a、`Tap Test Wall (P1)`）。選んだものは `Tapped` になり、1 枚引く。
- `an_effect_payment_is_not_for_a_cast`：Test Life Toll の支払いで `Pay manually` を選ぶと、積まれた `ManualPayTask` の `for_cast` は false。呪文の手動の支払いでは true。
- `every_payment_decision_can_be_asked_again`：上の判断のすべてで `check_rerun` が通る。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core effect::costs`
Expected: FAIL

- [ ] **Step 3: 支払いのフレームを作る**

- `Frame::Pay { who, shape, next }`：J7 の `pay_step` を写す。次の部分のフレームを先に積む（KD-3 の形）。
- 選ぶ部分は E3a の選ぶこと（H5、`exact_pick`）を使う。
- `lower_effect`：「〜しない限り」のコストと「支払ったら」の行動を `lower_cost` で一般のコストにする。
- E3a の `ask_payment` の近道を、このフレームに置き換える。抜けた支払う人の扱いは J7 のとおり古いエンジンを写す（決めたことの10）。
- `manual_pay_step` は、`for_cast` のときだけ巻き戻す。ほかで手順が尽きたら `debug_assert!` にする（Q55 の CF10）。
- `Purpose::Tap`、CR の定数 `TAP`（701.26a）、表示を足す。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: effects pay whole costs (life, sacrifice, discard, exile, tap) part by part; a manual payment knows whether it is a cast's"
```

---

### Task 4: 唱える段階（代替コスト、キッカー、追加コスト、ほかのコスト）

**Files:**
- Modify: `crates/mettle-core/src/engine.rs`、`procs/cast.rs`、`procs/costs.rs`、`state/stack.rs`、`card/mod.rs`、`card/lower.rs`、`card/lower_effect.rs`、`procs/effect/refs.rs`（条件「キッカーした」）、`decision.rs`、`label.rs`、`cr.rs`、`hash.rs`、`view.rs`（新しい判断の見せるもの）、`testing.rs`
- Test: 各ファイルの `mod tests`

**Interfaces:**
- Consumes: Task 2、Task 3
- Produces:

```rust
// state/stack.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CastCost { Normal, Alternative(u8) }
impl CastInfo {
    pub fn cost(&self) -> CastCost;
    pub fn kicked(&self) -> bool;
    pub fn x(&self) -> u32;
    pub fn pays(&self) -> &[SymbolPay];
}
// engine.rs
pub(crate) enum CastStage { Modes, Cost, Kicker, X, Symbols, Targets { slot: u8 }, Pay, PayOther, Done }
// procs/cast.rs
impl Game { fn after_modes(&self, t: CastTask) -> CastStage; }
// procs/costs.rs
impl Game {
    pub(crate) fn cost_options(&self, p: PlayerId, card: ObjectId) -> Vec<CastCost>;   // J2
    pub(crate) fn spell_shape(&self, spell: ObjectId, cost: CastCost, kicked: bool) -> Option<CostShape>; // J6
}
// card/mod.rs
pub(crate) struct AltCostDef { pub(crate) cost: CostShape, pub(crate) condition: Option<Cond> }
// SpellDef gains: alternatives: Vec<AltCostDef>, additional: CostShape, kicker: Option<CostShape>
// decision.rs
pub enum DecisionKind { /* … */ ChooseCost { spell: ObjectId, options: Vec<CastCost> } }
pub enum OptionalKind { /* … */ Kicker }
```

`testing.rs`：E3b のプール `e3b()`（決めたことの2）と `def_b(name)`。テストだけのカードは `e3b()` の後ろに並べる（`extra()` の土台を `e3b` にする）。

- [ ] **Step 1: 落ちるテストを書く**

`procs/cast.rs` の `mod tests`（`e3b()` のプール）：
- `will_offers_its_alternative_cost_only_with_another_blue_card`（どの場合もスタックに P2 の Test Bolt がある。対象がなければどのコストも残らない、J2）：
  - P1 が Test Will と Test Insight を手札に持ち、Island 5 枚がアンタップなら、`ChooseCost` の選択肢は `[Pay the mana cost, Pay alternative cost 1]`（CR 601.2b）。
  - Test Insight がなければ聞かずに Normal。
  - Island が 2 枚だけで Test Insight があれば、聞かずに `Alternative(0)`。
  - どちらもなければ、`Cast Test Will` は出ない。
- `will_pays_life_and_exiles_a_blue_card_after_its_target`：
  - スタックに P2 の Test Bolt があるとき、代替コストでは、対象（`Target Test Bolt`）、続けて `LifeLost` 1 と手札の青いカードの追放。手札の青いカードが1枚なら聞かない。
  - 判断の順は ChooseCost、ChooseTarget で、PayMana はない（マナがない）。
- `offering_sacrifices_a_creature_after_paying_mana`：
  - Test Offering は対象がないので、PayMana、`ChooseCard{Sacrifice}`（自分のクリーチャーが2体のとき）の順。
  - 解決で 3 枚引く。
  - 自分のクリーチャーがいなければ唱えられない（`check_action` が `CannotPay`）。
- `kicker_is_asked_only_when_it_can_be_paid`：
  - Test Kicker Bolt は、Mountain 3 枚で `Optional{Kicker}`（`Don't kick`、`Kick`、CR 702.33a）、1 枚では聞かない。
  - `Kick` なら PayMana の計画は {2}{R} を払い、解決で 4 点。
  - `Don't kick` なら 2 点。
- `conceding_while_choosing_the_sacrifice_asks_it_again`：Test Offering の生け贄の選択の間に P3 が投了すると、同じ判断がもう一度出る（`check_rerun`）。P1 が投了すると、呪文はスタックから消える。
- `every_cost_decision_can_be_asked_again`：ChooseCost、Optional{Kicker}、PayOther の選択で `check_rerun` が通る。
- `hash.rs`：版は 4。固定の値を書き直す（決めたことの11）。

`card/lower.rs` の `mod tests`：
- `will_offering_and_kicker_bolt_lower`：3枚が拒否されない。
- Test Kicker Bolt のキッカーは `[Generic(2)]`。
- Test Will の代替コストは `[PayLife(1), ExileFromHand(青)]`。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core cast`
Expected: FAIL

- [ ] **Step 3: 段階を作る**

- J1〜J3、J6、J7 を写す。`cast_refusals` のマナの確かめは、`cost_options` が空でないことに置き換える。
- モードの後の3つの出口は `after_modes` にまとめる（CF11）。
- PayOther は `EffectTask::paying` を積む。
- 条件「キッカーした」を lower して、`CastInfo.kicked` で調べる。
- `view.rs` の `option_objects` に新しい判断を入れる（ChooseCost は何も見せない）。
- 版を 4 にする。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: casting chooses its cost (alternative costs, kicker) and pays additional and other costs after mana"
```

---

### Task 5: 唱える段階（X、混成とファイレクシア、最大 N 個の対象）

**Files:**
- Modify: `crates/mettle-core/src/procs/cast.rs`、`procs/costs.rs`、`procs/targets.rs`、`card/filter.rs`、`card/lower_effect.rs`、`procs/effect/refs.rs`、`procs/resolve.rs`、`decision.rs`、`label.rs`、`cr.rs`、`view.rs`
- Test: 各ファイルの `mod tests`

**Interfaces:**
- Consumes: Task 4
- Produces:

```rust
// decision.rs
pub enum DecisionKind {
    /* … */
    /// Option i is `min + i` (CR 107.3a).
    ChooseNumber { source: ObjectId, min: u32, max: u32 },
    ChooseSymbolPay { spell: ObjectId, symbol: mettle_types::ManaSymbol, options: Vec<SymbolPay> },
}
// card/filter.rs
pub struct TargetSpec { /* … */ pub(crate) up_to: Option<u8> }   // None = exactly one
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/cast.rs` の `mod tests`：
- `fireball_asks_x_before_its_target`：Mountain 4 枚で Test Fireball を唱えると、次の順に聞かれる。
  - `ChooseNumber`。選択肢は `Choose 0` から `Choose 3`（CR 107.3a）。
  - 対象。
  - PayMana。PayMana の計画は {3}{R}。
  - 解決で 3 点。
- `fireball_with_no_spare_mana_asks_for_x_0`：
  - Mountain 1 枚なら `ChooseNumber` の選択肢は `Choose 0` の1つで、聞かれる。
  - 解決でダメージはなく、`DamageDealt` もない。
- `phyrexian_and_hybrid_symbols_are_asked_only_with_a_choice`：
  - Test Probe（`{U/P}`）は、Island とライフ 20 で `ChooseSymbolPay`（`Pay {U/P} with {U}`、`Pay {U/P} with 2 life`、CR 601.2b）。
  - 2 life を選ぶと、PayMana はなく、`LifeLost` 2。
  - Island がなければ聞かずにライフ。
  - Test Flare（`{R/G}`）は、Mountain だけなら聞かず、Mountain と Forest があれば `Pay {R/G} with {R}`、`Pay {R/G} with {G}`。
- `volley_chooses_up_to_two_creatures`：
  - クリーチャー3体で、最初の判断は先頭が `No more targets`（min は 0、J8）、続けて3体。1体を選ぶと、2つ目の判断は先頭が `No more targets`、続けて残りの2体。2体を選ぶと max に届き、3つ目は聞かない。
  - 解決で選んだそれぞれに 1 点。
- `volley_hits_the_creature_that_is_left`：2体を対象にし、1体が解決の前に戦場を離れると、残りの1体にだけ 1 点（CR 608.2b）。
- `volley_can_be_cast_without_a_creature`：
  - クリーチャーがいなければ、対象の判断なしで唱えられる（J8）。
  - 解決して墓地へ行く。CR 608.2b は対象を持つ呪文だけに働く。
- `every_x_and_symbol_decision_can_be_asked_again`：`check_rerun`。

`card/lower_effect.rs` の `mod tests`：
- `x_counts_and_x_mana_lower`：量の X は、「X 枚引く」と「X のマナを加える」の両方で lower される。
- `up_to_zero_is_invalid`：`up_to: 0` は拒否され、計画の名前を持たない（古い support.rs:196-200）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core cast`
Expected: FAIL

- [ ] **Step 3: 段階を作る**

- J4、J5、J8 を写す。
- 対象の段階の「この欄は1つちょうど」を外す（`filter.rs:72`、`cast.rs:177-178` のコメントも直す）。
- 解決の X（`procs/resolve.rs:68`）を `CastInfo.x` にする。
- `option_objects` は ChooseNumber と ChooseSymbolPay で何も見せない。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: X, hybrid and Phyrexian symbols, and up-to-N targets in the casting procedure"
```

---

### Task 6: 起動型能力の定義と行動、分割秒

**Files:**
- Create: `crates/mettle-core/src/procs/activate.rs`
- Modify: `crates/mettle-core/src/card/mod.rs`、`card/lower.rs`、`procs/priority.rs`、`state/turn.rs`、`procs/turn.rs`（ターンの始めに消す）、`decision.rs`、`label.rs`、`view.rs`
- Test: 各ファイルの `mod tests`

**Interfaces:**
- Consumes: Task 2（`CostShape`、`shape_payable`）、Task 5（`TargetSpec.up_to`）
- Produces:

```rust
// card/mod.rs
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivatedDef {
    pub slot: AbilitySlot,
    pub(crate) cost: CostShape,
    pub(crate) targets: Vec<TargetSpec>,
    pub(crate) effect: Eff,
    pub(crate) mode_masks: Vec<u32>,
    pub(crate) sorcery: bool,
    pub(crate) once_per_turn: bool,
    pub(crate) condition: Option<Cond>,
}
// FaceDef gains `activated: Vec<ActivatedDef>`; Keywords gains split second.
// decision.rs
pub enum Action { /* … */ Activate { source: ObjectId, ability: AbilityRef } }
// procs/priority.rs
pub(crate) enum Refusal { /* … */ NotYours, NoSuchAbility, OncePerTurn, ConditionFalse, SplitSecond }
// procs/activate.rs
impl Game {
    pub(crate) fn activate_refusals(&self, p: PlayerId, source: ObjectId, ability: AbilityRef, refusals: &mut Vec<Refusal>);
    pub(crate) fn split_second_on_stack(&self) -> bool;
}
// procs/costs.rs
impl Game {
    /// J6: an activated ability's cost (its activation cost only).
    pub(crate) fn ability_shape(&self, ability: AbilityRef) -> Option<CostShape>;
}
// state/turn.rs: the once-per-turn record
pub(crate) fn mark_activated(&mut self, source: ObjectId, slot: AbilitySlot);
pub(crate) fn activated_this_turn(&self, source: ObjectId, slot: AbilitySlot) -> bool;
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/activate.rs` の `mod tests`（`e3b()`）：
- `totem_lists_its_abilities_by_permanent`：
  - P1 の戦場の並びが Test Totem、Mountain、Mountain で、自分のメイン・フェイズ、スタックは空、手札は空のとき、優先権の行動は `Pass`、`Activate Test Totem ability 1`、`Activate Test Totem ability 2`、続けて Mountain ごとの `Tap Test Mountain for {R}`（J10）。
- `sorcery_speed_and_once_per_turn_limit_activation`：
  - Test Totem の能力 1 は、相手のターンかスタックが空でないときに出ない（`check_action` は `SorceryTiming`、CR 602.5d）。
  - 能力 2 は、このターンに起動したら出ない（`OncePerTurn`、CR 602.5b）。次のターンにまた出る。
- `an_ability_whose_cost_cannot_be_paid_is_not_offered`：Test Totem の能力 1 は、マナが 1 つしかなければ出ない（`CannotPay`）。
- `split_second_leaves_only_mana_abilities`：
  - Test Split Second がスタックにある間、行動は `Pass` と戦場のマナ能力だけ。
  - インスタントを唱えることも、Totem の能力 2 も出ない（`check_action` は `SplitSecond`、CR 702.61a）。
  - 解決した後は元に戻る。
- `check_action_names_why_an_ability_is_refused`：ほかの人のパーマネント（`NotYours`）、ない番号（`NoSuchAbility`）。

`card/lower.rs` の `mod tests`：
- `totem_and_fetch_lower_their_activated_abilities`：Test Totem の能力は2つ（slot `Printed(0)` と `Printed(1)`、ソーサリーと1ターンに1回）。Test Fetch は1つ。
- `activated_abilities_needing_e4_name_plan_e4`：
  - Test Pinger（クリーチャーの {T}）の拒否は `(plan E4)` で、「summoning sickness」を含む。
  - 手札で働く能力、コストの軽減を持つ能力も `(plan E4)`。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core activate`
Expected: FAIL

- [ ] **Step 3: 定義、行動、拒否を作る**

- J9、J10 を写す。
- 「1ターンに1回」の記録はターンの部品に置き、ターンの始めに消す（決めたことの14）。
- `Action::Activate` を選んだ答えは、このタスクでは何もせずに優先権をもう一度聞く（E3a のプールには出ない）。Task 7 で `begin_activate` を呼ぶようにし、そのテストもそこで書く。
- ビューの `option_objects` は、`Activate` の発生源を見せる。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: activated abilities lower and are offered at priority (timing, once per turn, split second)"
```

---

### Task 7: 起動の手続きとスタックの能力

**Files:**
- Modify: `crates/mettle-core/src/procs/activate.rs`、`procs/cast.rs`、`state/stack.rs`、`state/mod.rs`（スタックの不変条件）、`procs/resolve.rs`、`procs/ending.rs`、`procs/priority.rs`、`engine.rs`、`events.rs`、`invariants.rs`、`view.rs`、`procs/effect/mod.rs`（能力の文脈）
- Test: 各ファイルの `mod tests`

**Interfaces:**
- Consumes: Task 4、5、6
- Produces:

```rust
// state/stack.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StackItemKind { Spell, Ability { ability: AbilityRef } }
impl StackItem {
    pub fn kind(&self) -> StackItemKind;
    pub fn is_spell(&self) -> bool;
    pub(crate) fn new_ability(source: ObjectId, controller: PlayerId, ability: AbilityRef, from: ZoneId) -> StackItem;
}
// Stack::item_mut finds the topmost item with that object (decided 6).
// engine.rs
Task::FinishAbility { source: ObjectId, ability: AbilityRef }   // CR 608.2n
// procs/activate.rs
impl Game { pub(crate) fn begin_activate(&mut self, p: PlayerId, source: ObjectId, ability: AbilityRef); }
// events.rs
Event::AbilityActivated { player: PlayerId, source: ObjectId, ability: AbilityRef }   // CR 602.2b
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/activate.rs` の `mod tests`：
- `totem_draws_through_the_stack`：
  - `Activate Test Totem ability 1` を選ぶと、PayMana（{2}）が聞かれる。
  - 払うと `AbilityActivated` が記録され、スタックに能力の項目（`kind == Ability`、発生源は Totem）が載る。
  - 全員がパスすると、1 枚引き、項目は消える。Totem は戦場に残る。
- `fetch_resolves_after_sacrificing_itself`：
  - Test Fetch の起動で、{T}、`LifeLost` 1、`Sacrificed` の順にイベントが出る。
  - Fetch は墓地へ行き、能力はスタックに残る。
  - 解決で、Forest か Island を探す判断が出て、選んだ土地が戦場に出て、切り直す（CR 113.7a）。
- `an_activators_abilities_leave_the_stack_with_them`：P2 の能力がスタックにある間に P2 が投了すると、項目が消える（CR 800.4a）。P1 の呪文は残る。
- `an_activation_whose_target_left_is_rewound`：テストだけのカード Test Rod（`{1}` Artifact、`{1}, {T}: 対象のクリーチャーに 1 点のダメージを与える`）を使う。3人の試合で、クリーチャーは P2 の Test Wall だけ。P1 が Rod を起動し、対象の判断の間に P2 が投了すると、項目を取り除いて巻き戻す（KD-2、CR 733.1）。Rod はアンタップのまま、P1 は優先権を持つ。
- `every_activation_decision_can_be_asked_again`：`check_rerun`。

`state/stack.rs` の `mod tests`：
- `the_activating_item_is_the_topmost_of_its_source`：同じ Totem の能力2つがスタックにあるとき、`item_mut(totem)` は上のもの。

`invariants.rs`：
- 「スタックの領域は呪文の項目と同じものを同じ順に持つ」に変えたうえで、既存の不変条件のテストを通す。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core activate`
Expected: FAIL

- [ ] **Step 3: 手続きを作る**

- J1 の Done、J10 の `begin_activate`、J11 を写す。
- 唱える手続きのタスク（`CastTask.spell` は能力では発生源）を、そのまま起動に使う。起動のときはコストとキッカーを飛ばす（`after_modes`）。
- 巻き戻し（`rewind_cast`）は、能力なら項目を取り除くだけにする。
- 解決は `Resolved` と `DidNotResolve` を呪文と共有する。
- ビューのスタックは、能力の項目を発生源の名前、コントローラー、対象とともに見せる。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: activating abilities through the casting procedure; abilities on the stack resolve and leave with their controller"
```

---

### Task 8: コストや選択を持つマナ能力、Q53

**Files:**
- Modify: `crates/mettle-core/src/card/mod.rs`、`card/lower.rs`、`procs/mana.rs`、`procs/pay.rs`、`procs/priority.rs`、`procs/effect/mana.rs`（`forced_mana`）、`procs/effect/mod.rs`、`engine.rs`、`label.rs`、`cost.rs`（Q53 のテスト）
- Test: 各ファイルの `mod tests`

**Interfaces:**
- Consumes: Task 2、3、6
- Produces:

```rust
// card/mod.rs
pub struct ManaAbilityDef {
    pub slot: AbilitySlot,
    pub bags: SmallVec<[ManaBag; 1]>,
    /// J12: cost exactly {T}, effect only mana and life or damage for its controller.
    pub tap_only: bool,
    pub(crate) cost: CostShape,
    pub(crate) effect: Eff,
}
// engine.rs
Task::SpendMana { player: PlayerId, spend: [u32; 6] }   // a plan's last step (decided 8)
// procs/mana.rs
impl Game {
    /// CR 605.3b: pushes the ability's effect task, costs on top; callers push what follows first.
    pub(crate) fn activate_mana(&mut self, source: ObjectId, ability: AbilityRef, forced: Option<ManaBag>);
}
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/mana.rs` の `mod tests`（`e3b()`）：
- `rock_and_tomb_are_payment_sources_with_two_colorless`：
  - Test Rock と Test Tomb は、計画の出どころになる。
  - Mountain と Rock があれば、Test Blast（{2}{R}）の計画のどれかが Rock と Mountain を起動する。
  - Tomb を使う計画を選ぶと、`ManaAdded` の後で P1 が 2 点のダメージを受ける（`LifeLost`）。
- `petal_is_sacrificed_and_asks_its_color`：
  - 優先権の行動に `Activate Test Petal for mana` がある。
  - 選ぶと、`Tapped`、`Sacrificed`、続けて `ChooseMana`（5つ、`Add {W}` から、CR 106.4）。
  - Petal は計画の出どころにならない（決めたことの7）。
- `confluence_pays_life_and_signet_pays_mana_first`：
  - Test Confluence は `Tapped` と `LifeLost` 1 の後で色を聞く。
  - Test Signet は、入れ子の PayMana（{1}）を最初に聞く。払うと `Tapped`、そして `{W}{U}` が加わる（聞かない）。
- `mana_abilities_with_unpayable_costs_are_not_offered`：
  - ライフを 0 にした状態で、Test Confluence の `ActivateMana` は `check_action` が `CannotPay`（CR 119.4）。
  - ほかにマナがない Test Signet は出ない。
  - タップ状態の Test Rock は出ない。
- `q53_a_payable_cost_can_have_no_plan`：
  - プールに {C} が浮いていて、Test Rock があり、{3} を払うとき、`payable` は真で `enumerate_plans` は空（決めたことの9）。
  - PayMana の選択肢は `Pay manually` だけで、手動の支払いで払える。
  - この例は古いコードを読んで導いたもの。起きなければ、起きる最小の例を探して使い、報告に書く。
- `every_mana_ability_decision_can_be_asked_again`：`check_rerun`。

`card/lower.rs` の `mod tests`：
- `mana_abilities_lower_with_their_costs`：
  - Rock と Tomb は `tap_only` で、袋は `[{C}{C}]`。
  - Petal と Confluence の袋は 5 つで、`tap_only` ではない。
  - Signet は `[{W}{U}]` で、`tap_only` ではない。
- `no_refusal_names_plan_e3b`：合成の YAML のすべてのカードの拒否の理由が、`(plan E4)` で終わるか、計画の名前を持たない。`Plan::E3b` は消える。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core mana`
Expected: FAIL

- [ ] **Step 3: マナ能力を効果のタスクで動かす**

- J12 を写す。
- `mana_sources` を土地以外のパーマネントにも広げる（{T} だけの能力。クリーチャーのマナ能力は E4 のまま）。
- `pay_with_plan` を `Task::SpendMana` と起動のタスクにする（決めたことの8）。呼ぶ側（唱える手続き、効果の支払い、手動の支払い）は、後に動くものを先に積む。
- `forced_mana` を効果の文脈に足す。
- E2 からある土地の `{T}: Add` は、同じ道で動く（`tap_only`、効果は `AddMana`）。
- `Plan::E3b` を消す。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS（E2 と E3a のテストも変わらず通る）

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: mana abilities with costs and choices run as effect tasks; plans pay through tasks; Q53 pinned"
```

---

### Task 9: 照合の道具：E3b のカード、デッキ、写し、説明済みの違い

**Files:**
- Modify: `crates/mettle-parity/src/cards.rs`、`src/decks.rs`、`src/run.rs`、`src/snapshot.rs`、`src/known.rs`、`tests/known.rs`
- Test: 各ファイルの `mod tests`、`crates/mettle-parity/tests/known.rs`

**Interfaces:**
- Consumes: Task 1〜8
- Produces:

```rust
// cards.rs
/// Decided 2: the E3a sets, then the 15 synthetic cards of E3b.
pub fn card_sets_e3b() -> Result<CardSets, String>;
// decks.rs
/// Lands with `land_permille`: the six E2 lands, Test Tomb, Test Confluence, Test Fetch.
pub fn e3b_deck(game_seed: u64, seat: usize, size: usize, land_permille: u64) -> Vec<u32>;
// run.rs
pub enum DeckKind { /* … */ E3b { land_permille: u64 } }
```

- [ ] **Step 1: 落ちるテストを書く**

- `cards.rs`：`e3b_sets_line_up_59_cards`：
  - 新旧のプールに 59 枚あり、DefId 44〜58 が決めたことの2の名前の順。
  - どのカードも `lower` を通る。
  - 印刷の能力の並び（`printed_abilities` の守り）が新旧で一致する。
- `decks.rs`：`e3b_decks_draw_lands_and_spells_from_the_e3b_pool`：
  - 種を変えずに同じデッキになる。
  - 土地は 9 枚の土地からだけ選ぶ。
  - 種 `splitmix64(game_seed ^ (0xDE3B_0000 + seat))`。
- `snapshot.rs`：`new_decisions_snapshot_alike`：新旧の ChooseCost、ChooseNumber、ChooseSymbolPay、Optional{Kicker}、Activate、ActivateMana の写しが、同じ形の状態で等しい。
- `snapshot.rs`：`stack_summaries_name_the_ability`：
  - 能力の項目の `StackSummary.ability` は、両方で同じ番号。
  - 能力の項目の名前は、両方の側で定義の名前にする（古いエンジンは項目の `source_def`、新しいコアは `AbilityRef.card`）。発生源がなくなっても `"?"` にしない。
- `tests/known.rs`：
  - `kd2_covers_a_rewound_activation`：Test Rod の起動の途中で、ただ1人の対象の候補が投了すると、KD-2 として説明される。
  - `kd3_covers_a_mana_abilitys_cost`：Test Signet の入れ子の PayMana の間にほかの人が投了すると、KD-3 として説明される（決めたことの13）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: FAIL

- [ ] **Step 3: 道具を作る**

- E3a の `card_sets_e3`、`e3_deck`、写しの作り方を広げる。
- KD-2 と KD-3 の見分け方は、能力の項目（発生源と能力の番号）とマナ能力の発生源（戦場のパーマネント）を受け入れるように広げる。CR の根拠は変えない。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-parity
git commit -m "mettle-parity: the E3b card sets and decks, snapshots of cost and activation decisions, KD-2 and KD-3 for activations"
```

---

### Task 10: 組 e3b、`mettle dev parity --suite e3b`、出口のゲート、文書

**Files:**
- Modify: `crates/mettle-parity/src/suite.rs`、`crates/mettle-mtg/src/main.rs`
- Modify: `docs/12 Open Questions.md`、`docs/08 Testing/Testing Strategy.md`、`CLAUDE.md`、`docs/00 Home.md`、`docs/09 Roadmap/Roadmap.md`、この計画の frontmatter

**Interfaces:**
- Consumes: Task 9 のすべて
- Produces:

```rust
// suite.rs
/// The E3b gate: E2's 84 rows with E3b decks; seeds splitmix64(0x2026_E3B0 ^ i).
pub fn e3b() -> Vec<Config>;
/// 3 games in each of E2-smoke's four rows, with E3b decks and the same seed formula.
pub fn e3b_smoke() -> Vec<Config>;
```

- [ ] **Step 1: 落ちるテストを書く**

`src/suite.rs` の `mod tests`：
- `e3b_has_the_e2_rows_with_e3b_decks`：84 個の設定で、試合は 3,460。どれも `DeckKind::E3b`。名前と行の値は E2 と同じで、種だけが `splitmix64(0x2026_E3B0 ^ i)`。

`crates/mettle-parity/tests/` の照合のテスト：
- `e3b_smoke_has_no_unexplained_divergence`：`e3b_smoke` の 12 試合で、説明のつかないずれが 0。
- そのうえで、E3b の判断の種類（ChooseCost、ChooseNumber、ChooseSymbolPay、Optional{Kicker}、Activate、能力の解決）が少なくとも1回ずつ出ること。出ないなら、e3b-smoke の1行あたりの試合の数を出るまで増やし、Produces の「3」を書き換える。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity suite`
Expected: FAIL

- [ ] **Step 3: 組と CLI を作る**

`mettle dev parity --suite e3b` と `--suite e3b-smoke` は `card_sets_e3b()` を使う。ほかの組は今のカードのまま。

- [ ] **Step 4: 出口のゲートを回す**

Run（Windows、16 スレッド、バックグラウンドで）：`cargo build --release && ./target/release/mettle dev parity --suite e3b --threads 16`
Expected：
- 3,460 試合で `unexplained: 0`。説明済みの数は KD ごとに報告に出る。
- 説明のつかないずれが出たら、`--only` と `--game` で1つの試合に絞り、superpowers:systematic-debugging で根本の原因を見つけて直す。
- 古いエンジンが CR に反しているなら、known.rs に足す前に、CR の根拠をこの計画の決めたことに書き足す。

Run：`./target/release/mettle dev parity --suite e3 --threads 16`、`--suite e2`、`--suite e1`
Expected: どれも `unexplained: 0`。E3a、E2、E1 の判断の数は変わらない。

Run（WSL）：`CARGO_TARGET_DIR=$HOME/mettle-target cargo test --workspace`
Expected: PASS

Run：`cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`./target/release/mettle dev cr-check`、`py -3 -I tools/vault/check_links.py docs`
Expected: すべて通る（リンクの確かめは出力が空）

- [ ] **Step 5: 文書を直す**

- `docs/12 Open Questions.md`：
  - Q53 を Resolved に移す（決めたことの9）。
  - Q54 に足す：
    - (h) {T} だけでないマナ能力を支払いの途中に起動できないこと（CR 605.3a、601.2g。決めたことの7。解決の途中の「〜しない限り」の支払いを含む）
  - Q55：
    - 終わった項目（`StackSummary.ability`、CF10、CF11、`ask_payment` の近道）を消す。
    - 決めたことの1で E4 に回したものと、決めたことの13の古いエンジンのずれ（それぞれを入れる計画で扱うもの）を足す。
  - Q56：能力の発生源の最後の情報（CR 113.7a、608.2h、決めたことの13）を足す。
- `docs/08 Testing/Testing Strategy.md`：組 e3b と e3b-smoke、KD-2 と KD-3 を起動とマナ能力に広げたこと、Task 1 の監査の作り。
- `CLAUDE.md`、`docs/00 Home.md`、`docs/09 Roadmap/Roadmap.md`：
  - E3b が終わり、次は E4（残りの規則）。
  - `mettle dev parity --suite e3b` のコマンドを足す。
- この計画の frontmatter を `status: complete` にし、Execution notes にゲートの数を書く。

- [ ] **Step 6: Commit**

```bash
git add crates/mettle-parity crates/mettle-mtg docs CLAUDE.md
git commit -m "mettle dev parity: the E3b gate (59 synthetic cards, costs and activation) matches the old engine decision by decision"
```

---

## Execution notes

実行が計画の文から離れた所。R の番号は実行中の裁定。

- R1：Task 2 は、Task 4〜5 が唱えられるようになる前に、X、ハイブリッド、ファイレクシアのシンボルを下げた（lower）。その間、開いたシンボルは何も払わせない（`requirement(shape, 0, &[])`）。Task 9 まで、そういうカードを持つプールも照合の組もなかった。
- R2：`e3b()` のプール全体（決めたことの2の DefId の順）は、Task 4 ではなく Task 8 で作った。`CardPool::from_inputs` は最初の拒否で止まり、15枚のうち11枚は Task 5〜8 で初めて lower できたため。Task 4〜7 は自分のカードを名前で `extra()` に足した。Task 8 からは `extra()` = `e3b()` + テスト専用のカード。
- R3：Task 1 は 99.1 秒で目標に届いた。基準は 132.2 秒（E3a の二分探索。おそらく負荷の下）と 106.9 秒（2026-12-12、直す前）。外して測ると、`audit_view` なしで 21.2 秒、`audit_differential` だけなしで 40.2 秒。
- R4：計画の `an_effect_payment_is_not_for_a_cast` は Test Life Toll を「Pay manually」で使うが、ライフだけのコストにはマナの段がない。テストは効果の支払いに Test Tax を、`for_cast == true` に Test Bolt の唱えを使う。
- R5：`ManualPayTask` に、計画の構造体にない `except: Option<ObjectId>` を足した。古いエンジンの {T}＋マナの除外をまねる（コストに {T}/{Q} があるとき、その発生源をマナの源から外す）。Task 3 が `PINNED_MID_PAYMENT` をバージョン3に付け直し、Task 4 の4への上げが、このブランチの唯一のバージョン変更（決めたことの11）。
- R6：J7 は、抜けた支払う人のライフ支払いは「何もしない」と言う。コードは、古いエンジンの `lose_life`（`in_game` を見ない）と同じく、抜けた人にライフを失わせ、照合は両方を比べる。J7 の言い方が誤りで、抜けたプレイヤーのライフは何にも影響しない（CR 800.4a）。
- R7：Task 4〜8 は、ワークスペースが通るよう、新しい判断の種類に `mettle-parity/src/snapshot.rs` の最小の腕（`Other`）を足し、Task 9 が本物の写しに置き換えた。古いエンジンが続ける KD-2 型の巻き戻しが2つある。
  - 投了のあと、Cost の段に選べるコストが残らない場合。古いエンジンはそこで `debug_assert`（kiln cast.rs:890）し、デバッグのビルドでパニックする。Task 9 の120種の探索では起きず、KD-2 は見分けない。起きたらゲートが報告する。
  - 対象が自分自身だけの呪文の Targets の段（`cost_options` は `this = None` で対象を調べる。古い `slot_ok` と同じ）。KD-2 が説明する（Task 9 の探索で33件）。
  - 呪文の能力のないカードのキッカー（キッカーつきの永続物）は「(plan E4)」で拒む。古いエンジンは対応している。
- R8：X の値の Search/ChosenFrom の数は「a count that varies (plan E4)」で拒む。数は `u8` で、`Qty` にするのは大きな仕事であり、E3b のカードに使うものはない。
- R9：到達できない防御の巻き戻しは Q54 の行にしない。Symbols の段に選択肢がない場合と、X/Symbols で `spell_shape` が `None` を返す場合。`max_x` と `shape_payable` がそこに選択肢を保証し、古いエンジンは選択肢ゼロで戻るか判断する。
- R10：発動の時の制限、条件、別の領域、コストの軽減、コストの開いたシンボル、クリーチャーの {T} のあるマナ能力は「(plan E4)」で拒む。Task 8 より前は、ふつうでないマナ能力すべてを「(plan E3b)」で拒んでいたので、動いていたカードが止まることはない。古いエンジンは最初の4つを動かし、制限は無視した。
- R11、速さ：2026-12-15 に、コントローラが決めたこと16の設定（`--suite e2 --only p3-x100-land400-pass300-keep700-concede0-random --threads 1`）を各 Task のバイナリで測った。T4 104.5 秒、T5 98.4 秒、T6 104.1 秒。最初の「T7 154.5 秒、T8 171.7 秒」は測り方のノイズで（機械が静かでなかった）、静かな機械では T7 は 100.4 秒。本当の退行は Task 8 で、すべての土地の {T} のマナ能力が、優先権の一覧のたびに戦場のマナの源を走査し、108〜113 秒にしていた。コミット 64ea875 が直した（平均 105.7 秒。同じ日の T6 は 105.1 秒。ノイズは約 ±5%）。照合の時間の約85%は E3b より古いコードで、ビューの監査が約70秒、`check_invariants` が約10秒、要約が約8秒。
- R12：古いエンジンの判断の `source` は、自分のコストで自分を生け贄にした永続物（Test Petal の ChooseMana、Test Fetch の探索）を墓地まで追う。ID が領域をまたいで続くため（CR 400.7 に反する）。mettle-core の ID は古くなって消えたと見える。照合は古い側だけを写し、ChooseMana と ChooseCard で墓地の発生源を消えたとして扱う。KD にはしない。KD にすると Petal や Fetch の判断のたびに比べが終わるため。Q56 に書いた。

計画の文からの、そのほかの違い：
- `Refusal::NotYours` は既存の `Refusal::NotYourPermanent`（同じ CR 602.2）。古い `why_not` も両方に同じ理由を返す。
- 分割の第二では、古い `why_not` と同じく、`SplitSecond` を `cast_refusals` の前に置く。
- `up_to_zero_is_invalid` は `up_to_targets_lower_and_up_to_zero_is_invalid` になった。`lower_effect.rs` にはテストのモジュールがないので、下げるテストは `card/lower.rs` にある。
- 「X 点のマナを加える」のために `Eff::AddManaX` を足した。古いエンジンの `dynamic_mana_bags` の写し。
- `StackItemSnapshot.ability: bool` は、Interfaces に載せなかった公開のフィールド。
- テスト専用のカードを足した。Test Hybrid Bolt、Test Mite、Test Burn（Task 2）、Test Rod（Task 7。`crates/mettle-parity/cards/rod.yaml` にも）、Test Triple（Task 8、Q53 用）。
- mettle-parity に、KD-2 の台本のテスト用に `DeckKind::E3bRod`、`card_sets_e3b_with_rod()`、`e3b_rod_deck` を足した。どの組も使わない。
- Task 9 は、Test Signet の入れ子の PayMana の支払う人が投了する場合を調べた。両方のエンジンが {W}{U} を抜けた人のプールに置いて同じように続ける。`the_payer_leaving_a_mana_abilitys_cost_is_no_difference` が固定する。
- 実装者の2回の実行（Task 7 と 9）は、API の使用額の上限で止まり、再開した。
- Task ごとの e3 照合（3,460 試合、8,164,813 判断、説明済み 12、説明のつかないもの 0）を 8693aed、5646d8b、3cfa1c0、f413a6d、d0c7018、98d2e4b、64ea875 で回した。E3a の判断の数は一度も変わっていない。98d2e4b の e2 は 3,460 試合、13,573,681 判断、説明済み 15、説明のつかないもの 0。

Task 10 の変更：
- 組は `suite::e3b()`（E2 の84行、3,460 試合、種 `splitmix64(0x2026_E3B0 ^ i)`）と `suite::e3b_smoke()`。計画の「各行3試合」では、ChooseCost が出なかった（3試合で0、10試合でも0、30試合で1回）。ChooseNumber、ChooseSymbolPay、Optional、ChooseCard は10試合までに出る。そのため `e3b_smoke` は E2-smoke の4行を各30試合（計120試合）にした。Activate と能力の解決は Priority の判断で、`tags()` は見分けないため、`GameReport` に出力のバイトに入らない2つの数（`activations`：Priority で「Activate …」の選択肢を選んだ回数、`ability_resolutions`：能力の項目がスタックから1つ減った回数）を足し、テストは両方が1以上であることを確かめる。
- CLI は `--suite e3b` と `--suite e3b-smoke`（`card_sets_e3b()`）。

ゲート（Task 10 Step 4。Windows、リリースのビルド、`--threads 16`。1つずつ回した）：
- `--suite e3b`：3,460 試合、5,168,439 の判断、説明のつかないずれ 0（223.9 秒）。説明済みは 8 試合で、すべて KD-1。KD-2、KD-3、KD-4 は 0。
- `--suite e3`：3,460 試合、8,164,813 の判断（E3a のときと同じ）、説明済み 12（KD-1 が 10、KD-2 が 1、KD-3 が 0、KD-4 が 1）、説明のつかないずれ 0（406.1 秒）。
- `--suite e2`：3,460 試合、13,573,681 の判断（変わらない）、説明済み 15（すべて KD-1）、説明のつかないずれ 0（920.8 秒）。
- `--suite e1`：3,740 試合、16,730,467 の判断（E3a の計画の数と同じ）、説明済み 8（すべて KD-1）、説明のつかないずれ 0（1,108.5 秒）。
- 説明のつかないずれは出なかったので、コードの修正も known.rs への追加もなかった。
- そのほかの確認：WSL の `cargo test --workspace` は通った。`cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`mettle dev cr-check`（3,615 の引用がすべて正しい）、`tools/vault/check_links.py docs`（出力なし）も通った。
