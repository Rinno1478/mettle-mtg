---
type: plan
status: complete
tags: [engine, fork]
updated: 2026-12-09
---

# エンジンのコアの作り直し E2「唱える流れ」 実装計画

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `mettle-core` に唱える流れ（コストの部品とマナの支払い、スタック、解決、対象、行動の候補）を足し、E1 の最終レビューが E2 に回した課題（Q47〜Q52）を片づけ、合成の呪文を含むデッキで古いエンジンと判断ごとに一致させる。

**Architecture:** 呪文はスタックの部品の項目（`StackItem` と唱えたときの情報 `CastInfo`）として持ち、スタックの領域にあるオブジェクトと項目は、領域の移動の1本の流れ（`MoveRequest` を受ける `move_object`）だけが一緒に作り、一緒に消す。唱える手続きは `procs/cast.rs` のタスクで、対象、支払い（`cost.rs` の計画の列挙と、手動の支払い）、唱え終わりの順に進み、どの段階も「判断を出す前に状態を変えない」ので、投了で上のタスクを回し直しても同じ判断が出る（`decide` が戻り先のタスクを引数に取り、`check_rerun` が確かめる）。解決は `procs/resolve.rs` で、E2 の4種類の呪文の効果だけを持つ（E3 で IR の実行に置き換える）。照合は古いエンジンの判断の順番、選択肢の並び、表示文字列をそのまま写す（設計 §4.2 の B1）。

**Tech Stack:** Rust 1.99.1 のワークスペース。mettle-core は serde、smallvec、thiserror、rand_chacha 0.10、rand_core 0.10（E1 から変えない）。mettle-parity は rayon、serde_json と、照合のために kiln-engine と mettle-policy（`RandomPolicy`、`GreedyPolicy`）。CLI は clap。

**Spec:** `docs/superpowers/specs/2026-12-09-engine-core-design.md`（§5.10 の2。§5.2〜§5.9 と §7 に従う）。E1 の計画 `docs/superpowers/plans/2026-12-09-engine-e1-skeleton.md`（F1〜F10 は引き続き有効）。E2 に回った課題は `docs/12 Open Questions.md` の Q47〜Q52。

## Global Constraints

- ADR-0004：判断の状態機械。エンジンは合法な選択肢だけを出す。CR がプレイヤーに与える選択を黙って自動で決めない。断る選択肢は 0 番（設計 §3、§5.5）。
- ADR-0005：試合の動きと出力のバイト列に、HashMap の反復順、浮動小数点、壁時計を使わない。BTreeMap か並べた Vec を使う。`mettle dev parity` の標準出力（文字も `--json` も）に時間を入れない。経過時間は標準エラーに `elapsed: <秒>s` と出す。
- CR の番号を引用し、`docs/_external/cr-lf.txt`（2026-06-19 版）で確かめる。`./target/release/mettle dev cr-check` が通ること。`docs/_external/` がなければ CLAUDE.md の「Refreshing local reference data」の手順で取る（コミットしない）。
- `unsafe` は使わない（ワークスペースで forbid）。
- ツールチェーンは 1.99.1。Windows（MSVC）と WSL の両方で通す。WSL では `CARGO_TARGET_DIR=$HOME/mettle-target` を使い、Windows の `target/` と混ぜない。
- 手元のテストは `cargo test --workspace`。`cargo fmt --all --check` と `cargo clippy --workspace --all-targets -- -D warnings` も通す。ワークスペースの lint に従い、公開の型はすべて `Debug` を持ち、テストでも `unwrap()` を使わない（`unwrap_or_else(|e| panic!("{e}"))`）。
- 古いエンジンは凍結する（設計 §3）。`crates/kiln-engine` と `crates/mettle-policy` は変えない。
- mettle-core が依存するのは mettle-types、mettle-cards、rand_chacha、rand_core、serde、smallvec、thiserror だけ。mettle-data と kiln-engine には dev-dependency でも依存しない（設計 §5.1）。
- 公開する API は、この計画の Interfaces に `pub` と書いたものと E1 のものだけ（設計 §5.8）。状態の部品の項目は非公開にし、部品の外からは部品の `pub(crate)` の関数でしか変えない（設計 §5.2）。
- カードの書き方（mettle-cards の IR、`cards/defs` の YAML、シナリオの形）は変えない。mettle-core のテストと mettle-parity は合成のカードだけを使う。WotC、Scryfall、MTGJSON の内容はコミットしない。
- mettle-parity は乗り換えで消す道具である。使うのは mettle-mtg の `mettle dev parity` とテストだけにする。
- 古いエンジンの振る舞いのうち CR に反するものはまねず、`crates/mettle-parity/src/known.rs` に CR の根拠と再現するテストとともに載せる（設計 §5.9）。E2 で増えるのは KD-2 だけ（決めたことの9）。
- Accepted の ADR と矛盾させない。vault の文書は frontmatter（`type`、`status`、`tags`、`updated`）と `[[リンク]]` を守り、見つけたことは `docs/12 Open Questions.md` に書く。
- ブランチ `feat/engine-e2`（`main` から切る）でタスクごとにコミットする。push は、計画がすべて終わったときにコントローラーだけが行う（実装者は push しない）。コミットメッセージの最後に `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` を付ける。

## Review Focus

- 解決する前に対象がなくなった呪文（対象のプレイヤーが投了した、対象のクリーチャーが先に死んだ）。期待：解決されず、効果は何も起きず、オーナーの墓地へ行く（CR 608.2b）。→ Task 8 の `a_spell_whose_only_target_left_does_not_resolve`、`a_bolt_at_a_player_who_conceded_does_not_resolve`。
- 自分の呪文がスタックにある間に、そのプレイヤーが投了する。期待：その呪文はすぐスタックから消え（CR 800.4a）、残りの人がパスすると次の項目が解決するか、スタックが空ならステップが終わる。→ Task 8 の `conceding_with_a_spell_on_the_stack_takes_it_off`。
- 唱えている途中で、ほかのプレイヤーが投了して対象の候補が変わる。期待：同じ段階の判断が残りのゲームについて出し直され、候補が1つもなくなったら唱えることが巻き戻されて呪文は手札に戻る（CR 733.1、KD-2）。→ Task 7 の `conceding_while_choosing_payment_asks_the_same_payment_again`、`a_cast_whose_only_target_left_is_rewound`。
- ダメージの残り方。期待：同じターンの2回のダメージは足されて致死になり（CR 704.5g）、致死でないダメージはクリンナップで消える（CR 514.2）。→ Task 8 の `two_bolts_in_one_turn_kill_a_wall`、`damage_wears_off_in_the_cleanup_step`。
- ライブラリより多く引く呪文。期待：引ける分だけ引き、引けなかったプレイヤーは次の状態起因処理の確認で負ける（CR 121.2、121.4、704.5b）。→ Task 8 の `study_draws_past_an_empty_library_and_loses_at_the_next_check`。

---

## 決めたこと（設計がこの段階について決めていないこと）

1. **E2 のカードは、6つの土地、Test Wall、6つの呪文の 13 枚。** 古いエンジンの `CardPool::test_set()` のうち、攻撃できるクリーチャーは入れない。戦場に出ると古いエンジンが攻撃の判断を出し、戦闘は E4 だからである。Test Wall は防衛を持つので攻撃クリーチャーの候補にならず（CR 702.3b、`combat.rs:85-91`）、攻撃の判断は出ない。Test Elf（クリーチャーのマナ能力は召喚酔い CR 302.6 が要る）と Test Champion（伝説のルール CR 704.5j）も E4 に回す。新しいプールの DefId は、この順に 0〜12：Test Plains、Test Island、Test Swamp、Test Mountain、Test Forest、Test Wastes、Test Wall、Test Bolt、Test Blast、Test Murder、Test Insight、Test Study、Test Renewal。
2. **呪文の効果は、E2 では4つの形だけをコンパイルする。** `SpellEffect`（対象 0 にダメージ、対象 0 を破壊、あなたが引く、あなたがライフを得る、いずれも固定の量）。E3 が IR の実行に置き換え、`SpellEffect` を消す。`lower` はほかの IR を `Unsupported` で拒否する。
3. **Q47（領域の移動を再開できるタスクに）：形だけを E2 で決める。** すべての移動は `MoveRequest`（オブジェクト、行き先、位置、コントローラー、理由 `MoveCause`）を受ける1つの `move_object` を通る。理由が `Cast` の移動だけがスタックの項目を作る。再開できるタスク（CR 616.1 の順番の判断、CR 614.12 の選択）は E4 で、最初の置換効果と一緒に入れる。E2 には置換効果がなく、判断を出す移動をテストできないからである。Q47 は「形は済み、再開は E4」と書き直す。
4. **Q48（`decide` の約束を型に）：`decide` は戻り先のタスクを引数に取る。** `decide(player, kind, cr, resume: Task)` が `resume` を積んでから判断を出す。判断を出すのはこの関数だけ。「回し直しても安全」は型では表せないので、`Game::check_rerun` が判断ごとに確かめる（いまの判断のタスクを回し直し、同じ判断と同じ状態になること）。照合の `checks` とテストの道具がこれを呼ぶ。
5. **Q49（照合のすき間）：4つとも E2 で埋める。** (1) パニックは、どちらのエンジン（または照合の道具）で起きたかを書く。(2) 要約のスタックは、項目の名前、コントローラー、対象を持つ。(3) 判断していないプレイヤーの投了 `Input::ConcedeSeat` と、古いエンジンのビューで決める greedy を足す。(4) 要約に、パーマネントのダメージ、土地のプレイ数、マリガンの数、スタックの項目を足し、オブジェクトは名前と「領域と、その中の位置」で表す（同じ名前のカードを取り違えたずれを見逃さない）。
6. **Q50（カードが来る前に直すつなぎ目）：3つとも E2 で直す。** (1) マナ能力を指す行動、支払い計画、手動の支払いの手は `AbilityRef` を持つ。(2) 規則のコードは特性を `Game::chars` だけから読む（E4 の層がこの1か所を置き換える）。(3) オブジェクトに付くデータを持つ部品は、オブジェクトが消えるときに忘れる。E2 でそれに当たるのはスタック（`Stack::forget`）で、`GameState::detach` から呼ぶ。対象の中の古い ID は「最後に知っていたもの」として残してよい（CR 608.2b はそれで判定する）。
7. **Q51（ステップの予定）：`TurnState` にステップの列を持つ。** ターンの始めに標準のステップを並べ、ステップの終わりに先頭を取る。CR 508.8（攻撃クリーチャーがいなければ、ブロック・ステップと戦闘ダメージ・ステップを飛ばす）は列から取り除くことで表す。E2 ではいつも攻撃クリーチャーがいない。
8. **Q52（隠れた情報の漏れ）：(3) を E2 で、(1) と (2) は先へ。** (3) `audit_view` を差分の監査にする：見る人が知らない2つのオブジェクトのカードを入れ替えたもう1つの試合で、その人のビューの写し（`ViewSnapshot`）が同じであること。(1) アリーナの番号の使い回しはプロジェクト4（知識を使う AI）、(2) 複製の乱数の種の取り直しは E4 の `determinize` で扱う、と Q52 を書き直す。
9. **KD-2：唱えている途中で対象の候補がなくなったら、巻き戻す。** 古いエンジンは、対象を選ぶ判断の途中でほかのプレイヤーが投了して候補が 0 個になると、その判断と唱える手続きを捨て、支払っていない呪文をスタックに残す（`engine.rs:1144-1160`、`cast.rs:1055-1073`。Q29）。CR 733.1 では、合法に終えられない行動は全体が巻き戻る。新しいコアは、唱える手続きの対象の段階で候補がなくなったら、呪文を唱える前の領域（`CastInfo::from`）の一番上へ戻し、手続きを終える。E2 では対象は支払いより前に選ぶので、戻すものは呪文の移動だけである。
10. **コストの部品の範囲。** E2 はマナ・コストだけを扱う（総和の決定 CR 601.2f は印刷されたマナ・コストそのもの）。計画の列挙（`enumerate_plans`）、支払えるかの判定（`payable`）、手動の支払いの手（`manual_steps`）は、古いエンジン（`mana.rs:24-408`、`cast.rs:1410-1494`）の意味をそのまま写す。マナ以外のコスト、コストの増減、X、混成とファイレクシアの記号、代替コストは E3。
11. **マナの出どころはタップだけの能力を持つ、アンタップ状態のパーマネント。** 召喚酔いを持つクリーチャーの除外（CR 302.6）は E4 で、それまでは `lower` がクリーチャーのマナ能力を拒否する。出どころの交換可能性の鍵は（カードの定義、ダメージ）とする（古い `mana.rs:450`。戦闘中の印は E4）。
12. **能力はスタックに載らない。** スタックの項目は E2 では呪文だけ。起動型能力と誘発型能力の項目は E3 と E4。
13. **ハッシュの版を 2 にする。** Task 2（ターンの形が変わる）で `STATE_HASH_VERSION` を 2 に上げて固定の値を書き直し、Task 5（スタックとダメージで形が変わる）で同じ版のまま値をもう一度書き直す。
14. **「対象になった」イベントと唱えた呪文の記録は E4。** 古いエンジンは誘発があるプールでだけそれを記録する（`cast.rs:1120-1134`、`1158-1177`）。E2 のプールには誘発がない。
15. **greedy の照合ではすべての席が greedy。** 投了の抽選は、ランダムの AI のときと同じ。

## 古いエンジンの振る舞い（写すもの）

行番号は `crates/kiln-engine/src` と、ほかのクレートは示したファイルのもの。E1 の F1〜F10 は変わらない。

**G1. 優先権の行動の並び**（`engine.rs:2066-2221`）：`Pass`、次に手札を手札の順に1枚ずつ：土地なら（ソーサリーの時機で、このターンの土地のプレイ数が 0 なら）`PlayLand`、土地でなければ唱えられるとき `Cast`。次に、持つ人がコントロールする戦場のパーマネント（戦場の順）の各マナ能力（定義の順）。ソーサリーの時機とは、持つ人がアクティブ・プレイヤーで、メイン・フェイズで、スタックが空のこと（CR 307.1、302.1）。E1 は土地を先にまとめて出していたが、E2 では土地と呪文が手札の順に混ざる。

