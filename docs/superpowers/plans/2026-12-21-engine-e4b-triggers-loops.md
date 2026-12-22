---
type: plan
status: complete
tags: [engine, fork]
updated: 2026-12-22
---

# エンジンのコアの作り直し E4b「誘発とループ」 実装計画

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `mettle-core` に誘発型能力とループ（CR 732）を入れる。入れるものは次のとおり。
- 誘発型能力の定義と、出来事の種類ごとの索引
- 誘発の検出（戦場を離れるときの振り返りを含む）と、待っている誘発
- APNAP の順でスタックに置くこと、誘発の順の判断、if 節（CR 603.4）
- 遅延誘発、誘発するマナ能力、護法、累加アップキープ、増員、「このターンに使っていない」
- ループの検出とショートカット。一時的な KD-8 を消す

その前に、E4a で遅くなった照合を速くする（Task 1）。E4a の 89 枚に、合成の IR カード 17 枚と照合だけのカード 1 枚を加えた 107 枚のデッキで、古いエンジンと判断ごとに一致させる。

**Architecture:**
- **誘発型能力は `FaceDef.triggered` に `TriggeredDef` として持つ。** キーワードから作る誘発（護法、累加アップキープ）も同じ形にする。番号は古いエンジンと同じく、印刷の能力の後に振る（決めたことの 4）。
- **誘発は `Game::log` の中で検出する**（古いエンジンと同じ）。`GameCards` が出来事の種類ごとの印を持つ。試合のカードに関係する誘発がない出来事では何もしない（設計 §5.4、§5.6）。
- **待っている誘発と遅延誘発は、状態の部品 `Triggers` が持つ。** 優先権を与える前、状態起因処理の後にスタックに置く（CR 117.5、603.3b）。
- **スタックに置く手順は、唱える流れの段階を使い回す。** 誘発は対象だけを選び、コストの段階は飛ばす。
- **ループの追跡は手続きの部品 `Procedure` が持つ。** ループの鍵は、状態から増えうる量などを除いたハッシュ（設計 §5.2）。古いエンジンの検出と同じ同値関係にする。
- **照合は古いエンジンの順を写す**（設計 §4.2 の B1）。

**Tech Stack:** Rust 1.99.1 のワークスペース。mettle-core の依存は変えない（serde、smallvec、thiserror、rand_chacha 0.10、rand_core 0.10、mettle-types、mettle-cards）。mettle-parity の依存も変えない。

**Spec:** `docs/superpowers/specs/2026-12-09-engine-core-design.md` の §5.10 の 4 の2つ目の部分。次の節に従う。
- §5.2 の部品の表（誘発、手続きのループの追跡）と、ループの鍵の作り方
- §5.4 の誘発の索引とループ
- §5.6 のキャッシュ（索引の置き場所）
- §6、§7

関係する計画は次のとおり。
- E4a の計画 `docs/superpowers/plans/2026-12-16-engine-e4a-creatures-combat.md`：決めたことの 1（E4 の分け方）、K1〜K11 は引き続き有効。
- E3b（J1〜J13）、E3a（H1〜H16）、E2（G1〜G12）の計画。

E4b に回った課題は `docs/12 Open Questions.md` の Q55（「E4b (triggers and loops)」の項目）と Q54 にある。

## Global Constraints

- ADR-0004：判断の状態機械。
  - エンジンは合法な選択肢だけを出し、CR がプレイヤーに与える選択を黙って自動で決めない。断る選択肢は 0 番（設計 §3、§5.5）。
  - 選択肢が1つの判断は、古いエンジンと同じにする。たとえば次のとおり。
    - 待っている誘発が1つだけのプレイヤーには順を聞かない。2つ以上なら、同じ誘発どうしでも聞く（L4）。
    - 誘発の対象は、候補が1つでも聞く（L5）。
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
- 公開する API は、この計画の Interfaces に `pub` と書いたものと、E1〜E4a のものだけ（設計 §5.8）。
  - 状態の部品の項目は非公開にし、部品の外からは部品の `pub(crate)` の関数でしか変えない（設計 §5.2）。
  - 状態のハッシュは derive で取る。
- 実行中に文字列を比べない。誘発の種類、フィルター、カードの名前の順は `lower` と `GameCards` で求めた値にする（設計 §5.3）。
- 二重の実装をしない（設計 §6 の 5）。
  - フィルターの判定は E2 からある1つの関数（`Game::matches`）を使う。誘発のフィルターも、戦場を離れたオブジェクトの判定も、これを通す。
  - 誘発の対象の選択は、唱える流れの `Targets` の段階を使う。
  - 「払わなければ」の支払いは、E3a からある `Eff::Unless` の手順を使う。
- カードの書き方（IR、`cards/defs` の YAML、シナリオの形）は変えない。
  - mettle-core のテストと mettle-parity は合成のカードだけを使う。
  - WotC、Scryfall、MTGJSON の内容はコミットしない。
- 古いエンジンの振る舞いのうち、CR に反し、照合で見えるものはまねない。
  - `crates/mettle-parity/src/known.rs` に、CR の根拠と再現するテストとともに載せる（設計 §5.9）。
  - E4b のカードで見えると分かっているものは KD-9 の1つ（決めたことの 19）。ほかにゲートで見つかったら、Task 10 の手順で足す。
  - 照合で見えない違いは、決めたことの 19 に書き、Q54 か Q55 に、それが見えるようになる計画とともに記録する（Task 10）。
- Accepted の ADR と矛盾させない。
  - vault の文書は frontmatter（`type`、`status`、`tags`、`updated`）と `[[リンク]]` を守る。
  - 見つけたことは `docs/12 Open Questions.md` に書く。
- 速さ：E4b の終わりで、e2 の遅い設定（`p3-x100-land400-pass300-keep700-concede0-random`、`--threads 1`）が、同じ機械で測った E3b の終わりの木（64ea875）より 10% を超えて遅くならないこと（Task 10）。
- ブランチ `feat/engine-e4b` を `main` から切り、タスクごとにコミットする。
  - push と PR は、ユーザーが頼んだときだけ行う。
  - コミットメッセージの最後に `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` を付ける。

## Review Focus

- **誘発をスタックに置いている途中の投了。** 投了するのは、順を聞かれている人、対象を選んでいる誘発のコントローラー、まだ番が来ていない人のいずれか。
  - 期待：
    - 投了した人の待っている誘発とスタックの能力はなくなる（CR 800.4a）。
    - ほかの人の誘発は同じ APNAP の順で続く。
    - 優先権の前に状態起因処理を行う（CR 117.5）。
  - テスト：Task 4 の `a_concession_during_ordering_drops_only_that_players_triggers`、`a_concession_while_choosing_a_triggers_target_removes_it`。
- **同時に死ぬクリーチャーと、自分の死亡誘発。**
  - 期待：
    - Test Mourner は、同時に死んだほかのクリーチャーの分だけ誘発し、自分の死では誘発しない（CR 603.10a）。
    - Test Martyr の誘発は、死んだときのコントローラーのものになる（CR 603.3a）。
  - テスト：Task 3 の `mourner_dying_with_a_bear_still_triggers`、`martyr_triggers_for_its_controller_on_another_turn`。
- **支払いの途中の誘発するマナ能力。**
  - 期待：
    - Test Elf を支払いの計画で使うと、Test Bonder がその場で {G} を足す。
    - 足したマナは支払いに使われずにプールに残り、ステップの終わりに消える（CR 605.4a、500.5）。
  - テスト：Task 6 の `bonder_triggers_during_a_payment_plan`。
- **解決するときの if 節と対象。**
  - 期待：
    - Test Tactician の条件が解決のときに偽なら、何もせずにスタックから除かれる（CR 603.4）。
    - Test Breaker の対象が消えていれば解決しない（CR 608.2b）。
    - 対象がもともとなければ、スタックに置かない（CR 603.3d）。
  - テスト：Task 4 の `tactician_checks_its_condition_again`、`a_trigger_whose_target_left_does_not_resolve`、`a_trigger_with_no_legal_target_is_removed`。
- **必須のループの途中の短縮と投了。**
  - 期待：
    - 誰かが短くすれば、その回数分の増減を一度に適用して試合が続く（CR 732.2b、732.5）。
    - 聞かれている人が投了したら、ショートカットはなくなり、優先権を求め直す（L13、古いエンジンと同じ）。
  - テスト：Task 8 の `a_responder_can_shorten_a_mandatory_loop`、`a_concession_while_asked_abandons_the_shortcut`。

---

## 決めたこと（設計がこの段階について決めていないこと）

1. **E4b の範囲。**
   - 入れるもの：
     - 誘発の定義、索引、検出、待っている誘発、スタックに置くこと、解決、if 節
     - 遅延誘発、誘発するマナ能力、護法、累加アップキープ、増員
     - フィルターの「これ」と「その他の」（誘発のフィルターとオブジェクトの集合だけ。決めたことの 10）
     - 条件「このターンに使っていない」、ループ（CR 732）
     - Q55 の E4b の項目のうち、決めたことの 20 で入れるとしたもの
   - 入れないもの（E4b で入れないもの、の節）：誘発の種類のうち、E4b のカードが使わないもの（決めたことの 4）、ほかの計画の機能が要るカード（決めたことの 2）。
   - `lower` の拒否の理由は、E4 が終わるまで `(plan E4)` のままにする（E4a の決めたことの 1）。
2. **E4b のカードは 107 枚。** 新しいプールの DefId は次の順に 0〜106。
   - 0〜88：E4a の 89 枚（同じ順）。
   - 89〜105：`tests/fixtures/synthetic-ir-cards.yaml` の次の 17 枚を、ファイルの順に。
     - Test Watcher、Test Leech、Test Herald、Test Breaker、Test Martyr、Test Mourner、Test Tactician、Test Archer Lord、Test Pact
     - Test Drain、Test Bonder、Test Hoarder、Test Muster、Test Warden、Test Mirror、Test Bond、Test Blood
   - 106：照合だけのカード Parity Bloom。新しいファイル `crates/mettle-parity/cards/bloom.yaml` に置く（E3a の Parity Doomsday と同じ扱い）。条件「このターンに使っていない」を使う合成カードがないため（決めたことの 17）。
     - 形は `cards/defs/carpet-of-flowers.yaml` の能力に合わせる：あなたのメイン・フェイズの開始時に、if 節「このターンに使っていない」、効果は「{G} を加えてもよい」。コストは {1}{G} のエンチャント。
   - 107 以降：トークンの定義。新しいプールでは Treasure、Clue、Beast Token、Zombie Army Token の順。Zombie Army Token は Test Muster の増員のトークン（L10）で、名前は E4a の決めたことの 7 の決まりで作る。
   - 古いエンジンのプールは、トークンの定義を作るカードの直後に置く（E4a の K8）。増員のトークンも同じ（kiln `card.rs:1100`）。照合は `old_ids` で対応を取る（Task 9）。
   - E4b に入れないカード：
     - Test Sentinel：能力の発生源の最後の情報（決めたことの 11）と、各ターンの最初の呪文の数え方が要る。発生源の最後の情報を入れる計画（E4d か E4e）に回す。
     - Test Scepter、Test Orb、Test Mimic、Test Echo Mage、Test Usurper：E4c か E4d の機能も要る。
   - E4a までの組（`e3`、`e3b`、`e4a` など）は今のカードのまま変えない。
3. **照合を先に速くする（Task 1）。**
   - E4a の終わりで、e2 の遅い設定は E3b の終わりの木より 8.5% 遅い（112.5 秒と 111.2 秒に対し 103.3 秒と 102.9 秒）。予算の 10% まで、残りは 1.5% しかない。
   - 疑わしい所は次の4つ。
     - `tokens_off_battlefield`（`procs/sba.rs`）：状態起因処理の確認ごとに、オブジェクトのアリーナ全体を走査する。
     - `legend_groups`：1回の確認で2回求める。
     - `legend_groups` の鍵：`(PlayerId, &str)` で、名前の文字列を比べる。
     - 照合の要約：要約ごとに座席 0 のビューを作り、パーマネントごとに確保をする（E4a の Task 8）。
   - Task 1 はまず測り、大きい所から直す。目標は、同じ機械で E3b の終わりの木から 3% 以内。判断と要約の中身は変えない。
4. **誘発型能力の定義。**
   - `FaceDef.triggered: Vec<TriggeredDef>`。`TriggeredDef` は次のものを持つ。
     - 番号 `slot`
     - 誘発の条件 `when: TriggerWhen`
     - if 節 `cond: Option<Cond>`
     - 対象 `targets: Vec<TargetSpec>`
     - 効果 `effect: Eff`
     - `resolves_anyway`
   - `TriggerWhen` は、E4b のカードが使う種類だけを持つ。L2 の表の意味で次のとおり。
     - `Enters(Filter)`、`Dies(Filter)`
     - `Cast { by: Rel, spell: Filter }`
     - `Draws { by: Rel, except_first_in_draw_step: bool }`
     - `GainsLife(Rel)`、`LosesLife(Rel)`
     - `TapsForMana { by: Rel, what: Filter }`
     - `BeginningOf { step: StepName, whose: Rel }`
     - `BecomesTarget { by: Rel, what: Filter }`
   - `lower` は次のものを `(plan E4)` で拒否する。
     - ほかの種類：戦場を離れる、捨てる、攻撃する、タップ状態になる、探す、戦闘ダメージを与える、起動する、`AnyOf`
     - 唱えたときの「この呪文」（ストーム）、`first_each_turn` と `second_each_turn`
     - 引いたときの `second_each_turn`
     - モードを持つ誘発
     - 誘発の効果の中の X（CR 107.3m。L5）
     - 対象を持つ遅延誘発
   - 番号：
     - 印刷の誘発型能力は `AbilitySlot::Printed(i)`。i は印刷の能力の何番目か（キーワードも数える。E3a からの決まり）。
     - キーワードから作る誘発は `AbilitySlot::Keyword(n)`。n は古いエンジンが振る番号で、印刷の能力の数に、作った順の番号を足したもの（L1）。
     - `AbilitySlot::number()` は、表示と要約に出す「能力 n」の n（古い番号 + 1）を返す。
   - キーワードから作る誘発のうち、護法は Task 6、累加アップキープは Task 7 で作る。
5. **出来事の種類ごとの索引**（設計 §5.4、§5.6）。
   - `TriggerKinds` は `TriggerWhen` の種類ごとに1ビットを持つ。
   - `CardDef::trigger_kinds()` は、その定義が持つ誘発の種類（キーワードから作るものを含む）。
   - `GameCards::trigger_kinds()` は、試合のカードの和（トークンを含む）。それに、遅延誘発を作る効果の `when` の種類も足す。
   - 出来事ごとに、その種類のビットが試合のカードになければ、検出は何もしない。e1〜e4a のカードでは、どの出来事でも何もしない。
   - あれば、戦場を戦場の順に走査し、その種類の誘発を持つ定義のオブジェクトだけを調べる。
   - オブジェクトごとの索引を変更に合わせて更新するのは E5 にする。
