---
type: plan
status: complete
tags: [engine, fork]
updated: 2026-12-25
---

# エンジンのコアの作り直し E4e「プレイヤーの規則と覚えた追放」 実装計画

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `mettle-core` に次のものを入れる。
- プレイヤーの規則（CR 119.7、119.8、702.16j）：効果と常在型能力が作る「ライフが変わらない」「すべてからのプロテクション」と、その期間。問い合わせは1つ（設計 §5.4）
- フェイズ・アウトとフェイズ・イン（CR 702.26、502.1）
- 覚えた追放（CR 607.2a、406.6）：追放したカードを覚え、別の能力が読む
- カードのコピーと、解決の途中で唱えること（CR 707.12、608.2g、118.9）
- 探しているプレイヤーのコントロール（CR 723）と、見つけたカードの追放、追放から唱える許可と好きな色のマナ（CR 609.4b）
- 「出るに際して」のコピーと、コピーが与える能力（CR 707.5、707.9、614.12、616.1c）
- 各ターンの最初の呪文の誘発と、能力の発生源の最後の情報（CR 603.2、608.2h、113.7a）
- E4c の最終レビューの残り（Minor 4a、4b、5、T5 a）

E4d の 131 枚に合成の IR カード 5 枚を加えた 136 枚のデッキで、古いエンジンと判断ごとに一致させる。

**Architecture:**
- **フェイズ・アウトは、領域の並びから外すことで表す**（古いエンジンの手順。P4）。オブジェクトの場所は戦場のままで、戦場の並びからだけ外す。だから戦場を並べて読む所はどれも、変えずにフェイズ・アウトしたものを飛ばす（CR 702.26b）。
- **プレイヤーの規則は、プレイヤーの状態に期間とともに置く**（設計 §5.2 のプレイヤーの行）。問い合わせは `Game::player_rule` の1つで、効果と常在型能力の両方を読む（設計 §5.4）。
- **覚えたものは2つの場所に置く**（古いエンジンと同じ。P8）。1つの解決の中は効果の文脈、能力をまたぐものは状態の部品 `Links`（発生源と名前ごと）。
- **「出るに際して」のコピーは、E4c の「代わりに」の道を通る**（古いエンジンと同じ順。P13）。コピーの値は移動の要求に載せ、移動の流れが、ほかの出るときの置換効果を見る前に当てる。
- **照合は古いエンジンの順を写す**（設計 §4.2 の B1）。CR に反し照合で見えるものは KD-18 以降にする。

**Tech Stack:** Rust 1.99.1 のワークスペース。mettle-core の依存は変えない（serde、smallvec、thiserror、rand_chacha 0.10、rand_core 0.10、mettle-types、mettle-cards）。mettle-parity の依存も変えない。

**Spec:** `docs/superpowers/specs/2026-12-09-engine-core-design.md` の §5.10 の 4 の5つ目の部分。次の節に従う。
- §5.4 の「プレイヤーの規則の問い合わせと、フィルターの判定は1つずつにする」「領域の移動とオブジェクトの生成は1本の流れにする」「特性はすべての領域で計算できる形にする」
- §5.2 の部品の表（プレイヤーにかかる規則と期間、結び付けられたオブジェクト、コピーの元、フェイズ・アウト、このターンの記録）と寿命の決まり
- §6、§7

関係する計画は次のとおり。
- E4d の計画 `docs/superpowers/plans/2026-12-23-engine-e4d-continuous-layers.md`：決めたことの 1（E4 の分け直し。この計画の決めたことの 1 で E4e と E4f の境を決め直す）、N1〜N17、Execution notes は引き続き有効。
- E4c の計画 `docs/superpowers/plans/2026-12-22-engine-e4c-replacement-statics.md`：決めたこと、M1〜M14、Execution notes は引き続き有効。
- E4b（L1〜L14）、E4a（K1〜K11）、E3b（J1〜J13）、E3a（H1〜H16）、E2（G1〜G12）の計画。

E4e に回った課題は `docs/12 Open Questions.md` の Q55（「E4e」の項目と、E4c の最終レビューの残り）と Q47 にある。

## Global Constraints

- ADR-0004：判断の状態機械。
  - エンジンは合法な選択肢だけを出し、CR がプレイヤーに与える選択を黙って自動で決めない。断る選択肢は 0 番（設計 §3、§5.5）。
  - 選択肢が1つの判断と、聞かない判断は、古いエンジンと同じにする。たとえば次のとおり。
    - 「あなたは〜してもよい」（`Optional { May }`）は、行えることがなくても聞く（P9、P10）。
    - 「出るに際して」のコピーの選択は、候補が1つでも聞き、候補が0なら聞かない（P13）。
    - 刻印するカードと、探すカードの選択は、候補の数が選ぶ数以下なら聞かない（P9、P11）。
    - フェイズ・アウト、フェイズ・イン、プレイヤーの規則は判断を出さない（P1、P4、P5）。
  - 判断の CR の文字列は、古いエンジンと同じにする（照合が写しの `cr` を比べる）。
- ADR-0005：試合の動きと出力のバイト列に、HashMap の反復順、浮動小数点、壁時計を使わない。
  - BTreeMap か並べた Vec を使う。
  - `mettle dev parity` の標準出力に時間を入れず、経過時間は標準エラーに `elapsed: <秒>s` と出す。
- CR の番号を引用し、`docs/_external/cr-lf.txt`（2026-06-19 版）で確かめる。`./target/release/mettle dev cr-check` が通ること。プレイヤーのコントロールは CR 723（722 は Preparation Cards）。
- `unsafe` は使わない（ワークスペースで forbid）。
- ツールチェーンは 1.99.1。Windows（MSVC）と WSL の両方で通す。WSL では `CARGO_TARGET_DIR=$HOME/mettle-target` を使う。
- 手元のテストは `cargo test --workspace`。
  - `cargo fmt --all --check` と `cargo clippy --workspace --all-targets -- -D warnings` も通す。
  - 公開の型はすべて `Debug` を持つ。
  - テストでも `unwrap()` を使わない（`unwrap_or_else(|e| panic!("{e}"))`）。`expect` も使わない（E4d の最終レビュー）。
- 古いエンジンは凍結する。`crates/kiln-engine` と `crates/mettle-policy` は変えない。`tests/fixtures/synthetic-ir-cards.yaml` も変えない（古いエンジンの `m3_test_set` とゴールデンが読む）。
- mettle-core が依存するのは mettle-types、mettle-cards、rand_chacha、rand_core、serde、smallvec、thiserror だけ。mettle-data、mettle-library、kiln-engine には dev-dependency でも依存しない（設計 §5.1）。
- 公開する API は、この計画の Interfaces に `pub` と書いたものと、E1〜E4d のものだけ（設計 §5.8）。
  - 状態の部品の項目は非公開にし、部品の外からは部品の `pub(crate)` の関数でしか変えない（設計 §5.2）。
  - 状態のハッシュは derive で取る。
- `Game` は `Send + Sync` のまま（`SharedView` が `Arc<Game>` を持ち、テストが確かめている）。
- 実行中に文字列を比べない。覚える名前、プレイヤーの規則の種類は `lower` で求めた値にする（設計 §5.3）。
- 二重の実装をしない（設計 §6 の 5）。
  - 特性を読むのは `Game::chars` だけ。
  - プレイヤーの規則を読むのは `Game::player_rule` だけ。ライフを払えるかは `Game::can_pay_life` だけ（決めたことの 3）。
  - フィルターの判定は `Game::matches` と `Characteristics::fits` の1組（E4d）。
  - オブジェクトの生成は `create_object_with` の1つ（E4d）。カードのコピーも通す。
  - 戦場に出ることは `move_object_with` を通す。「出るに際して」のコピーも通す。
  - 唱えられるかの判定は `cast_refusals` の1つ。解決の途中で唱えるときも、時期と領域の判定だけを外して同じものを使う（決めたことの 6）。
- カードの書き方（IR、`cards/defs` の YAML、シナリオの形）は変えない。
  - mettle-core のテストと mettle-parity は合成のカードだけを使う。
  - WotC、Scryfall、MTGJSON の内容はコミットしない。
- 古いエンジンの振る舞いのうち、CR に反し、照合で見えるものはまねない。
  - `crates/mettle-parity/src/known.rs` に、CR の根拠と再現するテストとともに載せる（設計 §5.9）。
  - E4e のカードで見えると分かっているものは KD-18〜KD-21 の4つ（決めたことの 12）。ほかにゲートで見つかったら、Task 10 の手順で KD-22 から足す。
  - 照合で見えない違いは、決めたことの 12 に書き、Q54 か Q55 に、それが見えるようになる計画とともに記録する（Task 10）。
- Accepted の ADR と矛盾させない。
  - vault の文書は frontmatter（`type`、`status`、`tags`、`updated`）と `[[リンク]]` を守る。
  - 見つけたことは `docs/12 Open Questions.md` に書く。
- `lower` の拒否の理由は `(plan E4)` のままにする（E4a の決めたことの 1）。
- 速さ：E4e の終わりで、e2 の遅い設定（`p3-x100-land400-pass300-keep700-concede0-random`、`--threads 1`）が、同じ機械で測った E3b の終わりの木（64ea875）より 10% を超えて遅くならないこと（Task 10）。
- ブランチ `feat/engine-e4e` を `feat/engine-e4d` から切り（PR #7 がマージされていれば `main` に載せ替える）、タスクごとにコミットする。
  - push と PR は、ユーザーが頼んだときだけ行う。
  - コミットメッセージの最後に `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` を付ける。

## Review Focus

- **よそのオーラが付いたものがフェイズ・アウトする。** P2 がコントロールする Test Blessing が、P1 の Test Bear に付いている。P1 が Test Shelter を唱える（テストは、Shelter と同じく P1 のパーマネントをすべてフェイズ・アウトする）。
  - 期待：
    - Bear と Blessing がフェイズ・アウトする。Blessing は間接に（CR 702.26g）。
    - P2 のアンタップ・ステップでは何も起きない。P1 の次のアンタップ・ステップで、Bear と Blessing が一緒にフェイズ・インし、Blessing は Bear に付いたまま（CR 702.26g、702.26i）。古いエンジンは Blessing を P2 のアンタップ・ステップで戻す（KD-20）。
  - テスト：Task 3 の `an_opponents_aura_phases_in_with_its_host`。
- **プロテクションを得る前に対象にされた。** P2 が P1 を対象に Test Bolt を唱え、P1 が対応して Test Shelter を唱える。
  - 期待：Bolt は解決するとき対象が不正なので解決しない（CR 608.2b、702.16j）。P1 のライフは変わらない。
  - テスト：Task 4 の `a_bolt_aimed_before_the_shelter_does_not_resolve`。
- **刻印したものがもうない。** Test Scepter が戦場を離れて戻る（新しいオブジェクト。CR 400.7）。戻った Scepter の起動型能力を解決する。
  - 期待：覚えたカードはない（CR 607.2a）。外の「してもよい」も内の「してもよい」も聞き、何も唱えない。コピーは作られない。
  - テスト：Task 5 の `a_returned_scepter_has_nothing_imprinted`。
- **Overseer が去った後の見つけたカード。** Test Overseer のコントローラーが、相手の探すカードを追放した後、Overseer が戦場を離れる。
  - 期待：追放されたカードはもう唱えられない。Overseer が戻っても新しいオブジェクトなので唱えられない（CR 607.2a、400.7）。
  - テスト：Task 6 の `found_cards_are_not_playable_once_the_overseer_leaves`。
- **誘発の後に去った Sentinel。** P2 がクリーチャーでない呪文を唱え、P1 の Test Sentinel が誘発する。それがスタックにある間に、Test Blessing が付いて 3/3 になった Sentinel が破壊される。
  - 期待：支払う額は Sentinel の最後の情報のパワー 3 で（CR 608.2h）、P2 が {3} を払えるなら払うかを聞き、払えないなら聞かずに P1 が引く。古いエンジンはパワーを 0 と読む（KD-18）。
  - テスト：Task 8 の `a_dead_sentinel_charges_its_last_known_power`。

---

## 決めたこと（設計がこの段階について決めていないこと）

1. **E4e の範囲と、E4f との境。**
   - 入れるもの：
     - プレイヤーの規則：「ライフが変わらない」（`LifeCantChange`）と「すべてからのプロテクション」（`ProtectionFromEverything`）を、効果と常在型能力の両方で。問い合わせは1つ（決めたことの 3）
     - フェイズ・アウトとフェイズ・イン（決めたことの 4）
     - 覚えた追放、カードのコピー、解決の途中で支払わずに唱えること（決めたことの 5、6）
     - 探しているプレイヤーのコントロール、見つけたカードの追放、追放から唱える許可（決めたことの 7）
     - 「出るに際して」のコピーと、コピーが与える誘発型能力（決めたことの 8）
     - 各ターンの最初の呪文の誘発、能力の発生源の最後の情報、離れたダメージの発生源の最後の情報（決めたことの 9）
     - E4c の最終レビューの残りのうち Minor 4a、4b、5、T5 a（決めたことの 10）
     - Q55 の「`ChooseReplacement` の写しの DefId」の確かめ（決めたことの 11）
   - E4d の決めたことの 1 は、E4e に「『出るに際して選ぶ』と再開できる移動（Q47）、効果で戦場に出るオーラの付け先（CR 303.4f）、層で与えられた瞬速、R-a」も入れていた。E4e の5枚とそれまでのカードには、これらを使うものがない。
     - 効果で Test Mimic、オーラ、Test Diamond を戦場に出すカードがない（効果が戦場に出すのは、土地を探す Test Fetch などと、Test Diamond 自身の「代わりに」だけ）。
     - 「出るに際して選ぶ」（`as_enters`）を持つ合成のカードがない。
     - 瞬速を与えるカードがない。
   - だから次を E4f「統率者と実在のカード」に移す。E4f の統率者の領域の選択（CR 903.9b）は、移動の途中で聞く判断なので、再開できる移動を最初に使う。実在のカード（Utopia Sprawl、Talion、Animate Dead）も使う。
     - 再開できる移動（Q47）、「出るに際して選ぶ」、効果で出るオーラの付け先、R-a（効果が置いたものの「代わりに」をその場で行うこと。CR 614.6）
     - 層で与えられた瞬速（CR 702.8a）
   - Q55 は「Opposition Agent の置換と、ほかの `rule` の種類が E4f のままでよいかを E4e の初めに確かめる」としていた。決めたこと：
     - Test Overseer が使う3つ（`control_opponents_while_searching`、`would_find_while_searching`、`may_play_exiled_with_this`）は E4e で入れる。Test Overseer は E4e のカード（E4d の決めたことの 2）。
     - ほかの `rule` の種類（1ターンに1つの呪文、手札からだけ、墓地とライブラリーの鍵、レジェンド・ルールなし、速攻のように起動、ライブラリーの一番上から唱える、Underworld Breach）と、条件を持つ規則の常在型能力は E4f のまま。
     - ほかのプレイヤーの規則の種類（`CantLose`、`OpponentsCantWin`、`SpellsCantBeCountered`、`HexproofFrom`、`CantCastSpells`、`DamageCantReduceBelowOne`、`CreaturesCantAttack`、`NoMaximumHandSize`、`UntapDuringOthersUntapSteps`）は E4f（実在のカード）。
   - E4c の Execution notes の R-f は「解決の途中で唱える効果を足す計画（E4e）が `cast_blocker` を通す」とし、Q55 は E4f としていた。Test Scepter が使うので E4e で入れ、`cast_blocker` を通す（決めたことの 6）。解決の途中で唱えるときの分割秒（CR 702.61a）は E4f のまま。
   - E4d の「E4d で入れないもの」が E4e に並べた層のほかの種類（`grant`、`remove_types`、`become`、`exchange_control`、`return_attached`、文章と色を変える効果）、条件を持つ層の常在型能力、インスタントの時期にコントロールを得ることとそれで届く戦闘の項目は、E4e のカードが使わないので E4f に移す。
   - Roadmap、Home、CLAUDE.md、Q47、Q55 を、この境に書き直す（Task 10）。
   - `lower` の拒否の理由は、E4 が終わるまで `(plan E4)` のままにする。
2. **E4e のカードは 136 枚。** 新しいプールの DefId は次の順に 0〜135。
   - 0〜130：E4d の 131 枚（同じ順）。
   - 131〜135：`tests/fixtures/synthetic-ir-cards.yaml` の次の 5 枚を、ファイルの順に。
     - Test Sentinel、Test Scepter、Test Mimic、Test Overseer、Test Shelter
   - 136 以降：トークンの定義。Treasure、Clue、Beast Token、Zombie Army Token、Copy token の順（E4d と同じ形）。
   - 古いエンジンのプールでは、トークンの定義は作るカードの直後に置く（E4d の N14）。照合は `old_ids` で名前の対応を取る（Task 9）。
   - どれも土地でないので、デッキの土地は E4d と同じ 11 枚。
   - E4d までの組（`e3`〜`e4d` など）は今のカードのまま変えない。
3. **プレイヤーの規則**（CR 119.7、119.8、702.16j、611.2a。P1〜P3）。
   - 種類：`PlayerRule { LifeCantChange, ProtectionFromEverything }`。
   - 効果が作るもの：`PlayerState` に `rules: SmallVec<[(PlayerRule, RuleEnd); 2]>` を置く。並べ、重ねない（古いエンジンは重ねて覚えるが、終わるときに一緒に消えるので、見える違いはない）。
     - `RuleEnd::NextTurnOf(PlayerId)`：「あなたの次のターンまで」。効果のコントローラーの次のターンのアンタップ・ステップが始まるとき（`StepBegan` の後、フェイズ・インの前）に終わる（P1）。
     - `RuleEnd::EndOfTurn`：「ターン終了時まで」。クリンナップで、ダメージを取り除くのと一緒に終わる（CR 514.2）。
     - 規則を足しても出来事は記録しない（P1）。判断もない。
     - ゲームを離れたプレイヤーの規則は消す（設計 §5.2 の寿命の決まり。古いエンジンは消さない。離れたプレイヤーの規則は誰も読まないので見えない）。
   - 常在型能力が作るもの：`RuleStatic::Player { who: Rel, rule: PlayerRule }`。戦場の並びのパーマネントの常在型能力（`your_turn` の決まりは E4c のまま）。古いエンジンはこの2つの種類の常在型能力を読まない（P1 の D-P1）。合成のカードにないので見えず、CR どおりにする。
   - 問い合わせ `Game::player_rule(p, rule) -> bool`：効果の規則、次に常在型能力。常在型能力は `StaticKinds::PLAYER_RULES` が立っているときだけ見る。
   - ライフが変わらない（CR 119.7、119.8）：
     - ライフを失うことと得ることは何もせず、出来事も記録しない（`LifeLost`、`LifeGained` なし。P2）。
     - プレイヤーへのダメージは今までどおり `Damage` を記録する（ダメージは与えられ、ライフが減らない。CR 120.3a、119.8）。
     - ライフを払うコストは払えない（CR 119.8）。判定は `Game::can_pay_life(p, n)` の1つ：`n <= 0`、または `ライフ >= n` かつ規則がない。効果のコスト、唱えることと起動することのコスト（ライフの部分を足した額。CR 119.4）、ファイレクシア・マナのライフの払い方が、どれもこれを使う。
     - 古いエンジンは、ファイレクシア・マナのライフの払い方でこの規則を見ない（P2 の D-P2）。Test Shelter を唱えたプレイヤー（土地はフェイズ・アウトしている）が、同じターンに Test Probe（{U/P}）をライフで唱えられる。照合で見えるので KD-21（決めたことの 12）。
   - すべてからのプロテクション（CR 702.16j、702.16b、702.16e）：
     - 対象に選べない。解決のときの対象の判定（CR 608.2b）でも不正。判定は `target_ok` の1つ（P3）。
     - そのプレイヤーへのダメージはすべて軽減する。`DamagePrevented` を記録し、`Damage`、ライフを失うこと、絆魂は起きない（P3）。
     - 攻撃はできる（CR 702.16j は攻撃を禁じない）。プレイヤーにつけるオーラは E4e のカードにない（Q55）。