**G2. 唱えられるか**（`cast.rs:538-572`、`466-534`、`332-394`）：インスタントなら優先権を持つときいつでも、ほかはソーサリーの時機に（CR 117.1a）。各対象の欄に合法な対象が少なくとも1つある（CR 601.2c）。マナ・コストがある（CR 202.1a。ないカードは唱えられない）。マナ・プールと出どころ（G4）で支払える（`payable`）。土地は唱えない（行動は `PlayLand`）。

**G3. 唱える手続き**（`cast.rs:657-700`、`823-1154`、`1326-1407`、`1410-1494`）

```text
Cast を選ぶ：パス 0、Priority{checked:false} を積む、優先権を唱える人に（CR 117.3c）、
  カードをスタックの一番上へ（コントローラーは唱える人、CR 601.2a）、項目を作り、手続きを積む
対象の段階（欄 i）：欄 i がなければ支払いへ。
  すでに欄 i に1つ選んでいれば欄 i+1 へ。
  候補 = legal_targets(欄 i, 唱える人) から欄 i で選んだものを除く。
  判断 ChooseTarget{spell, slot: i, targets}（CR 601.2c）。選択肢は候補だけ（必須の1つの対象なので None はない）。
  答え：対象と欄を項目に足し、同じ段階を回し直す（欄 i は満ちて次へ進む）。
支払いの段階：要求 = マナ・コスト。払い終わっていれば唱え終わりへ。
  plans = enumerate_plans(要求, プール, 出どころ)。判断 PayMana{spell, plans}（CR 601.2h）、選択肢は plans の数 + 1。最後が「手動で払う」。
  答え：計画なら、計画の起動を順に行い（タップしてマナを加える）、その後で spend をプールから引く。唱え終わりへ。
        手動なら、唱え終わりの段階を積み、その上に手動の支払い{残り = 要求}を積む。
手動の支払い：残りが 0 なら終わり。手 = manual_steps。判断 ManaStep{spell, steps}（CR 601.2g）。
  答え：Activate{source, ability, bag} なら起動して（タップ、bag を加える）同じ手続きを積み直す。
        Spend(m) ならプールの m を1減らし、残りの pay_one(m)、積み直す。
唱え終わり（CR 601.2i）：SpellCast を記録する。
```

**G4. マナ**（`mana.rs:24-408`、`413-454`）：`CostReq`（色ごとの数、`{C}` の数、不特定）、`pay_one`（色の記号、`{C}`、不特定の順に払う）、`specific_units`（W U B R G C の順に記号を1つずつ）。`Source`（オブジェクト、マナ能力ごとの結果の袋、交換可能性の鍵）。`payable`：1つのマナしか出さない出どころは種類の印、プールのマナは要求の総数までを1つずつ、複数のマナを出す出どころは結果の組み合わせを最大 4096 通り試し、Kuhn の方法で色の記号を割り当て、残りが不特定に足りるか。`enumerate_plans`：鍵と能力が同じ出どころを出どころの順にまとめ、まとめごと・能力ごと・袋ごとに「起動の型」を作り、要求の単位（色の記号を種類順、次に不特定）を深さ優先で埋める（プールのマナが型 0〜5、起動が型 6 以降、同じ種類の単位は型が減らない、浮いたマナはいつでも使える）。見つけた計画を（初めにプールにあった種類ごとのプールの使用量、型ごとの起動の数）の順の `BTreeSet` に入れ、最大 32 個（`MAX_PLANS`）、探索は 20,000 節点（`MAX_NODES`）まで。計画の起動は型の順、まとめの中ではメンバーの順。`spend` = 初めのプール + 出したマナ − 最後のプール。出どころ：戦場の順に、持つ人がコントロールし、アンタップで、マナ能力を持ち、タップだけの能力のうち結果があるもの。**この3つの関数（と手動の手）は、古いコードの意味をそのまま写す。**

**G5. パスと解決**（`engine.rs:2223-2240`、`2283-2533`、`1351-1357`）

```text
Pass：パスを1増やす。試合にいる人数以上なら 0 に戻し、
  スタックが空ならステップの終わり、空でなければ Priority{checked:false} を積み、その上に Resolve を積む（CR 117.4、405.5）。
Resolve：優先権の記録を消す（CR 117.3b：解決の後はアクティブ・プレイヤーから）。一番上の項目を見る。
  対象があり、そのすべてが不正なら：DidNotResolve を記録し、呪文をオーナーの墓地へ（CR 608.2b）。終わり。
  Resolved を記録する。
  パーマネントの呪文なら：項目のコントローラーのもとで戦場の一番上へ（CR 608.3a）。終わり。
  インスタントかソーサリーなら：効果を行い（不正な対象には何もしない）、その後で呪文をオーナーの墓地へ（CR 608.2n）。
```

**G6. 効果**（`effects.rs:1201-1215`、`1403-1420`、`2824-2835`、`3207-3224`、`engine.rs:1056-1101`、`2566-2671`）：ダメージ：量が 0 なら何もしない。プレイヤーなら、試合にいれば `Damage` を記録し、ライフを失う（`LifeLost`、CR 120.3a）。戦場のクリーチャーならダメージを足し `Damage` を記録する（CR 120.3e）。破壊：戦場にあれば `Destroyed` を記録し、オーナーの墓地の一番上へ（CR 701.8a）。引く：1枚ずつ量の回数（CR 121.2。空なら印を付ける、CR 121.4）。ライフを得る：量が 0 でなく、試合にいれば足して `LifeGained`（CR 119.3）。発生源はスタックの呪文のオブジェクト。

**G7. 状態起因処理**（`sba.rs:94-157`、`166-248`）：確かめる：試合にいる人を席の順に（ライフ 0 以下、引けなかった）。戦場のクリーチャーを戦場の順に：タフネス 0 以下なら墓地へ置く（CR 704.5f）、そうでなくダメージがタフネス以上なら破壊（CR 704.5g）。行う順：全員の「引けなかった」を消す → 死ぬクリーチャーを順にオーナーの墓地の一番上へ（破壊なら先に `Destroyed`）→ 負ける人がいれば `players_lose`。何か行い、試合が続いていれば、もう一度確かめる。

**G8. クリンナップ**（`engine.rs:1926-1967`）：捨てる判断（E1 の F6）が済んだ後で、戦場のすべてのパーマネントのダメージを 0 にする（CR 514.2）。E2 では CR 514.3a は起きない（ダメージが消えた後に行う状態起因処理がない）。

**G9. 試合から除く**（`engine.rs:883-897`、`1173-1240`）：オーナーであるオブジェクトをすべて取り除く。スタックの呪文は、取り除くときに項目も消える（`detach` が呪文の項目を消す）。

**G10. 表示文字列**（`view.rs:182-262`）

| 判断・行動 | 表示 |
| --- | --- |
| `Cast` | `Cast {名前}` |
| `ChooseTarget` | `Target {P1〜}`、`Target {名前}`、戦場のものは `Target {名前} ({コントローラー})`、None は `No more targets` |
| `PayMana` の計画 | `Pay with {起動する出どころの名前を ", " でつなぐ}`、プールから使う分 N > 0 があれば最後に `{N} from pool` を足す（N = spend の合計 − 出したマナの合計） |
| `PayMana` の最後 | `Pay manually` |
| `ManaStep` | `Tap {名前} for {袋}`（袋は W U B R G C の順の記号）、`Spend {記号}`（`{R}` など） |

決める人の CR：`ChooseTarget` は 601.2c、`PayMana` は 601.2h、`ManaStep` は 601.2g。断る選択肢（`has_decline`）があるのは、先頭が None の `ChooseTarget` だけ。

**G11. 対象**（`targets.rs:160-237`、`342-387`）：「any target」（CR 115.4）は、試合にいるプレイヤーを席の順に、次に戦場のクリーチャー、プレインズウォーカー、バトルを戦場の順に。「クリーチャー」の対象は戦場のクリーチャーを戦場の順に。解決のときの判定：プレイヤーは試合にいること、オブジェクトは同じ ID で戦場にあり、条件を満たすこと（CR 400.7）。E2 には呪禁、被覆、プロテクションがない。

**G12. AI**（`mettle-policy/src/lib.rs:177-187`）：ランダムの AI は `ChooseTarget`、`PayMana`、`ManaStep` で `index(n)` を引く。選択肢が1つなら聞かない。`GreedyPolicy::default()` は乱数を使わない。

## ファイルの構成

`crates/mettle-core/src/`

| ファイル | 責任 |
| --- | --- |
| `cost.rs`（新） | コストの部品の純粋な部分：`CostReq`、`Source`、`payable`、`enumerate_plans`（G4） |
| `chars.rs`（新） | 特性の入口 `Game::chars` と、借用の窓 `Chars`（決めたことの6） |
| `card/mod.rs` | `FaceDef` のコスト、キーワード、呪文。`Keywords`、`Filter`、`TargetSpec`、`SpellDef`、`SpellEffect` |
| `card/lower.rs` | クリーチャー、インスタント、ソーサリーの lower |
| `state/stack.rs` | `Target`、`CastInfo`、`StackItem`、`Stack`（`forget`） |
| `state/objects.rs` | オブジェクトのダメージ |
| `state/turn.rs` | ステップの列（決めたことの7） |
| `state/players.rs` | マナを使う関数 |
| `decision.rs` | `Action::Cast`、`AbilityRef` を持つ `ActivateMana`、`ChooseTarget`、`PayMana`、`ManaStep`、`PaymentPlan`、`ManaStep` |
| `engine.rs` | `decide` の `resume`、`Task::Cast`、`Task::ManualPay`、`Task::Resolve` |
| `procs/zone_move.rs` | `MoveRequest`、`MoveCause`、スタックの項目を作る |
| `procs/targets.rs`（新） | `legal_targets`、`target_ok`（判定は1つ） |
| `procs/pay.rs`（新） | マナの出どころ、計画で払う、手動の支払いの手 |
| `procs/cast.rs`（新） | 唱えられるか、唱える手続き、巻き戻し（KD-2） |
| `procs/resolve.rs`（新） | 解決と、E2 の呪文の効果 |
| `procs/damage.rs`（新） | ダメージ、ライフの増減、破壊 |
| `procs/priority.rs` | 手札の順の行動、スタックがあるときのパス |
| `procs/mana.rs` | `AbilityRef` で指すマナ能力、決まった袋での起動 |
| `procs/sba.rs` | CR 704.5f、704.5g |
| `procs/cleanup.rs` | CR 514.2 |
| `procs/turn.rs` | ステップの列で次のステップを決める |
| `invariants.rs` | `check_rerun`、スタックと領域の一致、ダメージ |
| `view.rs` | スタック、ダメージ、`ViewSnapshot`、差分の監査 |
| `label.rs` | 新しい判断と行動の表示（G10） |
| `events.rs` | 新しいイベント |
| `cr.rs` | 新しい判断の CR |
| `testing.rs` | E2 の13枚のプールとテストの道具 |

`crates/mettle-parity/src/`：`cards.rs`（E2 の13枚を両方のエンジンに。古い定義から新しい入力を作る）、`decks.rs`（呪文の入ったデッキ）、`snapshot.rs`（オブジェクトの位置、対象、計画、手、スタック、ダメージ）、`run.rs`（デッキの種類、ほかの席の投了、greedy、パニックの持ち主）、`known.rs`（KD-2）、`suite.rs`（`e2` と `e2-smoke`）。`crates/mettle-mtg/src/main.rs`（`--suite e2`）。

## E2 で入れないもの

起動型能力と誘発型能力、マナ以外のコスト、コストの増減、X、混成とファイレクシアの記号、代替コスト、モード、キッカー、IR の実行、カード専用の手続き、mettle-library（E3）。戦闘、召喚酔い、キーワードの働き、誘発、置換効果、再開できる移動のタスク、特性と層、伝説のルール、CR 514.3a、統率者、ループ、決定化（E4）。キャッシュとベンチマーク（E5）。`GameBuilder`（mettle-tools）。

---

### Task 1: `decide` が戻り先を取る形と、回し直しの確かめ（Q48）

**Files:**
- Modify: `crates/mettle-core/src/engine.rs`、`crates/mettle-core/src/procs/{priority.rs, cleanup.rs, mulligan.rs}`、`crates/mettle-core/src/state/procedure.rs`、`crates/mettle-core/src/invariants.rs`、`crates/mettle-core/tests/common/mod.rs`
- Modify: `crates/mettle-parity/src/run.rs`（`check_new` が `check_rerun` も呼ぶ）

**Interfaces:**
- Consumes: E1 の `Task`、`Procedure::{ask, take_pending, pop_task, push_task}`、`Game::{fork, run}`
- Produces:

```rust
// engine.rs
impl Game {
    /// Pushes `resume` (the task the answer goes to), then asks. The only way to ask.
    pub(crate) fn decide(&mut self, player: PlayerId, kind: DecisionKind, cr: CrRef, resume: Task);
}
// state/procedure.rs
impl Procedure {
    /// The next decision's id (read by check_rerun).
    pub(crate) fn next_decision(&self) -> u64;
    /// Puts the decision counter and the pending decision's id back (check_rerun only).
    pub(crate) fn restore_decision_ids(&mut self, pending: DecisionId, next: u64);
}
// invariants.rs
impl Game {
    /// Runs the pending decision's task again on a fork: it must ask the same
    /// decision (player, kind, options, rule) and leave the same state, apart
    /// from decision ids. Ok when no decision is pending.
    pub fn check_rerun(&self) -> Result<(), String>;
}
```

- [x] **Step 1: 落ちるテストを書く**

