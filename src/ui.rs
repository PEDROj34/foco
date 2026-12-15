//! Janela principal do Foco (GPUI + gpui-kit).

mod board;
mod calendar;
mod projects;

use std::time::{Duration, Instant};

use chrono::{Datelike, Local, NaiveDate};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use gpui_kit::component::button::*;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, Sizable};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClickEvent, Context, Entity, FontWeight, Hsla, SharedString, Subscription, Task,
    Window, div, px, relative,
};

use crate::blocker::{self, AppBlocker};
use crate::model::Data;
use crate::pomodoro::{Event, Phase, Pomodoro};
use crate::{quickadd, stats, store};

#[derive(Clone, PartialEq)]
enum View {
    /// Grelha de projetos (ativos, ideias, concluídos).
    Projects,
    /// Kanban de um projeto (`None` = tarefas sem projeto).
    Board(Option<u64>),
    Calendar,
    Stats,
    Settings,
}

pub struct FocoApp {
    data: Data,
    pomo: Pomodoro,
    view: View,

    /// Cartão aberto no painel de detalhes.
    selected: Option<u64>,
    d_title: Entity<InputState>,
    d_notes: Entity<gpui_kit::component::input::TextareaState>,
    d_due: Entity<InputState>,
    d_subtask: Entity<InputState>,
    /// Calendário: mês à vista (dia 1) e dia escolhido.
    cal_month: NaiveDate,
    cal_day: NaiveDate,
    /// Página de projetos / cabeçalho do projeto.
    new_project_input: Entity<InputState>,
    proj_name_input: Entity<InputState>,
    proj_desc_input: Entity<InputState>,
    /// Projeto à espera de confirmação para ser apagado.
    confirm_delete: Option<u64>,
    /// Coluna a ser renomeada.
    editing_column: Option<u64>,
    col_name_input: Entity<InputState>,
    new_col_input: Entity<InputState>,
    /// Apps abertas, quando a lista "Escolher das apps abertas" está visível.
    running_apps: Option<Vec<String>>,

    quick_input: Entity<InputState>,
    app_input: Entity<InputState>,
    site_input: Entity<InputState>,
    focus_input: Entity<InputState>,
    short_input: Entity<InputState>,
    long_input: Entity<InputState>,
    cycles_input: Entity<InputState>,

    blocker: AppBlocker,
    sites_blocked: bool,
    sites_error: Option<String>,
    is_admin: bool,
    status: Option<(String, Instant)>,

    hotkey: Option<(GlobalHotKeyManager, u32)>,
    hotkey_error: Option<String>,

    last_tick: Instant,
    ms_acc: u64,
    since_enforce: u64,

    _subs: Vec<Subscription>,
    _ticker: Task<()>,
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}

fn new_input(window: &mut Window, cx: &mut Context<FocoApp>, placeholder: &str, value: &str) -> Entity<InputState> {
    let placeholder = placeholder.to_string();
    let value = value.to_string();
    cx.new(|cx| {
        let mut state = InputState::new(window, cx).placeholder(placeholder);
        if !value.is_empty() {
            state.set_value(value, window, cx);
        }
        state
    })
}

