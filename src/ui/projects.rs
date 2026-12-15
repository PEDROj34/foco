//! Página Projetos: grelha de cartões (ativos, ideias, concluídos) e o cabeçalho
//! do projeto por cima do Kanban.

use gpui_kit::component::button::*;
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme, Sizable};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, ClickEvent, Context, FontWeight, Hsla, SharedString, Window, div, px, relative};

use super::{FocoApp, View, today};
use crate::model::{Project, ProjectStatus};
use crate::stats;

const STATUSES: [ProjectStatus; 3] = [ProjectStatus::Active, ProjectStatus::Idea, ProjectStatus::Done];

impl FocoApp {
    // ---------- ações ----------

    /// Abre o Kanban de um projeto (`None` = tarefas sem projeto).
    pub(super) fn open_project(&mut self, id: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        self.view = View::Board(id);
        self.selected = None;
        self.editing_column = None;
        self.confirm_delete = None;
        if let Some(p) = id.and_then(|id| self.data.project(id)).cloned() {
            self.proj_name_input.update(cx, |s, cx| s.set_value(p.name.clone(), window, cx));
            self.proj_desc_input.update(cx, |s, cx| s.set_value(p.description.clone(), window, cx));
        }
        cx.notify();
    }

    pub(super) fn create_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.new_project_input.read(cx).value().trim().trim_start_matches('+').trim().to_string();
        if name.is_empty() {
            return;
        }
        if self.data.project_by_name(&name).is_some() {
            self.flash("Já existe um projeto com esse nome");
        } else {
            self.data.ensure_project(&name);
            self.save();
            self.flash(format!("Projeto \"{name}\" criado — clica no cartão para abrir o quadro"));
            self.new_project_input.update(cx, |s, cx| s.set_value("", window, cx));
        }
        cx.notify();
    }

    pub(super) fn rename_current_project(&mut self, cx: &mut Context<Self>) {
        let View::Board(Some(id)) = self.view else { return };
        let name = self.proj_name_input.read(cx).value().trim().to_string();
        if self.data.project(id).is_some_and(|p| p.name == name) {
            return;
        }
        if self.data.rename_project(id, &name) {
            self.save();
        } else {
            self.flash("O nome não pode ficar vazio nem ser igual ao de outro projeto");
        }
        cx.notify();
    }

    pub(super) fn save_project_description(&mut self, cx: &mut Context<Self>) {
        let View::Board(Some(id)) = self.view else { return };
        let desc = self.proj_desc_input.read(cx).value().to_string();
        let changed = match self.data.projects.iter_mut().find(|p| p.id == id) {
            Some(p) if p.description != desc => {
                p.description = desc;
                true
            }
            _ => false,
        };
        if changed {
            self.save();
            cx.notify();
        }
    }

    /// Apaga o projeto e, se `delete_tasks`, as tarefas dele (parando o foco se estiver numa delas).
    fn delete_project(&mut self, id: u64, delete_tasks: bool, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.data.project(id).map(|p| p.name.clone()).unwrap_or_default();
        let removed = self.data.delete_project(id, delete_tasks);
        if self.pomo.is_running() && self.pomo.task_id.is_some_and(|t| removed.contains(&t)) {
            let events = self.pomo.stop();
            self.handle_events(events, window);
            self.sync_sites();
        }
        self.save();
        self.view = View::Projects;
        self.selected = None;
        self.confirm_delete = None;
        self.flash(match (delete_tasks, removed.len()) {
            (true, n) if n > 0 => format!("Projeto \"{name}\" e as suas {n} tarefa(s) apagados."),
            (false, _) if !name.is_empty() => {
                format!("Projeto \"{name}\" apagado — as tarefas estão em \"Tarefas sem projeto\".")
            }
            _ => format!("Projeto \"{name}\" apagado."),
        });
        cx.notify();
    }

    fn set_project_status(&mut self, id: u64, status: ProjectStatus, cx: &mut Context<Self>) {
        if let Some(p) = self.data.projects.iter_mut().find(|p| p.id == id) {
            p.status = status;
        }
        self.save();
        cx.notify();
    }

    // ---------- página Projetos ----------

    pub(super) fn render_projects(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let mut page = div()
            .id("projects")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_4()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap_3()
                    .child(div().text_xl().font_weight(FontWeight::BOLD).child("Projetos"))
                    .child(div().text_xs().text_color(muted).child("Clica num projeto para abrir o quadro dele")),
            )
            .child(Input::new(&self.new_project_input));

        for status in STATUSES {
            let mut list: Vec<Project> = self.data.projects.iter().filter(|p| p.status == status).cloned().collect();
            list.sort_by_key(|p| p.name.to_lowercase());
            let (title, empty) = match status {
                ProjectStatus::Active => ("Ativos", "Ainda não tens projetos ativos."),
                ProjectStatus::Idea => ("Ideias por fazer", "Guarda aqui ideias de projetos para começar mais tarde."),
                ProjectStatus::Done => ("Concluídos", "Quando acabares um projeto, marca-o como concluído."),
            };
            let mut cards: Vec<AnyElement> = list.iter().map(|p| self.render_project_card(p, cx)).collect();
            // Tarefas sem projeto: um cartão próprio no fim dos ativos.
            if status == ProjectStatus::Active && !self.data.project_tasks(None).is_empty() {
                cards.push(self.render_loose_card(cx));
            }
            let n = list.len();
            page = page.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().text_base().font_weight(FontWeight::SEMIBOLD).child(title))
                            .child(div().text_xs().text_color(muted).child(n.to_string())),
                    )
                    .when(cards.is_empty(), |d| d.child(div().text_sm().text_color(muted).child(empty)))
                    .child(div().flex().flex_wrap().gap_3().children(cards)),
            );
        }
        page.into_any_element()
    }

    fn render_project_card(&self, p: &Project, cx: &mut Context<Self>) -> AnyElement {
        let id = p.id;
        let theme = cx.theme();
        let (card, border, muted, primary, danger, success) =
            (theme.secondary, theme.border, theme.muted_foreground, theme.primary, theme.danger, theme.success);
        let badge_color = status_color(p.status, cx);

        let tasks = self.data.project_tasks(Some(&p.name));
        let total = tasks.len();
        let done = tasks.iter().filter(|t| t.done).count();
        let open = total - done;
        let today = today();
        let overdue = tasks.iter().filter(|t| !t.done && t.due.is_some_and(|d| d < today)).count();
        let next_due = tasks.iter().filter(|t| !t.done).filter_map(|t| t.due).filter(|d| *d >= today).min();
        let focus: u64 = tasks.iter().map(|t| t.focus_secs).sum();
        let progress = if total == 0 { 0. } else { done as f32 / total as f32 };

        let mut meta: Vec<AnyElement> = vec![div().child(format!("{open} por fazer")).into_any_element()];
        if overdue > 0 {
            meta.push(div().text_color(danger).child(format!("{overdue} atrasada(s)")).into_any_element());
        }
        if let Some(d) = next_due {
            meta.push(div().child(format!("📅 {}", d.format("%d/%m"))).into_any_element());
        }
        if focus > 0 {
            meta.push(div().child(format!("⏱ {}", stats::fmt_duration(focus))).into_any_element());
        }
        let desc = if p.description.trim().is_empty() { "Sem descrição".to_string() } else { p.description.clone() };

        div()
            .id(SharedString::from(format!("pcard-{id}")))
            .w(px(250.))
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .rounded_lg()
            .bg(card)
            .border_1()
            .border_color(border)
            .cursor_pointer()
            .hover(move |s| s.border_color(primary))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_project(Some(id), window, cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(p.name.clone()))
                    .child(badge(p.status.label(), badge_color)),
            )
            .child(div().h(px(36.)).overflow_hidden().text_sm().text_color(muted).child(desc))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .h(px(4.))
                            .rounded_full()
                            .bg(border)
                            .child(div().h_full().rounded_full().bg(success).w(relative(progress))),
                    )
                    .child(div().text_xs().text_color(muted).child(format!("{done}/{total}"))),
            )
            .child(div().flex().flex_wrap().gap_3().text_xs().text_color(muted).children(meta))
            .into_any_element()
    }

    fn render_loose_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (border, muted, primary) = (theme.border, theme.muted_foreground, theme.primary);
        let open = self.data.project_tasks(None).iter().filter(|t| !t.done).count();
        div()
            .id("pcard-none")
            .w(px(250.))
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .rounded_lg()
            .border_1()
            .border_color(border)
            .cursor_pointer()
            .hover(move |s| s.border_color(primary))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.open_project(None, window, cx)))
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Tarefas sem projeto"))
            .child(div().text_sm().text_color(muted).child("Tarefas soltas, criadas sem +projeto."))
            .child(div().text_xs().text_color(muted).child(format!("{open} por fazer")))
            .into_any_element()
    }

    // ---------- cabeçalho do projeto (por cima do Kanban) ----------

    pub(super) fn render_project_header(&self, project_id: Option<u64>, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let back = Button::new("back-projects")
            .small()
            .ghost()
            .label("← Projetos")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.view = View::Projects;
                this.selected = None;
                cx.notify();
            }));

        let Some(p) = project_id.and_then(|id| self.data.project(id)).cloned() else {
            return div()
                .flex()
                .items_center()
                .gap_3()
                .child(back)
                .child(div().text_xl().font_weight(FontWeight::BOLD).child("Tarefas sem projeto"))
                .into_any_element();
        };
        let id = p.id;
        let n_tasks = self.data.project_tasks(Some(&p.name)).len();
        let status_buttons: Vec<AnyElement> = STATUSES
            .into_iter()
            .map(|st| {
                Button::new(SharedString::from(format!("pstatus-{}", st.label())))
                    .xsmall()
                    .when(p.status == st, |b| b.primary())
                    .when(p.status != st, |b| b.outline())
                    .label(st.label())
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_project_status(id, st, cx)))
                    .into_any_element()
            })
            .collect();

        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(back)
                    .child(div().w(px(280.)).child(Input::new(&self.proj_name_input)))
                    .child(div().flex().gap_1().children(status_buttons))
                    .child(div().flex_1())
                    .child(
                        Button::new("pdelete")
                            .xsmall()
                            .ghost()
                            .label("Apagar projeto")
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                // Sem tarefas não há nada a decidir: apaga já.
                                if n_tasks == 0 {
                                    this.delete_project(id, false, window, cx);
                                } else {
                                    this.confirm_delete = Some(id);
                                    cx.notify();
                                }
                            })),
                    ),
            )
            .when(self.confirm_delete == Some(id), |d| d.child(self.render_delete_confirm(&p.name, id, n_tasks, cx)))
            .child(Input::new(&self.proj_desc_input).small())
            .child(div().text_xs().text_color(muted).child(
                "Arrasta os cartões entre colunas · clica num cartão para ver os detalhes · o nome muda ao carregar Enter",
            ))
            .into_any_element()
    }
}

