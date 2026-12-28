// iPhone : l'œil. Chaque chiffre du net se resserre jusqu'à devenir un point, et en ressort quand on réaffiche ; les autres
// montants se fondent, ligne après ligne. Seules l'opacité et l'échelle bougent : rien n'est remis en page en route.
const $ = (id) => document.getElementById(id);
export const DOTS = `<span class="dots" role="img" aria-label="masqué">${"<i></i>".repeat(5)}</span>`;
const SOFT = "cubic-bezier(.3, .7, .2, 1)", POP = "cubic-bezier(.3, 1.5, .5, 1)", STEP = 26;
let finish = null;

/** Place de chaque caractère affiché du net ; « MAD » compte pour un seul. */
function glyphs() {
  const all = [];
  for (const id of ["net-int", "net-dec"]) {
    const node = $(id).firstChild;
    if (node?.nodeType !== Node.TEXT_NODE) continue;
    for (const { 0: text, index } of node.data.matchAll(/MAD|\S/g)) {
      const range = document.createRange(); range.setStart(node, index); range.setEnd(node, index + text.length);
      all.push({ text, small: id === "net-dec", box: range.getBoundingClientRect() });
    }
  }
  return all;
}
const dots = () => [...$("net-int").querySelectorAll("i")].map((e) => e.getBoundingClientRect());
const rows = () => [...document.querySelectorAll("#legend dd, #slip td")];
const middle = (b) => [b.left + b.width / 2, b.top + b.height / 2];

/** `change` affiche le nouvel état ; `hide` : on masque. */
export function veil(hide, change) {
  finish?.();
  if (matchMedia("(prefers-reduced-motion: reduce)").matches || document.hidden) return change();
  const texts = [glyphs()], points = [dots()], old = rows().map((e) => e.innerHTML);
  change();
  texts.push(glyphs()); points.push(dots());
  // Toutes les mesures d'abord, les écritures ensuite.
  const [from, to] = hide ? [texts[0], points[1]] : [texts[1], points[0]], unit = texts.map((t) => t.find((g) => g.text === "MAD"));
  const now = rows(), seen = now.map((e, i) => [e, old[i]]).filter(([e, html]) => { const b = e.getBoundingClientRect(); return html && b.height && b.bottom > 0 && b.top < innerHeight; });
  const net = $("net"), home = net.parentElement.getBoundingClientRect(), layer = Object.assign(document.createElement("div"), { className: "net morph" }), ghosts = [];
  layer.setAttribute("aria-hidden", "true");
  const put = (box, tag, text = "") => {
    const e = document.createElement(tag); e.textContent = text;
    e.style.cssText = `left:${box.left - home.left}px;top:${box.top - home.top}px;width:${box.width}px;height:${box.height}px;line-height:${box.height}px`;
    layer.append(e); return e;
  };
  // Tout poser d'abord, tout lancer ensuite : chaque lancement oblige sinon à recalculer la page.
  const starts = [], run = (e, frames, options) => starts.push(() => e.animate(frames, options));
  const play = (e, frames, duration, delay, easing) => run(e, hide ? frames : [...frames].reverse(), { duration, delay, easing, fill: "both" });

  // Les centimes s'effacent sur place, avant que « MAD » ne prenne leur place.
  const digits = from.filter((g) => !g.small);
  for (const g of from) if (g.small && g.text !== "MAD") play(put(g.box, "small", g.text), [{ opacity: 1 }, { opacity: 0 }], 110, hide ? 0 : 260, "linear");
  if (to.length) digits.forEach(({ text, box }, i) => {
    const [x, y] = middle(box), [px, py] = middle(to[Math.min(i, to.length - 1)]);
    const there = `translate(${px - x}px, ${py - y}px) scale(.22)`;
    play(put(box, "b", text), [{ opacity: 1, transform: "none" }, { opacity: 1, offset: 0.7 }, { opacity: 0, transform: there }], 300, i * STEP, SOFT);
  });
  to.forEach((box, i) => play(put(box, "i"), [{ opacity: 0, transform: "scale(.2)" }, { opacity: 1, transform: "none" }], 260, i * STEP + (hide ? 110 : 0), hide ? POP : SOFT));
  if (unit[0] && unit[1]) {
    const [a, b] = unit.map((g) => middle(g.box));
    run(put(unit[1].box, "small", "MAD"), [{ transform: `translate(${a[0] - b[0]}px, ${a[1] - b[1]}px)` }, { transform: "none" }], { duration: 340, delay: hide ? 90 : 0, easing: SOFT, fill: "both" });
  }
  net.after(layer); net.style.opacity = 0;

  seen.forEach(([cell, html], i) => {
    const ghost = Object.assign(document.createElement("span"), { className: "ghost", innerHTML: html });
    ghost.setAttribute("aria-hidden", "true");
    cell.append(ghost); ghosts.push(ghost);
    const delay = 60 + i * STEP;
    run(ghost, [{ opacity: 1, transform: "none" }, { opacity: 0, transform: "scale(.8)" }], { duration: 180, delay, easing: "ease-in", fill: "both" });
    run(cell.firstElementChild, [{ opacity: 0, transform: "scale(.8)" }, { opacity: 1, transform: "none" }], { duration: 260, delay: delay + 165, easing: hide ? POP : SOFT, fill: "backwards" });
  });

  for (const start of starts) start();
  const end = setTimeout(() => finish?.(), Math.max(digits.length * STEP + 370, 60 + seen.length * STEP + 430) + 30);
  finish = () => { clearTimeout(end); finish = null; net.style.opacity = ""; layer.remove(); for (const g of ghosts) g.remove(); };
}

/** Face ID refusé : les points secouent la tête, comme ceux du code de l'iPhone. */
export const refuse = () => $("net").animate([0, -9, 8, -6, 4, 0].map((x) => ({ transform: `translateX(${x}px)` })), { duration: 380, easing: "ease-out" });
