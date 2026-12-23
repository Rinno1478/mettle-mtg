---
type: plan
status: complete
tags: [engine, fork]
updated: 2026-12-23
---

# エンジンのコアの作り直し E4d「継続的効果と層」 実装計画

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `mettle-core` に継続的効果（CR 611）と層（CR 613）を入れる。入れるものは次のとおり。
- 層の計算：コピー（第1層）、タイプ（第4層）、能力（第6層）、基本の P/T を決める（第7b層）、修整とカウンター（第7c層）、依存関係（CR 613.8）
- 効果が作る継続的効果と、その期間：修整、キーワードを与える、コントロールを得る（第2層）、クリンナップでの終わり（CR 514.2、514.3a）
- オーラと装備品：付けること、エンチャントの対象、装備、付くことの状態起因処理（CR 704.5m、704.5n）
- コピー：トークンのコピー（CR 707.2、707.9）、呪文のコピーと新しい対象（CR 707.10、115.7d）
- 保護と振り返りを、層の後の特性で判定する（CR 702.16、603.10a）

E4c の 119 枚に合成の IR カード 12 枚を加えた 131 枚のデッキで、古いエンジンと判断ごとに一致させる。

**Architecture:**
- **特性は、戦場全体をまとめて計算する**（古いエンジンの手順。N2）。結果 `LayerState` は `Runtime` のキャッシュに置き、状態を変えると捨てる。層の常在型能力も継続的効果もないゲームでは何もしない（設計 §5.6）。
- **`Chars` が層の後の特性を返す。** 規則のコードは今までどおり `Game::chars` だけを読む。読む所を変えずに、層が全部の規則に届く（設計 §5.4）。
- **継続的効果は状態の部品 `Continuous` に置く。** コントロールは古いエンジンと同じくオブジェクトの値に持ち、効果は戻すために覚える。
- **付けることはオブジェクトの値 `attached_to` に持つ。** 付くことの正しさは状態起因処理が調べる。
- **照合は古いエンジンの順を写す**（設計 §4.2 の B1）。CR に反し照合で見えるものは KD-12、KD-13、KD-14 にする。

**Tech Stack:** Rust 1.99.1 のワークスペース。mettle-core の依存は変えない（serde、smallvec、thiserror、rand_chacha 0.10、rand_core 0.10、mettle-types、mettle-cards）。mettle-parity の依存も変えない。

**Spec:** `docs/superpowers/specs/2026-12-09-engine-core-design.md` の §5.10 の 4 の4つ目の部分。次の節に従う。
- §5.4 の「特性はすべての領域で計算できる形にする」「領域の移動とオブジェクトの生成は1本の流れにする」「プレイヤーの規則の問い合わせと、フィルターの判定は1つずつにする」
- §5.2 の部品の表（継続的効果、オブジェクト）
- §5.6 のキャッシュ（はじめから計算した値と一致することを不変条件で確かめる）
- §6、§7

関係する計画は次のとおり。
- E4a の計画 `docs/superpowers/plans/2026-12-16-engine-e4a-creatures-combat.md`：決めたことの 1（E4 の分け方。この計画の決めたことの 1 で分け直す）、K1〜K11 は引き続き有効。
- E4b の計画 `docs/superpowers/plans/2026-12-21-engine-e4b-triggers-loops.md`：決めたこと、L1〜L14、Execution notes は引き続き有効。
- E4c の計画 `docs/superpowers/plans/2026-12-22-engine-e4c-replacement-statics.md`：決めたこと、M1〜M14、Execution notes は引き続き有効。
- E3b（J1〜J13）、E3a（H1〜H16）、E2（G1〜G12）の計画。

E4d に回った課題は `docs/12 Open Questions.md` の Q55（「E4d」の項目と E4c の最終レビューの Minor 7）と Q47 にある。

## Global Constraints

- ADR-0004：判断の状態機械。
  - エンジンは合法な選択肢だけを出し、CR がプレイヤーに与える選択を黙って自動で決めない。断る選択肢は 0 番（設計 §3、§5.5）。
  - 選択肢が1つの判断は、古いエンジンと同じにする。たとえば次のとおり。
    - オーラの対象、装備の対象、呪文を対象にする誘発の対象は、候補が1つでも聞く（N11、N12、N15）。
    - 新しい対象を選ぶ判断は、ほかに選べる対象がなければ聞かない（N15）。
    - 層の計算は判断を出さない。同時のタイムスタンプ（CR 613.7m）も聞かない（N4）。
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
- 公開する API は、この計画の Interfaces に `pub` と書いたものと、E1〜E4c のものだけ（設計 §5.8）。
  - 状態の部品の項目は非公開にし、部品の外からは部品の `pub(crate)` の関数でしか変えない（設計 §5.2）。
  - 状態のハッシュは derive で取る。
- `Game` は `Send + Sync` のまま（`SharedView` が `Arc<Game>` を持ち、テストが確かめている）。だから層のキャッシュは `std::sync::OnceLock` に置く（決めたことの 5）。
- 実行中に文字列を比べない。層の効果の種類、サブタイプ、キーワード、カードの名前の順は `lower` と `GameCards` で求めた値にする（設計 §5.3）。
- 二重の実装をしない（設計 §6 の 5）。
  - 特性を読むのは `Game::chars` だけ。層の計算の中だけは、計算途中の特性 `Characteristics` を読む（決めたことの 4）。
  - フィルターの判定は `Game::matches` と、その特性の部分 `Characteristics::fits` の1組。層のフィルターも同じ `fits` を使う。
  - 戦場に出ることは `move_object_with` を、トークンの生成は `create_tokens` と同じ手順（E4c の決めたことの 6）を通す。トークンのコピーも同じ手順を通す。
  - 保護の判定は `Game::protected_from` の1つ（決めたことの 13）。
- カードの書き方（IR、`cards/defs` の YAML、シナリオの形）は変えない。
  - mettle-core のテストと mettle-parity は合成のカードだけを使う。
  - WotC、Scryfall、MTGJSON の内容はコミットしない。
- 古いエンジンの振る舞いのうち、CR に反し、照合で見えるものはまねない。
  - `crates/mettle-parity/src/known.rs` に、CR の根拠と再現するテストとともに載せる（設計 §5.9）。
  - E4d のカードで見えると分かっているものは KD-12、KD-13、KD-14 の3つと、KD-11 の広がり（決めたことの 15）。ほかにゲートで見つかったら、Task 9 の手順で足す。
  - 照合で見えない違いは、決めたことの 15 に書き、Q54 か Q55 に、それが見えるようになる計画とともに記録する（Task 9）。
- Accepted の ADR と矛盾させない。
  - vault の文書は frontmatter（`type`、`status`、`tags`、`updated`）と `[[リンク]]` を守る。
  - 見つけたことは `docs/12 Open Questions.md` に書く。
- `lower` の拒否の理由は `(plan E4)` のままにする（E4a の決めたことの 1）。
- 速さ：E4d の終わりで、e2 の遅い設定（`p3-x100-land400-pass300-keep700-concede0-random`、`--threads 1`）が、同じ機械で測った E3b の終わりの木（64ea875）より 10% を超えて遅くならないこと（Task 9）。
- ブランチ `feat/engine-e4d` を、PR #6（E4c）がマージされていれば `main` から、まだなら `feat/engine-e4c` から切り、タスクごとにコミットする。
  - push と PR は、ユーザーが頼んだときだけ行う。
  - コミットメッセージの最後に `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` を付ける。

## Review Focus

- **盗んだ人の投了。** 3人の試合で、P1 が自分のターンに Test Usurper で P2 の Test Bear のコントロールを得た後、P1 が投了する。
  - 期待：
    - P1 にコントロールを与える効果は終わり、Bear は P2 のコントロールに戻る（CR 800.4a）。追放されない。
    - P1 がオーナーのもの（Usurper）はゲームを離れる。試合はほかの2人で続く。
  - テスト：Task 4 の `a_thiefs_concession_returns_control_at_once`。
- **キャッシュが古くなること。** Test Anthem が戦場を離れた直後や、Test Growth の修整がクリンナップで終わった直後に、P/T を読む。
  - 期待：その次に読む値が、もう修整を含まない。状態を変えたらキャッシュは捨てられ、キャッシュの値はいつも、はじめから計算した値と同じ（設計 §5.6）。
  - テスト：Task 3 の `the_cache_follows_an_anthem_leaving`、Task 4 の `growth_ends_in_cleanup`。
- **同時に終わる2つの盗み。** P1 の Test Bear を、同じターンに P2 が、次に P3 が「ターン終了時まで」得る。
  - 期待：クリンナップで両方が終わると、Bear は P1 に戻る（CR 613.1b、611.2a）。古いエンジンは P2 に戻す（N10）。
  - テスト：Task 4 の `two_steals_ending_together_return_to_the_first_controller`。
- **修整されたもの、コピーのコピー。**
  - Test Growth を受け、+1/+1 カウンターを持つ Test Bear を Test Reflection でコピーする。
  - 期待：トークンは Bear の印刷の値と速攻だけを持ち、修整もカウンターも写さない（CR 707.2）。そのトークンをもう一度コピーすると、例外の速攻も写る（CR 707.9b）。
  - テスト：Task 6 の `a_token_copy_takes_copiable_values_only`、`a_copy_of_a_copy_keeps_the_exception`。
- **オーラの対象が消える、付いたクリーチャーが死ぬ。**
  - 期待：
    - Test Blessing の対象が対応で戦場を離れたら、Blessing は解決せず墓地へ（CR 608.3b）。
    - Blessing と Test Sword が付いたクリーチャーが死ぬと、Blessing は次の状態起因処理で墓地へ（CR 704.5m）、Sword は戦場に残り何にも付いていない（CR 704.5n）。
  - テスト：Task 5 の `blessing_whose_target_left_does_not_resolve`、`a_dead_host_drops_its_aura_and_equipment`。

---

## 決めたこと（設計がこの段階について決めていないこと）

1. **E4d の範囲と、E4 の分け直し。**
   - 入れるもの：
     - 層の計算（第1、4、6、7b、7c 層と依存関係）と、それを読む `Chars`
     - 効果が作る継続的効果（修整、キーワードを与える、コントロールを得る、増員のサブタイプ）と、その期間、クリンナップ（CR 514.2、514.3a）
     - オーラ（唱えて付けるもの）、装備品、付くことの状態起因処理
     - トークンのコピー、呪文のコピーと新しい対象
     - 保護と振り返りを層の後の特性で判定すること
     - Q55 の E4d の項目のうち、決めたことの 16 で入れるとしたもの
   - E4a の決めたことの 1 は、E4d に「フェイズ・アウト、プレイヤーの規則、層で与えられた瞬速」も入れていた。これらを使う合成のカードは、ほかの計画の機能も要る（決めたことの 2）。だから E4 の残りを次のように分け直す（E4a の決めたことの 1 は、分け方を決め直すことを認めている）。
     - **E4d「継続的効果と層」**（この計画）
     - **E4e「プレイヤーの規則と覚えた追放」**：プレイヤーの規則（常在型能力と効果）、フェイズ・アウト、覚えた追放、「出るに際して選ぶ」と再開できる移動（Q47）、効果で戦場に出るオーラの付け先（CR 303.4f）、層で与えられた瞬速、E4c の最終レビューの残り（Minor 4a、4b、5、T5 a、R-a）。カードは Test Sentinel、Test Scepter、Test Mimic、Test Overseer、Test Shelter。
     - **E4f「統率者と実在のカード」**：E4a の決めたことの 1 の E4e の中身（統率者、実在のカード、乗り換えの前の残り）。カードは Test Commander、Test Titan、Test Partner Red、Test Partner Blue、Test Tower、Test Guardianship。
   - Roadmap、Home、CLAUDE.md、Q47、Q55 の「E4e」を、この分け方に書き直す（Task 9）。
   - `lower` の拒否の理由は、E4 が終わるまで `(plan E4)` のままにする。
2. **E4d のカードは 131 枚。** 新しいプールの DefId は次の順に 0〜130。
   - 0〜118：E4c の 119 枚（同じ順）。
   - 119〜130：`tests/fixtures/synthetic-ir-cards.yaml` の次の 12 枚を、ファイルの順に。
     - Test Growth、Test Moon、Test Crypt、Test Humbler、Test Opal、Test Anthem
     - Test Reflection、Test Echo Mage、Test Usurper、Test Blessing、Test Sword、Test Rally
   - 131 以降：トークンの定義。Treasure、Clue、Beast Token、Zombie Army Token、Copy token の順。
     - Copy token は、トークンのコピーの入れ物の定義（決めたことの 11）。`Eff::CreateTokenCopy` を持つカードがプールにあるときだけ足す。
   - 古いエンジンのプールでは、トークンの定義は作るカードの直後に置き、Copy token は `create_token_copy` を持つ最初のカードの後に置く（N14）。照合は `old_ids` で名前の対応を取る（Task 8）。
   - E4d に入れないカード：
     - Test Sentinel：発生源の最後の情報と、各ターンの最初の呪文の数え方が要る（E4e）。
     - Test Scepter、Test Overseer：覚えた追放とプレイヤーの規則が要る（E4e）。
     - Test Mimic：「出るに際して」のコピーと「対象になったとき」の誘発が要る（E4e）。
     - Test Shelter：プレイヤーの規則とフェイズ・アウトが要る（E4e）。
     - 統率者の 6 枚（E4f）。
   - E4c までの組（`e3`、`e3b`、`e4a`、`e4b`、`e4c` など）は今のカードのまま変えない。
3. **層の計算は古いエンジンの手順を写す**（CR 613。N2〜N5）。
   - 計算するのは戦場のオブジェクトだけ（N1）。ほかの領域のオブジェクトは印刷の特性を持つ。CR 613.1 はすべての領域に当てるが、E4d のカードには、戦場以外のオブジェクトの特性を変える効果がない。Q55 に書く。
   - 順：
     1. 第1層：保存したコピーの効果を、タイムスタンプの順に当てる。後のコピーが前のコピーを丸ごと置き換える（CR 613.2a、707.2）。
     2. 生きている効果を集める（第1層の後の能力から。N2 の 4）。保存した効果（コピーとコントロールを除く）と、戦場の各オブジェクトの層の常在型能力。タイムスタンプで安定に並べる。
     3. 第4層、第6層、第7b層、第7c層の順に、まだ当てていない候補から1つずつ選んで当てる。候補が残らなくなったら次の層へ。
     4. 第7c層の後に、カウンターを足す（CR 613.4c）。
   - 候補の選び方（N3）：
     - 第4層と第6層では、ほかのどの候補にも依存しない候補のうち、タイムスタンプが一番早いもの（CR 613.8b）。どれもほかに依存するときは、一番早い候補。1つ当てるごとに選び直す（CR 613.8c）。
     - 第7b層と第7c層では、タイムスタンプの順だけ。
   - 依存（N3 の `depends_on`）：まだ当て始めていない常在型能力 a が、候補 b に依存するのは、b を当てると次のどちらかが変わるとき（CR 613.8a）。
     - a の発生源が a の能力を持つかどうか
     - b が当たるオブジェクトについて、a の層のフィルターに合うかどうか
   - 常在型能力の効果が生きているのは、発生源が戦場にあり、今の計算途中の特性で、その能力をまだ持つとき（N3 の `exists`）。当て始めた効果は、後の層で発生源が能力を失っても当て続ける（CR 613.6）。
   - 当たる集合：保存した効果は作ったときに決めた集合（CR 611.2c）。常在型能力は、初めて当てる層で、そのときの計算途中の特性にフィルターを当てて決め、後の層では同じ集合を使う（CR 613.6）。
   - 古いエンジンの依存関係の判定は CR 613.8a の一部だけを見る（N17 の (b)）。E4d のカードで依存が起きるのは Test Moon と Test Crypt の組だけで、両方が同じ結果になる。Q55 に書く。
