---
type: plan
status: complete
tags: [engine, fork]
updated: 2026-12-21
---

# エンジンのコアの作り直し E4a「クリーチャーと戦闘」 実装計画

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `mettle-core` でクリーチャーが戦えるようにする。入れるものは次のとおり。
- 召喚酔い
- 戦闘のキーワードと、戦闘以外で働くキーワード
- 攻撃とブロックの宣言、戦闘ダメージ
- カウンター、トークン
- 残りの状態起因処理（伝説のルールを含む）

E3b の 59 枚に、古いエンジンのテスト用クリーチャー 17 枚と合成の IR カード 13 枚を加えた 89 枚のデッキで、古いエンジンと判断ごとに一致させる。

**Architecture:**
- **クリーチャーの状態はオブジェクトの部品が持つ。** 次のものを `GameObject` に置く。
  - 支配し始めたターンの番号（召喚酔い、CR 302.6）
  - カウンター（種類は開いた集合、設計 §5.7）
  - 接死のダメージを受けた印（CR 704.5h）
- **戦闘は新しい部品 `Combat` が持つ。** 戦闘フェイズの間だけ `Some` になる。
  - 宣言は古いエンジンと同じく、1体ずつ聞く判断にする。
  - 宣言全体の合法性を調べる部品（設計 §5.4 の器）を作り、選択肢はそれが合法と認めるものだけにする。
- **トークンの定義はカードプールに入れる。** 入力のカードの後に置き、作るカードから閉じた集合として試合のカード集合 `GameCards` に入る（設計 §5.3）。
- **特性は `Chars` から読む。** 印刷の値とカウンターを足す（CR 613.4c）。層は E4d で入れる。
- **照合は古いエンジンの順を写す**（設計 §4.2 の B1）。CR 508.8 の飛ばし方だけは CR に従い、KD-5 とする（決めたことの 11）。

**Tech Stack:** Rust 1.99.1 のワークスペース。mettle-core の依存は変えない（serde、smallvec、thiserror、rand_chacha 0.10、rand_core 0.10、mettle-types、mettle-cards）。mettle-parity の依存も変えない。

**Spec:** `docs/superpowers/specs/2026-12-09-engine-core-design.md` の §5.10 の 4 の最初の部分。次の節に従う。
- §5.2 の部品の表（オブジェクト、ターン、継続的効果）
- §5.3 の `GameCards`（作りうるトークン）
- §5.4 の戦闘と状態起因処理
- §5.7 の器（戦闘の宣言、閉じた列挙型をなくす）
- §6 の 7、§7

関係する計画は次のとおり。
- E3b の計画 `docs/superpowers/plans/2026-12-12-engine-e3b-costs-activation.md`：決めたことの 1 で E4 に回したもの。J1〜J13 は引き続き有効。
- E3a の計画 `docs/superpowers/plans/2026-12-10-engine-e3a-definitions.md`（H1〜H16）と E2 の計画（G1〜G12）。

E4 に回った課題は `docs/12 Open Questions.md` の Q55（E4 の項目）、Q56、Q54 にある。

## Global Constraints

- ADR-0004：判断の状態機械。
  - エンジンは合法な選択肢だけを出し、CR がプレイヤーに与える選択を黙って自動で決めない。断る選択肢は 0 番（設計 §3、§5.5）。
  - 選択肢が1つの判断は、古いエンジンと同じにする。古いエンジンが聞かずに進める所では聞かず、聞く所では聞く。たとえば、ブロックできないクリーチャーには聞かず、攻撃先の相手が1人しかいなくても攻撃するかは聞く（K2、K3）。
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
- 公開する API は、この計画の Interfaces に `pub` と書いたものと、E1〜E3b のものだけ（設計 §5.8）。
  - 状態の部品の項目は非公開にし、部品の外からは部品の `pub(crate)` の関数でしか変えない（設計 §5.2）。
  - 状態のハッシュは derive で取る。
- 実行中に文字列を比べない。キーワード、カウンターの種類、トークンの定義は `lower` で解析済みの値にする（設計 §5.3）。
- 二重の実装をしない（設計 §6 の 5）。
  - 攻撃とブロックの選択肢は、宣言全体の合法性を調べる部品が認めるものだけにする。
  - 保護（CR 702.16）の判定は1つの関数にし、対象、ダメージ、ブロックがそれを使う。
  - フィルターの判定は E2 からある1つの関数を使う。
- カードの書き方（IR、`cards/defs` の YAML、シナリオの形）は変えない。
  - mettle-core のテストと mettle-parity は合成のカードだけを使う。
  - WotC、Scryfall、MTGJSON の内容はコミットしない。
- 古いエンジンの振る舞いのうち、CR に反し、照合で見えるものはまねない。
  - `crates/mettle-parity/src/known.rs` に、CR の根拠と再現するテストとともに載せる（設計 §5.9）。
  - 例外は E3b の決めたことの 7（{T} だけでないマナ能力を支払いの途中に起動できないこと）だけ。直すと判断の形が変わるので、乗り換えの後の判断の形の変更（設計 §5.5）で直す。Treasure もこれに当たり、支払いの途中には起動できない。
  - E4a で見えると分かっているのは KD-5（CR 508.8）だけ（決めたことの 11）。ゲートでほかが見つかったら、Task 9 の手順で足す。
  - 照合で見えない違いは、決めたことの 12 に書き、Q55 にそれが見えるようになる計画とともに記録する。
- Accepted の ADR と矛盾させない。
  - vault の文書は frontmatter（`type`、`status`、`tags`、`updated`）と `[[リンク]]` を守る。
  - 見つけたことは `docs/12 Open Questions.md` に書く。
- ブランチ `feat/engine-e4a` を `main` から切り、タスクごとにコミットする。
  - push と PR は、ユーザーが頼んだときだけ行う。
  - コミットメッセージの最後に `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` を付ける。

## Review Focus

- **戦闘の判断の途中の投了。**
  - 攻撃の宣言の途中で守る側のプレイヤーが投了したら、後のクリーチャーの選択肢にそのプレイヤーは出ない（CR 800.4a。古いエンジンは判断ごとにゲームに残る人から作る、K2）。
  - すでにそのプレイヤーを攻撃しているクリーチャーは、戦闘ダメージを割り振らない（CR 800.4e）。
  - ダメージの割り振りを決めるプレイヤーが投了したら、そのクリーチャーは戦場を離れ、残りの点は割り振らない。すでに割り振った点は与え、残りの戦闘が続く（K4）。
  - テスト：Task 5 の `a_defender_who_concedes_is_not_offered_again`、Task 7 の `an_attacker_at_a_player_who_left_deals_no_damage` と `a_concession_mid_assignment_deals_what_was_assigned`。
- **攻撃クリーチャーが、ブロックの前にすべていなくなる**（宣言の後の優先権で Test Bolt を撃つ）。
  - 期待：ブロック・ステップと戦闘ダメージ・ステップは飛ばさない。それぞれで優先権が出る（CR 508.8 は宣言しなかったときだけ）。
  - 古いエンジンは飛ばすので KD-5。テスト：Task 5 の `killing_every_attacker_does_not_skip_the_blockers_step`。
- **ブロック・クリーチャーが、ダメージの前にいなくなる。**
  - 期待：ブロックされた攻撃クリーチャーは、トランプルがなければダメージを与えない（CR 509.1h、510.1c）。トランプルがあれば、すべてを守る側のプレイヤーに割り振る（CR 702.19d）。
  - テスト：Task 7 の `a_blocked_attacker_whose_blocker_left_deals_no_damage`、`trample_with_no_blocker_left_hits_the_player`。
- **召喚酔いのマナ・クリーチャー。**
  - 期待：このターンに出た Test Elf と Test Prism Bird は、支払いの出どころにならず、優先権の行動にも出ない（CR 302.6）。コントローラーの次のターンには出る。
  - テスト：Task 1 の `a_sick_mana_creature_is_no_payment_source`。
- **状態起因処理の端の場合。**
  - 破壊されない Test Guardian も、-1/-1 カウンターでタフネスが 0 になれば墓地に置かれる（CR 704.5f、702.12b）。
  - 同じ名前の伝説のパーマネントが2つあれば、コントローラーが残す1つを選ぶ（CR 704.5j）。
  - 墓地に置かれたトークンは、次の確認で消える（CR 704.5d）。
  - テスト：Task 2 の `wither_kills_an_indestructible_creature`、Task 4 の `two_champions_ask_which_to_keep`、Task 3 の `a_token_that_left_ceases_to_exist`。

---

## 決めたこと（設計がこの段階について決めていないこと）

1. **E4 を5つの計画に分ける。E4a はその最初。**
   - 理由：
     - 設計 §5.10 の 4 の範囲（誘発、置換効果、特性と層、状態起因処理、戦闘、統率者、ループ、知識）は、古いエンジンで 4,900 行を超える。
     - 合成の IR カードでは 67 枚が `(plan E4)` で拒否されている。
     - 新しいクリーチャーをデッキに入れた時点で、古いエンジンは攻撃を聞く。だから戦闘を最初に入れる。
   - E4a「クリーチャーと戦闘」（この計画）：召喚酔い、キーワード、戦闘、カウンター、トークン、残りの状態起因処理。
   - E4b「誘発とループ」：
     - 誘発の索引、APNAP の順、if 節（CR 603.4）
     - 遅延誘発、誘発するマナ能力、護法、累加アップキープ、増員
     - フィルターの「その他の」と「これ」、条件「この能力をこのターンに使っていない」
     - ループ（CR 732。Test Mirror、Test Bond、Test Blood）
   - E4c「置換効果と規則の常在型能力」：
     - 置換効果の一般の流れ（CR 614、616）
     - タップ状態で出る、カウンターを置いて出る、引く代わり
     - ステップを飛ばす、アンタップしない、打ち消されない、能力を唱えられない・起動できない
     - 裏向きの追放と知識、「出るに際して選ぶ」（CR 614.12、Q47）
   - E4d「継続的効果と層」：
     - 修整、キーワードを与える、土地のタイプ、能力を失う、基本の P/T を決める、コピー、コントロールの変更
     - オーラと装備品、フェイズ・アウト、プレイヤーの規則
     - クリンナップの CR 514.3a、層で与えられた瞬速
   - E4e「統率者と実在のカード」：
     - 統率者（領域、税、統率者ダメージ、パートナー、固有色、CR 903.9b）
     - プレインズウォーカーと忠誠度、プレイヤーのカウンター（毒）
     - E3b が E4 に回した実在のカードの仕組み（フラッシュバック、召集、コストの軽減など）
     - 検証済みのデッキでの照合（カードの DB が要る）
   - 各計画は、その計画の合成カードで照合のずれが 0 になって終わる。分け方の細部は、それぞれの計画を書くときに決め直してよい。`lower` の拒否の理由は、E4 が終わるまで `(plan E4)` のままにする。
2. **E4a のカードは 89 枚。** 新しいプールの DefId は次の順に 0〜88。
   - 0〜58：E3b の 59 枚（同じ順）。
   - 59〜75：古いエンジンの `CardPool::test_set()` のクリーチャーのうち、まだ入っていない 17 枚。`test_set` の順に次のとおり。
     - Test Bear、Test Ogre、Test Bird、Test Archer、Test Knight、Test Duelist、Test Assassin、Test Vampire、Test Rhino
     - Test Sentry、Test Raider、Test Brute、Test Wurm、Test Drake、Test Golem、Test Elf、Test Champion
   - 76〜88：`tests/fixtures/synthetic-ir-cards.yaml` の次の 13 枚を、ファイルの順に。
     - Test Hexproof Bear、Test Shroud Bear、Test Flash Bear、Test Guardian、Test Prism Bird、Test Pinger
     - Test Treasure Maker、Test Clue Maker、Test Beast Gift、Test Growth Counter、Test Wither、Test Battery、Test Paladin
     - Test Pinger は YAML に同じ内容で2回ある。名前で引くと最初のものになる。
   - 89 以降：トークンの定義（決めたことの 7）。新しいプールでは Treasure、Clue、Beast Token の順になる。
   - 古いエンジンのプールは、トークンの定義を作るカードの直後に置く（K8）。そのため DefId 66 以降の古い番号はずれる。照合は `old_ids` で対応を取る（Task 8）。
   - E3b までの組（`e3`、`e3b` など）は今のカードのまま変えない。
