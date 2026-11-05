//! Names through aliases (aliases.js): a thing's names in English, Korean and
//! Japanese. A whole name in a row shows in the chosen language and merges
//! with the row's other names; search finds a song by every name of every row
//! that appears in its tags. Also the Edit aliases dialog's and Edit song's
//! alias helpers.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::aliases::Alias;
use crate::backend::TrackDto;
use crate::settings::Language;
use crate::view::groups::{Naming, credit_parts, non_blank, split_artists};
use crate::view::text::{format_count, name_key};

/// A language names show in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Kr,
    Jp,
}

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::En, Lang::Kr, Lang::Jp];

    /// The row's name in this language, trimmed, if it has one.
    pub fn of(self, alias: &Alias) -> Option<&str> {
        let name = match self {
            Lang::En => &alias.en,
            Lang::Kr => &alias.kr,
            Lang::Jp => &alias.jp,
        };
        non_blank(name.as_deref())
    }

    pub fn set(self, alias: &mut Alias, name: Option<String>) {
        match self {
            Lang::En => alias.en = name,
            Lang::Kr => alias.kr = name,
            Lang::Jp => alias.jp = name,
        }
    }
}

/// The setting, or for `System` the system's language (`system`: its
/// preferred languages as BCP 47 tags, first first).
pub fn resolve_language(setting: Language, system: &[String]) -> Lang {
    match setting {
        Language::En => Lang::En,
        Language::Kr => Lang::Kr,
        Language::Jp => Lang::Jp,
        Language::System => {
            let first = system.first().map(|tag| tag.to_lowercase()).unwrap_or_default();
            if first.starts_with("ko") {
                Lang::Kr
            } else if first.starts_with("ja") {
                Lang::Jp
            } else {
                Lang::En
            }
        }
    }
}

/// The column a name's script suggests: Hangul → Kr, kana or Han → Jp, else En.
pub fn script_column(name: &str) -> Lang {
    if name.chars().any(is_hangul) {
        Lang::Kr
    } else if name.chars().any(|c| is_kana(c) || is_han(c)) {
        Lang::Jp
    } else {
        Lang::En
    }
}

fn is_hangul(c: char) -> bool {
    matches!(c, '\u{1100}'..='\u{11FF}' | '\u{3131}'..='\u{318E}' | '\u{A960}'..='\u{A97F}' | '\u{AC00}'..='\u{D7AF}' | '\u{D7B0}'..='\u{D7FF}' | '\u{FFA0}'..='\u{FFDC}')
}

/// Hiragana and Katakana (not the prolonged sound mark or the middle dot, which every script shares).
fn is_kana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{309F}' | '\u{30A1}'..='\u{30FA}' | '\u{30FD}'..='\u{30FF}' | '\u{31F0}'..='\u{31FF}' | '\u{32D0}'..='\u{32FE}' | '\u{3300}'..='\u{3357}' | '\u{FF66}'..='\u{FF6F}' | '\u{FF71}'..='\u{FF9D}')
}

