# MTG統率者戦 自動対戦・勝率計測システム 設計書

Dec 8, 2026 · @Suetsugu

## 1. 概要

本システムは、プレイグループの統率者デッキ（5デッキ程度）を AI 同士で多数回対戦させ、デッキごとの勝率を出す。Rust 製のルールエンジン kiln-mtg をフォークし、それ1本で動かす。まず動くものを作り、そこから改良する。

### 目的

- 各プレイヤーが作ったデッキの強さの差が、どの程度あるかを確かめる。
- 出る勝率は「指定した AI が操縦した場合の値」であり、人間の卓での強さそのものではない。

### 方針

- エンジンは kiln-mtg のフォーク1本とする。Forge など別のエンジンとの常時の突き合わせはしない。
- kiln-mtg にすでにある機能（デッキの検証、実験の実行、統計、AI）はそのまま使い、自作は最小限にする。
- カードは、自分たちのデッキで使うものだけを追加する。
- 優先順位は精度、次に速度。第8章の最低限の確認は省かない。
- 細かい判断は、実装しながら Claude Code との対話で決める。

### 成功の基準

- 5デッキすべてのカードが kiln で verified になり、`coverage: require_verified` のまま実験が通る。
- 5デッキ・4人卓のリーグを、2種類以上の AI で一晩以内に回せる。
- 各デッキの勝率が、95%区間とあわせて出る。
- デッキを調整したとき、A/B 比較で調整前との差を確かめられる。

### 範囲外

GUI、人間との対戦、政治的判断の再現、デッキの自動構築、別エンジンとの常時の突き合わせ、GPU の利用。

### 決定事項

| 項目 | 内容 | 決めた人 |
| --- | --- | --- |
| 卓の人数 | 2〜5人 | ユーザー |
| 席順 | 回転させて測る | ユーザー |
| AI | 複数の AI で測る | ユーザー |
| 入力 | デッキごとに決まった記法のファイル | ユーザー |
| 比較の対象 | 決まったデッキ群。調整と追加あり | ユーザー |
| 進め方 | 精度、次に速度。まず動くものを作って改良する | ユーザー |
| エンジン | kiln-mtg のフォーク1本。別エンジンとの突き合わせはしない | ユーザー |
| 実行マシン | RTX 3080 以上の GPU を積んだ PC。GPU は使わない | ユーザー |
| デッキの置き場所、集計ツールの言語、既定の AI など | 各章のとおり | 設計側の判断。Claude Code との対話で変えてよい |

## 2. kiln-mtg で使うものと、足すもの

必要な機能の大半は kiln-mtg にすでにある。自分たちで足すのは、自分たちのカード、リーグの集計、AI をまたいだ比較の3つだけである。下の表は 2026年10月28日のコミット（c659902）時点の内容である。

| 機能 | kiln-mtg の現状 | 対応 |
| --- | --- | --- |
| ルールエンジン | 統率者戦を N 人で処理する。誘発の順番、置換の順番、対象、モード、X、マナの支払いなど、ルール上の選択をすべて外に出す | そのまま使う |
| カード | 3,161枚に対応し、うち402枚が verified（シナリオで検証済み）。定義は `cards/defs/*.yaml` | 自分たちのデッキで足りない分を足す（第5章） |
| デッキの検証 | `kiln deck check`：統率者戦の合法性と、カードごとの対応状況 | そのまま使う |
| 対応率の確認 | `kiln data coverage --dashboard --decklists <dir> --next N`：次に検証すべきカードの一覧 | そのまま使う |
| 実験 | `kiln sim run spec.yaml`。形式は pod（全デッキが1つの卓に座る）、ab、goldfish、opening\_hands。席は `balanced_rotation` または `all_permutations` | そのまま使う |
| 統計 | 勝率と95%区間、席別の勝率、試合の形、マリガン、カード別の統計、打ち切り率の警告 | そのまま使う |
| AI | greedy（既定）、playbook（Rhai で書くデッキ別の方針）、search（SO-ISMCTS）、llm（Anthropic API。有料で再現性がない）、random、passive | そのまま使う |
| 試合の再生 | `kiln game inspect runs/<name> <番号>` | そのまま使う |
| エンジンの検査 | `kiln dev fuzz`：ランダムな多人数戦で、ルールの不変条件を検査する | エンジンを変えたときに使う |
| リーグ | ない。pod は全デッキが1つの卓に座る形式だけで、「5デッキから4人卓を組む」ことはできない | 自作する（第7章） |
| AI をまたいだ比較 | 実験ごとのレポートはあるが、AI ごとの勝率を並べる表はない | 集計ツールで作る（第7章） |

