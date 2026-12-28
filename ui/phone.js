// iPhone (ou iPad, qui se présente comme un Mac) : même interface, adaptée au doigt.
export const phone = /iPhone|iPad/.test(navigator.userAgent) || (/Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints > 1);
document.documentElement.classList.toggle("phone", phone);

if (phone) addEventListener("touchstart", () => {}, { passive: true }); // sans cela, Safari ignore :active

/** L'iPhone donne parfois la hauteur de l'encoche après le premier affichage. La barre change alors de place sans
    changer de taille : on la remesure, et on recrée son verre, qu'iOS laisserait à l'ancienne place. */
export function followNotch(measure) {
  const probe = Object.assign(document.createElement("i"), { className: "notch" }), root = document.documentElement.classList;
  let timer = 0;
  document.body.append(probe);
  new ResizeObserver(() => {
    root.remove("verre"); measure();
    clearTimeout(timer); timer = setTimeout(() => root.add("verre"), 150);
  }).observe(probe);
}

/** Les choix à trois boutons deviennent des lignes de réglages : la valeur à droite ouvre le menu d'iOS lui-même. */
export function listMenus() {
  for (const seg of document.querySelectorAll("[data-seg]")) {
    const menu = document.createElement("select"), row = document.createElement("label"), name = document.createElement("span");
    menu.dataset.seg = seg.dataset.seg;
    for (const label of seg.querySelectorAll("label")) menu.add(new Option(label.textContent, label.querySelector("input").value));
    name.textContent = seg.parentElement.querySelector(":scope > span")?.textContent ?? "Thème";
    row.className = "field pick"; row.append(name, menu);
    (seg.closest(".field") ?? seg).replaceWith(row);
  }
}
