---
type: plan
status: complete
tags: [engine, fork]
updated: 2026-12-26
---

# エンジンのコアの作り直し E4f「統率者と実在のカードの照合」 実装計画

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `mettle-core` に次のものを入れる。
- 統率者の規則（CR 903）
  - 統率領域と試合の準備（CR 903.6）
  - 統率領域から唱えることと、統率者の税（CR 903.8）
  - 墓地か追放に置かれた統率者の申し出（CR 903.9a）と、手札かライブラリーに置かれる代わり（CR 903.9b）
  - 統率者ダメージ（CR 903.10a、704.6c）
  - 固有色と固有色のマナ（CR 903.4、903.4f）
  - 「統率者をコントロールしている」（CR 903.3d）
  - パートナー（CR 702.124）
- 効果の移動を途中で止めて聞く `Frame::Place`（Q47）。最初の問いは CR 903.9b。引くことでも聞く。
- ショックランド：土地自身の「代わりに」（E4c の道）と、`battlefield_tapped` の行き先

照合は2つの材料で行う。どちらでも、古いエンジンと判断ごとに一致させる。
- 合成のカード：E4e の 136 枚に統率者の 6 枚を加えた 142 枚。
- 実在のカード：手元のカード DB と `cards/defs` から、両方のエンジンのプールを作る。デッキは4つの検証済みのデッキで、mettle-core がまだ受け付けないカードは基本土地に替える。

**Architecture:**
- **統率者の表は状態の部品 `Commanders` に置く**（今は空の器。`state/commander.rs`）。
  - 項目は古いエンジンの `CommanderState` と同じにする（S1）。
  - 手続きは表の `pub(crate)` の関数を通して読み書きする（設計 §5.2）。
- **CR 903.9b は移動の前に聞く。** 効果の移動は新しい段 `Frame::Place` が聞き、引くことは `Task::Draw` が聞く。
  - 古いエンジンでは、統率者の問い、「出るに際して」の問い、オーラの付け先の問いを1つの手順が順に聞く（M13）。E4f はその最初の問いだけを入れる。
  - 残りの2つは、それを使うカードの計画で同じ段に足す（決めたことの 1）。
- **ショックランドは E4c の「自分の代わりに」の道をそのまま通る**（S9）。
  - 移動の途中で聞くことは要らない。古いエンジンも、置換の効果を後で積む task として行う。
- **実在のカードの組は、mettle-core が受け付けるカードを実行時に求める。**
  - 受け付けないカードは、デッキの固有色の基本土地に替える（決めたことの 12）。
  - だから後の計画で仕組みが増えるほど、組は本物のデッキに近づく。E4 の出口（決めたことの 1 の E4i）では、置き換えがなくなる。
- **照合は古いエンジンの順を写す**（設計 §4.2 の B1）。CR に反し、照合で見えるものは KD-25 以降にする。

**Tech Stack:** Rust 1.99.1 のワークスペース。
- mettle-core の依存は変えない（serde、smallvec、thiserror、rand_chacha 0.10、rand_core 0.10、mettle-types、mettle-cards）。
- mettle-parity は、dev-dependency の `mettle-data` を通常の依存に移す（実在のカードの組が DB を読む）。ほかの依存は足さない。デッキの文書は mettle-parity の中の小さな読み手で読む（決めたことの 12）。

**Spec:** `docs/superpowers/specs/2026-12-09-engine-core-design.md` の §5.10 の 4 の6つ目の部分（統率者と、検証済みのデッキでの照合）。次の節に従う。
- §5.9 の「比べるときのカードデータ」：照合のときは DB と `cards/defs` を固定する。両方のエンジンが同じ DB を読むので、DB の版は一致に響かない。ゲートの数は、使った DB の版とともに書く。
- §5.9 の「乗り換えの時点では、今と同じライブラリ全体のプール（Oracle ID の順の DefId）を使う」：実在のカードの組のプールも Oracle ID の順にする。
- §5.2 の部品の表（統率者）と寿命の決まり、§5.4 の「領域の移動とオブジェクトの生成は1本の流れにする」
- §6、§7

関係する計画は次のとおり。
- E4e の計画 `docs/superpowers/plans/2026-12-23-engine-e4e-player-rules-exile.md`：決めたこと、P1〜P13、「E4e で入れないもの」、Execution notes は引き続き有効。この計画の決めたことの 1 が、E4e の決めたことの 1 の「E4f」を分け直す。
- E4d（N1〜N17）、E4c（M1〜M14）、E4b（L1〜L14）、E4a（K1〜K11）、E3b（J1〜J13）、E3a（H1〜H16）、E2（G1〜G12）の計画。

E4f に回った課題は `docs/12 Open Questions.md` の Q47 と Q55（「E4f」の項目）にある。

## Global Constraints

- ADR-0004：判断の状態機械。
  - エンジンは合法な選択肢だけを出し、CR がプレイヤーに与える選択を黙って自動で決めない。断る選択肢は 0 番（設計 §3、§5.5）。
  - 選択肢が1つの判断と、聞かない判断は、古いエンジンと同じにする。たとえば次のとおり。
    - 統率者の問い（`CommanderZone`）は、いつも2つの選択肢で聞く。0 番が「その領域に置く・残す」、1 番が「統率領域に置く」（S4）。
    - 固有色のマナは、色が0なら何も加えず、1つなら聞かずに加え、2つ以上なら `ChooseMana` で聞く（S7）。
    - ショックランドの「2点払ってもよい」は、払えないなら聞かない（S9）。
  - 判断の CR の文字列は、古いエンジンと同じにする（照合が写しの `cr` を比べる）。`903.9a`、`903.9b`、`106.4`、`608.2d`、`601.2b`。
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
- 公開する API は、この計画の Interfaces に `pub` と書いたものと、E1〜E4e のものだけ（設計 §5.8）。
  - 状態の部品の項目は非公開にし、部品の外からは部品の `pub(crate)` の関数でしか変えない（設計 §5.2）。
  - 状態のハッシュは derive で取る。
- `Game` は `Send + Sync` のまま（`SharedView` が `Arc<Game>` を持ち、テストが確かめている）。
- 実行中に文字列を比べない（設計 §5.3）。
- 二重の実装をしない（設計 §6 の 5）。
  - 特性を読むのは `Game::chars` だけ。固有色を読むのは `CardDef::color_identity` と `Game::commander_identity` だけ。
  - 戦場に出ることは `move_object_with` を通す。統率領域への移動も同じ流れを通す（CR 903.9a、903.9b）。
  - 唱えられるかの判定は `cast_refusals` の1つ。統率領域から唱えるときも、領域の判定だけを広げて同じものを使う。
  - 総コストを作るのは `spell_shape` の1つ。統率者の税もそこで足す（S3）。
- カードの書き方（IR、`cards/defs` の YAML、シナリオの形）は変えない。
  - mettle-core のテストは合成のカードだけを使う。ショックランドの形のカードは `testing.rs` で作る（名前は作り物にする）。
  - mettle-parity の実在のカードの組は、手元のカード DB（`METTLE_CARD_DB`、なければ `data/cache/current`）だけを読む。DB はコミットしない。
    - DB がないとき、テストは `skipping: no card DB` と標準エラーに出して何もせずに通る（`tests/library.rs` と同じ）。
    - CLI は `no card DB: set METTLE_CARD_DB or run \`mettle data build\`` と出して終了コード 2 で止まる。
  - 実在のカードの名前は、コードとテストで参照してよい（`docs/06 Card Data/Legal & Licensing.md`）。Oracle の文章は書かない。KD の再現テストは、作り物のカードで書く。
  - WotC、Scryfall、MTGJSON の内容はコミットしない。
- 古いエンジンの振る舞いのうち、CR に反し、照合で見えるものはまねない。
  - `crates/mettle-parity/src/known.rs` に、CR の根拠と再現するテストとともに載せる（設計 §5.9）。
  - 番号は KD-25 から。E4f のカードで見えると分かっているものはない。起こりうるものは決めたことの 13 に挙げる。ゲートで見つかったら、Task 10 の手順で足す。
  - 照合で見えない違いは、決めたことの 13 に書き、Q54 か Q55 に、それが見えるようになる計画とともに記録する（Task 10）。
- Accepted の ADR と矛盾させない。
  - vault の文書は frontmatter（`type`、`status`、`tags`、`updated`）と `[[リンク]]` を守る。
  - 見つけたことは `docs/12 Open Questions.md` に書く。
- `lower` の拒否の理由は `(plan E4)` のままにする（E4a の決めたことの 1）。
- 速さ：E4f の終わりで、e2 の遅い設定（`p3-x100-land400-pass300-keep700-concede0-random`、`--threads 1`）が、同じ機械で測った E3b の終わりの木（64ea875）より 10% を超えて遅くならないこと（Task 10）。
- ブランチ `feat/engine-e4f` を `main` から切り、タスクごとにコミットする。
  - push と PR は、ユーザーが頼んだときだけ行う。
  - コミットメッセージの最後に `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` を付ける。

## Review Focus

- **2人の統率者が同時に死ぬ。** P1 の Test Commander と P2 の Test Titan が戦場にあり、P3 が Test Reckoning を唱える。
  - 期待：
    - 申し出は移動の順（墓地に置かれた順）で、それぞれのオーナーに1回ずつ聞く（S4。CR 101.4 の APNAP の順ではない。決めたことの 13 で Q54 に書く）。
    - P1 が断ると、P1 の統率者は墓地に残り、次の状態起因処理でもう聞かない。
  - テスト：Task 4 の `simultaneous_deaths_offer_in_move_order_and_once`。
- **申し出を待つ間にオーナーが投了する。** 上の場面で、P1 への申し出の前に P1 が投了する（P1 の統率者はゲームを去る）。
  - 期待：P2 への申し出は残り、P2 に聞く（CR 903.9a、800.4a。決めたことの 6）。古いエンジンは、その回の残りの申し出をすべて落とす（S4 の 7）。
  - テスト：Task 4 の `a_concession_does_not_drop_another_owners_offer`。
- **ライブラリーの一番上に置かれた統率者を引く。** P2 が Test Tuck で P1 の Test Commander を P1 のライブラリーの一番上に置き、P1 は「ライブラリーに置く」を選ぶ。次の P1 の引くステップ。
  - 期待：引く前に、もう一度聞く（CR 903.9b はそのたびに働く）。選択肢は `Put Test Commander into hand` と `Put Test Commander into the command zone`。1 番なら統率領域へ移り、P1 は次のカードを引かない（引く1枚の代わりの移動なので、手札は増えない）。
  - テスト：Task 4 の `a_tucked_commander_is_asked_again_when_drawn`。古いエンジンでは、答えの後に `Task::Draw` がもう一度動き、`draw` が答えを使い切って統率者を統率領域へ移す（S5。replacement.rs:145-160、engine.rs:1438-1441）。シナリオ `commander-tucked-then-drawn` も同じ場面を確かめている。
- **統率者のいないプレイヤーの Test Tower。** P2 は統率者を持たない。
  - 期待：P2 の優先権に `Tap Test Tower for mana` が出て、起動すると何も加えない（CR 903.4f。S7）。
  - テスト：Task 3 の `a_tower_without_a_commander_adds_nothing`。
- **払うライフがないショックランド。** ライフ 1 のプレイヤーと、Test Shelter の「ライフが変わらない」を持つプレイヤーが、ショックランドの形のカードをプレイする。
  - 期待：聞かずにタップ状態で出る（CR 119.4、119.8。S9）。
  - テスト：Task 6 の `a_shock_without_life_to_pay_enters_tapped`。

---

## 決めたこと（設計がこの段階について決めていないこと）

