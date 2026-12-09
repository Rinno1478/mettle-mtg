---
type: design
status: accepted
tags: [naming, licensing, migration, fork]
updated: 2026-12-09
---

# Mettle への移行 設計

フォーク（`Rinno1478/commander-lab`、上流は `SeanMcKeen/kiln-mtg`）を、新しい名前 **Mettle** で新しいリポジトリ `https://github.com/Rinno1478/mettle-mtg` に移す。エンジンの計画 E2 に入る前に行う。

## 1. 背景と目的

2026-12-09 に、上流のコードはもう取り込まない（カード定義とシナリオは取り込める形を保つ）と決めた。フォークはこれから独自のプロジェクトとして進むので、名前とリポジトリを分ける。目的は次の三つである。

- プロジェクトの名前を Kiln から Mettle に変え、上流と区別できるようにする。
- フォークした後の履歴を新しいリポジトリに持っていき、上流から受け取ったものとの境目をはっきりさせる。
- MIT OR Apache-2.0 のデュアルライセンスを守ったまま引き継ぎ、上流の帰属を正しく示す。

## 2. ユーザーが決めたこと（2026-12-09）

1. 名前は **Mettle**（「腕試し（test of mettle）」と metal を掛けた語）。Assay・Athanor・Cupel は、AI や LLM の評価の道具が既に使っていて、`〇〇-core` が crates.io で使われているため外した。`mettle-*` の crate 名 12 個はすべて空いていた（2026-12-09 に確認、公開はしない）。
2. リポジトリは `Rinno1478/mettle-mtg`（公開、空の状態で作成済み）。
3. 残すものはすべて改名する。`kiln-engine` だけは、乗り換え（計画 E6）で消すまで名前を変えない。
4. 履歴はフォークした時点から持っていく（最初は「すべて」としたが、同じ日にユーザーが「最新の状態から、またはフォークした時点から」に変えた。フォークした時点からを選んだ）。
5. ライセンスは MIT と Apache-2.0 のデュアルを引き継ぐ。
6. PR #1 はフォークの main にマージ済み（`60277c3`）。移行はこの main の中身から始める。
7. 旧フォーク `Rinno1478/commander-lab` は、移行後に公開のままアーカイブする（§7 の手順 5）。

## 3. 方式

| 方式 | 内容 | 判断 |
|---|---|---|
| **A** | 上流の最後のコミット `c659902` の中身を一つの「取り込み」コミットにし、その上にフォーク後の 35 件を同じ中身・作者・日付・メッセージで積み直す。改名はさらにその上に積むコミットで行う | **採用** |
| B | 今の状態だけを一つのコミットにする | 外す。こちらの作業（計画 1、E1）の経緯が消え、上流から受け取ったものとこちらの変更の境目も見えなくなる |
| C | 上流の履歴もすべて持っていく | 外す。ユーザーが要らないとした |
| D | `git filter-repo` で履歴ごと名前を書き換える | 外す。過去のコミットの中身が当時と変わってしまう |

A では、`git diff <取り込みコミット> HEAD` が、こちらが上流のファイルに加えた変更のすべてになる。これは、Apache-2.0 §4(b) の「変更したことの告知」を裏付ける。積み直しは、パッチを当て直すのではなく、各コミットのツリーをそのまま使う（`git commit-tree`）ので、中身は元と完全に同じになる。積み直した先端のツリーは、`60277c3` のツリーと一致しなければならない。PR #1 のマージコミットは積み直さない（ツリーはブランチの先端と同じ）。上流の全履歴は、上流のリポジトリとアーカイブした旧フォークに残る。crate のフォルダは `git mv` で移すので、`git log --follow` で改名前の履歴もたどれる。

## 4. 名前の対応

