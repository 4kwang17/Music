// A small context menu. Closes on outside click, Escape, scroll or resize.
// Items are { label, action, disabled }, { label, items } for a submenu
// (opened by hover, → or Enter; ← or Escape closes it), or { separator: true }.

let menu = null;
let submenu = null; // the open submenu, if any; `submenu.owner` is its item

export function showMenu(x, y, items) {
  hideMenu();
  menu = build(items);
  document.body.append(menu);
  const { width, height } = menu.getBoundingClientRect();
  menu.style.left = `${Math.max(8, Math.min(x, innerWidth - width - 8))}px`;
  menu.style.top = `${Math.max(8, Math.min(y, innerHeight - height - 8))}px`;
  enabled(menu)[0]?.focus();
}

export function hideMenu() {
  closeSubmenu();
  menu?.remove();
  menu = null;
}

export function isMenuOpen() {
  return menu !== null;
}

function build(items, inSubmenu = false) {
  const list = document.createElement("div");
  list.className = "menu";
  list.setAttribute("role", "menu");
  for (const item of items) {
    if (item.separator) {
      const line = document.createElement("div");
      line.className = "menu-separator";
      line.setAttribute("role", "separator");
      list.append(line);
      continue;
    }
    const button = document.createElement("button");
    button.type = "button";
    button.className = "menu-item";
    button.setAttribute("role", "menuitem");
    button.textContent = item.label;
    button.disabled = Boolean(item.disabled);
    if (item.items) {
      button.classList.add("has-submenu");
      button.setAttribute("aria-haspopup", "menu");
      button.setAttribute("aria-expanded", "false");
      button.addEventListener("click", () => openSubmenu(button, item.items));
      button.addEventListener("pointerenter", () => openSubmenu(button, item.items));
    } else {
      button.addEventListener("click", () => {
        hideMenu();
        item.action();
      });
      // Pointing at another item of the main menu closes its submenu.
      if (!inSubmenu) button.addEventListener("pointerenter", closeSubmenu);
    }
    list.append(button);
  }
  list.addEventListener("keydown", onKeydown);
  return list;
}

const enabled = (list) => [...list.querySelectorAll("button:not(:disabled)")];

function openSubmenu(owner, items) {
  if (submenu?.owner === owner) return;
  closeSubmenu();
  submenu = build(items, true);
  submenu.owner = owner;
  owner.setAttribute("aria-expanded", "true");
  document.body.append(submenu);
  const item = owner.getBoundingClientRect();
  const { width, height } = submenu.getBoundingClientRect();
  // To the right of the item, or to its left when the right has no room.
  const left = item.right + width + 8 > innerWidth ? item.left - width : item.right;
  submenu.style.left = `${Math.max(8, left)}px`;
  submenu.style.top = `${Math.max(8, Math.min(item.top - 5, innerHeight - height - 8))}px`;
}

function closeSubmenu() {
  if (!submenu) return;
  submenu.owner.setAttribute("aria-expanded", "false");
  submenu.remove();
  submenu = null;
}

function onKeydown(e) {
  const list = e.currentTarget;
  const items = enabled(list);
  const index = items.indexOf(document.activeElement);
  const current = items[index];
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    const step = e.key === "ArrowDown" ? 1 : -1;
    items[(index + step + items.length) % items.length]?.focus();
  } else if (current?.classList.contains("has-submenu") && ["ArrowRight", "Enter", " "].includes(e.key)) {
    e.preventDefault();
    current.click();
    enabled(submenu)[0]?.focus();
  } else if (list === submenu && (e.key === "ArrowLeft" || e.key === "Escape")) {
    e.preventDefault();
    const owner = submenu.owner;
    closeSubmenu();
    owner.focus();
  } else if (e.key === "Escape" || e.key === "Tab") {
    e.preventDefault();
    hideMenu();
  }
  e.stopPropagation();
}

addEventListener("pointerdown", (e) => {
  if (menu && !menu.contains(e.target) && !submenu?.contains(e.target)) hideMenu();
}, true);
addEventListener("blur", hideMenu);
addEventListener("resize", hideMenu);
document.addEventListener("scroll", (e) => {
  // A long menu scrolls itself; anything else scrolling closes the menu.
  if (!menu?.contains(e.target) && !submenu?.contains(e.target)) hideMenu();
}, true);
