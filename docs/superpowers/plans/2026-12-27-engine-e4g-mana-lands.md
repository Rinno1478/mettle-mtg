---
type: plan
status: complete
tags: [engine, fork]
updated: 2026-12-28
---

# エンジンのコアの作り直し E4g「検証済みのデッキのマナと土地」 実装計画

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `mettle-core` に、4つの検証済みのデッキのマナと土地の仕組みを入れる。15 枚のカードが受け付けられ、古いエンジンと判断ごとに一致する。
- 戦場の外で働く能力と、その能力のコストの軽減（Boseiju, Who Endures、Otawara, Soaring City、Elvish Spirit Guide。CR 113.6b、602.2a）
- 条件と時期の制限を持つマナ能力（Mox Opal、Lion's Eye Diamond。CR 602.5、602.5e）
- 使い道の制限を持つマナ（Delighted Halfling。CR 106.6）
- 開始時の手札の行動と、条件で変わるマナ能力（Gemstone Caverns。CR 103.6）
- 変わるマナの形：相手の土地が出せる色、回数、刻印したカードの色、〜の中の色、数（Exotic Orchard、Fellwar Stone、Gaea's Cradle、Chrome Mox、Mox Amber、Carpet of Flowers。CR 106.7、607.2a）
- タップ状態になったときの誘発（City of Brass。CR 603.2e）と、「これがタップ状態なら」（Mana Vault。CR 603.4）

照合は2つの材料で行う。
- 合成のカード：E4f の 142 枚に、E4g の仕組みを持つ作り物のカード 14 枚を加えた 156 枚。
- 実在のカード：E4f の実在の組と同じ作り方で、受け付けるカードが 113 枚から 128 枚に増える見込み。

**Architecture:**
- **変わるマナは1つの関数で求める**（S5）。
  - E4f の固有色のマナ（`Eff::AddManaIdentity`）を、新しい `Eff::AddManaDynamic { spec: DynMana }` にまとめる。
  - 起動の表示、支払いの計画、解決は、どれも `Game::dynamic_bags` を通す。
  - `mana_ability_bags` には発生源を渡す（刻印、運、回数が発生源を読む）。
- **手札で働く能力は、戦場の能力と同じ手続きを通す**（S1）。
  - 定義に働く領域を足す。優先権の行動、起動できるかの判定、支払いだけが領域を見る。
  - 起動の手続き、スタックの能力、解決は今のまま使う。
- **使い道の制限を持つマナは、プールの中の印にする**（S7）。
  - プールの数はそのままにして、制限のある1マナごとに印を持つ。
  - 呪文を払えるかと支払いの計画は、その呪文に使えるプールの見え方を通す。
- **開始時の手札の行動は、マリガンの後の新しい task にする**（S8）。
  - 試合のカードに開始時の手札の行動を持つカードがあるときだけ積む。だから E4f までの組の試合は変わらない。
- **照合は古いエンジンの順を写す**（設計 §4.2 の B1）。CR に反し、照合で見えるものは KD-26 以降にする（決めたことの 13）。

**Tech Stack:** Rust 1.99.1 のワークスペース。
- mettle-core の依存は変えない（serde、smallvec、thiserror、rand_chacha 0.10、rand_core 0.10、mettle-types、mettle-cards）。
- mettle-parity の依存も変えない。

**Spec:** `docs/superpowers/specs/2026-12-09-engine-core-design.md` の §5.10 の 4（残りの規則を、合成の IR カードと検証済みのデッキで一致させる）。次の節に従う。
- §5.9 の「比べるときのカードデータ」：DB と `cards/defs` を固定し、ゲートの数を DB の版とともに書く。
- §5.2 の部品の表と寿命の決まり：プールの印は `PlayerState` の部品が持ち、外からは部品の関数で変える。
- §6 の 5：二重の実装をしない。変わるマナの計算、払えるかの判定、プールの見え方は1つずつにする。

関係する計画は次のとおり。
- E4f の計画 `docs/superpowers/plans/2026-12-25-engine-e4f-commander-real-cards.md`：決めたことの 1 が E4g の範囲を決めた。決めたこと、S1〜S9、「E4f で入れないもの」、Execution notes は引き続き有効。
- E4e（P1〜P13）、E4d（N1〜N17）、E4c（M1〜M14）、E4b（L1〜L14）、E4a（K1〜K11）、E3b（J1〜J13）、E3a（H1〜H16）、E2（G1〜G12）の計画。

E4g に回った課題は `docs/12 Open Questions.md` の Q55 の「E4g」の項目にある（決めたことの 1 で振り分ける）。

## Global Constraints

- ADR-0004：判断の状態機械。
  - エンジンは合法な選択肢だけを出し、CR がプレイヤーに与える選択を黙って自動で決めない。断る選択肢は 0 番（設計 §3、§5.5）。
  - 選択肢が1つの判断と、聞かない判断は、古いエンジンと同じにする。たとえば次のとおり。
    - 変わるマナは、結果が 0 なら何も加えず、1つなら聞かずに加え、2つ以上なら `ChooseMana` で聞く（S5）。
    - 刻印のカードが1枚だけなら、聞かずに選ぶ。`May` はカードがなくても聞く（S11）。
    - 開始時の手札の行動は、候補がないプレイヤーには聞かない（S8）。
    - Mana Vault の形の「{4} を払ってもよい」は、払えないなら聞かない（S10）。
  - 判断の CR の文字列は、古いエンジンと同じにする（照合が写しの `cr` を比べる）。`103.6`、`106.4`、`601.2c`、`601.2h`、`608.2d`。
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
- 公開する API は、この計画の Interfaces に `pub` と書いたものと、E1〜E4f のものだけ（設計 §5.8）。
  - 状態の部品の項目は非公開にし、部品の外からは部品の `pub(crate)` の関数でしか変えない（設計 §5.2）。
  - 状態のハッシュは derive で取る。
- `Game` は `Send + Sync` のまま（`SharedView` が `Arc<Game>` を持ち、テストが確かめている）。
- 実行中に文字列を比べない（設計 §5.3）。
- 二重の実装をしない（設計 §6 の 5）。
  - 特性を読むのは `Game::chars` だけ。
  - マナ能力の結果を求めるのは `Game::mana_ability_bags` と `Game::dynamic_bags` だけ。表示、支払いの計画、解決、相手の土地の色が、どれもそれを通す。
  - 起動できるかの判定は、戦場の能力と手札の能力で1つずつ（`activate_refusals` と `mana_refusal`）。領域の判定だけを広げる。
  - 能力の総コストを作るのは `ability_shape` の1つ。コストの軽減もそこで引く（S2）。
  - 払えるかの判定と支払いのプールは、`usable_pool` の1つを通す（S7）。
  - 打ち消されないかの判定は1つ。今の「打ち消されない」の常在型能力（`RuleStatic::CantBeCountered`）と、制限のあるマナの印を、同じ所で読む。
- カードの書き方（IR、`cards/defs` の YAML、シナリオの形）は変えない。
  - mettle-core のテストは合成のカードだけを使う。E4g の作り物のカードは、新しいファイル `tests/fixtures/synthetic-mana-cards.yaml` に置く（決めたことの 2）。
  - 実在のカードの名前は、コードとテストで参照してよい（`docs/06 Card Data/Legal & Licensing.md`）。Oracle の文章は書かない。KD の再現テストは、作り物のカードで書く。
  - mettle-parity の実在のカードの組は、手元のカード DB（`METTLE_CARD_DB`、なければ `data/cache/current`）だけを読む。DB はコミットしない。DB がないときの振る舞いは E4f のまま（テストは `skipping: no card DB` で通り、CLI は終了コード 2）。
  - WotC、Scryfall、MTGJSON の内容はコミットしない。
- 古いエンジンの振る舞いのうち、CR に反し、照合で見えるものはまねない。
  - `crates/mettle-parity/src/known.rs` に、CR の根拠と再現するテストとともに載せる（設計 §5.9）。
  - 番号は KD-26 から。起こりうるものは決めたことの 13 に挙げる。ゲートで見つかったら、Task 8 の手順で足す。
  - 照合で見えない違いは、決めたことの 13 に書き、Q54 か Q55 に、それが見えるようになる計画とともに記録する（Task 8）。
- Accepted の ADR と矛盾させない。
  - vault の文書は frontmatter（`type`、`status`、`tags`、`updated`）と `[[リンク]]` を守る。
  - 見つけたことは `docs/12 Open Questions.md` に書く。
- `lower` の拒否の理由は `(plan E4)` のままにする（E4f の決めたことの 1）。
- 速さ：E4g の終わりで、e2 の遅い設定（`p3-x100-land400-pass300-keep700-concede0-random`、`--threads 1`）が、同じ機械で測った E3b の終わりの木（64ea875）より 10% を超えて遅くならないこと（Task 8）。
- ブランチ `feat/engine-e4g` を `main` から切り、タスクごとにコミットする。
  - push と PR は、ユーザーが頼んだときだけ行う。
  - コミットメッセージの最後に `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` を付ける。

## Review Focus

- **相手の Gemstone Caverns と Exotic Orchard。** P2 が、運カウンターのない Test Caverns（普通にプレイした土地）だけをコントロールしている。P1 が Test Orchard を起動する。
  - 期待：Test Caverns が今出せるのは {C} だけなので、色はない（CR 106.7）。表示は `Tap Test Orchard for mana`、何も加えず、支払いの源にもならない。運カウンターを置くと5色になる。古いエンジンは両方の分かれ道を数えて5色にする（S6 の 3。決めたことの 13 の KD 候補）。
  - テスト：Task 1 の `orchard_reads_a_conditional_land_as_it_would_resolve_now`。
- **制限のあるマナと、伝説でない呪文と能力。** P1 のプールに Test Burrower の {G}（伝説の呪文だけ、打ち消されない）が1つあり、Test Forest が1つアンタップ状態である。
  - 期待：
    - Test Bear（{1}{G}）は唱えられない。Test Commander（伝説、{1}{G}）は唱えられる。
    - 起動型能力のコストと、効果の支払いには使えない。
    - 伝説の呪文に払うと、制限のあるマナを先に使い、その呪文は打ち消されない（Test Counterspell は何もしない。CR 101.2）。
    - ステップの終わりに、プールとともに消える。要約のプールの数には入る。
  - テスト：Task 3 の `restricted_mana_pays_only_for_legendary_spells`、`restricted_mana_is_spent_first_and_makes_the_spell_uncounterable`。
- **支払いでタップした City of Brass。** P1 が Test Ogre を唱え、支払いの計画で Test Brass をタップする。
  - 期待：Test Brass の誘発は、呪文を唱え終えた後に、呪文の上に積まれる（CR 603.3、117.5）。優先権で起動したときは、マナと色の選択が終わってから、優先権が戻る前に積まれる。タップ状態で戦場に出たときは誘発しない（CR 603.2e）。
  - テスト：Task 5 の `brass_tapped_to_pay_triggers_above_the_spell`、`brass_tapped_at_priority_triggers_before_priority_returns`、`brass_entering_tapped_does_not_trigger`。
- **開始のプレイヤーと Gemstone Caverns。** 3人の試合で P2 が開始のプレイヤーで、P2、P3、P1 が Test Caverns を手札に持ち、P3 は2枚持つ。
  - 期待：P2 には聞かない（開始のプレイヤーでないことが条件）。P3、P1 の順に聞く（CR 103.6）。P3 には、1枚目を使った後にもう一度聞く。マリガンでライブラリーの一番下に置いた Test Caverns は候補にならない。
  - テスト：Task 4 の `pregame_runs_after_all_mulligans_in_turn_order`、`the_starting_player_cant_use_caverns`、`two_caverns_are_offered_one_after_another`。
- **「起動できない」と手札の能力。** P2 の Test Abolisher（P2 のターンに、相手はアーティファクト、クリーチャー、エンチャントの能力を起動できない）があり、P2 のターンに P1 が優先権を持つ。P1 の手札に Test Spirit Guide（クリーチャー・カード）がある。
  - 期待：`Activate Test Spirit Guide for {G}` が出る（CR 109.2：「クリーチャー」は戦場のパーマネント）。戦場のアーティファクトの能力は出ない。古いエンジンは手札のカードも止める（Q55 の M10。決めたことの 13 の KD 候補）。分割秒の呪文がスタックにあるときは、どちらのエンジンでも出ない（E4i）。
  - テスト：Task 2 の `a_hand_ability_is_not_stopped_by_cant_activate`、`spirit_guide_is_not_offered_under_split_second`。

---

## 決めたこと（設計がこの段階について決めていないこと）

1. **E4g の範囲。**
   - 入れるもの：Goal の 15 枚の仕組み。カードごとの、今の mettle-core の拒否は次のとおり（2026-12-27 に読んだもの）。

     | カード | 今の拒否 |
     | --- | --- |
     | Boseiju, Who Endures、Otawara, Soaring City | ability 1：戦場の外で働く能力、コストの軽減、コストの `this` の絞り込み |
     | Elvish Spirit Guide | ability 0：戦場の外で働くマナ能力、コストの `this` の絞り込み |
     | Mox Opal | ability 0：条件を持つマナ能力 |
     | Lion's Eye Diamond | ability 0：起動の時期の制限を持つマナ能力 |
     | Delighted Halfling | ability 1：使い道の制限を持つマナ |
     | Gemstone Caverns | ability 0：開始時の手札の行動。ability 1：ちょうど1回でないマナ（`If` の中のマナを数えない） |
     | Exotic Orchard、Fellwar Stone | ability 0：相手の土地の色のマナ |
     | Gaea's Cradle | ability 0：回数のマナ |
     | Chrome Mox | ability 1：刻印したものの色のマナ（刻印の誘発は今も変換できる） |
     | Mox Amber | ability 0：〜の中の色のマナ |
     | Carpet of Flowers | ability 0：「〜の数」の量 |
     | City of Brass | ability 0：タップ状態になったときの誘発 |
     | Mana Vault | ability 2：「これがタップ状態なら」の条件 |

   - E4g の終わりで受け付ける実在のカードは、159 枚のうち 128 枚の見込み（113 枚に 15 枚を足す）。受け付けた数は Task 7 で測り、Execution notes に書く。
   - 入れないもの：
     - E4h、E4i の仕組み（E4f の決めたことの 1）。
     - 分割秒の下での手札のマナ能力（CR 702.61b）は E4i のまま（Angel's Grace と Elvish Spirit Guide が会うとき）。古いエンジンも出さないので、E4g は出さない。
     - Q55 の `ManaRepeated`（E3b の決めたことの 1 で E4g としたもの）は E5 へ移す。15 枚のどれも、起動型能力のコストに繰り返すマナを持たない（累加アップキープと効果の支払いは、もう受け付けている）。
     - 呪文のコストの軽減、ほかの領域（墓地、追放）で働く能力、`once_per_turn` と「ソーサリーとしてだけ」のマナ能力は、拒否のまま（E5）。
