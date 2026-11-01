// Wires the UI to the backend: library, tabs and pages, events and keyboard.

import { artworkUrl, coverUrl, invoke, listen, photoVersion, pictureUrl, setPhotoVersion, videoUrl } from "./api.js";
import { applyAppearance, cacheAppearance, normalizeAppearance, pictureSlot, windowStorage } from "./appearance.js";
import { aliasesText, aliasWords, createAliasIndex, naming, resolveLanguage, shownTrack } from "./aliases.js";
import { createAliasDialog } from "./aliasdialog.js";
import { createBrowser, picture, songsAndAlbums } from "./browse.js";
import { createConfirmDialog, createNameDialog, createReportDialog } from "./dialogs.js";
import { createEditor, problemLines } from "./editor.js";
import { createFindGenres } from "./findgenres.js";
import { createFindLyrics } from "./findlyrics.js";
import { createLyrics } from "./lyrics.js";
import { formatCount, formatDuration } from "./format.js";
import { genreLookups, saveFailure } from "./genres.js";
import { NO_GENRE, UNKNOWN_ALBUM, UNKNOWN_ARTIST, albumKeyOf, findGroup, groupAlbums, groupArtists, groupGenres, splitArtists } from "./groups.js";
import { hideMenu, showMenu } from "./menu.js";
import { galleryLabel, galleryTiles, isNewer, nextChosen } from "./gallery.js";
import { photoNames, pictureOf } from "./pictures.js";
import { createPlayer } from "./player.js";
import { addedMessage, keepsOrder, moveTarget, nudgeTarget, playlistGroups } from "./playlists.js";
import { createSettings } from "./settings.js";
import { createSpinner } from "./spin.js";
import { createTrackList } from "./tracklist.js";
import { createUpNext } from "./upnext.js";
import { createCoverVideos, createMpvVideo, showsVideoFilter, shownTab, videosPlay } from "./video.js";
import { createYouTube } from "./youtube.js";

const $ = (id) => document.getElementById(id);

const TABS = ["songs", "albums", "artists", "genres", "playlists", "youtube"];
const TAB_KEY = "music-player.tab";
const NOUNS = {
  albums: ["album", "albums"],
  artists: ["artist", "artists"],
  genres: ["genre", "genres"],
  playlists: ["playlist", "playlists"],
};
const PLACEHOLDERS = {
  songs: "Search songs, artists, albums",
  albums: "Search albums",
  artists: "Search artists",
  genres: "Search genres",
  playlists: "Search playlists",
  youtube: "Search YouTube…",
};

const state = {
  library: null, // as the backend gave it: names as tagged
  shownTracks: [], // its songs as shown: names through the aliases (aliases.js shownTrack)
  aliases: [], // the alias rows (Settings → Language & aliases)
  aliasIndex: createAliasIndex([]),
  languageSetting: "system", // "system", "en", "kr" or "jp"
  language: "en", // the language names show in
  namesReady: null, // the aliases and the language, loaded before the library first shows
  shownNamesKey: null, // the playing song's names last told to the OS media controls
  lyricsTrack: undefined, // the song whose lyrics are shown; undefined until the first render
  lyricsKey: undefined, // that song and its tags
  lyricsCoverKey: undefined, // that song, scan and photo version, for the full view's cover
  tracksById: new Map(),
  groups: { albums: [], artists: [], genres: [], playlists: [] },
  playlists: { playlists: [], unreadable: [] }, // as the backend last gave them
  unreadableShown: new Set(), // playlist files already reported as unreadable
  tab: savedTab(),
  page: null, // { kind, group } while an album, artist or genre is open
  shown: [], // the groups listed right now (after search)
  player: null,
  scan: null, // { done, total } while scanning
  contextLabel: "Next from Library",
  saving: false, // music files are being written
  writes: 0, // writes on their way: an edit and an album photo can overlap
  changing: false, // a playlist's songs are being moved or removed
  appearance: normalizeAppearance(null), // color mode, accent and look (from the settings)
  // How each grouped tab shows its groups: "cards" or "list" (from the settings).
  views: { albums: "cards", artists: "cards", genres: "list", playlists: "cards" },
  sound: { lossless: false, losslessAvailable: false },
  lyricsSettings: {
    online: true,
    netease: true,
    files: true,
    filesSaved: 0,
    filesFailed: 0,
    recognize: true,
    recognizedNamed: 0,
    recognizedAsked: 0,
    timing: false,
    timed: 0,
    timingTotal: 0,
    timingLeft: 0,
    timingModel: null,
    checked: 0,
    total: 0,
  },
  // Keys of the photos that exist, per kind.
  photos: { artists: new Set(), genres: new Set(), playlists: new Set() },
  // The looks' picture galleries by slot (Blue Archive's lobby, Konosuba's characters), as gallery.js reads them.
  galleries: {},
  modelStatus: "", // the cutout model's download, said in the gallery row
  shownSong: undefined, // the song the now-playing panel last showed
};

const search = $("search");
/** The Songs tab's video filter: "all", "with" (songs with a video) or "without". */
let videoFilter = "all";

function savedTab() {
  try {
    const tab = localStorage.getItem(TAB_KEY);
    return TABS.includes(tab) ? tab : "songs";
  } catch {
    return "songs";
  }
}

/** Show `message` for 4 s, or with `persist` until the returned function is called. */
export function toast(message, { persist = false } = {}) {
  const el = document.createElement("div");
  el.className = "toast";
  el.textContent = message;
  const box = $("toasts");
  box.append(el);
  while (box.children.length > 3) box.firstElementChild.remove();
  const close = () => {
    el.classList.add("leaving");
    setTimeout(() => el.remove(), 200);
  };
  if (!persist) setTimeout(close, 4000);
  return close;
}

/** Invoke a command; failures are shown as a toast. */
async function run(command, args) {
  try {
    return await invoke(command, args);
  } catch (error) {
    toast(String(error));
    return undefined;
  }
}

const normalized = (text) => text.trim().normalize("NFC").toLowerCase();
const generation = () => state.library?.generation ?? 0;

function searchLabel() {
  const query = search.value.trim();
  return query ? `Next from “${query}”` : "Next from Library";
}

const pageTitle = () => (state.page.kind === "albums" ? state.page.group.title : state.page.group.name);
const pageLabel = () => `Next from ${pageTitle()}`;

/** Play `ids[startIndex]`, continuing through `ids` (the list as shown). */
function playFrom(ids, startIndex, label = searchLabel()) {
  state.contextLabel = label;
  run("play_context", { trackIds: ids, startIndex });
}

/**
 * The right-click menu for a track table; queue actions use its selection.
 * `index` is the song's place among the ones that can play.
 */
function songMenu(list, track, index, x, y, label) {
  const ids = list.selectedIds();
  // The scan these ids come from: actions that finish later (after a dialog)
  // name it, so a rescan in between makes them refuse rather than hit other songs.
  const scan = generation();
  // Only songs that weren't found are selected: nothing can play or change.
  const none = ids.length === 0;
  const songs = ids.length === 1 ? track.title : `${ids.length.toLocaleString()} songs`;
  // A failed command resolves to undefined (and has already shown its error).
  const queue = (command, message) => async () => {
    if ((await run(command, { trackIds: ids })) !== undefined) toast(message);
  };
  const items = [
    { label: "Play", disabled: track.id == null, action: () => playFrom(list.visibleIds(), index, label) },
    { label: "Play next", disabled: none, action: queue("play_next", `Playing next: ${songs}`) },
    { label: "Add to queue", disabled: none, action: queue("add_to_queue", `Added to queue: ${songs}`) },
    { label: "Add to playlist", disabled: none, items: playlistItems(ids, scan) },
    {
      label: ids.length === 1 ? "Edit…" : `Edit ${ids.length.toLocaleString()} songs…`,
      disabled: none || Boolean(state.library?.scanning),
      action: () => editSongs(ids, scan),
    },
  ];
  if (list === pageList && state.page?.kind === "playlists") {
    items.push({ separator: true }, { label: "Remove from playlist", action: removeFromPlaylist });
  }
  showMenu(x, y, items);
}