kiln-mtg のライセンスは MIT と Apache-2.0 のデュアルで、フォークして改造してよい。リポジトリには AI 向けの `CLAUDE.md` と `.claude/skills/kiln-sim/` があり、フォークで Claude Code を起動すればそのまま読み込まれる。

## 3. 全体の流れ

対戦に使うのは、全カードが verified になったデッキだけである。足りないカードは追加してから検証し直し、そろったデッキからリーグ集計ツールで卓を組んで kiln に回させる。

&#91;embedded content: 全体の流れ · カード追加のループとリーグ実行\]

自作するのは、色を付けたリーグ集計ツールと、カードの追加だけである。ほかは kiln-mtg の機能をそのまま使う。

1. デッキファイルを `decks/` に置く（第4章）。
2. `kiln deck check` と `kiln data coverage` で、verified でないカードを調べる。
3. 足りないカードを追加し、2 に戻る（第5章）。
4. リーグ集計ツールが卓を組み、卓 × AI ごとに `kiln sim run` を実行する（第6章、第7章）。
5. 各実験の `games.jsonl` を集計してレポートを出す（第7章）。

## 4. デッキの入力

デッキは kiln のテキスト形式で、1デッキ1ファイルに書く。独自の記法は作らない。

```text
// Name: Example Deck
Commander
1 Atraxa, Praetors' Voice

Deck
1 Sol Ring (CMM) 410
1 Arcane Signet
30 Forest
```

- `Commander` と `Deck` の2つの見出しで分ける。カード名は英語の正式名とし、セットコードと番号は付けても付けなくてもよい。`//` で始まる行はコメント。
- Moxfield のテキスト出力は、実験の定義で `moxfield_export` を指定すればそのまま読める。
- 置き場所は `decks/<プレイヤー名>-<デッキ名>.txt` とする（設計側の判断）。デッキの変更履歴は git で残す。
- 調整したデッキを調整前と比べるときは、別ファイルにするか、A/B 形式の `swap` で差分だけを指定する（第6章）。
- 登録したら必ず `kiln deck check decks/<ファイル>.txt` を通す。合法性のエラーと、verified でないカードの一覧が出る。

## 5. カードの追加

verified でないカードは、カード定義とシナリオテストを書いて verified にする。kiln の既存の部品で書けないカードだけ、エンジンに部品を足す。この作業は Claude Code に任せる。

### 手順

1. `kiln data coverage --dashboard --decklists decks --next 50` で、足りないカードを一覧にする。
2. カードごとに状態を見る。
   - parsed（Oracle テキストの解析で定義は作れたが未検証）：シナリオテストで確かめる。定義が誤っていれば直す。
   - unsupported：`cards/defs/<カード名>.yaml` に定義を書く。似た既存カードの定義を参考にする。
   - 部品が足りない（`support.rs` が足りない機能の名前を出して拒否する）：エンジンに部品を足す。
3. `tests/scenarios-real/<名前>.yaml` にシナリオを書き、`verifies:` にカード名を入れる。
4. `kiln dev verify-cards` で verified になったことを確かめる。
5. エンジンを変えたときは、`cargo nextest run --workspace` と `kiln dev fuzz` も通す。

足りないカードが少ないデッキから順に仕上げる。全カードが verified になったデッキから先に対戦に使える。

### 例：Animate Dead