2. **E4g の合成のカードは 14 枚。** 新しいファイル `tests/fixtures/synthetic-mana-cards.yaml` に、`parse_synthetic` の形で、下の順に置く。新しいプールの DefId は 0〜141 が E4f の 142 枚（同じ順）、142〜155 がこの 14 枚、156 以降がトークンの定義（E4f と同じ作り方）。
   - 名前は作り物。能力の IR は、表の実在のカードの `cards/defs` の YAML をそのまま写す（Oracle の文章は書かない）。コスト、型、P/T は表のとおり。
   - それぞれのカードは、その仕組みを入れる課題でファイルに足す。ファイルにあるカードは、いつも mettle-core と古いエンジンの両方が受け付ける。

     | DefId | 名前 | コスト | 型 | P/T | IR の元 | 課題 |
     | --- | --- | --- | --- | --- | --- | --- |
     | 142 | Test Orchard | — | Land | — | `exotic-orchard.yaml` | 1 |
     | 143 | Test Cradle | — | Legendary Land | — | `gaea-s-cradle.yaml` | 1 |
     | 144 | Test Chrome | `{0}` | Artifact | — | `chrome-mox.yaml` | 1 |
     | 145 | Test Amber | `{0}` | Legendary Artifact | — | `mox-amber.yaml` | 1 |
     | 146 | Test Carpet | `{G}` | Enchantment | — | `carpet-of-flowers.yaml` | 1 |
     | 147 | Test Channel Grove | — | Legendary Land | — | `boseiju-who-endures.yaml` | 2 |
     | 148 | Test Channel Shoal | — | Legendary Land | — | `otawara-soaring-city.yaml` | 2 |
     | 149 | Test Spirit Guide | `{2}{G}` | Creature — Elf Spirit | 2/2 | `elvish-spirit-guide.yaml` | 2 |
     | 150 | Test Metal Mox | `{0}` | Legendary Artifact | — | `mox-opal.yaml` | 2 |
     | 151 | Test Lens | `{0}` | Artifact | — | `lions-eye-diamond.yaml` | 2 |
     | 152 | Test Burrower | `{G}` | Creature — Halfling Citizen | 1/2 | `delighted-halfling.yaml` | 3 |
     | 153 | Test Caverns | — | Legendary Land | — | `gemstone-caverns.yaml` | 4 |
     | 154 | Test Brass | — | Land | — | `city-of-brass.yaml` | 5 |
     | 155 | Test Strongbox | `{1}` | Artifact | — | `mana-vault.yaml` | 5 |

   - Fellwar Stone の形は足さない（Test Orchard と同じ仕組みで、実在の組が確かめる）。
   - E4f までの組（`e3`〜`e4f`）は今のカードのまま変えない。
3. **手札で働く能力**（S1）。
   - 起動型能力とマナ能力に、働く領域（`AbilityZone::Battlefield` か `AbilityZone::Hand`）を持たせる（CR 113.6b）。墓地と追放は拒否のまま。
   - 優先権の行動：手札の各カードの `PlayLand` か `Cast` のすぐ後に、そのカードの手札で働くマナ能力（定義の順）、次にほかの手札で働く起動型能力（定義の順）を足す。統率領域と追放のカードには足さない。分割秒の呪文がスタックにあるときは出さない（古いエンジンと同じ。CR 702.61b は E4i）。
   - 起動できるか：手札で働く能力は、源が自分の手札にあるとき。戦場で働く能力は今のまま。召喚酔いは {T} を含むときだけ見る（手札の能力にはない）。
   - 「起動できない」（`activation_blocker`）は、戦場のパーマネントの能力だけを止める（CR 109.2。E4c の決めたことの 12）。古いエンジンは手札のカードも止める（S1 の 3。KD 候補）。
   - 支払いの源：手札のマナ能力は `tap_only` でないので、支払いの計画と手で払う段には出ない（古いエンジンと同じ。CR 605.3a のマナを先に浮かせることと同じ結果。E3b の J12）。
   - コストの「このカード」：コストの `discard` と `exile_from_hand` の絞り込みに `this` を受け付ける。払えるかの判定と支払いの候補は、古いエンジンの式 `(filter.this || id != source) && 絞り込みに合う` にする。だから呪文が自身を捨てられないことは変わらない。
   - 起動した能力は、源のカードが捨てられた後も、スタックの項目と `AbilityActivated` が手札の時の ID を持つ（S1 の 5）。解決はプールの `AbilityRef` で能力を引く（今のまま）。
   - 手札から起動するときにカードを公開しない（CR 602.2a）。古いエンジンと同じで、照合では見えない（Q55）。
4. **起動型能力のコストの軽減**（S2）。
   - `ActivatedDef` に、軽減する量 `reduction: Option<Qty>` を持たせる。
   - `ability_shape` が、源と能力のコントローラーの文脈でその量を求め、不特定マナのシンボルを左から引く。0 より下げず、0 になった `Generic(0)` は除く。色のシンボルと X は引かない（Q55 の E3b の項目のまま）。
   - 起動の段ごとに求め直す（古いエンジンと同じ。CR 601.2f の「確定」ではない。支払いの途中で数を変えられるのは `tap_only` のマナ能力だけなので、照合では見えない。Q55）。
   - 能力の総コストの増加と、常在型能力による能力の軽減（Power Artifact の形）は、E4g のカードにないので入れない。
5. **条件と時期の制限を持つマナ能力**（S3）。
   - `ManaAbilityDef` に `condition: Option<Cond>` を持たせる（CR 602.5、602.1b）。優先権の起動、支払いの源、呪文を払えるかの判定で確かめる。起動の後と解決では確かめない（マナ能力はすぐに解決する。CR 605.3b）。
   - 「インスタントとしてだけ」（`Timing::Instant`）のマナ能力を受け付け、何も確かめない（CR 602.5e）。`tap_only` でないので、優先権でしか起動されない（古いエンジンと同じ。S3 の 3）。分割秒の下では、戦場のほかのマナ能力と同じく出す（CR 702.61b）。
   - マナ能力のコストで源が領域を移ったら、マナとその選択の源は移った先のオブジェクトにする（古いエンジンの `follow_source`。S4）。Lion's Eye Diamond の `ChooseMana` の源は墓地の Diamond で、照合が比べる。
6. **変わるマナ**（S5、S6）。
   - `Eff::AddManaDynamic { to, spec }` に、`DynMana` の5つの形を持たせる。E4f の `Eff::AddManaIdentity` はこれにまとめる（`DynMana::CommanderIdentity`）。
   - 条件で分かれるマナ能力（`If` の両方の分かれ道がマナを加える。Gemstone Caverns）も「変わる」ものとして受け付ける。`mana_steps`、`mana_outcomes`、`choice_free` が `If` の中を見る。
   - 変わるマナ能力の `bags` は空にし、結果は `mana_ability_bags(m, source, p)` が今の状態で求める。`If` は今の条件で選び、`Seq` は平らにする。並べて重なりを除く（`[W,U,B,R,G,C]` の辞書順の昇順。だから5色は G、R、B、U、W の順になる。E4f の S7 と同じ）。
   - 解決で求めるときは、`dynamic_bags` の WUBRG の順。0 なら何も加えず、1つなら聞かずに加え、2つ以上なら `ChooseMana`（CR `106.4`）。支払いの計画が決めた袋は、そのまま加える（`forced`）。
   - 起動の表示は、今の結果がちょうど1つなら `Tap <name> for {X}`、そうでなければ `Tap <name> for mana`。結果が 0 でも優先権では起動を出す。支払いの源からは外す（S5 の 4）。
   - 形ごとの結果：
     - `OpponentLandColors`（CR 106.7）：p の相手で試合に残っている者がコントロールする、戦場の（フェイズ・インしている）土地の、今のマナ能力すべてについて、`mana_ability_bags(m, land, その土地のコントローラー)` の色の和。タップ状態の土地も数え、コストは見ない。`OpponentLandColors` を持つ能力は飛ばす（互いに定めない。古いエンジンと同じ）。無色は数えない。各色を1つずつの袋にする。
       - **古いエンジンとの違い**：古いエンジンは、変わるマナ能力の効果の中のすべての `AddMana` を、`If` の分かれ道によらず数える（S6 の 3）。mettle-core は今の条件で選ぶ（CR 106.7 の「今解決したら加えるマナ」）。KD 候補（決めたことの 13）。
     - `Times { per, times }`：`per` に今の `times` を掛けた1つの袋。0 なら袋はない。255 で止める（古いエンジンの `u8::try_from(..).unwrap_or(255)` と掛け算の飽和）。
     - `ColorOf(r)`：`r` のオブジェクトの今の色の和（刻印は E4e の覚えた追放の表を読む。CR 607.2a）。カードが追放を離れたら、色はない。
     - `ColorsAmong(filter)`：戦場の（フェイズ・インしている）オブジェクトで、能力のコントローラーにとって `filter` に合うものの今の色の和。
     - `CommanderIdentity`：E4f のまま。
   - 「〜の数」の量 `Qty::CountOf { filter, controller }`：`controller` のプレイヤー（なければ 0）がコントロールする、戦場の（フェイズ・インしている）オブジェクトで、`filter` に合うもの（`filter` のコントローラーは問わない）の数（S11）。
7. **使い道の制限を持つマナ**（S7）。
   - `ManaAbilityDef` に `restriction: Option<ManaRestriction>` を持たせる（使える呪文の絞り込みと、払った呪文が打ち消されないか。CR 106.6）。制限を持つマナ能力は `tap_only` でない。
   - マナを加えるとき、プールの数を増やし、その1マナごとに `RestrictedMana { mana, ability, uncounterable }` をプレイヤーの印の列に足す。
   - プールの見え方 `usable_pool(p, spell)`：プールから、`spell` に使えない印の数を引いたもの。使えるのは、`spell` があり、その呪文（唱えられるかの判定では手札か統率領域のカード）が、印の能力の絞り込みに、印のプレイヤーを「あなた」として合うとき。起動型能力のコストと効果の支払いは `spell` を持たない。
   - 唱えられるかの判定、支払いの計画、手で払う段は、`usable_pool` を通す。
   - 使うとき：その呪文に使える印のある同じ種類のマナを、印の列の順に先に使う（古いエンジンの選び方。CR 106.6 と 601.2h ではプレイヤーが選ぶ。照合では見えない。乗り換えで直す課題として Q55 に書く）。打ち消されない印を1つでも使ったら、その呪文のスタックの項目に印を付ける。
   - 印のある呪文は打ち消されない（CR 101.2）。打ち消す効果は何もせず、呪文はスタックに残る。
   - 印の列はプールとともに消える（ステップの終わり、ターンを終える効果、ゲームを去るプレイヤー）。
   - ループの短縮の回数の上限は、印のあるマナを使える数から除く（古いエンジンの loops.rs:285-298）。
   - 不変条件：各種類の印の数は、その種類のプールの数を超えない（古いエンジンの不変条件 10）。
   - 照合の要約のプールの数は、印のあるマナも数える（古いエンジンと同じ）。
8. **開始時の手札の行動**（S8）。
   - 定義に `OpeningHandDef { slot, not_starting_player, effect }` を持たせる（CR 103.6）。
   - 試合のカードに開始時の手札の行動を持つものがあるとき、`Game::new` が `Task::BeginTurn` と `Task::MulliganRound` の間に `Task::Pregame` を積む。だからマリガンがすべて終わってから、最初のターンの前に動く。
   - 開始のプレイヤーから、ターンの順に、1人ずつ。
     - 候補：手札のカードで、開始時の手札の行動を持つもの（手札の順）。開始のプレイヤーには、`not_starting_player` のものを除く。
     - 候補がないか、ゲームを去ったプレイヤーは、聞かずに次へ。
     - 判断：`ChooseCard { source: 候補の最初, purpose: BeginOnBattlefield, cards: [None, Some(c), …] }`、CR `103.6`。表示は `Stop` と `Begin the game with <name>`。
     - `None` なら次のプレイヤーへ。カードなら、同じプレイヤーの `Pregame` を積み直し、その上でカードの効果を `EffectTask` で行う（何枚でも、好きな順に）。
   - 効果（Gemstone Caverns）：
     - 戦場に置く：移動の流れ（`place`）を通し、出るときの置換を受ける。土地のプレイではない（`LandPlayed` はなく、プレイした土地の数は変わらない）。「これ」は戦場のパーマネントを指す。
     - 運カウンターを置く：出た後に置く（`CountersPut`）。CR 122.6 と 103.6a では出るに際して置かれるが、古いエンジンと同じにする。照合で見えるのは、出ることで誘発しカウンターを読む能力があるときだけで、E4g の組にはない（Q55）。
     - 手札のカードを1枚追放する：候補が 0 なら何もせず、1 なら聞かず、2 以上なら `ChooseCard { purpose: Exile }`（CR `608.2d`、`Stop` なし）。
   - そのとき誘発したものは、最初のターンの最初の優先権の前に積まれる（今の誘発の仕組みのまま）。
9. **タップ状態になったときの誘発**（S9）。
   - `TriggerWhen::BecomesTapped(Filter)` を足し、`this` の絞り込みだけを受け付ける（ほかは拒否のまま。E5）。
   - `Event::Tapped { object }` が源のときに誘発する。`Tapped` は、アンタップ状態のパーマネントをタップする所でだけ記録する（今の2か所：コストの {T} と「アンタップ状態の〜をタップする」コスト（`procs/effect/costs.rs`）、攻撃の宣言（`procs/combat/attack.rs`））。タップ状態で戦場に出ることは誘発しない（CR 603.2e、110.5b）。
   - マナ能力ではないので、次に優先権が来るときに積む（CR 117.5、603.3）。支払いの途中でタップされたら、呪文を唱え終えた後で、呪文の上に積まれる。