3. **17 枚のテスト用クリーチャーの出どころ。**
   - 照合の道具では、古いエンジンの `test_set()` の定義から両方のプールを作る。E2 の 13 枚と同じ作り方で、`card_sets` の変換を `sets_of` で全部の `test_set` の名前に広げる。
   - mettle-core のテストでは、`testing.rs` のヘルパー（`card`、`keyword`、`tap_for`）で同じ特性を書く。
   - Task 8 の `e4a_sets_line_up_89_cards` が、両方の特性と印刷の能力の並びの一致を確かめる。
4. **召喚酔いは古いエンジンと同じ形にする**（K5）。
   - `GameObject` は支配し始めたターンの番号 `control_since` を持つ。戦場に出たとき、トークンを作ったときに、今のターンの番号にする。
   - ターンの部品はプレイヤーごとの「一番最近の自分のターンの番号」`last_turn` を持つ。ターンの始めに更新し、まだターンがなければ 0。
   - `control_since >= last_turn(コントローラー)` なら召喚酔い（CR 302.6）。速攻があれば攻撃と {T} の能力の制限を受けない（CR 702.10b）。
   - コントロールの変更は E4d。そのときは `control_since` を今のターンの番号にする。
5. **キーワード。**
   - `Keywords` のビットに次を足す。名前と意味は古いエンジンの `Keywords` と同じ（K6）。値は合わせなくてよい（状態に入らない）。
     - 接死、防衛、二段攻撃、先制攻撃、飛行、速攻、絆魂、到達、トランプル、警戒、威迫、瞬速、呪禁、被覆、破壊不能
   - プロテクションはビットにせず、`FaceDef.protection: Vec<Filter>` に持つ（CR 702.16a）。
   - 「ブロックされない」と「〜からの呪禁」は、古いエンジンにあるが E4a のカードにないので、`(plan E4)` で拒否したままにする（E4e）。
   - 護法、パートナー、累加アップキープ、エンチャント、装備は、それぞれの計画まで拒否する。
   - キーワードは `Chars::keywords()` から読む。層で与えるのは E4d。
   - 瞬速は古いエンジンと同じく、カードの印刷のキーワードから読む（K6）。
6. **カウンター。**
   - 種類は開いた集合 `CounterKind(u16)` にする（設計 §5.7）。名前の表を持ち、`lower` が IR の `CounterKind` から変える。
   - オブジェクトは種類の順に並べた `SmallVec<[(CounterKind, u32); 2]>` を持つ。0 になった種類は消す。
   - 領域を移ると新しいオブジェクトになるので、カウンターは付いてこない（CR 122.2）。
   - 置けるのは戦場のオブジェクトだけ。古いエンジンは追放にも置ける（待機のため）が、E4a のカードにないので E4e で入れる。
7. **トークンの定義はカードプールに入れる。**
   - `CardPool::from_inputs` は入力を `lower` した後、それらが作るトークンの定義を、最初に現れた順に1つずつ足す。同じ形のトークンは1つにまとめる。
   - トークンも `lower` を通る。既定のトークン（Treasure、Clue、Food。CR 111.10a、111.10b、111.10f）は、mettle-core が IR で書いた `CardInput` にする（K8）。
   - クリーチャー・トークンの名前は、指定がなければ「サブタイプ + Token」（CR 111.4）。
   - `CardDef` は `token` の印を持つ。カード名の選択肢には出さない（CR 201.4、`nameable()`）。
   - `GameCards` は、デッキのカードが作りうるトークンの定義を閉じた集合として持つ（設計 §5.3）。
   - 不変条件 (7) は、トークンでないオブジェクトだけを数える。
   - 「攻撃している状態で出る」トークン（CR 508.4）と増員は E4b まで、トークンのコピーは E4d まで拒否する。
   - 戦場を離れたトークンは、消えるまで動かせない（CR 111.8）。その移動は、今の動かせない移動と同じく `move_object` が `None` を返す。動かせない移動と消えたオブジェクトを区別する結果の型（Q55）は、区別の要る計画まで待つ。
8. **状態起因処理は古いエンジンの順を写す**（K9）。
   - 1回の確認の中で、先に判断（伝説のルール）を聞く。
   - そのあと、負けるプレイヤーと死ぬクリーチャーをその時点の状態から求め、K9 の順にまとめて行う。順は、トークンを消す、相殺、死ぬクリーチャー、伝説のルール、接死の印、負け。
   - CR 704.3 は、すべての状態起因処理を同時に行うと定める。この順はイベントと墓地の並びにしか表れない。
   - 何かが起きたら、もう一度確認する（CR 704.3）。
   - CR 514.3a（クリンナップの後の状態起因処理）は、E4a ではクリンナップで新しく満たされる状態起因処理がないので入れない。ターン終了時までの効果が入る E4d で入れる。
9. **戦闘の部品。**
   - `GameState` は `combat: Option<Combat>` を持つ。戦闘開始ステップで `Some(Combat::default())` にし、戦闘終了ステップが終わるときに `None` にする（CR 511.3）。
   - `Combat` は攻撃クリーチャー（守る側のプレイヤー、ブロックされたか、ブロック・クリーチャー）、ブロックの組、先制攻撃のステップで割り振ったクリーチャーを持つ。
   - 戦場を離れたクリーチャーは戦闘から取り除く（CR 506.4）。ブロックされた印は残す（CR 509.1h）。
   - コントロールの変更とフェイズ・アウトでの除去は E4d。
   - ゴアドの状態を持つ場所（設計 §5.7 の器）は E4a で作る。
     - ゴアドは戦闘の後も続くので（CR 701.15a）、`Combat` ではなくオブジェクトが持つ。持つのは、ゴアドしたプレイヤーの並び。
     - そのプレイヤーのターンが始まるとき、その印を消す。
     - そのプレイヤーがゲームを離れていたら、そのターンが始まったはずの時に消す（CR 800.4m）。つまり、あるターンが始まるとき、前のアクティブ・プレイヤーとそのターンのプレイヤーの間に座る、ゲームを離れたプレイヤーの印も消す。
     - ゴアドするカードと、攻撃の要求（CR 508.1d）での扱いは、そのカードの計画で足す。
10. **宣言は1体ずつ聞き、選択肢は宣言全体の合法性を調べる部品が決める**（設計 §5.4 の器）。
    - `attack_refusals(&[(ObjectId, PlayerId)])` と `block_refusals(&[(ObjectId, ObjectId)])` が、宣言全体について、満たさない制限を構造で返す。要求と攻撃のコスト（CR 508.1d〜h、509.1c）は、それを持つカードが来るまで空。
    - 1体ずつの選択肢は、その選択を加えても合法な宣言に完成できるものだけにする。これは古いエンジンの選び方と同じ結果になる（K3 の威迫の調べ方）。
    - 宣言が終わったら、`debug_assert!` で全体が合法なことを確かめる。
11. **CR 508.8 は CR に従う。KD-5 とする。**
    - 攻撃クリーチャーを1体も宣言しなかったときだけ、ブロック・ステップと戦闘ダメージ・ステップを飛ばす。
    - 古いエンジンは、宣言した攻撃クリーチャーがステップの終わりにすべていなくなっていても飛ばす（K1）。これは CR 508.8 に反し、照合では、古い側が戦闘終了ステップ、新しい側がブロック・ステップにいる違いとして見える。
    - KD-5 に載せ、再現するテストを書く（Task 8）。
12. **照合で見えない、古いエンジンの CR からのずれ**（E4a のカードでは起きない）。写して、Q55 にそれを見えるようにする計画とともに記録する（Task 9）。
    - トークンが戦場に出るときに置換効果が効かない（CR 614.1c。E4c）。
    - 瞬速が印刷のキーワードからしか読まれない（CR 702.8a。E4d）。
    - プロテクションが、発生源の層の後の特性ではなく印刷の特性で判定される（CR 702.16a。E4d）。
    - プレインズウォーカーへのダメージで絆魂が働かない（CR 702.15b。E4e）。
    - コントロールが変わっても戦闘から取り除かれない（CR 506.4。E4d）。
    - 次の1つは、mettle-core が E2 からすでに CR どおりなので写さない。古いエンジンは、クリーチャーでないパーマネントにもダメージを負わせる。mettle-core は今のまま、クリーチャーにだけ負わせる（CR 120.3e）。E4a のカードでは、クリーチャーでないパーマネントはダメージの対象にならない（「any」の対象は CR 115.4）。
13. **プレインズウォーカーは E4a に入れない。**
    - `lower` はプレインズウォーカーのカードを拒否したまま（`card type planeswalker (plan E4)`）。
    - 攻撃先の選択肢はプレイヤーだけにする。古いエンジンの選択肢の並び（プレイヤーの後にプレインズウォーカー）は E4e で足す。
14. **ハッシュの版を 5 にする。**
    - Task 1（`GameObject` と `TurnState` が変わる）で `STATE_HASH_VERSION` を 5 に上げ、固定の値を書き直す。
    - 後のタスクは、同じ版のまま値を書き直す。
15. **照合が記録するもの。**
    - 要約の戦場のパーマネントに次を足す。
      - クリーチャーの P/T
      - カウンター（種類の名前の順）
      - トークンかどうか
      - 攻撃している相手、ブロックしている攻撃クリーチャー
    - 新しい判断（`DeclareAttacker`、`DeclareBlocker`、`AssignDamage`、`LegendRule`）を写しで比べる。

## 古いエンジンの振る舞い（写すもの）

行番号は `crates/kiln-engine/src` のもの。略号は次のとおり：「Cb」`combat.rs`、「En」`engine.rs`、「V」`view.rs`、「S」`sba.rs`、「Ct」`counters.rs`、「Cd」`card.rs`、「E」`effects.rs`、「L」`layers.rs`、「T」`targets.rs`、「St」`state.rs`。G1〜G12、H1〜H16、J1〜J13 は変わらない。古いエンジンの戦闘、カウンター、トークン、状態起因処理は乱数を使わない。

**K1. 戦闘のステップ**（En:1736-1830、1833-1893）
- ステップの順：戦闘開始、攻撃クリーチャー指定、ブロック・クリーチャー指定、（先制攻撃の）戦闘ダメージ、戦闘ダメージ、戦闘終了。
- 各ステップは優先権のタスクを先に積み、宣言やダメージのタスクをその上に積む。だから宣言とダメージは優先権より先に動く（En:1804-1820）。
- 戦闘開始ステップ：新しい `Combat` を作り、優先権を出す。
- 攻撃クリーチャー指定ステップ：攻撃しなくても、いつも優先権を出す。
- ステップの終わりに、攻撃クリーチャーの並びが空ならブロック・ステップと戦闘ダメージ・ステップを飛ばす（En:1846-1857）。mettle-core はこれをまねず、宣言の有無で決める（決めたことの 11）。
- ブロック・クリーチャー指定ステップの終わりに、戦闘中のクリーチャーに先制攻撃か二段攻撃があれば、先制攻撃の戦闘ダメージ・ステップを入れる（En:1858-1865、Cb:365-370）。
- 戦闘終了ステップの優先権の後に `combat` を消す（En:1870）。イベントは出さない。

**K2. 攻撃の宣言**（Cb:70-172、V:261-273）
- 候補はステップの始めに決める（Cb:70-101）。次の条件を満たすものを戦場の順に並べる。
  - コントローラーがアクティブ・プレイヤー
  - クリーチャー
  - アンタップ
  - 速攻を持つか、召喚酔いでない
  - 防衛を持たない
  - アクティブ・プレイヤーがゲームにいないか、ほかにゲームにいるプレイヤーがいなければ、候補はない。
- 候補ごとに、アクティブ・プレイヤーに `DeclareAttacker { creature, targets }` を聞く（CR 番号 `"508.1a"`）。
  - `targets` は `None` の後に、アクティブ・プレイヤーから見たターンの順で、ゲームにいるほかのプレイヤー。判断ごとに作り直す（Cb:103-113、`turn_order_from` はゲームにいる人だけ、En:772-778）。
  - 0 番はいつも「攻撃しない」。相手が1人でも聞く。