`crates/mettle-core/src/invariants.rs` の `mod tests` に（`Task` に `#[cfg(test)] TestBumpThenAsk` を足す。その手続きは P1 のライフを 1 増やしてから `Priority { actions: vec![Action::Pass] }` を `resume = Task::TestBumpThenAsk` で出す。答えは何もしない）：

```rust
#[test] // Q48: asking again must change nothing
fn rerun_holds_for_every_e1_decision_kind() {
    let mut g = Game::new(lands(), &setup(vec![mixed(9); 2], Some(P1)))
        .unwrap_or_else(|e| panic!("{e}"));
    let (mut seen, mut mulliganed) = (std::collections::BTreeSet::new(), false);
    // P1 mulligans once (BottomCard); then everyone passes and never plays a
    // land, so P2's hand reaches 8 in turn 2 (Discard).
    while let Some(d) = g.pending().cloned() {
        let tag = d.kind.tag();
        seen.insert(tag);
        g.check_rerun().unwrap_or_else(|e| panic!("{tag}: {e}"));
        let option = if tag == "Mulligan" && !mulliganed { mulliganed = true; 1 } else { 0 };
        g.apply_option(option).unwrap_or_else(|e| panic!("{e}"));
        if seen.len() == 4 || g.state().turn().number() > 12 { break; }
    }
    for tag in ["Mulligan", "BottomCard", "Priority", "Discard"] {
        assert!(seen.contains(tag), "{tag} not reached: {seen:?}");
    }
}

#[test]
fn rerun_catches_a_procedure_that_changes_the_game_before_asking() {
    let mut g = Game::setup(lands(), &setup(vec![mixed(9); 2], Some(P1)))
        .unwrap_or_else(|e| panic!("{e}"));
    g.push_task(Task::TestBumpThenAsk);
    g.run();
    assert!(g.check_rerun().is_err());
}
```

（Mulligan の選択肢は 0 が Keep、1 が Mulligan。`Game::setup` は E1 の、最初のタスクを積む前の試合を返す関数。）

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core rerun`
Expected: FAIL（`check_rerun` と `TestBumpThenAsk` がない）

- [x] **Step 3: `decide` に `resume` を足し、E1 の判断を出す場所（優先権、クリンナップ、マリガンの宣言、下に置くカード）をすべて書き換え、`check_rerun` を実装する**

`check_rerun`：`fork` した試合で保留中の判断を取り、一番上のタスクを取って積み直し、`run` する。出た判断が元と（ID 以外）等しいことを確かめ、`restore_decision_ids` で ID を戻してから `GameState` を `==` で比べる。違えば、判断の種類と、違った部品の名前を返す。`tests/common/mod.rs` の `passive` と `until` は、判断ごとに `check_rerun` を呼んで、失敗したら panic する。`mettle-parity` の `check_new` は、不変条件とビューの監査の前に `check_rerun` を呼ぶ。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`、`cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS（E1 のテストと照合のテストも通る）

- [x] **Step 5: Commit**

```bash
git add crates/mettle-core crates/mettle-parity
git commit -m "mettle-core: decide takes the task to resume; check_rerun proves a decision can be asked again (Q48)"
```

---

### Task 2: ステップの列（Q51）

**Files:**
- Modify: `crates/mettle-core/src/state/turn.rs`、`crates/mettle-core/src/procs/turn.rs`、`crates/mettle-core/src/hash.rs`、`crates/mettle-core/tests/fork.rs`

**Interfaces:**
- Produces:

```rust
// state/turn.rs
impl TurnState {
    /// The steps still to come this turn, next first.
    pub fn upcoming(&self) -> &[Step];
    /// CR 500.1: the steps of a turn after its untap step, in order:
    /// Upkeep, Draw, PrecombatMain, BeginCombat, DeclareAttackers,
    /// DeclareBlockers, CombatDamage, EndCombat, PostcombatMain, End, Cleanup.
    pub(crate) fn schedule_turn(&mut self);
    /// Takes the next step off the list; `None` when the turn is over.
    pub(crate) fn next_step(&mut self) -> Option<Step>;
    /// CR 500.11: these steps are skipped (removed from the list).
    pub(crate) fn skip_steps(&mut self, steps: &[Step]);
    /// CR 500.9: an added step comes directly after the current one (the most recently added first).
    pub(crate) fn add_step_next(&mut self, step: Step);
}
// hash.rs
pub const STATE_HASH_VERSION: u32 = 2;
```

- [x] **Step 1: 落ちるテストを書く**（`state/turn.rs` の `mod tests`）

```rust
#[test] // CR 500.1, CR 508.8
fn a_turn_lists_its_steps_and_skipping_removes_them() {
    let mut t = TurnState::new(2);
    t.begin(P1);
    t.schedule_turn();
    assert_eq!(t.upcoming().len(), 11);
    assert_eq!(t.next_step(), Some(Step::Upkeep));
    t.skip_steps(&[Step::DeclareBlockers, Step::CombatDamage]);
    let rest: Vec<Step> = std::iter::from_fn(|| t.next_step()).collect();
    assert_eq!(rest, vec![
        Step::Draw, Step::PrecombatMain, Step::BeginCombat, Step::DeclareAttackers,
        Step::EndCombat, Step::PostcombatMain, Step::End, Step::Cleanup,
    ]);
}

#[test] // CR 500.9
fn an_added_step_comes_next() {
    let mut t = TurnState::new(2);
    t.begin(P1);
    t.schedule_turn();
    t.add_step_next(Step::Cleanup);
    assert_eq!(t.next_step(), Some(Step::Cleanup));
    assert_eq!(t.next_step(), Some(Step::Upkeep));
}
```

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core --lib turn`
Expected: FAIL

- [x] **Step 3: 列を実装し、`end_step` を書き換える**

`begin_turn` が `begin` の後で `schedule_turn` を呼ぶ。`end_step`：マナ・プールを空にし、今のステップが `DeclareAttackers` なら（E2 ではいつも攻撃クリーチャーがいないので）`skip_steps(&[DeclareBlockers, CombatDamage])`（CR 508.8）、`next_step()` が `Some(s)` なら `set_step(s)` して `BeginStep`、`None` なら `BeginTurn`。列は `TurnState` の項目なので `GameState` の形が変わる：`STATE_HASH_VERSION` を 2 にし、`tests/fork.rs` の固定の値を新しい値に書き直す（決めたことの13）。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`、`cargo build --release`、`./target/release/mettle dev parity --suite e1 --threads 22`
Expected: PASS。e1 は説明なし 0（説明済みは KD-1 だけ）。

- [x] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: a turn keeps its upcoming steps; CR 508.8 removes the skipped ones (Q51); state hash version 2"
```

---

### Task 3: 特性の入口と、マナ能力を指す `AbilityRef`（Q50 の1と2）

**Files:**
- Create: `crates/mettle-core/src/chars.rs`
- Modify: `crates/mettle-core/src/{lib.rs, card/mod.rs, decision.rs, label.rs, view.rs, invariants.rs, game.rs, testing.rs}`、`crates/mettle-core/src/procs/{priority.rs, mana.rs}`、`crates/mettle-parity/src/snapshot.rs`

**Interfaces:**
- Consumes: E1 の `FaceDef`、`ManaAbilityDef`、`AbilityRef`、`AbilitySlot`
- Produces:

```rust
// card/mod.rs: ManaType, EngineAbility, AbilitySlot, AbilityRef に Serialize, Deserialize を derive

// chars.rs
/// An object's characteristics as rule code reads them (CR 109.3). E2: the
/// printed face its FaceState names (CR 712.8); E4 replaces the body with
/// the layers (CR 613.1) and keeps the methods.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Chars<'g> { /* card: DefId, face index, &'g FaceDef, &'g CardPool */ }
impl Game {
    /// The one place rule code reads characteristics from (design §5.4).
    pub(crate) fn chars(&self, id: ObjectId) -> Option<Chars<'_>>;
}
impl<'g> Chars<'g> {
    pub(crate) fn name(&self) -> &'g str;
    pub(crate) fn is_land(&self) -> bool;
    pub(crate) fn has_type(&self, t: CardType) -> bool;
    pub(crate) fn mana_abilities(&self) -> &'g [ManaAbilityDef];
    /// The reference of one of this face's abilities.
    pub(crate) fn ability(&self, slot: AbilitySlot) -> AbilityRef;
    /// The mana ability `r` names, if the object has it.
    pub(crate) fn mana_ability(&self, r: AbilityRef) -> Option<&'g ManaAbilityDef>;
}

// decision.rs
pub enum Action {
    Pass,
    PlayLand(ObjectId),
    /// Activate a mana ability (CR 605.3a) of `source`.
    ActivateMana { source: ObjectId, ability: AbilityRef },
}

// procs/mana.rs
impl Game {
    pub(crate) fn can_activate_mana(&self, source: ObjectId, ability: AbilityRef) -> bool;
    /// CR 605.3b. `bag`: the outcome a payment fixed; `None` takes the ability's only outcome.
    pub(crate) fn activate_mana(&mut self, source: ObjectId, ability: AbilityRef, bag: Option<ManaBag>);
}

// testing.rs
pub(crate) const PLAINS: DefId = DefId(0); /* ISLAND 1, SWAMP 2, MOUNTAIN 3, FOREST 4, WASTES 5（lands() の順） */
```

`Game::printed_face` は `chars.rs` の中だけで使う非公開の関数にする。規則のコード（優先権、マナ、表示、ビュー、不変条件）は `chars` から読む。

- [x] **Step 1: 落ちるテストを書く**

`chars.rs` の `mod tests`：

```rust
#[test] // CR 305.6, CR 109.3
fn chars_read_the_shown_face_and_name_its_abilities() {
    let mut g = Game::setup(lands(), &setup(vec![vec![FOREST; 4], vec![WASTES; 4]], None))
        .unwrap_or_else(|e| panic!("{e}"));
    let forest = *g.state().zone(ZoneId::Library(P1)).last().unwrap_or_else(|| panic!("empty"));
    let c = g.chars(forest).unwrap_or_else(|| panic!("no chars"));
    assert_eq!((c.name(), c.is_land()), ("Test Forest", true));
    let r = c.ability(AbilitySlot::Engine(EngineAbility::BasicLandMana(ManaType::Green)));
    assert_eq!(r.card, FOREST);
    assert_eq!(c.mana_ability(r).map(|m| m.bags.to_vec()), Some(vec![[0, 0, 0, 0, 1, 0]]));
    let other = AbilityRef { card: WASTES, face: 0, slot: AbilitySlot::Printed(0) };
    assert!(c.mana_ability(other).is_none());
    let moved = g.move_object(forest, ZoneId::Graveyard(P1), Place::Top, None)
        .unwrap_or_else(|| panic!("no move"));
    assert!(g.chars(forest).is_none() && g.chars(moved).is_some());
}
```

（`move_object` は E1 の形。Task 5 で `MoveRequest` を受ける形に変わり、このテストもそれに合わせて直す。）

`label.rs` の `labels_name_cards_in_option_order` を、`ActivateMana` が `AbilityRef` を持つ形に直す（表示は変わらない）。

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core chars label`
Expected: FAIL

- [x] **Step 3: `chars` を実装し、`Action::ActivateMana` を `AbilityRef` に変え、読み出しを `chars` に寄せる**

照合の `ActionSnapshot::ActivateMana { source, ability: u8 }` は変えず、新しいエンジンの側で `AbilityRef` を「その面のマナ能力の並びの中の位置」（`mana_abilities().iter().position(|m| m.slot == r.slot)`）に直して比べる。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`、`cargo clippy --workspace --all-targets -- -D warnings`、`./target/release/mettle dev parity --suite smoke`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add crates/mettle-core crates/mettle-parity
git commit -m "mettle-core: one characteristics accessor; mana actions name their ability by AbilityRef (Q50)"
```

---

### Task 4: クリーチャーと呪文の定義（lower）

**Files:**
- Create: `crates/mettle-core/src/cost.rs`（この Task では `CostReq` だけ）
- Modify: `crates/mettle-core/src/{lib.rs, chars.rs, testing.rs}`、`crates/mettle-core/src/card/{mod.rs, lower.rs}`、`crates/mettle-core/tests/cards.rs`

**Interfaces:**
- Produces:

```rust
// cost.rs
/// What remains to be paid of a mana cost (CR 202.1a), by kind of symbol.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct CostReq { pub(crate) colored: [u32; 5], pub(crate) colorless: u32, pub(crate) generic: u32 }
impl CostReq {
    /// `None` if the cost has a symbol other than generic, colored or {C} (plan E3).
    pub(crate) fn from_cost(cost: &mettle_types::ManaCost) -> Option<CostReq>;
    pub(crate) fn is_paid(&self) -> bool;
    pub(crate) fn total(&self) -> u32;
    /// Pays one unit with mana of type `t`: its colored symbol, else {C}, else generic.
    pub(crate) fn pay_one(&mut self, t: ManaType) -> bool;
    /// One entry per colored or {C} symbol, W U B R G C order.
    pub(crate) fn specific_units(&self) -> SmallVec<[ManaType; 8]>;
}

// card/mod.rs
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct Keywords(u32);
impl Keywords { pub(crate) const DEFENDER: Keywords; pub(crate) fn has(self, k: Keywords) -> bool; pub(crate) fn with(self, k: Keywords) -> Keywords; }
/// What a target may be: players, and permanents with any of these card types.
/// One form for every target filter (design §5.3); E3 adds conditions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Filter { pub(crate) players: bool, pub(crate) types: u16 }
impl Filter {
    /// CR 115.4: a creature, player, planeswalker or battle.
    pub(crate) const ANY: Filter;
    pub(crate) const CREATURE: Filter;
}
/// One target a spell requires (exactly one; "up to" is plan E3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct TargetSpec { pub(crate) filter: Filter }
/// E2's spell effects, replaced by the IR interpreter in plan E3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SpellEffect { DamageTarget(u32), DestroyTarget, Draw(u32), GainLife(u32) }
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SpellDef { pub(crate) targets: SmallVec<[TargetSpec; 1]>, pub(crate) effect: SpellEffect }
// FaceDef に足す項目：cost: Option<CostReq>, keywords: Keywords, spell: Option<SpellDef>