| 対象 | 今 | 移行後 |
|---|---|---|
| ワークスペースの crate | `kiln-cards`、`kiln-core`、`kiln-data`、`kiln-mtg`、`kiln-parity`、`kiln-playbook`、`kiln-policy`、`kiln-protocol`、`kiln-search`、`kiln-sim`、`kiln-testkit`、`kiln-types` | `mettle-*`（同じ後ろの部分）。フォルダも `crates/mettle-*` に移す |
| Rust のパス | `kiln_cards::…` など | `mettle_cards::…` など |
| CLI | `kiln`（crate `kiln-mtg`） | `mettle`（crate `mettle-mtg`） |
| 環境変数 | `KILN_BLESS`、`KILN_CARD_DB`、`KILN_CACHE_DIR`、`KILN_TRACE`、`KILN_ROOT`、`KILN_GREEDY_GAMES`、`KILN_CR_PATH` | `METTLE_*`。古い名前は読まない |
| 形式の ID | `kiln-scenario/1`、`kiln-puzzle/1`、`kiln-spec/1`、`kiln-report/1` と、`crates/kiln-protocol/schemas/kiln-*.schema.json` | `mettle-*`。書き出すのは常に新しい名前 |
| 読み込みの互換 | — | `kiln-scenario/1` と `kiln-puzzle/1` も同じ形式として読む（上流のシナリオを取り込めるように）。spec・レポート・試合の記録は古い ID を読まない。計画 3 で作り直し、v1 を読まなくなるため |
| スキル | `.claude/skills/kiln-sim` | `.claude/skills/mettle-sim` |
| Scryfall に送る User-Agent | `kiln-mtg/…` | `mettle-mtg/…` |
| 計画中の crate・形式 | `kiln-tools`、`kiln-library`、`kiln-spec/2`、`kiln-report/2` | `mettle-tools`、`mettle-library`、`mettle-spec/2`、`mettle-report/2` |

### 4.1 変えないもの

- **`kiln-engine`**：crate 名、リプレイ形式 `kiln-replay/1`（golden のリプレイを含む）、動作。ソースには、コンパイルに要る機械的な変更（依存する crate のパス）と、メッセージ中のコマンド名（`kiln data build` → `mettle data build`）だけを入れる。
- **カード DB**：マジックバイト `MTGCARDB`、置き場所 `data/cache`。どちらも名前を含まない。
- **ゲームの結果**：状態のハッシュや乱数の種に名前の文字列は入っていない（確認済み）。改名で変わる出力は、名前の文字列だけである。
- **記録としての文書**：承認済み・置き換え済みの ADR（0001〜0015）、完了した計画、調査メモ、アーキテクチャのレビュー、置き換えられた設計書、ユーザーの設計書。これらは、当時の名前で起きたことの記録として書き換えない。読み替えは新しい ADR（§6）に書く。

## 5. ライセンスと帰属

上流は `MIT OR Apache-2.0` で、`LICENSE-MIT` に「Copyright (c) 2026 The Kiln contributors」がある。ソースファイルにはライセンスのヘッダーも SPDX の行もなく、NOTICE ファイルもない（確認済み）。

| 項目 | 対応 | 根拠 |
|---|---|---|
| `LICENSE-MIT` | 上流の行を残し、その下に「Copyright (c) 2026 The Mettle contributors」を足す | MIT は著作権表示と許諾表示を残すことを求める |
| `LICENSE-APACHE` | 変えない（標準の全文） | — |
| `NOTICE`（新規） | Mettle が Kiln（リンク付き）のフォークであること、Kiln の著作権とライセンス、取り込みコミット（上流の `SeanMcKeen/kiln-mtg@c659902`、2026-10-28 の中身）より後は Mettle の貢献者が変更したこと（変更の内容は git の履歴に残っていること）、Kiln とは無関係で推奨も受けていないことを書く | Apache-2.0 §4(b)（変更したファイルの告知）、§4(c)（著作権表示の保持）、§6（商標の許諾はない）。上流に NOTICE はないので §4(d) の義務はないが、派生を記録するために置く |
| `README.md` | 名前を変え、「Kiln のフォーク」であることと上流へのリンクを書く。License の節（デュアル）と Legal の節（WotC の Fan Content Policy）は残す | 新しいリポジトリは GitHub 上のフォークではないので、「forked from」の表示が出ない。帰属は README と NOTICE で示す |
| `docs/06 Card Data/Legal & Licensing.md` | フォークであることと NOTICE について 1 節足す | 生きている文書 |
| `Cargo.toml` | `[workspace.package]` に `repository = "https://github.com/Rinno1478/mettle-mtg"` を足す。`license` と `publish = false` はそのまま | — |
| 「Kiln」という名前 | 自分たちの名前としては使わない。上流を示すときだけ使う | Apache-2.0 §6 |
| 依存ライブラリ | 変化なし（すべて許容的なライセンス） | — |
| カードデータ | 方針は変えない（WotC・Scryfall・MTGJSON の内容はコミットしない） | ADR-0002 |

## 6. 文書

