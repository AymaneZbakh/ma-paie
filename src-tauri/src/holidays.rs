//! Jours fériés marocains : dates vérifiées livrées avec l'app, complétées par l'agenda en ligne (`online.rs`)
//! et par les corrections de la personne, qui passent avant tout.
use crate::online::Online;
use chrono::{DateTime, Datelike, Days, NaiveDate, Utc};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};

/// (mois, jour, première année, nom)
const NATIONAL: &[(u32, u32, i32, &str)] = &[
    (1, 1, 0, "Nouvel An"),
    (1, 11, 0, "Manifeste de l'Indépendance"),
    (1, 14, 2024, "Nouvel An Amazigh"),
    (5, 1, 0, "Fête du Travail"),
    (7, 30, 0, "Fête du Trône"),
    (8, 14, 0, "Oued Eddahab"),
    (8, 20, 0, "Révolution du roi et du peuple"),
    (8, 21, 0, "Fête de la Jeunesse"),
    (10, 31, 2026, "Aïd Al Wahda"), // instituée le 4 novembre 2025
    (11, 6, 0, "Marche Verte"),
    (11, 18, 0, "Fête de l'Indépendance"),
];

pub struct Feast {
    id: &'static str,
    name: &'static str,
    days: u64,
    /// Mots qui la désignent dans l'agenda en ligne, en minuscules.
    words: &'static [&'static str],
}
const FEASTS: [Feast; 4] = [
    Feast { id: "fitr", name: "Aïd Al Fitr", days: 2, words: &["fitr"] },
    Feast { id: "adha", name: "Aïd Al Adha", days: 2, words: &["adha"] },
    Feast { id: "moharram", name: "1er Moharram", days: 1, words: &["hégire", "moharram", "muharram"] },
    Feast { id: "mawlid", name: "Aïd Al Mawlid", days: 2, words: &["mawlid"] },
];

/// (année, premiers jours dans l'ordre de `FEASTS`, dates seulement prévues)
const VERIFIED: &[(i32, [&str; 4], bool)] = &[
    (2025, ["2025-03-31", "2025-06-07", "2025-06-27", "2025-09-05"], false),
    (2026, ["2026-03-20", "2026-05-27", "2026-06-17", "2026-08-25"], false),
    (2027, ["2027-03-10", "2027-05-17", "2027-06-06", "2027-08-15"], true),
    (2028, ["2028-02-27", "2028-05-05", "2028-05-25", "2028-08-03"], true),
];
pub const FIRST_YEAR: i32 = 2025;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Sure,
    Expected,
    /// Saisie par la personne.
    Own,
}

#[derive(Clone, Debug, Serialize)]
pub struct Day {
    pub year: i32,
    pub date: String,
    pub name: String,
    /// Clé de correction ; absente pour les fêtes à date fixe.
    pub key: Option<String>,
    pub state: State,
}

/// Une différence entre les jours comptés par l'app et ceux de l'agenda en ligne.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Difference {
    pub year: i32,
    pub date: String,
    pub name: String,
    /// Compté par l'app et absent de l'agenda, ou l'inverse.
    pub counted: bool,
}

fn parse(date: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()
}

/// Premier jour de chaque fête, par année. L'agenda en ligne ne touche jamais une date vérifiée ; une date prévue
/// ne bouge que de quelques jours, et une nouvelle année doit suivre le calendrier lunaire (354 jours).
fn first_days(online: Option<&Online>) -> BTreeMap<(i32, usize), (NaiveDate, bool)> {
    let mut map = BTreeMap::new();
    for (year, dates, expected) in VERIFIED {
        for (n, d) in dates.iter().enumerate() {
            map.insert((*year, n), (parse(d).expect("date vérifiée"), *expected));
        }
    }
    let Some(online) = online else { return map };
    let last = online.days.iter().map(|d| d.date.year()).max().unwrap_or(0);
    for year in FIRST_YEAR..=last {
        for (n, feast) in FEASTS.iter().enumerate() {
            let Some(found) = online.days.iter().filter(|d| d.date.year() == year && feast.words.iter().any(|w| d.name.to_lowercase().contains(w))).min_by_key(|d| d.date) else { continue };
            let close = |to: NaiveDate, days: i64| (found.date - to).num_days().abs() <= days;
            let fits = match map.get(&(year, n)) {
                Some((_, false)) => false,
                Some((date, true)) => close(*date, 3),
                None => map.get(&(year - 1, n)).is_some_and(|(before, _)| close(*before + Days::new(354), 4)),
            };
            if fits {
                map.insert((year, n), (found.date, found.expected || !online.announced(found.date)));
            }
        }
    }
    map
}