10. **「これがタップ状態なら」**（S10）。
    - `Cond::ThisTapped`：源が戦場にあれば、そのタップ状態（フェイズ・アウトしていても読む。古いエンジンと同じ）。源が戦場を離れていれば、最後の情報のタップ状態（CR 608.2h）。そのため `Known` に `tapped` を足す。
    - **古いエンジンとの違い**：古いエンジンは、源が離れたら偽にする（S10 の 4）。KD 候補（決めたことの 13）。
    - 常在型能力の条件としての `this_tapped` は拒否のまま。
11. **CR 903.9b の、聞かずに行った移動の数**（Q55 の E4f の項目）。
    - `Commanders` に `unasked: u32` を持たせる。移動の流れが統率者の行き先を決める所で、統率者がオーナーの手札かライブラリーへ移り、`choice_needed` が真で答えがないとき 1 増やす（古いエンジンの `commander_destination` の `unasked`）。
    - 古いエンジンも聞かない移動（E4f の決めたことの 7：手札からライブラリーの一番上への直の移動）は、その所を通らないので数えない。
    - 不変条件：`unasked` は 0（古いエンジンの不変条件 9 の残りの半分）。ハッシュに入れる（合法な試合ではいつも 0）。
    - E4g の新しい移動の道（Otawara の形が手札に戻す）は、E4f の `Frame::Place` を通り、聞く。
12. **照合の組**（Task 6、7）。
    - 合成：`e4g` は E2 の 84 行で、E4g のデッキと E4f の統率者（`e4f_commanders` をそのまま使う）。
    - 実在：E4f の `real_cards` は、mettle-core が受け付けるカードを実行時に求める。だから E4g の後は `e4f-real` の組のプールも変わる（E4f の決めたことの 12 の「組は本物のデッキに近づく」）。
      - `e4f-real` は行と種を変えず、数を測り直す（Task 8 のゲートで、E4f の終わりの数と違ってよい）。
      - 新しい組 `e4g-real` を足す。行は `e4f-real` と同じ5行で、種だけを変える。
13. **照合で見えるかもしれない違いと、見えない違い。**
    - KD になりうるもの（ゲートで見えたら Task 8 で KD-26 から足す）：
      - 決めたことの 6：相手の、条件で分かれるマナ能力の土地（Gemstone Caverns）を、Exotic Orchard と Fellwar Stone が分かれ道によらず数える（CR 106.7）。4つのデッキのすべてにこの3枚があるので、実在の組で見える見込みが大きい。
      - 決めたことの 3：「起動できない」が手札の能力を止める（CR 109.2）。合成の組の Test Abolisher と Test Spirit Guide で見えうる。
      - 決めたことの 10：Mana Vault の形の引くステップの誘発が、源が離れた後に何もしない（CR 608.2h）。
      - フェイズ・アウトしたクリーチャーを Gaea's Cradle が数える（CR 702.26b）。古いエンジンの `QuantityExpr::Count` は、領域が戦場のオブジェクトをすべて見る（effects.rs:2184-2193）。フェイズ・アウトしたものの特性を `chars` が返すなら数える。mettle-core は数えない（E4e のテスト `a_phased_out_permanent_is_treated_as_though_it_does_not_exist`）。Task 1 で古いエンジンを読んで確かめ、数えるなら KD 候補にする。
      - 実在のカードの組で、E4f までの合成のカードが届かなかった古いエンジンのずれ。
    - 見えないもの（Q55 に書く）：
      - 手札から起動するときにカードを公開しない（CR 602.2a、701.20a）。
      - 制限のあるマナをエンジンが先に使う（CR 106.6、601.2h。ADR-0004 に照らして、乗り換えの後の判断の形で直す）。
      - 運カウンターを出た後に置く（CR 122.6、103.6a）。
      - 能力のコストの軽減を段ごとに求め直す（CR 601.2f）。
      - フェイズ・アウトした源の「これがタップ状態なら」がタップ状態を読む（決めたことの 10）。
14. **状態のハッシュの版は 12。**
    - 印の列、スタックの項目の「打ち消されない」、`Task::Pregame`、`Known.tapped`、`Commanders.unasked` が状態に入る。
    - 状態の形を最初に変える課題（Task 2）が版を 12 にし、固定したハッシュ（`tests/fork.rs`）を書き直す。後の課題は同じ版で書き直してよい（E4e の裁定 R-2b、R-5b と同じ）。

## 古いエンジンの振る舞い（写すもの）

道筋は `crates/kiln-engine/src/` の中。行の番号は目安で、実装の前に読んで確かめる。

- **S1 手札で働く能力**（engine.rs:2068-2127、2262-2277、card.rs:588-592、cast.rs:149-155、576-652、835-1153、effects.rs:4047-4074、3044-3097、view.rs:194-217）
  1. 行動の並び：`Pass`、分割秒ならそこで戦場のマナ能力だけ。手札の順に、カードごとに `PlayLand` か `Cast`、続けて `has_hand_abilities()` なら、そのカードのマナ能力（`ActivateMana`、`can_activate_mana` が通すもの）、次に非マナの起動型能力（`Activate`）。その後に統率領域、追放、戦場。
  2. `ability_works_in`：領域のない能力は戦場だけ、`Some(Hand)` は手札だけ。Boseiju の {T} の能力は手札では出ない。
  3. `can_activate` と `can_activate_mana` は、手札のカードにも `activation_allowed`（「起動できない」）を当てる。
  4. 起動：`Task::Priority` を積んでから `begin_activate`。段は Modes → Cost → X → Symbols → Targets → Pay → PayOther → Done。対象は `ChooseTarget`（CR `601.2c`）、マナは `PayMana`（CR `601.2h`、最後に `Pay manually`）、その後に捨てる（候補が1枚なので聞かない）。
  5. `AbilityActivated.source` とスタックの項目は手札の時の ID を持つ。解決の `ctx.source` は消えたオブジェクト（効果は「これ」を読まない）。
  6. 表示：`Activate <name> ability <i+1>`、手札のマナ能力は `Activate <name> for {G}`（`tap_only` でないので「Activate」）。
  7. Elvish Spirit Guide の形：コスト `exile_from_hand { this }` を聞かずに払い、源は追放したオブジェクトに移る。`ManaAdded` の源もそれ。`{T}` を含まないので `TappedForMana` はない。
- **S2 起動型能力のコストの軽減**（cast.rs:1184-1317、1205-1235）
  - 能力の順：基本のコスト → 能力自身の軽減（不特定マナだけ、左から、0 まで、`Generic(0)` を除く。文脈は `EffectCtx(AbilityRef, 源, コントローラー)`） → 常在型能力の軽減（E4g にはない）。
  - 段ごとに求め直す。起動できるかの判定と支払いに同じ形を使う。
- **S3 条件と時期の制限を持つマナ能力**（card.rs:452-465、mana.rs:413-454、511-524、619-697、support.rs:100-104）
  1. `ManaAbility { ability, bags, tap_only, dynamic }`。`tap_only` は、コストがちょうど `[Tap]`、効果が選択を持たない、制限のあるマナでない、のすべて。
  2. 条件は `can_activate_mana` と `mana_sources`（`activation_condition_holds`）で確かめ、`activate_mana` では確かめない。Mox Opal は自身を数える。
  3. `Timing::Instant` は読まない（`Sorcery` と一度だけを拒否する）。`tap_only` でない能力は `mana_sources` に出ない。
  4. Lion's Eye Diamond：`Discard(Hand)` は手札が空でも払える。コストは捨てる（手札の順、1枚ずつ `Discarded` と移動）→ 生け贄（`Sacrificed`）。`ChooseMana` の源は墓地の Diamond、選択肢は `Add {W}{W}{W}`…`Add {G}{G}{G}`。
- **S4 源が移ったマナ能力**（effects.rs:406-414、2692-2706）：マナ能力は、コストと効果が1つの `EffectTask` なので、`follow_source` が `ctx.source` を移った先にする。起動型能力の解決の文脈は移らない（S1 の 5）。
- **S5 変わるマナ**（card.rs:656-768、mana.rs:413-454、527-548、effects.rs:1432-1476、2358-2500、view.rs:199-213、356-364）
  1. `dynamic` は、条件で分かれるマナ（`If` の両方が `AddMana`）か、変わる形（`CommanderIdentity`、`ColorOf`、`ColorsAmong`、`OpponentLandColors`、`Times`、量が固定でない `AnyColor`/`AnyOneColor`/`Colorless`）。`bags` は仮のもの。
  2. `mana_ability_bags`：`mana_effect_bags` で `If` を今の条件で選び、`Seq` を平らにし、昇順に並べて重なりを除く。文脈は新しい `EffectCtx::new(r, source, p)`（覚えたもの、対象、X はない）。
  3. `dynamic_mana_bags` が唯一の計算で、WUBRG の順、マナなしは空。
  4. 起動できるかの判定は結果を見ない（何も出さない能力も出す）。`mana_sources` は結果が空の能力を落とす。
  5. 解決：決まった袋があればそれ。なければ求め、0 なら何もしない、1 なら加える、2 以上なら `ChooseMana`（CR `106.4`、表示 `Add {U}`）。
  6. `Times`：`u8::try_from(amount).unwrap_or(255)`、`per * times` を飽和で。0 なら袋なし。
  7. `ColorOf`：`object_refs(ctx, Remembered)` の今の色の和。起動の前の文脈では `Game::linked` の `(source, name)`。
  8. `ColorsAmong`：`self.battlefield`（フェイズ・アウトしたものを除く）で `matches_filter(id, f, ctx.controller, Some(source))`。
- **S6 相手の土地の色**（effects.rs:2509-2548）
  1. `self.battlefield` の、コントローラーが p でなく、試合に残っていて、今の特性で土地であるもの。
  2. 今のマナ能力ごとに：変わらない能力は `m.bags`。変わる能力は、効果の中の `OpponentLandColors` でない `AddMana` すべてについて `dynamic_mana_bags(spec, EffectCtx::new(r, land, その土地のコントローラー))`。
  3. 2 は `If` を見ない。だから運カウンターのない Gemstone Caverns も5色を出せることになる（CR 106.7 に反する）。
  4. 色だけを数える（無色は数えない）。
- **S7 使い道の制限を持つマナ**（state.rs:143-180、engine.rs:260-263、684-689、972-974、1206-1207、1832-1838、1916-1920、mana.rs:702-802、cast.rs:367、1081-1086、1411-1413、1485-1492、effects.rs:2901-2913、3489-3533、4015、4117、invariants.rs:182-197、loops.rs:285-298）
  - `RestrictedMana { player, mana, ability, uncounterable }` を1マナごとに `Game.restricted` へ。`restriction_of(ability)` が能力の効果から絞り込みを引く。
  - `restriction_allows(r, spell) = spell.is_some() && matches_filter(spell, filter, r.player, None)`。
  - `usable_pool(p, spell)`、`consume_restricted(p, t, n, spell)`（使える印を先に。打ち消されない印ごとに、呪文の ID を `Game.uncounterable` へ1回だけ）。
  - `counter_to` は `uncounterable` にある呪文を打ち消さない。ID はオブジェクトが動くと外れる。
  - ステップの終わり、ターンを終える効果、ゲームを去るプレイヤーで消す。表が空でなければ状態のハッシュに入る。
- **S8 開始時の手札の行動**（engine.rs:176-180、468-475、1350、1458-1460、1534-1601、decision.rs:309-310、view.rs:318-336、effects.rs:1977-1985、2626-2660、2744-2819、3668-3711）
  - 積む順（後入れ先出し）：`DrawOpeningHands` → `MulliganRound` → `Pregame` → `BeginTurn`。`Pregame` は、プールに開始時の手札の行動を持つカードがあるときだけ。
  - `Pregame { order: turn_order_from(starting_player), next }`。候補、判断、答えは決めたことの 8 のとおり。
- **S9 タップ状態になったとき**（triggers.rs:290-321、494-500、engine.rs:1104-1111、1971-1983、2262-2277、effects.rs:4128-4131、combat.rs:140-143）
  - `Trigger::BecomesTapped(f)` は `Event::Tapped { object }` で、`f.this` なら `object == source`。`Tapped` は `Game::tap` が、アンタップ状態だったときだけ記録する。
  - マナの誘発（`TapsForMana`）でないので `pending_triggers` に入り、`Task::Priority { checked: false }` の状態起因処理の後で積む。
- **S10 Mana Vault**（engine.rs:1745-1802、2522-2528、replacement.rs:628-645、effects.rs:1147-1161、2319、4093-4121）
  1. アンタップ・ステップは `untap_exempt` で飛ばす（E4c で写した）。
  2. アップキープの誘発：`IfDoes` の `Pay {4}`。払えなければ聞かずに何もしない。払えれば `Optional { kind: IfDoes }`（CR `608.2d`）、はいなら `PayMana`（CR `601.2h`、最後に `Pay manually`）、その後に `Untap`。
  3. 引くステップの誘発：`StepBegan { Draw }` で、引く前に条件を見る。解決でもう一度見る。
  4. `ThisTapped = self.obj(ctx.source).is_some_and(|o| o.tapped)`。源が離れると偽。
- **S11 Chrome Mox と Carpet of Flowers**（effects.rs:990-993、1140-1146、2077-2088、2266-2287、2621-2655、2837-2867、3489-3500、triggers.rs:132-136、engine.rs:1712）
  - 刻印は戦場に出たときの誘発。`May` はいつも聞く（CR `608.2d`）。候補 1 枚は聞かず、2 枚以上は `ChooseCard { purpose: Exile }`（`Stop` なし）。源が戦場にあるときだけ覚える。
  - Carpet：両方のメイン・フェイズの始めに誘発し、対象の相手を選ぶ。`May` は島が 0 でも聞く。「使った」の印は、0 より多いマナを加えたときだけ付く（E4b で写した）。
  - `CountOf { filter, controller }`：`player_ref(target 0)`（なければ 0）、`filter` のコントローラーは問わず、`self.battlefield` のそのプレイヤーのオブジェクトで今の特性が合うもの。

