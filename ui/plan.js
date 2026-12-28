// Regroupe les activités d'un mois par jour, prêtes à afficher.
const DAYS = ["dim.", "lun.", "mar.", "mer.", "jeu.", "ven.", "sam."];
const NAMES = { flight: "Vol", deadhead: "Passager", layover: "Escale", ground: "Sol", transport: "Transport", personal: "Perso" };
const ALL_DAY = 23 * 60;

export const hhmm = (min) => `${Math.floor(min / 60)}:${String(min % 60).padStart(2, "0")}`;
const clock = (iso) => iso.slice(11, 16); // les dates arrivent de Rust en UTC

function entry(a) {
  const route = a.from && a.to && a.from !== a.to ? [a.from, a.to] : null;
  const layover = a.kind === "layover";
  const title = layover ? `Escale ${a.from}`.trim() : a.flight || a.text || NAMES[a.kind];
  return {
    kind: a.kind, kindName: NAMES[a.kind], route, title,
    note: layover ? `${hhmm(a.minutes)}, ${a.text}` : a.kind === "deadhead" ? "Passager" : "",
    start: clock(a.start), end: a.end ? clock(a.end) : "",
    credit: a.credit ? hhmm(a.credit) : "",
    holiday: a.holiday && a.credit > 0,
    allDay: a.kind === "personal" && a.minutes >= ALL_DAY
  };
}

export function planDays(activities) {
  const days = [];
  for (const a of activities) {
    const date = a.start.slice(0, 10), item = entry(a), last = days.at(-1);
    if (last?.to === date) { last.items.push(item); continue; }
    // Congés ou repos identiques sur plusieurs jours : une seule ligne.
    const follows = last && Date.parse(date) - Date.parse(last.to) === 864e5;
    if (follows && item.allDay && last.items.length === 1 && last.items[0].allDay && last.items[0].title === item.title) last.to = date;
    else days.push({ from: date, to: date, items: [item] });
  }
  return days.map((d) => ({
    ...d,
    label: d.from === d.to ? `${DAYS[new Date(d.from).getUTCDay()]} ${Number(d.from.slice(8))}` : `${Number(d.from.slice(8))} au ${Number(d.to.slice(8))}`
  }));
}