6. **誘発は `Game::log` の中で検出する**（L2）。
   - 手順：出来事を受けたら、まず誘発を調べて `Triggered` を記録する。そのあと、その出来事を記録する。
   - イベントの記録がオフ（フォーク、ハーネスの既定）でも検出は行う。出来事の値は呼び出し元が作るので、作り方は変わらない。
   - 戦場を離れる移動：`move_object` は、外す前のオブジェクトから `Known` を取り、出来事と一緒に検出に渡す（`Game::log_left`）。設計 §5.4 の「最後の情報」の場所（`zone_move.rs` の `(E4: last-known information goes here.)`）。
   - 同時に戦場を離れる組（L3）：状態起因処理、「すべてを破壊する」、「すべてを生け贄にする」の3か所だけで、`begin_leaving` と `end_leaving` を古いエンジンと同じく使う。
     - 組の `Known` は `Runtime` の作業領域に置く。判断をまたがないのでハッシュしない。
   - 調べる順（L2 の表と L3）：
     1. 戦場のパーマネントの順に、各パーマネントの誘発型能力を番号の順に。
     2. 離れたオブジェクト自身、組のすでに離れたものの順に（振り返り）。
     3. 遅延誘発を作られた順に（Task 5）。
   - 同じ種類の誘発が1つの手順の中で複数見つかるとき、待っている誘発の順は出来事を記録した順で決まる。
     - 例：戦闘ダメージの `LifeLost` と、絆魂の `LifeGained`。
     - E1〜E4a は出来事の並びを照合しなかったので、記録の順が古いエンジンと違う所が残っているかもしれない。
     - Task 3 では、誘発しうる出来事を記録する所を、古いエンジンの対応する所（L2 の出どころ）と1つずつ比べる。対象は戦闘ダメージ、絆魂、破壊、生け贄、トークン、引く、ライフの支払い。
     - 違えば古いエンジンに合わせる。CR 603.3b では順をプレイヤーが選ぶので、待つ順はエンジンが決めてよい。
   - 離れたオブジェクトのフィルター：印刷の定義と `Known` のコントローラーで判定する。古いエンジンの `def_matches` が見る項目（タイプ、サブタイプ、特殊タイプ、色、コントローラー、トークン）と、「これ」「その他の」だけを許す。ほかの項目を持つ死亡誘発のフィルターは `lower` が拒否する。
7. **待っている誘発と遅延誘発は `Triggers` が持つ**（設計 §5.2）。
   - 状態に入るのでハッシュする。
   - 待っている誘発は、検出の順の並び。
   - 投了した人がコントロールする待っている誘発と遅延誘発は、`remove_from_game` で消す（CR 800.4a）。
8. **スタックに置く手順**（L4、L5）。
   - `priority(false)` は、`Priority { checked: true }`、`PutTriggers`、`Sba` の順に積む。動く順は、状態起因処理、誘発、優先権。
   - APNAP の回し方と、誘発の順の判断（`OrderTriggers`）は古いエンジンのとおり。
   - 1巡で誘発を1つ以上置いたら、`PutTriggers` は新しい `PutTriggers` と `Sba` を積む。もう一度、状態起因処理を行ってから次の巡を始める（CR 603.3b、117.5）。
     - 古いエンジンは巡の間に状態起因処理をせず、置いている途中に誘発したものを今の巡に入れる。
     - E4b のカードでは、置いている途中に誘発するものはない。置くときに出る出来事は `BecameTarget` だけで、誘発の対象になりうる戦場のオブジェクトに護法を持つものはない。
     - なので、この違いは照合で見えない（決めたことの 19）。
   - 置けない誘発は `TriggerRemoved` を記録して置かない（CR 603.3d）。判定は古いエンジンのとおり（L5）。
   - 置いた誘発は、唱える流れの `Targets` の段階で対象を選ぶ。そのあと `Done` に進み、コスト、X、記号、支払いの段階は通らない（CR 603.3d。誘発にはコストがない）。
9. **if 節**（CR 603.4。L6）。
   - 誘発するときに、その出来事の情報で条件を調べる。偽なら誘発しない。
   - 解決するとき、対象を確かめた後にもう一度調べる。偽なら何もせずにスタックから除く。
   - イベント：
     - 古いエンジンは、この場合も `Resolved` を記録する。
     - mettle-core は `TriggerRemoved` を記録する（CR 603.4 は「スタックから除かれ、何もしない」）。
     - イベントの並びは照合で比べないので、乗り換えのイベントの対応（Q54 (b)）に記録する。
10. **「これ」と「その他の」**（Q55、E3b の決めたことの 13）。
    - `Filter` は `this: bool` と `other: bool` を持つ。
    - `Game::matches` は、文脈の発生源について次のように判定する。
      - `this`：発生源だけに合う。
      - `other`：発生源を除く。
      - 誘発のフィルターとオブジェクトの集合（`ObjSet::All`）では、古いエンジンもこの意味。
    - 対象のフィルターでは、`lower` が `this` と `other` を拒否したままにする（E4e）。
      - 古いエンジンは対象のフィルターで発生源を渡さない。そのため `other` は何も除かず、`this` は何にも合わない（kiln `targets.rs:36`、`210`）。
      - E4b のカードに、対象のフィルターでこれらを使うものはない。
11. **誘発の発生源の最後の情報**（L7）。
    - 古いエンジンは、死亡誘発以外の誘発の発生源が離れたとき、その最後の情報を持たない。たとえば `PowerOf(This)` は 0 になる。
    - E4a は戦闘ダメージの発生源で同じものを写した（Q55 の E4d の項目）。E4b も写す。
    - E4b のカードで、解決するときに離れた発生源を読む誘発は Test Sentinel だけで、E4b に入れない（決めたことの 2）。
    - 死亡誘発の情報（死んだオブジェクトの `Known`）は `TriggerInfo.lki` に持ち、効果の `known` が使う。
12. **遅延誘発**（CR 603.7。L8）。
    - `Eff::Delayed { when, effect }` を解決すると、作った効果の文脈（対象、X、最後の情報）を写した `DelayedTrigger` を `Triggers` に足す。
    - 調べる順の最後に調べる（決めたことの 6）。最初に合った出来事で誘発し、なくなる（CR 603.7b）。
    - コントローラーと発生源は、作った能力のもの（CR 603.7d、603.7e）。対象もモードも選ばない。
    - 古いエンジンは、誘発型能力も護法もないプールでは遅延誘発を調べない（L8 の門）。mettle-core は、遅延誘発を作る効果を `GameCards::trigger_kinds()` に足すので、いつも調べる。E4b のプールでは違いは出ない（決めたことの 19）。
13. **誘発するマナ能力**（CR 605.1b。L9）。
    - 古いエンジンのとおり、一番上の条件がタップしてマナを出すことである誘発を、マナ能力として扱う。待たせずに、その場で効果のタスクを積んで解決する（CR 605.4a）。
    - `TappedForMana` は、{T} を含むコストのマナ能力がマナを足す手順で記録する。支払いの計画と手動の支払いも同じ道を通る（kiln `mana.rs:700-714`、`cast.rs:1483`）。
14. **護法**（CR 702.21a。L10）。
    - キーワードから、古いエンジンと同じ誘発を作る：
      - 条件 `BecomesTarget { by: Opponent, what: this }`
      - 効果 `Unless { payer: Triggering, cost, effect: Counter(Triggering) }`
    - `BecameTarget` は、呪文を唱える、能力を起動する、誘発をスタックに置く、のそれぞれの `Done` で記録する。対象の戦場のオブジェクトごとに1つ。プレイヤーとスタックのものは記録しない。
    - 「その呪文か能力を打ち消す」は、誘発した出来事が能力ならその能力を、呪文ならその呪文をスタックから除く（CR 701.6a）。
15. **累加アップキープ**（CR 702.24a。L10）。
    - キーワードから誘発を作る。
      - 効果は古いエンジンと同じ：年齢カウンターを置き、[コスト] を年齢カウンターの数だけ払わなければ生け贄にする。
      - 古いエンジンにない if 節「このパーマネントが戦場にあるなら」を付ける（CR 702.24a）。
    - この違いが見えるのは、誘発がスタックにある間にそのパーマネントが離れたときだけ。E4b のプールにはエンチャントを瞬速で取り除くカードがないので、照合で見えない（決めたことの 19）。
16. **増員**（CR 701.47a。L10）。
    - 古いエンジンのとおりにする。
      - 軍団がなければ 0/0 黒の [サブタイプ] 軍団のトークンを作り、+1/+1 カウンターを N 個置く。
      - 軍団が2体以上なら、どれに置くかを聞く（`Purpose::PutCounters`、表示 `Put counters on {who}`）。
    - E4b のカードでは軍団は1体を超えないが、選ぶ判断は CR が与える選択なので作る。
17. **条件「このターンに使っていない」**（L9）。
    - `Cond::UnusedThisTurn` は、このターンの能力の記録（E3b の一度だけの記録 `TurnState::activated_this_turn`）に、その発生源と番号がないこと。
    - 記録するのは、その条件を持つ誘発型能力が実際にマナを足したときだけ（古いエンジンのとおり）。
    - 照合では Parity Bloom で確かめる（決めたことの 2）。
18. **ループ（CR 732）は古いエンジンの手順のとおりにする**（L13。設計 §5.4）。
    - 追跡（`LoopTracker`）は `Procedure` に置く。状態に入るのでハッシュするが、ループの鍵からは除く（設計 §5.2）。
    - ループの鍵は、状態のハッシュから次のものを除いたもの（設計 §5.2）。
      - 増えうる量：ライフ、マナ・プール、カウンターの個数（どのオブジェクトにどの種類があるかは残す）
      - タイムスタンプ、ID の世代（`mettle_types::hash_ids_by_slot`）、判断の ID、ループの追跡
    - この同値関係は、古いエンジンの `loop_hash` と同じでなければならない。CR 732 は検出の方法を決めておらず、古いエンジンの選び方が照合の基準になる。
      - ゲートで、片方だけがループを見つけるずれが出たとする。そのときは2つの鍵が見るものを比べ、mettle-core の除き方を古いエンジンに合わせる。
      - 合わせたものは Execution notes に書く。
    - 鍵はアリーナを複製せずに求める（部品ごとに書き出す）。Task 8 と Task 10 で、遅い設定の時間を測る。
    - 誰かが決めた数（`choices`）は `Game::apply` で数える（L13）。
    - 終わらない必須のループを全員が受け入れたら、引き分け `GameResult::Draw { reason: DrawReason::Loop, .. }`（CR 104.4b、732.4）。
    - 聞かれている人が投了したら、`ask_again` は `Task::Shortcut` を捨てる（古いエンジンのとおり。L13）。
    - KD-8 は消す（Task 9）。
19. **照合で見える、見えない、古いエンジンの CR からのずれ。**
    - 照合で見えるもの：**KD-9**（L14 の (20)）。
      - Test Drain が X を持つ呪文（Test Fireball）を打ち消すと、遅延誘発が加えるマナを、古いエンジンは X を 0 として求める。印刷のマナ総量を読むため（kiln `effects.rs:2180-2183`）。
      - CR 202.3e では、スタックにある呪文のマナ総量は選んだ X を含む。打ち消した呪文の最後の情報（CR 608.2h）はスタックにあったときのものなので、X を含む。
      - mettle-core は `Known` に、そのときのマナ総量を持たせる（Task 5）。
      - 違いは、遅延誘発が解決した直後の要約のマナ・プールに出る。Task 9 で KD-9 として載せる。
    - ほかにゲートで見つかったものは、Task 10 の手順で決めたことに書き足してから known.rs に載せる。KD の番号は 9 の次から振り、消した KD-8 の番号は使い直さない。
    - 照合で見えないものは、次のとおり扱う。Task 10 で Q54 か Q55 に、見えるようになる計画とともに記録する。番号は L 節の末尾の一覧（L14）。
      - CR どおりにするもの：
        - (1) 遅延誘発の門（決めたことの 12）
        - (5) 巡の間の状態起因処理（決めたことの 8）
        - (9b) 累加アップキープの if 節（決めたことの 15）
        - (18) 置いている途中の投了の後の状態起因処理（決めたことの 8 の積み方で、いつも状態起因処理を通る）
      - 写すもの：
        - (2) 同時に戦場に出るものを1つずつ扱う（E4c の移動の流れ）
        - (3) 振り返りの組が3か所だけで、印刷の能力しか見ない（E4d の層）
        - (4) オーナーがゲームを離れても戦場を離れる誘発を出さない（E4e）
        - (6) 発生源の最後の情報がない（決めたことの 11）
        - (7) 死亡誘発の効果が移った先のカードを見つけない
        - (11) 誘発するマナ能力の分け方と出来事の記録の仕方（決めたことの 13）
      - 入れないもの（`lower` が拒否する）：
        - (8) 誘発の X
        - (9a) 唱えたときの「この呪文」の if 節
        - (10) モードを持つ誘発
        - (13) 攻撃の誘発
        - (14) 攻撃している状態で出るトークン
        - (15) 遅延誘発の対象
        - (16) 0 個の対象の判断
        - (17) 対象の変更での護法
20. **Q55 の E4b の項目の扱い。**
    - ループと KD-8：Task 8、Task 9。
    - 「これ」と「その他の」：決めたことの 10。対象のフィルターは E4e。
    - スタックの能力を対象にすること：E4e（Stifle のような実在のカードと一緒に）。E4b のカードに使うものはない。
    - 「このターンに使っていない」：Task 5。
    - パーマネントのキッカー：E4e。古いエンジンはパーマネントが戦場に出るとキッカーの印を失う（CR 702.33d に反する。kiln `engine.rs:975-977`）ので、キッカーを読む戦場に出たときの誘発を持つカードが来たら KD にする。
    - 32 番以上の対象の番号（CF3）：Task 2 で1行の拒否を入れる（誘発も対象の番号を持つため）。
    - `DOOMSDAY` と `TAINTED_PACT` の番号：待機と Sylvan Library の手続きを足す計画（E4e）。
    - `cost_ctx` の `AbilityRef`：E4b のコストに能力ごとの記憶を読むものはないので、そのまま。
    - KD-6 の形 A と B を締める：Task 9。
    - KD-6 (ii) の `extra <= shown` を正確な数にすること：しない。攻撃クリーチャーが去る前に宣言したブロックの数が要約にも出来事にもないため。Q55 から消し、Execution notes に理由を書く。
    - `tests/known.rs` を分けること：Task 9（KD-8 を消すとき）。
    - `assert_e3_of`、`assert_e3b_of`、`assert_e4a_of` と smoke のテストを1つの補助にすること：Task 10。
    - 保護か呪禁のクリーチャーに能力を向ける単体テスト：Task 6。
    - known.rs の説明文の手直し（E3b の最終レビュー）：Task 9。
21. **ハッシュの版を 6 にする。**
    - Task 3（`Triggers` が中身を持つ）で `STATE_HASH_VERSION` を 6 に上げ、固定の値を書き直す。
    - 後のタスクは、同じ版のまま値を書き直す。
22. **照合が記録するもの。**
    - スタックの要約 `StackSummary` に、その項目が誘発型能力かどうか（`triggered: bool`）を足す。`ability` は今のまま、能力の番号。
    - 新しい判断（`OrderTriggers`、`ProposeShortcut`、`RespondShortcut`）を写しで比べる。
    - 待っている誘発は要約に出さない（古いエンジンのビューにも出ない）。

## 古いエンジンの振る舞い（写すもの）

行番号は `crates/kiln-engine/src` のもの。略号は次のとおり：「Tr」`triggers.rs`、「En」`engine.rs`、「E」`effects.rs`、「Cd」`card.rs`、「Cs」`cast.rs`、「M」`mana.rs`、「V」`view.rs`、「Lp」`loops.rs`、「Sp」`support.rs`。G1〜G12、H1〜H16、J1〜J13、K1〜K11 は変わらない。

**L1. 誘発型能力の番号**（Tr:147-187、Cd:386-524）
- 古いエンジンは誘発型能力を `(DefId, 能力の番号 u8)` で指す。番号は `CardDef::abilities` の位置。
- キーワードから作る誘発は、`CardDef::new` が印刷の能力の後に足す。順はストーム（Cd:398-400）、累加アップキープ（Cd:402-411）、護法（Cd:429-436）。
  - たとえば Test Warden の印刷の能力は「護法 {2}」の1つ（番号 0）なので、作った誘発は番号 1。