## ファイルの構成

- `crates/mettle-core/src/`
  - `card/effect.rs`、`card/lower_effect.rs`、`card/mod.rs`、`procs/mana.rs`、`procs/effect/mana.rs`、`procs/effect/refs.rs`、`procs/pay.rs`、`label.rs`、`chars.rs`：変わるマナと「〜の数」（Task 1）
  - `card/mod.rs`、`card/lower_effect.rs`、`procs/priority.rs`、`procs/activate.rs`、`procs/mana.rs`、`procs/costs.rs`、`procs/effect/costs.rs`、`procs/pay.rs`、`state/commander.rs`、`procs/zone_move.rs`、`invariants.rs`、`hash.rs`：手札の能力、コストの軽減、条件と時期、`unasked`、版 12（Task 2）
  - `state/players.rs`、`state/stack.rs`、`card/mod.rs`、`card/lower_effect.rs`、`procs/effect/mana.rs`、`procs/pay.rs`、`procs/costs.rs`、`procs/cast.rs`、`procs/turn.rs`、`procs/ending.rs`、`procs/loops.rs`、打ち消す効果の所、`invariants.rs`：制限のあるマナ（Task 3）
  - `card/mod.rs`、`card/lower.rs`、`card/pool.rs`、`engine.rs`、`game.rs`、`procs/pregame.rs`（新）、`decision.rs`、`label.rs`、`view.rs`：開始時の手札の行動（Task 4）
  - `card/mod.rs`、`card/lower_effect.rs`、`procs/triggers/detect.rs`、`procs/effect/refs.rs`、`procs/effect/mod.rs`（`Known`）：タップ状態になったとき、「これがタップ状態なら」（Task 5）
  - `testing.rs`：E4g のカードのプールと、作り物の条件で分かれるマナの土地（Task 1〜5）
- `tests/fixtures/synthetic-mana-cards.yaml`（新）：E4g の作り物のカード（Task 1〜5 で足していく）
- `crates/mettle-core/tests/mana.rs`（新）：Task 1〜3、5 の通しのテスト。`tests/mulligan.rs`：Task 4
- `crates/mettle-parity/`
  - `src/cards.rs`、`src/decks.rs`、`src/run.rs`、`src/snapshot.rs`、`src/known.rs`、`tests/known_e4e.rs`、`tests/lockstep.rs`：合成の組の材料、要約、名前の一覧（Task 6）
  - `src/suite.rs`、`tests/suite.rs`、`tests/real.rs`：組（Task 7）
  - `src/known.rs`、`tests/known_e4g.rs`（新）：ゲートで足す KD（Task 8）
- `crates/mettle-mtg/src/main.rs`：`--suite e4g`、`e4g-smoke`、`e4g-real`、`e4g-real-smoke`（Task 7）

## E4g で入れないもの

- 決めたことの 1 の「入れないもの」。
- 統率領域、墓地、追放で働く能力。手札のカードに働く常在型能力。
- 「〜するたびタップ状態になる」の `this` 以外の絞り込み、常在型能力の `this_tapped`。
- マナを増やす置換効果と、それを CR 106.7 で数えること（E4g のカードにない）。
- E5 へ移すもの（決めたことの 1）。

---

### Task 1: 変わるマナと「〜の数」

**Files:**
- Modify: `crates/mettle-core/src/card/effect.rs`、`card/lower_effect.rs`、`card/mod.rs`、`procs/mana.rs`、`procs/effect/mana.rs`、`procs/effect/mod.rs`（`AddManaDynamic` の振り分け）、`procs/effect/refs.rs`、`procs/pay.rs`、`label.rs`、`chars.rs`（`m.bags` を直に読む所）、`testing.rs`
- Create: `tests/fixtures/synthetic-mana-cards.yaml`（Test Orchard、Test Cradle、Test Chrome、Test Amber、Test Carpet）、`crates/mettle-core/tests/mana.rs`
- Test: 同じファイルの `mod tests`、`crates/mettle-core/tests/cards.rs`、`crates/mettle-core/tests/mana.rs`

**Interfaces:**
- Consumes: E4f のすべて（`Game::commander_identity`、`identity_bags`）
- Produces:

```rust
// card/effect.rs
pub(crate) enum DynMana {
    CommanderIdentity,                 // CR 903.4f (E4f decided 9)
    OpponentLandColors,                // CR 106.7 (decided 6)
    Times { per: ManaBag, times: Qty },
    ColorOf(ObjRef),                   // CR 607.2a
    ColorsAmong(Filter),
}
pub(crate) enum Eff { /* ... */ AddManaDynamic { to: /* AddMana's */, spec: DynMana } }  // replaces AddManaIdentity
pub(crate) enum Qty { /* ... */ CountOf { filter: Filter, controller: PlayerRef } }      // S11
// card/mod.rs
impl ManaAbilityDef { pub(crate) fn is_dynamic(&self) -> bool; }   // replaces adds_identity_mana; bags empty when true
// procs/mana.rs
impl Game {
    pub(crate) fn mana_ability_bags(&self, m: &ManaAbilityDef, source: ObjectId, p: PlayerId) -> SmallVec<[ManaBag; 1]>; // static: m.bags; dynamic: now, ascending, deduped
    pub(crate) fn dynamic_bags(&self, ctx: &EffectCtx, spec: &DynMana) -> SmallVec<[ManaBag; 5]>;  // WUBRG order, empty for none (S5)
    pub(crate) fn opponent_land_colors(&self, p: PlayerId) -> Colors;  // decided 6
}
// testing.rs
pub fn def_e4g(name: &str) -> DefId;                  // the E4f synthetic pool and synthetic-mana-cards.yaml, DefIds as decided 2
pub fn luck_land(name: &str) -> CardInput;            // a made-up land with only Gemstone Caverns' mana ability (ability 1 of its IR)
```

- [ ] **Step 1: 落ちるテストを書く**

`tests/cards.rs`：
- `the_e4g_mana_cards_lower`：決めたことの 2 の 142〜146 が `CardPool::from_inputs` を通る。Test Orchard、Test Cradle、Test Chrome（ability 1）、Test Amber のマナ能力は `tap_only` で、`is_dynamic()` が真。
- `a_conditional_mana_land_lowers`：`luck_land("Test Luck Land")` が通り、`tap_only` で、`is_dynamic()` が真。

`tests/mana.rs`（2人、P1 の優先権。土地は `testing.rs` の置き方で置く）：
- `orchard_adds_a_color_an_opponents_land_could_produce`：P2 が Test Island と Test Mountain と Test Wastes をコントロールする。P1 の表示は `Tap Test Orchard for mana`。起動すると `ChooseMana`（CR `106.4`）、選択肢は `Add {U}`、`Add {R}` の順。
- `orchard_with_one_color_adds_it_without_asking`：P2 が Test Forest だけ。表示は `Tap Test Orchard for {G}`、聞かずに {G} を加える。
- `orchard_ignores_its_controllers_lands_and_other_orchards`：P1 が Test Island、P2 が Test Orchard だけ。P1 の Test Orchard は `Tap Test Orchard for mana` で、起動すると何も加えず聞かない。支払いの計画に出ない。
- `orchard_reads_a_conditional_land_as_it_would_resolve_now`（Review Focus）：P2 が `luck_land` だけ。運カウンターなしでは、P1 の Test Orchard は何も出せない（上と同じ）。P2 の土地に運カウンターを1つ置くと、選択肢は `Add {W}`〜`Add {G}` の5つ。
- `orchard_counts_tapped_lands_but_not_phased_out_ones`：タップ状態の P2 の Test Island は数える。フェイズ・アウトした P2 の Test Mountain は数えない。3人の試合で、P3 の Test Swamp も数える（相手すべての和）。
- `cradle_adds_green_for_each_creature`：P1 の Test Bear が2体なら `Tap Test Cradle for {G}{G}` で {G}{G}。0 体なら `Tap Test Cradle for mana`、何も加えず、支払いの源にならない。フェイズ・アウトした Test Bear は数えない。
- `chrome_imprints_one_card_without_asking`：Test Chrome が出て誘発し、解決で `Optional { kind: May }`（CR `608.2d`、`No`、`Yes`）。手札の候補が Test Ogre だけなら、`Yes` で聞かずに追放する。表示は `Tap Test Chrome for {R}`、起動すると聞かずに {R}。
- `chrome_with_two_candidates_asks_without_stop`：候補が2枚なら `ChooseCard { purpose: Exile }`、表示は `Exile …` だけで `Stop` がない。
- `chrome_without_a_card_adds_nothing`：候補がなくても `May` を聞く。`No` の後、または刻印したカードが追放を離れた後は、`Tap Test Chrome for mana` で何も加えない。
- `amber_adds_colors_among_legendary_creatures`：P1 が Test Partner Red と Test Partner Blue をコントロールすると、選択肢は `Add {U}`、`Add {R}`。P2 の Test Commander は数えない。伝説のクリーチャーがなければ何も加えない。
- `carpet_counts_the_islands_of_the_target_opponent`：P2 が Test Island を3つ。P1 の戦闘前メイン・フェイズの始めに誘発し、対象 `Target P2`、`May` の `Yes` で `ChooseMana`、選択肢は `Add {W}{W}{W}`〜`Add {G}{G}{G}`。
- `carpet_with_no_islands_stays_unused`：島が 0 なら `May` を聞き、`Yes` で何も加えない。戦闘後のメイン・フェイズでもう一度誘発する。
- `conditional_mana_is_worked_out_now`：P1 の `luck_land` は、運カウンターなしで `Tap Test Luck Land for {C}`、ありで `Tap Test Luck Land for mana`。カウンターありで {1} を払う支払いの計画と手で払う段の、その土地の袋の順は G、R、B、U、W（S5 の 2）。
- `a_plan_fixes_the_dynamic_bag`：Test Cradle で {2} を払う計画は、`ChooseMana` なしに計画の袋だけを加える。

`procs/mana.rs` の `mod tests`：
- `the_tower_still_adds_the_identity`：E4f の Test Tower のテストが `DynMana::CommanderIdentity` で通る（今のテストをそのまま使う）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core --test cards --test mana`
Expected: FAIL（`synthetic-mana-cards.yaml` がない、`def_e4g` がない）

- [ ] **Step 3: 実装する**

- 決めたことの 6 と S5、S6、S11 のとおり。`DynMana` の各形の `lower`（`ManaSpec::OpponentLandColors`、`Times`、`ColorOf`、`ColorsAmong`）と、`QuantityExpr::CountOf`。
- `mana_steps`、`mana_outcomes`、`choice_free` は `AddManaDynamic` と、両方の分かれ道がマナを加える `If` を数える。
- `mana_ability_bags` の呼び手（`pay.rs`、`mana.rs` の決まった袋の確かめ、`label.rs`）に源を渡す。`chars.rs` の `m.bags` を直に読む所は、意味を確かめて `mana_ability_bags` か `is_dynamic` に替える。
- 古いエンジンの `QuantityExpr::Count` がフェイズ・アウトしたクリーチャーを数えるかを読み（決めたことの 13）、結果を報告に書く。mettle-core は変えない。
- `def_e4g` は、`def_e4e` と同じ作り方で、E4f の 142 枚と新しいファイルのカードのプールを作る。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core && cargo test -p mettle-parity`
Expected: PASS（e4f の smoke も変わらない）

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core tests/fixtures/synthetic-mana-cards.yaml
git commit -m "mettle-core: mana that varies with the game (colors an opponent's land could produce, times a count, an imprinted card's colors, colors among), conditional mana abilities, and a count of a player's objects (CR 106.7, 607.2a)"
```

---

### Task 2: 手札で働く能力、能力のコストの軽減、条件と時期の制限を持つマナ能力

**Files:**
- Modify: `crates/mettle-core/src/card/mod.rs`、`card/lower_effect.rs`、`procs/priority.rs`（`priority_actions`、`check_action`）、`procs/activate.rs`（`activate_refusals`）、`procs/mana.rs`（`mana_refusal`）、`procs/costs.rs`（`ability_shape`、`can_pay_parts_in`）、`procs/effect/costs.rs`（`exile_from_hand` の候補）、`procs/pay.rs`（条件）、`state/commander.rs`、`procs/zone_move.rs`、`invariants.rs`、`hash.rs`、`testing.rs`
- Modify: `tests/fixtures/synthetic-mana-cards.yaml`（Test Channel Grove、Test Channel Shoal、Test Spirit Guide、Test Metal Mox、Test Lens）
- Test: 同じファイルの `mod tests`、`crates/mettle-core/tests/mana.rs`、`tests/cards.rs`、`tests/commander.rs`、`tests/fork.rs`

**Interfaces:**
- Consumes: Task 1 の `mana_ability_bags(m, source, p)`、`def_e4g`
- Produces:

```rust
// card/mod.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum AbilityZone { Battlefield, Hand }                      // CR 113.6b (decided 3)
pub struct ActivatedDef { /* ... */ pub(crate) zone: AbilityZone, pub(crate) reduction: Option<Qty> }   // decided 4
pub struct ManaAbilityDef { /* ... */ pub(crate) zone: AbilityZone, pub(crate) condition: Option<Cond> } // decided 5
impl CardDef { pub(crate) fn has_hand_abilities(&self) -> bool; }
// procs/costs.rs: ability_shape subtracts the reduction (S2)
// state/commander.rs
impl Commanders { pub(crate) fn unasked(&self) -> u32; }               // decided 11
// hash.rs
pub const STATE_HASH_VERSION: u32 = 12;
```

- [ ] **Step 1: 落ちるテストを書く**

`tests/cards.rs`：
- `the_hand_and_condition_cards_lower`：147〜151 が通る。Test Spirit Guide と Test Lens のマナ能力は `tap_only` でない。Test Metal Mox は `tap_only` で条件を持つ。
- `once_per_turn_and_sorcery_mana_abilities_are_still_refused`：作り物のカードで、どちらも `(plan E4)` で拒否する。
- `graveyard_abilities_are_still_refused`：`zone: graveyard` の能力は今の理由で拒否する。

`tests/mana.rs`：
- `channel_is_offered_after_its_card`：P1 は Test Island 2つ、Test Forest、Test Mountain をアンタップ状態でコントロールし、このターンに土地をプレイしていない。手札は Test Bear、Test Channel Shoal、Test Ogre の順。優先権の行動は `Pass`、`Cast Test Bear`、`PlayLand(Test Channel Shoal)`、`Activate Test Channel Shoal ability 2`、`Cast Test Ogre`、戦場の土地のマナ能力の順。
- `channel_costs_less_for_each_legendary_creature`：Test Channel Shoal の能力の総コストは、伝説のクリーチャーなしで `{3}{U}`、Test Commander が1体で `{2}{U}`、Test Commander、Test Titan、Test Partner Red、Test Partner Blue の4体で `{U}`（色は引かない）。P2 の伝説のクリーチャーは数えない。
- `channel_discards_its_card_and_resolves`：起動すると `ChooseTarget`（CR `601.2c`）、`PayMana`（CR `601.2h`）の順で聞き、その後 Test Channel Shoal は聞かずに墓地へ（`Discarded`）。スタックの項目は Test Channel Shoal の ability 1。解決で対象の Test Bear がオーナーの手札に戻る。
- `channel_returning_a_commander_asks_first`：対象が戦場の Test Commander なら、解決で `CommanderZone`（CR `903.9b`）を聞く（E4f の `Frame::Place`）。
- `channel_grove_destroys_and_offers_a_search`：Test Channel Grove の能力で P2 の Test Tapland を破壊し、P2 に `Optional { kind: IfDoes }`（CR `608.2d`）。`Yes` で P2 のライブラリーから Test Island を探して戦場に出し、切り直す。
- `spirit_guide_adds_mana_from_the_hand`：表示は `Activate Test Spirit Guide for {G}`。起動すると Test Spirit Guide は手札から追放へ移り（聞かない）、{G} が加わり、`ManaAdded` の源は追放されたオブジェクト。`PayMana` の計画と手で払う段に出ない。
- `spirit_guide_is_not_offered_under_split_second`（Review Focus）：Test Split Second がスタックにあるとき、出ない。
- `a_hand_ability_is_not_stopped_by_cant_activate`（Review Focus）
- `metal_mox_needs_three_artifacts`：Test Metal Mox と Test Rock だけなら、起動は出ず、支払いの源でもない。Test Petal を足して3つなら `Tap Test Metal Mox for mana` が出て、計画にも出る。
- `lens_discards_the_hand_and_sacrifices_itself`：手札が Test Bear、Test Ogre。表示は `Activate Test Lens for mana`。起動すると墓地は下から Test Bear、Test Ogre、Test Lens。`ChooseMana` の源は墓地の Test Lens で、選択肢は `Add {W}{W}{W}`〜`Add {G}{G}{G}`。手札が空でも出る。分割秒の下でも出る。計画には出ない。

`tests/commander.rs`：
- `unasked_counts_a_commander_moved_without_an_answer`：`Commanders` に答えのないまま統率者を手札へ移すと `unasked()` が 1 になり、`check_invariants` が誤りを返す。Test Tuck で聞いて移した後は 0。

`tests/fork.rs`：版 12 の固定したハッシュ。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core --test cards --test mana --test commander --test fork`
Expected: FAIL