fn is_han(c: char) -> bool {
    matches!(c, '\u{2E80}'..='\u{2FD5}' | '\u{3005}' | '\u{3007}' | '\u{3021}'..='\u{3029}' | '\u{3038}'..='\u{303B}' | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{3FFFF}')
}

/// Scripts written without spaces between words: their names match anywhere in a text.
fn unspaced(text: &str) -> bool {
    text.chars().any(|c| is_hangul(c) || is_kana(c) || is_han(c))
}

/// The row's names, trimmed, in column order (en, kr, jp).
fn names_of(alias: &Alias) -> Vec<String> {
    Lang::ALL.iter().filter_map(|lang| lang.of(alias)).map(str::to_string).collect()
}

/// Whether `key` (a name key) is in `text` (a name key): anywhere for CJK and
/// Hangul names (`anywhere`), else as whole words (no letter or digit on either side).
fn name_in(key: &str, anywhere: bool, text: &str) -> bool {
    if key.is_empty() {
        return false;
    }
    if anywhere {
        return text.contains(key);
    }
    text.match_indices(key).any(|(at, found)| {
        let before = text[..at].chars().next_back();
        let after = text[at + found.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

/// The rows ready to look names up in.
pub struct AliasIndex {
    entries: Vec<IndexEntry>,
    /// A name's key → the first row holding it.
    by_name: HashMap<String, usize>,
    /// Where alias_words looks, so a text is checked only against names that could be in it:
    /// whole-word names by their first word, names found anywhere by their first character,
    /// and the rest (starting with neither) always. Each holds (row, name) pairs.
    by_first_word: HashMap<String, Vec<(usize, usize)>>,
    by_first_char: HashMap<char, Vec<(usize, usize)>>,
    always: Vec<(usize, usize)>,
}

/// The runs of letters and digits in `text`: the words a whole-word name can start at.
fn words_of(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty())
}

struct IndexEntry {
    row: Alias,
    names: Vec<String>,
    /// Each name's key, and whether it's in a script written without spaces (found anywhere).
    matchers: Vec<(String, bool)>,
    /// What the row's names merge under, made of its names, whatever its place.
    key: String,
}

impl AliasIndex {
    pub fn new(rows: &[Alias]) -> AliasIndex {
        let mut by_name = HashMap::new();
        let entries: Vec<IndexEntry> = rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let names = names_of(row);
                for name in &names {
                    by_name.entry(name_key(name)).or_insert(i);
                }
                let mut keys: Vec<String> = names.iter().map(|n| name_key(n)).collect::<HashSet<_>>().into_iter().collect();
                keys.sort();
                let matchers = names.iter().map(|n| name_key(n)).map(|k| { let anywhere = unspaced(&k); (k, anywhere) }).collect();
                IndexEntry { row: row.clone(), names, matchers, key: format!("alias:{}", keys.join("\u{1}")) }
            })
            .collect();
        let (mut by_first_word, mut by_first_char, mut always) = (HashMap::new(), HashMap::new(), Vec::new());
        for (row, entry) in entries.iter().enumerate() {
            for (name, (key, anywhere)) in entry.matchers.iter().enumerate() {
                let first = key.chars().next();
                if *anywhere && let Some(first) = first {
                    by_first_char.entry(first).or_insert_with(Vec::new).push((row, name));
                } else if first.is_some_and(char::is_alphanumeric) {
                    let word = words_of(key).next().expect("starts with a letter or digit").to_string();
                    by_first_word.entry(word).or_insert_with(Vec::new).push((row, name));
                } else {
                    always.push((row, name));
                }
            }
        }
        AliasIndex { entries, by_name, by_first_word, by_first_char, always }
    }

    /// The row holding `name` as a whole name.
    fn row_of(&self, name: &str) -> Option<&IndexEntry> {
        let name = non_blank(Some(name))?;
        self.by_name.get(&name_key(name)).map(|&i| &self.entries[i])
    }
}

/// `text` in `lang` when it's a whole name in a row that has one in `lang`; else as it is.
pub fn shown_name(index: &AliasIndex, text: Option<&str>, lang: Lang) -> Option<String> {
    let text = text?;
    let shown = index.row_of(text).and_then(|entry| lang.of(&entry.row));
    Some(shown.unwrap_or(text).to_string())
}

/// A credit with each artist shown in `lang`, in order, as a comma-separated list
/// ("Tak feat. Ui & Miku" → "Tak, Ui, Miku").
pub fn shown_credit(index: &AliasIndex, credit: Option<&str>, lang: Lang) -> Option<String> {
    let credit = credit?;
    if non_blank(Some(credit)).is_none() {
        return Some(credit.to_string());
    }
    let shown = credit_parts(credit).into_iter().map(|part| {
        let trimmed = part.name.trim();
        let name = shown_name(index, Some(trimmed), lang).unwrap_or_default();
        let sep = if part.sep.is_empty() { "" } else { ", " };
        let name = if name == trimmed { part.name.clone() } else { part.name.replacen(trimmed, &name, 1) };
        format!("{sep}{name}")
    });
    Some(shown.collect())
}

/// What `name` groups by: its row, else the name itself (name key).
pub fn merge_key(index: &AliasIndex, name: &str) -> String {
    index.row_of(name).map_or_else(|| name_key(name), |entry| entry.key.clone())
}

/// What a credit groups by: its artists' merge keys, each once, in order.
pub fn credit_key(index: &AliasIndex, credit: &str) -> String {
    let mut keys: Vec<String> = Vec::new();
    for key in split_artists(credit).iter().map(|name| merge_key(index, name)) {
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys.join("\u{1}")
}

/// The other names of every row that has a name in `texts`: the extra words search finds them by.
pub fn alias_words(index: &AliasIndex, texts: &[&str]) -> Vec<String> {
    let keys: Vec<String> = texts.iter().filter_map(|t| non_blank(Some(t))).map(name_key).collect();
    let mut words: Vec<String> = Vec::new();
    if keys.is_empty() {
        return words;
    }
    // The (row, name) pairs that could be in the texts, then the ones that are, by row.
    let mut candidates: HashSet<(usize, usize)> = index.always.iter().copied().collect();
    for text in &keys {
        for word in words_of(text) {
            candidates.extend(index.by_first_word.get(word).into_iter().flatten());
        }
        for ch in text.chars() {
            candidates.extend(index.by_first_char.get(&ch).into_iter().flatten());
        }
    }
    let mut found: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (row, name) in candidates {
        let (key, anywhere) = &index.entries[row].matchers[name];
        if keys.iter().any(|text| name_in(key, *anywhere, text)) {
            found.entry(row).or_default().push(name);
        }
    }
    for (row, names_found) in found {
        for (i, name) in index.entries[row].names.iter().enumerate() {
            if !names_found.contains(&i) && !words.contains(name) {
                words.push(name.clone());
            }
        }
    }
    words
}

/// Lookups for groups.rs: merge keys and shown names in `lang`.
pub struct AliasNaming<'a> {
    pub index: &'a AliasIndex,
    pub lang: Lang,
}

impl Naming for AliasNaming<'_> {
    fn key(&self, name: &str) -> String {
        merge_key(self.index, name)
    }
    fn show(&self, name: &str) -> String {
        shown_name(self.index, Some(name), self.lang).unwrap_or_default()
    }
    fn credit_key(&self, credit: &str) -> String {
        credit_key(self.index, credit)
    }
    fn show_credit(&self, credit: &str) -> String {
        shown_credit(self.index, Some(credit), self.lang).unwrap_or_default()
    }
}

/// A song as the window shows it: names in a language, `track` as tagged,
/// and the words search also finds it by.
#[derive(Clone, Debug)]
pub struct ShownTrack {
    /// The song with its names as in the file.
    pub track: TrackDto,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    /// Alias words for search, one per line.
    pub alias_terms: String,
}

pub fn shown_track(index: &AliasIndex, lang: Lang, track: &TrackDto) -> ShownTrack {
    let tags = [Some(track.title.as_str()), track.artist.as_deref(), track.album.as_deref(), track.album_artist.as_deref(), track.genre.as_deref()];
    let tags: Vec<&str> = tags.into_iter().flatten().collect();
    ShownTrack {
        title: shown_name(index, Some(&track.title), lang).unwrap_or_default(),
        artist: shown_credit(index, track.artist.as_deref(), lang),
        album: shown_name(index, track.album.as_deref(), lang),
        album_artist: shown_credit(index, track.album_artist.as_deref(), lang),
        genre: shown_name(index, track.genre.as_deref(), lang),
        alias_terms: alias_words(index, &tags).join("\n"),
        track: track.clone(),
    }
}

/// A row of the Edit aliases dialog: its alias, and whether it was just added (shown on top).
#[derive(Clone, Debug)]
pub struct DialogEntry {
    pub alias: Alias,
    pub fresh: bool,
}

/// The dialog's problem for each of its rows (in the order shown, rows just
/// added on top): saved rows count as first and the rows just added after
/// them, oldest first, so a name a saved row has flags the new row.
pub fn dialog_problems(entries: &[DialogEntry]) -> Vec<Option<String>> {
    let saved = (0..entries.len()).filter(|&i| !entries[i].fresh);
    let fresh = (0..entries.len()).filter(|&i| entries[i].fresh).rev();
    let order: Vec<usize> = saved.chain(fresh).collect();
    let rows: Vec<Alias> = order.iter().map(|&i| entries[i].alias.clone()).collect();
    let mut problems = validate(&rows);
    let mut by_entry = vec![None; entries.len()];
    for (at, &entry) in order.iter().enumerate() {
        by_entry[entry] = problems.remove(&at);
    }
    by_entry
}

/// Where a name is: its row and column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NameAt {
    pub row: usize,
    pub lang: Lang,
}

