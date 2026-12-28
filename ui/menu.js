// Menu du clic droit, à la place de celui du navigateur : couper, copier, coller dans les champs, copier un texte sélectionné.
const box = document.createElement("div");
box.id = "context"; box.className = "context"; box.popover = "auto"; box.setAttribute("role", "menu");
document.body.append(box);
let field = null, items = [], at = -1;

const ACTIONS = {
  cut: ["Couper", "Ctrl+X", () => document.execCommand("cut")],
  copy: ["Copier", "Ctrl+C", () => document.execCommand("copy")],
  // insertText passe par la saisie normale : calculs mis à jour, Ctrl+Z possible.
  paste: ["Coller", "Ctrl+V", async () => { const text = await navigator.clipboard.readText().catch(() => ""); if (text) { field.focus(); document.execCommand("insertText", false, text.trim()); } }],
  all: ["Tout sélectionner", "Ctrl+A", () => field.select()]
};

function choices(target) {
  field = target.closest?.("input:not([type=radio], [type=date], [type=file])");
  const selected = String(getSelection()) !== "";
  if (!field) return selected ? { copy: true } : null;
  const secret = field.type === "password";
  return { cut: selected && !secret, copy: selected && !secret, paste: true, all: field.value !== "" };
}
const mark = (i) => { at = i; items.forEach((b, n) => b.classList.toggle("on", n === i)); };
function run(button) { box.hidePopover(); field?.focus(); ACTIONS[button.dataset.do][2](); }

addEventListener("contextmenu", (e) => {
  e.preventDefault();
  const list = choices(e.target);
  if (!list) return box.hidePopover();
  box.innerHTML = Object.entries(list).map(([k, on]) => `<button type="button" role="menuitem" tabindex="-1" data-do="${k}"${on ? "" : " disabled"}>${ACTIONS[k][0]}<kbd>${ACTIONS[k][1]}</kbd></button>`).join("");
  items = [...box.querySelectorAll("button:enabled")];
  mark(-1);
  box.showPopover();
  box.style.left = `${Math.max(6, Math.min(e.clientX, innerWidth - box.offsetWidth - 6))}px`;
  box.style.top = `${Math.max(6, Math.min(e.clientY, innerHeight - box.offsetHeight - 6))}px`;
});
// Le champ garde le curseur et sa sélection pendant que le menu est ouvert.
box.addEventListener("mousedown", (e) => e.preventDefault());
box.addEventListener("click", (e) => { const b = e.target.closest("button:enabled"); if (b) run(b); });
box.addEventListener("mousemove", (e) => mark(items.indexOf(e.target.closest("button"))));
addEventListener("keydown", (e) => {
  if (!box.matches(":popover-open")) return;
  const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
  if (step) mark(at < 0 ? (step > 0 ? 0 : items.length - 1) : (at + step + items.length) % items.length);
  else if (e.key === "Enter" && at >= 0) run(items[at]);
  else { if (e.key !== "Escape") box.hidePopover(); return; }
  e.preventDefault(); e.stopPropagation();
}, true);
for (const type of ["blur", "resize", "wheel"]) addEventListener(type, () => box.hidePopover());