1. **E4f の範囲と、E4 の残りの分け直し。**
   - 4つの検証済みのデッキ（`tests/fixtures/decks/{kinnan-verified,thrasios-tymna,najeela,rograkh-silas}.txt`）は、重ならないカードが 159 枚ある。E4e の終わりで mettle-core が受け付けるのは 99 枚で、60 枚が足りない仕組み（約 51 種類）で断られる（2026-12-24 の DB で測った）。
   - E4a の決めたことの 1 の「統率者と実在のカード」は、1つの計画には大きすぎる。次のように分け直す（E4a の決めたことの 1 は分け方を決め直すことを認めている）。
     - **E4f「統率者と実在のカードの照合」**（この計画）
       - 統率者の規則（Goal の一覧）
       - `Frame::Place` と、引くことの CR 903.9b
       - ショックランド
       - 統率者に関わる実在のカード：Rograkh, Son of Rohgahh、Arcane Signet、Command Tower、Fierce Guardianship、Deadly Rollick
       - 実在のカードの照合の組（決めたことの 12）
       - E4f の終わりで受け付けるのは 159 枚のうち 113 枚の見込み（99 枚に、ショックランド 9 枚と上の 5 枚を足す）。Task 9 で測った数を Execution notes に書く。
     - **E4g「検証済みのデッキのマナと土地」**
       - 戦場の外で働く能力（Boseiju, Who Endures、Otawara, Soaring City、Elvish Spirit Guide）
       - 条件、時期の制限、使い道の制限を持つマナ能力（Mox Opal、Lion's Eye Diamond、Delighted Halfling）
       - 開始時の手札の行動と、ちょうど1回でないマナ（Gemstone Caverns）
       - マナの形：相手の土地の色、回数、刻印したものの色、〜の中の色、数（Exotic Orchard、Fellwar Stone、Gaea's Cradle、Chrome Mox、Mox Amber、Carpet of Flowers）
       - タップ状態になったときの誘発（City of Brass）、「これがタップ状態なら」（Mana Vault）
     - **E4h「検証済みのデッキの統率者と戦闘」**
       - Thrasios（公開、ライブラリーの一番上の条件、`battlefield_tapped` の移動）、Tymna（このターンに戦闘ダメージを与えた相手の数）、Silas（戦闘ダメージの誘発、このターンに唱えてよい）
       - Najeela（攻撃の誘発と、攻撃している状態で出るトークン CR 508.4、戦闘中の条件、追加の戦闘フェイズ）
       - Pestermite、Deceiver Exarch（モードを持つ誘発）、Displacer Kitten（明滅）、Kiki-Jiki, Mirror Breaker、Heat Shimmer、Faerie Mastermind
     - **E4i「検証済みのデッキの残りと E4 の出口」**
       - 残りの呪文と常在型能力：ストーム、超過、繰り返し、手札を見る、コントロールの交換、`become`、`return_attached` と効果で出るオーラの付け先（Animate Dead、CR 303.4f）、打ち消されない常在型能力、`grant`、追放から唱えてよい、ライフを払って一番上から唱える、負けない（Angel's Grace の統率者ダメージの切り詰めとともに）、数の形（このターンに唱えた呪文、相手が唱えた呪文の最多）、点数で見たマナ・コストの最小と最大のフィルター、「あなたのターンなら」、別のプレイヤーの下の呪文のコピー、スタックの能力を対象にすることと対象の変更（Deflecting Swat）、プレインズウォーカー（Jace, Wielder of Mysteries）、パーマネントを追放するコスト
       - 置き換えのない4つの検証済みのデッキで照合が一致することが、E4 の出口になる（設計 §5.10 の 4）。
     - 分け方の細部は、それぞれの計画を書くときに決め直してよい。
   - Q55 の「E4f」の項目のうち、検証済みのデッキのカードが届かないものは E5（ライブラリー全体での一致）へ移す（Task 10 の文書）。たとえば、層で与えられた瞬速、「出るに際して選ぶ」、条件付きの「タップ状態で出る」、R-a（CR 614.6）。
   - `lower` の拒否の理由は、E4 が終わるまで `(plan E4)` のままにする。
2. **E4f の合成のカードは 142 枚。** 新しいプールの DefId は次の順に 0〜141。
   - 0〜135：E4e の 136 枚（同じ順）。Test Tuck と Test Reckoning は E3b からある。
   - 136〜141：`tests/fixtures/synthetic-ir-cards.yaml` の「Commander (M6 6.1)」の6枚を、ファイルの順に。Test Commander、Test Titan、Test Partner Red、Test Partner Blue、Test Tower、Test Guardianship。
   - 142 以降：トークンの定義（E4e と同じ作り方）。
   - E4e までの組（`e3`〜`e4e`）は今のカードのまま変えない。
3. **統率者の表は古いエンジンの形を写す**（S1）。
   - 1体ごとに：オーナー、DefId、今のオブジェクト（ゲームを去ったら無し）、統率領域から唱えた回数、席ごとの戦闘ダメージ。
   - 表全体に：CR 903.9b の答え、前の状態起因処理から墓地か追放に置かれた統率者（`since_sba`）、今の回の申し出と受けたもの、スタックの呪文ごとの決まった税。
   - 「統率者の試合」は、表が空でない試合のこと。開始時のライフは `GameRules` が決める（`GameRules::commander()` は 40。統率者があっても 40 にはしない。S1）。
   - 表は状態のハッシュに入る。ループの鍵には入れない（古いエンジンの `loop_hash_by_slot` と同じ。S8）。
4. **試合の準備は古いエンジンの順を写す**（S2）。
   - 統率者のオブジェクトを、席の順、リストの順に、デッキより先に作り、統率領域に置く（CR 903.6）。コントローラーはオーナー。乱数は使わない。
   - そのあと各席のデッキを切り、オブジェクトを作る。だから統率者があってもライブラリーの順は変わらず、オブジェクトの ID だけがずれる。
   - 1席に3体以上は `SetupError::TooManyCommanders`。デッキのカードと同じく、プールにないものは `UnknownDef`。統率者の適格性、パートナーの組、固有色の合法性は確かめない（古いエンジンと同じ。デッキの検査の仕事）。
5. **統率領域から唱える**（S3）。
   - 優先権の行動に、手札のカードの後、統率領域の順で、自分がオーナーの統率者を足す（唱えられるときだけ）。表示は `Cast <name>`。
   - 税は、統率領域にある間は 2 × 唱えた回数。唱え始めるとき（移動の前）に読み、スタックの呪文ごとに決めて覚え、唱えた回数を 1 増やす。打ち消されても戻さない。
   - 税は `spell_shape` で、コストの増加の後、軽減の前に、不特定マナとして足す。代替コストでもただでも足す（CR 903.8、601.2f）。能力には足さない。
   - 統率領域以外から唱えた統率者は、税を払わず、回数も数えない。
6. **CR 903.9a：墓地か追放に置かれた統率者の申し出**（S4）。
   - 状態起因処理の回の始めに、`since_sba` のうち今も墓地か追放にあるものを申し出の列にする。レジェンド・ルールの選択の後に、1つずつ、移動の順に、オーナーに聞く。
   - 全部に答えたら、受けたものを統率領域に移してから、ほかの状態起因処理を行う。何かをしたら、もう一度回す。
   - 断られた統率者には、もう聞かない（`since_sba` は使い切った）。
   - **古いエンジンとの違い**：オーナーが投了して申し出の対象が消えたとき、古いエンジンはその回の残りの申し出をすべて落とす（S4 の 7）。mettle-core は消えたものだけを飛ばし、残りを聞き続ける（CR 903.9a の「そのオーナーは〜してよい」）。照合で見えたら KD にする（決めたことの 13）。
   - 申し出が残っている間は、クリンナップ・ステップをもう一度行う（CR 514.3a。`sba_pending` に入れる）。
7. **CR 903.9b と `Frame::Place`、引くこと**（S5）。Q47 の再開できる移動の、最初の問い。
   - 統率者がオーナーの手札かライブラリーに置かれるとき（すでにそこにあるなら除く）、移動の前にオーナーに聞く。答えは移動のときに使い切る。
   - 効果の移動：新しい段 `Frame::Place { ids, to, who }` が、`ids` の順に、答えのない統率者ごとに聞く。全部の答えがそろってから、1つずつ置く。
     - 古いエンジンの `place_or_defer` と同じく、聞くことがあるときだけ段を積む（1枚を選ぶ、探す、Tainted Pact など）。
     - 段は、後の計画が「出るに際して」の問い（CR 614.12）とオーラの付け先（CR 303.4f）を、統率者の問いの後に足せる形にする。E4f はその2つを入れない。
   - 引くこと：引く1枚がオーナーの統率者で答えがないとき、`Task::Draw` で聞く。
     - 引く置換が当てはまるときは聞かない（引くことが起きない）。
     - 引くステップと効果で引くときに聞く。開始時の手札とマリガンでは聞かない（古いエンジンと同じ）。
   - 答えは、優先権を出すたびに消す。
   - 統率領域へ移るときも、移動の流れの置換は古いエンジンの順にする（統率者の行き先 → 「代わりに追放」 → フラッシュバック）。CR 616.1 の順の選択はない（決めたことの 13 で Q55 に書く）。
   - 手札からライブラリーの一番上に置く、古いエンジンの直の移動（effects.rs:824、950）は聞かない。E4f のカードはそれを使わない（Sylvan Library は E4f のどのデッキにもない）。Q55 に書く。
8. **統率者ダメージ**（S6）。
   - 統率者の試合で、プレイヤーへの戦闘ダメージを与えたとき、与えたオブジェクトが表の統率者なら、その統率者の、そのプレイヤーの席の値に足す（`Damage` の出来事の前）。
   - 防がれたダメージは数えない。「ライフが変わらない」は数えるのを止めない。
   - トークンとコピーは表にないので数えない。値はカードについて領域を移っても続き、統率者がゲームを去っても残る。
   - 状態起因処理で、704.5a〜c の後に、21 以上の値を持つ席（統率者の順、席の順、重なりなし）を負けにする。理由は `LossReason::CommanderDamage`（CR 704.6c）。
   - パートナーの2体は別に数え、足し合わせない（CR 702.124d）。
9. **固有色と固有色のマナ**（S7）。
   - `CardInput` に `color_identity: Colors` を足す。
     - 実在のカード：DB の記録の固有色（`rec.color_identity`。古いエンジンの `Characteristics::from_record` と同じ）。
     - 合成のカード：無色。
   - `CardDef::color_identity()` は、入力の固有色、面の色、マナ・コストの色の和にする（古いエンジンの `CardDef::color_identity`）。
   - プレイヤーの固有色 `Game::commander_identity(p)` は、p がオーナーの統率者すべての `color_identity()` の和。統率者がいなければ `None`（CR 903.4f、702.124c）。
   - `add_mana: commander_identity` は、固有色の各色を WUBRG の順に1つずつの袋にする。
     - 0 なら何も加えない。1 なら聞かずに加える。2 以上なら `ChooseMana`（CR 106.4）で聞く。
     - 優先権での起動は、固有色によらず出す。表示は、袋がちょうど1つなら `Tap <name> for {X}`、そうでなければ `Tap <name> for mana`。
     - 支払いの計画の袋の並びは、古いエンジンの `mana_ability_bags` と同じく、並べて重なりを除く（S7）。
10. **「統率者をコントロールしている」とパートナー**（S8）。
    - `control_commander`：表のどれかの統率者の今のオブジェクトが戦場にあり、そのプレイヤーがコントロールしている。誰の統率者でもよい（CR 903.3d）。
    - **古いエンジンとの違い**：古いエンジンは、フェイズ・アウトした統率者もコントロールしているとみなす（S8 の 1）。mettle-core は `Game::on_battlefield` で判定し、フェイズ・アウトしたものを除く（CR 702.26b）。照合で見えたら KD にする（決めたことの 13）。
    - パートナーは、試合の中では何もしない（CR 702.124a）。`lower` は受け付けるだけにする。「〜と組むパートナー」（`PartnerWith`）は拒否のまま（古いエンジンも未対応）。
