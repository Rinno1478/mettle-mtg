---
type: plan
status: complete
tags: [engine, fork]
updated: 2026-12-23
---

# エンジンのコアの作り直し E4c「置換効果と規則の常在型能力」 実装計画

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `mettle-core` に置換効果（CR 614、616）と、規則を変える常在型能力を入れる。入れるものは次のとおり。
- 戦場に出るときの置換：タップ状態で出る、カウンターを置いて出る、出るパーマネント自身の「代わりに」（CR 614.12）
- 引くことの置換と、その順の判断（CR 616.1）
- ステップを飛ばす、アンタップしない、打ち消されない、唱えられない、起動できない、クリーチャーが出ても誘発しない
- 裏向きの追放と知識（CR 406.3）

E4b の 107 枚に合成の IR カード 12 枚を加えた 119 枚のデッキで、古いエンジンと判断ごとに一致させる。

**Architecture:**
- **常在型能力と置換効果は、`FaceDef` に `StaticDef` と `ReplacementDef` として持つ。** 番号は印刷の能力の位置（古いエンジンの能力の番号と同じ）。
- **常在型能力は、聞かれるたびに戦場から読む。** `GameCards` が種類ごとの印を持ち、試合のカードに関係するものがなければ何もしない（設計 §5.6。キャッシュは E5）。
- **戦場に出るときの置換は、移動の流れの1か所（`move_object_with`）で行う**（設計 §5.4）。
  - 移動は結果の型 `MoveOutcome` を返す。
  - 「代わりに」の置換は、効果のタスクを積んで `Replaced` を返す。
- **引くことは、置換があるゲームでは再開できるタスク `Task::Draw` を通る。** 2つ以上の置換が当てはまれば、引く人に順を聞く（CR 616.1）。
- **適用した置換効果は、効果の文脈と引くタスクが運ぶ**（CR 614.5）。
- **照合は古いエンジンの順を写す**（設計 §4.2 の B1）。

**Tech Stack:** Rust 1.99.1 のワークスペース。mettle-core の依存は変えない（serde、smallvec、thiserror、rand_chacha 0.10、rand_core 0.10、mettle-types、mettle-cards）。mettle-parity の依存も変えない。

**Spec:** `docs/superpowers/specs/2026-12-09-engine-core-design.md` の §5.10 の 4 の3つ目の部分。次の節に従う。
- §5.4 の「領域の移動とオブジェクトの生成は1本の流れにする」「置換効果は一般の流れにする」「プレイヤーの規則の問い合わせと、フィルターの判定は1つずつにする」
- §5.2 の部品の表（オブジェクトの面の状態と知識）
- §5.6 のキャッシュ（印の置き場所）
- §5.7 の隠れた札の知識
- §6、§7

関係する計画は次のとおり。
- E4a の計画 `docs/superpowers/plans/2026-12-16-engine-e4a-creatures-combat.md`：決めたことの 1（E4 の分け方）、K1〜K11 は引き続き有効。
- E4b の計画 `docs/superpowers/plans/2026-12-21-engine-e4b-triggers-loops.md`：決めたこと、L1〜L14、Execution notes は引き続き有効。
- E3b（J1〜J13）、E3a（H1〜H16）、E2（G1〜G12）の計画。

E4c に回った課題は `docs/12 Open Questions.md` の Q55（「E4c」の項目）、Q47、Q54 にある。

## Global Constraints

- ADR-0004：判断の状態機械。
  - エンジンは合法な選択肢だけを出し、CR がプレイヤーに与える選択を黙って自動で決めない。断る選択肢は 0 番（設計 §3、§5.5）。
  - 選択肢が1つの判断は、古いエンジンと同じにする。たとえば次のとおり。
    - 引くことに当てはまる置換が1つだけなら、聞かずに適用する（M7）。
    - 戦場に出るときの置換の順は聞かない（決めたことの 7）。
- ADR-0005：試合の動きと出力のバイト列に、HashMap の反復順、浮動小数点、壁時計を使わない。
  - BTreeMap か並べた Vec を使う。
  - `mettle dev parity` の標準出力に時間を入れず、経過時間は標準エラーに `elapsed: <秒>s` と出す。
- CR の番号を引用し、`docs/_external/cr-lf.txt`（2026-06-19 版）で確かめる。`./target/release/mettle dev cr-check` が通ること。
- `unsafe` は使わない（ワークスペースで forbid）。
- ツールチェーンは 1.99.1。Windows（MSVC）と WSL の両方で通す。WSL では `CARGO_TARGET_DIR=$HOME/mettle-target` を使う。
- 手元のテストは `cargo test --workspace`。
  - `cargo fmt --all --check` と `cargo clippy --workspace --all-targets -- -D warnings` も通す。
  - 公開の型はすべて `Debug` を持つ。
  - テストでも `unwrap()` を使わない（`unwrap_or_else(|e| panic!("{e}"))`）。
- 古いエンジンは凍結する。`crates/kiln-engine` と `crates/mettle-policy` は変えない。`tests/fixtures/synthetic-ir-cards.yaml` も変えない（古いエンジンの `m3_test_set` とゴールデンが読む）。
- mettle-core が依存するのは mettle-types、mettle-cards、rand_chacha、rand_core、serde、smallvec、thiserror だけ。mettle-data、mettle-library、kiln-engine には dev-dependency でも依存しない（設計 §5.1）。
- 公開する API は、この計画の Interfaces に `pub` と書いたものと、E1〜E4b のものだけ（設計 §5.8）。
  - 状態の部品の項目は非公開にし、部品の外からは部品の `pub(crate)` の関数でしか変えない（設計 §5.2）。
  - 状態のハッシュは derive で取る。
- 実行中に文字列を比べない。常在型能力と置換効果の種類、フィルター、カードの名前の順は `lower` と `GameCards` で求めた値にする（設計 §5.3）。
- 二重の実装をしない（設計 §6 の 5）。
  - フィルターの判定は E2 からある1つの関数（`Game::matches`）を使う。常在型能力と置換効果のフィルターも、これを通す。
  - 唱えられるか、起動できるかは `check_action` の拒否の理由（`Refusal`）で決める。優先権の選択肢、マナ能力、支払いの計画は、同じ判定を通す。
  - 戦場に出ることは `move_object_with` を通す。トークンの生成（`create_tokens`）も、同じ置換の判定（決めたことの 6 の関数）を使う。
  - 「払えば」の支払いは、E3a からある `Eff::IfDoes` と `Eff::Unless` の手順を使う。
- カードの書き方（IR、`cards/defs` の YAML、シナリオの形）は変えない。
  - mettle-core のテストと mettle-parity は合成のカードだけを使う。
  - WotC、Scryfall、MTGJSON の内容はコミットしない。
- 古いエンジンの振る舞いのうち、CR に反し、照合で見えるものはまねない。
  - `crates/mettle-parity/src/known.rs` に、CR の根拠と再現するテストとともに載せる（設計 §5.9）。
  - E4c のカードで見えると分かっているものは KD-11 の1つ（決めたことの 16）。ほかにゲートで見つかったら、Task 9 の手順で足す。
  - 照合で見えない違いは、決めたことの 16 に書き、Q54 か Q55 に、それが見えるようになる計画とともに記録する（Task 9）。
- Accepted の ADR と矛盾させない。
  - vault の文書は frontmatter（`type`、`status`、`tags`、`updated`）と `[[リンク]]` を守る。
  - 見つけたことは `docs/12 Open Questions.md` に書く。
- `lower` の拒否の理由は `(plan E4)` のままにする（E4a の決めたことの 1）。
- 速さ：E4c の終わりで、e2 の遅い設定（`p3-x100-land400-pass300-keep700-concede0-random`、`--threads 1`）が、同じ機械で測った E3b の終わりの木（64ea875）より 10% を超えて遅くならないこと（Task 9）。
- ブランチ `feat/engine-e4c` を `main` から切り、タスクごとにコミットする。
  - push と PR は、ユーザーが頼んだときだけ行う。
  - コミットメッセージの最後に `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` を付ける。

## Review Focus

- **「代わりに」の効果が聞いている途中の投了。** Test Diamond 自身の「代わりに」の効果が `Optional { IfDoes }` か捨てるカードを聞いている間に、Diamond のコントローラーが投了する。
  - 期待：
    - Diamond の呪文はスタックからなくなり、効果のタスクも捨てられる（CR 800.4a）。
    - ほかの人の手番は続く。
  - テスト：Task 5 の `a_concession_during_diamonds_question_removes_the_spell`。
- **置換が置換を呼ぶ引くこと。**
  - P1 と P2 がそれぞれ Test Thief を持つ。P3 がドロー・ステップの外で引く。
  - 期待：
    - P1 か P2 の Thief が P3 の代わりに引かせる。その引くことに、もう一方の Thief が当てはまる。
    - 一度当てはめた Thief は、同じ引くことから続く出来事にもう当てはまらない（CR 614.5）。最後には誰かが実際に1枚引く。
  - テスト：Task 6 の `two_thieves_each_apply_once`。
- **空のライブラリから引くこと。**
  - 期待：
    - ライブラリが空でも置換は当てはまる（CR 614.11）。Test Maniac のコントローラーは負けずに勝つ。
    - Test Thief が置換した引くことでは、もとの人は引こうとしていない。だから CR 704.5b で負けない。
  - テスト：Task 6 の `maniac_wins_instead_of_drawing_from_an_empty_library`、`a_replaced_draw_from_an_empty_library_loses_nothing`。
- **支払いの途中の「起動できない」。**
  - 期待：Test Abolisher のコントローラーのターンには、相手は次のどちらも使えない。
    - アーティファクト、クリーチャー、エンチャントのマナ能力。優先権の選択肢からも、支払いの計画からも消える。
    - それらでしか払えない呪文。選択肢から消える。
  - テスト：Task 4 の `abolisher_removes_mana_sources_from_payment_plans`。
- **X が 0 の Test Ballista と、トークンのタップ状態。**
  - 期待：
    - X = 0 で唱えた Ballista は、カウンターなしで出て、状態起因処理で墓地に置かれる（CR 704.5f）。
    - Test Frost Orb のコントローラーの相手の下で出るクリーチャー・トークンは、タップ状態で出る（CR 111.2、614.1d。KD-11）。
  - テスト：Task 5 の `ballista_with_x_zero_dies`、`frost_orb_taps_an_opponents_creature_token`。

---

## 決めたこと（設計がこの段階について決めていないこと）

1. **E4c の範囲。**
   - 入れるもの：
     - 戦場に出るときの置換（タップ状態で出る、カウンターを置いて出る、出るパーマネント自身の「代わりに」）
     - 引くことの置換と、その順の判断
     - 規則の常在型能力（ステップを飛ばす、アンタップしない、打ち消されない、唱えられない、起動できない、クリーチャーが出ても誘発しない）
     - 裏向きの追放と知識
     - Q55 の E4c の項目のうち、決めたことの 17 で入れるとしたもの
   - 入れないもの（E4c で入れないもの、の節）：「出るに際して選ぶ」（決めたことの 3）、ほかの計画の機能が要るカード（決めたことの 2）、E4c のカードが使わない置換と常在型能力の種類（決めたことの 4）。
   - `lower` の拒否の理由は、E4 が終わるまで `(plan E4)` のままにする。
2. **E4c のカードは 119 枚。** 新しいプールの DefId は次の順に 0〜118。
   - 0〜106：E4b の 107 枚（同じ順）。
   - 107〜118：`tests/fixtures/synthetic-ir-cards.yaml` の次の 12 枚を、ファイルの順に。
     - Test Decay、Test Tapland、Test Frost Orb、Test Thief、Test Maniac、Test Abstainer
     - Test Vault、Test Diamond、Test Hoard Seer、Test Orb、Test Abolisher、Test Ballista
   - 119 以降：トークンの定義。E4b と同じく Treasure、Clue、Beast Token、Zombie Army Token の順。
   - 古いエンジンのプールでは、トークンの定義は作るカードの直後に置く（E4a の K8）。照合は `old_ids` で対応を取る（Task 8）。
   - E4c に入れないカード：
     - Test Scepter、Test Overseer：覚えた追放のほかに、コピーかプレイヤーのコントロールが要る（E4d）。
     - Test Mimic：コピー（E4d）と「対象になったとき」の誘発（E4e）が要る。
     - ほかの 20 枚は E4d か E4e の機能だけを使う（層、オーラと装備品、コピー、コントロール、統率者）。
   - E4b までの組（`e3`、`e3b`、`e4a`、`e4b` など）は今のカードのまま変えない。