- [ ] **Step 3: 実装する**

- 決めたことの 3〜5、11、S1〜S4 のとおり。
- `lower`：`ActivatedAbility.zone`（手札だけ）、`cost_reduction`、マナ能力の `condition` と `Timing::Instant`、コストの絞り込みの `this`。
- `priority_actions`：手札のカードの後にだけ、そのカードの手札の能力を足す（統率領域と追放の行動とつないだ今のループを分ける）。
- `check_action`、`activate_refusals`、`mana_refusal`：領域が手札の能力は、源が p の手札にあること。`mana_refusal` は条件も確かめる。`activation_blocker` は戦場だけのまま。
- `ability_shape`：軽減を引く。起動の段のすべてが同じものを使う。
- 支払いの源（`mana_sources_except`）は、条件が偽の能力を落とす。
- 版 12（決めたことの 14）。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core && cargo test -p mettle-parity`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core tests/fixtures/synthetic-mana-cards.yaml
git commit -m "mettle-core: abilities that work from a hand with the cost reduction of an ability, mana abilities with a condition or instant timing, and the count of commanders moved without asking; state hash version 12 (CR 113.6b, 602.5, 602.5e, 903.9b)"
```

---

### Task 3: 使い道の制限を持つマナ

**Files:**
- Modify: `crates/mettle-core/src/state/players.rs`、`state/stack.rs`、`card/mod.rs`、`card/lower_effect.rs`、`procs/effect/mana.rs`、`procs/pay.rs`、`procs/costs.rs`、`procs/cast.rs`、`procs/turn.rs`、`procs/ending.rs`、`procs/loops.rs`、打ち消す効果の所（`RuleStatic::CantBeCountered` を読む所）、`invariants.rs`、`testing.rs`
- Modify: `tests/fixtures/synthetic-mana-cards.yaml`（Test Burrower）
- Test: 同じファイルの `mod tests`、`crates/mettle-core/tests/mana.rs`、`tests/fork.rs`

**Interfaces:**
- Consumes: Task 1、Task 2
- Produces:

```rust
// card/mod.rs
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ManaRestriction { pub(crate) spells: Filter, pub(crate) uncounterable: bool }   // CR 106.6
pub struct ManaAbilityDef { /* ... */ pub(crate) restriction: Option<ManaRestriction> }           // tap_only false with one
// state/players.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct RestrictedMana { pub(crate) mana: ManaType, pub(crate) ability: AbilityRef, pub(crate) uncounterable: bool }
impl PlayerState {
    pub(crate) fn restricted(&self) -> &[RestrictedMana];
    pub(crate) fn add_restricted(&mut self, r: RestrictedMana);     // the unit itself is added to the pool as now
    pub(crate) fn remove_restricted(&mut self, index: usize) -> RestrictedMana;
    // empty_pool also empties the list
}
// state/stack.rs
impl StackItem { pub(crate) fn uncounterable(&self) -> bool; pub(crate) fn make_uncounterable(&mut self); }
// procs
impl Game {
    pub(crate) fn usable_pool(&self, p: PlayerId, spell: Option<ObjectId>) -> ManaPool;          // decided 7
    pub(crate) fn spend_mana_for(&mut self, p: PlayerId, spend: [u32; 6], spell: Option<ObjectId>);  // restricted first, marks the spell
    pub(crate) fn can_be_countered(&self, spell: ObjectId) -> bool;  // the one check: the static and the mark
}
```

`can_be_countered` という名前の関数がすでにあれば、それを広げる。

- [ ] **Step 1: 落ちるテストを書く**

`tests/mana.rs`（P1 が Test Burrower をコントロールし、召喚酔いでない）：
- `burrower_offers_restricted_mana_at_priority_only`：表示は `Tap Test Burrower for {C}` と `Activate Test Burrower for mana`。後者は `ChooseMana`（W〜G の5つ）。後者は支払いの計画と手で払う段に出ない。
- `restricted_mana_pays_only_for_legendary_spells`（Review Focus）：
  - プールに制限のある {G} が1つ、戦場にアンタップ状態の Test Forest が1つ。手札の Test Bear（{1}{G}）の `Cast` は出ず、手札の Test Commander（伝説、{1}{G}）の `Cast` は出る。
  - Test Forest をタップ状態にすると、`testing.rs` の作り物のアーティファクト（`{G}: カードを1枚引く`）の起動は出ない（能力のコストには使えない）。
  - `usable_pool(P1, None)`（効果の支払いの見え方）は {G} を含まず、`usable_pool(P1, Some(Test Commander))` は含む。
- `restricted_mana_is_spent_first_and_makes_the_spell_uncounterable`（Review Focus）：制限のある {G} と、ふつうの {G} がプールにある。Test Titan（伝説、{G}）を唱えて計画で払うと、制限のあるマナを使い、ふつうの {G} が残る。P2 の Test Counterspell は解決しても Test Titan を打ち消さず（`Countered` の出来事はない）、Test Titan は解決して戦場に出る。
- `a_spell_paid_with_plain_mana_can_be_countered`：同じ場面で、制限のないマナだけで払った伝説の呪文は打ち消される。
- `restricted_mana_empties_with_the_pool`：ステップの終わりに、プールと印の列がどちらも空になる。印のあるマナは要約（ビュー）のプールの数に入る。
- `a_leaving_player_takes_their_restricted_mana`：投了したプレイヤーの印は消える。

`procs/loops.rs` の `mod tests`：
- `a_loop_limit_leaves_restricted_mana_out`：1回ごとに {G} を使うループの回数の上限は、印のある {G} を数えない（S7）。

`invariants.rs`：
- `restricted_mana_never_exceeds_the_pool`：印の数がプールより多い状態を作ると誤り。

`tests/fork.rs`：印のあるプールを持つ状態の固定したハッシュ。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core --test mana`
Expected: FAIL

- [ ] **Step 3: 実装する**

- 決めたことの 7 と S7 のとおり。`lower` は、`spend_only_on` を持つ `AddMana`（`uncounterable` は `spend_only_on` とともにだけ）を、マナ能力のときだけ受け付ける（呪文やほかの能力の効果の中では拒否のまま）。
- 唱えられるかの判定は、唱える候補のカードを `spell` として `usable_pool` を読む。支払いの計画と手で払う段は、スタックの呪文を `spell` にする。起動型能力と効果の支払いは `None`。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core && cargo test -p mettle-parity`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core tests/fixtures/synthetic-mana-cards.yaml
git commit -m "mettle-core: mana that can be spent only on some spells and makes them uncounterable, kept as marks on the pool (CR 106.6, 101.2)"
```

---

### Task 4: 開始時の手札の行動

**Files:**
- Modify: `crates/mettle-core/src/card/mod.rs`、`card/lower.rs`、`card/pool.rs`、`engine.rs`（`Task::Pregame`）、`game.rs`、`decision.rs`（`Purpose::BeginOnBattlefield`）、`label.rs`、`view.rs`、`testing.rs`
- Create: `crates/mettle-core/src/procs/pregame.rs`
- Modify: `tests/fixtures/synthetic-mana-cards.yaml`（Test Caverns）
- Test: `procs/pregame.rs` の `mod tests`、`crates/mettle-core/tests/mulligan.rs`、`tests/fork.rs`

**Interfaces:**
- Consumes: Task 1 の条件で分かれるマナ
- Produces:

```rust
// card/mod.rs
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OpeningHandDef { pub(crate) slot: AbilitySlot, pub(crate) not_starting_player: bool, pub(crate) effect: Eff }  // CR 103.6
// FaceDef gains opening_hand: Vec<OpeningHandDef>
impl CardPool { pub(crate) fn has_opening_hand_actions(&self) -> bool; }
// engine.rs
Task::Pregame { next: u8 }        // index into the turn order from the starting player (decided 8)
// decision.rs
Purpose::BeginOnBattlefield       // option 0 is None, "Stop"; the others "Begin the game with <name>"
```

- [ ] **Step 1: 落ちるテストを書く**

`tests/mulligan.rs`（開始時の手札をテストのヘルパーで決める）：
- `a_non_starting_player_may_begin_with_caverns`：2人、P1 が開始のプレイヤー。P2 の手札に Test Caverns。マリガンの後、P2 に `ChooseCard { purpose: BeginOnBattlefield }`（CR `103.6`）、表示は `Stop`、`Begin the game with Test Caverns`。1 番で Test Caverns がアンタップ状態で戦場に出て、運カウンターが1つ（`CountersPut` は `ZoneChange` の後）、`LandPlayed` はなく、プレイした土地の数は 0。続けて手札から1枚を追放する `ChooseCard { purpose: Exile }`（CR `608.2d`、`Stop` なし）。そのあと P2 に候補がないので、次の判断は最初のターンのもの。
- `the_starting_player_cant_use_caverns`（Review Focus）：開始のプレイヤーの手札の Test Caverns には聞かない。
- `two_caverns_are_offered_one_after_another`（Review Focus）：P2 が2枚持つと、1枚目を使った後にもう一度聞き、選択肢は `Stop` と残りの1枚。`Stop` で終わる。
- `pregame_runs_after_all_mulligans_in_turn_order`（Review Focus）：3人、P2 が開始のプレイヤー。P3 と P1 が Test Caverns を持つ。聞く順は P3、P1。P1 がマリガンで Test Caverns をライブラリーの一番下に置いたら、P1 には聞かない。
- `caverns_exiles_without_asking_when_one_card_is_left`：手札が Test Caverns と1枚だけなら、その1枚を聞かずに追放する。手札が Test Caverns だけなら何も追放しない。
- `caverns_mana_depends_on_its_luck_counter`：開始時に出した Test Caverns は `Tap Test Caverns for mana`（5色）。ターンの中でプレイした Test Caverns は `Tap Test Caverns for {C}`。
- `no_pregame_without_opening_hand_cards`：E4f のプールの試合では `Task::Pregame` を積まず、最初の判断の並びが今と同じ。

`tests/fork.rs`：`Task::Pregame` を待つ状態の固定したハッシュ。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core --test mulligan`
Expected: FAIL

- [ ] **Step 3: 実装する**

- 決めたことの 8 と S8 のとおり。`lower` は `Ability::OpeningHand` を受け付ける。
- 判断の表示とビュー（`pending` の表示）に通す。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core && cargo test -p mettle-parity`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core tests/fixtures/synthetic-mana-cards.yaml
git commit -m "mettle-core: actions from an opening hand after the mulligans, starting player first (CR 103.6)"
```

---

### Task 5: タップ状態になったときの誘発と「これがタップ状態なら」

**Files:**
- Modify: `crates/mettle-core/src/card/mod.rs`（`TriggerWhen`、`TriggerKinds`）、`card/effect.rs`（`Cond::ThisTapped`）、`card/lower_effect.rs`（`when`、`cond`）、`procs/triggers/detect.rs`、`procs/effect/refs.rs`、`procs/effect/mod.rs`（`Known.tapped`）、`testing.rs`
- Modify: `tests/fixtures/synthetic-mana-cards.yaml`（Test Brass、Test Strongbox）
- Test: 同じファイルの `mod tests`、`crates/mettle-core/tests/mana.rs`、`tests/fork.rs`

**Interfaces:**
- Consumes: Task 1〜4
- Produces:

