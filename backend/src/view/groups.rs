//! The Albums, Artists and Genres tabs' groups (groups.js): credits split into
//! artists, songs grouped as tagged or through a [`Naming`] (aliases), and an
//! open page's group found again after a rescan.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use music_core::TrackId;

use crate::backend::TrackDto;
use crate::view::text::{compare_names, name_key};

pub const UNKNOWN_ALBUM: &str = "Unknown album";
pub const UNKNOWN_ARTIST: &str = "Unknown artist";
pub const NO_GENRE: &str = "No genre";

/// How groups key and show names: as tagged ([`Plain`]), or through aliases
/// (naming.rs). `key` and `show` take a name, `credit_key` and `show_credit`
/// a credit ("Tak, Hatsune Miku").
pub trait Naming {
    fn key(&self, name: &str) -> String;
    fn show(&self, name: &str) -> String;
    fn credit_key(&self, credit: &str) -> String;
    fn show_credit(&self, credit: &str) -> String;
}

/// Names as tagged.
pub struct Plain;

impl Naming for Plain {
    fn key(&self, name: &str) -> String {
        name_key(name)
    }
    fn show(&self, name: &str) -> String {
        name.to_string()
    }
    fn credit_key(&self, credit: &str) -> String {
        name_key(credit)
    }
    fn show_credit(&self, credit: &str) -> String {
        credit.to_string()
    }
}

/// The text trimmed, or `None` when it's missing or only spaces.
pub(crate) fn non_blank(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|t| !t.is_empty())
}

/// The separators between a credit's artists, as they may be written (any case).
const SEPARATORS: [&str; 5] = [", ", " & ", " feat. ", " ft. ", " featuring "];

/// The separator `rest` starts with, as written there.
fn separator_at(rest: &str) -> Option<&str> {
    SEPARATORS.iter().find_map(|sep| {
        let head = rest.get(..sep.len())?;
        head.eq_ignore_ascii_case(sep).then_some(head)
    })
}

/// A genre's hot-cue slot, 0–7: the same for the same name however it's written (looks color it).
pub fn cue_of(name: &str) -> u8 {
    let mut hash: u32 = 0x811c_9dc5;
    for ch in name_key(name).chars() {
        hash ^= ch as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    (hash % 8) as u8
}

/// One artist of a credit, with the separator before it ("" for the first).
#[derive(Clone, Debug, PartialEq)]
pub struct CreditPart {
    pub name: String,
    pub sep: String,
}

/// A credit's artists in order, untrimmed: joining `sep + name` gives the
/// credit back. Separators inside brackets don't count.
pub fn credit_parts(credit: &str) -> Vec<CreditPart> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let (mut start, mut sep) = (0, "");
    let mut i = 0;
    while i < credit.len() {
        let ch = credit[i..].chars().next().expect("i is on a char boundary");
        if "([{".contains(ch) {
            depth += 1;
        } else if ")]}".contains(ch) {
            depth = depth.saturating_sub(1);
        } else if depth == 0
            && let Some(found) = separator_at(&credit[i..])
        {
            parts.push(CreditPart { name: credit[start..i].to_string(), sep: sep.to_string() });
            sep = found;
            start = i + found.len();
            i = start;
            continue;
        }
        i += ch.len_utf8();
    }
    parts.push(CreditPart { name: credit[start..].to_string(), sep: sep.to_string() });
    parts
}

/// "Tak, Hatsune Miku" → ["Tak", "Hatsune Miku"], each once.
pub fn split_artists(credit: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    credit_parts(credit)
        .into_iter()
        .map(|part| part.name.trim().to_string())
        .filter(|name| !name.is_empty() && seen.insert(name_key(name)))
        .collect()
}

/// What makes songs one album: the album and its album artist (else artist).
pub fn album_key_of(t: &TrackDto, naming: &dyn Naming) -> String {
    let album = non_blank(t.album.as_deref()).unwrap_or("");
    let artist = album_artist_of(t).unwrap_or("");
    format!("{}\0{}", naming.key(album), naming.credit_key(artist))
}