/// The row and column of `rows` holding `name` (compared as name keys).
pub fn find_name(rows: &[Alias], name: &str) -> Option<NameAt> {
    let wanted = name_key(name.trim());
    rows.iter().enumerate().find_map(|(row, alias)| {
        let lang = Lang::ALL.into_iter().find(|lang| lang.of(alias).is_some_and(|n| name_key(n) == wanted))?;
        Some(NameAt { row, lang })
    })
}

/// Whether a row shows under the dialog's search `query`: any of its names contains it.
pub fn row_matches(row: &Alias, query: &str) -> bool {
    let wanted = name_key(query.trim());
    wanted.is_empty() || names_of(row).iter().any(|name| name_key(name).contains(&wanted))
}

/// The alias with its names trimmed and blanks as none.
fn clean_alias(alias: &Alias) -> Alias {
    let mut clean = Alias::default();
    for lang in Lang::ALL {
        lang.set(&mut clean, lang.of(alias).map(str::to_string));
    }
    clean
}

/// The tags Edit song makes alias lines from.
#[derive(Clone, Debug, Default)]
pub struct SongTags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
}

/// One of Edit song's alias lines.
#[derive(Clone, Debug, PartialEq)]
pub struct AliasLine {
    /// "Title", "Artist", "Album" or "Genre".
    pub label: &'static str,
    pub name: String,
    pub alias: Alias,
}