// chars.rs に足す
impl<'g> Chars<'g> {
    pub(crate) fn cost(&self) -> Option<CostReq>;
    pub(crate) fn power(&self) -> Option<i32>;
    pub(crate) fn toughness(&self) -> Option<i32>;
    pub(crate) fn keywords(&self) -> Keywords;
    pub(crate) fn spell(&self) -> Option<&'g SpellDef>;
    /// CR 110.4: artifact, battle, creature, enchantment, land or planeswalker.
    pub(crate) fn is_permanent(&self) -> bool;
}

// testing.rs（PLAINS〜WASTES は Task 3 のまま）
pub(crate) const WALL: DefId = DefId(6);
pub(crate) const BOLT: DefId = DefId(7);
pub(crate) const BLAST: DefId = DefId(8);
pub(crate) const MURDER: DefId = DefId(9);
pub(crate) const INSIGHT: DefId = DefId(10);
pub(crate) const STUDY: DefId = DefId(11);
pub(crate) const RENEWAL: DefId = DefId(12);
/// The 13 E2 cards (decision 1), with these DefIds.
pub(crate) fn spells() -> Arc<CardPool>;
```

`spells()` の入力は古い `test_set` と同じ形にする：Test Wall `{1}{W}` `Creature — Wall` 0/4、`Ability::Keyword(Keyword::Defender)`。Test Bolt `{R}` Instant、`Ability::Spell` で `targets: [TargetSpec { what: Any, up_to: None }]`、`DealDamage { to: Recipient::Target(0), amount: Fixed(3) }`。Test Blast `{2}{R}` Sorcery、同じ形で 5。Test Murder `{1}{B}{B}` Instant、`targets: [Object(ObjectFilter { types: ["creature"], ..Default })]`、`Destroy(ObjectSet::One(ObjectRef::Target(0)))`。Test Insight `{1}{U}` Instant `Draw { who: You, amount: Fixed(2) }`。Test Study `{2}{U}` Sorcery、3枚。Test Renewal `{W}` Instant `GainLife { who: You, amount: Fixed(4) }`。色はマナ・コストの色（古い `synthetic` と同じ）。

`lower` が受け付けるもの（ほかは拒否し、理由はこの文字列を含む）：

| 入力 | 拒否の理由 |
| --- | --- |
| 土地、クリーチャー、インスタント、ソーサリー以外のカード・タイプを持つ | `only lands, creatures, instants and sorceries before plan E3` |
| 土地でなく、マナ・コストに不特定、色、`{C}` 以外の記号がある | `mana cost: only generic, colored and {C} symbols before plan E3` |
| クリーチャーで、パワーかタフネスが固定でない | `creature needs a fixed power and toughness before plan E4` |
| `Keyword` が防衛以外 | `keyword {k:?}: only defender before plan E4` |
| クリーチャーのマナ能力 | `ability {i}: a creature's mana ability needs summoning sickness (plan E4)` |
| インスタントかソーサリーで、上の4つの形の呪文の能力がちょうど1つでない、または代替コスト、追加コスト、対象ごとの追加コスト、コストの減少がある | `ability {i}: not supported before plan E3`（能力がないなら `an instant or sorcery needs one spell ability`） |

- [x] **Step 1: 落ちるテストを書く**（`tests/cards.rs` と `card/lower.rs` の `mod tests`、`cost.rs` の `mod tests`）

```rust
#[test] // CR 202.1a, CR 107.4b
fn cost_requirements_count_symbols_and_pay_colored_first() {
    let mut r = CostReq::from_cost(&"{1}{B}{B}".parse().unwrap_or_default())
        .unwrap_or_else(|| panic!("plain cost"));
    assert_eq!((r.colored, r.colorless, r.generic, r.total()), ([0, 0, 2, 0, 0], 0, 1, 3));
    assert!(r.pay_one(ManaType::Black) && r.pay_one(ManaType::Red));
    assert!(!r.pay_one(ManaType::Green));
    assert_eq!(r.specific_units().as_slice(), &[ManaType::Black]);
    assert!(CostReq::from_cost(&"{X}{R}".parse().unwrap_or_default()).is_none());
    assert!(CostReq::from_cost(&"{G/U}".parse().unwrap_or_default()).is_none());
}

#[test]
fn the_e2_cards_lower() {
    let pool = spells();
    assert_eq!(pool.len(), 13);
    let face = |d| &pool.get(d).faces()[0];
    assert_eq!(face(WALL).spell, None);
    assert!(face(WALL).keywords.has(Keywords::DEFENDER));
    assert_eq!((face(WALL).power, face(WALL).toughness), (Some(0), Some(4)));
    let bolt = face(BOLT).spell.as_ref().unwrap_or_else(|| panic!("a spell"));
    assert_eq!((bolt.targets[0].filter, bolt.effect), (Filter::ANY, SpellEffect::DamageTarget(3)));
    let murder = face(MURDER).spell.as_ref().unwrap_or_else(|| panic!("a spell"));
    assert_eq!((murder.targets[0].filter, murder.effect), (Filter::CREATURE, SpellEffect::DestroyTarget));
    assert_eq!(face(STUDY).spell.as_ref().map(|s| (s.targets.len(), s.effect)), Some((0, SpellEffect::Draw(3))));
    assert_eq!(face(RENEWAL).cost.map(|c| c.colored), Some([1, 0, 0, 0, 0]));
}

#[test]
fn lower_names_what_it_cannot_run_yet() {
    // An artifact; a flier; an X spell; "up to one" target; a creature that taps for mana.
    for (input, reason) in [
        (card("Test Golem", "{3}", "Artifact Creature — Golem", Some((2, 2)), vec![]), "only lands, creatures, instants and sorceries"),
        (card("Test Bird", "{1}{U}", "Creature — Bird", Some((1, 1)), vec![keyword(Keyword::Flying)]), "keyword Flying: only defender"),
        (card("Test Fireball", "{X}{R}", "Sorcery", None, vec![damage_any(1)]), "mana cost: only generic, colored and {C}"),
        (card("Test Elf", "{G}", "Creature — Elf Druid", Some((1, 1)), vec![tap_for("{G}")]), "needs summoning sickness"),
    ] {
        let e = CardPool::from_inputs(&[input]).err().unwrap_or_else(|| panic!("{reason}"));
        assert!(e.reason.contains(reason), "{e}");
    }
}
```

（`card`、`keyword`、`damage_any` は `testing.rs` に足す小さな作り方の関数。名前は実装者が決めてよい。）

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core cost lower cards`
Expected: FAIL

- [x] **Step 3: `CostReq`、定義の型、`lower`、`Chars` の追加、`spells()` を実装する**

`CostReq` の各関数は古い `mana.rs:35-89` の意味を写す。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`、`cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: lower creatures, instants and sorceries with plain mana costs; the E2 card set"
```

---

### Task 5: スタックの部品、移動の依頼、忘れること、ダメージ、対象（Q47 の形、Q50 の3）

**Files:**
- Create: `crates/mettle-core/src/procs/targets.rs`
- Modify: `crates/mettle-core/src/state/{stack.rs, objects.rs, mod.rs}`、`crates/mettle-core/src/procs/{mod.rs, zone_move.rs, priority.rs, cleanup.rs, mulligan.rs, setup.rs, ending.rs}`、`crates/mettle-core/src/{lib.rs, invariants.rs, testing.rs}`、`crates/mettle-core/tests/fork.rs`

**Interfaces:**
- Consumes: Task 3 の `Chars`、Task 4 の `Filter`
- Produces:

```rust
// state/stack.rs
/// A target (CR 115.1). An object target keeps the id it had when chosen (CR 400.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Target { Player(PlayerId), Object(ObjectId) }
/// What was chosen as a spell was cast (design §5.2); plan E3 adds costs, X, modes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CastInfo { /* from: ZoneId, face: u8, targets: SmallVec<[Target; 1]>, slots: SmallVec<[u8; 1]> */ }
impl CastInfo {
    /// The zone the card was cast from (CR 601.2a).
    pub fn from(&self) -> ZoneId;
    pub fn face(&self) -> u8;
    pub fn targets(&self) -> &[Target];
    /// The target slot of each entry of `targets` (CR 601.2c).
    pub fn slots(&self) -> &[u8];
    pub(crate) fn add_target(&mut self, target: Target, slot: u8);
}
/// A spell on the stack (CR 405.1). Plan E3 adds abilities.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StackItem { /* object: ObjectId, controller: PlayerId, cast: CastInfo */ }
impl StackItem { pub fn object(&self) -> ObjectId; pub fn controller(&self) -> PlayerId; pub fn cast(&self) -> &CastInfo; }
impl Stack {
    pub(crate) fn items(&self) -> &[StackItem];          // bottom first
    pub(crate) fn top(&self) -> Option<&StackItem>;
    pub(crate) fn item_mut(&mut self, object: ObjectId) -> Option<&mut StackItem>;
    pub(crate) fn push(&mut self, item: StackItem);
    /// Q50 (3): the object left the stack zone; its item goes with it.
    pub(crate) fn forget(&mut self, object: ObjectId) -> Option<StackItem>;
}
// state/mod.rs
impl GameState {
    pub fn stack(&self) -> &[StackItem];
    pub(crate) fn stack_item_mut(&mut self, object: ObjectId) -> Option<&mut StackItem>;
    pub(crate) fn add_damage(&mut self, id: ObjectId, amount: u32);
    /// CR 514.2: damage on every permanent wears off.
    pub(crate) fn clear_damage(&mut self);
}
// state/objects.rs
impl GameObject { /// CR 120.3e: damage marked on it. Reset by a zone change (CR 400.7).
    pub fn damage(&self) -> u32; }

// procs/zone_move.rs
/// Why an object moves. Replacement effects (plan E4) look at it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MoveCause { Rule, Cast { caster: PlayerId, face: u8 } }
/// One zone change (design §5.4, Q47). Plan E4 makes it a resumable task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MoveRequest { pub(crate) object: ObjectId, pub(crate) to: ZoneId, pub(crate) place: Place, pub(crate) controller: Option<PlayerId>, pub(crate) cause: MoveCause }
impl MoveRequest {
    /// To the top of `to`, under its owner's control, for no special reason.
    pub(crate) fn new(object: ObjectId, to: ZoneId) -> MoveRequest;
    pub(crate) fn place(self, place: Place) -> MoveRequest;
    pub(crate) fn controller(self, p: PlayerId) -> MoveRequest;
    pub(crate) fn cause(self, cause: MoveCause) -> MoveRequest;
}
impl Game {
    /// The only way an object changes zone (CR 400.7). Entering the
    /// battlefield or the stack, it is controlled by `controller` (else its
    /// owner); entering the stack it gets its stack item, which only
    /// `MoveCause::Cast` may do (CR 601.2a).
    pub(crate) fn move_object(&mut self, req: MoveRequest) -> Option<ObjectId>;
}

// procs/targets.rs
impl Game {
    /// G11: players in the game in seat order, then permanents in battlefield order.
    pub(crate) fn legal_targets(&self, filter: Filter, you: PlayerId) -> Vec<Target>;
    /// The one judge of a target, used when choosing and when resolving (CR 608.2b).
    pub(crate) fn target_ok(&self, filter: Filter, target: Target, you: PlayerId) -> bool;
}

// testing.rs
/// P1 first with `players` copies of `deck`; everyone keeps; runs to P1's
/// first priority in turn 1's precombat main phase.
pub(crate) fn main_phase(players: usize, deck: Vec<DefId>) -> Game;
/// Creates `card` for `owner` in `zone` through the pipeline (a stack object
/// gets a stack item cast by its owner), then asks the pending decision again.
pub(crate) fn put(g: &mut Game, card: DefId, owner: PlayerId, zone: ZoneId) -> ObjectId;
```

`GameState::detach` は、オブジェクトがスタックの領域にいたら `Stack::forget` を呼ぶ（領域の移動でも、CR 800.4a の除去でも同じ）。`attach` はスタックの項目を作らない。項目は `move_object` が `MoveCause::Cast` のときだけ、新しいオブジェクトについて作る（`CastInfo { from: 元の領域, face, targets: [], slots: [] }`）。E1 の呼び出し（引く、土地のプレイ、捨てる、下に置く）はすべて `MoveRequest` に書き換える。

不変条件（`check_invariants`）に足す：スタックの領域の並びと、スタックの項目のオブジェクトの並びが同じ。項目のコントローラーが試合にいる。ダメージがあるのは戦場のオブジェクトだけ。

- [x] **Step 1: 落ちるテストを書く**（`procs/zone_move.rs`、`procs/targets.rs`、`state/stack.rs` の `mod tests`）

