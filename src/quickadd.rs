//! Entrada rápida de tarefas numa só linha:
//!
//!   Estudar Rust !a +curso @amanhã
//!
//! - `!a` / `!alta`, `!m` / `!media`, `!b` / `!baixa`  → prioridade (por omissão: média)
//! - `+nome`                                            → projeto (criado se não existir)
//! - `@hoje`, `@amanha`, `@+3` (daqui a 3 dias),
//!   `@2026-12-20`, `@20/12` ou `@20-12`                → prazo
//!
//! O resto das palavras forma o título.

use chrono::{Datelike, Duration, Local, NaiveDate};

use crate::model::{Priority, Task};

#[derive(Debug, PartialEq, Eq)]
pub struct Parsed {
    pub title: String,
    pub priority: Priority,
    pub due: Option<NaiveDate>,
    pub project: Option<String>,
}

pub fn parse(input: &str, today: NaiveDate) -> Option<Parsed> {
    let mut title = Vec::new();
    let mut priority = Priority::Medium;
    let mut due = None;
    let mut project = None;

    for word in input.split_whitespace() {
        let token = if let Some(p) = word.strip_prefix('!') {
            parse_priority(p).map(|p| priority = p)
        } else if let Some(p) = word.strip_prefix('+').filter(|p| !p.is_empty()) {
            project = Some(p.to_string());
            Some(())
        } else if let Some(d) = word.strip_prefix('@') {
            parse_date(d, today).map(|d| due = Some(d))
        } else {
            None
        };
        // Palavras que parecem marcadores mas não são válidos ficam no título.
        if token.is_none() {
            title.push(word);
        }
    }

    let title = title.join(" ");
    if title.is_empty() {
        return None;
    }
    Some(Parsed { title, priority, due, project })
}

impl Parsed {
    pub fn into_task(self) -> Task {
        Task {
            id: 0,
            title: self.title,
            done: false,
            priority: self.priority,
            due: self.due,
            project: self.project,
            created: Local::now(),
            completed_at: None,
            focus_secs: 0,
            column: 0,
            order: 0,
            notes: String::new(),
            subtasks: Vec::new(),
        }
    }
}

fn parse_priority(s: &str) -> Option<Priority> {
    match s.to_lowercase().as_str() {
        "a" | "alta" | "1" => Some(Priority::High),
        "m" | "media" | "média" | "2" => Some(Priority::Medium),
        "b" | "baixa" | "3" => Some(Priority::Low),
        _ => None,
    }
}

pub fn parse_date(s: &str, today: NaiveDate) -> Option<NaiveDate> {
    let lower = s.to_lowercase();
    match lower.as_str() {
        "hoje" => return Some(today),
        "amanha" | "amanhã" => return Some(today + Duration::days(1)),
        _ => {}
    }
    if let Some(n) = lower.strip_prefix('+').and_then(|n| n.parse::<i64>().ok()) {
        return (0..=3650).contains(&n).then(|| today + Duration::days(n));
    }
    if let Ok(d) = NaiveDate::parse_from_str(&lower, "%Y-%m-%d") {
        return Some(d);
    }
    // DD/MM ou DD-MM: este ano, ou o próximo se a data já passou.
    let parts: Vec<&str> = lower.split(['/', '-']).collect();
    if let [d, m] = parts[..] {
        let (d, m) = (d.parse().ok()?, m.parse().ok()?);
        let this_year = NaiveDate::from_ymd_opt(today.year(), m, d)?;
        return Some(if this_year < today {
            NaiveDate::from_ymd_opt(today.year() + 1, m, d)?
        } else {
            this_year
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 14).unwrap()
    }

    #[test]
    fn full_line() {
        let p = parse("Estudar Rust !a +curso @amanhã", today()).unwrap();
        assert_eq!(p.title, "Estudar Rust");
        assert_eq!(p.priority, Priority::High);
        assert_eq!(p.project.as_deref(), Some("curso"));
        assert_eq!(p.due, NaiveDate::from_ymd_opt(2026, 12, 15));
    }

    #[test]
    fn defaults_and_plain_title() {
        let p = parse("  Comprar pão #2  ", today()).unwrap();
        assert_eq!(p.title, "Comprar pão #2", "sem etiquetas: # fica no título");
        assert_eq!(p.priority, Priority::Medium);
        assert_eq!(p.due, None);
        assert_eq!(p.project, None);
    }

    #[test]
    fn dates() {
        let t = today();
        assert_eq!(parse_date("hoje", t), Some(t));
        assert_eq!(parse_date("+3", t), NaiveDate::from_ymd_opt(2026, 12, 17));
        assert_eq!(parse_date("2027-01-05", t), NaiveDate::from_ymd_opt(2027, 1, 5));
        assert_eq!(parse_date("20/12", t), NaiveDate::from_ymd_opt(2026, 12, 20));
        assert_eq!(parse_date("01/02", t), NaiveDate::from_ymd_opt(2027, 2, 1), "já passou: ano seguinte");
        assert_eq!(parse_date("31/02", t), None);
    }

    #[test]
    fn invalid_markers_stay_in_title() {
        let p = parse("Ligar ao João !urgente @talvez", today()).unwrap();
        assert_eq!(p.title, "Ligar ao João !urgente @talvez");
    }

    #[test]
    fn only_markers_is_empty() {
        assert_eq!(parse("!a +x @hoje", today()), None);
    }
}
