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