4. **フェイズ・アウト**（CR 702.26、502.1、506.4、514.2。P4〜P7）。
   - 表し方：`Zones` に `phased_out: Vec<PhasedOut>` を、フェイズ・アウトした順に置く。`PhasedOut { id, controller, host: Option<ObjectId> }`。
     - オブジェクトの場所（`zone_of`）は戦場のまま。戦場の並び（`zone(ZoneId::Battlefield)`）からだけ外す。古いエンジンも同じ（P4）。
     - だから、戦場を並べて読む所（層、規則の常在型能力、誘発、状態起因処理、戦闘、マナ、対象の候補、数えること、ビュー、要約）は、どれも変えずにフェイズ・アウトしたものを飛ばす（CR 702.26b）。
     - 1つのオブジェクトを名指しで調べる所は、`Game::on_battlefield(id)`（並びにある）で判定する。使うのは、対象の判定（`target_ok`）、移動の流れ（フェイズ・アウトしたものは動かさない。ゲームを離れる手順だけは除く）、リンクを書くときの発生源の判定（決めたことの 5）。古いエンジンが場所で判定する所（P6 の終わりの一覧）は、今の mettle-core の判定のままにする。
     - 不変条件：場所が戦場のオブジェクトは、戦場の並びと `phased_out` のちょうど片方にある。
   - `Eff::PhaseOut(ObjSet)`：集合を決め（戦場の順）、次の順でフェイズ・アウトする（P4）。
     1. 集合の各オブジェクトを順に。すでにフェイズ・アウトしていれば飛ばす。
     2. 1つフェイズ・アウトするたびに、それに付いているもの（`attached_to` がそれのもの）を、付いた順（タイムスタンプの順。E4d は付くたびに新しいタイムスタンプを与える）に、再帰的に。
     - `controller` はフェイズ・アウトしたときのコントローラー。
     - `host`：付いている先が同じ出来事でフェイズ・アウトするなら、その先（間接。CR 702.26g、702.26h）。それ以外は `None`（直接）。集合とその付いているものの全体を先に求めて判定する。順は古いエンジンと同じ（集合の中で付いているものが先に来たら、それが先）。
     - 戦闘から取り除く（CR 506.4。E4d の `set_controller` と同じ取り除き方）。
     - 判断、誘発、乱数はない。mettle-core は `Event::PhasedOut { object }` を記録する（古いエンジンは記録しない。Q54）。
   - フェイズ・イン（CR 502.1、702.26c、702.26g）：アンタップ・ステップの始め、`StepBegan` とプレイヤーの規則の終わりの後、アンタップの前。
     - フェイズ・インするもの：直接のもので `controller` がアクティブ・プレイヤーのもの、と、間接のもので `host` がこのときフェイズ・インするもの（連なりは閉じるまで）。
     - フェイズ・アウトした順に、1つずつ戦場の並びの最後に置く（古いエンジンの順。P5）。だから続くアンタップでは、フェイズ・インしたものが最後にアンタップされる。
     - 誘発しない、召喚酔いにならない（`control_since` は変えない。CR 702.26d）。`Event::PhasedIn { object }` を記録する。
     - 古いエンジンは、間接のものをそれ自身のコントローラーのアンタップ・ステップで戻す（P5 の D-Ph2）。照合で見えるので KD-20（決めたことの 12）。
   - クリンナップ（CR 514.2）：フェイズ・アウトしたパーマネントのダメージも取り除く。古いエンジンは取り除かない（P6 の D-Ph5）。照合で見えるので KD-19。
   - 継続的効果とリンクは、フェイズ・アウトしても残す（P6 の D-Ph3。CR 702.26f の「〜である限り」の効果を持つカードがない）。
   - プレイヤーがゲームを離れるとき（CR 702.26k、800.4a。P7）：
     - オーナーのフェイズ・アウトしたものは、ほかのものと一緒にゲームを離れる。誘発しない。
     - コントロールの効果を終えた（E4d）後でもまだそのプレイヤーがコントロールするフェイズ・アウトしたものは、フェイズ・インしてから、ほかのものと一緒に追放する（古いエンジンの順）。CR 702.26n はフェイズ・アウトしたまま待つとする。奪ってから Test Shelter を唱えたプレイヤーが投了するときだけ起きる（Q55）。
     - コントロールがオーナーに戻ったものは、記録のプレイヤー（去った人）のアンタップ・ステップが来ないので、フェイズ・アウトしたまま残る（両方のエンジン。CR 702.26n はやがて戻すとする。Q55）。
   - フェイズの能力（キーワード。CR 702.26a）はない（古いエンジンにもない）。`PhaseOut` の `ChosenFrom` の集合は何もしない（古いエンジンと同じ。`lower` は拒否する）。
5. **覚えた追放**（CR 607.2a、406.6、400.7。P8、P9）。
   - 名前：IR の `remember` の名前は、`lower` がプールの名前の表で `u8` にする（最初に出た順）。
   - 1つの解決の中：`EffectCtx::remembered: SmallVec<[(u8, SmallVec<[ObjectId; 2]>); 1]>`。書くときは同じ名前を置き換える（P8）。
   - 能力をまたぐもの：状態の部品 `Links`。`Link { source: ObjectId, name: u8, objects: SmallVec<[ObjectId; 2]> }` を `(source, name)` の順に並べる。
     - 追放して覚える効果（`Eff::Exile { remember: Some(n) }`）：新しく追放されたもの（移った後の ID）だけを覚える。もとから追放領域にあるものは動かさず覚えない（CR 406.7 の場所は変わらない）。文脈の `n` を置き換え、発生源が戦場にあれば（`on_battlefield`）`Links` の `(source, n)` を置き換える。何も追放しなかったときも空に置き換える（古いエンジンと同じ。P8 の D1.3）。
     - 見つけたカードの追放（決めたことの 7）は、`Links` に足す（置き換えない）。
     - 読む（`ObjRef::Remembered(n)`）：文脈に `n` があればそれ、なければ `Links` の `(文脈の発生源, n)`、なければ空。もうないオブジェクトは使う所で飛ばす（ID は世代つき）。`ObjSet::One(Remembered)` は覚えたものをすべて返す（P8）。
     - 掃除（`prune_links`）：クリンナップの終わりと、能力が終わるとき（`FinishAbility`）。発生源の場所がもう戦場でなく、スタックにその発生源の項目がなく、待っている誘発にもその発生源がないリンクを消す（古いエンジンと同じ時期。P8）。
     - 発生源が戦場を離れて戻れば新しいオブジェクトなので、リンクは引き継がない（CR 400.7、607.2a）。
     - 効果が覚えたものを動かしたとき、覚えた ID を新しいオブジェクトに書き換えること（古いエンジンの `follow_remembered`。CR 400.7j）は入れない。E4e のカードで、動かした後に覚えたものを読む所がない（Scepter のコピーは唱えるとスタックに移るが、その後は読まない）。E4f（Q55）。
6. **カードのコピーと、解決の途中で唱えること**（CR 707.12、707.10、704.5e、608.2g、118.9、601.2a。P10）。
   - `Eff::CopyCard { what: ObjSet, remember: u8 }`：集合の各オブジェクトがまだあれば、同じカードのコピーを同じ領域に作る（CR 707.12）。
     - オーナーとコントローラーは効果のコントローラー（古いエンジンと同じ）。タイムスタンプは新しい。
     - コピーの印：E4d の `GameObject::spell_copy` を `copy` に名前を変え、カードのコピーにも立てる（CR 707.10、707.12）。2つのコピーは同じく、スタックと戦場のほかの領域で消え、カードの数に入らない（古いエンジンも1つの `copies` で持つ）。種類を分ける項目は足さない。
     - `create_object_with` で作る（オブジェクトの生成は1つ）。`Event::CopyCreated { object, of }` を記録する。元がスタックにあれば作らない（`create_object_with` はスタックのオブジェクトを項目なしに作らない。E4e のカードで、覚えたものがスタックにあることはない）。
     - 文脈の `remember` を、作ったコピーで置き換える（作れなければ空）。
     - カードのコピーは、スタックと戦場のほかの領域にあれば、次の状態起因処理で消える（CR 704.5e、707.10a）。出来事はない。E4d の `copies_left` の仕組みを使い、スタックと戦場のほかの領域に作ったときにも覚える。
   - `Eff::Cast(ObjSet)`（IR の `cast { without_paying: true }`。`false` は拒否する）：集合の最初のオブジェクトを、効果のコントローラーが支払わずに唱える。
     - 唱えられるかは `cast_refusals` に「解決の途中」の印を渡して判定する：時期と、手札にあることを判定しない（CR 608.2g）。`cast_blocker`（CR 101.2、601.3）、土地でないこと（CR 305.9）、対象とモード、オーラの付け先、コストは今までどおり判定する。コストは `CastCost::WithoutPaying` だけ（CR 118.9。追加のコストとキッカーは今までどおり。CR 118.9d）。
     - 唱えられれば：カードをスタックに移し（`MoveCause::Cast`。唱える人がコントロールする。CR 601.2a）、`CastCost::WithoutPaying` を決めた状態で `Task::Cast` を Modes から始める。Cost の段は飛ばす。キッカーは払えるなら聞く。X は 0（CR 107.3b）。対象はスロットごとに聞く（候補が1つでも）。払うものがなければ払う段は飛ばす。最後に `SpellCast` を記録し、唱えた記録（決めたことの 9）に入れ、`BecameTarget` を記録する。
     - 優先権は動かさない（CR 608.2g）。効果の枠は `Flow::Yielded` で唱える手続きの下に戻り、唱え終わってから続く。
     - 唱えられなければ何もしない（内の「してもよい」はもう聞いている。P10 の D3.1。CR 101.3）。
     - 解決の途中で分割秒を見ないのは古いエンジンと同じ（E4f）。
   - 判断と CR の文字列：外と内の「してもよい」は `Optional { May }`（608.2d）、対象は `ChooseTarget`（601.2c）、キッカーは `Optional { Kicker }`。
7. **探しているプレイヤーのコントロールと、見つけたカード**（CR 723.2、723.5、701.23a、607.2a、609.4b。P11、P12）。
   - `lower`：
     - `rule: control_opponents_while_searching` → `RuleStatic::ControlSearches`（`StaticKinds::SEARCH_CONTROL`）。
     - `replacement: { event: would_find_while_searching(opponent), instead: exile { what: one triggering, remember: n } }` → `FaceDef::search_exile: Option<u8>`（覚える名前 `n`）。同じ面に `ControlSearches` があり、関係が `opponent` で、「代わりに」がこの形のときだけ。ほかは拒否する（`(plan E4)`）。古いエンジンはこの置換を読まず、コントロールの常在型能力から「found」に結び付ける（P11 の D4.1）。Test Overseer では同じ結果になる。
     - `rule: may_play_exiled_with_this { any_color_mana }` → `RuleStatic::PlayExiled { any_color: bool }`（`StaticKinds::PLAY_EXILED`）。
   - 誰がコントロールするか：`Game::search_controller(searcher) -> Option<(ObjectId, PlayerId)>`。戦場の並びの `ControlSearches` のうち、コントローラーが探す人と違うもので、発生源のタイムスタンプが一番新しいもの（P11）。
   - 探す効果：コントロールする人がいれば、カードを選ぶ判断はその人に聞く（`Pick.who`）。ほかは今までどおり（候補はライブラリーの上から、質を言う探し方だけ「Stop」がある、候補の数が選ぶ数以下なら聞かない、CR の文字列は 701.23a）。
   - 見つけた後：`Searched { player: 探す人, found }` を記録し、コントロールする人がいれば、選んだ順に1枚ずつ追放して、`Links` の `(コントロールする発生源, その面の search_exile)` に足す。公開すること、行き先、残りの行き先は行わない（P11 の D-C2）。カードの後の「切り直す」はいつもどおり行う。
   - コントロールする人は、ビューで探す人のライブラリーを見ない。選択肢の名前だけを見る（古いエンジンと同じ。P11 の D-C1。CR 723.4 からのずれは Q55）。
   - 追放から唱える許可：`Game::exile_permission(card) -> Option<(PlayerId, bool)>`。カードが追放領域にあり、戦場の並びの `PlayExiled` のうち、その発生源のリンク（どの名前でもよい。P12 の D5.2）がカードを含む最初のものの、発生源の今のコントローラーと `any_color`。
   - 優先権の選択肢：手札の後、戦場の前に、追放領域の並びの順で、許可が自分のカード（P12）。
     - 土地はプレイ（`PlayLand`）：メイン・フェイズ、スタックが空、土地のプレイが残っている（CR 305.1、305.2）。プレイしたプレイヤーがコントロールする。
     - それ以外は唱える（`Cast`）：`cast_refusals` が、手札か、許可のある追放領域を「唱えられる場所」として認める。
     - 文字は手札と同じ（`Play X`、`Cast X`）。
   - 好きな色のマナ：許可で唱える呪文の `CastInfo` に `any_color` を立てる（唱え始めたときの許可で決める）。マナ・コストの色の記号、混成の記号、無色との混成の記号を、それぞれ {1} として払う（P12。古いエンジンと同じ）。
     - ファイレクシア・マナの記号、{C}、キッカーなど後から足す部分は変えない（古いエンジンと同じ）。CR 609.4b からのずれだが、Overseer が見つけたファイレクシアかキッカーのカードを、その色のマナなしで唱えるときだけ見え、両方のエンジンが同じなので照合では見えない（Q55）。
8. **「出るに際して」のコピー**（CR 707.5、707.9、614.1c、614.12、614.12a、616.1c。P13、P14）。
   - `lower`：`replacement: { event: would_enter { this }, instead: enter_as_copy { of, except } }` → `Replacement::EnterInstead(Eff::EnterAsCopy { of: Filter, except: CopyExcept })`。
     - `CopyExcept { subtypes: SmallVec<[u32; 1]>, granted: SmallVec<[AbilitySlot; 1]> }`。
     - 例外の能力は、誘発型能力だけを `FaceDef::granted: Vec<TriggeredDef>` に変換する。スロットは `AbilitySlot::Granted(i)`、番号は古いエンジンの隠れた能力の番号（Cd:1025-1062）。その面自身はこの能力を持たない。
     - 例外の `types`、`not_legendary`、`counters`、誘発型でない能力は拒否する（`(plan E4)`）。
   - E4c の「代わりに」の道を使う（P13）：戦場に出ようとすると `Replaced` を記録し、`Eff::EnterAsCopy` の効果の task を積む。オブジェクトは元の領域（スタックなど）に残る。
   - 選ぶ：`ChooseCard { source: このオブジェクト, purpose: Copy, cards }` を効果のコントローラーに聞く。
     - `cards`：0 番は `None`（「Stop」。それ自身として出る）、続けて戦場の並びの順に、それ自身でなく `of` に合う（層の後の特性）もの。相手のものも入る。
     - 候補が1つでも聞く。候補が0なら聞かず、それ自身として出る。CR の文字列は 608.2d（古いエンジンと同じ）。文字は `Copy {who}`。
   - 出る：`MoveRequest::copy(CopyValues)` で移す（`ctx.applied` にこの置換を含むので、もう一度は当てない）。`move_object_with` は、戦場の並びに入れた直後、ほかの出るときの置換効果（タップ状態で出る、カウンターが置かれて出る）を判定する前に、コピーの効果（`Permanent`）を足す。
     - だから出るときの置換効果は、コピーの特性で判定する（CR 707.5、614.12）。コピーした「X 個のカウンター」の X は 0。
     - E4e で、出るものに当たりうるコピーの効果はそれ自身のものだけなので、置換の順（CR 616.1c がコピーを先にする）に選ぶことはない。2つ以上のコピーの効果、コントロールを変えて出す効果（CR 616.1b）は E4f。
     - 古いエンジンは、タップ状態とカウンターを印刷の Test Mimic で判定する（P13 の D1）。E4e のカードで違いが出る組み合わせ（相手の Test Opal でクリーチャーになったエンチャントをコピーし、別の相手の Test Frost Orb があるなど）は、ゲートで見つかったら Task 10 の手順で KD にする。
     - `ZoneChange` を記録するのはコピーの後。だからコピーした「戦場に出たとき」の誘発が誘発する（CR 707.5、603.6a）。
   - コピーの値：`CopyValues` に `subtypes: SmallVec<[u32; 1]>` と `granted: SmallVec<[AbilityRef; 1]>` を足す（`Copy` でなくなる）。
     - 写す値は `copiable_values(of)`（E4d）。例外のサブタイプはまだなければ足す。例外の能力は重ねて足す（コピーのコピーは2つ持つ。CR 707.9a、707.9b。P13）。
     - `AbilityRef` の `card` は与えた定義（Mimic）。
   - 層（第1層）：`Characteristics` に `granted` を足す。`Chars` の誘発型能力の一覧（誘発の検出が読むもの）は、`card` の印刷の誘発型能力、続けて `granted`。能力を失えば（`abilities` が偽）`granted` も失う（CR 613.1f）。
   - 誘発の効果は `node()` が `FaceDef::granted` からも探す。「対象になったとき」（`becomes_target { this }`）の誘発は E4b のまま。