3. **「出るに際して選ぶ」（CR 614.12）は E4d に回す。**
   - 理由は次のとおり。
     - 合成のカードに使うものがない。
     - 実在のカードで使うのは Utopia Sprawl（オーラ）と Talion, the Kindly Lord（数を選ぶ、呪文のフィルター）だけ。どちらも E4d か E4e の機能が要る。
     - 古いエンジンは、効果で戦場に出すとき、「出るに際して選ぶ」とオーラの付け先を同じ手順で聞く（M13）。E4d がオーラと一緒に、移動の途中で判断を出す仕組み（Q47 の再開できる移動）を1回で作る。
   - E4c の移動は、移動そのものの途中では判断を出さない。判断を出すのは、移動の前後のタスク（「代わりに」の効果、引くタスク）だけ。
   - Q47 と Q55 に書き直す（Task 9）。
4. **常在型能力と置換効果の定義。**
   - `FaceDef` は `statics: Vec<StaticDef>` と `replacements: Vec<ReplacementDef>` を持つ。
   - それぞれの `slot` は、印刷の能力の中の位置（`AbilitySlot::Printed(i)`）。古いエンジンの能力の番号（`def.abilities` の位置）と同じ（M1）。
   - `lower` が変換するもの（それ以外は拒否する。理由は M1 の表）：

| IR | 変換先 | 条件 |
| --- | --- | --- |
| `static: rule: cant_be_countered` | `RuleStatic::CantBeCountered` | 条件なし |
| `static: skip_step { who, step: draw }` | `RuleStatic::SkipDraw { who }` | 条件なし |
| `static: doesnt_untap(f)` | `RuleStatic::DoesntUntap(f)` | 条件なし |
| `static: rule: creatures_entering_dont_trigger` | `RuleStatic::CreaturesEnteringDontTrigger` | 条件なし |
| `static: cant_cast { who, spells }` | `RuleStatic::CantCast { who, spells }` | 条件なしか `your_turn` |
| `static: cant_activate { who, sources }` | `RuleStatic::CantActivate { who, sources }` | 条件なしか `your_turn` |
| `replacement: would_enter(f), instead: enters_tapped` | `Replacement::EntersTapped(EnterFilter)` | 条件なし |
| `replacement: would_enter(this), instead: enters_with_counters` | `Replacement::EntersWithCounters { counter, amount }` | 条件なし |
| `replacement: would_enter(this), instead: <効果>` | `Replacement::EnterInstead(Eff)` | 条件なし。土地でない |
| `replacement: would_draw { by, except_first_in_draw_step }, instead: <効果>` | `Replacement::Draw { .. }` | 条件はどれでも（効果の条件と同じ変換） |
| 効果 `exile { what, face_down: true }`（`remember` なし） | `Eff::Exile` の `face_down` | — |

   - 拒否するもの（理由の文字列は `(plan E4)` で終わる）：
     - 条件付きの「タップ状態で出る」（チェックランド）、ほかのパーマネントの「代わりに」（Containment Priest）、`would_go_to_graveyard`（Rest in Peace）、`would_find_while_searching`、土地の「代わりに」（ショックランド）、`enter_as_copy`
     - `your_turn` 以外の条件を持つ常在型能力
     - 上の表にない常在型能力（層、プレイヤーの規則、コストの増減、`rule` のほかの種類）
     - 「出るに際して選ぶ」（決めたことの 3）、覚えた追放（`remember`）
5. **常在型能力は、聞かれるたびに戦場から読む。**
   - `Game::rule_statics()` は、戦場の順 × 能力の位置の順に、条件が真の `(source, controller, &RuleStatic)` を返す。条件 `your_turn` は、発生源のコントローラーがアクティブ・プレイヤーのとき真。
   - 古いエンジンは規則の常在型能力をキャッシュし、層の世代が変わるときにだけ作り直す（M10）。E4c が許す条件は `your_turn` だけで、ステップの始めごとに作り直されるので、毎回読んでも同じ結果になる。
   - ほかの条件（`ThisTapped`、ライフなど）でキャッシュが古くなる問題は、それを持つ実在のカードの計画（E4e）で決める。Q55 に書く。
   - `GameCards::static_kinds()` が、試合のカードの常在型能力と置換効果の種類の印（`StaticKinds`）を持つ。印がなければ `rule_statics()` は空を返し、移動と引くことは今の速い道を通る（設計 §5.6）。
6. **戦場に出るときの置換は、移動の流れの1か所で行う**（設計 §5.4、Q47）。
   - `move_object_with(req, applied) -> MoveOutcome`。`move_object(req)` は `move_object_with(req, &[])`。
   - `MoveOutcome` は次のどれか。
     - `Moved(ObjectId)`
     - `Replaced`：「代わりに」の効果を積んだ
     - `Gone`：オブジェクトがない
     - `Refused`：規則がしない移動（スタックへの唱える以外の移動など）
   - `to == Battlefield` のときの順（M3〜M5）：
     1. 入るカードの `EnterInstead` が `applied` になければ、`Event::Replaced` を記録し、その効果を効果のタスクとして積んで `Replaced` を返す（CR 614.1a、614.6）。オブジェクトはもとの領域に残る（スタックの呪文なら、スタックの項目も残る）。
     2. オブジェクトを移す（今の `move_object` の手順）。新しいオブジェクトは、入るコントローラーと定義の特性を持つ（CR 614.12。E4c には層がない）。
     3. タップ状態で出る：入るカードの `EntersTapped(This)` と、戦場のパーマネントの `EntersTapped(Other(f))`（`f` は、そのパーマネントのコントローラーを「あなた」として、新しいオブジェクトに当てる）。`Tapped` の出来事は記録しない（M4）。
     4. カウンターを置いて出る：入るカードの `EntersWithCounters`。量の X は `req.x`（呪文が解決して出るときは、その呪文の X。CR 107.3m。ほかは 0）。`CountersPut` を記録する。
     5. `ZoneChange` を記録する（ここで誘発を調べる。E4b の決めたことの 6）。
   - トークンも、生成するときに 3 を通す（CR 111.2、614.1d）。古いエンジンは通さない（M6）。これは照合で見えるので KD-11 にする（決めたことの 16）。
   - タップ状態で出るかどうかを、入るコントローラーで判定する（CR 110.2、614.12）。古いエンジンは移動の前のコントローラーで判定する（M4）。E4c のカードでは、トークンを除いて両者が同じになるので、照合では見えない。
   - カウンターを置いて出ることは、トークンでないすべての入り方に当てる（CR 614.1c、122.6）。古いエンジンは呪文の解決のときだけ当てる（M5）。E4c のカードは X の量だけで、ほかの入り方では X = 0 なので、照合では見えない。
7. **置換の順の判断（CR 616.1）。**
   - 戦場に出るとき：判断を出さない。
     - E4c のカードで、1つの入る出来事に2つ以上の置換が当てはまるのは、タップ状態で出るとカウンターを置いて出るの組だけ（Test Frost Orb のコントローラーの相手が唱えた Test Ballista）。この2つはどの順に当てても結果が同じ。
     - 「代わりに」が当たる Test Diamond はクリーチャーでないので、ほかの置換は当たらない。
     - だから決まった順（決めたことの 6）で当てる。古いエンジンも聞かない（M3）。
     - 順で結果が変わる種類（コピーとして出る、コントロールを変えて出る。CR 616.1b、616.1c）は、それを持つ計画（E4d、E4e）で判断を足す。Q55 に書く。
   - 引くこと：当てはまる置換が2つ以上なら、引く人に `ChooseReplacement` を聞く（CR 616.1、616.1e）。1つなら聞かずに当てる（M7）。
8. **適用した置換効果（CR 614.5、616.1f）。**
   - `ReplacementRef { source: ObjectId, ability: AbilityRef }`。
   - `EffectCtx.applied: SmallVec<[ReplacementRef; 1]>`。置換の効果の文脈は、もとの `applied` に自分を足したものを持つ（M7、M3）。
   - その効果の中の移動と引くことは、`applied` を引き継ぐ。だから Test Diamond の効果の中の「これを戦場に出す」は、同じ置換にもう一度かからずに出る。
9. **引くことの置換**（CR 614.11、121.2。M7）。
   - `Task::Draw(DrawTask { player, applied })` が1枚の引くことを表す。
   - ターンの引くこと（CR 504.1）：`StaticKinds` に引くことの置換があれば `Task::Draw` を通る。なければ今の `draw()` のまま。
   - 効果の引くこと：1枚ずつ、そのとき当てはまる置換があれば `Task::Draw` を積み、残りの枚数は、置換が終わってから続ける（CR 614.11a）。
   - 当てはまるかの判定：
     - 戦場の順 × 能力の位置の順に、`Replacement::Draw { by, .. }` を見る。
     - `by` は、置換の発生源のコントローラーから見た、引く人。
     - `applied` にあるものは除く。
     - `except_first_in_draw_step` なら、それがドロー・ステップの最初の引くことのときは除く。
     - 条件は、置換の文脈で調べる。
   - 「ドロー・ステップの最初の引くこと」は、実際に1枚引いたときにだけ使い切る（M7）。置き換えられた引くことと、空のライブラリから引こうとしたことは、使い切らない。
   - 置換を当てると `Event::Replaced` を記録し、もとの引くことは起きない（CR 614.6）。置換の効果を効果のタスクとして積む。そのコントローラーは発生源のコントローラー、「誘発した人」は引く人。
   - 空のライブラリでも当てはまる（CR 614.11）。置換されなかった引くことだけが、空のライブラリで「引こうとした」になる（CR 704.5b）。
10. **ステップを飛ばすことと、アンタップしないこと。**
    - アップキープが終わるとき（`end_step`）、アクティブ・プレイヤーが `SkipDraw` を持つ（`who` が発生源のコントローラーから見て合う）なら、ドロー・ステップを飛ばす（CR 614.1b、614.10。M8）。
      - ステップが丸ごとなくなる。`StepBegan { Draw }` も、引くことも、優先権もない。
      - E4a からある `skip_steps` を使う。
    - アンタップ・ステップ（CR 502.3）では、`DoesntUntap` の当たるパーマネントをアンタップしない（M8）。
      - `this` なら発生源だけ。ほかは、発生源のコントローラーを「あなた」としてフィルターに合うもの。
      - アンタップしないものには `Untapped` を記録しない。判断はない。
11. **打ち消されない**（CR 113.6g、101.2。M9）。
    - 打ち消す効果（`counter`）は、対象の呪文の定義が `CantBeCountered` を持てば何もしない。出来事もない。呪文はスタックに残る。
    - 「払わなければ打ち消す」は、払う人に今までどおり聞く（M9）。払うかどうかの選択は CR が与えるもので、打ち消されない呪文でも払える。だから CR からのずれではない。
12. **唱えられない、起動できない**（CR 101.2、601.3。M10）。
    - `Refusal::CantCast { source }` と `Refusal::CantActivate { source }` を足す。
    - `check_action` は、唱える行動に `CantCast` を、マナ能力でない起動に `CantActivate` を返す。
    - `mana_refusal`（マナ能力）と `mana_sources`（支払いの計画）も `CantActivate` を見る。支払いの計画と `PayMana` の選択肢から、その発生源が消える。
    - mettle-core には、効果で唱える手順（古いエンジンの `can_cast_free`）がまだない。それを入れる計画が `cast_blocker` を通す。Q55 に書く。
    - `CantActivate` の `sources` は、戦場のパーマネントにだけ当てる（CR 109.2）。古いエンジンは領域を見ないので、手札のカードの能力も止める（M10）。手札の能力は `lower` が拒否する（E3b の決めたことの 1）ので、照合では見えない。Q55（E4e）に書く。
    - マナ能力の例外はない（Test Abolisher の文面のとおり）。
13. **クリーチャーが出ても誘発しない**（Test Orb。CR 604.1、603.6a。M11）。
    - 誘発の検出（`detect.rs`）で、`TriggerWhen::Enters` の誘発は、出たオブジェクトが今クリーチャーで、戦場に `CreaturesEnteringDontTrigger` があれば合わない。
    - 出来事は `ZoneChange`（戦場へ）と `TokenCreated` の両方。発生源のコントローラーは見ない。
14. **裏向きの追放と知識**（CR 406.3、400.7。M12）。
    - `MoveRequest` に `face_down: bool` を足す。追放への移動で真なら、新しいオブジェクトは `FaceState.face_down = true` で、知識の `identity` は空（誰も見ていない）。
    - 追放を離れると、新しいオブジェクトになるので表向きに戻る（CR 400.7）。
    - ビュー：
      - 裏向きのオブジェクトは、知らないプレイヤーには中身を見せない。`can_see` と `object()` は、公開の領域でも、裏向きなら知識の `identity` だけで決める。
      - 領域の一覧（`zone()`）には ID を出す（古いエンジンの `PlayerView::exile()` と同じ）。裏向きのカードが追放にあることは、誰でも知っている。
    - ビューの監査（`audit_view`。Q55 の E4c の項目）：「見てよい」の判定を2つに分ける。
      - 中身を見せてよいか：公開の領域でも、裏向きのものは知識の `identity` が要る。
      - 一覧に出してよいか：公開の領域なら、裏向きでもよい。
      - `differential_from` が入れ替えるのは、中身を見せてはいけないもの。だから裏向きの追放も入れ替えの対象になる。
    - 照合の要約：両方のエンジンで、裏向きの追放は名前の代わりに同じ印（`"(face down)"`）を出す（Task 8）。
