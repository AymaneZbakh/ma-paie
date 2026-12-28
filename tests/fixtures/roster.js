// Rosters fictifs, au format du portail.
const DAY = 864e5;
const iso = (t) => new Date(t).toISOString();
const crew = [
  { crewId: 4242, surname: "TESTEUR", givenNames: "SAMIA", position: "OPL", base: "CMN" },
  { crewId: 9999, surname: "COLLEGUE", givenNames: "SECRET", position: "CDB", base: "CMN" }
];
const leaf = (type, from, to, start, min, extra = {}) => ({
  type, fingerprint: `${from}${to}${start}`, startStation: from, endStation: to,
  startTime: iso(start), endTime: iso(start + min * 6e4), duration: min, ...extra
});
const leg = (from, to, start, min, n, role = "FO", position = "OPL") =>
  leaf("flight-leg", from, to, start, min, {
    flightNumber: n, carrier: "AT", aircraftType: "73H", tail: "CNROA", role: { id: role },
    assignedCrew: crew.map((c, i) => (i ? c : { ...c, position }))
  });

/** Un mois complet ; `lc` = long-courrier, `position` = OPL ou CDB. */
export function makeRoster(year, month, { lc = false, position = "OPL" } = {}) {
  const d = (day, h = 0, m = 0) => Date.UTC(year, month - 1, day, h, m);
  const far = lc ? "JFK" : "CDG";
  const fl = (min) => (lc ? min * 2.4 : min);
  const trip = (activities) => ({ type: "trip", fleetType: lc ? "B787" : "B737", activities });
  return {
    entity: {
      crewId: 4242,
      activities: [
        trip([
          leaf("briefing", "CMN", "CMN", d(1, 7), 60),
          leg("CMN", far, d(1, 8), fl(185), 760, "FO", position),
          leaf("layover", far, far, d(1, 18), 26 * 60),
          leg(far, "CMN", d(2, 21), fl(190), 761, "FO", position),
          leaf("debriefing", "CMN", "CMN", d(3, 6), 30)
        ]),
        leaf("personal-activity", "CMN", "CMN", d(4), 1439, { activityCode: { id: "OFF", description: "JOUR OFF" } }),
        trip([
          leg("CMN", "BRU", d(6, 9), 205, 832, "FO", position),
          leg("BRU", "CMN", d(6, 13), 210, 833, "FO", position),
          leg("CMN", "RAK", d(6, 18), 50, 401, "DH", position)
        ]),
        trip([leaf("ground-transport", "CMN", "RBA", d(8, 6), 90, { activityCode: { id: "TAXI", description: "TRANSPORT" } }),
          leaf("ground-task", "CMN", "CMN", d(8, 9), 240, { activityCode: { id: "RV1", description: "RESERVE" } })]),
        trip([leg("CMN", "ZZZ", d(11, 22), 240, 555, "FO", position), leg("ZZZ", "CMN", d(12, 4), 245, 556, "FO", position)]),
        trip([leaf("ground-task", "CMN", "CMN", d(14, 8), 300, { activityCode: { id: "SIM", description: "SIMULATEUR" } })]),
        leaf("personal-activity", "CMN", "CMN", d(15, 8), 300, { activityCode: { id: "CRM", description: "COURS" } }),
        ...[0, 1, 2].map((i) => leaf("personal-activity", "CMN", "CMN", d(17 + i), 1440, { activityCode: { id: "CA", description: "CONGE ANNUEL" } })),
        trip([20, 22, 24, 26].flatMap((day) => [
          leg("CMN", far, d(day, 8), fl(185), 762, "FO", position), leaf("layover", far, far, d(day, 17), 600), leg(far, "CMN", d(day + 1, 7), fl(190), 763, "FO", position)
        ])),
        trip([leg("CMN", "ALG", d(28, 23, 10), 125, 560, "FO", position)])
      ]
    }
  };
}
export const DAY_MS = DAY;
