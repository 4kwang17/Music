// A small context menu. Closes on outside click, Escape, scroll or resize.

let menu = null;

export function showMenu(x, y, items) {
  hideMenu();
  menu = document.createElement("div");
  menu.className = "menu";
  menu.setAttribute("role", "menu");
  for (const item of items) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "menu-item";
    button.setAttribute("role", "menuitem");
    button.textContent = item.label;
    button.disabled = Boolean(item.disabled);
    button.addEventListener("click", () => {
      hideMenu();
      item.action();
    });
    menu.append(button);
  }
  menu.addEventListener("keydown", onKeydown);
  document.body.append(menu);

  const { width, height } = menu.getBoundingClientRect();
  menu.style.left = `${Math.max(8, Math.min(x, innerWidth - width - 8))}px`;
  menu.style.top = `${Math.max(8, Math.min(y, innerHeight - height - 8))}px`;
  menu.querySelector("button:not(:disabled)")?.focus();
}

export function hideMenu() {
  menu?.remove();
  menu = null;
}

export function isMenuOpen() {
  return menu !== null;
}

function onKeydown(e) {
  const items = [...menu.querySelectorAll("button:not(:disabled)")];
  const index = items.indexOf(document.activeElement);
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    const step = e.key === "ArrowDown" ? 1 : -1;
    items[(index + step + items.length) % items.length].focus();
  } else if (e.key === "Escape" || e.key === "Tab") {
    e.preventDefault();
    hideMenu();
  }
  e.stopPropagation();
}

addEventListener("pointerdown", (e) => {
  if (menu && !menu.contains(e.target)) hideMenu();
}, true);
addEventListener("blur", hideMenu);
addEventListener("resize", hideMenu);
document.addEventListener("scroll", hideMenu, true);