- 表示：`{名前} doesn't attack`、`{名前} attacks P{n}`。
- 最後の候補に答えた後、宣言した順に1体ずつ次を行う（Cb:138-159）。
  - 警戒がなければタップし、`Tapped` を記録する。
  - `AttackerDeclared { object, defending }` を記録する。
  - 攻撃クリーチャーの並びに入れる。

**K3. ブロックの宣言**（Cb:176-361、V:274-280）
- 守る側は、攻撃されているプレイヤーを、アクティブ・プレイヤーの次のゲームにいるプレイヤーからターンの順に並べる（Cb:176-197）。
- 守る側のプレイヤーごとに、その番が来たときに候補を決める。そのプレイヤーがコントロールするアンタップのクリーチャーを、戦場の順に並べる。
- 候補ごとに `DeclareBlocker { creature, attackers }` を聞く（`"509.1a"`）。選択肢の並びは次のとおり（Cb:296-309）。
  - `None`（ブロックしない）。ただし、ブロックしないと威迫の攻撃クリーチャーのブロックを完成できないときは出さない。
  - その後に、そのプレイヤーを攻撃している攻撃クリーチャーのうちブロックできるものを、宣言の順に。
  - ブロックできるとは、次のすべてを満たすこと（Cb:216-224）。
    - 攻撃クリーチャーが飛行を持つなら、ブロック・クリーチャーが飛行か到達を持つ
    - 攻撃クリーチャーがブロック・クリーチャーからのプロテクションを持たない（CR 702.16f）
    - 選んでも威迫のブロックを完成できる（Cb:228-275 の二部マッチング）
  - 選択肢が `None` だけなら聞かずに次へ進む（Cb:314-318）。
- 守る側のプレイヤーが全員選び終えてから、選んだ順に `BlockerDeclared { blocker, attacker }` を記録する。そのあと、ブロックの組と各攻撃クリーチャーのブロック・クリーチャーを入れ、ブロックされたかを決める（Cb:334-352）。
- 表示：`{名前} doesn't block`、`{名前} blocks {攻撃クリーチャーの名前} (P{n})`。

**K4. 戦闘ダメージ**（Cb:373-601、V:281-284、En:2565-2670）
- 戦闘中のクリーチャーの並びは、攻撃クリーチャー（宣言の順）の後にブロックの組のブロック・クリーチャー。
- 先制攻撃のステップでは、先制攻撃か二段攻撃を持つものが割り振り、それを記録する。通常のステップでは、記録にないものと、今二段攻撃を持つものが割り振る（Cb:382-414）。
- 攻撃クリーチャーごとに（Cb:460-552）：
  - パワーが 0 以下か、戦場にいなければ何もしない（CR 510.1a）。
  - 割り振る先の「守る側」は、そのプレイヤーがゲームにいるときだけ（CR 800.4e）。
  - ブロックされていないとき、またはブロックされたがブロック・クリーチャーが残っておらずトランプルを持つときは、すべてを守る側へ。
  - ブロックされ、ブロック・クリーチャーが残っておらず、トランプルもなければ、割り振らない。
  - ブロック・クリーチャーが1体だけ残り、トランプルがなければ、すべてをそれへ。
  - それ以外は1点ずつ決める。
    - 割り振る先は、残っているブロック・クリーチャー（ブロックした順）。トランプルを持ち、すべてのブロック・クリーチャーに致死ダメージを割り振り終え、守る側がゲームにいるときだけ、最後に守る側を足す。
    - 致死とは、タフネスから負っているダメージと割り振り済みの量を引いて 0 以下になること。発生源が接死を持つなら、1点でも割り振ってあれば致死（CR 702.2c、Cb:432-443）。
    - 割り振る先が1つなら聞かずに割り振る。2つ以上なら、攻撃クリーチャーのコントローラーに `AssignDamage { source, remaining, recipients }` を聞く（`"510.1c"`）。1回の答えで1点。
- ブロック・クリーチャーは、ブロックしている攻撃クリーチャーが戦場にいれば、パワーのすべてをそれに割り振る（Cb:554-568）。
- 割り振った順に `deal_damage(source, target, n, combat = true)` で与える（Cb:569-576）。
  - 割り振りの途中で、割り振っている攻撃クリーチャーのコントローラーが投了したときの扱いは次のとおり。
    - その攻撃クリーチャーの残りの点は割り振らない（戦場にいないので）。
    - すでに割り振った点は与える（CR 510.2 は割り振ったダメージを与えると定める。発生源の有無を見ない）。
    - CR は投了でこの間に発生源が離れる場合を書いていない。mettle-core もこれを写す。
- 表示：`1 damage to {名前} (P{n})`、`1 damage to P{n}`。断る選択肢はない。

**K5. 召喚酔い**（En:790-817、St:48、234、En:964、1708）
- 召喚酔いとは `control_since >= last_turn(コントローラー)`。オブジェクトがなければ召喚酔いとみなす。
- `tap_sick`：クリーチャーで、召喚酔いで、速攻を持たないもの。
- `tap_sick` は次の所で使う。
  - コストに {T} か {Q} を含む起動型能力（cast.rs:619、1702）
  - マナ能力の出どころの一覧と起動（mana.rs:425、642）
- 攻撃の候補は「速攻を持つか、召喚酔いでない」（Cb:89）。ブロックは召喚酔いの影響を受けない。
- クリーチャーでないパーマネント（Treasure など）は召喚酔いにならない。

**K6. キーワード**（Cd:87-129、support.rs:19-36、L:1204-1210、cast.rs:548、T:245-285）
- 戦闘以外のキーワードの効き方：
  - 瞬速は、唱えられるかの判定で、カードの印刷のキーワードから読む（cast.rs:548）。
  - 対象にできるかの判定（T:245-266）は、選ぶときと解決のとき（CR 608.2b）に次の順で調べる。
    - 被覆なら誰も対象にできない
    - 発生源からのプロテクションがあれば対象にできない
    - コントローラーが対象を選ぶプレイヤーでなく、呪禁があれば対象にできない
- `protected_from(id, 発生源の定義, 発生源のコントローラー)`（T:272-285）：パーマネントの能力のプロテクションのフィルターが、発生源の印刷の特性に合えば真。コントローラーの関係は、守られるパーマネントのコントローラーから見る。

**K7. カウンター**（Ct:16-104、171-189、E:1977-1996、4084-4086、4220-4223、L:1189-1202）
- カウンターを置けるのは戦場（と追放）のオブジェクトだけ。置いたときだけ `CountersPut { object, counter, amount }` を記録する。
- 取り除くのは「ある分だけ」（CR 609.3）。取り除いたときだけ `CountersRemoved` を記録する。
- コストの「カウンターを取り除く」：
  - 払えるのは、発生源にその数以上あるとき。
  - 払うときは発生源から取り除き、判断はない。
- P/T：
  - 印刷の値（なければ 0）に、戦場にいるときだけ +1/+1 の数から -1/-1 の数を引いたものを足す。
  - `power_toughness` はクリーチャーだけ。
- CR 704.5q：+1/+1 と -1/-1 の少ないほうの数 N を求め、+1/+1 を N 個、-1/-1 を N 個の順に取り除く（S:212-215）。

**K8. トークン**（Cd:1089-1117、1213-1295、1299-1336、Ct:106-169、E:1997-2016、En:918-1021）
- 定義の作り方：
  - 定義はプールを作るときに作る。作るカードを足すと、そのカードの呪文、起動型能力、誘発型能力の `CreateToken` のトークンの定義を、そのカードの直後に足す。同じ形のものは足さない。
  - 既定のトークンは3つだけ。どれもタイプ行は `Artifact — {名前}`、無色、コストなし。
    - Treasure：`{T}, Sacrifice this: Add one mana of any color.`
    - Food：`{2}, {T}, Sacrifice this: You gain 3 life.`
    - Clue：`{2}, Sacrifice this: Draw a card.`
  - クリーチャー・トークン：
    - 名前は `name` か「サブタイプを空白でつないだもの + ` Token`」。
    - タイプ行は `Creature — {サブタイプ}`。
    - 色は WUBRG の文字から。
    - 能力はキーワードだけ。
- `create_tokens(def, p, n)` は1つずつ戦場に置く。
  - オーナーとコントローラーは `p`（CR 111.2）。
  - `control_since` は今のターン。
  - `TokenCreated { player, object, def }` を記録する。`ZoneChange` は記録せず、戦場に出るときの置換効果も効かない。
  - コントローラーが決まらない（`controller_of` の対象のコントローラーが分からない）ときは作らない。`controller_of` は最後の情報で読む（E:2107-2109、mettle-core の `known` と同じ）。
- 戦場を離れたトークン：
  - ふつうに動き、`ZoneChange` を記録する。
  - 次の状態起因処理の確認で、イベントなしに消える（CR 704.5d）。
  - 消えるまでは、もう一度動かそうとしても動かない（CR 111.8）。

**K9. 状態起因処理**（S:58-248）
- 1回の確認の流れ：
  - 最初に、伝説の組ごとに `LegendRule { candidates }` をコントローラーに聞く（`"704.5j"`）。
    - 組は (コントローラー, 名前) の `BTreeMap` の順。候補は戦場の順。
    - 表示は `Keep {名前} [{i+1}]`。
  - 判断の後、その時点の状態から次の2つを求める（S:94-157）。
    - 負けるプレイヤー：ゲームにいる各プレイヤーについて、ライフ 0 以下、空のライブラリから引いた、毒 10 以上のうち最初の理由1つ。
    - 死ぬクリーチャー：戦場の順に調べる。
      - タフネス 0 以下なら「破壊でなく置く」。破壊不能でも置かれる。
      - そうでなく、致死ダメージか接死の印があり、破壊不能でなければ「破壊」。
  - そのあと、次の順に行う（S:196-243）。
    1. 空のライブラリから引いた印を全員の分消す。
    2. 戦場以外のトークンを消す。
    3. +1/+1 と -1/-1 を相殺する。
    4. 死ぬクリーチャーを求めた順に墓地へ置く。「破壊」なら先に `Destroyed` を記録する。
    5. 伝説のルールで残さなかったものを、`Destroyed` なしでオーナーの墓地へ置く。
    6. 戦場のすべてのオブジェクトの接死の印を消す。
    7. 負けるプレイヤーを負けにする（墓地への移動の後）。
  - 何かが起きたら、もう一度確認する（S:244-247）。

**K10. ダメージと破壊**（En:2565-2670、E:2827-2839）
- 量が 0 なら何もしない。
- プレイヤーへのダメージ：
  - ゲームにいなければ何もしない。
  - `Damage { source, target, amount, combat }` を記録し、ライフを失わせる。
- オブジェクトへのダメージ：
  - 発生源からのプロテクションがあれば、`DamagePrevented` を記録して終わる（CR 702.16e）。
  - 戦場になければ何もしない。
  - ダメージを負わせ、発生源が接死を持てば接死の印を付け、`Damage` を記録する。古いエンジンはクリーチャーでないパーマネントにも負わせるが、mettle-core はクリーチャーにだけ負わせる今の形のまま（決めたことの 12）。
- 絆魂（CR 702.15b）：ダメージを与えたときだけ、最後に、発生源が絆魂を持てばそのコントローラーがその量のライフを得る（En:2664-2669）。上のどこかで終わったとき（ゲームにいない、防がれた、戦場にない）は得ない。キーワードとコントローラーは、ダメージを与える時点の発生源から読む。
- 破壊（CR 701.8a）：戦場になければ何もしない。破壊不能（CR 702.12b）ならイベントもなく何もしない。

**K11. ビュー**（V:36-42、548-549）
- `VisibleObject` は戦場のものについて、P/T、攻撃している相手（守る側のプレイヤー）、ブロックしている攻撃クリーチャーを持つ。
- `ViewSnapshot` に戦闘の節はない。

## ファイルの構成