```rust
// card/mod.rs
TriggerWhen::BecomesTapped(Filter)     // `this` only (decided 9)
TriggerKinds::BECOMES_TAPPED           // the next free bit
// card/effect.rs
Cond::ThisTapped                       // decided 10
// procs/effect/mod.rs
pub(crate) struct Known { /* ... */ pub(crate) tapped: bool }
```

- [ ] **Step 1: 落ちるテストを書く**

`tests/mana.rs`：
- `brass_tapped_at_priority_triggers_before_priority_returns`（Review Focus）：Test Brass を優先権で起動し `Add {R}` を選ぶ。次の判断は P1 の優先権で、プールは {R}、スタックに Test Brass の誘発、ライフ 20。全員がパスすると 19。
- `brass_tapped_to_pay_triggers_above_the_spell`（Review Focus）：Test Brass を計画に含めて Test Ogre を唱える。唱え終えた後のスタックは下から Test Ogre、Test Brass の誘発。
- `brass_entering_tapped_does_not_trigger`（Review Focus）：`battlefield_tapped` で Test Brass を出しても誘発しない。
- `a_becomes_tapped_creature_triggers_when_it_attacks`：`testing.rs` の作り物のクリーチャー（Test Brass と同じ誘発を持つ）が攻撃すると誘発する（攻撃の宣言も `Tapped` を記録する。決めたことの 9）。警戒を持つものは攻撃してもタップしないので誘発しない。
- `strongbox_does_not_untap_and_offers_to_pay_four`：タップ状態の Test Strongbox はアンタップ・ステップでアンタップしない。アップキープの誘発の解決で、{4} を払えれば `Optional { kind: IfDoes }`（CR `608.2d`）、`Yes` で `PayMana`（CR `601.2h`、最後の選択肢は `Pay manually`）、払うとアンタップする。払えなければ聞かずに何もしない。
- `strongbox_deals_damage_in_the_draw_step_if_tapped`：タップ状態なら、引くステップの始めに（引く前に）誘発し、解決でコントローラーに1点。アンタップ状態なら誘発しない。
- `a_departed_strongbox_still_deals_damage`（KD 候補）：引くステップの誘発がスタックにある間に、P2 が Test Channel Shoal の能力でタップ状態の Test Strongbox を手札に戻す。解決で1点を与える（CR 608.2h。古いエンジンは与えない）。
- `this_tapped_is_still_refused_as_a_static_condition`：今の理由で拒否する。

`procs/triggers/detect.rs` の `mod tests`：
- `becomes_tapped_triggers_only_for_its_source`：ほかのパーマネントがタップしても誘発しない。

`tests/fork.rs`：`Known.tapped` を持つ状態（源が離れた誘発がスタックにある）の固定したハッシュ。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core --test mana`
Expected: FAIL

- [ ] **Step 3: 実装する**

- 決めたことの 9、10 と S9、S10 のとおり。`kind_of` が `Event::Tapped` を新しい種類にする。
- `Known` を作る所すべてで `tapped` を埋める。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core && cargo test -p mettle-parity`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core tests/fixtures/synthetic-mana-cards.yaml
git commit -m "mettle-core: a trigger when a permanent becomes tapped, and an intervening if this is tapped judged on last known information once the source is gone (CR 603.2e, 603.4, 608.2h)"
```

---

### Task 6: 照合の道具（合成）：E4g のカード、デッキ、名前の一覧、要約

**Files:**
- Modify: `crates/mettle-parity/src/cards.rs`（`E4G_ADDED`、`E4G_CARDS`、`card_sets_e4g`、`synthetic_cards` が新しいファイルを読む）、`src/decks.rs`（`E4G_LANDS`、`e4g_deck`）、`src/run.rs`（`DeckKind::E4g`、`GameReport` の数）、`src/snapshot.rs`（`BeginOnBattlefield` の中身）、`src/known.rs`（名前の一覧）
- Test: 同じファイルの `mod tests`、`tests/known_e4e.rs`（プールのテストを `card_sets_e4g()` に移す）、`tests/lockstep.rs`

**Interfaces:**
- Consumes: Task 1〜5
- Produces:

```rust
// crates/mettle-parity/src/cards.rs
pub const E4G_CARDS: [&str; 156];                     // E4F_CARDS then the 14 cards of decided 2
pub fn card_sets_e4g() -> Result<CardSets, String>;
// crates/mettle-parity/src/decks.rs
pub const E4G_LANDS: [u32; 18];                       // E4F_LANDS then 142, 143, 147, 148, 153, 154
pub fn e4g_deck(game_seed: u64, seat: usize, size: usize, land_permille: u64) -> Vec<u32>;  // seat stream 0xDE47_0000
// crates/mettle-parity/src/run.rs
DeckKind::E4g { land_permille: u64 }                  // commanders from e4f_commanders
// crates/mettle-parity/src/known.rs
pub const CREATURE_MANA_SOURCES: &[&str] = &["Test Cradle"];   // one mana for each creature its controller has
```

名前の一覧に足すもの（それぞれの一覧の文書の決まりのとおり。どれも支払いの源になる `{T}` の能力だけを数える。手札の能力、生け贄のコストの能力、制限のあるマナの能力は、どちらのエンジンでも支払えるかの判定に入らないので数えない）：
- `MANA_SOURCES`：Test Channel Grove 1、Test Channel Shoal 1、Test Metal Mox 1、Test Burrower 1、Test Caverns 1、Test Orchard 1、Test Chrome 1、Test Amber 1、Test Brass 1、Test Strongbox 3。Test Cradle は `CREATURE_MANA_SOURCES` に置き、`mana_to_hand` はそのコントローラーの戦場のクリーチャーの数を足す（要約から数える）。
- `BLUE_SOURCES`：Test Channel Shoal、Test Metal Mox、Test Caverns、Test Orchard、Test Chrome、Test Amber、Test Brass（条件や状態で青を出せないときがあっても載せる。一覧が広いと KD-21 は当てはまりにくくなるだけで、閉じた側に倒れる）。
- `SORCERY_SPEED_SPELLS`：Test Spirit Guide、Test Metal Mox、Test Lens、Test Burrower、Test Chrome、Test Amber、Test Carpet、Test Strongbox。
- `LIFE_COST_SOURCES`、`TYPELESS_LANDS`、`SORCERY_ABILITIES`：足すものはない（Test Brass の1点は誘発で、コストではない）。
- 一覧の文書の「E4f の pool」を「E4g の pool」にする。

- [ ] **Step 1: 落ちるテストを書く**

`src/cards.rs`：
- `e4g_sets_line_up_156_cards`：両方のプールで、DefId 0〜155 の名前、特性、印刷の能力の並びが同じ。142〜155 は決めたことの 2 の順。

`src/decks.rs`：
- `e4g_decks_are_deterministic_and_use_the_new_cards`（E4f のテストと同じ形）：呪文は E4f の呪文と 144、145、146、149、150、151、152、155、土地は `E4G_LANDS`。

`src/snapshot.rs`：
- `a_begin_on_battlefield_decision_has_the_same_detail_on_both_sides`：古い `CardPurpose::BeginOnBattlefield` と新しい `Purpose::BeginOnBattlefield` の判断が同じ中身になる。

`tests/known_e4e.rs`：
- 名前の一覧をプールと比べるテスト（`MANA_SOURCES`、`BLUE_SOURCES`、`TYPELESS_LANDS`、`SORCERY_SPEED_SPELLS`、`SORCERY_ABILITIES`、`LIFE_COST_SOURCES`、Bonder、解決するマナの誘発）を `card_sets_e4g()` で読む。`CREATURE_MANA_SOURCES` も同じく比べる。Test Carpet の誘発が、解決するマナの誘発の一覧に加わる（今の `["Parity Bloom"]` に足す）。

`tests/lockstep.rs`：
- `an_e4g_game_agrees_to_the_end`：e4g のデッキで1試合を最後まで回し、説明のつかないずれがない。開始時の手札の行動、手札の能力、制限のあるマナのどれかが起きる種を選んで固定する。

`src/run.rs`：`GameReport` に E4g の仕組みの数を足す。選んだ行動のうち手札の能力の起動、開始時の手札の行動（`Begin the game with` を選んだ回数）、制限のあるマナを加えた回数、タップ状態になったときの誘発の数。E4f の数と同じく mettle-core の記録か選んだ行動から数える。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: FAIL

- [ ] **Step 3: 実装する**

- `synthetic_cards` は、凍結したファイルと parity のファイルに加えて、`tests/fixtures/synthetic-mana-cards.yaml` を読む。
- 名前の一覧と `mana_to_hand` を上のとおりにする。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-parity
git commit -m "mettle-parity: the E4g card set and decks, the begin-on-battlefield decision in the snapshots, and the known differences' name lists for the E4g pool"
```

---

### Task 7: 組と CLI

**Files:**
- Modify: `crates/mettle-parity/src/suite.rs`（`e4g()`、`e4g_smoke()`、`e4g_real()`、`e4g_real_smoke()`）、`tests/suite.rs`、`tests/real.rs`、`crates/mettle-mtg/src/main.rs`

**Interfaces:**
- Consumes: Task 6
- Produces:

```rust
// crates/mettle-parity/src/suite.rs
pub fn e4g() -> Vec<Config>;              // E2's 84 rows, E4g decks with commanders, seeds splitmix64(0x2026_E470 ^ i), cap E4G_MAX_DECISIONS
pub fn e4g_smoke() -> Vec<Config>;        // E2-smoke's 4 rows, 30 games each, cap E4G_SMOKE_MAX_DECISIONS
pub fn e4g_real() -> Vec<Config>;         // e4f_real's five rows, seeds splitmix64(0x2026_E478 ^ i), cap E4G_REAL_MAX_DECISIONS
pub fn e4g_real_smoke() -> Vec<Config>;   // the same five rows, 8 games each
pub const E4G_MAX_DECISIONS: u64 = E4F_MAX_DECISIONS;
pub const E4G_SMOKE_MAX_DECISIONS: u64 = E4F_SMOKE_MAX_DECISIONS;
pub const E4G_REAL_MAX_DECISIONS: u64 = E4F_REAL_MAX_DECISIONS;
```

- [ ] **Step 1: 落ちるテストを書く**

`src/suite.rs` の `mod tests`：
- `e4g_has_the_e2_rows_with_e4g_decks`（`assert_derived_from_e2`）
- `e4g_real_has_the_five_real_rows`：名前と試合の数（合わせて 800）が `e4f_real()` と同じで、種と上限が上のとおり。
- `every_suite_row_has_its_decision_cap` を広げる。

`tests/suite.rs`：
- `e4g_smoke_has_no_unexplained_divergence`（`run_smoke`）：説明のつかないずれが 0。上限で止めた試合の数は測った数に固定する。Task 6 の E4g の仕組みの数のうち、0 より多いものを固定する。

`tests/real.rs`：
- `e4g_real_smoke_has_no_unexplained_divergence`（DB がなければ通る）：説明のつかないずれが 0。数は固定しない。
- `the_accepted_count_is_printed`：受け付けた数を出す（見込みは 128）。15 枚のどれも拒否の理由に出ないことを確かめる。
- `a_refused_commander_still_counts_for_the_identity`：受け付けるカードが増えても、rograkh-silas の置き換えに Island と Swamp が残ることを確かめ直す。残らなければ、テストの場面を、固有色を確かめられる別の置き換えに替える。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity suite real`
Expected: FAIL

- [ ] **Step 3: 組と CLI を作る**

- `--suite e4g`、`e4g-smoke`、`e4g-real`、`e4g-real-smoke` を、ヘルプと知らない組の文言に足す。実在の組は E4f と同じく DB の識別子と受け付けた枚数を標準エラーと `--json` に出す。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-parity crates/mettle-mtg
git commit -m "mettle dev parity: the e4g, e4g-smoke, e4g-real and e4g-real-smoke suites"
```

---

### Task 8: 出口のゲート、KD、速さ、文書

E4f の Task 10 と同じく、1つの課題の下で3回に分けて順に出す：8a が Step 1〜2（ゲートと、そこで見つかったものの直し）、8b が Step 3〜4（速さと、WSL を含む確かめ）、8c が Step 5〜6（文書。8a と 8b の数を使う）。

**Files:**
- Modify: `crates/mettle-parity/src/known.rs`、`tests/known_e4g.rs`（新。KD を足すとき）、ゲートで見つかった mettle-core の誤りの所
- Modify（文書）：`CLAUDE.md`、`docs/00 Home.md`、`docs/09 Roadmap/Roadmap.md`、`docs/08 Testing/Testing Strategy.md`、`docs/12 Open Questions.md`（Q55）、この計画（frontmatter と Execution notes）

- [ ] **Step 1: ゲートを回す**（どれもバックグラウンドで、1つずつ）

Run: `./target/release/mettle dev parity --suite e4g --threads 16`
Expected: 3,460 試合、説明のつかないずれ 0。

Run: `./target/release/mettle dev parity --suite e4g-real --threads 16`
Expected: 800 試合、説明のつかないずれ 0。受け付けた数は 159 枚のうち 128 枚の見込み。

Run: `./target/release/mettle dev parity --suite e4f-real --threads 16`
Expected: 800 試合、説明のつかないずれ 0。判断の数は E4f の終わりと違ってよい（決めたことの 12）。

- 説明のつかないずれが出たら、次のどれかにする。
  - mettle-core の誤りなら直す。作り物のカードの単体テストとともに別のコミットにする。
  - 古いエンジンの CR からのずれなら、決めたことの 13 に書き足し、KD-26 以降を、再現するテストと否定のテストとともに `tests/known_e4g.rs` に載せる。再現は作り物のカード（E4g の作り物のカードか、実在のカードと同じ IR を持つもの）で書く。観測した形だけを認める。
  - 実在のカードの仕組みを mettle-core が誤って動かし、直すのが E4g の範囲を大きく超えるなら、その IR の形を `lower` で `(plan E4)` の理由で拒否する（構築による正しさ）。そのカードは組の中で基本土地に替わる。どの計画で入れるかを Execution notes と Q55 に書く。
- 上限で止めた試合は、その数と、それがどれも両方のエンジンで同じ終わらないループか、同じ長い試合であることを確かめて書く。
- 実在の組の数は、使った DB の識別子とともに書く。

