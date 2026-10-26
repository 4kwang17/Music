//! A song's ways of being named for a lyrics lookup: its title without
//! decorations, each credited artist, the names its aliases give, the
//! searches those make, and how close a found entry's names are.

use std::collections::HashSet;

use crate::aliases::{Alias, AliasBook, name_key};
use crate::textmatch::{nfkc_lower, similarity, words_only};

/// One LRCLIB search: by title and artist, or by free text.
#[derive(Clone, Debug, PartialEq)]
pub enum Query {
    Fields { title: String, artist: Option<String> },
    Text(String),
}

/// Alias languages in the order lookups try them.
const LANGUAGES: [&str; 3] = ["jp", "kr", "en"];
const CLOSERS: [(char, char); 4] = [('(', ')'), ('[', ']'), ('【', '】'), ('（', '）')];
/// Credited artists are separated by these (as `splitArtists` in ui/js/groups.js).
const SEPARATORS: [&str; 5] = [", ", " & ", " feat. ", " ft. ", " featuring "];
/// Phrases (whole words) that mark a title without vocals.
const NO_VOCALS: [&str; 6] = ["instrumental", "inst.", "off vocal", "karaoke", "piano medley", "soundtrack medley"];

/// `title` without its leading track number, trailing brackets, dashed
/// suffixes and "feat." credits, cut again and again; never down to nothing.
pub fn clean_title(title: &str) -> String {
    let cuts: [fn(&str) -> Option<&str>; 5] =
        [cut_track_number, cut_trailing_bracket, cut_dash_enclosed, cut_spaced_dash, cut_feat];
    let mut text = title.trim().to_string();
    loop {
        let next = cuts.iter().find_map(|cut| cut(&text).map(str::trim).filter(|t| !t.is_empty()));
        match next {
            Some(next) => text = next.to_string(),
            None => return text,
        }
    }
}

/// "10. Song", "03 - Song" → "Song".
fn cut_track_number(text: &str) -> Option<&str> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    if !(1..=3).contains(&digits) {
        return None;
    }
    let rest = &text[digits..];
    let rest = rest.strip_prefix('.').or_else(|| rest.strip_prefix(" -"))?;
    rest.starts_with(char::is_whitespace).then_some(rest)
}

/// "Song (Live)", "Song【MV】" → "Song".
fn cut_trailing_bracket(text: &str) -> Option<&str> {
    let last = text.chars().last()?;
    let (open, _) = CLOSERS.iter().find(|(_, close)| *close == last)?;
    text.rfind(*open).map(|at| &text[..at])
}

/// "Song -We will B- Live version" → "Song".
fn cut_dash_enclosed(text: &str) -> Option<&str> {
    let mut search = text.len();
    while let Some(at) = text[..search].rfind(" -") {
        let after = &text[at + 2..];
        if after.chars().next().is_some_and(|c| !c.is_whitespace()) && after.contains('-') {
            return Some(&text[..at]);
        }
        search = at;
    }
    None
}

/// "Song - Live at Budokan" → "Song".
fn cut_spaced_dash(text: &str) -> Option<&str> {
    [" - ", " – "].iter().filter_map(|dash| text.rfind(dash)).max().map(|at| &text[..at])
}

/// "Song feat. X" → "Song", unless the credit is inside brackets.
fn cut_feat(text: &str) -> Option<&str> {
    let lower = text.to_ascii_lowercase();
    [" feat. ", " ft. "]
        .iter()
        .filter_map(|feat| lower.find(feat))
        .filter(|&at| depth_at(text, at) == 0)
        .min()
        .map(|at| &text[..at])
}

/// How many brackets are open at byte `at`.
fn depth_at(text: &str, at: usize) -> i32 {
    text[..at].chars().fold(0, |depth, c| match c {
        '(' | '[' | '{' => depth + 1,
        ')' | ']' | '}' => (depth - 1).max(0),
        _ => depth,
    })
}