| ファイル | 役割 |
| --- | --- |
| `crates/mettle-core/src/counters.rs`（新） | `CounterKind`、名前の表、IR からの変換（決めたことの 6） |
| `crates/mettle-core/src/state/objects.rs` | `control_since`、カウンター、接死の印 |
| `crates/mettle-core/src/state/turn.rs` | `last_turn`、先制攻撃のステップの追加 |
| `crates/mettle-core/src/state/combat.rs`（新） | `Combat`、`Attacker`（決めたことの 9） |
| `crates/mettle-core/src/state/mod.rs` | `GameState.combat`、`differing_parts`、トークンの生成 |
| `crates/mettle-core/src/card/mod.rs` | `Keywords`、`FaceDef.protection`、`CardDef.token`、`CardDef.creates`、`GameCards` |
| `crates/mettle-core/src/card/tokens.rs`（新） | 既定のトークンとクリーチャー・トークンの `CardInput` |
| `crates/mettle-core/src/card/pool.rs` | トークンの定義を足す、`nameable` からトークンを除く |
| `crates/mettle-core/src/card/lower.rs`、`lower_effect.rs`、`effect.rs`、`cost.rs` | キーワード、クリーチャーの {T}、`Eff::PutCounters`、`Eff::RemoveCounters`、`Eff::CreateToken`、`CostPart::RemoveCounters` |
| `crates/mettle-core/src/chars.rs` | P/T とカウンター、キーワード、プロテクション |
| `crates/mettle-core/src/procs/creatures.rs`（新） | 召喚酔い、`tap_sick`、`protected_from` |
| `crates/mettle-core/src/procs/combat/`（新：`mod.rs`、`attack.rs`、`block.rs`、`damage.rs`） | 宣言の合法性、攻撃、ブロック、戦闘ダメージ |
| `crates/mettle-core/src/procs/sba.rs`、`damage.rs` | 状態起因処理の順、伝説のルール、接死、絆魂、プロテクション、破壊不能 |
| `crates/mettle-core/src/procs/turn.rs`、`engine.rs` | 戦闘のステップのタスク、CR 508.8 |
| `crates/mettle-core/src/procs/priority.rs`、`activate.rs`、`mana.rs`、`pay.rs`、`targets.rs`、`cast.rs` | 召喚酔い、瞬速、呪禁、被覆、プロテクションの対象 |
| `crates/mettle-core/src/procs/effect/objects.rs`、`effect/costs.rs`、`procs/costs.rs` | カウンターとトークンの効果、カウンターのコスト |
| `crates/mettle-core/src/decision.rs`、`label.rs`、`view.rs`、`cr.rs`、`events.rs`、`invariants.rs`、`lib.rs` | 新しい判断、表示、ビュー、イベント、不変条件、公開 |
| `crates/mettle-core/src/testing.rs`、`tests/fork.rs` | `e4a()` のプール、`ready`、固定のハッシュ |
| `crates/mettle-parity/src/{cards,decks,run,snapshot,known,suite}.rs`、`tests/*` | E4a のカードとデッキ、写し、要約、KD-5、組 |
| `crates/mettle-mtg/src/main.rs` | `--suite e4a`、`e4a-smoke` |

## E4a で入れないもの

- **E4b〜E4e**：決めたことの 1 の分け方のとおり。決めたことの 12 と 13 も参照。
- **乗り換えの後**：マナ能力をまとめる判断の形（E3b の決めたことの 7）。
- **E5**：キャッシュとベンチマーク。特に、状態起因処理を変わったものだけ調べることと、戦闘の候補の使い回し。
- **計画3**：卓ごとのプールとパーサの IR。

---

### Task 1: クリーチャーの状態、キーワード、召喚酔い、対象の制限

**Files:**
- Create: `crates/mettle-core/src/procs/creatures.rs`
- Modify: `crates/mettle-core/src/state/objects.rs`、`state/turn.rs`、`state/mod.rs`、`procs/turn.rs`、`hash.rs`、`tests/fork.rs`
- Modify: `card/mod.rs`、`card/lower.rs`、`chars.rs`
- Modify: `procs/priority.rs`、`procs/activate.rs`、`procs/mana.rs`、`procs/pay.rs`、`procs/costs.rs`、`procs/cast.rs`、`procs/targets.rs`
- Modify: `testing.rs`（`e4a()` の最初の形、`ready`）
- Test: 各ファイルの `mod tests`、`crates/mettle-core/tests/fork.rs`

**Interfaces:**
- Consumes: E3b の `Chars`、`Refusal`、`target_ok`、`can_pay_parts`、計画の出どころ
- Produces:

```rust
// state/objects.rs
impl GameObject {
    /// The number of the turn it came under its controller's control (CR 302.6).
    pub fn control_since(&self) -> u32;
    pub(crate) fn set_control_since(&mut self, turn: u32);
}
// state/turn.rs
impl TurnState {
    /// The number of `p`'s most recent turn; 0 before their first (K5).
    pub fn last_turn(&self, p: PlayerId) -> u32;
}
// card/mod.rs
impl Keywords { DEATHTOUCH, DEFENDER, DOUBLE_STRIKE, FIRST_STRIKE, FLASH, FLYING, HASTE,
                HEXPROOF, INDESTRUCTIBLE, LIFELINK, MENACE, REACH, SHROUD, SPLIT_SECOND,
                TRAMPLE, VIGILANCE }
// FaceDef gains `pub(crate) protection: Vec<Filter>` (CR 702.16a)
// chars.rs
impl Chars<'_> {
    pub(crate) fn keywords(&self) -> Keywords;   // already there; now every bit
    pub(crate) fn protection(&self) -> &[Filter];
}
// procs/targets.rs: target_ok gains the source's definition, as every old caller
// of legal_targets / target_still_legal passes one (K6); `you` is its controller.
pub(crate) fn target_ok(&self, spec: &TargetSpec, target: Target, you: PlayerId, source: DefId) -> bool;
// procs/creatures.rs
impl Game {
    /// CR 302.6 (K5).
    pub fn is_summoning_sick(&self, id: ObjectId) -> bool;
    /// A creature that is summoning sick and has no haste (CR 302.6, 702.10b).
    pub(crate) fn tap_sick(&self, id: ObjectId) -> bool;
    /// CR 702.16 (K6): `id` has protection from a source with `source`'s printed
    /// characteristics controlled by `source_controller`.
    pub(crate) fn protected_from(&self, id: ObjectId, source: DefId, source_controller: PlayerId) -> bool;
}
// procs/priority.rs: Refusal gains SummoningSick
// testing.rs
pub(crate) fn e4a() -> Arc<CardPool>;                  // decided 2, built once like e3b()
pub(crate) fn def_a(name: &str) -> DefId;              // the DefId of `name` in e4a(); panics if absent
pub(crate) fn ready(g: &mut Game, id: ObjectId);       // control_since = 0 (not summoning sick)
```

- [ ] **Step 1: 落ちるテストを書く**

`state/objects.rs` と `procs/creatures.rs` の `mod tests`：
- `objects_remember_when_their_controller_got_them`：P1 のターン 3 に戦場に置いた Test Bear の `control_since` は 3。墓地から戦場に戻すと、戻したターンの番号になる。
- `a_creature_is_sick_until_its_controllers_next_turn`（CR 302.6）：
  - P1 の自分のターンに出た Test Bear は、P2 のターンの間も召喚酔い。P1 の次のターンには召喚酔いでない。
  - P2 のターンに P1 のコントロールで出たものも、P1 の次のターンまで召喚酔い。
- `haste_and_noncreatures_are_never_tap_sick`（CR 702.10b）：出たばかりの Test Raider と Test Rock の `tap_sick` は偽。Test Pinger は真。

`procs/activate.rs` と `procs/mana.rs` の `mod tests`：
- `sick_creatures_offer_no_tap_abilities`（CR 302.6）：
  - 出たばかりの Test Pinger では、優先権の行動に `Activate Test Pinger ability 1` が出ない。`check_action` は `SummoningSick`。
  - `ready` した後は出て、対象を選べる。
- `a_sick_mana_creature_is_no_payment_source`（CR 302.6）：
  - このターンに出た Test Elf と Test Prism Bird は、支払いの計画にも手動の支払いの出どころにも出ない。優先権の行動に `Tap Test Elf for {G}` も出ない。
  - P1 の次のターンには、どれにも出る。

`procs/cast.rs` と `procs/targets.rs` の `mod tests`：
- `flash_creatures_cast_at_instant_speed`（CR 702.8a）：P2 のターンに優先権を持つ P1 は、Test Flash Bear を唱えられ、Test Bear は唱えられない（今の時機の拒否のまま）。
- `hexproof_shroud_and_protection_limit_targets`（CR 702.11b、702.18a、702.16b）：
  - P1 の Test Bolt の対象の候補に、P2 の Test Hexproof Bear は出ず、P1 の Test Hexproof Bear は出る。
  - Test Shroud Bear はどちらのものも出ない。
  - P2 の Test Paladin（赤からのプロテクション）は、Test Bolt（赤）の候補に出ず、Test Murder（黒）の候補には出る。
  - 解決のときにも同じ判定を使う（CR 608.2b）。

`card/lower.rs` の `mod tests`：
- `creature_keywords_lower`：決めたことの 5 の 15 のキーワードは `Keywords` のビットになる。Test Paladin のプロテクションは `FaceDef.protection` に赤のフィルターとして入る。
- `creature_tap_abilities_lower`：Test Pinger、Test Elf、Test Prism Bird の {T} の能力は `lower` を通る。
- `keywords_for_later_plans_still_name_plan_e4`：護法、パートナー、累加アップキープ、エンチャント、装備、ブロックされない、〜からの呪禁の拒否は `(plan E4)`。

`hash.rs`：`the_state_hash_version_is_five`。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core creatures`（ほかのテストも同様）
Expected: FAIL

- [ ] **Step 3: 状態、キーワード、制限を作る**

- K5 と K6 を写す。召喚酔いの {T} の制限は、`activate_refusals`、マナ能力の拒否、支払いの出どころ（`pay.rs`）、コストの判定 `can_pay_parts` の {T} と {Q} に入れる。ほかのクリーチャーをタップするコスト（`TapUntapped`）には入れない（K5）。
- `ready` は `#[cfg(test)]` のヘルパー。`put` で置いたものを召喚酔いでなくする。
- `STATE_HASH_VERSION` を 5 にし、`tests/fork.rs` の固定の値を書き直す（決めたことの 14）。
- `e4a()` は `e3b_inputs()` の後に、このタスクで `lower` を通るカードを足したプール。
  - このタスクで足すのは、17 枚のテスト用クリーチャー（`card`、`keyword`、`tap_for` で書く）と、YAML の 7 枚（Hexproof Bear、Shroud Bear、Flash Bear、Guardian、Prism Bird、Pinger、Paladin。`synthetic(name)` で作る）。
  - Task 2、3 で残りを足し、決めたことの 2 の順にそろえる。
  - テストはカードを `def_a` で名前から引く。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: creatures remember when they came under control (summoning sickness), keywords lower, flash, hexproof, shroud and protection limit targets"