11. **ショックランド**（S9）。
    - 土地自身の「代わりに」（`would_enter: this` の置換で、効果がタップ状態で出ることやカウンターを置いて出ることでないもの）を受け付ける。条件付きの「代わりに」は拒否のまま。
    - 土地としてプレイしたとき：E4c の「代わりに」の道が `Replaced` を記録し、効果を task に積む。そのあと `LandPlayed` を**移動の前の ID で**記録する（古いエンジンの順。S9 の 1）。
    - 効果が戦場に出したとき：外の効果がすべて終わった後で、積んだ task が動く（E4c で写した順。後に置き換えたものから先に聞く）。
    - `battlefield_tapped` の行き先 `Dest::BattlefieldTapped` を足す。置く移動の要求に「タップ状態で」を載せ、`enter_tapped` が読む。
    - **古いエンジンとの違い**：外の効果が「タップ状態で」戦場に出したショックランドは、古いエンジンでは「代わりに」の中の移動がそれを忘れ、2点払うとアンタップ状態で出る（S9 の 3）。
      - mettle-core は、置換を積むときに外の要求の「タップ状態で」を効果の文脈に載せ、「代わりに」の中の戦場への移動に当てる（CR 614.1c、616.1f）。
      - E4f で受け付けるカードには、ショックランドをタップ状態で戦場に出すものがない（Thrasios は E4h）。だから照合では見えない。Q55 に、E4h で KD になる見込みとともに書く。
12. **実在のカードの照合の組**（Task 8、9）。
    - 材料：手元の DB、`cards/defs` の全部のファイル、4つの検証済みのデッキ。
    - デッキの文書は mettle-parity の中の読み手で読む。次の4つだけを扱い、ほかの行は誤りにする：`//` で始まる注釈、空行、`Commander` と `Deck` の見出し、`<数> <名前>` の行。
    - カードごとに、次の両方を満たすものを「受け付ける」とする。
      - 古いエンジン：`CardDef::from_record_ir`（カードのファイルがないものは `CardDef::from_record`）が通り、`try_add` が通る。
      - mettle-core：`mettle_library::from_record` の入力1つで `CardPool::from_inputs` が通る。
    - 受け付けないカードは、そのデッキの統率者の固有色（デッキの `Commander` の節のカードの固有色の和）の基本土地に替える。
      - 色を WUBRG の順に回して選ぶ。そのデッキで k 番目に替えるカードは、色の数を n として k mod n 番目の色の基本土地にする。
      - 固有色が無色のデッキは誤りにする（4つのデッキにはない）。
    - 受け付けない統率者は外す。席に統率者が残らないこともある（その席は統率者を持たない）。
    - プール：受け付けたカードと使った基本土地を、Oracle ID の順に並べる（設計 §5.9）。両方のエンジンのプールをこの順で作り、`old_ids` は名前で対応を取る（`inputs_of` と同じ）。
    - デッキ：席 s は、組の中の試合 g で、デッキ `(s + g) mod 4` を使う（古いエンジンの `mettle dev fuzz --decks` と同じ回し方）。デッキの中の順は文書の順で、置き換えはその場で行う。
    - 4つのデッキは、どれも統率者を含めて 100 枚で、基本土地を含まない（2026-12-24 の DB で確かめた）。
13. **照合で見えるかもしれない違いと、見えない違い。**
    - KD になりうるもの（ゲートで見えたら Task 10 で KD-25 から足す）：
      - 決めたことの 6：投了で残りの申し出が落ちる。
      - 決めたことの 10：フェイズ・アウトした統率者。
      - 実在のカードの組で、E4e までの合成のカードが届かなかった古いエンジンのずれ。どれが出るかは、ゲートの前には分からない。
    - 見えないもの（Q54 か Q55 に書く）：
      - 申し出と CR 903.9b の問いが、APNAP の順でなく、移動の順と `ids` の順で並ぶ（CR 101.4。Q54 (c) と同じく乗り換えの後の課題）。
      - 統率者ダメージの値は、Angel's Grace の切り詰めの後の値になる（E4i。Angel's Grace とともに確かめる）。
      - 手札からライブラリーへの直の移動が CR 903.9b を聞かない（決めたことの 7）。
      - 統率領域への移動と「代わりに追放」の順が決まっていて、CR 616.1 の選択がない（決めたことの 7）。
      - 外の「タップ状態で」とショックランド（決めたことの 11。E4h で KD になる見込み）。
      - `LandPlayed` が移動の前の ID で記録される（決めたことの 11）。出来事の対応の課題なので Q54 に書く。
    - ゲート（Task 10）で足したもの：
      - **KD-23 を広げた**（CR 702.24a、603.4）：累加アップキープの「戦場にある場合」を古いエンジンは持たない。E4e はフェイズ・アウトしたパーマネントで見たが、E4f の実在のカードのゲートは、戦場を離れたもの（誘発がスタックにある間に破壊された Mystic Remora）でも見た。古いエンジンは払うかを聞き、mettle-core は誘発を取り除く。同じ違いなので番号は足さない。カードの一覧は Test Hoarder と Mystic Remora で、観測した形だけを認める（手札に戻る・追放される形は説明のつかないずれのまま）。再現は Test Opal、Test Hoarder、Test Bolt（`tests/known_e4f.rs`）。
      - **KD-25**（CR 702.26b、903.3d）：フェイズ・アウトしたパーマネントは存在しないものとして扱うので、戦場の唯一の統率者がフェイズ・アウトしたプレイヤーは、統率者をコントロールしていない。古いエンジンは数えて、統率者が要る代替コストを出す（Test Guardianship、Deadly Rollick、Deflecting Swat、Fierce Guardianship）。決めたことの 10 で挙げたもので、合成のゲートで1試合出た。観測した形だけを認める（マナで払える Guardianship は説明のつかないずれのまま）。再現は Test Commander、Test Shelter、Test Guardianship（`tests/known_e4f.rs`）。
14. **状態のハッシュの版は 11。**
    - 統率者の表と、`Frame::Place` と、移動の要求の「タップ状態で」が状態に入る。
    - 固定したハッシュ（`tests/fork.rs` など）は版 11 で書き直す。
    - Q55 の Minor 7 の残り（`ChooseReplacement` の下の `Task::Draw` を固定したハッシュがない）も、ここで足す。

## 古いエンジンの振る舞い（写すもの）

道筋は `crates/kiln-engine/src/` の中。行の番号は目安で、実装の前に読んで確かめる。

- **S1 統率者の表**（commander.rs:22-64、engine.rs:43-77、317-332）
  - `Commander { owner, def, object: Option<ObjectId>, casts: u32, damage: Vec<u32> }`。
  - `CommanderState { commanders, zone, answers, since_sba, offers, accepted, taxed, unasked }`。`unasked` 以外はハッシュに入る。表が空でなければ、状態のハッシュに入る（engine.rs:681-683）。
  - `GameSetup.commanders: Vec<Vec<DefId>>`。1席に3体以上は `TooManyCommanders { seat, count }`。
  - `GameRules::commander()` はライフを 40 にするだけ。
- **S2 準備の順**（engine.rs:333-452）
  1. 乱数の種を決め、最初のプレイヤーを乱数で選ぶ（指定がなければ）。
  2. 統率者を席の順、リストの順に作り、統率領域に置く（タイムスタンプ 0、コントローラーはオーナー）。
  3. 各席のデッキを切り、ライブラリーの順にオブジェクトを作る。
  4. 3人以上なら最初のマリガンはただ（CR 103.5c）。2人なら最初のターンに引かない。
- **S3 統率領域から唱える**（engine.rs:2068-2137、cast.rs:655-687、1185-1326、commander.rs:125-160）
  - 行動の並び：`Pass`、手札のカード、統率領域の順の統率者（`owner == p && can_cast`）、ライブラリーの一番上、墓地、追放、戦場。分割秒の間は唱える行動を出さない。
  - `command_zone_tax(card)` を移動の前に読み、スタックに移し、`commander_cast(spell, tax)` で `casts += 1` と `taxed.push((spell, tax))`。呪文のオブジェクトが動くと `taxed` から外す。
  - `spell_shape` の順：基本のコスト（通常、代替）、脱出の部分、起動の軽減（能力だけ）、strive、キッカー、コストの増加、**税（`Generic(tax)`、呪文だけ）**、軽減、好きな色の書き換え。
- **S4 CR 903.9a**（sba.rs:160-253、commander.rs:259-305、engine.rs:1138-1165、1434-1437、decision.rs:127-130、346-379、view.rs:289-302）
  1. `DecisionKind::CommanderZone { commander, to }`。選択肢はいつも2つ。断る選択肢を持つ判断として扱う。
  2. 表示：0 番は `Leave <name> in graveyard` か `Leave <name> in exile`、1 番は `Put <name> into the command zone`。
  3. 回の始め（`!started`）：レジェンドの組を求め、`begin_commander_offers` が `since_sba` を取り出し、今も墓地か追放にあるものを `offers` にする。
  4. レジェンド・ルールの選択（`704.5j`）を先に聞き、そのあと申し出を1つずつ聞く（CR の文字列 `903.9a`）。
  5. 答え：`offers[0]` を外し、受けたら `accepted` に入れ、`Task::Sba` を積み直す。
  6. 全部に答えたら：受けたものを統率領域に移し（外す、移す）、そのあと `sba_checks` の残り（引けなかったことの印の消去、トークンの消滅、カウンターの組、死亡、レジェンドとオーラ、負け）。何かしたら、もう一度回す。
  7. 投了：`next_commander_offer` は `offers[0]` のオブジェクトがもうなければ `None` を返すので、その回の残りの申し出（ほかのオーナーのものも）を飛ばす。
  8. `sba_pending` は申し出が残っていることも見る（クリンナップをもう一度行う）。
- **S5 CR 903.9b**（commander.rs:175-253、effects.rs:546-552、1016-1046、2720-2760、3206-3223、replacement.rs:145-160、engine.rs:1438-1441、1793-1801、2006）
  - `commander_choice_needed(id, to)`：統率者で、`zone != to` で、`to` がオーナーの手札かライブラリーで、答えがない → オーナー。
  - `Frame::Place { ids, to, who }` が、`ids` の順に聞く。統率者の問いの後に「出るに際して」とオーラの付け先が続く（E4f は入れない）。
  - 表示：0 番は `Put <name> into hand` か `Put <name> into library`、1 番は `Put <name> into the command zone`。CR の文字列 `903.9b`。
  - `commander_destination(id, to)`：答えを使い切る。はいなら統率領域へ。答えがなければ `unasked += 1`（不変条件 9）で、ふつうに移す。
  - 引くこと：引くステップは、プールに置換があるか `draw_question(p)`（一番上が統率者）があるとき `Task::Draw` を通す。効果で引くときも1枚ずつ同じ。`draw_task_step` は、引く置換が当てはまらないときだけ聞く。
  - 答えは優先権の判断のたびに消す（`clear_commander_answers`）。
  - 移動の流れの置換の順：`commander_destination` → `zone_replacement`（「代わりに追放」） → フラッシュバックの追放。
  - 統率領域に移った統率者は、前のコントローラーのまま（手札、ライブラリー、墓地だけがオーナーに戻す）。
- **S6 統率者ダメージ**（engine.rs:2569-2618、commander.rs:311-334、374-381、sba.rs:109-117、engine.rs:1116-1133）
  - `deal_damage` で、プレイヤーへの戦闘ダメージで表が空でないとき、`Event::Damage` の直前に `record_commander_damage(source, p, amount)`。すべてからのプロテクションで防いだ分は先に戻るので数えない。
  - 負け：704.5a〜c の後に `commander_damage_losers()`（統率者の順、席の順、重なりなし、21 以上）。`PlayerLost { player, reason: CommanderDamage }` を記録し、それぞれ去らせる。
  - 公開の読み手：`Game::commanders()`（`Commander` の項目は pub）、`Game::commander_damage(index, p)`、`Game::command_zone()`。