/// A credit's artists in order, trimmed: "Tak feat. Ui & Miku" → Tak, Ui, Miku.
fn split_credit(artist: &str) -> Vec<String> {
    let lower = artist.to_ascii_lowercase();
    let mut parts = Vec::new();
    let (mut start, mut depth, mut i) = (0, 0, 0);
    while i < artist.len() {
        let c = artist[i..].chars().next().unwrap_or(' ');
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = (depth - 1).max(0),
            _ if depth == 0 => {
                if let Some(sep) = SEPARATORS.iter().find(|sep| lower[i..].starts_with(*sep)) {
                    parts.push(artist[start..i].trim().to_string());
                    i += sep.len();
                    start = i;
                    continue;
                }
            }
            _ => {}
        }
        i += c.len_utf8();
    }
    parts.push(artist[start..].trim().to_string());
    parts.retain(|p| !p.is_empty());
    parts
}

/// "AKMU (악동뮤지션)" → ("AKMU", "악동뮤지션").
fn bracket_halves(name: &str) -> Option<(&str, &str)> {
    let open = name.find(['(', '['])?;
    let close = name.rfind([')', ']']).filter(|&close| close > open)?;
    Some((name[..open].trim(), name[open + 1..close].trim()))
}

/// Every credited artist, and the two halves of a name with a bracketed part.
pub fn credited_artists(artist: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut names = Vec::new();
    for part in split_credit(artist) {
        let halves = bracket_halves(&part).map(|(a, b)| [a.to_string(), b.to_string()]);
        for name in std::iter::once(part.clone()).chain(halves.into_iter().flatten()) {
            if !name.is_empty() && seen.insert(name_key(&name)) {
                names.push(name);
            }
        }
    }
    names
}

/// The first credited artist without its bracketed part.
pub fn first_artist(artist: &str) -> String {
    let first = split_credit(artist).into_iter().next().unwrap_or_default();
    match bracket_halves(&first) {
        Some((before, _)) if !before.is_empty() => before.to_string(),
        _ => first,
    }
}

