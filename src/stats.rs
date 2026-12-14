//! Números para o ecrã de estatísticas.

use chrono::{Datelike, Duration, NaiveDate};

use crate::model::Data;

pub struct Stats {
    pub today_secs: u64,
    pub week_secs: u64,
    /// Últimos 7 dias, do mais antigo para hoje: (dia, segundos).
    pub last7: Vec<(NaiveDate, u64)>,
    pub done_today: usize,
    pub done_week: usize,
    pub open_tasks: usize,
    pub overdue: usize,
    /// Foco por projeto nos últimos 7 dias, do maior para o menor.
    pub by_project: Vec<(String, u64)>,
    /// Dias seguidos (até hoje ou ontem) com pelo menos um bloco de foco.
    pub streak: u32,
}

pub fn compute(data: &Data, today: NaiveDate) -> Stats {
    let week_start = today - Duration::days(6);
    let in_week = |d: NaiveDate| d >= week_start && d <= today;

    let mut last7: Vec<(NaiveDate, u64)> = (0..7).map(|i| (week_start + Duration::days(i), 0)).collect();
    let mut by_project: Vec<(String, u64)> = Vec::new();
    let mut today_secs = 0;
    for s in &data.sessions {
        if s.date == today {
            today_secs += s.secs;
        }
        if in_week(s.date) {
            let idx = (s.date - week_start).num_days() as usize;
            last7[idx].1 += s.secs;
            let name = s.project.clone().unwrap_or_else(|| "Sem projeto".into());
            match by_project.iter_mut().find(|(p, _)| *p == name) {
                Some((_, secs)) => *secs += s.secs,
                None => by_project.push((name, s.secs)),
            }
        }
    }
    by_project.sort_by(|a, b| b.1.cmp(&a.1));

    let done_on = |pred: &dyn Fn(NaiveDate) -> bool| {
        data.tasks
            .iter()
            .filter(|t| t.completed_at.is_some_and(|c| pred(c.date_naive())))
            .count()
    };

    let mut streak = 0;
    let has_focus = |d: NaiveDate| data.sessions.iter().any(|s| s.date == d && s.secs > 0);
    let mut day = if has_focus(today) { today } else { today - Duration::days(1) };
    while has_focus(day) {
        streak += 1;
        day -= Duration::days(1);
    }

    Stats {
        today_secs,
        week_secs: last7.iter().map(|(_, s)| s).sum(),
        last7,
        done_today: done_on(&|d| d == today),
        done_week: done_on(&|d| in_week(d)),
        open_tasks: data.tasks.iter().filter(|t| !t.done).count(),
        overdue: data.tasks.iter().filter(|t| t.is_overdue(today)).count(),
        by_project,
        streak,
    }
}

/// "1 h 05 min" / "25 min" / "0 min".
pub fn fmt_duration(secs: u64) -> String {
    let mins = secs / 60;
    if mins >= 60 {
        format!("{} h {:02} min", mins / 60, mins % 60)
    } else {
        format!("{mins} min")
    }
}

pub fn weekday_short(d: NaiveDate) -> &'static str {
    ["Seg", "Ter", "Qua", "Qui", "Sex", "Sáb", "Dom"][d.weekday().num_days_from_monday() as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn week_and_streak() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let mut data = Data::default();
        data.record_focus(None, 1500, today);
        data.record_focus(None, 600, today - Duration::days(1));
        data.record_focus(None, 300, today - Duration::days(3));
        data.record_focus(None, 999, today - Duration::days(10)); // fora da semana
        let s = compute(&data, today);
        assert_eq!(s.today_secs, 1500);
        assert_eq!(s.week_secs, 2400);
        assert_eq!(s.last7.last().unwrap().1, 1500);
        assert_eq!(s.streak, 2);
        assert_eq!(s.by_project, vec![("Sem projeto".to_string(), 2400)]);
    }

    #[test]
    fn durations() {
        assert_eq!(fmt_duration(0), "0 min");
        assert_eq!(fmt_duration(1500), "25 min");
        assert_eq!(fmt_duration(3900), "1 h 05 min");
    }
}