- **S7 固有色のマナ**（card.rs:241-244、495-499、715、786-794、915、1690-1697、commander.rs:112-121、effects.rs:1069-1076、1463-1472、2358-2373、mana.rs:429-441、528-549、619-654、view.rs:199-214、356-364）
  - `CardDef::color_identity = ch.color_identity ∪ ch.colors ∪ マナ・コストの色`。実在：`rec.color_identity`。合成：無色とコストの色。
  - プレイヤーの固有色：そのオーナーの表の統率者の和。いなければ `None`。
  - `dynamic_mana_bags`：固有色の各色を `Colors::iter`（WUBRG）の順に、1つずつの袋。
  - 起動：袋の数によらず出す。表示は袋が1つなら `Tap <name> for {X}`、そうでなければ `Tap <name> for mana`。
  - 効果：0 → 何もしない。1 → 聞かずに加える。2 以上 → `ChooseMana`（CR `106.4`）、表示 `Add {W}` など。
  - 支払いの計画：`mana_ability_bags` は袋を並べて重なりを除く（`[W,U,B,R,G,C]` の辞書順）。袋のない能力は `mana_sources` から外す。
- **S8 「統率者をコントロールしている」、パートナー、ゲームを去ること**（commander.rs:104-110、effects.rs:2351-2352、cast.rs:485-534、890-909、support.rs:58-59、170-171、engine.rs:1180-1196、loops.rs:125-196）
  1. `controls_commander(p)`：表のどれかの今のオブジェクトが `zone == Battlefield && controller == p`（フェイズ・アウトを見ない）。
  2. 代替コスト：候補 `[Normal, Alternative(0), …]` から、条件が偽のものを除き、対象と支払いを確かめる。1つなら黙って選び、2つ以上なら `ChooseCost`（CR `601.2b`）、表示 `Pay the mana cost`、`Pay alternative cost 1`。
  3. `Keyword(Partner)` は何もしない。`PartnerWith` は未対応。
  4. ゲームを去る：そのプレイヤーがオーナーのオブジェクト（統率領域も）を外し、`commander_moved(id, None, zone)` を呼んで消す。表の項目は `object: None` で残り、与えたダメージは数え続ける。
  5. ループの鍵（`loop_hash_by_slot`）は表を入れない。
- **S9 ショックランド**（replacement.rs:230-280、engine.rs:2241-2260、909-1058、effects.rs:515-534、990-994、1147-1163、2720-2820、3968-4028、view.rs:303-305）
  1. 土地としてプレイ：`lands_played += 1`、`replace_entering` が `Replaced { source, def, ability }` を記録し、`Task::Effect` を積む（文脈：発生源はそのカード、コントローラーと誘発したプレイヤーはプレイした人、誘発したオブジェクトはそのカード、`applied` にその能力）。そのあと `LandPlayed { player, object: 古い ID }`。
  2. 効果：`IfDoes`。`PayLife(2)` が払えれば（`life >= 2` で「ライフが変わらない」でない）、`Optional { source: 古い ID, kind: IfDoes }` を CR `608.2d` で聞く。表示は 0 番 `No`、1 番 `Yes`。払えなければ聞かずに「しない」側。
  3. はい：`LifeLost { amount: 2 }` の後、戦場へ。いいえ：`battlefield_tapped` へ。タップ状態はオブジェクトを作るときに決まり、`ZoneChange` の前（`Tapped` の出来事はない）。外の効果の `battlefield_tapped` は、`place` が置換で戻るので忘れられる。
  4. 効果が戦場に出したとき（探す、移す）：`place` が置換を積んで戻り、外の効果が最後まで動いた後（探すなら切り直しの後）、`FinishSpell` か `FinishAbility` の前に動く。1つの効果が複数を置き換えたら、後のものから先に聞く。
  5. ほかの「タップ状態で出る」（Frost Orb の形）は「代わりに」の中の移動で OR される。

## ファイルの構成

- `crates/mettle-core/src/`
  - `state/commander.rs`：統率者の表（Task 1）
  - `state/mod.rs`、`options.rs`、`procs/setup.rs`、`decision.rs`、`label.rs`、`view.rs`、`invariants.rs`、`hash.rs`：表の置き場所、準備、判断の形と表示、版 11（Task 1）
  - `card/input.rs`、`card/mod.rs`、`card/pool.rs`：固有色（Task 1）
  - `card/lower.rs`、`card/lower_effect.rs`、`card/lower_static.rs`、`card/effect.rs`：パートナー、条件、固有色のマナ、土地の「代わりに」、`Dest::BattlefieldTapped`（Task 2）
  - `procs/priority.rs`、`procs/cast.rs`、`procs/costs.rs`、`procs/mana.rs`、`procs/effect/` のマナ：統率領域から唱えることと税、固有色のマナ、「統率者をコントロールしている」（Task 3）
  - `procs/sba.rs`、`procs/zone_move.rs`、`procs/effect/mod.rs`（`Frame::Place`）、`procs/effect/pick.rs`、`procs/effect/library.rs`、`procs/replace.rs`、`procs/turn.rs`、`procs/effect/hands.rs`、`procs/priority.rs`：CR 903.9a と 903.9b（Task 4）
  - `procs/damage.rs`、`procs/sba.rs`、`procs/ending.rs`：統率者ダメージ（Task 5）
  - `procs/replace.rs`、`procs/priority.rs`、`procs/zone_move.rs`、`procs/effect/pick.rs`：ショックランド（Task 6）
  - `testing.rs`：統率者の試合とショックランドの形のカードのヘルパー（Task 1、6）
- `crates/mettle-library/src/lib.rs`：固有色（Task 1）
- `crates/mettle-parity/`
  - `src/cards.rs`、`src/decks.rs`、`src/run.rs`、`src/snapshot.rs`、`src/report.rs`：合成の組の材料、統率者の試合、要約（Task 7）
  - `Cargo.toml`、`src/real.rs`（新）：実在のカードの組の材料（Task 8）
  - `src/suite.rs`、`tests/suite.rs`、`tests/real.rs`（新）：組（Task 9）
  - `src/known.rs`、`tests/known_e4f.rs`（新）：ゲートで足す KD（Task 10）
- `crates/mettle-mtg/src/main.rs`：`--suite e4f`、`e4f-smoke`、`e4f-real`、`e4f-real-smoke`（Task 9）

## E4f で入れないもの

- 決めたことの 1 の E4g、E4h、E4i の仕組み。
- `Frame::Place` の「出るに際して」の問い（CR 614.12）と、効果で出るオーラの付け先（CR 303.4f）。段の形だけを、それらが入る形にする。
- 統率者の適格性、パートナーの組、固有色の合法性の検査（デッキの検査の仕事。古いエンジンも試合の中では確かめない）。
- 統率領域にあるカードに働く効果（古いエンジンも、統率領域のオブジェクトの集合を空にする。S8）。
- E5 へ移すもの（決めたことの 1）。

---

### Task 1: 統率者の表、試合の準備、固有色、ハッシュの版 11

**Files:**
- Modify: `crates/mettle-core/src/state/commander.rs`、`state/mod.rs`（部品、`differing_parts`）、`options.rs`、`procs/setup.rs`、`decision.rs`、`label.rs`、`view.rs`、`invariants.rs`、`hash.rs`、`card/input.rs`、`card/mod.rs`、`card/pool.rs`、`testing.rs`
- Modify: `crates/mettle-library/src/lib.rs`
- Modify（コンパイルが通る最小限）：`crates/mettle-parity/src/cards.rs`、`src/run.rs`（E4e の裁定 R-p2 と同じ）
- Test: 各ファイルの `mod tests`、`crates/mettle-core/tests/fork.rs`

**Interfaces:**
- Consumes: E4e のすべて
- Produces:

```rust
// options.rs
pub struct GameSetup { /* ... */ pub commanders: Vec<Vec<DefId>> }     // one list per seat; empty outside Commander (S1)
pub enum SetupError { /* ... */ TooManyCommanders { seat: usize, count: usize } }   // more than 2 (S1)
// card/input.rs
pub struct CardInput { /* ... */ pub color_identity: Colors }           // decided 9
// card/mod.rs
impl CardDef { pub fn color_identity(&self) -> Colors; }                // input ∪ face colors ∪ cost colors (S7)
// state/commander.rs
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Commander { owner: PlayerId, def: DefId, object: Option<ObjectId>, casts: u32, damage: Vec<u32> }
impl Commander {
    pub fn owner(&self) -> PlayerId;
    pub fn def(&self) -> DefId;
    pub fn object(&self) -> Option<ObjectId>;
    pub fn casts(&self) -> u32;
    pub fn damage_to(&self, p: PlayerId) -> u32;
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Commanders { /* commanders, answers, since_sba, offers, accepted, taxed (S1) */ }
impl Commanders {
    pub fn list(&self) -> &[Commander];
    pub fn is_commander(&self, id: ObjectId) -> bool;
    pub(crate) fn is_empty(&self) -> bool;
    pub(crate) fn add(&mut self, owner: PlayerId, def: DefId, object: ObjectId, seats: usize);
    pub(crate) fn index_of(&self, id: ObjectId) -> Option<usize>;
    pub(crate) fn moved(&mut self, old: ObjectId, new: Option<ObjectId>, to: ZoneId);   // S4 commander_moved
    pub(crate) fn owned(&self, p: PlayerId) -> usize;                                   // invariants
}
// state/mod.rs
impl GameState {
    pub fn commanders(&self) -> &Commanders;
    pub(crate) fn commanders_mut(&mut self) -> &mut Commanders;
}
// decision.rs
DecisionKind::CommanderZone { commander: ObjectId, to: ZoneId }          // tag "CommanderZone" (S4, S5)
// game.rs
impl Game { pub fn commander_identity(&self, p: PlayerId) -> Option<Colors>; }   // decided 9
// hash.rs
pub const STATE_HASH_VERSION: u32 = 11;
```

- [ ] **Step 1: 落ちるテストを書く**

`procs/setup.rs` の `mod tests`：
- `setup_puts_commanders_in_the_command_zone_first`
  - 3人。P1 に Test Commander、P3 に Test Partner Red と Test Partner Blue。P2 は統率者なし。
  - 統率領域の並びは `[P1 の Test Commander, P3 の Red, P3 の Blue]` で、ID は 0、1、2。コントローラーはオーナー。
  - 各席のライブラリーのカードの並び（DefId）は、同じ種で統率者のない試合と同じ（統率者は乱数を使わない。S2）。
  - `commanders().list()` の3体の `casts()` は 0、`damage_to(p)` はどの席も 0。
- `more_than_two_commanders_is_refused`：席 1 に3体 → `SetupError::TooManyCommanders { seat: 1, count: 3 }`。
- `an_unknown_commander_is_refused`：プールにない DefId → `SetupError::UnknownDef { seat, def }`。

`card/mod.rs` の `mod tests`：
- `color_identity_joins_the_input_the_colors_and_the_cost`
  - Test Partner Red（合成、入力は無色）→ `Colors::RED`。
  - 入力の固有色が青で、面の色が無色、コスト `{1}{G}` の作り物のカード → 青と緑。

`game.rs`（または `procs/` の統率者のテスト）：
- `commander_identity_joins_a_players_commanders`：P3（Red と Blue）は赤と青、P1（Test Commander）は緑、P2 は `None`。

`label.rs` の `mod tests`：
- `commander_zone_labels_copy_the_old_texts`：S4 と S5 の4つの組（`graveyard`、`exile`、`hand`、`library`）の表示が、古いエンジンの文字列と同じ。

`invariants.rs`：
- 枚数の保存が、デッキの枚数に統率者の数を足したものになる（古いエンジンの `commanders_owned`）。統率者のある試合で、不変条件が通るテスト `conservation_counts_commanders`。

