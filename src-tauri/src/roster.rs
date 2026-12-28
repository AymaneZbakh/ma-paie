//! Lecture du roster du portail et règles de crédit d'heures de chaque activité.
//! Les règles sont celles de la page d'origine ; tests/golden.rs compare les résultats aux siens.
use crate::holidays::Holidays;
use crate::routes::ROUTES;
use chrono::{DateTime, Datelike, Duration, NaiveDateTime, NaiveTime, TimeZone, Utc};
use chrono_tz::Africa::Casablanca;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub type Time = DateTime<Utc>;

/// Ce qui est gardé d'une activité du portail. Les noms des collègues n'y figurent jamais.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Leaf {
    pub kind: String,
    pub from: String,
    pub to: String,
    pub start: Time,
    pub end: Option<Time>,
    pub minutes: i64,
    pub code: String,
    pub label: String,
    pub flight: String,
    pub deadhead: bool,
    /// Poste du pilote sur ce vol, et flotte du voyage : servent à deviner OPL/CDB et moyen/long-courrier.
    pub rank: Option<String>,
    pub fleet: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Raw {
    pub crew_id: String,
    pub leaves: Vec<Leaf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Flight,
    Deadhead,
    Layover,
    Ground,
    Transport,
    Personal,
}

#[derive(Clone, Debug, Serialize)]
pub struct Activity {
    pub kind: Kind,
    pub from: String,
    pub to: String,
    pub start: Time,
    pub end: Option<Time>,
    pub minutes: i64,
    pub flight: String,
    pub text: String,
    /// Minutes de block créditées.
    pub credit: i64,
    pub holiday: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Parsed {
    pub rank: Option<String>,
    pub fleet: Option<String>,
    pub activities: Vec<Activity>,
}

impl Parsed {
    pub fn long_haul(&self) -> bool {
        is_long_haul(self.fleet.as_deref())
    }
}

pub fn is_long_haul(fleet: Option<&str>) -> bool {
    let f = fleet.unwrap_or("").to_uppercase();
    f.contains("B787") || f.contains("B767")
}

/* ---------- Lecture du JSON ---------- */

fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

pub fn parse_time(v: &Value) -> Option<Time> {
    let s = v.as_str()?.trim();
    if let Ok(t) = DateTime::parse_from_rfc3339(s) {
        return Some(t.with_timezone(&Utc));
    }
    for f in ["%Y-%m-%dT%H:%M%#z", "%Y-%m-%dT%H:%M:%S%.f%#z"] {
        if let Ok(t) = DateTime::parse_from_str(&s.replace('Z', "+00:00"), f) {
            return Some(t.with_timezone(&Utc));
        }
    }
    // Sans fuseau : heure marocaine, comme le ferait un navigateur sur un PC au Maroc.
    ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M"].iter()
        .find_map(|f| NaiveDateTime::parse_from_str(s, f).ok())
        .and_then(|t| Casablanca.from_local_datetime(&t).earliest())
        .map(|t| t.with_timezone(&Utc))
}

fn leaf(v: &Value, crew_id: &str, fleet: Option<&str>) -> Option<Leaf> {
    let start = parse_time(&v["startTime"])?;
    let end = parse_time(&v["endTime"]);
    let own = v["assignedCrew"].as_array().and_then(|l| l.iter().find(|c| text(&c["crewId"]) == crew_id));
    Some(Leaf {
        kind: text(&v["type"]),
        from: text(&v["startStation"]),
        to: text(&v["endStation"]),
        start,
        end,
        minutes: v["duration"].as_f64().map_or(0, |d| d.floor() as i64),
        code: text(&v["activityCode"]["id"]),
        label: text(&v["activityCode"]["description"]),
        flight: [text(&v["carrier"]), text(&v["flightNumber"])].join(" ").trim().to_string(),
        deadhead: v["role"]["id"] == "DH",
        rank: own.map(|c| text(&c["position"])),
        fleet: own.and(fleet).map(String::from),
    })
}

/// `None` si ce n'est pas un roster.
pub fn read_portal(json: &Value) -> Option<Raw> {
    let entity = json.get("entity")?;
    let list = entity.get("activities")?.as_array()?;
    let crew_id = text(&entity["crewId"]);
    let mut leaves = Vec::new();
    for a in list {
        if a["type"] == "trip" {
            let fleet = a["fleetType"].as_str();
            leaves.extend(a["activities"].as_array().into_iter().flatten().filter_map(|d| leaf(d, &crew_id, fleet)));
        } else if a["type"] == "personal-activity" {
            leaves.extend(leaf(a, &crew_id, None));
        }
    }
    Some(Raw { crew_id, leaves })
}

/* ---------- Règles de crédit ---------- */

pub fn minutes_of(hhmm: &str) -> i64 {
    hhmm.split_once(':').and_then(|(h, m)| Some(h.parse::<i64>().ok()? * 60 + m.parse::<i64>().ok()?)).unwrap_or(0)
}

const LEAVE: [&str; 3] = ["CA", "CE", "CRE"];
pub fn is_leave_code(code: &str) -> bool {
    LEAVE.contains(&code)
}
pub fn is_course(code: &str) -> bool {
    code.starts_with("CR") && !is_leave_code(code)
}

/// Part de la durée située un jour férié (UTC), à la minute.
fn holiday_share(start: Time, end: Time, h: &Holidays) -> f64 {
    let total = (end - start).num_milliseconds();
    if total <= 0 || !(h.at(start) || h.at(end)) {
        return 0.0;
    }
    let mut t = start;
    let mut on = 0i64;
    while t < end {
        if h.at(t) {
            on += 60_000;
        }
        t += Duration::minutes(1);
    }
    on as f64 / total as f64
}

/// Block forfaitaire d'un vol : table des lignes selon la saison, sinon durée prévue ; double un jour férié.
pub fn flight_credit(from: &str, to: &str, start: Time, end: Option<Time>, minutes: i64, long_haul: bool, h: &Holidays) -> i64 {
    if from.is_empty() || to.is_empty() || minutes == 0 {
        return minutes;
    }
    let summer = (5..=10).contains(&start.month());
    let block = ROUTES.iter().find(|r| r[0] == from && r[1] == to)
        .and_then(|r| {
            let (lc, mc) = if summer { (r[2], r[3]) } else { (r[4], r[5]) };
            let pick = if long_haul && !lc.is_empty() { lc } else { mc };
            (!pick.is_empty()).then(|| minutes_of(pick))
        })
        .unwrap_or(minutes);
    let share = holiday_share(start, end.unwrap_or(start), h);
    if share > 0.0 {
        let round = |x: f64| (x + 0.5).floor() as i64;
        round(block as f64 * (1.0 - share)) + round(block as f64 * share * 2.0)
    } else {
        block
    }
}

/// Mise en place (passager) : moitié du block, ou block entier un jour férié.
pub fn deadhead_credit(block: i64, start: Time, h: &Holidays) -> i64 {
    if h.at(start) { block } else { block / 2 }
}

fn describe(l: &Leaf) -> String {
    [l.code.as_str(), l.label.as_str()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" - ")
}

fn activity(l: &Leaf, long_haul: bool, h: &Holidays) -> Option<Activity> {
    let holiday = h.at(l.start);
    let block = || flight_credit(&l.from, &l.to, l.start, l.end, l.minutes, long_haul, h);
    let (kind, credit, text) = match l.kind.as_str() {
        "layover" => (Kind::Layover, 0, format!("{} repas inclus", l.end.map_or(0, |e| meals(l.start, e)))),
        "ground-task" => {
            let hours = match (l.code.starts_with("RV"), holiday) { (true, true) => 6, (true, false) | (false, true) => 3, _ => 2 };
            (Kind::Ground, hours * 60, describe(l))
        }
        "flight-leg" if l.deadhead => (Kind::Deadhead, deadhead_credit(block(), l.start, h), String::new()),
        "flight-leg" => (Kind::Flight, block(), String::new()),
        "ground-transport" => {
            let credit = if l.from == "RBA" || l.to == "RBA" { if holiday { 30 } else { 15 } } else { deadhead_credit(block(), l.start, h) };
            (Kind::Transport, credit, describe(l))
        }
        "personal-activity" => {
            let credit = if is_course(&l.code) { if l.minutes > 250 { 240 } else { 120 } } else { 0 };
            let mut text = describe(l);
            if is_leave_code(&l.code) && !l.label.to_uppercase().contains("CONGE") {
                text.push_str(" - CONGE");
            }
            (Kind::Personal, credit, text)
        }
        _ => return None,
    };
    Some(Activity {
        kind, credit, text, holiday,
        from: l.from.clone(), to: l.to.clone(), start: l.start, end: l.end, minutes: l.minutes, flight: l.flight.clone(),
    })
}

pub fn parse_portal(raw: &Raw, h: &Holidays) -> Parsed {
    let last = raw.leaves.iter().rev().find(|l| l.rank.is_some());
    let (rank, fleet) = last.map_or((None, None), |l| (l.rank.clone(), l.fleet.clone()));
    let long_haul = is_long_haul(fleet.as_deref());
    Parsed { activities: raw.leaves.iter().filter_map(|l| activity(l, long_haul, h)).collect(), rank, fleet }
}

/* ---------- Compteurs du mois ---------- */

/// Repas pris en escale : midi (12 h à 15 h) et soir (19 h à 22 h), en UTC.
pub fn meals(start: Time, end: Time) -> i64 {
    let at = |day: chrono::NaiveDate, h| Utc.from_utc_datetime(&day.and_time(NaiveTime::from_hms_opt(h, 0, 0).unwrap()));
    let mut day = start.date_naive();
    let mut n = 0;
    while day <= end.date_naive() {
        n += i64::from(start <= at(day, 12) && end >= at(day, 15));
        n += i64::from(start <= at(day, 19) && end >= at(day, 22));
        day += Duration::days(1);
    }
    n
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub block_min: i64,
    pub repas: i64,
    pub jf: i64,
    pub conge: i64,
}

pub fn summarize(activities: &[Activity], h: &Holidays) -> Summary {
    let mut worked = std::collections::HashSet::new();
    let mut s = Summary::default();
    for a in activities {
        s.block_min += a.credit;
        if a.kind == Kind::Layover {
            s.repas += a.end.map_or(0, |e| meals(a.start, e));
        }
        if a.text.contains("CONGE") && !a.text.contains("CM") {
            s.conge += (a.minutes as f64 / 1440.0).ceil() as i64;
        }
        if let (true, Some(end)) = (a.kind != Kind::Personal, a.end) {
            // Jours fériés travaillés : comptés en jours marocains.
            let (mut day, last) = (a.start.with_timezone(&Casablanca).date_naive(), end.with_timezone(&Casablanca).date_naive());
            while day <= last {
                if h.on_day(day) {
                    worked.insert(day);
                }
                day += Duration::days(1);
            }
        }
    }
    s.jf = worked.len() as i64;
    s
}