```rust
#[test] // CR 601.2a, CR 405.1, CR 400.7
fn a_cast_move_makes_a_stack_item_and_leaving_the_stack_forgets_it() {
    let mut g = main_phase(2, vec![MURDER; 20]);
    let bolt = put(&mut g, BOLT, P1, ZoneId::Hand(P1));
    let spell = g.move_object(MoveRequest::new(bolt, ZoneId::Stack)
        .controller(P1).cause(MoveCause::Cast { caster: P1, face: 0 }))
        .unwrap_or_else(|| panic!("no move"));
    let item = &g.state().stack()[0];
    assert_eq!((item.object(), item.controller(), item.cast().from()), (spell, P1, ZoneId::Hand(P1)));
    g.move_object(MoveRequest::new(spell, ZoneId::Graveyard(P1)));
    assert!(g.state().stack().is_empty());
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 800.4a
fn a_player_leaving_takes_their_spells_off_the_stack() {
    let mut g = main_phase(3, vec![MURDER; 20]);
    put(&mut g, BOLT, P2, ZoneId::Stack);
    put(&mut g, RENEWAL, P3, ZoneId::Stack);
    assert!(g.concede(P2));
    assert_eq!(g.state().stack().iter().map(StackItem::controller).collect::<Vec<_>>(), vec![P3]);
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // CR 115.4, CR 608.2b
fn targets_are_players_in_seat_order_then_permanents_in_battlefield_order() {
    let mut g = main_phase(3, vec![MURDER; 20]);
    let w2 = put(&mut g, WALL, P2, ZoneId::Battlefield);
    put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
    let w1 = put(&mut g, WALL, P1, ZoneId::Battlefield);
    assert!(g.concede(P3));
    use Target::{Object, Player};
    assert_eq!(g.legal_targets(Filter::ANY, P1), vec![Player(P1), Player(P2), Object(w2), Object(w1)]);
    assert_eq!(g.legal_targets(Filter::CREATURE, P1), vec![Object(w2), Object(w1)]);
    assert!(!g.target_ok(Filter::ANY, Player(P3), P1));
    let gone = g.move_object(MoveRequest::new(w2, ZoneId::Graveyard(P2)));
    assert!(gone.is_some() && !g.target_ok(Filter::CREATURE, Object(w2), P1));
}

#[test] // CR 120.3e, CR 400.7, CR 514.2
fn damage_stays_on_the_object_until_it_moves_or_wears_off() {
    let mut g = main_phase(2, vec![MURDER; 20]);
    let w = put(&mut g, WALL, P2, ZoneId::Battlefield);
    g.state_mut().add_damage(w, 3);
    assert_eq!(g.state().object(w).map(GameObject::damage), Some(3));
    g.state_mut().clear_damage();
    assert_eq!(g.state().object(w).map(GameObject::damage), Some(0));
    g.state_mut().add_damage(w, 1);
    let moved = g.move_object(MoveRequest::new(w, ZoneId::Hand(P2))).unwrap_or_else(|| panic!("no move"));
    assert_eq!(g.state().object(moved).map(GameObject::damage), Some(0));
}
```

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core --lib`
Expected: FAIL

- [x] **Step 3: スタックの部品、`MoveRequest`、`forget`、ダメージ、対象、不変条件、テストの道具を実装する**

`GameState` の形が変わるので、`tests/fork.rs` の固定のハッシュを書き直す（版は 2 のまま、決めたことの13）。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`、`cargo clippy --workspace --all-targets -- -D warnings`、`./target/release/mettle dev parity --suite e1 --threads 22`
Expected: PASS。e1 は説明なし 0。

- [x] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: the stack part, MoveRequest, forgetting a departed spell's item, damage and targets (Q47 shape, Q50)"
```

---

### Task 6: マナの支払い（コストの部品）

**Files:**
- Create: `crates/mettle-core/src/procs/pay.rs`
- Modify: `crates/mettle-core/src/{cost.rs, decision.rs, lib.rs}`、`crates/mettle-core/src/state/players.rs`、`crates/mettle-core/src/procs/{mod.rs, mana.rs}`

**Interfaces:**
- Consumes: Task 3 の `AbilityRef`、`activate_mana`、Task 4 の `CostReq`
- Produces:

```rust
// decision.rs
/// One way to pay a mana cost (CR 601.2g–h): sources to activate, in order,
/// then the mana spent from the pool by ManaType index.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PaymentPlan { pub activations: SmallVec<[(ObjectId, AbilityRef, ManaBag); 8]>, pub spend: [u32; 6] }
/// One step of paying by hand (CR 601.2g).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ManaStep { Activate { source: ObjectId, ability: AbilityRef, bag: ManaBag }, Spend(ManaType) }

// cost.rs
/// An untapped mana source its controller may activate while paying (CR 605.3a).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Source { pub(crate) object: ObjectId, pub(crate) abilities: SmallVec<[(AbilityRef, SmallVec<[ManaBag; 1]>); 2]>, pub(crate) key: (DefId, u32) }
pub(crate) const MAX_PLANS: usize = 32;
/// G4: whether `pool` and `sources` can pay `req`.
pub(crate) fn payable(req: &CostReq, pool: &ManaPool, sources: &[Source]) -> bool;
/// G4: outcome-distinct plans, at most MAX_PLANS, in the old engine's order.
pub(crate) fn enumerate_plans(req: &CostReq, pool: &ManaPool, sources: &[Source]) -> Vec<PaymentPlan>;

// state/players.rs
impl ManaPool { pub fn get(&self, t: ManaType) -> u32; }
impl PlayerState { pub(crate) fn spend_mana(&mut self, spend: [u32; 6]); }

// procs/pay.rs
impl Game {
    /// G4: `p`'s untapped permanents with {T}-only mana abilities, battlefield order.
    pub(crate) fn mana_sources(&self, p: PlayerId) -> Vec<Source>;
    /// Activates the plan's sources in order, then spends from the pool.
    pub(crate) fn pay_with_plan(&mut self, p: PlayerId, plan: &PaymentPlan);
    /// Manual steps that keep `remaining` payable (cast.rs:1410-1453): Spend for
    /// each type in the pool, W U B R G C order, then Activate for each source,
    /// ability and outcome.
    pub(crate) fn manual_steps(&self, p: PlayerId, remaining: &CostReq) -> Vec<ManaStep>;
}
```

- [x] **Step 1: 落ちるテストを書く**

`cost.rs` の `mod tests` に、古い `mana.rs:820-929` のテストの道具（`bag`、`src`、`land`、`req`。`testing::land` とは別の、このモジュールだけのもの）と4つのテスト（`feasibility`、`multi_mana_sources`、`plans_are_outcome_distinct`、`plans_use_pool_mana`）を、同じ入力と同じ期待のまま写す（`Source` の `abilities` は `AbilityRef { card: DefId(def), face: 0, slot: AbilitySlot::Printed(0) }` で作り、`key` は `(DefId(def), 0)`。古い `pool.add(t, n)` は `pool.0[t.index()] += n`）。それに加えて：

```rust
#[test] // G4: the order of plans is the old engine's
fn a_tapped_land_comes_before_floating_mana() {
    let mut pool = ManaPool::default();
    pool.0[ManaType::Red.index()] = 1;
    let plans = enumerate_plans(&req("{R}"), &pool, &[land(0, 4, ManaType::Red)]);
    assert_eq!(plans.len(), 2);
    assert_eq!(plans[0].activations.len(), 1);
    assert!(plans[1].activations.is_empty());
}
```

`procs/pay.rs` の `mod tests`：

```rust
#[test] // CR 605.3a
fn sources_are_untapped_lands_of_the_player_in_battlefield_order() {
    let mut g = main_phase(2, vec![MURDER; 20]);
    let m = put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
    put(&mut g, FOREST, P2, ZoneId::Battlefield);
    put(&mut g, WALL, P1, ZoneId::Battlefield);
    let s = put(&mut g, SWAMP, P1, ZoneId::Battlefield);
    let tapped = put(&mut g, WASTES, P1, ZoneId::Battlefield);
    g.state_mut().set_tapped(tapped, true);
    let objects: Vec<ObjectId> = g.mana_sources(P1).iter().map(|s| s.object).collect();
    assert_eq!(objects, vec![m, s]);
}

#[test] // CR 601.2g: only steps that keep the payment completable
fn manual_steps_keep_the_payment_possible() {
    let mut g = main_phase(2, vec![MURDER; 20]);
    for card in [SWAMP, SWAMP, MOUNTAIN] { put(&mut g, card, P1, ZoneId::Battlefield); }
    g.state_mut().player_mut(P1).add_mana([0, 0, 0, 0, 1, 0]);
    let mut left = CostReq::from_cost(&"{1}{B}{B}".parse().unwrap_or_default()).unwrap_or_default();
    let names = |g: &Game, steps: &[ManaStep]| -> Vec<String> { /* "Spend {G}" / "Tap Test Swamp for {B}" */ };
    let steps = g.manual_steps(P1, &left);
    assert_eq!(names(&g, &steps), ["Spend {G}", "Tap Test Swamp for {B}", "Tap Test Swamp for {B}", "Tap Test Mountain for {R}"]);
    left.pay_one(ManaType::Green);
    g.state_mut().player_mut(P1).spend_mana([0, 0, 0, 0, 1, 0]);
    assert_eq!(names(&g, &g.manual_steps(P1, &left)).len(), 3);
    let mountain = g.mana_sources(P1)[2].clone();
    g.activate_mana(mountain.object, mountain.abilities[0].0, None);
    // {R} can pay neither {B}: no Spend step; the two Swamps remain.
    assert_eq!(names(&g, &g.manual_steps(P1, &left)), ["Tap Test Swamp for {B}", "Tap Test Swamp for {B}"]);
}
```

（`names` の中身は Task 7 の表示と同じ文字列を作る小さな関数。Task 7 の後はその表示を使ってよい。）

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core cost pay`
Expected: FAIL

- [x] **Step 3: `payable`、`enumerate_plans`、`mana_sources`、`pay_with_plan`、`manual_steps` を実装する**

`payable` と `enumerate_plans` は `mana.rs:143-408` の意味を写す（G4）。`mana_sources` の鍵は（カードの定義、ダメージ）。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`、`cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: the cost part pays mana: feasibility, outcome-distinct plans and manual steps in the old engine's order"
```

---

### Task 7: 唱える手続きと行動の候補

**Files:**
- Create: `crates/mettle-core/src/procs/cast.rs`
- Modify: `crates/mettle-core/src/{decision.rs, engine.rs, label.rs, cr.rs, events.rs, lib.rs, testing.rs}`、`crates/mettle-core/src/procs/{mod.rs, priority.rs}`、`crates/mettle-parity/src/snapshot.rs`（新しい種類を `DecisionDetail::Other` に落とさないよう、`of_new` の match を広げるだけ）

**Interfaces:**
- Consumes: Task 1 の `decide`、Task 4 の `Chars::{cost, spell, is_permanent}`、Task 5 の `MoveRequest`、`MoveCause::Cast`、`legal_targets`、`stack_item_mut`、Task 6 の計画と手
- Produces:

```rust
// decision.rs
pub enum Action {
    Pass,
    PlayLand(ObjectId),
    /// CR 601.2: cast `card` showing face `face` (design §5.7; 0 until plan E3).
    Cast { card: ObjectId, face: u8 },
    ActivateMana { source: ObjectId, ability: AbilityRef },
}
pub enum DecisionKind {
    // E1 の4つに加えて
    /// CR 601.2c: a target for slot `slot` of `spell`; `None` (option 0) only once the slot needs no more.
    ChooseTarget { spell: ObjectId, slot: u8, targets: Vec<Option<Target>> },
    /// CR 601.2h: one option per plan, then a last option to pay by hand.
    PayMana { spell: ObjectId, plans: Vec<PaymentPlan> },
    /// CR 601.2g: one step of paying by hand.
    ManaStep { spell: ObjectId, steps: Vec<ManaStep> },
}
// tag(): "ChooseTarget"、"PayMana"、"ManaStep"。option_count：targets.len()、plans.len() + 1、steps.len()。
// has_decline：ChooseTarget で先頭が None のときだけ。

// cr.rs
pub(crate) const TARGETS: CrRef;   // CR 601.2c
pub(crate) const PAY_MANA: CrRef;  // CR 601.2h
pub(crate) const MANA_STEP: CrRef; // CR 601.2g

// engine.rs
pub(crate) enum Task { /* E1 の…, */ Cast(CastTask), ManualPay(ManualPayTask) }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct CastTask { pub(crate) spell: ObjectId, pub(crate) caster: PlayerId, pub(crate) stage: CastStage }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum CastStage { Targets { slot: u8 }, Pay, Done }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ManualPayTask { pub(crate) spell: ObjectId, pub(crate) payer: PlayerId, pub(crate) remaining: CostReq }

// events.rs
Event::SpellCast { player: PlayerId, object: ObjectId, card: DefId }
/// CR 733.1: a cast that could not be completed was reversed (KD-2).
Event::CastRewound { player: PlayerId, object: ObjectId }

// procs/cast.rs
impl Game {
    /// G2.
    pub(crate) fn can_cast(&self, p: PlayerId, card: ObjectId, sorcery_timing: bool) -> bool;
    /// G3: priority to the caster (CR 117.3c), the card to the stack (CR 601.2a), the procedure.
    pub(crate) fn begin_cast(&mut self, p: PlayerId, card: ObjectId, face: u8);
    pub(crate) fn cast_step(&mut self, t: CastTask);
    pub(crate) fn cast_answer(&mut self, t: CastTask, decision: PendingDecision, option: usize);
    pub(crate) fn manual_pay_step(&mut self, t: ManualPayTask);
    pub(crate) fn manual_pay_answer(&mut self, t: ManualPayTask, decision: PendingDecision, option: usize);
}
// testing.rs
/// Applies the first option with this label; panics if there is none.
pub(crate) fn choose(g: &mut Game, label: &str);
/// Chooses `Cast {card}`, then each target label in order, then the first payment plan.
pub(crate) fn cast(g: &mut Game, card: &str, targets: &[&str]);
/// Option 0 while the decision is Priority and the stack is not empty.
pub(crate) fn pass_until_resolved(g: &mut Game);
/// Option 0 until `stop` holds (or the game ends).
pub(crate) fn pass_until(g: &mut Game, stop: impl Fn(&Game) -> bool);
/// The card names in zone `z`, in its order.
pub(crate) fn zone_names(g: &Game, z: ZoneId) -> Vec<String>;
```

どの段階も、判断を出す前に状態を変えない（Task 1 の `check_rerun` が確かめる）。対象の段階で、必須の欄に候補が1つもなければ（投了で回し直したときだけ起きる）、呪文を `CastInfo::from` の一番上へ戻し（`MoveRequest::new(spell, from)`）、`CastRewound` を記録して手続きを終える（決めたことの9）。優先権の行動は G1 の並びにする（手札を1回だけなめ、土地なら `PlayLand`、そうでなければ `Cast`）。

- [x] **Step 1: 落ちるテストを書く**（`procs/cast.rs` の `mod tests`）

```rust
#[test] // G1, CR 305.2, CR 601.2
fn hand_order_mixes_land_plays_and_casts() {
    let mut g = main_phase(2, vec![MURDER; 20]);
    put(&mut g, MOUNTAIN, P1, ZoneId::Hand(P1));
    put(&mut g, BOLT, P1, ZoneId::Hand(P1));
    put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
    assert_eq!(g.option_labels(), ["Pass", "Play Test Mountain", "Cast Test Bolt", "Tap Test Mountain for {R}"]);
}

