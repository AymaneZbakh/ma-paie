//! Jours fériés en ligne : l'agenda public « Jours fériés au Maroc » de Google. Aucune donnée personnelle n'est envoyée.
use crate::sync::Failure;
use chrono::{DateTime, Datelike, Days, NaiveDate};
use reqwest::{redirect::Policy, Client};
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const CALENDAR: &str = "https://calendar.google.com/calendar/ical/fr.ma%23holiday%40group.v.calendar.google.com/public/basic.ics";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OnlineDay {
    pub date: NaiveDate,
    pub name: String,
    pub expected: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Online {
    pub checked_at: i64,
    pub days: Vec<OnlineDay>,
}

impl Online {
    /// Le ministère annonce une fête quelques jours avant : au-delà d'un mois, une date n'est qu'une prévision.
    pub fn announced(&self, date: NaiveDate) -> bool {
        DateTime::from_timestamp_millis(self.checked_at).is_some_and(|t| date <= t.date_naive() + Days::new(30))
    }
}

/// `None` si le texte n'est pas l'agenda attendu.
pub fn parse_ics(text: &str) -> Option<Vec<OnlineDay>> {
    let text = text.replace("\r\n", "\n").replace("\n ", "");
    let days: Vec<OnlineDay> = text.split("BEGIN:VEVENT").skip(1).filter_map(|event| {
        let field = |name: &str| event.lines().find_map(|l| {
            let (key, value) = l.split_once(':')?;
            (key.split(';').next() == Some(name)).then_some(value)
        }).unwrap_or("");
        let (name, about) = (field("SUMMARY").replace("\\,", ","), field("DESCRIPTION"));
        if !about.starts_with("Jour férié") { return None } // Ramadan, changements d'heure…
        let expected = name.contains("confirmer") || about.contains("provisoire");
        Some(OnlineDay { date: NaiveDate::parse_from_str(field("DTSTART"), "%Y%m%d").ok()?, name: name.replace(" (à confirmer)", ""), expected })
    }).filter(|d| d.date.year() >= crate::holidays::FIRST_YEAR).collect();
    (days.len() >= 15).then_some(days)
}

pub async fn fetch(url: &str) -> Result<Online, Failure> {
    let client = Client::builder().timeout(Duration::from_secs(15)).redirect(Policy::none()).build()?;
    let res = client.get(url).send().await?;
    if !res.status().is_success() {
        return Err(Failure { reason: "unavailable", detail: None });
    }
    let days = parse_ics(&res.text().await?).ok_or(Failure { reason: "bad-data", detail: None })?;
    Ok(Online { checked_at: crate::library::now_ms(), days })
}

#[cfg(test)]
mod tests {
    /// Réel, donc à lancer à la main : `cargo test agenda_reel -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn agenda_reel() {
        let o = super::fetch(super::CALENDAR).await.map_err(|e| e.reason).unwrap();
        assert!(o.days.iter().any(|d| d.date.to_string() == "2026-03-20" && !d.expected));
    }
}