4. **特性の形。**
   - `Characteristics`：層の計算途中と結果の特性。
     - `card: DefId`、`face: u8`：第1層の後の定義（コピーなら写した定義。CR 707.2）
     - `types: u16`、`supertypes: u8`、`subtypes: SmallVec<[u32; 4]>`（並べたもの）、`colors: Colors`
     - `abilities: bool`：`card` の印刷の能力をまだ持つか（能力を失う効果と、基本土地タイプを置き換える効果で偽になる。CR 613.1f、305.7）
     - `intrinsic: SmallVec<[ManaType; 1]>`：層が与えた基本土地タイプのマナ能力（CR 305.6）
     - `keywords: Keywords`：キーワードの印（印刷のもの、コピーの例外、与えられたもの）
     - `power: Option<i32>`、`toughness: Option<i32>`：第7c層までの値。カウンターは含めない
   - `LayerState { changed: Vec<(ObjectId, Characteristics)> }`：層の効果が1つでも当たった戦場のオブジェクト。ObjectId の順。
   - `Chars` は `layered: Option<&Characteristics>` を持つ。
     - `None`：今までどおり、オブジェクトの面の印刷の特性。
     - `Some`：その値を読む。`def` は `Characteristics::card` の面。
     - 能力の一覧（`activated`、`triggered`、`statics`、`replacements`、`protection`）は、`abilities` が真なら `card` の印刷のもの、偽なら空。
     - `mana_abilities` は、`abilities` が真なら印刷のもの、それに `intrinsic` のマナ能力を続ける（プールの表 `CardPool::intrinsic(ManaType)`）。だから戻り値は、スライスから反復子に変える。
     - `power`、`toughness` は、層の値にカウンターを足す（今と同じく、値がなければ `None`）。
     - `def_id()` と `ability(slot)` は第1層の後の定義を使う。`activated_ability(r)`、`mana_ability(r)` は `r.card` を第1層の後の定義と比べる。
   - フィルターの特性の部分は1つの関数 `Filter::fits_chars` にする。`Chars::fits` と `Characteristics::fits` の両方がそれを呼ぶ（一つのフィルターの判定）。`this`、`other`、`attached` は `Game::relation_fits` の1つで判定し、`Game::matches` と層のフィルターの両方が呼ぶ。
   - `counter_pt` の値があふれたら、0 でなく i32 の端に寄せる（Q55）。
5. **キャッシュ。**
   - `Runtime` のキャッシュに `layers: OnceLock<Arc<LayerState>>` を置く。`Game::chars` は、戦場のオブジェクトについて、速い道でなければ `get_or_init` で計算して読む。
   - 速い道：試合のカードに層の常在型能力がなく（`StaticKinds::LAYERS` が立っていない）、コントロール以外の保存した効果もないとき。このとき `Chars` は今までどおり。
   - `Game::state_mut()` がキャッシュを捨てる（`OnceLock::take`）。状態を変える道は `state_mut()` だけなので（`procedure_mut()` は特性を変えない）、キャッシュはいつも今の状態から計算した値になる。
   - 層の計算は `Game::chars` も `Game::matches` も呼ばない（`OnceLock` に入り直すと止まる）。層の常在型能力が条件を持つことを `lower` が拒否する（決めたことの 7）ので、計算は状態とプールだけを読めば済む。
   - 不変条件：キャッシュが埋まっていれば、はじめから計算した値と同じ（設計 §5.6）。
   - 複製（`fork`）はキャッシュを写す（`Arc`）。
   - 変わった所だけ直すキャッシュは E5 で作る（設計 §5.6）。
6. **継続的効果の状態と、タイムスタンプ。**
   - `Continuous { timestamp: u64, effects: Vec<ContinuousEffect> }`。`effects` は作った順（タイムスタンプの順）。
   - `ContinuousEffect { timestamp: u64, affected: SmallVec<[ObjectId; 1]>, effect: LayerEffect, duration: Duration }`
   - `LayerEffect`：
     - `Copy(CopyValues)`：第1層。`CopyValues { card: DefId, keywords: Keywords }`（写す定義と、例外で得るキーワード。CR 707.9a）
     - `Control { to: PlayerId, from: PlayerId }`：第2層。戻すためだけに覚える（決めたことの 9）
     - `AddSubtype(u32)`：第4層（増員。CR 701.47a）
     - `GrantKeywords(Keywords)`：第6層
     - `ModifyPt { power: i32, toughness: i32 }`：第7c層
   - `Duration`：`EndOfTurn`、`Permanent`。
   - タイムスタンプは1つの数え方を使う（`Continuous::next_timestamp`。N4）。
     - オブジェクト：領域に入るとき（CR 613.7d。今のまま）。
     - オーラと装備品：別のオブジェクトに付くたびに新しく（CR 613.7e、701.3c）。古いエンジンは付けても変えない（N4）。E4d で付くものの効果は第7c層の修整だけで、順で結果が変わらないので、照合では見えない。
     - 常在型能力の効果：発生源のオブジェクトのもの（CR 613.7a）。
     - 呪文や能力の解決が作る効果：作るとき（CR 613.7b）。トークンのコピーは、トークンのタイムスタンプの後に、コピーの効果のタイムスタンプを取る。
   - 戦場を離れたオブジェクトの効果は、すぐには消さない。クリンナップとプレイヤーがゲームを離れるときに、当たるオブジェクトがどれも残っていない効果を消す（古いエンジンと同じ。N8）。ループの鍵がこれを含むため（決めたことの 17）。
7. **定義と変換。**
   - `FaceDef` に次を足す。
     - `layers: Vec<LayerStaticDef>`：層の常在型能力。`LayerStaticDef { slot: AbilitySlot, parts: Vec<LayerPart> }`、`LayerPart { affected: Filter, change: LayerChange }`
     - `enchant: Option<TargetKind>`：エンチャントの対象（CR 702.5a、303.4a）
   - 装備（CR 702.6a）は `ActivatedDef` にする。番号は `Keyword(n)`（印刷の能力と基本土地タイプの後、ストーム、累加アップキープ、装備、護法の順。E4b の L1）。コストはキーワードのコスト、ソーサリーの時期だけ、対象は「あなたがコントロールするクリーチャー」、効果は `Eff::Attach`。Test Sword の装備は `Keyword(2)`。
   - `lower` が変換するもの（それ以外は拒否する）：

| IR | 変換先 | 条件 |
| --- | --- | --- |
| `static: land_type { affected, land_type, replace }` | `LayerChange::LandType { subtype, mana, replace }` | `land_type` が土地タイプ。基本土地タイプなら `mana` はそのマナ（CR 305.6） |
| `static: add_types { affected, types }` | `LayerChange::AddTypes(u16)` | `subtypes` が空 |
| `static: lose_all_abilities { affected }` | `LayerChange::LoseAllAbilities` | — |
| `static: set_base_pt { affected, power, toughness }` | `LayerChange::SetBasePt { power, toughness }`（`BasePt::Fixed(i32)` か `BasePt::ManaValue`） | — |
| `static: pump { affected, power, toughness }` | `LayerChange::Pump { power, toughness }` | — |
| `static: multi [..]` | 1つの `LayerStaticDef` の `parts`（書いた順） | 中身がどれも上の5つ |
| `keyword: enchant(k)` | `FaceDef::enchant` | `k` が `object` のフィルター |
| `keyword: equip([cost])` | `ActivatedDef`（上） | コストが1つ |
| 効果 `pump { what, power, toughness }` | `Eff::Pump { what, power, toughness }` | — |
| 効果 `gain_keyword { what, keyword }` | `Eff::GainKeywords { what, keywords }` | キーワードに印がある |
| 効果 `gain_control { what, until_end_of_turn }` | `Eff::GainControl { what, until_end_of_turn }` | `to` がない |
| 効果 `create_token_copy { of, except }` | `Eff::CreateTokenCopy { of, keywords }` | `except` は印のあるキーワードの能力だけ。`remember` がない |
| 効果 `copy_spell { what, new_targets }` | `Eff::CopySpell { what, new_targets }` | `count` と `controller` がない |
| フィルター `not_subtypes`、`attached` | `Filter::not_subtypes`、`Filter::attached` | — |
| 常在型能力のフィルターの `other` | `Filter::other`（発生源を除く） | — |

   - 拒否するもの（理由の文字列は `(plan E4)` で終わる）：
     - 条件を持つ層の常在型能力（`a layer static ability with a condition (plan E4)`。決めたことの 5）
     - 層のフィルターの `owner`、`zone`、`named`（古いエンジンの層は見ない。N3。`a layer filter on {words} (plan E4)`）
     - 上の表にない層の常在型能力（`grant`、`remove_types`、`grant_escape` など。E4d のカードが使わない）
     - `add_types` の `subtypes`、コピーの例外の `types`、`subtypes`、`not_legendary`、`counters` と、キーワードでない能力
     - `gain_control` の `to`、`copy_spell` の `count` と `controller`、`exchange_control`、`become`、`return_attached`、`enter_as_copy`（E4e）
   - `StaticKinds::LAYERS`（`1 << 7`、最後の空きの印）：試合のカードに層の常在型能力があること。
   - プールに、基本土地タイプごとのマナ能力の表 `CardPool::intrinsic(ManaType) -> &ManaAbilityDef` を置く（`slot` は `Engine(BasicLandMana(t))`。今の基本土地の焼き込みと同じ形）。
   - プールの Copy token：名前 "Copy token"、トークン、クリーチャー、0/0、無色、能力なし（N14）。`CardPool::copy_token() -> Option<DefId>`。
8. **期間とクリンナップ。**
   - クリンナップ（CR 514）：
     1. 手札を捨てる（CR 514.1。今のまま）
     2. ダメージを取り除き、「ターン終了時まで」の効果を終える（CR 514.2。同時。今の `clear_damage` の直後）。当たるオブジェクトが残っていない効果もここで消す（決めたことの 6）。
     3. 状態起因処理が行われるか、誘発がスタックに置かれるのを待っていれば（CR 514.3a）、状態起因処理と誘発の後にアクティブ・プレイヤーが優先権を得る。全員がパスしてスタックが空になると、もう一度クリンナップ・ステップが始まる（N8）。
   - 3 の判定 `sba_would_act()` は、状態起因処理を集める純粋な関数を、行う関数と分けて作る（同じ判定を2つ書かない）。
   - コントロールの効果が終わったときのコントロールは、決めたことの 9。
9. **コントロール**（CR 613.1b。N10）。
   - コントロールは `GameObject::controller` に持つ（古いエンジンと同じ）。`GameState::set_controller(id, p)` だけが変える。
     - 変わったときだけ `control_since` を今のターンにする（CR 302.6）。
     - 変わったとき、戦闘から取り除く（CR 506.4）。古いエンジンは取り除かない（N10）。E4d のカードでコントロールを得るのは Test Usurper（とそのコピー）の、ソーサリーの時期に出たときの誘発だけなので、照合では見えない。
   - `Eff::GainControl`：集合の各オブジェクトに `Control { to: 能力のコントローラー, from: 今のコントローラー }` の効果を1つずつ作り、コントロールを変える。期間は `until_end_of_turn` なら `EndOfTurn`、でなければ `Permanent`。出来事は記録しない（N10）。
   - 効果が終わったときのコントロール：残るコントロールの効果のうち、一番新しいものの `to`。残らなければ、終わる効果のうち一番古いものの `from`（その前のコントローラー）。
     - 古いエンジンは、終わる効果ごとにその `from` に戻し、最後のものが残る（N10）。2人が同じターンに同じものを得たときだけ違う（Review Focus）。E4d のカードでは、Test Echo Mage が Test Reflection をコピーして2体の Usurper のコピーを作る場面でしか起きない。ゲートで見つかったら Task 9 の手順で KD にする。
   - プレイヤーがゲームを離れるとき（CR 800.4a）：そのプレイヤーがオーナーのものが離れた後、そのプレイヤーにコントロールを与える効果をすべて終え（期間を問わない）、それでもコントロールしているものを追放する（古いエンジンの順。N10）。
     - 不変条件：ゲームを離れたプレイヤーがコントロールするパーマネントはない。
10. **オーラと装備品**（CR 303.4、301.5、701.3。N11〜N13）。
    - `GameObject::attached_to: Option<ObjectId>` を、付いている側（オーラ、装備品）に持つ。付けるのは `GameState::set_attached(id, host)` だけ。
      - 別のオブジェクトに付けると、新しいタイムスタンプを得る（CR 701.3c、613.7e）。
      - 今付いているものにもう一度付けると、何もしない（CR 701.3b）。古いエンジンは `Attached` を記録し直す（N12）。出来事は照合で比べないので見えない。Q54 に書く。
      - 付き先が戦場を離れても、すぐには外さない。次の状態起因処理が外すか墓地に置く（古いエンジンと同じ時期。N13）。
    - オーラを唱える：対象は `enchant` の1つ（CR 303.4a）。合法な対象がなければ唱えられない。判断は E2 からある `ChooseTarget`（候補が1つでも聞く）。
    - オーラの呪文の解決（CR 608.3b、608.3c）：対象が不正なら解決せず（`DidNotResolve`）、オーナーの墓地へ。合法なら戦場に出し（呪文のコントローラーの下で）、その後に付けて `Event::Attached` を記録する。戦場に出たときの誘発は `ZoneChange` で調べるので、付ける前（N11）。
    - 効果で戦場に出るオーラ（CR 303.4f）は E4e（決めたことの 1）。E4d までのカードで、オーラを効果で戦場に出すものはない。`move_object_with` は、付き先なしにオーラを戦場に出すことを拒否する（`MoveOutcome::Refused`）。
    - 装備：`Eff::Attach` は、発生源と対象がどちらも戦場にあり、対象がクリーチャーで、発生源がクリーチャーでないとき付ける（CR 301.5c、701.3b）。それ以外は何もしない（N12）。
    - 状態起因処理（CR 704.5m、704.5n、704.5p。N13）：検査の始めに集め、まとめて行う（CR 704.3）。行う順は古いエンジンと同じ（外す → …… → 死ぬもの → レジェンド・ルールで負けたもの → オーラを墓地へ）。
      - オーラ（層の後でサブタイプ Aura を持つ）：付いていない、付き先が戦場にない、付き先が `enchant` のフィルターに合わない（オーラのコントローラーを「あなた」に）、付き先がオーラから保護されている（CR 702.16c）、オーラ自身がクリーチャーである（CR 303.4d）なら、墓地へ。出来事は `ZoneChange` だけ。
        - 最後の条件は古いエンジンにない（N13）。Test Opal はオーラを除くので、E4d のカードでは起きない。
      - 装備品：付き先が戦場にない、クリーチャーでない、装備品から保護されている（CR 702.16d）、装備品自身がクリーチャーである（CR 301.5c）なら、外す。出来事はない。
      - オーラでも装備品でもないものが付いていれば、外す（CR 704.5p）。
    - フィルター `attached`：判定するオブジェクトが、文脈の発生源の付いている先であること。`Game::matches` と層のフィルターの両方で同じ判定を使う。
11. **トークンのコピー**（CR 707.2、707.9、111.2。N14）。
    - コピーできる値 `Game::copiable_values(id) -> CopyValues`：そのオブジェクトの一番新しい `Copy` の効果の値。なければ `{ card: オブジェクトの定義, keywords: 空 }`（CR 707.2、707.9b）。修整、カウンター、与えられたキーワード、コントロール、タップ状態、付くことは写さない。
    - `Eff::CreateTokenCopy`：対象ごとに（解決のときに合法なものだけ）：
      1. Copy token の定義で、効果のコントローラーをオーナーとコントローラーとして、戦場の最後にトークンを作る（`create_tokens` と同じ手順。`control_since` は今のターン）。
      2. `Copy(CopyValues { card: 写す値の card, keywords: 写す値の keywords | 例外のキーワード })` の効果を `Permanent` で足す。
      3. E4c のトークンの「タップ状態で出る」の判定を、層の後の特性で行う（CR 614.12。E4c の決めたことの 6）。古いエンジンはしない（KD-11。決めたことの 15）。
      4. `TokenCreated` を記録する（ここで戦場に出たときの誘発を調べる。コピーした能力が見える）。
    - トークンであることはオブジェクトの定義（Copy token）で決まる（CR 111.1、707.2）。
12. **呪文のコピーと新しい対象**（CR 707.10、707.10c、115.7d。N15）。
    - `Eff::CopySpell`：対象の呪文がスタックにあれば、その定義のオブジェクトを作り（オーナーとコントローラーは効果のコントローラー。CR 707.10）、スタックの一番上に置く。
      - スタックの項目は、もとの項目の選択（対象、モード、X、代替コスト、キッカー、支払いに使ったもの）を写す（CR 707.2、707.10）。古いエンジンはキッカーを写さない（KD-12）。
      - 唱えていない（CR 707.10）：`SpellCast` も、唱えたときの誘発も、唱えた数もない。`BecameTarget` も記録しない（N15。決めたことの 15 の未決の問い）。
      - `Event::CopyCreated { object, of }` を記録する。
      - `GameObject::spell_copy` が真。オブジェクトは `create_object` で作り、同じ手順でスタックの項目を積む。項目なしでスタックにオブジェクトを作ることは拒否する（スタックの項目と領域が合うように。Q55）。
    - `new_targets` なら、コピーごとに、対象の番号の順に `ChangeTarget` を聞く（N15）。
      - 選択肢：0 番は今の対象のまま（`Keep target {who}`）、ほかはコピーの今の対象とコピー自身を除く合法な対象を `legal_targets` の順に（`New target {who}`）。`{who}` は `ChooseTarget` の選択肢と同じ書き方。
      - 選べる対象がほかになければ聞かない。決める人はコピーのコントローラー。CR は `115.7d`（古いエンジンと同じ文字列）。
      - CR 115.7d の「変えない対象を不正にしてはいけない」は調べない（古いエンジンと同じ）。E4d のカードの呪文は対象の組に制限がないので見えない。
    - スタック以外の領域に移った呪文のコピーは、次の状態起因処理で消える（CR 704.5e、707.10a）。トークンと同じく、離れたコピーを `Runtime` のキャッシュに覚える（`copies_left`。E4a の K9 の形）。
    - 不変条件 (7)（プレイヤーはデッキのすべてを持つ）は、トークンと同じく呪文のコピーを数えない。