#[test] // CR 117.1a, CR 302.1, CR 307.1
fn sorcery_speed_needs_your_main_phase_and_an_empty_stack() {
    let mut g = main_phase(2, vec![MURDER; 20]);
    for card in [BLAST, WALL, STUDY, BOLT, INSIGHT, RENEWAL] { put(&mut g, card, P1, ZoneId::Hand(P1)); }
    for _ in 0..4 { put(&mut g, PLAINS, P1, ZoneId::Battlefield); }
    put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
    put(&mut g, ISLAND, P1, ZoneId::Battlefield);
    let casts = |g: &Game| g.option_labels().into_iter().filter(|l| l.starts_with("Cast")).collect::<Vec<_>>();
    assert_eq!(casts(&g), ["Cast Test Blast", "Cast Test Wall", "Cast Test Study", "Cast Test Bolt", "Cast Test Insight", "Cast Test Renewal"]);
    put(&mut g, RENEWAL, P2, ZoneId::Stack);
    assert_eq!(casts(&g), ["Cast Test Bolt", "Cast Test Insight", "Cast Test Renewal"]);
}

#[test] // CR 601.2c, CR 202.1a
fn spells_without_a_legal_target_or_the_mana_are_not_offered() {
    let mut g = main_phase(2, vec![MURDER; 20]);
    put(&mut g, SWAMP, P1, ZoneId::Battlefield);
    put(&mut g, SWAMP, P1, ZoneId::Battlefield);
    assert!(!g.option_labels().iter().any(|l| l == "Cast Test Murder"));  // no creature
    put(&mut g, WALL, P2, ZoneId::Battlefield);
    assert!(!g.option_labels().iter().any(|l| l == "Cast Test Murder"));  // {1}{B}{B} from two Swamps
    put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
    assert!(g.option_labels().iter().any(|l| l == "Cast Test Murder"));
}

#[test] // CR 601.2a, 601.2c, 601.2h, 601.2i, CR 117.3c
fn casting_bolt_asks_its_target_then_its_payment() {
    let mut g = main_phase(2, vec![MURDER; 20]);
    put(&mut g, BOLT, P1, ZoneId::Hand(P1));
    let m = put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
    put(&mut g, WALL, P2, ZoneId::Battlefield);
    choose(&mut g, "Cast Test Bolt");
    assert_eq!(g.pending().map(|d| d.kind.tag()), Some("ChooseTarget"));
    assert_eq!(g.option_labels(), ["Target P1", "Target P2", "Target Test Wall (P2)"]);
    choose(&mut g, "Target P2");
    assert_eq!(g.option_labels(), ["Pay with Test Mountain", "Pay manually"]);
    choose(&mut g, "Pay with Test Mountain");
    let item = &g.state().stack()[0];
    assert_eq!((item.controller(), item.cast().targets()), (P1, &[Target::Player(P2)][..]));
    assert!(g.state().object(m).is_some_and(GameObject::tapped));
    let d = g.pending().unwrap_or_else(|| panic!("over"));
    assert_eq!((d.kind.tag(), d.player), ("Priority", P1));
    assert!(g.events().iter().any(|e| matches!(e, Event::SpellCast { player: P1, card: BOLT, .. })));
}

#[test] // G4, G10
fn floating_mana_is_a_plan_after_the_land() {
    let mut g = main_phase(2, vec![MURDER; 20]);
    put(&mut g, BOLT, P1, ZoneId::Hand(P1));
    put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
    g.state_mut().player_mut(P1).add_mana([0, 0, 0, 1, 0, 0]);
    choose(&mut g, "Cast Test Bolt");
    choose(&mut g, "Target P2");
    assert_eq!(g.option_labels(), ["Pay with Test Mountain", "Pay with 1 from pool", "Pay manually"]);
}

#[test] // CR 601.2g
fn paying_by_hand_ends_when_the_cost_is_paid() {
    let mut g = main_phase(2, vec![MURDER; 20]);
    put(&mut g, BOLT, P1, ZoneId::Hand(P1));
    put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
    choose(&mut g, "Cast Test Bolt");
    choose(&mut g, "Target P2");
    choose(&mut g, "Pay manually");
    assert_eq!(g.option_labels(), ["Tap Test Mountain for {R}"]);
    choose(&mut g, "Tap Test Mountain for {R}");
    assert_eq!(g.option_labels(), ["Spend {R}"]);
    choose(&mut g, "Spend {R}");
    assert_eq!(g.pending().map(|d| d.kind.tag()), Some("Priority"));
    assert_eq!(g.state().player(P1).map(|p| p.mana_pool().0), Some([0; 6]));
}

#[test] // Q48, CR 800.4a
fn conceding_while_choosing_payment_asks_the_same_payment_again() {
    let mut g = main_phase(3, vec![MURDER; 20]);
    put(&mut g, BOLT, P1, ZoneId::Hand(P1));
    put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
    choose(&mut g, "Cast Test Bolt");
    choose(&mut g, "Target P2");
    let before = g.pending().cloned().unwrap_or_else(|| panic!("over"));
    assert!(g.concede(P3));
    let after = g.pending().cloned().unwrap_or_else(|| panic!("over"));
    assert_eq!((after.player, &after.kind), (before.player, &before.kind));
    assert_ne!(after.id, before.id);
}

#[test] // CR 733.1, KD-2
fn a_cast_whose_only_target_left_is_rewound() {
    let mut g = main_phase(3, vec![MURDER; 20]);
    for card in [SWAMP, SWAMP, MOUNTAIN] { put(&mut g, card, P1, ZoneId::Battlefield); }
    put(&mut g, WALL, P2, ZoneId::Battlefield);
    let hand_before = g.state().zone(ZoneId::Hand(P1)).len();
    choose(&mut g, "Cast Test Murder");
    assert_eq!(g.option_labels(), ["Target Test Wall (P2)"]);
    assert!(g.concede(P2));
    assert!(g.state().stack().is_empty());
    assert_eq!(g.state().zone(ZoneId::Hand(P1)).len(), hand_before);
    assert!(g.events().iter().any(|e| matches!(e, Event::CastRewound { player: P1, .. })));
    assert_eq!(g.pending().map(|d| (d.kind.tag(), d.player)), Some(("Priority", P1)));
    g.check_invariants().unwrap_or_else(|e| panic!("{e}"));
}

#[test] // Q48
fn every_casting_decision_can_be_asked_again() {
    let mut g = main_phase(2, vec![MURDER; 20]);
    put(&mut g, BOLT, P1, ZoneId::Hand(P1));
    put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
    for label in ["Cast Test Bolt", "Target P2", "Pay manually", "Tap Test Mountain for {R}"] {
        choose(&mut g, label);
        g.check_rerun().unwrap_or_else(|e| panic!("after {label}: {e}"));
    }
}
```

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core --lib cast`
Expected: FAIL

- [x] **Step 3: 唱える手続き、行動の候補、表示、判断の種類を実装する**

表示は G10。`DecisionKind::PayMana` の最後の選択肢（`plans.len()` 番）が手動。`engine.rs` の `answer` は `Task::Cast` を `cast_answer` に、`Task::ManualPay` を `manual_pay_answer` に渡す。`priority_answer` の `Action::Cast` は、パスを 0 にし、`Priority { checked: false }` を積み、`begin_cast` を呼ぶ。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`、`cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add crates/mettle-core crates/mettle-parity
git commit -m "mettle-core: casting spells: castability, targets, payment plans and paying by hand, the old engine's option order"
```

---

### Task 8: 解決、効果、状態起因処理、クリンナップのダメージ

**Files:**
- Create: `crates/mettle-core/src/procs/{resolve.rs, damage.rs}`
- Modify: `crates/mettle-core/src/{engine.rs, events.rs}`、`crates/mettle-core/src/procs/{mod.rs, priority.rs, sba.rs, cleanup.rs}`

**Interfaces:**
- Consumes: Task 5 の `Stack`、`target_ok`、`add_damage`、`clear_damage`、Task 7 の `CastInfo` の対象
- Produces:

```rust
// engine.rs
pub(crate) enum Task { /* …, */ Resolve }
// events.rs
Event::Resolved { object: ObjectId, card: DefId }
Event::DidNotResolve { object: ObjectId, card: DefId }
Event::Damage { source: ObjectId, target: Target, amount: u32 }
Event::LifeLost { player: PlayerId, amount: u32 }
Event::LifeGained { player: PlayerId, amount: u32 }
Event::Destroyed { object: ObjectId }
// procs/resolve.rs
impl Game {
    /// G5: the top item of the stack resolves (CR 608).
    pub(crate) fn resolve_top(&mut self);
}
// procs/damage.rs
impl Game {
    /// G6: CR 120.3a (a player loses life), CR 120.3e (marked on a creature).
    pub(crate) fn deal_damage(&mut self, source: ObjectId, target: Target, amount: u32);
    /// CR 119.3
    pub(crate) fn lose_life(&mut self, p: PlayerId, amount: u32);
    pub(crate) fn gain_life(&mut self, p: PlayerId, amount: u32);
    /// CR 701.8a
    pub(crate) fn destroy(&mut self, id: ObjectId);
}
```

`priority_answer` の `Pass` は、全員がパスしたとき、スタックが空ならステップの終わり、空でなければ `Priority { checked: false }` を積み、その上に `Resolve` を積む（G5）。状態起因処理は G7 の順（CR 704.5f と 704.5g を足す）。クリンナップは捨てる判断の後で `clear_damage`（G8）。

- [x] **Step 1: 落ちるテストを書く**（`procs/resolve.rs` の `mod tests`。道具は Task 7 の `testing.rs` のもの）

```rust
#[test] // CR 608.2n, CR 120.3a, CR 117.3b
fn bolt_resolves_and_goes_to_the_graveyard() {
    let mut g = main_phase(2, vec![MURDER; 20]);
    put(&mut g, BOLT, P1, ZoneId::Hand(P1));
    put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
    cast(&mut g, "Test Bolt", &["Target P2"]);
    pass_until_resolved(&mut g);
    assert_eq!(g.state().player(P2).map(PlayerState::life), Some(17));
    assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Bolt"]);
    assert_eq!(g.pending().map(|d| (d.kind.tag(), d.player)), Some(("Priority", P1)));
}

#[test] // CR 120.3e, CR 704.5g, CR 701.8a
fn blast_destroys_a_wall_through_state_based_actions() {
    let mut g = main_phase(2, vec![MURDER; 20]);
    put(&mut g, BLAST, P1, ZoneId::Hand(P1));
    for card in [MOUNTAIN, PLAINS, PLAINS] { put(&mut g, card, P1, ZoneId::Battlefield); }
    let wall = put(&mut g, WALL, P2, ZoneId::Battlefield);
    cast(&mut g, "Test Blast", &["Target Test Wall (P2)"]);
    pass_until_resolved(&mut g);
    assert_eq!(zone_names(&g, ZoneId::Graveyard(P2)), ["Test Wall"]);
    assert!(g.events().iter().any(|e| matches!(e, Event::Destroyed { object } if *object == wall)));
}

#[test] // CR 704.5g
fn two_bolts_in_one_turn_kill_a_wall() {
    let mut g = main_phase(2, vec![MURDER; 20]);
    for _ in 0..2 { put(&mut g, BOLT, P1, ZoneId::Hand(P1)); put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield); }
    let wall = put(&mut g, WALL, P2, ZoneId::Battlefield);
    cast(&mut g, "Test Bolt", &["Target Test Wall (P2)"]);
    pass_until_resolved(&mut g);
    assert_eq!(g.state().object(wall).map(GameObject::damage), Some(3));
    cast(&mut g, "Test Bolt", &["Target Test Wall (P2)"]);
    pass_until_resolved(&mut g);
    assert_eq!(zone_names(&g, ZoneId::Graveyard(P2)), ["Test Wall"]);
}

#[test] // CR 514.2
fn damage_wears_off_in_the_cleanup_step() {
    let mut g = main_phase(2, vec![MURDER; 20]);
    put(&mut g, BOLT, P1, ZoneId::Hand(P1));
    put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
    let wall = put(&mut g, WALL, P1, ZoneId::Battlefield);
    cast(&mut g, "Test Bolt", &["Target Test Wall (P1)"]);
    pass_until_resolved(&mut g);
    assert_eq!(g.state().object(wall).map(GameObject::damage), Some(3));
    pass_until(&mut g, |g| g.state().turn().number() == 2);
    assert_eq!(g.state().object(wall).map(GameObject::damage), Some(0));
}

#[test] // CR 608.2b
fn a_spell_whose_only_target_left_does_not_resolve() {
    let mut g = main_phase(2, vec![MURDER; 20]);
    for _ in 0..6 { put(&mut g, SWAMP, P1, ZoneId::Battlefield); }
    let wall = put(&mut g, WALL, P2, ZoneId::Battlefield);
    // P1 keeps priority after casting (CR 117.3c) and casts the second Murder on top.
    cast(&mut g, "Test Murder", &["Target Test Wall (P2)"]);
    cast(&mut g, "Test Murder", &["Target Test Wall (P2)"]);
    pass_until_resolved(&mut g);
    assert_eq!(g.events().iter().filter(|e| matches!(e, Event::Destroyed { object } if *object == wall)).count(), 1);
    assert_eq!(g.events().iter().filter(|e| matches!(e, Event::DidNotResolve { card: MURDER, .. })).count(), 1);
    assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Murder", "Test Murder"]);
}