/** The Add to playlist submenu for `ids` (from scan `scan`): a new playlist, then each A–Z. */
function playlistItems(ids, scan) {
  const playlists = state.groups.playlists.map((p) => ({
    label: p.name,
    action: () => addToPlaylist(p.name, ids, scan),
  }));
  return [
    { label: "New playlist…", action: () => newPlaylist(ids, scan) },
    ...(playlists.length ? [{ separator: true }, ...playlists] : []),
  ];
}

const RESCANNED = "The library was rescanned. Select the songs again";

/** Open the edit dialog for `ids`, from scan `scan`; its edit names that scan. */
function editSongs(ids, scan) {
  // After a rescan the ids may be other songs, which the dialog would show.
  if (scan !== generation()) {
    toast(RESCANNED);
    return;
  }
  // The editor shows and changes the file's tags, not the shown names.
  const songs = ids.map((id) => state.tracksById.get(id)).filter(Boolean).map((t) => ({ ...t, ...t.tags }));
  editor.open(songs, (edit) =>
    invoke("edit_tracks", { trackIds: songs.map((t) => t.id), edit, generation: scan }),
  );
}

const editor = createEditor(document, {
  toast,
  suggestions: () => ({
    artist: state.groups.artists.flatMap((g) => g.names).filter((name) => name !== UNKNOWN_ARTIST),
    album: [...new Set(state.groups.albums.flatMap((g) => g.names))].filter((title) => title !== UNKNOWN_ALBUM),
    genre: state.groups.genres.flatMap((g) => g.names).filter((name) => name !== NO_GENRE),
  }),
  onSaving: setWriting,
  aliases: { rows: () => state.aliases, save: saveAliases },
});

const reports = createReportDialog(document);
const names = createNameDialog(document, {
  check: (name, renaming) => invoke("check_playlist_name", { name, renaming }),
});
const confirms = createConfirmDialog(document);

/**
 * A write of music files starts (`on`) or ends. While any is on its way,
 * don't start a scan that could race it.
 */
function setWriting(on) {
  state.writes += on ? 1 : -1;
  state.saving = state.writes > 0;
  $("rescan-button").disabled = state.saving || !state.library?.root;
  $("folder-button").disabled = state.saving;
  showGenresSetting();
}

const settings = createSettings(document, {
  onChange: (tab, view) => {
    state.views = { ...state.views, [tab]: view };
    renderBrowse();
    run("set_view", { tab, view });
  },
  onAppearance: chooseAppearance,
  onLossless: chooseLossless,
  onLyricsOnline: chooseLyricsOnline,
  onLyricsNetease: chooseLyricsNetease,
  onLyricsFiles: chooseLyricsFiles,
  onLyricsRecognize: chooseLyricsRecognize,
  onLyricsTiming: chooseLyricsTiming,
  onLookAgain: lookAgainForLyrics,
  onVideoFeatures: chooseVideoFeatures,
  onShowVideos: chooseShowVideos,
  onHosting: chooseHosting,
  onNewHostCode: replaceHostCode,
  onGeminiKey: chooseGeminiKey,
  onFindGenres: openFindGenres,
  onLanguage: chooseLanguage,
  onEditAliases: () => openAliases(),
  onGallery: {
    add: addPictures,
    choose: (id) => changeGallery("choose_picture", { id }),
    remove: removePicture,
    cutout: (id, on) => changeGallery("set_cutout", { id, on }),
    retry: (id) => changeGallery("retry_cutout", { id }),
  },
});

// A song's video in place of its cover (the panel's and the lyrics view's)

const coverVideos = createCoverVideos(
  [$("np-cover").parentElement, $("lv-video")],
  (id) => state.tracksById.get(id)?.videoUrl ?? videoUrl(id),
);

const mpvVideo = createMpvVideo(invoke);

/** What plays songs' videos: mpv's window where there's mpv, or the covers' spots. */
function songVideos() {
  return state.mpv ? mpvVideo : coverVideos;
}

/** The playing song's video, or its cover. */
function showVideo() {
  const current = state.player?.current ?? null;
  songVideos().show(state.tracksById.get(current), Boolean(state.player?.playing), videosPlay(state.videoFeatures ?? true, state.showVideos ?? true));
  songVideos().position(state.player?.positionMs ?? 0, Boolean(state.player?.playing));
}

// The YouTube tab

const youtube = createYouTube($("youtube-view"), {
  invoke,
  toast: (message) => toast(message),
  libraryIds: () => state.youtubeIds ?? new Set(),
});

// The looks' pictures (Blue Archive's lobby, Konosuba's characters): a
// gallery each, one picture shown

/** A picture's address; it changes when the picture switches between its cutout and its original. */
const pictureAddress = (slot) => (item) => pictureUrl(`${slot}/${item.id}`, item.cutout && item.cut ? "cut" : "original");

/** The gallery the current look and character use (its slot; none for other looks). */
function currentGallery() {
  const slot = pictureSlot(state.appearance.look, state.appearance.character);
  return { slot, gallery: slot ? state.galleries[slot] : undefined };
}

/** The gallery row as Settings shows it; `focus` as `showGallery` takes it. */
function gallerySetting(focus) {
  const { slot, gallery } = currentGallery();
  return {
    slot,
    label: slot ? galleryLabel(slot) : "",
    tiles: slot ? galleryTiles(gallery, pictureAddress(slot)) : [],
    status: state.modelStatus,
    focus,
  };
}

/** Show the current look's chosen picture, or none. */
function applyLobby() {
  const root = document.documentElement;
  const { slot, gallery } = currentGallery();
  const chosen = gallery?.items.find((item) => item.id === gallery.chosen);
  root.classList.toggle("has-lobby", Boolean(chosen));
  if (chosen) root.style.setProperty("--lobby", `url("${pictureAddress(slot)(chosen)}")`);
  else root.style.removeProperty("--lobby");
}

/** Keep `gallery` as `slot`'s and show it, unless a newer copy is already here. */
function setGallery(slot, gallery, focus) {
  if (!isNewer(state.galleries[slot], gallery)) return;
  state.galleries = { ...state.galleries, [slot]: gallery };
  applyLobby();
  settings.showGallery(gallerySetting(focus));
}

let adding = false; // a picker or an add is under way; Add… waits for it

async function addPictures() {
  const { slot } = currentGallery();
  if (!slot || adding) return;
  adding = true;
  settings.showGalleryBusy(true);
  try {
    const paths = await run("pick_images");
    if (!paths?.length) return;
    const gallery = await run("add_pictures", { slot, paths });
    if (!gallery) return;
    for (const message of gallery.skipped ?? []) toast(message);
    setGallery(slot, gallery);
  } finally {
    adding = false;
    settings.showGalleryBusy(false);
  }
}

/** Run a gallery command on picture `args.id` of the current gallery and show the result. */
async function changeGallery(command, args, focus) {
  const { slot } = currentGallery();
  if (!slot) return;
  const gallery = await run(command, { slot, ...args });
  if (gallery) setGallery(slot, gallery, focus);
}

/** Remove a picture; focus moves to the next tile, else the previous, else Add…. */
function removePicture(id) {
  const items = currentGallery().gallery?.items ?? [];
  return changeGallery("remove_picture", { id }, nextChosen(items, id, id) ?? "add");
}

// Find genres

const findGenres = createFindGenres(document, {
  newRun: () => invoke("new_genre_run"),
  find: (query, run) => invoke("find_genre", { query, run }),
  save: saveGenres,
});
let genresScan = 0; // the scan Find genres' songs were taken from

/** Songs without a genre, and whether a scan or a save is on (Settings → Advanced). */
function genresSetting() {
  const missing = genreLookups(state.library?.tracks ?? []).reduce((n, l) => n + l.trackIds.length, 0);
  return { missing, busy: Boolean(state.library?.scanning) || state.saving };
}

