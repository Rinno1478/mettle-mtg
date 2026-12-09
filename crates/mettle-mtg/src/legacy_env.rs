//! Leftover `KILN_*` environment variables: they are no longer read, so say so.

use std::ffi::OsString;

/// One warning per variable whose name starts with `KILN_`, sorted by name.
pub fn warnings<I: IntoIterator<Item = (OsString, OsString)>>(vars: I) -> Vec<String> {
    let mut names: Vec<String> = vars
        .into_iter()
        .filter_map(|(k, _)| k.into_string().ok())
        .filter(|k| k.starts_with("KILN_"))
        .collect();
    names.sort();
    names.dedup();
    names
        .into_iter()
        .map(|k| {
            let new = format!("METTLE_{}", &k["KILN_".len()..]);
            format!("`{k}` is no longer read; set `{new}` instead")
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(v: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        v.iter().map(|(k, x)| (k.into(), x.into())).collect()
    }

    #[test]
    fn warns_for_each_kiln_variable_naming_the_mettle_one() {
        let w = warnings(vars(&[
            ("KILN_CARD_DB", "a"),
            ("PATH", "b"),
            ("KILN_CACHE_DIR", "c"),
        ]));
        assert_eq!(w.len(), 2);
        assert!(w[0].contains("KILN_CACHE_DIR") && w[0].contains("METTLE_CACHE_DIR"));
        assert!(w[1].contains("KILN_CARD_DB") && w[1].contains("METTLE_CARD_DB"));
    }

    #[test]
    fn no_warning_without_kiln_variables() {
        assert!(warnings(vars(&[("PATH", "b")])).is_empty());
    }
}
