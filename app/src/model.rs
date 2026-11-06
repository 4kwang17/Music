//! What the window shows, apart from drawing it: the library as shown (names
//! through aliases), the Songs list after search and sort, the selection, and
//! the status line and empty states (main.js, tracklist.js).

use music_backend::aliases::Alias;
use music_backend::backend::LibraryDto;
use music_backend::view::naming::{AliasIndex, Lang, ShownTrack, shown_track};
#[cfg(test)]
use music_backend::view::songs::SortKey;

use std::collections::HashMap;

use crate::songlist::SongList;
use music_backend::view::groups::{GroupKind, find_group, group_albums, group_artists, group_genres};
use music_backend::view::naming::AliasNaming;
use music_backend::view::playlists::playlist_groups;
use music_backend::view::songs::{group_matches, normalize_query};
use music_backend::view::text::{format_duration, name_key};
use music_backend::photos::PhotosDto;
use music_backend::playlists::PlaylistsDto;
use music_backend::view::groups::{AlbumGroup, ArtistGroup, GenreGroup};
use music_backend::view::pictures::PhotoKeys;
use music_backend::view::playlists::{PlaylistGroup, PlaylistRow};
use music_backend::view::text::{format_count, format_number};
use music_core::TrackId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Songs,
    Albums,
    Artists,
    Genres,
    Playlists,
}

impl Tab {
    pub const ALL: [Tab; 5] = [Tab::Songs, Tab::Albums, Tab::Artists, Tab::Genres, Tab::Playlists];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Songs => "Songs",
            Tab::Albums => "Albums",
            Tab::Artists => "Artists",
            Tab::Genres => "Genres",
            Tab::Playlists => "Playlists",
        }
    }

    /// The tab as the settings keep it.
    pub fn setting(self) -> music_backend::settings::LibraryTab {
        use music_backend::settings::LibraryTab;
        match self {
            Tab::Songs => LibraryTab::Songs,
            Tab::Albums => LibraryTab::Albums,
            Tab::Artists => LibraryTab::Artists,
            Tab::Genres => LibraryTab::Genres,
            Tab::Playlists => LibraryTab::Playlists,
        }
    }

    /// The tab the settings keep.
    pub fn from_setting(tab: music_backend::settings::LibraryTab) -> Tab {
        Tab::ALL.into_iter().find(|t| t.setting() == tab).unwrap_or(Tab::Songs)
    }
}

/// One group as a browse tab shows it: its name, the line under it and its picture.
pub struct Entry {
    pub title: String,
    /// The line under a card's name.
    pub details: String,
    /// The line under a row's name (an album's says its songs too).
    pub list_details: String,
    pub picture: music_backend::view::pictures::Picture,
}

/// What a browse tab's entries were made from: they're made again only when it changes.
type EntriesKey = (Tab, u64, String);

impl Model {
    /// `tab`'s groups after its search, as cards and rows show them (browse.js entry, details);
    /// made once, then reused until the groups, the photos or the search change.
    pub fn entries(&self, tab: Tab) -> std::rc::Rc<Vec<Entry>> {
        let key: EntriesKey = (tab, self.groups_version, normalize_query(&self.group_query));
        let mut cache = self.entries_cache.borrow_mut();
        if let Some((cached, entries)) = &*cache
            && *cached == key
        {
            return std::rc::Rc::clone(entries);
        }
        let entries = std::rc::Rc::new(self.make_entries(tab));
        *cache = Some((key, std::rc::Rc::clone(&entries)));
        entries
    }

    fn make_entries(&self, tab: Tab) -> Vec<Entry> {
        use music_backend::view::pictures::picture_of;
        let songs = |n: usize| format_count(n, "song", "songs");
        let photos = &self.photos;
        match self.groups(tab) {
            GroupsView::Albums(groups) => groups
                .into_iter()
                .map(|g| Entry {
                    title: g.title.clone(),
                    details: g.artist.clone(),
                    list_details: format!("{}, {}", g.artist, songs(g.track_ids.len())),
                    picture: picture_of(g, photos),
                })
                .collect(),
            GroupsView::Artists(groups) => groups
                .into_iter()
                .map(|g| {
                    let mut details = songs(g.track_ids.len());
                    if g.album_count > 0 {
                        details = format!("{details}, {}", format_count(g.album_count, "album", "albums"));
                    }
                    Entry { title: g.name.clone(), list_details: details.clone(), details, picture: picture_of(g, photos) }
                })
                .collect(),
            GroupsView::Genres(groups) => groups.into_iter().map(|g| Entry { title: g.name.clone(), details: songs(g.track_ids.len()), list_details: songs(g.track_ids.len()), picture: picture_of(g, photos) }).collect(),
            GroupsView::Playlists(groups) => groups
                .into_iter()
                .map(|g| {
                    let details = format!("{}, {}", songs(g.song_count), format_duration(g.duration_ms));
                    Entry { title: g.name.clone(), list_details: details.clone(), details, picture: picture_of(g, photos) }
                })
                .collect(),
        }
    }
}

/// "Playing next: Rain", "Added to queue: 3 songs" (main.js songMenu).
pub fn queued_message(what: &str, count: usize, title: &str) -> String {
    if count == 1 { format!("{what}: {title}") } else { format!("{what}: {} songs", format_number(count)) }
}

impl Model {
    /// The Add to playlist submenu: New playlist…, then each playlist A–Z (main.js playlistItems).
    pub fn add_to_playlist_items(&self) -> Vec<String> {
        std::iter::once("New playlist…".to_string()).chain(self.playlists.iter().map(|p| p.name.clone())).collect()
    }
}

/// Alt+↑/↓ on a playlist page: where the rows at `positions` (ascending) go, and their keys
/// there (selected again after the move); `None` at the ends or when nothing would change.
pub fn nudge_plan(positions: &[usize], delta: isize, count: usize) -> Option<(usize, Vec<u64>)> {
    use music_backend::view::playlists::{keeps_order, nudge_target};
    let to = nudge_target(positions, delta, count)?;
    (!keeps_order(positions, to)).then(|| (to, (0..positions.len()).map(|i| (to + i) as u64).collect()))
}

/// Dropping the rows at `positions` (ascending) into `gap`: the `to` of move_in_playlist and the
/// moved rows' keys at their new places, or None when they'd stay where they are (tracklist.js
/// onMove: playlists.js moveTarget, keepsOrder).
pub fn drop_plan(positions: &[usize], gap: usize) -> Option<(usize, Vec<u64>)> {
    use music_backend::view::playlists::{keeps_order, move_target};
    if positions.is_empty() {
        return None;
    }
    let to = move_target(positions, gap);
    (!keeps_order(positions, to)).then(|| (to, (0..positions.len()).map(|i| (to + i) as u64).collect()))
}

/// A tab's noun, one and many (main.js NOUNS).
fn nouns(tab: Tab) -> (&'static str, &'static str) {
    match tab {
        Tab::Albums => ("album", "albums"),
        Tab::Artists => ("artist", "artists"),
        Tab::Genres => ("genre", "genres"),
        Tab::Playlists => ("playlist", "playlists"),
        Tab::Songs => ("track", "tracks"),
    }
}

/// The search field's placeholder on `tab`, or on a page (main.js renderSearch).
pub fn placeholder(tab: Tab, page: bool) -> &'static str {
    if page {
        return "Search these songs";
    }
    match tab {
        Tab::Songs => "Search songs, artists, albums",
        Tab::Albums => "Search albums",
        Tab::Artists => "Search artists",
        Tab::Genres => "Search genres",
        Tab::Playlists => "Search playlists",
    }
}

/// An empty state: what the list says instead of rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Empty {
    pub title: String,
    pub text: String,
    /// A button's label ("Choose folder", "Clear search").
    pub action: Option<String>,
}

/// What the player bar says when no sound output could be opened (main.js).
pub const NO_AUDIO: &str = "Music Player can't find a sound output. Connect speakers or headphones, then restart Music Player.";

/// The player bar's words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerLine {
    pub title: String,
    pub artist: String,
    /// Why nothing can play (no sound device), shown instead of the song.
    pub error: Option<String>,
}