15. **同時に戦場に出るもの**（E4b の L14 の (2)）は古いエンジンを写す。
    - まとめての移動でも1つずつ出し、それぞれの `ZoneChange` で誘発を調べる（M13）。
    - E4c のカードでは、クリーチャーを同時に出す効果がないので見えない。実在のカード（全体を戦場に戻すもの）の計画（E4e）で直す。Q55 に残す。
16. **照合で見える、見えない、古いエンジンの CR からのずれ。**
    - 照合で見えるもの：**KD-11**。
      - Test Frost Orb のコントローラーの相手の下でクリーチャー・トークンが出るとき、古いエンジンはタップしない（M6）。
      - そうしたトークンを作るのは、Test Beast Gift（対象のアーティファクトのコントローラーが Beast を得る）と、Test Muster の増員（Zombie Army）。
      - CR 111.2 でトークンは戦場に出る。だから CR 614.1d の「出る」置換が当たる。
      - 違いは、トークンが出た直後の要約のタップ状態に出る。Task 8 で KD-11 として載せる。
    - ほかにゲートで見つかったものは、Task 9 の手順で決めたことに書き足してから known.rs に載せる。番号は 12 から振る。
    - 照合で見えないものは、次のとおり扱う。Task 9 で Q54 か Q55 に、見えるようになる計画とともに記録する。
      - CR どおりにするもの：
        - タップ状態で出るかを、入るコントローラーで判定する（決めたことの 6）
        - カウンターを置いて出ることを、トークンでないすべての入り方に当てる（決めたことの 6）
        - 起動できないことを、戦場のパーマネントにだけ当てる（決めたことの 12）
      - 写すもの：
        - 同時に出るものを1つずつ扱う（決めたことの 15）
        - 戦場に出るときの置換の順を聞かない（決めたことの 7。E4c の種類では結果が同じ）
        - 「ドロー・ステップの最初の引くこと」の数え方（決めたことの 9。カードの文面のとおりで、CR のずれではない）
      - 入れないもの（`lower` が拒否する）：決めたことの 4 の拒否の一覧と、決めたことの 3。
17. **Q55 の E4c の項目と、E4b の最終レビューの残りの扱い。**
    - `Runtime::leaving` が、判断を待っている間は空であること：Task 1 で不変条件に足す。
    - `move_object` の結果の型：Task 1（`Moved`、`Gone`、`Refused`）と Task 5（`Replaced`）。
    - トークンが置換効果なしで出ること：CR どおりにし、KD-11（決めたことの 16）。
    - 公開の領域の隠したオブジェクトとビューの監査：Task 7。
    - 「出るに際して選ぶ」：E4d（決めたことの 3）。
    - 覚えた追放：E4d（Test Scepter、Test Overseer と一緒に）。
    - コストを払えるかでの `LifeCantChange`：E4d（プレイヤーの規則と Test Shelter と一緒に）。
    - 同時に戦場に出るもの：決めたことの 15。
    - E4b の最終レビューの残りと Q55 の「Before the switch」：
      - ループの分岐の単体テスト（CR 732.3 の複数の選ぶ人、タフネスのカウンターの拒否、ステップが変わるときの消去、HISTORY の上限）：Task 1。
      - 記録を切った試合での誘発の検出のテスト：Task 1。
      - `Runtime` のキャッシュは状態から導けるものだけ、という設計の注記：Task 1。
      - `zone_move.rs` の古い印（「E2+: the created-object event」）：Task 5 で書き直す。
      - `triggered_abilities_lower_and_number_from_one` を強くする：Task 2。
18. **ハッシュの版を 7 にする。**
    - Task 5（`EffectCtx.applied` を足す）で `STATE_HASH_VERSION` を 7 に上げ、固定の値を書き直す。
    - 後のタスクは、同じ版のまま値を書き直す。
    - ループの鍵（E4b の決めたことの 18）は、新しい項目を古いエンジンと同じく含める：`EffectCtx.applied`、`DrawTask.applied`、面の状態の `face_down`（kiln `loops.rs:166-178` は `face_down`、タスクとその `applied` を含む）。
19. **照合が記録するもの。**
    - 新しい判断 `ChooseReplacement` を写しで比べる（`DecisionDetail::ChooseReplacement`）。発生源のオブジェクトと能力の番号の並び。
    - 要約の追放の一覧で、裏向きのものは `"(face down)"` を出す（決めたことの 14）。
    - ほかに要約の項目は足さない。
20. **速さ。** 常在型能力と置換効果の判定は、`StaticKinds` の印がないゲームでは何もしない。e2 の遅い設定のカードには常在型能力も置換効果もないので、時間はほとんど変わらないはず。Task 9 で測る。

## 古いエンジンの振る舞い（写すもの）

行番号は `crates/kiln-engine/src` のもの。略号は次のとおり：「R」`replacement.rs`、「En」`engine.rs`、「E」`effects.rs`、「Cd」`card.rs`、「Cs」`cast.rs`、「M」`mana.rs`、「Ly」`layers.rs`、「Tr」`triggers.rs`、「Ct」`counters.rs`、「V」`view.rs`、「Lp」`loops.rs`、「Sp」`support.rs`。G1〜G12、H1〜H16、J1〜J13、K1〜K11、L1〜L14 は変わらない。この節に RNG を引く所はない。

**M1. 受け付ける形**（Sp:139-149、484-510、546-595）
- 置換効果：

| 出来事 | 代わりに | 条件 | 古いエンジン | E4c |
| --- | --- | --- | --- | --- |
| `WouldEnter(any)` | `EntersTapped` | なし | 受け付ける | 変換する |
| `WouldEnter(this)` | `EntersTapped` | あり | 受け付ける（チェックランド） | 拒否 `a conditional "enters tapped" (plan E4)` |
| `WouldEnter(other)` | `EntersTapped` | あり | 拒否 | 拒否 |
| `WouldEnter(this)` | `EntersWithCounters` | なし | 受け付ける | 変換する |
| `WouldEnter(this)` | ほかの効果 | なし | 受け付ける | 土地でなければ変換する。土地は拒否 `"instead" as a land enters (plan E4)` |
| `WouldEnter(other)` | `Exile{One(Triggering)}` | なし | 受け付ける | 拒否 `replacing other permanents entering (plan E4)` |
| `WouldDraw` | どれでも | どれでも | 受け付ける | 変換する |
| `WouldGoToGraveyard` | `Exile{One(Triggering)}` | なし | 受け付ける | 拒否 `replacing a move to a graveyard (plan E4)` |
| `WouldFindWhileSearching` | どれでも | — | 受け付けるが実行しない（M14） | 拒否 `replacing what a search finds (plan E4)` |

- 常在型能力：`SkipStep` はドロー・ステップだけ（ほかは "skipping a step other than the draw step"）。`DoesntUntap` と `SkipStep` は条件なしだけ。規則の常在型能力（Ly:283-307 の `is_rule_static`）は条件付きでもよい。`Rule(CantBeCountered)` と `Rule(MayCastFromExile)` は条件なしだけ。
- 能力の番号は `def.abilities` の位置（印刷の能力の位置と同じ）。

**M2. プールの印**（Cd:979-998、1360-1378）
- `has_replacements`、`has_zone_replacements`、`has_rule_statics` は、それを持つ定義がプールにあるときだけ真。偽なら、読む所はどれも「何もない」を返す。速い道でしかない。
- `has_replacements` が真なら、ターンの引くことはいつも `Task::Draw` を通る（En:1787-1803）。当てはまる置換がなくても通る。判断は増えない。

**M3. 出るパーマネント自身の「代わりに」**（R:229-276）
- `enter_instead(def)`：定義の印刷の能力で、最初の `WouldEnter{this}` のうち、代わりの効果が `EntersTapped` でも `EntersWithCounters` でもないもの。
- `replace_entering(id, controller, applied)`：
  - その置換が `applied` にあれば何もしない。
  - なければ `replacement_ctx(r, controller, controller, applied)` で文脈を作る（R:77-95。`triggering_player = controller`、`applied` に `r` を足す）。`triggering_object = id`。
  - `Event::Replaced { source: id, def, ability }` を記録し、効果全体を `Task::Effect` として積み、移動はしない。
- 呼ばれる所：
  - 土地のプレイ（En:2248）
  - パーマネント呪文の解決（En:2368）
  - 効果で戦場に出す `place`（E:2796-2800。`ctx.applied` を渡す）
  - 呼ばれない所：`return_attached`、`AfterPick::EnterAsCopy`、トークン。
- 解決のとき：
  - `Resolved` を記録してから `Replaced` を記録する。
  - スタックの項目は外さない（`resolve_top` は En:2369 で戻る）。効果が聞いている間、呪文はスタックにあり、照合の要約にも出る。効果がオブジェクトを動かすと、`detach` が項目を外す（En:883-886）。
- 効果の中の `move {this, battlefield}` は `place` から `replace_entering` に来るが、`applied` に `r` があるので本当に動く（CR 614.5）。
- 戦場に出るときの順（判断はない）：
  1. 「出るに際して選ぶ」
  2. Grafdigger's Cage とオーラの付け先
  3. 出るパーマネント自身の「代わりに」
  4. `move_object_with` の中：統率者の行き先 →「代わりに追放」→ フラッシュバックの追放 → タップ状態で出る → 呼んだ側の処理（コントローラー、`BattlefieldTapped`、カウンター、コピー）→ 忠誠度
- Test Diamond の質問は `Optional { IfDoes }`（「No」「Yes」、cr 608.2d、発生源はスタックの呪文）と、捨てる土地の選択。

**M4. タップ状態で出る**（R:197-225。En:950-953 からだけ呼ぶ）
- `to == Battlefield` の `move_object_with` で、`has_replacements` のとき、古いオブジェクトを外して解放した後、新しいオブジェクトを作る前に調べる。結果は `GameObject.tapped` に入る。
  - `Tapped` の出来事も `Replaced` の出来事も記録しない。
- 渡すコントローラーは移動の前のもの（En:946-949）。スタックからなら唱えた人、手札、ライブラリ、墓地からならオーナー。
- 自分の能力：定義の印刷の `WouldEnter{this}` + `EntersTapped`。条件は解放した古いオブジェクトで調べる（E4c は条件付きを拒否する）。
- ほかのパーマネント：戦場の順に、`abilities_of`（層の後）の条件なしの `WouldEnter{!this}` + `EntersTapped` で、`def_matches(def, controller, f, o.controller)` が真のもの。
  - `def_matches`（Tr:86-130）は、古い定義の印刷のタイプ行と、タイプ、サブタイプ、特殊タイプ、色、コントローラー、トークンだけを見る。

**M5. カウンターを置いて出る**（En:2372-2403。パーマネント呪文の解決のときだけ）
- 解決する呪文の印刷の定義で、最初の `WouldEnter{this}` + `EntersWithCounters`。量は `EffectCtx::new(AbilityRef{def, ability: 0}, new, controller)` に `ctx.x = item.x` を入れて求める。
- 移動の中の呼んだ側の処理で、コントローラーを決めた後、`ZoneChange` を記録する前に置く。`add_counters` が `CountersPut` を記録する（Ct:57-61）。
  - 出来事の順は `Resolved`、`CountersPut`、`ZoneChange`。
- ほかの入り方（効果の `place`、土地のプレイ、トークン、「代わりに」が当たったとき）では置かない。

**M6. トークン**（Ct:107-137、E:3300-3329）
- `create_tokens`：トークンごとに、タップしていない状態で戦場に作り、コントローラーはオーナー、`TokenCreated` を記録する。
- 「代わりに追放」、タップ状態で出る、「出るに際して選ぶ」、「代わりに」、カウンターを置いて出る、忠誠度のどれも当てない。
- だから Test Frost Orb は相手のトークンをタップしない（CR 111.2、614.1d に反する。KD-11）。

**M7. 引くことの置換**（R:100-190、En:1787-1803、E:3207-3224、V:413-416）
- ターンの引くこと：`Priority` を先に積み、`has_replacements` なら `Task::Draw(DrawTask { active, applied: [] })` を積む。当てはまるものがなくても積む。
- 効果の引くこと：
  - 1枚ずつ、`draw_replacements(p, ctx.applied)` が空でなければ、残りの枚数を `Frame::Draws{left}` に積み、`Task::Draw { p, ctx.applied }` に譲る（CR 614.11a）。
  - 空なら `draw()`。