- 表示とイベントの説明は「番号 + 1」を出す。
- 照合のプールでは、`has_triggers` が `Ability::Triggered` か護法を持つ定義があるときだけ真（Cd:1354-1359）。これが偽なら、検出も、スタックに置くことも、遅延誘発も動かない（L8 の門）。

**L2. 検出**（En:821-830、Tr:190-309）
- `log(e)` の中で、`has_triggers` なら `match_triggers(&e)` を呼んでから `e` を記録する。だから `Triggered` は、それを起こした出来事より前に記録される。
- `match_triggers` は合ったものを `found` に集める。調べる順は決めたことの 6 のとおり：
  1. 戦場（Tr:193-211）
  2. 振り返り（Tr:212-249）
  3. 唱えた呪文自身（Tr:250-271。E4b は拒否する）
  4. 遅延誘発（Tr:272-291）
- それぞれに `trigger_hit` を調べ（Tr:341-588）、戦場と振り返りでは if 節も調べる（L6）。`you` は発生源の今のコントローラー（振り返りでは最後のコントローラー）。
- `found` の順に `Triggered { source, def, ability, controller }` を記録し、誘発するマナ能力（L9）でなければ待っている誘発の末尾に足す。
- E4b が使う種類（Tr:341-588）：

| 条件 | 出来事 | 合うとき | 誘発した情報 |
| --- | --- | --- | --- |
| `Enters(f)` | `ZoneChange { to: Battlefield }` か `TokenCreated` | `f.this` なら新しいオブジェクトが発生源。そうでなければ `matches_filter(new, f, you, Some(source))` | object = 新しいもの、player = そのコントローラー |
| `Dies(f)` | `ZoneChange { from: Battlefield, to: Graveyard }`（CR 700.4） | `f.this` なら古い ID が発生源。そうでなければ `(!f.other \|\| old != source) && def_matches(..)` | object = 古い ID、player = 最後のコントローラー、`lki`（定義、オーナー、コントローラー、P/T） |
| `Cast { by, spell }` | `SpellCast { player, object }` | `player_rel(by, you, player)` と `matches_filter(object, spell, you, Some(source))` | object = 呪文、player = 唱えた人 |
| `Draws { by, except_first_in_draw_step }` | `Drew { player, object, first_in_draw_step }` | `player_rel`、`except_first_in_draw_step` なら `!first_in_draw_step` | object、player |
| `GainsLife(by)`、`LosesLife(by)` | `LifeGained`、`LifeLost { player, amount }` | `player_rel` | player、amount |
| `TapsForMana { by, what }` | `TappedForMana { player, source, produced }` | `player_rel` と `matches_filter(source, what, ..)` | object = タップしたもの、player、mana = produced |
| `BeginningOf { step, whose }` | `StepBegan { step }` | `step_is(step, now)`（`Main` はどちらのメインにも合う。Tr:132-143）と `player_rel(whose, you, active)` | player = アクティブ・プレイヤー |
| `BecomesTarget { by, what }` | `BecameTarget { target, source, ability, controller }` | `player_rel(by, you, controller)` と、`target` が「これ」かフィルターに合う | object = 対象にした項目の発生源、player = そのコントローラー、ability = 対象にした能力（呪文なら None） |

- 出来事の出どころ：
  - 移動：`ZoneChange` は移動の後に記録する。トークンは1つずつ作り、それぞれ `TokenCreated` を記録する。
  - 引く：`Drew` は `first_in_draw_step` を持つ。ドロー・ステップの最初のドロー（ターン起因処理のもの）で真になる（En:1056-1079）。
  - ライフ：0 点の増減は何も記録しない（En:1083-1102）。ダメージは `Damage` の後に `LifeLost`。
  - ステップ：`StepBegan` はそのステップのターン起因処理の前に記録する（En:1742）。だからドロー・ステップの開始時の誘発は、ドローの後の最初の優先権でスタックに置かれる。
  - 唱える：`SpellCast` は唱える流れの `Done` で記録する（Cs:1117-1136）。そのあと `BecameTarget` を記録するので、唱えたときの誘発が護法より先に並ぶ。

**L3. 戦場を離れるときの振り返り**（Tr:212-249、590-607）
- 組：`begin_leaving(ids)` と `end_leaving()` は次の3か所でだけ使う。
  - 破壊（E:1208-1216）
  - すべてを生け贄にする（E:2869-2894）
  - 状態起因処理（S:216-240：死ぬクリーチャーと伝説のルールをまとめて動かす）
  - すべてを追放、1つずつの移動、ゲームから離れることでは使わない。
- 振り返るのは `ZoneChange { from: Battlefield }` のときだけ。
  - 見る者は、まず出来事の古いオブジェクト、次に組のうち、すでに離れたもの（組の順）。組でまだ戦場にあるものは戦場の側で見る。
  - 見る者ごとに、その定義の**印刷の**誘発型能力のうち、死亡か戦場を離れる条件のものだけを調べる。
  - コントローラーは見る者の最後のコントローラー。
- 離れたオブジェクトのフィルターは `def_matches`（Tr:84-130）で調べる。
  - 見る項目：印刷のタイプ行からのタイプ、サブタイプ、特殊タイプ、印刷の色、最後のコントローラー、トークン。
  - 見ない項目：オーナー、名前、マナ総量など。

**L4. 待っている誘発と APNAP**（Tr:611-674、En:1972-1984）
- `priority(false)` は `Priority { checked: true }`、`StackTriggers`（`has_triggers` のときだけ）、`Sba` の順に積む。
- `stack_triggers_step`：
  1. 待っている誘発から、ゲームにいないコントローラーのものを除く（CR 800.4d）。空なら終わる。
  2. 最初の実行で、順をアクティブ・プレイヤーから始まるゲームにいるプレイヤーの並びにする（`turn_order_from(active)`）。
  3. 巡が終わったら、新しい `StackTriggers` を積んで終わる。状態起因処理はしない。
  4. 今のプレイヤー `p` の待っている誘発を、待っている順に集める（毎回求め直す）。
     - 0 個なら次のプレイヤーへ。
     - 1 個なら判断なしにスタックに置く。
     - 2 個以上なら `OrderTriggers { triggers }` を `p` に聞く（`"603.3b"`）。
- `OrderTriggers`：
  - 選択肢は `p` の待っている誘発を待っている順に並べたもの。断る選択肢はない。同じ誘発が並んでも聞く。
  - 表示は `Put {名前} ability {番号 + 1} on the stack`（V:373-380）。名前は能力の定義の名前。
  - 選んだものを次にスタックに置く。最初に選んだものが一番下になり、最後に解決する。
  - n 個なら、n、n−1、…、2 個の選択肢の判断を順に聞き、最後の1つは聞かずに置く。
- ターンの終わり（En:1897-1924）は待っている誘発を消す。遅延誘発は残す。

**L5. 1つの誘発をスタックに置く**（Tr:678-736、Cs:823-1154）
- 遅延誘発：対象もモードもなく、そのままスタックに置く。イベントは記録しない。
- ふつうの誘発：
  - 置けるかの判定：どの対象の枠も「最大 N 個」か、合法な対象（`legal_targets(&s.what, controller, None, Some(src))`）を持つこと。
  - 置けなければ `TriggerRemoved { source, def, ability }` を記録し、置かない（CR 603.3d）。
  - 置ければ、`StackItem`（`trigger = Some(info)`）を積み、`Cast` のタスクを `Targets` の段階から積む。
- 対象（Cs:1006-1074）：
  - 唱える流れの `Targets` と同じ。候補は `legal_targets(..., controller, Some(source), Some(def))` で、E2 の G の順。
  - 候補が1つでも `ChooseTarget` を聞く（`"601.2c"`）。
- 誘発にはコストがないので、X を宣言しない（CR 107.3m に反する。L14 の (8)）。
- `Done`（Cs:1116）：
  - 対象にした戦場のオブジェクトごとに `BecameTarget` を記録する（Cs:1158-1177）。
  - `SpellCast` も `AbilityActivated` も記録しない。
- 置くこと自体のイベントはない。

**L6. if 節**（Tr:324-337、En:2515-2529）
- 誘発するとき：`intervening_if` が、誘発した情報を入れた文脈で条件を調べる。偽なら `found` に入れない。
- 解決するとき：対象を確かめて `Resolved` を記録し、`FinishAbility` を積んだ後で条件を調べる。偽なら効果を行わずに終わる（項目は `FinishAbility` で消える）。

**L7. 解決**（En:2283-2545）
- 対象：`target_still_legal` で確かめる（CR 608.2b）。
  - `resolves_anyway` でなく、対象があり、すべてが不正なら `DidNotResolve` を記録して `finish_ability`。効果は行わない。
  - そうでなければ `Resolved` を記録し、`FinishAbility` を積む。文脈には合法な対象だけを入れる。
- 文脈に、誘発した情報（オブジェクト、プレイヤー、マナ、能力、量）を入れる。死亡誘発なら `lki` も入れる。
- 遅延誘発：文脈は作った能力の文脈を写したもの。誘発した情報（オブジェクト、プレイヤー、マナ、量）を足す（能力と `lki` は足さない）。
- `finish_ability` は、同じ（オブジェクト、能力）の一番上の項目を除く（CR 608.2n）。
- 発生源の最後の情報はない。`known` は生きているオブジェクトか文脈の `lki` しか見ない（E:2126-2139）。

**L8. 遅延誘発**（E:1966-1973、Tr:272-291）
- `Effect::Delayed { at, effect }` は、`DelayedTrigger { trigger: at, path, ctx: 文脈の写し }` を `delayed` の末尾に足す。
- 検出の4番目に、`delayed` の順に `trigger_hit(&d.trigger, d.ctx.source, d.ctx.controller, e)` を調べる。合ったらその記録を除く（1回だけ）。
- コントローラーは `d.ctx.controller`、発生源は `d.ctx.source`、能力は作った能力。
- ゲームを離れた人がコントロールする遅延誘発は消える（En:1221）。
- 門：`has_triggers` が偽のプールでは調べない（Cd:1354-1359、En:824、1977）。

**L9. 誘発するマナ能力と「このターンに使っていない」**（Tr:299-321、E:3489-3534、M:660-714）
- 遅延誘発でなく、一番上の条件が `TapsForMana` の誘発は、待たせずに `Task::Effect` を積む。`Triggered` は記録する。1つの出来事から複数なら `found` の順に積むので、逆の順に解決する。
- `TappedForMana { player, source, produced }` は `mana_added` で記録する。
  - 条件は `ctx.tapped_for_mana`（マナ能力のコストに {T} がある。M:688）かつ `has_triggers`。
  - 足したマナが空でも記録し、マナを足す効果の節ごとに1つ。
- マナ能力の起動は、優先権の行動、支払いの計画（`execute_plan`、M:700-714）、手動の支払い（Cs:1483）のどれでも `activate_mana` を通る。だから支払いの途中にも誘発し、足したマナはプールに残る。
- 「誘発したマナの種類」（E:1446-1461）は `ctx.triggering_mana` から読む。
- 「このターンに使っていない」：
  - `!activated_this_turn.contains(&(ctx.source, ctx.ability.ability))` で調べる（E:2343-2345）。
  - `mana_added` が、マナを足した能力がこの条件を持つ誘発型能力なら、その組を記録する（E:3495-3504）。
  - 記録はターンの始めに消える。

**L10. 護法、累加アップキープ、増員**（Cd:1108-1210、E:1167-1179、1347-1354、3027-3036、3538-3583）
- 護法（Cd:1145-1165）：
  - 次の誘発を作る：`Triggered { trigger: BecomesTarget { by: Opponent, what: this }, condition: None, targets: [], effect: Unless { payer: Triggering, cost, effect: Counter(One(Triggering)) } }`
  - `Unless` は、払う人が払えるときだけ `Optional { kind: PayUnless }` を聞く（`"608.2d"`、表示 `Don't pay` / `Pay`）。払えなければ聞かずに効果を行う。
  - `Counter(One(Triggering))` は、誘発した能力があれば `counter_ability` でその能力を除き、`Countered` を記録する。なければその呪文を打ち消す。
- 累加アップキープ（Cd:1170-1210）：
  - 次の誘発を作る：`Triggered { trigger: BeginningOf { Upkeep, You }, condition: None, targets: [], effect: Seq[PutCounters { Age, 1, This }, Unless { payer: You, cost: ManaRepeated { mana, times: CountersOn(This, Age) }, effect: Sacrifice { You, This } }] }`
  - if 節はない（L14 の (9b)）。
- 増員（E:3553-3583）：
  - コントローラーが軍団を持たなければ `amass_token(subtype)`（Cd:1108-1117：0/0 黒、サブタイプ `[subtype, Army]`）を作る。
  - 1体なら、それに +1/+1 カウンターを N 個置く（`amass_onto`、E:3538-3550）。
  - 2体以上なら `exact_pick(who, CardPurpose::PutCounters, armies, 1, ..)` で選ばせる（表示 `Put counters on {who}`、V:330）。
  - 軍団がそのサブタイプを持たなければ、サブタイプを足す（E4b のカードでは起きない）。

**L11. 投了**（En:1136-1244）
- `remove_from_game(p)`：
  - `p` がオーナーのオブジェクトを出来事なしに外す。
  - `p` がコントロールする待っている誘発、スタックの能力、遅延誘発を消す（En:1219-1221）。
- `concede(p)` の後の繰り返し：
  - 一番上のタスクが `Priority` なら `checked = false` にして動かし直す。
  - 新しい判断の人がゲームにいないか、選択肢が 0 なら、一番上のタスクを捨てる。
  - `StackTriggers` や誘発の `Cast` が一番上のときは、下の `Priority { checked: true }` は直さない（L14 の (18)）。

**L12. 乱数**
- 誘発の検出、順、スタックに置くこと、解決の手順は乱数を使わない。誘発の効果は使うことがある（切り直しなど）。

**L13. ループ**（Lp、En:588-597、1998-2003、V:381-389）
- 定数（Lp:38-45）：
  - `LOOP_MIN_DECISIONS = 16`、`HISTORY = 256`、`MAX_ITERATIONS = 1_000_000_000`
  - `MENU = [10, 100, 1_000, 1_000_000, MAX_ITERATIONS]`
- 増えうる量 `Monotonic`（Lp:47-54、198-205）：各プレイヤーのマナ・プール、ライフ、毒、すべてのカウンター（オブジェクト、種類、数）。
- 鍵 `loop_hash`（Lp:120-196）：状態のうち、次のものを除いてハッシュする。
  - 増えうる量。ただしカウンターは、数が 0 より大きい（オブジェクト、種類）を残す。
  - タイムスタンプ、ID の世代、判断の ID、優先権、イベント、追跡そのもの
  - 入るもの：
    - 乱数を引いた回数
    - タスクのスタック
    - このターンの記録（起動した能力、唱えた呪文の（プレイヤー、定義）を並べて重複を除いたもの、ドロー・ステップで引いたか）
    - 待っている誘発、遅延誘発
- 追跡 `LoopTracker`（Lp:82-92）：`turn`、`step`、`decisions`、`history: Vec<LoopPoint>`、`choices: [u32; 8]`。古いエンジンでは状態のハッシュに入らない。
- 決めた数（En:588-597）：次の両方を満たす判断に答えるたびに、判断した人の `choices` を 1 足す。
  - 優先権のパス（`Priority` の 0 番）でない。
  - 選択肢が2つ以上ある。
  - ショートカットの判断も数える。