9. **各ターンの最初の呪文と、発生源の最後の情報**（CR 603.2、608.2h、113.7a。P15）。
   - `TriggerWhen::Cast` に `first_each_turn: bool` を足す（`second_each_turn` は拒否のまま）。
   - 唱えた記録：`TurnState::cast: Vec<(PlayerId, DefId)>`（唱えた順。ターンの始めに空にする）。
     - `cast_done` が `SpellCast` を記録する前に足す。解決の途中で唱えたものも足す（コピーを含む。唱えたので。CR 707.12）。呪文のコピー（CR 707.10）は唱えていないので足さない。
     - 足すのは、試合のカードに誘発型能力があるときだけ（古いエンジンの `tracks_spells`。Cd:1379）。ループの鍵が古いエンジンと同じになるように（E4b の L13）。
   - 誘発の判定（P15）：唱えた人が `by` の関係にあり、スタックの呪文が `spell` に合い（今の特性）、`first_each_turn` なら、唱えた記録のうち唱えた人のもので、印刷の定義が `spell` に合うものの数が 1。
   - 発生源の最後の情報（CR 608.2h、113.7a）：
     - パーマネントが戦場を離れるとき（移動の流れ）、それを発生源とする待っている誘発とスタックの能力の項目のうち、まだ持っていないものに、離れる前の `Known` を覚えさせる（`PendingTrigger` と `StackItem` の `source_lki`）。
     - 能力が解決するとき、発生源がもう戦場になければ、文脈の `lki` に `(発生源, Known)` を入れる。だから `PowerOf(This)` などがそれを読む。
     - 古いエンジンは発生源の最後の情報を持たず、パワーを 0 と読む（P15）。照合で見えるので KD-18。
   - 離れたダメージの発生源（Q55）：`deal_damage` は、発生源がもうないとき、文脈の最後の情報から、キーワード（接死、絆魂）、コントローラー、プロテクションの性質を読む（CR 608.2h）。
     - `Known` に `keywords: Keywords` を足す。プロテクションの性質に `Quality::Known(Known)` を足す。
     - 古いエンジンは発生源なしとして扱う（E4d の決めたことの 13）。ゲートで見つかったら Task 10 の手順で KD にする。
10. **E4c の最終レビューの残り。**
    - Minor 4a（CR 406.3a）：裏向きに追放されたカードは特性を持たない。`Game::chars` は、裏向きのオブジェクトに、プールの外の空の面（名前、タイプ、色、能力、マナ・コスト、P/T なし）の `Chars` を返す。フィルターのタイプ、色、名前の判定は合わず、点数で見たマナ・コストは 0。
    - Minor 4b（CR 406.3）：`moved_knowledge` に、移る前に裏向きだったかを渡す。裏向きで追放されていたカードが隠れた領域に移るときは、正体を知るプレイヤーを今のまま（増やさない）にする。
    - Minor 5：置換効果の効果の中の `PlayerRef::Triggering` と `ObjectRef::Triggering` は、`(plan E4)` の理由で拒否する（「a reference to the replaced event in a replacement effect」）。Test Overseer の置換は決めたことの 7 の形で変換するので、これに当たらない。
    - T5 a：`place_as` は、移す前に `Known` を求め、移動が `Moved` のときだけ文脈の `lki` に入れる。
    - R-a は E4f（決めたことの 1）。
11. **照合の写しと要約。**
    - `Purpose::Copy` を足し、古いエンジンの `CardPurpose::Copy` に対応させる。
    - 優先権の選択肢の、追放領域のカードの `Cast`、`PlayLand` は、今の写しの `ObjRef`（名前と場所）で比べる。
    - 要約はフェイズ・アウトしたパーマネントを含めない（両方のエンジンの戦場の並びにない）。
    - `ChooseReplacement` の写し（Q55）：Test Mimic が Test Thief をコピーした場面で、新旧の写しが同じになることを確かめ、Q55 の項目を閉じる（E4d の決めたことの 18 で、名前はコピーできる値の定義の名前）。
    - 要約の項目は足さない。プレイヤーの規則、リンク、フェイズ・アウトは、判断と要約（ライフ、領域、ダメージ）に出る。
12. **照合で見える、見えない、古いエンジンの CR からのずれ。**
    - 照合で見えるもの：
      - **KD-18**（CR 608.2h、113.7a）：Test Sentinel の誘発がスタックにある間に Sentinel が戦場を離れると、古いエンジンはパワーを 0 と読む。コストは {0} で、払う人に「Don't pay / Pay」を聞き、「Pay」なら引かない（P15）。mettle-core は最後の情報のパワーで払うかを聞く。違いは、その誘発の解決の判断（`Optional { PayUnless }` の有無、続く `PayMana`）か、要約（手札とライブラリーの枚数、タップ状態、マナ・プール）に出る。
      - **KD-19**（CR 514.2）：フェイズ・アウトしたパーマネントのダメージを、古いエンジンはクリンナップで取り除かない（P6 の D-Ph5）。違いは、フェイズ・インした後の要約のダメージか、それで死ぬこと（状態起因処理）に出る。
      - **KD-20**（CR 702.26g）：間接にフェイズ・アウトしたオーラと装備品を、古いエンジンはそれ自身のコントローラーのアンタップ・ステップで戻す（P5 の D-Ph2）。付いている先とコントローラーが違うときだけ。違いは、その後の要約（戦場のパーマネント）か判断（対象の候補）に出る。
      - **KD-21**（CR 119.8）：ライフが変わらないプレイヤーに、古いエンジンはファイレクシア・マナの記号をライフで払わせる（P2 の D-P2）。違いは、優先権の選択肢（`Cast` の有無）か、記号の払い方の選択肢（`ChooseSymbolPay`）に出る。
      - ゲート（Task 10）で足したもの：
      - **KD-22**（CR 702.26g）：間接にフェイズ・アウトしたオーラは、付いている先とともに、その先のコントローラーのアンタップ・ステップで戻る。古いエンジンはオーラのコントローラーのアンタップ・ステップまで戻さない（KD-20 の逆向き。相手のターン中に Test Shelter を唱えたとき）。その間は mettle-core の戦場にだけオーラがあり、付いている先のパワーとタフネスはその分大きい。違いは要約か、選択肢の並びの位置がずれた判断に出る。
      - **KD-23**（CR 702.24a、603.4、702.26b）：累加アップキープの誘発が解決するときにパーマネントがフェイズ・アウトしていれば、何も起きない。古いエンジンは戦場にあるかを問わず、払うかを聞き（`Optional { PayUnless }`）、払えなければ聞かずに生け贄に捧げる。違いは、その判断の有無か、要約（オーナーの墓地のそのカード）に出る。
      - **KD-24**（CR 603.10a、707.2）：同時に戦場を離れるとき、先に離れた発生源の誘発を、古いエンジンはコピー可能な値でなくそのカード自身で判定する。Test Mourner をコピーしたトークンや Test Mimic は、自分の後に死ぬクリーチャーを見ない。違いは、スタックか順を選ぶ判断の誘発の数に出る。
      - **KD-14 の追補**（CR 603.10a）：離れたものが状態にもう見えないとき（前の選択で離れた、複数の違いが重なる）は、両エンジンの出来事の記録で判定する。片方だけが記録した死亡の誘発が、すべて、アニメートされていたエンチャントのもの（mettle-core 側。Test Opal がある）か、Test Humbler の下のクリーチャーのもの（古いエンジン側）で、ずれがちょうどその誘発の数だけのとき。
    - ほかにゲートで見つかったものは、Task 10 の手順で決めたことに書き足してから known.rs に載せる。番号は 22 から振る。起こりうるものは次のとおり。
      - 「出るに際して」のコピーの、出るときの置換効果の判定（決めたことの 8）
      - 離れたダメージの発生源の最後の情報（決めたことの 9）
    - 照合で見えないものは、次のとおり扱う。Task 10 で Q54 か Q55 に、見えるようになる計画とともに記録する。番号は P16 の一覧。
      - CR どおりにするもの：
        - プレイヤーの規則の常在型能力が働く（決めたことの 3）
        - ゲームを離れたプレイヤーの規則を消す（決めたことの 3）
        - 裏向きのカードの特性と知識（決めたことの 10）
      - 写すもの：
        - コントロールされた探し方は、カードを選ぶことだけを渡し、公開と行き先を行わない。コントロールする人はライブラリーを見ない（決めたことの 7）
        - 好きな色のマナは、マナ・コストの色と混成の記号だけを {1} にする（決めたことの 7）
        - 覚えたものは置き換え、空でも置き換える。許可はどの名前のリンクでもよい（決めたことの 5、7）
        - 2つの「してもよい」は、何もできなくても聞く（決めたことの 6）
        - カードのコピーのオーナーは作ったプレイヤー（決めたことの 6）
        - 解決の途中で唱えるときに分割秒を見ない（決めたことの 6。E4f）
        - ゲームを離れたプレイヤーのフェイズ・アウトしたもの（決めたことの 4）
        - フェイズ・アウトしたものの継続的効果とリンクを残す、フェイズの能力がない（決めたことの 4）
      - 未決の問い（Q55 に書く）：コントロールする人に、探す人のライブラリーをどう見せるか（CR 723.4）。
13. **ハッシュの版を 9 にする。**
    - Task 1（状態の部品に項目を足す）で `STATE_HASH_VERSION` を 9 に上げ、`tests/fork.rs` の固定の値をすべて書き直す。後のタスクは、同じ版のまま値を書き直す。
    - 固定の値を2つ足す：Test Shelter が解決した後（プレイヤーの規則とフェイズ・アウト）、Test Scepter が刻印した後（リンク）。
    - ループの鍵（E4b の決めたことの 18）は、古いエンジンと同じく次を含む（P16）：
      - フェイズ・アウトの記録（古いエンジンは戦場の並びと `phased_out` を含む）
      - リンク（古いエンジンの `linked`）
      - 唱えた記録を `(プレイヤー, 定義)` の並べて重ねない集合にしたもの（古いエンジンの Lp:186-194）
      - コピーの印（`copy`。古いエンジンの `copies`）
    - 古いエンジンのループの鍵にないもの：プレイヤーの規則（mettle-core は重ねない集合なので、ループで同じ規則を足しても鍵は変わらない）、発生源の最後の情報（含めない。タイムスタンプと同じく、古いエンジンにない派生の値）、`CastInfo` の `any_color`（スタックの項目として含む）。
14. **速さ。** 新しい仕組みは、使うカードがなければ何もしない。
    - フェイズ・インは `phased_out` が空なら何もしない。
    - プレイヤーの規則の問い合わせは、規則の並びが空で `StaticKinds::PLAYER_RULES` が立っていなければ、すぐ偽を返す。
    - 探す人のコントロールと追放の許可は、`StaticKinds` の印が立っていなければ探さない。
    - 発生源の最後の情報は、離れるパーマネントを発生源とする項目があるときだけ求める。
    - 唱えた記録は、誘発型能力のある試合だけ（決めたことの 9）。
    - e2 の遅い設定のカードには、どれもない。Task 10 で測る。

## 古いエンジンの振る舞い（写すもの）

行番号は `crates/kiln-engine/src` のもの（1495126 の時点）。略号は E4d の計画と同じ（「Ly」`layers.rs`、「En」`engine.rs`、「E」`effects.rs`、「Cd」`card.rs`、「At」`attach.rs`、「Cb」`combat.rs`、「Tg」`targets.rs`、「Tr」`triggers.rs`、「S」`sba.rs`、「V」`view.rs`、「Lp」`loops.rs`、「Sp」`support.rs`、「Ct」`counters.rs`、「Cs」`cast.rs`、「M」`mana.rs`）に、「Rp」`replacement.rs` を足す。G1〜G12、H1〜H16、J1〜J13、K1〜K11、L1〜L14、M1〜M14、N1〜N17 は変わらない。この節に RNG を引く所はない（Test Tutor の後の切り直しは、別の効果として今までどおり引く）。

**P1. プレイヤーの規則の状態と効果**（En:229-235、672-698、1746-1749、E:1757-1771、Ly:1056-1060、At:265-295）
- `player_rules: Vec<(受けるプレイヤー, 種類, 終わりのプレイヤー)>` と `player_rules_eot: Vec<(受けるプレイヤー, 種類)>`。重ねて覚え、消すときは同じものを一緒に消す。ハッシュには空でないときだけ入る。
- 効果：`who` が決まらなければ何もしない。`until_end_of_turn` なら `player_rules_eot` に、でなければ終わりのプレイヤーを効果のコントローラーにして `player_rules` に足す。出来事、判断、乱数はない。
- 「次のターンまで」は、終わりのプレイヤーがアクティブ・プレイヤーになるアンタップ・ステップの始め（`StepBegan` の後、フェイズ・インの前）に消える（CR 611.2a）。`player_rules_eot` はクリンナップの `end_turn_effects`（ダメージを取り除いた後）で消える。
- ゲームを離れたプレイヤーの規則は消さない（D-P4）。
- 問い合わせは2つ。`has_player_rule` は効果だけ、`player_has_rule` は効果と常在型能力を読む。ライフが変わらないこととすべてからのプロテクションは `has_player_rule` で読むので、この2つの常在型能力は働かない（D-P1）。

**P2. ライフが変わらない**（En:1083-1102、E:4021-4027、Cs:340-385）
- `lose_life`：量が 0 か規則があれば、何もせず 0 を返す。`gain_life`：量が 0、ゲームにいない、規則がある、のどれかなら何もしない。どちらも、何もしないときは出来事を記録しない。
- プレイヤーへのダメージは `Damage` を記録してから `lose_life` を呼ぶ。
- 効果のコストと、唱えるときと起動するときのコストのライフの部分（`can_pay`）：`n <= 0 || (life >= n && 規則がない)`。
- D-P2：ファイレクシア・マナの記号をライフで払う道（`shape_payable` の `paid_life`、Cs:369-379）は規則を見ず、`life >= 合計` だけを見る。払えたことになり、`lose_life` は何もしない。

**P3. すべてからのプロテクション**（Tg:156-180、349-360、397-414、En:2579-2597）
- 対象の候補：プレイヤーが席の順で先、次にパーマネント。規則のあるプレイヤーは候補にない。候補が1つでも `ChooseTarget` を聞く。
- 解決のときの対象の判定でも不正（CR 608.2b）。
- ダメージ：受けるプレイヤーがゲームにいなければ何もしない。規則があれば `DamagePrevented { source, target, amount }` を記録して終わる。戦闘ダメージの印、統率者ダメージ、`Damage`、ライフを失うこと、絆魂はない。
- 攻撃はできる。プレイヤーにつけるオーラの判定は見ない。

**P4. フェイズ・アウト**（E:1752-1756、At:217-243）
- `PhaseOut`：集合を戦場の並びの順で決める（`ChosenFrom` は空）。各 ID に `phase_out(id)`。
- `phase_out(id)`：オブジェクトがないか、戦場の並びになければ何もしない。そうでなければ次の順。
  1. 戦場の並びから外す（ほかの順は保つ）。
  2. `phased_out.push((id, 今のコントローラー))`。
  3. 戦闘から外す（攻撃、ブロック、`blocks` から。攻撃クリーチャーの「ブロックされた」は残る）。
  4. 付くことの表で、それに付いているもの（表の順）に、再帰的に `phase_out`。付くことの表は変えない。
- 出来事、誘発、判断、乱数はない。

**P5. フェイズ・インとアンタップ**（En:1742-1786、At:245-263）
- アンタップ・ステップ：`StepBegan` → 規則を消す（P1）→ `phase_in(アクティブ・プレイヤー)` → アンタップ → `EndStep`。
- `phase_in(p)`：`phased_out` のうち記録したコントローラーが p のものを外し、フェイズ・アウトした順に、場所がまだ戦場のものを戦場の並びの最後に足す。タップ状態、タイムスタンプ、`control_since` は変えない。出来事はない。
- だから続くアンタップでは、フェイズ・インしたものが最後にアンタップされる（`Untapped` の順）。
- D-Ph2：間接にフェイズ・アウトしたものも、それ自身のコントローラーで記録され、そのプレイヤーのアンタップ・ステップで戻る。付き先とコントローラーが違えば、付き先より先に戻り、フェイズ・アウトした付き先に付いたまま戦場に残る（オーラの判定は場所しか見ないので、墓地に行かない）。

**P6. フェイズ・アウトしたものを飛ばす所と、見る所**
- 戦場の並びを読む所は飛ばす：
  - 状態起因処理（S:55-70、64、119、135、235）、付くことの状態起因処理（At:137）
  - 層と規則の常在型能力（Ly:559-575、660）、誘発（Tr:193）
  - 集合と数（E:2602-2607、2662-2676）、対象（Tg:186、206）、戦闘の候補（Cb:79、116、282）
  - マナと優先権の選択肢（M:415、478、En:2073、2192）、ビュー（V:610-612、684）
- 対象が解決のときに合法か（Tg:389-393）は、場所と並びの両方を見る。
- `place`（E:2744-2751）は、場所が戦場で並びにないものを動かさない。
- D-Ph5：クリンナップのダメージの取り除き（En:1951-1956）は並びだけを見る。
- 場所で判定する所（At:111-126、148、158、178-196、Cs:151、1166、E:1342、En:2558、Ly:1193、V:187、535、542、Tr:600）は、ID を名指しするときだけ届く。
- D-Ph3：継続的効果とリンクは残る。

**P7. プレイヤーがゲームを離れるとき**（En:1183-1244）
- オーナーのものは、すべて外して消す（`phased_out` からも）。誘発しない。
- 去る人がまだコントロールするもの（戦場の並びと `phased_out` の両方から集める）：フェイズ・アウトしていれば並びに戻してから、ほかのものと一緒に追放する（`ZoneChange` を記録する）（D-Ph4）。

**P8. 覚えたもの**（E:69、418-430、2077-2095、2837-2867、En:222-224、657-658、2536-2563）
- 2つの入れ物：`EffectCtx::remembered`（名前ごと。書くときは置き換える）と `linked: Vec<(発生源, 名前, ID の並び)>`。
- `exile_all`：もとから追放領域にあるものは飛ばし、移った後の新しい ID だけを覚える。発生源が戦場の並びにあれば、`linked` の `(発生源, 名前)` を置き換える（空でも。D1.3）。文脈も置き換える。
- 読む：文脈、次に `(ctx.source, 名前)` のリンク、なければ空。もうない ID は使う所で飛ばす（ID は世代つき）。`ObjectSet::One(Remembered)` はすべてを、単体の参照は最初の1つを返す。
- `follow_remembered`（E:418-430）：効果が覚えたものを手札とライブラリーのほかへ動かすと、覚えた ID を新しい ID に書き換える。E4e は写さない（決めたことの 5）。
- `prune_links`：クリンナップの終わりと `finish_ability` で、発生源が戦場になく、スタックにその発生源の項目がなく、待っている誘発にもないリンクを消す。
- D1.1〜D1.4：置き換える（足さない）、鍵が名前だけ（どの能力かを見ない）、空でも置き換える、掃除が遅い。