13. **保護**（CR 702.16。KD-13）。
    - `Game::protected_from(id, source: Quality, source_controller)`。`Quality` は次のどちらか。
      - `Object(ObjectId)`：戦場のオブジェクト（ブロックするクリーチャー、ダメージの発生源、付いているオーラと装備品）。層の後の特性で判定する。
      - `Def(DefId)`：呪文や能力の定義（対象にすること）。今までどおり印刷の特性。
    - 守られる側の保護の一覧は、層の後の能力（`Chars::protection`。能力を失えば空）。
    - 古いエンジンは、ブロックするクリーチャーとダメージの発生源を、オブジェクト自身の定義で判定する（N7）。トークンのコピーでは、それは Copy token（無色）になる。照合で見えるので KD-13（決めたことの 15）。
    - ダメージの発生源が戦場を離れていれば、今までどおり保護を調べない（Q55。E4e）。
14. **振り返り**（CR 603.10a。KD-14）。
    - `Known` に、振り返りに要る特性を足す：`copiable: DefId`、`types: u16`、`supertypes: u8`、`colors: Colors`、`abilities: bool`。`Known` は `Copy` のまま。
    - `Chars::looked_back(pool, &Known) -> Chars`：`copiable` の定義の面に、`Known` の型、色、P/T と、`abilities` が偽なら能力なし、を重ねた特性。サブタイプは `copiable` の定義の印刷のもの（E4d で層がサブタイプを足すのは増員だけで、死亡誘発のフィルターでサブタイプを読むカードはない。Q55）。
    - 死亡誘発の振り返り（`detect.rs`）と、なくなったオブジェクトのフィルターの判定（`refs.rs` の `matches`）は、`Chars::printed(k.card)` の代わりにこれを使う。
    - 古いエンジンは、振り返りで印刷の誘発型能力と印刷のタイプ行を読む（N7）。照合で見えるので KD-14（決めたことの 15）。
15. **照合で見える、見えない、古いエンジンの CR からのずれ。**
    - 照合で見えるもの：
      - **KD-12**（CR 707.2、707.10）：Test Echo Mage がキッカーを払った Test Kicker Bolt をコピーすると、古いエンジンのコピーはキッカーを払っていない（N15）。違いは、コピーが解決した後の要約（ライフかダメージ）に出る。
      - **KD-13**（CR 702.16e、702.16f、707.2）：保護を持つ Test Paladin に対して、赤いクリーチャーのトークンのコピーを、古いエンジンは無色として扱う（N7）。違いは、ブロックの選択肢（Paladin をブロックできるか）か、要約のダメージ（Paladin に与えるダメージを軽減するか）に出る。
      - **KD-14**（CR 603.10a）：振り返りで、古いエンジンは印刷の能力とタイプを読む（N7）。
        - Test Humbler の下で死んだ Test Martyr：古いエンジンだけが誘発する。
        - Test Opal でクリーチャーになったエンチャントが死んだ：mettle-core だけが Test Mourner を誘発させる。
        - 違いは、誘発がスタックに置かれた後の判断か要約に出る。
        - ゲートで分かった広がり（Task 9）：Humbler の下で、Mourner が他のクリーチャーと同時かその後に死ぬと、Mourner 自身が能力を失っているので誘発しない（mettle-core）。古いエンジンは印刷の能力で、離れたクリーチャーごとに誘発する。誘発は、スタックか順の選択（片方が順を選ばせ、もう片方が別の判断をする形）に見え、判断の違いは Priority の選択肢にも出る。
        - ゲートで分かった広がり（Task 9）：Mourner が複数いて、アニメートされたエンチャントが死ぬと、mettle-core には Mourner の数だけ誘発が増える。死んだものが同じ解決の前の判断までに離れていて、最後の入力の前の状態に見えないときは、古いエンジンの出来事（`Triggered` の発生源の `ZoneChange`）で確かめる。
      - **KD-11 の広がり**：トークンのコピーもクリーチャー・トークンとして（タップ能力を持つと、次の判断の選択肢に最初に見える。判断の形も認める） Test Frost Orb の下でタップ状態で出る（決めたことの 11）。KD-11 の検出は、トークンがクリーチャーかを mettle-core の層の後の特性で判定する。
    - ほかにゲートで見つかったものは、Task 9 の手順で決めたことに書き足してから known.rs に載せる。番号は 15 から振る。
      - ゲートで見つかったもの（Task 9。どれも古いエンジンが出るときの置換効果を印刷の能力かタイプ行で読む。N7 と同じ根）：
        - **KD-15**（CR 614.12、305.7）：Test Moon の下で出た Test Tapland は、能力を持たない Mountain として出る。mettle-core ではタップしていない。古いエンジンは印刷の「タップ状態で出る」を適用する。違いは、要約のタップ状態か、その土地でマナを出す次の判断に出る。
        - **KD-16**（CR 614.12、613.1d、614.1d）：Test Opal の下で出る相手の非オーラのエンチャント（別の Opal の下の Opal を含む）は、出るときにクリーチャーだから、Test Frost Orb でタップ状態で出る。古いエンジンは印刷のタイプ行を読み、タップしない。違いは、要約のタップ状態に出る。
        - **KD-17**（CR 614.12、613.1f）：Test Humbler の下で出る Test Ballista は、能力を持たないので、カウンターなしの 1/1 で出る。古いエンジンは印刷の「カウンターが置かれて出る」を適用する。違いは、要約のカウンターと点数に出る。
    - 照合で見えないものは、次のとおり扱う。Task 9 で Q54 か Q55 に、見えるようになる計画とともに記録する。番号は N17 の一覧。
      - CR どおりにするもの：
        - コントロールが変わったら戦闘から取り除く（CR 506.4。決めたことの 9）
        - 同時に終わる2つのコントロールの効果（決めたことの 9。見えたら KD）
        - 付くたびに新しいタイムスタンプ、同じものに付け直すと何もしない（CR 613.7e、701.3b。決めたことの 10）
        - クリーチャーであるオーラは墓地へ（CR 303.4d。決めたことの 10）
        - CR 800.4a で、ゲームを離れた人がまだコントロールするものを追放する（決めたことの 9）
        - 効果が読むトークンのコピーの点数で見たマナ・コストは、写した定義のもの（CR 707.2。N17 の (r)）
      - 写すもの：
        - 依存関係の判定が CR 613.8a の一部だけ、依存のループの扱い（決めたことの 3）
        - 層は戦場のオブジェクトだけ（決めたことの 3）
        - 呪文のコピーの新しい対象で、CR 115.7d の制限を調べない、`BecameTarget` を記録しない（決めたことの 12）
        - 瞬速を印刷のキーワードで読む（E4a の決めたことの 12。E4e）
        - 離れたダメージの発生源に最後の情報を使わない（決めたことの 13。E4e）
      - 未決の問い（Q55 に書く）：コピーの新しい対象になったパーマネントは「対象になった」のか（護法、CR 702.21a、707.10c、601.2c）。両方のエンジンとも誘発しないので見えない。
16. **Q55 の E4d の項目と、E4c の最終レビューの残りの扱い。**
    - スタックの項目なしで `create_object` がスタックにオブジェクトを作れること：呪文のコピーは移動の流れで作り、項目を必ず作る（Task 6）。
    - CR 800.4a でコントロールしているものも追放する：Task 4（決めたことの 9）。
    - オーラの付け先（Q47）：唱えるオーラは Task 5。効果で出るオーラは E4e。
    - 瞬速を印刷のキーワードで読むこと：変えない（E4e。層で瞬速を与えるカードがない）。
    - 保護を印刷の特性で判定すること：Task 7（決めたことの 13）。
    - コントロールが変わっても戦闘から取り除かないこと：Task 1（決めたことの 9）。
    - 投了で割り当ての途中の `remaining` が古くなること、ブロックのフィルターがコントロールを見ないこと（CR 509.1g）、攻撃の選択肢を1組ずつ判定すること：変えない。E4d のカードでは、戦闘中にコントロールが変わらないので届かない（E4e か、インスタントの時期にコントロールを得るカードの計画）。Q55 に残す。
    - 離れたダメージの発生源の最後の情報：変えない（E4e）。
    - `counter_pt` のあふれ：Task 3（決めたことの 4）。
    - E4c の最終レビューの Minor 7（Test Diamond の質問の固定のハッシュ）：Task 1。
    - E4c の Execution notes の「照合の `ChooseReplacement` の発生源を名前と場所で対応させ、DefId を落とした」：コピーで DefId が発生源の定義と違いうる。E4d では Test Thief と Test Maniac（引くことの置換を持つクリーチャー）のトークンのコピーがそうなる。発生源の名前をコピーできる値の定義の名前にすれば（決めたことの 18）、名前と場所の対応で足りる。古いエンジンの DefId も写した定義になる（N14）。Task 8 のテストで確かめ、Q55 を閉じる。
    - 増員が足すサブタイプ（CR 701.47a）：Task 4（古いエンジンと同じく、Army がそのサブタイプを持たないときだけ `AddSubtype`）。
17. **ハッシュの版を 8 にする。**
    - Task 1（`GameObject` と `Continuous` に項目を足す）で `STATE_HASH_VERSION` を 8 に上げ、`tests/fork.rs` の固定の値を 8 つとも書き直す。後のタスクは、同じ版のまま値を書き直す。
    - 固定の値を2つ足す（Q55 の Minor 7 を含む）：Test Diamond の質問の途中（空でない `EffectCtx.applied`）、継続的効果と付くことがある局面。
    - ループの鍵（E4b の決めたことの 18）は、古いエンジンと同じく次を含む（N16）：継続的効果の `(affected, effect, duration)`（タイムスタンプは含めない）、`attached_to`、`spell_copy`。ID は今までどおりスロットで（世代なし）。
18. **照合が記録するもの。**
    - 新しい判断 `ChangeTarget` を写しで比べる（`DecisionDetail::ChangeTarget`）：コピー、対象の番号、今の対象、選択肢の並び。
    - 要約のパーマネントの名前は、mettle-core ではコピーできる値の定義の名前（`Game::copiable_def`）。古いエンジンのビューと同じ（N16）。
    - 要約の P/T は、コピーできる値の定義に印刷の P/T がないとき、両方とも出さない（古いエンジンのビューの癖。N16）。Opal でクリーチャーになったエンチャントがそう。
    - マナ能力の番号は、層の後のマナ能力の並びの位置（`Game::mana_abilities_of`）。古いエンジンも層の後の並びの位置を使う（N1）。起動型能力の番号は今のまま（スロットの番号が層の後の並びの位置と同じ。N1）。
    - 判断の写しのオブジェクトの名前（`ObjRef`）も、コピーできる値の定義の名前にする。
    - ほかに要約の項目は足さない。タイプ、キーワード、付くことは比べない（判断と P/T に出る）。
19. **速さ。** 層の計算は、層の常在型能力も保存した効果もないゲームでは何もしない（決めたことの 5）。e2 の遅い設定のカードにはどちらもないので、`Game::chars` が速い道の判定を1つ足すだけになる。Task 9 で測る。

## 古いエンジンの振る舞い（写すもの）

行番号は `crates/kiln-engine/src` のもの（d74e40c の時点）。略号は次のとおり：「Ly」`layers.rs`、「En」`engine.rs`、「E」`effects.rs`、「Cd」`card.rs`、「At」`attach.rs`、「Cb」`combat.rs`、「Tg」`targets.rs`、「Tr」`triggers.rs`、「S」`sba.rs`、「V」`view.rs`、「Lp」`loops.rs`、「Sp」`support.rs`、「Ct」`counters.rs`、「Cs」`cast.rs`、「M」`mana.rs`。G1〜G12、H1〜H16、J1〜J13、K1〜K11、L1〜L14、M1〜M14 は変わらない。この節に RNG を引く所はない。

**N1. 特性を読む所と速い道**（Ly:142-375、1132-1217、M:553-615）
- `chars(id)` は、次のどれかなら印刷の特性を返す。
  - 層が生きていない（`layers_live` = 保存した効果があるか、プールに層の常在型能力がある）
  - オブジェクトが戦場にない
  - 計算の途中（計算の中で読む特性は、常在型能力の条件も含めて印刷のもの）
  - その世代の計算で、層が何にも当たらなかった
- 戦場にあっても、層が当たらなかったオブジェクトは印刷の特性。
- `abilities_of(id)`：印刷なら定義の能力を位置の順に。計算したものなら層の後の能力の並び。`Action::Activate { ability }` はこの並びの位置。
  - 並びは、第1層の後の定義の印刷の能力（キーワード、常在型、誘発型、起動型、マナ、装備、護法。`CardDef::new` が足す順）、コピーの例外の能力、基本土地タイプを置き換える効果が足した能力の順。
  - だから起動型能力の位置は、能力を失っていない限り、印刷の位置と同じ。能力を失えば並びは空で、起動型能力は出ない。
- `mana_abilities_of(id)`：層の後の並びのうちマナ能力だけ。`Action::ActivateMana { ability }` と支払いの計画はこの位置。基本土地タイプを置き換えられた土地は、与えられた `{T}: Add [色]` だけを出す。
- `power`、`toughness`：印刷の道では、戦場にあるときだけカウンターを足す。計算した道では第7c層の後にカウンターを足してある。P/T のない計算したオブジェクトは、カウンターがあっても P/T なし。

**N2. `compute_layers` の手順**（Ly:548-648、703-747）
1. 保存した効果も層の常在型能力もなければ、空の結果。
2. 戦場の順に、各オブジェクトの印刷の特性を作る。
3. 第1層：保存した `Copy` の効果をタイムスタンプの順に当てる（`apply_copy`、Ly:479-511）。定義、タイプ行（写した定義の印刷のタイプ行に例外のタイプとサブタイプ）、色、能力（写した定義の印刷の能力と例外の能力）、キーワード（例外の能力のキーワードの印も）、P/T を写した定義のものにする。後のコピーが丸ごと上書きする。
4. 生きている効果を集める（第1層の後）：
   - `Copy` と `Control` を除く保存した効果。集合は決まったもの。
   - 戦場の各オブジェクトの第1層の後の能力のうち、層の常在型能力。`Multi` は部分ごとに分ける。タイムスタンプはオブジェクトのもの、コントローラーはオブジェクトのもの、集合はまだない。
   - タイムスタンプで安定に並べる。同じタイムスタンプは、保存した効果、戦場の順、能力の順。
   - 何も生きておらずコピーもなければ、空の結果。
5. 第4層、第6層、第7b層、第7c層を順に。各層で、まだ当てていない、その層の部分を持つ、生きている（集合が決まっているか、`exists`）候補から `next_to_apply` で1つ選び、集合を決めて（決まっていなければ `affected_set`）、その層の部分を当て、集合を覚える。
6. 第7c層の後、全オブジェクトにカウンターを足す（P/T があるものだけ）。
7. 結果：触れたオブジェクトを ObjectId の順に。規則の常在型能力も作り直す（N6）。

**N3. 依存、存在、集合**（Ly:751-908）
- `exists`：保存した効果はいつも真。常在型能力は、発生源が戦場にあり、今の計算途中の能力にその能力がまだあり、条件が真（条件は印刷の特性で調べる）。集合が決まる前だけ調べる（CR 613.6）。
- `affected_set`：その層の部分のフィルターを、選んだ時点の計算途中の特性に当てる。初めて当てる層で一度だけ決め、後の層はそれを使う。`Multi` の部分でフィルターが違っても、最初に当てた部分の集合を使う。
- 層のフィルター（`chars_match_with`、Ly:799-845）が見るのは、`this` と `other`、コントローラー、カード・タイプ、特殊タイプ、`attached`、サブタイプ（大文字小文字を区別しない）、色、`token`、点数で見たマナ・コスト。`owner`、`attacking`、`zone`、`named` などは見ない。
- `next_to_apply`：候補が1つか、層が4と6でなければ最初の候補。そうでなければ、ほかのどの候補にも依存しない最初の候補。なければ最初の候補。
- `depends_on(a, b)`：a の集合が決まっていれば偽。b の（決まった、か今の）集合の各オブジェクトに b のその層の部分を当てた前後で、a の発生源の a の能力の有無か、a のフィルターに合うかが変われば真。
- Test Moon と Test Crypt：Crypt は Moon に依存する（Moon が Crypt の能力を消す）。Moon が先に当たり、Crypt の能力は消えて当たらない。基本でない土地（Crypt を含む）は `{T}: Add {R}` だけの山。基本土地は沼にならない。