/** Keep Settings' Find genres row current while Settings is open. */
function showGenresSetting() {
  if (settings?.isOpen()) settings.showGenres(genresSetting());
}

function openFindGenres() {
  // Settings may have been opened before a scan or a save started.
  const busy = state.library?.scanning ? "Wait for the scan to finish" : state.saving ? "Wait for the songs to be saved" : null;
  if (busy) {
    toast(`${busy}, then find genres`);
    return;
  }
  genresScan = generation();
  findGenres.open(genreLookups(state.library?.tracks ?? []));
}

/** Write the genres kept in Find genres, one edit per genre. */
async function saveGenres(edits) {
  if (!edits.length) return;
  const total = { updated: 0, failed: [] };
  setWriting(true);
  try {
    for (const { genre, trackIds } of edits) {
      const report = await invoke("edit_tracks", { trackIds, edit: { genre }, generation: genresScan });
      total.updated += report.updated;
      total.failed.push(...report.failed);
    }
  } catch (e) {
    toast(saveFailure(total.updated, e));
    return;
  } finally {
    setWriting(false);
  }
  if (total.failed.length) reports.open("Couldn't save every genre", problemLines(total));
  else toast(`Saved genres to ${formatCount(total.updated, "song", "songs")}`);
}

/** Lyrics lookups switched in Settings. */
async function chooseLyricsOnline(on) {
  state.lyricsSettings = { ...state.lyricsSettings, online: on };
  try {
    await invoke("set_lyrics_online", { on });
  } catch {
    toast("Couldn't save the Lyrics setting");
  }
  if (on) loadLyrics(state.player?.current ?? null);
}

/** The NetEase switch in Settings: applies at once, then it's saved. */
async function chooseLyricsNetease(on) {
  state.lyricsSettings = { ...state.lyricsSettings, netease: on };
  try {
    await invoke("set_lyrics_netease", { on });
  } catch {
    toast("Couldn't save the Lyrics setting");
  }
}

/** The .lrc files switch in Settings: applies at once, then it's saved. */
async function chooseLyricsFiles(on) {
  state.lyricsSettings = { ...state.lyricsSettings, files: on };
  try {
    await invoke("set_lyrics_files", { on });
  } catch {
    toast("Couldn't save the Lyrics setting");
  }
}

/** The Shazam switch in Settings: applies at once, then it's saved. */
async function chooseLyricsRecognize(on) {
  state.lyricsSettings = { ...state.lyricsSettings, recognize: on };
  try {
    await invoke("set_lyrics_recognize", { on });
  } catch {
    toast("Couldn't save the Lyrics setting");
  }
}

/** The timing switch in Settings: applies at once (the models download first), then it's saved. */
async function chooseLyricsTiming(on) {
  state.lyricsSettings = { ...state.lyricsSettings, timing: on };
  try {
    await invoke("set_lyrics_timing", { on });
  } catch {
    toast("Couldn't save the Lyrics setting");
  }
}

/** Look again for songs without lyrics (Settings): the background pass takes them. */
async function lookAgainForLyrics() {
  try {
    settings.showLookAgain(await invoke("look_again_lyrics"));
  } catch {
    settings.showLookAgain(null);
    toast("Couldn't look again");
  }
}

/** Show videos switched in Settings: the cover or the video shows at once, then it's saved. */
/** Language chosen in Settings: names change at once, then it's saved; a failed save puts it back. */
async function chooseLanguage(setting) {
  const before = state.languageSetting;
  setLanguage(setting);
  applyNames();
  try {
    await invoke("set_language", { language: setting });
  } catch {
    toast("Couldn't save the Language setting");
    setLanguage(before);
    applyNames();
    settings.showLanguage(before);
  }
}

/** The Edit aliases dialog, at `name`'s row when given (a right-click's Aliases…). */
function openAliases(name = null) {
  aliasDialog?.open(state.aliases, name);
}

/** Save every alias (the Edit aliases dialog's or Edit song's) and show the names anew; rejects with why not. */
async function saveAliases(rows) {
  const saved = await invoke("save_aliases", { rows });
  state.aliases = saved;
  state.aliasIndex = createAliasIndex(saved);
  applyNames();
}

const aliasDialog = createAliasDialog(document, {
  save: saveAliases,
  // Names as tagged: an alias matches the files' names.
  suggestions: () =>
    (state.library?.tracks ?? []).flatMap((t) => [
      t.title,
      t.album,
      t.genre,
      ...splitArtists(t.artist),
      ...splitArtists(t.albumArtist),
    ]),
});


/**
 * Video features on or off: the YouTube tab, the With video filter and songs'
 * videos come and go together.
 */
function showVideoFeatures() {
  const on = state.videoFeatures ?? true;
  settings.showVideoFeatures(on);
  document.querySelector('.tabs [data-tab="youtube"]').hidden = !on;
  showVideoFilter(state.shownTracks);
  showVideo();
  if (shownTab(state.tab, on) !== state.tab && state.tab) setTab(shownTab(state.tab, on));
}

async function chooseVideoFeatures(on) {
  state.videoFeatures = on;
  showVideoFeatures();
  try {
    await invoke("set_video_features", { on });
  } catch {
    toast("Couldn't save the video setting");
  }
}

// Hosting: the web page for phones and other devices on this network

async function chooseHosting(on) {
  try {
    settings.showHost(await invoke("set_hosting", { on }));
  } catch (error) {
    toast(String(error));
  }
}

async function replaceHostCode() {
  try {
    settings.showHost(await invoke("new_host_code"));
  } catch (error) {
    toast(String(error));
  }
}

async function chooseShowVideos(on) {
  state.showVideos = on;
  showVideo();
  try {
    await invoke("set_show_videos", { on });
  } catch {
    toast("Couldn't save the Show videos setting");
  }
}

async function chooseGeminiKey(key) {
  try {
    const saved = await invoke("set_gemini_key", { key });
    settings.showGeminiKey(saved.geminiKeySaved);
  } catch {
    toast("Couldn't save the Gemini key");
  }
}

/** Lossless switched in Settings: lock the volume at once, then save. */
async function chooseLossless(on) {
  state.sound = { ...state.sound, lossless: on };
  player.setLossless(on);
  try {
    await invoke("set_lossless", { on });
  } catch {
    toast("Couldn't save the Lossless setting");
  }
}

/** A choice in Settings: show it at once, then save it. */
async function chooseAppearance(appearance) {
  if (!(await setAppearance(appearance, { cache: false }))) {
    settings.showAppearance(state.appearance); // the look that's still on
    return;
  }
  try {
    await invoke("set_appearance", state.appearance);
    cacheAppearance(windowStorage(), state.appearance); // the next start opens in what was saved
  } catch {
    toast("Couldn't save the appearance");
  }
}

const tracklist = createTrackList($("songs-view"), {
  onPlay: (ids, index) => playFrom(ids, index),
  coverOf: (id) => coverUrl(id, generation()),
  onMenu: (track, index, x, y) => songMenu(tracklist, track, index, x, y),
});

const pageList = createTrackList($("detail"), {
  onPlay: (ids, index) => playFrom(ids, index, pageLabel()),
  coverOf: (id) => coverUrl(id, generation()),
  onMenu: (track, index, x, y) => songMenu(pageList, track, index, x, y, pageLabel()),
  onMove: (keys, gap) => moveRows(keys, moveTarget(keys, gap)),
});

const browser = createBrowser($("browse"), {
  onOpen: (index) => openPage(state.tab, state.shown[index]),
  onMenu: (index, x, y) => groupMenu(state.tab, state.shown[index], x, y),
});

/** The track table that keyboard shortcuts act on, if one is showing. */
function activeList() {
  if (state.page) return pageList;
  return state.tab === "songs" ? tracklist : null;
}

const player = createPlayer(document, {
  run,
  onReveal: (id) => {
    if (state.tab !== "songs" || state.page) setTab("songs");
    if (!tracklist.visibleIds().includes(id)) clearSearch();
    tracklist.reveal(id);
  },
});