カード定義（`cards/defs/animate-dead.yaml`、kiln-mtg から抜粋）。効果は部品の組み合わせで書き、Oracle テキストは書かない。

```yaml
card: Animate Dead
faces:
  - abilities:
      - keyword: { enchant: { object: { types: [creature], zone: graveyard } } }
      - triggered:
          trigger: { enters: { this: true } }
          effect: return_attached
      - triggered:
          trigger: { leaves_battlefield: { this: true } }
          effect: { sacrifice: { who: { controller_of: attached_to }, what: { one: attached_to } } }
      - static:
          effect: { pump: { affected: { attached: true }, power: -1, toughness: 0 } }
```

シナリオテスト（`tests/scenarios-real/animate-dead.yaml`、抜粋）。盤面を用意し、選択を順に指定して、結果を確かめる。

```yaml
scenario: kiln-scenario/1
name: "Animate Dead returns an opponent's creature card under your control, -1/-0"
cr: ["303.4a", "303.4f", "603.10a", "704.5m"]
verifies: [Animate Dead]
players:
  - battlefield: [Swamp, Swamp, Plains, Plains]
    hand: [Animate Dead, Disenchant]
  - graveyard: [Tymna the Weaver]
script:
  - choose: Cast Animate Dead
  - choose: Target Tymna the Weaver
  - choose: Pay with Swamp, Swamp
  - pass_all
  - pass_all
  - check:
      pt: { Tymna the Weaver: [1, 2] }
```

### 守ること

kiln-mtg の `CLAUDE.md` の規約に従う。主なものは次のとおり。

- 総合ルールの条文番号をテストとコメントに書く。番号は記憶ではなく、総合ルールの原文で確かめる。
- ルール上プレイヤーが選ぶことを、エンジンが勝手に決めない。
- 受理済みの設計判断（`docs/10 Decisions/` の ADR）に反しない。変えるときは新しい ADR を書く。
- ゲームの結果に影響するところで、HashMap の反復順、壁時計、浮動小数点を使わない。

## 6. 対戦の実行

対戦は kiln の実験定義（`kiln-spec/1` の YAML）を書いて `kiln sim run` で回す。1つの実験は1つの卓に当たる。複数の卓を束ねるリーグは第7章のツールが担う。

### 1卓の実験の例

```yaml
spec: kiln-spec/1
name: pod-abcd-greedy
format: commander
mode: pod
games: 1000
seed: 20261208
seating: balanced_rotation   # 各デッキが各席に同じ回数座る
decks:
  - { id: a, source: { file: ../decks/a.txt } }
  - { id: b, source: { file: ../decks/b.txt } }
  - { id: c, source: { file: ../decks/c.txt } }
  - { id: d, source: { file: ../decks/d.txt } }
policies:
  default: { kind: greedy }  # 全デッキ同じ AI
limits:
  max_turns: 100
  coverage: require_verified
```

実行は `kiln sim run <spec>.yaml --threads <コア数 − 1>`。結果は `runs/<name>/` に、レポート（`report.md`）と1試合1行の記録（`games.jsonl`）として出る。

### 設定の既定値

| 項目 | 既定（設計側の判断） | 理由 |
| --- | --- | --- |
| `seating` | `balanced_rotation`。隣の相手の偏りも消したいときは `all_permutations` | 席の有利不利を打ち消す。`games` は席順の数の倍数にする |
| `policies` | `default` だけを指定し、全デッキ同じ AI | デッキごとに AI が違うと、強さを比べられない |
| AI の種類 | まず greedy、次に search。コンボデッキが不当に弱く出るときは playbook を足す。llm は使わない | llm は有料で、同じ結果を再現できない |
| search の予算 | `budget: { iterations: N }` で指定し、`ms` は使わない | 時間で区切ると、マシンの負荷で結果が変わる |
| `games` | 1卓あたり1,000試合から始め、区間が広ければ増やす | 4人卓で勝率25%前後なら、800試合で95%区間の半幅が約±3ポイント |
| `limits` | `max_turns: 100`（kiln の既定）。`max_wall_ms` は使わない | 壁時計を使うと、マシンによって結果が変わる |
| `coverage` | `require_verified` | 未検証のカードで勝率が黙ってずれるのを防ぐ |
| `open_decklists` | 使わない。使うときはレポートに明記する | 使うと search AI が相手のデッキを知っている前提になる |

