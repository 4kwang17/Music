// Aliases: a thing's names in English, Korean and Japanese (Settings →
// Language & aliases). A whole name in a row shows in the chosen language and
// merges with the row's other names; search finds a song by every name of
// every row that appears in its tags. Pure functions; tested with node --test.

import { creditParts, nameKey, splitArtists } from "./groups.js";

const LANGUAGES = ["en", "kr", "jp"];
/** Scripts written without spaces between words: their names match anywhere in a text. */
const UNSPACED = /[\p{Script=Hangul}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Han}]/u;

const nonBlank = (text) => (text == null || !String(text).trim() ? null : String(text).trim());
const namesOf = (row) => LANGUAGES.map((lang) => nonBlank(row?.[lang])).filter(Boolean);
const escape = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** Whether a name is in a text (both as nameKey gives them): anywhere for CJK and Hangul, else as whole words. */
function matcherFor(name) {
  const key = nameKey(name);
  if (UNSPACED.test(key)) return (text) => text.includes(key);
  const pattern = new RegExp(`(?<![\\p{L}\\p{N}])${escape(key)}(?![\\p{L}\\p{N}])`, "u");
  return (text) => pattern.test(text);
}

/** "en", "kr" or "jp": the setting, or for "system" Windows' language (`languages`, first first). */
export function resolveLanguage(setting, languages) {
  if (LANGUAGES.includes(setting)) return setting;
  const first = String(languages?.[0] ?? "").toLowerCase();
  if (first.startsWith("ko")) return "kr";
  if (first.startsWith("ja")) return "jp";
  return "en";
}

/** The column a name's script suggests: Hangul → kr, kana or Han → jp, else en. */
export function scriptColumn(name) {
  if (/\p{Script=Hangul}/u.test(name)) return "kr";
  if (/[\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Han}]/u.test(name)) return "jp";
  return "en";
}

/** The rows ready to look names up in; a row merges under a key made of its names, whatever its place. */
export function createAliasIndex(rows) {
  const byName = new Map();
  const entries = (rows ?? []).map((row, i) => {
    const names = namesOf(row);
    for (const name of names) if (!byName.has(nameKey(name))) byName.set(nameKey(name), i);
    const key = `alias:${[...new Set(names.map(nameKey))].sort().join("\u0001")}`;
    return { row, names, key, matchers: names.map(matcherFor) };
  });
  return { entries, byName };
}

const rowOf = (index, name) => (nonBlank(name) == null ? undefined : index.byName.get(nameKey(nonBlank(name))));

/** `text` in `lang` when it's a whole name in a row that has one in `lang`; else as it is. */
export function shownName(index, text, lang) {
  const row = rowOf(index, text);
  if (row === undefined) return text;
  return nonBlank(index.entries[row].row[lang]) ?? text;
}

/** A credit with each artist shown in `lang`, in order, as a comma-separated list ("Tak feat. Ui & Miku" → "Tak, Ui, Miku"). */
export function shownCredit(index, credit, lang) {
  if (nonBlank(credit) == null) return credit;
  return creditParts(credit)
    .map(({ name, sep }) => {
      const trimmed = name.trim();
      const shown = shownName(index, trimmed, lang);
      return (sep ? ", " : "") + (shown === trimmed ? name : name.replace(trimmed, shown));
    })
    .join("");
}

/** What `name` groups by: its row, else the name itself (nameKey). */
export function mergeKey(index, name) {
  const row = rowOf(index, name);
  return row === undefined ? nameKey(name ?? "") : index.entries[row].key;
}

/** What a credit groups by: its artists' merge keys, each once, in order. */
export function creditKey(index, credit) {
  return [...new Set(splitArtists(credit).map((name) => mergeKey(index, name)))].join("\u0001");
}

/** The other names of every row that has a name in `texts`: the extra words search finds them by. */
export function aliasWords(index, texts) {
  const keys = texts.map(nonBlank).filter(Boolean).map(nameKey);
  if (!keys.length) return [];
  const words = new Set();
  for (const { names, matchers } of index.entries) {
    const found = matchers.map((matches) => keys.some(matches));
    if (!found.some(Boolean)) continue;
    names.forEach((name, i) => {
      if (!found[i]) words.add(name);
    });
  }
  return [...words];
}

/** Bound lookups for groups.js: merge keys and shown names in `lang`. */
export function naming(index, lang) {
  return {
    key: (name) => mergeKey(index, name),
    show: (name) => shownName(index, name, lang),
    showCredit: (credit) => shownCredit(index, credit, lang),
    creditKey: (credit) => creditKey(index, credit),
  };
}