const upNext = createUpNext($("upnext-list"), {
  onJumpQueue: (index) => run("jump_to_queue", { index }),
  onJumpContext: (orderIndex) => run("jump_to_context", { orderIndex }),
  onRemove: (index) => run("remove_from_queue", { index }),
  onClear: () => run("clear_queue"),
});

async function loadLibrary() {
  const library = await run("get_library");
  if (!library) return;
  await state.namesReady;
  // Keep the selection across reloads (e.g. after editing those songs). A scan
  // numbers the songs anew, so the song list's selection follows the files
  // (a download finishing rescans while you're choosing songs).
  const sameScan = library.generation === state.library?.generation;
  const list = activeList();
  const keys = list?.selectedKeys() ?? [];
  const fileOf = (t) => t && `${t.folder}/${t.file}`;
  const keptFiles = !sameScan && list === tracklist ? keys.map((key) => fileOf(state.tracksById.get(key))).filter(Boolean) : [];
  state.library = library;
  buildNames();
  const byFile = keptFiles.length ? new Map(library.tracks.map((t) => [fileOf(t), t.id])) : null;
  const kept = sameScan ? keys : keptFiles.map((file) => byFile.get(file)).filter((id) => id != null);
  state.youtubeIds = new Set(library.tracks.map((t) => t.youtubeId).filter(Boolean));
  youtube.refresh();
  if (!library.scanning) state.scan = null;
  showGenresSetting();
  const folder = $("folder-button");
  $("folder-name").textContent = library.rootName ?? "Choose folder";
  folder.title = library.root ? `${library.root}\nClick to choose another folder` : "Choose your music folder";
  $("rescan-button").disabled = !library.root || state.saving;
  player.showNoAudio(
    library.audioError
      ? "Music Player can't find a sound output. Connect speakers or headphones, then restart Music Player."
      : null,
  );
  tracklist.setTracks(state.shownTracks);
  showVideoFilter(state.shownTracks);
  if (state.page) refreshPage();
  if (!sameScan) {
    tracklist.setSelection([]);
    pageList.setSelection([]);
  }
  activeList()?.setSelection(kept);
  renderBrowse();
  renderPlayer();
  renderStatus();
  renderEmpty();
}

/** The shown songs and the groups, from the library as tagged, the aliases and the language. */
function buildNames() {
  const tracks = state.library?.tracks ?? [];
  const lang = state.language;
  state.shownTracks = tracks.map((t) => shownTrack(state.aliasIndex, lang, t));
  state.tracksById = new Map(state.shownTracks.map((t) => [t.id, t]));
  const names = naming(state.aliasIndex, lang);
  state.groups = {
    albums: groupAlbums(tracks, names),
    artists: groupArtists(tracks, names),
    genres: groupGenres(tracks, names),
    playlists: playlistGroups(state.playlists, state.tracksById),
  };
}

/** The aliases or the language changed: show every name anew, keeping the selection, page and music. */
function applyNames() {
  if (!state.library) return;
  const list = activeList();
  const kept = list?.selectedKeys() ?? [];
  buildNames();
  tracklist.setTracks(state.shownTracks);
  showVideoFilter(state.shownTracks);
  if (state.page) refreshPage();
  list?.setSelection(kept);
  renderBrowse();
  renderPlayer();
  renderStatus();
  renderEmpty();
}

/** The language setting ("system", "en", "kr" or "jp") and the language it means here. */
function setLanguage(setting) {
  state.languageSetting = setting ?? "system";
  state.language = resolveLanguage(state.languageSetting, navigator.languages ?? [navigator.language]);
}

async function loadAliases() {
  const rows = await run("get_aliases");
  if (!rows) return;
  state.aliases = rows;
  state.aliasIndex = createAliasIndex(rows);
}

async function loadSettings() {
  const loaded = await run("get_settings");
  if (!loaded) return;
  state.views = loaded.views;
  state.galleries = loaded.pictures ?? {};
  state.sound = { lossless: loaded.lossless, losslessAvailable: loaded.losslessAvailable };
  state.lyricsSettings = {
    online: loaded.lyricsOnline,
    netease: loaded.lyricsNetease,
    files: loaded.lyricsFiles,
    filesSaved: loaded.lyricsFilesSaved,
    filesFailed: loaded.lyricsFilesFailed,
    recognize: loaded.lyricsRecognize,
    recognizedNamed: loaded.lyricsRecognizedNamed,
    recognizedAsked: loaded.lyricsRecognizedAsked,
    timing: loaded.lyricsTiming,
    timed: loaded.lyricsTimed,
    timingTotal: loaded.lyricsTimingTotal,
    timingLeft: loaded.lyricsTimingLeft,
    timingModel: state.lyricsSettings.timingModel,
    checked: loaded.lyricsChecked,
    total: loaded.lyricsTotal,
  };
  state.showVideos = loaded.showVideos ?? true;
  settings.showVideos(state.showVideos);
  state.videoFeatures = loaded.videoFeatures ?? true;
  state.mpv = loaded.mpv ?? false;
  showVideoFeatures();
  settings.showGeminiKey(loaded.geminiKeySaved);
  setLanguage(loaded.language);
  player.setLossless(loaded.lossless && loaded.losslessAvailable);
  renderBrowse();
  await setAppearance(loaded.appearance);
}

/** Show `appearance` (the settings win over the copy boot.js applied) and remember it here. */
async function setAppearance(appearance, { cache = true } = {}) {
  const next = normalizeAppearance(appearance);
  if (!(await applyAppearance(document, next))) {
    toast("Couldn't load that look");
    return false;
  }
  state.appearance = next;
  if (cache) cacheAppearance(windowStorage(), next);
  applyLobby();
  // The rows in Settings that depend on the look
  settings.showCharacter(next.look);
  settings.showGallery(gallerySetting());
  // Looks set the rows' height (Blue Archive's task cards are taller).
  tracklist.relayout();
  pageList.relayout();
  spinner.refresh();
  return true;
}

/** Which photos exist; image addresses change with their version. */
async function loadPhotos() {
  const photos = await run("get_photos");
  if (!photos) return;
  setPhotoVersion(photos.version);
  applyLobby();
  state.photos = {
    artists: new Set(photos.artists.map((key) => key.normalize("NFC"))),
    genres: new Set(photos.genres.map((key) => key.normalize("NFC"))),
    playlists: new Set(photos.playlists.map((key) => key.normalize("NFC"))),
  };
  renderBrowse();
  // Only the picture changes, so the page keeps its selection and scroll.
  if (state.page) showPicture();
  renderPlayer();
}

async function loadPlaylists() {
  const playlists = await run("get_playlists");
  if (playlists) setPlaylists(playlists);
}

/** Show the backend's playlists (as a command or get_playlists returned them). */
function setPlaylists(playlists) {
  state.playlists = playlists;
  state.groups.playlists = playlistGroups(playlists, state.tracksById);
  for (const name of playlists.unreadable) {
    if (state.unreadableShown.has(name)) continue;
    state.unreadableShown.add(name);
    toast(`Couldn't read the playlist ${name}`);
  }
  if (state.page?.kind === "playlists") {
    // Rows are keyed by position: when the open playlist changed, the same
    // keys may be other songs, so the selection goes.
    const { revision } = state.page.group;
    const kept = pageList.selectedKeys();
    refreshPage();
    pageList.setSelection(state.page?.group.revision === revision ? kept : []);
  }
  renderBrowse();
  renderStatus();
}

async function loadState() {
  try {
    setPlayer(await invoke("get_state"));
  } catch {
    // No sound output: get_library's audioError explains it.
  }
}

/** The last position the player told, and when (it moves on between reports while playing). */
let heard = { ms: 0, at: 0 };

function setPlayer(next) {
  state.player = next;
  heard = { ms: next?.positionMs ?? 0, at: performance.now() };
  renderPlayer();
}

