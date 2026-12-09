---
type: plan
status: proposed
tags: [naming, licensing, migration, fork]
updated: 2026-12-09
---

# Mettle への移行 実装計画

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** プロジェクトを Kiln から Mettle に改名し、フォークした時点からの履歴とともに `Rinno1478/mettle-mtg` に移す。ライセンス（MIT OR Apache-2.0）の表示と上流の帰属を整える。

**Architecture:** 上流 `c659902` の中身を一つの取り込みコミットにし、フォーク後の 35 件を同じツリーで積み直したものを新しい main にする。改名は、その上のブランチ `chore/rename-mettle` に、crate の識別子 → 利用者に見える名前 → ライセンス表示 → 文書、の順で積む。ゲームの動きは変えない。E1 の照合とベースラインの比較で、変わっていないことを確かめる。

**Tech Stack:** git、gh、Rust 1.99.1 のワークスペース（cargo、clippy、rustfmt）、Python 3（標準ライブラリだけ、`python -I` で実行）。

**Spec:** `docs/superpowers/specs/2026-12-09-mettle-migration-design.md`（accepted）。

## Global Constraints

- 名前の対応は設計 §4 のとおり。crate の識別子は次の正規表現で置き換える：`\bkiln([-_])(cards|core|data|mtg|parity|playbook|policy|protocol|search|sim|testkit|types)\b` → `mettle\1\2`。計画中の名前 `kiln-tools`、`kiln-library`、`kiln-spec/2`、`kiln-report/2` も `mettle-*` にする。
- **置き換えてはいけないもの**：`kiln-engine`、`kiln_engine`、`kiln-replay/1`、上流の URL `SeanMcKeen/kiln-mtg`（上の正規表現は `kiln-mtg` に当たるので、この URL を必ず除く）、互換読み込みの定数（`kiln-scenario/1`、`kiln-puzzle/1`）、`KILN_` という接頭辞を扱う警告のコード。
- `crates/kiln-engine` は名前も動作も変えない。中身の変更は、依存する crate の識別子（`kiln_cards` → `mettle_cards` など）だけにする。
- 動作を変えない：状態のハッシュ、乱数の種、試合の結果。E1 の照合は 3,740 試合で説明のつかない食い違い 0、ベースラインは試合ごとに一致（Task 6）。
- 記録としての文書は書き換えない（設計 §4.1）。具体的には次のファイル：`docs/10 Decisions/` の ADR-0001〜0015（ADR-0013 は状態と置き換え先へのリンクだけ足す）、`docs/09 Roadmap/Milestones/` のすべて、`docs/superpowers/plans/` のすべて、`docs/superpowers/specs/` の `2026-12-09-architecture-review.md`・`2026-12-09-result-versioning-design.md`・`2026-12-09-engine-recon.md`・`2026-12-09-mettle-migration-design.md`、`docs/05 Card Definitions/Card Definition Spike Results.md`、`docs/07 Interfaces/` の `AI-Agent Integration Research.md`・`MCP Server Tool Catalog.md`・`Python Package.md`・`WASM Build.md`・`Agent-Facing Docs Plan.md`、`docs/14 Players & Policies/C - LLM Live Decisions.md`、ユーザーの設計書 `docs/MTG統率者戦 自動対戦・勝率計測システム 設計書.md`。例外として、改名したノートを指す `[[リンク]]` の行き先だけは、記録の中でも直す。
- vault の文書は frontmatter（`type`、`status`、`tags`、`updated`）を守る。編集したノートは `updated: 2026-12-09` にする。CR の番号を新しく書くなら `docs/_external/cr-lf.txt` で確かめる。
- WotC、Scryfall、MTGJSON の内容（カード名の入った実験の出力を含む）はコミットしない。ユーザーのメールアドレスはどこにも書かない。
- ワークスペースの検査：`cargo test --workspace`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo fmt --all --check`。Windows では cargo が `%USERPROFILE%\.cargo\bin`、gh が `C:\Program Files\GitHub CLI` にあり、PATH に入っていない。Python は `python -I` で実行する。
- コミットはブランチ `chore/rename-mettle` に、タスクごとに行う。メッセージの末尾は `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`。実装者は push しない。push、PR、マージ、GitHub の設定はコントローラーが行う（Task 1、Task 7）。

## Review Focus

- **上流のシナリオをそのまま入れる**：`scenario: kiln-scenario/1` のファイルや、中に `kiln-scenario/1` を含む `puzzle: kiln-puzzle/1` のファイル。期待：改名前と同じに読めて動く。→ Task 3 のテスト。
- **改名前の spec を実行する**：`spec: kiln-spec/1`。期待：止まり、`mettle-spec/1` を名指しするエラーを出す。黙って読まない。→ Task 3 のテスト。
- **シェルに `KILN_CARD_DB` などが残っている**。期待：無視されたことに気づけるよう、`mettle` を起動するたびに、置き換え先の `METTLE_*` を名指しする警告が出る。→ Task 3 のテスト。
- **改名したノートへのリンク**（ADR-0016 のファイル名、スキル）。期待：vault のリンクが改名で新たに切れない。→ Task 5 のリンク検査。
- **機械的な置き換えの巻き添え**：上流の URL、`kiln-engine`、`kiln-replay/1`。期待：残り、golden のリプレイは再生成せずに通る。→ Task 3 の golden の手順と、Task 4・Task 6 の grep。

---

### Task 1: 新しい履歴を作って push し、改名前の基準を取る（コントローラーが行う）

**Files:**
- Commit: `docs/superpowers/specs/2026-12-09-mettle-migration-design.md`、`docs/superpowers/plans/2026-12-09-mettle-migration.md`
- 作るもの（gitignore 済み）：`data/baseline/pre-mettle/`

**Interfaces:**
- Produces: 新しいリポジトリの `main`（取り込みコミット＋積み直した 35 件）、ブランチ `chore/rename-mettle`、改名前のベースライン `data/baseline/pre-mettle/<stem>/games.jsonl`。

- [ ] **Step 1: ローカルの main を旧フォークの main に合わせる**

Run: `git checkout main && git pull --ff-only origin main && git rev-parse HEAD`
Expected: `60277c375dbbd07a5c1a7788b4c8248421489a0b`

- [ ] **Step 2: 取り込みコミットを作る**

`git commit-tree c659902^{tree}` で、親のないコミットを作る。作者の日付（`GIT_AUTHOR_DATE`）と委託者の日付（`GIT_COMMITTER_DATE`）は `c659902` のコミット日付にする。作者は今の git ユーザーにする。メッセージは次のとおり。

```
Import Kiln at SeanMcKeen/kiln-mtg@c659902