- `loop_check(holder)`（Lp:209-277）：`priority(true)` が保持者を決めた後、優先権の行動を作る前に呼ぶ（En:1998-2003）。
  1. （ターン、ステップ）が変わったら、`decisions` を 0 にし、`history` を空にする。
  2. `decisions += 1`。16 未満なら何もしない。
  3. 鍵、増えうる量、`choices` を求める。
  4. 同じ鍵で同じ保持者の一番新しい点を探す。
  5. 新しい点を足す（256 を超えたら一番古いものを除く）。
  6. 見つからなければ何もしない。
  7. 見つかったら、`choices` が変わったプレイヤーを `chose`、増減 `delta` と、繰り返せる回数 `(max, terminal)` を求める。
  8. 種類を決める。
     - `chose` が空なら必須。
     - `chose == [holder]` で、増減が 0 でなく、`max > 0` なら提案。
     - それ以外はループとしない（CR 732.3）。
  9. 答える人：
     - 提案なら、提案者の次から始まるターンの順（ゲームにいる人）。
     - 必須なら、アクティブ・プレイヤーから始まるターンの順の全員。
  10. 回数 `n`：
      - 提案では提案者が決める。
      - 必須では、`terminal` か `max < MAX_ITERATIONS` なら `max`、そうでなければ終わらない（`None`）。
- 繰り返せる回数 `iteration_limit`（Lp:281-343）：
  - マナ・プールが減るなら、残りを減る量で割った数まで。
  - カウンター：
    - +1/+1 が減るか -1/-1 が増えるなら 0。
    - そのほかのカウンターが減るなら、残りを減る量で割った数まで。
  - 負けうるプレイヤーのライフが減るなら、0 以下になる回で止まり、`terminal`（CR 704.5a）。
- 判断（Lp:345-402）：
  - `ProposeShortcut { counts }`（`"732.2a"`）：
    - `counts = menu(max)`。`MENU` のうち `max` より小さいものの後に `max`、重複を除く。
    - 表示は 0 番が `Don't take a shortcut`、i 番が `Repeat the loop {counts[i-1]} times`。
    - 0 番は断る：履歴を空にし、タスクを捨てる。下の `Priority { checked: true }` がもう一度 `loop_check` を呼び、そのあと優先権を聞く。
  - `RespondShortcut { proposed, stops }`（`"732.2b"`）：
    - `stops = [0] ++ MENU.filter(|k| proposed.is_none_or(|n| k < n))`
    - 0 番の表示は、`proposed` があれば `Accept {n} iterations`、なければ `Let the loop continue`。
    - i 番の表示は、`stops[i-1] == 0` なら `Act before the next iteration`、そうでなければ `Stop after {k} iterations`。
    - 0 番は受け入れる。i 番は `n = min(n, stops[i-1])` にし、`terminal = false` にする。
    - ゲームにいない答える人は飛ばす。
- 終わり（Lp:406-446）：
  - 履歴を空にする。
  - `n == None` なら `LoopDraw` を記録し、引き分け。
  - そうでなければ `ShortcutTaken { proposer, iterations: n }` を記録し、増減を n 倍して一度に適用する。
    - ライフとプールは飽和させる。カウンターは足すか除く。
    - ライフの増減のイベントは出さない。
  - そのあと `Sba` を積む。
- 投了（L11）：
  - 聞かれている人が投了すると、`Task::Shortcut` が捨てられ、ショートカットはなくなる。終わりの手順は通らず、履歴も空にしない。
  - `choices` はそのまま。
- 乱数は使わない。乱数を引いた回数が鍵に入るので、間で引くとループにならない。

**L14. 古いエンジンの CR からのずれ（決めたことの 19 の番号）**
- (1) 遅延誘発の門（Cd:1354-1359。CR 603.7）。
- (2) 同時に戦場に出るものを1つずつ扱う（CR 603.6a）。
- (3) 振り返りの組が3か所だけ、印刷の能力と印刷のタイプ行しか見ない（CR 603.10a）。
- (4) オーナーがゲームを離れても `ZoneChange` を出さない（En:1190-1195。CR 603.6c）。
- (5) 巡の間に状態起因処理をしない（Tr:623-627。CR 603.3b、117.5）。
- (6) 死亡誘発以外の発生源に最後の情報がない（E:2126-2139。CR 113.7a、608.2h）。
- (7) 死亡誘発の効果が、移った先のカードを見つけない（CR 603.6c、400.7）。
- (8) 誘発の X を宣言しない（CR 107.3m）。
- (9a) 唱えたときの「この呪文」の誘発が、誘発するときに if 節を調べない。
- (9b) 累加アップキープに if 節がない（Cd:1186-1209。CR 702.24a、603.4）。
- (10) モードを1つも選ばない誘発がスタックに残る（Cs:856-868。CR 603.3c）。
- (11) 誘発するマナ能力の分け方と、`TappedForMana` の記録の仕方（Tr:299-321、E:3527-3533。CR 605.1b、106.12a）。
- (12) クリンナップの捨てるに `Discarded` がない（En:1426-1430）。
- (13) 攻撃の宣言のイベントが宣言の途中で出る（Cb:138-159。CR 508.1）。
- (14) 攻撃している状態で出るトークンが、出た後で攻撃先を選ぶ（CR 508.4）。
- (15) 遅延誘発に対象と期間がない（CR 603.7b）。
- (16) 唱えたときの誘発で 0 個の対象の判断が出うる（Tr:709-713 と Cs:1044。CR 603.3d、115.5）。
- (17) 対象の変更で `BecameTarget` を出さない（E:3411-3468。CR 702.21a）。
- (18) 置いている途中の投了の後、状態起因処理をせずに優先権を出す（En:1149-1152。CR 117.5）。
- (19) 対象のフィルターで「その他の」が発生源を除かない（決めたことの 10）。
- (20) 最後の情報のマナ総量が、スタックにあった呪文の X を 0 として読む（E:2180-2183。CR 202.3e、608.2h）。照合で見える（KD-9）。

## ファイルの構成

| ファイル | 役割 |
| --- | --- |
| `crates/mettle-core/src/runtime.rs` | `Caches`：戦場を離れたトークン（Task 1）、離れる組の作業領域（Task 3） |
| `crates/mettle-core/src/procs/sba.rs`、`state/mod.rs`、`invariants.rs` | 速さ（Task 1）、振り返りの組（Task 3） |
| `crates/mettle-core/src/card/mod.rs` | `TriggeredDef`、`TriggerWhen`、`TriggerKinds`、`AbilitySlot::number`、`GameCards` の名前の順位と誘発の種類 |
| `crates/mettle-core/src/card/lower.rs`、`lower_effect.rs`、`effect.rs`、`filter.rs`、`tokens.rs`、`pool.rs` | 誘発型能力、キーワードの誘発、新しい効果、数、条件、フィルター、軍団のトークン |
| `crates/mettle-core/src/chars.rs` | `triggered()` |
| `crates/mettle-core/src/state/triggers.rs` | `Triggers`、`PendingTrigger`、`TriggerInfo`、`DelayedTrigger` |
| `crates/mettle-core/src/procs/triggers/`（新：`mod.rs`、`detect.rs`、`put.rs`） | 検出、APNAP、スタックに置くこと |
| `crates/mettle-core/src/procs/loops.rs`（新） | ループの追跡、鍵、ショートカット |
| `crates/mettle-core/src/procs/zone_move.rs` | `log` と `log_left`、最後の情報、離れたトークン |
| `crates/mettle-core/src/procs/cast.rs`、`resolve.rs`、`priority.rs`、`ending.rs`、`turn.rs`、`mana.rs` | 誘発の段階、`BecameTarget`、解決、積む順、投了、`Drew`、`TappedForMana` |
| `crates/mettle-core/src/procs/effect/*` | 誘発の文脈、遅延誘発、負ける、増員、打ち消し、繰り返すマナのコスト、記録 |
| `crates/mettle-core/src/state/stack.rs`、`state/procedure.rs`、`state/turn.rs` | `StackItemKind::Triggered`、`LoopTracker`、ドロー・ステップの印 |
| `crates/mettle-core/src/decision.rs`、`label.rs`、`cr.rs`、`events.rs`、`view.rs`、`engine.rs`、`game.rs`、`lib.rs` | 新しい判断、表示、CR、イベント、ビュー、タスク、決めた数、公開 |
| `crates/mettle-core/src/testing.rs`、`tests/fork.rs`、`src/hash.rs` | `e4b()` のプール、固定のハッシュ |
| `crates/mettle-parity/cards/bloom.yaml`（新）、`src/{cards,decks,run,snapshot,known,report,suite}.rs`、`tests/*` | E4b のカードとデッキ、写し、要約、KD、組 |
| `crates/mettle-mtg/src/main.rs` | `--suite e4b`、`e4b-smoke` |

## E4b で入れないもの

- **E4c**：
  - Test Orb（規則の常在型能力）
  - 置換効果の移動の流れと、同時に戦場に出ること（L14 の (2)）
- **E4d**：
  - 層と、層で得た能力の振り返り（L14 の (3)）
  - CR 514.3a（E4b のカードではクリンナップで誘発しない）
- **E4e**：
  - Test Sentinel（決めたことの 2）
  - 誘発の種類のうち拒否したもの（決めたことの 4）、唱えたときの「この呪文」（ストーム）、モードを持つ誘発、誘発の X
  - 攻撃している状態で出るトークン
  - スタックの能力を対象にすること、パーマネントのキッカー、対象のフィルターの「これ」と「その他の」
  - 待機と Sylvan Library の手続き
- **E5**：オブジェクトごとの誘発の索引をキャッシュにして更新すること、ループの鍵を差分で求めること。

---

### Task 1: 照合の速さ（状態起因処理と要約）

**Files:**
- Modify: `crates/mettle-core/src/procs/sba.rs`、`runtime.rs`、`procs/zone_move.rs`、`card/mod.rs`（`GameCards`）、`state/mod.rs`、`invariants.rs`
- Modify: `crates/mettle-parity/src/snapshot.rs`
- Test: 各ファイルの `mod tests`

**Interfaces:**
- Consumes: なし
- Produces（どれも `pub(crate)`。公開の API は変えない）：

```rust
// runtime.rs
pub(crate) struct Caches { /* tokens that left the battlefield, not yet ceased (K9) */ }
// card/mod.rs
impl GameCards { pub(crate) fn name_rank(&self, name: NameId) -> u32; } // the order of the names as strings
```

- [ ] **Step 1: 今の時間を測る**

Run（Windows、ほかに何も動かさずに）：`cargo build --release && ./target/release/mettle dev parity --suite e2 --only p3-x100-land400-pass300-keep700-concede0-random --threads 1` を2回。
Expected: `unexplained: 0`。判断の数と `elapsed` を報告に書く。

同じ機械で、E3b の終わりの木（64ea875）を別の作業ツリーで作り、同じ設定を2回測る。作業ツリーは測り終えたら消す。

どこに時間を使っているかを測る。この測りのためだけに一時的に手を入れ、コミットしない。
- 照合の要約が座席 0 のビューから作る項目（P/T、カウンター、トークン、攻撃、ブロック）を作らない時間
- `tokens_off_battlefield` を呼ばない時間
- 2回目の `legend_groups` を呼ばない時間

5つの数（今の木、E3b の終わりの木、3つの外した時間）を報告に書く。

- [ ] **Step 2: 落ちるテストを書く**

`card/mod.rs` の `mod tests`：
- `name_rank_orders_like_the_names`：`e4a()` の試合の `GameCards` で、名前の順位の並びが名前の文字列の並びと同じ。

`invariants.rs` の `mod tests`：
- `the_token_cache_matches_a_scan`：
  - Test Treasure Maker で Treasure を2つ作る。
  - 1つを起動して生け贄にし、状態起因処理の前の時点で `check_invariants` が通る（キャッシュに1つ）。
  - 次の確認でなくなった後も通る（キャッシュは空）。
  - 投了でトークンが消えた後も通る。

`crates/mettle-parity/src/snapshot.rs` の `mod tests`：
- `summaries_are_the_same_as_from_the_view`：
  - E4a の場面（攻撃とブロックの最中、カウンターとトークンのある戦場）で、新しい作り方の要約が、ビューから作る今の作り方と等しい。
  - 今の作り方はテストの中にだけ残す。
- 既存の伝説のルールのテスト（`two_champions_ask_which_to_keep` など）はそのまま通る。