### デッキ調整の A/B 比較

`mode: ab` で、元のデッキと入れ替え版を同じシードで回す。同じ乱数で比べるので、差のばらつきが小さくなる。

```yaml
spec: kiln-spec/1
name: ab-a-swap
mode: ab
games: 1000
seed: 20261208
decks:
  - { id: a, source: { file: ../decks/a.txt } }
  - { id: b, source: { file: ../decks/b.txt } }
  - { id: c, source: { file: ../decks/c.txt } }
  - { id: d, source: { file: ../decks/d.txt } }
variants:
  a_v2: { base: a, swap: { out: ["Card X"], in: ["Card Y"] } }
policies:
  default: { kind: greedy }
```

## 7. リーグの集計ツール

自作するのは、kiln の pod 実験を束ねる小さなツールだけである。デッキ群から卓を組んで AI ごとに回し、デッキごと・AI ごとの勝率をまとめる。実装は Python で、フォークの `tools/league/` に置く（設計側の判断。うまくいけば、後で kiln の `mode: league` として Rust に移してもよい）。

### 入力

```yaml
name: league-2026-12
decks:
  - decks/alice-atraxa.txt
  - decks/bob-krenko.txt
  - decks/carol-yuriko.txt
  - decks/dave-kinnan.txt
  - decks/erin-meren.txt
pod_size: 4            # 2〜5
games_per_pod: 200     # 席順の数の倍数
seating: balanced_rotation
seed: 20261208
agents:
  - { id: greedy, policy: { kind: greedy } }
  - { id: search, policy: { kind: search, budget: { iterations: 32 } } }
limits: { max_turns: 100 }
threads: 7
```

### 処理

1. デッキ数 n と卓の人数 k から、組み合わせ C(n, k) 通りの卓をすべて作る（5デッキ・4人卓なら5卓）。組み合わせが多すぎるときの抽出は、必要になったら考える。
2. 卓 × エージェントごとに kiln の実験定義を生成し、`kiln sim run` を順に実行する。同じ卓には、AI が違っても同じシードを使う。AI の違いだけを比べられるようにするため。
3. 各実験の `games.jsonl` を読む。1行が1試合で、席ごとのデッキID（`seats`）、勝者の席（`winner`）、脱落、ターン数、打ち切りの理由（`capped`）を含む。
4. デッキごと・AI ごとに集計し、`leagues/<name>/report.md` と `summary.csv` に書く。途中で止めても、終わった卓は飛ばして再開できるようにする。

### 出力

- AI ごと・デッキごとの勝率と 95% 区間（Wilson）。互角の基準は 1/k（4人卓なら25%）であり、50%ではない。
- AI による勝率の幅：同じデッキで AI を変えたときの最大と最小。この幅がデッキ間の差より大きいときは、「差は AI 依存で読み取れない」と書く。
- 席別の勝率、平均ターン数、打ち切り率。
- 冒頭の注記：「指定した AI が操縦した場合の相対的な強さである。」。使った kiln のコミットと AI の設定も書く。

勝率は「勝利数 ÷ 決着した試合数」とし、打ち切りの試合は別に数える（設計側の判断）。`games.jsonl` の `outcome` がどんな値を取るかは、実装のときに kiln-protocol の `record.rs` で確かめる。

### 規模の目安

上の入力なら、AI 1つについて5卓 × 200試合 = 1,000試合で、各デッキは800試合に出る。greedy なら kiln の実績（2スレッドで約157試合/秒、cEDH デッキ）から数分で終わる。search は1手ごとに先読みするので桁違いに遅く、一晩で終わるかは S0 で測る。

## 8. 最低限の確認