Run: e4f、e4e、e4d、e4c、e4b、e4a、e3b、e3、e2、e1 のゲートを `--threads 16` で。
Expected: どれも説明のつかないずれ 0。判断の数と上限で止めた試合の数は、E4f の終わりと同じ。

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

- [ ] **Step 2: ゲートの直しを Commit**

```bash
git add crates/mettle-parity crates/mettle-mtg
git commit -m "mettle dev parity: the E4g gates (156 synthetic cards, and the four verified decks with their mana and lands) match the old engine decision by decision"
```

- [ ] **Step 3: 速さを測る**

- e2 の遅い設定を `--threads 1` で、論理 CPU 4（マスク 0x10）に固定し、E3b の終わりの木（64ea875）と交互に2回ずつ測る。静かな機械で。
- 比が 1.10 以下であること（E4f の終わりは 0.844）。超えたら、大きい所から直してから先へ進む。
- e4g、e4g-real、e4f-real のゲートの時間も書く（予算はない）。

- [ ] **Step 4: 確かめる**

Run: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
Run: WSL で `CARGO_TARGET_DIR=$HOME/mettle-target cargo test --workspace`（WSL に DB がなければ、実在のテストは何もせずに通る）
Run: `./target/release/mettle dev cr-check && py -3 -I tools/vault/check_links.py docs`
Expected: すべて通る。リンクの確かめの出力は空。E4g が足した `expect(dead_code)` と `allow(dead_code)` が残っていない。

- [ ] **Step 5: 文書**

- `CLAUDE.md`：
  - 段階の段落を「E4g done、E4h next」にし、E4g のゲートの数（実在の組は DB の識別子と受け付けた数とともに）を入れる。
  - 「Where things are」に E4g（手札の能力、変わるマナ、制限のあるマナ、開始時の手札の行動、タップ状態になったとき）と、新しい作り物のカードのファイルを書く。コマンドに `--suite e4g` と `--suite e4g-real` を足す。
- `docs/00 Home.md`、`docs/09 Roadmap/Roadmap.md`：E4g done、E4h next。
- `docs/08 Testing/Testing Strategy.md`：E4g の組の段落（ゲート、上限、速さ、`e4f-real` が受け付けるカードとともに変わること）と、ゲートで足した KD。
- `docs/12 Open Questions.md` の Q55：
  - E4g の項目を閉じる（タップ状態になったとき、手札の能力と「起動できない」、能力のコストの軽減、制限のあるマナ、手札の領域の能力、時期の制限と条件と別の領域のマナ能力、`unasked`）。
  - `ManaRepeated` を E5 へ移す（決めたことの 1）。分割秒の下での手札のマナ能力は E4i のまま。
  - 決めたことの 13 の見えないものを書く。
- この計画：frontmatter を `status: complete` にし、Execution notes に、実行中の判断と、ゲートと速さの数と、受け付けた実在のカードの数を書く。

- [ ] **Step 6: Commit**

```bash
git add CLAUDE.md docs
git commit -m "docs: plan E4g done; the E4g gates, the verified decks' mana and lands, and the behaviours parity cannot see in Testing Strategy, Q55 and the plan's Execution notes"
```

---

## Execution notes

実行中の裁定と、計画の文から離れた所を、実行しながら書く。

### 裁定

- **R-0a**：Review Focus の4つ目（開始のプレイヤーと Gemstone Caverns）は、Task 4 が分けた3つのテスト（開始のプレイヤーには聞かない、2枚の Caverns を続けて聞く、マリガンの後のターンの順）で覆う。3つで、その場面のどの文も確かめるため。
- **R-0b**：実在のカードの smoke（`e4f-real-smoke`）は各課題の確かめで回し、決めたことの 13 の KD 候補によるずれがそこに出たら、出た時点で振り分ける。どの課題も緑のまま進めるため。
- **R-1a**：`#[cfg(test)]` の `testing.rs` の助けを使うテストは `src` に置いた（`procs/mana_tests.rs`、`activation_tests.rs`、`restricted_tests.rs`、`tapped_tests.rs` など）。計画の `tests/mana.rs`、`tests/cards.rs`、`tests/commander.rs` からはその助けを使えないため（E4f の `commander_tests.rs` と同じ形）。
- **R-1b**：支払いの計画は、変わるマナの源の袋を W、U、B、R、G の順に並べる。古いエンジンが計画を BTreeSet に集めるため（kiln `mana.rs` 253-290）。計画の「G、R、B、U、W」は、源の袋と手で払う段にだけ当てはまる。
- **R-4a**（R-0b を KD-26 について置き換える）：KD-26 は Task 6 のすぐ後に Task 6b として足した。そのテストが Task 6 の E4g のプール（`card_sets_e4g`、`DeckKind::E4g`）を要るため。それまで実在の smoke はこの裁定により赤のままとした。
- **R-6a**：Test Carpet を `OPAL_ANIMATES` に足し、KD-14 の名前の一覧のテストは E4g のプールを読む。新しいプールは一覧を自分で導くか広げる、というテスト戦略の決まりのため。
- **R-6b-1**：KD-26 を、統率領域から唱えることと、mettle-core が聞かずに 0 か 1 のマナを加える所で古いエンジンが `ChooseMana` を聞く形に広げた。原因が同じ（CR 106.7）で、ゲートがそこで止まるため。
- **R-6b-2**：照合が e4g の種 281 で見つけた、フェイズ・アウトしたもののアンタップは Task 6c にした。mettle-core の誤りなので、単体テストとともに別のコミットで直すため。
- **R-6b-3**：KD-26 の唱える形を狭めた。古い方だけの Cast と Activate のそれぞれについて、マナ・コストに色のシンボルがあるかをエンジンの事実として Divergence に記録し、KD-25 の統率者のコントロールのカードを除き、残る限界を文書に書いた。広いままでは mettle-core の誤りや KD-25 との混ざりを隠しうるため。
- **R-7a**：Task 7 が見つけた `e4g-real-smoke` の2つのずれは Task 7b にし、Task 7 のコードはそのままレビューした。順序だけの判断で、原因の診断を別の課題でするため。
- 8a と 8b は裁定を足していない。
- **R-8c-1**：計画の終わりの日付と、触れたノートの `updated:` を 2026-12-28 にする（作業の終わった日）。
- **R-F1**、**R-F2**：最後のレビューの直しで何を入れ、何を残すか（下の最後のレビュー）。

### コントローラーが足した課題

- **Task 6b**：KD-26（相手の、条件で分かれるマナ能力の土地を、Orchard の形のカードが分かれ道によらず数える。CR 106.7）。R-4a、R-6b-1、R-6b-3。
- **Task 6c**：効果が、フェイズ・アウトしたパーマネントをアンタップせず、修整せず、キーワードを与えず、コントロールを得ず、払える生け贄にも数えない（CR 702.26b。`Game::on_battlefield` で判じる。古いエンジンの `on_battlefield_now` と同じ）。照合が e4g の種 281 で見つけた。そこで読んだ効果のうち、両方のエンジンがフェイズ・アウトしたものに働く6つの所は Q55 に書いた。
- **Task 7b**：KD-26 の5つ目の形。両方のエンジンが計画を 32 で切ってから並べるので、Orchard の余分な色が、一覧に残る計画の組を変える支払い。レビューで、mettle-core だけの計画が、プールと起動から、別々のパーマネントでコストを払うことを確かめるように狭めた。

### 計画の文から離れた所

- R-1a と R-1b。
- 決めたことの 11 の「古いエンジンも聞かない移動（手札からライブラリーの一番上への直の移動）は、その所を通らないので数えない」は誤り。古いエンジンのその移動（Sylvan Library の手続きの `place`）も `commander_destination` を通る（kiln `effects.rs` 2757-2759 → `engine.rs` 922）ので数える。mettle-core にはまだその直の移動がないが、作れば `move_object_with` を通って同じく数え、古いエンジンと一致する（M2-1）。また mettle-core は、統率者が今ある領域への移動を数えない（`state/commander.rs` の `choice_needed` の `zone != to`）。古いエンジンの `commander_destination` にはその確かめがない（M2-2）。どちらも Q55 に書いた。
- 決めたことの 4 の「支払いの途中で数を変えられるのは `tap_only` のマナ能力だけなので、照合では見えない」は理由が逆。支払いの途中で起動できるのが `tap_only` のマナ能力だけで（`procs/pay.rs`）、それをタップしても軽減が数えるもの（E4g の軽減は、コントローラーの伝説のクリーチャーの数）は変わらないので、照合では見えない（Q55）。
- 決めたことの 14 の一覧のほかに、`EffectCtx.moved_source` もハッシュに入る（状態のハッシュの版 12 は、プールの印、打ち消されない印、`Task::Pregame`、`Known.tapped`、`Commanders.unasked`、`EffectCtx.moved_source`）。
- Task 4 は、運カウンターが戦場のパーマネントに置かれるよう、`This` と効果の `ChooseCard` の源が、その効果が移した先を追うようにした（CR 400.7j。計画のファイルの一覧の外の `procs/effect/refs.rs`、`procs/effect/pick.rs`）。
- 決めたことの 13 の KD 候補のうち、Orchard と条件で分かれる土地は KD-26（Task 6b、7b、8a で広げた）、Gaea's Cradle とフェイズ・アウトしたクリーチャーは KD-27、「起動できない」と手札の能力は KD-28、Mana Vault の形の誘発は KD-29 になった。古いエンジンが「これ」「それ」「覚えたもの」のフェイズ・アウトしたパーマネントを破壊、追放、生け贄にする候補（Task 6c が見つけた。KD-23 の近く）は、どのゲートにも出ず、Q55 に潜在するものとして残した。

### 持ち越し

照合で見えないもの（決めたことの 13 の5つと、Task 6c の6つ）、mettle-core だけの2つの隙間（M1-1 の `opponent_land_colors`、M4-1 の移った源）、`ManaRepeated` の E5 への移し、分割秒の下の手札のマナ能力（E4i のまま）は Q55 の **From plan E4g** に書いた。M4-1 は、4つの検証済みのデッキのどのカードも、効果で自身の源を移してから、名前の選択、`Optional`、ダメージ、「これ」「ほか」の絞り込みでそれを読まない（`cards/defs` の定義を読んで確かめた）ので、E4h や E4i ではなく E5 にした。フェイズ・アウトしたものの破壊と生け贄の候補は Q55 の **From plan E4e** の項目に足した。Q56 の、墓地にある判断の源の古い側の写しの文は、今の照合の動きに書き直した。

最後のレビュー（下）が残した軽微な指摘と、その行き先。ID は SDD の台帳（git の外）のもの。

- M1-2：試していない端（`Times` の 255 での飽和、フェイズ・アウトしたものも数える `ColorsAmong`、去ったプレイヤーの `opponent_land_colors`）。また `lower_effect.rs` の `ManaSpec::Times` の変換は、一つの種類の 255 を超えるシンボルを黙って 0 にする（届かない）→ E4h。
- M1-3：`DynMana::Times` と `ColorsAmong` の doc に CR の引用がない → 次に `effect.rs` に触れるとき。
- M1-4：`lower_effect.rs` の `dynamic_mana` の、届かない `other =>` の拒否の腕 → 閉じて失敗する既定として残す。
- M1-5：`opponent_land_colors` が土地ごとに特性を2回計算する → E5（比 0.838 で予算の内）。
- M2-6：マナ能力の条件の確かめが2か所にある（`procs/mana.rs` と `procs/pay.rs`）→ 乗り換え（古いエンジンの源の走査を写している）。
- M2-7：`activation_tests.rs` の4つのテストが不変条件を確かめない → E4h（テストの整え）。
- M2-9：`card/lower.rs` の大きさ → E4h。次に触れるとき、E4g の変換のテストを外に出す。
- M3-1：`spend_mana_for` が、種類を問わずその物の一番上の項目に印を付ける（`stack_item_mut`）→ 届かない（支払いの間は呪文が一番上で、`paying_for_spell` が呪文を要る）。次に `pay.rs` に触れるとき、呪文だけを引く。
- M3-2：使い道の制限を持つマナのテストの隙間（打ち消されない印のない呪文、`max_x` が数える制限つきのマナ、効果の `PayMana` が印を残すこと）→ 次の、使い道の制限を持つマナのカードとともに。
- M3-3：`restricted_tests.rs` のモジュールの doc が、確かめの再実行を言い過ぎる（`answer()` の助けは確かめるが、`cast()` と `apply_option` の道は確かめない）→ E4h。
- M3-4、M3-5：`effect/costs.rs` の 121 字の doc の行と、`players.rs` のループの鍵と印の言葉 → 見た目だけ。次に触れるとき。
- M4-3：開始時の手札の行動で起きた誘発が、最初の優先権の前にスタックに置かれることのテストがない → 何かを誘発させる最初の開始時の手札の行動とともに。
- M5-1：`lower_effect.rs` の拒否の文（クリーチャーの絞り込みは源にも合うので、「ほかのパーマネント」は正確でない）→ 見た目だけ。次に触れるとき。
- M5-2：テストの助け（`answer`、`asked`、`mana_pool`、確かめつきの `pass_until`）が5つの `*_tests.rs` に写されている → E4h。`testing.rs` に移す。
- M5-5：fork のピンが、最後に知られた情報をパワーでしか確かめない → 次に `Known` に値を足すとき。
- M6-1、M6-4、M6-5：カウンターを1試合で 0 より大きいとしか確かめない、`the_pool_walks_reach_nested_effects` が `mana_specs` と `per_creature` を歩かない、`activation` が名のない `(bool, bool)` を返す → E4h（parity のものなので、それまでに触れなければ乗り換えで消える）。
- M6-2：`kd_18` の Cradle のテストに、タップ状態の Cradle と KD-21 の Overseer の場合がない → E4h。
- M6-3、M6b-6、M7b-1、M8a-5：写し（`e4g_sets_line_up_156_cards` が E4f のテストを繰り返す、`known_e4g.rs` が `deck`、`refused_from`、`plan_label` を写す、kd_27 と kd_28 が KD-26 の始めの確かめを繰り返す、など）→ E4h。`known/` の分割とともに。
- M7b-2、M8a-6：ファイルの大きさ（`known.rs` 約 3,900 行、`known_e4g.rs` 約 2,500 行、テスト戦略の KD-26 の項）→ E4h。`known/e4g.rs` に分ける。
- M6b-3、M6b-4、M6b-5：KD-26 の `source == same` をテストが留めない、`CONDITIONAL_MANA_LANDS` の一覧のテストが条件を運カウンターと確かめず、Moon の確かめが `MOON` だけを使う、形 (a) と (b) の再現が4人のランダムの種に頼る → E4h。
- M6c-1：mettle-core の破壊と生け贄が、移さないフェイズ・アウトしたものにも `Destroyed` と `Sacrificed` を記録し、最後に知られた情報を残す → Q55 の **From plan E4e**（E5。R-F2）。
- M6c-3、M6c-4：修整、キーワード、コントロールのテストが効果の腕を通らない、`tapped_tests.rs` の CR 502.3 のコメントが Strongbox 自身の「アンタップしない」を名指さない → E4h。
- M7b-3：上限で切った形の、種類ごとの使う量の下限 → 最後の直しで試し、実在のカードの7つのずれを拒んだので外した（下の最後のレビュー）。KD-26 の doc とテスト戦略に書き、乗り換えまで今の形のまま。
- M8a-1、M8a-2：KD-27 と、KD-26 の色の要らない余分（M6b-7）の余分が払えるかを確かめない。6つ目と7つ目の形が、読み手の余分な色が mettle-core の読み手の加えられない色かを確かめない → 残る限界として KD-26 と KD-27 の doc とテスト戦略に書いた（乗り換えまで）。
- M8a-3：6つ目の形の「古い方が 32、mettle-core がそれ未満」の場合を留める再現がない（e4g の `p4-x100-land400-concede0-greedy` game 8、e4f-real の `p4-real-greedy` game 76）→ E4h。
- m-5：`CantActivate` の `sources` の絞り込みの `zone` と `named` を、変換が拒まず、`activation_blocker` も読まない → Q55 の **From plan E4g**（E4h、またはそういう最初のカードとともに E5。R-F2）。

