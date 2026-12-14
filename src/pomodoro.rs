//! Máquina de estados do Pomodoro. Não sabe nada de UI nem de relógios:
//! quem a usa chama `tick(segundos)` e reage aos eventos devolvidos.

use crate::model::Settings;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Focus,
    ShortBreak,
    LongBreak,
}

impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Phase::Idle => "Pronto",
            Phase::Focus => "Foco",
            Phase::ShortBreak => "Pausa curta",
            Phase::LongBreak => "Pausa longa",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Um bloco de foco terminou (ou foi interrompido) com estes segundos efetivos.
    FocusFinished { secs: u64, task_id: Option<u64>, completed: bool },
    /// Mudou de fase (para tocar som/notificar).
    PhaseChanged(Phase),
}

#[derive(Clone, Debug)]
pub struct Pomodoro {
    pub phase: Phase,
    pub remaining: u64,
    pub paused: bool,
    /// Blocos de foco completos desde o início (para decidir a pausa longa).
    pub cycles: u32,
    pub task_id: Option<u64>,
    /// Segundos de foco já decorridos no bloco atual.
    elapsed_focus: u64,
}

impl Default for Pomodoro {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            remaining: 0,
            paused: false,
            cycles: 0,
            task_id: None,
            elapsed_focus: 0,
        }
    }
}

fn mins(m: u32) -> u64 {
    u64::from(m.max(1)) * 60
}

impl Pomodoro {
    /// O bloqueio só está ativo durante o foco a correr.
    pub fn blocking(&self) -> bool {
        self.phase == Phase::Focus && !self.paused
    }

    pub fn is_running(&self) -> bool {
        self.phase != Phase::Idle
    }

    pub fn start_focus(&mut self, settings: &Settings, task_id: Option<u64>) -> Vec<Event> {
        let mut events = self.stop();
        self.phase = Phase::Focus;
        self.remaining = mins(settings.focus_min);
        self.paused = false;
        self.task_id = task_id;
        self.elapsed_focus = 0;
        events.push(Event::PhaseChanged(Phase::Focus));
        events
    }

    pub fn toggle_pause(&mut self) {
        if self.is_running() {
            self.paused = !self.paused;
        }
    }

    /// Para tudo. Se estava em foco, regista o tempo já feito como bloco interrompido.
    pub fn stop(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        if self.phase == Phase::Focus && self.elapsed_focus > 0 {
            events.push(Event::FocusFinished {
                secs: self.elapsed_focus,
                task_id: self.task_id,
                completed: false,
            });
        }
        let was_running = self.is_running();
        let cycles = self.cycles;
        let task = self.task_id;
        *self = Self { cycles, task_id: task, ..Self::default() };
        if was_running {
            events.push(Event::PhaseChanged(Phase::Idle));
        }
        events
    }

    /// Salta para a fase seguinte (conta como fim natural da fase atual).
    pub fn skip(&mut self, settings: &Settings) -> Vec<Event> {
        if !self.is_running() {
            return Vec::new();
        }
        self.finish_phase(settings)
    }

    pub fn tick(&mut self, secs: u64, settings: &Settings) -> Vec<Event> {
        if !self.is_running() || self.paused {
            return Vec::new();
        }
        let step = secs.min(self.remaining);
        self.remaining -= step;
        if self.phase == Phase::Focus {
            self.elapsed_focus += step;
        }
        if self.remaining == 0 {
            self.finish_phase(settings)
        } else {
            Vec::new()
        }
    }

    fn finish_phase(&mut self, settings: &Settings) -> Vec<Event> {
        let mut events = Vec::new();
        let next = match self.phase {
            Phase::Focus => {
                events.push(Event::FocusFinished {
                    secs: self.elapsed_focus,
                    task_id: self.task_id,
                    completed: true,
                });
                self.cycles += 1;
                let every = settings.cycles_before_long.max(1);
                if self.cycles % every == 0 {
                    Phase::LongBreak
                } else {
                    Phase::ShortBreak
                }
            }
            Phase::ShortBreak | Phase::LongBreak => Phase::Focus,
            Phase::Idle => return events,
        };
        self.phase = next;
        self.paused = false;
        self.elapsed_focus = 0;
        self.remaining = match next {
            Phase::Focus => mins(settings.focus_min),
            Phase::ShortBreak => mins(settings.short_break_min),
            Phase::LongBreak => mins(settings.long_break_min),
            Phase::Idle => 0,
        };
        events.push(Event::PhaseChanged(next));
        events
    }

    pub fn clock(&self) -> String {
        format!("{:02}:{:02}", self.remaining / 60, self.remaining % 60)
    }

    /// Fração já decorrida da fase atual (0.0–1.0), para a barra de progresso.
    pub fn progress(&self, settings: &Settings) -> f32 {
        let total = match self.phase {
            Phase::Idle => return 0.0,
            Phase::Focus => mins(settings.focus_min),
            Phase::ShortBreak => mins(settings.short_break_min),
            Phase::LongBreak => mins(settings.long_break_min),
        };
        1.0 - self.remaining as f32 / total as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        Settings { focus_min: 1, short_break_min: 1, long_break_min: 2, cycles_before_long: 2, ..Default::default() }
    }

    #[test]
    fn focus_then_short_then_long_break() {
        let s = settings();
        let mut p = Pomodoro::default();
        p.start_focus(&s, Some(7));
        assert!(p.blocking());

        let ev = p.tick(60, &s);
        assert!(ev.contains(&Event::FocusFinished { secs: 60, task_id: Some(7), completed: true }));
        assert_eq!(p.phase, Phase::ShortBreak);
        assert!(!p.blocking());

        p.tick(60, &s);
        assert_eq!(p.phase, Phase::Focus);
        p.tick(60, &s);
        assert_eq!(p.phase, Phase::LongBreak, "2.º ciclo leva a pausa longa");
        assert_eq!(p.remaining, 120);
    }

    #[test]
    fn pause_stops_time_and_blocking() {
        let s = settings();
        let mut p = Pomodoro::default();
        p.start_focus(&s, None);
        p.toggle_pause();
        assert!(!p.blocking());
        assert!(p.tick(30, &s).is_empty());
        assert_eq!(p.remaining, 60);
    }

    #[test]
    fn stop_records_partial_focus() {
        let s = settings();
        let mut p = Pomodoro::default();
        p.start_focus(&s, Some(3));
        p.tick(20, &s);
        let ev = p.stop();
        assert!(ev.contains(&Event::FocusFinished { secs: 20, task_id: Some(3), completed: false }));
        assert_eq!(p.phase, Phase::Idle);
    }

    #[test]
    fn clock_format() {
        let s = Settings { focus_min: 25, ..Default::default() };
        let mut p = Pomodoro::default();
        p.start_focus(&s, None);
        assert_eq!(p.clock(), "25:00");
        p.tick(61, &s);
        assert_eq!(p.clock(), "23:59");
    }
}