- **新しい ADR-0017「Project Name: Mettle」**：ADR-0013 を置き換える。名前の対応（§4）、残す名前（`kiln-engine`、`kiln-replay/1`）、読み込みの互換、確認した crate 名を書く。「それより前の ADR の `kiln-X` は `mettle-X` と読み替える」とも書く。ADR-0013 は状態を superseded にし、ADR-0017 へのリンクを足す。ADR Index も更新する。
- **改名する生きている文書**：`README.md`、`CLAUDE.md`（名前、リモート、コマンド、環境変数）、`docs/00 Home.md`、vault の参照メモ（01〜08、13、14）、Crate Layout、Roadmap、Open Questions、ADR-0016（提案中で、まだ生きている）、進行中の設計書（engine-core design、foundations design）。編集したメモは `updated` を更新する。Coverage Report は、生成元を示す行のコマンド名だけを直す。作り直すと、カード DB の違いで数字まで変わりうるためである。直した行は、改名後のコードが出力する行と同じになる。
- **ローカルの記憶メモ**：名前とリモートを更新する。

## 7. 手順

1. **履歴を作って push**：§3 の方式 A で、取り込みコミットと積み直した 35 件からなる main を作り、新しいリポジトリに push する。`origin` を `git@github.com:Rinno1478/mettle-mtg.git` に変え、旧フォークは `old-fork` という名前のリモートとして残す。ローカルのフォルダ名 `commander-lab` は変えない（Claude の記憶がフォルダのパスに紐づいているため）。
2. **改名のブランチ**：新しいリポジトリで `chore/rename-mettle` を切り、§4〜§6 を行う。crate のフォルダは `git mv` で移す。
3. **確認**（§8）。
4. **PR を作ってマージ**：新しいリポジトリに PR を作り、CI が通ったら main にマージする。計画の区切りなので、push は許可されている。
5. **GitHub の設定**：新しいリポジトリの説明文を設定する。旧フォーク `Rinno1478/commander-lab` は、説明文に移転先を書いてアーカイブする（読み取り専用。あとで戻せる。ユーザーが 2026-12-09 に承認）。公開のままにする。公開リポジトリのフォークを非公開にするには、先にフォークの網から外す（元に戻せない）必要があるため、ユーザーはアーカイブだけを選んだ。

## 8. 確認

- `cargo build`、`cargo test --workspace`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo fmt --all --check`、`mettle dev cr-check`。
- JSON Schema はファイル名が変わるので、`METTLE_BLESS=1` で再生成する。insta のスナップショットも、名前だけが変わったものは再生成する。golden のリプレイ（`kiln-replay/1`）は再生成せずに通ること。
- `mettle dev parity --suite e1`：3,740 試合で、説明のつかない食い違いが 0（改名前と同じ）であること。
- CI と同じ fuzz（`--games 500 --invariants --views --replay-every 25`、`--commander --concede 1` も）。
- ベースライン：改名後のバイナリで取り直し、改名前のベースラインと、名前を読み替えたうえで（`kiln-*` の形式 ID とコマンド名を `mettle-*` に置き換えて）比べる。名前以外がすべて一致すること。そのあと、改名後のものを新しい基準にする。
- `git grep -i kiln` の残りが、許した場所だけであること。許すのは、`kiln-engine` とその中身、`kiln-replay/1`、互換読み込みのコード、記録としての文書、帰属（README、NOTICE、LICENSE-MIT、Legal & Licensing）、ADR-0013 と ADR-0017。
- 新しいリポジトリで CI が通ること。

## 9. 範囲外

- `actions/checkout` を v5 に上げること（Node 20 の警告への対応。別に行う）。
- crates.io への公開（`publish = false` のまま）。
- 取り込みコミットより前の履歴（上流のリポジトリと旧フォークに残る）。

## 10. 作る人に任せること

- README と NOTICE の文面。
- 互換読み込みの実装の仕方（形式 ID を確かめている箇所は `mettle-testkit` の scenario・puzzle）。
- ベースラインを比べるときの名前の読み替えの方法（`compare.py` にオプションを足すか、一度だけのスクリプトにするか）。
- コミットの分け方。

## Sources

- MIT License、Apache License 2.0（リポジトリの `LICENSE-MIT`、`LICENSE-APACHE`）
- [crates.io](https://crates.io/)（2026-12-09 に `mettle-*` の 12 個が空いていることを確認）
- [[ADR-0013 Project Name]]、[[ADR-0002 Licensing and Card Data Distribution]]、[[Legal & Licensing]]