**N4. タイムスタンプ**（Ly:336-339、En:954、Ct:116、E:3231、3307、3344）
- 1つの数え方 `next_timestamp()`。オブジェクトは領域に入るたび（戦場に出るときも、トークンの生成も、コピーの生成も）に得る。試合の始めのライブラリと統率領域は 0。
- 常在型能力の効果のタイムスタンプは、発生源のオブジェクトのもの。付けても変わらない（CR 613.7e に反する）。
- 保存した効果は作るときに得る。トークンのコピーは、オブジェクトのタイムスタンプの後にコピーの効果のタイムスタンプ。
- 同時のタイムスタンプを聞かない（CR 613.7m）。

**N5. 効果ごとの変化**（Ly:242-262、923-1036）

| 効果 | 層 | 変化 |
| --- | --- | --- |
| 常在型 `LandType { replace: true }` | 4 | 土地でなければ何もしない。土地タイプ（CR 205.3i の 17 種）をすべて外し、能力とキーワードを空にし、そのサブタイプと、基本土地タイプならそのマナ能力を足す。特殊タイプとカード・タイプは変えない |
| 常在型 `LandType { replace: false }` | 4 | 土地でなければ何もしない。そのサブタイプがなければ、サブタイプとそのマナ能力を足す。あれば何もしない |
| 常在型 `AddTypes { types }` | 4 | ないカード・タイプを足す。マナ能力は足さない |
| 保存した `AddSubtype(s)` | 4 | なければサブタイプを足す。マナ能力は足さない |
| 常在型 `LoseAllAbilities` | 6 | 当てた時点の能力とキーワードを空にする。前に当てた第6層の付与と、第4層のマナ能力と、コピーの例外も消える。後の付与は残る |
| 保存した `GrantKeyword(k)` | 6 | キーワードの印だけを立てる（能力の並びには足さない） |
| 常在型 `SetBasePt { Fixed(n) / ManaValue }` | 7b | 両方を `Some(値)` に。`ManaValue` は第1層の後の定義の印刷のマナ・コストの点数（トークンは 0） |
| 常在型 `Pump`、保存した `ModifyPt` | 7c | P/T があれば足す |
| カウンター | 7c の後 | +1/+1 と -1/-1 の差 |
| 保存した `Copy` | 1 | N2 の 3 |
| 保存した `Control` | 2 | 計算では何もしない（N10） |

- Test Humbler と Test Opal：Opal が第4層で Humbler をクリーチャーにする（Opal の集合はそこで決まる）。第6層で Humbler の集合が今決まり、Humbler 自身を含むすべてのクリーチャーが能力を失う。Humbler は第7b層でも当て続ける（CR 613.6）。第7b層の2つは、タイムスタンプの順（依存を調べない）。
  - Humbler が古い：エンチャント・クリーチャーは最後にマナ・コストの点数になる（Humbler 4/4、Test Anthem 3/3 で Anthem の修整はもうない、Test Bear 1/1）。
  - Opal が古い：すべて 1/1。
  - どちらでも Humbler の能力の並びは空。

**N6. 規則の常在型能力と層**（Ly:652-699）
- 規則の常在型能力は、層の後の能力から読む。計算した結果があればその能力とコントローラー、なければ印刷の能力。
- だから能力を失ったパーマネント（Humbler の下のクリーチャー、Moon の下の土地）の規則の常在型能力は働かない。

**N7. 層を読む所、印刷を読む所**

| 規則 | 読むもの | 所 |
| --- | --- | --- |
| 対象、数える、「各」のフィルター | 層の後のタイプ、サブタイプ、特殊タイプ、色、コントローラー | Tg:23-134 |
| 被覆、呪禁 | 対象の層の後のキーワード | Tg:293-313 |
| 保護を持つか | 層の後の能力 | Tg:317-330 |
| 保護の発生源の性質 | 印刷の定義：対象にするのは呪文や能力の定義（Cs:436、1044、En:2319、E:3439、Tr:711）、ブロックするのはブロック・クリーチャー自身の定義（Cb:223）、ダメージは発生源自身の定義（En:2637）、オーラと装備品は第1層の後の定義（At:111、161） | |
| 瞬速 | 手札のカードの印刷のキーワード | Cs:548、1615 |
| 速攻、召喚酔い、各キーワード | 層の後のキーワードと `is_creature` | Cb、En、S |
| 起動型能力とマナ能力の選択肢 | 層の後の並び（N1） | En:2114、2207、M:413-454 |
| 戦場の誘発型能力 | 層の後 | Tr:160-211 |
| 戦場を離れるときの振り返り | 離れたときの第1層の後の定義の、印刷の誘発型能力（Tr:147-157、231-249。En:935、1040-1050）。死亡誘発のフィルターは、印刷の定義のタイプ行とコントローラー（Tr:395-399）。P/T は層の後（En:934） | |
| 戦場に出たときの誘発 | 層の後 | Tr:359-376 |
| パーマネントの置換効果 | 層の後 | replacement.rs |
| 出るパーマネント自身の置換 | 印刷 | replacement.rs:46-55、214-238 |
| 規則の常在型能力 | 層の後（N6） | |
| タフネスの状態起因処理、レジェンド・ルール | 層の後 | S:59-133 |
| オーラと装備品の正しさ | 層の後のサブタイプ、`is_creature`、付き先のフィルター。エンチャントの指定は第1層の後の定義 | At:62-172 |
| 効果が読む最後の情報（`known()`） | オブジェクト自身の定義、層の後の P/T | E:2126-2139 |
| ビュー（照合の要約） | 名前は第1層の後の定義。P/T は、第1層の後の定義に印刷の P/T があるときだけ、層の後の値 | V:516-554 |

**N8. 期間とクリンナップ**（En:1927-1968、1881-1889、Ly:1056-1098）
- クリンナップ：捨てた後、戦場のダメージを 0 にし、`end_turn_effects`（`EndOfTurn` の効果を終える）、付くことと結び付きの掃除。
- CR 514.3a：状態起因処理が行われるか（`sba_pending`：集めた状態起因処理、レジェンド・ルールの組、統率者の申し出）、待っている誘発があれば、`extra_cleanup` を立て、`EndStep` と `Priority { checked: false }` を積む。そのステップが終わると、もう一度 `Step::Cleanup` が始まる（`StepBegan` も記録する）。
- `end_effects` は、終わる効果と、当たるオブジェクトがどれも残っていない効果を消す。呼ばれるのはクリンナップと `remove_from_game` だけ。それまで消えたオブジェクトの効果は残り、ハッシュとループの鍵に入る。

**N9. 継続的効果を作る効果**（E:1277-1303、1778-1814、3538-3550）
- 集合は解決のときに決め（CR 611.2c）、戦場にあるものだけに絞る。量は一度だけ求める（CR 611.2d）。
- `Pump`：集合全体に `ModifyPt` を1つ、`EndOfTurn`。集合が空なら作らない。i64 を i32 に寄せる。出来事はない。
- `GainKeyword`：集合全体に `GrantKeyword` を1つ、`EndOfTurn`。出来事はない。
- `GainControl`：オブジェクトごとに `Control { to, from }`。`until_end_of_turn` なら `EndOfTurn`、でなければ `Permanent`。
- 増員（`amass_onto`）：+1/+1 カウンターを置いた後、Army が（層の後で）そのサブタイプを持たなければ `AddSubtype`、`Permanent`。
- `Untap`：タップしていたものだけ `Untapped` を記録する（今のまま）。

**N10. コントロールの変更**（Ly:1102-1124、En:1177-1240）
- `gain_control(id, p, duration)`：`from` は今のコントローラー。効果を足してから `set_controller`。
- `set_controller`：値を書き、変わったときだけ `control_since = 今のターン`。戦闘には触れない（CR 506.4 に反する）。出来事はない。
- 効果が終わるとき：終わる効果をすべて消した後、終わる `Control` の効果ごとに、残るコントロールの効果のうち一番新しいものの `to`、なければその効果の `from` にする。2つが同時に終わると、後に処理したものの `from` が残る（CR 613.1b に反する）。
- `remove_from_game(p)`：p がオーナーのものを解放し、`Control { to == p }` の効果をすべて終え（当たるものが残っていない効果も消える）、p のスタックの能力と遅延誘発を消し、p がまだコントロールするものを追放し、`PlayerLeft` を記録する。
- 能力の選択肢は今のコントローラーに出る。

**N11. オーラ**（At:4-172、Cs:172-175、557-561、1006-1073、En:2282-2410）
- 付くことは表 `(付いているもの, 付き先, bound)`。オブジェクトが領域を移っても表は残り、クリンナップで掃除する。
- エンチャントのキーワードは `CardDef.enchant` になる。オーラの呪文の対象は `enchant` から。合法な対象がなければ唱えられない。
- 対象の判断：`ChooseTarget`、決める人は唱えた人、cr `601.2c`、候補は戦場の順（自分のものも相手のものも）、「対象なし」はない、候補が1つでも聞く。表示は `Target {name} ({controller})`。
- 解決：対象を調べ直し、不正なら `DidNotResolve` で墓地へ。合法なら `Resolved`、呪文のコントローラーの下で戦場に移し、それから `attach`（`Attached` を記録。cr `701.3a`）。
- 効果で戦場に出るオーラは、付き先の候補が 0 なら出ず、1 なら聞かずに決め、2 以上なら `ChooseCard`（E4e）。

**N12. 装備品**（Cd:412-420、1119、Cs:576-、At:175）
- 装備のキーワードは、能力の最後に起動型能力として足す。コストはキーワードのコスト、対象は「あなたがコントロールするクリーチャー」、効果は `Attach`、ソーサリーの時期。Test Sword の能力は 0 常在型、1 キーワード、2 起動型で、表示は `Activate Test Sword ability 3`。
- 選択肢：優先権で、パスと手札などの行動の後、コントロールする戦場のパーマネントごとに、マナ能力、次に起動型能力。装備しているクリーチャーも対象の候補になる。
- 解決：対象を調べ直す。`attach_source`：両方が戦場にあり、装備品なら付き先がクリーチャーで装備品がクリーチャーでないときだけ付ける。今の付き先を外して付け、`Attached` を記録する（同じクリーチャーでも記録する）。

**N13. 付くことの状態起因処理**（S:144-247、At:134-172）
- 検査の始めに集める。オーラ：付いていない、付き先が不正（付き先がない、オーラから保護されている、フィルターに合わない）なら墓地へ。オーラがクリーチャーであることは見ない（CR 303.4d に反する）。装備品：付き先がない、クリーチャーでない、保護されている、装備品がクリーチャーである、なら外す。オーラでも装備品でもないものは外す。
- まとめて行う順：外す（出来事なし）→ 統率者の移動 → `drew_from_empty` を消す → トークンとコピーが消える → +1/+1 と -1/-1 の相殺 → 振り返りの始め → 死ぬもの（`Destroyed`、`ZoneChange`）→ レジェンド・ルールで負けたもの → オーラを墓地へ（`ZoneChange` だけ）→ 接死の印を消す → 振り返りの終わり → プレイヤーが負ける。
- だから付き先がこの検査で死ぬと、装備品は次の検査で外れ、オーラは次の検査で墓地へ行く。

**N14. トークンのコピー**（E:1835-1854、3300-3340、Ly:479-536、Cd:1331-1336、1428）
- コピーできる値：そのオブジェクトの一番新しい `Copy` の効果、なければオブジェクトの定義。
- 例外の能力は、プールの付与する定義の能力として足す（Test Reflection の速攻）。
- トークン：共有の入れ物の定義 "Copy token"（クリーチャー 0/0、トークン）。`create_token_copy` を持つ最初のカードの後（その定義とトークンの定義の後）にプールに足す。オーナーとコントローラーは効果のコントローラー、戦場の最後、タップしていない、`control_since` は今のターン。コピーの効果（`Permanent`）を足してから `TokenCreated`（def は入れ物）を記録する。
- 当てないもの：出るパーマネント自身の置換、タップ状態で出る、カウンターを置いて出る、「出るに際して選ぶ」。クリーチャーが出ても誘発しない（Test Orb）は守る。

**N15. 呪文のコピー**（E:1855、3333-3381、3412、Tg:214）
- 対象 `TargetKind::Spell`：候補はスタックの上から。Test Echo Mage の誘発は、候補が1つでも `ChooseTarget` を聞く（cr `601.2c`）。合法な対象がなければ誘発を取り除く。
- 解決：対象の呪文がスタックにあれば、その定義の新しいオブジェクト（オーナーとコントローラーはコピーする人）を作り、項目（対象、モード、代替コスト、X、支払い）を写してスタックの一番上に置く。`CopyCreated` を記録する（cr `707.12`）。唱えていない。`BecameTarget` もない。
- 写さないもの：キッカーの印（オブジェクトごとに持つ）。だからキッカーを払った Test Kicker Bolt のコピーは 2 点（CR 707.10 に反する）。
- `new_targets`：コピーの後に `ChangeTargets`。対象の番号ごとに、選択肢は `legal_targets` から今の対象とコピー自身を除いたもの。空なら聞かない。`ChangeTarget`、決める人はコピーのコントローラー、cr `115.7d`、選択肢の数は候補 + 1。0 番の表示は `Keep target {who}`、ほかは `New target {who}`。`BecameTarget` は記録しない。
- コピーが解決するか打ち消されると墓地に移り（`ZoneChange`）、状態起因処理 704.5e で消える。

**N16. ハッシュ、ループの鍵、ビュー**（En:618-666、Lp:126-196、V:515-554）
- 状態のハッシュは、効果の一覧（空でなければ、タイムスタンプとともに）、タイムスタンプの数、オブジェクトのタイムスタンプ、付くことの表を含む。
- ループの鍵は、効果ごとの `(affected, effect, duration)`（タイムスタンプなし）と付くことの表を含み、オブジェクトのタイムスタンプを含まない。ID はスロットで。
- ビュー：名前は第1層の後の定義の名前。P/T は、第1層の後の定義に印刷の P/T があるときだけ。

**N17. 照合で見える、見えないずれの一覧**（この計画の決めたことの 15 の材料）
- 見える：
  - (a) 呪文のコピーがキッカーを写さない（N15。KD-12）
  - (b) ブロックするクリーチャーとダメージの発生源の保護の性質を、オブジェクト自身の定義で判定する（N7。KD-13）
  - (c) 振り返りで印刷の能力とタイプを読む（N7。KD-14）
  - (d) トークンのコピーに置換効果を当てない（N14。KD-11 の広がり）
- 見えない（E4d のカードでは起きない）：
  - (e) 依存関係の判定が CR 613.8a の一部だけで、第4層と第6層だけ。依存のループでは一番早い候補を当てる
  - (f) 常在型能力の条件を印刷の特性で調べる（E4d は条件を拒否する）
  - (g) 層のフィルターが `owner` などを見ない（E4d は拒否する）
  - (h) 同時に終わる2つのコントロールの効果（N10）
  - (i) 付けても新しいタイムスタンプを得ない（N4）
  - (j) 基本土地タイプのマナ能力を `LandType` だけが与える（CR 305.6）
  - (k) CR 305.7 の「コピーの効果を失う」がない
  - (l) 第1層の後に得た常在型能力は当たらない
  - (m) 戦場以外のオブジェクトに層を当てない
  - (n) コントロールが変わっても戦闘から取り除かない（N10）
  - (o) クリーチャーであるオーラを墓地に置かない（N13）
  - (p) 新しい対象の CR 115.7d の制限と、`BecameTarget`（N15）
  - (q) `TargetKind::Spell` の候補に、スタックの能力の発生源の呪文が重ねて入る（Tg:214）。mettle-core は呪文を1度だけ並べる（E3a）。E4d までのカードの能力の発生源は、スタックの呪文にならない
  - (r) 効果が読む最後の情報の点数で見たマナ・コストを、オブジェクト自身の定義で読む（E:2126-2139）。トークンのコピーでは Copy token の 0 になる。読むのは Test Drain（スタックの呪文を読む）だけ

## ファイルの構成