impl FocoApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Se a app caiu a meio de um foco, o hosts pode ter ficado com o bloco: limpa-o.
        let _ = blocker::unblock_sites();

        let data = store::load();
        let s = data.settings.clone();

        let quick_input = new_input(window, cx, "Nova tarefa…  ex.: Estudar Rust !a @amanhã   (Enter)", "");
        let app_input = new_input(window, cx, "ex.: discord.exe", "");
        let site_input = new_input(window, cx, "ex.: youtube.com", "");
        let focus_input = new_input(window, cx, "25", &s.focus_min.to_string());
        let short_input = new_input(window, cx, "5", &s.short_break_min.to_string());
        let long_input = new_input(window, cx, "15", &s.long_break_min.to_string());
        let cycles_input = new_input(window, cx, "4", &s.cycles_before_long.to_string());

        let d_title = new_input(window, cx, "Título", "");
        let d_notes = cx.new(|cx| gpui_kit::component::input::TextareaState::new(window, cx).placeholder("Notas…"));
        let d_due = new_input(window, cx, "AAAA-MM-DD, hoje, amanhã, +3, 20/12", "");
        let d_subtask = new_input(window, cx, "Nova subtarefa (Enter)", "");
        let col_name_input = new_input(window, cx, "Nome da coluna", "");
        let new_col_input = new_input(window, cx, "+ Nova coluna (Enter)", "");
        let new_project_input = new_input(window, cx, "+ Novo projeto (escreve o nome e carrega Enter)", "");
        let proj_name_input = new_input(window, cx, "Nome do projeto", "");
        let proj_desc_input = new_input(window, cx, "Descrição curta (opcional)", "");

        let mut subs = Vec::new();
        subs.push(cx.subscribe_in(&new_project_input, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.create_project(window, cx);
            }
        }));
        subs.push(cx.subscribe_in(&proj_name_input, window, |this, _, ev: &InputEvent, _, cx| {
            if let InputEvent::PressEnter { .. } | InputEvent::Blur = ev {
                this.rename_current_project(cx);
            }
        }));
        subs.push(cx.subscribe_in(&proj_desc_input, window, |this, _, ev: &InputEvent, _, cx| {
            if let InputEvent::Change = ev {
                this.save_project_description(cx);
            }
        }));
        for (input, field) in [(&d_title, board::Field::Title), (&d_due, board::Field::Due)] {
            subs.push(cx.subscribe_in(input, window, move |this, _, ev: &InputEvent, _, cx| {
                if let InputEvent::Change = ev {
                    this.apply_detail(field, cx);
                }
            }));
        }
        subs.push(cx.subscribe_in(&d_notes, window, |this, _, ev: &InputEvent, _, cx| {
            if let InputEvent::Change = ev {
                this.apply_detail(board::Field::Notes, cx);
            }
        }));
        subs.push(cx.subscribe_in(&d_subtask, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.add_subtask(window, cx);
            }
        }));
        subs.push(cx.subscribe_in(&col_name_input, window, |this, _, ev: &InputEvent, _, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.finish_rename_column(cx);
            }
        }));
        subs.push(cx.subscribe_in(&new_col_input, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.add_column(window, cx);
            }
        }));
        subs.push(cx.subscribe_in(&quick_input, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.add_from_quick_input(window, cx);
            }
        }));
        subs.push(cx.subscribe_in(&app_input, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.add_blocked_app(window, cx);
            }
        }));
        subs.push(cx.subscribe_in(&site_input, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.add_blocked_site(window, cx);
            }
        }));
        // Ao fechar a app: tira o bloqueio de sites e guarda o tempo de foco em curso.
        subs.push(cx.on_app_quit(|this, _cx| {
            this.shutdown();
            async {}
        }));
        window.on_window_should_close(cx, |_, cx| {
            cx.quit();
            true
        });

        let (hotkey, hotkey_error) = match register_hotkey() {
            Ok(h) => (Some(h), None),
            Err(e) => (None, Some(e)),
        };

        let ticker = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(150)).await;
                if this.update_in(cx, |this, window, cx| this.on_tick(window, cx)).is_err() {
                    break;
                }
            }
        });

        Self {
            data,
            pomo: Pomodoro::default(),
            view: View::Projects,
            selected: None,
            d_title,
            d_notes,
            d_due,
            d_subtask,
            cal_month: today().with_day(1).unwrap_or_else(today),
            cal_day: today(),
            new_project_input,
            proj_name_input,
            proj_desc_input,
            confirm_delete: None,
            editing_column: None,
            col_name_input,
            new_col_input,
            running_apps: None,
            quick_input,
            app_input,
            site_input,
            focus_input,
            short_input,
            long_input,
            cycles_input,
            blocker: AppBlocker::new(),
            sites_blocked: false,
            sites_error: None,
            is_admin: blocker::can_edit_hosts(),
            status: None,
            hotkey,
            hotkey_error,
            last_tick: Instant::now(),
            ms_acc: 0,
            since_enforce: 0,
            _subs: subs,
            _ticker: ticker,
        }
    }

    // ───────────────────────── lógica ─────────────────────────

    fn save(&mut self) {
        if let Err(e) = store::save(&self.data) {
            self.flash(format!("Não consegui guardar: {e}"));
        }
    }

    fn flash(&mut self, msg: impl Into<String>) {
        self.status = Some((msg.into(), Instant::now()));
    }

    fn shutdown(&mut self) {
        let events = self.pomo.stop();
        for e in events {
            if let Event::FocusFinished { secs, task_id, .. } = e {
                self.data.record_focus(task_id, secs, today());
            }
        }
        let _ = store::save(&self.data);
        if self.sites_blocked {
            let _ = blocker::unblock_sites();
            self.sites_blocked = false;
        }
    }

    fn on_tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut changed = false;

        // Atalho global: traz a janela para a frente e foca a entrada rápida.
        if let Some((_, id)) = &self.hotkey {
            let id = *id;
            while let Ok(ev) = GlobalHotKeyEvent::receiver().try_recv() {
                if ev.id == id && matches!(ev.state, HotKeyState::Pressed) {
                    window.activate_window();
                    // Fica no quadro se já lá estiveres; senão abre o calendário no dia de hoje.
                    if !matches!(self.view, View::Board(_) | View::Calendar) {
                        self.view = View::Calendar;
                        self.cal_day = today();
                        self.cal_month = today().with_day(1).unwrap_or_else(today);
                        self.selected = None;
                    }
                    self.quick_input.update(cx, |s, cx| s.focus(window, cx));
                    changed = true;
                }
            }
        }

        let now = Instant::now();
        self.ms_acc += now.duration_since(self.last_tick).as_millis() as u64;
        self.last_tick = now;
        let secs = self.ms_acc / 1000;
        if secs > 0 {
            self.ms_acc %= 1000;
            let events = self.pomo.tick(secs, &self.data.settings);
            self.handle_events(events, window);

            if self.pomo.blocking() && self.data.settings.block_apps {
                self.since_enforce += secs;
                if self.since_enforce >= 2 {
                    self.since_enforce = 0;
                    let killed = self.blocker.enforce(&self.data.settings.active_apps());
                    if !killed.is_empty() {
                        self.flash(format!("Fechei {} — estás em foco!", killed.join(", ")));
                    }
                }
            }
            self.sync_sites();
            if self.status.as_ref().is_some_and(|(_, t)| t.elapsed() > Duration::from_secs(6)) {
                self.status = None;
            }
            changed = true;
        }

        if changed {
            cx.notify();
        }
    }

    fn handle_events(&mut self, events: Vec<Event>, window: &mut Window) {
        for e in events {
            match e {
                Event::FocusFinished { secs, task_id, completed } => {
                    self.data.record_focus(task_id, secs, today());
                    self.save();
                    if completed {
                        self.flash(format!("Bloco de foco concluído (+{})", stats::fmt_duration(secs)));
                    }
                }
                Event::PhaseChanged(phase) => {
                    if phase != Phase::Idle {
                        window.play_system_bell();
                        window.request_attention();
                    }
                }
            }
        }
    }

    /// Mantém o ficheiro hosts igual ao que o estado atual pede.
    fn sync_sites(&mut self) {
        let s = &self.data.settings;
        let want = self.pomo.blocking() && s.block_sites && !s.blocked_sites.is_empty();
        if want && !self.sites_blocked && self.sites_error.is_none() {
            match blocker::block_sites(&s.blocked_sites) {
                Ok(_) => self.sites_blocked = true,
                Err(e) => self.sites_error = Some(e.to_string()),
            }
        } else if !want {
            if self.sites_blocked {
                if let Err(e) = blocker::unblock_sites() {
                    self.flash(e.to_string());
                }
                self.sites_blocked = false;
            }
            self.sites_error = None;
        }
    }

    fn start_focus(&mut self, task_id: Option<u64>, window: &mut Window) {
        // Focar num cartão leva-o para a coluna "em curso".
        if let (Some(id), Some(doing)) = (task_id, self.data.doing_column()) {
            if self.data.task(id).is_some_and(|t| !t.done && t.column != doing) {
                self.data.move_task(id, doing, None);
                self.save();
            }
        }
        let events = self.pomo.start_focus(&self.data.settings, task_id);
        self.handle_events(events, window);
        self.since_enforce = 2; // fecha já as apps no próximo segundo
        self.sites_error = None;
        self.sync_sites();
    }

    /// Quando uma tarefa fica concluída, termina o foco que estiver a correr nela.
    fn on_task_completed(&mut self, id: u64, window: &mut Window) {
        if self.pomo.is_running() && self.pomo.task_id == Some(id) {
            let events = self.pomo.stop();
            self.handle_events(events, window);
            self.sync_sites();
            self.flash("Tarefa concluída — foco terminado. Bom trabalho!");
        }
    }

    fn add_from_quick_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.quick_input.read(cx).value().to_string();
        let Some(mut parsed) = quickadd::parse(&text, today()) else {
            return;
        };
        match &self.view {
            // No quadro de um projeto, a tarefa fica nesse projeto.
            View::Board(Some(pid)) => {
                if parsed.project.is_none() {
                    parsed.project = self.data.project(*pid).map(|p| p.name.clone());
                }
            }
            // No calendário, sem @data a tarefa fica no dia escolhido.
            View::Calendar => {
                parsed.due.get_or_insert(self.cal_day);
            }
            _ => {}
        }
        // +nome cria o projeto se ainda não existir (e usa o nome com as maiúsculas certas).
        if let Some(name) = parsed.project.take() {
            parsed.project = self.data.ensure_project(&name).and_then(|id| self.data.project(id)).map(|p| p.name.clone());
        }
        self.data.add_task(parsed.into_task());
        self.save();
        self.quick_input.update(cx, |s, cx| s.clean(window, cx));
        cx.notify();
    }

    /// Adiciona uma app vinda da lista de apps abertas.
    fn add_running_app(&mut self, name: String, cx: &mut Context<Self>) {
        if !self.data.settings.blocked_apps.contains(&name) {
            self.flash(format!("{name} adicionada — vai ser fechada durante o foco"));
            self.data.settings.blocked_apps.push(name);
            self.save();
        }
        cx.notify();
    }

    fn add_blocked_app(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.app_input.read(cx).value().to_string();
        match blocker::normalize_app(&text) {
            Some(name) if !self.data.settings.blocked_apps.contains(&name) => {
                self.data.settings.blocked_apps.push(name);
                self.save();
                self.app_input.update(cx, |s, cx| s.clean(window, cx));
            }
            Some(_) => self.flash("Essa app já está na lista"),
            None => self.flash("Nome de app inválido (ou é uma app do sistema que não fecho)"),
        }
        cx.notify();
    }

    fn add_blocked_site(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.site_input.read(cx).value().to_string();
        match blocker::normalize_site(&text) {
            Some(site) if !self.data.settings.blocked_sites.contains(&site) => {
                self.data.settings.blocked_sites.push(site);
                self.save();
                self.site_input.update(cx, |s, cx| s.clean(window, cx));
                self.reapply_sites();
            }
            Some(_) => self.flash("Esse site já está na lista"),
            None => self.flash("Endereço inválido — escreve só o domínio, ex.: youtube.com"),
        }
        cx.notify();
    }

    /// Se os sites estão bloqueados agora, volta a escrever o hosts com a lista nova.
    fn reapply_sites(&mut self) {
        if self.sites_blocked {
            let sites = self.data.settings.blocked_sites.clone();
            let res = if sites.is_empty() { blocker::unblock_sites() } else { blocker::block_sites(&sites) };
            if let Err(e) = res {
                self.flash(e.to_string());
            }
            self.sites_blocked = !sites.is_empty();
        }
    }

    fn save_pomodoro_settings(&mut self, cx: &mut Context<Self>) {
        let read = |e: &Entity<InputState>, cx: &Context<Self>| e.read(cx).value().trim().parse::<u32>().ok();
        let values = (
            read(&self.focus_input, cx),
            read(&self.short_input, cx),
            read(&self.long_input, cx),
            read(&self.cycles_input, cx),
        );
        match values {
            (Some(f), Some(s), Some(l), Some(c)) if (1..=240).contains(&f) && (1..=60).contains(&s) && (1..=120).contains(&l) && (1..=12).contains(&c) => {
                let st = &mut self.data.settings;
                st.focus_min = f;
                st.short_break_min = s;
                st.long_break_min = l;
                st.cycles_before_long = c;
                self.save();
                self.flash("Definições guardadas (aplicam-se no próximo bloco)");
            }
            _ => self.flash("Valores inválidos: foco 1–240, pausas 1–60/1–120 min, ciclos 1–12"),
        }
        cx.notify();
    }

    // ───────────────────────── interface ─────────────────────────

    fn nav_item(&self, id: &str, label: String, count: Option<usize>, target: View, cx: &mut Context<Self>) -> AnyElement {
        // O quadro de um projeto conta como estar em "Projetos".
        let active = self.view == target || (target == View::Projects && matches!(self.view, View::Board(_)));
        let theme = cx.theme();
        let (bg, fg) = if active {
            (theme.sidebar_accent, theme.sidebar_accent_foreground)
        } else {
            (gpui_kit::transparent_black(), theme.sidebar_foreground)
        };
        let hover = theme.sidebar_accent.opacity(0.6);
        div()
            .id(SharedString::from(format!("nav-{id}")))
            .flex()
            .items_center()
            .justify_between()
            .px_3()
            .py_1p5()
            .rounded_md()
            .cursor_pointer()
            .bg(bg)
            .text_color(fg)
            .text_sm()
            .hover(move |s| s.bg(hover))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.view = target.clone();
                this.selected = None;
                cx.notify();
            }))
            .child(label)
            .when_some(count, |d, n| d.child(div().text_xs().opacity(0.6).child(n.to_string())))
            .into_any_element()
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = today();
        let theme = cx.theme();
        let (bg, border) = (theme.sidebar, theme.sidebar_border);
        let active_projects = self
            .data
            .projects
            .iter()
            .filter(|p| p.status == crate::model::ProjectStatus::Active)
            .count();
        let today_open = self.data.tasks.iter().filter(|x| !x.done && x.due.is_some_and(|d| d <= t)).count();

        div()
            .id("sidebar")
            .w(px(230.))
            .h_full()
            .flex()
            .flex_col()
            .gap_0p5()
            .p_3()
            .bg(bg)
            .border_r_1()
            .border_color(border)
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .px_2()
                    .pb_3()
                    .child(logo(30.))
                    .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).child("Foco")),
            )
            .child(self.nav_item("projects", "▦  Projetos".into(), Some(active_projects), View::Projects, cx))
            .child(self.nav_item(
                "calendar",
                "📅  Calendário".into(),
                (today_open > 0).then_some(today_open),
                View::Calendar,
                cx,
            ))
            .child(div().flex_1().min_h(px(16.)))
            .child(self.nav_item("stats", "📊  Estatísticas".into(), None, View::Stats, cx))
            .child(self.nav_item("settings", "⚙  Definições".into(), None, View::Settings, cx))
    }

    fn render_pomodoro(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let s = &self.data.settings;
        let phase = self.pomo.phase;
        let accent: Hsla = match phase {
            Phase::Focus => theme.primary,
            Phase::ShortBreak | Phase::LongBreak => theme.success,
            Phase::Idle => theme.muted_foreground,
        };
        let (muted_bg, muted_fg, card, border, warning) =
            (theme.muted, theme.muted_foreground, theme.secondary, theme.border, theme.warning);

        let clock = if phase == Phase::Idle {
            format!("{:02}:00", s.focus_min)
        } else {
            self.pomo.clock()
        };
        let task_title = self
            .pomo
            .task_id
            .filter(|_| phase != Phase::Idle)
            .and_then(|id| self.data.task(id))
            .map(|t| format!("Em: {}", t.title));
        let phase_label = if self.pomo.paused {
            format!("{} · em pausa", phase.label())
        } else if phase == Phase::Idle {
            format!("Pronto · ciclo {}", self.pomo.cycles % s.cycles_before_long.max(1) + 1)
        } else {
            phase.label().to_string()
        };

        let controls = if phase == Phase::Idle {
            div().flex().gap_2().child(
                Button::new("start")
                    .primary()
                    .label("▶  Iniciar foco")
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.start_focus(None, window);
                        cx.notify();
                    })),
            )
        } else {
            div()
                .flex()
                .gap_2()
                .child(
                    Button::new("pause")
                        .label(if self.pomo.paused { "▶  Retomar" } else { "⏸  Pausar" })
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.pomo.toggle_pause();
                            this.sync_sites();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("skip")
                        .ghost()
                        .label("⏭  Saltar")
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            let ev = this.pomo.skip(&this.data.settings);
                            this.handle_events(ev, window);
                            this.sync_sites();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("stop")
                        .ghost()
                        .label("■  Parar")
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            let ev = this.pomo.stop();
                            this.handle_events(ev, window);
                            this.sync_sites();
                            cx.notify();
                        })),
                )
        };

        // Linha de estado do bloqueio.
        let block_line: AnyElement = if let Some(err) = &self.sites_error {
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_xs()
                .text_color(warning)
                .child(format!("⚠ {err}"))
                .when(!self.is_admin, |d| {
                    d.child(
                        Button::new("relaunch-admin")
                            .xsmall()
                            .outline()
                            .label("Reabrir como administrador")
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.shutdown();
                                if blocker::relaunch_as_admin() {
                                    cx.quit();
                                }
                            })),
                    )
                })
                .into_any_element()
        } else if self.pomo.blocking() {
            let apps = if s.block_apps { s.active_apps().len() } else { 0 };
            let sites = if self.sites_blocked { s.blocked_sites.len() } else { 0 };
            div()
                .text_xs()
                .text_color(accent)
                .child(format!("🔒 Bloqueio ativo · {apps} apps · {sites} sites"))
                .into_any_element()
        } else {
            div()
                .text_xs()
                .text_color(muted_fg)
                .child("🔓 Sem bloqueio (só durante o foco)")
                .into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded_lg()
            .bg(card)
            .border_1()
            .border_color(border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(div().text_sm().text_color(accent).font_weight(FontWeight::SEMIBOLD).child(phase_label))
                            .child(div().text_3xl().font_weight(FontWeight::BOLD).child(clock))
                            .when_some(task_title, |d, t| d.child(div().text_sm().text_color(muted_fg).child(t))),
                    )
                    .child(controls),
            )
            .child(
                div()
                    .h(px(6.))
                    .w_full()
                    .rounded_full()
                    .bg(muted_bg)
                    .child(div().h_full().rounded_full().bg(accent).w(relative(self.pomo.progress(s)))),
            )
            .child(block_line)
    }

    fn render_stats(&self, cx: &mut Context<Self>) -> AnyElement {
        let st = stats::compute(&self.data, today());
        let theme = cx.theme();
        let (card, border, muted, primary, success, danger) =
            (theme.secondary, theme.border, theme.muted_foreground, theme.primary, theme.success, theme.danger);

        let tile = |label: &str, value: String, color: Hsla| {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .p_4()
                .rounded_lg()
                .bg(card)
                .border_1()
                .border_color(border)
                .child(div().text_xs().text_color(muted).child(label.to_string()))
                .child(div().text_2xl().font_weight(FontWeight::BOLD).text_color(color).child(value))
        };

        let max = st.last7.iter().map(|(_, s)| *s).max().unwrap_or(0).max(60);
        let bars = st.last7.iter().map(|(d, secs)| {
            let frac = *secs as f32 / max as f32;
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_end()
                .flex_1()
                .h_full()
                .gap_1()
                .child(div().text_xs().text_color(muted).child(if *secs > 0 { format!("{}m", secs / 60) } else { String::new() }))
                .child(div().w(px(28.)).h(relative(frac * 0.8)).min_h(px(2.)).rounded_md().bg(primary))
                .child(div().text_xs().text_color(muted).child(stats::weekday_short(*d)))
        });

        let total_proj: u64 = st.by_project.iter().map(|(_, s)| *s).sum::<u64>().max(1);
        let projects = st.by_project.iter().map(|(name, secs)| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .text_sm()
                        .child(name.clone())
                        .child(div().text_color(muted).child(stats::fmt_duration(*secs))),
                )
                .child(
                    div()
                        .h(px(6.))
                        .w_full()
                        .rounded_full()
                        .bg(border)
                        .child(div().h_full().rounded_full().bg(success).w(relative(*secs as f32 / total_proj as f32))),
                )
        });

        div()
            .id("stats")
            .flex()
            .flex_col()
            .gap_4()
            .flex_1()
            .overflow_y_scroll()
            .child(div().text_xl().font_weight(FontWeight::BOLD).child("Estatísticas"))
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(tile("Foco hoje", stats::fmt_duration(st.today_secs), primary))
                    .child(tile("Foco 7 dias", stats::fmt_duration(st.week_secs), primary))
                    .child(tile("Sequência", format!("{} dias", st.streak), success)),
            )
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(tile("Concluídas hoje", st.done_today.to_string(), success))
                    .child(tile("Concluídas 7 dias", st.done_week.to_string(), success))
                    .child(tile("Por fazer", st.open_tasks.to_string(), muted))
                    .child(tile("Atrasadas", st.overdue.to_string(), if st.overdue > 0 { danger } else { muted })),
            )
            .child(
                div()
                    .p_4()
                    .rounded_lg()
                    .bg(card)
                    .border_1()
                    .border_color(border)
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child("Foco nos últimos 7 dias"))
                    .child(div().h(px(180.)).flex().items_end().gap_2().children(bars)),
            )
            .child(
                div()
                    .p_4()
                    .rounded_lg()
                    .bg(card)
                    .border_1()
                    .border_color(border)
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child("Foco por projeto (7 dias)"))
                    .when(st.by_project.is_empty(), |d| {
                        d.child(div().text_sm().text_color(muted).child("Ainda sem sessões de foco esta semana."))
                    })
                    .children(projects),
            )
            .into_any_element()
    }

    fn render_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.data.settings;
        let theme = cx.theme();
        let (card, border, muted, success, warning) =
            (theme.secondary, theme.border, theme.muted_foreground, theme.success, theme.warning);

        let section = |title: &str| {
            div()
                .p_4()
                .rounded_lg()
                .bg(card)
                .border_1()
                .border_color(border)
                .flex()
                .flex_col()
                .gap_3()
                .child(div().text_base().font_weight(FontWeight::SEMIBOLD).child(title.to_string()))
        };
        let field = |label: &str, input: &Entity<InputState>| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .w(px(130.))
                .child(div().text_xs().text_color(muted).child(label.to_string()))
                .child(Input::new(input))
        };

        let app_rows: Vec<AnyElement> = s
            .blocked_apps
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let enabled = s.app_enabled(name);
                let (n1, n2) = (name.clone(), name.clone());
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(border)
                    .text_sm()
                    .child(
                        Switch::new(SharedString::from(format!("app-on-{i}")))
                            .checked(enabled)
                            .on_change(cx.listener(move |this, v: &bool, _, cx| {
                                this.data.settings.set_app_enabled(&n1, *v);
                                this.save();
                                cx.notify();
                            })),
                    )
                    .child(div().flex_1().when(!enabled, |d| d.text_color(muted)).child(name.clone()))
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(if enabled { "fecha durante o foco" } else { "desligada — não fecha" }),
                    )
                    .child(
                        Button::new(SharedString::from(format!("rm-app-{i}")))
                            .xsmall()
                            .ghost()
                            .label("Remover")
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.data.settings.remove_app(&n2);
                                this.save();
                                cx.notify();
                            })),
                    )
                    .into_any_element()
            })
            .collect();

        // Apps abertas agora que ainda não estão na lista (botão "Escolher das apps abertas").
        let running: Vec<AnyElement> = self
            .running_apps
            .iter()
            .flatten()
            .filter(|a| !s.blocked_apps.contains(a))
            .enumerate()
            .map(|(i, name)| {
                let n = name.clone();
                Button::new(SharedString::from(format!("run-app-{i}")))
                    .xsmall()
                    .outline()
                    .label(format!("+ {name}"))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.add_running_app(n.clone(), cx)))
                    .into_any_element()
            })
            .collect();
        let showing_running = self.running_apps.is_some();
        let site_rows: Vec<AnyElement> = s
            .blocked_sites
            .iter()
            .enumerate()
            .map(|(i, name)| {
                list_row(
                    name.clone(),
                    Button::new(SharedString::from(format!("rm-site-{i}")))
                        .xsmall()
                        .ghost()
                        .label("Remover")
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            if i < this.data.settings.blocked_sites.len() {
                                this.data.settings.blocked_sites.remove(i);
                                this.save();
                                this.reapply_sites();
                            }
                            cx.notify();
                        })),
                    border,
                )
            })
            .collect();

        let hotkey_line = match &self.hotkey_error {
            None => div().text_sm().text_color(success).child("✓ Ctrl+Alt+T abre o Foco de qualquer lado e foca a entrada rápida."),
            Some(e) => div().text_sm().text_color(warning).child(format!("⚠ Não consegui registar Ctrl+Alt+T: {e}")),
        };
        let admin_line = if self.is_admin {
            div().text_sm().text_color(success).child("✓ A correr como administrador: o bloqueio de sites funciona.")
        } else {
            div()
                .flex()
                .items_center()
                .gap_3()
                .text_sm()
                .text_color(warning)
                .child("⚠ Sem administrador o bloqueio de sites não funciona (as apps sim).")
                .child(
                    Button::new("relaunch-admin-settings")
                        .small()
                        .outline()
                        .label("Reabrir como administrador")
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.shutdown();
                            if blocker::relaunch_as_admin() {
                                cx.quit();
                            }
                        })),
                )
        };

        div()
            .id("settings")
            .flex()
            .flex_col()
            .gap_4()
            .flex_1()
            .overflow_y_scroll()
            .child(div().text_xl().font_weight(FontWeight::BOLD).child("Definições"))
            .child(
                section("Pomodoro (minutos)")
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_3()
                            .items_end()
                            .child(field("Foco", &self.focus_input))
                            .child(field("Pausa curta", &self.short_input))
                            .child(field("Pausa longa", &self.long_input))
                            .child(field("Ciclos até à longa", &self.cycles_input))
                            .child(
                                Button::new("save-pomo")
                                    .primary()
                                    .label("Guardar")
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.save_pomodoro_settings(cx))),
                            ),
                    ),
            )
            .child(
                section("Bloquear apps durante o foco")
                    .child(
                        Switch::new("block-apps")
                            .label("Fechar estas apps enquanto o foco estiver ativo")
                            .checked(s.block_apps)
                            .on_change(cx.listener(|this, v: &bool, _, cx| {
                                this.data.settings.block_apps = *v;
                                this.save();
                                cx.notify();
                            })),
                    )
                    .child(div().text_xs().text_color(muted).child(
                        "Usa o interruptor de cada app para escolher se ela é fechada. Desligada, fica na lista mas não fecha.",
                    ))
                    .children(app_rows)
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(div().flex_1().child(Input::new(&self.app_input)))
                            .child(
                                Button::new("add-app")
                                    .label("Adicionar")
                                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.add_blocked_app(window, cx))),
                            )
                            .child(
                                Button::new("pick-running")
                                    .outline()
                                    .label(if showing_running { "Esconder apps abertas" } else { "Escolher das apps abertas" })
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.running_apps = match this.running_apps {
                                            Some(_) => None,
                                            None => Some(this.blocker.running_apps()),
                                        };
                                        cx.notify();
                                    })),
                            ),
                    )
                    .when(showing_running, |d| {
                        let empty = running.is_empty();
                        d.child(div().flex().flex_wrap().gap_1().children(running)).when(empty, |d| {
                            d.child(div().text_xs().text_color(muted).child("Não há outras apps abertas para adicionar."))
                        })
                    })
                    .child(div().text_xs().text_color(muted).child(
                        "Ou escreve o nome do executável (vê-o no Argus ou no Gestor de Tarefas, separador Detalhes).",
                    )),
            )
            .child(
                section("Bloquear sites durante o foco")
                    .child(
                        Switch::new("block-sites")
                            .label("Bloquear estes sites enquanto o foco estiver ativo")
                            .checked(s.block_sites)
                            .on_change(cx.listener(|this, v: &bool, _, cx| {
                                this.data.settings.block_sites = *v;
                                this.save();
                                this.sync_sites();
                                cx.notify();
                            })),
                    )
                    .child(admin_line)
                    .children(site_rows)
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(div().flex_1().child(Input::new(&self.site_input)))
                            .child(
                                Button::new("add-site")
                                    .label("Adicionar")
                                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.add_blocked_site(window, cx))),
                            ),
                    )
                    .child(div().text_xs().text_color(muted).child(
                        "Também bloqueia www. Se o browser ainda abrir o site, fecha e volta a abrir o separador (cache de DNS).",
                    )),
            )
            .child(
                section("Administrador").child(
                    Switch::new("always-admin")
                        .label("Abrir sempre como administrador (o Windows pede confirmação ao abrir)")
                        .checked(s.always_admin)
                        .on_change(cx.listener(|this, v: &bool, _, cx| {
                            this.data.settings.always_admin = *v;
                            this.save();
                            cx.notify();
                        })),
                ),
            )
            .child(section("Atalho global").child(hotkey_line))
            .child(
                section("Entrada rápida — como escrever tarefas").child(
                    div().text_sm().text_color(muted).flex().flex_col().gap_1()
                        .child("!a / !m / !b  →  prioridade alta, média, baixa")
                        .child("+projeto  →  projeto (é criado se ainda não existir)")
                        .child("@hoje, @amanhã, @+3, @20/12, @2027-01-05  →  prazo (no calendário, o dia escolhido)")
                        .child("Exemplo:  Estudar Rust !a +curso @amanhã"),
                ),
            )
            .into_any_element()
    }
}