/// `overrides` : clé -> date corrigée. Pour les années livrées avec l'app, la clé est la date d'origine.
fn religious(overrides: &BTreeMap<String, String>, online: Option<&Online>) -> Vec<Day> {
    let shipped = first_days(None);
    let mut list = vec![];
    for ((year, n), (first, expected)) in first_days(online) {
        let feast = &FEASTS[n];
        for i in 0..feast.days {
            let key = shipped.get(&(year, n)).map_or_else(|| format!("{year}-{}-{}", feast.id, i + 1), |(d, _)| (*d + Days::new(i)).to_string());
            let own = overrides.get(&key).filter(|d| parse(d).is_some());
            list.push(Day {
                year,
                date: own.cloned().unwrap_or_else(|| (first + Days::new(i)).to_string()),
                name: if feast.days > 1 { format!("{}, jour {}", feast.name, i + 1) } else { feast.name.into() },
                state: if own.is_some() { State::Own } else if expected { State::Expected } else { State::Sure },
                key: Some(key),
            });
        }
    }
    list
}

fn national(year: i32) -> impl Iterator<Item = Day> {
    NATIONAL.iter().filter(move |n| year >= n.2).map(move |(m, d, _, name)| Day {
        year, date: format!("{year}-{m:02}-{d:02}"), name: (*name).into(), key: None, state: State::Sure,
    })
}

/// Tous les jours fériés des années demandées, dans l'ordre.
pub fn calendar(overrides: &BTreeMap<String, String>, online: Option<&Online>, last_year: i32) -> Vec<Day> {
    let mut list: Vec<Day> = (FIRST_YEAR..=last_year).flat_map(national).collect();
    list.extend(religious(overrides, online).into_iter().filter(|d| d.year <= last_year));
    list.sort_by(|a, b| (a.year, &a.date).cmp(&(b.year, &b.date)));
    list
}

pub fn differences(days: &[Day], online: &Online) -> Vec<Difference> {
    let ours: HashSet<&str> = days.iter().map(|d| d.date.as_str()).collect();
    let theirs: HashSet<String> = online.days.iter().map(|d| d.date.to_string()).collect();
    // Une année que l'agenda ne couvre pas (ou plus) ne se compare pas.
    let covered = |year: i32| days.iter().any(|d| d.year == year) && online.days.iter().filter(|d| d.date.year() == year).count() >= 10;
    let mut list: Vec<Difference> = days.iter().filter(|d| covered(d.year) && !theirs.contains(&d.date))
        .map(|d| Difference { year: d.year, date: d.date.clone(), name: d.name.clone(), counted: true }).collect();
    list.extend(online.days.iter().filter(|d| covered(d.date.year()) && !ours.contains(d.date.to_string().as_str()))
        .map(|d| Difference { year: d.date.year(), date: d.date.to_string(), name: d.name.clone(), counted: false }));
    list.sort_by(|a, b| a.date.cmp(&b.date));
    list
}

pub struct Holidays(HashSet<NaiveDate>);