fn album_artist_of(t: &TrackDto) -> Option<&str> {
    non_blank(t.album_artist.as_deref()).or(non_blank(t.artist.as_deref()))
}

/// Disc (missing: 1), then track (missing: 0), then title.
fn by_disc_track_title(a: &TrackDto, b: &TrackDto) -> Ordering {
    let disc = |t: &TrackDto| t.disc_no.unwrap_or(1);
    let no = |t: &TrackDto| t.track_no.unwrap_or(0);
    disc(a).cmp(&disc(b)).then(no(a).cmp(&no(b))).then_with(|| compare_names(&a.title, &b.title))
}

/// By name, with `last` (an "Unknown …" label) after everything else.
fn by_name(last: &str, a: &str, b: &str) -> Ordering {
    (a == last).cmp(&(b == last)).then_with(|| compare_names(a, b))
}

/// `name` added to `names` unless it's already there as written.
fn add_spelling(names: &mut Vec<String>, name: &str) {
    if !names.iter().any(|n| n == name) {
        names.push(name.to_string());
    }
}

/// Groups in the order their keys were first met.
struct Ordered<T> {
    index: HashMap<String, usize>,
    groups: Vec<T>,
}

impl<T> Ordered<T> {
    fn new() -> Self {
        Ordered { index: HashMap::new(), groups: Vec::new() }
    }