This commit holds the source tree of Kiln (https://github.com/SeanMcKeen/kiln-mtg)
at commit c659902979797d30dc4757e8e590414044f365c1 (2026-10-28), by The Kiln
contributors, licensed MIT OR Apache-2.0. Its full history stays in that
repository and in the archived fork Rinno1478/commander-lab. Every later commit
here is a change by the Mettle contributors.

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
```

- [ ] **Step 3: フォーク後の 35 件を積み直す**

`git rev-list --reverse c659902..e595817` の各コミット C について、`git commit-tree C^{tree} -p <直前に作ったコミット>` を、C の作者名・作者メール・作者日付・委託者日付と、元のメッセージ（`git log -1 --format=%B C`）で実行する。結果の先端を `mettle-main` ブランチにする。

- [ ] **Step 4: 積み直しを確かめる**

Run: `git rev-list --count mettle-main` と `git diff --stat 60277c3 mettle-main` と `git log --format='%an %ad %s' --date=short mettle-main | head -3`
Expected: 36 件。差分は空。先頭のメッセージと作者は元の `e595817` と同じ。

- [ ] **Step 5: リモートを切り替えて push する**

Run: `git remote rename origin old-fork`、`git remote add origin git@github.com:Rinno1478/mettle-mtg.git`、`git branch -f main mettle-main`、`git branch -D mettle-main`、`git push -u origin main`
Expected: 新しいリポジトリの main が 36 件になる（`gh repo view Rinno1478/mettle-mtg --json defaultBranchRef` が `main`）。push で CI が走る。ローカルの `feat/foundations` は `old-fork` に push 済みなので消す（`git branch -D feat/foundations`）。

- [ ] **Step 6: 改名のブランチを切り、設計書と計画をコミットする**

Run: `git checkout -b chore/rename-mettle`、二つの文書を add してコミット（`docs: Mettle migration design and plan`）
Expected: `git status --porcelain` が空。

- [ ] **Step 7: 改名前のバイナリでベースラインを取る**

Run: `cargo build --release`、続けて `python -I tools/baseline/capture.py --kiln target/release/kiln --out data/baseline/pre-mettle`
Expected: 終了コード 0。`data/baseline/pre-mettle/build.json` に Step 6 のコミットが入り、`dirty: false`。

---

### Task 2: crate の識別子を改名する

**Files:**
- Move: `crates/kiln-{cards,core,data,mtg,parity,playbook,policy,protocol,search,sim,testkit,types}` → `crates/mettle-*`（`git mv`）
- Modify: ルートの `Cargo.toml`、`Cargo.lock`、`crates/**`（`.rs`、`.toml`、`.snap`、その他の文字列。`crates/kiln-engine` は依存先の識別子だけ）、`.github/workflows/ci.yml`、`tools/**`、`tests/**`、`examples/**` のうち crate 名を含む行

**Interfaces:**
- Consumes: Task 1 のブランチ。
- Produces: ワークスペースの package と Rust のパスが `mettle-*` / `mettle_*` になる。CLI のバイナリ名（`kiln`）、環境変数、形式の ID はまだ変えない（Task 3）。

- [ ] **Step 1: フォルダを移す**

Run: 12 個の crate について `git mv crates/kiln-X crates/mettle-X`
Expected: `ls crates` が `kiln-engine` と `mettle-*` の 12 個。

- [ ] **Step 2: 識別子を置き換える**

Global Constraints の正規表現を、`docs/`、`README.md`、`CLAUDE.md`、`.claude/`、`LICENSE-*` を除くすべての管理下のテキストファイルに当てる。上流の URL `SeanMcKeen/kiln-mtg` は除く。`kiln-mtg` の User-Agent の文字列（`crates/mettle-data/src/fetch.rs`）は、これで `mettle-mtg/` になる。

- [ ] **Step 3: ビルドとテスト**

Run: `cargo build --workspace --all-targets`（`Cargo.lock` が更新される）、`cargo test --workspace`、clippy、fmt
Expected: すべて通る。テストの期待値は変えていない。

- [ ] **Step 4: 残りがないことを確かめる**

Run: `git grep -n -E '\bkiln[-_](cards|core|data|mtg|parity|playbook|policy|protocol|search|sim|testkit|types)\b' -- . ':!docs' ':!README.md' ':!CLAUDE.md' ':!.claude' | grep -v 'SeanMcKeen/kiln-mtg'`
Expected: 出力なし。

- [ ] **Step 5: コミット**

`git add -A` して `rename: kiln-* crates to mettle-* (kiln-engine keeps its name)` でコミットする。

---

### Task 3: 利用者に見える名前（CLI、環境変数、形式の ID、データ、道具、CI）

**Files:**
- Create: `crates/mettle-mtg/src/legacy_env.rs`
- Modify: `crates/mettle-mtg/Cargo.toml`（`[[bin]] name = "mettle"`）、`crates/mettle-mtg/src/main.rs`（clap の `name = "mettle"`、起動時の警告）、`crates/mettle-testkit/src/scenario.rs:35,350`、`crates/mettle-testkit/src/puzzle.rs:23,69-80`、`crates/mettle-protocol/src/{spec.rs:11,report.rs:10,lib.rs:22-38,parse.rs}`、`crates/mettle-sim/src/coverage.rs:257`、`crates/mettle-sim/src/experiment/report.rs`、`crates/**` の `KILN_*` と `kiln <サブコマンド>` を含む文字列とコメント、`tests/{scenarios,scenarios-real,puzzles}/*.yaml`、`examples/{specs,judge}/*.yaml`、`tools/baseline/{capture.py,test_baseline.py,specs/*.yaml}`、`tools/corpus-analysis/README.md`、`.github/workflows/ci.yml`
- Move: `crates/mettle-protocol/schemas/kiln-*.schema.json` → `mettle-*.schema.json`
- Test: `crates/mettle-testkit/tests/scenarios.rs`、`crates/mettle-testkit/src/puzzle.rs`（単体テスト）、`crates/mettle-protocol/src/parse.rs`（単体テスト）、`crates/mettle-mtg/src/legacy_env.rs`（単体テスト）

**Interfaces:**
- Consumes: Task 2 の crate 名。
- Produces: `pub const SCENARIO_FORMAT: &str = "mettle-scenario/1"` と `pub const LEGACY_SCENARIO_FORMAT: &str = "kiln-scenario/1"`（`mettle_testkit::scenario`）。`pub const PUZZLE_FORMAT: &str = "mettle-puzzle/1"` と `pub const LEGACY_PUZZLE_FORMAT: &str = "kiln-puzzle/1"`、`pub fn parse(text: &str, label: &str) -> Result<Puzzle, String>`（`mettle_testkit::puzzle`。`load` はこれを呼ぶ）。`SPEC_VERSION = "mettle-spec/1"`、`REPORT_VERSION = "mettle-report/1"`。`pub fn warnings<I: IntoIterator<Item = (OsString, OsString)>>(vars: I) -> Vec<String>`（`legacy_env`）。CLI のバイナリ `mettle`。環境変数 `METTLE_*`。

- [ ] **Step 1: 失敗するテストを書く**

`crates/mettle-testkit/tests/scenarios.rs` に次の二つを足す。`files()` の最初のファイルの本文で、`scenario: ` の行を書き換えて使う。`pool` は `all_scenarios_pass` と同じ `Arc::new(CardPool::m3_test_set())`。

```rust
#[test]
fn an_upstream_kiln_scenario_header_still_runs() {
    // text = first scenario file with its header line replaced by `scenario: kiln-scenario/1`
    let s = scenario::parse(&text, "alias").unwrap();
    assert!(scenario::run(&s, &pool).is_ok());
}

#[test]
fn an_unknown_scenario_format_is_refused_naming_mettle() {
    // header replaced by `scenario: other/1`
    let s = scenario::parse(&text, "x").unwrap();
    let err = scenario::run(&s, &pool).err().expect("an unknown format must be refused");
    assert!(err.to_string().contains("mettle-scenario/1"));
}
```

`crates/mettle-testkit/src/puzzle.rs` の単体テスト：`tests/puzzles/` の最初のファイルの本文で、`puzzle: ` の行を `puzzle: kiln-puzzle/1` に、中の `scenario: ` の行を `scenario: kiln-scenario/1` にしたものを `parse` すると Ok、`puzzle: kiln-puzzle/2` にしたものは Err で、メッセージに `mettle-puzzle/1` を含む。

`crates/mettle-protocol/src/parse.rs` の単体テスト `a_kiln_spec_is_refused_naming_mettle_spec`：`parse_spec("spec: kiln-spec/1\nname: x\n")` が Err で、`to_string()` が `mettle-spec/1` を含む。

`crates/mettle-mtg/src/legacy_env.rs` の単体テスト：
- `warns_for_each_kiln_variable_naming_the_mettle_one`：入力 `[("KILN_CARD_DB","a"),("PATH","b"),("KILN_CACHE_DIR","c")]` → 2 件。並び順は名前順。1 件目は `KILN_CACHE_DIR` と `METTLE_CACHE_DIR` を、2 件目は `KILN_CARD_DB` と `METTLE_CARD_DB` を含む。
- `no_warning_without_kiln_variables`：`[("PATH","b")]` → 空。

- [ ] **Step 2: 失敗を確かめる**

Run: `cargo test -p mettle-testkit -p mettle-protocol -p mettle-mtg`
Expected: 新しいテストが失敗する（形式の ID がまだ `kiln-*` で、`puzzle::parse` と `legacy_env` がない）。

- [ ] **Step 3: 実装する**

- 形式の ID の定数を新しい名前にする。scenario の `build` と puzzle の `parse` は、現在の ID と `LEGACY_*` の両方を受け付け、どちらでもないときは現在の ID を名指しするエラーにする。spec とレポートには互換を足さない。
- `legacy_env::warnings`：名前が `KILN_` で始まる変数ごとに ``"`KILN_X` is no longer read; set `METTLE_X` instead"`` を返し、名前順に並べる。`main` の最初で `std::env::vars_os()` を渡し、各行を `eprintln!("warning: {w}")` で出す。
- バイナリ名と clap の名前を `mettle` にする。
- 環境変数 `KILN_X` → `METTLE_X` を、`crates/`、`tools/`、`.github/` のすべてで置き換える（`legacy_env.rs` を除く）。
- 文字列とコメントの中のコマンド `kiln <サブコマンド>`（`data`、`deck`、`sim`、`game`、`dev`、`playbook`、`judge` など）を `mettle <サブコマンド>` にする。Coverage Report の生成元の行（`coverage.rs:257`）もこれに含まれる。
- schema のファイルを `git mv` で移し、`lib.rs` のファイル名を直す。
- データの見出し `kiln-scenario/1`、`kiln-puzzle/1`、`kiln-spec/1` を、`tests/`、`examples/`、`tools/baseline/specs/` のすべての YAML で新しい ID にする。
- `tools/baseline/capture.py` の引数 `--kiln` を `--mettle` に、`build.json` のキー `kiln` を `mettle` に変え、`test_baseline.py` を合わせる。
- CI のバイナリのパスを `./target/release/mettle` にする。

- [ ] **Step 4: schema を再生成し、すべてを通す**

Run: `METTLE_BLESS=1 cargo test -p mettle-protocol --test schemas`、続けて `cargo test --workspace`、clippy、fmt、`python -I tools/baseline/test_baseline.py`
Expected: すべて通る。golden のリプレイ（`cargo test -p mettle-sim --test golden`）は、`METTLE_BLESS` なしで通る。

- [ ] **Step 5: 残りを確かめる**

Run: `git grep -n -i kiln -- . ':!docs' ':!README.md' ':!CLAUDE.md' ':!.claude' ':!LICENSE-MIT' ':!crates/kiln-engine'`
Expected: 出てよいのは次だけ。`kiln-engine` / `kiln_engine` の参照、`kiln-replay/1`（golden のファイルとそれを読む箇所）、`LEGACY_*` の定数と Step 1 で足した互換・拒否のテスト、`legacy_env.rs`、上流の URL。

- [ ] **Step 6: コミット**

`rename: CLI, env vars and format ids to mettle; read upstream kiln scenario and puzzle ids` でコミットする。

---

### Task 4: ライセンスと帰属

**Files:**
- Create: `NOTICE`
- Modify: `LICENSE-MIT:3`、`README.md`、`docs/06 Card Data/Legal & Licensing.md`、ルートの `Cargo.toml`（`[workspace.package]`）

**Interfaces:**
- Consumes: Task 3 の CLI 名 `mettle`。
- Produces: 帰属の表示。Task 5 は README を触らない。

- [ ] **Step 1: `LICENSE-MIT`**

3 行目の `Copyright (c) 2026 The Kiln contributors` は残し、その次の行に `Copyright (c) 2026 The Mettle contributors` を足す。ほかは変えない。

- [ ] **Step 2: `NOTICE` を作る**

本文は次のとおり。

```
Mettle
Copyright (c) 2026 The Mettle contributors

Mettle is a fork of Kiln (https://github.com/SeanMcKeen/kiln-mtg).
Kiln is Copyright (c) 2026 The Kiln contributors and is licensed under the
MIT License or the Apache License, Version 2.0, at your option.

The first commit of this repository ("Import Kiln at
SeanMcKeen/kiln-mtg@c659902") holds Kiln's source tree as of commit
c659902979797d30dc4757e8e590414044f365c1 (2026-10-28). Every later commit is
a change by the Mettle contributors; the git history records which files
changed and how.

Mettle is distributed under the same terms: the MIT License (LICENSE-MIT) or
the Apache License, Version 2.0 (LICENSE-APACHE), at your option.

Mettle is not affiliated with or endorsed by the Kiln project. The name
"Kiln" appears only to identify the original work.
```

- [ ] **Step 3: `README.md`**

題名、crate 名、コマンド、スキル名、本文の「Kiln」を Mettle にする。License の節の前に `## Origin` の節を足す。中身は、Kiln（上流へのリンク）のフォークであること、取り込みコミットとそれ以降の変更、`NOTICE` へのリンク、の 3 点。License の節（デュアル）と Legal の節（WotC の Fan Content Policy）は文言を変えない。

- [ ] **Step 4: `Legal & Licensing.md` と `Cargo.toml`**

`Legal & Licensing.md` に、フォークであること・`NOTICE`・取り込みコミットを説明する節を足し、`updated` を更新する。`Cargo.toml` の `[workspace.package]` に `repository = "https://github.com/Rinno1478/mettle-mtg"` を足す。

- [ ] **Step 5: 確かめる**

Run: `git grep -n 'SeanMcKeen/kiln-mtg' -- NOTICE README.md 'docs/06 Card Data/Legal & Licensing.md'` と `head -4 LICENSE-MIT` と `cargo metadata --format-version 1 --no-deps > /dev/null`
Expected: 三つのファイルすべてに上流の URL がある。著作権の行が 2 行ある。cargo metadata が成功する。

- [ ] **Step 6: コミット**

`license: NOTICE and attribution for the Kiln fork; README as Mettle` でコミットする。

---

### Task 5: 文書、ADR、スキル、CLAUDE.md

**Files:**
- Create: `docs/10 Decisions/ADR-0017 Project Name Mettle.md`（`docs/_templates/ADR Template.md` から）、`tools/vault/check_links.py`
- Move: `docs/10 Decisions/ADR-0016 New Engine Core (kiln-core).md` → `ADR-0016 New Engine Core (mettle-core).md`、`.claude/skills/kiln-sim/` → `.claude/skills/mettle-sim/`
- Modify: `docs/10 Decisions/ADR-0013 Project Name.md`（frontmatter の `status: superseded` と、冒頭に置き換え先へのリンク 1 行だけ）、`docs/10 Decisions/ADR Index.md`、`CLAUDE.md`、`docs/06 Card Data/Coverage Report.md`（生成元の行だけ）、`docs/09 Roadmap/Roadmap.md`、`docs/12 Open Questions.md`、`docs/superpowers/specs/2026-12-09-{engine-core-design,foundations-design}.md`、Global Constraints の記録のリストに入らない `docs/` の文書のうち `kiln` を含むものすべて

**Interfaces:**
- Consumes: Task 2〜4 の名前。
- Produces: `python -I tools/vault/check_links.py [docs_dir]`。`[[...]]` の行き先が見つからないリンクを `ファイル<TAB>行き先` の形で名前順に出し、終了コードは常に 0。

- [ ] **Step 1: リンク検査の道具を書き、編集前の結果を取る**

`tools/vault/check_links.py`：`docs/` 以下の `.md` から `[[行き先]]`、`[[行き先|表示]]`、`[[行き先#見出し]]` を拾う。行き先は、`docs/` 以下のどこかに `<行き先>.md`（Obsidian のようにファイル名で解決する）か、`<行き先>`（拡張子付き）がある、またはその相対パスがあれば解決とする。コードブロックの中は読まない。
Run: `python -I tools/vault/check_links.py docs > "$SCRATCH/links-before.txt"`（`$SCRATCH` はセッションの作業用フォルダ）

- [ ] **Step 2: ADR-0017 を書き、ADR-0013 と ADR Index を更新する**

ADR-0017「Project Name: Mettle」（`status: accepted`、`decided: 2026-12-09`、`supersedes: ADR-0013`）の中身：経緯（フォークを独自に続けるため）、候補と外した理由（設計 §2 の 1）、名前の表（設計 §4、`kiln-engine` と `kiln-replay/1` を残すこと、互換読み込み）、2026-12-09 に `mettle-*` の 12 個が crates.io で空いていたこと、「それより前の ADR の `kiln-X` は `mettle-X` と読み替える」こと、リポジトリと NOTICE。ADR Index には ADR-0017 の行を足し、ADR-0013 の行の状態を superseded にし、ADR-0016 のリンクを新しいファイル名にする。

- [ ] **Step 3: ファイル名を変え、リンクを直す**

ADR-0016 とスキルのフォルダを `git mv` する。`[[ADR-0016 New Engine Core (kiln-core)]]` を指すリンクを、記録を含む vault 全体で新しい名前にする。ADR-0016 の本文は、提案中の生きている文書として改名する。スキルは frontmatter の `name: mettle-sim` と本文のコマンドを直す。

- [ ] **Step 4: 生きている文書を改名する**

対象は、記録のリストに入らない `kiln` を含む文書。`CLAUDE.md`、`docs/00 Home.md`、vault の参照メモ、Crate Layout、Roadmap、Open Questions、テンプレート、進行中の二つの設計書がこれにあたる。crate 名・CLI・形式の ID・環境変数を新しい名前にする。本文の「Kiln」は Mettle にするが、上流を指す文はそのまま残す。置き換えたら、各ファイルの差分を読み、事実と合わなくなった文を直す。たとえば Crate Layout の「`kiln-core` と `kiln-cli` は crates.io で使われているので…」は、ADR-0017 の確認結果に合わせて書き直す。`CLAUDE.md` は、名前、`remote origin = https://github.com/Rinno1478/mettle-mtg (public)`、上流と NOTICE への一文、コマンド、環境変数を直す。`Roadmap.md` には「2026-12-09 Mettle に移行（[[ADR-0017 Project Name Mettle]]）」を足す。Coverage Report は、生成元の行を Task 3 の `coverage.rs` が出す文字列と同じにする。編集したノートは `updated: 2026-12-09` にする。

- [ ] **Step 5: 確かめる**

Run: `cargo build --release && ./target/release/mettle dev cr-check`、`python -I tools/vault/check_links.py docs > "$SCRATCH/links-after.txt"`、`git grep -n -i kiln -- CLAUDE.md .claude docs` を記録のリストを除いて実行
Expected: cr-check が通る。links-after の行は、すべて links-before にある（新しく切れたリンクがない）。残る `kiln` は、上流を指す文、ADR-0013・ADR-0017 への言及、`kiln-engine`、`kiln-replay/1`、互換読み込みの説明だけ。

- [ ] **Step 6: コミット**

`docs: rename to Mettle; ADR-0017 supersedes ADR-0013; mettle-sim skill; vault link checker` でコミットする。

---

### Task 6: 全体の確認

**Files:**
- 作るもの（gitignore 済み）：`data/baseline/post-mettle/`

**Interfaces:**
- Consumes: Task 1 の `data/baseline/pre-mettle/`、Task 2〜5 のブランチ。
- Produces: 確認の報告。改名後のベースラインを、これからの基準 `data/baseline/` にする。

- [ ] **Step 1: 検査一式**

Run: `cargo test --workspace`、clippy、fmt、`./target/release/mettle dev cr-check`
Expected: すべて通る。

- [ ] **Step 2: E1 の照合**

Run: `./target/release/mettle dev parity --suite e1 --threads 22`
Expected: 3,740 試合、説明のつかない食い違い 0、KD-1 が 8 件（改名前と同じ）。

- [ ] **Step 3: CI と同じ fuzz**

Run: `./target/release/mettle dev fuzz --games 500 --invariants --views --replay-every 25` と `./target/release/mettle dev fuzz --commander --concede 1 --games 500 --invariants --views --replay-every 25`
Expected: どちらも失敗 0。

- [ ] **Step 4: ベースラインを比べる**

Run: `python -I tools/baseline/capture.py --mettle target/release/mettle --out data/baseline/post-mettle`、続けて四つの stem（`ab-greedy`、`goldfish-greedy`、`pod-greedy`、`pod-search`）ごとに `python -I tools/baseline/compare.py data/baseline/pre-mettle/<stem> data/baseline/post-mettle/<stem>`
Expected: 四つとも終了コード 0（同一）。spec の中身が変わったので `spec_hash` の警告は出てよい。それ以外の違いは、出たら止めて報告する。

- [ ] **Step 5: 名前の残りを最後に確かめる**

Run: `git grep -n -i kiln` から、Global Constraints の記録のリストのファイルを除いて実行する。
Expected: 出てよいのは、Task 3 Step 5 と Task 5 Step 5 で許したものと、`NOTICE`、`README.md` の Origin、`LICENSE-MIT`、`Legal & Licensing.md` の帰属だけ。

- [ ] **Step 6: 基準を入れ替える**

`data/baseline/` 直下の計画 1 のもの（四つの stem と `build.json`）を `data/baseline/plan1/` に移し、`data/baseline/post-mettle/` の中身を `data/baseline/` 直下に移す。どちらも gitignore 済みなので、コミットするものはない。

---

### Task 7: PR、マージ、GitHub の設定、片付け（コントローラーが行う）

- [ ] **Step 1: PR を作る**

この計画の `status` を complete にしてコミットしてから、Run: `git push -u origin chore/rename-mettle`、`gh pr create --repo Rinno1478/mettle-mtg --base main --title "Rename Kiln to Mettle; NOTICE and attribution for the fork"`（本文に、各タスクの要約、確認の結果（照合、ベースライン、fuzz）、`🤖 Generated with [Claude Code](https://claude.com/claude-code)` を入れる）
Expected: CI の四つのジョブ（Linux のテスト、Windows のテスト、fuzz、CR の確認）が通る。

- [ ] **Step 2: マージする**

Run: `gh pr merge --repo Rinno1478/mettle-mtg --merge`、`git checkout main && git pull --ff-only`

- [ ] **Step 3: GitHub の設定**

Run: `gh repo edit Rinno1478/mettle-mtg --description "Mettle: a Commander-first MTG rules engine and AI-vs-AI simulation lab (fork of Kiln)"`。旧フォークは、`gh repo edit Rinno1478/commander-lab --description "Moved to https://github.com/Rinno1478/mettle-mtg"` のあと `gh repo archive Rinno1478/commander-lab --yes`
Expected: 旧フォークが archived・公開のまま、説明文に移転先がある。

- [ ] **Step 4: 片付け**

ローカルの記憶メモ（名前、リモート、次は E2）を更新する。ローカルのリモート `old-fork` は残す。
