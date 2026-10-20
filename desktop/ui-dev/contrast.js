// Dev only: inject into the mock page (Playwright addInitScript) to check the
// spec's contrast rules for the look, mode and accent that are on.
// window.__contrast() → { failures: [...], missing: [...], values: {...} }
(() => {
  const VALUES = [
    "--bg", "--surface", "--raised", "--line", "--text", "--muted", "--look-accent", "--look-on-accent",
    "--select", "--menu-shadow", "--backdrop", "--thumb", "--thumb-ring", "--font-ui", "--font-record",
    "--font-numbers", "--radius-small", "--radius", "--radius-large", "--radius-dialog", "--horizon",
  ];

  function rgb(value) {
    const probe = document.createElement("span");
    probe.style.color = value;
    document.body.append(probe);
    const parts = getComputedStyle(probe).color.match(/[\d.]+/g).map(Number);
    probe.remove();
    return parts.slice(0, 3);
  }

  function luminance(value) {
    const [r, g, b] = rgb(value).map((c) => {
      const s = c / 255;
      return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  }

  const ratio = (a, b) => {
    const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p);
    return (x + 0.05) / (y + 0.05);
  };

  window.__contrast = () => {
    const style = getComputedStyle(document.documentElement);
    const get = (name) => style.getPropertyValue(name).trim();
    const missing = VALUES.filter((name) => !get(name));
    const failures = [];
    const need = (what, a, b, min) => {
      const value = ratio(get(a), get(b));
      if (value < min) failures.push(`${what}: ${value.toFixed(2)} < ${min}`);
    };
    for (const back of ["--bg", "--surface", "--raised"]) {
      need(`text on ${back}`, "--text", back, 7);
      need(`muted on ${back}`, "--muted", back, 4.5);
    }
    need("accent on --bg", "--accent", "--bg", 3);
    need("accent on --surface", "--accent", "--surface", 3);
    need("text on accent", "--on-accent", "--accent", 4.5);
    const values = Object.fromEntries(["--bg", "--surface", "--text", "--muted", "--accent", "--on-accent"].map((n) => [n, get(n)]));
    return { failures, missing, values };
  };
})();