確認は次の5つだけにする。別エンジンとの突き合わせはしない。ただし、カードの実装が1枚間違うだけでそのデッキの勝率が黙ってずれるので、カードのシナリオテストは省かない。

| 確認 | いつ | やり方 |
| --- | --- | --- |
| カードのシナリオテスト | カードを足すたび | `tests/scenarios-real/` に1枚につき1つ以上書き、`verifies:` に入れる |
| ミラー卓 | 集計ツールを作ったときと、エンジンを大きく変えたとき | 同じデッキを ID だけ変えて4つ座らせ、各 ID の勝率の95%区間が25%を含むことを確かめる。席別の勝率は先攻の有利があるので25%でなくてよい |
| 打ち切り率 | 毎回 | kiln のレポートの警告を見る。高ければ、打ち切られた試合を再生して原因を探す |
| 試合の再生 | 結果がおかしいと感じたとき | `kiln game inspect runs/<name> <番号>` で1試合を追う |
| エンジンのファジング | エンジンのコードを変えたとき | `kiln dev fuzz --verified --decks decks/*.txt` |

上の確認で説明できない結果が出たときに限り、その卓だけ別のエンジン（Forge など）で回して比べることを検討する。

## 9. 進め方

S0〜S3 で最初の勝率が出る。S4 以降は改良である。各段階は、受け入れ条件を満たしたら完了とする。細部は Claude Code との対話で決め、決めたことはフォークの `docs/` に記録する。

### S0 準備

kiln-mtg をフォークしてビルドし、サンプルの実験を回す。

- [ ] `kiln data fetch` と `kiln data build` でカードデータを用意できる
- [ ] `examples/specs/m6-pod.yaml` が通り、`report.md` が出る
- [ ] この PC での greedy と search の試合/秒を記録している

### S1 デッキの登録と不足カードの洗い出し

5デッキを `decks/` に置き、足りないカードを数える。

- [ ] 5デッキすべてが `kiln deck check` の合法性チェックを通る
- [ ] 足りないカードを parsed、unsupported、部品不足の3つに分けた一覧が `docs/our-cards.md` にある

### S2 カードの追加

第5章の手順で、足りないカードを verified にする。足りないカードが少ないデッキから進める。

- [ ] 対象のデッキの全カードが verified になっている
- [ ] `cargo nextest run --workspace` と `kiln dev fuzz --verified --decks decks/*.txt` が通る

### S3 最初の計測

集計ツール（第7章）を作り、greedy でリーグを回す。5デッキがそろう前でも、verified のデッキだけで卓を組んで先に回してよい。

- [ ] ミラー卓の確認（第8章）が通る
- [ ] リーグの `report.md` に、全デッキの勝率と95%区間、席別の勝率、打ち切り率が出る
- [ ] 途中で止めても、終わった卓を飛ばして再開できる

### S4 AI を増やす

search を加えて AI ごとに比べる。特定のデッキが不当に弱く出るときは playbook を書く。

- [ ] レポートに AI ごとの勝率と、AI による勝率の幅が出る
- [ ] search を含むリーグが一晩で終わる探索予算を決めている

### S5 運用

デッキの調整と追加を回し続ける。

- 調整したとき：A/B 形式（第6章）で調整前と比べる。新しいカードが入ったら S2 の手順で足す。
- 上流の kiln-mtg の修正を、ときどきフォークに取り込む。取り込んだあとは、テストとミラー卓の確認を回す。

## 10. 実行環境

ユーザーの PC で動かす。GPU は使わず、効くのは CPU のコア数である。

| 項目 | 内容 |
| --- | --- |
| OS | Linux、または Windows の WSL2 上の Ubuntu（設計側の判断）。Windows でそのまま動くかは S0 で確かめる |
| Rust | リポジトリの `rust-toolchain.toml` が指定する版（現在 1.99.1、edition 2024）。テストには cargo-nextest を使う |
| カードデータ | `kiln data fetch` で Scryfall から取得する。リポジトリには同梱されない |
| 総合ルールの原文 | `docs/_external/` に置く（手順は kiln-mtg の `CLAUDE.md`）。シナリオの条文番号の確認に使う |
| 並列度 | `--threads` はコア数 − 1 程度 |
| 集計ツール | Python 3.12。標準ライブラリと PyYAML 程度にとどめる |
| Claude Code | フォークしたリポジトリで起動する。この設計書は Markdown で書き出し、`docs/` に置く |