- [ ] **Step 3: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core name_rank invariants && cargo test -p mettle-parity summaries_are_the_same`
Expected: FAIL（まだない関数でコンパイルできない）

- [ ] **Step 4: 直す**

Step 1 で大きいと分かったものから直す。決まりは、判断と要約の中身を変えないこと。
- **離れたトークン：** `move_object` がトークンを戦場から動かしたら、その新しい ID を `Caches` に足す。
  - 状態起因処理はアリーナを走査せず、`Caches` のものを調べて消し、キャッシュを空にする。
  - 投了で外したものは、調べるときに `object(id)` がなければ飛ばす。
  - 不変条件 (11) を足す：キャッシュの、まだあるオブジェクトの集まりが、アリーナの走査で見つかる「戦場以外のトークン」と等しい。
  - `Runtime::fork` はキャッシュを写す（設計 §5.2）。
- **伝説の組：** 1回の確認で1回だけ求める。鍵は `(PlayerId, name_rank)`。順位は `GameCards` を作るときに名前の文字列の順で求める。
- **接死の印：** 印のあるものだけを書き換える。
- **照合の要約：** 座席 0 のビューを作らずに、mettle-core と古いエンジンの読み取りの関数から同じ値を作る。戦場のパーマネントは公開の情報なので、決めたことの 15（E4a）は変わらない。
- ほかに大きい所が見つかれば、同じ決まりで直す。

- [ ] **Step 5: テストを通し、もう一度測る**

Run: `cargo test --workspace`
Expected: PASS

Run: Step 1 と同じ照合を2回。
Expected：
- `unexplained: 0`。判断の数は Step 1 と同じ。
- `elapsed` は、同じ機械で測った E3b の終わりの木から 3% 以内。

届かないときは、測った数と原因の見立てを報告に書き、コントローラーの裁定を待つ（E3b の Task 1 と同じ）。照合の力を落とす変更（監査を減らすなど）はしない。前後の時間は、この計画の Execution notes に書く。

- [ ] **Step 6: Commit**

```bash
git add crates/mettle-core crates/mettle-parity
git commit -m "mettle-core: state-based actions read the tokens that left from a cache and find legend groups once; parity summaries no longer build a view (parity back to E3b's speed)"
```

---

### Task 2: 誘発型能力の定義と索引

**Files:**
- Modify: `crates/mettle-core/src/card/mod.rs`、`card/lower.rs`、`card/lower_effect.rs`、`card/effect.rs`、`card/filter.rs`、`chars.rs`、`procs/effect/refs.rs`、`procs/effect/mod.rs`（`node`）、`procs/activate.rs`（`triggered_def` を `activated_def` の隣に）、`testing.rs`
- Test: 各ファイルの `mod tests`、`crates/mettle-core/tests/cards.rs`

**Interfaces:**
- Consumes: E3b の `AbilitySlot`、`Cond`、`Filter`、`TargetSpec`、`Eff`
- Produces:

```rust
// card/mod.rs
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggeredDef {
    pub(crate) slot: AbilitySlot,
    pub(crate) when: TriggerWhen,
    pub(crate) cond: Option<Cond>,
    pub(crate) targets: Vec<TargetSpec>,
    pub(crate) effect: Eff,
    pub(crate) resolves_anyway: bool,
}
pub(crate) enum TriggerWhen {
    Enters(Filter), Dies(Filter),
    Cast { by: Rel, spell: Filter },
    Draws { by: Rel, except_first_in_draw_step: bool },
    GainsLife(Rel), LosesLife(Rel),
    TapsForMana { by: Rel, what: Filter },
    BeginningOf { step: StepName, whose: Rel },
    BecomesTarget { by: Rel, what: Filter },
}
pub(crate) enum StepName { Upkeep, Draw, PrecombatMain, PostcombatMain, Main, BeginningOfCombat, End }
pub(crate) struct TriggerKinds(u16);            // one bit per TriggerWhen variant
impl AbilitySlot { pub fn number(self) -> u16; } // Printed(i) and Keyword(i): i + 1 (L1)
// FaceDef gains: pub(crate) triggered: Vec<TriggeredDef>
impl CardDef { pub(crate) fn trigger_kinds(&self) -> TriggerKinds; }
impl GameCards { pub(crate) fn trigger_kinds(&self) -> TriggerKinds; }
// chars.rs
impl Chars<'_> { pub(crate) fn triggered(&self) -> &[TriggeredDef]; }
// procs/activate.rs (next to activated_def; reads the pool, so it works after the source left)
impl Game { pub(crate) fn triggered_def(&self, a: AbilityRef) -> Option<&TriggeredDef>; }
// card/filter.rs: Filter gains pub(crate) this: bool, pub(crate) other: bool
// card/effect.rs
PlayerSel::Triggering; ObjRef::Triggering; Qty::TriggeringAmount;
```

- [ ] **Step 1: 落ちるテストを書く**

`card/lower.rs` の `mod tests`（カードは `testing.rs` の E4b の YAML の写し `E4B_SYNTHETIC` から作る）：
- `triggered_abilities_lower_with_their_slots`：
  - Test Herald：`triggered[0]` は `slot == Printed(0)`、`when == Enters(this)`、対象は1つで `Player(Opponent)`。
  - Test Mourner：`Dies` で、フィルターは `types` がクリーチャー、`other == true`。
  - Test Tactician：`BeginningOf { Upkeep, You }`、`cond` が `AtLeast(Count(..), Fixed(2))`。
  - Test Archer Lord：`Draws { by: Opponent, except_first_in_draw_step: true }`。
  - Test Bond：`GainsLife(You)`。効果の量は `TriggeringAmount`。
- `unsupported_trigger_kinds_name_the_plan`：手で作った IR で、次のものが `(plan E4)` で拒否される。
  - 戦場を離れる条件、`Cast { first_each_turn: true }`、ストーム（`Cast` の `spell.this`）
  - モードを持つ誘発の効果、誘発の効果の X
  - 理由の文は `ability 0: trigger leaves the battlefield (plan E4)` などとし、テストで固定する。
  - Test Sentinel の拒否の理由も固定する（決めたことの 2）。
- `this_and_other_are_refused_in_target_filters`：対象のフィルターの `other: true` は `ability 0: filter other in a target (plan E4)`。
- `dies_filters_take_only_what_the_old_engine_checks`：`Dies` のフィルターにマナ総量の条件があると拒否する（決めたことの 6）。
- `triggering_references_outside_a_trigger_are_invalid`：呪文の効果の `triggering_amount` は不正（`invalid`）。古いエンジンも拒否する（Sp:46-56）。
- `a_target_slot_beyond_31_is_invalid`：33 個の対象の枠、または 32 番の枠を参照する効果は不正（Q55 の CF3）。
- `ability_slot_numbers_follow_the_old_engine`：`Printed(0).number() == 1`、`Keyword(1).number() == 2`。

`card/mod.rs` の `mod tests`：
- `game_cards_know_their_trigger_kinds`：
  - Test Herald と Test Bond を含む試合は `Enters` と `GainsLife` のビットを持つ。
  - `e4a()` の試合は空。

`procs/effect/refs.rs` の `mod tests`：
- `other_excludes_the_source_in_an_object_set`、`this_matches_only_the_source`：`Game::matches` に文脈の発生源を渡したとき。

既存のテストで、E4b のカード（Test Watcher など）を「拒否される例」に使っているものは、まだ拒否されるカード（Test Orb、Test Echo Mage など）に変える。理由の文はそのカードのものにする。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core lower refs`
Expected: FAIL

- [ ] **Step 3: 作る**

- `lower` は `Ability::Triggered` を、決めたことの 4 の種類なら `TriggeredDef` にする。
  - 条件の `ObjectFilter` は、今のフィルターの変換を使う。誘発のフィルターでは `this` と `other` を許す。
  - 効果は今の効果の変換を使う。誘発の中でだけ、`PlayerSel::Triggering`、`ObjRef::Triggering`、`Qty::TriggeringAmount` を許す。
  - 誘発が作るトークンを、`CardDef` のトークンの一覧（`lower.rs` の `tokens_created` の連なり）に足す。
- `Filter` の `this` と `other`：`Game::matches` で、文脈の発生源について判定する（決めたことの 10）。対象のフィルターでは `lower` が拒否する。
- 対象の枠の数と参照する番号が 32 以上なら `invalid` にする。
- `node()`（`procs/effect/mod.rs`）が、誘発型能力の効果も番号で見つける。
- `GameCards::trigger_kinds()` は試合のカード（トークンを含む）の和。遅延誘発の `when` は Task 5 で足す。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: triggered abilities lower to TriggeredDef with the old engine's slot numbers; trigger kinds per card and per game; this and other in trigger filters (CR 603.2)"
```

---

### Task 3: 誘発の検出と待っている誘発

**Files:**
- Modify: `crates/mettle-core/src/state/triggers.rs`、`state/mod.rs`、`procs/triggers/mod.rs`（新）、`procs/triggers/detect.rs`（新）、`procs/zone_move.rs`、`procs/sba.rs`、`procs/effect/objects.rs`、`procs/turn.rs`、`state/turn.rs`、`events.rs`、`procs/ending.rs`、`runtime.rs`、`hash.rs`、`tests/fork.rs`、`testing.rs`
- Test: `procs/triggers/detect.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 2 のすべて
- Produces:

```rust
// state/triggers.rs
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct Triggers { /* pending: Vec<PendingTrigger>, delayed: Vec<DelayedTrigger> */ }
pub(crate) struct PendingTrigger {
    pub(crate) source: ObjectId, pub(crate) ability: AbilityRef,
    pub(crate) controller: PlayerId, pub(crate) info: TriggerInfo,
}
/// What the ability saw when it triggered (CR 603.2).
pub(crate) struct TriggerInfo {
    pub(crate) object: Option<ObjectId>, pub(crate) player: Option<PlayerId>,
    pub(crate) amount: u32, pub(crate) mana: Option<ManaPool>,
    pub(crate) ability: Option<AbilityRef>, pub(crate) lki: Option<(ObjectId, Known)>,
}
// procs/zone_move.rs
impl Game {
    pub(crate) fn log(&mut self, e: Event);                 // match triggers, then record (decided 6)
    pub(crate) fn log_left(&mut self, e: Event, left: Known); // a move from the battlefield
    pub(crate) fn begin_leaving(&mut self, ids: &[ObjectId]);
    pub(crate) fn end_leaving(&mut self);
}
// events.rs
Event::Triggered { source: ObjectId, ability: AbilityRef, controller: PlayerId }  // CR 603.2
Event::Drew { player, object, first_in_draw_step: bool }
// test-only read
#[cfg(test)] impl Game { pub(crate) fn pending_triggers(&self) -> &[PendingTrigger]; }
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/triggers/detect.rs` の `mod tests`（`testing::e4b()` のプール）：
- `an_entering_herald_triggers_once`：Test Herald が戦場に出ると、待っている誘発は1つ（発生源は Herald、`Printed(0)`、コントローラーは P1）。`Triggered` は `ZoneChange` より前に記録される。
- `mourner_sees_another_creature_die_but_not_itself`：
  - P1 の Test Mourner と Test Bear。Bear が死ぬと Mourner が誘発する。
  - Mourner だけが死んだときは誘発しない。
- `mourner_dying_with_a_bear_still_triggers`：
  - 両方に致死ダメージがあり、状態起因処理で同時に死ぬ。
  - 待っている誘発は Mourner の1つ。Bear の分で、`lki` は Bear のもの（CR 603.10a）。
  - 状態起因処理の動かす順を入れ替えても同じ。
- `martyr_triggers_for_its_controller_on_another_turn`：P1 のターンに P2 の Test Martyr が死ぬと、待っている誘発のコントローラーは P2（死んだときのコントローラー、`Known` のもの。CR 603.3a）。
- `triggers_queue_in_battlefield_order`：P1 と P2 の Mourner がいて、Bear が死ぬ。待っている誘発は戦場の順。
- `tactician_needs_two_creatures_when_it_triggers`：アップキープの開始時に、クリーチャーが1体なら誘発せず、2体なら誘発する（CR 603.4）。
- `watcher_and_leech_see_an_opponents_spell`：
  - P2 が唱えると、P1 の Test Watcher と Test Leech が誘発する。Leech の情報の `player` は P2。
  - P1 自身が唱えたときは誘発しない。
- `archer_lord_skips_the_first_draw_in_the_draw_step`：
  - 相手のドロー・ステップのドローでは誘発しない。
  - 相手がそのあと Test Insight で引くと、1枚ごとに誘発する。
- `bond_and_blood_see_the_amounts`：Test Renewal で 4 点得ると、Test Bond の情報の `amount` は 4。相手が 3 点失うと、Test Blood の `amount` は 3。
- `nothing_triggers_without_triggered_cards`：`e4a()` のプールの試合を最後まで回しても、待っている誘発は一度もない。
- `a_departed_players_triggers_are_dropped`：P2 の待っている誘発があるときに P2 が投了すると、なくなる（CR 800.4a）。
- `check_rerun` と `check_invariants` は、上の試合のどの判断でも通る。

`tests/fork.rs`：固定のハッシュを版 6 で書き直す（決めたことの 21）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core detect`
Expected: FAIL

- [ ] **Step 3: 作る**

- `Game::log` は、`GameCards::trigger_kinds()` にその出来事の種類があれば検出してから、記録する（決めたことの 5、6）。
  - 種類は出来事から決める。`ZoneChange` は `Enters` か `Dies`、`SpellCast` は `Cast` など。L2 の表のとおり。
- `move_object` は、戦場から動かすとき、外す前に `Known` を取り、`ZoneChange` を `log_left` で記録する。
- 状態起因処理、`ObjSet::All` の破壊、すべてを生け贄にする所で、`begin_leaving` と `end_leaving` を使う（L3）。
- 合ったときの手順：
  - 文脈（`EffectCtx::new(source, controller, ability)` に誘発した情報を入れたもの）で if 節を調べる。
  - 真なら `Triggered` を記録し、待っている誘発の末尾に足す。
- 誘発しうる出来事を記録する所を、古いエンジンの対応する所と1つずつ比べ、順が違えば合わせる（決めたことの 6）。比べた所と結果は報告に書く。
- `Drew.first_in_draw_step`：ドロー・ステップのターン起因処理のドローだけが真（L2）。
- `StepBegan` は今のとおり、ステップのターン起因処理の前（`procs/turn.rs`）。
- `remove_from_game` は、投了した人がコントロールする待っている誘発を消す。
- `STATE_HASH_VERSION` を 6 に上げる。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: triggers are detected as events are logged, with look-back for objects leaving together; pending triggers in state (CR 603.2, 603.10a; state hash version 6)"
```

---

### Task 4: 誘発をスタックに置く、解決する

**Files:**
- Modify: `crates/mettle-core/src/engine.rs`、`procs/triggers/put.rs`（新）、`procs/priority.rs`、`procs/cast.rs`、`procs/resolve.rs`、`state/stack.rs`、`procs/effect/mod.rs`、`procs/effect/refs.rs`、`decision.rs`、`label.rs`、`cr.rs`、`view.rs`、`events.rs`、`procs/ending.rs`、`invariants.rs`、`lib.rs`
- Test: `procs/triggers/put.rs` の `mod tests`、`invariants.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 3 のすべて
- Produces:

```rust
// state/stack.rs (public)
pub enum StackItemKind { Spell, Ability { ability: AbilityRef }, Triggered { ability: AbilityRef } }
// the item's TriggerInfo is a pub(crate) field of StackItem
// decision.rs (public)
DecisionKind::OrderTriggers { triggers: Vec<(ObjectId, AbilityRef)> }  // tag "OrderTriggers"
// cr.rs
pub(crate) const ORDER_TRIGGERS: CrRef; // 603.3b
// events.rs (public)
Event::TriggerRemoved { source: ObjectId, ability: AbilityRef }          // CR 603.3d, 603.4
// engine.rs
Task::PutTriggers(PutTriggersTask) // before the test-only tasks
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/triggers/put.rs` の `mod tests`：
- `a_single_trigger_goes_on_the_stack_without_an_order_decision`：
  - Test Herald が出ると、P1 に `ChooseTarget` が出る。2人の試合で候補が1つでも聞く（L5）。
  - 選ぶとスタックに `Triggered` の項目があり、そのあと P1 に優先権が出る。
- `two_triggers_of_one_player_ask_the_order`：
  - P1 の Test Mourner 2体がいて、Bear が死ぬ。
  - `OrderTriggers` は選択肢が2つで、表示はどちらも `Put Test Mourner ability 1 on the stack`。
  - 最初に選んだものがスタックの下になる。
- `triggers_go_on_in_apnap_order`：
  - アクティブ・プレイヤーが P2 で、P1 と P2 の Mourner が誘発する。
  - P2 の誘発が先に（下に）置かれ、P1 の誘発が上になる（CR 603.3b、101.4）。
- `a_trigger_with_no_legal_target_is_removed`：
  - アーティファクトがないときに Test Breaker が出る。判断は出ない。
  - `TriggerRemoved` が記録され、スタックは空（CR 603.3d）。
- `a_trigger_whose_target_left_does_not_resolve`：
  - Test Breaker が Treasure を対象にした後、Treasure を起動して生け贄にする。
  - Breaker の誘発は `DidNotResolve`（CR 608.2b）。
- `tactician_checks_its_condition_again`：
  - アップキープに 2 体で誘発した後、1体が Test Bolt で死ぬ。
  - 解決のときに引かない。`TriggerRemoved` が記録される（CR 603.4、決めたことの 9）。
- `martyr_draws_after_it_dies`：Martyr の誘発は、発生源がいなくても解決して引く（CR 113.7a）。
- `bond_targets_an_opponent_and_drains_the_amount`：3人の試合で、Bond の対象の判断は候補が2つ。解決すると対象が得た量を失う。
- `sba_runs_again_after_triggers_are_put`：
  - 誘発を置いた後、優先権の前にもう一度状態起因処理を行う（CR 603.3b、117.5）。
  - 確かめ方：タスクの並びで、置いた後に `Sba` が動くこと。
- `a_concession_during_ordering_drops_only_that_players_triggers`：
  - P2 が `OrderTriggers` を聞かれている最中に P2 が投了する。
  - P2 の誘発はなくなり、P3 の誘発は同じ順で続く。優先権の前に状態起因処理を行う。
- `a_concession_while_choosing_a_triggers_target_removes_it`：対象を選んでいる誘発のコントローラーが投了すると、その項目はスタックからなくなる。
- `every_trigger_decision_can_be_asked_again`：`OrderTriggers` と、誘発の `ChooseTarget` で `check_rerun` が通る。

`invariants.rs`：
- 不変条件 (12)：待っている誘発のコントローラーはゲームにいる。
- 不変条件 (13)：優先権の判断が出ているとき、待っている誘発はない（CR 117.5）。
- 上の試合のどの判断でも通る。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core put invariants`
Expected: FAIL