### ゲートの数

release、`--threads 16`、1つずつ。表は 8a の最後の回（6aed863）のもので、どれも説明のつかないずれは 0。8a のレビューの直しの後（22d1a0c）に回し直したゲートも同じ数だった（下の直しの項）。最後の直しの後に回し直した6つの組も同じ数だった（最後のレビュー）。最初の回（1e8138e）の数は下に書く。

| 組 | 試合 | 判断 | 説明のついたずれ | 上限で止めた試合 | 秒 |
| --- | --- | --- | --- | --- | --- |
| e4g | 3,460 | 3,335,094 | 425 | 0 | 137.3 |
| e4g-real | 800 | 3,080,892 | 177 | 0 | 157.0 |
| e4f-real | 800 | 3,155,459 | 176 | 1 | 167.4 |
| e4f | 3,460 | 3,730,300 | 140 | 2 | 178.9 |
| e4e | 3,460 | 5,208,801 | 235 | 2 | 266.6 |
| e4d | 3,460 | 5,237,105 | 259 | 4 | 363.4 |
| e4c | 3,460 | 4,798,504 | 89 | 4 | 168.1 |
| e4b | 3,460 | 4,441,992 | 41 | 1 | 278.2 |
| e4a | 3,460 | 4,749,739 | 45 | 0 | 143.9 |
| e3b | 3,460 | 5,168,439 | 8 | 0 | 176.0 |
| e3 | 3,460 | 8,164,813 | 12 | 0 | 444.5 |
| e2 | 3,460 | 13,573,681 | 15 | 0 | 754.3 |
| e1 | 3,740 | 16,730,467 | 8 | 0 | 913.3 |
| e4g-smoke | 120 | 52,618 | 7 | 0 | 1.7 |
| e4g-real-smoke | 40 | 113,425 | 10 | 0 | 6.8 |
| e4f-real-smoke | 40 | 129,403 | 7 | 0 | 12.5 |

古い 10 のゲートは、E4f の終わりと同じ判断の数、説明のついたずれの数、上限で止めた試合。e3 の 444.5 s は雑音で、8b がひとりで測り直して 367.3 s だった。

- e4g の説明のついたずれの内訳：KD-1 11、KD-2 1、KD-5 40、KD-11 18、KD-14 6、KD-15 38、KD-16 3、KD-17 2、KD-18 1、KD-20 3、KD-21 1、KD-23 1、KD-26 289、KD-27 4、KD-28 4、KD-29 3。
- e4g-real の内訳：KD-5 31、KD-26 145、KD-29 1。
- e4f-real の内訳：KD-1 1、KD-5 22、KD-7 1、KD-23 1、KD-26 150、KD-29 1。
- 実在の組の DB は `scryfall-2026-12-24#dd87b7fe` で、159 枚のうち **128 枚**を受け付けた（計画の見込みのとおり。E4f の終わりの 113 枚に、E4g の 15 枚が加わった）。`e4f-real` は行と種を変えず、プールが増えたので、数は E4f の終わり（3,830,907 判断、説明のついたずれ 33、上限 0）と違う（決めたことの 12）。
- 上限で止めていない試合で最大は、e4g が `p4-x100-land400-pass700-keep700-concede0-random` game 12（12,415 判断）、e4g-real が `p4-real-pass300-keep700-concede0-random` game 114（15,545）、e4f-real が `p4-real-pass300-keep700-concede0-random` game 135（19,151）。
- 最初の回（1e8138e）は、説明のつかないずれが e4g に 35（説明のついたずれ 390）、e4g-real に 20（157）、e4f-real に 15（161、上限 1）。どれも古いエンジンの CR からのずれで、6つの群に分かれた：KD-26 の6つ目と7つ目の形（手で払う段を読む。e4g 21、e4g-real 19、e4f-real 14）、KD-26 の、何も加えない Orchard の横の色のシンボルのない余分（M6b-7。e4g 2）、KD-27（e4g 4）、KD-28（e4g 4）、KD-29（e4g 3、e4g-real 1、e4f-real 1。実在の組では Mana Vault）、KD-14 の記録の道の広げ（e4g 1）。mettle-core の直しも `lower` の拒否も要らなかった。
- 8a のレビューの直し（6aed863..22d1a0c）：KD-29 は、源が離れたときにタップ状態だったことを要る（mettle-core の状態と記録から読む。mettle-core のテスト `a_strongbox_untapped_before_it_left_deals_no_damage` を足した）。KD-14 の新しい形を KD-24 に広げない。KD-28 は観測していない非マナの能力の枝を除き、CR 113.6m を引く。22d1a0c で e4g、e4g-real、e4f-real、e4e と3つの smoke を回し直し、判断の数、KD ごとの数、上限で止めた試合はどれも同じだった（125.1 s、160.8 s、169.0 s、261.4 s）。

上限で止めた試合は、どれも両方のエンジンが上限まですべての判断で一致する。

- e4f-real の1試合（上限 50,000）：`p4-real-pass300-keep700-concede0-random` game 88（seed `0x72b1d7b75e7a9faa`）。実在のカードで初めての上限。136 ターン目（P1 の引くステップ）で、P1 の Kinnan, Bonder Prodigy と Basalt Monolith のマナのループ（タップとアンタップの1回ごとに {C} が1つ増える）を、ランダムの操縦者が選び続ける。プールは約 9.82 億の {C} になり、ループの短縮を何度も聞く。任意のループで、規則の問題ではない（Q55）。E4f の終わりの e4f-real に上限はなかったが、受け付けるカードが 113 枚から 128 枚に増え、試合が変わった。
- e4f の2試合、e4e の2試合、e4d の4試合、e4c の4試合、e4b の1試合は、それぞれの計画の Execution notes と同じ設定と種（Test Mirror と Test Bond のループ。Q55）。

### 速さと確かめ

- e2 の遅い設定（`p3-x100-land400-pass300-keep700-concede0-random`、`--threads 1`、論理 CPU 4 のマスク 0x10、交互、静かな機械）：6aed863 は 88.7 s と 88.1 s、64ea875 は 104.8 s と 106.3 s。どれも 313,251 判断、説明のつかないずれ 0。**比 0.838**（予算は 1.10 以下。E4f の終わりは 0.844）。8a のレビューの直しの後は測り直していない（直しが足したのは、スタックの一番上が `TAPPED_TRIGGERS` の誘発で、その源が戦場にあるときに、源のタップ状態を1回読むことと、源が離れたその誘発が一番上にある間だけ、記録した時からの mettle-core の出来事の記録を見ることだけ）。
- ゲートの時間（`--threads 16`、予算はない）：e4g 137.3 s、e4g-real 157.0 s、e4f-real 167.4 s。e3 はひとりで測り直して 367.3 s。
- 6aed863 で、`cargo fmt --all --check` と `cargo clippy --workspace --all-targets -- -D warnings` は通る。`cargo test --workspace` は Windows（カード DB あり）で 1,348 通過、0 失敗、4 無視。WSL（DB なし）も同じ数。cr-check は 8,296 の引用がすべて有効、リンクの確かめは出力が空。E4g は `expect(dead_code)` も `allow(dead_code)` も足していない。22d1a0c の直しの後、`cargo test -p mettle-core` は 883 通過、`cargo test -p mettle-parity` は 291 通過、0 失敗、3 無視、cr-check は 8,305 の引用がすべて有効。文書を書いた後（8c）の cr-check は 8,344 の引用がすべて有効、リンクの確かめは出力が空。

### 最後のレビュー

79e8f4e..e52063f を Opus が通して読んだ。判定は「直せばマージできる」で、Critical は 0、コードの誤りもない。Important は1つ（I-1：残した限界のうち、既知の違いが mettle-core の誤りを覆いうるもの（M8a-1、M8a-2、M6b-1）が、git の外の台帳にしかない）。Minor は m-1〜m-6（`suite.rs` の古いコメント、`snapshot.rs` の `old_source` の古い doc、分割秒の doc、状態のハッシュの版 12 のコメント、`CantActivate` の絞り込みの領域、CR 113.6b と 113.6m）。

- **R-F1**：最後の直しで、照合の任意の締め付け M6b-1（KD-26 の ChooseMana の形は mettle-core の選択肢が2つ以上）、M7b-3（上限で切った形の種類ごとの下限）と、テスト M8a-4（足りない否定）、M8a-8（「その後にアンタップしていない」が偽になる）も入れる。理由：この枝の「説明のつかないずれ 0」は KD の狭さに支えられ、どれも安い。誤りなら：ゲートの再実行 10 分ほど。ゲートのずれを拒む締め付けは外し、文書に書く。
- **R-F2**：M6c-1、m-5、known.rs の分割と重複、lower.rs の大きさは直しに入れず、持ち越しと Q55（E4h、E5）へ。理由：mettle-core の論理を変えるとすべてのゲートの再実行が要り、作り直しは次にそのファイルに触れる計画のもの。誤りなら：一つの計画だけ待つ。

直しは1回にまとめた。mettle-core はコメントだけを変え、論理は変えていない。

- 59ebde8：parity。KD-26 の `ChooseMana` の形は、mettle-core の選択肢が2つ以上であることを要る（M6b-1。mettle-core は1つの結果を聞かずに加える）。足りない否定（KD-29 の対象のある誘発、KD-27 の mettle-core だけの選択肢と、Cradle をタップする選択肢のない盤面。M8a-4）と、Test Reversal がアンタップしてから Test Channel Shoal が戻した Test Strongbox について `departed_tapped` が「タップ状態で離れた」と言わない runner のテスト（M8a-8）。KD-26 と KD-27 の doc に残る限界（M8a-1、M8a-2）。
- ccc89f1：コメントと CR の引用。手札で働く仕組み（`AbilityZone`、`works_from_here`）は「CR 113.6b、113.6m」、Channel と Spirit Guide のコストは CR 113.6m を引く（m-6、M8a-7）。分割秒の doc（m-3）、版 12 の欄の一覧（m-4）、`old_source` の doc（m-2）、`suite.rs` の使い道の制限を持つマナのコメント（m-1）。
- 続く文書のコミット：テスト戦略の KD-26、KD-27、KD-29 の項（I-1、M8a-8）、Q55 の m-5 の行（A6）、この計画の持ち越しの一覧と、この節。

M7b-3（上限で切った形の、種類ごとの使う量の下限）は試して外した。5つ目と6つ目の形の両方に入れると、e4g は同じ数だったが、e4g-real に説明のつかないずれが 1（`p4-real-greedy` game 32、Grim Monolith のアンタップの {4}）、e4f-real に 6（Mana Vault のアップキープの支払いが4つ、Basalt Monolith のアンタップ、Otawara の Channel）出た（e4g-real は 176 と 1、e4f-real は 170 と 6）。どれも、古い方のどの計画も、汎用のコストに要らない種類（Mana Vault や Grim Monolith の {C} など）を使う支払いで、下限は色のシンボルを表さない。R-F1 のとおり外し、KD-26 の doc とテスト戦略に書いた。

直した後のゲート（release、`--threads 16`、1つずつ）は、どれも説明のつかないずれが 0 で、判断の数、説明のついたずれとその KD ごとの数、上限で止めた試合は 22d1a0c と同じ。

| 組 | 試合 | 判断 | 説明のついたずれ | 上限で止めた試合 | 秒 |
| --- | --- | --- | --- | --- | --- |
| e4g | 3,460 | 3,335,094 | 425 | 0 | 128.5 |
| e4g-real | 800 | 3,080,892 | 177 | 0 | 160.4 |
| e4f-real | 800 | 3,155,459 | 176 | 1 | 166.4 |
| e4g-smoke | 120 | 52,618 | 7 | 0 | 1.8 |
| e4g-real-smoke | 40 | 113,425 | 10 | 0 | 6.5 |
| e4f-real-smoke | 40 | 129,403 | 7 | 0 | 12.5 |

KD-24 と KD-14 の照合は変えていないので、e4e は回し直していない。最後の確かめ（文書を書いた後）：fmt と clippy が通り、`cargo test -p mettle-core` は 883 通過、0 失敗、`cargo test -p mettle-parity` は 292 通過、0 失敗、3 無視（22d1a0c より1つ多いのは M8a-8 の runner のテスト）、cr-check は 8,378 の引用がすべて有効、リンクの確かめは出力が空。