impl Holidays {
    pub fn new(overrides: &BTreeMap<String, String>) -> Self {
        Self::with(overrides, None)
    }
    pub fn with(overrides: &BTreeMap<String, String>, online: Option<&Online>) -> Self {
        Self(religious(overrides, online).iter().filter_map(|h| parse(&h.date)).collect())
    }
    pub fn on_day(&self, day: NaiveDate) -> bool {
        NATIONAL.iter().any(|&(m, d, since, _)| (m, d) == (day.month(), day.day()) && day.year() >= since) || self.0.contains(&day)
    }
    /// Les heures de vol se comptent en UTC.
    pub fn at(&self, t: DateTime<Utc>) -> bool {
        self.on_day(t.date_naive())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Listes complètes par année, vérifiées le 28 décembre 2026 (2027 : dates religieuses prévues).
    #[test]
    fn jours_feries_de_chaque_annee() {
        let h = Holidays::new(&BTreeMap::new());
        let list = |year| NaiveDate::from_ymd_opt(year, 1, 1).unwrap().iter_days().take_while(|d| d.year() == year)
            .filter(|d| h.on_day(*d)).map(|d| d.format("%m-%d").to_string()).collect::<Vec<_>>().join(" ");
        assert_eq!(list(2025), "01-01 01-11 01-14 03-31 04-01 05-01 06-07 06-08 06-27 07-30 08-14 08-20 08-21 09-05 09-06 11-06 11-18");
        assert_eq!(list(2026), "01-01 01-11 01-14 03-20 03-21 05-01 05-27 05-28 06-17 07-30 08-14 08-20 08-21 08-25 08-26 10-31 11-06 11-18");
        assert_eq!(list(2027), "01-01 01-11 01-14 03-10 03-11 05-01 05-17 05-18 06-06 07-30 08-14 08-15 08-16 08-20 08-21 10-31 11-06 11-18");
    }

    const REAL: &str = include_str!("../../tests/fixtures/feries.ics"); // agenda reçu le 28 décembre 2026
    fn online(text: &str, day: &str) -> Online {
        Online { checked_at: parse(day).unwrap().and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp_millis(), days: crate::online::parse_ics(text).unwrap() }
    }
    fn dates(list: &[Day], year: i32, name: &str) -> Vec<(String, State)> {
        list.iter().filter(|d| d.year == year && d.name.starts_with(name)).map(|d| (d.date.clone(), d.state)).collect()
    }

    #[test]
    fn agenda_en_ligne() {
        let none = BTreeMap::new();
        let o = online(REAL, "2026-12-28");
        let list = calendar(&none, Some(&o), 2029);
        // Rien ne bouge jusqu'en 2028 ; 2029 s'ajoute.
        let old = calendar(&none, None, 2028);
        assert!(old.iter().all(|a| list.iter().any(|b| (&a.date, &a.name, a.state) == (&b.date, &b.name, b.state))));
        assert_eq!(dates(&list, 2029, "Aïd Al Fitr"), [("2029-02-15".into(), State::Expected), ("2029-02-16".into(), State::Expected)]);
        assert_eq!(list.iter().filter(|d| d.year == 2029).count(), 18);
        assert!(Holidays::with(&none, Some(&o)).on_day(parse("2029-04-24").unwrap()));
        // Les différences se voient, sans entrer dans le calcul.
        let diff: Vec<_> = differences(&list, &o).into_iter().map(|d| (d.date, d.counted)).collect();
        assert_eq!(diff, [("2025-06-09", false), ("2026-03-23", false), ("2026-05-29", false), ("2026-08-26", true)].map(|(d, c)| (d.to_string(), c)));
        assert!(!Holidays::with(&none, Some(&o)).on_day(parse("2026-03-23").unwrap()));
        let partial = Online { days: o.days.iter().filter(|d| d.date.year() > 2025).cloned().collect(), ..o.clone() };
        assert!(differences(&list, &partial).iter().all(|d| d.year > 2025));
    }

    #[test]
    fn annonce_officielle_erreur_en_ligne_et_correction() {
        let none = BTreeMap::new();
        let fitr = |text: &str, day: &str, own: &BTreeMap<String, String>| dates(&calendar(own, Some(&online(text, day)), 2027), 2027, "Aïd Al Fitr");
        let announced = REAL.replace("20270310", "20270309").replace("20270311", "20270310").replace(" (à confirmer)", "").replace("La date est provisoire et peut changer.", "");
        assert_eq!(fitr(&announced, "2027-03-08", &none), [("2027-03-09".into(), State::Sure), ("2027-03-10".into(), State::Sure)]);
        // Trop tôt pour être une annonce : la date reste prévue.
        assert_eq!(fitr(&announced, "2026-12-28", &none)[0].1, State::Expected);
        // Date aberrante : ignorée. Date vérifiée : jamais modifiée.
        assert_eq!(fitr(&REAL.replace("20270310", "20270201"), "2027-03-08", &none)[0].0, "2027-03-10");
        let moved = online(&REAL.replace("20260320", "20260319"), "2026-12-28");
        assert_eq!(dates(&calendar(&none, Some(&moved), 2027), 2026, "Aïd Al Fitr")[0].0, "2026-03-20");
        // La correction de la personne passe avant.
        let own = BTreeMap::from([("2027-03-10".to_string(), "2027-03-11".to_string())]);
        assert!(fitr(&announced, "2027-03-08", &own).contains(&("2027-03-11".into(), State::Own)));
        // Réponse sans jours fériés : refusée.
        assert!(crate::online::parse_ics("<html>").is_none());
    }
}
