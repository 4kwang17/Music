//! `aliases.json`: names that are the same thing in other languages (EN, KR,
//! JP), so search finds them and the interface can show them. The interface
//! applies them (ui/js/aliases.js); no music file is touched.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;

use icu_normalizer::ComposingNormalizerBorrowed;
use serde::{Deserialize, Serialize};

/// One thing's names in each language; at least two of them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Alias {
    pub en: Option<String>,
    pub kr: Option<String>,
    pub jp: Option<String>,
}

impl Alias {
    pub fn names(&self) -> impl Iterator<Item = &String> {
        [&self.en, &self.kr, &self.jp].into_iter().flatten()
    }

    /// The name in `lang` ("en", "kr" or "jp"), if it has one.
    pub fn get(&self, lang: &str) -> Option<&str> {
        match lang {
            "en" => self.en.as_deref(),
            "kr" => self.kr.as_deref(),
            "jp" => self.jp.as_deref(),
            _ => None,
        }
    }
}

/// The aliases as the backend looks names up: a whole name gives its row.
#[derive(Clone, Debug, Default)]
pub struct AliasBook {
    rows: Vec<Alias>,
    by_name: HashMap<String, usize>,
}

impl AliasBook {
    pub fn new(rows: &[Alias]) -> AliasBook {
        let mut by_name = HashMap::new();
        for (i, row) in rows.iter().enumerate() {
            for name in row.names() {
                by_name.entry(name_key(name.trim())).or_insert(i);
            }
        }
        AliasBook { rows: rows.to_vec(), by_name }
    }

    /// The row `name` (as a whole) is in.
    pub fn row(&self, name: &str) -> Option<&Alias> {
        self.by_name.get(&name_key(name.trim())).map(|&i| &self.rows[i])
    }

    pub fn rows(&self) -> &[Alias] {
        &self.rows
    }
}

#[derive(Serialize, Deserialize)]
struct AliasesFile {
    version: u32,
    aliases: Vec<Alias>,
}

/// The aliases in `file`; none when it's missing or can't be read (it's left
/// as it is, so nothing is lost before the next save).
pub fn load(file: &Path) -> Vec<Alias> {
    fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str::<AliasesFile>(&text).ok())
        .map(|f| f.aliases)
        .unwrap_or_default()
}