`tests/fork.rs`：
- 版 11 の固定したハッシュ。統率者のある試合を1つ固定する（`a_commander_game_is_pinned`）。
- `a_draw_task_under_a_choose_replacement_is_pinned`（Q55 の Minor 7 の残り。決めたことの 14）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core setup commander color_identity fork`
Expected: FAIL（`commanders` がない、`TooManyCommanders` がない）

- [ ] **Step 3: 実装する**

- `Commanders` の項目と関数（S1）。`differing_parts` に足す。表は状態のハッシュに入れ、ループの鍵には入れない（決めたことの 3）。
- 準備（決めたことの 4）：統率者を先に作る。ライブラリーを作る所は変えない。
- `CardInput.color_identity`：`mettle_library::from_record` は `rec.color_identity`、`from_synthetic` は無色。mettle-core の中の `CardInput` の作り手（`testing.rs` など）も直す。
- `CardDef::color_identity()` は `lower` で求めて持つ。
- `CommanderZone` の判断の形と表示（S4、S5）。ビューの `pending` の表示に通す。
- 版 11。固定したハッシュを書き直す（E4e の裁定 R-2b、R-5b と同じく、後の課題が同じ版で書き直してよい）。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core && cargo test -p mettle-library && cargo test -p mettle-parity`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core crates/mettle-library crates/mettle-parity
git commit -m "mettle-core: the commander table, commanders set up in the command zone, color identity, and state hash version 11 (CR 903.6, 903.4)"
```

---

### Task 2: 定義と変換

**Files:**
- Modify: `crates/mettle-core/src/card/lower.rs`、`card/lower_effect.rs`、`card/lower_static.rs`、`card/effect.rs`、`card/mod.rs`
- Test: 同じファイルの `mod tests`、`crates/mettle-core/tests/cards.rs`

**Interfaces:**
- Consumes: Task 1 の `CardDef::color_identity`
- Produces:

```rust
// card/effect.rs
pub(crate) enum Dest { Hand, Battlefield, BattlefieldTapped, Graveyard, Exile, LibraryTop, LibraryBottom }  // decided 11
pub(crate) enum Cond { /* ... */ ControlCommander }                    // CR 903.3d (decided 10)
pub(crate) enum ManaSpec { /* ... */ CommanderIdentity }               // dynamic (decided 9)
// card/mod.rs: an own "instead" on a land is an EnterInstead like any other (decided 11)
// testing.rs
pub fn shockland(name: &str, color: ManaColor) -> CardInput;           // a made-up land with the shockland IR (decided 11); Task 6 uses it too
```

- [ ] **Step 1: 落ちるテストを書く**

`tests/cards.rs`：
- `the_commander_cards_lower`：決めたことの 2 の6枚が `CardPool::from_inputs` を通る。Test Tower の能力は固有色のマナ、Test Guardianship の代替コストの条件は `ControlCommander`。
- `partner_is_accepted_and_partner_with_is_refused`：今の `tests/cards.rs:119-131` のテストを書き換える。`partner` は通り、`partner with` は `(plan E4)` で拒否する。
- `a_land_with_its_own_instead_lowers`：`testing.rs` の `shockland("Test Shockland", ..)`（`cards/defs/blood-crypt.yaml` と同じ IR で、名前と色は作り物）が通る。
- `a_conditional_instead_is_still_refused`：条件付きの「代わりに」は今の理由で拒否のまま。
- `battlefield_tapped_lowers`：`move: { to: battlefield_tapped }` が `Dest::BattlefieldTapped` になる。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core --test cards`
Expected: FAIL

- [ ] **Step 3: 実装する**

- `lower.rs`：`Keyword::Partner` を受け付け、何も作らない。
- `lower_effect.rs`：`Condition::ControlCommander`、`ManaSpec::CommanderIdentity`（固有色のマナは動的。袋は Task 3 が求める）、`Destination::BattlefieldTapped`。
- `lower_static.rs:452`：土地自身の無条件の「代わりに」を受け付ける。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: lowering of partner, control of a commander, mana of the commander's identity, a land's own instead and onto the battlefield tapped"
```

---

### Task 3: 統率領域から唱えること、統率者の税、固有色のマナ、「統率者をコントロールしている」

**Files:**
- Modify: `crates/mettle-core/src/procs/priority.rs`（`priority_actions`）、`procs/cast.rs`、`procs/costs.rs`（`spell_shape`）、`procs/mana.rs`、`procs/effect/` のマナ、`state/commander.rs`、`label.rs`
- Test: 同じファイルの `mod tests`、`crates/mettle-core/tests/commander.rs`（新）

**Interfaces:**
- Consumes: Task 1、Task 2
- Produces:

```rust
// state/commander.rs
impl Commanders {
    pub(crate) fn command_zone_tax(&self, card: ObjectId) -> Option<u32>;   // 2 × casts in the command zone (S3)
    pub(crate) fn tax(&self, spell: ObjectId) -> u32;                       // the fixed tax of a spell on the stack, else 0
    pub(crate) fn cast(&mut self, spell: ObjectId, tax: u32);               // casts += 1, remembers the tax
}
// procs: Game::controls_commander(p) -> bool (decided 10, on_battlefield)
```

- [ ] **Step 1: 落ちるテストを書く**

`tests/commander.rs`（古いエンジンのシナリオ `tests/scenarios/commander-*.yaml` の期待を写す。S9 の表）：
- `a_commander_is_cast_from_the_command_zone`
  - 森4つ。優先権に `Cast Test Commander` が、手札のカードの後に出る。
  - 唱えて解決すると戦場に出る。`casts()` は 1。
- `the_tax_is_two_for_each_earlier_cast`
  - `casts` が 1 の Test Commander。土地3つでは `Cast Test Commander` が出ない。土地4つでは出て、総コストは `{1}{G}` と `{2}`。
- `a_countered_commander_still_counts_its_cast`：統率領域から唱えた Test Commander が打ち消されて墓地に置かれた時点で、`casts()` は 1 のまま（唱えた時点で数える。S3）。申し出（Task 4）はこのテストでは扱わない。
- `a_commander_from_hand_pays_no_tax`：手札にある統率者を唱えても `casts()` は増えず、税はない。
- `the_tower_adds_one_of_the_identity_colors`
  - P1 の統率者が Red と Blue。Test Tower の表示は `Tap Test Tower for mana`。起動すると `ChooseMana`（CR `106.4`）、選択肢は `Add {U}`、`Add {R}` の順（WUBRG）。
  - Test Commander だけの P2 の Tower は `Tap Test Tower for {G}` で、聞かずに {G} を加える。
- `a_tower_without_a_commander_adds_nothing`（Review Focus）
- `guardianship_is_free_while_you_control_a_commander`：Test Commander が戦場にある P1 は、土地なしで Test Guardianship を唱えられ、`ChooseCost` は出ない（選択肢が1つ）。Test Flare を打ち消す。
- `guardianship_needs_the_commander_on_the_battlefield`：統率者が統率領域にあるだけなら `Cast Test Guardianship` は出ない（土地なし）。
- `control_of_an_opponents_commander_counts`：P2 の統率者を P1 がコントロールしているなら、P1 の Guardianship はただ（CR 903.3d）。
- `a_phased_out_commander_is_not_controlled`：Test Shelter で P1 の統率者がフェイズ・アウトしている間は、Guardianship はただにならない（決めたことの 10、CR 702.26b）。

`procs/costs.rs` の `mod tests`：
- `the_tax_follows_the_kicker`：`testing.rs` で作ったキッカーを持つ伝説のクリーチャーを統率者にし、`casts` を 1 にして、キッカーを払って唱える。`spell_shape` の不特定マナの部品が、キッカーの後に税の `{2}` を持つ（S3）。mettle-core にはコストの増加と軽減がまだない（E4i）ので、その2つとの順は、それらを入れる計画が確かめる。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core --test commander`
Expected: FAIL

- [ ] **Step 3: 実装する**

- `priority_actions`：手札の後に、統率領域の順で、オーナーが p の統率者を `cast_refusals` が通すときに足す（決めたことの 5）。`cast_refusals` は、統率領域にある自分の統率者を、唱えられる領域として扱う。
- 唱え始めるとき：移動の前に `command_zone_tax` を読み、スタックに移してから `cast(spell, tax)`。呪文のオブジェクトが動いたら、`Commanders::moved` が `taxed` から外す。
- `spell_shape`：増加の後、軽減の前に `Generic(tax)`。呪文だけ。
- 固有色のマナ（決めたことの 9、S7）。
- `Cond::ControlCommander`：`controls_commander(ctx.controller)`。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: casting a commander from the command zone with its tax, mana of the commander's identity, and control of a commander (CR 903.8, 903.4, 903.3d)"
```

---

### Task 4: CR 903.9a と 903.9b、`Frame::Place`、引くこと

**Files:**
- Modify: `crates/mettle-core/src/procs/sba.rs`、`procs/zone_move.rs`、`procs/effect/mod.rs`（`Frame::Place`）、`procs/effect/pick.rs`（`place`、`place_as`）、`procs/effect/library.rs`、`procs/effect/objects.rs`（`move_set`）、`procs/replace.rs`（`draw_task_step`）、`procs/turn.rs`、`procs/effect/hands.rs`、`procs/priority.rs`、`procs/ending.rs`、`state/commander.rs`
- Test: 同じファイルの `mod tests`、`crates/mettle-core/tests/commander.rs`

**Interfaces:**
- Consumes: Task 1〜3
- Produces:

```rust
// state/commander.rs
impl Commanders {
    pub(crate) fn choice_needed(&self, id: ObjectId, zone: ZoneId, to: ZoneId, owner: PlayerId) -> bool; // S5
    pub(crate) fn answer(&mut self, id: ObjectId, command_zone: bool);
    pub(crate) fn take_answer(&mut self, id: ObjectId) -> Option<bool>;
    pub(crate) fn clear_answers(&mut self);
    pub(crate) fn begin_offers(&mut self, still_there: impl Fn(ObjectId) -> bool);  // S4 3
    pub(crate) fn next_offer(&self) -> Option<ObjectId>;
    pub(crate) fn skip_gone_offers(&mut self, exists: impl Fn(ObjectId) -> bool);  // decided 6
    pub(crate) fn offer_answer(&mut self, yes: bool);
    pub(crate) fn take_accepted(&mut self) -> Vec<ObjectId>;
    pub(crate) fn offer_pending(&self, in_gy_or_exile: impl Fn(ObjectId) -> bool) -> bool;
}
// procs/effect/mod.rs
Frame::Place { ids: SmallVec<[ObjectId; 2]>, to: Dest, who: PlayerId }   // asks CR 903.9b in ids order, then places (decided 7)
```

- [ ] **Step 1: 落ちるテストを書く**

`tests/commander.rs`：
- `a_dead_commander_is_offered_to_its_owner`：Test Reckoning の後、`CommanderZone`（CR `903.9a`）。選択肢は `Leave Test Commander in graveyard`、`Put Test Commander into the command zone`。1 番なら統率領域へ。
- `a_declined_commander_stays_and_is_not_asked_again`：0 番なら墓地に残り、次の判断は優先権で、あとの状態起因処理でも聞かない。
- `simultaneous_deaths_offer_in_move_order_and_once`（Review Focus）
- `a_concession_does_not_drop_another_owners_offer`（Review Focus。決めたことの 6）
- `the_legend_rule_is_asked_before_the_offers`：同じ名前の伝説が2つと、死んだ統率者があるとき、`LegendRule` が先。
- `an_offer_left_repeats_the_cleanup`：クリンナップ・ステップで統率者が墓地に置かれたら、申し出のためにもう一度クリンナップを行う（CR 514.3a）。
- `a_bounced_commander_is_asked_before_it_moves`：Test Tuck で P1 の Test Commander を対象にする。解決で `CommanderZone`（CR `903.9b`）、選択肢は `Put Test Commander into library`、`Put Test Commander into the command zone`。聞いている間、統率者は戦場にある。
- `a_tucked_commander_is_asked_again_when_drawn`（Review Focus）
- `a_replaced_draw_asks_nothing`：引く置換（Test Thief など、E4c のカード）が当てはまる引くことでは聞かない。
- `opening_hands_never_ask`：開始時の手札とマリガンで統率者を引いても聞かない（ライブラリーに統率者を置いた試合の準備をテストのヘルパーで作る）。
- `answers_are_cleared_at_priority`：答えた後、移動の前に優先権が来る形はないので、表の答えが優先権を出すときに空であることを直に確かめる。
- `a_commander_put_into_the_command_zone_keeps_its_controller`：P1 がコントロールする P2 の統率者が統率領域に移ると、コントローラーは P1 のまま（S5。表示とビューだけに響く）。

`procs/effect/mod.rs` の `mod tests`：
- `place_asks_each_commander_before_anything_moves`：2体の統率者を1つの効果が手札に戻すとき、`ids` の順に2回聞いてから、どちらも動く。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core --test commander`
Expected: FAIL