- 最初の手札とマリガンの引き直しは `draw()` を直接呼ぶ（En:1293、1654）。
- `draw_task_step`（R:145-169）：
  - 引く人がもういなければ何もしない。
  - 当てはまるものが 0 なら `draw()`（統率者の質問は照合の試合にない）。
  - 1 なら当てる。
  - 2 以上なら `ChooseReplacement` を聞く。
- `draw_replacements(p, applied)`（R:100-143）：
  - 戦場の順 × `abilities_of` の順に、`WouldDraw{by}` で `player_rel(by, 発生源のコントローラー, p)` が真のもの。
  - 除くもの：
    - `applied` にあるもの
    - `except_first_in_draw_step && first_in_draw_step` のもの。`first_in_draw_step` は `p == active && step == Draw && !drew_in_draw_step`。
  - 条件は `replacement_ctx(r, 発生源のコントローラー, p, applied)` で調べる。ライブラリの枚数は見ない（CR 614.11）。
- `ChooseReplacement { options: Vec<(ObjectId, DefId, u8)> }`：
  - 決める人は引く人、cr は「616.1」。選択肢の順は `draw_replacements` の順。
  - 表示は `"Apply {name} ability {ability+1}"`（V:413-416）。だから2つの Test Thief の選択肢は同じ文字列になる。
  - 答えると一覧を求め直し、その番号のものを当てる（R:171-176）。`Task::Draw` は判断の下に積み直してある。
- `apply_draw_replacement`（R:180-190）：
  - 効果のコントローラーは発生源のコントローラー。
  - `Replaced` を記録し、代わりの効果を積む。引くことはしない（CR 614.6）。
- 効果の中の新しい引くことは、`applied` を引き継ぐ（E:3216-3219）。
- `draw()`（En:1056-1080）：
  - ライブラリが空なら `drew_from_empty = true`（状態起因処理 704.5b）。出来事はなく、`drew_in_draw_step` も変えない。
  - 空でなければ `drew_in_draw_step` を立て、一番上のカードを手札に移し、`Drew{first_in_draw_step}` を記録する。
  - `drew_in_draw_step` はターンの始めに戻る（En:1713）。

**M8. ステップを飛ばす、アンタップしない**（R:59-73、620-645、En:1745-1786、1840-1842）
- `statics()`：戦場の順に、`abilities_of` の条件なしの常在型能力。毎回求める。
- `skips_step(active, Draw)`：アップキープを離れるとき（En:1841）に調べ、真なら次はメイン・フェイズ。
  - ドロー・ステップの `StepBegan`、引くこと、優先権、誘発がすべてなくなる。
  - 置換の仕組みは使わない（`ChooseReplacement` も `Replaced` もない）。
  - マナはアップキープの終わりにいつもどおり消える。
- アンタップ・ステップの順（En:1745-1786）：
  1. 効果のプレイヤーの規則を消す
  2. フェイズ・イン
  3. アクティブ・プレイヤーがゲームにいれば `untap_exempt()`
  4. ほかの人のアンタップ・ステップにアンタップする人
  5. 戦場の順に、タップしていて（コントローラーがアクティブで除外されていない、またはコントローラーが 4 の人）のもの
  6. それぞれ `tapped = false`、`Untapped` を記録
- `untap_exempt()`（R:628-645）：`DoesntUntap{this}` なら発生源。ほかは、常在型能力のコントローラーを「あなた」、発生源を「これ」としてフィルターに合う戦場のパーマネント。

**M9. 打ち消されない**（E:2902-2923、Cd:616-626、E:1167-1179）
- `counter_to`：次のどれかなら何もしない（`None` を返し、出来事もない）。
  - オブジェクトがスタックにない
  - スタックのオブジェクトの定義が `cant_be_countered()`（CR 113.6g）
  - ほかに3つの判定がある（`uncounterable`、`static_uncounterable`、効果のプレイヤーの規則）。E4c のカードは使わない。
- 打ち消されない呪文を対象にすることは合法。
- 「払わなければ」（`Effect::Unless`）は、払えるなら `Optional{PayUnless}` を払う人に聞く。断ったときの打ち消しは何もしない。

**M10. 唱えられない、起動できない**（R:324-336、402-427、556-564、Ly:652-699、Cs:538-564、587、M:420、623）
- 規則の常在型能力は `LayerState.rules` にキャッシュする。
  - 戦場の順 × 能力の位置の順。層の後の能力とコントローラーで、条件が真のもの（Ly:652-691）。
  - 層の世代ごとに作り直す。世代は、領域の移動ごと、ステップの始めごと（En:1738）などで進む。タップやライフでは進まない。
- `cast_allowed(p, card)`（R:402-427）：`CantCast{who, spells}` が `player_rel(who, 常在型能力のコントローラー, p)` で、`matches_filter(card, spells, 常在型能力のコントローラー, Some(source))` なら止める。
  - 呼ぶ所：優先権のすべての `Cast`（手札、統率領域、墓地、追放）と、解決の途中で唱えること（`can_cast_free`）。
  - 唱え始めるときだけ調べる（CR 601.3）。
- `activation_allowed(p, object)`（R:556-564）：`CantActivate{who, sources}` が同じ形で合えば止める。マナ能力の例外はない。
  - 呼ぶ所：`can_activate`（マナ能力でない起動）、`can_activate_mana`（優先権の `ActivateMana`）、`mana_sources`（`PayMana` の計画、`ManaStep` の手順、払えるかの判定）。
  - `matches_filter` は領域を見ないので、`types: [creature]` は手札のクリーチャー・カードの能力も止める（CR 109.2 に反する。手札の能力は E4c で拒否するので見えない）。
- 選択肢は消える。選んだ後に断ることはない。
- 優先権の選択肢の順は変わらない（消えるだけ）。

**M11. クリーチャーが出ても誘発しない**（Tr:359-376、R:609-617）
- `trigger_hit` で、`Enters` の誘発（`AnyOf` の中も）が `ZoneChange{to: Battlefield}` か `TokenCreated` に合ったとき、`entering_triggers(id)` が偽なら合わない。
  - `entering_triggers(id)`：出たオブジェクトが（層の後で）クリーチャーで、キャッシュに `CreaturesEnteringDontTrigger` があれば偽。コントローラーは見ない。
- `log` の中の `match_triggers` で、出来事を記録するときに調べる。`ZoneChange` 自体は記録する。

**M12. 裏向きの追放**（E:2837-2867、En:937-939、V:481-493）
- `face_down: Vec<ObjectId>`：「誰も見られない」。
  - `exile_all` で `face_down` なら足す。
  - オブジェクトが追放を離れると外す。
  - プレイヤーがゲームを離れても掃除しない（世代つきの ID なので混ざらない）。
- `PlayerView::can_see` は、裏向きの追放をすべての人から隠す（追放した人からも。CR 406.3）。`PlayerView::exile()` は ID を並べる。
- 照合の `PublicSummary.exile` は、今は裏向きのものも名前で出す（`crates/mettle-parity/src/snapshot.rs:947`）。
- ループの鍵とハッシュは `face_down` を含む（En:654-659、Lp:176-177）。

**M13. まとめて戦場に出す**（E:1016-1067）
- `Frame::Place { ids }` の順：
  1. 統率者の質問
  2. `ids` の順で最初の「出るに際して選ぶ」（答えるごとにやり直す）
  3. 付け先が2つ以上あるオーラの付け先
  4. オーラを先に並べ替える
  5. `place` を1つずつ
- それぞれの移動が自分の `ZoneChange` を記録し、それぞれで誘発を調べる。後のものは、先に出たものを戦場で見る（E4b の L14 の (2)）。

**M14. 照合で見える、見えないずれの一覧**（この計画の決めたことの 16 の材料）
- 見える：(a) トークンに置換を当てない（M6。KD-11）。
- 見えない（E4c のカードでは起きない）：
  - (b) カウンターを置いて出るのは呪文の解決だけ（M5）
  - (c) タップ状態で出るかを、移動の前のコントローラーと印刷のタイプ行で判定する（M4）
  - (d) 出るパーマネント自身の「代わりに」は、層を見ずに印刷の定義を読む（E4d で層が来るまで同じ）
  - (e) 条件付きの「タップ状態で出る」の条件を、解放したオブジェクトで調べる（E4c は拒否する）
  - (f) 戦場に出るときの置換の順を聞かない（決めたことの 7）
  - (g) 土地のプレイと `return_attached` は、`ZoneChange` の後でコントローラーを決める（E4c に該当なし）
  - (h) `return_attached` と `EnterAsCopy` は「代わりに」を通らない（E4c に該当なし）
  - (i) 常在型能力の `PlayerRule` のうち4種類しか効かない（E4c は拒否する。E4d）
  - (j) Opposition Agent の置換を、IR を読まずに決め打ちで行う（E4c は拒否する。E4d）
  - (k) 起動できないことを手札のカードにも当てる（M10）
  - (l) 解決の途中で唱えることが分割秒を見ない（Q55 の分割秒の項目と一緒に E4e）

## ファイルの構成

| ファイル | 役割 |
| --- | --- |
| `crates/mettle-core/src/card/mod.rs` | `StaticDef`、`RuleStatic`、`ReplacementDef`、`Replacement`、`EnterFilter`、`StaticKinds`、`FaceDef::statics`・`replacements`、`GameCards::static_kinds` |
| `crates/mettle-core/src/card/lower_static.rs`（新） | 常在型能力と置換効果の変換と拒否（lower.rs をこれ以上大きくしない） |
| `crates/mettle-core/src/card/lower.rs`、`lower_effect.rs`、`effect.rs` | 新しい能力の振り分け、`Eff::Exile` の `face_down` |
| `crates/mettle-core/src/procs/statics.rs`（新） | `rule_statics`、`skips_draw`、`untap_exempt`、`cast_blocker`、`activation_blocker`、`entering_triggers` |
| `crates/mettle-core/src/procs/replace.rs`（新） | `ReplacementRef`、入るときの置換、引くことの置換、`DrawTask` |
| `crates/mettle-core/src/procs/zone_move.rs` | `MoveOutcome`、`move_object_with`、`MoveRequest` の `x` と `face_down`、トークンのタップ状態 |
| `crates/mettle-core/src/procs/turn.rs` | ドロー・ステップを飛ばす、アンタップしない、ターンの引くこと |
| `crates/mettle-core/src/procs/priority.rs`、`activate.rs`、`mana.rs`、`pay.rs`、`resolve.rs` | `Refusal::CantCast`・`CantActivate`、支払いの計画、解決の X |
| `crates/mettle-core/src/procs/effect/*` | `EffectCtx.applied`、打ち消されない、効果の引くこと、裏向きの追放 |
| `crates/mettle-core/src/procs/triggers/detect.rs` | クリーチャーが出ても誘発しない |
| `crates/mettle-core/src/decision.rs`、`label.rs`、`cr.rs`、`events.rs`、`view.rs`、`engine.rs`、`invariants.rs`、`hash.rs` | `ChooseReplacement`、表示、CR、`Event::Replaced`、ビュー、`Task::Draw`、不変条件、版 |
| `crates/mettle-core/src/testing.rs`、`tests/fork.rs` | `e4c()` のプール、固定のハッシュ |
| `crates/mettle-parity/src/{cards,decks,run,snapshot,known,report,suite}.rs`、`tests/*` | E4c のカードとデッキ、写し、要約、KD-11、組 |
| `crates/mettle-mtg/src/main.rs` | `--suite e4c`、`e4c-smoke` |

## E4c で入れないもの

- **E4d**：
  - 「出るに際して選ぶ」と、移動の途中で判断を出す再開できる移動（決めたことの 3、Q47）
  - 覚えた追放、Test Scepter、Test Overseer、Opposition Agent の置換
  - プレイヤーの規則（常在型能力と効果）、コストを払えるかでの `LifeCantChange`、Test Shelter
  - 層、コピー、コントロールの変更
- **E4e**：
  - 条件付きの「タップ状態で出る」（チェックランド）、土地の「代わりに」（ショックランド）、「代わりに追放」（Rest in Peace、Containment Priest）
  - `your_turn` 以外の条件を持つ規則の常在型能力と、キャッシュが古くなる問題（決めたことの 5）
  - `rule` のほかの種類（1ターンに1つ、手札からだけ、墓地とライブラリの封鎖、レジェンド・ルールなし、速攻のように起動、ライブラリの上から唱える、Underworld Breach）、コストの増減の常在型能力
  - 順で結果が変わる入るときの置換の判断（決めたことの 7）、同時に戦場に出るもの（決めたことの 15）
  - Test Mimic、手札の能力と「起動できない」（決めたことの 12）
