// iPhone : les sélecteurs suivent le doigt, comme ceux d'iOS. Un simple appui reste un appui ordinaire sur le choix.
let seg = null, startX = 0, moved = false, spot = 0;

const labels = () => [...seg.querySelectorAll("label")];
function place(x) {
  const box = seg.getBoundingClientRect(), n = labels().length;
  spot = Math.min(Math.max(((x - box.left) / box.width) * n - 0.5, 0), n - 1);
  seg.style.setProperty("--at", spot);
}
function release(choose) {
  if (!seg) return;
  const el = seg, input = labels()[Math.round(spot)]?.querySelector("input");
  if (choose && moved && !input.checked) input.click();
  el.classList.remove("drag");
  el.style.removeProperty("--at"); // le curseur rejoint le choix retenu
  setTimeout(() => { if (seg !== el) el.classList.remove("held"); }, 220);
  seg = null;
}

addEventListener("pointerdown", (e) => {
  release(false);
  seg = e.target.closest?.(".seg") ?? null;
  if (!seg) return;
  startX = e.clientX; moved = false;
  seg.classList.add("held");
});
addEventListener("pointermove", (e) => {
  if (!seg || (!moved && Math.abs(e.clientX - startX) < 6)) return;
  moved = true;
  seg.classList.add("drag");
  place(e.clientX);
});
addEventListener("pointerup", () => release(true));
addEventListener("pointercancel", () => release(false)); // la page a défilé