/** The song control Find lyrics… → Sync… needs. */
const songControl = {
  positionMs: () => (state.player?.playing ? heard.ms + (performance.now() - heard.at) : heard.ms),
  playing: () => Boolean(state.player?.playing),
  currentId: () => state.player?.current ?? null,
  togglePlay: () => invoke("toggle_play"),
  seek: (ms) => {
    heard = { ms, at: performance.now() };
    return invoke("seek", { positionMs: Math.round(ms) });
  },
  /** Play song `id` from `ms`, keeping the queue and the context (it goes in as Up next). */
  async playSong(id, ms) {
    await invoke("play_next", { trackIds: [id] });
    await invoke("next_track");
    await songControl.seek(ms);
  },
};

// Lyrics

// Covers that turn while a song plays, in looks that ask for it
const spinner = createSpinner(document);

const lyrics = createLyrics(document, {
  onSeek: (ms) => {
    lyrics.position(ms, Boolean(state.player?.playing));
    run("seek", { positionMs: ms });
  },
  onFind: () => openFindLyrics(),
  onSettings: () => openSettings(),
  onRetry: () => loadLyrics(state.player?.current ?? null),
});

/** Show the song's lyrics; an answer for a song that's no longer playing is dropped. */
async function loadLyrics(trackId) {
  state.lyricsTrack = trackId;
  if (trackId == null) {
    lyrics.show(null);
    return;
  }
  lyrics.show({ state: "loading", trackId });
  let answer;
  try {
    answer = await invoke("get_lyrics", { trackId });
  } catch {
    answer = { state: "unreachable", trackId };
  }
  if (state.lyricsTrack === trackId) lyrics.show(answer);
}

const PANEL_TAB_KEY = "music-player.panel-tab";

function setPanelTab(tab, focus = false) {
  for (const [name, button, panel] of [
    ["upnext", $("tab-upnext"), $("upnext-list")],
    ["lyrics", $("tab-lyrics"), $("lyrics-panel")],
  ]) {
    const on = name === tab;
    button.setAttribute("aria-selected", String(on));
    button.tabIndex = on ? 0 : -1;
    panel.hidden = !on;
    if (on && focus) button.focus();
  }
  if (tab === "lyrics") lyrics.recenter();
  try {
    windowStorage()?.setItem(PANEL_TAB_KEY, tab);
  } catch {
    // The choice just isn't remembered.
  }
}

$("tab-upnext").addEventListener("click", () => setPanelTab("upnext"));
$("tab-lyrics").addEventListener("click", () => setPanelTab("lyrics"));
$("tab-upnext").parentElement.addEventListener("keydown", (e) => {
  if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
    e.preventDefault();
    setPanelTab($("tab-upnext").getAttribute("aria-selected") === "true" ? "lyrics" : "upnext", true);
  }
});
$("lyrics-expand").addEventListener("click", () => lyrics.openView());
$("np-cover-button").addEventListener("click", (e) => lyrics.openView(e.currentTarget));
$("lyrics-more").addEventListener("click", (e) => {
  const box = e.currentTarget.getBoundingClientRect();
  showMenu(box.left, box.bottom + 4, [
    { label: "Find lyrics…", action: openFindLyrics, disabled: state.player?.current == null },
  ]);
});

const findLyrics = createFindLyrics(document, {
  player: songControl,
  onChosen: (chosen) => {
    if (chosen.trackId === state.player?.current) lyrics.show(chosen);
  },
});

function openFindLyrics() {
  const track = state.tracksById.get(state.player?.current);
  // Lyrics are looked up by the file's tags, not the shown names.
  if (track) findLyrics.open({ ...track, ...track.tags });
}
try {
  if (windowStorage()?.getItem(PANEL_TAB_KEY) === "lyrics") setPanelTab("lyrics");
} catch {
  // Up next stays.
}

/** The song, then up to three more from its album, whose covers can stand in for its own. */
function coverIdsFor(id, track) {
  const tagged = track?.tags ?? track;
  if (!tagged?.album?.trim() || !state.library) return [id];
  const album = albumKeyOf(tagged);
  const others = state.library.tracks.filter((t) => t.id !== id && albumKeyOf(t) === album);
  return [id, ...others.slice(0, 3).map((t) => t.id)];
}

/** How far the playing song is, for looks that draw it on its row. */
function showProgress(positionMs, durationMs) {
  const fraction = durationMs ? Math.min(1, positionMs / durationMs) : 0;
  tracklist.setProgress(fraction);
  pageList.setProgress(fraction);
  // For looks that draw it on the now-playing panel (Vinyl's tonearm)
  $("np-cover-button").parentElement.style.setProperty("--progress", String(fraction));
}

function renderPlayer() {
  const current = state.player?.current ?? null;
  const playing = Boolean(state.player?.playing);
  // For looks: whether a song is loaded and playing (records turn, signs light up)
  const root = document.documentElement;
  root.toggleAttribute("data-loaded", current != null);
  root.toggleAttribute("data-playing", playing);
  spinner.setPlaying(playing);
  if (current !== state.shownSong) {
    state.shownSong = current;
    // A look's start-of-song animation on the title (Neon's blink) plays
    // again; a finished one isn't in getAnimations(), so restart them all.
    const title = $("np-title");
    title.style.animation = "none";
    void title.offsetWidth;
    title.style.animation = "";
  }
  tracklist.setCurrent(current, playing);
  pageList.setCurrent(current, playing);
  showVideo();
  showProgress(state.player?.positionMs ?? 0, state.player?.durationMs ?? 0);
  player.render(state.player, state.tracksById.get(current), generation());
  upNext.render(state.player, state.tracksById, state.contextLabel);
  const track = state.tracksById.get(current);
  lyrics.setTrack(track);
  sendShownNames(current, track);
  const coverKey = current == null ? null : `${current}:${generation()}:${photoVersion()}`;
  if (coverKey !== state.lyricsCoverKey) {
    state.lyricsCoverKey = coverKey;
    lyrics.setCover(current == null ? [] : coverIdsFor(current, track).map((id) => coverUrl(id, generation())));
  }
  // Another song, or new tags for this one (lyrics are found by title, artist and album).
  const key = current == null ? null : [current, track?.tags?.title, track?.tags?.artist, track?.tags?.album].join(" ");
  if (key !== state.lyricsKey) {
    state.lyricsKey = key;
    loadLyrics(current);
  }
  lyrics.position(state.player?.positionMs ?? 0, playing);
}

/** Tell the OS media controls the playing song's names as shown here, when they change. */
function sendShownNames(current, track) {
  const key = track ? [current, track.title, track.artist, track.album].join("\u0000") : null;
  if (!track || key === state.shownNamesKey) return;
  state.shownNamesKey = key;
  invoke("set_shown_names", { trackId: current, title: track.title, artist: track.artist ?? null, album: track.album ?? null }).catch(
    () => {},
  );
}

// Tabs, the browse lists and group pages

function setTab(tab) {
  state.tab = tab;
  state.page = null;
  try {
    localStorage.setItem(TAB_KEY, tab);
  } catch {
    // Not remembering the tab is fine.
  }
  search.value = "";
  tracklist.setQuery("");
  showView();
  renderBrowse();
  renderStatus();
  renderEmpty();
  if (tab === "youtube") youtube.open();
}

function showView() {
  const page = state.page != null;
  $("songs-view").hidden = page || state.tab !== "songs";
  $("browse-view").hidden = page || state.tab === "songs" || state.tab === "youtube";
  $("youtube-view").hidden = page || state.tab !== "youtube";
  $("page-view").hidden = !page;
  $("playlists-bar").hidden = page || state.tab !== "playlists";
  for (const tab of document.querySelectorAll(".tabs [role=tab]")) {
    tab.setAttribute("aria-selected", String(tab.dataset.tab === state.tab));
  }
  search.placeholder = page ? "Search these songs" : PLACEHOLDERS[state.tab];
  search.setAttribute("aria-label", search.placeholder);
}