**P9. Test Scepter の戦場に出たときの誘発**（E:1140-1146、1217-1236、2552-2568、2626-2660、4272-4289、3650-3712、V:303-336）
- `May`：いつも聞く。`Optional { May }`、決める人は効果のコントローラー、cr 608.2d、「No」「Yes」。
- 「Yes」：候補は手札の順で、フィルター（インスタント、点数で見たマナ・コストが 2 以下）に合うもの。選ぶ数は `min(1, 候補の数)` で、必ず選ぶ（「Stop」はない）。
  - 候補 0：判断はない。何も追放せず、リンクを空に置き換える。
  - 候補 1：聞かずに取る。
  - 候補 2 以上：`ChooseCard { Exile }`、cr 608.2d、「Exile X」。
- 追放は表向き。出来事は `ZoneChange` だけ。

**P10. カードのコピーと、解決の途中で唱えること**（E:1919-1935、3229-3252、Cs:705-759、823-1153、886-888、913-962、1006-1096、1116-1152、Ct:139-169、S:152、209-211）
- 外の `May` はいつも聞く。
- `CopyCard`：覚えたものの各 ID がまだあれば、コピーを作る。
  - 同じ定義。オーナーとコントローラーは効果のコントローラー（D3.2）。同じ領域の並びの最後。タップなし、新しいタイムスタンプ、`control_since` は今のターン。
  - `copies` に入れ、`CopyCreated { object, of }`（cr 707.12）を記録する。文脈の名前を作ったコピーで置き換える（作れなければ空）。
- 内の `May` はいつも聞く。「Yes」なら集合の最初の1つを唱えようとする。
  - `can_cast_free`：唱えられない規則（`cast_allowed`）、土地でないこと（CR 305.9）、モードと対象のスロット、オーラの付け先、`WithoutPaying` の形が払えること（追加のコストとコストの増加は残る。CR 118.9d）。時期と領域は見ない。
  - 唱えられなければ何もしない（D3.1）。
- 唱える：スタックに移し（コピーの印は残る）、コントローラーを唱える人にし、項目のコストを `WithoutPaying` にする。
  - 段：Modes → Cost（飛ばす）→ Kicker（払えるなら `Optional { Kicker }` を聞く）→ X（0。CR 107.3b）→ Symbols → Targets（スロットごとに `ChooseTarget`、cr 601.2c、候補が1つでも聞く）→ Pay（払うものがなければ飛ばす）→ PayOther → Done。
  - Done：唱えた記録（P15）、`SpellCast`、`BecameTarget`。優先権は与えない。効果はその後に続く。
- 唱えなかったコピーは、次の状態起因処理で出来事なしに消える（CR 704.5e）。唱えたコピーは解決の後オーナー（Scepter のコントローラー）の墓地に移り、状態起因処理で消える。覚えた元のカードは追放領域に残る。

**P11. 探すことのコントロール**（Rp:566-580、E:1473-1556、3647-3712、3827-3906、Sp:591-593）
- `search_controller(searcher)`：戦場の並びの規則の常在型能力のうち `ControlOpponentsWhileSearching` で、コントローラーが探す人と違うもの。発生源のタイムスタンプが一番新しいもの。
- 探す：候補はライブラリーの上から。質を言う探し方だけ `min` 0。`Pick.who` はコントロールする人（いなければ探す人）。
  - 判断：`ChooseCard { Search }`、cr 701.23a。選択肢は「Stop」（`min` 0 のときだけ）と「Find X」。
  - 候補の数が選ぶ数以下で順がなければ、聞かずにすべて取る。
- 見つけた後：`Searched { player: 探す人, found }` を記録する。コントロールする人がいれば、選んだ順に1枚ずつ追放し（`ZoneChange`）、`linked[(コントロールする発生源, "found")]` に足して終わる。公開、分ける選択、行き先、残りの行き先は行わない（D-C2）。
- 置換効果の中身は読まない（D4.1、D-C3）。ビューは変わらず、コントロールする人は選択肢の名前だけを見る（D-C1）。

**P12. 追放から唱える許可と好きな色**（Rp:582-605、En:2066-2221、2241-2260、Cs:657-700、1301-1315、1598）
- `exile_permission(card)`：`linked` が空でなく、カードが追放領域にあるとき、戦場の並びの規則の常在型能力のうち `MayPlayExiledWithThis` で、その発生源のリンク（どの名前でもよい。D5.2）がカードを含む最初のものの、（発生源のコントローラー、`any_color_mana`）。
- 優先権の選択肢：パス、手札、（mettle-core にない区分：統率領域、ライブラリーの一番上、墓地）、追放領域（追放領域の並びの順で、許可がそのプレイヤーのもの）、戦場。
  - 土地は `PlayLand`（ソーサリーの時期で、土地のプレイが残っている）。プレイした人がコントロールする。
  - それ以外は、唱えられれば `Cast`。
  - 文字は手札と同じ（`Play X`、`Cast X`）。
- 唱える：`begin_cast` は移す前に許可を読み、`any_color` なら呪文を `any_color_spells` に入れる。コントローラーは唱える人（CR 601.2a）。
- `spell_shape`：呪文の（能力でない）マナ・コストの色、混成、無色との混成の記号を {1} にする。ファイレクシア・マナ、{C}、後から足すキッカーは変えない（D5.1）。

**P13. 「出るに際して」のコピー**（Rp:229-276、En:2366-2370、2248、E:2796-2800、1815-1834、307-309、647-684、3264-3297、3787-3822、Ly:479-545、578-595、En:951-953、1004-1050、Cd:1025-1062、V:315-336）
- `replace_entering`：置換効果を持つプールで、オブジェクトがあり、`would_enter { this }` で「代わりに」がタップやカウンターでない最初の能力を、まだ当てていなければ、`Replaced` を記録し、効果の task を積む。オブジェクトは動かない。呼ぶ所は、唱えた呪文の解決（`Resolved` の後）、土地のプレイ、効果の `place` の3つ。
- 効果：候補は戦場の並びの順で、それ自身でなく `of` に合う（層の後）もの。`Pick { who: 効果のコントローラー, purpose: Copy, max: 1, min: 0 }`。
  - 候補 0：聞かず、それ自身として出る。
  - 候補 1 以上：必ず聞く。選択肢は `None`（「Stop」）と候補（「Copy {who}」）、cr 608.2d。
- 選んだ後：`copy_values_with` は、コピーできる値（一番新しいコピーの効果か、定義）に、例外のサブタイプ（まだなければ）と与える能力（重ねて）を足す。与える能力の `AbilityRef` は Mimic の定義と隠れた番号（Cd:1025-1062）。
- 移す：`move_object_with(戦場)` の閉包の中で、`ZoneChange` を記録する前に、コピーの効果（`Permanent`）を足す。だからコピーした「戦場に出たとき」の誘発が誘発する。
- 古いエンジンのずれ：
  - D1：タップ状態で出ることとカウンターを、移るオブジェクトの印刷の定義（Mimic）で判定する。
  - D2：コピーした「出るに際して選ぶ」を聞かない。
  - D3：効果の `place` から出るときは、選ぶのは外の効果の後。
  - D4：唱えた呪文の解決の道では、X のカウンターなどの後の処理を飛ばす。
  - D5：コピーしたものの「代わりに」を見ない。

**P14. 対象になったとき**（Cs:1158-1177、Tr:561-585）
- E4b のまま。`BecameTarget` は、唱えた呪文、起動した能力、対象を持つ誘発型能力の、戦場のオブジェクトの対象ごとに1回。コピーと新しい対象では記録しない。
- 与えた能力は層の後の能力として誘発を探す。Mimic のコピーをコピーした Mimic は2つ持ち、対象になると2つ誘発する（`OrderTriggers`）。

**P15. Test Sentinel**（Tr:417-448、Cs:1119-1135、E:1167-1179、2126-2179、4010-4017、4093-4122）
- 唱えた記録：`tracks_spells()`（プールに誘発型能力がある。Cd:1379）なら、`SpellCast` の前に `(プレイヤー, 定義)` を足す。ターンの始めに空にする（En:1714）。
- 誘発：唱えた人が `by` の関係にあり、呪文が `spell` に合い（今の特性）、`first_each_turn` なら、唱えた人の記録のうち印刷の定義が `spell` に合うものの数が 1。
- 解決（`Unless`）：払う人（唱えた人）がゲームにいて払えれば `Optional { PayUnless }`（決める人は払う人、cr 608.2d、「Don't pay」「Pay」）。払えなければ聞かずに引く。「Pay」は支払い（払うものがなければ判断なし）で、引かない。
- パワーは解決のときに2回読む（払えるかと、払うとき）。発生源がもうなければ文脈の最後の情報、なければ 0。この誘発は発生源の最後の情報を持たない（Tr:441-447、En:2521）。

**P16. ハッシュとループの鍵**（En:618-698、Lp:126-196）
- ハッシュ：`phased_out`、`linked`、`player_rules`、`player_rules_eot`、`any_color_spells`、`copies` を、空でなければ含む。
- ループの鍵：戦場の並び、`phased_out`、追放領域、`linked`、`copies`、裏向き、唱えた記録を `(プレイヤー, 定義)` の並べて重ねない集合にしたもの、を含む。プレイヤーの規則と `any_color_spells` は含まない。

## ファイルの構成

| ファイル | 役割 |
| --- | --- |
| `crates/mettle-core/src/state/players.rs` | `PlayerRule`、`RuleEnd`、プレイヤーの規則 |
| `crates/mettle-core/src/state/zones.rs` | `PhasedOut`、`phased_out` |
| `crates/mettle-core/src/state/links.rs`（新） | `Links`、`Link` |
| `crates/mettle-core/src/state/turn.rs`、`state/objects.rs`、`state/stack.rs`、`state/triggers.rs`、`state/continuous.rs`、`state/mod.rs` | 唱えた記録、コピーの印、`CastCost::WithoutPaying`、`any_color`、発生源の最後の情報、`CopyValues` の例外、フェイズ・アウトとリンクの関数、ループの鍵 |
| `crates/mettle-core/src/card/mod.rs`、`card/effect.rs`、`card/lower.rs`、`card/lower_effect.rs`、`card/lower_static.rs` | 新しい効果、常在型能力、置換効果、与える能力、`AbilitySlot::Granted`、`StaticKinds` の広げ、覚える名前、Minor 5 |
| `crates/mettle-core/src/procs/phasing.rs`（新） | フェイズ・アウト、フェイズ・イン、`on_battlefield` |
| `crates/mettle-core/src/procs/statics.rs` | `player_rule`、`can_pay_life`、`search_controller`、`exile_permission` |
| `crates/mettle-core/src/procs/links.rs`（新） | 覚えたものを読むこと、書くこと、`prune_links` |
| `crates/mettle-core/src/procs/copy.rs` | カードのコピー、「出るに際して」のコピーの値 |
| `crates/mettle-core/src/procs/cast.rs`、`priority.rs`、`costs.rs`、`pay.rs` | 解決の途中で唱えること、追放領域の選択肢、好きな色、ライフを払えるか |
| `crates/mettle-core/src/procs/effect/*` | 新しい効果の実行、探すことのコントロール、覚える追放、T5 a |
| `crates/mettle-core/src/procs/zone_move.rs` | コピーの値を載せた移動、フェイズ・アウトしたものを動かさないこと、発生源の最後の情報、Minor 4b |
| `crates/mettle-core/src/procs/damage.rs`、`targets.rs`、`turn.rs`、`cleanup.rs`、`ending.rs`、`sba.rs`、`resolve.rs` | プレイヤーの規則、フェイズ、離れた発生源のダメージ、掃除 |
| `crates/mettle-core/src/procs/triggers/detect.rs`、`triggers/put.rs` | 各ターンの最初の呪文、与えた誘発型能力、発生源の最後の情報 |
| `crates/mettle-core/src/chars.rs`、`layers.rs` | 裏向きの特性（Minor 4a）、与えた能力 |
| `crates/mettle-core/src/decision.rs`、`label.rs`、`cr.rs`、`events.rs`、`view.rs`、`invariants.rs`、`hash.rs` | `Purpose::Copy`、`Event::PhasedOut`・`PhasedIn`、不変条件、版 |
| `crates/mettle-core/src/testing.rs`、`tests/fork.rs` | `e4e()` のプール、固定のハッシュ |
| `crates/mettle-parity/src/{cards,decks,run,snapshot,known,report,suite}.rs`、`tests/*` | E4e のカードとデッキ、写し、KD-18〜21、組 |
| `crates/mettle-mtg/src/main.rs` | `--suite e4e`、`e4e-smoke` |

## E4e で入れないもの

- **E4f**：
  - 再開できる移動（Q47）、「出るに際して選ぶ」、効果で戦場に出るオーラの付け先（CR 303.4f）、R-a（CR 614.6）
  - 層で与えられた瞬速（CR 702.8a）
  - ほかのプレイヤーの規則の種類、ほかの `rule` の種類、条件を持つ規則の常在型能力
  - 層のほかの種類（`grant`、`remove_types`、`become`、`exchange_control`、`return_attached`、文章と色を変える効果）と、条件を持つ層の常在型能力
  - インスタントの時期にコントロールを得ることと、それで届く戦闘の項目
  - 解決の途中で唱えるときの分割秒（CR 702.61a）、支払って唱える `cast`（`without_paying: false`）
  - 2つ以上のコピーの効果、コントロールを変えて出す効果と、出るときの置換の順の選択（CR 616.1b、616.1c）
  - 効果が覚えたものを動かしたときの書き換え（CR 400.7j）
  - フェイズの能力（CR 702.26a）と、選んだ集合のフェイズ・アウト
  - 統率者と実在のカード
- **E5**：層のキャッシュを変わった所だけ直すこと（設計 §5.6）。

---

### Task 1: 状態の部品とハッシュの版 9

**Files:**
- Create: `crates/mettle-core/src/state/links.rs`
- Modify: `crates/mettle-core/src/state/players.rs`、`state/zones.rs`、`state/turn.rs`、`state/objects.rs`（`spell_copy` を `copy` に）、`state/stack.rs`、`state/triggers.rs`、`state/continuous.rs`、`state/mod.rs`（部品、ループの鍵、`differing_parts`）、`procs/effect/mod.rs`（`Known::keywords`）、`procs/effect/refs.rs`（`known_of`）、`card/mod.rs`（`StaticKinds`）、`invariants.rs`、`hash.rs`
- Test: 各ファイルの `mod tests`、`tests/fork.rs`

**Interfaces:**
- Consumes: E4d のすべて
- Produces:

```rust
// state/players.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum PlayerRule { LifeCantChange, ProtectionFromEverything }   // CR 119.7, 119.8, 702.16j
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum RuleEnd { NextTurnOf(PlayerId), EndOfTurn }               // CR 611.2a, 514.2
impl PlayerState {
    pub(crate) fn add_rule(&mut self, rule: PlayerRule, end: RuleEnd);    // sorted, no repeats
    pub(crate) fn has_rule(&self, rule: PlayerRule) -> bool;
    pub(crate) fn end_rules(&mut self, ending: impl Fn(RuleEnd) -> bool);
    pub(crate) fn clear_rules(&mut self);                                 // CR 800.4a
}
// state/zones.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct PhasedOut { pub(crate) id: ObjectId, pub(crate) controller: PlayerId, pub(crate) host: Option<ObjectId> }
impl Zones { pub(crate) fn phased_out(&self) -> &[PhasedOut]; }
// state/links.rs
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct Links { links: Vec<Link> }                              // sorted by (source, name)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Link { pub(crate) source: ObjectId, pub(crate) name: u8, pub(crate) objects: SmallVec<[ObjectId; 2]> }
impl Links {
    pub(crate) fn get(&self, source: ObjectId, name: u8) -> Option<&[ObjectId]>;
    pub(crate) fn set(&mut self, source: ObjectId, name: u8, objects: SmallVec<[ObjectId; 2]>); // replaces, even with none (P8 D1.3)
    pub(crate) fn extend(&mut self, source: ObjectId, name: u8, objects: &[ObjectId]);
    pub(crate) fn holds(&self, source: ObjectId, card: ObjectId) -> bool;  // under any name (P12 D5.2)
    pub(crate) fn retain(&mut self, keep: impl FnMut(&Link) -> bool);
    pub(crate) fn is_empty(&self) -> bool;
}
// state/mod.rs
impl GameState {
    /// CR 702.26b: out of the battlefield list, still in the battlefield zone.
    pub(crate) fn phase_out(&mut self, id: ObjectId, host: Option<ObjectId>);
    /// CR 702.26c: back at the end of the battlefield list.
    pub(crate) fn phase_in(&mut self, id: ObjectId);
    pub(crate) fn links(&self) -> &Links;
    pub(crate) fn links_mut(&mut self) -> &mut Links;
}
// state/turn.rs
impl TurnState {
    pub(crate) fn record_cast(&mut self, p: PlayerId, card: DefId);       // cleared as a turn begins
    pub(crate) fn casts(&self) -> &[(PlayerId, DefId)];
}
// state/objects.rs: spell_copy becomes copy (a copy of a card or a spell, CR 707.10, 707.12)
impl GameObject { pub(crate) fn is_copy(&self) -> bool; }
// state/stack.rs
pub enum CastCost { Normal, Alternative(u8), WithoutPaying }              // CR 118.9
impl CastInfo { pub(crate) fn any_color(&self) -> bool; pub(crate) fn set_any_color(&mut self); }  // CR 609.4b
impl StackItem {
    pub(crate) fn source_lki(&self) -> Option<&Known>;                    // CR 608.2h, 113.7a
    pub(crate) fn set_source_lki(&mut self, k: Known);                    // kept in a Box
}
// state/triggers.rs: PendingTrigger gains pub(crate) source_lki: Option<Box<Known>>
// state/continuous.rs: CopyValues is no longer Copy (nor is LayerEffect)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct CopyValues {
    pub(crate) card: DefId,
    pub(crate) keywords: Keywords,
    pub(crate) subtypes: SmallVec<[u32; 1]>,         // CR 707.9a exceptions
    pub(crate) granted: SmallVec<[AbilityRef; 1]>,   // CR 707.9a, 707.9b; repeats kept
}
// procs/effect/mod.rs: Known gains pub(crate) keywords: Keywords (after the layers)
// card/mod.rs: StaticKinds(u16); PLAYER_RULES = 1 << 8, SEARCH_CONTROL = 1 << 9, PLAY_EXILED = 1 << 10
// hash.rs
pub(crate) const STATE_HASH_VERSION: u32 = 9;
```