/// O logo do Foco desenhado com caixas (mesma geometria que assets/gerar-logo.ps1,
/// numa tela de 256): fundo grafite, F marfim e o ponto cor de areia.
fn logo(size: f32) -> impl IntoElement {
    let s = size / 256.;
    let bar = |x: f32, y: f32, w: f32, h: f32| {
        div().absolute().left(px(x * s)).top(px(y * s)).w(px(w * s)).h(px(h * s)).bg(gpui_kit::rgb(0xECE8E1))
    };
    div()
        .relative()
        .flex_none()
        .size(px(size))
        .rounded(px(56. * s))
        .bg(gpui_kit::rgb(0x1E1E1F))
        .border_1()
        .border_color(gpui_kit::rgb(0x2E2E30))
        .child(bar(92., 64., 20., 128.))
        .child(bar(92., 64., 76., 20.))
        .child(bar(92., 119., 56., 20.))
        .child(
            div()
                .absolute()
                .left(px(140. * s))
                .top(px(172. * s))
                .size(px(20. * s))
                .rounded_full()
                .bg(gpui_kit::rgb(0xA89C8A)),
        )
}

fn list_row(label: String, action: Button, border: Hsla) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .px_3()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(border)
        .text_sm()
        .child(label)
        .child(action)
        .into_any_element()
}

