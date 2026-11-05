//! Edit aliases…' state (aliasdialog.js): every alias as a row of EN / KR / JP
//! names. Nothing changes until Save; problems show on their row and keep
//! Save off.

use music_backend::aliases::Alias;
use music_backend::view::naming::{DialogEntry, Lang, dialog_problems, find_name, row_matches, script_column};

pub struct AliasRow {
    /// Its own number, so its fields keep their state when rows are added, deleted or hidden.
    pub uid: u64,
    /// As typed, by `Lang::ALL`'s order.
    pub texts: [String; 3],
    /// Added now (shown on top; checked after the saved rows).
    pub fresh: bool,
}

impl AliasRow {
    fn of(alias: &Alias, fresh: bool) -> AliasRow {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let uid = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        AliasRow { uid, texts: Lang::ALL.map(|lang| lang.of(alias).unwrap_or("").to_string()), fresh }
    }

    /// The row as an alias: names trimmed, blanks as none.
    pub fn alias(&self) -> Alias {
        let mut alias = Alias::default();
        for (i, lang) in Lang::ALL.into_iter().enumerate() {
            let text = self.texts[i].trim();
            lang.set(&mut alias, (!text.is_empty()).then(|| text.to_string()));
        }
        alias
    }
}

pub struct AliasEditor {
    pub rows: Vec<AliasRow>,
    pub search: String,
    pub problems: Vec<Option<String>>,
    pub status: String,
    pub saving: bool,
    /// Put the keyboard in this row's field (row, column) at the next frame, and bring it into view.
    pub focus: Option<(usize, usize)>,
    /// Put the keyboard in the search field (on opening).
    pub focus_search: bool,
    /// The library's names (as tagged), offered under the fields.
    pub names: Vec<String>,
}

impl AliasEditor {
    /// Open with the saved `rows`; with `focus_name`, at its row, or a new row holding it.
    pub fn open(rows: &[Alias], focus_name: Option<&str>, names: Vec<String>) -> AliasEditor {
        let mut editor = AliasEditor {
            rows: rows.iter().map(|a| AliasRow::of(a, false)).collect(),
            search: String::new(),
            problems: Vec::new(),
            status: String::new(),
            saving: false,
            focus: None,
            focus_search: true,
            names,
        };
        editor.check();
        if let Some(name) = focus_name {
            match find_name(rows, name) {
                Some(at) => editor.focus = Some((at.row, column(at.lang))),
                None => {
                    let lang = script_column(name);
                    let mut alias = Alias::default();
                    lang.set(&mut alias, Some(name.to_string()));
                    // The focus goes to the first other column.
                    let other = Lang::ALL.into_iter().position(|l| l != lang).unwrap_or(0);
                    editor.add(&alias, other);
                }
            }
            editor.focus_search = false;
        }
        editor
    }

    /// Mark each row's problem; Save waits until there are none. A change clears the status.
    pub fn check(&mut self) {
        let entries: Vec<DialogEntry> = self.rows.iter().map(|r| DialogEntry { alias: r.alias(), fresh: r.fresh }).collect();
        self.problems = dialog_problems(&entries);
        self.status.clear();
    }

    pub fn can_save(&self) -> bool {
        !self.saving && self.problems.iter().all(Option::is_none)
    }

    /// Whether row `i` shows under the search.
    pub fn visible(&self, i: usize) -> bool {
        self.rows.get(i).is_some_and(|r| row_matches(&r.alias(), &self.search))
    }

    /// A new row on top, `alias` in it, the keyboard in column `focus`; the search is cleared.
    pub fn add(&mut self, alias: &Alias, focus: usize) {
        self.search.clear();
        self.rows.insert(0, AliasRow::of(alias, true));
        self.check();
        self.focus = Some((0, focus));
    }

    /// Delete row `i`; the keyboard goes to the row now in its place, or the one above.
    pub fn remove(&mut self, i: usize) {
        if i >= self.rows.len() {
            return;
        }
        self.rows.remove(i);
        self.check();
        self.focus = (!self.rows.is_empty()).then(|| (i.min(self.rows.len() - 1), 0));
    }