```

---

### Task 2: カウンター

**Files:**
- Create: `crates/mettle-core/src/counters.rs`
- Modify: `state/objects.rs`、`chars.rs`、`card/effect.rs`、`card/lower_effect.rs`、`cost.rs`、`procs/costs.rs`、`procs/effect/objects.rs`、`procs/effect/costs.rs`、`procs/sba.rs`、`events.rs`、`view.rs`、`invariants.rs`、`lib.rs`、`testing.rs`
- Test: 各ファイルの `mod tests`

**Interfaces:**
- Consumes: Task 1
- Produces:

```rust
// counters.rs
/// A kind of counter (CR 122.1): an open set of ids with a table of names (design 5.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct CounterKind(u16);
impl CounterKind {
    pub const PLUS_ONE: CounterKind;   // "+1/+1"
    pub const MINUS_ONE: CounterKind;  // "-1/-1"
    pub const CHARGE: CounterKind;     // "charge"
    pub fn name(self) -> &'static str;
    pub(crate) fn of_ir(k: mettle_cards::ir::CounterKind) -> CounterKind;
}
// state/objects.rs
impl GameObject {
    pub fn counters(&self) -> &[(CounterKind, u32)];   // sorted by kind
    pub fn counter(&self, k: CounterKind) -> u32;
    pub(crate) fn add_counters(&mut self, k: CounterKind, n: u32);
    pub(crate) fn remove_counters(&mut self, k: CounterKind, n: u32) -> u32;   // removed
}
// card/effect.rs
Eff::PutCounters { what: ObjSet, counter: CounterKind, amount: Qty }
Eff::RemoveCounters { what: ObjSet, counter: CounterKind, amount: Qty }
// cost.rs
CostPart::RemoveCounters { counter: CounterKind, amount: u32 }
// events.rs
Event::CountersPut { object: ObjectId, counter: CounterKind, amount: u32 }
Event::CountersRemoved { object: ObjectId, counter: CounterKind, amount: u32 }
// view.rs: VisibleObject gains `counters: Vec<(CounterKind, u32)>` and `power`/`toughness: Option<i32>` (battlefield)
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/effect/objects.rs` の `mod tests`：
- `growth_counter_makes_a_bear_four_four`（CR 122.1、613.4c）：P1 の Test Growth Counter を P2 の Test Bear に解決すると、+1/+1 が 2 個になり、`Chars` の P/T は 4/4。`CountersPut` が1つ。
- `wither_kills_an_indestructible_creature`（CR 704.5f、702.12b）：Test Wither を Test Guardian（1/1、破壊不能）に解決すると、次の確認で墓地に置かれる。`Destroyed` は記録されない。
- `plus_and_minus_counters_annihilate`（CR 704.5q）：
  - +1/+1 が 2 個ある Test Bear に Test Wither を解決すると、次の確認でどちらも 0 になり 2/2 に戻る。
  - `CountersRemoved` は +1/+1、-1/-1 の順。
- `counters_do_not_follow_a_zone_change`（CR 122.2）：+1/+1 を持つ Test Bear が Test Murder で墓地に置かれると、墓地のオブジェクトにカウンターはない。

`procs/costs.rs` と `procs/activate.rs` の `mod tests`：
- `battery_charges_and_spends_counters`：
  - Test Battery の能力 1（{T}：蓄積カウンター 1 個）を解決すると、蓄積カウンターが 1。
  - 能力 2（蓄積カウンターを 1 個取り除く：2 点のライフを得る）は、カウンターがないときは出ない（`CannotPay`）。あるときは出て、払うと 0 になり、解決でライフが 2 増える。
  - 支払いに判断はない（K7）。

`card/lower_effect.rs` の `mod tests`：
- `counter_effects_and_costs_lower`：Test Growth Counter、Test Wither、Test Battery は `lower` を通る。
- `remove_counters_effect_lowers`：「N 個取り除く」効果も `Eff::RemoveCounters` になる。

`invariants.rs`：`counters_live_only_on_the_battlefield`（戦場以外のオブジェクトがカウンターを持てば違反）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core counters`
Expected: FAIL

- [ ] **Step 3: カウンターを作る**

- K7 を写す。決めたことの 6 のとおり、カウンターはオブジェクトが持つ。
- P/T は `Chars` の `power()` と `toughness()` で、印刷の値にカウンターを足す（戦場だけ）。
- CR 704.5q は今の `sba` の、死ぬクリーチャーを調べる前に入れる（K9 の順。Task 4 で全体の順を確かめる）。
- ビューは戦場のオブジェクトの P/T とカウンターを見せる。隠れた領域のオブジェクトは読まない（差分の監査を通る）。
- `e4a()` に Test Growth Counter、Test Wither、Test Battery を足す。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: counters on objects (an open set of kinds), counter effects and costs, P/T with counters, CR 704.5q"
```

---

### Task 3: トークン

**Files:**
- Create: `crates/mettle-core/src/card/tokens.rs`
- Modify: `card/mod.rs`、`card/pool.rs`、`card/lower_effect.rs`、`card/effect.rs`、`state/mod.rs`、`procs/zone_move.rs`、`procs/effect/objects.rs`、`procs/sba.rs`、`events.rs`、`invariants.rs`、`runtime.rs`、`view.rs`、`testing.rs`
- Test: 各ファイルの `mod tests`

**Interfaces:**
- Consumes: Task 1、2
- Produces:

```rust
// card/tokens.rs
/// K8: the predefined tokens (CR 111.10a, b, f) as inputs; None for any other name.
pub(crate) fn predefined(name: &str) -> Option<CardInput>;
/// K8, CR 111.4: a creature token's input.
pub(crate) fn creature_token(spec: &mettle_cards::ir::TokenSpec) -> Option<CardInput>;
// card/mod.rs
impl CardDef {
    pub fn is_token(&self) -> bool;
    /// The token definitions this card can create (decided 7).
    pub fn creates(&self) -> &[DefId];
}
// card/mod.rs: GameCards closes over `creates` (design 5.3), so it now needs the pool
pub(crate) fn from_decks(pool: &CardPool, decks: &[Vec<DefId>]) -> GameCards;
// card/effect.rs
Eff::CreateToken { token: DefId, count: Qty, controller: PlayerSel }
// state/mod.rs / procs/zone_move.rs
impl Game {
    /// K8: `n` tokens of `def` for `p` (CR 111.2); none for a player who left (CR 800.4d).
    pub(crate) fn create_tokens(&mut self, def: DefId, p: PlayerId, n: u32) -> SmallVec<[ObjectId; 2]>;
}
// events.rs
Event::TokenCreated { player: PlayerId, object: ObjectId, card: DefId }
```

- [ ] **Step 1: 落ちるテストを書く**

`card/pool.rs` と `card/tokens.rs` の `mod tests`：
- `token_defs_follow_the_inputs_in_first_use_order`：
  - `e4a()` のプールでは、DefId 89、90、91 が Treasure、Clue、Beast Token。どれも `is_token()`。
  - Test Treasure Maker の `creates()` は Treasure の DefId だけ。
- `tokens_are_not_nameable`（CR 201.4）：`nameable()` にトークンの名前は出ない。
- `predefined_tokens_lower`（CR 111.10a、111.10b、111.10f）：
  - Treasure、Food、Clue のタイプ行は `Artifact — {名前}` で無色。
  - Treasure の能力はマナ能力で、{T} だけのものではない。Clue の能力は起動型能力。
  - ほかの名前は None。`lower` は「predefined token {名前} (plan E4)」で拒否する。
- `a_creature_tokens_name_is_its_subtypes_plus_token`（CR 111.4）：Test Beast Gift のトークンの名前は `Beast Token`、緑の 3/3 の Creature — Beast。

`procs/effect/objects.rs` の `mod tests`：
- `treasure_maker_makes_two_treasures`：P1 の戦場に Treasure が 2 つ。`TokenCreated` が 2 つで、`ZoneChange` はない。
- `a_treasure_sacrifices_for_any_color`：
  - 優先権の行動に `Activate Treasure for mana` が出る。
  - 選ぶと色を聞き、プールに 1 点入り、Treasure は墓地へ移る。
  - 次の確認で消える（CR 704.5d）。
- `clue_draws_for_two`：`Activate Clue ability 1`（{2}、生け贄）で 1 枚引く。
- `beast_gift_gives_the_artifacts_controller_a_beast`（CR 608.2h）：
  - P1 が P2 の Test Rock を対象に Test Beast Gift を解決すると、Test Rock は墓地へ置かれ、P2 の戦場に Beast Token が出る。
  - その Beast Token は P2 の次のターンまで召喚酔い。

`procs/sba.rs` と `procs/zone_move.rs` の `mod tests`：
- `a_token_that_left_ceases_to_exist`（CR 704.5d、111.8）：
  - Test Murder で死んだ Beast Token は、墓地に置かれる（`ZoneChange` が出る）。
  - 次の確認で、イベントなしにどの領域からも消える。
  - 消える前に別の領域へ動かそうとしても動かない。
- `a_player_leaving_takes_their_tokens`（CR 800.4a）：P2 が投了すると、P2 の Treasure は消える。

`invariants.rs`：
- `token_objects_are_not_counted_with_the_deck`：トークンを作っても不変条件 (7) を満たす。
- `a_token_object_has_a_token_definition`：トークンでない定義でトークンを作れば違反。

`card/lower_effect.rs` の `mod tests`：
- `token_makers_lower`：Test Treasure Maker、Test Clue Maker、Test Beast Gift が `lower` を通る。
- `attacking_tokens_amass_and_copies_name_plan_e4`：攻撃している状態で出るトークン、増員、トークンのコピーは `(plan E4)`。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core token`
Expected: FAIL

- [ ] **Step 3: トークンを作る**

- K8 と決めたことの 7 を写す。トークンの生成は `GameState::attach` を通る（オブジェクトの生成は1本の流れ、設計 §5.4）。
- CR 704.5d は、今の `sba` の最初（+1/+1 と -1/-1 の相殺の前）に入れる。
- `e4a()` に Test Treasure Maker、Test Clue Maker、Test Beast Gift を足し、決めたことの 2 の順にそろえる。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: token definitions in the pool, creating tokens, tokens off the battlefield cease to exist"
```

---

### Task 4: 状態起因処理、破壊不能、接死、絆魂、ダメージのプロテクション

**Files:**
- Modify: `crates/mettle-core/src/procs/sba.rs`、`procs/damage.rs`、`state/objects.rs`（接死の印）、`engine.rs`、`decision.rs`、`label.rs`、`view.rs`、`cr.rs`、`events.rs`、`lib.rs`
- Test: 各ファイルの `mod tests`

**Interfaces:**
- Consumes: Task 1〜3
- Produces:

```rust
// decision.rs
DecisionKind::LegendRule { candidates: Vec<ObjectId> }   // tag "LegendRule", CR 704.5j
// engine.rs
Task::Sba(SbaTask)                                       // replaces the bare Sba task; holds the kept choices
// procs/damage.rs
impl Game {
    /// K10: `combat` marks combat damage (CR 510.2).
    pub(crate) fn deal_damage(&mut self, source: ObjectId, target: Target, amount: u32, combat: bool);
}
// events.rs
Event::Damage { source, target, amount, combat: bool }
Event::DamagePrevented { source: ObjectId, target: Target, amount: u32 }
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/sba.rs` の `mod tests`：
- `two_champions_ask_which_to_keep`（CR 704.5j）：
  - P1 が Test Champion を2つコントロールすると、P1 に `LegendRule` を聞く。
  - 表示は `Keep Test Champion [1]`、`Keep Test Champion [2]`。
  - 選択肢 1（`Keep Test Champion [2]`）を選ぶと、2つ目が残り、1つ目は `Destroyed` なしにオーナーの墓地へ置かれる。
- `legend_groups_go_by_controller_then_name`：P1 と P2 がそれぞれ2つずつ持つと、P1 の組から聞く。
- `one_check_follows_the_old_order`（K9）：1回の確認で次のことが起きる場面で、K9 の順に起き、墓地の並びとイベントの並びがそのとおりになる。
  - 墓地のトークンが消える
  - +1/+1 と -1/-1 を相殺する
  - 致死ダメージのクリーチャー2体が戦場の順に墓地へ置かれる
  - ライフが 0 のプレイヤーが負ける

`procs/damage.rs` の `mod tests`：
- `indestructible_survives_destroy_and_lethal_damage`（CR 702.12b、701.8a）：
  - Test Guardian は Test Murder で破壊されず、イベントもない。
  - Test Blast の 5 点でもダメージを負ったまま戦場に残る。
- `deathtouch_damage_destroys`（CR 702.2b、704.5h）：
  - Test Assassin を発生源とする 1 点で、Test Wurm（6/6）は次の確認で破壊される。
  - 接死の印は確認ごとに消える。
- `lifelink_gains_its_controller_life`（CR 702.15b）：Test Vampire を発生源とする 2 点を P2 に与えると、P2 は 2 点を失い、P1 は 2 点を得る。記録の順は `Damage`、`LifeLost`、`LifeGained`。
- `protection_prevents_damage`（CR 702.16e）：
  - Test Ogre（赤）からの 3 点は、Test Paladin には与えられず、`DamagePrevented` を記録する。
  - Test Bear（緑）からの点は負わせる。

`invariants.rs` の `rerun_holds_for_every_e1_decision_kind`（今のテスト）に `LegendRule` を足す。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core sba`
Expected: FAIL