pub struct Model {
    root: Option<String>,
    root_name: Option<String>,
    scanning: bool,
    scan: Option<(usize, usize)>,
    index: AliasIndex,
    lang: Lang,
    tracks: Vec<music_backend::backend::TrackDto>,
    /// The Songs tab's list: every song as shown.
    songs: SongList<ShownTrack>,
    /// Songs by id, into the list's rows.
    by_id: std::collections::HashMap<TrackId, usize>,
    /// The library's scan generation: ids name other songs after a new one.
    generation: u64,
    loaded: bool,
    albums: Vec<AlbumGroup>,
    artists: Vec<ArtistGroup>,
    genres: Vec<GenreGroup>,
    playlists: Vec<PlaylistGroup>,
    playlists_dto: Option<PlaylistsDto>,
    photos: PhotoKeys,
    photo_version: u64,
    /// The groups tab's search (the Songs tab's is the song list's own).
    group_query: String,
    page: Option<OpenPage>,
    /// A playlist rename on its way: (old, new).
    renaming: Option<(String, String)>,
    /// Unreadable playlist files already reported.
    unreadable_shown: std::collections::HashSet<String>,
    /// Counts changes to the groups and photos (the browse tab's cached entries).
    groups_version: u64,
    entries_cache: std::cell::RefCell<Option<(EntriesKey, std::rc::Rc<Vec<Entry>>)>>,
}

/// An open page: its group (to find it again after the library changes) and its songs.
pub struct OpenPage {
    pub group: PageGroup,
    pub songs: PageSongs,
}

/// The group a page shows.
#[derive(Clone, Debug)]
pub enum PageGroup {
    Album(AlbumGroup),
    Artist(ArtistGroup),
    Genre(GenreGroup),
    Playlist(PlaylistGroup),
}

impl PageGroup {
    pub fn track_ids(&self) -> &[TrackId] {
        match self {
            PageGroup::Album(g) => &g.track_ids,
            PageGroup::Artist(g) => &g.track_ids,
            PageGroup::Genre(g) => &g.track_ids,
            PageGroup::Playlist(g) => &g.track_ids,
        }
    }

    /// Its name as shown (an album's title).
    pub fn title(&self) -> &str {
        match self {
            PageGroup::Album(g) => &g.title,
            PageGroup::Artist(g) => &g.name,
            PageGroup::Genre(g) => &g.name,
            PageGroup::Playlist(g) => &g.name,
        }
    }
}

/// A page's songs: an album's, artist's or genre's, or a playlist's entries (songs not found too).
pub enum PageSongs {
    Songs(SongList<ShownTrack>),
    Playlist(SongList<PlaylistRow>),
}

impl PageSongs {
    pub fn set_query(&mut self, text: &str) -> bool {
        match self {
            PageSongs::Songs(list) => list.set_query(text),
            PageSongs::Playlist(list) => list.set_query(text),
        }
    }

    pub fn query(&self) -> &str {
        match self {
            PageSongs::Songs(list) => list.query(),
            PageSongs::Playlist(list) => list.query(),
        }
    }

    /// (shown, total) rows.
    pub fn counts(&self) -> (usize, usize) {
        match self {
            PageSongs::Songs(list) => (list.visible().len(), list.rows().len()),
            PageSongs::Playlist(list) => (list.visible().len(), list.rows().len()),
        }
    }
}