#[test] // CR 608.2b, CR 800.4a
fn a_bolt_at_a_player_who_conceded_does_not_resolve() {
    let mut g = main_phase(3, vec![MURDER; 20]);
    put(&mut g, BOLT, P1, ZoneId::Hand(P1));
    put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
    cast(&mut g, "Test Bolt", &["Target P3"]);
    assert!(g.concede(P3));
    pass_until_resolved(&mut g);
    assert!(g.events().iter().any(|e| matches!(e, Event::DidNotResolve { card: BOLT, .. })));
    assert!(!g.events().iter().any(|e| matches!(e, Event::Damage { .. })));
    assert_eq!(zone_names(&g, ZoneId::Graveyard(P1)), ["Test Bolt"]);
}

#[test] // CR 405.5, CR 117.3b
fn the_last_spell_cast_resolves_first() {
    let mut g = main_phase(2, vec![MURDER; 20]);
    g.state_mut().player_mut(P2).add_life(-17);
    put(&mut g, BOLT, P1, ZoneId::Hand(P1));
    put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
    put(&mut g, RENEWAL, P2, ZoneId::Hand(P2));
    put(&mut g, PLAINS, P2, ZoneId::Battlefield);
    cast(&mut g, "Test Bolt", &["Target P2"]);
    choose(&mut g, "Pass");
    cast(&mut g, "Test Renewal", &[]);
    pass_until_resolved(&mut g);
    let at = |f: &dyn Fn(&Event) -> bool| g.events().iter().position(|e| f(e));
    let gained = at(&|e| matches!(e, Event::LifeGained { player: P2, amount: 4 }));
    let lost = at(&|e| matches!(e, Event::LifeLost { player: P2, amount: 3 }));
    assert!(gained.is_some() && gained < lost, "{:?}", g.events());
    assert_eq!(g.state().player(P2).map(|p| (p.life(), p.in_game())), Some((4, true)));
}

#[test] // CR 800.4a
fn conceding_with_a_spell_on_the_stack_takes_it_off() {
    let mut g = main_phase(3, vec![MURDER; 20]);
    put(&mut g, RENEWAL, P2, ZoneId::Stack);
    put(&mut g, BOLT, P1, ZoneId::Hand(P1));
    put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
    cast(&mut g, "Test Bolt", &["Target P3"]);
    assert!(g.concede(P2));
    assert_eq!(g.state().stack().iter().map(StackItem::controller).collect::<Vec<_>>(), vec![P1]);
    pass_until_resolved(&mut g);
    assert_eq!(g.state().player(P3).map(PlayerState::life), Some(17));
    assert!(!g.events().iter().any(|e| matches!(e, Event::LifeGained { .. })));
    assert_eq!(g.pending().map(|d| (d.kind.tag(), d.player)), Some(("Priority", P1)));
}

#[test] // CR 121.2, CR 121.4, CR 704.5b
fn study_draws_past_an_empty_library_and_loses_at_the_next_check() {
    // Eight-card decks: seven in hand, one left in P1's library (P1 skips the first draw).
    let mut g = main_phase(3, vec![MURDER; 8]);
    put(&mut g, STUDY, P1, ZoneId::Hand(P1));
    for card in [ISLAND, PLAINS, PLAINS] { put(&mut g, card, P1, ZoneId::Battlefield); }
    cast(&mut g, "Test Study", &[]);
    pass_until_resolved(&mut g);
    assert_eq!(g.events().iter().filter(|e| matches!(e, Event::Drew { player: P1, .. })).count(), 1);
    assert!(g.events().iter().any(|e| matches!(e,
        Event::PlayerLost { player: P1, reason: LossReason::DrewFromEmptyLibrary })));
}

#[test] // CR 119.3, CR 608.3a
fn renewal_gains_life_and_a_wall_becomes_a_permanent_of_its_caster() {
    let mut g = main_phase(2, vec![MURDER; 20]);
    put(&mut g, RENEWAL, P1, ZoneId::Hand(P1));
    put(&mut g, WALL, P1, ZoneId::Hand(P1));
    for _ in 0..3 { put(&mut g, PLAINS, P1, ZoneId::Battlefield); }
    cast(&mut g, "Test Renewal", &[]);
    pass_until_resolved(&mut g);
    cast(&mut g, "Test Wall", &[]);
    pass_until_resolved(&mut g);
    assert_eq!(g.state().player(P1).map(PlayerState::life), Some(24));
    let wall = *g.state().zone(ZoneId::Battlefield).last().unwrap_or_else(|| panic!("empty"));
    let o = g.state().object(wall).unwrap_or_else(|| panic!("gone"));
    assert_eq!((o.card(), o.controller(), o.tapped(), o.damage()), (WALL, P1, false, 0));
}

#[test] // CR 704.5g, CR 704.3, G7: dying creatures move before players lose
fn state_based_actions_move_dying_creatures_before_players_lose() {
    let mut g = main_phase(3, vec![MURDER; 20]);
    let wall = put(&mut g, WALL, P2, ZoneId::Battlefield);
    g.state_mut().add_damage(wall, 4);
    g.state_mut().player_mut(P2).add_life(-20);
    g.sba();
    let at = |f: &dyn Fn(&Event) -> bool| g.events().iter().position(|e| f(e));
    let died = at(&|e| matches!(e, Event::ZoneChange { old, to: ZoneId::Graveyard(_), .. } if *old == wall));
    let lost = at(&|e| matches!(e, Event::PlayerLost { player: P2, .. }));
    assert!(died.is_some() && died < lost, "{:?}", g.events());
}
```

（CR 704.5f のタフネス 0 は、E2 のカードでは起きない。古いエンジンと同じ順で実装だけする。）

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core --lib resolve`
Expected: FAIL

- [x] **Step 3: 解決、効果、ダメージとライフ、破壊、状態起因処理、クリンナップを実装する**

`resolve_top` の効果（`SpellEffect`）は、各欄の対象のうち `target_ok` が真のものにだけ働く。`DamageTarget(n)` の発生源はスタックの呪文のオブジェクト。インスタントとソーサリーは効果の後で墓地へ（同じ関数の中で順に行ってよい。E3 で効果がタスクになったら、墓地へ置くことを効果の下に積む）。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`、`cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: resolving spells, E2's spell effects, CR 704.5f-g and damage wearing off in cleanup"
```

---

### Task 9: ビュー、写し、差分による監査（Q52 の3）

**Files:**
- Modify: `crates/mettle-core/src/{view.rs, invariants.rs, lib.rs}`、`crates/mettle-core/src/state/mod.rs`（監査のためのカードの入れ替え）

**Interfaces:**
- Consumes: Task 5 の `StackItem`、`GameObject::damage`
- Produces:

```rust
// view.rs
pub struct VisibleObject<'g> { /* E1 の項目に加えて */ pub damage: u32 }
/// Everything one player may know, owned, comparable and serializable (Q52):
/// whose view, the turn, step and priority, each player's public counts,
/// the objects of every zone the player can see (hidden ones only where
/// their knowledge says so) with their ids, names, controllers, tapped and
/// damage, the stack items with their targets, and the pending decision's
/// tag and labels when this player decides it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ViewSnapshot { /* 実装者が決める（上のすべてを含むこと） */ }
impl<'g> PlayerView<'g> {
    /// The stack (CR 405), bottom first; it is public.
    pub fn stack(&self) -> &'g [StackItem];
    pub fn snapshot(&self) -> ViewSnapshot;
}
impl Game {
    /// Q52 (3): `snapshot` must not change when two cards `me` does not know swap.
    pub(crate) fn audit_differential<S: PartialEq + std::fmt::Debug>(
        &self, me: PlayerId, snapshot: impl Fn(&Game) -> S) -> Result<(), String>;
}
// state/mod.rs
impl GameState {
    /// Swaps the cards of two objects (the differential audit only).
    pub(crate) fn swap_cards(&mut self, a: ObjectId, b: ObjectId);
}
```

`audit_view(me)` は E1 の確かめの後で `audit_differential(me, |g| g.view(me).snapshot())` を呼ぶ。`audit_differential`：`me` が正体を知らない（`knowledge().identity` に `me` がいない）オブジェクトをアリーナの順に見て、最初の1つと、それより後でカードが違う最初の1つを選び、その2つのカードを入れ替えた `fork` を作る。元と `fork` で `snapshot` の値が等しくなければ、2つの ID と両方の値を書いたエラーを返す。そういう2つがなければ何もしない。

- [x] **Step 1: 落ちるテストを書く**（どちらも `view.rs` の `mod tests`）

```rust
#[test] // CR 400.2, CR 405.1
fn everyone_sees_the_stack_and_damage() {
    let mut g = main_phase(3, vec![MURDER; 20]);
    put(&mut g, BOLT, P1, ZoneId::Hand(P1));
    put(&mut g, MOUNTAIN, P1, ZoneId::Battlefield);
    let wall = put(&mut g, WALL, P2, ZoneId::Battlefield);
    cast(&mut g, "Test Bolt", &["Target Test Wall (P2)"]);
    let stack = g.view(P3).stack();
    assert_eq!((stack.len(), stack[0].controller(), stack[0].cast().targets()), (1, P1, &[Target::Object(wall)][..]));
    pass_until_resolved(&mut g);
    assert_eq!(g.view(P3).object(wall).map(|o| o.damage), Some(3));
    for p in [P1, P2, P3] { g.audit_view(p).unwrap_or_else(|e| panic!("{e}")); }
}

#[test] // Q52 (3)
fn the_differential_audit_catches_a_view_that_depends_on_a_hidden_card() {
    let mut g = main_phase(2, vec![MURDER; 20]);
    // The Bolt is the only hidden card unlike the others, so the audit swaps it.
    put(&mut g, BOLT, P1, ZoneId::Hand(P1));
    g.audit_differential(P2, |g| g.view(P2).snapshot()).unwrap_or_else(|e| panic!("{e}"));
    // A snapshot that also names P1's hand depends on cards P2 does not know.
    let leaky = |g: &Game| (g.view(P2).snapshot(), zone_names(g, ZoneId::Hand(P1)));
    assert!(g.audit_differential(P2, leaky).is_err());
}
```

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core view`
Expected: FAIL

- [x] **Step 3: ビューのスタックとダメージ、`ViewSnapshot`、差分の監査を実装する**

`SharedView` も同じものを見せる（E1 の作りのまま、`stack` と `snapshot` が使える）。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`、`cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: views show the stack and damage; a differential view audit (Q52)"
```

---

### Task 10: 照合の道具：カード、デッキ、写しの広がり、パニックの持ち主（Q49 の1、2、4）

**Files:**
- Modify: `crates/mettle-parity/src/{cards.rs, decks.rs, snapshot.rs, run.rs, suite.rs, report.rs}`、`crates/mettle-parity/tests/{cards.rs, snapshot.rs, lockstep.rs, known.rs, suite.rs}`、`crates/mettle-mtg/src/main.rs`（`land_sets` の名前の変更に合わせるだけ）

**Interfaces:**
- Consumes: Task 3〜9 の公開の API（`Action::Cast`、`DecisionKind` の新しい種類、`PaymentPlan`、`ManaStep`、`GameState::stack`、`GameObject::damage`、`PlayerState::{lands_played, mulligans}`、`Game::check_rerun`）
- Produces:

```rust
// cards.rs
/// The E2 cards (decision 1); new DefId i is E2_CARDS[i].
pub const E2_CARDS: [&str; 13];
#[derive(Debug, Clone)]
pub struct CardSets {
    pub old: Arc<kiln_engine::CardPool>,
    pub new: Arc<mettle_core::CardPool>,
    /// The old DefId of new DefId i.
    pub old_ids: Vec<kiln_engine::DefId>,
}
/// Both pools; the new one is built from the old test set's definitions
/// (characteristics and IR) of E2_CARDS, so both run the same cards.
pub fn card_sets() -> Result<CardSets, String>;   // land_sets を置き換える

// decks.rs
/// `size` cards: per card, below(1000) < land_permille picks one of the six
/// lands (index(6)), else one of the seven others (6 + index(7)). Its own
/// stream per seat: splitmix64(game_seed ^ (0xDEC1_0000 + seat)). New DefIds.
pub fn spell_deck(game_seed: u64, seat: usize, size: usize, land_permille: u64) -> Vec<u32>;

// run.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum DeckKind { Lands, Spells { land_permille: u64 } }
// GameSpec に `pub deck: DeckKind` を足す（e1 と smoke は Lands）

