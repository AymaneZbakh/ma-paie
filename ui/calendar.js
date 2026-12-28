// Calendrier en verre pour les champs de date, à la place de celui du navigateur.
const DAYS = ["lu", "ma", "me", "je", "ve", "sa", "di"];
const title = new Intl.DateTimeFormat("fr-FR", { month: "long", year: "numeric", timeZone: "UTC" });
const full = new Intl.DateTimeFormat("fr-FR", { dateStyle: "full", timeZone: "UTC" });
const iso = (d) => d.toISOString().slice(0, 10);
const utc = (y, m, d) => new Date(Date.UTC(y, m, d));
const arrow = (d) => `<svg viewBox="0 0 20 20"><path d="${d}"/></svg>`;

const box = document.createElement("div");
box.id = "calendar"; box.className = "calendar"; box.popover = "auto";
box.setAttribute("role", "dialog"); box.setAttribute("aria-label", "Choisir une date");
document.body.append(box);
let input = null, day = null; // champ concerné, jour qui a le focus

function draw() {
  const y = day.getUTCFullYear(), m = day.getUTCMonth(), now = new Date(), today = iso(utc(now.getFullYear(), now.getMonth(), now.getDate()));
  const cells = Array.from({ length: utc(y, m + 1, 0).getUTCDate() }, (_, i) => {
    const d = utc(y, m, i + 1), key = iso(d);
    return `<button type="button" data-day="${key}" aria-label="${full.format(d)}" aria-pressed="${key === input.value}" tabindex="${key === iso(day) ? 0 : -1}"${key === today ? ' aria-current="date"' : ""}>${i + 1}</button>`;
  });
  box.innerHTML = `<div class="cal-head"><button type="button" class="icon" data-step="-1" aria-label="Mois précédent">${arrow("M12 4l-6 6 6 6")}</button><b aria-live="polite">${title.format(day)}</b><button type="button" class="icon" data-step="1" aria-label="Mois suivant">${arrow("M8 4l6 6-6 6")}</button></div>
    <div class="cal-grid cal-names" aria-hidden="true">${DAYS.map((d) => `<span>${d}</span>`).join("")}</div>
    <div class="cal-grid cal-days" style="--start:${(utc(y, m, 1).getUTCDay() + 6) % 7 + 1}">${cells.join("")}</div>`;
}
const focusDay = () => box.querySelector(`[data-day="${iso(day)}"]`).focus();
const month = (n) => { const y = day.getUTCFullYear(), m = day.getUTCMonth() + n; day = utc(y, m, Math.min(day.getUTCDate(), utc(y, m + 1, 0).getUTCDate())); draw(); };

/** Ouvre le calendrier sous `button`, pour le champ de date `field`. */
export function openCalendar(field, button) {
  input = field;
  day = field.value ? new Date(`${field.value}T00:00Z`) : new Date();
  draw();
  box.showPopover({ source: button });
  focusDay();
}

box.addEventListener("click", (e) => {
  const step = e.target.closest("[data-step]"), pick = e.target.closest("[data-day]");
  if (step) { month(Number(step.dataset.step)); box.querySelector(`[data-step="${step.dataset.step}"]`).focus(); }
  if (!pick) return;
  input.value = pick.dataset.day;
  box.hidePopover();
  input.dispatchEvent(new Event("change", { bubbles: true }));
});
box.addEventListener("keydown", (e) => {
  const move = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 }[e.key], page = { PageUp: -1, PageDown: 1 }[e.key];
  if (!page && !(move && e.target.dataset.day)) return;
  e.preventDefault();
  if (page) month(page); else { day = utc(day.getUTCFullYear(), day.getUTCMonth(), day.getUTCDate() + move); draw(); }
  focusDay();
});