/// The groups a browse tab shows (after its search).
pub enum GroupsView<'a> {
    Albums(Vec<&'a AlbumGroup>),
    Artists(Vec<&'a ArtistGroup>),
    Genres(Vec<&'a GenreGroup>),
    Playlists(Vec<&'a PlaylistGroup>),
}

impl Model {
    pub fn new() -> Model {
        Model {
            root: None,
            root_name: None,
            scanning: false,
            scan: None,
            index: AliasIndex::new(&[]),
            lang: Lang::En,
            tracks: Vec::new(),
            songs: SongList::new(),
            by_id: std::collections::HashMap::new(),
            generation: 0,
            loaded: false,
            albums: Vec::new(),
            artists: Vec::new(),
            genres: Vec::new(),
            playlists: Vec::new(),
            playlists_dto: None,
            photos: PhotoKeys::default(),
            photo_version: 0,
            group_query: String::new(),
            page: None,
            renaming: None,
            unreadable_shown: std::collections::HashSet::new(),
            groups_version: 0,
            entries_cache: std::cell::RefCell::new(None),
        }
    }

    /// The playlists in the music folder (`playlists-changed`).
    /// Returns the playlists that couldn't be read, each named once (main.js setPlaylists).
    pub fn set_playlists(&mut self, dto: PlaylistsDto) -> Vec<String> {
        let new: Vec<String> = dto.unreadable.iter().filter(|name| self.unreadable_shown.insert((*name).clone())).cloned().collect();
        self.playlists_dto = Some(dto);
        self.regroup_playlists();
        self.refind_page(false);
        new
    }

    /// Which photos exist (`photos-changed`).
    pub fn set_photos(&mut self, dto: PhotosDto) {
        let keys = |names: Vec<String>| names.into_iter().map(|n| name_key(&n)).collect();
        self.photos = PhotoKeys { artists: keys(dto.artists), genres: keys(dto.genres), playlists: keys(dto.playlists) };
        self.photo_version = dto.version;
        self.groups_version += 1;
    }

    pub fn photos(&self) -> (&PhotoKeys, u64) {
        (&self.photos, self.photo_version)
    }

    /// The groups tab's search; true when it changed the search.
    pub fn set_group_query(&mut self, text: &str) -> bool {
        let changed = normalize_query(text) != normalize_query(&self.group_query);
        self.group_query = text.to_string();
        changed
    }

    /// Whether a group shows under the groups tab's search: by its shown names, its spellings and their aliases.
    fn group_shown(&self, shown: &[&str], names: &[String]) -> bool {
        let words: Vec<&str> = shown.iter().copied().chain(names.iter().map(String::as_str)).collect();
        group_matches(&self.index, &words, &self.group_query)
    }

    /// `tab`'s groups after its search (Songs: none).
    pub fn groups(&self, tab: Tab) -> GroupsView<'_> {
        match tab {
            Tab::Albums => GroupsView::Albums(self.albums.iter().filter(|g| self.group_shown(&[&g.title, &g.artist], &g.names)).collect()),
            Tab::Artists => GroupsView::Artists(self.artists.iter().filter(|g| self.group_shown(&[&g.name], &g.names)).collect()),
            Tab::Genres => GroupsView::Genres(self.genres.iter().filter(|g| self.group_shown(&[&g.name], &g.names)).collect()),
            Tab::Playlists | Tab::Songs => GroupsView::Playlists(self.playlists.iter().filter(|g| self.group_shown(&[&g.name], &[])).collect()),
        }
    }

    /// (shown, total) groups on `tab`.
    pub fn group_counts(&self, tab: Tab) -> (usize, usize) {
        let total = match tab {
            Tab::Albums => self.albums.len(),
            Tab::Artists => self.artists.len(),
            Tab::Genres => self.genres.len(),
            Tab::Playlists | Tab::Songs => self.playlists.len(),
        };
        (self.entries(tab).len(), total)
    }

    /// The status line on a browse tab ("12 albums", "3 of 12 albums").
    pub fn group_status(&self, tab: Tab) -> String {
        if self.scanning || !self.loaded {
            return self.status();
        }
        let (one, many) = nouns(tab);
        let (shown, total) = self.group_counts(tab);
        let all = format_count(total, one, many);
        if normalize_query(&self.group_query).is_empty() { all } else { format!("{} of {all}", format_number(shown)) }
    }

    /// What a browse tab says when it has no groups to show (main.js renderBrowse).
    pub fn group_empty(&self, tab: Tab) -> String {
        if !normalize_query(&self.group_query).is_empty() {
            format!("Nothing matches “{}”.", self.group_query.trim())
        } else if tab == Tab::Playlists {
            "No playlists yet. Right-click songs and choose Add to playlist.".into()
        } else {
            format!("No {} yet. They appear here once your music folder has songs.", nouns(tab).1)
        }
    }

    /// Open the page of `tab`'s group at `index` among those shown.
    pub fn open_page(&mut self, tab: Tab, index: usize) {
        let group = match self.groups(tab) {
            GroupsView::Albums(g) => g.get(index).map(|g| PageGroup::Album((*g).clone())),
            GroupsView::Artists(g) => g.get(index).map(|g| PageGroup::Artist((*g).clone())),
            GroupsView::Genres(g) => g.get(index).map(|g| PageGroup::Genre((*g).clone())),
            GroupsView::Playlists(g) => g.get(index).map(|g| PageGroup::Playlist((*g).clone())),
        };
        let Some(group) = group else { return };
        // A page opens unsearched, and leaves the tab's search behind (main.js openPage).
        self.group_query.clear();
        let songs = match &group {
            PageGroup::Playlist(g) => {
                let mut list = SongList::new();
                list.set_rows(g.rows.clone(), true, false);
                PageSongs::Playlist(list)
            }
            _ => {
                let mut list = SongList::new();
                list.set_rows(self.songs_of(&group), false, false);
                PageSongs::Songs(list)
            }
        };
        self.page = Some(OpenPage { group, songs });
    }

    /// An album's, artist's or genre's songs as shown.
    fn songs_of(&self, group: &PageGroup) -> Vec<ShownTrack> {
        let ids: &[TrackId] = match group {
            PageGroup::Album(g) => &g.track_ids,
            PageGroup::Artist(g) => &g.track_ids,
            PageGroup::Genre(g) => &g.track_ids,
            PageGroup::Playlist(g) => &g.track_ids,
        };
        ids.iter().filter_map(|&id| self.track(id).cloned()).collect()
    }

    pub fn close_page(&mut self) {
        self.page = None;
    }

    pub fn page(&mut self) -> Option<&mut OpenPage> {
        self.page.as_mut()
    }

    /// Show the song `id` in the Songs list (main.js onReveal): selected alone, a search that
    /// hides it cleared. Gives its row, to bring into view; None when it isn't in the library.
    pub fn reveal(&mut self, id: TrackId) -> Option<usize> {
        let row_of = |list: &SongList<ShownTrack>| (0..list.visible().len()).find(|&r| list.row(r).is_some_and(|s| s.track.id == id));
        let row = match row_of(&self.songs) {
            Some(row) => row,
            None => {
                self.search(Tab::Songs, "");
                row_of(&self.songs)?
            }
        };
        self.songs.select_keys(&[id as u64]);
        Some(row)
    }

    /// A tab was chosen (even the one already chosen): its page closes and the search is
    /// cleared (main.js setTab).
    pub fn choose_tab(&mut self) {
        self.close_page();
        self.search(Tab::Songs, "");
        self.set_group_query("");
    }

    pub fn page_open(&self) -> bool {
        self.page.is_some()
    }

    /// The page's title, the line under it (an album's artist) and its counts ("12 songs, 52 min").
    pub fn page_lines(&self) -> Option<(String, Option<String>, String)> {
        let page = self.page.as_ref()?;
        let (count, duration): (usize, u64) = match &page.songs {
            PageSongs::Songs(list) => (list.rows().len(), list.rows().iter().map(|t| t.track.duration_ms.unwrap_or(0)).sum()),
            PageSongs::Playlist(list) => (list.rows().len(), list.rows().iter().map(|r| r.duration_ms.unwrap_or(0)).sum()),
        };
        let (title, subtitle, counts) = match &page.group {
            PageGroup::Album(g) => (g.title.clone(), Some(g.artist.clone()), format_count(count, "song", "songs")),
            PageGroup::Artist(g) => {
                let mut counts = format_count(count, "song", "songs");
                if g.album_count > 0 {
                    counts = format!("{counts}, {}", format_count(g.album_count, "album", "albums"));
                }
                (g.name.clone(), None, counts)
            }
            PageGroup::Genre(g) => (g.name.clone(), None, format_count(count, "song", "songs")),
            PageGroup::Playlist(g) => (g.name.clone(), None, format_count(count, "song", "songs")),
        };
        Some((title, subtitle, format!("{counts}, {}", format_duration(duration))))
    }

    /// The search field's text where the person is: a page's, the Songs tab's, or a browse tab's.
    pub fn search_text(&self, tab: Tab) -> &str {
        match (&self.page, tab) {
            (Some(page), _) => page.songs.query(),
            (None, Tab::Songs) => self.songs.query(),
            (None, _) => &self.group_query,
        }
    }

    /// Search where the person is; true when it changed the search.
    pub fn search(&mut self, tab: Tab, text: &str) -> bool {
        match (&mut self.page, tab) {
            (Some(page), _) => page.songs.set_query(text),
            (None, Tab::Songs) => self.songs.set_query(text),
            (None, _) => self.set_group_query(text),
        }
    }

    /// The list the keyboard works on: the open page's, or the Songs tab's (none on a browse tab).
    pub fn list(&mut self, tab: Tab) -> Option<&mut dyn crate::songlist::ActiveList> {
        match (&mut self.page, tab) {
            (Some(page), _) => Some(match &mut page.songs {
                PageSongs::Songs(list) => list,
                PageSongs::Playlist(list) => list,
            }),
            (None, Tab::Songs) => Some(&mut self.songs),
            (None, _) => None,
        }
    }

    /// Up next's heading for songs played from where the person is (main.js pageLabel, searchLabel).
    pub fn play_label(&self, tab: Tab) -> String {
        match (&self.page, self.page_lines()) {
            (Some(_), Some((title, _, _))) => format!("Next from {title}"),
            _ => crate::nowplaying::context_label(self.search_text(tab)),
        }
    }

    /// The open page's picture.
    pub fn page_picture(&self) -> Option<music_backend::view::pictures::Picture> {
        use music_backend::view::pictures::picture_of;
        let page = self.page.as_ref()?;
        Some(match &page.group {
            PageGroup::Album(g) => picture_of(g, &self.photos),
            PageGroup::Artist(g) => picture_of(g, &self.photos),
            PageGroup::Genre(g) => picture_of(g, &self.photos),
            PageGroup::Playlist(g) => picture_of(g, &self.photos),
        })
    }

    /// The open playlist page: its name, revision, the selected entries' places, and whether rows can move.
    pub fn playlist_page(&self) -> Option<(String, u64, Vec<usize>, bool)> {
        let page = self.page.as_ref()?;
        let (PageGroup::Playlist(group), PageSongs::Playlist(list)) = (&page.group, &page.songs) else { return None };
        let mut keys: Vec<usize> = list.selected_keys().into_iter().map(|k| k as usize).collect();
        keys.sort_unstable();
        Some((group.name.clone(), group.revision, keys, list.movable()))
    }

    /// Select these entries on the playlist page named `name` (moved rows at their new places).
    pub fn select_in_playlist(&mut self, name: &str, keys: &[u64]) -> Option<usize> {
        let page = self.page.as_mut()?;
        let (PageGroup::Playlist(group), PageSongs::Playlist(list)) = (&page.group, &mut page.songs) else { return None };
        if group.name != name {
            return None;
        }
        list.select_keys(keys);
        list.focus()
    }

    /// `tab`'s group at `index` among those shown.
    pub fn group_at(&self, tab: Tab, index: usize) -> Option<PageGroup> {
        match self.groups(tab) {
            GroupsView::Albums(g) => g.get(index).map(|g| PageGroup::Album((*g).clone())),
            GroupsView::Artists(g) => g.get(index).map(|g| PageGroup::Artist((*g).clone())),
            GroupsView::Genres(g) => g.get(index).map(|g| PageGroup::Genre((*g).clone())),
            GroupsView::Playlists(g) => g.get(index).map(|g| PageGroup::Playlist((*g).clone())),
        }
    }

    /// A group's menu: off what can't apply.
    pub fn group_menu(&self, group: &PageGroup) -> crate::ui::menu::GroupMenu {
        use music_backend::view::pictures::picture_of;
        let own_photo = match group {
            PageGroup::Album(_) => true,
            PageGroup::Artist(g) => picture_of(g, &self.photos).photo.is_some(),
            PageGroup::Genre(g) => picture_of(g, &self.photos).photo.is_some(),
            PageGroup::Playlist(g) => picture_of(g, &self.photos).photo.is_some(),
        };
        let playlists = self.add_to_playlist_items().into_iter().skip(1).collect();
        crate::ui::menu::GroupMenu { empty: group.track_ids().is_empty(), own_photo, playlist: matches!(group, PageGroup::Playlist(_)), playlists, page: false }
    }

    /// Whose photo, for set_photo and remove_photo (main.js photoTarget): an album's songs as of
    /// scan `generation`; a merged group's photo is under `name`, else the spelling whose photo
    /// shows, else its first.
    pub fn photo_target(&self, group: &PageGroup, generation: u64, name: Option<&str>) -> music_backend::photos::PhotoTarget {
        use music_backend::photos::PhotoTarget;
        let named = |names: &[String], own: &str| name.map(str::to_string).or_else(|| self.photo_names(group).into_iter().next()).or_else(|| names.first().cloned()).unwrap_or_else(|| own.to_string());
        match group {
            PageGroup::Album(g) => PhotoTarget::Album { track_ids: g.track_ids.clone(), generation },
            PageGroup::Artist(g) => PhotoTarget::Artist { name: named(&g.names, &g.name) },
            PageGroup::Genre(g) => PhotoTarget::Genre { name: named(&g.names, &g.name) },
            PageGroup::Playlist(g) => PhotoTarget::Playlist { name: named(&[], &g.name) },
        }
    }

    /// The spellings of a group that have a photo (all of them go when it's removed).
    pub fn photo_names(&self, group: &PageGroup) -> Vec<String> {
        use music_backend::view::pictures::photo_names;
        match group {
            PageGroup::Album(_) => Vec::new(),
            PageGroup::Artist(g) => photo_names(g, &self.photos),
            PageGroup::Genre(g) => photo_names(g, &self.photos),
            PageGroup::Playlist(g) => photo_names(g, &self.photos),
        }
    }

    /// The open page's group.
    pub fn page_group(&self) -> Option<PageGroup> {
        self.page.as_ref().map(|p| p.group.clone())
    }

    /// Whether the open page is the playlist `name`.
    pub fn page_is_playlist(&self, name: &str) -> bool {
        matches!(&self.page, Some(OpenPage { group: PageGroup::Playlist(g), .. }) if g.name == name)
    }

    /// A rename of the playlist `old` to `new` is on its way: its open page follows it, whichever
    /// comes first, the playlists changing or the rename's answer (main.js renamePlaylist).
    pub fn follow_rename(&mut self, old: &str, new: &str) {
        if let Some(OpenPage { group: PageGroup::Playlist(g), .. }) = &mut self.page
            && g.name == old
        {
            g.name = new.to_string();
            g.key = name_key(new);
        }
        self.renaming = Some((old.to_string(), new.to_string()));
    }

    /// The rename's answer came: the playlists from now on have the name it left.
    pub fn rename_done(&mut self) {
        self.renaming = None;
    }

    /// Songs without a genre (Settings → Advanced; main.js genresSetting).
    pub fn songs_without_genre(&self) -> usize {
        music_backend::view::genres::genre_lookups(&self.tracks).iter().map(|l| l.track_ids.len()).sum()
    }

    /// The songs as in their files.
    pub fn tracks(&self) -> &[music_backend::backend::TrackDto] {
        &self.tracks
    }

    /// The music folder's whole path, if one is chosen.
    pub fn root(&self) -> Option<&str> {
        self.root.as_deref()
    }

    /// The scanning flag (Edit… is off while a scan runs).
    pub fn scanning(&self) -> bool {
        self.scanning
    }

    /// The status line where the person is.
    pub fn status_line(&self, tab: Tab) -> String {
        match (&self.page, tab) {
            (Some(_), _) => self.page_status(),
            (None, Tab::Songs) => self.status(),
            (None, _) => self.group_status(tab),
        }
    }

    /// The status line on a page ("2 songs", "1 of 2 songs"; main.js renderStatus).
    pub fn page_status(&self) -> String {
        if self.scanning {
            return self.status();
        }
        let Some(page) = &self.page else { return String::new() };
        let (shown, total) = page.songs.counts();
        let all = format_count(total, "song", "songs");
        if normalize_query(page.songs.query()).is_empty() { all } else { format!("{} of {all}", format_number(shown)) }
    }

    /// Build the groups again (the songs, aliases, language or playlists changed), and keep the
    /// open page on its group, or close it when the group is gone (main.js refreshPage).
    fn regroup(&mut self, renumbered: bool) {
        let naming = AliasNaming { index: &self.index, lang: self.lang };
        self.albums = group_albums(&self.tracks, &naming);
        self.artists = group_artists(&self.tracks, &naming);
        self.genres = group_genres(&self.tracks, &naming);
        self.regroup_playlists();
        self.refind_page(renumbered);
    }

    /// The playlists' groups again (the playlists, songs, aliases or language changed).
    fn regroup_playlists(&mut self) {
        let shown: HashMap<TrackId, ShownTrack> = self.songs.rows().iter().map(|t| (t.track.id, t.clone())).collect();
        self.playlists = self.playlists_dto.as_ref().map(|dto| playlist_groups(dto, &shown)).unwrap_or_default();
        self.groups_version += 1;
    }

    /// The open page's group in the groups made anew, or the page closes (main.js refreshPage).
    fn refind_page(&mut self, renumbered: bool) {
        let Some(page) = self.page.take() else { return };
        let found = match &page.group {
            PageGroup::Album(g) => find_group(GroupKind::Albums, g, &self.albums).map(|i| PageGroup::Album(self.albums[i].clone())),
            PageGroup::Artist(g) => find_group(GroupKind::Artists, g, &self.artists).map(|i| PageGroup::Artist(self.artists[i].clone())),
            PageGroup::Genre(g) => find_group(GroupKind::Genres, g, &self.genres).map(|i| PageGroup::Genre(self.genres[i].clone())),
            PageGroup::Playlist(g) => {
                // A rename on its way: the page has the new name; until the playlists say so, it's under the old one.
                let old = self.renaming.as_ref().filter(|(_, new)| *new == g.name).map(|(old, _)| PlaylistGroup { name: old.clone(), ..g.clone() });
                find_group(GroupKind::Playlists, g, &self.playlists)
                    .or_else(|| old.and_then(|old| find_group(GroupKind::Playlists, &old, &self.playlists)))
                    .map(|i| PageGroup::Playlist(self.playlists[i].clone()))
            }
        };
        let Some(group) = found else { return };
        let mut songs = page.songs;
        match (&mut songs, &group) {
            (PageSongs::Playlist(list), PageGroup::Playlist(g)) => {
                list.set_rows(g.rows.clone(), true, false);
                // Rows are places in the playlist: when it changed, the same places may be other songs.
                if !matches!(&page.group, PageGroup::Playlist(old) if old.revision == g.revision) {
                    list.clear_selection();
                }
            }
            (PageSongs::Songs(list), _) => list.set_rows(self.songs_of(&group), false, renumbered),
            _ => return,
        }
        self.page = Some(OpenPage { group, songs });
    }

    pub fn set_library(&mut self, lib: LibraryDto) {
        // A new scan numbers the songs anew: the selection follows the files, not the ids.
        let renumbered = self.loaded && lib.generation != self.generation;
        self.generation = lib.generation;
        self.root = lib.root;
        self.root_name = lib.root_name;
        self.scanning = lib.scanning;
        if !lib.scanning {
            self.scan = None;
        }
        self.tracks = lib.tracks;
        self.loaded = true;
        self.reshow(renumbered);
    }

    /// A scan's progress (`library-scan`).
    pub fn set_scan(&mut self, done: usize, total: usize) {
        self.scanning = true;
        self.scan = Some((done, total));
    }

    pub fn set_aliases(&mut self, rows: Vec<Alias>) {
        self.index = AliasIndex::new(&rows);
        self.reshow(false);
    }

    pub fn set_language(&mut self, lang: Lang) {
        self.lang = lang;
        self.reshow(false);
    }

    /// The songs as shown and their search text, made again after the library, aliases or language change.
    fn reshow(&mut self, renumbered: bool) {
        let shown: Vec<ShownTrack> = self.tracks.iter().map(|t| shown_track(&self.index, self.lang, t)).collect();
        self.by_id = shown.iter().enumerate().map(|(i, t)| (t.track.id, i)).collect();
        self.songs.set_rows(shown, false, renumbered);
        self.regroup(renumbered);
    }

    /// The scan generation the ids come from.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The Songs tab's list.
    pub fn songs(&mut self) -> &mut SongList<ShownTrack> {
        &mut self.songs
    }

    #[cfg(test)]
    /// The search field's text; true when it changed the search (not just how it's written).
    pub fn set_query(&mut self, text: &str) -> bool {
        self.songs.set_query(text)
    }

    pub fn query(&self) -> &str {
        self.songs.query()
    }

    pub fn shown(&self) -> &[ShownTrack] {
        self.songs.rows()
    }

    /// The rows after search and sort, as indexes into [`Model::shown`].
    pub fn visible(&self) -> &[usize] {
        self.songs.visible()
    }

    #[cfg(test)]
    pub fn click_header(&mut self, key: SortKey) {
        self.songs.click_header(key);
    }

    #[cfg(test)]
    pub fn sort(&self) -> Option<(SortKey, bool)> {
        self.songs.sort()
    }

    #[cfg(test)]
    pub fn click_row(&mut self, row: usize, ctrl: bool, shift: bool) {
        self.songs.click_row(row, ctrl, shift);
    }

    #[cfg(test)]
    pub fn select_all(&mut self) {
        self.songs.select_all();
    }

    #[cfg(test)]
    pub fn move_focus(&mut self, delta: isize, extend: bool) {
        self.songs.move_focus(delta, extend);
    }

    #[cfg(test)]
    pub fn selected_ids(&self) -> Vec<TrackId> {
        self.songs.selected_ids()
    }

    #[cfg(test)]
    pub fn focus(&self) -> Option<usize> {
        self.songs.focus()
    }

    /// Playing visible row `row`: the list as shown, and where to start.
    pub fn play_request(&self, row: usize) -> Option<(Vec<TrackId>, usize)> {
        self.songs.play_request(row)
    }

    /// Whether a search hides songs.
    fn filtered(&self) -> bool {
        self.songs.filtered()
    }

    /// The status line on the Songs tab (main.js renderStatus).
    pub fn status(&self) -> String {
        if self.scanning {
            return match self.scan {
                Some((done, total)) if total > 0 => format!("Scanning {} of {}", format_number(done), format_number(total)),
                _ => "Scanning…".into(),
            };
        }
        if !self.loaded {
            return String::new();
        }
        let total = format_count(self.shown().len(), "track", "tracks");
        if self.filtered() { format!("{} of {total}", format_number(self.visible().len())) } else { total }
    }

    /// The songs whose covers the full lyrics view tries for `id`, first first: its own, then up
    /// to three more of its album, by the files' tags (main.js coverIdsFor).
    pub fn cover_ids_for(&self, id: TrackId) -> Vec<TrackId> {
        use music_backend::view::groups::{Plain, album_key_of};
        let Some(track) = self.by_id.get(&id).map(|&i| &self.songs.rows()[i].track) else { return vec![id] };
        if track.album.as_deref().is_none_or(|album| album.trim().is_empty()) {
            return vec![id];
        }
        let album = album_key_of(track, &Plain);
        let others = self.tracks.iter().filter(|t| t.id != id && album_key_of(t, &Plain) == album).take(3);
        std::iter::once(id).chain(others.map(|t| t.id)).collect()
    }

    /// What the library says instead of its list on `tab` (`page`: a page is open), if anything
    /// (main.js renderEmpty: #empty lies over every tab and page). No folder, a scan of a folder
    /// with no songs yet, no music in it; and on the Songs list, a search that matches nothing.
    pub fn empty(&self, tab: Tab, page: bool) -> Option<Empty> {
        const FORMATS: &str = "MP3, FLAC, WAV, OGG and M4A";
        let empty = |title: &str, text: String, action: Option<&str>| Some(Empty { title: title.into(), text, action: action.map(Into::into) });
        if !self.loaded {
            None
        } else if self.scanning && self.shown().is_empty() {
            empty("Scanning your music", "This can take a minute the first time.".into(), None)
        } else if self.root.is_none() {
            empty("Choose your music folder", format!("Music Player plays {FORMATS} files from a folder on this computer."), Some("Choose folder"))
        } else if self.shown().is_empty() {
            let folder = self.root_name.as_deref().unwrap_or_default();
            empty("No music in this folder", format!("Music Player looks for {FORMATS} files in {folder} and its subfolders."), Some("Choose another folder"))
        } else if tab == Tab::Songs && !page && self.visible().is_empty() && self.filtered() {
            empty("No matches", format!("Nothing in your library matches “{}”.", self.query().trim()), Some("Clear search"))
        } else {
            None
        }
    }

    /// The now-playing panel's title, artist and album for `current` (player.js np-*). Nothing
    /// playing: no title (each look says so its own way) and how to play a song in the artist's
    /// place.
    pub fn panel_names(&self, current: Option<TrackId>) -> (String, String, String) {
        let song = current.and_then(|id| self.track(id));
        song.map_or((String::new(), "Double-click a song to play it.".into(), String::new()), |s| {
            (s.title.clone(), s.artist.clone().unwrap_or_else(|| "Unknown artist".into()), s.album.clone().unwrap_or_default())
        })
    }

    /// The player bar's words for `current` (the playing song), or the reason nothing can play.
    pub fn player_line(&self, current: Option<TrackId>, audio_error: Option<&str>) -> PlayerLine {
        let song = current.and_then(|id| self.track(id));
        PlayerLine {
            title: song.map(|t| t.title.clone()).unwrap_or_default(),
            artist: song.and_then(|t| t.artist.clone()).unwrap_or_default(),
            error: audio_error.map(|_| NO_AUDIO.to_string()),
        }
    }

    /// A song as shown, by its id.
    pub fn track(&self, id: TrackId) -> Option<&ShownTrack> {
        self.by_id.get(&id).map(|&i| &self.songs.rows()[i])
    }
}

/// The folder button's tooltip: the folder's whole path and what a click does (main.js setLibrary).
pub fn folder_tip(root: Option<&str>) -> String {
    match root {
        Some(root) => format!("{root}\nClick to choose another folder"),
        None => "Choose your music folder".into(),
    }
}

/// The lossless badge (player.js): how the song reaches the speakers.
pub fn badge(output: &music_core::OutputInfo) -> String {
    match output.mode {
        music_core::OutputMode::BitPerfect => format!("Bit-perfect · {}", output.format),
        music_core::OutputMode::Exclusive => format!("Exclusive · {}", output.format),
        music_core::OutputMode::Shared => "Shared".into(),
    }
}

/// Repeat's next mode on a click: off → all → one → off.
pub fn next_repeat(repeat: music_core::Repeat) -> music_core::Repeat {
    use music_core::Repeat::*;
    match repeat {
        Off => All,
        All => One,
        One => Off,
    }
}

/// The repeat button's tooltip.
pub fn repeat_label(repeat: music_core::Repeat) -> &'static str {
    match repeat {
        music_core::Repeat::Off => "Repeat: off",
        music_core::Repeat::All => "Repeat: all",
        music_core::Repeat::One => "Repeat: one",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_backend::backend::TrackDto;

    fn track(id: TrackId, title: &str, artist: Option<&str>) -> TrackDto {
        TrackDto {
            id,
            title: title.into(),
            artist: artist.map(Into::into),
            album: None,
            album_artist: None,
            track_no: None,
            disc_no: None,
            duration_ms: Some(1000 * (id as u64 + 1)),
            genre: None,
            file: format!("{title}.flac"),
            folder: String::new(),
        }
    }

    fn library(tracks: Vec<TrackDto>) -> LibraryDto {
        LibraryDto { root: Some("/music".into()), root_name: Some("music".into()), scanning: false, generation: 1, audio_error: None, tracks }
    }

    fn model(tracks: Vec<TrackDto>) -> Model {
        let mut m = Model::new();
        m.set_library(library(tracks));
        m
    }

    fn three() -> Model {
        model(vec![track(0, "Rain", Some("Yorushika")), track(1, "Lemon", Some("Kenshi Yonezu")), track(2, "Ame", None)])
    }

    fn ids(m: &Model) -> Vec<TrackId> {
        m.visible().iter().map(|&i| m.shown()[i].track.id).collect()
    }

    #[test]
    fn sorting_cycles_ascending_descending_off() {
        let mut m = three();
        m.click_header(SortKey::Title);
        assert_eq!((m.sort(), ids(&m)), (Some((SortKey::Title, true)), vec![2, 1, 0]));
        m.click_header(SortKey::Title);
        assert_eq!((m.sort(), ids(&m)), (Some((SortKey::Title, false)), vec![0, 1, 2]));
        m.click_header(SortKey::Title);
        assert_eq!((m.sort(), ids(&m)), (None, vec![0, 1, 2]), "library order again");
        m.click_header(SortKey::Artist);
        assert_eq!(ids(&m), vec![1, 0, 2], "a song without an artist last");
    }

    #[test]
    fn search_and_sort_compose() {
        let mut m = three();
        m.set_query("  M ");
        m.click_header(SortKey::Title);
        assert_eq!(ids(&m), vec![2, 1], "Ame and Lemon have an m (Rain doesn't, nor its file name)");
    }

    #[test]
    fn shift_click_selects_a_range_and_ctrl_click_toggles() {
        let mut m = three();
        m.click_row(0, false, false);
        m.click_row(2, false, true);
        assert_eq!(m.selected_ids(), vec![0, 1, 2]);
        m.click_row(1, true, false);
        assert_eq!(m.selected_ids(), vec![0, 2]);
        m.click_row(1, false, false);
        assert_eq!(m.selected_ids(), vec![1]);
        m.select_all();
        assert_eq!(m.selected_ids(), vec![0, 1, 2]);
        m.click_row(0, false, false);
        m.move_focus(1, true);
        assert_eq!((m.focus(), m.selected_ids()), (Some(1), vec![0, 1]));
        m.move_focus(5, false);
        assert_eq!((m.focus(), m.selected_ids()), (Some(2), vec![2]), "stops at the last row");
    }

    #[test]
    fn a_new_query_keeps_only_visible_selected_songs() {
        let mut m = three();
        m.select_all();
        m.set_query("lemon");
        assert_eq!(m.selected_ids(), vec![1]);
        m.set_query("");
        assert_eq!(m.selected_ids(), vec![1], "hidden songs left the selection");
    }

    #[test]
    fn play_request_is_the_list_as_shown() {
        let mut m = three();
        m.click_header(SortKey::Title);
        assert_eq!(m.play_request(1), Some((vec![2, 1, 0], 1)));
    }

    #[test]
    fn status_reads_as_in_the_web_ui() {
        let mut m = three();
        assert_eq!(m.status(), "3 tracks");
        m.set_query("lemon");
        assert_eq!(m.status(), "1 of 3 tracks");
        let mut scanning = Model::new();
        scanning.set_library(LibraryDto { scanning: true, ..library(vec![]) });
        assert_eq!(scanning.status(), "Scanning…");
        scanning.set_scan(3, 10);
        assert_eq!(scanning.status(), "Scanning 3 of 10");
        assert_eq!(Model::new().status(), "", "nothing before the library arrives");
        let big = model((0..1200).map(|i| track(i, "x", None)).collect());
        assert_eq!(big.status(), "1,200 tracks");
    }

    #[test]
    fn empty_states_for_no_folder_an_empty_folder_and_no_matches() {
        let formats = "MP3, FLAC, WAV, OGG and M4A";
        let mut none = Model::new();
        assert_eq!(none.empty(Tab::Songs, false), None, "nothing before the library arrives");
        none.set_library(LibraryDto { root: None, root_name: None, ..library(vec![]) });
        assert_eq!(
            none.empty(Tab::Songs, false),
            Some(Empty { title: "Choose your music folder".into(), text: format!("Music Player plays {formats} files from a folder on this computer."), action: Some("Choose folder".into()) })
        );
        let empty = model(vec![]);
        assert_eq!(
            empty.empty(Tab::Songs, false),
            Some(Empty { title: "No music in this folder".into(), text: format!("Music Player looks for {formats} files in music and its subfolders."), action: Some("Choose another folder".into()) })
        );
        let mut scanning = Model::new();
        scanning.set_library(LibraryDto { scanning: true, ..library(vec![]) });
        assert_eq!(scanning.empty(Tab::Songs, false).unwrap().title, "Scanning your music");
        let mut m = three();
        m.set_query("zzz");
        assert_eq!(m.empty(Tab::Songs, false), Some(Empty { title: "No matches".into(), text: "Nothing in your library matches “zzz”.".into(), action: Some("Clear search".into()) }));
        m.set_query("rain");
        assert_eq!(m.empty(Tab::Songs, false), None);
    }

    #[test]
    fn the_librarys_empty_states_cover_every_tab_and_page() {
        // main.js renderEmpty: #empty lies over the whole library, whichever tab or page shows.
        let mut none = Model::new();
        none.set_library(LibraryDto { root: None, root_name: None, ..library(vec![]) });
        let empty = model(vec![]);
        let mut scanning = Model::new();
        scanning.set_library(LibraryDto { scanning: true, ..library(vec![]) });
        for tab in Tab::ALL {
            for page in [false, true] {
                assert_eq!(none.empty(tab, page).unwrap().title, "Choose your music folder", "{tab:?} {page}");
                assert_eq!(empty.empty(tab, page).unwrap().title, "No music in this folder", "{tab:?} {page}");
                assert_eq!(scanning.empty(tab, page).unwrap().title, "Scanning your music", "{tab:?} {page}");
            }
        }
        // A library with music: the tabs show their own lists (or say they're empty themselves).
        let mut m = three();
        for tab in Tab::ALL {
            assert_eq!(m.empty(tab, false), None, "{tab:?}");
        }
        // No matches is the Songs list's own, not a page's or another tab's.
        m.set_query("zzz");
        assert_eq!(m.empty(Tab::Songs, true), None, "a page's search");
        assert_eq!(m.empty(Tab::Albums, false), None);
        assert_eq!(m.empty(Tab::Songs, false).unwrap().title, "No matches");
        // A scan with songs already in: they show meanwhile.
        let mut rescanning = three();
        rescanning.set_scan(1, 3);
        assert_eq!(rescanning.empty(Tab::Albums, false), None);
    }

    #[test]
    fn the_folder_buttons_tooltip_names_the_folder() {
        // main.js setLibrary: the folder's whole path, then what a click does.
        assert_eq!(folder_tip(None), "Choose your music folder");
        assert_eq!(folder_tip(Some("/home/ada/Music")), "/home/ada/Music\nClick to choose another folder");
    }

    fn on_album(id: TrackId, album: Option<&str>, album_artist: Option<&str>, artist: Option<&str>) -> TrackDto {
        TrackDto { album: album.map(Into::into), album_artist: album_artist.map(Into::into), ..track(id, &format!("song {id}"), artist) }
    }

    #[test]
    fn a_songs_cover_can_stand_in_for_another_on_its_album() {
        // main.js coverIdsFor: the song, then up to three more of its album (by its tags: the
        // album and its album artist, else artist), in library order.
        let m = model(vec![
            on_album(0, Some("Dawn"), None, Some("Aimer")),
            on_album(1, Some("Dawn"), None, Some("Aimer")),
            on_album(2, Some("Dawn"), Some("Aimer"), Some("Aimer feat. X")),
            on_album(3, Some("Dawn"), None, Some("Someone else")),
            on_album(4, Some("dawn"), None, Some("aimer")),
            on_album(5, Some("Dawn"), None, Some("Aimer")),
            on_album(6, None, None, Some("Aimer")),
            on_album(7, Some("  "), None, Some("Aimer")),
        ]);
        assert_eq!(m.cover_ids_for(1), vec![1, 0, 2, 4], "at most three more; another artist's Dawn isn't this album");
        assert_eq!(m.cover_ids_for(3), vec![3], "nothing else on that album");
        assert_eq!(m.cover_ids_for(6), vec![6], "no album: its own cover only");
        assert_eq!(m.cover_ids_for(7), vec![7], "a blank album is no album");
        assert_eq!(m.cover_ids_for(99), vec![99], "a song not in the library");
    }

    #[test]
    fn the_panel_says_how_to_play_a_song_while_nothing_plays() {
        // player.js: np-title "Nothing playing" (each look says it its way), np-artist this.
        let m = three();
        assert_eq!(m.panel_names(None), (String::new(), "Double-click a song to play it.".into(), String::new()));
        assert_eq!(m.panel_names(Some(99)), (String::new(), "Double-click a song to play it.".into(), String::new()), "a song not in the library");
        assert_eq!(m.panel_names(Some(0)), ("Rain".into(), "Yorushika".into(), String::new()));
        assert_eq!(m.panel_names(Some(2)).1, "Unknown artist");
    }

    #[test]
    fn every_tab_is_kept_in_the_settings_as_itself() {
        for tab in Tab::ALL {
            assert_eq!(Tab::from_setting(tab.setting()), tab);
        }
    }

    #[test]
    fn placeholders_match_the_web_ui() {
        assert_eq!(placeholder(Tab::Songs, false), "Search songs, artists, albums");
        assert_eq!(placeholder(Tab::Albums, false), "Search albums");
        assert_eq!(placeholder(Tab::Artists, false), "Search artists");
        assert_eq!(placeholder(Tab::Genres, false), "Search genres");
        assert_eq!(placeholder(Tab::Playlists, false), "Search playlists");
        assert_eq!(placeholder(Tab::Albums, true), "Search these songs");
    }

    #[test]
    fn player_state_without_an_engine_shows_the_audio_error() {
        let m = three();
        let line = m.player_line(None, Some("cpal: no default output device"));
        assert_eq!(
            line.error.as_deref(),
            Some("Music Player can't find a sound output. Connect speakers or headphones, then restart Music Player."),
            "the web UI's words, not the device library's"
        );
        let playing = m.player_line(Some(0), None);
        assert_eq!((playing.title.as_str(), playing.artist.as_str(), playing.error), ("Rain", "Yorushika", None));
        assert_eq!(m.player_line(None, None), PlayerLine { title: String::new(), artist: String::new(), error: None });
    }

    #[test]
    fn the_badge_says_how_the_song_reaches_the_speakers() {
        use music_core::{OutputInfo, OutputMode};
        let info = |mode, format: &str| OutputInfo { mode, format: format.into(), reason: None };
        assert_eq!(badge(&info(OutputMode::BitPerfect, "24-bit / 96 kHz")), "Bit-perfect · 24-bit / 96 kHz");
        assert_eq!(badge(&info(OutputMode::Exclusive, "44.1 kHz")), "Exclusive · 44.1 kHz");
        assert_eq!(badge(&info(OutputMode::Shared, "44.1 kHz")), "Shared");
    }

    #[test]
    fn repeat_cycles_off_all_one() {
        use music_core::Repeat;
        assert_eq!(next_repeat(Repeat::Off), Repeat::All);
        assert_eq!(next_repeat(Repeat::All), Repeat::One);
        assert_eq!(next_repeat(Repeat::One), Repeat::Off);
        assert_eq!(repeat_label(Repeat::Off), "Repeat: off");
        assert_eq!(repeat_label(Repeat::All), "Repeat: all");
        assert_eq!(repeat_label(Repeat::One), "Repeat: one");
    }

    #[test]
    #[cfg_attr(debug_assertions, ignore = "timed in release: cargo test --release")]
    fn typing_into_a_sorted_ten_thousand_song_list_is_quick() {
        let mut m = model((0..10_000).map(|i| track(i, &format!("Song {i}"), Some(&format!("Artist {}", i % 300)))).collect());
        m.click_header(SortKey::Title);
        let start = std::time::Instant::now();
        for query in ["s", "so", "son", "song", "song ", "song 9", "song 99", "song 9", "song", ""] {
            m.set_query(query);
        }
        let each = start.elapsed() / 10;
        assert!(each < std::time::Duration::from_millis(5), "{each:?} per keystroke");
        assert_eq!(m.visible().len(), 10_000);
    }

    #[test]
    fn after_a_rescan_the_selection_follows_the_files() {
        let mut m = three();
        m.click_row(1, false, false); // Lemon
        assert_eq!(m.selected_ids(), vec![1]);
        // A new song comes first: every id moves up by one.
        let renumbered = vec![track(0, "Aaa", None), track(1, "Rain", Some("Yorushika")), track(2, "Lemon", Some("Kenshi Yonezu")), track(3, "Ame", None)];
        m.set_library(LibraryDto { generation: 2, ..library(renumbered) });
        assert_eq!(m.selected_ids(), vec![2], "still Lemon, now id 2");
        assert_eq!(m.focus().map(|row| m.shown()[m.visible()[row]].title.clone()).as_deref(), Some("Lemon"));
    }

    #[test]
    fn set_query_says_when_the_search_changed() {
        let mut m = three();
        assert!(m.set_query("rain"));
        assert!(!m.set_query("  RAIN "), "the same search, written differently");
        assert!(m.set_query(""));
    }

    fn albums_library() -> Model {
        let mut tracks = vec![
            TrackDto { album: Some("Elma".into()), duration_ms: Some(120_000), ..track(0, "Rain", Some("Yorushika")) },
            TrackDto { album: Some("Elma".into()), duration_ms: Some(180_000), ..track(1, "Ame", Some("Yorushika")) },
            TrackDto { album: Some("Bootleg".into()), ..track(2, "Lemon", Some("Kenshi Yonezu")) },
        ];
        tracks[2].genre = Some("J-Pop".into());
        model(tracks)
    }

    fn names(view: GroupsView) -> Vec<String> {
        match view {
            GroupsView::Albums(g) => g.iter().map(|a| a.title.clone()).collect(),
            GroupsView::Artists(g) => g.iter().map(|a| a.name.clone()).collect(),
            GroupsView::Genres(g) => g.iter().map(|a| a.name.clone()).collect(),
            GroupsView::Playlists(g) => g.iter().map(|a| a.name.clone()).collect(),
        }
    }

    #[test]
    fn groups_follow_the_search() {
        let mut m = albums_library();
        assert_eq!(names(m.groups(Tab::Albums)), ["Bootleg", "Elma"], "by artist: Kenshi Yonezu before Yorushika");
        assert_eq!(names(m.groups(Tab::Artists)), ["Kenshi Yonezu", "Yorushika"]);
        assert_eq!(names(m.groups(Tab::Genres)), ["J-Pop", "No genre"]);
        assert!(m.set_group_query("yoru"));
        assert_eq!(names(m.groups(Tab::Albums)), ["Elma"], "an album by its artist");
        assert_eq!(names(m.groups(Tab::Artists)), ["Yorushika"]);
    }

    #[test]
    fn the_status_counts_groups() {
        let mut m = albums_library();
        assert_eq!(m.group_status(Tab::Albums), "2 albums");
        assert_eq!(m.group_status(Tab::Genres), "2 genres");
        m.set_group_query("elma");
        assert_eq!(m.group_status(Tab::Albums), "1 of 2 albums");
        assert_eq!(m.group_empty(Tab::Artists), "Nothing matches “elma”.");
        m.set_group_query("");
        assert_eq!(m.group_empty(Tab::Playlists), "No playlists yet. Right-click songs and choose Add to playlist.");
        assert_eq!(Model::new().group_empty(Tab::Albums), "No albums yet. They appear here once your music folder has songs.");
    }

    #[test]
    fn choosing_a_tab_closes_the_page_and_clears_the_search() {
        // main.js setTab: even for the tab already chosen.
        let mut m = albums_library();
        m.search(Tab::Songs, "elma");
        m.set_group_query("yoru");
        m.open_page(Tab::Albums, 1);
        m.search(Tab::Albums, "x");
        m.choose_tab();
        assert!(!m.page_open());
        assert_eq!(m.search_text(Tab::Songs), "");
        assert_eq!(m.search_text(Tab::Albums), "");
    }

    #[test]
    fn the_playing_song_is_shown_in_the_list() {
        // main.js onReveal: the song selected alone and in view; a search that hides it is cleared.
        let mut m = albums_library();
        m.songs().click_row(0, false, false);
        m.songs().click_row(1, true, false);
        let row = m.reveal(2).expect("Lemon is in the list");
        assert_eq!(m.songs().selected_ids(), vec![2]);
        assert_eq!(m.songs().row(row).map(|s| s.track.id), Some(2));
        m.search(Tab::Songs, "rain");
        let row = m.reveal(2).expect("the search is cleared to show it");
        assert_eq!(m.search_text(Tab::Songs), "");
        assert_eq!(m.songs().row(row).map(|s| s.track.id), Some(2));
        assert_eq!(m.reveal(99), None, "not in the library");
    }

    #[test]
    fn page_lines_read_as_in_the_web_ui() {
        let mut m = albums_library();
        m.open_page(Tab::Albums, 1);
        assert_eq!(m.page_lines(), Some(("Elma".into(), Some("Yorushika".into()), "2 songs, 5 min".into())));
        m.open_page(Tab::Artists, 1);
        assert_eq!(m.page_lines(), Some(("Yorushika".into(), None, "2 songs, 1 album, 5 min".into())));
    }

    #[test]
    fn a_page_counts_its_songs() {
        let mut m = albums_library();
        m.open_page(Tab::Albums, 1);
        assert_eq!(m.page_status(), "2 songs");
        m.page().unwrap().songs.set_query("rain");
        assert_eq!(m.page_status(), "1 of 2 songs");
    }

    #[test]
    fn an_open_page_follows_its_group_after_a_rescan() {
        let mut m = albums_library();
        m.open_page(Tab::Albums, 1); // Elma
        // A rescan adds a song first: every id moves on by one.
        let renumbered = vec![
            track(0, "New", None),
            TrackDto { album: Some("Elma".into()), ..track(1, "Rain", Some("Yorushika")) },
            TrackDto { album: Some("Elma".into()), ..track(2, "Ame", Some("Yorushika")) },
            TrackDto { album: Some("Bootleg".into()), ..track(3, "Lemon", Some("Kenshi Yonezu")) },
        ];
        m.set_library(LibraryDto { generation: 2, ..library(renumbered) });
        let page = m.page().expect("still open");
        let PageSongs::Songs(list) = &page.songs else { panic!("an album's songs") };
        let ids: Vec<u32> = list.visible().iter().map(|&i| list.rows()[i].track.id).collect();
        assert_eq!(ids.len(), 2);
        assert!(ids.iter().all(|&id| id == 1 || id == 2), "Elma's songs under their new ids: {ids:?}");
    }

    #[test]
    fn a_page_whose_group_is_gone_closes() {
        let mut m = albums_library();
        m.open_page(Tab::Albums, 0); // Bootleg
        m.set_library(LibraryDto { generation: 2, ..library(vec![track(0, "Rain", Some("Yorushika"))]) });
        assert!(!m.page_open());
    }

    #[test]
    fn card_lines_read_as_in_the_web_ui() {
        let m = albums_library();
        let details = |tab, list: bool| m.entries(tab).iter().map(|e| (e.title.clone(), if list { e.list_details.clone() } else { e.details.clone() })).collect::<Vec<_>>();
        assert_eq!(details(Tab::Albums, false)[1], ("Elma".into(), "Yorushika".into()));
        assert_eq!(details(Tab::Albums, true)[1], ("Elma".into(), "Yorushika, 2 songs".into()));
        assert_eq!(details(Tab::Artists, false)[1], ("Yorushika".into(), "2 songs, 1 album".into()));
        assert_eq!(details(Tab::Genres, false)[1], ("No genre".into(), "2 songs".into()));
        let artist = &m.entries(Tab::Artists)[1];
        assert!(artist.picture.round, "artists are round");
    }

    #[test]
    fn browse_entries_are_made_once_until_something_changes() {
        use std::rc::Rc;
        let mut m = albums_library();
        let first = m.entries(Tab::Albums);
        assert!(Rc::ptr_eq(&first, &m.entries(Tab::Albums)), "the next frame reuses them");
        m.set_group_query("elma");
        let searched = m.entries(Tab::Albums);
        assert_eq!(searched.len(), 1);
        m.set_group_query("");
        assert_eq!(m.entries(Tab::Artists).len(), 2);
        m.set_photos(PhotosDto { version: 7, artists: vec!["yorushika".into()], genres: vec![], playlists: vec![] });
        let artists = m.entries(Tab::Artists);
        let yorushika = artists.iter().find(|e| e.title == "Yorushika").expect("listed");
        assert_eq!(yorushika.picture.photo.as_deref(), Some("yorushika"), "a new photo shows");
        assert_eq!(m.entries(Tab::Playlists).len(), 0);
        m.set_playlists(road_trip(1, &[0]));
        assert_eq!(m.entries(Tab::Playlists).len(), 1, "a new playlist shows");
    }

    #[test]
    fn queue_toasts_name_one_song_or_count_them() {
        assert_eq!(queued_message("Playing next", 1, "Rain"), "Playing next: Rain");
        assert_eq!(queued_message("Added to queue", 1200, "Rain"), "Added to queue: 1,200 songs");
    }

    #[test]
    fn the_add_to_playlist_menu_lists_new_then_playlists_a_to_z() {
        use music_backend::playlists::PlaylistDto;
        let mut m = albums_library();
        assert_eq!(m.add_to_playlist_items(), ["New playlist…"]);
        let playlist = |name: &str| PlaylistDto { name: name.into(), revision: 1, entries: vec![] };
        // The backend lists playlists A–Z, case aside (backend/src/playlists.rs); the menu keeps that.
        m.set_playlists(PlaylistsDto { playlists: vec![playlist("ambient"), playlist("Jazz"), playlist("Rock")], unreadable: vec![] });
        assert_eq!(m.add_to_playlist_items(), ["New playlist…", "ambient", "Jazz", "Rock"]);
    }

    fn road_trip(revision: u64, ids: &[TrackId]) -> PlaylistsDto {
        use music_backend::playlists::{EntryDto, PlaylistDto};
        let entries = ids.iter().map(|&id| EntryDto { track_id: Some(id), label: String::new(), duration_ms: None }).collect();
        PlaylistsDto { playlists: vec![PlaylistDto { name: "Road Trip".into(), revision, entries }], unreadable: vec![] }
    }

    fn renamed(dto: PlaylistsDto, name: &str) -> PlaylistsDto {
        let mut dto = dto;
        dto.playlists[0].name = name.into();
        dto
    }

    #[test]
    fn a_renamed_playlists_page_follows_it_whichever_arrives_first() {
        let mut m = albums_library();
        m.set_playlists(road_trip(1, &[0, 1]));
        m.open_page(Tab::Playlists, 0);
        m.follow_rename("Road Trip", "Long Drive");
        // The backend's playlists-changed comes before the rename's own answer.
        m.set_playlists(renamed(road_trip(1, &[0, 1]), "Long Drive"));
        assert!(m.page_is_playlist("Long Drive"), "the page followed");
        m.set_playlists(renamed(road_trip(1, &[0, 1]), "Long Drive"));
        assert!(m.page_is_playlist("Long Drive"));
    }

    #[test]
    fn a_changed_playlist_drops_the_page_selection() {
        let mut m = albums_library();
        m.set_playlists(road_trip(1, &[0, 1, 2]));
        m.open_page(Tab::Playlists, 0);
        let selected = |m: &mut Model| match &m.page().unwrap().songs {
            PageSongs::Playlist(list) => list.selected_keys(),
            _ => panic!("a playlist"),
        };
        let select = |m: &mut Model| {
            if let PageSongs::Playlist(list) = &mut m.page().unwrap().songs {
                list.click_row(1, false, false);
            }
        };
        select(&mut m);
        m.set_playlists(road_trip(1, &[0, 1, 2]));
        assert_eq!(selected(&mut m), vec![1], "the same revision: kept");
        // Row 1 was removed: place 1 is another song now.
        m.set_playlists(road_trip(2, &[0, 2]));
        assert_eq!(selected(&mut m), Vec::<u64>::new(), "a new revision: the selection goes");
    }

    #[test]
    fn a_page_follows_its_group_after_an_alias_change() {
        use music_backend::aliases::Alias;
        let mut m = albums_library();
        m.open_page(Tab::Artists, 1); // Yorushika
        m.set_aliases(vec![Alias { en: Some("Yorushika".into()), kr: Some("요루시카".into()), jp: Some("ヨルシカ".into()) }]);
        let page = m.page().expect("still open");
        let PageSongs::Songs(list) = &page.songs else { panic!("an artist's songs") };
        let mut ids: Vec<u32> = list.rows().iter().map(|t| t.track.id).collect();
        ids.sort();
        assert_eq!(ids, vec![0, 1], "Yorushika's songs, not another artist's");
    }

    #[test]
    fn nudging_moves_one_place_and_keeps_the_rows_selected() {
        assert_eq!(nudge_plan(&[1, 2], 1, 5), Some((2, vec![2, 3])));
        assert_eq!(nudge_plan(&[1, 2], -1, 5), Some((0, vec![0, 1])));
        assert_eq!(nudge_plan(&[0], -1, 5), None, "the top");
        assert_eq!(nudge_plan(&[3, 4], 1, 5), None, "the bottom");
        // Dragging (playlists.js moveTarget, keepsOrder): rows 1 and 3 dropped at gap 5.
        assert_eq!(drop_plan(&[1, 3], 5), Some((3, vec![3, 4])));
        assert_eq!(drop_plan(&[3, 4], 0), Some((0, vec![0, 1])));
        assert_eq!(drop_plan(&[1, 2], 2), None, "dropped where they are");
        assert_eq!(drop_plan(&[1, 2], 3), None, "just under themselves: the same place");
        assert_eq!(drop_plan(&[], 2), None);
        assert_eq!(nudge_plan(&[], 1, 5), None);
    }

    #[test]
    fn unreadable_playlists_are_reported_once() {
        let mut m = albums_library();
        let with = |names: &[&str]| PlaylistsDto { playlists: vec![], unreadable: names.iter().map(|n| n.to_string()).collect() };
        assert_eq!(m.set_playlists(with(&["Bad"])), ["Bad"]);
        assert_eq!(m.set_playlists(with(&["Bad", "Worse"])), ["Worse"]);
        assert_eq!(m.set_playlists(with(&["Bad"])), Vec::<String>::new());
    }
}