/** A backend song as the app shows it: names in `lang`, its `tags` as in the file, and `aliasTerms` for search. */
export function shownTrack(index, lang, track) {
  const tags = {
    title: track.title,
    artist: track.artist,
    album: track.album,
    albumArtist: track.albumArtist,
    genre: track.genre,
  };
  return {
    ...track,
    title: shownName(index, track.title, lang),
    artist: shownCredit(index, track.artist, lang),
    album: shownName(index, track.album, lang),
    albumArtist: shownCredit(index, track.albumArtist, lang),
    genre: shownName(index, track.genre, lang),
    tags,
    aliasTerms: aliasWords(index, Object.values(tags)).join("\n"),
  };
}

/**
 * The dialog's problem for each of its rows (`{ alias, fresh }`, in the order
 * shown, rows just added on top): saved rows count as first and the rows just
 * added after them, oldest first, so a name a saved row has flags the new row.
 */
export function dialogProblems(entries) {
  const order = [...entries.filter((e) => !e.fresh), ...entries.filter((e) => e.fresh).reverse()];
  const problems = validate(order.map((e) => e.alias));
  const byEntry = new Map(order.map((e, i) => [e, problems.get(i)]));
  return entries.map((e) => byEntry.get(e));
}

/** The row and column of `rows` holding `name` (compared as nameKey), or null. */
export function findName(rows, name) {
  const wanted = nameKey(name.trim());
  for (const [row, alias] of rows.entries()) {
    const lang = LANGUAGES.find((l) => nonBlank(alias?.[l]) != null && nameKey(nonBlank(alias[l])) === wanted);
    if (lang) return { row, lang };
  }
  return null;
}

/** Whether a row shows under the dialog's search `query`: any of its names contains it. */
export function rowMatches(row, query) {
  const wanted = nameKey(query.trim());
  return !wanted || namesOf(row).some((name) => nameKey(name).includes(wanted));
}

const cleanAlias = (alias) => Object.fromEntries(LANGUAGES.map((lang) => [lang, nonBlank(alias?.[lang])]));

/**
 * Edit song's alias lines for a song's tags: its title, each credited artist,
 * its album and its genre, each name once (and an alias once, when two of the
 * song's names are in it). A line holds the name's alias, else the name in
 * the column its script suggests.
 */
export function songAliasLines(rows, tags) {
  const lines = [];
  const seenNames = new Set();
  const seenRows = new Set();
  const add = (label, text) => {
    const name = nonBlank(text);
    if (!name || seenNames.has(nameKey(name))) return;
    const found = findName(rows, name);
    if (found && seenRows.has(found.row)) return;
    seenNames.add(nameKey(name));
    if (found) seenRows.add(found.row);
    const alias = found ? cleanAlias(rows[found.row]) : { ...cleanAlias({}), [scriptColumn(name)]: name };
    lines.push({ label, name, alias });
  };
  add("Title", tags.title);
  for (const artist of splitArtists(tags.artist)) add("Artist", artist);
  add("Album", tags.album);
  add("Genre", tags.genre);
  return lines;
}

/**
 * `rows` with Edit song's alias lines (`{ name, alias }`) applied: a name's
 * alias is replaced, or added; a line left with fewer than two names is no
 * alias (its row goes). `problems` has each line's problem, if any.
 */
export function applyAliasEdits(rows, edits) {
  const changed = new Map(); // row → { alias or null, line }
  const added = [];
  edits.forEach((edit, line) => {
    const alias = cleanAlias(edit.alias);
    const enough = namesOf(alias).length >= 2;
    const found = findName(rows, edit.name);
    if (found) changed.set(found.row, { alias: enough ? alias : null, line });
    else if (enough) added.push({ alias, line });
  });
  const entries = [];
  rows.forEach((row, i) => {
    const change = changed.get(i);
    if (!change) entries.push({ alias: row });
    else if (change.alias) entries.push(change);
  });
  entries.push(...added);
  // Lines edited now count after the others, so a name another alias has flags the line.
  const order = [...entries.filter((e) => e.line === undefined), ...entries.filter((e) => e.line !== undefined)];
  const found = validate(order.map((e) => e.alias));
  const problems = edits.map(() => undefined);
  order.forEach((e, i) => {
    if (e.line !== undefined && found.has(i)) problems[e.line] = found.get(i);
  });
  return { rows: entries.map((e) => e.alias), problems };
}

/** Settings' line under Aliases. */
export function aliasesText(count) {
  if (count === 0) return "No aliases yet. Add other-language names so search finds them.";
  return `${count.toLocaleString("en-US")} ${count === 1 ? "alias" : "aliases"}. Search finds a name in any of its languages.`;
}

/** Each row's problem, by row: one name only, or a name another row already has. Empty rows are fine. */
export function validate(rows) {
  const problems = new Map();
  const seen = new Map();
  rows.forEach((row, i) => {
    const names = namesOf(row);
    if (names.length === 1) problems.set(i, "Add at least two names");
    for (const name of names) {
      const key = nameKey(name);
      if (!seen.has(key)) seen.set(key, i);
      else if (seen.get(key) !== i && !problems.has(i)) problems.set(i, `${name} is already in another alias`);
    }
  });
  return problems;
}