/// Whether `phrase` is in `text` with no letter or digit right before or after it.
fn has_phrase(text: &str, phrase: &str) -> bool {
    text.match_indices(phrase).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + phrase.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

/// Whether the title says the song has no vocals: "(Instrumental)", "[Piano]"…
pub fn is_instrumental(title: &str) -> bool {
    let lower = title.to_lowercase();
    if NO_VOCALS.iter().any(|phrase| has_phrase(&lower, phrase)) {
        return true;
    }
    let mut rest = lower.as_str();
    while let Some((at, open)) = rest.char_indices().find(|(_, c)| CLOSERS[..3].iter().any(|(o, _)| o == c)) {
        let close = CLOSERS.iter().find(|(o, _)| *o == open).map(|(_, c)| *c).unwrap_or(open);
        let inner_start = at + open.len_utf8();
        let Some(length) = rest[inner_start..].find(close) else { break };
        let inner = &rest[inner_start..inner_start + length];
        if words_only(inner).split(' ').any(|word| word == "inst" || word == "piano") {
            return true;
        }
        rest = &rest[inner_start + length + close.len_utf8()..];
    }
    false
}

/// A name for comparing by similarity.
pub fn compare_text(text: &str) -> String {
    words_only(&nfkc_lower(text))
}

fn best_similarity(found: &[String], mine: &[String]) -> f64 {
    found.iter().flat_map(|f| mine.iter().map(move |m| similarity(f, m))).fold(0.0, f64::max)
}

/// A song's ways of being named, for searches and for judging results.
#[derive(Clone, Debug)]
pub struct Names {
    title: String,
    cleaned: String,
    title_row: Option<Alias>,
    /// The artist tag as written (none when blank).
    artist: Option<String>,
    artists: Vec<String>,
    first: Option<String>,
    artist_row: Option<Alias>,
}

impl Names {
    pub fn of(title: &str, artist: Option<&str>, book: &AliasBook) -> Names {
        let cleaned = clean_title(title);
        let artist = artist.map(str::trim).filter(|a| !a.is_empty());
        let first = artist.map(first_artist).filter(|a| !a.is_empty());
        Names {
            title: title.trim().to_string(),
            title_row: book.row(&cleaned).or_else(|| book.row(title)).cloned(),
            cleaned,
            artist: artist.map(str::to_string),
            artists: artist.map(credited_artists).unwrap_or_default(),
            artist_row: first.as_deref().and_then(|f| book.row(f)).cloned(),
            first,
        }
    }

    /// The searches to try, in order, each once: as tagged, cleaned, through
    /// the aliases, and as free text.
    pub fn searches(&self) -> Vec<Query> {
        let mut out = vec![Query::Fields { title: self.title.clone(), artist: self.artist.clone() }];
        let cleaned = Query::Fields { title: self.cleaned.clone(), artist: self.first.clone() };
        if !out.contains(&cleaned) {
            out.push(cleaned);
        }
        if let Some(aliased) = self.aliased().into_iter().find(|q| !out.contains(q)) {
            out.push(aliased);
        }
        out.push(Query::Text(self.text_query()));
        out
    }

    /// The other ways of naming the song (searches after the as-tagged one),
    /// as Find lyrics… offers them: title and artist, each once.
    pub fn other_names(&self) -> Vec<(String, Option<String>)> {
        let tagged = (self.title.clone(), self.artist.clone());
        let mut out = Vec::new();
        for query in self.searches().into_iter().skip(1) {
            let pair = match query {
                Query::Fields { title, artist } => (title, artist),
                Query::Text(_) => (self.cleaned.clone(), self.first.clone()),
            };
            if pair != tagged && !out.contains(&pair) {
                out.push(pair);
            }
        }
        out
    }

    /// The free-text search: first artist and cleaned title (as the last of `searches`).
    pub fn text_query(&self) -> String {
        match &self.first {
            Some(first) => format!("{first} {}", self.cleaned),
            None => self.cleaned.clone(),
        }
    }

    /// The best aliased search as free text ("artist title"), if the song has aliases.
    pub fn aliased_text(&self) -> Option<String> {
        self.aliased().into_iter().next().map(|query| match query {
            Query::Fields { title, artist: Some(artist) } => format!("{artist} {title}"),
            Query::Fields { title, artist: None } => title,
            Query::Text(text) => text,
        })
    }

    /// Searches through the aliases, best language first: one where both the
    /// title and the artist have a name, then the title's, then the artist's.
    fn aliased(&self) -> Vec<Query> {
        let in_lang = |row: &Option<Alias>, lang: &str| row.as_ref().and_then(|r| r.get(lang)).map(str::to_string);
        let both = LANGUAGES.iter().filter(|l| in_lang(&self.title_row, l).is_some() && in_lang(&self.artist_row, l).is_some());
        let title_only = LANGUAGES.iter().filter(|l| in_lang(&self.title_row, l).is_some());
        let artist_only = LANGUAGES.iter().filter(|l| in_lang(&self.artist_row, l).is_some());
        both.chain(title_only)
            .chain(artist_only)
            .map(|lang| Query::Fields {
                title: in_lang(&self.title_row, lang).unwrap_or_else(|| self.cleaned.clone()),
                artist: in_lang(&self.artist_row, lang).or_else(|| self.first.clone()),
            })
            .collect()
    }

    /// 0–1: how close a found title is to any of the song's titles.
    pub fn title_match(&self, found_title: &str) -> f64 {
        let found = [compare_text(found_title), compare_text(&clean_title(found_title))];
        let row = self.title_row.iter().flat_map(Alias::names);
        let mine: Vec<String> = [&self.title, &self.cleaned].into_iter().chain(row).map(|t| compare_text(t)).collect();
        best_similarity(&found, &mine)
    }

    /// 0–1: how close a found artist is to any of the song's artists.
    pub fn artist_match(&self, found_artist: &str) -> f64 {
        let found: Vec<String> = credited_artists(found_artist).iter().map(|a| compare_text(a)).collect();
        let row = self.artist_row.iter().flat_map(Alias::names);
        let mine: Vec<String> = self.artists.iter().chain(self.first.iter()).chain(row).map(|a| compare_text(a)).collect();
        best_similarity(&found, &mine)
    }
}

/// Whether the song's title, cleaned title or a credited artist is one of
/// `keys` (as `name_key` gives them).
pub fn uses_names(title: &str, artist: Option<&str>, keys: &HashSet<String>) -> bool {
    let titles = [name_key(title.trim()), name_key(&clean_title(title))];
    let artists = artist.map(credited_artists).unwrap_or_default();
    titles.iter().any(|t| keys.contains(t)) || artists.iter().any(|a| keys.contains(&name_key(a)))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::aliases::{Alias, AliasBook};

    #[test]
    fn titles_lose_numbers_brackets_and_suffixes() {
        for (title, cleaned) in [
            ("10. 설국", "설국"),
            ("03 - Song", "Song"),
            ("Distortion!! -We will B- Live version", "Distortion!!"),
            ("MTMTM (feat. Hatsune Miku)", "MTMTM"),
            ("Himegoto*CriSisters (TV Size Ver.)", "Himegoto*CriSisters"),
            ("逆さ月 (Reverse Moon)", "逆さ月"),
            ("Stay Alive - Rie Takahashi, Heart's Cry (Re:ZERO ENDING)", "Stay Alive"),
            ("Song feat. X", "Song"),
            ("Song [Remastered 2011]", "Song"),
            ("Uni", "Uni"),
            ("Love is War", "Love is War"),
            (
                "【MMD】『Rollin'』by いろは、こより、ラプラス、クロヱ【UWQHD】60fps",
                "【MMD】『Rollin'』by いろは、こより、ラプラス、クロヱ【UWQHD】60fps",
            ),
        ] {
            assert_eq!(clean_title(title), cleaned, "{title}");
        }
    }

    #[test]
    fn cleaning_never_empties_or_eats_numbers() {
        assert_eq!(clean_title("(Intro)"), "(Intro)");
        assert_eq!(clean_title("【ブルアカ】2nd PV"), "【ブルアカ】2nd PV");
        assert_eq!(clean_title("1999"), "1999");
        assert_eq!(clean_title("5. 451"), "451");
        assert_eq!(clean_title("忘れてください（OFFICIAL VIDEO）"), "忘れてください");
    }

    #[test]
    fn credits_split_and_brackets_count_as_halves() {
        assert_eq!(credited_artists("Aqu3ra, Hatsune Miku"), ["Aqu3ra", "Hatsune Miku"]);
        assert_eq!(credited_artists("Tak feat. Ui & Miku"), ["Tak", "Ui", "Miku"]);
        assert_eq!(credited_artists("AKMU (악동뮤지션)"), ["AKMU (악동뮤지션)", "AKMU", "악동뮤지션"]);
        let onimai = "ONIMAI SISTERS(Kohno Marika,Ishihara Kaori)";
        assert_eq!(credited_artists(onimai).len(), 3, "the name and its two halves; the comma is inside brackets");
        assert_eq!(first_artist("AKMU (악동뮤지션)"), "AKMU");
        assert_eq!(first_artist("Tak, Hatsune Miku"), "Tak");
    }

    #[test]
    fn titles_without_vocals() {
        for title in [
            "Unravel - Tokyo Ghoul OP [Piano]",
            "Jiyuu no Tsubasa - Attack on Titan OP2 [Piano Duet with Tehishter]",
            "Nagi no Asu kara Piano Medley - All OPs and EDs",
            "Studio Ghibli Piano Medley (6 movies)",
            "Kantai Collection - Soundtrack Medley [Piano]",
            "Lucky Bon Bon (Instrumental)",
            "Song (Off Vocal)",
            "Song (Inst.)",
            "Song (Karaoke)",
        ] {
            assert!(is_instrumental(title), "{title}");
        }
        for title in ["Hikaru Nara", "Piano Man", "Instrumentalist", "Ivory"] {
            assert!(!is_instrumental(title), "{title}");
        }
    }

    fn book() -> AliasBook {
        let row = |en: &str, kr: &str, jp: &str| Alias { en: Some(en.into()), kr: Some(kr.into()), jp: Some(jp.into()) };
        AliasBook::new(&[row("Yorushika", "요루시카", "ヨルシカ"), row("Snow Country", "설국", "雪国")])
    }

    fn fields(title: &str, artist: Option<&str>) -> Query {
        Query::Fields { title: title.into(), artist: artist.map(Into::into) }
    }

    #[test]
    fn queries_in_order_without_repeats() {
        let names = Names::of("10. 설국", Some("Yorushika"), &book());
        assert_eq!(
            names.searches(),
            [
                fields("10. 설국", Some("Yorushika")),
                fields("설국", Some("Yorushika")),
                fields("雪国", Some("ヨルシカ")),
                Query::Text("Yorushika 설국".into()),
            ]
        );
        // Nothing to clean and no aliases: the as-tagged search, then free text.
        let plain = Names::of("Song", Some("Artist"), &AliasBook::default());
        assert_eq!(plain.searches(), [fields("Song", Some("Artist")), Query::Text("Artist Song".into())]);
    }

    #[test]
    fn queries_without_an_artist() {
        let names = Names::of("Song (Live)", None, &AliasBook::default());
        assert_eq!(names.searches(), [fields("Song (Live)", None), fields("Song", None), Query::Text("Song".into())]);
    }

    #[test]
    fn an_artist_alias_alone_gives_one_aliased_query() {
        let names = Names::of("Ghost Dance", Some("Yorushika"), &book());
        assert_eq!(names.searches()[1], fields("Ghost Dance", Some("ヨルシカ")));
        assert_eq!(names.searches().len(), 3);
    }

    #[test]
    fn names_score_against_every_spelling() {
        let ui = Names::of("UIKOUSEN", Some("Shigure Ui"), &AliasBook::default());
        assert!(ui.title_match("UIKOUSEN") >= 0.8);
        assert!(ui.artist_match("Ui Shigure") >= 0.5);
        let war = Names::of("Love is War", Some("Supercell"), &AliasBook::default());
        assert!(war.title_match("恋は戦争 (Love is War)") >= 0.5);
        let snow = Names::of("10. 설국", Some("Yorushika"), &book());
        assert_eq!(snow.title_match("雪国"), 1.0, "through the title's alias");
        assert_eq!(snow.artist_match("ヨルシカ"), 1.0, "through the artist's alias");
        assert!(snow.artist_match("Aimer") < 0.5);
        assert_eq!(Names::of("Song", None, &AliasBook::default()).artist_match("Anyone"), 0.0);
    }

    #[test]
    fn songs_using_names() {
        let keys: HashSet<String> = ["설국".to_string(), "hatsune miku".to_string()].into();
        assert!(uses_names("10. 설국", Some("Yorushika"), &keys));
        assert!(uses_names("Ghost Dance", Some("Aqu3ra, Hatsune Miku"), &keys));
        assert!(!uses_names("Ghost Dance", Some("Aqu3ra"), &keys));
    }

    #[test]
    fn queries_for_the_dialog() {
        let names = Names::of("10. 설국", Some("Yorushika"), &book());
        let pair = |t: &str, a: &str| (t.to_string(), Some(a.to_string()));
        // The free-text query shows as the cleaned title and first artist: the same as the cleaned one.
        assert_eq!(names.other_names(), [pair("설국", "Yorushika"), pair("雪国", "ヨルシカ")]);
        assert!(Names::of("Song", Some("Artist"), &AliasBook::default()).other_names().is_empty());
    }
}