/// Edit song's alias lines for a song's tags: its title, each credited artist,
/// its album and its genre, each name once (and an alias once, when two of the
/// song's names are in it). A line holds the name's alias, else the name in
/// the column its script suggests.
pub fn song_alias_lines(rows: &[Alias], tags: &SongTags) -> Vec<AliasLine> {
    let mut lines = Vec::new();
    let mut seen_names = HashSet::new();
    let mut seen_rows = HashSet::new();
    let mut add = |label: &'static str, text: Option<&str>| {
        let Some(name) = non_blank(text) else { return };
        if seen_names.contains(&name_key(name)) {
            return;
        }
        let found = find_name(rows, name);
        if found.is_some_and(|f| seen_rows.contains(&f.row)) {
            return;
        }
        seen_names.insert(name_key(name));
        let alias = match found {
            Some(f) => {
                seen_rows.insert(f.row);
                clean_alias(&rows[f.row])
            }
            None => {
                let mut alias = Alias::default();
                script_column(name).set(&mut alias, Some(name.to_string()));
                alias
            }
        };
        lines.push(AliasLine { label, name: name.to_string(), alias });
    };
    add("Title", tags.title.as_deref());
    for artist in tags.artist.as_deref().map(split_artists).unwrap_or_default() {
        add("Artist", Some(&artist));
    }
    add("Album", tags.album.as_deref());
    add("Genre", tags.genre.as_deref());
    lines
}

/// One of Edit song's alias lines as edited.
#[derive(Clone, Debug)]
pub struct AliasEdit {
    pub name: String,
    pub alias: Alias,
}

/// The rows after Edit song's alias lines, and each line's problem.
#[derive(Clone, Debug, PartialEq)]
pub struct AliasEdits {
    pub rows: Vec<Alias>,
    pub problems: Vec<Option<String>>,
}