- [ ] **Step 3: 状態起因処理とダメージを作る**

- K9 と K10 を写す（決めたことの 8）。
- `sba` は判断を持つので、聞き直しても状態を変えない（`check_rerun`）。選んだものはタスクの状態に持つ。
- 既存の `Damage` のイベントに `combat` を足す（E2 からの呼び出しは `false`）。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: state-based actions in the old order with the legend rule, indestructible, deathtouch, lifelink and protection from damage"
```

---

### Task 5: 戦闘の部品と攻撃の宣言

**Files:**
- Create: `crates/mettle-core/src/state/combat.rs`、`procs/combat/mod.rs`、`procs/combat/attack.rs`
- Modify: `state/mod.rs`、`state/turn.rs`、`procs/turn.rs`、`procs/zone_move.rs`（戦闘から取り除く）、`engine.rs`、`decision.rs`、`label.rs`、`view.rs`、`cr.rs`、`events.rs`、`invariants.rs`、`lib.rs`
- Test: 各ファイルの `mod tests`

**Interfaces:**
- Consumes: Task 1（召喚酔い、キーワード）
- Produces:

```rust
// state/combat.rs
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Combat { /* private: attackers, blocks, declared, first_strikers, had_first_strike_step */ }
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Attacker { /* private: object, defending, blocked, blockers */ }
impl Combat {
    pub fn attackers(&self) -> &[Attacker];
    pub fn attacker(&self, id: ObjectId) -> Option<&Attacker>;
    /// The attacker `id` blocks, if it blocks.
    pub fn blocking(&self, id: ObjectId) -> Option<ObjectId>;
    /// Whether any creature was declared as an attacker this combat (CR 508.8).
    pub fn declared_attackers(&self) -> bool;
    pub(crate) fn remove(&mut self, id: ObjectId);   // CR 506.4; keeps `blocked` (CR 509.1h)
}
impl Attacker {
    pub fn object(&self) -> ObjectId;
    pub fn defending(&self) -> PlayerId;
    pub fn blocked(&self) -> bool;
    pub fn blockers(&self) -> &[ObjectId];
}
impl GameState { pub fn combat(&self) -> Option<&Combat>; }
// state/objects.rs: the goad vessel (decided 9, CR 701.15a)
impl GameObject {
    pub fn goaded_by(&self) -> &[PlayerId];              // sorted, no repeats
    pub(crate) fn goad(&mut self, by: PlayerId);         // only tests call it in E4a (like add_step_next)
}
// procs/turn.rs: at the start of p's turn, every object drops p from goaded_by
// decision.rs
DecisionKind::DeclareAttacker { creature: ObjectId, targets: Vec<Option<PlayerId>> }   // option 0 = None
// procs/combat/mod.rs
pub(crate) enum AttackRefusal { NotACreature, NotYours, Tapped, SummoningSick, Defender, NotAnOpponent }
impl Game {
    /// Decided 10: the whole declaration's restrictions (CR 508.1c); requirements and costs are empty.
    pub(crate) fn attack_refusals(&self, attacks: &[(ObjectId, PlayerId)]) -> Vec<AttackRefusal>;
}
// engine.rs
Task::DeclareAttackers(AttackTask)
// events.rs
Event::AttackerDeclared { object: ObjectId, defending: PlayerId }
// view.rs: VisibleObject gains `attacking: Option<PlayerId>` and `blocking: Option<ObjectId>` (K11)
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/combat/attack.rs` の `mod tests`（3人の試合）：
- `attackers_are_asked_one_at_a_time_in_battlefield_order`（CR 508.1a、K2）：
  - P1 の戦場の並びが Test Bear（`ready`）、Test Wall、Test Raider（出たばかり、速攻）、Test Ogre（出たばかり）のとき、聞くのは Test Bear と Test Raider だけ。
  - Test Bear の表示は `Test Bear doesn't attack`、`Test Bear attacks P2`、`Test Bear attacks P3`。CR は 508.1a。
- `a_single_opponent_is_still_asked`：2人の試合でも聞き、表示は2つ。
- `attacking_taps_except_vigilance`（CR 508.1f、702.20b）：
  - Test Bear と Test Sentry が攻撃すると、Test Bear だけタップする。
  - 記録は `Tapped`（Bear）、`AttackerDeclared`（Bear）、`AttackerDeclared`（Sentry）の順。
- `no_attackers_skips_blockers_and_damage`（CR 508.8）：誰も攻撃しなければ、攻撃クリーチャー指定ステップで優先権が出た後、戦闘終了ステップに進む。
- `killing_every_attacker_does_not_skip_the_blockers_step`（CR 508.8、決めたことの 11）：
  - Test Raider が攻撃し、攻撃クリーチャー指定ステップの優先権で Test Bolt に死ぬ。
  - そのあとブロック・クリーチャー指定ステップで優先権が出る。続けて戦闘ダメージ・ステップ、戦闘終了ステップ。
- `a_defender_who_concedes_is_not_offered_again`（CR 800.4a、K2）：
  - Test Bear の宣言の後、Test Sentry の判断の前に P3 が投了する。
  - Test Sentry の表示は `doesn't attack` と `attacks P2` だけになる。
- `the_declaration_vessel_names_what_is_illegal`（決めたことの 10、CR 508.1a、302.6、702.3b）：
  - `attack_refusals` は次の宣言でそれぞれの拒否を返す：タップしたもの、召喚酔いのもの、防衛を持つもの、自分を攻撃するもの、相手のクリーチャー。
  - 合法な宣言では空。
- `leaving_the_battlefield_removes_an_attacker`（CR 506.4）：攻撃している Test Bear が死ぬと、`Combat` の攻撃クリーチャーから消える。
- `goad_lasts_until_the_goaders_next_turn`（CR 701.15a、決めたことの 9）：
  - 3人の試合（ターンは P1、P2、P3 の順）。P1 のターンに P3 が Test Bear（P1）をゴアドすると、`goaded_by` は `[P3]`。
  - 戦闘が終わっても残り、P2 のターンが始まっても残る。P3 のターンが始まると空になる。
  - P3 が投了した場合は、P3 のターンが始まったはずの時、つまり P2 のターンの次の P1 のターンが始まるときに空になる（CR 800.4m）。
  - ゴアドの印は状態のハッシュに入る（印だけが違う2つの状態のハッシュが違う）。

`state/turn.rs` の今のテスト `a_turn_lists_its_steps_and_skipping_removes_them` は、CR 508.8 の飛ばし方が条件付きになったことに合わせて直す。

`invariants.rs`：`combat_names_only_live_creatures`（戦場にいない攻撃クリーチャーは違反。戦闘フェイズの外の `combat` は違反）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core combat`
Expected: FAIL

- [ ] **Step 3: 戦闘の部品と攻撃を作る**

- K1 と K2 を写す。戦闘開始ステップで `combat` を作り、戦闘終了ステップが終わるときに消す。
- 攻撃クリーチャー指定ステップは、宣言のタスクを優先権の上に積む。
- ステップの終わりの飛ばし方は決めたことの 11 のとおり（`declared_attackers`）。
- 聞き直し（`ask_again`）で状態を変えない。候補はタスクが持ち、選択肢は判断ごとに作る。
- 戦場を離れたオブジェクトは `move_object` で戦闘から取り除く。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: the combat part and declaring attackers one creature at a time; CR 508.8 skips only when no creature was declared"
```

---

### Task 6: ブロックの宣言

**Files:**
- Create: `crates/mettle-core/src/procs/combat/block.rs`
- Modify: `procs/combat/mod.rs`、`state/combat.rs`、`procs/turn.rs`、`engine.rs`、`decision.rs`、`label.rs`、`view.rs`、`cr.rs`、`events.rs`、`lib.rs`
- Test: 各ファイルの `mod tests`

**Interfaces:**
- Consumes: Task 5
- Produces:

```rust
// decision.rs
DecisionKind::DeclareBlocker { creature: ObjectId, attackers: Vec<Option<ObjectId>> }
// None comes first only when not blocking is legal; has_decline() is true only then (K3)
// procs/combat/mod.rs
pub(crate) enum BlockRefusal { NotACreature, NotYours, Tapped, Flying, Protection, NotAttackingYou, Menace }
impl Game {
    /// Decided 10: the whole declaration's restrictions (CR 509.1b, 702.9b, 702.16f, 702.111b).
    pub(crate) fn block_refusals(&self, defender: PlayerId, blocks: &[(ObjectId, ObjectId)]) -> Vec<BlockRefusal>;
}
// engine.rs
Task::DeclareBlockers(BlockTask)
// events.rs
Event::BlockerDeclared { blocker: ObjectId, attacker: ObjectId }
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/combat/block.rs` の `mod tests`：
- `defenders_declare_in_turn_order_after_the_active_player`（CR 802.4、K3）：P1 が P2 と P3 を攻撃すると、P2 の候補を全部聞いてから P3 の候補を聞く。
- `flying_needs_flying_or_reach_to_block`（CR 702.9b、702.17b）：
  - Test Bird が攻撃しているとき、Test Bear はブロックできないので聞かない。
  - Test Archer には聞き、表示は `Test Archer doesn't block`、`Test Archer blocks Test Bird (P1)`。
- `protection_from_red_is_not_blocked_by_red`（CR 702.16f）：Test Paladin が攻撃しているとき、Test Ogre は聞かず、Test Bear は聞く。
- `menace_needs_two_blockers`（CR 702.111b）：
  - Test Brute が攻撃し、守る側の候補が1体だけなら、それは聞かない。
  - 候補が2体で、1体目が Test Brute をブロックすると、2体目の選択肢に `doesn't block` は出ない。2体目には `blocks Test Brute (P1)` だけの判断を聞く（選択肢が1つでも、`None` だけでなければ聞く。K3）。
  - 1体目がブロックしなければ、2体目にはブロックの選択肢が出ない（聞かない）。
- `blocks_are_logged_after_every_defender_has_chosen`：`BlockerDeclared` は、最後の守る側のプレイヤーの判断の後に、選んだ順にまとめて記録する。攻撃クリーチャーの `blocked` と `blockers` が決まる。
- `the_block_vessel_names_what_is_illegal`（決めたことの 10）：
  - `block_refusals` は次の宣言でそれぞれの拒否を返す：飛行を持つ攻撃クリーチャーを地上のクリーチャーで止めるもの、プロテクション、威迫に1体だけ、タップしたもの。
  - 合法な宣言では空。
- `a_blocker_that_leaves_keeps_the_attacker_blocked`（CR 509.1h）：ブロックしていた Test Bear が死んでも、攻撃クリーチャーの `blocked` は真のまま。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core block`
Expected: FAIL

- [ ] **Step 3: ブロックを作る**

- K3 を写す。威迫の完成の判定は、宣言全体の部品で行う（決めたことの 10）。
- 守る側のプレイヤーの候補は、その番が来たときに決める。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: declaring blockers by defending player in turn order (flying, reach, protection, menace)"
```

---

### Task 7: 戦闘ダメージ

**Files:**
- Create: `crates/mettle-core/src/procs/combat/damage.rs`
- Modify: `procs/combat/mod.rs`、`state/combat.rs`、`state/turn.rs`（`add_step_next` を使う）、`procs/turn.rs`、`engine.rs`、`decision.rs`、`label.rs`、`view.rs`、`cr.rs`、`lib.rs`
- Test: 各ファイルの `mod tests`、`crates/mettle-core/tests/`（戦闘の通しの試合）

**Interfaces:**
- Consumes: Task 4（`deal_damage`）、Task 5、6
- Produces:

```rust
// decision.rs
DecisionKind::AssignDamage { source: ObjectId, remaining: u32, recipients: Vec<Target> }   // no decline
// engine.rs
Task::CombatDamage(DamageTask)
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/combat/damage.rs` の `mod tests`：
- `unblocked_attackers_hit_the_defending_player`（CR 510.1a）：ブロックされなかった Test Ogre は P2 に 3 点を与える。`Damage { combat: true }`。
- `first_strike_adds_a_damage_step`（CR 510.4、702.7b）：
  - Test Knight（先制攻撃）を Test Bear がブロックすると、先制攻撃の戦闘ダメージ・ステップが入る。
  - Test Bear はそこで死に、通常のステップでダメージを与えない。