    /// The rows to save: the ones with any name.
    pub fn values(&self) -> Vec<Alias> {
        self.rows.iter().filter(|r| r.texts.iter().any(|t| !t.trim().is_empty())).map(AliasRow::alias).collect()
    }

    /// Save started.
    pub fn start_saving(&mut self) {
        self.saving = true;
        self.status = "Saving…".into();
    }

    /// Save failed: why, and Save is back.
    pub fn save_failed(&mut self, error: &str) {
        self.saving = false;
        self.status = if error.is_empty() { "Couldn't save the aliases".into() } else { error.to_string() };
    }
}

fn column(lang: Lang) -> usize {
    Lang::ALL.into_iter().position(|l| l == lang).unwrap_or(0)
}

/// The names Edit aliases offers (main.js aliasDialog suggestions): the library's titles,
/// albums, genres and artists as tagged, each once, A–Z.
pub fn library_names(tracks: &[music_backend::backend::TrackDto]) -> Vec<String> {
    use music_backend::view::groups::split_artists;
    let mut names = std::collections::BTreeSet::new();
    for t in tracks {
        names.insert(t.title.clone());
        names.extend([&t.album, &t.genre].into_iter().flatten().cloned());
        for credit in [&t.artist, &t.album_artist].into_iter().flatten() {
            names.extend(split_artists(credit));
        }
    }
    names.into_iter().filter(|n| !n.trim().is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alias(en: &str, kr: &str, jp: &str) -> Alias {
        let name = |s: &str| (!s.is_empty()).then(|| s.to_string());
        Alias { en: name(en), kr: name(kr), jp: name(jp) }
    }

    #[test]
    fn alias_editor_matches_aliasdialog_js() {
        let saved = vec![alias("Rain", "비", ""), alias("Sky", "하늘", "")];
        let mut editor = AliasEditor::open(&saved, None, Vec::new());
        assert!(editor.focus_search);
        assert!(editor.can_save());
        assert_eq!(editor.values(), saved);

        // The search shows the rows holding it.
        editor.search = "하".into();
        assert!(!editor.visible(0));
        assert!(editor.visible(1));

        // A new row goes on top and clears the search; a name a saved row has flags it.
        editor.add(&Alias::default(), 0);
        assert_eq!(editor.search, "");
        assert_eq!(editor.focus, Some((0, 0)));
        editor.rows[0].texts[0] = "Rain".into();
        editor.rows[0].texts[2] = "雨".into();
        editor.check();
        assert!(editor.problems[0].is_some(), "{:?}", editor.problems);
        assert!(editor.problems[1].is_none(), "the saved row keeps its name");
        assert!(!editor.can_save());
        editor.rows[0].texts[0] = "Drizzle".into();
        editor.check();
        assert!(editor.can_save());

        // A blank row isn't saved; deleting moves the keyboard to the row in its place.
        editor.add(&Alias::default(), 1);
        assert_eq!(editor.values().len(), 3);
        editor.remove(2);
        assert_eq!(editor.rows.len(), 3);
        assert_eq!(editor.focus, Some((2, 0)));
        editor.remove(2);
        assert_eq!(editor.focus, Some((1, 0)), "the last row: the one above");

        editor.start_saving();
        assert_eq!(editor.status, "Saving…");
        assert!(!editor.can_save());
        editor.save_failed("");
        assert_eq!(editor.status, "Couldn't save the aliases");
        assert!(editor.can_save());
    }

    #[test]
    fn opening_at_a_name() {
        let saved = vec![alias("Rain", "비", ""), alias("Sky", "하늘", "")];
        let editor = AliasEditor::open(&saved, Some("하늘"), Vec::new());
        assert_eq!(editor.focus, Some((1, 1)));
        assert!(!editor.focus_search);
        // A name no alias has: a new row on top holding it in its script's column, the
        // keyboard in the first other column.
        let editor = AliasEditor::open(&saved, Some("夕焼け"), Vec::new());
        assert_eq!(editor.rows[0].texts, ["".to_string(), "".to_string(), "夕焼け".to_string()]);
        assert_eq!(editor.focus, Some((0, 0)));
        let editor = AliasEditor::open(&saved, Some("Dusk"), Vec::new());
        assert_eq!(editor.focus, Some((0, 1)));
    }
}