- [ ] **Step 1: 落ちるテストを書く**

`state/mod.rs` の `mod tests`：
- `hash_covers_every_subsystem_but_not_the_runtime` を広げる：プレイヤーの規則を1つ足すと、1つフェイズ・アウトすると、リンクを1つ置くと、唱えた記録を1つ足すと、コピーの印を立てると、項目の発生源の最後の情報を置くと、`CopyValues` の `subtypes` を変えると、それぞれハッシュが変わる。
- `phasing_out_keeps_the_zone_and_leaves_the_list`（CR 702.26b、702.26c）：`phase_out(id, None)` の後、`zone_of(id)` は `Battlefield`、`zone(Battlefield)` に `id` がなく、`phased_out()` に `PhasedOut { id, controller: 今のコントローラー, host: None }` がある。`phase_in(id)` の後、`id` は `zone(Battlefield)` の最後にあり、`phased_out()` は空。
- `detaching_a_phased_out_object_drops_it`：フェイズ・アウトしたオブジェクトを状態から外すと（ゲームを離れるときの道）、`phased_out()` から消える。

`state/players.rs` の `mod tests`：
- `rules_are_sorted_without_repeats_and_end_by_their_end`：`add_rule(LifeCantChange, NextTurnOf(P1))` を2回、`add_rule(ProtectionFromEverything, EndOfTurn)` を1回で、規則は2つ。`end_rules(|e| e == RuleEnd::EndOfTurn)` の後、`has_rule(LifeCantChange)` は真、`has_rule(ProtectionFromEverything)` は偽。`clear_rules()` の後はどちらも偽。

`state/links.rs` の `mod tests`：
- `a_link_is_replaced_even_with_nothing_and_extended`：`set(s, 0, [a])` の後 `set(s, 0, [])` で `get(s, 0) == Some(&[][..])`。`extend(s, 1, &[b])` を2回で `get(s, 1) == Some(&[b, b][..])`。`holds(s, b)` は真、`holds(other, b)` は偽。

`state/turn.rs` の `mod tests`：
- `casts_are_cleared_as_a_turn_begins`：記録を足し、次のターンを始めると `casts()` は空。

`state/objects.rs` の `mod tests`：
- `the_loop_key_holds_phasing_links_casts_and_copies`（P16）：
  - 唱えた記録の順だけが違う2つの状態、同じ `(プレイヤー, 定義)` が1つか2つかだけが違う2つの状態は、ループの鍵が同じ。
  - 項目の発生源の最後の情報だけが違う2つの状態は、ループの鍵が同じ（決めたことの 13）。
  - `phased_out`、リンク、コピーの印、プレイヤーの規則のどれかが違えば、鍵が違う。

`invariants.rs` の `mod tests`：
- `a_battlefield_object_is_listed_or_phased_out`：場所が戦場のオブジェクトが、戦場の並びと `phased_out` の両方にある状態、どちらにもない状態を、不変条件が見つける。

`hash.rs`：`the_state_hash_version_is_eight` を `the_state_hash_version_is_nine` にする。

`tests/fork.rs`：今の 9 つの固定の値を、版 9 の値に書き直す（値は Step 3 の後に測る）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core -- hash_covers phasing_out_keeps detaching_a_phased rules_are_sorted a_link_is_replaced casts_are_cleared the_loop_key_holds a_battlefield_object_is the_state_hash_version`
Expected: FAIL（`phase_out`、`Links` などがない、版が 8）

- [ ] **Step 3: 作る**

- `GameObject` の手書きの `Clone`、ループの鍵の網羅の分解、`differing_parts` に、新しい項目と部品を足す。
- ループの鍵（決めたことの 13）：唱えた記録は並べて重ねない集合にしてから入れる。`StackItem` と `PendingTrigger` の `source_lki` は入れない。
- `known_of` は `keywords` に層の後のキーワードを入れる。
- `StaticKinds` を `u16` にする。新しい印を立てる定義は Task 2 が足す。
- 新しい関数を呼ぶのがテストだけのうちは、E4c の裁定 R1 と同じく `#[cfg_attr(not(test), expect(dead_code, reason = "read from plan E4e Task N"))]` を付け、読むタスクが外す。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