- [ ] **Step 3: 作る**

- `priority(false)` は `Priority { checked: true }`、`PutTriggers`、`Sba` の順に積む（決めたことの 8）。
- `PutTriggers` の手順：
  - L4 のとおりに巡を回す。
  - 1つ以上置いた巡が終わったら、新しい `PutTriggers` と `Sba` を積む。
  - 置くものがなければ何も積まずに終わる。
- 1つを置くとき：
  - L5 の判定で置けなければ `TriggerRemoved` を記録する。
  - 置けるなら `StackItem`（`Triggered`）を積み、`Cast` のタスクを `Targets { slot: 0 }` から積む。
- `cast.rs`：
  - `casting(item)` に誘発の分岐を足す。
  - `Triggered` の項目は、対象の後に `Done` へ進む。対象の候補がなくなった枠は、巻き戻さずに項目を除き、`TriggerRemoved` を記録する。
  - `Done` では `SpellCast` も `AbilityActivated` も記録せず、一度だけの記録もしない。
- `resolve.rs`：
  - 対象を確かめる（`resolves_anyway` を守る）。
  - if 節をもう一度調べる（決めたことの 9）。
  - 文脈に誘発した情報を入れて効果を積む（L7）。
- `forget_abilities_of(p)` は `Triggered` の項目も消す。
- ビューのスタックの項目は、呪文、起動型能力、誘発型能力のどれかを持つ。
- 表示は L4 のとおり。`number()` を使う。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: pending triggers go on the stack in APNAP order before priority, with the order decision, CR 603.3d removal and the intervening if checked again on resolution (CR 603.3b, 603.4)"
```

---

### Task 5: 遅延誘発、ゲームに負ける効果、「このターンに使っていない」

**Files:**
- Modify: `crates/mettle-core/src/card/effect.rs`、`card/lower_effect.rs`、`card/mod.rs`（`trigger_kinds` に遅延誘発）、`state/triggers.rs`、`procs/triggers/*`、`procs/effect/*`、`procs/ending.rs`、`testing.rs`（Parity Bloom の写し）
- Test: `procs/triggers/delayed.rs`（新）の `mod tests`

**Interfaces:**
- Consumes: Task 4 のすべて
- Produces:

```rust
// card/effect.rs
Eff::Delayed { when: TriggerWhen, effect: Box<Eff> }  // CR 603.7
Eff::LoseGame(PlayerSel)                              // CR 104.3e
Qty::ManaValueOf(ObjRef)
Cond::UnusedThisTurn
// state/triggers.rs
pub(crate) struct DelayedTrigger { /* when, the creating effect's ctx, the path of its effect */ }
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/triggers/delayed.rs` の `mod tests`：
- `pact_asks_for_its_upkeep_payment`：
  - P1 が Test Pact を唱える。
  - P1 の次のアップキープに遅延誘発がスタックに置かれる。対象もモードもない。
  - 解決すると、{1} を払えるので `Optional { PayUnless }` が出る。
  - 払わなければ P1 が負ける（CR 104.3e）。払えば負けない。
- `pact_loses_when_its_controller_cannot_pay`：マナがなければ聞かずに負ける。
- `a_delayed_trigger_fires_once`：Pact の遅延誘発は、その次のアップキープには誘発しない（CR 603.7b）。
- `drain_adds_the_countered_spells_mana_value`：
  - Test Drain で Test Insight（マナ総量 2）を打ち消す。
  - P1 の次のメイン・フェイズの開始時に {C}{C} を加える。マナ総量は打ち消した呪文の最後の情報から読む（CR 608.2h）。
- `drain_counts_the_x_of_a_countered_spell`：X = 3 の Test Fireball を打ち消すと {C}{C}{C}{C} を加える（CR 202.3e。決めたことの 19 の KD-9）。
- `delayed_triggers_queue_after_the_others`：
  - P1 の Test Tactician（2体いる）と Pact の遅延誘発が、同じアップキープに誘発する。
  - `OrderTriggers` の選択肢は Tactician、Pact の順（L2 の調べる順）。
- `a_departed_players_delayed_triggers_are_dropped`。
- `bloom_adds_mana_once_per_turn`：
  - Parity Bloom は第1メイン・フェイズで誘発し、加えると、第2メイン・フェイズでは誘発しない。
  - 第1メインで断ると、第2メインでまた誘発する。
  - 次のターンはまた誘発する（L9）。
- `delayed_triggers_count_in_trigger_kinds`：Pact だけのデッキの試合でも、遅延誘発は誘発する（決めたことの 12）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core delayed`
Expected: FAIL

- [ ] **Step 3: 作る**

- `lower` は `Effect::Delayed`、`Effect::LoseGame`、`QuantityExpr::ManaValueOf`、`Condition::UnusedThisTurn` を変換する。
  - 遅延誘発の `at` は、決めたことの 4 の種類だけ許す。
  - 遅延の効果に対象の枠があれば拒否する（L14 の (15)）。
- 遅延誘発の作り方、調べ方、置き方、解決は L8 と L7 のとおり。
- 負ける理由は効果（CR 104.3e）。`players_lose` を通る。
- `Known` に `mana_value: u32` を足す。値は、その情報を取ったときのマナ総量。スタックにある呪文なら、選んだ X を含む（CR 202.3e）。`Qty::ManaValueOf` はこれを読む。
- 「このターンに使っていない」の記録は、マナを足す手順で、決めたことの 17 のとおり。
- `GameCards::trigger_kinds()` に、試合のカードの `Eff::Delayed` の `when` の種類を足す。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: delayed triggered abilities, losing the game by an effect, mana value from last-known information and the unused-this-turn condition (CR 603.7, 104.3e)"
```

---

### Task 6: 誘発するマナ能力と護法

**Files:**
- Modify: `crates/mettle-core/src/card/lower.rs`（護法のキーワード）、`card/lower_effect.rs`、`card/effect.rs`、`procs/effect/mana.rs`、`procs/mana.rs`、`procs/triggers/*`、`procs/cast.rs`（`BecameTarget`）、`procs/effect/objects.rs`（打ち消し）、`events.rs`
- Test: `procs/triggers/mana.rs`（新）と `procs/triggers/ward.rs`（新）の `mod tests`、`procs/activate.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 5 のすべて
- Produces:

```rust
// events.rs (public)
Event::TappedForMana { player: PlayerId, source: ObjectId, produced: ManaPool }  // CR 106.12a
Event::BecameTarget { target: ObjectId, source: ObjectId, ability: Option<AbilityRef>, controller: PlayerId }  // CR 115.1
// card/effect.rs: the mana an Eff::AddMana adds can be "one of the type the trigger produced";
// Eff::Counter accepts ObjRef::Triggering, a spell or an ability (CR 701.6a)
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/triggers/mana.rs`：
- `bonder_adds_a_mana_when_an_elf_taps_for_mana`：
  - 優先権で Test Elf のマナ能力を起動すると、プールは {G}{G}。
  - Bonder の誘発はスタックに置かれない（CR 605.4a）。
- `bonder_triggers_during_a_payment_plan`：
  - Test Elf と森で {1}{G} の呪文を支払いの計画で払う。
  - 支払いは終わり、プールに {G} が1つ残る。ステップの終わりに消える。
- `bonder_ignores_lands`：森をタップしても誘発しない。
- `bonder_adds_the_type_a_rock_produced`：Test Rock（{C}{C}）では、{C} を1つ足す（L9）。

`procs/triggers/ward.rs`：
- `ward_counters_a_spell_unless_its_controller_pays`：
  - P2 が P1 の Test Warden に Test Bolt を唱える。
  - 護法の誘発が Bolt の上に置かれる。
  - P2 が {2} を払えれば `Optional { PayUnless }` を聞く。払わなければ Bolt は打ち消され、払えば Bolt は解決する。
- `ward_counters_an_activated_ability`：
  - P2 の Test Pinger が Warden を対象にする。P2 は払えない。
  - 聞かずにその能力がスタックからなくなり、`Countered` が記録される。
- `ward_ignores_its_controllers_own_spells`。
- `ward_does_not_trigger_when_a_player_is_targeted`。

`procs/activate.rs`（Q55）：
- `abilities_cannot_target_protected_or_hexproof_creatures`：
  - P1 の Test Pinger の対象の候補に、P2 の Test Paladin（赤からのプロテクション）、P2 の Test Hexproof Bear、両方の Test Shroud Bear は出ない。
  - P2 の Test Bear と P1 の Test Hexproof Bear は出る。
  - 根拠は CR 702.16b（プロテクション）、702.11b（呪禁）、702.18a（被覆）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core mana ward abilities_cannot_target`
Expected: FAIL

- [ ] **Step 3: 作る**

- 誘発するマナ能力と `TappedForMana` は、決めたことの 13 と L9 のとおり。
- 護法は、決めたことの 14 と L10 のとおり。番号は `Keyword(印刷の能力の数)`。
- `BecameTarget` は、唱える、起動する、誘発を置くの `Done` で記録する。対象の戦場のオブジェクトごとに1つ（L5）。
- `Unless` の払う人に `Triggering` を許す。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: triggered mana abilities resolve at once, also in payments; ward counters a spell or ability unless its controller pays (CR 605.1b, 605.4a, 702.21a)"
```

---

### Task 7: 累加アップキープと増員

**Files:**
- Modify: `crates/mettle-core/src/card/lower.rs`（累加アップキープのキーワード）、`card/lower_effect.rs`、`card/effect.rs`、`cost.rs`（繰り返すマナのコストの形）、`procs/effect/costs.rs`（その支払い）、`card/tokens.rs`、`card/pool.rs`、`procs/effect/*`、`decision.rs`、`label.rs`
- Test: `procs/effect/` の `mod tests`

**Interfaces:**
- Consumes: Task 6 のすべて
- Produces:

```rust
// card/effect.rs
Qty::CountersOn(ObjRef, CounterKind)
Eff::Amass { subtype: u32, count: Qty }      // CR 701.47a
Cond::OnBattlefield(ObjRef)                  // the intervening if of cumulative upkeep (CR 702.24a)
// the cost of Eff::Unless can be a mana cost repeated Qty times
// decision.rs (public)
Purpose::PutCounters  // label "Put counters on {who}"
```

- [ ] **Step 1: 落ちるテストを書く**

- `hoarder_asks_for_one_then_two`：
  - P1 の最初のアップキープで年齢カウンターは 1、{1} を払うかを聞く。
  - 次のアップキープでは 2 になり、{2} を聞く。
- `hoarder_is_sacrificed_unless_paid`：
  - 払わなければ生け贄にする。
  - 払えなければ聞かずに生け贄にする。
- `a_hoarder_that_left_does_nothing`：誘発がスタックにある間に（テストの補助で）Hoarder を手札に戻すと、解決のときに何もしない（CR 702.24a、決めたことの 15）。
- `muster_creates_a_zombie_army_with_two_counters`：
  - トークンの名前は `Zombie Army Token`、0/0 黒、サブタイプは Zombie と Army。+1/+1 カウンターが 2 個。
  - 状態起因処理で死なない。
- `muster_puts_counters_on_an_existing_army`。
- `two_armies_ask_which_gets_the_counters`：
  - テストの補助で軍団を2体にする。
  - `Purpose::PutCounters` の選ぶ判断が出て、表示は `Put counters on {who}`。
- `the_army_token_follows_the_e4a_tokens_in_the_pool`：`e4b()` のプールのトークンは、Treasure、Clue、Beast Token、Zombie Army Token の順（決めたことの 2）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core hoarder muster army`
Expected: FAIL

- [ ] **Step 3: 作る**

- 累加アップキープのキーワードから、決めたことの 15 の誘発を作る。番号は `Keyword(印刷の能力の数)`。
- 増員は L10 のとおり。軍団のトークンの定義は `CardPool::from_inputs` が作るトークンに足す。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: cumulative upkeep with its intervening if, and amass with the Army token (CR 702.24a, 701.47a)"
```

---

### Task 8: ループ（CR 732）

**Files:**
- Modify: `crates/mettle-core/src/state/procedure.rs`、`procs/loops.rs`（新）、`game.rs`、`procs/priority.rs`、`engine.rs`、`decision.rs`、`label.rs`、`cr.rs`、`view.rs`、`events.rs`、`procs/ending.rs`、`invariants.rs`、`tests/fork.rs`
- Test: `procs/loops.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 7 のすべて
- Produces:

```rust
// decision.rs (public)
DecisionKind::ProposeShortcut { counts: Vec<u64> }                     // tag "ProposeShortcut", 732.2a
DecisionKind::RespondShortcut { proposed: Option<u64>, stops: Vec<u64> } // tag "RespondShortcut", 732.2b
// events.rs (public)
Event::ShortcutTaken { proposer: Option<PlayerId>, iterations: u64 }   // CR 732.2c
Event::LoopDraw                                                        // CR 104.4b
// state/procedure.rs
pub(crate) struct LoopTracker { /* turn, step, decisions, history, choices: [u32; 8] */ }
// procs/loops.rs
impl Game { pub(crate) fn loop_key(&self) -> u64; }
// engine.rs
Task::Shortcut(ShortcutTask) // before the test-only tasks
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/loops.rs` の `mod tests`：
- `menu_lists_like_the_old_engine`：
  - `menu(1_000_000_000) == [10, 100, 1000, 1000000, 1000000000]`
  - `menu(246) == [10, 100, 246]`、`menu(7) == [7]`、`menu(10) == [10]`
- `two_mirrors_make_an_endless_loop_and_a_draw`：
  - P1 と P2 がそれぞれ Test Mirror をコントロールし、P1 が Test Renewal で得る。
  - ループを見つけると、P1、P2 の順に `RespondShortcut` が出る。0 番の表示は `Let the loop continue`、選択肢は 7 つ。
  - 両方が受け入れると `LoopDraw` が記録され、結果は `Draw { reason: Loop, .. }`（CR 732.4、104.4b）。
- `bond_and_blood_drain_an_opponent`：
  - P1 が Test Bond と Test Blood をコントロールし、P2 のライフは 1000。P1 が Renewal で 4 点得る。
  - 選択肢は `Accept 246 iterations`、`Act before the next iteration`、`Stop after 10 iterations`、`Stop after 100 iterations`（`tests/scenarios/loop-mandatory-win.yaml` と同じ）。
  - 両方が受け入れると P2 が負ける。
- `a_responder_can_shorten_a_mandatory_loop`：P2 が `Stop after 10 iterations` を選ぶと、`ShortcutTaken { proposer: None, iterations: 10 }` で、試合が続く（CR 732.2b、732.5）。
- `battery_proposes_a_shortcut`：
  - P1 が Test Battery のカウンターを取り除く能力を、1つのステップで繰り返す。
  - 16 回目以降の優先権で、P1 に `ProposeShortcut` が出る（`"732.2a"`、0 番の表示は `Don't take a shortcut`）。
  - 選択肢は `menu(残りのカウンターの数)`。
- `declining_a_shortcut_clears_the_history`：0 番を選ぶと、ふつうの優先権の判断が出る。次のループは、また 2 点目から見つける。
- `a_concession_while_asked_abandons_the_shortcut`：
  - `RespondShortcut` を聞かれている人が投了すると、ショートカットはなくなる。
  - 状態起因処理の後に、優先権を求め直す（L13、L11）。