- [ ] **Step 3: 実装する**

- 状態起因処理（決めたことの 6、S4）：回の始めに `begin_offers`。レジェンド・ルールの後に申し出。答えで `Task::Sba` を積み直す。全部に答えたら受けたものを移し、残りの検査。消えた申し出は飛ばし、残りは聞く。
- 移動の流れ（決めたことの 7、S5）：`move_object_with` の始めに統率者の行き先（答えを使い切る）。移動ごとに `Commanders::moved`（統率領域への移動も含む）。墓地か追放に移ったら `since_sba` に入れる。
- `Frame::Place`：`place_as` と、複数を置く所（`library.rs` の探す結果、`move_set`）が、聞くことがあるときだけ段を積む。
- 引くこと：`Task::Draw` を、引く置換があるときに加えて、一番上の統率者に答えがないときにも使う（引くステップと効果の引くこと）。`draw_task_step` は、置換が当てはまらないときだけ聞く。
- 優先権を出すたびに `clear_answers`。
- 投了：ゲームを去るプレイヤーの統率者は `Commanders::moved(id, None, ..)`。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: a commander may go to the command zone from a graveyard or exile and instead of a hand or library, asked in a resumable place frame and before a draw (CR 903.9a, 903.9b)"
```

---

### Task 5: 統率者ダメージ

**Files:**
- Modify: `crates/mettle-core/src/procs/damage.rs`、`procs/sba.rs`、`state/commander.rs`
- Test: 同じファイルの `mod tests`、`crates/mettle-core/tests/commander.rs`

**Interfaces:**
- Consumes: Task 1、Task 4
- Produces:

```rust
// state/commander.rs
impl Commanders {
    pub(crate) fn record_damage(&mut self, source: ObjectId, p: PlayerId, amount: u32);  // S6
    pub(crate) fn damage_losers(&self) -> Vec<PlayerId>;                                 // 21 or more, commander then seat order, no repeats
}
```

- [ ] **Step 1: 落ちるテストを書く**

`tests/commander.rs`：
- `twenty_one_from_one_commander_loses`：Test Titan が P2（ライフ 40）を攻撃し、ブロックされない。P2 のライフは 19、`damage_to(P2)` は 21、P2 は `LossReason::CommanderDamage` で負け、P2 の戦場は空になる（古いエンジンのシナリオ `commander-damage`）。
- `partner_damage_is_counted_apart`：Test Partner Red（11）と Blue（10）が P2 を攻撃。P2 は 19 で、試合は続く（`commander-damage-partners`）。
- `prevented_damage_is_not_counted`：P2 がすべてからのプロテクションを持つ（Test Shelter）と、値は増えない。
- `damage_follows_the_commander_across_zones`：10 を与えた Test Partner Red が死んで統率領域に戻り、また唱えられて 11 を与えると、値は 21 で P2 は負ける。
- `a_token_copy_of_a_commander_deals_no_commander_damage`：Test Reflection（E4d）で作った Test Titan のトークンのコピーのダメージは数えない。
- `a_player_who_left_keeps_the_damage_their_commander_dealt`：P1 が投了した後も、P1 の統率者が P2 に与えた値は残り、数え続ける。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core --test commander`
Expected: FAIL

- [ ] **Step 3: 実装する**

- `deal_damage`：統率者の試合で、プレイヤーへの戦闘ダメージのとき、`Event::Damage` の前に `record_damage`。防いだ分は数えない（決めたことの 8、S6）。
- 状態起因処理：704.5a〜c の後に `damage_losers`。負けられる、ゲームに残っている、まだ負けにしていないプレイヤーだけ。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: commander damage, counted per commander and lost at 21 as a state-based action (CR 903.10a, 704.6c, 702.124d)"
```

---

### Task 6: ショックランド

**Files:**
- Modify: `crates/mettle-core/src/procs/priority.rs`（土地のプレイ）、`procs/replace.rs`（`replace_entering`）、`procs/zone_move.rs`（`MoveRequest` の「タップ状態で」）、`procs/effect/pick.rs`（`place_as` の行き先）、`procs/effect/mod.rs`（文脈の「タップ状態で」）、`testing.rs`
- Test: 同じファイルの `mod tests`、`crates/mettle-core/tests/replacement.rs`（既存のファイルに足す）

**Interfaces:**
- Consumes: Task 2 の `Dest::BattlefieldTapped`
- Produces:

```rust
// procs/zone_move.rs
impl MoveRequest { pub(crate) fn tapped(self) -> MoveRequest; }        // enters tapped (decided 11)
// procs/effect/mod.rs: EffectCtx carries enters_tapped: bool for an own "instead" pushed by a tapped move
// testing.rs: Task 2's shockland(name, color)
```

- [ ] **Step 1: 落ちるテストを書く**

`tests/replacement.rs`：
- `a_played_shock_asks_to_pay_two_life`
  - 出来事の順：`Replaced`、`LandPlayed { object: 古い ID }`、判断 `Optional { kind: IfDoes }`（CR `608.2d`、表示 `No`、`Yes`）。
  - `Yes`：`LifeLost { amount: 2 }`、`ZoneChange`。アンタップ状態で出る。ライフ 18。
  - `No`：`ZoneChange` だけ。タップ状態で出て、`Tapped` の出来事はない。
  - どちらでも、そのターンにプレイした土地の数は 1。
- `a_shock_without_life_to_pay_enters_tapped`（Review Focus）
- `a_shock_put_by_an_effect_is_asked_after_the_effect`：テスト用の「ライブラリーから土地を2枚探して戦場に出す」効果で、ショックランドの形のカードを2枚出す。外の効果（切り直しを含む）が終わってから、後に置き換えたほうから先に聞く（S9 の 4）。
- `an_outer_tapped_move_keeps_the_shock_tapped`：テスト用の「タップ状態で戦場に出す」効果でショックランドの形のカードを出し、2点払う。タップ状態で出る（決めたことの 11。古いエンジンはアンタップ状態）。
- `battlefield_tapped_puts_a_land_in_tapped`：ふつうの土地を `battlefield_tapped` で出すと、タップ状態で出る（`Tapped` の出来事はない）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-core --test replacement`
Expected: FAIL

- [ ] **Step 3: 実装する**

- 土地のプレイ（決めたことの 11、S9 の 1）：`move_object_with` が `Replaced` を返したら、`LandPlayed` を古い ID で記録する。プレイした土地の数は、置き換えでも 1 増やす（古いエンジンの順）。
- `MoveRequest::tapped`：`enter_tapped` が、要求の「タップ状態で」も読む。
- `replace_entering`：要求が「タップ状態で」なら、積む効果の文脈に載せる。「代わりに」の効果の中の戦場への移動は、それを読む。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-core`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-core
git commit -m "mettle-core: a land's own instead as it is played or put onto the battlefield, and onto the battlefield tapped (CR 614.1c, 614.12, 119.4)"
```

---

### Task 7: 照合の道具（合成）：E4f のカード、統率者の試合、要約

**Files:**
- Modify: `crates/mettle-parity/src/cards.rs`（`E4F_CARDS`、`card_sets_e4f`）、`src/decks.rs`（`e4f_deck`、`e4f_commanders`）、`src/run.rs`（`DeckKind::E4f`、`GameSpec`、`lockstep` の統率者、`GameReport` の数）、`src/snapshot.rs`（統率領域、統率者の表、`CommanderZone` の中身）、`src/report.rs`
- Test: 同じファイルの `mod tests`、`tests/lockstep.rs`

**Interfaces:**
- Consumes: Task 1〜6
- Produces:

```rust
// crates/mettle-parity/src/cards.rs
pub const E4F_CARDS: [&str; 142];                     // E4E_CARDS then the six commander cards (decided 2)
pub fn card_sets_e4f() -> Result<CardSets, String>;
// crates/mettle-parity/src/decks.rs
pub const E4F_LANDS: [u32; 12];                       // E4D_LANDS and Test Tower (140)
pub fn e4f_deck(game_seed: u64, seat: usize, size: usize, land_permille: u64) -> Vec<u32>;  // seat stream 0xDE4F_0000
pub fn e4f_commanders(game_seed: u64, seat: usize) -> Vec<u32>;  // stream 0xC4F0_0000 + seat: [], [136], [137], [138, 139]
// crates/mettle-parity/src/run.rs
DeckKind::E4f { land_permille: u64 }
// GameSpec gains nothing: commanders come from the deck kind; lockstep passes them to both engines (old ids via old_ids)
// crates/mettle-parity/src/snapshot.rs
// PublicSummary.command: Vec<String>                                  // names in command-zone order
// PublicSummary.commanders: Vec<CommanderSummary>                     // in table order
pub struct CommanderSummary { pub name: String, pub owner: usize, pub casts: u32, pub damage: Vec<u32> }
// DecisionDetail::CommanderZone { commander: ObjRef, to: String }      // both sides
```

- [ ] **Step 1: 落ちるテストを書く**

`src/cards.rs`：
- `e4f_sets_line_up_142_cards`：両方のプールで、DefId 0〜141 の名前、特性、印刷の能力の並びが同じ。136〜141 は決めたことの 2 の順。両方の `color_identity` が同じ（古い `CardDef::color_identity` と新しい `CardDef::color_identity()`）。

`src/decks.rs`：
- `e4f_decks_are_deterministic_and_use_the_new_cards`（E4e のテストと同じ形）：呪文は E4e の 125 枚と Test Guardianship（141）、土地は `E4F_LANDS`。統率者の4枚（136〜139）はデッキに入らない。
- `e4f_commanders_follow_the_formula`：種と席から、`splitmix64(game_seed ^ (0xC4F0_0000 + seat))` の乱数の `index(4)` で4つの形のどれかになる。

`src/snapshot.rs`：
- `a_commander_zone_decision_has_the_same_detail_on_both_sides`：古い `CommanderZone` と新しい `CommanderZone` の中身が同じ `DecisionDetail::CommanderZone` になる。
- `the_summaries_carry_the_command_zone_and_the_commanders`：統率者のある試合の始めの要約で、両方の `command` と `commanders` が同じ。古い側は `Game::commanders()` と `Game::command_zone()` から読む（S6）。

`tests/lockstep.rs`：
- `a_commander_game_agrees_to_the_end`：e4f のデッキと統率者で1試合を最後まで回し、説明のつかないずれがない。統率領域から唱えること、申し出、統率者ダメージのどれかが起きる種を選んで固定する。

`src/run.rs`：`GameReport` に E4f の仕組みの数を足す。統率領域から唱えた回数、CR 903.9a の申し出、CR 903.9b の問い、統率者ダメージでの負け、ショックランドの問い（実在の組だけで増える）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: FAIL

- [ ] **Step 3: 実装する**