impl FocoApp {
    /// Barra de confirmação: apagar o projeto com as tarefas, ou mantê-las sem projeto.
    fn render_delete_confirm(&self, name: &str, id: u64, n_tasks: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (danger, muted) = (theme.danger, theme.muted_foreground);
        let tarefas = if n_tasks == 1 { "1 tarefa".to_string() } else { format!("{n_tasks} tarefas") };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(danger)
            .bg(danger.opacity(0.08))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("Apagar o projeto \"{name}\"? Tem {tarefas}.")),
            )
            .child(div().text_xs().text_color(muted).child(
                "Podes apagar também as tarefas (desaparecem do quadro e do calendário) ou mantê-las em \"Tarefas sem projeto\". Isto não se pode desfazer.",
            ))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("pdel-all")
                            .small()
                            .danger()
                            .label(format!("Apagar projeto e {tarefas}"))
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.delete_project(id, true, window, cx)
                            })),
                    )
                    .child(
                        Button::new("pdel-keep")
                            .small()
                            .outline()
                            .label("Apagar só o projeto (manter tarefas)")
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.delete_project(id, false, window, cx)
                            })),
                    )
                    .child(Button::new("pdel-cancel").small().ghost().label("Cancelar").on_click(cx.listener(
                        |this, _: &ClickEvent, _, cx| {
                            this.confirm_delete = None;
                            cx.notify();
                        },
                    ))),
            )
            .into_any_element()
    }
}

fn status_color(s: ProjectStatus, cx: &Context<FocoApp>) -> Hsla {
    let theme = cx.theme();
    match s {
        ProjectStatus::Active => theme.success,
        ProjectStatus::Idea => theme.warning,
        ProjectStatus::Done => theme.muted_foreground,
    }
}

fn badge(text: &str, color: Hsla) -> AnyElement {
    div()
        .flex_none()
        .px_2()
        .rounded_full()
        .text_xs()
        .text_color(color)
        .bg(color.opacity(0.15))
        .child(text.to_string())
        .into_any_element()
}