- `the_loop_key_ignores_life_and_counter_amounts`：
  - ライフ、プール、カウンターの個数だけが違う2つの状態の鍵は等しい。
  - カウンターの種類のある・なし、タップ、領域の違いでは異なる。
- `every_shortcut_decision_can_be_asked_again`：
  - `ProposeShortcut` と `RespondShortcut` で `check_rerun` が通る。
  - 1つのステップで 16 回を超えて優先権を与えた後の `Priority` でも通る。
  - 聞き直しで `loop_check` が、直前に足した自分の点をループと見ないようにする。方法は実装者が選ぶ。ただし、実際の試合で古いエンジンと見える振る舞いを変えないこと（投了の後に聞き直すときは状態が変わっているので、古いエンジンと同じく数え直す）。

`tests/fork.rs`：`LoopTracker` が `Procedure` に入るので、固定のハッシュを書き直す（版は 6 のまま）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core loops`
Expected: FAIL

- [ ] **Step 3: 作る**

- L13 のとおりに作る。鍵は決めたことの 18。
- `Game::apply` は、判断に答える前に決めた数を数える。
- `priority(true)` は、保持者を決めて `set_priority` した後、優先権の行動を作る前に `loop_check` を呼ぶ。
- `ask_again` は、聞かれている人がいない `Task::Shortcut` を捨てる（L11）。
- 終わりは L13 のとおり。ライフの直接の増減は、イベントを出さない別の関数で行う。

- [ ] **Step 4: テストを通し、時間を測る**

Run: `cargo test -p mettle-core`
Expected: PASS

Run: Task 1 の遅い設定を1回。
Expected: Task 1 の後の時間から 3% を超えて遅くならない。超えたら、鍵の求め方を見直す（決めたことの 18）。数を報告に書く。

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: loops are detected as the old engine does, with shortcut proposals, responses and the draw of a mandatory loop (CR 732.2a-c, 732.4, 104.4b)"
```

---

### Task 9: 照合の道具：E4b のカード、デッキ、写し、要約、KD-6 と KD-8

**Files:**
- Create: `crates/mettle-parity/cards/bloom.yaml`、`crates/mettle-parity/tests/common/mod.rs`
- Modify: `crates/mettle-parity/src/cards.rs`、`src/decks.rs`、`src/run.rs`、`src/report.rs`、`src/snapshot.rs`、`src/known.rs`、`tests/known.rs`（分ける）、`tests/snapshot.rs`
- Modify: `crates/mettle-core/src/procs/combat/block.rs`（読み取りの `pub` の関数1つ）
- Test: 各ファイルの `mod tests`、`tests/*`

**Interfaces:**
- Consumes: Task 1〜8
- Produces:

```rust
// cards.rs
/// Decided 2: new DefId i is E4B_CARDS[i] (E4A_CARDS, 17 synthetic cards, Parity Bloom).
pub const E4B_CARDS: [&str; 107];
pub fn card_sets_e4b() -> Result<CardSets, String>;
// decks.rs
/// Lands with `land_permille` from E3B_LANDS; spells from the other 98 cards.
pub fn e4b_deck(game_seed: u64, seat: usize, size: usize, land_permille: u64) -> Vec<u32>;
// run.rs
pub enum DeckKind { /* … */ E4b { land_permille: u64 } }
// Divergence gains new_next_defender: Option<u8>
// snapshot.rs
DecisionDetail::{OrderTriggers { triggers: Vec<(String, u16)> },
                 ProposeShortcut { counts: Vec<u64> },
                 RespondShortcut { proposed: Option<u64>, stops: Vec<u64> }}
// StackSummary gains triggered: bool
// mettle-core (public, read-only): the defenders still to declare blocks after `departed`,
// in the block order of the step now running (E4a final review I2)
impl Game { pub fn defenders_after(&self, departed: PlayerId) -> Vec<PlayerId>; }
```

- [ ] **Step 1: 落ちるテストを書く**

`cards.rs`：
- `e4b_sets_line_up_107_cards`：
  - 新旧のプールのカード（トークンを除く）が 107 枚で、DefId 89〜106 が決めたことの 2 の名前の順。
  - どのカードも `lower` を通り、古いエンジンも読み込める（Parity Bloom を含む）。
  - 特性と印刷の能力の並びが新旧で一致する。
  - 古い DefId は `old_ids` で対応する。
- `e4b_token_defs_match_by_name`：Zombie Army Token を含む4つが一致する。
- 今の `e4a_sets_line_up_89_cards` などはそのまま通る。

`decks.rs`：
- `e4b_decks_draw_lands_and_spells_from_the_e4b_pool`：種は `splitmix64(game_seed ^ (0xDE4B_0000 + seat))`。土地は E3B_LANDS からだけ選ぶ。

`snapshot.rs`：
- `trigger_decisions_snapshot_alike`：同じ形の状態で、新旧の `OrderTriggers` の写しが等しい（Mourner 2体）。名前は能力の定義の名前、番号は能力の番号 + 1。
- `shortcut_decisions_snapshot_alike`：`ProposeShortcut` と `RespondShortcut` の写しが等しい。
- `summaries_mark_triggered_abilities`：Herald の誘発がスタックにあるとき、新旧の要約で `triggered == true`。Pinger の能力では false。

`tests/known.rs` を分ける（決めたことの 20）：
- KD-8 の定義と、KD-8 のテストを消す。
- 共通の作り方、古いエンジンの試合の補助、誘導の道具を `tests/common/mod.rs` に移す。
- KD-1〜KD-4 と KD-5〜KD-7 を別のファイルにする。
- KD-6 のテスト：
  - 形 A は、mettle-core が聞いた人が `defenders_after(去った人)` の最初の人のときだけ説明する。
  - 形 B は、その一覧が空のときだけ説明する。
  - それぞれの負の例を足す。
- `the_long_battery_game_now_matches`：e4a の `p3-x100-land600-pass700-keep700-concede0-random` の 16 番の試合が、説明のつかないずれなく最後まで進む（KD-8 の代わり）。
- KD-9（決めたことの 19）：
  - `kd_9_drain_reads_the_x_of_a_countered_spell`：古いエンジンと mettle-core の試合を誘導して、Test Drain で X ≥ 1 の Test Fireball を打ち消す。遅延誘発が解決した直後のずれを KD-9 が説明する。
  - 負の例：
    - X = 0 の Fireball ではずれが出ない。
    - Test Insight を打ち消したときに、マナ・プールのほかの違いを作ると説明しない。
  - 見分け方：要約のずれで、次の条件をすべて満たすもの。
    - 直前の状態のスタックの一番上が Test Drain の誘発型能力（`triggered == true`）だった。
    - 違いがそのコントローラーのマナ・プールの {C} だけで、mettle-core の方が多い。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: FAIL

- [ ] **Step 3: 道具を作る**

- `synthetic_cards()` は `cards/bloom.yaml` も読む。
- 写しと要約の新しい項目は、新旧とも公開の情報から作る。
  - 古いエンジンの `StackItem.trigger.is_some()` が `triggered`。
  - 遅延誘発の発生源がもういないときは、名前を能力の定義から取る。
- KD-6 の締め方は決めたことの 20 のとおり。`Divergence.new_next_defender` は、新しい側の判断の直前に `defenders_after` から求める。
- known.rs の説明文を、今の KD の形に合わせて直す（E3b の最終レビュー）。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-parity crates/mettle-core
git commit -m "mettle-parity: the E4b card sets and decks, snapshots of trigger and shortcut decisions, triggered stack items in summaries; KD-6 asks mettle-core for the next defender; KD-8 deleted, KD-9 for the X of a countered spell (CR 202.3e)"
```

---

### Task 10: 組 e4b、`mettle dev parity --suite e4b`、出口のゲート、文書

**Files:**
- Modify: `crates/mettle-parity/src/suite.rs`、`src/run.rs`（数え上げ）、`crates/mettle-parity/tests/suite.rs`、`crates/mettle-mtg/src/main.rs`
- Modify: `docs/12 Open Questions.md`、`docs/08 Testing/Testing Strategy.md`、`CLAUDE.md`、`docs/00 Home.md`、`docs/09 Roadmap/Roadmap.md`、この計画の frontmatter と Execution notes
- Test: `src/suite.rs` の `mod tests`、`crates/mettle-parity/tests/suite.rs`

**Interfaces:**
- Consumes: Task 9 のすべて
- Produces:

```rust
// suite.rs
/// The E4b gate: E2's 84 rows with E4b decks; seeds splitmix64(0x2026_E4B0 ^ i).
pub fn e4b() -> Vec<Config>;
/// 30 games in each of E2-smoke's four rows, with E4b decks and the same seed formula.
pub fn e4b_smoke() -> Vec<Config>;
```

- [ ] **Step 1: 落ちるテストを書く**

`src/suite.rs` の `mod tests`：
- `e4b_has_the_e2_rows_with_e4b_decks`：84 個の設定で、試合は 3,460。名前と行の値は E2 と同じで、種だけが `splitmix64(0x2026_E4B0 ^ i)`。
- E3、E3b、E4a、E4b の確かめを1つの補助 `assert_derived_from_e2(e2, derived, seed_base, kind)` にまとめる（決めたことの 20）。

`crates/mettle-parity/tests/suite.rs`：
- smoke の試合を回して説明のつかないずれの一覧を作る部分を、補助 `run_smoke(cards, configs, games)` にまとめる。今の e3、e3b、e4a の smoke のテストもそれを使う。
- `e4b_smoke_has_no_unexplained_divergence`：
  - 説明のつかないずれが 0。
  - `GameReport` の `#[serde(skip)]` の数え上げで、スタックに置いた誘発の数が 0 より大きい。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity suite`
Expected: FAIL

- [ ] **Step 3: 組と CLI を作る**

`mettle dev parity --suite e4b` と `--suite e4b-smoke` は `card_sets_e4b()` を使う。ヘルプの組の一覧に足す。

- [ ] **Step 4: 出口のゲートを回す**

Run（Windows、16 スレッド、バックグラウンドで）：`cargo build --release && ./target/release/mettle dev parity --suite e4b --threads 16`

Expected：
- 3,460 試合で `unexplained: 0`。説明済みの数は KD ごとに報告に出る。
- 説明のつかないずれが出たら、`--only` と `--game` で1つの試合に絞り、superpowers:systematic-debugging で根本の原因を見つけて直す。
- 片方だけがループを見つけるずれなら、決めたことの 18 の手順で鍵を合わせる。
- 古いエンジンが CR に反しているなら、known.rs に足す前に、CR の根拠をこの計画の決めたことに書き足す。

Run：`./target/release/mettle dev parity --suite e4a --threads 16`
Expected：
- `unexplained: 0`。KD-8 はもうない。
- KD-8 で止まっていた2試合が最後まで進むので、判断の数は E4a の 4,744,343 より増える。その数を報告に書く。

Run：`./target/release/mettle dev parity --suite e3b --threads 16`、`--suite e3`、`--suite e2`、`--suite e1`
Expected: どれも `unexplained: 0`。判断の数は E4a の終わりと同じ（E3b 5,168,439、E3a 8,164,813、E2 13,573,681、E1 16,730,467）。

Run（Windows、1 スレッド）：`./target/release/mettle dev parity --suite e2 --only p3-x100-land400-pass300-keep700-concede0-random --threads 1`
Expected: 静かな機械で 2 回測る。同じ機械で測った E3b の終わりの木（64ea875）から 10% を超えて遅くならない。超えたら、測って原因を見つけ、判断の数を変えずに直す。

Run（WSL）：`CARGO_TARGET_DIR=$HOME/mettle-target cargo test --workspace`
Expected: PASS

