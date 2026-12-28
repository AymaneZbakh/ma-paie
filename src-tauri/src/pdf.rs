//! Reconstruit un roster à partir des mots d'un PDF Jeppesen et de leur position sur la page.
use crate::holidays::Holidays;
use crate::roster::{deadhead_credit, flight_credit, is_course, is_leave_code, is_long_haul, meals, Activity, Kind, Parsed, Time};
use chrono::{Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Word {
    pub word: String,
    pub x: f64,
    pub y: f64,
}

const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];

fn is_flight(code: &str) -> bool {
    (3..=4).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_digit())
}

/// « 05 Mon » -> 5
fn day_of(word: &str) -> Option<u32> {
    let (d, w) = word.split_once(char::is_whitespace)?;
    (d.len() == 2 && ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].contains(&w.trim_start())).then(|| d.parse().ok())?
}

/// « Period: December 2026 » -> (2026, 12)
fn period(text: &str) -> Option<(i32, i32)> {
    let mut words = text.split_once(':').map_or(text, |(_, r)| r).split_whitespace();
    let name = words.next()?.to_lowercase();
    let month = MONTHS.iter().position(|m| *m == name || (name.len() == 3 && m.starts_with(&name)))?;
    let year = words.next()?.chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok()?;
    Some((year, month as i32 + 1))
}

fn moment((year, month): (i32, i32), shift: i32, day: u32, clock: &str) -> Option<Time> {
    let m = month - 1 + shift;
    let date = NaiveDate::from_ymd_opt(year + m.div_euclid(12), m.rem_euclid(12) as u32 + 1, day)?;
    let time = NaiveTime::parse_from_str(clock, "%H:%M").unwrap_or(NaiveTime::MIN);
    Some(Utc.from_utc_datetime(&date.and_time(time)))
}

struct Row {
    code: String,
    position: String,
    from: String,
    to: String,
    start: Time,
    end: Time,
    layover: bool,
}

fn rows(words: &[Word]) -> Option<Vec<Row>> {
    let col = |name: &str| words.iter().find(|w| w.word == name);
    let head = col("Activity")?;
    let x = |name: &str| col(name).map(|w| w.x);
    let (pos, act, from, to) = (x("Pos")?, head.x, x("From")?, x("To")?);
    let (start, end, ac, lay) = (x("Start")?, x("End")?, x("A/C")?, x("Layover")?);
    let py = words.iter().find(|w| w.word.contains("Period"))?.y;
    let period = period(&words.iter().filter(|w| w.y == py).map(|w| w.word.as_str()).collect::<String>())?;

    let first = words.iter().find_map(|w| day_of(&w.word));
    // Le PDF peut commencer par les derniers jours du mois précédent.
    let mut shift = if first.is_some_and(|d| d > 20) { -1 } else { 0 };
    let mut day = 0;
    let mut out = Vec::new();
    for w in words {
        if let Some(d) = day_of(&w.word) {
            if day > 0 && d < day {
                shift += 1;
            }
            day = d;
        }
        if !(w.x > act - 1.0 && w.x < from - 1.0 && w.y < head.y - 5.0) || w.word.trim().is_empty() {
            continue;
        }
        let cell = |lo: f64, hi: f64| {
            words.iter().find(|p| (p.y - w.y).abs() < 2.0 && p.x > pos - 5.0 && p.x > lo && p.x < hi && !p.word.trim().is_empty())
                .map(|p| p.word.trim().to_string()).unwrap_or_default()
        };
        let clock = |t: String, default: &str| if t.is_empty() { default.to_string() } else { t };
        let begins = moment(period, shift, day, &clock(cell(start - 5.0, end - 5.0), "00:00"));
        let ends = moment(period, shift, day, &clock(cell(end - 5.0, ac - 5.0), "23:59"));
        let (Some(begins), Some(mut ends)) = (begins, ends) else { continue };
        if ends < begins {
            ends += Duration::days(1); // arrivée après minuit
        }
        out.push(Row {
            code: w.word.trim().to_string(),
            position: cell(pos - 2.0, act - 5.0),
            from: cell(from - 5.0, to - 5.0),
            to: cell(to - 5.0, start - 5.0),
            start: begins,
            end: ends,
            layover: !cell(lay - 5.0, f64::MAX).is_empty(),
        });
    }
    Some(out)
}

/// `None` si la page n'a pas la forme d'un roster Jeppesen.
pub fn parse_pdf(words: &[Word], h: &Holidays) -> Option<Parsed> {
    let label = |name: &str| {
        let l = words.iter().find(|w| w.word.contains(name))?;
        words.iter().find(|w| (w.y - l.y).abs() < 2.0 && w.x > l.x && !w.word.trim().is_empty()).map(|w| w.word.trim().to_string())
    };
    let (rank, fleet) = (label("Rank:"), label("Qualifications:"));
    let long_haul = is_long_haul(fleet.as_deref());
    let rows = rows(words)?;
    let mut activities = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        let holiday = h.at(r.start);
        let minutes = (r.end - r.start).num_minutes();
        let new = |kind, from: &str, to: &str, minutes, credit, text: String| Activity {
            kind, from: from.into(), to: to.into(), start: r.start, end: Some(r.end), minutes, credit, text, holiday, flight: String::new(),
        };
        if is_leave_code(&r.code) {
            activities.push(new(Kind::Personal, "CMN", "CMN", 1440, 0, format!("{} - CONGE", r.code)));
        } else if is_flight(&r.code) {
            let block = flight_credit(&r.from, &r.to, r.start, Some(r.end), minutes, long_haul, h);
            let (kind, credit) = if r.position == "DH" { (Kind::Deadhead, deadhead_credit(block, r.start, h)) } else { (Kind::Flight, block) };
            activities.push(Activity { flight: format!("AT {}", r.code), ..new(kind, &r.from, &r.to, minutes, credit, String::new()) });
            if let (true, false, Some(next)) = (r.layover, r.to.is_empty(), rows.get(i + 1).filter(|n| is_flight(&n.code))) {
                let (start, end) = (r.end + Duration::minutes(30), next.start - Duration::minutes(60));
                activities.push(Activity {
                    kind: Kind::Layover, from: r.to.clone(), to: r.to.clone(), start, end: Some(end), minutes: (end - start).num_minutes(),
                    flight: String::new(), text: format!("{} repas inclus", meals(start, end)), credit: 0, holiday: false,
                });
            }
        } else {
            let (hours, name) = match r.code.as_str() {
                c if c.starts_with("RV") => (if holiday { 6 } else { 3 }, " - RESERVE"),
                c if is_course(c) => (2, " - FORMATION"),
                c if c.starts_with("FC") => (if holiday { 4 } else { 2 }, " - SIMULATEUR"),
                _ => (0, ""),
            };
            let or = |s: &str, other: &str| if s.is_empty() { other.to_string() } else { s.to_string() };
            let from = or(&r.from, "CMN");
            activities.push(new(Kind::Ground, &from, &or(&r.to, &from), minutes, hours * 60, format!("{}{name}", r.code)));
        }
    }
    Some(Parsed { rank, fleet, activities })
}