| ファイル | 役割 |
| --- | --- |
| `crates/mettle-core/src/card/mod.rs` | `LayerStaticDef`、`LayerPart`、`LayerChange`、`BasePt`、`FaceDef::layers`・`enchant`、`StaticKinds::LAYERS`、`CardPool::intrinsic`・`copy_token`、`FaceDef::power`（pub） |
| `crates/mettle-core/src/card/lower_static.rs`、`lower.rs`、`lower_effect.rs`、`effect.rs`、`filter.rs` | 層の常在型能力、エンチャントと装備、新しい効果、`Filter::not_subtypes`・`attached` の変換と拒否 |
| `crates/mettle-core/src/layers.rs`（新） | `Characteristics`、`LayerState`、`compute_layers`、依存と存在と集合 |
| `crates/mettle-core/src/chars.rs` | `Chars` の層の値、`Game::chars` の速い道とキャッシュ、`Game::copiable_def`・`mana_abilities_of`（pub）、`Chars::looked_back` |
| `crates/mettle-core/src/state/continuous.rs`、`state/objects.rs`、`state/mod.rs`、`state/turn.rs` | `ContinuousEffect`、`LayerEffect`、`Duration`、`attached_to`、`spell_copy`、`set_controller`、`set_attached`、`add_effect`、`end_effects`、`extra_cleanup` |
| `crates/mettle-core/src/procs/continuous.rs`（新） | 継続的効果を作る効果、期間、コントロールを戻すこと |
| `crates/mettle-core/src/procs/attach.rs`（新） | オーラと装備品、付くことの状態起因処理の判定 |
| `crates/mettle-core/src/procs/copy.rs`（新） | コピーできる値、トークンのコピー、呪文のコピー、`ChangeTarget` |
| `crates/mettle-core/src/procs/cleanup.rs`、`turn.rs`、`sba.rs`、`ending.rs` | CR 514.2、514.3a、状態起因処理の集めることと行うことの分離、CR 800.4a |
| `crates/mettle-core/src/procs/cast.rs`、`resolve.rs`、`priority.rs`、`pay.rs`、`mana.rs`、`activate.rs` | オーラの対象と解決、層の後のマナ能力 |
| `crates/mettle-core/src/procs/creatures.rs`、`combat/*`、`damage.rs`、`targets.rs` | 保護の `Quality` |
| `crates/mettle-core/src/procs/triggers/detect.rs`、`procs/effect/*` | 振り返り、`Known`、新しい効果の実行、増員のサブタイプ |
| `crates/mettle-core/src/runtime.rs`、`game.rs` | 層のキャッシュ、`copies_left`、`state_mut` で捨てること |
| `crates/mettle-core/src/decision.rs`、`label.rs`、`cr.rs`、`events.rs`、`view.rs`、`engine.rs`、`invariants.rs`、`hash.rs` | `ChangeTarget`、表示、CR、`Event::Attached`・`CopyCreated`、不変条件、版 |
| `crates/mettle-core/src/testing.rs`、`tests/fork.rs` | `e4d()` のプール、固定のハッシュ |
| `crates/mettle-parity/src/{cards,decks,run,snapshot,known,report,suite}.rs`、`tests/*` | E4d のカードとデッキ、写し、要約、KD-12〜14、KD-11 の広がり、組 |
| `crates/mettle-mtg/src/main.rs` | `--suite e4d`、`e4d-smoke` |

## E4d で入れないもの

- **E4e**：
  - プレイヤーの規則（常在型能力と効果）、コストを払えるかでの `LifeCantChange`、フェイズ・アウト、Test Shelter
  - 覚えた追放、Test Scepter、Test Overseer、裏向きの特性（Q55 の Minor 4a、4b）
  - 「出るに際して選ぶ」、「出るに際して」のコピー（`enter_as_copy`）、再開できる移動（Q47）、効果で戦場に出るオーラ（CR 303.4f）、Test Mimic
  - 発生源の最後の情報（Test Sentinel、離れたダメージの発生源）、層で与えられた瞬速
  - E4c の最終レビューの残り（Minor 5、T5 a、R-a）
  - 層のほかの種類（`grant`、`remove_types`、`become`、`exchange_control`、`return_attached`、文章を変える効果、色を変える効果）と、条件を持つ層の常在型能力
  - インスタントの時期にコントロールを得ることと、それで届く戦闘の項目（Q55）
- **E4f**：統率者と実在のカード。
- **E5**：層のキャッシュを変わった所だけ直すこと（設計 §5.6）。

---

### Task 1: 状態の部品とハッシュの版 8

**Files:**
- Modify: `crates/mettle-core/src/state/continuous.rs`、`state/objects.rs`（`attached_to`、`spell_copy`、ループの鍵）、`state/mod.rs`（`set_controller`、`set_attached`、`add_effect`、`end_effects`、ループの鍵、`differing_parts`）、`state/combat.rs`、`hash.rs`
- Test: `state/mod.rs` と `state/objects.rs` の `mod tests`、`tests/fork.rs`

**Interfaces:**
- Consumes: E4c のすべて
- Produces:

```rust
// state/continuous.rs
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct Continuous { timestamp: u64, effects: Vec<ContinuousEffect> }
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ContinuousEffect {
    pub(crate) timestamp: u64,
    pub(crate) affected: SmallVec<[ObjectId; 1]>,
    pub(crate) effect: LayerEffect,
    pub(crate) duration: Duration,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum LayerEffect {
    Copy(CopyValues),                         // layer 1, CR 707.2
    Control { to: PlayerId, from: PlayerId }, // layer 2, kept to revert (decided 9)
    AddSubtype(u32),                          // layer 4, CR 701.47a
    GrantKeywords(Keywords),                  // layer 6
    ModifyPt { power: i32, toughness: i32 },  // layer 7c
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct CopyValues { pub(crate) card: DefId, pub(crate) keywords: Keywords }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Duration { EndOfTurn, Permanent }
impl Continuous {
    pub(crate) fn effects(&self) -> &[ContinuousEffect];
    pub(crate) fn has_layer_effects(&self) -> bool;   // any effect but Control (decided 5)
}
// state/objects.rs
impl GameObject {
    pub(crate) fn attached_to(&self) -> Option<ObjectId>;
    pub(crate) fn is_spell_copy(&self) -> bool;
}
// state/mod.rs
impl GameState {
    pub(crate) fn continuous(&self) -> &Continuous;
    /// CR 302.6, CR 506.4: control_since and combat change only if `p` differs.
    pub(crate) fn set_controller(&mut self, id: ObjectId, p: PlayerId, turn: u32);
    /// CR 701.3b, 701.3c, 613.7e: a new timestamp only for a different host; None unattaches.
    pub(crate) fn set_attached(&mut self, id: ObjectId, host: Option<ObjectId>);
    /// CR 613.7b: the effect's timestamp is taken here.
    pub(crate) fn add_effect(&mut self, affected: SmallVec<[ObjectId; 1]>, effect: LayerEffect, duration: Duration);
    /// Ends the effects `ending` picks and drops those with no affected object left (N8);
    /// then reverts control as decided 9 says.
    pub(crate) fn end_effects(&mut self, ending: impl Fn(&ContinuousEffect) -> bool, turn: u32);
}
// hash.rs
pub(crate) const STATE_HASH_VERSION: u32 = 8;
```

- [ ] **Step 1: 落ちるテストを書く**

`state/mod.rs` の `mod tests`：
- `hash_covers_every_subsystem_but_not_the_runtime` を広げる：継続的効果を1つ足すと、`attached_to` を変えると、`spell_copy` を立てると、それぞれハッシュが変わる。
- `set_controller_starts_control_and_leaves_combat`（CR 302.6、506.4）：攻撃しているクリーチャーのコントローラーを変えると、`control_since` が渡したターンになり、戦闘から外れる。同じプレイヤーを渡すと、どちらも変わらない。
- `attaching_gives_a_new_timestamp_once`（CR 613.7e、701.3b、701.3c）：別のオブジェクトに付けるとタイムスタンプが増える。同じオブジェクトにもう一度付けると、タイムスタンプも何も変わらない。
- `ending_control_returns_to_the_controller_before`（CR 613.1b）：
  - `EndOfTurn` の1つが終わる：その `from` に戻る。
  - 同じオブジェクトの `EndOfTurn` の2つ（P1 → P2、P2 → P3）が同時に終わる：P1 に戻る。
  - 古い `Permanent`（P1 → P2）と新しい `EndOfTurn`（P2 → P3）で、後者だけ終わる：P2 に戻る。
- `effects_of_gone_objects_stay_until_ended`（N8）：当たるオブジェクトが戦場を離れても効果は残り、`end_effects(|_| false, ..)` で消える。

`state/objects.rs` の `mod tests`：
- `the_loop_key_holds_effects_attachments_and_copies`（N16）：継続的効果のタイムスタンプだけが違う2つの状態はループの鍵が同じ。`affected`、`effect`、`duration`、`attached_to`、`spell_copy` のどれかが違えば鍵が違う。

`tests/fork.rs`：
- `PINNED_AT_DIAMOND`（Q55 の Minor 7）：Test Diamond 自身の「代わりに」の効果が `Optional { IfDoes }` を聞いている局面の状態のハッシュ。
- 今の 8 つの固定の値を、版 8 の値に書き直す（値は Step 3 の後に測る）。

`hash.rs`：`the_state_hash_version_is_seven` を `the_state_hash_version_is_eight` にする。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core -- hash_covers set_controller_starts attaching_gives ending_control effects_of_gone the_loop_key_holds the_state_hash_version`
Expected: FAIL（`set_controller` などがない、版が 7）

- [ ] **Step 3: 作る**

- `GameObject` の手書きの `Clone` とループの鍵の網羅の分解に、新しい項目を足す。`GameObject::new` の引数は増やさない（新しい項目の初めの値は `None` と `false`）。
- `GameState` のループの鍵は、`continuous: _` をやめ、効果ごとの `(affected をスロットで, effect, duration)` を含める。`Continuous::timestamp` は含めない。
- `set_control_since` の `expect(dead_code)` を外し、`set_controller` から呼ぶ。
- この時点で `set_controller`、`set_attached`、`add_effect`、`end_effects` を呼ぶのはテストだけ。E4c の裁定 R1 と同じく、`#[cfg_attr(not(test), expect(dead_code, reason = "read from plan E4d Task N"))]` を付け、読むタスクが外す。
- `fork.rs` の新しい局面は、今の固定の局面と同じく公開の API だけで作る。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

Run: `cargo build --release && ./target/release/mettle dev parity --suite e4c --threads 16`
Expected: 3,460 試合、4,798,504 判断、説明のつかないずれ 0、上限で止めた試合 4（E4c の終わりと同じ数）

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: continuous effects, attachments and spell copies in the state, control changes and their reverting, and state hash version 8 (CR 302.6, 506.4, 613.1b, 613.7e)"
```

---

### Task 2: 層の常在型能力、エンチャント、装備、新しい効果の定義と変換

**Files:**
- Modify: `crates/mettle-core/src/card/mod.rs`、`card/lower_static.rs`、`card/lower.rs`、`card/lower_effect.rs`、`card/effect.rs`、`card/filter.rs`、`testing.rs`（`e4d()`）
- Test: `card/lower_static.rs`、`card/lower.rs`、`card/mod.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 1（`CopyValues` は使わない。`Keywords` は E2 から）
- Produces:

```rust
// card/mod.rs
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LayerStaticDef { pub(crate) slot: AbilitySlot, pub(crate) parts: Vec<LayerPart> }
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LayerPart { pub(crate) affected: Filter, pub(crate) change: LayerChange }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LayerChange {
    LandType { subtype: u32, mana: Option<ManaType>, replace: bool }, // layer 4, CR 305.6, 305.7
    AddTypes(u16),                                                    // layer 4
    LoseAllAbilities,                                                 // layer 6
    SetBasePt { power: BasePt, toughness: BasePt },                   // layer 7b, CR 613.4b
    Pump { power: i32, toughness: i32 },                              // layer 7c
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BasePt { Fixed(i32), ManaValue }
impl LayerChange { pub(crate) fn layer(self) -> Layer; }
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Layer { Type, Ability, SetPt, ModifyPt }   // 4, 6, 7b, 7c
impl FaceDef {
    pub(crate) fn layers(&self) -> &[LayerStaticDef];
    pub(crate) fn enchant(&self) -> Option<&TargetKind>;
    pub fn power(&self) -> Option<i32>;   // the printed power, for parity's summary (decided 18)
}
impl StaticKinds { pub(crate) const LAYERS: StaticKinds; }   // 1 << 7
impl CardPool {
    pub(crate) fn intrinsic(&self, t: ManaType) -> &ManaAbilityDef;   // slot Engine(BasicLandMana(t))
    pub(crate) fn copy_token(&self) -> Option<DefId>;
    /// CR 205.3i: one of the 17 land types (names compared only as the pool is built).
    pub(crate) fn is_land_type(&self, subtype: u32) -> bool;
}
// card/filter.rs: Filter gains
pub(crate) not_subtypes: SmallVec<[u32; 2]>,
pub(crate) attached: bool,
// card/effect.rs: Eff gains
Pump { what: ObjSet, power: Qty, toughness: Qty },          // CR 611.2c, 611.2d
GainKeywords { what: ObjSet, keywords: Keywords },
GainControl { what: ObjSet, until_end_of_turn: bool },       // CR 613.1b
CreateTokenCopy { of: ObjSet, keywords: Keywords },          // CR 707.2, 707.9a
CopySpell { what: ObjSet, new_targets: bool },               // CR 707.10, 707.10c
Attach,                                                      // equip: the source to target 0, CR 701.3a
// testing.rs
pub(crate) fn e4d() -> Arc<CardPool>;                  // e4c's inputs + decided 2's 12 cards, built once
pub(crate) fn e4d_with(extra_yaml: &str) -> Arc<CardPool>;
pub(crate) fn def_e4d(name: &str) -> DefId;
```

- [ ] **Step 1: 落ちるテストを書く**

`card/lower_static.rs` の `mod tests`：
- `the_twelve_e4d_cards_lower`：決めたことの 2 の 12 枚が、それぞれ1枚だけのプールで `lower` を通る。値は決めたことの 7 の表のとおり。たとえば次のとおり。
  - Test Moon：`layers()` が1つで `slot` は `Printed(0)`。部分は1つ、`LandType { subtype: Mountain, mana: Some(Red), replace: true }`、フィルターは土地で基本でない。
  - Test Opal：部分は2つ（`AddTypes(クリーチャー)`、`SetBasePt { ManaValue, ManaValue }`）。どちらのフィルターも `types: エンチャント`、`not_subtypes: [Aura]`、`other: true`。
  - Test Humbler：部分は2つ（`LoseAllAbilities`、`SetBasePt { Fixed(1), Fixed(1) }`）。
  - Test Blessing：`enchant()` が `Object(クリーチャー)`。`layers()` の部分は `Pump { 1, 1 }`、フィルターは `attached: true`。
  - Test Sword：`activated` の1つが `slot: Keyword(2)`、ソーサリーの時期、対象は「あなたがコントロールするクリーチャー」、効果は `Eff::Attach`。
  - Test Usurper：誘発の効果が `Seq[GainControl { until_end_of_turn: true }, Untap, GainKeywords(HASTE)]`。
  - Test Reflection：`CreateTokenCopy { keywords: HASTE }`。Test Echo Mage：`CopySpell { new_targets: true }`。
- `layer_refusals_name_the_missing_feature`：次の IR を持つ合成のカード（テストの中で作る）が、決めたことの 7 の理由で拒否される。
  - 条件を持つ `pump` の常在型能力、`owner` を持つ層のフィルター
  - `grant` と `remove_types` の常在型能力、`subtypes` を持つ `add_types`
  - `types` を持つコピーの例外、キーワードでない例外の能力、`remember` 付きのトークンのコピー
  - `to` を持つ `gain_control`、`count` を持つ `copy_spell`、`exchange_control`
- `static_kinds_mark_layers`：E4d のプールの `static_kinds()` に `LAYERS` が立つ。E4c のプールでは立たない。

`card/mod.rs` の `mod tests`：
- `the_copy_token_is_there_only_with_a_token_copy`：E4d のプールの `copy_token()` は "Copy token" という名前の、トークンで、クリーチャーで、0/0 の、能力のない定義で、DefId は Zombie Army Token の次。E4c のプールでは `None`。
- `one_intrinsic_mana_ability_per_basic_land_type`：`intrinsic(t)` の `slot` は `Engine(BasicLandMana(t))` で、`{T}` で `t` を出す。