/// `rows` with Edit song's alias lines applied: a name's alias is replaced, or
/// added; a line left with fewer than two names is no alias (its row goes).
pub fn apply_alias_edits(rows: &[Alias], edits: &[AliasEdit]) -> AliasEdits {
    // A row's change: its new alias (None: no longer an alias), and the line that made it.
    let mut changed: HashMap<usize, (Option<Alias>, usize)> = HashMap::new();
    let mut added: Vec<(Alias, Option<usize>)> = Vec::new();
    for (line, edit) in edits.iter().enumerate() {
        let alias = clean_alias(&edit.alias);
        let enough = names_of(&alias).len() >= 2;
        match find_name(rows, &edit.name) {
            Some(found) => {
                changed.insert(found.row, (enough.then_some(alias), line));
            }
            None if enough => added.push((alias, Some(line))),
            None => {}
        }
    }
    let mut entries: Vec<(Alias, Option<usize>)> = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        match changed.remove(&i) {
            None => entries.push((row.clone(), None)),
            Some((Some(alias), line)) => entries.push((alias, Some(line))),
            Some((None, _)) => {}
        }
    }
    entries.extend(added);
    // Lines edited now count after the others, so a name another alias has flags the line.
    let order: Vec<&(Alias, Option<usize>)> = entries.iter().filter(|e| e.1.is_none()).chain(entries.iter().filter(|e| e.1.is_some())).collect();
    let found = validate(&order.iter().map(|e| e.0.clone()).collect::<Vec<_>>());
    let mut problems = vec![None; edits.len()];
    for (i, (_, line)) in order.iter().enumerate() {
        if let (Some(line), Some(problem)) = (line, found.get(&i)) {
            problems[*line] = Some(problem.clone());
        }
    }
    AliasEdits { rows: entries.into_iter().map(|e| e.0).collect(), problems }
}

/// Settings' line under Aliases.
pub fn aliases_text(count: usize) -> String {
    if count == 0 {
        return "No aliases yet. Add other-language names so search finds them.".into();
    }
    format!("{}. Search finds a name in any of its languages.", format_count(count, "alias", "aliases"))
}