- `lockstep`：古い `GameSetup.commanders` に `old_ids` で変えた統率者、新しい `GameSetup.commanders` にそのまま。
- `GameRules`：x100 の行は今までどおりライフ 40（`GameRules::commander()`）。統率者の有無はライフを変えない（決めたことの 3）。
- 要約：決めたことの 12 のとおり。古い側の判断の中身は `K::CommanderZone`（snapshot.rs:879 の札）から作る。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-parity
git commit -m "mettle-parity: the E4f card set and decks with commanders, commanders in both engines' setups, and the command zone and commander table in the summaries"
```

---

### Task 8: 照合の道具（実在）：DB からのプールと、検証済みのデッキ

**Files:**
- Create: `crates/mettle-parity/src/real.rs`
- Modify: `crates/mettle-parity/Cargo.toml`（`mettle-data` を通常の依存に）、`src/lib.rs`、`src/cards.rs`（`CardSets.decks`）、`src/run.rs`（`DeckKind::Real`）
- Test: `src/real.rs` の `mod tests`、`tests/real.rs`（新）

**Interfaces:**
- Consumes: Task 7
- Produces:

```rust
// crates/mettle-parity/src/real.rs
pub const VERIFIED_DECKS: [&str; 4] = ["kinnan-verified", "thrasios-tymna", "najeela", "rograkh-silas"];
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeckList { pub name: String, pub commanders: Vec<String>, pub cards: Vec<String> }
pub fn parse_deck(name: &str, text: &str) -> Result<DeckList, String>;            // decided 12
pub fn basics_for(identity: Colors, k: usize) -> Result<&'static str, String>;     // WUBRG cycle; colorless is an error
#[derive(Debug, Clone)]
pub struct RealDeck { pub name: String, pub commanders: Vec<u32>, pub cards: Vec<u32> }  // new DefIds
#[derive(Debug, Clone)]
pub struct RealCards { pub sets: CardSets, pub refused: Vec<(String, String)> /* card, reason */ }
pub fn real_cards(db: &CardDb, files: &[CardFile], decks: &[DeckList]) -> Result<RealCards, String>;
pub fn load_real_cards(repo_root: &Path) -> Result<Option<RealCards>, String>;     // None without a card DB
// crates/mettle-parity/src/cards.rs
pub struct CardSets { /* ... */ pub decks: Vec<RealDeck> }                         // empty for synthetic sets
// crates/mettle-parity/src/run.rs
DeckKind::Real                                                                     // seat s, game g: cards.decks[(s + g) % len]
```

- [ ] **Step 1: 落ちるテストを書く**

`src/real.rs` の `mod tests`（DB なし）：
- `the_four_verified_decks_parse`：4つの文書を読み、統率者は `Kinnan, Bonder Prodigy`、`Thrasios, Triton Hero` と `Tymna the Weaver`、`Najeela, the Blade-Blossom`、`Rograkh, Son of Rohgahh` と `Silas Renn, Seeker Adept`。どれも統率者とデッキで 100 枚。
- `a_line_out_of_the_format_is_an_error`：`Sideboard` や `1x Name` のような行は誤り。
- `basics_cycle_through_the_identity_in_wubrg_order`：青と緑なら `Island`、`Forest`、`Island` …。無色は誤り。
- `refused_cards_become_basics_in_place`：作り物の受け付けの関数で、デッキの中の位置が保たれ、統率者は外れる。

`tests/real.rs`（DB がなければ `skipping: no card DB` と出して通る）：
- `real_pools_line_up_in_oracle_id_order`：両方のプールで、入力のカードが同じ名前で Oracle ID の順に並び、`old_ids` が名前で対応する。
- `the_real_decks_keep_their_size`：4つの組のデッキは、統率者を除いた枚数が文書と同じで、置き換えた枚数が `refused` の数と合う。
- `the_accepted_count_is_printed`：受け付けた数と、拒否の理由の数を `--nocapture` で出す（Execution notes に書く。決めたことの 1 の見込みは 113）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity real`
Expected: FAIL

- [ ] **Step 3: 実装する**

- 決めたことの 12 のとおり。古いエンジンのプールは `CardPool::new` に `try_add` で、Oracle ID の順に足す。基本土地は `CardDef::from_record`、ほかは `CardDef::from_record_ir`。mettle-core は `mettle_library::from_record`（基本土地は能力なし）。
- DB の場所は `CardDb::locate(METTLE_CARD_DB, repo/data/cache)`。
- `run_game` は `DeckKind::Real` のとき、`cards.decks` から席のデッキと統率者を取る。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: PASS（DB があれば実在のテストも通る）

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-parity
git commit -m "mettle-parity: both engines' pools from the local card DB in Oracle ID order, and the four verified decks with the cards mettle-core refuses replaced by basics"
```

---

### Task 9: 組と CLI

**Files:**
- Modify: `crates/mettle-parity/src/suite.rs`（`e4f()`、`e4f_smoke()`、`e4f_real()`、`e4f_real_smoke()`）、`tests/suite.rs`、`tests/real.rs`、`crates/mettle-mtg/src/main.rs`

**Interfaces:**
- Consumes: Task 7、Task 8
- Produces:

```rust
// crates/mettle-parity/src/suite.rs
pub fn e4f() -> Vec<Config>;              // E2's 84 rows, E4f decks with commanders, seeds splitmix64(0x2026_E4F0 ^ i), cap E4F_MAX_DECISIONS
pub fn e4f_smoke() -> Vec<Config>;        // E2-smoke's 4 rows, 30 games each, cap E4F_SMOKE_MAX_DECISIONS
pub fn e4f_real() -> Vec<Config>;         // the five rows below, seeds splitmix64(0x2026_E4F8 ^ i), cap E4F_REAL_MAX_DECISIONS
pub fn e4f_real_smoke() -> Vec<Config>;   // the same five rows, 8 games each
pub const E4F_MAX_DECISIONS: u64 = E4E_MAX_DECISIONS;
pub const E4F_SMOKE_MAX_DECISIONS: u64 = E4E_SMOKE_MAX_DECISIONS;
pub const E4F_REAL_MAX_DECISIONS: u64 = 50_000;
```

`e4f_real()` の行（100 枚、ライフ 40、500 ターン、手札 7）：

| 名前 | 試合 | 席 | パス | キープ | 投了 | 決める側 |
| --- | --- | --- | --- | --- | --- | --- |
| `p4-real-pass300-keep700-concede0-random` | 300 | 4 | 300 | 700 | 0 | random |
| `p4-real-pass700-keep700-concede0-random` | 200 | 4 | 700 | 700 | 0 | random |
| `p4-real-pass300-keep700-concede2-random` | 100 | 4 | 300 | 700 | 2 | random |
| `p4-real-greedy` | 100 | 4 | — | — | 0 | greedy |
| `p2-real-pass300-keep700-concede0-random` | 100 | 2 | 300 | 700 | 0 | random |

- [ ] **Step 1: 落ちるテストを書く**

`src/suite.rs` の `mod tests`：
- `e4f_has_the_e2_rows_with_e4f_decks`（`assert_derived_from_e2`）
- `e4f_real_has_its_five_rows`：名前、試合の数（合わせて 800）、種、上限。
- `every_suite_row_has_its_decision_cap` を広げる。

`tests/suite.rs`：
- `e4f_smoke_has_no_unexplained_divergence`（`run_smoke`）：説明のつかないずれが 0。上限で止めた試合の数は測った数に固定する。Task 7 の E4f の仕組みの数のうち、0 より多いものを固定する。

`tests/real.rs`：
- `e4f_real_smoke_has_no_unexplained_divergence`（DB がなければ通る）：説明のつかないずれが 0。数は固定しない（DB の版で変わる）。

- [ ] **Step 2: テストが落ちることを確かめる**

Run: `cargo test -p mettle-parity suite`
Expected: FAIL

- [ ] **Step 3: 組と CLI を作る**

- `--suite e4f`、`e4f-smoke`、`e4f-real`、`e4f-real-smoke` を、ヘルプと知らない組の文言に足す。
- 実在の組は `load_real_cards` を使う。DB がなければ Global Constraints の文言で止まる。標準エラーに、使った DB の識別子（例：`scryfall-2026-12-24#dd87b7fe`）と、受け付けた枚数を出す。

- [ ] **Step 4: テストが通ることを確かめる**

Run: `cargo test -p mettle-parity`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add crates/mettle-parity crates/mettle-mtg
git commit -m "mettle dev parity: the e4f, e4f-smoke, e4f-real and e4f-real-smoke suites"
```

---

### Task 10: 出口のゲート、KD、速さ、文書

E4e の Task 10 と同じく、1つの課題の下で3回に分けて順に出す：10a が Step 1〜2（ゲートと、そこで見つかったものの直し）、10b が Step 3〜4（速さと、WSL を含む確かめ）、10c が Step 5〜6（文書。10a と 10b の数を使う）。

**Files:**
- Modify: `crates/mettle-parity/src/known.rs`、`tests/known_e4f.rs`（新。KD を足すとき）、ゲートで見つかった mettle-core の誤りの所
- Modify（文書）：`CLAUDE.md`、`docs/00 Home.md`、`docs/09 Roadmap/Roadmap.md`、`docs/08 Testing/Testing Strategy.md`、`docs/12 Open Questions.md`（Q47、Q54、Q55）、この計画（frontmatter と Execution notes）

- [ ] **Step 1: ゲートを回す**（どれもバックグラウンドで、1つずつ）

Run: `./target/release/mettle dev parity --suite e4f --threads 16`
Expected: 3,460 試合、説明のつかないずれ 0。

Run: `./target/release/mettle dev parity --suite e4f-real --threads 16`
Expected: 800 試合、説明のつかないずれ 0。

- 説明のつかないずれが出たら、次のどれかにする。
  - mettle-core の誤りなら直す。作り物のカードの単体テストとともに別のコミットにする。
  - 古いエンジンの CR からのずれなら、決めたことの 13 に書き足し、KD-25 以降を、再現するテストと否定のテストとともに `tests/known_e4f.rs` に載せる。再現は作り物のカード（実在のカードと同じ IR を持つもの）で書く。
  - 実在のカードの仕組みを mettle-core が誤って動かし、直すのが E4f の範囲を大きく超えるなら、その IR の形を `lower` で `(plan E4)` の理由で拒否する（構築による正しさ）。そのカードは組の中で基本土地に替わる。どの計画で入れるかを Execution notes と Q55 に書く。
- 上限で止めた試合は、その数と、それがどれも両方のエンジンで同じ終わらないループか、同じ長い試合であることを確かめて書く。
- 実在の組の数は、使った DB の識別子とともに書く。

Run: e4e、e4d、e4c、e4b、e4a、e3b、e3、e2、e1 のゲートを `--threads 16` で。
Expected: どれも説明のつかないずれ 0。判断の数と上限で止めた試合の数は、E4e の終わりと同じ。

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
git commit -m "mettle dev parity: the E4f gates (142 synthetic cards with commanders, and the four verified decks on real cards) match the old engine decision by decision"
```

- [ ] **Step 3: 速さを測る**

- e2 の遅い設定を `--threads 1` で、論理 CPU 4（マスク 0x10）に固定し、E3b の終わりの木（64ea875）と交互に2回ずつ測る。静かな機械で。
- 比が 1.10 以下であること（E4e の終わりは 0.851）。超えたら、大きい所から直してから先へ進む。
- e4f と e4f-real のゲートの時間も書く（予算はない）。

- [ ] **Step 4: 確かめる**

Run: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
Run: WSL で `CARGO_TARGET_DIR=$HOME/mettle-target cargo test --workspace`（WSL に DB がなければ、実在のテストは何もせずに通る）
Run: `./target/release/mettle dev cr-check && py -3 -I tools/vault/check_links.py docs`
Expected: すべて通る。リンクの確かめの出力は空。E4f が足した `expect(dead_code)` と `allow(dead_code)` が残っていない。