`card/lower.rs` の `mod tests`：
- `equip_numbers_after_the_printed_abilities`：Test Sword の装備が `Keyword(2)` で、表示の番号が 3（`AbilitySlot::number`）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core -- the_twelve_e4d layer_refusals static_kinds_mark the_copy_token one_intrinsic equip_numbers`
Expected: FAIL（`static ability land type (plan E4)` などで拒否される）

- [ ] **Step 3: 作る**

- 層の常在型能力の変換は `card/lower_static.rs` に置く。キーワードのループ（`lower.rs:108-114`）は、エンチャントと装備を拒否しないようにする。
- `Filter::not_subtypes` と `attached` は、すべてのフィルターで変換する。`other` は、今まで拒否していた常在型能力のフィルターでも変換する。
- Copy token の定義はプールが作る（入力のカードにはない）。トークンの定義の最後に足す。
- `testing::e4d()` は決めたことの 2 の順のプール。この時点では、変換した能力はまだ働かない（Task 3〜7 で働く）。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: layer static abilities, enchant and equip, and the effects that pump, grant keywords, gain control and copy in card definitions (CR 613.1, 702.5a, 702.6a, 707.10)"
```

---

### Task 3: 層の計算と `Chars`、キャッシュ

**Files:**
- Create: `crates/mettle-core/src/layers.rs`
- Modify: `crates/mettle-core/src/chars.rs`、`card/filter.rs`（`fits_chars`）、`procs/effect/refs.rs`（`relation_fits`）、`runtime.rs`（キャッシュ）、`game.rs`（`state_mut` で捨てる）、`invariants.rs`、`lib.rs`、`procs/priority.rs`、`procs/pay.rs`、`procs/mana.rs`、`label.rs`（マナ能力の並びが反復子になる）
- Test: `layers.rs` と `chars.rs` の `mod tests`、`invariants.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 1（`Continuous::effects`、`LayerEffect`）、Task 2（`LayerStaticDef`、`LayerChange`、`CardPool::intrinsic`）
- Produces:

```rust
// layers.rs
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Characteristics {
    pub(crate) card: DefId, pub(crate) face: u8,          // after layer 1 (CR 707.2)
    pub(crate) types: u16, pub(crate) supertypes: u8,
    pub(crate) subtypes: SmallVec<[u32; 4]>,             // sorted
    pub(crate) colors: Colors,
    pub(crate) abilities: bool,                           // still has `card`'s printed abilities
    pub(crate) intrinsic: SmallVec<[ManaType; 1]>,        // CR 305.6, in the order added
    pub(crate) keywords: Keywords,
    pub(crate) power: Option<i32>, pub(crate) toughness: Option<i32>,   // through layer 7c, no counters
}
impl Characteristics {
    pub(crate) fn printed(pool: &CardPool, card: DefId, face: u8) -> Characteristics;
    pub(crate) fn fits(&self, f: &Filter, controller: PlayerId, you: PlayerId) -> bool;   // calls fits_chars
}
// card/filter.rs: the one body of the characteristics part (decided 4); Chars::fits calls it too
impl Filter {
    pub(crate) fn fits_chars(&self, types: u16, supertypes: u8, subtypes: &[u32], colors: Colors,
                             controller: PlayerId, you: PlayerId) -> bool;
}
// procs/effect/refs.rs: this, other and attached (CR 301.5a, 303.4b), for Game::matches and the layers
impl Game {
    pub(crate) fn relation_fits(&self, f: &Filter, id: ObjectId, source: Option<ObjectId>) -> bool;
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct LayerState { changed: Vec<(ObjectId, Characteristics)> }   // by ObjectId
impl LayerState { pub(crate) fn get(&self, id: ObjectId) -> Option<&Characteristics>; }
impl Game {
    /// N2: reads only the state and the pool, never `chars` or `matches` (decided 5).
    pub(crate) fn compute_layers(&self) -> LayerState;
    pub(crate) fn layers_live(&self) -> bool;   // decided 5's fast path, negated
}
// chars.rs
impl Game {
    pub fn copiable_def(&self, id: ObjectId) -> Option<DefId>;          // CR 707.2 (decided 18)
    pub fn mana_abilities_of(&self, id: ObjectId) -> Vec<AbilityRef>;   // the layered order (N1)
}
impl<'g> Chars<'g> {
    pub(crate) fn mana_abilities(&self) -> impl Iterator<Item = &'g ManaAbilityDef> + 'g;  // was a slice
}
// runtime.rs: Caches gains `layers: OnceLock<Arc<LayerState>>`, filled by `Game::chars`, emptied by `Game::state_mut`
```

- [ ] **Step 1: 落ちるテストを書く**

`layers.rs` の `mod tests`（盤面は `put` と `ready` で作る）：
- `anthem_pumps_its_controllers_creatures`：P1 の Test Anthem で、P1 の Test Bear は 3/3、P2 の Test Bear は 2/2。
- `a_creature_entering_has_the_anthem_at_once`（CR 611.3c）：Anthem の後に唱えた Test Bear は、戦場に出た直後から 3/3。
- `moon_makes_nonbasic_lands_mountains`（CR 305.7）：Test Moon の下で、Test Crypt は山のサブタイプを持ち、`mana_abilities_of` は `Engine(BasicLandMana(Red))` の1つだけ。Test Island は変わらない。
- `crypt_depends_on_moon_in_either_order`（CR 613.8a、613.8b）：Moon と Crypt を、どちらを先に出しても、Crypt は `{R}` だけを出し、Test Island は沼でなく `{U}` だけを出す。
- `crypt_alone_makes_every_land_a_swamp`：Moon がなければ、Test Island の `mana_abilities_of` は `{U}` の後に `{B}`。
- `humbler_and_opal_in_either_order`（CR 613.6、613.4b）：N5 のとおり。Humbler が古いとき Humbler 4/4、Anthem 3/3、Bear 1/1。Opal が古いとき、すべて 1/1。どちらでも Humbler の `activated`、`triggered`、`keywords` は空。
- `humbled_creatures_lose_keywords_protection_and_triggers`：Humbler の下で、Test Paladin の `protection()` と `keywords()` は空。Humbler の後に出た Test Herald の戦場に出たときの誘発は、スタックに置かれない。
- `stored_effects_apply_in_their_layers`：テストで `add_effect` した `ModifyPt`（7c）、`GrantKeywords`（6）、`Copy`（1）が、それぞれ P/T、キーワード、名前と P/T に出る。後の `Copy` が前の `Copy` を置き換える。
- `counters_add_after_layer_7c`：Humbler の下の、+1/+1 カウンターを2つ持つ Bear は 3/3。
- `sword_pumps_what_it_is_attached_to`（CR 301.5a）：テストで `set_attached` した Test Sword の付いた Bear は 4/2、もう1体の Bear は 2/2。
- `counter_overflow_clamps`：カウンターの差が i32 を超えると、P/T は i32 の端に寄る（0 にならない）。

`chars.rs` の `mod tests`：
- `the_cache_follows_an_anthem_leaving`（Review Focus）：Anthem があるときに Bear の P/T を読んでキャッシュを埋め、Anthem を破壊する。その直後に読む Bear は 2/2。
- `the_fast_path_reads_printed_values`：層の常在型能力も保存した効果もない E4c のプールの試合では、キャッシュは埋まらない。

`invariants.rs` の `mod tests`：
- `a_stale_layer_cache_is_caught`：テストの道具で、今の状態と違う `LayerState` をキャッシュに入れると、`check_invariants` が新しい不変条件の番号で失敗する。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core -- layers:: chars:: a_stale_layer_cache`
Expected: FAIL（`compute_layers` がない）

- [ ] **Step 3: 作る**

- 計算は決めたことの 3 の順（N2〜N5）。層のフィルターの判定は、計算途中の `Characteristics::fits` と `Game::relation_fits`（`Game::matches` もこれを呼ぶようにする）。
- `LandType { replace: true }` が外すのは、`CardPool::is_land_type` が真のサブタイプ（CR 205.3i）。
- `Game::chars`：戦場のオブジェクトで、`layers_live()` なら、キャッシュの `LayerState` に入っていればその値を `Chars::layered` に入れる。
- `Game::state_mut` はキャッシュを捨てる（決めたことの 5）。
- マナ能力の並びを反復子にした所（優先権の選択肢、支払いの計画、表示）は、並びの順を変えない。
- `Game::mana_abilities_of` は `Chars::mana_abilities` の順の `AbilityRef`。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

Run: `cargo build --release && ./target/release/mettle dev parity --suite e4c --threads 16`
Expected: E4c の終わりと同じ数

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: the layers (copy, type, ability, base and modified power and toughness) with dependency, read through Chars and cached until the state changes (CR 613.1-613.8)"
```

---

### Task 4: 継続的効果を作る効果、期間、クリンナップ、コントロール

**Files:**
- Create: `crates/mettle-core/src/procs/continuous.rs`
- Modify: `crates/mettle-core/src/procs/effect/mod.rs`、`procs/effect/objects.rs`（増員）、`procs/cleanup.rs`、`procs/turn.rs`、`state/turn.rs`（`extra_cleanup`）、`procs/sba.rs`（集めることと行うことを分ける）、`procs/ending.rs`、`invariants.rs`
- Test: `procs/continuous.rs`、`procs/cleanup.rs`、`procs/sba.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 1（`add_effect`、`end_effects`、`set_controller`）、Task 2（`Eff::Pump`、`GainKeywords`、`GainControl`）、Task 3（層）
- Produces:

```rust
// procs/continuous.rs
impl Game {
    /// CR 611.2c: the battlefield objects of `set` now, in its order.
    pub(crate) fn pump(&mut self, set: SmallVec<[ObjectId; 1]>, power: i32, toughness: i32);
    pub(crate) fn grant_keywords(&mut self, set: SmallVec<[ObjectId; 1]>, k: Keywords);
    pub(crate) fn gain_control(&mut self, id: ObjectId, to: PlayerId, duration: Duration);
}
// procs/sba.rs
impl Game {
    /// CR 514.3a: whether a check would perform anything (one judge with `sba`).
    pub(crate) fn sba_would_act(&self) -> bool;
}
// state/turn.rs
impl TurnState { pub(crate) fn extra_cleanup(&self) -> bool; pub(crate) fn set_extra_cleanup(&mut self, on: bool); }
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/continuous.rs` の `mod tests`：
- `growth_ends_in_cleanup`（CR 514.2。Review Focus）：Test Growth の後、Test Bear は 5/5。クリンナップの後に読むと 2/2。
- `rally_hastens_the_creatures_there_at_resolution`（CR 611.2c）：Test Rally の後、P1 のクリーチャーは速攻を持つ。その後に出た P1 のクリーチャーと、P2 のクリーチャーは持たない。
- `usurper_steals_untaps_and_hastens`：
  - P1 の Test Usurper が P2 のタップした Test Bear を対象にする。解決の後、Bear は P1 のコントロールで、アンタップしていて、速攻を持ち、P1 は攻撃に使える。
  - クリンナップで P2 に戻り、`control_since` はそのターン。
- `a_thiefs_concession_returns_control_at_once`（CR 800.4a。Review Focus）：3人の試合で、P1 の Usurper が P2 の Bear を得た後、P1 が投了すると、Bear はすぐ P2 のコントロールに戻り、戦場に残る。Usurper はゲームを離れ、試合は P2 と P3 で続く。
- `two_steals_ending_together_return_to_the_first_controller`（CR 613.1b。Review Focus）：P1 の Bear を、同じターンに P2、次に P3 が `gain_control(.., EndOfTurn)` で得る（テストの道具で効果を実行する）。クリンナップの後、Bear は P1 のコントロール。
- `amass_adds_a_missing_subtype`（CR 701.47a）：Army がサブタイプを持たない増員（`e4d_with` のテスト用のカード）で、Army がそのサブタイプを得る（`AddSubtype`、`Permanent`）。持っていれば効果を足さない。

`procs/cleanup.rs` の `mod tests`：
- `a_death_in_cleanup_gives_priority_and_another_cleanup`（CR 514.3a）：-1/-1 カウンターを2つ持つ Bear に Test Growth を唱える。クリンナップで修整が終わり、状態起因処理で Bear が死に、アクティブ・プレイヤーが優先権を得る。全員がパスすると、もう一度クリンナップ・ステップが始まる（`StepBegan { Cleanup }` が2回）。
- `a_quiet_cleanup_gives_no_priority`：何も起きないクリンナップでは優先権を出さない（E2 の G8 のまま）。

`procs/sba.rs` の `mod tests`：
- `sba_would_act_agrees_with_the_check`：`one_check_follows_the_old_order` の局面で `sba_would_act()` は真、状態起因処理の後は偽。

`invariants.rs` の `mod tests`：
- `no_permanent_is_controlled_by_one_who_left`（CR 800.4a）：テストの道具で、ゲームを離れたプレイヤーにパーマネントのコントロールを与えると、`check_invariants` が新しい不変条件の番号で失敗する。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core -- continuous:: cleanup:: sba_would_act no_permanent_is_controlled`
Expected: FAIL（`effect pump (plan E4)` などで、カードがプールに入らない）

- [ ] **Step 3: 作る**

- 効果の実行（N9）：集合は解決のときに戦場にあるものに絞る。量は一度だけ求め、i64 を i32 に寄せる。
- `gain_control` は `Control { to, from: 今のコントローラー }` を足してから `set_controller`（決めたことの 9）。
- クリンナップ（決めたことの 8）：`clear_damage` の直後に `end_effects(|e| e.duration == EndOfTurn, ..)`。その後、`sba_would_act()` か待っている誘発があれば、`extra_cleanup` を立て、`EndStep` と状態起因処理と誘発を先に通す優先権を積む。クリンナップの次のステップは、`extra_cleanup` なら（下ろしてから）もう一度クリンナップ。
- `sba` を、集める純粋な部分と行う部分に分け、`sba_would_act` は集める部分とレジェンド・ルールの組で判定する。行う順と出来事は変えない。
- CR 800.4a（N10 の順）：`remove_from_game` で、オーナーのものが離れた後に `end_effects(|e| matches!(e.effect, Control { to, .. } if to == p), ..)`、スタックの能力と遅延誘発を消し、まだコントロールしているものを追放する。
- 増員（`effect/objects.rs:172-175` の「needs layers (plan E4d)」）：+1/+1 カウンターの後、Army が層の後でそのサブタイプを持たなければ `AddSubtype` を `Permanent` で足す。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

Run: `cargo build --release && ./target/release/mettle dev parity --suite e4c --threads 16`
Expected: E4c の終わりと同じ数

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: pump, keyword and control effects until end of turn, the cleanup step's expiry and extra cleanup, and control ending when its player leaves (CR 514.2, 514.3a, 611.2c, 613.1b, 800.4a)"
```

---

### Task 5: オーラと装備品

**Files:**
- Create: `crates/mettle-core/src/procs/attach.rs`
- Modify: `crates/mettle-core/src/procs/cast.rs`（オーラの対象）、`procs/resolve.rs`（オーラの解決）、`procs/sba.rs`、`procs/effect/mod.rs`（`Eff::Attach`）、`procs/zone_move.rs`（付き先なしのオーラ）、`events.rs`（`Event::Attached`）、`invariants.rs`
- Test: `procs/attach.rs` の `mod tests`、`tests/fork.rs`

**Interfaces:**
- Consumes: Task 1（`set_attached`、`attached_to`）、Task 2（`FaceDef::enchant`、`Eff::Attach`、`Filter::attached`）、Task 3（層）、Task 4（`sba` の集める部分）
- Produces:

```rust
// events.rs
Event::Attached { object: ObjectId, to: ObjectId }   // CR 701.3a
// procs/attach.rs
impl Game {
    /// CR 701.3a, 701.3b, 301.5c: nothing unless both are on the battlefield and it may attach.
    pub(crate) fn attach(&mut self, id: ObjectId, host: ObjectId);
    /// CR 704.5m, 704.5n, 704.5p: (Auras to the graveyard, objects to unattach), in battlefield order.
    pub(crate) fn attachment_sbas(&self) -> (Vec<ObjectId>, Vec<ObjectId>);
}
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/attach.rs` の `mod tests`：
- `blessing_enchants_any_creature`：P1 が Test Blessing を唱えると、`ChooseTarget` の選択肢は戦場のクリーチャーすべて（P2 のものも、戦場の順）で、表示は `Target {name} ({controller})`。P2 の Test Bear を選ぶと、解決の後 Blessing は Bear に付き、Bear は 3/3、`Event::Attached` が `ZoneChange` の後に記録される。
- `blessing_needs_a_creature`：クリーチャーがなければ、Blessing を唱える選択肢は出ない。
- `blessing_whose_target_left_does_not_resolve`（CR 608.3b。Review Focus）：対応で Bear が戦場を離れると、Blessing は `DidNotResolve` でオーナーの墓地へ行き、戦場に出ない。
- `a_dead_host_drops_its_aura_and_equipment`（CR 704.5m、704.5n。Review Focus）：Blessing と Test Sword が付いた Bear が死ぬと、次の状態起因処理で Blessing は墓地へ、Sword は戦場に残り `attached_to` が `None`。
- `equip_moves_the_sword_at_sorcery_speed`（CR 702.6a）：
  - 選択肢の表示は `Activate Test Sword ability 3`。相手のターン、スタックが空でないとき、メイン・フェイズでないときは出ない。
  - Bear に装備すると Bear は 4/2。もう1体の Bear に装備し直すと、前の Bear は 2/2 に戻り、Sword のタイムスタンプが増える（CR 701.3c）。
- `equipping_the_same_creature_again_does_nothing`（CR 701.3b）：同じ Bear にもう一度装備しても、タイムスタンプも出来事も変わらない。
- `an_aura_keeps_its_controller_when_the_host_is_stolen`（CR 303.4e）：P1 の Blessing が付いた P2 の Bear を P1 の Test Usurper が得ても、Blessing は P1 のコントロールで Bear に付いたまま。
- `equipment_falls_off_what_stops_being_a_creature`（CR 704.5n）：Test Opal でクリーチャーになった Test Anthem に Sword を装備し、Opal が戦場を離れると、次の状態起因処理で Sword が外れる。

`tests/fork.rs`：
- `PINNED_WITH_EFFECTS`：P1 が Test Sword を装備した Test Bear に Test Growth を唱えて解決した直後の局面の状態のハッシュ。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core -- attach::`
Expected: FAIL

- [ ] **Step 3: 作る**

- オーラの呪文の対象は `enchant` の1つ（決めたことの 10）。唱えられるかの判定と `ChooseTarget` は、今の呪文の対象と同じ手順を通す。
- オーラの解決：今の呪文の対象の調べ直し（CR 608.2b）を、パーマネントの呪文のオーラにも当てる。合法なら `move_object_with` の後に `attach`。
- `move_object_with` は、付き先の決まっていないオーラを戦場に出す要求を `Refused` にする（E4e が付き先の判断を足す）。
- 状態起因処理（N13 の順）：`attachment_sbas` を検査の始めに集め、外すものを最初に、オーラを墓地に置くことをレジェンド・ルールの後に行う。`sba_would_act` にも入れる。
- 付くことの保護（CR 702.16c、702.16d）は、この時点では今の `protected_from` に、付いているものの第1層の後の定義（`Chars::def_id`）を渡す（古いエンジンと同じ。N7）。Task 7 が `Quality::Object` に変える。
- 不変条件：`attached_to` を持つのは戦場のオブジェクトだけ。
- E4c の `place`（効果で戦場に置く）のオーラは、決めたことの 10 のとおり拒否される。E4d までのカードにはない。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: Auras cast onto a target, equip, attachment state-based actions and the attached filter (CR 303.4, 701.3, 702.6a, 704.5m, 704.5n)"
```

---

### Task 6: トークンのコピー、呪文のコピー、新しい対象

**Files:**
- Create: `crates/mettle-core/src/procs/copy.rs`
- Modify: `crates/mettle-core/src/procs/effect/mod.rs`、`procs/zone_move.rs`（呪文のコピーを作る、トークンのコピー）、`runtime.rs`（`copies_left`）、`procs/sba.rs`（CR 704.5e）、`decision.rs`（`ChangeTarget`）、`label.rs`、`cr.rs`、`events.rs`（`CopyCreated`）、`engine.rs`、`invariants.rs`（(7)、コピーの不変条件）
- Test: `procs/copy.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 1（`LayerEffect::Copy`、`spell_copy`）、Task 2（`Eff::CreateTokenCopy`、`CopySpell`、`CardPool::copy_token`）、Task 3（層）
- Produces:

```rust
// decision.rs
/// CR 707.10c, 115.7d: target `index` of the copy `spell`: option 0 keeps `current`,
/// option k picks options[k - 1].
DecisionKind::ChangeTarget { spell: ObjectId, index: u8, current: Target, options: Vec<Target> }
// events.rs
Event::CopyCreated { object: ObjectId, of: ObjectId }   // CR 707.10
// procs/copy.rs
impl Game {
    pub(crate) fn copiable_values(&self, id: ObjectId) -> CopyValues;   // CR 707.2, 707.9b
    pub(crate) fn create_token_copy(&mut self, of: ObjectId, controller: PlayerId, extra: Keywords) -> Option<ObjectId>;
    pub(crate) fn copy_spell(&mut self, of: ObjectId, controller: PlayerId) -> Option<ObjectId>;
}
// cr.rs
pub(crate) const CHANGE_TARGET: &str = "115.7d";
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/copy.rs` の `mod tests`：
- `a_token_copy_takes_copiable_values_only`（CR 707.2。Review Focus）：+1/+1 カウンターを1つ持ち Test Growth を受けた Test Bear を、P1 が Test Reflection でコピーする。
  - トークンの名前は Test Bear、2/2、速攻を持ち、トークンで、オーナーとコントローラーは P1。`GameObject::card()` は Copy token。
  - `TokenCreated` の前に `Copy` の効果があり、`TokenCreated` の時点で名前が Test Bear。
- `a_copy_of_a_copy_keeps_the_exception`（CR 707.9b）：そのトークンを、例外のないトークンのコピーの効果（`e4d_with` のテスト用のカード）でコピーすると、新しいトークンも速攻を持つ。
- `a_token_copy_triggers_as_it_enters`：Test Usurper のトークンのコピーを作ると、その戦場に出たときの誘発がスタックに置かれる。
- `a_token_copy_enters_tapped_under_frost_orb`（CR 614.1d。KD-11）：P2 の Test Frost Orb があるとき、P1 が作る Bear のトークンのコピーはタップ状態で出る。
- `echo_mage_copies_a_kicked_bolt_kicked`（CR 707.2、707.10）：P1 がキッカーを払った Test Kicker Bolt で P2 を対象にし、P1 が対応で Test Echo Mage を唱える。誘発がその Bolt を対象にして解決すると、コピーがスタックの一番上にあり、新しい対象を聞かれて残すと、コピーは P2 に 4 点与える。
- `a_spell_copy_is_not_cast`（CR 707.10）：コピーを作っても `SpellCast` はなく、P2 の Test Leech（相手が唱えるたびに誘発）は誘発しない。`Event::CopyCreated` を記録する。
- `change_target_offers_the_other_legal_targets`（CR 707.10c、115.7d）：
  - `ChangeTarget` の決める人はコピーのコントローラー、cr は `115.7d`。0 番の表示は `Keep target P2`、ほかは `New target {who}` で `legal_targets` の順。今の対象とコピー自身は選択肢にない。
  - 選ぶとコピーの対象が変わる。ほかに合法な対象がなければ聞かない。
- `a_spell_copy_ceases_to_exist_off_the_stack`（CR 704.5e）：解決したコピーは墓地へ移り（`ZoneChange`）、次の状態起因処理で消える。その間も不変条件 (7) が通る。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core -- copy::`
Expected: FAIL

- [ ] **Step 3: 作る**

- トークンのコピーは決めたことの 11 の順。`create_tokens` と同じ手順（「タップ状態で出る」の判定を含む）を、コピーの効果を足してから通す。
- 呪文のコピーは決めたことの 12。`create_object` がスタックへの生成を項目と一緒に行い、項目なしのスタックへの生成を拒否する（Q55）。項目はもとの項目の選択をすべて写す。
- `ChangeTarget` は効果のタスクとして、コピーごと、対象の番号の順に聞く（N15）。
- `copies_left` は `tokens_left` と同じ形（E4a の K9）。CR 704.5e は CR 704.5d と同じ場所で行う。
- 不変条件：(7) は呪文のコピーを数えない。スタックにない呪文のコピーは `copies_left` にある。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: token copies with their exceptions, spell copies with every choice including kicker, and new targets for a copy (CR 707.2, 707.9, 707.10, 115.7d, 704.5e)"
```

---

### Task 7: 層の後の特性で判定する保護と振り返り

**Files:**
- Modify: `crates/mettle-core/src/procs/creatures.rs`（`protected_from`）、`procs/targets.rs`、`procs/combat/mod.rs`、`procs/damage.rs`、`procs/attach.rs`、`procs/effect/mod.rs`（`Known`）、`procs/effect/refs.rs`、`procs/triggers/detect.rs`、`chars.rs`（`looked_back`）
- Test: `procs/creatures.rs`、`procs/triggers/detect.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 3（層）、Task 6（トークンのコピー）
- Produces:

```rust
// procs/creatures.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Quality { Object(ObjectId), Def(DefId) }
impl Game {
    /// CR 702.16a: the one protection judge (decided 13).
    pub(crate) fn protected_from(&self, id: ObjectId, source: Quality, source_controller: PlayerId) -> bool;
}
// procs/effect/mod.rs: Known gains (still Copy)
pub(crate) copiable: DefId, pub(crate) types: u16, pub(crate) supertypes: u8,
pub(crate) colors: Colors, pub(crate) abilities: bool,
// chars.rs
impl<'g> Chars<'g> { pub(crate) fn looked_back(pool: &'g CardPool, k: &Known) -> Chars<'g>; }
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/creatures.rs` の `mod tests`：
- `a_red_token_copy_cannot_block_the_paladin`（CR 702.16f）：P2 の、Test Ogre（赤）のトークンのコピーは、攻撃している P1 の Test Paladin（赤からの保護）をブロックする選択肢に出ない。Test Bear のトークンのコピーは出る。
- `damage_from_a_red_token_copy_to_the_paladin_is_prevented`（CR 702.16e）：Paladin が Ogre のトークンのコピーをブロックすると、Paladin へのダメージは軽減される。
- `spells_and_abilities_still_judge_by_their_definition`：Test Bolt（赤）は Paladin を対象にできない（今のまま。`Quality::Def`）。

`procs/triggers/detect.rs` の `mod tests`：
- `a_humbled_martyr_dying_draws_nothing`（CR 603.10a）：Test Humbler の下で Test Martyr が死んでも、Martyr の誘発はスタックに置かれない。
- `an_animated_enchantment_dying_triggers_the_mourner`（CR 603.10a、700.4）：Test Opal でクリーチャーになった Test Anthem が死ぬと、Test Mourner が誘発する。
- `a_token_copy_of_the_martyr_dying_draws`：Martyr のトークンのコピーが死ぬと、そのコントローラーが引く誘発がスタックに置かれる。
- `known_holds_what_it_was`：死んだ Humbler の下の Martyr の `Known` は `abilities: false`、クリーチャーのタイプ。死んだ Opal の下の Anthem の `Known` はエンチャントとクリーチャーのタイプ。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core -- red_token_copy damage_from_a_red spells_and_abilities_still humbled_martyr animated_enchantment token_copy_of_the_martyr known_holds`
Expected: FAIL

- [ ] **Step 3: 作る**

- 保護（決めたことの 13）：ブロック（`combat/mod.rs:166`）、ダメージ（`damage.rs:55-58`）、付くことの状態起因処理は `Quality::Object`。対象にすること（`targets.rs:154`）は `Quality::Def`。
- `Known`（決めたことの 14）：`known_of` が層の後の特性から埋める。`Chars::looked_back` は `copiable` の定義の面に重ねる。
- `detect.rs:107` と `refs.rs:254` は `Chars::printed(k.card)` の代わりに `Chars::looked_back`。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: protection judged on a permanent source's characteristics after layers, and dies triggers looking back at what the object last was (CR 702.16, 603.10a)"
```

---

### Task 8: 照合の道具：E4d のカード、デッキ、写し、要約、KD-12〜14

**Files:**
- Modify: `crates/mettle-parity/src/cards.rs`（`E4D_CARDS`、`card_sets_e4d`）、`decks.rs`（`e4d_deck`、`DeckKind::E4d`）、`snapshot.rs`（`DecisionDetail::ChangeTarget`、名前、P/T、マナ能力の番号、`ObjRef`）、`known.rs`（KD-12、KD-13、KD-14、KD-11）、`run.rs`
- Test: `crates/mettle-parity/tests/snapshot.rs`、`tests/known_layers.rs`（新）、`tests/known_replacement.rs`、`src/cards.rs` と `src/decks.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 2〜7 のすべて
- Produces:

```rust
// crates/mettle-parity/src/cards.rs
pub const E4D_CARDS: [&str; 131];   // E4C_CARDS, then decided 2's 12 cards
pub fn card_sets_e4d() -> CardSets;
// crates/mettle-parity/src/decks.rs
DeckKind::E4d
pub fn e4d_deck(game_seed: u64, seat: u8, size: usize, land_permille: u32) -> Vec<&'static str>;
    // seed splitmix64(game_seed ^ (0xDE4D_0000 + seat)), the E4c shape
// crates/mettle-parity/src/snapshot.rs
DecisionDetail::ChangeTarget { spell: ObjRef, index: u8, current: TargetRef, options: Vec<TargetRef> }
```

- [ ] **Step 1: 落ちるテストを書く**

`src/cards.rs` の `mod tests`：
- `e4d_cards_extend_e4c`：`E4D_CARDS` の先頭 119 枚は `E4C_CARDS`、残りは決めたことの 2 の順。
- `e4d_pools_line_up`：新旧のプールで、トークンの定義を除いて名前の順が対応し、Copy token が両方にある。

`src/decks.rs` の `mod tests`：
- `e4d_decks_are_deterministic_and_use_the_new_cards`：同じ種で同じデッキ。1,000 の種で、12 枚がそれぞれ少なくとも1回出る。Test Crypt は土地として引く。

`tests/snapshot.rs`：
- `change_target_snapshots_match`：Echo Mage の場面で、新旧の写しが同じ `ChangeTarget`。
- `a_token_copy_is_named_as_what_it_copies`：Bear のトークンのコピーの後、新旧の要約の名前が Test Bear で、P/T が同じ。
- `an_animated_enchantment_shows_no_power`：Opal でクリーチャーになった Anthem の要約は、新旧とも P/T なし（決めたことの 18）。
- `a_moon_land_offers_its_one_mana_ability_alike`：Moon の下の Test Crypt の `ActivateMana` の番号が新旧で 0。
- `choose_replacement_with_a_token_copy_of_the_thief`：Test Thief のトークンのコピーと Test Thief がある場面の `ChooseReplacement` の写しが新旧で同じ（決めたことの 16）。

`tests/known_layers.rs`（新）：
- `kd_12_a_kicked_copy_is_explained`：Echo Mage が キッカーを払った Kicker Bolt をコピーする試合を、ずれまで回す。ずれが KD-12 として説明される。
- `kd_13_a_red_token_copy_blocking_the_paladin_is_explained`、`kd_13_damage_from_a_red_token_copy_is_explained`
- `kd_14_a_humbled_martyr_is_explained`、`kd_14_an_animated_enchantment_dying_is_explained`
- 否定のテスト（KD にしないもの）：
  - `kd_12_not_for_an_unkicked_copy`：キッカーを払っていない Bolt のコピーのずれ
  - `kd_13_not_for_a_nontoken_blocker`：トークンのコピーでないクリーチャーのブロックの選択肢のずれ
  - `kd_13_not_without_protection`：保護を持たない攻撃クリーチャーのずれ
  - `kd_14_not_without_humbler_or_opal`：能力を失う効果もタイプを変える効果もない死亡のずれ
  - `kd_14_not_with_other_differences`：誘発のほかにもずれがある要約

`tests/known_replacement.rs`：
- `kd_11_a_tapped_token_copy_under_frost_orb_is_explained`：Frost Orb のコントローラーの相手が作るトークンのコピーのタップ状態のずれが KD-11 として説明される。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: FAIL

- [ ] **Step 3: 作る**

- カードとデッキは E4c の形に合わせる（`assert_derived_from_e2` で確かめられる形）。
- 写しと要約（決めたことの 18）：
  - 新しい側の名前は `Game::copiable_def` の名前。P/T はコピーできる値の定義に印刷の P/T がなければ出さない（`FaceDef::power`）。
  - マナ能力の番号は `Game::mana_abilities_of` の位置。
  - `ChangeTarget` は古いエンジンの `ChangeTarget { spell, index, current, options }` を `old_ids` で対応させる。
- KD（それぞれ CR の根拠と、決めたことの 15 の説明を書く）：
  - KD-12（CR 707.2、707.10）：要約のずれで、違いがプレイヤーのライフかパーマネントのダメージ（とそれで死んだもの）だけであり、直前の比べから後に、キッカーを払った呪文のコピーが解決したとき（mettle-core の出来事の記録の `CopyCreated` と、もとの項目のキッカー）。
  - KD-13（CR 702.16e、702.16f、707.2）：(1) `DeclareBlocker` の選択肢のずれで、古い側にだけある攻撃クリーチャーがすべて保護を持ち、ブロックするクリーチャーがトークンのコピーで、コピーできる値がその保護の性質を持ち Copy token は持たないとき。(2) 要約のずれで、違いが保護を持つパーマネントのダメージだけであり、直前の比べから後の戦闘ダメージの発生源にそうしたトークンのコピーがあるとき。
  - KD-14（CR 603.10a）：判断か要約のずれで、違いが片方のスタック（または `OrderTriggers` の選択肢）にだけある死亡誘発1つであり、直前の比べから後に死んだオブジェクトの mettle-core の `Known` が、能力を失っているか、印刷のタイプと違うとき。
  - KD-11：トークンがクリーチャーかを、mettle-core の層の後の特性で判定する（決めたことの 15）。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: PASS

Run: `cargo build --release && ./target/release/mettle dev parity --suite e4c --threads 16`
Expected: E4c の終わりと同じ数

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-parity
git commit -m "mettle-parity: the E4d card sets and decks, new-target snapshots, copies named as what they copy, layered mana ability numbers, and KD-12 to KD-14 for kicked copies, protection against token copies and printed look-back (CR 707.10, 702.16, 603.10a)"
```

---

### Task 9: 組 e4d、`mettle dev parity --suite e4d`、出口のゲート、文書

**Files:**
- Modify: `crates/mettle-parity/src/suite.rs`（`e4d()`、`e4d_smoke()`）、`src/report.rs`（E4d の仕組みの数）、`tests/suite.rs`、`crates/mettle-mtg/src/main.rs`
- Modify（文書）：`CLAUDE.md`、`docs/00 Home.md`、`docs/09 Roadmap/Roadmap.md`、`docs/08 Testing/Testing Strategy.md`、`docs/12 Open Questions.md`（Q47、Q54、Q55）、この計画（frontmatter と Execution notes）

**Interfaces:**
- Consumes: Task 8 のすべて
- Produces:

```rust
// crates/mettle-parity/src/suite.rs
pub fn e4d() -> Vec<Config>;         // E2's 84 rows, E4d decks, seeds splitmix64(0x2026_E4D0 ^ i), cap E4D_MAX_DECISIONS
pub fn e4d_smoke() -> Vec<Config>;   // E2-smoke's 4 rows, 30 games each, cap E4D_SMOKE_MAX_DECISIONS
pub const E4D_MAX_DECISIONS: u64 = E4C_MAX_DECISIONS;
pub const E4D_SMOKE_MAX_DECISIONS: u64 = E4C_SMOKE_MAX_DECISIONS;
// crates/mettle-parity/src/report.rs: GameReport gains #[serde(skip)] attached: u64, copies: u64
```

- [ ] **Step 1: 落ちるテストを書く**

`src/suite.rs` の `mod tests`：
- `e4d_has_the_e2_rows_with_e4d_decks`（`assert_derived_from_e2` を使う）
- `every_suite_row_has_its_decision_cap` を広げ、e4d の行を `E4D_MAX_DECISIONS` に固定する。

`tests/suite.rs`：
- `e4d_smoke_has_no_unexplained_divergence`（`run_smoke` を使う）：
  - 説明のつかないずれが 0。上限で止めた試合の数は、測った数に固定する。
  - E4d の仕組みが働いたことを `GameReport` の数で確かめる：`Attached` の数が 0 より多い、コピー（`CopyCreated` と Copy token の `TokenCreated`）の数が 0 より多い。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity suite`
Expected: FAIL

- [ ] **Step 3: 組と CLI を作る**

- `--suite e4d` と `--suite e4d-smoke` を、ヘルプと知らない組の文言に足す。

- [ ] **Step 4: ゲートを回す**（どれもバックグラウンドで、1つずつ）

Run: `./target/release/mettle dev parity --suite e4d --threads 16`
Expected: 3,460 試合、説明のつかないずれ 0。

- 説明のつかないずれが出たら、次のどちらかにする。
  - mettle-core の誤りなら直す。単体テストとともに別のコミットにする。
  - 古いエンジンの CR からのずれなら、決めたことの 15 に書き足し、KD-15 以降を、再現するテストと否定のテストとともに載せる（同時に終わる2つのコントロールの効果は、ここに当たる。決めたことの 9）。
- 上限で止めた試合は、その数と、それがどれも両方のエンジンで同じ終わらないループであることを確かめて書く。

Run: e4c、e4b、e4a、e3b、e3、e2、e1 のゲートを `--threads 16` で。
Expected: どれも説明のつかないずれ 0。判断の数と上限で止めた試合の数は、E4c の終わりと同じ。

- e4c：4,798,504 判断、上限 4
- e4b：4,441,992 判断、上限 1
- e4a：4,749,739 判断
- e3b：5,168,439 判断
- e3：8,164,813 判断
- e2：13,573,681 判断
- e1：16,730,467 判断

- [ ] **Step 5: 速さを測る**

- e2 の遅い設定を `--threads 1` で、論理 CPU 4（マスク 0x10）に固定し、E3b の終わりの木（64ea875）と交互に2回ずつ測る。
- 比が 1.10 以下であること。超えたら、大きい所から直してから先へ進む。
- e4d のゲートの時間も、e4c のゲートと比べて書く（予算はない。層のキャッシュを変わった所だけ直すのは E5）。

- [ ] **Step 6: 確かめる**

Run: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
Run: WSL で `CARGO_TARGET_DIR=$HOME/mettle-target cargo test --workspace`
Run: `./target/release/mettle dev cr-check && py -3 -I tools/vault/check_links.py docs`
Expected: すべて通る。リンクの確かめの出力は空。mettle-core と mettle-parity に `expect(dead_code)` も `allow(dead_code)` も残っていない。

- [ ] **Step 7: 文書**

- `CLAUDE.md`：
  - 段階の段落を「E4d done、E4e next」にし、E4d のゲートの数を入れ、E4 の分け直し（決めたことの 1）を書く。
  - 「Where things are」に E4d、コマンドに `--suite e4d` を足す。
- `docs/00 Home.md`、`docs/09 Roadmap/Roadmap.md`：E4d done、E4e next。E4e と E4f の中身（決めたことの 1）。
- `docs/08 Testing/Testing Strategy.md`：E4d の組の段落（ゲート、上限、速さ）と KD-12〜14、KD-11 の広がり。
- `docs/12 Open Questions.md`：
  - Q47：唱えるオーラは E4d、効果で出るオーラの付け先と「出るに際して選ぶ」と再開できる移動は E4e。順で結果が変わる入るときの置換は E4e。
  - Q54：出来事の対応を足す（`Attached`、`CopyCreated`、コントロールの変更と継続的効果が出来事を記録しないこと、同じものに付け直すときの `Attached` のなさ）。
  - Q55：
    - E4d の項目を閉じるか、決めたことの 16 の先へ移す。
    - 決めたことの 15 の見えないもの、写すもの、未決の問い、拒否したものを、計画ごとに書く。
    - 見出しの「E4e (commander and real cards)」を E4f にし、E4e の項目（決めたことの 1）を集める。
- この計画：frontmatter を `status: complete` にし、Execution notes に、実行中の判断と、ゲートと速さの数を書く。

- [ ] **Step 8: Commit**

```bash
git add crates/mettle-parity crates/mettle-mtg
git commit -m "mettle dev parity: the E4d gate (131 synthetic cards, continuous effects and layers) matches the old engine decision by decision"
git add CLAUDE.md docs
git commit -m "docs: plan E4d done; the E4d gate, KD-12 to KD-17, the E4 re-split into E4e and E4f, and the layer behaviours parity cannot see in Testing Strategy, Q47, Q54, Q55 and the plan's Execution notes"
```

---

## Execution notes

実行中の裁定と、計画の文から離れた所を、実行しながら書く。


### 裁定

- **R-a**：Task 2 は、新しい `Eff` の6つの変種（Pump、GainKeywords、GainControl、Attach、CreateTokenCopy、CopySpell）を、何もしない実行の腕とともに先に足し、それぞれに「filled by plan E4d Task N」と書いた。まだ読まれない `FaceDef::layers()` と `enchant()` には `#[cfg_attr(not(test), expect(dead_code, ..))]` を付け、読む課題が外した。計画が変種を実行より先に並べているのと、E4c の裁定 R1 がこの形を決めていたため。
- **R-b**：Task 2 は、E4d の形を「拒否される」と固定していた既存のテスト（`lower.rs` の `unsupported_ir_names_the_plan_that_brings_it`、Blessing の enchant の拒否、`create_token_copy of: This` の拒否）を、E4d がまだ拒否する形（`grant` の常在型能力、`exchange_control`、`count` つきの `copy_spell`）に書き直した。Task 2 Step 4 が mettle-core のテスト全部を回すので、どのみち当たる。
- **R-c**：Task 3 は opus の週の上限（429、12月26日にリセット）で落ちたので、同じ指示のまま sonnet で出し直した。課題ごとのレビューと最後のレビューが引き続き関所になる。
- **R-d**：Task 9 は、1つの課題の下で3回に分けて順に出した。9a が Step 1〜4（組、CLI、スモークのテスト、e4d のゲートと説明のつかないずれの扱い、古い7つのゲート）、9b が Step 5〜6（速さと、WSL を含む確認）、9c が Step 7〜8（文書。9a と 9b の数を使う）。8つの長いゲートと速さの比較と文書は、1つの文脈に収まらない。
- **R-e**：KD-14 は、`Known` を読む代わりに、直前の要約（Humbler か Opal が戦場にいて、死んだパーマネントがいない）を代理にして検出する。`Known` は振り返りの組が空になると残らず、検出器が読むには新しい状態が要る。ゲートの KD-14 の数（12）は Task 9 で調べた。
- **R-f**：照合の見え方（`snapshot.rs`）は、古いエンジンの隠れた「(intrinsic)」の土地タイプの定義を名前の選択肢から外し、`new_option_for_old` で古い選択肢を mettle-core の選択肢に対応づける（隠れたものは「このゲームにない名前」）。KD にはしない。その定義は古いエンジンの実装の産物でカードではなく（プールの対応も隠している）、それを指名しても、このゲームにない名前を指名するのと同じことで、KD にすると e4d-smoke のゲームの約19%が最初の名前の選択で止まる。記録した入力は古い番号のまま。古いエンジンが名前でない名前を出すのは CR 201.4 からのずれで、Q54 に書いた。
- **R-g**：9a のコードを、9c の後にまとめてではなく、9a の直後（38b656d..6a2af4c）にレビューした。KD、組、見え方の正規化は 9a にすべて入っていて、9b と 9c の後で直すと、測った速さとゲートの数が無効になる。9b と 9c は一緒に1回レビューする。
- **R-h**：Step 6 の「`expect(dead_code)` も `allow(dead_code)` も残っていない」は、「E4d が足したものが残っていない」と読む。残っている5つ（`state/combat.rs`、`objects.rs`、`turn.rs` の `cfg_attr(not(test), expect(dead_code))` と、2つの `tests/common/mod.rs` の `allow(dead_code)`）はどれも前の計画から main にあり、理由が付いている。E4d は `objects.rs` の1つを外した。
- **R-i**：最後のブランチ全体のレビューは、d74e40c..de60096（E4d の15コミット）を sonnet で行った。opus のサブエージェントは12月26日の朝まで使えず、計画は待たない。見落としがありうるので、マージの前に、12月26日以降の opus のレビューを頼める。
- **R-j**：最後のレビューは、重ならない道に分けて、sonnet の2つの席で並べて行った。（A）`crates/mettle-core`、（B）`crates/mettle-parity`、`crates/mettle-mtg`、`CLAUDE.md`、文書。全体は 900 KB で、1つの sonnet の文脈には収まらない。席をまたぐ問題は、互いの境界の一覧で確かめた。
- **R-k**：`affected` の絞り込みが部分ごとに違う `Multi` の層の常在型能力は、lowering で拒否する（理由は「(plan E4)」で終わる）。古いエンジンは最初の部分の集合を使い回す（N3）が、それは CR 613 から外れていて、合成のカードでは照合から見えない。サポート済みのカードを誤って動かさない（構築による正しさ）ほうをとる。コストは、そういう実カードが E4f で部分ごとに集合を持つまで mettle-core で未対応になること。
- **R-l**：最後の直しの波は、B の Important 2つ、A の Important（R-k）、2人のレビュアーが「この波で直す」とした軽いもの、KD-12 のダメージの量を固定すること、層6の timestamp の順のテストを入れる。残りは先送りにする。
- **R-m**：レビュアーが「判断しない」とした所は、すべて受け入れる。直しの波は、Q55 に次を載せる：能力に対するプロテクションをソースの定義で判定すること（層5の色の変更が来ると効く）、部分的な依存の輪（古いエンジンの動き N3、CR 613.8b）、`Known` に面の番号がないこと（実際の MDFC）、パーマネント呪文のコピーの項目に並べる CR 111.13、コピーできる定義が P/T を持たないときの `PermanentSummary` が層で決まる P/T を隠すこと。

### 計画の文から離れた所

- **Task 4 の追加のクリーンアップ（CR 514.3a）**：計画の Step 3 と N8 は `EndStep` を積むとしていたが、実装が積むのは `Priority{checked:false}` だけ。全員がパスした枝がすでに `EndStep` を積むので、古いエンジンのように2回積むと古い `EndStep` が残る。照合の判断は変わらない。
- **R-k**（上）：最後のレビューの直しの波で、`affected` の絞り込みが部分ごとに違う `Multi` の層の常在型能力を拒否した。決めたことの N3 は古いエンジンの「最初の部分の集合を使い回す」動きを写すとしていたが、それをやめた。
- **R-f**（上）：古いエンジンの名前の選択肢の正規化。KD ではなく、見え方の変更。
- **R-h**（上）：Step 6 の `dead_code` の読み方。
- **Task 4 の修正**：レビューで、泥棒の連鎖（P1 が P3 の Bear を奪い、P2 が P1 から奪い、P1 が抜けてから P2 が抜ける）で Bear が抜けた P1 に戻ることが見つかった。古いほうのコントロールの効果が終わるとき、残っている一番古い効果が、終わった効果の `from` を引き継ぐようにした（`keep_base_controller`。CR 613.1b）。
- **Task 6**：`create_object` はスタックのオブジェクトを作れず、新しい `create_object_with` が項目のないスタックのオブジェクトを拒否する。呪文のコピーは移動の流れで作る。

### ゲートの数

`--threads 16`、1つずつ。どれも説明のつかないずれは 0。

| 組 | 試合 | 判断 | 説明のついたずれ | 上限で止めた試合 |
| --- | --- | --- | --- | --- |
| e4d | 3,460 | 5,237,105 | 259 | 4 |
| e4c | 3,460 | 4,798,504 | 89 | 4 |
| e4b | 3,460 | 4,441,992 | 41 | 1 |
| e4a | 3,460 | 4,749,739 | 45 | 0 |
| e3b | 3,460 | 5,168,439 | 8 | 0 |
| e3 | 3,460 | 8,164,813 | 12 | 0 |
| e2 | 3,460 | 13,573,681 | 15 | 0 |
| e1 | 3,740 | 16,730,467 | 8 | 0 |

古い7つのゲートは、E4c の終わりと同じ判断の数、上限で止めた試合の数。e4d-smoke は 120 試合、83,456 判断、説明のついたずれ 7、説明のつかないずれ 0、上限で止めた試合 0。

e4d の説明のついたずれの内訳（259）：KD-1 11、KD-5 44、KD-9 2、KD-11 75、KD-13 1、KD-14 12、KD-15 99、KD-16 9、KD-17 6。KD-2、3、4、6、7、10、12 は 0（KD-12 の kicker のコピーは、ゲートの試合に出ない。テストが再現する）。KD-15 から KD-17 と、KD-11 と KD-14 の広がりは、ゲートで見つかったもので、決めたことの 15 に書き足した。mettle-core の誤りは見つからず、mettle-core は変えていない。

上限で止めた4試合はどれも、両方のエンジンで30,000判断すべてが一致し、Test Mirror と Test Bond の終わらない連鎖で終わる（Q55）。

### 速さ

- e2 の遅い設定（`p3-x100-land400-pass300-keep700-concede0-random`、`--threads 1`、論理 CPU 4 のマスク 0x10、64ea875 と交互）：HEAD 89.1 s と 91.5 s、64ea875 104.4 s と 104.4 s。比 0.865（予算は 1.10 以下。E4c の終わりは 0.841）。
- 静かなマシンでのゲートの時間（`--threads 16`）：e4d 350.8 s、e4c 189.3 s（e4d は e4c の1.85倍。判断が9%多く、層の計算のキャッシュが、何か変わるたびに作り直されるため。予算はなく、変わった所だけ直すのは E5）、e2 749.0 s。9a で測った e2 の 1,226 s は、マシンの負荷によるもので、再現しなかった。