function renderBrowse() {
  if (state.tab === "songs" || state.tab === "youtube" || state.page) return;
  const all = state.groups[state.tab];
  const query = normalized(search.value);
  state.shown = query
    ? all.filter((g) => {
        const names = g.names ?? [];
        const shown = [g.title, g.artist, g.name, ...names];
        const text = [...shown, ...aliasWords(state.aliasIndex, shown)];
        return normalized(text.filter(Boolean).join("\n")).includes(query);
      })
    : all;
  const empty = query
    ? `Nothing matches “${search.value.trim()}”.`
    : state.tab === "playlists"
      ? "No playlists yet. Right-click songs and choose Add to playlist."
      : `No ${NOUNS[state.tab][1]} yet. They appear here once your music folder has songs.`;
  browser.show(state.tab, state.shown, {
    generation: generation(),
    view: state.views[state.tab],
    photos: state.photos,
    empty,
  });
}

function openPage(kind, group) {
  if (!group) return;
  state.page = { kind, group };
  search.value = "";
  pageList.setQuery("");
  showPage();
  showView();
  renderPlayer();
  renderStatus();
  pageList.focus();
}

/** Show the open page's group again after the library changed, or close it if it's gone. */
function refreshPage() {
  const { kind, group } = state.page;
  // The same album, artist or genre, even when its names changed (aliases)
  const updated = findGroup(kind, group, state.groups[kind]);
  if (updated) {
    state.page = { kind, group: updated };
    showPage();
  } else {
    closePage();
  }
}

function showPage() {
  const { kind, group } = state.page;
  // A playlist lists its entries, songs not found included.
  const songs =
    kind === "playlists" ? group.rows : group.trackIds.map((id) => state.tracksById.get(id)).filter(Boolean);
  pageList.setTracks(songs, { movable: kind === "playlists" });
  $("detail-title").textContent = pageTitle();
  $("detail-subtitle").textContent = kind === "albums" ? group.artist : "";
  $("detail-subtitle").hidden = kind !== "albums";
  const counts =
    kind === "artists"
      ? songsAndAlbums(songs.length, group.albumCount)
      : formatCount(songs.length, "song", "songs");
  const duration = songs.reduce((sum, t) => sum + (t.durationMs ?? 0), 0);
  $("detail-meta").textContent = `${counts}, ${formatDuration(duration)}`;
  showPicture();
}

/** The open page's picture: its photo, covers or the note symbol. */
function showPicture() {
  const { kind, group } = state.page;
  const cover = picture("page-cover", kind, pictureOf(kind, group, state.photos), generation());
  cover.id = "detail-picture";
  $("detail-picture").replaceWith(cover);
}

function closePage() {
  state.page = null;
  search.value = "";
  showView();
  renderBrowse();
  renderStatus();
}

// Photos

const PHOTO_TARGET = { artists: "artist", genres: "genre", playlists: "playlist" };

/**
 * Whose photo, for set_photo and remove_photo; an album's songs are from scan
 * `scan`. A merged group (aliases) has its photo under one of its spellings:
 * `name`, else the one whose photo shows, else its first.
 */
function photoTarget(kind, group, scan, name = null) {
  if (kind === "albums") return { kind: "album", trackIds: group.trackIds, generation: scan };
  const named = name ?? photoNames(kind, group, state.photos)[0] ?? group.names?.[0] ?? group.name;
  return { kind: PHOTO_TARGET[kind], name: named };
}

/**
 * A group's photo items, for `group` as of scan `scan`. An album's photo is
 * in its songs' files, so it may always be removed.
 */
function photoItems(kind, group, scan) {
  const own = kind === "albums" || pictureOf(kind, group, state.photos).photo != null;
  return [
    { label: "Change photo…", action: () => changePhoto(kind, group, scan) },
    { label: "Remove photo", disabled: !own, action: () => removePhoto(kind, group, scan) },
  ];
}

/** The right-click menu of an album, artist, genre or playlist. */
function groupMenu(kind, group, x, y) {
  const label = `Next from ${kind === "albums" ? group.title : group.name}`;
  const empty = !group.trackIds.length;
  const scan = generation(); // the scan group.trackIds come from
  showMenu(x, y, [
    { label: "Play", disabled: empty, action: () => playFrom(group.trackIds, 0, label) },
    { label: "Add to playlist", disabled: empty, items: playlistItems(group.trackIds, scan) },
    { separator: true },
    ...photoItems(kind, group, scan),
    ...(kind === "playlists" ? playlistActions(group) : []),
  ]);
}

/** Renaming and deleting a playlist. */
function playlistActions(group) {
  return [
    { separator: true },
    { label: "Rename…", action: () => renamePlaylist(group) },
    { label: "Delete playlist…", action: () => deletePlaylist(group) },
  ];
}

// Playlists

/** Add `ids`, from scan `scan`, to the playlist `name`. */
async function addToPlaylist(name, ids, scan) {
  const report = await run("add_to_playlist", { name, trackIds: ids, generation: scan });
  if (!report) return;
  setPlaylists(report.playlists);
  toast(addedMessage(name, report));
}

/**
 * Ask for a name and make a playlist of `ids`, from scan `scan` (none from the
 * Playlists tab's button, so any scan will do).
 */
async function newPlaylist(ids = [], scan = null) {
  const name = await names.open({ title: "New playlist", action: "Create" });
  if (name == null) return;
  const playlists = await run("create_playlist", { name, trackIds: ids, generation: scan ?? generation() });
  if (!playlists) return;
  setPlaylists(playlists);
  // A song selected twice (on a playlist page) goes in once.
  const added = playlists.playlists.find((p) => p.name === name)?.entries.length ?? 0;
  if (added) toast(addedMessage(name, { added, skipped: 0 }));
}

async function renamePlaylist(group) {
  const name = await names.open({
    title: "Rename playlist",
    action: "Save",
    value: group.name,
    renaming: group.name,
  });
  if (name == null || name === group.name) return;
  const playlists = await run("rename_playlist", { name: group.name, newName: name });
  if (!playlists) return;
  // An open page follows its playlist to the new name.
  if (state.page?.kind === "playlists" && state.page.group.name === group.name) {
    state.page = { kind: "playlists", group: { ...state.page.group, name } };
  }
  setPlaylists(playlists);
}

async function deletePlaylist(group) {
  const text = `Delete ${group.name}? Its songs stay in your library.`;
  if (!(await confirms.open({ text, action: "Delete" }))) return;
  const playlists = await run("delete_playlist", { name: group.name });
  if (!playlists) return;
  if (state.page?.kind === "playlists" && state.page.group.name === group.name) closePage();
  setPlaylists(playlists);
}

/** Take the selected entries out of the open playlist; one change at a time. */
async function removeFromPlaylist() {
  const { group } = state.page;
  const positions = pageList.selectedKeys();
  if (state.changing || !positions.length) return;
  state.changing = true;
  try {
    const playlists = await run("remove_from_playlist", { name: group.name, positions, revision: group.revision });
    // When it changed meanwhile, show what's saved.
    if (playlists) setPlaylists(playlists);
    else loadPlaylists();
  } finally {
    state.changing = false;
  }
}

/** Move the open playlist's rows at `positions` to `to`, an index in the list without them. */
async function moveRows(positions, to) {
  if (state.changing || to == null || keepsOrder(positions, to)) return;
  const { group } = state.page;
  state.changing = true;
  try {
    const playlists = await run("move_in_playlist", {
      name: group.name,
      positions,
      to,
      revision: group.revision,
    });
    if (!playlists) {
      loadPlaylists();
      return;
    }
    setPlaylists(playlists);
    // The moved songs stay selected, at their new places.
    if (state.page?.kind === "playlists" && state.page.group.name === group.name) {
      pageList.setSelection(positions.map((_, i) => to + i), { reveal: true });
    }
  } finally {
    state.changing = false;
  }
}

async function changePhoto(kind, group, scan) {
  const imagePath = await run("pick_image");
  if (imagePath) await savePhoto(kind, group, imagePath, scan);
}

