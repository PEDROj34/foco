//! Calendário: mês em grelha com as tarefas de cada dia e o painel do dia escolhido.

use chrono::{Datelike, Duration, Months, NaiveDate};
use gpui_kit::component::button::*;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme, Sizable};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, ClickEvent, Context, FontWeight, Pixels, Point, SharedString, Window, div, px};

use super::board::{DragCard, DragPreview, priority_color};
use super::{FocoApp, today};
use crate::model::Task as Todo;

const MONTHS: [&str; 12] = [
    "Janeiro", "Fevereiro", "Março", "Abril", "Maio", "Junho", "Julho", "Agosto", "Setembro", "Outubro",
    "Novembro", "Dezembro",
];
const WEEKDAYS: [&str; 7] = ["Seg", "Ter", "Qua", "Qui", "Sex", "Sáb", "Dom"];
const WEEKDAYS_LONG: [&str; 7] =
    ["segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado", "domingo"];
/// Tarefas mostradas em cada quadrado antes do "+N".
const MAX_CHIPS: usize = 3;

fn day_key(d: NaiveDate) -> String {
    d.format("%Y%m%d").to_string()
}

fn long_date(d: NaiveDate) -> String {
    format!(
        "{}, {} de {}",
        WEEKDAYS_LONG[d.weekday().num_days_from_monday() as usize],
        d.day(),
        MONTHS[d.month0() as usize].to_lowercase()
    )
}

impl FocoApp {
    // ---------- ações ----------

    fn pick_day(&mut self, d: NaiveDate, cx: &mut Context<Self>) {
        self.cal_day = d;
        if d.month() != self.cal_month.month() || d.year() != self.cal_month.year() {
            self.cal_month = d.with_day(1).unwrap_or(d);
        }
        self.selected = None;
        cx.notify();
    }

    fn shift_month(&mut self, delta: i32, cx: &mut Context<Self>) {
        let m = self.cal_month;
        let next = if delta >= 0 {
            m.checked_add_months(Months::new(delta as u32))
        } else {
            m.checked_sub_months(Months::new((-delta) as u32))
        };
        if let Some(n) = next {
            self.cal_month = n;
            // O dia escolhido acompanha o mês (mesmo dia, ou o último do mês).
            let day = self.cal_day.day();
            self.cal_day = (0..4).find_map(|k| n.with_day(day.saturating_sub(k))).unwrap_or(n);
            self.selected = None;
        }
        cx.notify();
    }

    fn move_to_day(&mut self, id: u64, d: NaiveDate, cx: &mut Context<Self>) {
        if let Some(t) = self.data.task_mut(id) {
            if t.due != Some(d) {
                t.due = Some(d);
                self.save();
            }
        }
        cx.notify();
    }

    fn toggle_from_calendar(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.data.toggle_done(id) {
            self.on_task_completed(id, window);
        }
        self.save();
        cx.notify();
    }

    // ---------- mês ----------