/// Save `rows` atomically.
pub fn save(file: &Path, rows: &[Alias]) -> io::Result<()> {
    let text = serde_json::to_string_pretty(&AliasesFile { version: 1, aliases: rows.to_vec() })
        .map_err(io::Error::other)?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("json.tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, file)
}

/// The names (as `name_key` gives them) of every row in one list that the
/// other doesn't have: what an edit added, changed or removed.
pub fn touched(old: &[Alias], new: &[Alias]) -> HashSet<String> {
    let key = |row: &Alias| {
        let name = |n: &Option<String>| n.as_deref().map(|n| name_key(n.trim()));
        (name(&row.en), name(&row.kr), name(&row.jp))
    };
    let (old_keys, new_keys): (HashSet<_>, HashSet<_>) = (old.iter().map(key).collect(), new.iter().map(key).collect());
    let mut names = HashSet::new();
    for (row, others) in old.iter().map(|r| (r, &new_keys)).chain(new.iter().map(|r| (r, &old_keys))) {
        if !others.contains(&key(row)) {
            names.extend(row.names().map(|n| name_key(n.trim())));
        }
    }
    names
}

/// A name for comparing: case and Unicode composition don't count.
pub(crate) fn name_key(name: &str) -> String {
    ComposingNormalizerBorrowed::new_nfc().normalize(name).to_lowercase()
}

/// `rows` ready to save: names trimmed, blanks dropped, empty rows dropped;
/// refused when a row has one name or a name is in two rows.
pub fn check(rows: Vec<Alias>) -> Result<Vec<Alias>, String> {
    let clean = |name: Option<String>| name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
    let mut seen = HashMap::new();
    let mut kept = Vec::new();
    for row in rows {
        let row = Alias { en: clean(row.en), kr: clean(row.kr), jp: clean(row.jp) };
        let names: Vec<&String> = row.names().collect();
        match names.as_slice() {
            [] => continue,
            [only] => return Err(format!("Add at least two names to {only}")),
            _ => {}
        }
        for name in names {
            if seen.insert(name_key(name), kept.len()).is_some_and(|other| other != kept.len()) {
                return Err(format!("{name} is already in another alias"));
            }
        }
        kept.push(row);
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use std::collections::HashSet;

    use icu_normalizer::DecomposingNormalizerBorrowed;

    use super::*;

    fn alias(en: Option<&str>, kr: Option<&str>, jp: Option<&str>) -> Alias {
        Alias { en: en.map(Into::into), kr: kr.map(Into::into), jp: jp.map(Into::into) }
    }

    fn nfd(text: &str) -> String {
        DecomposingNormalizerBorrowed::new_nfd().normalize(text).into_owned()
    }

    #[test]
    fn aliases_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config/aliases.json");
        let rows = vec![alias(Some("Hatsune Miku"), Some("하츠네 미쿠"), Some("初音ミク"))];
        save(&file, &rows).unwrap();
        assert_eq!(load(&file), rows);
        let json: serde_json::Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(json["version"], 1);
        assert_eq!(json["aliases"][0]["jp"], "初音ミク");
        assert!(!file.with_extension("json.tmp").exists());
    }

    #[test]
    fn a_damaged_or_missing_file_is_no_aliases_and_left_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("aliases.json");
        fs::write(&file, "{oops").unwrap();
        assert_eq!(load(&file), vec![]);
        assert_eq!(fs::read_to_string(&file).unwrap(), "{oops");
        assert_eq!(load(&dir.path().join("missing.json")), vec![]);
    }

    #[test]
    fn check_trims_drops_empty_rows_and_refuses_one_name() {
        let rows = vec![alias(Some("  Yorushika "), Some(" "), Some("ヨルシカ")), alias(None, Some(""), None)];
        assert_eq!(check(rows).unwrap(), vec![alias(Some("Yorushika"), None, Some("ヨルシカ"))]);
        assert_eq!(check(vec![alias(Some("Ui"), None, None)]), Err("Add at least two names to Ui".into()));
    }

    #[test]
    fn check_refuses_a_name_in_two_rows_whatever_its_case_or_form() {
        let rows = vec![
            alias(Some("Hatsune Miku"), Some("하츠네 미쿠"), None),
            alias(Some("HATSUNE MIKU"), None, Some("初音ミク")),
        ];
        assert_eq!(check(rows), Err("HATSUNE MIKU is already in another alias".into()));
        let decomposed = nfd("하츠네 미쿠");
        let rows = vec![alias(Some("A"), Some("하츠네 미쿠"), None), alias(Some("B"), Some(&decomposed), None)];
        assert!(check(rows).is_err());
    }

    #[test]
    fn unchanged_rows_touch_nothing() {
        let old = vec![alias(Some("Yorushika"), Some("요루시카"), Some("ヨルシカ")), alias(Some("Snow Country"), Some("설국"), None)];
        let new = vec![alias(Some(" Snow Country"), Some("설국 "), None), alias(Some("YORUSHIKA"), Some("요루시카"), Some("ヨルシカ"))];
        assert!(touched(&old, &new).is_empty());
    }

    #[test]
    fn a_changed_row_touches_its_old_and_new_names() {
        let old = vec![alias(Some("Snow Country"), Some("설국"), None), alias(Some("Gone"), Some("간"), None)];
        let new = vec![alias(Some("Snow Country"), Some("설국"), Some("雪国")), alias(Some("Added"), Some("추가"), None)];
        let keys = touched(&old, &new);
        let want: HashSet<String> =
            ["snow country", "설국", "雪国", "gone", "간", "added", "추가"].iter().map(|k| k.to_string()).collect();
        assert_eq!(keys, want);
    }
}