/** Set a group's photo (`group` as of scan `scan`) from the image file at `imagePath`. */
async function savePhoto(kind, group, imagePath, scan) {
  const target = photoTarget(kind, group, scan);
  if (kind !== "albums") {
    await run("set_photo", { target, imagePath });
    return;
  }
  const songs = formatCount(group.trackIds.length, "song", "songs");
  const report = await writingAlbum(`Saving the photo into ${songs}…`, () =>
    run("set_photo", { target, imagePath }),
  );
  if (!report) return;
  if (report.failed.length) reports.open("Some songs couldn't be saved", problemLines(report));
  else toast(`Saved the photo in ${formatCount(report.updated, "song", "songs")}`);
}

async function removePhoto(kind, group, scan) {
  const target = photoTarget(kind, group, scan);
  if (kind !== "albums") {
    // Every spelling's photo goes, so an older one doesn't show up in its place.
    const names = photoNames(kind, group, state.photos);
    for (const name of names.length ? names : [target.name]) {
      await run("remove_photo", { target: photoTarget(kind, group, scan, name) });
    }
    return;
  }
  const songs = formatCount(group.trackIds.length, "song", "songs");
  const report = await writingAlbum(`Removing the photo from ${songs}…`, () => run("remove_photo", { target }));
  if (!report) return;
  if (report.failed.length) reports.open("Some songs couldn't be saved", problemLines(report));
  else if (report.updated) toast(`Removed the photo from ${formatCount(report.updated, "song", "songs")}`);
  else toast("These songs have no photo of their own");
}

/** Run `write`, an album photo change, with a toast saying so and no rescans meanwhile. */
async function writingAlbum(message, write) {
  const closeToast = toast(message, { persist: true });
  setWriting(true);
  try {
    return await write();
  } finally {
    setWriting(false);
    closeToast();
  }
}

/** Dropping an image file on an open page's picture sets its photo. */
function watchDrops() {
  const webview = window.__TAURI__.webview?.getCurrentWebview();
  if (!webview) return;
  // Positions are in physical pixels.
  const onPicture = (position) => {
    if (!state.page || !position) return false;
    const box = $("detail-picture").getBoundingClientRect();
    const x = position.x / devicePixelRatio;
    const y = position.y / devicePixelRatio;
    return x >= box.left && x <= box.right && y >= box.top && y <= box.bottom;
  };
  webview.onDragDropEvent(({ payload }) => {
    const over = payload.type !== "leave" && onPicture(payload.position);
    $("detail-picture").classList.toggle("drop-target", over && payload.type !== "drop");
    if (payload.type === "drop" && over && payload.paths?.length) {
      // The open page's group is refreshed with every library load, so it's current.
      savePhoto(state.page.kind, state.page.group, payload.paths[0], generation());
    }
  });
}

// Header

function renderStatus() {
  const status = $("library-status");
  const library = state.library;
  const filtered = search.value.trim() !== "" || (state.tab === "songs" && !state.page && tracklist.filtered());
  const counted = (shown, total, one, many) =>
    filtered ? `${shown.toLocaleString()} of ${formatCount(total, one, many)}` : formatCount(total, one, many);
  if (library?.scanning) {
    const { done = 0, total = 0 } = state.scan ?? {};
    status.textContent = total ? `Scanning ${done.toLocaleString()} of ${total.toLocaleString()}` : "Scanning…";
  } else if (!library) {
    status.textContent = "";
  } else if (state.page) {
    status.textContent = counted(pageList.count(), pageList.total(), "song", "songs");
  } else if (state.tab === "songs") {
    status.textContent = counted(tracklist.count(), tracklist.total(), "track", "tracks");
  } else if (state.tab === "youtube") {
    status.textContent = formatCount(tracklist.total(), "track", "tracks");
  } else {
    const [one, many] = NOUNS[state.tab];
    status.textContent = counted(state.shown.length, state.groups[state.tab].length, one, many);
  }
}

function renderEmpty() {
  const library = state.library;
  const show = (title, text, action, onAction) => {
    $("empty").hidden = false;
    $("empty-title").textContent = title;
    $("empty-text").textContent = text;
    const button = $("empty-action");
    button.hidden = !action;
    button.textContent = action ?? "";
    button.onclick = onAction ?? null;
  };
  const formats = "MP3, FLAC, WAV, OGG and M4A";

  // The YouTube tab works without any music yet: it's how some gets there.
  if (!library || (state.tab === "youtube" && !state.page)) {
    $("empty").hidden = true;
  } else if (library.scanning && tracklist.total() === 0) {
    show("Scanning your music", "This can take a minute the first time.");
  } else if (!library.root) {
    show(
      "Choose your music folder",
      `Music Player plays ${formats} files from a folder on this computer.`,
      "Choose folder",
      chooseFolder,
    );
  } else if (tracklist.total() === 0) {
    show(
      "No music in this folder",
      `Music Player looks for ${formats} files in ${library.rootName} and its subfolders.`,
      "Choose another folder",
      chooseFolder,
    );
  } else if (state.tab === "songs" && !state.page && tracklist.count() === 0 && search.value.trim()) {
    show("No matches", `Nothing in your library matches “${search.value.trim()}”.`, "Clear search", clearSearch);
  } else if (state.tab === "songs" && !state.page && tracklist.count() === 0) {
    const which = videoFilter === "with" ? "with" : "without";
    const text = "Songs get videos from YouTube downloads and Match videos.";
    show(`No songs ${which} a video`, text, "Show all songs", () => setVideoFilter("all"));
  } else {
    $("empty").hidden = true;
  }
}

function chooseFolder() {
  run("choose_folder");
}

function onSearch() {
  // YouTube searches when Enter is pressed, not as you type.
  if (state.tab === "youtube" && !state.page) return;
  if (state.page) pageList.setQuery(search.value);
  else if (state.tab === "songs") tracklist.setQuery(search.value);
  else renderBrowse();
  renderStatus();
  renderEmpty();
}

function clearSearch() {
  search.value = "";
  onSearch();
}

function setVideoFilter(mode) {
  videoFilter = mode;
  for (const button of $("video-filter").querySelectorAll("[data-videos]")) {
    button.setAttribute("aria-checked", String(button.dataset.videos === mode));
  }
  tracklist.setVideoFilter(mode);
  renderStatus();
  renderEmpty();
}

/** The filter shows only when some song has a video; without any, every song shows. */
function showVideoFilter(tracks) {
  const any = showsVideoFilter(tracks, state.videoFeatures ?? true);
  $("video-filter").hidden = !any;
  if (!any && videoFilter !== "all") setVideoFilter("all");
}

$("video-filter").addEventListener("click", (e) => {
  const button = e.target.closest("[data-videos]");
  if (button) setVideoFilter(button.dataset.videos);
});

$("folder-button").addEventListener("click", chooseFolder);
function openSettings() {
  settings.showLanguage(state.languageSetting);
  settings.showAliases(aliasesText(state.aliases.length));
  settings.open(state.views, state.appearance, state.sound, state.lyricsSettings, genresSetting(), gallerySetting());
  // Asked each time: this PC's address changes with the network it's on.
  invoke("get_host").then(settings.showHost).catch(() => {});
}