Run：`cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`./target/release/mettle dev cr-check`、`py -3 -I tools/vault/check_links.py docs`
Expected: すべて通る（リンクの確かめは出力が空）

- [ ] **Step 5: 文書を直す**

- `docs/12 Open Questions.md`：
  - Q55：
    - E4b の項目を、決めたことの 20 のとおりに消すか、E4c〜E4e に移す。
    - 決めたことの 19 の写したものと入れないものを、それぞれ見えるようになる計画とともに足す。
    - E4b の Task 1 で直した E5 の項目（状態起因処理の走査）を消す。
  - Q54：
    - 乗り換えのイベントの対応に足す：
      - `Triggered` がそれを起こした出来事の前にあること。
      - if 節が偽のときの `TriggerRemoved`（決めたことの 9）。
      - `TappedForMana` と `BecameTarget` の記録の仕方。
    - 決めたことの 19 の CR どおりにしたもの（古いエンジンと違うが見えないもの）を足す。
- `docs/08 Testing/Testing Strategy.md`：
  - 組 e4b と e4b-smoke、KD-8 を消したこと、KD-9、要約に足した `triggered`。
  - Task 1 と Task 10 の時間。
- `CLAUDE.md`、`docs/00 Home.md`、`docs/09 Roadmap/Roadmap.md`：
  - E4b が終わり、次は E4c（置換効果と規則の常在型能力）。
  - `mettle dev parity --suite e4b` のコマンドを足す。
  - KD-8 の文を消す。
- この計画の frontmatter を `status: complete` にし、Execution notes にゲートの数を書く。

- [ ] **Step 6: Commit**

```bash
git add crates/mettle-parity crates/mettle-mtg docs CLAUDE.md
git commit -m "mettle dev parity: the E4b gate (107 synthetic cards, triggers and loops) matches the old engine decision by decision"
```

---

## Execution notes

実行中の裁定と、計画の文から離れた所。

- Task 1 の時間。e2 の遅い設定、`--threads 1`、40 試合、判断 313251、`unexplained: 0` は全回同じ。機械は i7-13620H、AC 電源。
  - 前（Step 1、コアを固定しない）：
    - f7a73be：117.0 秒と 117.1 秒
    - E3b の終わりの木 64ea875：103.2 秒と 102.6 秒
    - 要約がビューから作る項目を外す：116.4 秒と 116.3 秒
    - `tokens_off_battlefield` を外す：113.7 秒と 113.5 秒
    - 2回目の `legend_groups` を外す：117.2 秒と 116.7 秒
  - コアを固定しないと、同じバイナリでも時間が 103 秒から 118 秒まで揺れる。E3b の終わりの木は、後で 116.5 秒と 118.6 秒だった。Windows が1本のスレッドを P コアに置くか E コアに置くかで変わる。そこで前と後を、論理プロセッサ 4（P コア、マスク 0x10）に固定し、交互に測った。
  - 後（固定）：
    - この木：85.7 秒と 85.6 秒
    - E3b の終わりの木：104.9 秒と 104.4 秒（この木はこれより 18% 速い）
    - f7a73be：118.3 秒と 118.8 秒
  - 後（固定しない、Step 1 と同じコマンド）：85.3 秒と 85.1 秒
  - Task 1 の後の e4a のゲート（16 スレッド）：3,460 試合、4,744,343 判断、説明済み 47、説明のつかないずれ 0、141.2 秒。判断の数と説明済みの数は E4a の出口のゲートと同じで、そのときは 186.4 秒だった。
- Task 1 の原因。計画の4つの疑いは、どれも小さかった。状態起因処理はぜんぶで 0.24 秒、要約は 2 つ合わせて 8.5 秒だった。時間の大半は、照合のビューの監査にかかっていた。判断ごとに、差分の監査がスナップショットを 12 回作り（3 座席 × 4）、`fork` を 3 回する。`check_rerun` も `fork` を 1 回する。E3b と比べて、計測を入れた木で次の時間が増えていた。
  - スナップショット：37.1 秒 → 46.3 秒。`PlayerView::object` が E4a で大きな `VisibleObject` を作るようになり、オブジェクトごとに `zone_of`（BTreeMap）を 2 回引く。
  - `fork`：3.2 秒 → 6.9 秒。`GameObject` の派生の `clone` が、`SmallVec` を反復子で写す。
  - 要約：6.1 秒 → 8.5 秒。
- Task 1 で、計画の4つのほかに直した所。どれも判断と要約の中身は変えない。
  - `view.rs`：オブジェクトの領域と可視を 1 回だけ引く（`seen`、`seen_in`）。スナップショットは、走査している領域を使い、`VisibleObject` を作らずに `ObjectSnapshot` を作る。
  - `state/objects.rs`：`GameObject` の `Clone` を手で書く。`SmallVec::from_slice` で写す。
  - `runtime.rs`：`GameCards` を `Arc` に入れ、フォークと共有する。テスト用の `cards_mut()` は、`add_card` と `add_creates`（`Arc::make_mut`）に替えた。
  - `SbaTask` は、答えた組を消さずに残す。次に尋ねる組は `groups[kept.len()]`。`SbaTask` の形は同じだが、2つ目以降の伝説の組を待つ状態のハッシュは変わる。固定したハッシュ（`tests/fork.rs`）は変わらない。
- Task 1 の要約は、計画の文から離れた。座席 0 のビューを作らずに要約を作ることはできなかった。コントローラーの裁定：受け入れる。新しい `pub` API を作らない決まりが優先し、差は 0.7 秒だけ。
  - mettle-core には、P/T を読む公開の関数が `PlayerView::object` のほかにない。新しい `pub` API は作らない決まり。
  - 古いエンジンの `combat` は `pub(crate)` で、攻撃とブロックはビューからしか読めない。
  - そこで、両方のエンジンとも、パーマネントごとに座席 0 の `PlayerView::object` を 1 回だけ読み、ほかの値もそこから取る。二重の読み取りはなくした。ビューの項目を作らない時間（116.4 秒）は、f7a73be より 0.7 秒速いだけだった。
- Task 1 Step 3 のコマンド。`cargo test -p mettle-core name_rank invariants` は、cargo がフィルターを 2 つ受け付けないので、`cargo test -p mettle-core -- name_rank invariants` で走らせた。`summaries_are_the_same_as_from_the_view` は今の作り方の特性テストなので、RED の時点でもコンパイルでき、通る。
- KD-10（Task 4 の裁定。known.rs に載せたのは Task 9）。決めたことの 19 の「照合で見えるもの」に足す。L14 にも (21) として足す。
  - 違い：誘発型能力のコントローラーが ChooseTarget を聞かれている間に、ほかのプレイヤーが投了し、その対象の枠の候補をすべて持ち去ることがある。
  - mettle-core はその誘発をスタックから除き、`TriggerRemoved` を記録する（CR 603.3d、800.4a）。古いエンジンは選択肢が 0 個の ChooseTarget を捨て、対象のないまま項目をスタックに残す。
  - Global Constraints は、E4b のカードで見えると分かっているのは KD-9 の1つだけだと書いていた。KD-10 は実行中に見つかった。
- ショートカットの途中の投了（Task 8 の裁定）。L13 と決めたことの 18 の文を正す。
  - 計画の文：RespondShortcut を聞かれている人が投了したら、ショートカットはなくなる。
  - 古いエンジン（kiln `loops.rs:345-374` の `shortcut_step` と `engine.rs:1138-1160`）は、その答える人を飛ばし、次の人に聞くか、ショートカットを終える。捨てるのは、提案者が投了した ProposeShortcut だけ。mettle-core も同じにした。
  - CR からのずれではない（CR 732.2b、800.4a）ので、KD は要らない。
- ループの鍵と、誰が知っているか（Task 8 の修正 1 回目）。ループの鍵は、各オブジェクトを誰が知っているかを含めない。kiln の `loop_hash`（`loops.rs:141-154`）と同じ。決めたことの 18 の除くものの一覧は、これを書き漏らしていた。決めたことの 18 の同値の項が優先する。
- L14 の (9b)、累加アップキープの if 節。Task 9 の狙ったテストは、E4b のプールでずれを見つけなかった。KD-11 はない。
  - Test Hoarder はエンチャントで、E4b のカードには、それを戦場から離せるものがない。プールの取り除く効果はどれもクリーチャーかアーティファクトしか選ばず、コントロールを変えるカードもない。Task 9 のレビュアーがプール全体で確かめた。
  - 計画の「照合で見えない」は推測だった。ここで確かめた。
- Task 8 の時間。ループの確認を足した木を、CPU 4（マスク 0x10）に固定し、木を交互にして測った。
  - Task 8 とその元 44b8d1a：84.25 秒と 84.00 秒（+0.3%）
  - Task 8 と E3b の終わりの木 64ea875：84.7 秒と 104.3 秒（比 0.812）
- Task 9。
  - KD-8 を消した。その番号は使い直さない。
  - KD-2 は、誘発の項目を KD-10 に任せる（誘発は巻き戻さず、除く）。
  - KD-6 は `Game::defenders_after` で狭めた。新しい公開の API はこの読み取り専用の関数1つだけ。
- 計画の Interfaces に書いていないが変えた公開の API（設計 §5.8 の監査のため）。
  - Task 4：`StackItemSnapshot.ability: bool` を `kind: StackItemKind` に替えた（`view.rs`）。`StackItemKind` は Serialize を derive するので、シリアライズしたビューの形が変わる。
- 決めたことの 19 の一覧に足すもの。実行中に見つかったもの。どれも Q54 か Q55 に、見えるようになる計画とともに記録した。
  - 写すもの：
    - CR 103.8a（Task 3）。2人の試合で、両方のエンジンとも最初のターンのドロー・ステップを行い、引くことだけを飛ばす。だから、ドロー・ステップの開始時の誘発は誘発する。E4b のカードに、それを持つものはない（Q55、E4e）。
    - 「その呪文か能力を打ち消す」（Task 6）。その発生源と能力の、一番上のスタックの項目を除く（mettle-core `procs/effect/objects.rs` の `counter`、kiln `effects.rs` の `counter_ability`）。対象にした項目そのものではない。CR 701.6a からのずれ（Q55、E4e）。
    - 答える人が投了した後にショートカットを終えること（Task 8）。投了した人と一緒にオブジェクトが去ったループでも、ループの増減か `LoopDraw` を適用しうる（CR 732.2a、800.4a）。両方のエンジンが同じで、照合では見えない（Q55、乗り換え）。
  - まだ写さないもの：
    - 軍団のサブタイプを持たない軍団への増員（Task 7）。mettle-core はサブタイプを足さない。足すには層が要る（E4d）。kiln は足す（`effects.rs:3540-3549`）。E4b のカードでは起きない（Q55、E4d）。
  - イベントの記録の仕方（Q54 (k)）：
    - `TappedForMana` と `BecameTarget`（Task 6）。mettle-core は、試合のカードがその種類で誘発しうるときだけ記録する。古いエンジンの門は、プール全体の `has_triggers`。`events.rs` の説明を、それぞれのエンジンがすることに書き直した（Task 10）。
- L13 への注（Task 8）。ショートカットのカウンターの増減を、mettle-core は `(ObjectId, CounterKind)` の順に、kiln は `ir::CounterKind` で並べて適用する。カウンターの増減が複数あると、イベントの順が違いうる。合成のカードにカウンターで誘発するものはないので、まだ見えない（Q55）。
- KD-6 (ii) の `extra <= shown` は、正確な数にしない（決めたことの 20）。攻撃クリーチャーが去る前に宣言したブロックの数が、要約にも出来事にもないため。Q55 から消した。
- Task 10 の実装。
  - 補助 `run_smoke(cards, configs, games)` は、smoke の試合を 2 スレッドで回し、試合の数と、説明のつかないずれが 0 であることを確かめて、報告を返す。e3、e3b、e4a、e4b の smoke のテストが使う。
  - スタックに置いた誘発の数は `GameReport.triggers_stacked`（`#[serde(skip)]`）。判断と判断の間で、要約のスタックの誘発の項目が増えた数を足す。間に置かれて解決したものは数えない。
  - 補助 `assert_derived_from_e2` の `kind` は `fn(u64) -> DeckKind`。土地の割合から各組のデッキを作る。
- Task 10 の判断の上限（コントローラーの裁定）。
  - e4b-smoke の debug のテストは 24 分たっても終わらなかった。release で回した e4b-smoke も終わらなかった。
  - 原因：Test Mirror（あなたがライフを得るたび、各対戦相手は 1 点のライフを得る）を何人かが持つと、誘発がスタックに積み上がり続ける。判断 4〜5 回ごとに、スタックの項目が 1 つ増える。両方のエンジンのループの鍵はスタックを含むので、鍵は繰り返さず、ループは見つからない。ターンが終わらないので、ターンの上限も効かない。
  - 1 つ目：e4b-smoke の `p4-c40-land400-concede0-greedy` の試合 2。36 ターン目、P0 のアップキープ。Test Mirror は P0 が 1 つ、P2 が 2 つ持つ（P1 と P3 は負けている）。スタックの項目は、判断 4,000 で 513、8,000 で 1,313、40,000 で 7,707。OrderTriggers は 7,712 回。
  - 2 つ目：e4b のゲートの `p5-c40-land400-concede0-greedy` の試合 39（種 0xb811e0cd073a0cc1）。30 ターン目の戦闘前メイン・フェイズ。Test Mirror は P2、P3、P4 のもの。判断 30,000 でスタックの項目は 7,104。
  - 裁定：照合の道具だけに、試合ごとの判断の上限を入れる。どちらのエンジンも変えない。
    - `GameSpec` と `Config` の `max_turns` の隣に `max_decisions` を足す。組のすべての行で既定の値 `DEFAULT_MAX_DECISIONS`（裁定では 30,000）。smoke の行は別の値も持てる。
    - 上限に達した試合は、ずれがなければそこで止まる。結果は `capped at 30000 decisions` のような形。合格と数えるが、隠さない。報告の合計の行の `N capped`、試合ごとの `capped (no divergence)` の行、JSON の `capped` と `capped_games` に出る。
    - 上限が終わらない試合だけに効くことを確かめる：e4a、e3b、e3、e2、e1 のゲートで capped が 0 で、判断の数が前と同じ。どれかの試合が上限に達したら、既定の値を上げて、その組を回し直す。
  - 既定の値を 60,000 に上げた（裁定の手順のとおり）。
  - e4b の行の上限は 30,000（`E4B_MAX_DECISIONS`、コントローラーの2つ目の裁定）。60,000 では、終わらない試合1つのためにゲートが 813 秒かかった。30,000 は e4b で終わる試合の一番長いもの（11,945）の 2.5 倍。e1〜e4a は 60,000 のまま。kiln は固定で、mettle-core は判断ごとにそれに合わせるので、それらの試合の長さは変わらず、21% の余りも減らない。
    - 30,000 では、e4a、e3b、e3 の capped は 0 で、判断の数も前と同じだった。e2 は 5 試合、e1 は 149 試合が上限に達した。どれも終わる試合で、ずれはなかった。
    - 上限に達した設定を、上限 1,000,000 で回し直した。終わる試合の一番長いものは、e1 の `p5-x100-pass500-keep700-concede0` の試合 18 で 49,606 判断。e2 では `p5-x100-land600-pass700-keep700-concede0-random` の試合 28 で 31,454 判断。
    - 100,000 にしなかったのは、終わらない試合の判断ごとの手間がスタックとともに増え、上限の 2 乗ほどで時間が延びるため。30,000 で約 100 秒かかった e4b の試合が、100,000 では 20 分ほどになると見積もった。
    - 報告は、上限に達しなかった試合の一番長いものも出す（`largest game not capped`、JSON の `largest_not_capped`）。上限までの余りが見える。
  - e4b-smoke の行の上限は 10,000（`E4B_SMOKE_MAX_DECISIONS`）。
    - 上限 30,000 では、debug の `cargo test` の e4b-smoke のテストが 7.5 分（452 秒）たっても終わらず、止めた。10,000 では 86.9 秒（全体 88 秒）。
    - e4b-smoke で終わる試合の一番長いものは 2,836 判断（`p4-c40-land400-concede0-greedy` の試合 20）。テストは、上限に達した試合がちょうど1つ（試合 2）であることを確かめる。
- 決めたことの 19 の写すものに足す（Task 10）。スタックに積み上げ続ける強制のループ。
  - 両方のエンジンのループの鍵がスタックを含むので、ループは見つからず、ターンが終わらない。CR 104.4b と 732.4 では、このゲームは引き分け。
  - mettle-core は決めたことの 18 でこれを写す。両方のエンジンが同じなので、照合では見えない。
  - 乗り換えの後に、mettle-core で直す。スタックの深さを見ないループの確かめか、実行時の守りを入れる（Q55）。
  - シミュレーションは、乗り換えの後にその守りが要る。ターンの上限では、終わらないターンを止められないため（Q55）。
- Task 10 のゲート（release、16 スレッド。上限は e4b が 30,000、ほかが 60,000）。
  - e4b：3,460 試合、4,441,992 判断、説明のつかないずれ 0、capped 1（`p5-c40-land400-concede0-greedy` の試合 39）、283 秒。
    - 説明済み 41：KD-1 4、KD-2 1、KD-5 35、KD-9 1。KD-3、KD-4、KD-6、KD-7、KD-10 は 0。
    - 結果：勝ち 3,407、引き分け 11、none 41（説明済みのもの）、capped 1。
    - 判断の種類：`OrderTriggers` 3,228、`ProposeShortcut` 17、`RespondShortcut` 69。
    - 上限 60,000 のときは 4,471,992 判断、813 秒で、ほかの数は同じだった。813 秒の大半は capped の試合にかかった。
  - KD-9 は Summary の形でだけ出た。Decision の形は出なかったので、KD-9 は広げない（引き継ぎの B7）。
  - e4a：4,749,739 判断、説明済み 45（KD-1 6、KD-5 38、KD-7 1）、142 秒。KD-8 で止まっていた2試合が最後まで進むので、E4a の出口の 4,744,343 より増えた。
  - e3b 5,168,439 判断（KD-1 8、172 秒）、e3 8,164,813 判断（KD-1 10、KD-2 1、KD-4 1、332 秒）、e2 13,573,681 判断（KD-1 15、695 秒）、e1 16,730,467 判断（KD-1 8、838 秒）。
    - どれも説明のつかないずれ 0、capped 0。判断の数と説明済みの数は E4a の終わりと同じ。
    - e4a、e3b、e3 は上限 30,000 で回した。どの試合も 30,000 に届かないので、60,000 でも同じになる。
  - 上限に達しなかった試合の一番長いもの：e1 49,606、e2 31,454、e3 26,197、e3b 12,758、e4a 12,685、e4b 11,945 判断。
  - e4b-smoke：上限 10,000 の debug のテストが通る（説明のつかないずれ 0、capped 1、スタックに置いた誘発は 0 より多い）。上限 30,000 の release の実行では、120 試合、108,767 判断、説明済み 1（KD-1）、capped 1 だった。
- Task 10 の時間。e2 の遅い設定（`--threads 1`、40 試合、判断 313,251 は全回同じ）を、CPU 4（マスク 0x10）に固定し、木を交互にして測った。この木は 84.5 秒と 84.4 秒、E3b の終わりの木 64ea875 は 104.2 秒と 103.6 秒（比 0.813）。予算の 10% の内に収まる。
- Task 10 の WSL。WSL の `CARGO_TARGET_DIR=$HOME/mettle-target cargo test --workspace` は通った（失敗 0、232 秒）。Windows の `cargo test --workspace` も通った（810 個、失敗 0、275 秒）。