- `double_strike_deals_damage_in_both_steps`（CR 702.4b）：ブロックされなかった Test Duelist は、2つのステップで 2 点ずつ与える。
- `trample_assigns_lethal_then_chooses`（CR 702.19b、K4）：
  - Test Rhino（4/3、トランプル）を Test Bear（2/2）がブロックすると、最初の 2 点は聞かずに Test Bear へ割り振る。
  - 残りの 2 点は1点ずつ、`1 damage to Test Bear (P2)`、`1 damage to P2` から聞く。CR は 510.1c。
- `deathtouch_makes_one_point_lethal`（CR 702.2c）：接死の発生源が1点割り振ったブロック・クリーチャーを、致死として数える（割り振る先の計算のテスト）。
- `several_blockers_split_damage_point_by_point`（CR 510.1c）：Test Ogre（3/2）を Test Bear と Test Archer がブロックすると、3回聞き、割り振る先はその2体だけ。
- `a_blocked_attacker_whose_blocker_left_deals_no_damage`（CR 509.1h、510.1c）：ブロック・クリーチャーが死んだ後、トランプルのない攻撃クリーチャーはダメージを与えない。
- `trample_with_no_blocker_left_hits_the_player`（CR 702.19d）：ブロック・クリーチャーが死んだ後、Test Rhino は 4 点すべてを P2 に与える。
- `an_attacker_at_a_player_who_left_deals_no_damage`（CR 800.4e）：攻撃されている P3 が投了した後、P3 を攻撃していたクリーチャーはダメージを割り振らない。
- `a_concession_mid_assignment_deals_what_was_assigned`（CR 800.4a、510.2、K4）：
  - 3人の試合。P1 の Test Rhino を P2 の Test Bear がブロックする。
  - 最初の 2 点が Test Bear に割り振られた後、最初の `AssignDamage` で P1 が投了する。
  - Test Rhino の残りの点は聞かない。Test Bear は 2 点のダメージを受け、次の確認で破壊される。試合は P2 と P3 で続く。
- `lifelink_and_deathtouch_work_in_combat`（CR 702.15b、702.2b）：
  - ブロックされた Test Vampire のコントローラーはライフを得る。
  - Test Assassin にブロックされた Test Wurm は死ぬ。
- `combat_ends_with_no_one_in_combat`（CR 511.3）：戦闘終了ステップが終わると `combat()` は None。

`crates/mettle-core/tests/` に通しの試合を1つ足す：
- `a_creature_game_runs_to_the_end`：決めたことの 2 のプールの合成デッキで、2人の試合を最後まで回す。
- 判断ごとに `check_rerun` と不変条件を確かめる。
- 攻撃、ブロック、ダメージの判断が少なくとも1回ずつ出る。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core damage`
Expected: FAIL

- [ ] **Step 3: 戦闘ダメージを作る**

- K1 の先制攻撃のステップと K4 を写す。ダメージは Task 4 の `deal_damage(.., combat = true)` で与える。
- 割り振りの途中の聞き直しで状態を変えない。割り振りはタスクが持ち、全部決まってから与える。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: combat damage (first and double strike, trample, deathtouch, lifelink, point-by-point assignment)"
```

---

### Task 8: 照合の道具：E4a のカード、デッキ、写し、要約、KD-5

**Files:**
- Modify: `crates/mettle-parity/src/cards.rs`、`src/decks.rs`、`src/run.rs`、`src/snapshot.rs`、`src/known.rs`
- Test: 各ファイルの `mod tests`、`crates/mettle-parity/tests/known.rs`、`tests/snapshot.rs`

**Interfaces:**
- Consumes: Task 1〜7
- Produces:

```rust
// cards.rs
/// Decided 2: new DefId i is E4A_CARDS[i] (E3B_CARDS, the 17 test-set creatures, the 13 synthetic cards).
pub const E4A_CARDS: [&str; 89];
/// Decided 2: the E3b sets, the 17 test-set creatures, then 13 synthetic cards.
pub fn card_sets_e4a() -> Result<CardSets, String>;
// decks.rs
/// Lands with `land_permille` from E3B_LANDS; spells from the other 80 cards.
pub fn e4a_deck(game_seed: u64, seat: usize, size: usize, land_permille: u64) -> Vec<u32>;
// run.rs
pub enum DeckKind { /* … */ E4a { land_permille: u64 } }
// snapshot.rs
DecisionDetail::{DeclareAttacker { creature: ObjRef, targets: Vec<Option<u8>> },
                 DeclareBlocker { creature: ObjRef, attackers: Vec<Option<ObjRef>> },
                 AssignDamage { source: ObjRef, remaining: u32, recipients: Vec<TargetRef> },
                 LegendRule { candidates: Vec<ObjRef> }}
// PermanentSummary gains power, toughness: Option<i32>; counters: Vec<(String, u32)>;
// token: bool; attacking: Option<u8>; blocking: Option<ObjRef>
// known.rs
pub const KD_5: KnownDifference;   // CR 508.8
```

- [ ] **Step 1: 落ちるテストを書く**

`cards.rs`：
- `e4a_sets_line_up_89_cards`：
  - 新旧のプールのカード（トークンを除く）が 89 枚あり、DefId 59〜88 が決めたことの 2 の名前の順。
  - どのカードも `lower` を通る。
  - 特性（名前、コスト、タイプ、P/T）と印刷の能力の並びが新旧で一致する。
  - 古い DefId は `old_ids` で対応し、トークンの定義の分だけずれる（決めたことの 2）。
- `e4a_token_defs_match_by_name`：新旧のプールのトークンの定義の名前、タイプ行、P/T、能力が一致する（順は問わない）。
- 今の `e3_card_sets_match_in_order` と `e3b_sets_line_up_59_cards` の恒等の確かめは、そのまま通ること（E3b までのプールにトークンはない）。

`decks.rs`：
- `e4a_decks_draw_lands_and_spells_from_the_e4a_pool`：
  - 種を変えずに同じデッキになる。
  - 土地は E3B_LANDS の 9 枚からだけ選ぶ。
  - 種は `splitmix64(game_seed ^ (0xDE4A_0000 + seat))`。

`snapshot.rs`：
- `combat_decisions_snapshot_alike`：新旧の DeclareAttacker、DeclareBlocker、AssignDamage、LegendRule の写しが、同じ形の状態で等しい。
- `summaries_show_creatures`：要約の戦場のパーマネントの P/T、カウンター、トークン、攻撃とブロックが、新旧で同じ場面で等しい。
- `a_treasures_color_choice_snapshots_alike`：
  - Treasure を起動したときの色の判断（`ChooseMana`）は、新旧で等しい写しになる。
  - Treasure は自分をコストで生け贄にするので、出どころは墓地にある。古い側の出どころは E3b の R12 の写し方で対応させる（Q56）。

`tests/known.rs`：
- `kd5_covers_attackers_removed_before_blocks`：
  - Test Raider が攻撃し、攻撃クリーチャー指定ステップの優先権で Test Bolt に死ぬ、という台本の試合。
  - 古い側は戦闘終了ステップ、新しい側はブロック・クリーチャー指定ステップに進む。そのずれが KD-5 として説明される。
- `kd5_does_not_cover_other_step_differences`：作ったずれで、次のものは KD-5 にならないことを確かめる。
  - 攻撃しているパーマネントが残っている。
  - ステップのほかにも要約が違う。
  - 直前の判断が攻撃クリーチャー指定ステップのものでない。

E3b の最終レビューで E4 に回したテスト（同じ `tests/known.rs`）：
- `kd2_takes_a_bare_concede_as_the_deciders_own`：
  - `kd2_covers_a_rewound_activation` のずれの `last_input` を `Input::Concede` にし、`previous.player` を 2 にすると、KD-2 として説明される（`activation_rewound` の `Input::Concede` の道）。
  - `previous.player` を発生源のオーナーにすると説明されない。
- `kd_3_mana_ability_cost_needs_its_source_on_the_battlefield`：`kd3_covers_a_mana_abilitys_cost` のずれで、`previous_summary` の戦場から Test Signet を除くと、KD-3 にならない。
- `kd_3_mana_ability_cost_needs_the_same_options`：同じずれで、新しい側の判断の選択肢の表示を1つ変えると、KD-3 にならない。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: FAIL

- [ ] **Step 3: 道具を作る**

- `sets_of` は、`test_set()` にある名前は古い定義から両方を作り、それ以外は YAML から作る（決めたことの 3）。
- 要約の新しい項目は、新旧とも公開の情報から作る（決めたことの 15）。カウンターは種類の名前の順に並べる。
- KD-5 は、次のすべてを満たすずれとして見分ける。CR の根拠は 508.8。
  - 古い側の要約のステップが戦闘終了、新しい側がブロック・クリーチャー指定。
  - 直前の判断（`previous`）が、攻撃クリーチャー指定ステップの優先権の判断。
  - どちらの要約にも、攻撃しているパーマネントがない。
  - ステップをそろえると、2つの要約が等しい。
  - 攻撃を宣言しなかった戦闘では、新旧とも戦闘終了に進むので、この形のずれは起きない。
- 古いエンジンの `DeclareAttacker` の `planeswalkers` は、E4a のカードでは必ず空。空でなければ、写しはエラーにする（決めたことの 13）。
- テストだけが使う `DeckKind::E3bRod`、`card_sets_e3b_with_rod`、`e3b_rod_deck` に `#[doc(hidden)]` を付ける（E3b の最終レビューで E4 に回したもの）。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-parity
git commit -m "mettle-parity: the E4a card sets and decks, snapshots of combat decisions, creature summaries, KD-5 (CR 508.8)"
```

---

### Task 9: 組 e4a、`mettle dev parity --suite e4a`、出口のゲート、文書

**Files:**
- Modify: `crates/mettle-parity/src/suite.rs`、`crates/mettle-parity/src/run.rs`（数え上げ）、`crates/mettle-mtg/src/main.rs`、`crates/mettle-cards/src/ir.rs`（引用1つ）
- Modify: `docs/12 Open Questions.md`、`docs/08 Testing/Testing Strategy.md`、`CLAUDE.md`、`docs/00 Home.md`、`docs/09 Roadmap/Roadmap.md`、この計画の frontmatter
- Test: `src/suite.rs` の `mod tests`、`crates/mettle-parity/tests/suite.rs`

**Interfaces:**
- Consumes: Task 8 のすべて
- Produces:

```rust
// suite.rs
/// The E4a gate: E2's 84 rows with E4a decks; seeds splitmix64(0x2026_E4A0 ^ i).
pub fn e4a() -> Vec<Config>;
/// 30 games in each of E2-smoke's four rows, with E4a decks and the same seed formula.
pub fn e4a_smoke() -> Vec<Config>;
```

- [ ] **Step 1: 落ちるテストを書く**

`src/suite.rs` の `mod tests`：
- `e4a_has_the_e2_rows_with_e4a_decks`：
  - 84 個の設定で、試合は 3,460。どれも `DeckKind::E4a`。
  - 名前と行の値は E2 と同じで、種だけが `splitmix64(0x2026_E4A0 ^ i)`。

`crates/mettle-parity/tests/suite.rs`：
- `e4a_smoke_has_no_unexplained_divergence`：`e4a_smoke` の試合で、説明のつかないずれが 0。
- `GameReport` の `#[serde(skip)]` の数え上げ（E3b の `activations` と同じ形）で、次を確かめる。
  - 宣言した攻撃クリーチャーの数と、ブロックの数が 0 より大きい。
  - `DeclareAttacker` と `DeclareBlocker` の判断が出る。