- **E5**：常在型能力のキャッシュと、変わったときの更新（設計 §5.6）。

---

### Task 1: 持ち越しの課題：不変条件、移動の結果の型、ループと検出のテスト

**Files:**
- Modify: `crates/mettle-core/src/invariants.rs`、`runtime.rs`、`procs/zone_move.rs`（`MoveOutcome`）、`move_object` を呼ぶすべての所
- Test: `invariants.rs`、`procs/loops.rs`、`procs/triggers/detect.rs` の `mod tests`

**Interfaces:**
- Consumes: E4b のすべて
- Produces:

```rust
// procs/zone_move.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MoveOutcome { Moved(ObjectId), Gone, Refused }   // Task 5 adds Replaced
impl MoveOutcome { pub(crate) fn moved(self) -> Option<ObjectId>; }
impl Game { pub(crate) fn move_object(&mut self, req: MoveRequest) -> MoveOutcome; }
```

- [ ] **Step 1: 落ちるテストを書く**

`invariants.rs` の `mod tests`：
- `leaving_must_be_empty_while_a_decision_waits`：テストの道具で `Runtime::leaving` に ID を入れたまま判断を待つ状態を作ると、`check_invariants` がその不変条件の番号で失敗する。

`procs/zone_move.rs` の `mod tests`：
- `move_outcomes_tell_gone_from_refused`：
  - 消えたオブジェクトの移動は `Gone`。
  - 唱える以外でスタックへ動かすと `Refused`。
  - ふつうの移動は `Moved(新しい ID)`。

`procs/loops.rs` の `mod tests`（Q55 の「Before the switch」）：
- `several_choosers_each_get_a_shortcut_turn`（CR 732.3）
- `a_loop_that_shrinks_toughness_is_refused`（`(0,false)` の決まり）
- `a_new_step_resets_the_tracker`
- `history_keeps_at_most_its_cap`

`procs/triggers/detect.rs` の `mod tests`：
- `triggers_are_found_with_logging_off`：イベントの記録を切った試合（シミュレーションと同じ設定）で、Test Herald の誘発がスタックに置かれる。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core -- leaving_must move_outcomes several_choosers a_loop_that_shrinks a_new_step_resets history_keeps triggers_are_found_with_logging_off`
Expected: FAIL（`MoveOutcome` がない、不変条件がない）。ループと検出のテストは、今の振る舞いを確かめるだけなので、書いた時点で通ってよい。通らなければ、それは E4b の不具合として報告する。

- [ ] **Step 3: 作る**

- 不変条件：判断を待っている（`pending()` が `Some`）とき、`Runtime::leaving` は空。番号は今の最後の次。
- `runtime.rs` の `Runtime` の説明に、「キャッシュと作業領域は状態から導けるものか、判断の間は空のものだけ。複製は冷えたキャッシュから始めてよい」と書く（E4b の最終レビューの残り）。
- `move_object` は `MoveOutcome` を返す。呼ぶ所は、今 `Option` を見ている所を `.moved()` に置き換える。振る舞いは変えない。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

Run: `cargo build --release && ./target/release/mettle dev parity --suite e4b --threads 16`
Expected: 3,460 試合、4,441,992 判断、説明のつかないずれ 0、上限で止めた試合 1（E4b の終わりと同じ数）

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: the look-back group is empty while a decision waits, move_object tells a gone object from a refused move, and tests for loop branches and detection with logging off (Q55)"
```

---

### Task 2: 常在型能力と置換効果の定義