// snapshot.rs
/// An object by name and place: its zone and its index in that zone's order
/// (`gone` and 0 when it no longer exists). Two same-named cards differ.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ObjRef { pub name: String, pub zone: String, pub index: usize }
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum TargetRef { Player(u8), Object(ObjRef) }
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanSnapshot { pub activations: Vec<(ObjRef, u8, [u8; 6])>, pub spend: [u32; 6] }
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum StepSnapshot { Activate { source: ObjRef, ability: u8, bag: [u8; 6] }, Spend(String) }
// DecisionDetail：BottomCard、Discard の cards を Vec<ObjRef> に。Priority の ActionSnapshot は
//   PlayLand(ObjRef)、ActivateMana { source: ObjRef, ability: u8 }、Cast(ObjRef)、Activate { source: ObjRef, ability: u8 }。
//   足す：ChooseTarget { slot: u8, targets: Vec<Option<TargetRef>> }、PayMana { plans: Vec<PlanSnapshot> }、ManaStep { steps: Vec<StepSnapshot> }。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StackSummary { pub name: String, pub controller: u8, pub targets: Vec<TargetRef> }
// PublicSummary.stack: Vec<StackSummary>（bottom first）。PermanentSummary に damage: u32。
// PlayerSummary に lands_played: u32, mulligans: u32。
```

マナ能力の番号（`u8`）は、新しいエンジンでは `AbilityRef` を面のマナ能力の並びの位置に直したもの（Task 3）。`ManaStep::Spend` は記号の文字列（`{R}`）。パニックの持ち主（Q49 の1）：`lockstep` は、どちらのエンジンを呼んでいるか（`kiln-engine`、`mettle-core`、`mettle-parity`）を覚えておき、パニックの `Divergence` の `old` と `new` は、パニックした側に `panic in {持ち主}: {メッセージ}`、もう一方に `no panic` と書く。

- [x] **Step 1: 落ちるテストを書く**

`tests/cards.rs`：

```rust
#[test]
fn both_pools_hold_the_e2_cards_in_order() {
    let c = card_sets().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(c.new.len(), 13);
    for (i, name) in E2_CARDS.iter().enumerate() {
        assert_eq!(c.new.card_name(mettle_core::DefId(u32::try_from(i).unwrap_or(0))), *name);
        assert_eq!(&c.old.get(c.old_ids[i]).name, name);
    }
    assert_eq!(&E2_CARDS[..6], &["Test Plains", "Test Island", "Test Swamp", "Test Mountain", "Test Forest", "Test Wastes"]);
}
```

`tests/lockstep.rs` に：

```rust
#[test]
fn spell_games_match_decision_by_decision() {
    let cards = card_sets().unwrap_or_else(|e| panic!("{e}"));
    let mut tags = std::collections::BTreeSet::new();
    for seed in 0..12 {
        let spec = GameSpec { players: 2 + (seed % 3) as usize, deck_size: 40, starting_life: 20, max_turns: 60,
            pass_permille: 300, keep_permille: 700, concede_permille: 0, checks: true, seed,
            deck: DeckKind::Spells { land_permille: 450 } };
        let r = run_game(&cards, &spec, &[]);
        assert!(r.divergence.is_none(), "seed {seed}: {:?}", r.divergence);
        tags.extend(r.tags.keys().cloned());
    }
    for tag in ["ChooseTarget", "PayMana", "Priority"] { assert!(tags.contains(tag), "{tag}: {tags:?}"); }
}
```

`tests/snapshot.rs` に：同じ名前の2枚のパーマネントは `ObjRef` の `index` で区別されること。新しいエンジンの `ChooseTarget` の写しが `TargetRef::Object(ObjRef { name: "Test Wall", zone: "Battlefield", index })` を持つこと（`run_game` の台本で Bolt を唱えるところまで進め、両方の写しを比べる形でよい）。パニックの文字列を作る関数の単体テスト（`panic in mettle-core: boom` と `no panic`）。

既存のテストの `GameSpec` には `deck: DeckKind::Lands` を足す。

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: FAIL

- [x] **Step 3: カード、デッキ、写し、パニックの持ち主を実装する**

`card_sets` は、古い `CardPool::test_set()` から `by_name` で各カードの定義を引き、`CardInput`（名前、マナ・コスト、タイプ行、色、P/T、忠誠度、`abilities`）にして `mettle_core::CardPool::from_inputs` に渡す。`run_game` は `spec.deck` でデッキを作り、古いエンジンには `old_ids` で直した DefId を渡す。`report.rs` のずれの表示は、新しい写しの形に合わせる。

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`、`cargo build --release`、`./target/release/mettle dev parity --suite e1 --threads 22`
Expected: PASS。e1 は説明なし 0。

- [x] **Step 5: Commit**

```bash
git add crates/mettle-parity crates/mettle-mtg
git commit -m "mettle-parity: E2 cards and spell decks; snapshots name objects by place and carry targets, plans, the stack and damage (Q49)"
```

---

### Task 11: 照合の道具：ほかの席の投了、greedy、KD-2（Q49 の3）

**Files:**
- Modify: `crates/mettle-parity/src/{run.rs, known.rs, suite.rs}`、`crates/mettle-parity/tests/{known.rs, lockstep.rs}`

**Interfaces:**
- Consumes: Task 10 の `GameSpec`、`DeckKind`、`StackSummary`
- Produces:

```rust
// run.rs
pub enum Input {
    Choose(u32),
    Concede,
    /// A player who is not deciding concedes (CR 104.3a: at any time).
    ConcedeSeat(u8),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Pilots { Random, Greedy }
// GameSpec に足す：pub pilots: Pilots, pub concede_other_permille: u64
// known.rs
const KD_2: KnownDifference;   // KNOWN = &[KD_1, KD_2]
```

台本のない判断の前ごとに、E1 と同じ投了の抽選（`concede_permille`、判断する人）をし、それが当たらなければ、`concede_other_permille > 0` のときだけ別の列 `GameRng::new(splitmix64(seed ^ 0x00C0_4CEE))` で `below(1000) < concede_other_permille` を引き、当たれば、判断する人以外の試合にいる席（席の順）から `index(k)` で1人を選んで `ConcedeSeat` にする。入力の列に記録し、両方のエンジンで `concede` する（判断の数には数えない）。`Pilots::Greedy` なら各席の AI は `mettle_policy::GreedyPolicy::default()` で、マリガンも含めてすべての判断をする（`begin_game` は同じ種で呼ぶ。`pass_permille` と `keep_permille` は使わない）。入力の表示は `ConcedeSeat(p)` を `c{p+1}` とする。

KD-2（CR 733.1）：古いエンジンのスタックの一番上にある呪文が、新しいエンジンではスタックになく、そのコントローラーの手札の最後にあり、ほかに要約の違いがないずれ（種類は `Decision` か `Summary`）。

- [x] **Step 1: 落ちるテストを書く**

`tests/known.rs` に：

```rust
#[test] // CR 733.1
fn a_rewound_cast_is_explained() {
    // old: P1's Test Murder on the stack (no targets); new: the same card last in P1's hand.
    let mut old = summary(4, 0, [true, true, false]);
    old.stack = vec![StackSummary { name: "Test Murder".into(), controller: 0, targets: vec![] }];
    let mut new = summary(4, 0, [true, true, false]);
    new.players[0].hand.push("Test Murder".into());
    assert_eq!(explain(&divergence(DivergenceKind::Decision, old.clone(), new.clone())), Some("KD-2"));
    // Anything else different too: not explained.
    new.players[1].life = 19;
    assert_eq!(explain(&divergence(DivergenceKind::Decision, old, new)), None);
}
```

`tests/lockstep.rs` に：

```rust
#[test]
fn greedy_pilots_and_concessions_of_others_match() {
    let cards = card_sets().unwrap_or_else(|e| panic!("{e}"));
    let mut conceded_others = 0;
    for seed in 0..10 {
        let spec = GameSpec { players: 4, deck_size: 40, starting_life: 20, max_turns: 80,
            pass_permille: 300, keep_permille: 700, concede_permille: 3, checks: true, seed,
            deck: DeckKind::Spells { land_permille: 400 },
            pilots: if seed % 2 == 0 { Pilots::Greedy } else { Pilots::Random },
            concede_other_permille: 8 };
        let r = run_game(&cards, &spec, &[]);
        assert!(r.divergence.as_ref().is_none_or(|d| d.explained.is_some()), "seed {seed}: {:?}", r.divergence);
        conceded_others += r.inputs.iter().filter(|i| matches!(i, Input::ConcedeSeat(_))).count();
    }
    assert!(conceded_others > 0);
}
```

（`concede_other_permille` が小さすぎて `ConcedeSeat` が1度も起きなければ、テストの中の値を上げる。試合は種で決まるので、一度通れば変わらない。）

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: FAIL

- [x] **Step 3: `ConcedeSeat`、greedy、KD-2 を実装する**

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`、`cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS

- [x] **Step 5: Commit**

```bash
git add crates/mettle-parity
git commit -m "mettle-parity: concessions by players who aren't deciding, greedy pilots, KD-2 (CR 733.1) (Q49)"
```

---

### Task 12: 組 e2、`mettle dev parity --suite e2`、出口のゲート、文書

**Files:**
- Modify: `crates/mettle-parity/src/suite.rs`、`crates/mettle-parity/tests/suite.rs`、`crates/mettle-mtg/src/main.rs`
- Modify: `CLAUDE.md`、`docs/00 Home.md`、`docs/08 Testing/Testing Strategy.md`、`docs/12 Open Questions.md`、この計画（`status: complete`、チェック）

**Interfaces:**
- Consumes: Task 10、11 の `Config` の新しい項目（`deck`、`pilots`、`concede_other_permille`）
- Produces:

```rust
// suite.rs
pub fn e2() -> Vec<Config>;
pub fn e2_smoke() -> Vec<Config>;
// select と CLI が受け付ける組：e1、smoke、e2、e2-smoke
```

`e2()`（設定の種は `splitmix64(0x2026_1210 ^ 並びの番号)`、すべて `checks: true`。`concede{c}` は `concede_permille` と `concede_other_permille` の両方を c にする）：

| 組 | 席 | デッキ／ライフ／上限 | 土地 | パス | キープ | 投了 | AI | 試合 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `p{n}-{c40,x100}-land{lp}-pass{p}-keep700-concede{c}-random` | 2、3、4、5 | c40：40／20／200、x100：100／40／500 | 400、600 | 300、700 | 700 | 0、3 | Random | 各40（64 の設定、2,560 試合） |
| `p{n}-{c40,x100}-land400-concede{c}-greedy` | 2〜5 | 同上 | 400 | 0（使わない） | 0（使わない） | 0、3 | Greedy | 各50（16 の設定、800 試合） |
| `p{n}-t10-land500-pass500-keep850-concede0-random` | 2〜5 | 10／20／20 | 500 | 500 | 850 | 0 | Random | 各25（100 試合） |

合計 84 の設定、3,460 試合。`e2_smoke()`：`p2-c40-land500-pass300-keep700-concede0-random`、`p3-c40-land500-pass300-keep700-concede5-random`、`p4-c40-land400-concede0-greedy`、`p2-t10-land500-pass500-keep850-concede0-random`、各3試合。

- [x] **Step 1: 落ちるテストを書く**（`tests/suite.rs`）

```rust
#[test]
fn e2_has_the_planned_shape() {
    let c = e2();
    assert_eq!(c.len(), 84);
    assert_eq!(c.iter().map(|c| c.games).sum::<u64>(), 3_460);
    let names: std::collections::BTreeSet<&str> = c.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names.len(), 84);
    assert!(names.contains("p5-x100-land600-pass700-keep700-concede3-random"));
    assert!(names.contains("p2-c40-land400-concede0-greedy"));
}

#[test]
fn e2_smoke_matches_and_reaches_every_casting_decision() {
    let cards = card_sets().unwrap_or_else(|e| panic!("{e}"));
    let r = run_suite(&cards, &e2_smoke(), Some(2));
    assert_eq!(r.unexplained(), 0);
    let tags = r.tags();
    for tag in ["ChooseTarget", "PayMana", "ManaStep"] { assert!(tags.contains_key(tag), "{tag}: {tags:?}"); }
}
```

（`ManaStep` に届かなければ、`e2_smoke` の試合数を、届くまで増やしてよい。）

- [x] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity --test suite`
Expected: FAIL

- [x] **Step 3: `e2`、`e2_smoke`、`select` と CLI の組の名前を実装する**

- [x] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo fmt --all --check`
Expected: PASS

- [x] **Step 5: 出口のゲートを回す**

Run: `cargo build --release` の後、`./target/release/mettle dev parity --suite e2 --threads 22` と `./target/release/mettle dev parity --suite e1 --threads 22`
Expected: どちらも終了コード 0、説明なし 0。e2 は合計 3,460 試合、説明済みは KD-1 と KD-2 だけ（数件の見込み）。判断の種類 `Mulligan`、`BottomCard`、`Priority`、`Discard`、`ChooseTarget`、`PayMana`、`ManaStep` がどれも 1 以上。脱落の理由に `ZeroLife`、`DrewFromEmptyLibrary`、`Conceded` がある。e1 は E1 のときと同じ数（3,740 試合、説明済みは KD-1 だけ）。実測の時間、判断の総数、KD-1 と KD-2 の件数をコミットメッセージに書く。ずれが出たら、`reproduce:` の行で1試合を回し、新しいコアを直す（古いエンジンが CR に反しているなら、known.rs に載せる前にユーザーに確かめる）。

- [x] **Step 6: 残りの確認**

Run: `./target/release/mettle dev cr-check`、`python3 -I tools/vault/check_links.py docs`（この Windows では `python3` が Store のスタブなので `py -3 -I`）。WSL でも `CARGO_TARGET_DIR=$HOME/mettle-target cargo test --workspace`。
Expected: cr-check が通る。リンクの確かめは何も出さない。WSL のテストが通る。（実行時の記録：WSL には Rust のツールチェーンがなく、WSL のテストは回していない。終わりにユーザーに確かめる。）

- [x] **Step 7: 文書を直す**

- `CLAUDE.md`：「Current phase」を、E2 が済み E3（定義と実行）が次、に。「Build, test, check」に `./target/release/mettle dev parity --suite e2 --threads 22   # E2: spells, targets, payment, the stack`。
- `docs/00 Home.md`：Phase の行を同じく。
- `docs/08 Testing/Testing Strategy.md`：照合の層に e2 の組、`check_rerun`、差分のビューの監査、KD-2 を書く。`updated` を直す。
- `docs/12 Open Questions.md`：Q48、Q49、Q50、Q51 を Resolved へ（この計画と、どのタスクで直したかへのリンク）。Q47 は「`MoveRequest` の形は E2、再開できるタスクは E4（最初の置換効果と一緒に）」に書き直して target を engine plan E4 に。Q52 は (3) を済みとし、(1) をプロジェクト4、(2) を E4 の `determinize` に書き直す。Q29 に「mettle-core は対象の段階で候補がなくなった唱える手続きを巻き戻す（KD-2）。ほかの CR 733 の場面は残る」を足す。
- この計画の frontmatter を `status: complete` にし、チェックを付ける。

- [x] **Step 8: Commit**

```bash
git add crates/mettle-parity crates/mettle-mtg CLAUDE.md docs
git commit -m "mettle dev parity: the E2 gate (spells, targets, payment, the stack) matches the old engine decision by decision"
```