## 11. リスクと未決事項

一番大きい不確定要素は、足りないカードの数である。最初の勝率が出るまでの時間は、S1 で数えた不足の数でほぼ決まる。

### リスク

| リスク | 影響 | 対策 |
| --- | --- | --- |
| 足りないカードが多い | 最初の勝率が出るまで時間がかかる | S1 で数を出す。verified になったデッキから先に回す |
| カードの実装の誤り | そのデッキの勝率だけが黙ってずれる | 1枚につき1つ以上のシナリオ。結果がおかしければ試合を再生する |
| AI の偏り | greedy は、コンボや複雑なデッキを弱く操縦するおそれがある | search と比べて AI による幅を出す。必要なら playbook を書く |
| 政治的判断を再現しない | 人間の卓で起きる「強いデッキへの集中攻撃」が起きず、強いデッキの勝率が高めに出る | レポートに注記する |
| エンジン本体の不具合 | ルールの誤りが勝率に出る | kiln のテストとファジングを回す。上流の修正を取り込む |
| 新しいセットの新しい仕組み | エンジンに部品を足す必要がある | そのカードを含むデッキだけ後回しにする |
| kiln-mtg の開発が止まる、または大きく変わる | 上流から修正を取り込めなくなる | フォークの変更はカードと小さな部品にとどめる。MIT/Apache なので、止まっても自分たちで使い続けられる |

### 未決事項

- [ ] 5デッキのリスト（S1 で不足カードの数を出す）
- [ ] 実行する PC の OS と CPU のコア数
- [ ] search の探索予算（S4 で速度と強さを見て決める）
- [ ] リーグの卓の人数。4人を既定とし、5デッキなら5人卓1つも選べるようにする

## 12. 参考資料

どれも kiln-mtg のリポジトリ内の文書である。フォークしたあとは手元の同じパスを読めばよい。

| 資料 | 使うところ |
| --- | --- |
| [kiln-mtg（README）](https://github.com/SeanMcKeen/kiln-mtg) | 全体像、クイックスタート |
| [CLAUDE.md](https://github.com/SeanMcKeen/kiln-mtg/blob/main/CLAUDE.md) | コマンド一覧、規約（第5章） |
| [Agent guide](https://github.com/SeanMcKeen/kiln-mtg/blob/main/docs/agents/AGENT_GUIDE.md) | デッキ評価の流れ、結果の読み方、playbook の書き方 |
| [Experiment Spec](https://github.com/SeanMcKeen/kiln-mtg/blob/main/docs/13%20Simulation/Experiment%20Spec.md) | 実験定義の書き方（第6章・第7章） |
| [Validity & Caveats](https://github.com/SeanMcKeen/kiln-mtg/blob/main/docs/13%20Simulation/Validity%20%26%20Caveats.md) | 結果を歪める要因と対策 |
| [Scenario File Format](https://github.com/SeanMcKeen/kiln-mtg/blob/main/docs/08%20Testing/Scenario%20File%20Format.md) | シナリオテストの書き方（第5章） |
| [Search AI](https://github.com/SeanMcKeen/kiln-mtg/blob/main/docs/14%20Players%20%26%20Policies/D%20-%20Search%20AI.md) | search の予算の決め方（S4） |
| [Playbooks](https://github.com/SeanMcKeen/kiln-mtg/blob/main/docs/14%20Players%20%26%20Policies/B%20-%20Playbooks.md) | デッキ別の方針の書き方（S4） |
| [examples/specs](https://github.com/SeanMcKeen/kiln-mtg/tree/main/examples/specs) | pod、A/B、search の実験定義の例 |
