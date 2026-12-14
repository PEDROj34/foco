//! Quadro Kanban: colunas, cartões arrastáveis e painel de detalhes do cartão.

use gpui_kit::component::button::*;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::component::{ActiveTheme, Sizable};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, FontWeight, Hsla, Pixels, Point, SharedString, Window, div, px,
    relative,
};

use super::{FocoApp, today};
use crate::model::{Priority, Subtask, Task as Todo};
use crate::{quickadd, stats};

/// Valor transportado ao arrastar um cartão.
#[derive(Clone)]
pub(super) struct DragCard {
    id: u64,
    title: SharedString,
    color: Hsla,
}

impl DragCard {
    pub(super) fn new(id: u64, title: &str, color: Hsla) -> Self {
        Self { id, title: title.to_string().into(), color }
    }

    pub(super) fn id(&self) -> u64 {
        self.id
    }
}

/// Pré-visualização desenhada debaixo do rato enquanto se arrasta.
pub(super) struct DragPreview(pub(super) DragCard);

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .w(px(250.))
            .px_3()
            .py_2()
            .rounded_md()
            .border_l_4()
            .border_color(self.0.color)
            .bg(theme.secondary)
            .shadow_lg()
            .opacity(0.9)
            .text_sm()
            .child(self.0.title.clone())
    }
}

/// Campo do painel de detalhes, para gravar só o que mudou.
#[derive(Clone, Copy)]
pub(super) enum Field {
    Title,
    Notes,
    Due,
}

pub(super) fn priority_color(p: Priority, cx: &App) -> Hsla {
    let theme = cx.theme();
    match p {
        Priority::High => theme.danger,
        Priority::Medium => theme.warning,
        Priority::Low => theme.info,
    }
}

impl FocoApp {
    // ---------- ações ----------

    pub(super) fn select_task(&mut self, id: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = id;
        if let Some(t) = id.and_then(|id| self.data.task(id)).cloned() {
            self.d_title.update(cx, |s, cx| s.set_value(t.title.clone(), window, cx));
            self.d_notes.update(cx, |s, cx| s.set_value(t.notes.clone(), window, cx));
            let due = t.due.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default();
            self.d_due.update(cx, |s, cx| s.set_value(due, window, cx));
            self.d_subtask.update(cx, |s, cx| s.set_value("", window, cx));
        }
        cx.notify();
    }

    /// Grava no cartão aberto o campo que mudou no painel.
    pub(super) fn apply_detail(&mut self, field: Field, cx: &mut Context<Self>) {
        let Some(id) = self.selected else { return };
        let value = match field {
            Field::Title => self.d_title.read(cx).value().to_string(),
            Field::Notes => self.d_notes.read(cx).value().to_string(),
            Field::Due => self.d_due.read(cx).value().to_string(),
        };
        let Some(t) = self.data.task_mut(id) else { return };
        let changed = match field {
            Field::Title => {
                let v = value.trim();
                // Um título vazio não é gravado (o cartão ficaria invisível).
                if v.is_empty() || v == t.title {
                    false
                } else {
                    t.title = v.to_string();
                    true
                }
            }
            Field::Notes => {
                if value == t.notes {
                    false
                } else {
                    t.notes = value;
                    true
                }
            }
            Field::Due => {
                let v = value.trim().trim_start_matches('@');
                let new = if v.is_empty() { Some(None) } else { quickadd::parse_date(v, today()).map(Some) };
                // Enquanto a data está a meio de ser escrita, fica a anterior.
                match new {
                    Some(d) if d != t.due => {
                        t.due = d;
                        true
                    }
                    _ => false,
                }
            }
        };
        if changed {
            self.save();
            cx.notify();
        }
    }