    pub(super) fn render_calendar(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (muted, border) = (theme.muted_foreground, theme.border);
        let first = self.cal_month;
        let offset = first.weekday().num_days_from_monday() as i64;
        let next_first = first.checked_add_months(Months::new(1)).unwrap_or(first);
        let days_in_month = (next_first - first).num_days();
        let weeks = (offset + days_in_month + 6) / 7;
        let start = first - Duration::days(offset);

        let rows: Vec<AnyElement> = (0..weeks)
            .map(|w| {
                let cells: Vec<AnyElement> =
                    (0..7).map(|k| self.render_day_cell(start + Duration::days(w * 7 + k), cx)).collect();
                div().flex().flex_1().min_h(px(96.)).gap_1().children(cells).into_any_element()
            })
            .collect();

        let header_days: Vec<AnyElement> = WEEKDAYS
            .iter()
            .map(|d| div().flex_1().px_2().text_xs().text_color(muted).child(*d).into_any_element())
            .collect();

        div()
            .id("calendar")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_3()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::BOLD)
                            .child(format!("{} {}", MONTHS[first.month0() as usize], first.year())),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("cal-prev")
                            .small()
                            .ghost()
                            .label("◀")
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.shift_month(-1, cx))),
                    )
                    .child(Button::new("cal-today").small().outline().label("Hoje").on_click(cx.listener(
                        |this, _: &ClickEvent, _, cx| this.pick_day(today(), cx),
                    )))
                    .child(
                        Button::new("cal-next")
                            .small()
                            .ghost()
                            .label("▶")
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.shift_month(1, cx))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_xs().text_color(muted).child(format!(
                        "Nova tarefa para {} (sem @data fica neste dia) · arrasta as tarefas entre dias",
                        self.cal_day.format("%d/%m")
                    )))
                    .child(Input::new(&self.quick_input)),
            )
            .child(div().flex().gap_1().pb_1().border_b_1().border_color(border).children(header_days))
            .child(div().flex().flex_col().flex_1().gap_1().children(rows))
            .into_any_element()
    }

    fn render_day_cell(&self, d: NaiveDate, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (card, border, muted, primary, fg, hover, primary_fg) = (
            theme.secondary,
            theme.border,
            theme.muted_foreground,
            theme.primary,
            theme.foreground,
            theme.accent,
            theme.primary_foreground,
        );
        let in_month = d.month() == self.cal_month.month();
        let is_today = d == today();
        let is_selected = d == self.cal_day;

        let tasks: Vec<Todo> = self.data.tasks_on(d).into_iter().cloned().collect();
        let extra = tasks.len().saturating_sub(MAX_CHIPS);
        let chips: Vec<AnyElement> = tasks.iter().take(MAX_CHIPS).map(|t| self.render_cal_chip(t, cx)).collect();

        let number = div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(22.))
            .rounded_full()
            .text_xs()
            .when(is_today, |n| n.bg(primary).text_color(primary_fg).font_weight(FontWeight::BOLD))
            .when(!is_today, |n| n.text_color(if in_month { fg } else { muted }))
            .child(d.day().to_string());

        div()
            .id(SharedString::from(format!("day-{}", day_key(d))))
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_0p5()
            .p_1()
            .rounded_md()
            .border_1()
            .border_color(if is_selected { primary } else { border })
            .when(in_month, |c| c.bg(card))
            .when(!in_month, |c| c.opacity(0.55))
            .cursor_pointer()
            .hover(move |s| s.border_color(primary))
            .drag_over::<DragCard>(move |s, _, _, _| s.border_color(primary).bg(hover))
            .on_drop(cx.listener(move |this, c: &DragCard, _, cx| this.move_to_day(c.id(), d, cx)))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.pick_day(d, cx)))
            .child(number)
            .children(chips)
            .when(extra > 0, |c| c.child(div().px_1().text_xs().text_color(muted).child(format!("+{extra}"))))
            .into_any_element()
    }

    fn render_cal_chip(&self, t: &Todo, cx: &mut Context<Self>) -> AnyElement {
        let id = t.id;
        let color = priority_color(t.priority, cx);
        let theme = cx.theme();
        let (muted, fg, bg, sel_bg) = (theme.muted_foreground, theme.foreground, theme.muted, theme.accent);
        let selected = self.selected == Some(id);
        let due = t.due;
        div()
            .id(SharedString::from(format!("calchip-{id}")))
            .flex()
            .items_center()
            .gap_1()
            .px_1()
            .rounded_sm()
            .bg(if selected { sel_bg } else { bg })
            .text_xs()
            .cursor_pointer()
            .on_drag(DragCard::new(id, &t.title, color), |c: &DragCard, _: Point<Pixels>, _, cx| {
                cx.new(|_| DragPreview(c.clone()))
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                cx.stop_propagation();
                if let Some(d) = due {
                    this.cal_day = d;
                }
                this.select_task(Some(id), window, cx);
            }))
            .child(div().flex_none().size(px(6.)).rounded_full().bg(color))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .when(t.done, |d| d.line_through().text_color(muted))
                    .when(!t.done, |d| d.text_color(fg))
                    .child(t.title.clone()),
            )
            .into_any_element()
    }

    // ---------- painel do dia ----------

    pub(super) fn render_day_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (bg, border, muted, fg, danger) =
            (theme.sidebar, theme.sidebar_border, theme.muted_foreground, theme.foreground, theme.danger);
        let d = self.cal_day;
        let t0 = today();
        let tasks: Vec<Todo> = self.data.tasks_on(d).into_iter().cloned().collect();
        let open = tasks.iter().filter(|t| !t.done).count();
        let rows: Vec<AnyElement> = tasks.iter().map(|t| self.render_agenda_row(t, "ag", cx)).collect();

        // No dia de hoje, mostra também o que ficou para trás.
        let overdue: Vec<Todo> = if d == t0 {
            let mut v: Vec<Todo> =
                self.data.tasks.iter().filter(|t| !t.done && t.due.is_some_and(|x| x < t0)).cloned().collect();
            v.sort_by_key(|t| (t.due, t.priority, t.id));
            v
        } else {
            Vec::new()
        };
        let overdue_rows: Vec<AnyElement> = overdue.iter().map(|t| self.render_agenda_row(t, "od", cx)).collect();

        let subtitle = match (d - t0).num_days() {
            0 => "Hoje".to_string(),
            1 => "Amanhã".to_string(),
            -1 => "Ontem".to_string(),
            n if n > 1 => format!("Daqui a {n} dias"),
            n => format!("Há {} dias", -n),
        };

        div()
            .id("day-panel")
            .w(px(320.))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .bg(bg)
            .border_l_1()
            .border_color(border)
            .overflow_y_scroll()
            .text_color(fg)
            .child(div().text_xs().text_color(muted).child(subtitle))
            .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(long_date(d)))
            .child(div().text_xs().text_color(muted).child(if tasks.is_empty() {
                "Nada marcado para este dia.".to_string()
            } else {
                format!("{open} por fazer · {} no total", tasks.len())
            }))
            .children(rows)
            .when(!overdue_rows.is_empty(), |p| {
                p.child(div().pt_3().text_xs().text_color(danger).font_weight(FontWeight::SEMIBOLD).child("ATRASADAS"))
                    .children(overdue_rows)
            })
            .child(div().pt_3().text_xs().text_color(muted).child(
                "Clica numa tarefa para ver e editar os detalhes (notas, subtarefas, prazo, projeto).",
            ))
            .into_any_element()
    }

    fn render_agenda_row(&self, t: &Todo, prefix: &str, cx: &mut Context<Self>) -> AnyElement {
        let id = t.id;
        let color = priority_color(t.priority, cx);
        let theme = cx.theme();
        let (card, border, muted, primary) = (theme.secondary, theme.border, theme.muted_foreground, theme.primary);
        let mut meta: Vec<String> = Vec::new();
        if let Some(p) = &t.project {
            meta.push(p.clone());
        }
        if let Some(c) = self.data.column(t.column) {
            meta.push(c.name.clone());
        }
        if !t.subtasks.is_empty() {
            meta.push(format!("☑ {}/{}", t.subtasks.iter().filter(|s| s.done).count(), t.subtasks.len()));
        }
        if prefix == "od" {
            if let Some(d) = t.due {
                meta.push(format!("📅 {}", d.format("%d/%m")));
            }
        }

        div()
            .id(SharedString::from(format!("{prefix}-{id}")))
            .flex()
            .items_start()
            .gap_2()
            .p_2()
            .rounded_md()
            .bg(card)
            .border_1()
            .border_color(border)
            .border_l_4()
            .border_color(color)
            .cursor_pointer()
            .hover(move |s| s.border_color(primary))
            .on_drag(DragCard::new(id, &t.title, color), |c: &DragCard, _: Point<Pixels>, _, cx| {
                cx.new(|_| DragPreview(c.clone()))
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.select_task(Some(id), window, cx)))
            .child(
                Checkbox::new(SharedString::from(format!("{prefix}-chk-{id}")))
                    .checked(t.done)
                    .on_change(cx.listener(move |this, _: &bool, window, cx| {
                        cx.stop_propagation();
                        this.toggle_from_calendar(id, window, cx);
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_sm()
                            .when(t.done, |d| d.line_through().text_color(muted))
                            .child(t.title.clone()),
                    )
                    .when(!meta.is_empty(), |d| d.child(div().text_xs().text_color(muted).child(meta.join(" · ")))),
            )
            .into_any_element()
    }
}