$("settings-button").addEventListener("click", openSettings);
$("detail-more").addEventListener("click", (e) => {
  const { kind, group } = state.page;
  const button = e.currentTarget.getBoundingClientRect();
  const items = [...photoItems(kind, group, generation()), ...(kind === "playlists" ? playlistActions(group) : [])];
  showMenu(button.left, button.bottom + 4, items);
});
$("new-playlist").addEventListener("click", () => newPlaylist());
$("rescan-button").addEventListener("click", () => run("rescan"));
search.addEventListener("input", onSearch);
search.addEventListener("keydown", (e) => {
  // Enter that confirms a Korean or Japanese conversion isn't a search.
  if (e.key === "Enter" && !e.isComposing && state.tab === "youtube" && !state.page) {
    e.preventDefault();
    youtube.search(search.value);
  }
});
document.querySelector(".tabs").addEventListener("click", (e) => {
  const tab = e.target.closest("[role=tab]");
  if (tab) setTab(tab.dataset.tab);
});
// Arrow keys move between the tabs: ←/→ in the header, ↑/↓ where a look stacks
// them in a column (Blue Archive). They don't seek while a tab has the focus.
const TAB_KEYS = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 };
document.querySelector(".tabs").addEventListener("keydown", (e) => {
  const step = TAB_KEYS[e.key];
  const tab = e.target.closest("[role=tab]");
  if (!step || !tab || e.ctrlKey || e.metaKey || e.altKey) return;
  e.preventDefault();
  e.stopPropagation();
  const tabs = [...document.querySelectorAll(".tabs [role=tab]:not([hidden])")];
  const next = tabs[(tabs.indexOf(tab) + step + tabs.length) % tabs.length];
  setTab(next.dataset.tab);
  next.focus();
});
$("detail-back").addEventListener("click", closePage);
$("detail-play").addEventListener("click", () => playFrom(pageList.visibleIds(), 0, pageLabel()));
$("detail-shuffle").addEventListener("click", async () => {
  const ids = pageList.visibleIds();
  if (!ids.length) return;
  await run("set_shuffle", { on: true });
  playFrom(ids, Math.floor(Math.random() * ids.length), pageLabel());
});

document.addEventListener("keydown", (e) => {
  if ([editor, settings, reports, names, confirms, findLyrics, findGenres].some((dialog) => dialog.isOpen())) return;
  // Text fields keep their keys; the sliders are not text fields.
  const typing = e.target.closest?.("textarea, input:not([type=range])") != null;
  const mod = e.ctrlKey || e.metaKey;

  if (lyrics.isViewOpen() && e.key === "Escape" && lyrics.isBig()) {
    e.preventDefault();
    lyrics.leaveBig();
    return;
  }
  if (lyrics.isViewOpen() && (e.key === "Escape" || (!typing && !mod && e.key.toLowerCase() === "l"))) {
    e.preventDefault();
    lyrics.closeView();
    return;
  }
  if (!typing && !mod && !e.altKey && e.key.toLowerCase() === "l") {
    e.preventDefault();
    lyrics.openView();
    return;
  }

  if (mod && e.key.toLowerCase() === "f") {
    e.preventDefault();
    search.focus();
    search.select();
    return;
  }
  // Esc clears the search first, then leaves an open page.
  if (e.key === "Escape") {
    hideMenu();
    if (search.value) {
      clearSearch();
      if (typing) activeList()?.focus();
    } else if (state.page) {
      closePage();
    } else if (typing) {
      search.blur();
    }
    return;
  }
  if (typing) return;

  // Delete takes the selected songs out of an open playlist.
  if (e.key === "Delete" && state.page?.kind === "playlists") {
    e.preventDefault();
    removeFromPlaylist();
    return;
  }
  // Alt+↑/↓ moves them one place, while the songs show in playlist order.
  if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown") && state.page?.kind === "playlists") {
    e.preventDefault();
    const keys = pageList.selectedKeys();
    if (keys.length && pageList.inOrder()) {
      moveRows(keys, nudgeTarget(keys, e.key === "ArrowDown" ? 1 : -1, pageList.total()));
    }
    return;
  }
  // Space always plays or pauses, even right after clicking a button
  // (Enter still activates a focused button; the menu handles its own keys).
  if (e.key === " ") {
    e.preventDefault();
    run("toggle_play");
    return;
  }
  if (e.key === "Enter" && e.target.closest("button")) return;
  // The volume slider keeps its arrow keys; everywhere else ←/→ seek.
  if (e.target.id === "volume" && e.key.startsWith("Arrow")) return;
  if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
    e.preventDefault();
    const direction = e.key === "ArrowRight" ? 1 : -1;
    if (mod) run(direction > 0 ? "next_track" : "previous_track");
    else player.seekBy(direction);
    return;
  }

  const list = activeList();
  if (!list) return;
  if (mod && e.key.toLowerCase() === "a") {
    e.preventDefault();
    list.selectAll();
    return;
  }
  const moves = {
    ArrowDown: 1,
    ArrowUp: -1,
    PageDown: list.pageSize(),
    PageUp: -list.pageSize(),
    Home: -Infinity,
    End: Infinity,
  };
  if (e.key in moves) {
    e.preventDefault();
    const step = moves[e.key];
    if (e.shiftKey && Math.abs(step) === 1) list.extendSelection(step);
    else list.moveSelection(Number.isFinite(step) ? step : Math.sign(step) * list.count());
  } else if (e.key === "Enter") {
    e.preventDefault();
    list.playSelected();
  }
});

// The webview's own menu (Reload, Inspect…) is not useful in an app.
document.addEventListener("contextmenu", (e) => {
  if (!e.target.closest("input, textarea")) e.preventDefault();
});

async function start() {
  // Listen before the first load, so a scan finishing in between isn't missed
  // (that would leave the app thinking it's still scanning).
  await Promise.all([
    listen("library-scan", (progress) => {
      state.scan = progress;
      if (state.library) state.library.scanning = true;
      showGenresSetting();
      renderStatus();
      renderEmpty();
    }),
    listen("library-changed", loadLibrary),
    listen("player-state", setPlayer),
    listen("player-position", ({ positionMs, durationMs }) => {
      heard = { ms: positionMs, at: performance.now() };
      player.renderPosition(positionMs, durationMs);
      showProgress(positionMs, durationMs);
      lyrics.position(positionMs, true);
      songVideos().position(positionMs, Boolean(state.player?.playing));
    }),
    listen("lyrics-files", ({ saved, failed }) => {
      state.lyricsSettings = { ...state.lyricsSettings, filesSaved: saved, filesFailed: failed };
      settings.showLyricsFiles(saved, failed);
    }),
    listen("timing-progress", ({ timed, total, left }) => {
      state.lyricsSettings = { ...state.lyricsSettings, timed, timingTotal: total, timingLeft: left };
      settings.showLyricsTiming({ timed, total, left, model: state.lyricsSettings.timingModel });
    }),
    listen("timing-model", (model) => {
      // A finished download leaves the line to the songs' count.
      const timingModel = model.state === "ready" ? null : model;
      state.lyricsSettings = { ...state.lyricsSettings, timingModel };
      const { timed, timingTotal, timingLeft } = state.lyricsSettings;
      settings.showLyricsTiming({ timed, total: timingTotal, left: timingLeft, model: timingModel });
    }),
    listen("lyrics-recognized", ({ named, asked }) => {
      state.lyricsSettings = { ...state.lyricsSettings, recognizedNamed: named, recognizedAsked: asked };
      settings.showLyricsRecognized(named, asked);
    }),
    listen("lyrics-progress", ({ checked, total }) => {
      state.lyricsSettings = { ...state.lyricsSettings, checked, total };
      settings.showLyricsProgress(checked, total);
    }),
    listen("lyrics-changed", ({ trackId }) => {
      if (trackId === state.player?.current) loadLyrics(trackId);
    }),
    listen("player-error", ({ message }) => toast(message)),
    listen("photos-changed", loadPhotos),
    listen("youtube-jobs", ({ jobs }) => youtube.setJobs(jobs)),
    listen("youtube-tools", (status) => youtube.setTools(status)),
    listen("picture-changed", ({ slot, gallery }) => setGallery(slot, gallery)),
    listen("cutout-model", ({ state: model, progress }) => {
      state.modelStatus = model === "downloading" ? `Downloading the cutout model… ${Math.floor(progress * 100)}%` : "";
      settings.showGalleryStatus(state.modelStatus);
    }),
    listen("playlists-changed", loadPlaylists),
  ]);
  watchDrops();
  showView();
  const settingsLoaded = loadSettings();
  // Opening the YouTube tab gets its tools: only once Settings says it's there.
  settingsLoaded.finally(() => {
    if (state.tab === "youtube") youtube.open();
  });
  state.namesReady = Promise.allSettled([settingsLoaded, loadAliases()]);
  loadPhotos();
  loadLibrary();
  loadPlaylists();
  loadState();
}

// Not awaited at the top level: macOS 11's WebKit can't load a module that does.
start();
