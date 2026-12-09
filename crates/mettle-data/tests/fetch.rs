//! Bulk-index decisions of `mettle data fetch` (no network).

use std::path::PathBuf;

use mettle_data::fetch::{FetchError, choose_download, find_cached};

const FIXTURE: &str = include_str!("../../../tests/fixtures/scryfall-bulk-index.json");

fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mettle-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    dir
}

#[test]
fn jsonl_entry_without_download_uri_is_used() {
    let d = choose_download(FIXTURE, "oracle_cards").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(d.url, "https://example.invalid/oracle-cards.jsonl.gz");
    assert_eq!(d.file_name, "oracle_cards.jsonl.gz");
    assert_eq!(d.updated_at, "2026-12-08T10:00:00+00:00");
}

#[test]
fn json_only_entry_falls_back_to_download_uri() {
    let d = choose_download(FIXTURE, "rulings").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(d.file_name, "rulings.json");
}

#[test]
fn entry_without_any_uri_is_an_index_error() {
    let index = r#"{"object":"list","data":[{"object":"bulk_data","type":"oracle_cards","updated_at":"2026-12-08T10:00:00+00:00"}]}"#;
    assert!(
        matches!(choose_download(index, "oracle_cards"), Err(FetchError::Index(m)) if m.contains("oracle_cards"))
    );
}

#[test]
fn unknown_kind_is_an_error() {
    assert!(matches!(
        choose_download(FIXTURE, "nope"),
        Err(FetchError::UnknownKind(_))
    ));
}

#[test]
fn cached_gzip_jsonl_is_found() {
    let dir = scratch_dir("fetch-cached");
    std::fs::write(dir.join("oracle_cards.jsonl.gz"), b"x").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        find_cached(&dir, "oracle_cards"),
        Some(dir.join("oracle_cards.jsonl.gz"))
    );
}