fn register_hotkey() -> Result<(GlobalHotKeyManager, u32), String> {
    let manager = GlobalHotKeyManager::new().map_err(|e| e.to_string())?;
    let hotkey = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyT);
    manager.register(hotkey).map_err(|e| e.to_string())?;
    Ok((manager, hotkey.id()))
}

impl Render for FocoApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (bg, fg, muted) = (theme.background, theme.foreground, theme.muted_foreground);
        let status = self.status.as_ref().map(|(m, _)| m.clone());

        let content = match self.view.clone() {
            View::Projects => self.render_projects(cx),
            View::Board(p) => self.render_board(p, cx),
            View::Calendar => self.render_calendar(cx),
            View::Stats => self.render_stats(cx),
            View::Settings => self.render_settings(cx),
        };
        // Painel da direita: detalhes da tarefa aberta; no calendário, sem tarefa aberta, o dia escolhido.
        let selected = self.selected.filter(|id| self.data.task(*id).is_some());
        let details = match (&self.view, selected) {
            (View::Board(_) | View::Calendar, Some(id)) => Some(self.render_details(id, cx)),
            (View::Calendar, None) => Some(self.render_day_panel(cx)),
            _ => None,
        };

        div()
            .size_full()
            .flex()
            .bg(bg)
            .text_color(fg)
            .child(self.render_sidebar(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .gap_4()
                    .p_5()
                    .child(self.render_pomodoro(cx))
                    .child(content)
                    .when_some(status, |d, msg| d.child(div().text_sm().text_color(muted).child(msg))),
            )
            .when_some(details, |d, panel| d.child(panel))
    }
}