- AssignDamage と LegendRule は Task 8 の写しのテストで固定する。smoke で必ず出ることは求めない（E3b の e3b-smoke のように、1行の試合の数を出現に合わせて調整しない）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity suite`
Expected: FAIL

- [ ] **Step 3: 組と CLI を作る**

`mettle dev parity --suite e4a` と `--suite e4a-smoke` は `card_sets_e4a()` を使う。ほかの組は今のカードのまま。ヘルプの組の一覧に足す。

- [ ] **Step 4: 出口のゲートを回す**

Run（Windows、16 スレッド、バックグラウンドで）：`cargo build --release && ./target/release/mettle dev parity --suite e4a --threads 16`

Expected：
- 3,460 試合で `unexplained: 0`。説明済みの数は KD ごとに報告に出る（KD-5 を含む）。
- 説明のつかないずれが出たら、`--only` と `--game` で1つの試合に絞り、superpowers:systematic-debugging で根本の原因を見つけて直す。
- 古いエンジンが CR に反しているなら、known.rs に足す前に、CR の根拠をこの計画の決めたことに書き足す。

Run：`./target/release/mettle dev parity --suite e3b --threads 16`、`--suite e3`、`--suite e2`、`--suite e1`
Expected: どれも `unexplained: 0`。E3b、E3a、E2、E1 の判断の数は変わらない。

Run（Windows、1 スレッド）：`./target/release/mettle dev parity --suite e2 --only p3-x100-land400-pass300-keep700-concede0-random --threads 1`
Expected: 静かな機械で 2 回測り、E3b の終わりの 99.1 秒（Testing Strategy）から 10% を超えて遅くならない。超えたら、測って原因を見つけ、判断の数を変えずに直す。E3b の終わりの木で同じ機械で測り直した値があれば、そちらと比べる。

Run（WSL）：`CARGO_TARGET_DIR=$HOME/mettle-target cargo test --workspace`
Expected: PASS

Run：`cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`./target/release/mettle dev cr-check`、`py -3 -I tools/vault/check_links.py docs`
Expected: すべて通る（リンクの確かめは出力が空）

- [ ] **Step 5: 文書を直す**

- `docs/12 Open Questions.md`：
  - Q55：
    - E4 の項目を、決めたことの 1 の E4b〜E4e に振り分けて書き直す。
    - E4a で終わったもの（クリーチャーの {T} の能力、カウンターのコスト、トークン）を消す。
    - 決めたことの 12 のずれと、決めたことの 13（プレインズウォーカー）を、それぞれの計画とともに足す。
    - E3b の最終レビューで E4 に回したもの（E3b の作業場は消したので、ここにしか残らない）を書く：
      - E4a で終えたもの：KD-3 の負の場合のテスト、KD-2 の `Input::Concede` のテスト、`E3bRod` の公開範囲（Task 8）。これらは書かない。
      - `cost_ctx` の `AbilityRef`：最初に、能力ごとの記憶を読むコストの量が来る計画。
      - e3b-smoke の行の試合の数（判断が出るように 30 試合にしたもの）の見直し：照合を速くする E5。
      - known.rs の説明文の手直し：次に KD を変える計画。
  - Q54：乗り換えで確かめるものが E4a で見つかれば、(j) として足す。KD-5 は known.rs にあるので Q54 には載せない。
- `crates/mettle-cards/src/ir.rs:184` の「Activate only if [condition]」の引用を CR 602.5b から 602.1b に直す（起動を制限する文は 602.1b。602.5b はコントロールが変わっても制限が続くことの規則）。E3b の最終レビューで E4 に回したもの。181 行の「Activate only once each turn」の 602.5b はそのまま。
- `docs/08 Testing/Testing Strategy.md`：組 e4a と e4a-smoke、KD-5、要約に足した項目。
- `CLAUDE.md`、`docs/00 Home.md`、`docs/09 Roadmap/Roadmap.md`：
  - E4a が終わり、次は E4b（誘発とループ）。
  - `mettle dev parity --suite e4a` のコマンドを足す。
- この計画の frontmatter を `status: complete` にし、Execution notes にゲートの数を書く。

- [ ] **Step 6: Commit**

```bash
git add crates/mettle-parity crates/mettle-mtg crates/mettle-cards docs CLAUDE.md
git commit -m "mettle dev parity: the E4a gate (89 synthetic cards, creatures and combat) matches the old engine decision by decision"
```

---

## Execution notes

実行が計画の文から離れた所。R の番号は実行中の裁定。

- R1：Task 7 の試合全体のテスト `a_creature_game_runs_to_the_end` は、`crates/mettle-core/tests/` ではなく `crates/mettle-core/src/procs/combat/` の `mod tests`（`testing::e4a()`）に置いた。結合テストは 13 枚の YAML のカードを作れない（パーサーは cfg(test)）。
- R2：`testing::ready()` は control_since を 0 にする。まだ自分のターンがないプレイヤーの last_turn は 0 なので、そのオブジェクトは召喚酔いのまま（K5。古いエンジンと同じ）。
- R3：速攻と {T}/{Q} 能力の引用は CR 702.10c（702.10b は攻撃している状態）。
- R5'（Task 6 で R4 と R5 に代わった）：ブロック宣言の最中の投了は CR に従う。去った防御プレイヤーは飛ばす（CR 800.4a）。ブロックの組は、その防御プレイヤーが宣言を終えたときに、両方のオブジェクトが戦場にあれば宣言する。宣言した組は、選んだ順に最後にログに出す。宣言した組の攻撃クリーチャーが戦闘に残っていれば、ブロックされた状態にする（CR 509.1h、802.4）。組を記録するのは、両方のオブジェクトがまだ戦場にあるときだけ（CR 506.4）。古いエンジンは違う：KD-6。
- R6（Task 7）：CR 509.1g。`Combat` はブロックしているクリーチャーを（ブロッカー、攻撃クリーチャー）の組とは別に持つ。攻撃クリーチャーが去ると組は消えるが、そのブロッカーはブロックしているクリーチャーのまま。`combatants()` はそれを数えるので、攻撃クリーチャーが去った先制攻撃のブロッカーも先制攻撃ダメージ・ステップを足す（CR 510.4）。古いエンジンは足さない：KD-7。
- KD-6 と KD-7 は決めたことにない（計画が挙げたのは KD-5 だけ）。CR の根拠は R5' と R6。KD-5（CR 508.8）は決めたことの 11。
- R7（Task 8）：KD-6 と KD-7 の判定は、再現と探索（575 件のずれ、すべて説明がついた）の証拠で最初の形から広げた。KD-6 (i) は、古いエンジンが去った防御プレイヤーにもう一度聞いて判断の番号を使い、宣言を捨てる Decision のずれ。KD-6 (ii) は、古い側の `BlockerDeclared` が j ≤ g 個多いのを許す（攻撃クリーチャーが去る前に宣言したブロックは両方がログに出し、宙に浮いた組を残すのは古いエンジンだけ）。KD-7 も同じ証拠で最初の形から広げたが、その広げ方は R8 が代わった。
- R8（Task 8 のレビュー。R7 の KD-7 の広げ方に代わる）：KD-7 は mettle-core 自身の状態を調べる。`Divergence` は、ブロックする相手がいなくて先制攻撃するブロッカーの数（照合だけが使う）を持つ（`Combat::blocking_creatures()` と `Game::strikes_first()` は読み取り専用の `pub`）。KD-7 はそれが 1 以上、新しい状態が前の状態とステップ以外で等しい、古い要約が同じターンで同じアクティブプレイヤー、を求める（CR 510.4、510.1d）。ステップが終わるときにマナプールが空になること（CR 500.5）は、新しい状態の比較で許す（`known.rs` がそのまま残している）。古いエンジンが通常のダメージ・ステップを進めた後の状態は縛らない。
- R9（Task 9、コントローラーの裁定）：ゲートで説明のつかないずれが 2 件出た（Test Battery の蓄積カウンターを取り除く能力を、ランダムな AI が 60 ターン過ぎの長い試合で繰り返した）。古いエンジンの CR 732 のループ検出が `ProposeShortcut`（CR 732.2a）を聞き、mettle-core はループの処理を持たないので普通の優先権を聞く。mettle-core のバグでも古いエンジンの CR 違反でもなく、E4b が入れる機能の欠け。KD-8 として、狭く、一時的に載せる。条件は、Decision のずれで、古い判断が `ProposeShortcut`、新しい判断が同じプレイヤーの `Priority`、判断の番号が同じ、要約が等しいこと。`RespondShortcut` と強制のループ（CR 732.4）は説明しない。E4b が CR 732 を入れるときに KD-8 を消し、古いエンジンの `ProposeShortcut` に合わせる（Q55）。再現：`--suite e4a --only p3-x100-land600-pass700-keep700-concede0-random --game 16`。
- R10（最終レビュー後の修正）：`Combat::block` は、ブロッカーがいる限り、攻撃クリーチャーが宣言の終わる前に去っていても、そのブロッカーを `blocking_creatures` に入れる（CR 509.1g、510.4。R6 の抜けを埋めた）。KD-5 は `Divergence.new_declared_attackers`（mettle-core の戦闘で攻撃クリーチャーが宣言されたか、CR 508.8）を求める。`attack_refusals` は戦場にないクリーチャーを、`block_refusals` は戦場にないブロッカーと 2 組に入ったブロッカー（`BlockRefusal::BlocksTwice`）を拒む。残りは文書と引用の修正と Q55 への記載。
- 決めたことの 2 の「DefId 66 から」は誤り。古いエンジンの DefId がずれるのは 83 から（Test Treasure Maker（82）の後に Treasure、Clue、Beast Token が入る）。
- 出口のゲート（Windows のリリースビルド、16 スレッド）。e4a：3,460 試合、4,744,343 判断、説明のつかないずれ 0、説明済み 47（KD-1 6、KD-5 38、KD-7 1、KD-8 2。KD-2、KD-3、KD-4、KD-6 は 0）、186.4 秒。e3b：5,168,439 判断、説明済み 8（KD-1）、240.3 秒。e3：8,164,813 判断、説明済み 12（KD-1 10、KD-2 1、KD-4 1）、438.5 秒。e2：13,573,681 判断、説明済み 15（KD-1）、1,022.3 秒。e1：16,730,467 判断、説明済み 8（KD-1）、1,210.3 秒。E3b、E3a、E2、E1 の判断の数と説明済みの数は E4a の前と同じで、説明のつかないずれはどれも 0。
- 速さ（`p3-x100-land400-pass300-keep700-concede0-random`、`--threads 1`、ほかに何も動かさずに測った）：E4a の木で 112.5 秒と 111.2 秒。同じ機械で E3b の終わりの木（64ea875）を作って測ると 103.3 秒と 102.9 秒なので、遅くなったのは約 8.5%（Testing Strategy の 99.1 秒に対しては約 13%。この機械では E3b の終わりが 103 秒）。Task 8 が各要約に座席 0 の見え方（P/T とカウンター）を足した分。
- Task 5〜8 では e1〜e3b のゲート全体を回さなかった（それらのプールには攻撃できるクリーチャーがなく、smoke は通っていた）。Windows の MSVC のビルドとテストも後回しにした。Task 9 で両方を回した。
- 計画の Interfaces の項に書いていないが作ったインターフェース（理由つき）：
  - `VisibleObject.token: bool`（Task 3）：座席の見え方がトークンかどうかを示す。照合の要約（決めたことの 15）と見え方の監査が読む。
  - `GameObject::deathtouched()` を `pub` にした（Task 4）：mettle-parity と mettle-core の外のテストが、接死の印（CR 704.5h）を読み取り専用で確かめる。
  - `target_ok`、`legal_targets`、`slot_ok`、`usable_modes` が `source: DefId` を取る（Task 1）：保護（CR 702.16）の判定を対象にも使うため。保護の判定は `protected_from` の 1 つだけ（二重の実装をしない）。
  - `Combat::blocking_creatures()` と `Game::strikes_first()` を `pub` にした（Task 8、R6 と R8）：KD-7 の判定が使う、照合だけの診断（`Divergence.new_unpaired_first_strikers`）の元。どちらも読み取り専用。
  - `KD_5`、`KD_6`、`KD_7`（Task 8）、`KD_8`（Task 9）を mettle-parity の known.rs で `pub` にした：mettle-parity のテストが判定を直接呼んで、近い形の負の例を固定する。
- WSL の `cargo test --workspace`：696 件が通り、失敗 0、無視 4。Windows（MSVC）も同じ 696 件、失敗 0、無視 4。