    pub(super) fn add_subtask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.d_subtask.read(cx).value().trim().to_string();
        let Some(id) = self.selected else { return };
        if text.is_empty() {
            return;
        }
        if let Some(t) = self.data.task_mut(id) {
            t.subtasks.push(Subtask { text, done: false });
        }
        self.d_subtask.update(cx, |s, cx| s.set_value("", window, cx));
        self.save();
        cx.notify();
    }

    pub(super) fn add_column(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.new_col_input.read(cx).value().trim().to_string();
        if name.is_empty() {
            return;
        }
        self.data.add_column(name);
        self.new_col_input.update(cx, |s, cx| s.set_value("", window, cx));
        self.save();
        cx.notify();
    }

    fn start_rename_column(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.data.column(id).map(|c| c.name.clone()) else { return };
        self.editing_column = Some(id);
        self.col_name_input.update(cx, |s, cx| {
            s.set_value(name, window, cx);
            s.focus(window, cx);
        });
        cx.notify();
    }

    pub(super) fn finish_rename_column(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.editing_column.take() else { return };
        let name = self.col_name_input.read(cx).value().trim().to_string();
        if !name.is_empty() {
            if let Some(c) = self.data.columns.iter_mut().find(|c| c.id == id) {
                c.name = name;
            }
            self.save();
        }
        cx.notify();
    }

    fn drop_card(&mut self, card: u64, col: u64, before: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(done) = self.data.move_task(card, col, before) {
            if done {
                self.on_task_completed(card, window);
            }
            self.save();
            cx.notify();
        }
    }

    // ---------- quadro ----------

    /// Kanban de um projeto (`None` = tarefas sem projeto).
    pub(super) fn render_board(&self, project_id: Option<u64>, cx: &mut Context<Self>) -> AnyElement {
        let name = project_id.and_then(|id| self.data.project(id)).map(|p| p.name.clone());
        let ids: Vec<u64> = self.data.columns.iter().map(|c| c.id).collect();
        let columns: Vec<AnyElement> = ids.into_iter().map(|id| self.render_column(id, name.as_deref(), cx)).collect();

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_3()
            .child(self.render_project_header(project_id, cx))
            .child(Input::new(&self.quick_input))
            .child(
                div()
                    .id("board")
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .gap_3()
                    .items_start()
                    .overflow_x_scroll()
                    .children(columns)
                    .child(div().w(px(220.)).flex_none().child(Input::new(&self.new_col_input).small())),
            )
            .into_any_element()
    }

    fn render_column(&self, col_id: u64, project: Option<&str>, cx: &mut Context<Self>) -> AnyElement {
        let Some(col) = self.data.column(col_id).cloned() else {
            return div().into_any_element();
        };
        let theme = cx.theme();
        let (panel, border, muted, primary, hover) =
            (theme.sidebar, theme.border, theme.muted_foreground, theme.primary, theme.list_hover);

        let cards: Vec<Todo> = self
            .data
            .column_tasks(col_id)
            .into_iter()
            .filter(|t| match project {
                Some(p) => t.project.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(p)),
                None => t.project.is_none(),
            })
            .cloned()
            .collect();
        let count = cards.len();
        let card_elems: Vec<AnyElement> = cards.iter().map(|t| self.render_card(t, col_id, cx)).collect();
        let n_cols = self.data.columns.len();
        let idx = self.data.columns.iter().position(|c| c.id == col_id).unwrap_or(0);
        let editing = self.editing_column == Some(col_id);
        let kind = if col.done {
            "✓ conclui"
        } else if col.doing {
            "▶ foco"
        } else {
            ""
        };

        let header = div()
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .py_1()
            .when(editing, |d| d.child(div().flex_1().child(Input::new(&self.col_name_input).small())))
            .when(!editing, |d| {
                d.child(
                    div()
                        .id(SharedString::from(format!("colname-{col_id}")))
                        .flex_1()
                        .min_w_0()
                        .cursor_pointer()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(col.name.clone())
                        .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                            if ev.click_count() >= 2 {
                                this.start_rename_column(col_id, window, cx);
                            }
                        })),
                )
                .when(!kind.is_empty(), |d| d.child(div().text_xs().text_color(muted).child(kind)))
                .child(div().text_xs().text_color(muted).px_1().child(count.to_string()))
            })
            .child(
                Button::new(SharedString::from(format!("colmenu-{col_id}")))
                    .xsmall()
                    .ghost()
                    .label(if editing { "✓" } else { "✎" })
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        if this.editing_column == Some(col_id) {
                            this.finish_rename_column(cx);
                        } else {
                            this.start_rename_column(col_id, window, cx);
                        }
                    })),
            );

        // Opções da coluna, visíveis enquanto a estás a editar.
        let options = editing.then(|| {
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .px_2()
                .when(idx > 0, |d| {
                    d.child(
                        Button::new(SharedString::from(format!("colleft-{col_id}")))
                            .xsmall()
                            .outline()
                            .label("◀")
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.data.move_column(col_id, -1);
                                this.save();
                                cx.notify();
                            })),
                    )
                })
                .when(idx + 1 < n_cols, |d| {
                    d.child(
                        Button::new(SharedString::from(format!("colright-{col_id}")))
                            .xsmall()
                            .outline()
                            .label("▶")
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.data.move_column(col_id, 1);
                                this.save();
                                cx.notify();
                            })),
                    )
                })
                .child(
                    Button::new(SharedString::from(format!("coldoing-{col_id}")))
                        .xsmall()
                        .when(col.doing, |b| b.primary())
                        .when(!col.doing, |b| b.outline())
                        .label("▶ Em curso")
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            let doing = !this.data.column(col_id).is_some_and(|c| c.doing);
                            this.data.set_column_kind(col_id, false, doing);
                            this.save();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new(SharedString::from(format!("coldone-{col_id}")))
                        .xsmall()
                        .when(col.done, |b| b.primary())
                        .when(!col.done, |b| b.outline())
                        .label("✓ Conclui")
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            let done = !this.data.column(col_id).is_some_and(|c| c.done);
                            this.data.set_column_kind(col_id, done, false);
                            this.save();
                            cx.notify();
                        })),
                )
                .when(n_cols > 1, |d| {
                    d.child(
                        Button::new(SharedString::from(format!("coldel-{col_id}")))
                            .xsmall()
                            .danger()
                            .label("Apagar")
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.editing_column = None;
                                if this.data.delete_column(col_id) {
                                    this.flash("Coluna apagada — os cartões passaram para a primeira coluna.");
                                    this.save();
                                }
                                cx.notify();
                            })),
                    )
                })
        });

        div()
            .id(SharedString::from(format!("col-{col_id}")))
            .w(px(270.))
            .flex_none()
            .max_h_full()
            .flex()
            .flex_col()
            .gap_2()
            .p_2()
            .rounded_lg()
            .bg(panel)
            .border_1()
            .border_color(border)
            .drag_over::<DragCard>(move |s, _, _, _| s.border_color(primary).bg(hover))
            .on_drop(cx.listener(move |this, card: &DragCard, window, cx| {
                this.drop_card(card.id, col_id, None, window, cx);
            }))
            .child(header)
            .when_some(options, |d, o| d.child(o))
            .child(
                div()
                    .id(SharedString::from(format!("colcards-{col_id}")))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .min_h(px(60.))
                    .overflow_y_scroll()
                    .children(card_elems)
                    .when(count == 0, |d| {
                        d.child(div().p_3().text_xs().text_color(muted).text_center().child("Larga aqui um cartão"))
                    }),
            )
            .into_any_element()
    }

    fn render_card(&self, t: &Todo, col_id: u64, cx: &mut Context<Self>) -> AnyElement {
        let id = t.id;
        let prio = priority_color(t.priority, cx);
        let theme = cx.theme();
        let (card_bg, border, muted, danger, primary, success, hover) = (
            theme.secondary,
            theme.border,
            theme.muted_foreground,
            theme.danger,
            theme.primary,
            theme.success,
            theme.list_hover,
        );
        let selected = self.selected == Some(id);
        let focused_here = self.pomo.is_running() && self.pomo.task_id == Some(id);
        let today = today();

        let mut meta: Vec<AnyElement> = Vec::new();
        if let Some(d) = t.due {
            let overdue = t.is_overdue(today);
            let label = if d == today {
                "hoje".to_string()
            } else if Some(d) == today.succ_opt() {
                "amanhã".to_string()
            } else {
                d.format("%d/%m").to_string()
            };
            meta.push(
                div()
                    .text_color(if overdue { danger } else { muted })
                    .child(format!("📅 {label}"))
                    .into_any_element(),
            );
        }
        if !t.subtasks.is_empty() {
            let done = t.subtasks.iter().filter(|s| s.done).count();
            let all = done == t.subtasks.len();
            meta.push(
                div()
                    .text_color(if all { success } else { muted })
                    .child(format!("☑ {done}/{}", t.subtasks.len()))
                    .into_any_element(),
            );
        }
        if !t.notes.trim().is_empty() {
            meta.push(div().child("📝").into_any_element());
        }
        if t.focus_secs > 0 {
            meta.push(div().child(format!("⏱ {}", stats::fmt_duration(t.focus_secs))).into_any_element());
        }
        let progress = (!t.subtasks.is_empty())
            .then(|| t.subtasks.iter().filter(|s| s.done).count() as f32 / t.subtasks.len() as f32);

        let drag = DragCard { id, title: t.title.clone().into(), color: prio };

        div()
            .id(SharedString::from(format!("card-{id}")))
            .flex()
            .flex_col()
            .gap_1()
            .px_3()
            .py_2()
            .rounded_md()
            .border_1()
            .border_color(if selected { primary } else { border })
            .bg(card_bg)
            .cursor_grab()
            .hover(move |s| s.bg(hover))
            .on_drag(drag, |d: &DragCard, _: Point<Pixels>, _, cx| cx.new(|_| DragPreview(d.clone())))
            // Largar em cima de um cartão põe o arrastado antes dele.
            .drag_over::<DragCard>(move |s, _, _, _| s.border_t_4().border_color(primary))
            .on_drop(cx.listener(move |this, card: &DragCard, window, cx| {
                this.drop_card(card.id, col_id, Some(id), window, cx);
            }))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                let next = if this.selected == Some(id) { None } else { Some(id) };
                this.select_task(next, window, cx);
            }))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_2()
                    .child(div().mt(px(6.)).size(px(8.)).flex_none().rounded_full().bg(prio))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .when(t.done, |d| d.line_through().text_color(muted))
                            .child(format!("{}{}", if focused_here { "▶ " } else { "" }, t.title)),
                    )
                    .when(!t.done && !focused_here, |d| {
                        d.child(
                            Button::new(SharedString::from(format!("cfocus-{id}")))
                                .xsmall()
                                .ghost()
                                .label("▶")
                                .tooltip("Focar neste cartão")
                                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                    cx.stop_propagation();
                                    this.start_focus(Some(id), window);
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .when(!meta.is_empty(), |d| {
                d.child(div().flex().flex_wrap().gap_3().text_xs().text_color(muted).children(meta))
            })
            .when_some(progress, |d, p| {
                d.child(
                    div()
                        .h(px(3.))
                        .w_full()
                        .rounded_full()
                        .bg(border)
                        .child(div().h_full().rounded_full().bg(success).w(relative(p))),
                )
            })
            .into_any_element()
    }

    // ---------- painel de detalhes ----------

    pub(super) fn render_details(&self, id: u64, cx: &mut Context<Self>) -> AnyElement {
        let Some(t) = self.data.task(id).cloned() else {
            return div().into_any_element();
        };
        let theme = cx.theme();
        let (bg, border, muted, fg) = (theme.sidebar, theme.sidebar_border, theme.muted_foreground, theme.foreground);
        let col_name = self.data.column(t.column).map(|c| c.name.clone()).unwrap_or_default();

        let prio_buttons: Vec<AnyElement> = [Priority::High, Priority::Medium, Priority::Low]
            .into_iter()
            .map(|p| {
                Button::new(SharedString::from(format!("dprio-{}", p.label())))
                    .xsmall()
                    .when(t.priority == p, |b| b.primary())
                    .when(t.priority != p, |b| b.outline())
                    .label(p.label())
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if let Some(task) = this.data.task_mut(id) {
                            task.priority = p;
                        }
                        this.save();
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();

        let cols: Vec<(u64, String)> = self.data.columns.iter().map(|c| (c.id, c.name.clone())).collect();
        let col_buttons: Vec<AnyElement> = cols
            .into_iter()
            .map(|(cid, name)| {
                Button::new(SharedString::from(format!("dcol-{cid}")))
                    .xsmall()
                    .when(t.column == cid, |b| b.primary())
                    .when(t.column != cid, |b| b.outline())
                    .label(name)
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.drop_card(id, cid, None, window, cx);
                    }))
                    .into_any_element()
            })
            .collect();

        // Projeto: "Sem projeto" + todos os projetos (os concluídos só se for o atual).
        let mut proj_opts: Vec<(Option<String>, String)> = vec![(None, "Sem projeto".into())];
        for p in &self.data.projects {
            let current = t.project.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(&p.name));
            if p.status != crate::model::ProjectStatus::Done || current {
                proj_opts.push((Some(p.name.clone()), p.name.clone()));
            }
        }
        let proj_buttons: Vec<AnyElement> = proj_opts
            .into_iter()
            .enumerate()
            .map(|(i, (value, text))| {
                let on = match (&value, &t.project) {
                    (None, None) => true,
                    (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
                    _ => false,
                };
                Button::new(SharedString::from(format!("dproj-{i}")))
                    .xsmall()
                    .when(on, |b| b.primary())
                    .when(!on, |b| b.outline())
                    .label(text)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if let Some(task) = this.data.task_mut(id) {
                            task.project = value.clone();
                        }
                        this.save();
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();

        let subtasks: Vec<AnyElement> = t
            .subtasks
            .iter()
            .enumerate()
            .map(|(i, s)| {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Checkbox::new(SharedString::from(format!("sub-{id}-{i}")))
                            .checked(s.done)
                            .label(s.text.clone())
                            .on_change(cx.listener(move |this, v: &bool, _, cx| {
                                if let Some(st) = this.data.task_mut(id).and_then(|t| t.subtasks.get_mut(i)) {
                                    st.done = *v;
                                }
                                this.save();
                                cx.notify();
                            })),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new(SharedString::from(format!("subdel-{id}-{i}")))
                            .xsmall()
                            .ghost()
                            .label("✕")
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                if let Some(t) = this.data.task_mut(id) {
                                    if i < t.subtasks.len() {
                                        t.subtasks.remove(i);
                                    }
                                }
                                this.save();
                                cx.notify();
                            })),
                    )
                    .into_any_element()
            })
            .collect();
        let sub_done = t.subtasks.iter().filter(|s| s.done).count();

        let label = |text: String| div().text_xs().text_color(muted).child(text);
        let created = t.created.format("%d/%m/%Y").to_string();
        let sub_label = if t.subtasks.is_empty() {
            "Subtarefas".to_string()
        } else {
            format!("Subtarefas · {sub_done}/{}", t.subtasks.len())
        };

        div()
            .id("details")
            .w(px(340.))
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
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(div().flex_1().text_xs().text_color(muted).child(format!("{col_name} · criada a {created}")))
                    .child(Button::new("dclose").xsmall().ghost().label("✕").on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| this.select_task(None, window, cx),
                    ))),
            )
            .child(Input::new(&self.d_title))
            .child(label("Prioridade".into()))
            .child(div().flex().gap_1().children(prio_buttons))
            .child(label("Coluna".into()))
            .child(div().flex().flex_wrap().gap_1().children(col_buttons))
            .child(label("Prazo".into()))
            .child(Input::new(&self.d_due).small())
            .child(label("Projeto".into()))
            .child(div().flex().flex_wrap().gap_1().children(proj_buttons))
            .child(label(sub_label))
            .children(subtasks)
            .child(Input::new(&self.d_subtask).small())
            .child(label("Notas".into()))
            .child(div().h(px(140.)).child(Textarea::new(&self.d_notes).h_full()))
            .when(t.focus_secs > 0, |d| {
                d.child(label(format!("⏱ {} de foco neste cartão", stats::fmt_duration(t.focus_secs))))
            })
            .child(
                div()
                    .flex()
                    .gap_2()
                    .pt_2()
                    .when(!t.done, |d| {
                        d.child(Button::new("dfocus").small().primary().label("▶ Focar").on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.start_focus(Some(id), window);
                                cx.notify();
                            },
                        )))
                    })
                    .child(div().flex_1())
                    .child(Button::new("ddel").small().danger().label("Apagar cartão").on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.data.delete_task(id);
                            this.selected = None;
                            this.save();
                            cx.notify();
                        },
                    ))),
            )
            .into_any_element()
    }
}