    fn entry(&mut self, key: &str, make: impl FnOnce() -> T) -> &mut T {
        let at = *self.index.entry(key.to_string()).or_insert_with(|| {
            self.groups.push(make());
            self.groups.len() - 1
        });
        &mut self.groups[at]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AlbumGroup {
    pub key: String,
    pub title: String,
    pub artist: String,
    /// The album's spellings as tagged, in the order they were met.
    pub names: Vec<String>,
    pub track_ids: Vec<TrackId>,
    pub cover_id: TrackId,
    pub duration_ms: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArtistGroup {
    pub key: String,
    pub name: String,
    pub names: Vec<String>,
    pub track_ids: Vec<TrackId>,
    pub album_count: usize,
    pub cover_id: TrackId,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GenreGroup {
    pub key: String,
    pub name: String,
    pub names: Vec<String>,
    pub track_ids: Vec<TrackId>,
}

/// Albums keyed by album + album artist (else artist), songs in disc/track order.
pub fn group_albums(tracks: &[TrackDto], naming: &dyn Naming) -> Vec<AlbumGroup> {
    let mut groups: Ordered<(AlbumGroup, Vec<&TrackDto>)> = Ordered::new();
    for t in tracks {
        let key = album_key_of(t, naming);
        let album = non_blank(t.album.as_deref());
        let (group, songs) = groups.entry(&key, || {
            let group = AlbumGroup {
                key: key.clone(),
                title: album.map_or(UNKNOWN_ALBUM.to_string(), |a| naming.show(a)),
                artist: album_artist_of(t).map_or(UNKNOWN_ARTIST.to_string(), |a| naming.show_credit(a)),
                names: Vec::new(),
                track_ids: Vec::new(),
                cover_id: t.id,
                duration_ms: 0,
            };
            (group, Vec::new())
        });
        add_spelling(&mut group.names, album.unwrap_or(UNKNOWN_ALBUM));
        songs.push(t);
    }
    let mut albums: Vec<AlbumGroup> = groups
        .groups
        .into_iter()
        .map(|(mut group, mut songs)| {
            songs.sort_by(|a, b| by_disc_track_title(a, b));
            group.track_ids = songs.iter().map(|t| t.id).collect();
            group.cover_id = songs[0].id;
            group.duration_ms = songs.iter().map(|t| t.duration_ms.unwrap_or(0)).sum();
            group
        })
        .collect();
    albums.sort_by(|a, b| by_name(UNKNOWN_ARTIST, &a.artist, &b.artist).then_with(|| by_name(UNKNOWN_ALBUM, &a.title, &b.title)));
    albums
}

/// Every credited artist, each with their songs (library order) and album count.
pub fn group_artists(tracks: &[TrackDto], naming: &dyn Naming) -> Vec<ArtistGroup> {
    let mut groups: Ordered<(ArtistGroup, HashSet<String>)> = Ordered::new();
    for t in tracks {
        let credit = non_blank(t.artist.as_deref()).or(non_blank(t.album_artist.as_deref()));
        let mut names = credit.map(split_artists).unwrap_or_default();
        if names.is_empty() {
            names.push(UNKNOWN_ARTIST.to_string());
        }
        // A credit naming one artist twice (two scripts) counts once.
        let mut counted = HashSet::new();
        for name in &names {
            let key = naming.key(name);
            let (group, albums) = groups.entry(&key, || {
                let group = ArtistGroup { key: key.clone(), name: naming.show(name), names: Vec::new(), track_ids: Vec::new(), album_count: 0, cover_id: t.id };
                (group, HashSet::new())
            });
            add_spelling(&mut group.names, name);
            if !counted.insert(key) {
                continue;
            }
            group.track_ids.push(t.id);
            if non_blank(t.album.as_deref()).is_some() {
                albums.insert(album_key_of(t, naming));
            }
        }
    }
    let mut artists: Vec<ArtistGroup> = groups
        .groups
        .into_iter()
        .map(|(mut group, albums)| {
            group.album_count = albums.len();
            group.cover_id = group.track_ids[0];
            group
        })
        .collect();
    artists.sort_by(|a, b| by_name(UNKNOWN_ARTIST, &a.name, &b.name));
    artists
}

/// Genres with their songs; songs without one go under "No genre", listed last.
pub fn group_genres(tracks: &[TrackDto], naming: &dyn Naming) -> Vec<GenreGroup> {
    let mut groups: Ordered<GenreGroup> = Ordered::new();
    for t in tracks {
        let genre = non_blank(t.genre.as_deref());
        let key = genre.map_or(name_key(NO_GENRE), |g| naming.key(g));
        let group = groups.entry(&key, || GenreGroup {
            key: key.clone(),
            name: genre.map_or(NO_GENRE.to_string(), |g| naming.show(g)),
            names: Vec::new(),
            track_ids: Vec::new(),
        });
        add_spelling(&mut group.names, genre.unwrap_or(NO_GENRE));
        group.track_ids.push(t.id);
    }
    let mut genres = groups.groups;
    genres.sort_by(|a, b| by_name(NO_GENRE, &a.name, &b.name));
    genres
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupKind {
    Albums,
    Artists,
    Genres,
    Playlists,
}

/// What [`find_group`] needs of a group of any kind.
pub trait Grouping {
    fn key(&self) -> &str;
    /// The name it shows (an album's title).
    fn name(&self) -> &str;
    fn names(&self) -> &[String];
    fn track_ids(&self) -> &[TrackId];
}

impl Grouping for AlbumGroup {
    fn key(&self) -> &str {
        &self.key
    }
    fn name(&self) -> &str {
        &self.title
    }
    fn names(&self) -> &[String] {
        &self.names
    }
    fn track_ids(&self) -> &[TrackId] {
        &self.track_ids
    }
}

impl Grouping for ArtistGroup {
    fn key(&self) -> &str {
        &self.key
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn names(&self) -> &[String] {
        &self.names
    }
    fn track_ids(&self) -> &[TrackId] {
        &self.track_ids
    }
}

impl Grouping for GenreGroup {
    fn key(&self) -> &str {
        &self.key
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn names(&self) -> &[String] {
        &self.names
    }
    fn track_ids(&self) -> &[TrackId] {
        &self.track_ids
    }
}

/// `open` (an open page's group) among `groups` built anew: by its key, else,
/// when its names changed (aliases), an album by its first song and an artist
/// or genre by a spelling they share; a playlist by its name.
pub fn find_group<G: Grouping>(kind: GroupKind, open: &G, groups: &[G]) -> Option<usize> {
    if kind == GroupKind::Playlists {
        let name = name_key(open.name());
        return groups.iter().position(|g| name_key(g.name()) == name);
    }
    if let Some(same) = groups.iter().position(|g| g.key() == open.key()) {
        return Some(same);
    }
    if kind == GroupKind::Albums {
        let first = open.track_ids().first()?;
        return groups.iter().position(|g| g.track_ids().contains(first));
    }
    let spellings = |g: &G| -> Vec<String> {
        if g.names().is_empty() { vec![name_key(g.name())] } else { g.names().iter().map(|n| name_key(n)).collect() }
    };
    let wanted = spellings(open);
    groups.iter().position(|g| spellings(g).iter().any(|n| wanted.contains(n)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A naming where 初音ミク and Hatsune Miku are one and show in Korean.
    struct Miku;

    fn miku_key(name: &str) -> String {
        let lower = name.to_lowercase();
        if ["初音ミク", "hatsune miku"].contains(&name_key(name).as_str()) { "miku".into() } else { lower }
    }

    fn miku_show(name: &str) -> String {
        if miku_key(name) == "miku" { "하츠네 미쿠".into() } else { name.into() }
    }

    impl Naming for Miku {
        fn key(&self, name: &str) -> String {
            miku_key(name)
        }
        fn show(&self, name: &str) -> String {
            miku_show(name)
        }
        fn show_credit(&self, credit: &str) -> String {
            split_artists(credit).iter().map(|n| miku_show(n)).collect::<Vec<_>>().join(", ")
        }
        fn credit_key(&self, credit: &str) -> String {
            let mut seen = Vec::new();
            for key in split_artists(credit).iter().map(|n| miku_key(n)) {
                if !seen.contains(&key) {
                    seen.push(key);
                }
            }
            seen.concat()
        }
    }

    /// A track as the backend sends it, with defaults for the fields a test doesn't care about.
    fn track(id: TrackId) -> TrackDto {
        TrackDto {
            id,
            title: format!("T{id}"),
            artist: None,
            album: None,
            album_artist: None,
            track_no: None,
            disc_no: None,
            duration_ms: Some(1000),
            genre: None,
            file: format!("{id}.mp3"),
            folder: String::new(),
        }
    }

    fn s(text: &str) -> Option<String> {
        Some(text.into())
    }

    fn strings(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn split_artists_splits_credits_outside_brackets_and_drops_duplicates() {
        let cases: [(&str, &[&str]); 11] = [
            ("Tak, Hatsune Miku", &["Tak", "Hatsune Miku"]),
            ("Disclosure & Pa Salieu", &["Disclosure", "Pa Salieu"]),
            ("A feat. B", &["A", "B"]),
            ("A ft. B", &["A", "B"]),
            ("A Featuring B", &["A", "B"]),
            ("ONIMAI SISTERS(Kohno Marika,Ishihara Kaori)", &["ONIMAI SISTERS(Kohno Marika,Ishihara Kaori)"]),
            ("Group [A, B] & C", &["Group [A, B]", "C"]),
            ("yoshimoto ojisan, Ui, Tamaki", &["yoshimoto ojisan", "Ui", "Tamaki"]),
            ("Tak, tak", &["Tak"]),
            ("K/DA", &["K/DA"]),
            ("  ", &[]),
        ];
        for (credit, expected) in cases {
            assert_eq!(split_artists(credit), strings(expected), "{credit}");
        }
    }

    #[test]
    fn brackets_keep_a_featured_artist_with_the_main_one() {
        assert_eq!(split_artists("A (feat. B) & C"), strings(&["A (feat. B)", "C"]));
    }

    #[test]
    fn credit_parts_give_the_credit_back() {
        let credit = "Tak, Hatsune Miku feat. Ui";
        let parts = credit_parts(credit);
        assert_eq!(parts.iter().map(|p| format!("{}{}", p.sep, p.name)).collect::<String>(), credit);
        assert_eq!(parts[2], CreditPart { name: "Ui".into(), sep: " feat. ".into() });
    }

    #[test]
    fn group_albums_groups_by_album_and_album_artist_orders_songs_and_albums() {
        let night = |id, artist: &str| TrackDto { album: s("Night Drive"), album_artist: s("The Night Shift"), artist: s(artist), ..track(id) };
        let tracks = vec![
            TrackDto { track_no: Some(2), ..night(0, "The Night Shift") },
            TrackDto { track_no: Some(1), duration_ms: Some(2000), ..night(1, "Guest") },
            TrackDto { artist: None, disc_no: Some(2), track_no: Some(1), duration_ms: None, ..night(2, "") },
            TrackDto { artist: s("Animenz"), title: "B song".into(), ..track(3) },
            TrackDto { artist: s("Animenz"), title: "A song".into(), ..track(4) },
            TrackDto { artist: s("Ada Lin"), ..track(5) },
            TrackDto { album: s("Mix"), album_artist: s("Various"), artist: s("X"), ..track(6) },
            TrackDto { album: s("night drive"), album_artist: s("THE NIGHT SHIFT"), track_no: Some(3), ..track(7) },
            track(8),
        ];

        let albums = group_albums(&tracks, &Plain);

        let got: Vec<_> = albums.iter().map(|a| (a.title.as_str(), a.artist.as_str(), a.track_ids.clone(), a.cover_id, a.duration_ms)).collect();
        assert_eq!(
            got,
            vec![
                ("Unknown album", "Ada Lin", vec![5], 5, 1000),
                ("Unknown album", "Animenz", vec![4, 3], 4, 2000),
                ("Night Drive", "The Night Shift", vec![1, 0, 7, 2], 1, 4000),
                ("Mix", "Various", vec![6], 6, 1000),
                ("Unknown album", "Unknown artist", vec![8], 8, 1000),
            ]
        );
        let keys: HashSet<_> = albums.iter().map(|a| a.key.clone()).collect();
        assert_eq!(keys.len(), albums.len(), "album keys are unique");
    }

    #[test]
    fn group_artists_lists_a_song_under_each_credited_artist_and_merges_spellings() {
        let nfd_bada = "\u{1107}\u{1161}\u{1103}\u{1161}"; // 바다, decomposed
        let tracks = vec![
            TrackDto { artist: s("Tak, Hatsune Miku"), album: s("A1"), ..track(0) },
            TrackDto { artist: s("Tak"), album: s("A2"), ..track(1) },
            TrackDto { artist: s("yoshimoto ojisan"), ..track(2) },
            TrackDto { artist: s("Yoshimoto Ojisan, Ui"), album: s("B"), ..track(3) },
            TrackDto { album_artist: s("Fallback Artist"), album: s("C"), ..track(4) },
            track(5),
            TrackDto { artist: s(nfd_bada), ..track(6) },
            TrackDto { artist: s("바다"), ..track(7) },
        ];
        let artist = |key: &str, name: &str, names: &[&str], track_ids: Vec<TrackId>, album_count, cover_id| ArtistGroup {
            key: key.into(),
            name: name.into(),
            names: strings(names),
            track_ids,
            album_count,
            cover_id,
        };

        assert_eq!(
            group_artists(&tracks, &Plain),
            vec![
                artist("fallback artist", "Fallback Artist", &["Fallback Artist"], vec![4], 1, 4),
                artist("hatsune miku", "Hatsune Miku", &["Hatsune Miku"], vec![0], 1, 0),
                artist("tak", "Tak", &["Tak"], vec![0, 1], 2, 0),
                artist("ui", "Ui", &["Ui"], vec![3], 1, 3),
                artist("yoshimoto ojisan", "yoshimoto ojisan", &["yoshimoto ojisan", "Yoshimoto Ojisan"], vec![2, 3], 1, 2),
                artist("바다", nfd_bada, &[nfd_bada, "바다"], vec![6, 7], 0, 6),
                artist("unknown artist", "Unknown artist", &["Unknown artist"], vec![5], 0, 5),
            ]
        );
    }

    #[test]
    fn group_genres_merges_case_sorts_and_puts_no_genre_last() {
        let tracks = vec![
            TrackDto { genre: s("Rock"), ..track(0) },
            TrackDto { genre: s("rock"), ..track(1) },
            track(2),
            TrackDto { genre: s("Piano"), ..track(3) },
            TrackDto { genre: s("  "), ..track(4) },
        ];
        let genre = |key: &str, name: &str, names: &[&str], track_ids: Vec<TrackId>| GenreGroup { key: key.into(), name: name.into(), names: strings(names), track_ids };

        assert_eq!(
            group_genres(&tracks, &Plain),
            vec![
                genre("piano", "Piano", &["Piano"], vec![3]),
                genre("rock", "Rock", &["Rock", "rock"], vec![0, 1]),
                genre("no genre", "No genre", &["No genre"], vec![2, 4]),
            ]
        );
    }

    #[test]
    fn cue_of_gives_a_genre_the_same_slot_however_its_written() {
        assert_eq!(cue_of("Rock"), cue_of("rock"));
        assert_eq!(cue_of("Cafe\u{301}"), cue_of("Café"));
        for name in ["Piano", "Pop", "J-Pop", "Live", "재즈"] {
            assert!(cue_of(name) < 8);
        }
        let slots: HashSet<_> = ["Piano", "Rock", "Pop", "Live", "Jazz", "Anime", "Classical"].iter().map(|n| cue_of(n)).collect();
        assert!(slots.len() > 3);
    }

    #[test]
    fn artists_merge_across_spellings_and_show_the_shown_name() {
        let tracks = vec![TrackDto { artist: s("Tak, Hatsune Miku"), ..track(0) }, TrackDto { artist: s("初音ミク"), ..track(1) }];
        let groups = group_artists(&tracks, &Miku);
        let miku = groups.iter().find(|g| g.key == "miku").unwrap();
        assert_eq!((miku.name.as_str(), miku.names.clone(), miku.track_ids.clone()), ("하츠네 미쿠", strings(&["Hatsune Miku", "初音ミク"]), vec![0, 1]));
    }

    #[test]
    fn a_credit_naming_one_artist_in_two_scripts_counts_once() {
        let groups = group_artists(&[TrackDto { artist: s("Hatsune Miku & 初音ミク"), ..track(0) }], &Miku);
        let got: Vec<_> = groups.iter().map(|g| (g.key.as_str(), g.track_ids.clone())).collect();
        assert_eq!(got, vec![("miku", vec![0])]);
    }

    #[test]
    fn albums_merge_when_album_and_album_artist_both_match() {
        let tracks = vec![
            TrackDto { album: s("Album"), artist: s("Hatsune Miku"), ..track(0) },
            TrackDto { album: s("Album"), artist: s("初音ミク"), ..track(1) },
            TrackDto { album: s("Album"), artist: s("Tak"), ..track(2) },
        ];
        let albums = group_albums(&tracks, &Miku);
        let got: Vec<_> = albums.iter().map(|a| (a.title.as_str(), a.artist.as_str(), a.track_ids.clone())).collect();
        assert_eq!(got, vec![("Album", "Tak", vec![2]), ("Album", "하츠네 미쿠", vec![0, 1])]);
    }

    #[test]
    fn genres_merge_through_the_naming() {
        struct JPop;
        impl Naming for JPop {
            fn key(&self, name: &str) -> String {
                if ["j-pop", "제이팝"].contains(&name.to_lowercase().as_str()) { "jpop".into() } else { name.to_lowercase() }
            }
            fn show(&self, name: &str) -> String {
                name.into()
            }
            fn credit_key(&self, credit: &str) -> String {
                Miku.credit_key(credit)
            }
            fn show_credit(&self, credit: &str) -> String {
                Miku.show_credit(credit)
            }
        }
        let groups = group_genres(&[TrackDto { genre: s("J-Pop"), ..track(0) }, TrackDto { genre: s("제이팝"), ..track(1) }], &JPop);
        let got: Vec<_> = groups.iter().map(|g| (g.key.as_str(), g.name.as_str(), g.names.clone(), g.track_ids.clone())).collect();
        assert_eq!(got, vec![("jpop", "J-Pop", strings(&["J-Pop", "제이팝"]), vec![0, 1])]);
    }

    #[test]
    fn an_open_page_finds_its_group_again_after_its_names_change() {
        let tracks = vec![TrackDto { artist: s("Yorushika"), album: s("Plagiarism"), genre: s("J-Pop"), ..track(0) }, TrackDto { artist: s("Tak"), ..track(1) }];
        // Yorushika and J-Pop get an alias: their keys and names change.
        struct Renamed;
        fn renamed_key(n: &str) -> String {
            let lower = n.to_lowercase();
            if ["yorushika", "j-pop"].contains(&lower.as_str()) { format!("alias:{lower}") } else { lower }
        }
        fn renamed_show(n: &str) -> String {
            if n.to_lowercase() == "yorushika" { "요루시카".into() } else { n.into() }
        }
        impl Naming for Renamed {
            fn key(&self, name: &str) -> String {
                renamed_key(name)
            }
            fn show(&self, name: &str) -> String {
                renamed_show(name)
            }
            fn credit_key(&self, credit: &str) -> String {
                renamed_key(credit)
            }
            fn show_credit(&self, credit: &str) -> String {
                renamed_show(credit)
            }
        }
        let before_artists = group_artists(&tracks, &Plain);
        let before_albums = group_albums(&tracks, &Plain);
        let before_genres = group_genres(&tracks, &Plain);
        let after_artists = group_artists(&tracks, &Renamed);
        let after_albums = group_albums(&tracks, &Renamed);
        let after_genres = group_genres(&tracks, &Renamed);

        let yorushika = before_artists.iter().find(|g| g.name == "Yorushika").unwrap();
        let found = find_group(GroupKind::Artists, yorushika, &after_artists).unwrap();
        assert_eq!(after_artists[found].name, "요루시카");
        let plagiarism = before_albums.iter().find(|g| g.title == "Plagiarism").unwrap();
        assert_eq!(after_albums[find_group(GroupKind::Albums, plagiarism, &after_albums).unwrap()].artist, "요루시카");
        let jpop = before_genres.iter().find(|g| g.name == "J-Pop").unwrap();
        assert_eq!(after_genres[find_group(GroupKind::Genres, jpop, &after_genres).unwrap()].track_ids, vec![0]);
        let gone = ArtistGroup { key: "gone".into(), name: "Gone".into(), names: strings(&["Gone"]), track_ids: vec![9], album_count: 0, cover_id: 9 };
        assert_eq!(find_group(GroupKind::Artists, &gone, &after_artists), None);
        // A playlist is found by its name, whatever its case.
        let mix = GenreGroup { key: "x".into(), name: "Mix".into(), names: vec![], track_ids: vec![] };
        let open = GenreGroup { key: "y".into(), name: "mix".into(), names: vec![], track_ids: vec![] };
        assert_eq!(find_group(GroupKind::Playlists, &open, std::slice::from_ref(&mix)), Some(0));
    }

    #[test]
    fn blank_tags_count_as_missing() {
        let tracks = vec![TrackDto { album: s("  "), artist: s(""), genre: s(" "), ..track(0) }, track(1)];
        let albums = group_albums(&tracks, &Plain);
        assert_eq!(albums.iter().map(|a| (a.title.as_str(), a.artist.as_str(), a.track_ids.clone())).collect::<Vec<_>>(), vec![(UNKNOWN_ALBUM, UNKNOWN_ARTIST, vec![0, 1])]);
        let artists = group_artists(&tracks, &Plain);
        assert_eq!(artists.iter().map(|a| (a.name.as_str(), a.track_ids.clone())).collect::<Vec<_>>(), vec![(UNKNOWN_ARTIST, vec![0, 1])]);
        let genres = group_genres(&tracks, &Plain);
        assert_eq!(genres.iter().map(|g| (g.name.as_str(), g.track_ids.clone())).collect::<Vec<_>>(), vec![(NO_GENRE, vec![0, 1])]);
    }

    #[test]
    fn nfd_and_nfc_spellings_are_one_artist() {
        let tracks = vec![TrackDto { artist: s("Beyonce\u{301}"), ..track(0) }, TrackDto { artist: s("Beyoncé"), ..track(1) }];
        let artists = group_artists(&tracks, &Plain);
        assert_eq!(artists.len(), 1);
        assert_eq!(artists[0].names, strings(&["Beyonce\u{301}", "Beyoncé"]));
        assert_eq!(artists[0].track_ids, vec![0, 1]);
    }
}
