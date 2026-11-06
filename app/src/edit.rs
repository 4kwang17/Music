//! The edit dialog's state (editor.js): title, artist, album and genre for one
//! or several songs, written into the files.

use music_backend::backend::TrackDto;
use music_backend::view::text::{format_number, name_key};
use music_core::TrackId;
use music_core::tags::TagEdit;

/// The four fields, in the dialog's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Title,
    Artist,
    Album,
    Genre,
}

impl Field {
    pub const ALL: [Field; 4] = [Field::Title, Field::Artist, Field::Album, Field::Genre];

    pub fn label(self) -> &'static str {
        match self {
            Field::Title => "Title",
            Field::Artist => "Artist",
            Field::Album => "Album",
            Field::Genre => "Genre",
        }
    }

    fn of(self, t: &TrackDto) -> &str {
        match self {
            Field::Title => &t.title,
            Field::Artist => t.artist.as_deref().unwrap_or(""),
            Field::Album => t.album.as_deref().unwrap_or(""),
            Field::Genre => t.genre.as_deref().unwrap_or(""),
        }
    }
}

/// One of the four fields as the dialog holds it.
#[derive(Clone, Debug)]
pub struct FieldState {
    /// The value the songs share, or None when they differ ("Several values").
    pub original: Option<String>,
    pub text: String,
    /// Off: the title of several songs.
    pub enabled: bool,
}

pub struct EditForm {
    pub ids: Vec<TrackId>,
    /// The scan the songs were taken from; the edit names it.
    pub generation: u64,
    pub heading: String,
    pub fields: [FieldState; 4],
    pub saving: bool,
    /// What couldn't be saved: a summary, then a line per problem. Cancel reads Close then.
    pub problem: Option<Vec<String>>,
    /// Its first frame: the first field that can be typed in takes the focus.
    pub fresh: bool,
    /// The library's names (as tagged) offered under each field; none for the title.
    pub names: [Vec<String>; 4],
}

impl EditForm {
    /// The dialog for `tracks` (as in their files); None for no songs.
    pub fn open(tracks: &[&TrackDto], generation: u64) -> Option<EditForm> {
        if tracks.is_empty() {
            return None;
        }
        let several = tracks.len() > 1;
        let fields = Field::ALL.map(|field| {
            let first = field.of(tracks[0]).trim();
            let shared = tracks.iter().all(|t| field.of(t).trim() == first);
            let original = shared.then(|| first.to_string());
            FieldState { text: original.clone().unwrap_or_default(), original, enabled: !(several && field == Field::Title) }
        });
        let heading = if several { format!("Edit {} songs", format_number(tracks.len())) } else { "Edit song".to_string() };
        Some(EditForm { ids: tracks.iter().map(|t| t.id).collect(), generation, heading, fields, saving: false, problem: None, fresh: true, names: Default::default() })
    }

    pub fn several(&self) -> bool {
        self.ids.len() > 1
    }

    /// The placeholder of a field: "Several values" where the songs differ.
    pub fn placeholder(&self, i: usize) -> &'static str {
        if self.fields[i].original.is_none() { "Several values" } else { "" }
    }

    /// Only what was changed. For several songs a blank field means "leave as is".
    pub fn changes(&self) -> TagEdit {
        let mut edit = TagEdit::default();
        for (field, state) in Field::ALL.into_iter().zip(&self.fields) {
            if !state.enabled {
                continue;
            }
            let value = state.text.trim();
            let changed = if self.several() {
                !value.is_empty() && Some(value) != state.original.as_deref()
            } else {
                value != state.original.as_deref().unwrap_or("")
            };
            if changed {
                let slot = match field {
                    Field::Title => &mut edit.title,
                    Field::Artist => &mut edit.artist,
                    Field::Album => &mut edit.album,
                    Field::Genre => &mut edit.genre,
                };
                *slot = Some(value.to_string());
            }
        }
        edit
    }

    pub fn can_save(&self) -> bool {
        !self.saving
    }

    /// Cancel's label: Close once something couldn't be saved (what saved stays saved).
    pub fn cancel_label(&self) -> &'static str {
        if self.problem.is_some() { "Close" } else { "Cancel" }
    }
}

/// What Save does with the form as it is.
#[derive(Debug, PartialEq)]
pub enum Saving {
    /// Nothing changed: the dialog just closes.
    Close,
    /// A save is on its way already: nothing happens.
    Wait,
    /// Write this edit into the files.
    Save(TagEdit),
}

impl EditForm {
    pub fn save(&mut self) -> Saving {
        if self.saving {
            return Saving::Wait;
        }
        let edit = self.changes();
        if edit == TagEdit::default() {
            return Saving::Close;
        }
        self.saving = true;
        Saving::Save(edit)
    }
}