**Files:**
- Create: `crates/mettle-core/src/card/lower_static.rs`
- Modify: `crates/mettle-core/src/card/mod.rs`、`card/lower.rs`、`card/lower_effect.rs`、`card/effect.rs`、`testing.rs`（`e4c()`）
- Test: `card/lower_static.rs` の `mod tests`、`card/lower.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 1
- Produces:

```rust
// card/mod.rs
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StaticDef { pub(crate) slot: AbilitySlot, pub(crate) rule: RuleStatic, pub(crate) your_turn: bool }
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RuleStatic {
    CantBeCountered,                                   // CR 113.6g
    SkipDraw { who: Rel },                             // CR 614.10
    DoesntUntap(EnterFilter),                          // CR 502.3 (This, or a filter)
    CreaturesEnteringDontTrigger,                      // CR 604.1
    CantCast { who: Rel, spells: Filter },             // CR 101.2, 601.3
    CantActivate { who: Rel, sources: Filter },        // CR 101.2
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EnterFilter { This, Other(Filter) }
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReplacementDef { pub(crate) slot: AbilitySlot, pub(crate) kind: Replacement }
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Replacement {
    EntersTapped(EnterFilter),                                   // CR 614.1d
    EntersWithCounters { counter: CounterKind, amount: Qty },    // CR 614.1c, 107.3m
    EnterInstead(Eff),                                           // CR 614.1a, 614.12
    Draw { by: Rel, except_first_in_draw_step: bool, condition: Option<Cond>, instead: Eff }, // CR 614.11
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct StaticKinds(u8);
impl StaticKinds {
    pub(crate) const ENTERS_TAPPED_OTHER: StaticKinds; pub(crate) const DRAW: StaticKinds;
    pub(crate) const SKIP_DRAW: StaticKinds; pub(crate) const DOESNT_UNTAP: StaticKinds;
    pub(crate) const NO_ENTER_TRIGGERS: StaticKinds; pub(crate) const CANT_CAST: StaticKinds;
    pub(crate) const CANT_ACTIVATE: StaticKinds;
    pub(crate) fn has(self, k: StaticKinds) -> bool;
}
impl FaceDef { pub(crate) fn statics(&self) -> &[StaticDef]; pub(crate) fn replacements(&self) -> &[ReplacementDef]; }
impl GameCards { pub(crate) fn static_kinds(&self) -> StaticKinds; }
// card/effect.rs
Eff::Exile { what: ObjSet, face_down: bool }   // was Eff::Exile(ObjSet)
// testing.rs
pub(crate) fn e4c() -> Arc<CardPool>         // e4b's inputs + the 12 cards of decided 2, in that order, built once
pub(crate) fn def_e4c(name: &str) -> DefId   // panics if absent, as def_e4b
```

- [ ] **Step 1: 落ちるテストを書く**

`card/lower_static.rs` の `mod tests`：
- `the_twelve_e4c_cards_lower`：決めたことの 2 の 12 枚が、それぞれ1枚だけのプールで `lower` を通る。それぞれの `statics()` と `replacements()` が決めたことの 4 の表のとおり。
  - たとえば Test Abolisher は `StaticDef` が2つで、どちらも `your_turn: true`、`slot` は `Printed(0)` と `Printed(1)`。
- `refusals_name_the_missing_feature`：次の IR を持つ合成のカード（テストの中で作る）が、決めたことの 4 の理由で拒否される。
  - 条件付きの `enters_tapped`、土地の「代わりに」、`would_go_to_graveyard`、`would_find_while_searching`、`enter_as_copy`
  - `this_tapped` を条件に持つ `cant_cast`
  - `player_rule`、`as_enters`、`remember` 付きの追放
- `static_kinds_collect_the_games_cards`：Test Frost Orb、Test Thief、Test Abstainer、Test Vault、Test Orb、Test Abolisher を含むプールの `static_kinds()` に、対応する印がすべて立つ。E4b のプールでは空。

`card/lower.rs` の `mod tests`：
- `triggered_abilities_lower_and_number_from_one` を強くする：印刷の能力の数が違うカードで、キーワードの誘発の番号が「印刷の能力の数 + 順」になることを、番号の値で確かめる（E4b の最終レビューの残り）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core -- lower_static triggered_abilities_lower`
Expected: FAIL（`StaticDef` がない、`static ability (plan E4)` で拒否される）

- [ ] **Step 3: 作る**

- 変換は `card/lower_static.rs` に置く。`lower.rs` の `Ability::Static` と `Ability::Replacement` の腕は、そこへ渡すだけにする。
- 拒否の理由の文字列は M1 の表のとおり。表にないものは `static ability {種類} (plan E4)` の形。
- `Eff::Exile` に `face_down` を足す。`remember` 付きは拒否のまま（`remembering exiled cards (plan E4)`）。
- `GameCards` の印は、デッキとトークンの定義の常在型能力と置換効果から求める（E4b の `trigger_kinds` と同じ作り）。
- `testing::e4c()` は、決めたことの 2 の順のプール。この時点では、変換した能力はまだ働かない（Task 3〜7 で働く）。`e4c()` を使うのはこの計画のテストと Task 8 の照合だけ。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: static abilities and replacement effects in card definitions, the kinds the game's cards hold, and face-down exile in the effect tree (CR 604.1, 614.1)"
```

---

### Task 3: 規則の常在型能力：ステップを飛ばす、アンタップしない、打ち消されない、出ても誘発しない

**Files:**
- Create: `crates/mettle-core/src/procs/statics.rs`
- Modify: `crates/mettle-core/src/procs/mod.rs`、`procs/turn.rs`、`procs/effect/objects.rs`（`counter`）、`procs/triggers/detect.rs`
- Test: `procs/statics.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 2 の `StaticDef`、`RuleStatic`、`StaticKinds`、`testing::e4c()`
- Produces:

```rust
// procs/statics.rs
impl Game {
    /// Decided 5: battlefield order × printed slot order, conditions true now.
    pub(crate) fn rule_statics(&self) -> SmallVec<[(ObjectId, PlayerId, &RuleStatic); 4]>;
    pub(crate) fn skips_draw(&self, p: PlayerId) -> bool;                 // CR 614.10
    pub(crate) fn untap_exempt(&self) -> SmallVec<[ObjectId; 4]>;         // CR 502.3
    pub(crate) fn entering_triggers(&self, entered: ObjectId) -> bool;    // CR 604.1
    pub(crate) fn cant_be_countered(&self, spell: ObjectId) -> bool;      // CR 113.6g
}
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/statics.rs` の `mod tests`：
- `abstainer_skips_the_draw_step`：
  - P1 が Test Abstainer をコントロールする。P1 のアップキープの後は第1メイン・フェイズ。
  - ドロー・ステップの `StepBegan` がなく、手札の枚数は変わらない。
  - P2 のターンはドロー・ステップがある（`who: you`）。
- `a_skip_waits_for_the_next_draw_step`：P1 のドロー・ステップの途中で Abstainer が戦場に出ても、そのステップは続く（CR 614.10）。
- `vault_stays_tapped`：P1 の Test Vault と土地をタップしてターンを回す。P1 のアンタップ・ステップで、土地はアンタップし、Vault はタップしたまま。Vault の `Untapped` はない。
- `decay_cannot_be_countered`：
  - Test Decay に Test Counterspell（E2 の打ち消し）を向けて解決する。
  - Decay はスタックに残り、解決して対象を破壊する。`Countered` の出来事はない。
- `decay_still_asks_the_unless_payment`：Test Pierce（「{2} を払わなければ打ち消す」）を Decay に向けると、Decay のコントローラーに `Optional { PayUnless }` が出る。断っても Decay は解決する（M9）。
- `orb_stops_creature_enters_triggers`：
  - Test Orb が戦場にある。Test Herald（「これが出たとき」の誘発を持つクリーチャー）を唱えて解決すると、誘発しない。
  - Orb のコントローラーが Herald のコントローラーでも、その相手でも同じ（M11）。
  - Orb がなければ誘発する。
- `entering_triggers_looks_at_the_entered_object`：
  - E4c のプールで「出たとき」の誘発を持つのは、自分が出たときのクリーチャー（Test Herald、Test Breaker）だけ。だから、トークンと非クリーチャーは関数で確かめる。
  - Orb があるとき、`entering_triggers` は Test Beast Gift の Beast トークンに偽、Test Treasure Maker の Treasure に真を返す。
  - Orb がなければ、どちらにも真。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core statics`
Expected: FAIL

- [ ] **Step 3: 作る**

- `rule_statics()` は決めたことの 5 のとおり。`static_kinds()` が空なら空を返す。
- `skips_draw` と `untap_exempt` は、条件なしの常在型能力だけを見る（M8。条件付きは `lower` が拒否するので、ここに来ない）。
- `turn.rs`：
  - `end_step` でアップキープを離れるとき、`skips_draw(active)` なら `skip_steps(&[Step::Draw])`。
  - アンタップ・ステップは、`untap_exempt()` のものを除く。
- `counter` は、対象が `cant_be_countered` なら何もしない（M9）。
- `detect.rs` の `Enters` の判定に、`entering_triggers(object)` を足す（決めたことの 13）。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: rule-modifying static abilities: skipping the draw step, permanents that don't untap, spells that can't be countered and creatures whose entering triggers nothing (CR 614.10, 502.3, 113.6g, 604.1)"
```

---

### Task 4: 唱えられない、起動できない

**Files:**
- Modify: `crates/mettle-core/src/procs/statics.rs`、`procs/priority.rs`（`Refusal`、`check_action`）、`procs/mana.rs`（`mana_refusal`）、`procs/pay.rs`（`mana_sources`）
- Test: `procs/statics.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 3 の `rule_statics`
- Produces:

```rust
// procs/priority.rs
Refusal::CantCast { source: ObjectId }       // CR 101.2, 601.3
Refusal::CantActivate { source: ObjectId }   // CR 101.2
// procs/statics.rs
impl Game {
    pub(crate) fn cast_blocker(&self, p: PlayerId, card: ObjectId) -> Option<ObjectId>;
    pub(crate) fn activation_blocker(&self, p: PlayerId, source: ObjectId) -> Option<ObjectId>;
}
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/statics.rs` の `mod tests`：
- `abolisher_stops_opponents_casting_on_its_controllers_turn`：
  - P1 が Test Abolisher をコントロールする。P1 のアップキープに P2 が優先権を持つ。
  - P2 の選択肢は `Pass` と土地のマナ能力だけ。Test Bolt の `Cast` も Test Rock の起動もない（`tests/scenarios/rule-cant-cast.yaml` と同じ）。
  - P2 のターンには P2 の選択肢は元に戻る（`your_turn`）。
- `abolisher_does_not_stop_its_controller`：P1 は自分のターンに唱えられる。
- `abolisher_removes_mana_sources_from_payment_plans`：
  - P1 のターンに、P2 の Test Elf（クリーチャーのマナ能力）と土地がある。
  - P2 が唱えられる瞬間の呪文の支払いの計画（`PayMana` の選択肢）に、Elf を使う計画がない。
  - 土地だけでは払えない呪文は、`Cast` の選択肢から消える。
- `check_action_names_the_blocking_source`：`check_action` が `Refusal::CantCast { source: abolisher }` と `Refusal::CantActivate { source: abolisher }` を返す。
- `a_blocked_mana_ability_is_refused`：`mana_refusal` が P2 の Elf に `CantActivate` を返す。
- `cant_activate_ignores_cards_in_hand`：`activation_blocker` は手札のクリーチャー・カードに `None` を返す（CR 109.2。決めたことの 12）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core statics`
Expected: FAIL

- [ ] **Step 3: 作る**

- `cast_blocker` と `activation_blocker` は、`rule_statics()` の最初の合うものの発生源を返す（M10。`who` は常在型能力のコントローラーから見る。フィルターは常在型能力のコントローラーを「あなた」、発生源を「これ」として `Game::matches` で判定する）。`activation_blocker` は戦場のパーマネントだけを見る。
- `check_action`：唱える行動に `cast_blocker`、マナ能力でない起動に `activation_blocker` を足す。ほかの拒否と一緒に返す（今の形）。
- `mana_refusal` と `mana_sources` に `activation_blocker` を足す。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: static abilities that stop casting and activating, through check_action, mana abilities and payment plans (CR 101.2, 601.3, 109.2)"
```

---

### Task 5: 戦場に出るときの置換

**Files:**
- Create: `crates/mettle-core/src/procs/replace.rs`
- Modify: `crates/mettle-core/src/procs/zone_move.rs`、`procs/resolve.rs`、`procs/effect/mod.rs`（`EffectCtx.applied`、移動）、`events.rs`、`hash.rs`、`tests/fork.rs`、`procs/loops.rs`（鍵）
- Test: `procs/replace.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 1 の `MoveOutcome`、Task 2 の `Replacement`、`EnterFilter`
- Produces:

```rust
// procs/replace.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ReplacementRef { pub(crate) source: ObjectId, pub(crate) ability: AbilityRef }
pub(crate) type Applied = SmallVec<[ReplacementRef; 1]>;
// procs/zone_move.rs
MoveOutcome::Replaced
pub(crate) struct MoveRequest { /* … */ pub(crate) x: u32, pub(crate) face_down: bool }
impl MoveRequest { pub(crate) fn x(self, x: u32) -> MoveRequest; pub(crate) fn face_down(self) -> MoveRequest; }
impl Game { pub(crate) fn move_object_with(&mut self, req: MoveRequest, applied: &[ReplacementRef]) -> MoveOutcome; }
// procs/effect/mod.rs
EffectCtx { /* … */ pub(crate) applied: Applied }
// events.rs
Event::Replaced { source: ObjectId, ability: AbilityRef }
// hash.rs
pub const STATE_HASH_VERSION: u32 = 7;
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/replace.rs` の `mod tests`：
- `tapland_enters_tapped`：Test Tapland をプレイすると、タップ状態で出る。`Tapped` の出来事はない。そのターンにはマナ能力の選択肢がない。
- `frost_orb_taps_opponents_creatures_only`：
  - P1 の Test Frost Orb がある。P2 の Test Bear はタップ状態で出る。
  - P1 の Bear と、P2 の土地はタップしないで出る。
- `frost_orb_taps_an_opponents_creature_token`：P1 の Frost Orb があるとき、P1 が P2 のアーティファクトに Test Beast Gift を向ける。P2 の Beast トークンはタップ状態で出る（CR 111.2、614.1d。KD-11）。
- `frost_orb_taps_an_opponents_army`：P2 の Test Muster の増員の Zombie Army もタップ状態で出る。
- `ballista_enters_with_x_counters`：X = 2 で唱えた Test Ballista は、+1/+1 カウンター 2 個で出る。出来事の順は `CountersPut`、`ZoneChange`（M5）。
- `ballista_with_x_zero_dies`：X = 0 なら、カウンターなしで出て、状態起因処理で墓地に置かれる（CR 704.5f）。
- `diamond_asks_and_enters_when_paid`：
  - Test Diamond が解決すると、`Resolved`、`Replaced` の順に記録される。
  - `Optional { IfDoes }` が出る。その間、Diamond はスタックにある。
  - 「Yes」で土地を1枚捨てると、Diamond が戦場に出る（置換は二度当たらない。CR 614.5）。
- `diamond_goes_to_the_graveyard_when_declined`：「No」なら墓地に置かれる。土地がなければ聞かずに墓地。
- `a_concession_during_diamonds_question_removes_the_spell`：`Optional { IfDoes }` を聞かれている間に、Diamond のコントローラーが投了する。呪文と効果はなくなり、次のプレイヤーの判断に進む（CR 800.4a）。
- `applied_travels_with_the_instead_effect`：Diamond の効果の文脈の `applied` に Diamond の置換が入っている。

`tests/fork.rs`：固定のハッシュを版 7 で書き直す。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core replace`
Expected: FAIL

- [ ] **Step 3: 作る**

- `move_object_with` は決めたことの 6 の順で行う。`move_object` はそれを `applied` 空で呼ぶ。
  - 置換の判定は `replace.rs` の関数に置き、`zone_move.rs` は呼ぶだけにする。
  - `(E4: replacement effects go here, CR 614.1.)` の印と、`create_object` の古い印（`E2+: the created-object event`）を書き直す。
- `create_tokens` は、作ったトークンに決めたことの 6 の 3（タップ状態で出る）を当てる。カウンターと「代わりに」は当てない（トークンの定義は持たない）。
- `resolve.rs`：パーマネント呪文を戦場に出すとき、`MoveRequest::x(CastInfo の X)` を渡す。`Replaced` なら、スタックの項目を外さずに戻る（M3）。
- 効果の移動は、文脈の `applied` を渡す。
- 「代わりに」の効果の文脈（M3）：
  - 発生源は入るオブジェクト。
  - コントローラーは、移動を求めた人（解決なら唱えた人）。
  - `applied` は、もとの `applied` に自分を足したもの。
- `EffectCtx.applied` を足し、`STATE_HASH_VERSION` を 7 にする（決めたことの 18）。ループの鍵に含める。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: replacement effects as permanents enter: entering tapped, entering with counters and a permanent's own instead effect, tokens included (CR 614.1, 614.5, 614.12, 111.2, 107.3m)"
```

---

### Task 6: 引くことの置換と、その順の判断

**Files:**
- Modify: `crates/mettle-core/src/procs/replace.rs`、`engine.rs`（`Task::Draw`）、`procs/turn.rs`（ターンの引くこと）、`procs/zone_move.rs`（`draw`）、`procs/effect/mod.rs`、`procs/effect/hands.rs`（効果の引くこと）、`decision.rs`、`label.rs`、`cr.rs`、`view.rs`（選択肢のオブジェクト）
- Test: `procs/replace.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 5 の `ReplacementRef`、`Applied`、`Event::Replaced`、`EffectCtx.applied`
- Produces:

```rust
// procs/replace.rs
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct DrawTask { pub(crate) player: PlayerId, pub(crate) applied: Applied }
// engine.rs
Task::Draw(DrawTask)   // before the test-only variants
// decision.rs
pub struct ReplacementOption { pub source: ObjectId, pub ability: AbilityRef }
DecisionKind::ChooseReplacement { options: Vec<ReplacementOption> }   // CR 616.1
// state/turn.rs
impl TurnState {
    /// Decided 9: first_draw_in_draw_step without recording it, for
    /// "except the first one" when replacements are looked for.
    pub(crate) fn is_first_draw_in_draw_step(&self, p: PlayerId) -> bool;
}
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/replace.rs` の `mod tests`：
- `thief_draws_instead_of_an_opponent`：
  - P1 の Test Thief がある。P2 が効果で1枚引くと、代わりに P1 が1枚引く。
  - P2 の手札は増えない。`Replaced` を記録する。
- `thief_skips_the_first_draw_of_the_draw_step`：
  - P2 のドロー・ステップの引くことは置換されない。
  - 同じステップでの次の引くことは置換される。
- `an_empty_draw_keeps_the_first_draw_mark`：P2 のドロー・ステップで、空のライブラリから `draw` を呼んでも、`is_first_draw_in_draw_step(P2)` は真のまま（M7）。
  - 置き換えられた引くことは `draw` を呼ばないので、印に触れない。E4c のプールでドロー・ステップの最初の引くことを置き換えるのは Test Maniac だけで、その試合は勝って終わるので、ゲームの流れでは確かめない。
- `two_thieves_each_apply_once`：
  - P1 と P2 がそれぞれ Thief を持ち、P3 がドロー・ステップの外で引く。
  - `ChooseReplacement` が P3 に出る。選択肢は戦場の順で、表示は2つとも `"Apply Test Thief ability 1"`。
  - 選んだ Thief のコントローラーが引くとき、もう一方の Thief が当たる。最後は、両方を当てた後の1枚を実際に誰かが引く（CR 614.5、616.1f）。
- `maniac_wins_instead_of_drawing_from_an_empty_library`：P1 の Test Maniac があり、P1 のライブラリが空。P1 が引くと、P1 が勝つ（CR 614.11）。
- `maniac_does_nothing_with_cards_in_the_library`：ライブラリにカードがあれば、ふつうに引く。
- `thief_and_maniac_ask_for_the_order`：
  - P1 が Maniac を、P2 が Thief を持ち、P1 のライブラリが空。
  - P1 がドロー・ステップの外で引くと、P1 に `ChooseReplacement` が出る。
  - Maniac を選べば P1 が勝つ。Thief を選べば P2 が引く。
- `a_replaced_draw_from_an_empty_library_loses_nothing`：P2 のライブラリが空で、P1 の Thief が P2 の引くことを置換すると、P2 は負けない（CR 704.5b）。
- `draws_resume_after_a_replacement`：P2 が「3枚引く」の2枚目で置換されても、3枚目は置換の効果が終わってから引く（CR 614.11a）。
- `choose_replacement_is_asked_again_unchanged`：`ChooseReplacement` を聞いている状態で `check_rerun` が通る。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core replace`
Expected: FAIL

- [ ] **Step 3: 作る**

- 判定、判断、当てることは決めたことの 9 と M7 のとおり。
- `ChooseReplacement`：
  - 決める人は引く人。
  - 表示は `"Apply {name} ability {n}"`（`n` は `AbilitySlot::number()`）。
  - cr は「616.1」を `cr.rs` に足す。
  - 選択肢のオブジェクト（`option_objects`）は発生源。
- ターンの引くこと：`StaticKinds::DRAW` があれば `Task::Draw` を積む（M7）。
- 効果の引くこと：1枚ずつ、当てはまる置換があれば `Task::Draw` を積んで、残りを続ける形にする（再開できる効果の手順。E3a の仕組み）。
- 「ドロー・ステップの最初の引くこと」の印は、実際に引いたときにだけ立てる（M7）。
  - 立てる所は今のまま（`draw()` の中の `first_draw_in_draw_step`。空のライブラリでは呼ばない）。
  - 置換を探すときは、立てない `is_first_draw_in_draw_step` を使う。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: replacement effects of drawing, with the drawing player's order choice and replacements applied once (CR 614.11, 614.11a, 616.1, 614.5)"
```

---

### Task 7: 裏向きの追放と知識

**Files:**
- Modify: `crates/mettle-core/src/procs/zone_move.rs`（`moved_knowledge`、`face_down`）、`procs/effect/objects.rs`（追放）、`view.rs`（ビューと監査）
- Test: `procs/zone_move.rs`、`view.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 2 の `Eff::Exile { face_down }`、Task 5 の `MoveRequest::face_down`
- Produces:

```rust
// view.rs
/// The audit's own judge of whether `me` may know what `id` is: a public
/// zone and not face down (CR 406.3), shown to `me`, or named in its identity mask.
fn may_know(state: &GameState, shown: &[ObjectId], me: PlayerId, id: ObjectId) -> bool;
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/zone_move.rs` の `mod tests`：
- `a_face_down_exile_is_known_to_nobody`：
  - ライブラリの一番上を裏向きで追放すると、`face().face_down` が真で、`knowledge().identity` が空（CR 406.3）。
  - 追放から墓地に動かすと、表向きで、全員が知る（CR 400.7）。

`view.rs` の `mod tests`：
- `hoard_seers_exile_is_hidden_from_everyone`：
  - P1 が Test Hoard Seer を解決する。
  - P1 と P2 のビューの追放の一覧にその ID がある。
  - `object()` は `None`、`can_see` は偽。
- `the_audit_does_not_let_a_face_down_card_show`：監査の「中身を見せてよいか」の判定（`may_know(state, shown, me, id)` として関数に出す）は、Hoard Seer で裏向きに追放したカードには、どのプレイヤーにも偽を返す。Test Exile で表向きに追放したクリーチャーには真を返す。
- `the_audit_passes_hoard_seer`：Hoard Seer の後の各プレイヤーの `audit_view` が通る（一覧に ID があるのは誤りにしない。入れ替えの確かめも通る）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core -- face_down hoard_seer the_audit`
Expected: FAIL

- [ ] **Step 3: 作る**

- `moved_knowledge`：`face_down` で追放に入るなら、`identity` は空。位置の知識は今のまま。
- 追放の効果は、`face_down` のとき `MoveRequest::face_down()` で動かす。
- ビューの `seen_in` は、裏向きのオブジェクトを知識の `identity` だけで判定する。
- `audit_view` の判定を、決めたことの 14 のとおり「中身」（`may_know`）と「一覧」に分ける。`may_know` はビューの `seen_in` と別に書く（監査がビューの判定を写さないため）。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: cards exiled face down are known to nobody, views hide them and the view audit checks them (CR 406.3, 400.7)"
```

---

### Task 8: 照合の道具：E4c のカード、デッキ、写し、要約、KD-11

**Files:**
- Modify: `crates/mettle-parity/src/cards.rs`（`E4C_CARDS`、`card_sets_e4c`）、`decks.rs`（`e4c_deck`、`DeckKind::E4c`）、`snapshot.rs`（`DecisionDetail::ChooseReplacement`、追放の印）、`known.rs`（KD-11）、`suite.rs`（上限を渡す形）、`run.rs`
- Test: `crates/mettle-parity/tests/snapshot.rs`、`tests/known_replacement.rs`（新）、`src/cards.rs` と `src/decks.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 2〜7 のすべて
- Produces:

```rust
// crates/mettle-parity/src/cards.rs
pub const E4C_CARDS: [&str; 119];   // E4B_CARDS, then decided 2's 12 cards
pub fn card_sets_e4c() -> CardSets;
// crates/mettle-parity/src/decks.rs
DeckKind::E4c
pub fn e4c_deck(game_seed: u64, seat: u8) -> Vec<&'static str>;   // seed splitmix64(game_seed ^ (0xDE4C_0000 + seat))
// crates/mettle-parity/src/snapshot.rs
DecisionDetail::ChooseReplacement { options: Vec<(ObjRef, u8)> }   // source, ability number
pub const FACE_DOWN: &str = "(face down)";
```

- [ ] **Step 1: 落ちるテストを書く**

`src/cards.rs` の `mod tests`：
- `e4c_cards_extend_e4b`：`E4C_CARDS` の先頭 107 枚は `E4B_CARDS`、残りは決めたことの 2 の順。
- `e4c_pools_line_up`：新旧のプールで、トークンの定義を除いて名前の順が対応する（E4b の同じテストの形）。

`src/decks.rs` の `mod tests`：
- `e4c_decks_are_deterministic_and_use_the_new_cards`：同じ種で同じデッキ。1,000 の種で、12 枚がそれぞれ少なくとも1回出る。

`tests/snapshot.rs`：
- `choose_replacement_snapshots_match`：2つの Thief の場面で、新旧の写しが同じ `ChooseReplacement { options }`（発生源と能力の番号）になる。
- `face_down_exile_is_masked_in_both_summaries`：Hoard Seer の後、新旧の要約の追放に `FACE_DOWN` が1つずつ出る。

`tests/known_replacement.rs`（新）：
- `kd_11_a_tapped_token_under_frost_orb_is_explained`：P1 の Frost Orb があるときに P2 が Beast トークンを得る試合を、ずれまで回す。要約のタップ状態のずれが KD-11 として説明される。
- 否定のテスト（KD-11 にしないもの）：
  - `kd_11_not_for_a_nontoken`：トークンでないクリーチャーのタップ状態のずれ
  - `kd_11_not_without_frost_orb`：Frost Orb がないときのトークンのタップ状態のずれ
  - `kd_11_not_for_the_orbs_controller`：Frost Orb のコントローラー自身のトークン
  - `kd_11_not_with_other_differences`：タップ状態のほかにもずれがある要約

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: FAIL

- [ ] **Step 3: 作る**

- カードとデッキは E4b の形に合わせる（`assert_derived_from_e2` で確かめられる形）。
- `suite.rs`：`spell_configs` が上限を引数に取り、`e4b()`、`e4b_smoke()`、これから作る `e4c()` が上限を書き換えるための繰り返しを持たないようにする（E4b の最終レビューの残り）。E4b の組の行と判断の数は変えない。
- 写し：`ChooseReplacement` は、古いエンジンの `(ObjectId, DefId, u8)` を `old_ids` で対応させ、能力の番号で比べる。
- 要約：古いエンジンは `face_down` の一覧、mettle-core は面の状態で、裏向きの追放の名前を `FACE_DOWN` にする（決めたことの 14）。
- KD-11（CR 111.2、614.1d）：
  - 要約のずれで、違いがパーマネントのタップ状態だけであるときに当てる。
  - その違うパーマネントがすべて、次の 3 つを満たす。
    - 新しい側でタップしていて、古い側でタップしていない、クリーチャー・トークンである。
    - コントローラーが、戦場の Test Frost Orb のコントローラーの相手である。
    - 直前の要約より後に作られた。
  - それ以外は KD-11 にしない。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: PASS

Run: `cargo build --release && ./target/release/mettle dev parity --suite e4b --threads 16`
Expected: E4b の終わりと同じ数（3,460 試合、4,441,992 判断、説明のつかないずれ 0、上限で止めた試合 1）

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-parity
git commit -m "mettle-parity: the E4c card sets and decks, snapshots of replacement order choices, face-down exile masked in summaries, and KD-11 for a creature token entering untapped under an opponent's enters-tapped effect (CR 111.2, 614.1d)"
```

---

### Task 9: 組 e4c、`mettle dev parity --suite e4c`、出口のゲート、文書

**Files:**
- Modify: `crates/mettle-parity/src/suite.rs`（`e4c()`、`e4c_smoke()`）、`tests/suite.rs`、`crates/mettle-mtg/src/main.rs`
- Modify（文書）：`CLAUDE.md`、`docs/00 Home.md`、`docs/09 Roadmap/Roadmap.md`、`docs/08 Testing/Testing Strategy.md`、`docs/12 Open Questions.md`（Q47、Q54、Q55）、この計画（frontmatter と Execution notes）

**Interfaces:**
- Consumes: Task 8 のすべて
- Produces:

```rust
// crates/mettle-parity/src/suite.rs
pub fn e4c() -> Vec<Config>;         // E2's 84 rows, E4c decks, seeds splitmix64(0x2026_E4C0 ^ i), cap E4C_MAX_DECISIONS
pub fn e4c_smoke() -> Vec<Config>;   // E2-smoke's 4 rows, 30 games each, cap E4C_SMOKE_MAX_DECISIONS
pub const E4C_MAX_DECISIONS: u32 = 30_000;
pub const E4C_SMOKE_MAX_DECISIONS: u32 = 10_000;
```

- [ ] **Step 1: 落ちるテストを書く**

`src/suite.rs` の `mod tests`：
- `e4c_has_the_e2_rows_with_e4c_decks`（`assert_derived_from_e2` を使う）
- `every_suite_row_has_its_decision_cap` を広げ、e4c の行を `E4C_MAX_DECISIONS` に固定する。

`tests/suite.rs`：
- `e4c_smoke_has_no_unexplained_divergence`（`run_smoke` を使う）：
  - 説明のつかないずれが 0。
  - 上限で止めた試合の数は、測った数に固定する（E4b と同じ扱い）。
  - E4c の仕組みが働いたことを、要約か `GameReport` の数で確かめる。少なくとも次の 2 つ。
    - タップ状態で出たパーマネントの数が 0 より多い。
    - `Replaced` の数が 0 より多い。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity suite`
Expected: FAIL

- [ ] **Step 3: 組と CLI を作る**

- `--suite e4c` と `--suite e4c-smoke` を、ヘルプと知らない組の文言に足す。

- [ ] **Step 4: ゲートを回す**（どれもバックグラウンドで、1つずつ）

Run: `./target/release/mettle dev parity --suite e4c --threads 16`
Expected: 3,460 試合、説明のつかないずれ 0。

- 説明のつかないずれが出たら、次のどちらかにする。
  - mettle-core の誤りなら直す。
  - 古いエンジンの CR からのずれなら、決めたことの 16 に書き足し、KD-12 以降を、再現するテストと否定のテストとともに載せる。
- 上限で止めた試合は、その数と、それがどれも終わらない誘発の連鎖（E4b の Q55）であることを確かめて書く。

Run: e4b、e4a、e3b、e3、e2、e1 のゲートを `--threads 16` で。
Expected: どれも説明のつかないずれ 0。判断の数と上限で止めた試合の数は、E4b の終わりと同じ。

- e4b：4,441,992 判断、上限 1
- e4a：4,749,739 判断
- e3b：5,168,439 判断
- e3：8,164,813 判断
- e2：13,573,681 判断
- e1：16,730,467 判断

- [ ] **Step 5: 速さを測る**

- e2 の遅い設定を `--threads 1` で、論理 CPU 4（マスク 0x10）に固定し、E3b の終わりの木（64ea875）と交互に2回ずつ測る。
- 比が 1.10 以下であること。超えたら、大きい所から直してから先へ進む。

- [ ] **Step 6: 確かめる**

Run: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
Run: WSL で `CARGO_TARGET_DIR=$HOME/mettle-target cargo test --workspace`
Run: `./target/release/mettle dev cr-check && py -3 -I tools/vault/check_links.py docs`
Expected: すべて通る。リンクの確かめの出力は空。

- [ ] **Step 7: 文書**

- `CLAUDE.md`：
  - 段階の段落を「E4c done、E4d next」にし、E4c のゲートの数を入れる。
  - 「Where things are」に E4c、コマンドに `--suite e4c` を足す。
- `docs/00 Home.md`、`docs/09 Roadmap/Roadmap.md`：E4c done、E4d next。
- `docs/08 Testing/Testing Strategy.md`：E4c の組の段落（ゲート、上限、速さ）と KD-11。
- `docs/12 Open Questions.md`：
  - Q47：「出るに際して選ぶ」とオーラの付け先、再開できる移動は E4d（決めたことの 3）。
  - Q54：出来事の対応を足す（`Replaced`、タップ状態で出るときの `Tapped` のなさ、アンタップしないものの `Untapped` のなさ、ドロー・ステップを飛ばすときの `StepBegan` のなさ）。
  - Q55：
    - E4c の項目を閉じるか、決めたことの 17 の先へ移す。
    - 決めたことの 16 の見えないものと拒否したものを、計画ごとに書く。
    - 決めたことの 5 のキャッシュの問題（E4e）と、決めたことの 7 の順の判断（E4d、E4e）を足す。
- この計画：frontmatter を `status: complete` にし、Execution notes に、実行中の判断と、ゲートと速さの数を書く。

- [ ] **Step 8: Commit**

```bash
git add crates/mettle-parity crates/mettle-mtg
git commit -m "mettle dev parity: the E4c gate (119 synthetic cards, replacement effects and rule-modifying static abilities) matches the old engine decision by decision"
git add CLAUDE.md docs
git commit -m "docs: plan E4c done; the E4c gate, KD-11 and the replacement and static-ability behaviours parity cannot see in Testing Strategy, Q47, Q54, Q55 and the plan's Execution notes"
```

---

## Execution notes

実行中の裁定と、計画の文から離れた所。

- 定義を読むタスクより前に足した定義（裁定 R1）。読むタスクより前のタスクで足した定義には `#[expect(dead_code, reason = "read from plan E4c Task N")]` を付け、読むタスクがそれを外した。`allow(dead_code)` は使わなかった。Task 9 の時点で、mettle-core と mettle-parity に `expect(dead_code)` も `allow(dead_code)` も残っていない。
- `MoveRequest.face_down` と `MoveRequest::face_down()` は、Task 5 でなく Task 7 で足した（裁定 R2）。読むのが Task 7 だけのため。
- Task 6 は、Interfaces が名前を挙げる `TurnState::is_first_draw_in_draw_step` のために `state/turn.rs` を変えた（裁定 R3）。Files の一覧にはなかった。
- Task 1 の `move_outcomes_tell_gone_from_refused` は `procs/zone_move.rs` の `mod tests` に置いた（裁定 R4）。Task 5 と Task 6 は、照合の外の crate を変えずに済んだ。照合は Task 8 まで新しい判断を `Other` として扱った（裁定 R5）。
- Task 3 の `a_skip_waits_for_the_next_draw_step` は、Test Abstainer をテストの補助（`put`）で P1 のドロー・ステップに戦場に置く（裁定 R6）。エンチャントなので、そのステップには唱えられない。
- Task 2 は、Test Maniac のために `Cond::Not` と `Qty::CardsInLibrary` を、評価とともに足した。Task 6 は足し直さなかった。
- Task 4 の支払いの計画のテスト（計画の誤り、コントローラーの裁定）。Test Abolisher のコントローラーのターンには、相手は何も唱えられない。だから、唱えることで `PayMana` の支払いの計画に届かない。`abolisher_removes_mana_sources_from_payment_plans` は、`mana_sources` と `cost_options` を直接確かめる。`PayMana` の段の後退は、e4c のゲートが見る。
- Task 7 は、選んでから追放する集まりにも裏向きの印を運ぶため、`AfterPick::Exile { face_down }` を足した。コストの追放は `false` を渡す。
- Task 8。
  - `e4c_deck` は E4b の形 `(seed, seat, size, land_permille)` のまま。種の式は計画のとおり。
  - Test Tapland は土地として引く。土地は E3b の 9 枚と合わせて 10 枚、ほかは 109 枚。
  - 古いエンジンの `ChooseReplacement` の発生源は、名前と場所で対応させる。古いエンジンの DefId は落とす（`snapshot.rs`）。E4d でコピーと与えられた能力が来ると、DefId が発生源自身の定義と違いうる。Q55 に書いた。
  - KD-11 が認めるのは要約の形だけ。E4c のカードでは、クリーチャー・トークンがタップしているかで次の判断が変わらないため。タップ状態を読むコストやフィルターを足す計画は、KD-11 を広げる。`known.rs` の KD-11 の説明と Testing Strategy に書いた。
- Task 9。
  - 判断の上限の型。計画の Interfaces は `E4C_MAX_DECISIONS: u32` と書くが、`u64` にした。`Config.max_decisions` と `E4B_MAX_DECISIONS` が `u64` のため。値は計画のとおり（30,000 と 10,000）。
  - E4c の仕組みの数は `GameReport.entered_tapped` と `GameReport.replaced`（どちらも `#[serde(skip)]` で、報告のバイト列は変わらない）。判断ごとに mettle-core の出来事の記録を読む。
    - `entered_tapped`：戦場に出たもの（戦場への `ZoneChange` かトークンの生成）のうち、その後に `Tapped` も `Untapped` もなく、次の判断のときにタップしているもの。タップ状態で出ても `Tapped` は記録しない（M4）ため。
    - `replaced`：`Replaced` の数。
    - e4c-smoke の 120 試合では、タップ状態で出たものが 199、`Replaced` が 51、上限で止めた試合が 0 だった。テストは上限で止めた試合が 0 であることを確かめる。
  - ゲートの1回目は、説明のつかないずれを e4c-smoke で 6 つ、e4c で 5 つ出した。どれも mettle-core の誤りで、古いエンジンの CR からのずれではない。だから KD-12 は作らなかった。e4c-smoke が1つ目の誤り（Invariant のずれ 6 つ。f13df2c で直した）を、e4c のゲートが2つ目の誤り（Test Bonder の Summary のずれ 5 つ。d29fc96 で直した）を見つけた。2つを、単体テストとともに別のコミットで直した。
    - f13df2c：知識の不変条件は、公開の領域のオブジェクトを全員が知っていることを求めていた。裏向きに追放したカードは、指示が許さない限り誰も見られない（CR 406.3）。この条件を、裏向きの追放のものに求めないようにした。Test Hoard Seer が解決した試合が、どれもここで止まっていた。
    - d29fc96：Test Bonder（あなたが土地でないパーマネントをタップしてマナを出すたび）は、マナ能力のコストがその発生源を生け贄にしたとき（Test Petal、Treasure）に誘発しなかった。古いエンジンは誘発する（kiln は、生け贄の後の墓地のカードを発生源として読む）。CR 106.12a では、そのマナ能力が解決してマナを出すときに誘発する。発生源はそのときもう戦場にないので、最後の情報で判定する（CR 113.7a、608.2h）。mettle-core は、コストが記録した発生源の最後の情報を `TappedForMana` の誘発に渡すようにした（`log_left`）。照合の5試合は、どれも最後まで一致するようになった。直したのは E4b の誘発の検出だが、E4b のゲートの判断の数は変わらない（下）。E4b の試合にはこの場面がなかった。
  - `Event::Replaced` の説明を正した（R-a）。戦場に置く効果（`place`）が置換されたときは、「代わりに」の効果は外の効果が終わってから行う。説明は「次に」と書いていた。
- 決めたことの 16 の一覧に足すもの。実行中に見つかったもの。どれも Q55 に、見えるようになる計画とともに記録した。
  - 写すもの：
    - (R-a) 効果が「代わりに」を持つカードを戦場に置くとき、mettle-core は古いエンジン（「R4: it runs after this effect」）と同じく、「代わりに」の効果を外の効果が終わってから行う。CR 614.6 では、置き換えた出来事がもとの出来事の代わりにその場で起きる。E4c のカードには、効果で Test Diamond を戦場に置くものがないので見えない（E4d、Q47 の再開できる移動と一緒に）。
    - 2人ともが Test Mirror を持ち、スタックが 1 つのまま続く強制のループ（Task 9 のゲート）。両方のエンジンがループを見つけ、全員にショートカットへの答えを聞く。全員が「Let the loop continue」と答えたときだけ引き分けになる。ほかの答えでは有限の回数（か 0 回）だけ繰り返し、またループが見つかる（E4b の L13）。CR 104.4b と 732.4 では、止める手段のない強制の動きのループは引き分け。両方のエンジンが同じなので、照合では見えない（乗り換えの後）。
  - まだ写さないもの：
    - (R-b) 戦場に出るときの「代わりに」の効果の文脈は、誘発の情報を持たない。古いエンジンは、誘発したプレイヤーとオブジェクトを入れる。E4c には、それを読むカードがない（「そのプレイヤー」を読む「代わりに」を持つ計画、E4e）。
  - (R-f) mettle-core には、解決の途中で呪文を唱える効果（古いエンジンの `can_cast_free`）がない。それを足す計画（E4e）が `cast_blocker` を通す（決めたことの 12）。
- 照合の出来事の対応（Q54 (m)）。`Replaced`、タップ状態で出るときの `Tapped` のなさ、アンタップしないものの `Untapped` のなさ、ドロー・ステップを飛ばすときの `StepBegan` のなさ。
- Task 9 のゲート（release、16 スレッド。上限は e4b と e4c が 30,000、ほかが 60,000）。
  - e4c：3,460 試合、4,798,504 判断、説明のつかないずれ 0、capped 4、197.4 秒。
    - 説明済み 89：KD-1 11、KD-2 1、KD-5 26、KD-9 1、KD-11 50。KD-3、KD-4、KD-6、KD-7、KD-10 は 0。
    - 結果：勝ち 3,354、引き分け 12、ターンの上限 1、none 89（説明済みのもの）、capped 4。
    - 判断の種類：`ChooseReplacement` 29、`OrderTriggers` 14,078、`ProposeShortcut` 7、`RespondShortcut` 18,239。
    - 上限に達しなかった試合の一番長いものは 14,926 判断（`p5-x100-land400-pass700-keep700-concede0-random` の試合 2）。上限 30,000 はその 2.0 倍。
    - 1回目（f13df2c の後、d29fc96 の前）は 4,797,618 判断、説明のつかないずれ 5（どれも Test Bonder と生け贄にした発生源）、216.5 秒だった。
  - capped の 4 試合（どれも Test Mirror で、両方のエンジンが同じ）。
    - スタックが増え続ける誘発の連鎖（E4b の Q55 と同じ形）。2人の greedy の試合で、両方の座席が Test Mirror を持つ。
      - `p2-c40-land400-concede0-greedy` の試合 41（種 0x57dbfbe9b50972a2）。22 ターン目、P1 のドロー・ステップ。上限でスタックに Test Mirror の誘発が 5,909。判断 5,000 ごとに 1,000 ずつ増える。
      - `p2-x100-land400-concede0-greedy` の試合 5（種 0x8ff529093576d948）。37 ターン目、P1 のアップキープ。スタックに 5,824。
    - スタックが 1 つのまま続く強制のループ（上の「写すもの」）。ランダムの AI の試合で、2人が Test Mirror を1つずつ持つ。優先権の選択肢はパスだけ。
      - `p4-x100-land400-pass300-keep700-concede0-random` の試合 32（種 0x13309c8bcfa4e491）。50 ターン目、P0 の攻撃クリーチャー指定ステップ。`RespondShortcut` 9,252 回。ライフは 70 億を超える。
      - `p5-x100-land600-pass700-keep700-concede0-random` の試合 32（種 0x48d0f56004be8475）。72 ターン目、P1 のドロー・ステップ。`RespondShortcut` 8,892 回。ライフは 80 億を超える。
  - e4c-smoke：120 試合、77,012 判断、説明済み 1（KD-11）、説明のつかないずれ 0、capped 0。
  - e4b：4,441,992 判断、説明済み 41（KD-1 4、KD-2 1、KD-5 35、KD-9 1）、capped 1（`p5-c40-land400-concede0-greedy` の試合 39）、239.3 秒。
  - e4a 4,749,739 判断（KD-1 6、KD-5 38、KD-7 1、142.2 秒）、e3b 5,168,439 判断（KD-1 8、179.8 秒）、e3 8,164,813 判断（KD-1 10、KD-2 1、KD-4 1、328.9 秒）、e2 13,573,681 判断（KD-1 15、727.5 秒）、e1 16,730,467 判断（KD-1 8、901.6 秒）。
    - どれも説明のつかないずれ 0。判断の数、説明済みの数、capped の数は E4b の終わりと同じ。d29fc96 の誘発の修正で変わった試合はない。
  - 上限に達しなかった試合の一番長いもの：e1 49,606、e2 31,454、e3 26,197、e3b 12,758、e4a 12,685、e4b 11,945、e4c 14,926 判断。
- Task 9 の時間。e2 の遅い設定（`--threads 1`、40 試合、判断 313,251 は全回同じ）を、CPU 4（マスク 0x10）に固定し、木を交互にして測った。この木は 89.3 秒と 84.7 秒、E3b の終わりの木 64ea875 は 103.9 秒と 103.1 秒（比 0.841）。予算の 10% の内に収まる。
- Task 9 の確かめ。`cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`./target/release/mettle dev cr-check`（5,569 の引用がどれも有効）、`py -3 -I tools/vault/check_links.py docs`（出力は空）が通った。Windows の `cargo test --workspace` は通った（875 個、失敗 0、322 秒）。WSL の `CARGO_TARGET_DIR=$HOME/mettle-target cargo test --workspace` も通った（失敗 0、284 秒）。debug の e4c-smoke のテストは 60 秒を超えるが通る。
  - clippy の `redundant_closure_for_method_calls` のため、`count_replacements` の `|o| o.tapped()` を `GameObject::tapped` に書き換えた。ゲートはその前の release で回した。動きは同じで、書き換えた後の release でも e4c-smoke は同じ数（120 試合、77,012 判断、説明済み 1、capped 0）だった。