- [ ] **Step 5: 文書**

- `CLAUDE.md`：
  - 段階の段落を「E4f done、E4g next」にし、E4f のゲートの数（実在の組は DB の識別子とともに）を入れ、決めたことの 1 の分け方（E4g、E4h、E4i）を書く。
  - 「Where things are」に E4f と、実在のカードの組が手元の DB を読むことを書く。コマンドに `--suite e4f` と `--suite e4f-real` を足す。
- `docs/00 Home.md`、`docs/09 Roadmap/Roadmap.md`：E4f done、E4g next。E4g、E4h、E4i の中身（決めたことの 1）。
- `docs/08 Testing/Testing Strategy.md`：E4f の組の段落（2つのゲート、上限、速さ、実在の組の作り方と置き換え、DB の固定）と、ゲートで足した KD。
- `docs/12 Open Questions.md`：
  - Q47：`Frame::Place` と CR 903.9b の問いは E4f で入れた。「出るに際して選ぶ」とオーラの付け先は、同じ段に後で足す（E5。決めたことの 1）。
  - Q54：申し出と CR 903.9b の問いの順（APNAP でない）と、`LandPlayed` の ID（決めたことの 13）。
  - Q55：
    - E4f の項目を、決めたことの 1 の先（E4g、E4h、E4i、E5）へ振り分ける。検証済みのデッキのカードが届くものは、そのカードの計画へ。届かないものは E5 へ。
    - 決めたことの 13 の見えないものを書く。
- この計画：frontmatter を `status: complete` にし、Execution notes に、実行中の判断と、ゲートと速さの数と、受け付けた実在のカードの数を書く。

- [ ] **Step 6: Commit**

```bash
git add CLAUDE.md docs
git commit -m "docs: plan E4f done; the E4f gates, the commander rules, the split of the rest of E4 into E4g to E4i, and the behaviours parity cannot see in Testing Strategy, Q47, Q54, Q55 and the plan's Execution notes"
```

---

## Execution notes

実行中の裁定と、計画の文から離れた所を、実行しながら書く。

### 裁定

- E4f のブランチは、PR #9 が承認の時点でマージされていなかったので、`main` でなく `fix/engine-e4e-review`（ed379df）から切り、#9 の上に積んだ。
- サブエージェントのコミットは、それぞれのモデルのトレーラーを残した。
- **R1**：`moved` のつなぎは Task 3 で行った。
- **R2**：`MoveRequest::tapped` は Task 2 に移した。
- **R3**：smoke の説明のつかないずれは、Task 10a の規則で扱った。
- **R4**：Task 7 の要約は、その Interfaces のとおりにした。
- **R5**：統率者の表は、ループの鍵にも `Monotonic` にも入れない。古いエンジンがそうで、照合はループの短縮の分類を一致させる必要があるため（税だけが増えるループは mettle-core では Proposed になり、kiln ではならなくなる）。乗り換えのときに、統率者ダメージと税を比べる増加量にする（設計 §5.2、§5.4。Q54 (r)）。
- Task 4 の Minor 1：`begin_offers` は、古いエンジンと同じく申し出の一覧を置き換える（中断した確認の、聞いていない申し出は失われる）。テスト `an_offer_survives_a_legend_rule_chooser_who_leaves` はこれを固定するように反転した（Q55）。
- Task 6 の直し：コピーとして出るときも、外の「タップ状態で」を残す（e12ee38）。
- `GameSpec` に `game: u64` を足した（実在の組が試合ごとにデッキを回すため。今ある seed は変わらない）。
- 10a：KD-23 は、同じ CR からのずれなので、新しい番号を足さずに広げた。KD-25 は新しい。

### 計画の文から離れた所

- 決めたことの 13 に、KD-23 の広げと KD-25 を足した。
- 決めたことの 1 は、効果で出るオーラの付け先（Animate Dead、CR 303.4f）を E4i に置く。Q47 と Q55 もそうした（「出るに際して選ぶ」は E5）。
- 決めたことの 1 は E5 へ移す例に R-a（CR 614.6）を挙げたが、E4h に直した。E4h の明滅で Displacer Kitten が自身の「代わりに」を持つ Mox Diamond を明滅でき（どちらも `kinnan-verified.txt`）、E4f の実在のデッキでもフェッチランドがショックランドをすでに効果で出しているため（Q47、Q55）。

### 持ち越し

照合で見えないもの、写すもの、CR との隙間は Q55（**From plan E4f** と、E4g〜E4i・E5 に振り分けた E4f の項目）に、順序と出来事の対応と統率者の増加量は Q54 (r)〜(t) に、再開できる移動は Q47 に書いた。

### ゲートの数

release、`--threads 16`、1つずつ、静かな機械で。E4f の2つは f0b9341（7879604 はテストと注釈だけ）。どれも説明のつかないずれは 0。

| 組 | 試合 | 判断 | 説明のついたずれ | 上限で止めた試合 | 秒 |
| --- | --- | --- | --- | --- | --- |
| e4f | 3,460 | 3,730,300 | 140 | 2 | 159.0 |
| e4f-real | 800 | 3,830,907 | 33 | 0 | 211.9 |
| e4e | 3,460 | 5,208,801 | 235 | 2 | 265 |
| e4d | 3,460 | 5,237,105 | 259 | 4 | 380 |
| e4c | 3,460 | 4,798,504 | 89 | 4 | 210 |
| e4b | 3,460 | 4,441,992 | 41 | 1 | 268 |
| e4a | 3,460 | 4,749,739 | 45 | 0 | 144 |
| e3b | 3,460 | 5,168,439 | 8 | 0 | 180 |
| e3 | 3,460 | 8,164,813 | 12 | 0 | 341 |
| e2 | 3,460 | 13,573,681 | 15 | 0 | 748 |
| e1 | 3,740 | 16,730,467 | 8 | 0 | 896 |

古い9つのゲートは、E4e の終わりと同じ判断の数、上限で止めた試合の数（e4e の KD-23 は 1 のまま）。

- e4f の説明のついたずれの内訳：KD-1 10、KD-5 42、KD-6 1、KD-11 27、KD-15 44、KD-16 4、KD-17 5、KD-20 1、KD-21 5、KD-25 1。
- e4f-real の内訳：KD-1 1、KD-5 31、KD-23 1。
- 実在の組の DB は `scryfall-2026-12-24#dd87b7fe` で、159 枚のうち **113 枚**を受け付けた（計画の見込みのとおり）。受け付けた統率者は Kinnan と Rograkh。Najeela、Thrasios、Tymna、Silas は断られ、外した（決めたことの 12。Thrasios/Tymna と Najeela の席は統率者なし）。そのため実在の組にパートナーの組はない。
- 最初の回（fd9aa61）は、説明のつかないずれが各組に1つあった：e4f の `p5-c40-land400-concede0-greedy` game 36（KD-25 になった）と、e4f-real の `p2-real-pass300-keep700-concede0-random` game 55（KD-23 の広げになった）。

上限で止めた e4f の2試合（上限 30,000）は、どれも要約がすべての標本で両方のエンジンで一致し、終わらない。

- `p4-x100-land600-pass300-keep700-concede0-random` game 19（seed `0xd258cc5392ae43c0`）：178 ターン目（戦闘の終了、残り2人）の Test Mirror と Test Bond の連鎖。P1 と P3 がコントロールする Mirror が誘発し合い、P3 のライフの獲得のたびに Test Bond の誘発もその下に積まれて、スタックが際限なく伸びる（判断 12,000 で 52 項目、上限で 1,238 項目）。P3 のライフは 3×10^10 を超える。このターンだけで 30,000 のうち 18,939 の判断。
- `p5-x100-land600-pass300-keep700-concede0-random` game 20（seed `0xa62f3f83482bf592`）：80 ターン目（戦闘ダメージ）の Test Mirror のループ。P1 と P2 の Mirror が誘発し合い、スタックは Test Mirror の1項目で、5人のライフの合計が 10^6 を超え、ループの短縮を何度も聞く。このターンだけで 25,767 の判断。
- 上限で止めていない e4f の試合で最大は 11,024 判断。

### 速さと確かめ

- e2 の遅い設定（`p3-x100-land400-pass300-keep700-concede0-random`、`--threads 1`、論理 CPU 4 のマスク 0x10、交互）：7879604 は 88.8 s と 88.1 s、64ea875 は 105.3 s と 104.4 s。どちらも 313,251 判断、説明のつかないずれ 0。**比 0.844**（予算は 1.10 以下。E4e の終わりは 0.851）。統率者の規則は、この設定では測れるコストにならない。
- ゲートの時間（`--threads 16`）：e4f 159.0 s、e4f-real 211.9 s（予算はない）。
- `cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings` は通る。`cargo test --workspace` は Windows（カード DB あり）で 1,242 通過、0 失敗、4 無視。WSL（DB なし）も同じ数。
- cr-check（文書を書いた後で 7,743 の引用がすべて有効）とリンクの確かめ（出力は空）は通った。812b7b4..HEAD で `expect(dead_code)` と `allow(dead_code)` は足していない。

### 最後のレビュー

812b7b4..2f7fecd を、Opus の2人が並行して読んだ。A は mettle-core と mettle-library、B は mettle-parity、CLI、文書。差分が約 590 KB あり、1人の通読では流し読みになるので、重ならない半分ずつに分けた。どちらも判定は「直せばマージできる」、Critical は 0。

- A の Important：CR 903.9b で統率領域へ行くドローも、古いエンジンと同じく `Drew` を記録し、最初のドローの印を使う。挙動は変えず、逆を述べていた `Game::draw` の doc を直し、Q55 に行を足した。
- B の Important：`BLUE_SOURCES` と `MANA_SOURCES` に Test Tower がなく、KD-21 と KD-18 が本来より広く当たりえた。

修正は1回にまとめた。

- d299aea：mettle-core。不変条件 9 の実在の半分と 13b を足し、doc、統率者税の重複、テストの軽微な指摘、`outer_tapped` への改名（持ち越し 1、2、4）を直した。
- 9202f31：parity と CLI。名前の一覧を E4f の組に合わせ、DB にないカード名と誤ったカード DB のパスをエラーにし、DB の id を `--json` に出し、KD-21 と KD-25 が重なる場合を doc に書いた。
- 5054c42：Q55 とテスト戦略の追記（持ち越し 8 の Silas Renn の見張りのテストを含む）。

持ち越しの 3、5、6、7 は残した。3 は `commander_tests.rs` の大きさ、5〜7 は乗り換えで消える parity のテストの整理。ずれの本文に統率者を出すこともしなかった。

修正の再レビューで、足した不変条件 13b が合法な状態で破れると分かった（レジェンド・ルールの選択者が、CR 903.9a の申し出を待たせたまま投了する）。原因が修正そのものにあり、ユーザーも続行を指示したので、1回の修正の後に続けて直した。

- 3ff3f85：中断した状態起因の確認は、CR 903.9a の申し出を捨てる。
- c5ef0cd：文書の nit。
- b49c76c：投了する選択者が他人の統率者をコントロールしていると、統率者は投了で追放され（CR 800.4a）、新しい確認なしに優先権が来る。13b を `offers` と `accepted` に絞った（プレイは変えない）。
- 268aefb：その経路を Q55 に1文で書いた。

直した後のゲートは、どれも説明のつかないずれが 0：e4f は説明のついたずれ 140（うち KD-21 5）、3,730,300 判断、上限で止めた試合 2。e4f-real は 33、3,830,907 判断、159 枚のうち 113 枚を受け付け。e4e は 235、5,208,801 判断、2。b49c76c は不変条件の確かめを絞るだけなので、その後は e4f だけを回し直した。268aefb での最後の確かめは、fmt と clippy が通り、`cargo test --workspace` は 1,247 通過、0 失敗、4 無視、cr-check は 7,770 の引用がすべて有効、リンクの確かめは出力が空。