/// The names Edit offers under Artist, Album and Genre (main.js editor suggestions): the
/// library's, as tagged, each once, A–Z.
pub fn tag_names(tracks: &[TrackDto]) -> [Vec<String>; 4] {
    use music_backend::view::groups::split_artists;
    let mut sets: [std::collections::BTreeSet<String>; 4] = Default::default();
    for t in tracks {
        for credit in [&t.artist, &t.album_artist].into_iter().flatten() {
            sets[1].extend(split_artists(credit));
        }
        for (i, value) in [(2, &t.album), (3, &t.genre)] {
            if let Some(v) = value.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
                sets[i].insert(v.to_string());
            }
        }
    }
    sets.map(|set| set.into_iter().collect())
}

/// Up to 8 of `names` holding what's typed (by name key), the ones starting with it first;
/// none when the field is empty or already holds one exactly.
pub fn suggestions<'a>(names: &'a [String], typed: &str) -> Vec<&'a str> {
    let key = name_key(typed.trim());
    if key.is_empty() {
        return Vec::new();
    }
    let mut starts = Vec::new();
    let mut holds = Vec::new();
    for name in names {
        let k = name_key(name);
        if k == key {
            return Vec::new();
        }
        if k.starts_with(&key) {
            starts.push(name.as_str());
        } else if k.contains(&key) {
            holds.push(name.as_str());
        }
    }
    starts.extend(holds);
    starts.truncate(8);
    starts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: u32, title: &str, artist: Option<&str>, album: Option<&str>, genre: Option<&str>) -> TrackDto {
        TrackDto {
            id,
            title: title.into(),
            artist: artist.map(Into::into),
            album: album.map(Into::into),
            album_artist: None,
            track_no: None,
            disc_no: None,
            duration_ms: None,
            genre: genre.map(Into::into),
            file: format!("{title}.flac"),
            folder: String::new(),
        }
    }

    #[test]
    fn edit_form_matches_editor_js() {
        let rain = track(1, "Rain", Some("Ada Lin"), Some("Weather"), Some("Pop"));
        let sun = track(2, "Sun", Some("Ada Lin"), Some("Seasons"), None);

        // One song: only what changed is written; a cleared field is written blank.
        let mut one = EditForm::open(&[&rain], 7).unwrap();
        assert_eq!(one.heading, "Edit song");
        assert_eq!(one.generation, 7);
        assert_eq!(one.changes(), TagEdit::default());
        assert_eq!(one.save(), Saving::Close);
        one.fields[0].text = " Rain (Live) ".into();
        one.fields[3].text = String::new();
        assert_eq!(one.changes(), TagEdit { title: Some("Rain (Live)".into()), genre: Some(String::new()), ..TagEdit::default() });

        // Several songs: the title is off, differing fields say "Several values", a blank one is left.
        let mut two = EditForm::open(&[&rain, &sun], 7).unwrap();
        assert_eq!(two.heading, "Edit 2 songs");
        assert!(!two.fields[0].enabled);
        assert_eq!(two.fields[1].text, "Ada Lin");
        assert_eq!(two.placeholder(1), "");
        assert_eq!(two.placeholder(2), "Several values");
        assert_eq!(two.fields[2].text, "");
        two.fields[0].text = "ignored".into();
        assert_eq!(two.changes(), TagEdit::default());
        two.fields[1].text = String::new();
        assert_eq!(two.changes(), TagEdit::default(), "a blank field leaves the songs as they are");
        two.fields[3].text = "Jazz".into();
        assert_eq!(two.changes(), TagEdit { genre: Some("Jazz".into()), ..TagEdit::default() });
        assert_eq!(two.save(), Saving::Save(TagEdit { genre: Some("Jazz".into()), ..TagEdit::default() }));
        assert!(two.saving);
        assert!(!two.can_save());
        assert_eq!(two.save(), Saving::Wait);

        assert!(EditForm::open(&[], 7).is_none());
        let mut shown = EditForm::open(&[&rain], 7).unwrap();
        assert_eq!(shown.cancel_label(), "Cancel");
        shown.problem = Some(vec!["Couldn't save the song:".into()]);
        assert_eq!(shown.cancel_label(), "Close");
    }

    #[test]
    fn suggestions_match_by_name_key() {
        let names: Vec<String> = ["Ada Lin", "Bada", "Adagio Trio", "Rock"].map(String::from).to_vec();
        assert_eq!(suggestions(&names, "ada"), ["Ada Lin", "Adagio Trio", "Bada"]);
        assert!(suggestions(&names, "").is_empty());
        assert!(suggestions(&names, "rock").is_empty(), "the field holds a name already");
        let many: Vec<String> = (0..20).map(|i| format!("Name {i}")).collect();
        assert_eq!(suggestions(&many, "name").len(), 8);
    }
}
