//! The edit dialog's state (editor.js): title, artist, album and genre for one
//! or several songs, written into the files; for one song, the aliases of its
//! names too (saved in the app, not the files).

use music_backend::aliases::Alias;
use music_backend::backend::TrackDto;
use music_backend::view::naming::{AliasEdit, Lang, SongTags, apply_alias_edits, song_alias_lines};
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

/// One alias line under the fields (one song only): the name and its EN / KR / JP names.
#[derive(Clone, Debug)]
pub struct AliasLineState {
    pub label: &'static str,
    pub name: String,
    /// As it opened (or as last saved).
    pub alias: Alias,
    /// As typed, by `Lang::ALL`'s order.
    pub texts: [String; 3],
}

impl AliasLineState {
    fn typed(&self) -> Alias {
        let mut alias = Alias::default();
        for (i, lang) in Lang::ALL.into_iter().enumerate() {
            lang.set(&mut alias, Some(self.texts[i].clone()));
        }
        alias
    }

    fn changed(&self) -> bool {
        Lang::ALL.into_iter().enumerate().any(|(i, lang)| self.texts[i].trim() != lang.of(&self.alias).unwrap_or(""))
    }
}

pub struct EditForm {
    pub ids: Vec<TrackId>,
    /// The scan the songs were taken from; the edit names it.
    pub generation: u64,
    pub heading: String,
    pub fields: [FieldState; 4],
    pub aliases: Vec<AliasLineState>,
    /// Each alias line's problem; Save waits until there are none.
    pub alias_problems: Vec<Option<String>>,
    pub saving: bool,
    /// What couldn't be saved: a summary, then a line per problem. Cancel reads Close then.
    pub problem: Option<Vec<String>>,
    /// Its first frame: the first field that can be typed in takes the focus.
    pub fresh: bool,
    /// The library's names (as tagged) offered under each field; none for the title.
    pub names: [Vec<String>; 4],
}