Run: `cargo build --release && ./target/release/mettle dev parity --suite e4d --threads 16`
Expected: 3,460 試合、5,237,105 判断、説明のつかないずれ 0、上限で止めた試合 4（E4d の終わりと同じ数）

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: player rules, phased-out permanents, links, this turn's spells, copies of cards and a trigger source's last known information in the state, and state hash version 9 (CR 611.2a, 702.26b, 607.2a, 608.2h)"
```

---

### Task 2: 定義と変換

**Files:**
- Modify: `crates/mettle-core/src/card/mod.rs`、`card/effect.rs`、`card/lower.rs`、`card/lower_effect.rs`、`card/lower_static.rs`、`procs/effect/*`（新しい効果の何もしない腕）、`testing.rs`（`e4e()`、`e4e_with`、`def_e4e`）
- Test: `card/lower.rs`、`card/lower_effect.rs`、`card/lower_static.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 1（`PlayerRule`、`StaticKinds`）
- Produces:

```rust
// card/effect.rs
Eff::PlayerRule { who: PlayerSel, rule: PlayerRule, until_end_of_turn: bool }   // CR 611.2a
Eff::PhaseOut(ObjSet)                                                           // CR 702.26
Eff::Exile { what: ObjSet, face_down: bool, remember: Option<u8> }               // CR 406.6, 607.2a
Eff::CopyCard { what: ObjSet, remember: u8 }                                     // CR 707.12
Eff::Cast(ObjSet)                                                                // CR 608.2g, 118.9: without paying
Eff::EnterAsCopy { of: Filter, except: CopyExcept }                              // CR 707.5, 614.1c
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CopyExcept { pub(crate) subtypes: SmallVec<[u32; 1]>, pub(crate) granted: SmallVec<[AbilitySlot; 1]> }
ObjRef::Remembered(u8)
// card/mod.rs
RuleStatic::Player { who: Rel, rule: PlayerRule }      // StaticKinds::PLAYER_RULES
RuleStatic::ControlSearches                            // StaticKinds::SEARCH_CONTROL, CR 723.2
RuleStatic::PlayExiled { any_color: bool }             // StaticKinds::PLAY_EXILED, CR 607.2a, 609.4b
TriggerWhen::Cast { by: Rel, spell: Filter, first_each_turn: bool }
pub enum AbilitySlot { Printed(u16), Keyword(u16), Granted(u16), Engine(EngineAbility) }  // Granted: the old engine's hidden index (Cd:1025-1062)
impl FaceDef {
    pub(crate) fn search_exile(&self) -> Option<u8>;   // the name the found cards are linked under (decided 7)
    pub(crate) fn granted(&self) -> &[TriggeredDef];   // abilities a copy effect grants; the face itself doesn't have them
}
impl CardPool {
    pub(crate) fn remember_name(&self, name: &str) -> Option<u8>;           // tests
    pub(crate) fn triggered_ability(&self, r: AbilityRef) -> Option<&TriggeredDef>;  // Printed, Keyword and Granted slots
}
// testing.rs
pub(crate) fn e4e() -> Arc<CardPool>;                   // decided 2's 136 cards and the token definitions
pub(crate) fn e4e_with(extra: &str) -> Arc<CardPool>;  // e4e() plus YAML test cards after them
pub(crate) fn def_e4e(name: &str) -> DefId;
```

- [ ] **Step 1: 落ちるテストを書く**

`card/lower.rs` の `mod tests`：
- `the_e4e_cards_lower`：5 枚がすべて変換できる。
  - Test Sentinel：誘発型能力の条件は `Cast { by: Opponent, first_each_turn: true, .. }`。
  - Test Scepter：誘発の効果は `May(Exile { remember: Some(i), .. })`、起動型能力の効果は `May(Seq[CopyCard { remember: c, .. }, May(Cast(One(Remembered(c))))])`。`i == remember_name("imprinted")`、`c == remember_name("copy")`。
  - Test Mimic：置換効果は `EnterInstead(EnterAsCopy { of, except })`。`of` はクリーチャー、`except.subtypes` は Illusion、`except.granted == [Granted(1)]`。面の `granted()` は1つで、条件は `BecomesTarget`。面自身の誘発型能力は 0。
  - Test Overseer：常在型能力は `ControlSearches` と `PlayExiled { any_color: true }`、`search_exile() == remember_name("found")`、キーワードに瞬速。
  - Test Shelter：呪文の効果は `Seq[PlayerRule { You, LifeCantChange, false }, PlayerRule { You, ProtectionFromEverything, false }, PhaseOut(All(あなたがコントロールする)), Exile(One(This))]`。
- `remember_names_are_shared_by_a_cards_abilities`：Test Scepter の2つの能力の "imprinted" と "copy" が、それぞれ同じ番号を指す。
- `static_kinds_of_the_e4e_cards`：Test Overseer の面は `SEARCH_CONTROL | PLAY_EXILED`。`static: { effect: { player_rule: { who: you, rule: protection_from_everything } } }` のテスト用のカードは `PLAYER_RULES`。

`card/lower_static.rs` と `card/lower_effect.rs` の拒否の表を、行ごとに書き直す（理由はどれも `(plan E4)` で終わる）：
- 今は変換できるようになった行（Overseer の置換、覚える追放、「出るに際して」のコピー、`first_each_turn`、プレイヤーの規則の2つの種類）は、まだ拒否する形に置き換える：
  - `player_rule: { who: you, rule: cant_lose }`（効果と常在型能力の両方）→ `ability 0: player rule cant lose (plan E4)`
  - `would_find_while_searching` で、同じ面に `control_opponents_while_searching` がないもの → `ability 0: replacing what a search finds (plan E4)`
  - `enter_as_copy` の `except` に `types: [artifact]` → `ability 0: entering as a copy with other exceptions (plan E4)`。誘発型でない能力を与えるものも同じ理由。
  - `phase_out` の集合が `chosen_from` → `ability 0: phasing out chosen objects (plan E4)`
  - `cast { without_paying: false }` → `ability 0: casting a spell during resolution and paying for it (plan E4)`
  - `second_each_turn`、`CostPart::Exile`、覚えるトークンのコピーは今のまま拒否する。
- `a_triggering_reference_in_an_instead_is_refused_for_plan_e4`（Minor 5）：`would_draw` の置換で「代わりに」が `PlayerRef::Triggering` を読むもの → `ability 0: a reference to the replaced event in a replacement effect (plan E4)`。`ObjectRef::Triggering` も同じ。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core card::`
Expected: FAIL

- [ ] **Step 3: 作る**

- 覚える名前の表は `ChooseName` の `store` と同じく、`lower` がプールに1つ持つ（最初に出た順）。同じ名前は、同じカードのどの能力でも同じ番号。
- Test Overseer の置換効果は、決めたことの 7 の形（関係が `opponent`、「代わりに」が `exile { one: triggering, remember: n }`、同じ面に `ControlSearches`）だけを `search_exile` にし、「代わりに」を `replacement_effect` で変換しない。だから Minor 5 の拒否に当たらない。
- 与える能力：`except.abilities` の誘発型能力を `TriggeredDef` に変換し（スロット `Granted(i)`）、`FaceDef::granted` に置く。`i` は、その面の印刷の能力とキーワードが作る能力の数に、与える能力の中の順を足したもの（Test Mimic では 1）。
- 新しい `Eff` の腕は、実行するタスクまで何もしない（`Flow::Continue`）。`// plan E4e Task N` と書く（E4d の裁定 R-a と同じ）。E4e のプールは Task 9 までどのゲートにも入らないので、今のゲートは変わらない。
- `testing.rs` の `e4e()` は `e4d()` と同じ形で、決めたことの 2 の順に作る。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

Run: `cargo build --release && ./target/release/mettle dev parity --suite e4d --threads 16`
Expected: E4d の終わりと同じ数

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: lowering of player rules, phasing, remembered exile, card copies, casting during resolution, controlled searches, entering as a copy with granted abilities and the first spell each turn; replacement effects refuse references to the replaced event (Minor 5)"
```

---

### Task 3: フェイズ・アウトとフェイズ・イン

**Files:**
- Create: `crates/mettle-core/src/procs/phasing.rs`
- Modify: `crates/mettle-core/src/procs/mod.rs`、`procs/effect/objects.rs`（`Eff::PhaseOut`）、`procs/turn.rs`（アンタップ・ステップ）、`procs/cleanup.rs`（ダメージ）、`procs/ending.rs`（CR 800.4a）、`procs/zone_move.rs`（フェイズ・アウトしたものを動かさない）、`procs/targets.rs`（`target_ok`）、`events.rs`、`cr.rs`
- Test: `procs/phasing.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 1（`GameState::phase_out`、`phase_in`、`Zones::phased_out`）、Task 2（`Eff::PhaseOut`、`e4e()`）
- Produces:

```rust
// procs/phasing.rs
impl Game {
    /// CR 702.26b: in the battlefield list (not phased out).
    pub(crate) fn on_battlefield(&self, id: ObjectId) -> bool;
    /// CR 702.26g, 702.26h: each of `set` in order, each followed by what is
    /// attached to it in timestamp order; `host` is set for an attachment
    /// whose host phases out in the same event (decided 4).
    pub(crate) fn phase_out_all(&mut self, set: &[ObjectId]);
    /// CR 502.1, 702.26c, 702.26g: the active player's direct ones, and the
    /// indirect ones whose host phases in now, in phase-out order.
    pub(crate) fn phase_in_for(&mut self, active: PlayerId);
}
// events.rs (pub)
Event::PhasedOut { object: ObjectId }   // cr "702.26b"
Event::PhasedIn { object: ObjectId }    // cr "702.26c"
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/phasing.rs` の `mod tests`（`e4e()` のプール）：
- `phasing_out_takes_attachments_after_their_host`（CR 702.26g、702.26h）：P1 の土地、P1 の Test Bear に P1 の Test Blessing。`phase_out_all(&[土地, Bear, Blessing])` の後、`phased_out()` は土地、Bear、Blessing の順で、Blessing の `host` は `Some(Bear)`、ほかは `None`。`PhasedOut` が3つ記録される。
- `a_phased_out_permanent_is_treated_as_though_it_does_not_exist`（CR 702.26b）：フェイズ・アウトした Test Bear は、Test Bolt の対象の候補になく、クリーチャーを数える量に入らず、致死のダメージがあっても状態起因処理で死なない。フェイズ・アウトした Test Anthem の修整は当たらない。フェイズ・アウトした土地はマナ能力の選択肢にない。
- `phasing_out_removes_it_from_combat`（CR 506.4）：攻撃しているクリーチャーがフェイズ・アウトすると、攻撃クリーチャーでなくなる。
- `the_active_player_phases_in_before_untapping`（CR 502.1、702.26d）：P1 のタップした Test Bear がフェイズ・アウトしている。P1 の次のアンタップ・ステップの出来事は、`StepBegan`、`PhasedIn`（Bear）、`Untapped`（ほかのもの、最後に Bear）の順。`ZoneChange` と誘発はない。Bear の `control_since` は変わらない（攻撃できる）。
- `an_opponents_aura_phases_in_with_its_host`（Review Focus）：P2 がコントロールする Test Blessing が P1 の Test Bear に付いている。P1 のパーマネントをすべて `phase_out_all` でフェイズ・アウトする（Test Shelter と同じ集合）。P2 のアンタップ・ステップの後も Blessing は `phased_out()` にある。P1 の次のアンタップ・ステップの後、Bear と Blessing は戦場の並びにあり、Blessing は Bear に付いている。
- `a_directly_phased_out_aura_comes_back_attached`（CR 702.26i）：Blessing だけを直接フェイズ・アウトし、そのコントローラーのアンタップ・ステップで、Bear に付いて戻る。
- `cleanup_removes_damage_from_phased_out_permanents`（CR 514.2。KD-19）：ダメージを負った Test Bear がフェイズ・アウトし、クリンナップの後ダメージは 0。
- `a_phased_out_permanent_cannot_be_moved`（CR 702.26b）：`move_object` はフェイズ・アウトしたものに `MoveOutcome::Gone` を返し、何も変えない。
- `a_leaving_player_takes_phased_out_permanents_with_them`（CR 702.26k、800.4a。P7）：P2 がオーナーのフェイズ・アウトしたクリーチャーは、P2 が投了すると誘発なしに消える。P2 が奪った P1 のクリーチャーがフェイズ・アウトしていれば、フェイズ・インしてから追放される（`ZoneChange`）。
- `a_bolt_on_a_phased_out_target_does_not_resolve`（CR 608.2b）：Test Bolt の対象の Test Bear が、解決の前にフェイズ・アウトすると、Bolt は解決しない。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core phasing`
Expected: FAIL

- [ ] **Step 3: 作る**

- アンタップ・ステップ（`procs/turn.rs`）：`StepBegan` → プレイヤーの規則の終わり（Task 4 が足す場所）→ `phase_in_for(active)` → アンタップ。`phased_out()` が空なら何もしない（決めたことの 14）。
- `phase_out_all` は、先に集合とその付いているものの全体を求めて `host` を決める（決めたことの 4）。戦闘から外すのは E4d の `set_controller` と同じ道。
- `target_ok` は、オブジェクトの対象が戦場にあることを `on_battlefield` で判定する。
- `move_object_with` は、場所が戦場で `on_battlefield` でないものを `Gone` にする。ゲームを離れる手順は、先にフェイズ・インさせてから動かす。
- クリンナップは `phased_out()` のパーマネントのダメージも取り除く。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

Run: `cargo build --release && ./target/release/mettle dev parity --suite e4d --threads 16`
Expected: E4d の終わりと同じ数

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: phasing out and in, with attachments phasing indirectly, the untap step's order, damage wearing off and leaving the game (CR 502.1, 702.26, 514.2, 800.4a)"
```

---

### Task 4: プレイヤーの規則と Test Shelter

**Files:**
- Modify: `crates/mettle-core/src/procs/statics.rs`（`player_rule`、`can_pay_life`）、`procs/effect/*`（`Eff::PlayerRule`）、`procs/damage.rs`、`procs/targets.rs`、`procs/costs.rs`、`procs/pay.rs`、`procs/effect/costs.rs`、`procs/turn.rs`、`procs/cleanup.rs`、`procs/ending.rs`
- Test: `procs/statics.rs`、`procs/damage.rs` の `mod tests`、`tests/fork.rs`

**Interfaces:**
- Consumes: Task 1（`PlayerState::add_rule` など）、Task 2（`Eff::PlayerRule`、`RuleStatic::Player`）、Task 3（`on_battlefield`）
- Produces:

```rust
// procs/statics.rs
impl Game {
    /// Design §5.4: the one player-rule query. Effects first, then the static
    /// abilities of the battlefield list (CR 119.7, 119.8, 702.16j).
    pub(crate) fn player_rule(&self, p: PlayerId, rule: PlayerRule) -> bool;
    /// CR 119.4, 119.8: `n <= 0`, or life at least `n` and life can change.
    pub(crate) fn can_pay_life(&self, p: PlayerId, n: i64) -> bool;
}
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/statics.rs` の `mod tests`（`e4e()` のプール）：
- `shelter_shields_its_caster_until_their_next_turn`（CR 611.2a、702.26、119.7、702.16j）：P1 が自分のメイン・フェイズに Test Shelter を唱えて解決する。
  - P1 のパーマネントはすべてフェイズ・アウトし、Shelter は追放領域にある。
  - P2 と P3 のターンの間、`player_rule(P1, LifeCantChange)` と `player_rule(P1, ProtectionFromEverything)` は真。
  - P1 の次のアンタップ・ステップの `StepBegan` の後、どちらも偽で、P1 のパーマネントは戦場の並びに戻っている。
- `end_of_turn_rules_end_in_cleanup`（CR 514.2）：`until_end_of_turn` の規則は、そのターンのクリンナップの後に偽。
- `a_static_player_rule_works`（設計 §5.4、決めたことの 3）：`e4e_with` のテスト用のカード（`player_rule: { who: you, rule: protection_from_everything }` の常在型能力）のコントローラーには真、相手には偽。そのカードがフェイズ・アウトすると偽。
- `a_leaving_players_rules_are_cleared`（CR 800.4a）。
- `paying_life_is_refused_while_life_cannot_change`（CR 119.4、119.8）：`can_pay_life(P1, 0)` は真、`can_pay_life(P1, 1)` は偽。Test Will の代わりのコストは選べない。ライフを払う起動型能力は選択肢にない。土地のない P1 は、手札の Test Probe（{U/P}）を唱えられない。`ChooseSymbolPay` にライフの払い方が出ない。

`procs/damage.rs` の `mod tests`：
- `life_cannot_change_but_damage_is_dealt`（CR 119.8、120.3a）：P1 に `LifeCantChange` だけを置く。P1 への 3 点のダメージは `Damage` を記録し、`LifeLost` はなく、ライフは変わらない。`lose_life` と `gain_life` は出来事を記録しない。
- `protection_from_everything_prevents_damage_and_targeting`（CR 702.16b、702.16e、702.16j）：P1 に `ProtectionFromEverything` を置く。P2 の Test Bolt の対象の候補に P1 はない。P1 へのダメージは `DamagePrevented` だけを記録し、`Damage`、ライフの変化、絆魂はない。
- `a_bolt_aimed_before_the_shelter_does_not_resolve`（Review Focus）：P2 が P1 を対象に Test Bolt を唱え、P1 が対応して Test Shelter を唱えて解決する。Bolt は `DidNotResolve`（CR 608.2b）で、P1 のライフは変わらない。

`tests/fork.rs`：
- `PINNED_AFTER_SHELTER`（決めたことの 13）：Test Shelter が解決した直後の状態のハッシュ。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core -- shelter end_of_turn_rules a_static_player_rule a_leaving_players_rules paying_life life_cannot_change protection_from_everything a_bolt_aimed`
Expected: FAIL

- [ ] **Step 3: 作る**

- `player_rule` は、規則の並びが空で `StaticKinds::PLAYER_RULES` が立っていなければ、すぐ偽を返す（決めたことの 14）。
- ライフを払える判定を `can_pay_life` の1つにする：効果のコスト、唱えるコストと起動するコスト（ライフの部分の合計。CR 119.4）、ファイレクシア・マナの記号のライフの払い方、`PayLife(X)` の上限。
- 規則の終わり：アンタップ・ステップで、`StepBegan` の後、フェイズ・インの前に、全プレイヤーの `NextTurnOf(active)` を終える。クリンナップで、ダメージを取り除くのと一緒に `EndOfTurn` を終える。ゲームを離れるプレイヤーの規則は消す。
- プレイヤーへのダメージで、プロテクションの判定はほかのどの処理よりも先に行う（P3）。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

Run: `cargo build --release && ./target/release/mettle dev parity --suite e4d --threads 16`
Expected: E4d の終わりと同じ数

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: the one player-rule query with life that can't change and protection from everything, from effects and static abilities, and one judge of paying life (CR 119.4, 119.7, 119.8, 702.16j, 611.2a)"
```

---

### Task 5: 覚えた追放、カードのコピー、解決の途中で唱えること：Test Scepter

**Files:**
- Create: `crates/mettle-core/src/procs/links.rs`
- Modify: `crates/mettle-core/src/procs/effect/mod.rs`（`EffectCtx::remembered`）、`procs/effect/refs.rs`（`ObjRef::Remembered`）、`procs/effect/objects.rs`（`Exile` の `remember`、`CopyCard`、`Cast`）、`procs/effect/pick.rs`（`AfterPick::Exile`）、`procs/copy.rs`（`copy_card`）、`procs/cast.rs`（`CastWhen`、解決の途中で唱えること）、`procs/priority.rs`（`cast_refusals` の呼び方）、`procs/cleanup.rs`、`procs/resolve.rs`（`FinishAbility` の掃除）、`procs/zone_move.rs`（コピーの印、`copies_left`、Minor 4b）、`chars.rs`（Minor 4a）
- Test: `procs/links.rs`、`procs/copy.rs`、`procs/cast.rs`、`chars.rs`、`procs/zone_move.rs` の `mod tests`、`tests/fork.rs`

**Interfaces:**
- Consumes: Task 1（`Links`、コピーの印、`CastCost::WithoutPaying`）、Task 2（新しい効果、`ObjRef::Remembered`）
- Produces:

```rust
// procs/effect/mod.rs: EffectCtx gains
pub(crate) remembered: SmallVec<[(u8, SmallVec<[ObjectId; 2]>); 1]>
// procs/links.rs
impl Game {
    /// CR 607.2a: the context's list, else the source's link, else none.
    pub(crate) fn remembered(&self, ctx: &EffectCtx, name: u8) -> SmallVec<[ObjectId; 2]>;
    /// CR 607.2a: replaces the context's list, and the source's link if the
    /// source is on the battlefield (decided 5).
    pub(crate) fn remember(&mut self, ctx: &mut EffectCtx, name: u8, objects: SmallVec<[ObjectId; 2]>);
    /// CR 400.7, 607.2a: drops the links of sources gone from the battlefield
    /// with nothing on the stack and no pending trigger (P8).
    pub(crate) fn prune_links(&mut self);
}
// procs/copy.rs
impl Game {
    /// CR 707.12: a copy of `of` in its zone, owned and controlled by
    /// `controller`; None if `of` is gone or on the stack.
    pub(crate) fn copy_card(&mut self, of: ObjectId, controller: PlayerId) -> Option<ObjectId>;
}
// procs/cast.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CastWhen { Priority, Resolution }  // Resolution: no timing or zone check (CR 608.2g)
pub(crate) fn cast_refusals(&self, p: PlayerId, card: ObjectId, face: u8, when: CastWhen, refusals: &mut Vec<Refusal>);
impl Game {
    /// CR 608.2g, 118.9: starts casting `card` now without paying its mana
    /// cost, priority untouched; false if it can't be cast.
    pub(crate) fn begin_cast_during_resolution(&mut self, p: PlayerId, card: ObjectId) -> bool;
}
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/links.rs` の `mod tests`（`e4e()` のプール）：
- `the_scepter_imprints_an_instant_from_hand`（CR 607.2a、406.6）：Test Scepter が戦場に出て誘発が解決する。
  - `Optional { May }` を聞く（cr 608.2d）。「Yes」。
  - 手札に条件に合うインスタントが1枚（Test Bolt）：選ぶ判断はなく、Bolt は追放領域にあり、`links().get(Scepter, imprinted)` は新しい Bolt の ID だけ。
  - 2枚：`ChooseCard { purpose: Exile, cards }` を聞き（cr 608.2d、「Stop」なし）、選んだものだけを覚える。
  - 0枚：「Yes」の後に判断はなく、リンクは空（`Some(&[])`）。
- `remember_replaces_even_with_nothing`（P8 D1.3）：同じ名前を2回書くと、後のもので置き換わる。空でも置き換わる。
- `links_are_pruned_when_their_source_is_gone`（CR 607.2a）：Scepter が破壊されても、その能力がスタックにある間はリンクが残り、解決の後かクリンナップの後に消える。
- `a_returned_scepter_has_nothing_imprinted`（Review Focus）：刻印した Scepter が戦場を離れて戻る。戻った Scepter の起動型能力を解決すると、外と内の「してもよい」を聞き、コピーは作られず（`CopyCreated` なし）、何も唱えない。

`procs/copy.rs` の `mod tests`：
- `the_scepter_casts_a_copy_without_paying`（CR 707.12、608.2g、118.9）：Bolt を刻印した Scepter の起動型能力が解決する。
  - 外の `May`「Yes」で、追放領域にコピーができ、`CopyCreated { object, of: Bolt }` を記録する。コピーのオーナーとコントローラーは P1。
  - 内の `May`「Yes」で、`ChooseTarget`（cr 601.2c）を聞き、`SpellCast` を記録する。優先権を持つプレイヤーは変わらない。
  - 項目のコストは `CastCost::WithoutPaying` で、マナは払わない。
  - コピーが解決すると墓地に移り、状態起因処理で消える。刻印した Bolt は追放領域に残る。
- `an_uncast_copy_ceases_to_exist`（CR 704.5e）：内の `May`「No」なら、コピーは次の状態起因処理で出来事なしに消える。
- `a_cast_blocked_by_a_rule_does_nothing`（CR 101.2、601.3。E4c の R-f）：インスタントを唱えられない規則（E4c の `CantCast` の常在型能力を持つカード）があると、内の `May`「Yes」の後に何も唱えず、コピーは消える。

`procs/cast.rs` の `mod tests`：
- `casting_during_resolution_skips_timing_and_zone`（CR 608.2g）：追放領域のソーサリーのコピーを、相手のターンのスタックが空でないときに `begin_cast_during_resolution` で唱えられる。土地のコピーは唱えられない（CR 305.9）。

`chars.rs` の `mod tests`：
- `a_face_down_exiled_card_has_no_characteristics`（CR 406.3a。Minor 4a）：裏向きに追放された Test Bear の名前は空、タイプ、色、能力、マナ・コスト、P/T がなく、点数で見たマナ・コストは 0。クリーチャーのフィルターに合わない。

`procs/zone_move.rs` の `mod tests`：
- `a_face_down_card_moving_to_a_hand_stays_hidden`（CR 406.3。Minor 4b）：裏向きに追放されたカードがオーナーの手札に移っても、正体を知るプレイヤーは増えない。

`tests/fork.rs`：
- `PINNED_AFTER_IMPRINT`（決めたことの 13）：Test Scepter が Bolt を刻印した直後の状態のハッシュ。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core -- the_scepter remember_replaces links_are_pruned a_returned_scepter an_uncast_copy a_cast_blocked casting_during_resolution a_face_down`
Expected: FAIL

- [ ] **Step 3: 作る**

- `Eff::Cast` の実行：集合の最初のオブジェクトを `begin_cast_during_resolution` で唱え始め、始められたら効果の枠は `Flow::Yielded` で唱える手続きの下に戻る（決めたことの 6）。始められなければ何もしない。
- 唱える手続きは、コストが `WithoutPaying` のとき Cost の段を飛ばし、マナ・コストを空の形にする（X は 0。キッカーは払えるなら聞く）。
- `cast_refusals` の呼び方：優先権の選択肢と「なぜ唱えられないか」は `CastWhen::Priority`。
- `prune_links` を呼ぶのは、クリンナップの終わりと、能力が終わるとき（`FinishAbility`）。リンクが空なら何もしない。
- コピーの印と `copies_left`：カードのコピーを、スタックと戦場のほかの領域に作ったときも `copies_left` に入れる。
- T5 a は Task 7（`place_as` を触る）。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

Run: `cargo build --release && ./target/release/mettle dev parity --suite e4d --threads 16`
Expected: E4d の終わりと同じ数

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: remembered exile and links, copies of cards, casting a spell during resolution without paying its mana cost, and no characteristics for a face-down exiled card (CR 607.2a, 707.12, 608.2g, 118.9, 406.3a)"
```

---

### Task 6: 探すことのコントロール、追放から唱える許可、好きな色：Test Overseer

**Files:**
- Modify: `crates/mettle-core/src/procs/statics.rs`（`search_controller`、`exile_permission`）、`procs/effect/library.rs`（`search`、`found`）、`procs/effect/pick.rs`（`AfterPick::Search`）、`procs/priority.rs`（追放領域の選択肢、土地のプレイ）、`procs/cast.rs`（追放領域の許可、`any_color`）、`cost.rs`（好きな色の形）、`procs/pay.rs`
- Test: `procs/statics.rs`、`procs/effect/library.rs`、`procs/priority.rs`、`cost.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 1（`Links`、`CastInfo::set_any_color`）、Task 2（`RuleStatic::ControlSearches`、`PlayExiled`、`FaceDef::search_exile`）、Task 3（`on_battlefield`）、Task 5（`Links::extend`、`CastWhen`）
- Produces:

```rust
// procs/statics.rs
impl Game {
    /// CR 723.2, 723.5: the permanent, and its controller, that controls
    /// `searcher`'s search: the latest by timestamp among those an opponent
    /// of the searcher controls (P11).
    pub(crate) fn search_controller(&self, searcher: PlayerId) -> Option<(ObjectId, PlayerId)>;
    /// CR 607.2a, 609.4b: who may play the exiled `card`, and whether mana of
    /// any color pays for it (P12).
    pub(crate) fn exile_permission(&self, card: ObjectId) -> Option<(PlayerId, bool)>;
}
// procs/effect/pick.rs
AfterPick::Search { to: Dest, reveal: bool, searcher: PlayerId, found_by: Option<(ObjectId, u8)> }
// cost.rs
impl ManaShape {
    /// P12: colored, hybrid and colorless-hybrid symbols become {1}.
    pub(crate) fn with_any_color(&self) -> ManaShape;
}
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/effect/library.rs` の `mod tests`（`e4e()` のプール）：
- `an_overseer_picks_what_an_opponent_finds`（CR 723.5、701.23a）：P1 が Test Overseer をコントロールする。P2 のライブラリーは上から Test Wastes、Test Bolt、Test Wastes。P2 が Test Tutor を唱えて解決する。
  - `ChooseCard { purpose: Search, cards }` を P1 に聞く（cr 701.23a）。選択肢は上から「Find Test Wastes」「Find Test Bolt」「Find Test Wastes」で、「Stop」はない。
  - P1 が Bolt を選ぶと、Bolt は追放領域にあり（P2 の手札にない）、`Searched { player: P2, found: 1 }` を記録する。`Revealed` はない。
  - `links().get(Overseer, found)` は追放された Bolt を含む。P2 のライブラリーはその後切り直される。
- `the_latest_overseer_controls`（P11）：P2 と P3 がそれぞれ Overseer をコントロールし、P1 が探す。後に戦場に出た Overseer のコントローラーに聞く。P2 が自分の Overseer だけがある中で探すときは、P2 自身に聞き、カードは手札に行く。
- `a_forced_controlled_search_asks_nothing`（P11）：候補が1枚なら聞かず、そのカードは追放される。
- `a_phased_out_overseer_controls_nothing`（CR 702.26b）。

`procs/priority.rs` の `mod tests`：
- `found_cards_are_playable_with_any_mana`（CR 607.2a、609.4b）：P1 の Overseer が P2 の Test Bolt と Test Wastes を見つけた後の、P1 のメイン・フェイズ。
  - 優先権の選択肢に `Cast Test Bolt` と `Play Test Wastes` があり、手札の選択肢の後、戦場の選択肢の前に、追放領域の順で並ぶ。
  - Bolt は Test Island のマナで払える（{R} が {1} になる）。項目の `any_color()` は真。呪文のコントローラーは P1、オーナーは P2。
  - Wastes をプレイすると P1 がコントロールし、土地のプレイを1つ使う。スタックが空でない、またはプレイが残っていなければ出ない。
- `found_cards_are_not_playable_once_the_overseer_leaves`（Review Focus）：Overseer が戦場を離れると、選択肢から消える。戻った Overseer（新しいオブジェクト）でも出ない。

`cost.rs` の `mod tests`：
- `any_color_turns_colored_and_hybrid_symbols_into_generic`（P12）：`{1}{U}{B}` は `{3}`、`{G/W}` と `{2/R}` はそれぞれ `{1}`、`{U/P}` と `{C}` は変わらない。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core -- an_overseer the_latest_overseer a_forced_controlled a_phased_out_overseer found_cards any_color_turns`
Expected: FAIL

- [ ] **Step 3: 作る**

- 探す効果は、`search_controller` があれば `Pick.who` をそのコントローラーにし、`found_by` を `(発生源, その面の search_exile)` にする。CR の文字列と候補の順は変えない。
- `found` は `Searched` を記録した後、`found_by` があれば選んだ順に1枚ずつ追放し、`Links::extend` で足し、公開と行き先を行わない。
- 追放領域の選択肢：`StaticKinds::PLAY_EXILED` が立っていなければ探さない（決めたことの 14）。
- `cast_refusals`（`CastWhen::Priority`）は、手札か、許可が自分にある追放領域のカードを唱えられる場所として認める。拒否の名前 `Refusal::NotInHand` は変えない（説明の文を直す）。
- `begin_cast` は、移す前に `exile_permission` を読み、好きな色なら `set_any_color`。支払いの形は、`any_color()` の呪文のマナ・コストに `with_any_color` を当てる（後から足すキッカーには当てない）。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

Run: `cargo build --release && ./target/release/mettle dev parity --suite e4d --threads 16`
Expected: E4d の終わりと同じ数

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: an opponent's permanent controls a search and exiles what is found, which its controller may play with mana of any color (CR 723.5, 701.23a, 607.2a, 609.4b)"
```

---

### Task 7: 「出るに際して」のコピーと、与えた能力：Test Mimic

**Files:**
- Modify: `crates/mettle-core/src/procs/copy.rs`（`copy_values_with`）、`procs/effect/objects.rs`（`Eff::EnterAsCopy`）、`procs/effect/pick.rs`（`AfterPick::EnterAsCopy`、`place_as` の T5 a）、`procs/zone_move.rs`（`MoveRequest::copy`）、`layers.rs`（`Characteristics::granted`）、`chars.rs`（`Chars::granted`）、`procs/triggers/detect.rs`、`procs/triggers/put.rs`、`decision.rs`（`Purpose::Copy`）、`label.rs`、`cr.rs`
- Test: `procs/copy.rs`、`procs/effect/pick.rs`、`layers.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 1（`CopyValues` の例外）、Task 2（`Eff::EnterAsCopy`、`FaceDef::granted`、`AbilitySlot::Granted`、`CardPool::triggered_ability`）
- Produces:

```rust
// decision.rs (pub)
Purpose::Copy                               // label "Copy {who}", cr "608.2d" (P13)
// procs/zone_move.rs
impl MoveRequest {
    /// CR 707.5, 614.1c: enters as a copy; the copy effect is added before
    /// the other entering replacements are judged.
    pub(crate) fn copy(self, values: CopyValues) -> MoveRequest;
}
// procs/copy.rs
impl Game {
    /// CR 707.9a, 707.9b: the copiable values of `of`, plus the exception's
    /// subtypes (if missing) and granted abilities (repeats kept).
    pub(crate) fn copy_values_with(&self, of: ObjectId, except: &CopyExcept, granter: DefId, face: u8) -> CopyValues;
}
// layers.rs: Characteristics gains granted: SmallVec<[AbilityRef; 1]>
// chars.rs
impl<'g> Chars<'g> {
    /// CR 613.1a: abilities a copy effect granted (none if printed).
    pub(crate) fn granted(&self) -> &'g [AbilityRef];
}
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/copy.rs` の `mod tests`（`e4e()` のプール）：
- `a_mimic_asks_what_to_copy_even_with_one_choice`（CR 707.5、614.12a）：P2 の Test Herald だけがクリーチャーの戦場で、P1 が Test Mimic を唱えて解決する。
  - `Replaced` を記録し、`ChooseCard { source: Mimic, purpose: Copy, cards: [None, Some(Herald)] }` を P1 に聞く（cr 608.2d）。文字は「Stop」「Copy Test Herald (P2)」。
  - クリーチャーがなければ聞かず、Mimic は 0/0 で出て、状態起因処理で墓地に置かれる（CR 704.5f）。
- `a_mimic_copy_has_illusion_and_the_granted_trigger`（CR 707.9a、613.1a）：Herald をコピーした Mimic の名前は Test Herald、サブタイプに Illusion がある。P2 の Test Bolt の対象になると、与えた能力が誘発し、解決すると P1 がそれを生け贄に捧げる。
- `the_copied_enters_trigger_fires`（CR 707.5、603.6a）：Herald をコピーして出ると、Herald の「戦場に出たとき」が誘発する。
- `entering_replacements_judge_the_copy`（CR 614.12、707.5）：`e4e_with` のテスト用のカード（P2 がコントロールし、相手のアーティファクトがタップ状態で出る）がある。P1 の Mimic が Test Sentinel（アーティファクト・クリーチャー）をコピーすると、タップ状態で出る。
- `a_copy_of_a_mimic_copy_has_the_trigger_twice`（CR 707.9b）：Herald をコピーした Mimic を、2つ目の Mimic がコピーする。2つ目には与えた能力が2つあり、対象になると2つ誘発し、`OrderTriggers` を聞く。
- `losing_all_abilities_loses_the_granted_trigger`（CR 613.1f）：Test Humbler の下では、対象になっても誘発しない。

`procs/effect/pick.rs` の `mod tests`：
- `a_replaced_placement_leaves_no_last_known_information`（T5 a）：効果が Test Diamond（自身の「代わりに」を持つ）を戦場に置くと、移動は `Replaced` で、文脈の `lki` に Diamond の項目はない。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core -- a_mimic the_copied_enters entering_replacements_judge a_copy_of_a_mimic losing_all_abilities_loses a_replaced_placement`
Expected: FAIL

- [ ] **Step 3: 作る**

- `Eff::EnterAsCopy`：候補を決め（決めたことの 8）、0 なら Mimic をそれ自身として移す。1 以上なら `Pick { purpose: Copy, min: 0, max: 1, then: AfterPick::EnterAsCopy }` を積む。選んだ後（または「Stop」）、`MoveRequest::new(Mimic, Battlefield).controller(効果のコントローラー)` に、選んでいれば `.copy(copy_values_with(..))` を付けて `move_object_with(req, &ctx.applied)` で移す。
- `move_object_with`：戦場の並びに入れた直後、`enter_tapped` と `enter_with_counters` の前に、コピーの効果を `Permanent` で足す。`ZoneChange` はその後。
- 層の第1層は、コピーの効果の `subtypes` を足し、`granted` を `Characteristics::granted` に入れる。能力を失わせる効果は `granted` も空にする。
- 誘発の検出は、層の後の印刷の誘発型能力に続けて `Chars::granted` を見る。誘発の効果を探す所（`node()`）は `CardPool::triggered_ability` を通す。
- T5 a：`place_as` は移す前に `Known` を求め、移動が `Moved` のときだけ文脈の `lki` に入れる。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

Run: `cargo build --release && ./target/release/mettle dev parity --suite e4d --threads 16`
Expected: E4d の終わりと同じ数

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: entering as a copy with the exceptions' subtype and granted trigger, judged by the other entering replacements as the copy (CR 707.5, 707.9, 614.12, 616.1c)"
```

---

### Task 8: 唱えた記録と発生源の最後の情報：Test Sentinel

**Files:**
- Modify: `crates/mettle-core/src/procs/cast.rs`（`cast_done` の記録）、`procs/triggers/detect.rs`（`first_each_turn`）、`procs/zone_move.rs`（離れるときに発生源の最後の情報を置く）、`procs/resolve.rs`、`procs/triggers/put.rs`（解決のときに文脈へ）、`procs/damage.rs`（離れた発生源）、`procs/creatures.rs`（`Quality::Known`）、`procs/effect/*`（ダメージを与える効果）
- Test: `procs/triggers/detect.rs`、`procs/resolve.rs`、`procs/damage.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 1（`TurnState::record_cast`、`source_lki`、`Known::keywords`）、Task 2（`TriggerWhen::Cast { first_each_turn }`）、Task 5（解決の途中で唱えること）
- Produces:

```rust
// procs/creatures.rs
Quality::Known(Known)    // a departed source's last known characteristics (CR 608.2h)
// procs/damage.rs
pub(crate) fn deal_damage(&mut self, source: ObjectId, lki: Option<&Known>, target: Target, amount: u32, combat: bool);
    // lki: the source's last known information, used when it is gone (CR 113.7a, 608.2h)
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/triggers/detect.rs` の `mod tests`（`e4e()` のプール）：
- `the_sentinel_triggers_on_each_opponents_first_noncreature_spell`（CR 603.2）：P1 が Test Sentinel をコントロールする。
  - P2 の最初の Test Bolt で誘発し、同じターンの2つ目では誘発しない。
  - P2 がクリーチャー呪文の後に Bolt を唱えると、Bolt で誘発する。
  - Sentinel が戦場に出る前に P2 が唱えたクリーチャーでない呪文も数える（その後の1つ目では誘発しない）。
  - P1 自身の呪文では誘発しない。
- `cast_records_need_triggered_abilities`（決めたことの 9）：誘発型能力のないプール（`lands()`）の試合では、唱えても `casts()` は空。
- `a_copy_cast_is_recorded_and_a_spell_copy_is_not`（CR 707.10、707.12）：Scepter のコピーを唱えると記録が増え、Test Echo Mage の呪文のコピーでは増えない。

`procs/resolve.rs` の `mod tests`：
- `the_sentinel_charges_its_power`（CR 118.12）：
  - P2 が {2} を払えるなら、`Optional { PayUnless }` を P2 に聞く（cr 608.2d、「Don't pay」「Pay」）。「Pay」は `PayMana` に進み、P1 は引かない。「Don't pay」なら P1 が引く。
  - P2 が払えなければ聞かずに P1 が引く。
- `a_dead_sentinel_charges_its_last_known_power`（Review Focus。CR 608.2h、113.7a）：Test Blessing が付いて 3/3 になった Sentinel が、誘発がスタックにある間に破壊される。誘発が解決するとき、P2 が {3} を払えるなら聞き、「Pay」は {3} の `PayMana` に進む。払えなければ聞かずに P1 が引く。

`procs/damage.rs` の `mod tests`：
- `damage_from_a_departed_source_uses_its_last_known_information`（CR 608.2h、702.2b、702.15b）：`e4e_with` のテスト用のカード（接死と絆魂を持つクリーチャーで、「{T}、これを生け贄に捧げる：これは対象のクリーチャーに 1 点のダメージを与える」）の能力が解決すると、対象のクリーチャーは接死で死に、コントローラーは 1 点のライフを得る。
- `protection_judges_a_departed_source_by_its_last_known_information`（CR 702.16e、608.2h）：同じカードが赤なら、赤からのプロテクションを持つクリーチャーへのダメージは軽減される。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core -- the_sentinel cast_records_need a_copy_cast_is a_dead_sentinel damage_from_a_departed protection_judges_a_departed`
Expected: FAIL

- [ ] **Step 3: 作る**

- 唱えた記録：`cast_done` が `SpellCast` を記録する前に `record_cast`。試合のカードに誘発型能力がなければ記録しない（`TriggerKinds` が空）。
- `first_each_turn` の判定は決めたことの 9 のとおり（記録は印刷の定義で、今の呪文は今の特性で）。
- 発生源の最後の情報：`move_object_with` で戦場を離れるパーマネントについて、それを発生源とするスタックの能力の項目と待っている誘発のうち、まだ持っていないものに、離れる前の `Known` を置く。スタックにも待っている誘発にもなければ求めない（決めたことの 14）。
- 能力が解決するとき、発生源がもう戦場になければ、置いた `Known` を文脈の `lki` に `(発生源, Known)` で入れる。
- `deal_damage` を呼ぶ所は、効果のダメージなら文脈の `lki` の発生源の項目を渡し、ほか（戦闘など）は `None` を渡す。発生源がなく `lki` があれば、接死、絆魂、コントローラー、プロテクションの性質（`Quality::Known`）をそれで読む。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test --workspace`
Expected: PASS

Run: `cargo build --release && ./target/release/mettle dev parity --suite e4d --threads 16`
Expected: E4d の終わりと同じ数。違えば、記録を足す条件か発生源の最後の情報が E4d のカードに届いている。原因を調べ、E4d のカードで古いエンジンと違って見えるなら、Task 10 の手順で KD にする（番号は 22 から）。

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: this turn's spells and the first spell each turn, and the last known information of an ability's source and of a departed damage source (CR 603.2, 608.2h, 113.7a)"
```

---

### Task 9: 照合の道具：E4e のカード、デッキ、写し、KD-18〜21

**Files:**
- Modify: `crates/mettle-parity/src/cards.rs`（`E4E_CARDS`、`card_sets_e4e`）、`decks.rs`（`e4e_deck`）、`run.rs`（`DeckKind::E4e`、`GameReport` の E4e の仕組みの数）、`snapshot.rs`（`Purpose::Copy`、追放領域の行動）、`known.rs`（KD-18〜21）
- Create: `crates/mettle-parity/tests/known_e4e.rs`
- Test: `crates/mettle-parity/tests/snapshot.rs`、`tests/known_e4e.rs`、`src/cards.rs` と `src/decks.rs` の `mod tests`

**Interfaces:**
- Consumes: Task 2〜8 のすべて
- Produces:

```rust
// crates/mettle-parity/src/cards.rs
pub const E4E_CARDS: [&str; 136];   // E4D_CARDS, then decided 2's 5 cards
pub fn card_sets_e4e() -> Result<CardSets, String>;
// crates/mettle-parity/src/decks.rs
pub fn e4e_deck(game_seed: u64, seat: u8, size: usize, land_permille: u32) -> Vec<u32>;
    // seed splitmix64(game_seed ^ (0xDE4E_0000 + seat)); lands E4D_LANDS; spells (6..136) minus the lands
// crates/mettle-parity/src/run.rs
DeckKind::E4e { land_permille: u32 }
// crates/mettle-parity/src/run.rs: GameReport gains
//   phased: u64, card_copies: u64, copy_choices: u64, controlled_searches: u64, sentinel_triggers: u64
```

- [ ] **Step 1: 落ちるテストを書く**

`src/cards.rs` の `mod tests`：
- `e4e_cards_extend_e4d`：`E4E_CARDS` の先頭 131 枚は `E4D_CARDS`、残りは決めたことの 2 の順。
- `e4e_pools_line_up`：新旧のプールで、トークンの定義を除いて名前の順が対応する。

`src/decks.rs` の `mod tests`：
- `e4e_decks_are_deterministic_and_use_the_new_cards`：同じ種で同じデッキ。1,000 の種で、5 枚がそれぞれ少なくとも1回出る。

`tests/snapshot.rs`：
- `copy_choice_snapshots_match`：Mimic の選択の場面で、新旧の写しが同じ `ChooseCard { purpose: Copy }`。
- `exile_actions_snapshot_alike`：Overseer が見つけたカードの `Cast` と `PlayLand` の写しが、新旧で同じ。
- `choose_replacement_with_a_mimic_copy_of_the_thief`（決めたことの 11）：Test Thief をコピーした Mimic と Test Thief がある場面の `ChooseReplacement` の写しが新旧で同じ。同じなら Q55 の項目を閉じる（Task 10）。違えば、写しを古いエンジンの DefId で対応させて直す。

`tests/known_e4e.rs`（新）：
- `kd_18_a_departed_sentinel_is_explained`：Sentinel の誘発がスタックにある間に Sentinel が破壊される試合を、ずれまで回す。ずれが KD-18 として説明される。
- `kd_19_damage_on_a_phased_out_creature_is_explained`：ダメージを負ったクリーチャーのコントローラーが同じターンに Shelter を唱え、フェイズ・インした後の要約のダメージのずれが KD-19 として説明される。
- `kd_20_an_opponents_aura_phasing_in_early_is_explained`：Review Focus の場面の、P2 のアンタップ・ステップの後のずれが KD-20 として説明される。
- `kd_21_phyrexian_life_under_the_shelter_is_explained`：Shelter を唱えたプレイヤーが同じターンに Test Probe を持つ場面の、優先権の選択肢のずれが KD-21 として説明される。
- 否定のテスト（KD にしないもの）：
  - `kd_18_not_while_the_sentinel_remains`：Sentinel が戦場にある誘発の解決のずれ
  - `kd_19_not_without_phasing`：フェイズ・アウトしていないパーマネントのダメージのずれ
  - `kd_20_not_with_one_controller`：オーラと付き先のコントローラーが同じときのずれ
  - `kd_21_not_without_the_rule`：ライフが変わる規則のないプレイヤーの `Cast` のずれ

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: FAIL

- [ ] **Step 3: 作る**

- カードとデッキは E4d の形に合わせる（`assert_derived_from_e2` で確かめられる形）。
- 写し：`Purpose::Copy` を古いエンジンの `CardPurpose::Copy` に対応させる。追放領域の行動は今の `ObjRef`（名前と場所）で比べる。
- KD（それぞれ CR の根拠と、決めたことの 12 の説明を書く）：
  - KD-18（CR 608.2h、113.7a）：判断か要約のずれで、直前の比べから後に、発生源が戦場にない Test Sentinel の誘発が解決を始めたとき（mettle-core の出来事の記録の `Resolved` と項目の発生源）。違いは、その解決の `Optional { PayUnless }` の有無、続く `PayMana`、または要約の手札とライブラリーの枚数、タップ状態、マナ・プールだけ。
  - KD-19（CR 514.2）：要約のずれで、違いがパーマネントのダメージ（とそれで死んだもの）だけであり、そのパーマネントが、直前のフェイズ・インの前のクリンナップのときフェイズ・アウトしていたとき（mettle-core の `PhasedOut` と `PhasedIn`）。
  - KD-20（CR 702.26g）：判断か要約のずれで、違いが、古い側にだけある、間接にフェイズ・アウトしたオーラか装備品（付き先とコントローラーが違う）と、それが付いている先の扱い（要約の戦場、対象の候補）だけのとき。
  - KD-21（CR 119.8）：判断のずれで、ライフが変わらない規則のあるプレイヤーの、ファイレクシア・マナを持つ呪文の `Cast`（優先権）か、ライフの払い方（`ChooseSymbolPay`）が古い側にだけあるとき。
- `GameReport` の数：`PhasedOut` の数、カードのコピーの `CopyCreated` の数、`ChooseCard { Copy }` の判断の数、探す人と違う人に聞いた `ChooseCard { Search }` の数、Test Sentinel の誘発の数。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: PASS

Run: `cargo build --release && ./target/release/mettle dev parity --suite e4d --threads 16`
Expected: E4d の終わりと同じ数

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-parity
git commit -m "mettle-parity: the E4e card sets and decks, copy choices and exile actions in snapshots, and KD-18 to KD-21 for a departed source's power, damage on phased-out permanents, indirect phasing in and Phyrexian life under a rule (CR 608.2h, 514.2, 702.26g, 119.8)"
```

---

### Task 10: 組 e4e、`mettle dev parity --suite e4e`、出口のゲート、文書

E4d の裁定 R-d と同じく、1つの課題の下で3回に分けて順に出す：10a が Step 1〜4（組と CLI とゲート）、10b が Step 5〜6（速さと、WSL を含む確かめ）、10c が Step 7〜8（文書。10a と 10b の数を使う）。

**Files:**
- Modify: `crates/mettle-parity/src/suite.rs`（`e4e()`、`e4e_smoke()`）、`tests/suite.rs`、`crates/mettle-mtg/src/main.rs`
- Modify（文書）：`CLAUDE.md`、`docs/00 Home.md`、`docs/09 Roadmap/Roadmap.md`、`docs/08 Testing/Testing Strategy.md`、`docs/12 Open Questions.md`（Q47、Q54、Q55）、この計画（frontmatter と Execution notes）

**Interfaces:**
- Consumes: Task 9 のすべて
- Produces:

```rust
// crates/mettle-parity/src/suite.rs
pub fn e4e() -> Vec<Config>;         // E2's 84 rows, E4e decks, seeds splitmix64(0x2026_E4E0 ^ i), cap E4E_MAX_DECISIONS
pub fn e4e_smoke() -> Vec<Config>;   // E2-smoke's 4 rows, 30 games each, cap E4E_SMOKE_MAX_DECISIONS
pub const E4E_MAX_DECISIONS: u64 = E4D_MAX_DECISIONS;
pub const E4E_SMOKE_MAX_DECISIONS: u64 = E4D_SMOKE_MAX_DECISIONS;
```

- [ ] **Step 1: 落ちるテストを書く**

`src/suite.rs` の `mod tests`：
- `e4e_has_the_e2_rows_with_e4e_decks`（`assert_derived_from_e2` を使う）
- `every_suite_row_has_its_decision_cap` を広げ、e4e の行を `E4E_MAX_DECISIONS` に固定する。

`tests/suite.rs`：
- `e4e_smoke_has_no_unexplained_divergence`（`run_smoke` を使う）：
  - 説明のつかないずれが 0。上限で止めた試合の数は、測った数に固定する。
  - E4e の仕組みの数（Task 9 の `GameReport` の5つ）は、0 より多いものを固定する。0 のものは、`tests/lockstep.rs` に、その仕組みを使う1試合を一致まで回すテストを足して確かめる。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity suite`
Expected: FAIL

- [ ] **Step 3: 組と CLI を作る**

- `--suite e4e` と `--suite e4e-smoke` を、ヘルプと知らない組の文言に足す。

- [ ] **Step 4: ゲートを回す**（どれもバックグラウンドで、1つずつ）

Run: `./target/release/mettle dev parity --suite e4e --threads 16`
Expected: 3,460 試合、説明のつかないずれ 0。

- 説明のつかないずれが出たら、次のどちらかにする。
  - mettle-core の誤りなら直す。単体テストとともに別のコミットにする。
  - 古いエンジンの CR からのずれなら、決めたことの 12 に書き足し、KD-22 以降を、再現するテストと否定のテストとともに `tests/known_e4e.rs` に載せる（決めたことの 12 の「起こりうるもの」は、ここに当たる）。
- 上限で止めた試合は、その数と、それがどれも両方のエンジンで同じ終わらないループであることを確かめて書く。

Run: e4d、e4c、e4b、e4a、e3b、e3、e2、e1 のゲートを `--threads 16` で。
Expected: どれも説明のつかないずれ 0。判断の数と上限で止めた試合の数は、E4d の終わりと同じ。

- e4d：5,237,105 判断、上限 4
- e4c：4,798,504 判断、上限 4
- e4b：4,441,992 判断、上限 1
- e4a：4,749,739 判断
- e3b：5,168,439 判断
- e3：8,164,813 判断
- e2：13,573,681 判断
- e1：16,730,467 判断（3,740 試合）

- [ ] **Step 5: 速さを測る**

- e2 の遅い設定を `--threads 1` で、論理 CPU 4（マスク 0x10）に固定し、E3b の終わりの木（64ea875）と交互に2回ずつ測る。静かな機械で。
- 比が 1.10 以下であること（E4d の終わりは 0.865）。超えたら、大きい所から直してから先へ進む。
- e4e のゲートの時間も、e4d のゲート（350.8 秒）と比べて書く（予算はない）。

- [ ] **Step 6: 確かめる**

Run: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
Run: WSL で `CARGO_TARGET_DIR=$HOME/mettle-target cargo test --workspace`
Run: `./target/release/mettle dev cr-check && py -3 -I tools/vault/check_links.py docs`
Expected: すべて通る。リンクの確かめの出力は空。E4e が足した `expect(dead_code)` と `allow(dead_code)` が残っていない（E4d の裁定 R-h の5つは前からある）。

- [ ] **Step 7: 文書**

- `CLAUDE.md`：
  - 段階の段落を「E4e done、E4f next」にし、E4e のゲートの数を入れ、E4e と E4f の境（決めたことの 1）を書く。
  - 「Where things are」に E4e、コマンドに `--suite e4e` を足す。
- `docs/00 Home.md`、`docs/09 Roadmap/Roadmap.md`：E4e done、E4f next。E4f の中身に、決めたことの 1 で移したものを足す。
- `docs/08 Testing/Testing Strategy.md`：E4e の組の段落（ゲート、上限、速さ）と KD-18〜21（とゲートで足したもの）。
- `docs/12 Open Questions.md`：
  - Q47：再開できる移動、「出るに際して選ぶ」、効果で出るオーラの付け先、R-a は E4f（決めたことの 1）。「出るに際して」のコピーは E4e で、置換の順の選択は E4f。
  - Q54：出来事の対応を足す（mettle-core だけの `PhasedOut` と `PhasedIn`、プレイヤーの規則が始まり終わるときに出来事がないこと、カードのコピーの `CopyCreated`）。
  - Q55：
    - E4e の項目を閉じるか、決めたことの 1 の先（E4f）へ移す。`ChooseReplacement` の DefId の項目を、Task 9 の結果で閉じる。
    - 決めたことの 12 の見えないもの、写すもの、未決の問い（CR 723.4）を書く。決めたことの 4 のゲームを離れたプレイヤーのフェイズ・アウトしたもの、決めたことの 5 の覚えた ID の書き換え、決めたことの 7 の好きな色も。
    - E4c の Execution notes の R-f と、Q55 の「E4f が `cast_blocker` を通す」を、E4e で入れたことに書き直す。
- この計画：frontmatter を `status: complete` にし、Execution notes に、実行中の判断と、ゲートと速さの数を書く。

- [ ] **Step 8: Commit**

```bash
git add crates/mettle-parity crates/mettle-mtg
git commit -m "mettle dev parity: the E4e gate (136 synthetic cards, player rules, phasing and remembered exile) matches the old engine decision by decision"
git add CLAUDE.md docs
git commit -m "docs: plan E4e done; the E4e gate, KD-18 to KD-21, the E4e and E4f boundary, and the behaviours parity cannot see in Testing Strategy, Q47, Q54, Q55 and the plan's Execution notes"
```

---

## Execution notes

実行中の裁定と、計画の文から離れた所を、実行しながら書く。

### 裁定

- **R-p1**：Task 6 の `ManaShape::with_any_color` は、`cost.rs` の自由な関数 `pub(crate) fn with_any_color(shape: &ManaShape) -> ManaShape` にした。`ManaShape` は SmallVec の型の別名で、固有の impl を書けないため。
- **R-p2**：mettle-parity が読む公開の列挙（`CastCost`、`AbilitySlot`、`Event`、`Purpose`）に変種を足す課題は、ワークスペースが通る最小限だけ mettle-parity を直してよい（新しい判断は今ある受け皿へ、新しい出来事は無視、`AbilitySlot::Granted(i)` は古いエンジンの番号の i）。本来の対応づけは Task 9 で行った（E4c の R5 と同じ）。
- **R-p3**：Task 2 の、ほかのプレイヤーの規則の種類の拒否の理由は、今の `words()` の書き方を「player rule 」の後に付ける。文言は仕様が決めないので、テストは `words()` の出すものを固定する。
- **R-p4**：Task 8 の `cast_records_need_triggered_abilities` は、`lands()` でなく `spells()`（E2 のプール。誘発型能力がないことを先に確かめる）を使う。土地だけのプールは唱えられないため。
- **R-2a**：`max_mana_value` を、`chosen_from` の集合に限って変換する（`Game::matches` で判定する）。Test Scepter の戦場に出たときのフィルターが要るが、計画が漏らしていた。
- **R-2b**：`tests/fork.rs` の2つの値を版 9 のまま書き直した。`AbilitySlot::Granted` を `Engine` の前に置くと導出の判別値がずれる。後の課題が同じ版で値を書き直すことは、計画が認めている。
- **R-3a**：間接にフェイズ・アウトした付いているもののうち、付き先がフェイズ・アウトしたままゲームを離れたもの（CR 702.26k）は、記録したコントローラーのアンタップ・ステップでフェイズ・インし、状態起因処理がかかる。CR 702.26g はほかの時期を与えない。古いエンジンも同じ（P7）。Q55 に書いた。
- **R-3b**：ゲームを離れる手順で、去る人のフェイズ・アウトした付き先が追放の前にフェイズ・インするとき、他人がコントロールする間接の付いているものも一緒にフェイズ・インする（CR 702.26g）。古いエンジンはそのコントローラーのアンタップ・ステップまで戻さない。ゲートに出れば KD、出なければ Q55（出なかった）。
- **R-5a**：`chosen_from` の集合に対する `Eff::Cast` と `CopyCard` は、何もしない形に変換せず `lower` で拒否する（ADR-0004：選択を黙って飛ばさない）。この形を使う E4e のカードはない。
- **R-5b**：`PINNED_AT_MAY` と `PINNED_AT_DIAMOND` を版 9 のまま書き直した。待っている効果の task が `EffectCtx.remembered` もハッシュに含むようになったため。
- **R-5c**：Minor 4b は下の「計画の文から離れた所」のとおり。
- **R-6a**：好きな色のマナは、キッカー、コストの増加、税、軽減の後の、総コスト全体を変える。古いエンジンがそのとおりで（kiln `cast.rs` 約 1250-1315）、CR 609.4b とも合う。P12 の D5.1 が誤り。
- **R-6b**：好きな色のマナの `{2/X}` は {1} にする（CR 107.4e、609.4b）。古いエンジンは変えず、CR に反する。ゲートに出れば KD、出なければ Q54（出なかった。Q54 (q)）。
- **R-6c**：探すことをコントロールする人が、選んでいる途中で投了すると、探す人の探す段ごと落とす（エンジン全体の「聞いている段を落とす」）。CR 800.4a は選択を探す人に戻すが、古いエンジンも効果の task ごと落とすので一致する。Q55 に書いた。
- **R-8a**：唱えた記録を取るかは、古いエンジンの `tracks_spells`（印刷の `Triggered` か護法。kiln `card.rs` 約 1354、1379）に合わせ、遅延の誘発だけの種類を含む試合の `TriggerKinds` では決めない。両方のエンジンが唱えた記録をループの鍵に入れるので、ずれると遅延の誘発だけの試合で鍵が違ってしまう。
- **R-9a**：`e4e_deck` と `DeckKind::E4e` の型は、指示書の `u8` と `u32` でなく、E4d の `seat: usize, land_permille: u64` に合わせた。
- **R-9b**：KD の検出器を、ゲートが頼る前に狭めた（`cleanup_phased` の区間と列挙の突き合わせ、`departed_sentinel` は `zone_of != Battlefield` で判定、KD-20 の否定のテストが同じコントローラーの絞り込みを通る）。
- **R-10a**：ゲートのずれ3、5、6は、新しい KD の番号を足さず、KD-14 に出来事の記録で判定する2つ目の道を足した。状態の検出器には見えない形の、同じ CR 603.10a の違いで、もとの道は変えず、新しい道は記録の余りがちょうど合わなければ断る。
- **R-10b**：`counters.rs` は、古いエンジンと同じく領域で判定するので、フェイズ・アウトした発生源にもカウンターを置く（決めたことの 4）。届くカードはないので直さず、Q55 に書いた（CR 702.26b）。
- **R-10c**：R-3b の去る人の場合と R-6b の `{2/X}` は、どのゲートにも出なかったので KD にせず、照合で見えない振る舞いとして Q55 と Q54 に書いた。
- **R-10d**：Task 10 の速さの課題では e4e のゲートを回し直さず、ゲートの課題が静かなマシンで1つずつ測った時間（e4e 283.3 s、e4d 356.7 s。E4d の終わりは 350.8 s）を使った。指示書はゲートの時間に予算を置いていない。
- **R-10e**：速さの課題はコードを変えない。超過や確認の失敗があれば、直さず報告して、TDD とレビューの付く別の課題で直す（起きなかった）。
- **R-10f**：速さの課題には差分がないので、レビューを立てず、数と、木が 529c829 のままで比較用のワークツリーが消えていることを確かめて閉じた。

### 計画の文から離れた所

- **決めたことの 7 と P12 の D5.1（R-6a）**：好きな色のマナで {1} にするのは、呪文のマナ・コストだけでなく、キッカーと、コストの増加と税を足して軽減した後の総コスト全体。色、混成、無色との混成の記号に加えて、`{2/X}` も {1} にする（R-6b）。ファイレクシア・マナと {C} は変えない。決めたことの 12 の「写すもの」の「マナ・コストの色と混成の記号だけ」も、こう読む。
- **決めたことの 10 の Minor 4b（R-5c）**：裏向きで追放されていたカードが手札に移るときは、オーナーが手札で知る（CR 402.3。手札の不変条件に要る）。ほかの誰も知らない。ライブラリーに移るときは、新しく知る人はいない。
- **決めたことの 12**：ゲートで KD-22〜24 と KD-14 の2つ目の道を足した（上の一覧）。「起こりうる」と挙げた2つ（出るに際してのコピーの出るときの置換の判定、離れたダメージの発生源の最後の情報）は、ゲートに出なかった。KD-22 の検出器が見るのは、付き先のパワーかタフネスを変える装備品とオーラ（`PUMPS`：Test Blessing、Test Sword）だけ。
- **mettle-core の誤りを1つ直した**（b0487c1）：累加アップキープの「戦場にある場合」（`Cond::OnBattlefield`）が、領域だけを見て、フェイズ・アウトしたパーマネントを戦場にあるとしていた。`on_battlefield` で判定する（CR 702.26b、702.24a、603.4）。古いエンジンにはこの条件自体がない。版は 9 のまま、固定のハッシュは動いていない。
- **E4c の Execution notes の R-f**：解決の途中で唱える効果は、Q55 が E4f としていたが、E4e で入れ、`cast_blocker` を通した（決めたことの 6）。

### 持ち越し

照合で見えないもの、写すもの、CR との隙間は Q55（**From plan E4e**）に、出来事の対応と `{2/X}` は Q54 (p)、(q) に、再開できる移動などは Q47 と Q55 の **E4f** に書いた。主なものは次のとおり。

- 離れた付き先のオーラ（R-3a）、去る人の付き先と一緒に戻る付いているもの（R-3b）
- 「次のターンまで」の規則を与えた人が去ると終わらない（CR 800.4m）
- 裏向きに追放したカードを唱えると、特性のない呪文になる（CR 406.3a は先に表向きにする）
- 探すことをコントロールする人の投了（R-6c）
- 最後の情報の隙間（振り返りが、与えた能力と例外のサブタイプを持たない。同時に離れるもの。発生源が去った後に検出した誘発。投了したオーナーの発生源）
- フェイズ・アウトした発生源に置くカウンター（R-10b）
- `ChooseReplacement` の写しの DefId の項目は閉じた（Test Mimic が Test Thief をコピーした場面で、新旧の写しが同じ）

### ゲートの数

`--threads 16`、1つずつ。どれも説明のつかないずれは 0。

| 組 | 試合 | 判断 | 説明のついたずれ | 上限で止めた試合 | 秒 |
| --- | --- | --- | --- | --- | --- |
| e4e | 3,460 | 5,208,801 | 235 | 2 | 283.3 |
| e4d | 3,460 | 5,237,105 | 259 | 4 | 356.7 |
| e4c | 3,460 | 4,798,504 | 89 | 4 | 212.7 |
| e4b | 3,460 | 4,441,992 | 41 | 1 | 252.3 |
| e4a | 3,460 | 4,749,739 | 45 | 0 | 142.3 |
| e3b | 3,460 | 5,168,439 | 8 | 0 | 178.1 |
| e3 | 3,460 | 8,164,813 | 12 | 0 | 338.6 |
| e2 | 3,460 | 13,573,681 | 15 | 0 | 757.1 |
| e1 | 3,740 | 16,730,467 | 8 | 0 | 889.5 |

古い8つのゲートは、E4d の終わりと同じ判断の数、上限で止めた試合の数。e4e-smoke は 120 試合、82,613 判断、説明のついたずれ 8、説明のつかないずれ 0、上限で止めた試合 0。仕組みの数は、フェイズ・アウト 62、カードのコピー 52、コピーの選択 6、コントロールされた探し方 3、Sentinel の誘発 6。

e4e の説明のついたずれの内訳（235）：KD-1 7、KD-5 39、KD-11 52、KD-14 13、KD-15 93、KD-16 6、KD-17 7、KD-18 2、KD-20 4、KD-21 9、KD-22 1、KD-23 1、KD-24 1。KD-19 などほかは 0（テストが再現する）。最初の e4e のゲートは説明のつかないずれが6つあり、KD-22〜24、KD-14 の2つ目の道、mettle-core の1つの誤りになった。

上限で止めた2試合はどれも、両方のエンジンで判断がすべて一致し、終わらないループである。

- `p5-c40-land400-pass300-keep700-concede0-random` の game 21（seed `0xc355f70292735288`）：Test Mirror のループ。83 ターン目からスタックは Test Mirror の1項目で、ライフの合計が 10^10 を超え、ループの短縮を何度も聞く。
- `p5-x100-land400-concede0-greedy` の game 21（seed `0x64d942c0d7ad202b`）：62 ターン目の Test Bond の連鎖で、スタックが際限なく伸びる。

### 速さ

- e2 の遅い設定（`p3-x100-land400-pass300-keep700-concede0-random`、`--threads 1`、論理 CPU 4 のマスク 0x10、64ea875 と交互）：HEAD 88.4 s と 88.8 s、64ea875 104.1 s と 104.2 s。比 0.851（予算は 1.10 以下。E4d の終わりは 0.865）。
- ゲートの時間（`--threads 16`）：e4e 283.3 s、同じ回の e4d 356.7 s（E4d の終わりは 350.8 s）。
- 529c829 で、Windows と WSL の `cargo test --workspace` はどちらも 1,112 通過、0 失敗、4 無視。fmt、clippy、cr-check、リンクの確かめも通った。

### 最後のレビューの直し

ブランチ全体の最後のレビューのあと、1回でまとめて直した。mettle-core の振る舞いは変えていない。

- KD-14 の記録の道と KD-24（`shows_only_triggers`）は、出ている誘発を名前とコントローラーの組で比べる。少ないほうが多いほうに含まれ、差が記録の余分とちょうど同じでなければ断る。`TriggerExtra` に `controller` を足した。
- KD-23 は、`PayUnless` の発生源の名前が誘発のカードであることも見る。
- KD-22 の2つ目の形（選択肢が1つ多い判断）に、手で作ったずれのテストを足した。
- Q55 に、フェイズ・アウトまわりの CR との違いと、コピーとして戦場に出るときの「代わりに」を書いた。
- ゲート（`--threads 16`）は判断の数、説明のついたずれ、上限で止めた試合のどれも変わらない。e4e は 5,208,801 判断、235、説明のつかないずれ 0、上限 2（255 秒）。e4d は 5,237,105 判断、259、説明のつかないずれ 0、上限 4（350 秒）。

### マージ後の見直し

マージの後に Opus で見直して、Important 4 件と Minor 15 件が見つかった。[[2026-12-25-engine-e4e-review-fixes]] で直した。
