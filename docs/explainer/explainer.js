// Music Player explainer: the parts diagram, the play stepper, the look
// switcher, the cutout demo and the theme toggle. No libraries.

(() => {
  "use strict";

  const $ = (id) => document.getElementById(id);

  /* ---- Theme: follows the system until the toggle is used ---- */

  const themeButton = $("theme-toggle");
  const systemDark = window.matchMedia("(prefers-color-scheme: dark)");
  const isDark = () => {
    const set = document.documentElement.dataset.theme;
    return set ? set === "dark" : systemDark.matches;
  };
  const showTheme = () => {
    themeButton.textContent = isDark() ? "Light" : "Dark";
    themeButton.setAttribute("aria-pressed", String(isDark()));
    themeButton.setAttribute("aria-label", isDark() ? "Switch to light" : "Switch to dark");
  };
  themeButton.addEventListener("click", () => {
    document.documentElement.dataset.theme = isDark() ? "light" : "dark";
    try {
      localStorage.setItem("explainer-theme", document.documentElement.dataset.theme);
    } catch {
      // No storage: the choice lasts until the page closes.
    }
    showTheme();
  });
  try {
    const saved = localStorage.getItem("explainer-theme");
    if (saved === "light" || saved === "dark") document.documentElement.dataset.theme = saved;
  } catch {
    // No storage: follow the system.
  }
  systemDark.addEventListener("change", showTheme);
  showTheme();

  /* ---- The parts ---- */

  const PARTS = {
    folder: {
      title: "Your music folder",
      text: "Plain files on your disk: the app reads them and never needs a database of its own.",
      items: [
        "MP3, FLAC, WAV, OGG and M4A, with titles, artists, albums and covers from their tags",
        "A <code>cover.jpg</code> or <code>folder.jpg</code> next to the songs counts as the cover",
        "<code>My Playlists/*.m3u8</code>: playlists other players can open",
        "<code>.artwork/</code>: your photos for artists, genres and playlists",
      ],
    },
    core: {
      title: "Engine & library (core/)",
      text: "The Rust heart both players share: it scans, reads tags, keeps the queue and makes sound.",
      items: [
        "<code>library.rs</code>, <code>tags.rs</code>, <code>cache.rs</code>: scanning the folder and caching what it found",
        "<code>queue.rs</code>, <code>engine.rs</code>: the play order, shuffle, repeat and Up next",
        "<code>output.rs</code> and <code>exclusive/</code>: sound through rodio, or WASAPI exclusive mode for Lossless",
        "<code>lyrics.rs</code>, <code>playlists.rs</code>, <code>artwork.rs</code>: LRC parsing, <code>.m3u8</code> files, picture preparation",
      ],
    },
    backend: {
      title: "Desktop backend (desktop/src/)",
      text: "Tauri 2 wraps the engine for the window: commands come in, events go out.",
      items: [
        "<code>commands.rs</code>: everything the window can ask for, from <code>play_context</code> to <code>add_pictures</code>",
        "<code>backend.rs</code>: startup, the app's state, and the ticker that sends <code>player-state</code> / <code>player-position</code>",
        "<code>lyrics/</code>, <code>genres.rs</code>: LRCLIB, iTunes and Deezer lookups, politely paced",
        "<code>pictures.rs</code>, <code>cutter.rs</code>, <code>cutout.rs</code>, <code>model.rs</code>: the galleries and the AI cutout",
        "<code>media.rs</code>: media keys and the Windows media flyout / macOS Now Playing",
      ],
    },
    tui: {
      title: "Terminal player (tui/)",
      text: "The same engine in a terminal, drawn with ratatui. Handy over SSH or for a quick listen.",
      items: [
        "<code>cargo run -p music-player</code>, or add a folder after <code>--</code>",
        "Shares scanning, tags, the queue and playback with the desktop app",
      ],
    },
    window: {
      title: "The window (desktop/ui/)",
      text: "Plain HTML, CSS and JavaScript modules: no framework and no build step.",
      items: [
        "<code>index.html</code>, <code>styles.css</code>: the shared layout every look starts from",
        "<code>looks/*.css</code>: one stylesheet per look; only the chosen one is switched on",
        "<code>js/tracklist.js</code>: the song list, virtualised so 10,000 songs scroll smoothly",
        "<code>js/main.js</code>, <code>settings.js</code>, <code>gallery.js</code>, <code>lyrics.js</code> …: one module per part of the window",
        "<code>ui-dev/mock-tauri.js</code>: a fake backend, so the window opens in an ordinary browser for testing",
      ],
    },
  };

  const partButtons = [...document.querySelectorAll(".node")];
  const showPart = (key) => {
    const part = PARTS[key];
    for (const button of partButtons) button.setAttribute("aria-pressed", String(button.dataset.part === key));
    $("part-detail").innerHTML =
      `<h3>${part.title}</h3><p>${part.text}</p><ul>${part.items.map((item) => `<li>${item}</li>`).join("")}</ul>`;
  };
  for (const button of partButtons) button.addEventListener("click", () => showPart(button.dataset.part));
  showPart("core");

  /* ---- Pressing play ---- */

  const PLAY = [
    {
      label: "Double-click",
      where: "desktop/ui/js/tracklist.js → main.js",
      title: "You double-click a song",
      text: "The song list tells main.js which row was played. main.js sends the whole list as it's shown, plus the row's place in it, so playback carries on through that list: search for an album, play its first song, and the album plays.",
    },
    {
      label: "Command",
      where: "invoke('play_context') → desktop/src/commands.rs",
      title: "The window asks the backend",
      text: "The request crosses into Rust as the play_context command, carrying the list's song ids and where to start. The backend passes them to the engine.",
    },
    {
      label: "Engine",
      where: "core/src/engine.rs, queue.rs",
      title: "The engine builds the queue and starts the song",
      text: "The queue takes the list, applying shuffle and repeat. The file is opened and decoded, and sound goes out through rodio, or straight to the device in WASAPI exclusive mode when Lossless is on, at the file's own rate and depth.",
    },
    {
      label: "Events",
      where: "desktop/src/backend.rs (the ticker)",
      title: "The backend reports back",
      text: "A ticker sends player-state when anything changes and player-position as the song plays. The media flyout and Now Playing get the title and cover at the same time.",
    },
    {
      label: "The look reacts",
      where: "html[data-playing], --progress",
      title: "The window comes alive",
      text: "The player bar fills in, the playing row and the now-playing panel get --progress, and <html> gets data-playing. That's all a look needs: Vinyl's record spins, Studio's VU needles swing and its ON AIR lamp lights, and everything stops when you pause.",
    },
  ];

  const makeStepper = (root, steps) => {
    const list = root.querySelector(".steps");
    const body = root.querySelector(".step-body");
    const [back, next] = root.querySelectorAll(".step-nav button");
    let at = 0;
    const tabs = steps.map((step, i) => {
      const li = document.createElement("li");
      const tab = document.createElement("button");
      tab.type = "button";
      tab.setAttribute("role", "tab");
      tab.innerHTML = `<span class="num">${i + 1}</span>${step.label}`;
      tab.addEventListener("click", () => show(i));
      li.append(tab);
      list.append(li);
      return tab;
    });
    const show = (i) => {
      at = Math.max(0, Math.min(steps.length - 1, i));
      tabs.forEach((tab, j) => {
        tab.setAttribute("aria-selected", String(j === at));
        tab.tabIndex = j === at ? 0 : -1;
      });
      const step = steps[at];
      body.innerHTML = `<span class="where">${step.where}</span><h3>${step.title}</h3><p></p>`;
      body.querySelector("p").textContent = step.text;
      back.disabled = at === 0;
      next.disabled = at === steps.length - 1;
    };
    list.addEventListener("keydown", (event) => {
      if (event.key !== "ArrowRight" && event.key !== "ArrowLeft") return;
      show(at + (event.key === "ArrowRight" ? 1 : -1));
      tabs[at].focus();
    });
    back.addEventListener("click", () => show(at - 1));
    next.addEventListener("click", () => show(at + 1));
    show(0);
  };
  makeStepper($("play-stepper"), PLAY);

  /* ---- Looks ---- */

  // Colours from desktop/ui/looks/previews.css: [bg, surface, line, text, muted, accent].
  const LOOKS = [
    {
      id: "material", name: "Material Grey", note: "the default",
      desc: "Material 3 on a grey base: no borders, surfaces told apart by tone, large rounded corners, pill tabs and a rounded-square play button.",
      light: ["#f9f9f9", "#e8e8e8", "transparent", "#1b1b1b", "#474747", "#5d5f5f"],
      dark: ["#131313", "#2a2a2a", "transparent", "#e3e3e3", "#c4c7c5", "#c6c6c7"], r: "10px", play: "30%",
    },
    {
      id: "glass", name: "Glass",
      desc: "visionOS-style floating windows: frosted panels over the playing song's cover, which glows behind everything, with the player as an ornament below.",
      light: ["#e2e6f6", "rgba(255,255,255,0.62)", "#d9deea", "#14161c", "#4b5261", "#4a55c8"],
      dark: ["#1b1d33", "rgba(27,30,39,0.6)", "#2e3342", "#f4f6fb", "#b3bacb", "#a8b1ff"], r: "9px",
    },
    {
      id: "studio", name: "Studio",
      desc: "A producer's desk: a meter bridge with VU needles and an ON AIR lamp, songs as DAW lanes with clips as long as the song and a moving playhead, monitors at both edges, a rack, a mixing console with a long fader, and a teleprompter for lyrics.",
      light: ["#e7e6e2", "#f4f3f0", "#c8c5bd", "#1a1a1a", "#545250", "#8a4b00"],
      dark: ["#121212", "#1a1a1a", "#313131", "#ececec", "#a9a9a9", "#ffb020"], r: "2px", play: "2px",
    },
    {
      id: "vinyl", name: "Vinyl",
      desc: "A listening room: the playing album as a record that spins on a turntable with its tonearm, and the library as a crate of sleeves.",
      light: ["#f2ebe0", "#faf6ef", "#dccfbb", "#2a1f17", "#6b5a4a", "#8c2a2a"],
      dark: ["#18120e", "#211912", "#3a2c20", "#f3e9da", "#b9a58c", "#e0b04a"], r: "1px",
    },
    {
      id: "neon", name: "Neon",
      desc: "A jukebox under a lit marquee: numbered selections, glowing edges and a title that flickers on when a song starts.",
      light: ["#ffffff", "#f6f4fb", "#dcd5ee", "#0d0a14", "#5a5370", "#c8006f"],
      dark: ["#07060b", "#0f0d16", "#2a2540", "#f7f3ff", "#a59cc0", "#ff2e97"], r: "5px",
    },
    {
      id: "future", name: "Future",
      desc: "A starship HUD: the song as a ring around the cover in the middle, the data feed on the left, the trajectory (Up next) on the right.",
      light: ["#f2f7fa", "#ffffff", "#c9dbe6", "#0b1a26", "#4d6577", "#00719f"],
      dark: ["#050b14", "#0a1422", "#17304a", "#e6f6ff", "#8fb3c9", "#00e5ff"], r: "0", play: "0",
    },
    {
      id: "dj", name: "DJ",
      desc: "Two decks on top with the playing record, crates of songs below, cue colours by genre and a striped waveform for the playback line.",
      light: ["#e9ebee", "#f6f7f9", "#c9ced6", "#121418", "#4f5661", "#b44800"],
      dark: ["#0d0e10", "#15171a", "#2a2e33", "#eceff3", "#9aa2ad", "#ff6a00"], r: "3px",
      horizon: "repeating-linear-gradient(90deg, currentColor 0 2px, transparent 2px 4px)",
    },
    {
      id: "konosuba", name: "Konosuba",
      desc: "The Adventurers' Guild: your adventurer card and the quest log on the left, the quest board of songs in the middle, and your own picture of Megumin, Aqua or Darkness standing on the right. Each character brings her colours and effects.",
      light: ["#f3ead6", "#fbf5e6", "#d8c6a0", "#2b1d10", "#5e4a33", "#a3122a"],
      dark: ["#1a120c", "#241911", "#44321f", "#f5e9d3", "#c2ab88", "#ff5470"], r: "6px",
      horizon: "linear-gradient(90deg, #a3122a 0 33%, #0b65a8 33% 66%, #7a5c0a 66%)",
    },
    {
      id: "bluearchive", name: "Blue Archive",
      desc: "The game's lobby: a lobby bar with a stat chip, the tabs as a column, songs as task cards, lyrics as MomoTalk messages, and your own lobby picture standing under the tabs.",
      light: ["#e4f2ff", "#ffffff", "#c4def3", "#1d2b45", "#536580", "#0a72c2"],
      dark: ["#13223d", "#15243b", "#27405f", "#eef6ff", "#a6bdd6", "#4cb8ff"], r: "4px",
    },
  ];

  const LABELS = ["background", "surface", "line", "text", "muted", "accent"];
  const mini = $("mini");
  const lookList = $("look-list");
  const schemeButton = $("look-scheme");
  let lookIndex = 0;
  let lookDark = false;

  const lookButtons = LOOKS.map((look, i) => {
    const button = document.createElement("button");
    button.type = "button";
    button.setAttribute("role", "radio");
    button.innerHTML = `<span class="look-dot" style="background:${look.light[5]}"></span>${look.name}`;
    button.addEventListener("click", () => showLook(i));
    lookList.append(button);
    return button;
  });

  const showLook = (i) => {
    lookIndex = i;
    const look = LOOKS[i];
    const colours = lookDark ? look.dark : look.light;
    const names = ["--m-bg", "--m-surface", "--m-line", "--m-text", "--m-muted", "--m-accent"];
    names.forEach((name, j) => mini.style.setProperty(name, colours[j]));
    mini.style.setProperty("--m-r", look.r);
    mini.style.setProperty("--m-play-r", look.play ?? "50%");
    mini.style.color = colours[5];
    if (look.horizon) mini.style.setProperty("--m-horizon", look.horizon);
    else mini.style.removeProperty("--m-horizon");
    lookButtons.forEach((button, j) => {
      button.setAttribute("aria-checked", String(j === i));
      button.tabIndex = j === i ? 0 : -1;
    });
    $("look-name").textContent = look.note ? `${look.name} (${look.note})` : look.name;
    $("look-desc").textContent = look.desc;
    $("look-swatches").innerHTML = colours
      .map((colour, j) => (colour === "transparent" ? "" : `<li><i style="background:${colour}"></i>${LABELS[j]}</li>`))
      .join("");
    schemeButton.textContent = lookDark ? "Show light" : "Show dark";
    schemeButton.setAttribute("aria-pressed", String(lookDark));
  };

  lookList.addEventListener("keydown", (event) => {
    const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[event.key];
    if (!step) return;
    event.preventDefault();
    showLook((lookIndex + step + LOOKS.length) % LOOKS.length);
    lookButtons[lookIndex].focus();
  });
  schemeButton.addEventListener("click", () => {
    lookDark = !lookDark;
    showLook(lookIndex);
  });
  showLook(0);

  /* ---- The cutout demo ---- */

  const CUT = [
    { title: "The picture", text: "Turned upright, saved as PNG, shrunk to fit 2048 px.",
      caption: "A made-up character on a busy striped background, the kind of picture the model has to handle." },
    { title: "Already transparent?", text: "More than 2% fully see-through pixels: kept as it is.",
      caption: "This one has no transparent pixels, so it goes to the model. A sprite that's already cut out would stop here." },
    { title: "Into the model's square", text: "Fitted into 1024 × 1024, ratio kept, padded with black.",
      caption: "The model only takes a 1024 px square, so the picture is scaled to fit and the gap is padded." },
    { title: "The model's mask", text: "White where it sees the character, grey where it's unsure.",
      caption: "Soft edges, and a faint haze where background shows between strands of hair. (Drawn here, predicted in the app.)" },
    { title: "Unsure band", text: "Up to 25% → background, from 75% → character, stretched between.",
      caption: "The haze drops out and stray specks can't stretch the trim, while soft edges stay soft." },
    { title: "Mask becomes alpha", text: "The background turns transparent, keeping any alpha it had.",
      caption: "The mask is scaled back to the picture's size and used as its transparency." },
    { title: "Trimmed", text: "Cut to the character plus a 2% margin, original kept for ✂.",
      caption: "Empty margins go, leaving only the sprite. The original stays beside it, so ✂ can switch back." },
  ];

  const canvas = $("cut-canvas");
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  const PW = 320;
  const PH = 230;
  const make = (w, h) => {
    const c = document.createElement("canvas");
    c.width = w;
    c.height = h;
    return c;
  };

  // The character: a halo, hair, a face and a long coat; `ink` decides colours (mask: all white).
  const drawFigure = (g, mask) => {
    const col = (c) => (mask ? "#fff" : c);
    g.save();
    g.translate(PW / 2, 0);
    g.lineWidth = 4;
    g.strokeStyle = col("#ffcf3a");
    g.beginPath();
    g.ellipse(0, 26, 24, 7, 0, 0, Math.PI * 2);
    g.stroke();
    g.fillStyle = col("#f0d5c4");
    g.beginPath();
    g.arc(0, 62, 22, 0, Math.PI * 2);
    g.fill();
    g.fillStyle = col("#e9d79b");
    g.beginPath();
    g.moveTo(-26, 58);
    g.quadraticCurveTo(0, 22, 26, 58);
    g.lineTo(34, 150);
    g.quadraticCurveTo(24, 112, 20, 72);
    g.lineTo(-20, 72);
    g.quadraticCurveTo(-24, 112, -34, 150);
    g.closePath();
    g.fill();
    g.fillStyle = col("#f7f7f4");
    g.beginPath();
    g.moveTo(-22, 86);
    g.quadraticCurveTo(0, 78, 22, 86);
    g.lineTo(36, 196);
    g.lineTo(-36, 196);
    g.closePath();
    g.fill();
    g.fillStyle = col("#2b2b33");
    g.fillRect(-14, 196, 10, 30);
    g.fillRect(4, 196, 10, 30);
    g.restore();
  };

  const picture = make(PW, PH);
  {
    const g = picture.getContext("2d");
    for (let x = 0; x < PW; x += 14) {
      for (let y = 0; y < PH; y += 14) {
        g.fillStyle = ((x + y) / 14) % 2 ? "#3b4bb3" : "#21a08e";
        g.fillRect(x, y, 14, 14);
      }
    }
    // A little noise, as in a real photo.
    const data = g.getImageData(0, 0, PW, PH);
    let seed = 7;
    for (let i = 0; i < data.data.length; i += 4) {
      seed = (seed * 16807) % 2147483647;
      const n = (seed % 40) - 20;
      data.data[i] += n;
      data.data[i + 1] += n;
      data.data[i + 2] += n;
    }
    g.putImageData(data, 0, 0);
    drawFigure(g, false);
  }

  const rawMask = make(PW, PH);
  {
    const g = rawMask.getContext("2d");
    g.fillStyle = "#000";
    g.fillRect(0, 0, PW, PH);
    g.filter = "blur(2.5px)";
    drawFigure(g, true);
    g.filter = "none";
    // Haze where the background shows through the hair.
    g.fillStyle = "rgba(255,255,255,0.16)";
    for (const [x, y, rx, ry] of [[PW / 2 - 44, 120, 16, 30], [PW / 2 + 44, 118, 16, 30], [PW / 2, 18, 40, 10]]) {
      g.beginPath();
      g.ellipse(x, y, rx, ry, 0, 0, Math.PI * 2);
      g.fill();
    }
  }

  const curvedMask = make(PW, PH);
  {
    const src = rawMask.getContext("2d").getImageData(0, 0, PW, PH);
    for (let i = 0; i < src.data.length; i += 4) {
      const v = Math.min(192, Math.max(64, src.data[i]));
      const out = Math.round(((v - 64) * 255) / 128);
      src.data[i] = src.data[i + 1] = src.data[i + 2] = out;
    }
    curvedMask.getContext("2d").putImageData(src, 0, 0);
  }

  const cut = make(PW, PH);
  let box = { x: 0, y: 0, w: PW, h: PH };
  {
    const pic = picture.getContext("2d").getImageData(0, 0, PW, PH);
    const mask = curvedMask.getContext("2d").getImageData(0, 0, PW, PH);
    let x0 = PW, y0 = PH, x1 = 0, y1 = 0;
    for (let y = 0; y < PH; y++) {
      for (let x = 0; x < PW; x++) {
        const i = (y * PW + x) * 4;
        pic.data[i + 3] = mask.data[i];
        if (mask.data[i] > 0) {
          x0 = Math.min(x0, x);
          y0 = Math.min(y0, y);
          x1 = Math.max(x1, x);
          y1 = Math.max(y1, y);
        }
      }
    }
    cut.getContext("2d").putImageData(pic, 0, 0);
    const margin = Math.ceil(Math.max(x1 - x0 + 1, y1 - y0 + 1) * 0.02);
    box = { x: Math.max(0, x0 - margin), y: Math.max(0, y0 - margin) };
    box.w = Math.min(PW - 1, x1 + margin) - box.x + 1;
    box.h = Math.min(PH - 1, y1 + margin) - box.y + 1;
  }

  const S = canvas.width;
  const checker = (x, y, w, h) => {
    for (let i = 0; i < w; i += 10) {
      for (let j = 0; j < h; j += 10) {
        ctx.fillStyle = ((i + j) / 10) % 2 ? "#d9d9d9" : "#f4f4f4";
        ctx.fillRect(x + i, y + j, Math.min(10, w - i), Math.min(10, h - j));
      }
    }
  };
  const label = (text) => {
    ctx.font = "600 13px system-ui, sans-serif";
    const w = ctx.measureText(text).width + 16;
    ctx.fillStyle = "rgba(0,0,0,0.72)";
    ctx.fillRect(10, S - 34, w, 24);
    ctx.fillStyle = "#fff";
    ctx.fillText(text, 18, S - 17);
  };
  const fitted = () => {
    const scale = Math.min((S - 40) / PW, (S - 40) / PH);
    const w = PW * scale, h = PH * scale;
    return { x: (S - w) / 2, y: (S - h) / 2, w, h };
  };

  const drawCut = (step) => {
    const bg = getComputedStyle(document.body).backgroundColor;
    ctx.clearRect(0, 0, S, S);
    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, S, S);
    const f = fitted();
    if (step <= 1) {
      ctx.drawImage(picture, f.x, f.y, f.w, f.h);
      if (step === 1) label("Transparent pixels: 0%, so it goes to the model");
    } else if (step === 2 || step === 3 || step === 4) {
      // The 1024 square (drawn small), the picture centred with padding above and below.
      const side = S - 40;
      ctx.fillStyle = "#000";
      ctx.fillRect(20, 20, side, side);
      const scale = side / Math.max(PW, PH);
      const w = PW * scale, h = PH * scale;
      const x = 20 + (side - w) / 2, y = 20 + (side - h) / 2;
      ctx.drawImage(step === 2 ? picture : step === 3 ? rawMask : curvedMask, x, y, w, h);
      label(step === 2 ? "1024 × 1024, padded" : step === 3 ? "The mask, as the model gives it" : "After the unsure band");
    } else if (step === 5) {
      checker(Math.round(f.x), Math.round(f.y), Math.round(f.w), Math.round(f.h));
      ctx.drawImage(cut, f.x, f.y, f.w, f.h);
      label("See-through background");
    } else {
      // Room at the bottom for the label.
      const scale = Math.min((S - 60) / box.w, (S - 72) / box.h);
      const w = box.w * scale, h = box.h * scale;
      const x = (S - w) / 2, y = 16;
      checker(Math.round(x), Math.round(y), Math.round(w), Math.round(h));
      ctx.drawImage(cut, box.x, box.y, box.w, box.h, x, y, w, h);
      ctx.setLineDash([5, 4]);
      ctx.strokeStyle = getComputedStyle(document.documentElement).getPropertyValue("--accent");
      ctx.lineWidth = 1.5;
      ctx.strokeRect(x - 0.5, y - 0.5, w + 1, h + 1);
      ctx.setLineDash([]);
      label(`Trimmed to ${box.w} × ${box.h} of ${PW} × ${PH}`);
    }
  };

  const cutList = $("cut-steps");
  let cutAt = 0;
  const cutButtons = CUT.map((step, i) => {
    const li = document.createElement("li");
    const button = document.createElement("button");
    button.type = "button";
    button.innerHTML = `<span><strong></strong><span></span></span>`;
    button.querySelector("strong").textContent = step.title;
    button.querySelector("span span").textContent = step.text;
    button.addEventListener("click", () => showCut(i));
    li.append(button);
    cutList.append(li);
    return button;
  });
  const showCut = (i) => {
    cutAt = Math.max(0, Math.min(CUT.length - 1, i));
    cutButtons.forEach((button, j) => {
      if (j === cutAt) button.setAttribute("aria-current", "step");
      else button.removeAttribute("aria-current");
    });
    $("cut-caption").textContent = CUT[cutAt].caption;
    canvas.setAttribute("aria-label", `${CUT[cutAt].title}: ${CUT[cutAt].caption}`);
    $("cut-prev").disabled = cutAt === 0;
    $("cut-next").disabled = cutAt === CUT.length - 1;
    drawCut(cutAt);
  };
  $("cut-prev").addEventListener("click", () => showCut(cutAt - 1));
  $("cut-next").addEventListener("click", () => showCut(cutAt + 1));
  // Redraw on a theme change: the canvas paints the page's background.
  new MutationObserver(() => drawCut(cutAt)).observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  systemDark.addEventListener("change", () => drawCut(cutAt));
  showCut(0);
})();