impl EditForm {
    /// The dialog for `tracks` (as in their files), with the saved aliases `rows`; None for no songs.
    pub fn open(tracks: &[&TrackDto], rows: &[Alias], generation: u64) -> Option<EditForm> {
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
        let aliases = if several {
            Vec::new()
        } else {
            let t = tracks[0];
            let tags = SongTags { title: Some(t.title.clone()), artist: t.artist.clone(), album: t.album.clone(), genre: t.genre.clone() };
            song_alias_lines(rows, &tags)
                .into_iter()
                .map(|line| AliasLineState {
                    label: line.label,
                    texts: Lang::ALL.map(|lang| lang.of(&line.alias).unwrap_or("").to_string()),
                    name: line.name,
                    alias: line.alias,
                })
                .collect()
        };
        let heading = if several { format!("Edit {} songs", format_number(tracks.len())) } else { "Edit song".to_string() };
        let mut form = EditForm {
            ids: tracks.iter().map(|t| t.id).collect(),
            generation,
            heading,
            fields,
            alias_problems: vec![None; aliases.len()],
            aliases,
            saving: false,
            problem: None,
            fresh: true,
            names: Default::default(),
        };
        form.check_aliases(rows);
        Some(form)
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

    pub fn aliases_changed(&self) -> bool {
        self.aliases.iter().any(AliasLineState::changed)
    }

    fn alias_edits(&self) -> Vec<AliasEdit> {
        self.aliases.iter().map(|line| AliasEdit { name: line.name.clone(), alias: line.typed() }).collect()
    }

    /// Mark each alias line's problem against the saved aliases `rows`.
    pub fn check_aliases(&mut self, rows: &[Alias]) {
        self.alias_problems = apply_alias_edits(rows, &self.alias_edits()).problems;
    }

    /// The aliases to save: `rows` with the lines applied.
    pub fn alias_rows(&self, rows: &[Alias]) -> Vec<Alias> {
        apply_alias_edits(rows, &self.alias_edits()).rows
    }

    /// The alias lines were saved: they're what they opened with from now on.
    pub fn aliases_saved(&mut self) {
        for line in &mut self.aliases {
            let mut alias = Alias::default();
            for (i, lang) in Lang::ALL.into_iter().enumerate() {
                let text = line.texts[i].trim();
                lang.set(&mut alias, (!text.is_empty()).then(|| text.to_string()));
            }
            line.alias = alias;
        }
    }

    pub fn can_save(&self) -> bool {
        !self.saving && self.alias_problems.iter().all(Option::is_none)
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
    /// An alias line has a problem: nothing happens.
    Wait,
    /// Save these aliases (when Some) and then this edit (when it changes something).
    Save { aliases: Option<Vec<Alias>>, edit: Option<TagEdit> },
}

impl EditForm {
    pub fn save(&mut self, rows: &[Alias]) -> Saving {
        if self.saving {
            return Saving::Wait;
        }
        let edit = self.changes();
        let some_edit = edit != TagEdit::default();
        let aliases = self.aliases_changed();
        if !some_edit && !aliases {
            return Saving::Close;
        }
        if aliases {
            self.check_aliases(rows);
            if self.alias_problems.iter().any(Option::is_some) {
                return Saving::Wait;
            }
        }
        self.saving = true;
        Saving::Save { aliases: aliases.then(|| self.alias_rows(rows)), edit: some_edit.then_some(edit) }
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
        let mut one = EditForm::open(&[&rain], &[], 7).unwrap();
        assert_eq!(one.heading, "Edit song");
        assert_eq!(one.generation, 7);
        assert_eq!(one.changes(), TagEdit::default());
        assert_eq!(one.save(&[]), Saving::Close);
        one.fields[0].text = " Rain (Live) ".into();
        one.fields[3].text = String::new();
        assert_eq!(one.changes(), TagEdit { title: Some("Rain (Live)".into()), genre: Some(String::new()), ..TagEdit::default() });

        // Several songs: the title is off, differing fields say "Several values", a blank one is left.
        let mut two = EditForm::open(&[&rain, &sun], &[], 7).unwrap();
        assert_eq!(two.heading, "Edit 2 songs");
        assert!(!two.fields[0].enabled);
        assert_eq!(two.fields[1].text, "Ada Lin");
        assert_eq!(two.placeholder(1), "");
        assert_eq!(two.placeholder(2), "Several values");
        assert_eq!(two.fields[2].text, "");
        assert!(two.aliases.is_empty());
        two.fields[0].text = "ignored".into();
        assert_eq!(two.changes(), TagEdit::default());
        two.fields[1].text = String::new();
        assert_eq!(two.changes(), TagEdit::default(), "a blank field leaves the songs as they are");
        two.fields[3].text = "Jazz".into();
        assert_eq!(two.changes(), TagEdit { genre: Some("Jazz".into()), ..TagEdit::default() });
        assert_eq!(two.save(&[]), Saving::Save { aliases: None, edit: Some(TagEdit { genre: Some("Jazz".into()), ..TagEdit::default() }) });
        assert!(two.saving);
        assert!(!two.can_save());
        assert_eq!(two.save(&[]), Saving::Wait);

        assert!(EditForm::open(&[], &[], 7).is_none());
        let mut shown = EditForm::open(&[&rain], &[], 7).unwrap();
        assert_eq!(shown.cancel_label(), "Cancel");
        shown.problem = Some(vec!["Couldn't save the song:".into()]);
        assert_eq!(shown.cancel_label(), "Close");
    }

    #[test]
    fn edit_aliases_block_save_on_a_problem() {
        let song = track(1, "비", Some("Ada Lin"), None, None);
        let taken = Alias { en: Some("Rain".into()), kr: Some("빗물".into()), jp: None };
        let rows = vec![taken];
        let mut form = EditForm::open(&[&song], &rows, 1).unwrap();
        assert_eq!(form.aliases.iter().map(|l| (l.label, l.name.as_str())).collect::<Vec<_>>(), [("Title", "비"), ("Artist", "Ada Lin")]);
        // The title's Korean name sits in its column.
        assert_eq!(form.aliases[0].texts, ["".to_string(), "비".to_string(), "".to_string()]);
        assert!(!form.aliases_changed());

        // A name another alias has is a problem, and Save waits.
        form.aliases[0].texts[0] = "Rain".into();
        form.check_aliases(&rows);
        assert!(form.alias_problems[0].is_some());
        assert!(!form.can_save());
        assert_eq!(form.save(&rows), Saving::Wait);
        assert!(!form.saving);

        // Fixed: the aliases are saved first, then nothing else (no field changed).
        form.aliases[0].texts[0] = "Drizzle".into();
        form.check_aliases(&rows);
        assert!(form.can_save());
        match form.save(&rows) {
            Saving::Save { aliases: Some(saved), edit: None } => {
                assert!(saved.iter().any(|a| a.en.as_deref() == Some("Drizzle") && a.kr.as_deref() == Some("비")));
            }
            other => panic!("{other:?}"),
        }
        form.aliases_saved();
        assert!(!form.aliases_changed());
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
