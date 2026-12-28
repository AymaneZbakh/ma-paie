// Verre liquide : le contenu qui passe sous la barre est flouté, et courbé près de ses bords comme à travers
// une lentille. Le navigateur a besoin d'une carte de déformation à la taille exacte de l'élément.
const EDGE = 16;      // largeur du bord courbé, en pixels
const STRENGTH = 34;  // déplacement maximal, en pixels

function lensMap(width, height, radius) {
  const canvas = Object.assign(document.createElement("canvas"), { width, height });
  const ctx = canvas.getContext("2d"), image = ctx.createImageData(width, height);
  const hw = width / 2, hh = height / 2;
  for (let y = 0, i = 0; y < height; y++) for (let x = 0; x < width; x++, i += 4) {
    // Distance au bord d'un rectangle arrondi, et direction vers ce bord.
    const px = x + 0.5 - hw, py = y + 0.5 - hh;
    const qx = Math.abs(px) - hw + radius, qy = Math.abs(py) - hh + radius;
    const ox = Math.max(qx, 0), oy = Math.max(qy, 0), corner = Math.hypot(ox, oy);
    const depth = radius - corner - Math.min(Math.max(qx, qy), 0);
    const bend = Math.max(1 - depth / EDGE, 0) ** 2;
    const [nx, ny] = corner > 0 ? [ox / corner, oy / corner] : qx > qy ? [1, 0] : [0, 1];
    image.data[i] = 128 - 127 * bend * nx * Math.sign(px);
    image.data[i + 1] = 128 - 127 * bend * ny * Math.sign(py);
    image.data[i + 2] = 128;
    image.data[i + 3] = 255;
  }
  ctx.putImageData(image, 0, 0);
  return canvas.toDataURL();
}

/** Tient la lentille à la taille de `el`, et publie sa hauteur dans la variable CSS --bar. Rend la fonction qui remesure. */
export function glass(el) {
  const map = document.querySelector("#lens-map");
  document.querySelector("#lens-shift").setAttribute("scale", STRENGTH);
  let last = "", timer = 0;
  const fit = () => {
    const { width, height, bottom } = el.getBoundingClientRect(), w = Math.round(width), h = Math.round(height);
    document.documentElement.style.setProperty("--bar", `${Math.ceil(bottom)}px`);
    if (!w || last === `${w}x${h}`) return;
    last = `${w}x${h}`;
    clearTimeout(timer);
    timer = setTimeout(() => {
      map.setAttribute("width", w); map.setAttribute("height", h);
      map.setAttribute("href", lensMap(w, h, Math.min(parseFloat(getComputedStyle(el).borderRadius) || 0, h / 2)));
    }, 60);
  };
  new ResizeObserver(fit).observe(el);
  fit();
  return fit;
}