/// Each row's problem, by row: one name only, or a name another row already has. Empty rows are fine.
pub fn validate(rows: &[Alias]) -> BTreeMap<usize, String> {
    let mut problems = BTreeMap::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (i, row) in rows.iter().enumerate() {
        let names = names_of(row);
        if names.len() == 1 {
            problems.insert(i, "Add at least two names".to_string());
        }
        for name in &names {
            let first = *seen.entry(name_key(name)).or_insert(i);
            if first != i && !problems.contains_key(&i) {
                problems.insert(i, format!("{name} is already in another alias"));
            }
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alias(en: Option<&str>, kr: Option<&str>, jp: Option<&str>) -> Alias {
        Alias { en: en.map(Into::into), kr: kr.map(Into::into), jp: jp.map(Into::into) }
    }

    fn index() -> AliasIndex {
        AliasIndex::new(&[
            alias(Some("Hatsune Miku"), Some("하츠네 미쿠"), Some("初音ミク")),
            alias(Some("Ui"), None, Some("雨衣")),
            alias(Some("Forget it"), Some("잊어주세요"), Some("忘れてください")),
        ])
    }

    fn nfd(text: &str) -> String {
        icu_normalizer::DecomposingNormalizerBorrowed::new_nfd().normalize(text).into_owned()
    }

    fn shown(text: &str, lang: Lang) -> String {
        shown_name(&index(), Some(text), lang).unwrap()
    }

    fn credit(text: &str, lang: Lang) -> String {
        shown_credit(&index(), Some(text), lang).unwrap()
    }

    #[test]
    fn credit_parts_keep_each_artist_with_the_separator_before_it() {
        let parts: Vec<_> = credit_parts("Tak, Hatsune Miku & Ui").into_iter().map(|p| (p.name, p.sep)).collect();
        let want = [("Tak", ""), ("Hatsune Miku", ", "), ("Ui", " & ")].map(|(n, s)| (n.to_string(), s.to_string()));
        assert_eq!(parts, want);
        let science: Vec<_> = credit_parts("Science (feat. Teto)").into_iter().map(|p| (p.name, p.sep)).collect();
        assert_eq!(science, [("Science (feat. Teto)".to_string(), String::new())]);
    }

    #[test]
    fn shown_names_follow_the_language_and_fall_back_to_the_tag() {
        assert_eq!(shown("初音ミク", Lang::Kr), "하츠네 미쿠");
        assert_eq!(shown("hatsune miku", Lang::Jp), "初音ミク");
        assert_eq!(shown("雨衣", Lang::Kr), "雨衣");
        assert_eq!(shown("Someone", Lang::Kr), "Someone");
        assert_eq!(shown_name(&index(), None, Lang::Kr), None);
    }

    #[test]
    fn credits_show_as_a_comma_separated_list_in_order() {
        assert_eq!(credit("Tak, Hatsune Miku & Ui", Lang::Jp), "Tak, 初音ミク, 雨衣");
        assert_eq!(credit("Marlow & Finch", Lang::En), "Marlow, Finch");
        assert_eq!(credit("Tak feat. Ui", Lang::En), "Tak, Ui");
        assert_eq!(credit("Tak ft. Ui featuring Hatsune Miku", Lang::Kr), "Tak, Ui, 하츠네 미쿠");
        assert_eq!(credit("Simon & Garfunkel (Live & Loud)", Lang::En), "Simon, Garfunkel (Live & Loud)");
        assert_eq!(credit("Science (feat. Hatsune Miku)", Lang::Kr), "Science (feat. Hatsune Miku)");
    }

    #[test]
    fn titles_are_not_replaced_inside() {
        assert_eq!(shown("LEMON MELON COOKIE feat. Hatsune Miku", Lang::Kr), "LEMON MELON COOKIE feat. Hatsune Miku");
    }

    #[test]
    fn spellings_in_one_row_share_a_merge_key() {
        let index = index();
        assert_eq!(merge_key(&index, "初音ミク"), merge_key(&index, "HATSUNE MIKU"));
        assert_eq!(merge_key(&index, "Tak"), "tak");
        assert_eq!(credit_key(&index, "Tak, 初音ミク"), credit_key(&index, "tak, Hatsune Miku"));
        assert_ne!(credit_key(&index, "Tak, 初音ミク"), credit_key(&index, "Tak"));
    }

    #[test]
    fn search_words_come_from_names_that_appear_anywhere_latin_ones_as_whole_words() {
        let index = index();
        let words = alias_words(&index, &["LEMON MELON COOKIE (feat. Hatsune Miku)"]);
        assert!(words.contains(&"하츠네 미쿠".to_string()) && words.contains(&"初音ミク".to_string()), "{words:?}");
        assert!(alias_words(&index, &["お返事まだカナ 雨衣"]).contains(&"Ui".to_string()));
    }

    #[test]
    fn latin_names_match_only_as_whole_words() {
        let index = index();
        assert_eq!(alias_words(&index, &["Quiet Rain"]), Vec::<String>::new());
        assert!(alias_words(&index, &["Still Waiting (feat. Ui)"]).contains(&"雨衣".to_string()));
    }

    #[test]
    fn an_nfd_name_matches_a_composed_alias() {
        assert_eq!(shown(&nfd("하츠네 미쿠"), Lang::En), "Hatsune Miku");
    }

    #[test]
    fn shown_track_keeps_the_tags_and_adds_search_words() {
        let song = TrackDto {
            id: 1,
            title: "忘れてください".into(),
            artist: Some("Yorushika".into()),
            album: None,
            album_artist: None,
            track_no: None,
            disc_no: None,
            duration_ms: None,
            genre: Some("J-Pop".into()),
            file: "a.flac".into(),
            folder: String::new(),
        };
        let shown = shown_track(&index(), Lang::Kr, &song);
        assert_eq!(shown.title, "잊어주세요");
        assert_eq!(shown.artist.as_deref(), Some("Yorushika"));
        assert_eq!(
            (shown.track.title.as_str(), shown.track.artist.as_deref(), shown.track.album.as_deref(), shown.track.genre.as_deref()),
            ("忘れてください", Some("Yorushika"), None, Some("J-Pop"))
        );
        assert!(shown.alias_terms.contains("Forget it"), "{}", shown.alias_terms);
        assert_eq!(shown.track.id, 1);
    }

    #[test]
    fn validate_flags_one_name_rows_and_repeated_names() {
        let problems = validate(&[
            alias(Some("A"), None, None),
            alias(Some("Hatsune Miku"), Some("x"), None),
            alias(Some("B"), Some("hatsune miku"), None),
            alias(Some(""), Some(""), Some("")),
        ]);
        let want = BTreeMap::from([(0, "Add at least two names".to_string()), (2, "hatsune miku is already in another alias".to_string())]);
        assert_eq!(problems, want);
    }

    #[test]
    fn validate_agrees_with_the_backends_check() {
        let rows = [alias(Some("A"), None, None), alias(Some("Hatsune Miku"), Some("x"), None), alias(Some("B"), Some("hatsune miku"), None)];
        assert!(!validate(&rows).is_empty());
        assert!(crate::aliases::check(rows.to_vec()).is_err());
        let good = [alias(Some("Hatsune Miku"), Some("하츠네 미쿠"), None), alias(Some("Ui"), None, Some("雨衣"))];
        assert!(validate(&good).is_empty());
        assert!(crate::aliases::check(good.to_vec()).is_ok());
    }

    #[test]
    fn resolve_language_takes_the_setting_or_the_systems_language() {
        let langs = |tags: &[&str]| tags.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        assert_eq!(resolve_language(Language::System, &langs(&["ko-KR", "en"])), Lang::Kr);
        assert_eq!(resolve_language(Language::System, &langs(&["ja"])), Lang::Jp);
        assert_eq!(resolve_language(Language::System, &langs(&["fr"])), Lang::En);
        assert_eq!(resolve_language(Language::System, &[]), Lang::En);
        assert_eq!(resolve_language(Language::Jp, &langs(&["ko"])), Lang::Jp);
    }

    #[test]
    fn script_column_picks_the_column_a_names_script_suggests() {
        assert_eq!(script_column("하츠네"), Lang::Kr);
        assert_eq!(script_column("初音ミク"), Lang::Jp);
        assert_eq!(script_column("ひらがな"), Lang::Jp);
        assert_eq!(script_column("Miku"), Lang::En);
    }

    #[test]
    fn aliases_text_counts_the_aliases_for_settings() {
        assert_eq!(aliases_text(0), "No aliases yet. Add other-language names so search finds them.");
        assert_eq!(aliases_text(1), "1 alias. Search finds a name in any of its languages.");
        assert_eq!(aliases_text(12), "12 aliases. Search finds a name in any of its languages.");
    }

    #[test]
    fn find_name_finds_the_row_and_column_holding_a_name_whatever_its_case_or_form() {
        let rows = [alias(Some("Ui"), None, Some("雨衣")), alias(Some("Hatsune Miku"), Some("하츠네 미쿠"), Some("初音ミク"))];
        assert_eq!(find_name(&rows, "HATSUNE MIKU"), Some(NameAt { row: 1, lang: Lang::En }));
        assert_eq!(find_name(&rows, &nfd("하츠네 미쿠")), Some(NameAt { row: 1, lang: Lang::Kr }));
        assert_eq!(find_name(&rows, "Tak"), None);
    }

    #[test]
    fn row_matches_filters_the_dialogs_rows_by_any_of_their_names() {
        let row = alias(Some("Hatsune Miku"), Some("하츠네 미쿠"), Some("初音ミク"));
        assert!(row_matches(&row, ""));
        assert!(row_matches(&row, "miku"));
        assert!(row_matches(&row, "하츠네"));
        assert!(!row_matches(&row, "teto"));
    }

    #[test]
    fn in_the_dialog_a_row_just_added_is_the_one_flagged_for_a_name_a_saved_row_has() {
        let saved = DialogEntry { alias: alias(Some("Hatsune Miku"), None, Some("初音ミク")), fresh: false };
        let added = DialogEntry { alias: alias(Some("Miku"), None, Some("初音ミク")), fresh: true };
        let taken = Some("初音ミク is already in another alias".to_string());
        // New rows show on top.
        assert_eq!(dialog_problems(&[added.clone(), saved.clone()]), vec![taken.clone(), None]);
        let second = DialogEntry { alias: alias(Some("Miku2"), None, Some("初音ミク")), fresh: true };
        assert_eq!(dialog_problems(&[second, added, saved]), vec![taken.clone(), taken, None]);
    }

    #[test]
    fn merge_keys_dont_depend_on_the_rows_order() {
        let miku = alias(Some("Hatsune Miku"), None, Some("初音ミク"));
        let teto = alias(Some("Kasane Teto"), None, Some("重音テト"));
        let a = AliasIndex::new(&[miku.clone(), teto.clone()]);
        let b = AliasIndex::new(&[teto, miku]);
        assert_eq!(merge_key(&a, "初音ミク"), merge_key(&b, "Hatsune Miku"));
        assert_ne!(merge_key(&a, "初音ミク"), merge_key(&b, "重音テト"));
    }

    #[test]
    fn a_songs_alias_lines_title_each_credited_artist_album_genre_each_name_and_alias_once() {
        let rows = [alias(Some("Hatsune Miku"), Some("하츠네 미쿠"), Some("初音ミク"))];
        let tags = SongTags {
            title: Some("忘れてください".into()),
            artist: Some("Tak feat. Hatsune Miku & 初音ミク".into()),
            album: None,
            genre: Some("J-Pop".into()),
        };
        let line = |label, name: &str, alias| AliasLine { label, name: name.into(), alias };
        assert_eq!(
            song_alias_lines(&rows, &tags),
            vec![
                line("Title", "忘れてください", alias(None, None, Some("忘れてください"))),
                line("Artist", "Tak", alias(Some("Tak"), None, None)),
                line("Artist", "Hatsune Miku", alias(Some("Hatsune Miku"), Some("하츠네 미쿠"), Some("初音ミク"))),
                line("Genre", "J-Pop", alias(Some("J-Pop"), None, None)),
            ]
        );
    }

    #[test]
    fn alias_edits_from_edit_song_replace_add_or_remove_rows_one_name_lines_arent_aliases() {
        let rows = [alias(Some("Hatsune Miku"), Some("하츠네 미쿠"), Some("初音ミク")), alias(Some("Ui"), None, Some("雨衣"))];
        let edit = |name: &str, alias| AliasEdit { name: name.into(), alias };
        let result = apply_alias_edits(
            &rows,
            &[
                edit("Hatsune Miku", alias(Some("Hatsune Miku"), Some("하츠네미쿠"), Some("初音ミク"))), // changed
                edit("Ui", alias(Some("Ui"), None, Some(""))),                                            // emptied to one name: no alias
                edit("Tak", alias(Some("Tak"), Some("탁"), None)),                                        // new
                edit("J-Pop", alias(Some("J-Pop"), None, None)),                                          // one name: nothing
            ],
        );
        assert_eq!(result.rows, vec![alias(Some("Hatsune Miku"), Some("하츠네미쿠"), Some("初音ミク")), alias(Some("Tak"), Some("탁"), None)]);
        assert_eq!(result.problems, vec![None, None, None, None]);
    }

    #[test]
    fn an_alias_edit_using_a_name_another_alias_has_is_refused_on_its_line() {
        let rows = [alias(Some("Hatsune Miku"), Some("하츠네 미쿠"), Some("初音ミク"))];
        let result = apply_alias_edits(&rows, &[AliasEdit { name: "Miku".into(), alias: alias(Some("Miku"), None, Some("初音ミク")) }]);
        assert_eq!(result.problems, vec![Some("初音ミク is already in another alias".to_string())]);
    }

    #[test]
    #[cfg_attr(debug_assertions, ignore = "timed in release: cargo test --release")]
    fn showing_ten_thousand_songs_with_three_hundred_aliases_is_quicker_than_the_web_ui() {
        let rows: Vec<Alias> = (0..300).map(|i| alias(Some(&format!("Artist {i}")), Some(&format!("가수 {i}")), Some(&format!("歌手{i}")))).collect();
        let index = AliasIndex::new(&rows);
        let songs: Vec<TrackDto> = (0..10_000)
            .map(|i| TrackDto {
                id: i,
                title: format!("Song {i}"),
                artist: Some(format!("Artist {}", i % 400)),
                album: Some(format!("Album {}", i % 900)),
                album_artist: None,
                track_no: None,
                disc_no: None,
                duration_ms: None,
                genre: Some("J-Pop".into()),
                file: format!("{i}.flac"),
                folder: String::new(),
            })
            .collect();
        let start = std::time::Instant::now();
        let shown: Vec<ShownTrack> = songs.iter().map(|t| shown_track(&index, Lang::Kr, t)).collect();
        let took = start.elapsed();
        assert_eq!(shown[7].artist.as_deref(), Some("가수 7"));
        // The web UI takes about 1.2 s for this.
        assert!(took < std::time::Duration::from_millis(1000), "{took:?}");
    }
}
