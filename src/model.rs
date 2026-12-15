//! Dados da app: tarefas, sessões de foco e definições.

use chrono::{DateTime, Local, NaiveDate};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Priority {
    High,
    Medium,
    Low,
}

impl Priority {
    pub fn label(self) -> &'static str {
        match self {
            Priority::High => "Alta",
            Priority::Medium => "Média",
            Priority::Low => "Baixa",
        }
    }

}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Subtask {
    pub text: String,
    pub done: bool,
}

/// Uma coluna do quadro. `done`: largar aqui conclui a tarefa.
/// `doing`: é para aqui que vai um cartão quando começas um foco nele.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Column {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub doing: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Task {
    pub id: u64,
    pub title: String,
    pub done: bool,
    pub priority: Priority,
    pub due: Option<NaiveDate>,
    pub project: Option<String>,
    pub created: DateTime<Local>,
    pub completed_at: Option<DateTime<Local>>,
    #[serde(default)]
    pub focus_secs: u64,
    /// Coluna do quadro (0 = ainda não atribuída; corrigido em `Data::normalize`).
    #[serde(default)]
    pub column: u64,
    /// Posição dentro da coluna (menor = mais acima).
    #[serde(default)]
    pub order: i64,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub subtasks: Vec<Subtask>,
}

impl Task {
    pub fn is_overdue(&self, today: NaiveDate) -> bool {
        !self.done && self.due.is_some_and(|d| d < today)
    }
}

/// Um bloco de foco concluído (ou interrompido), para as estatísticas.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FocusSession {
    pub date: NaiveDate,
    pub task_id: Option<u64>,
    pub project: Option<String>,
    pub secs: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub focus_min: u32,
    pub short_break_min: u32,
    pub long_break_min: u32,
    pub cycles_before_long: u32,
    pub block_apps: bool,
    pub block_sites: bool,
    pub blocked_apps: Vec<String>,
    /// Apps da lista que estão desligadas (ficam na lista mas não são fechadas).
    pub disabled_apps: Vec<String>,
    pub blocked_sites: Vec<String>,
    /// Ao abrir, pedir elevação (UAC) para o bloqueio de sites funcionar.
    pub always_admin: bool,
}

impl Settings {
    /// Apps que são mesmo fechadas durante o foco.
    pub fn active_apps(&self) -> Vec<String> {
        self.blocked_apps.iter().filter(|a| !self.disabled_apps.contains(a)).cloned().collect()
    }

    pub fn app_enabled(&self, app: &str) -> bool {
        !self.disabled_apps.iter().any(|a| a == app)
    }

    pub fn set_app_enabled(&mut self, app: &str, enabled: bool) {
        self.disabled_apps.retain(|a| a != app);
        if !enabled {
            self.disabled_apps.push(app.to_string());
        }
    }

    pub fn remove_app(&mut self, app: &str) {
        self.blocked_apps.retain(|a| a != app);
        self.disabled_apps.retain(|a| a != app);
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            focus_min: 25,
            short_break_min: 5,
            long_break_min: 15,
            cycles_before_long: 4,
            block_apps: true,
            block_sites: true,
            always_admin: true,
            // O Discord fica na lista como exemplo, mas desligado.
            disabled_apps: vec!["discord.exe".into()],
            blocked_apps: vec!["discord.exe".into(), "steam.exe".into()],
            blocked_sites: vec![
                "youtube.com".into(),
                "instagram.com".into(),
                "tiktok.com".into(),
                "x.com".into(),
                "reddit.com".into(),
            ],
        }
    }
}

/// Estado de um projeto, para a grelha da página Projetos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProjectStatus {
    Active,
    Idea,
    Done,
}

impl ProjectStatus {
    pub fn label(self) -> &'static str {
        match self {
            ProjectStatus::Active => "Ativo",
            ProjectStatus::Idea => "Ideia",
            ProjectStatus::Done => "Concluído",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub id: u64,
    pub name: String,
    pub status: ProjectStatus,
    #[serde(default)]
    pub description: String,
    pub created: DateTime<Local>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Data {
    pub next_id: u64,
    pub tasks: Vec<Task>,
    pub sessions: Vec<FocusSession>,
    pub settings: Settings,
    pub columns: Vec<Column>,
    pub next_column_id: u64,
    pub projects: Vec<Project>,
    pub next_project_id: u64,
}

impl Data {
    /// Garante colunas por omissão e que cada tarefa está numa coluna que existe,
    /// coerente com `done`. Cria os projetos que só existiam como nome nas tarefas.
    /// Corre ao carregar (também migra dados antigos).
    pub fn normalize(&mut self) {
        let names: Vec<String> = self.tasks.iter().filter_map(|t| t.project.clone()).collect();
        for n in names {
            self.ensure_project(&n);
        }
        // Nome da tarefa igual ao do projeto (maiúsculas incluídas).
        for i in 0..self.tasks.len() {
            if let Some(p) = self.tasks[i].project.clone() {
                let canon = self.project_by_name(&p).map(|p| p.name.clone());
                self.tasks[i].project = canon;
            }
        }
        if self.columns.is_empty() {
            for (name, done, doing) in [("📥 Por fazer", false, false), ("🔄 Em curso", false, true), ("✅ Feito", true, false)] {
                self.next_column_id += 1;
                self.columns.push(Column { id: self.next_column_id, name: name.into(), done, doing });
            }
        }
        let first_open = self.first_open_column();
        let first_done = self.columns.iter().find(|c| c.done).map(|c| c.id);
        for t in &mut self.tasks {
            let col = self.columns.iter().find(|c| c.id == t.column);
            let ok = col.is_some_and(|c| c.done == t.done || (t.done && first_done.is_none()));
            if !ok {
                t.column = if t.done { first_done.unwrap_or(first_open) } else { first_open };
            }
        }
        for c in self.columns.clone() {
            self.renumber(c.id);
        }
    }

    pub fn column(&self, id: u64) -> Option<&Column> {
        self.columns.iter().find(|c| c.id == id)
    }

    fn first_open_column(&self) -> u64 {
        self.columns.iter().find(|c| !c.done).or(self.columns.first()).map(|c| c.id).unwrap_or(0)
    }

    /// Tarefas de uma coluna, por ordem.
    pub fn column_tasks(&self, col: u64) -> Vec<&Task> {
        let mut v: Vec<&Task> = self.tasks.iter().filter(|t| t.column == col).collect();
        v.sort_by_key(|t| (t.order, t.id));
        v
    }

    fn renumber(&mut self, col: u64) {
        let ids: Vec<u64> = self.column_tasks(col).iter().map(|t| t.id).collect();
        for (i, id) in ids.into_iter().enumerate() {
            if let Some(t) = self.task_mut(id) {
                t.order = i as i64;
            }
        }
    }

    /// Move a tarefa para `col`, antes da tarefa `before` (ou para o fim).
    /// Atualiza `done` conforme a coluna. Devolve `Some(true)` se a tarefa ficou concluída.
    pub fn move_task(&mut self, id: u64, col: u64, before: Option<u64>) -> Option<bool> {
        let col_done = self.column(col)?.done;
        if before == Some(id) {
            return None;
        }
        let mut ids: Vec<u64> = self.column_tasks(col).iter().map(|t| t.id).filter(|x| *x != id).collect();
        let pos = before.and_then(|b| ids.iter().position(|x| *x == b)).unwrap_or(ids.len());
        ids.insert(pos, id);
        let old_col = self.task(id)?.column;
        {
            let t = self.task_mut(id)?;
            t.column = col;
            if t.done != col_done {
                t.done = col_done;
                t.completed_at = col_done.then(Local::now);
            }
        }
        for (i, x) in ids.into_iter().enumerate() {
            if let Some(t) = self.task_mut(x) {
                t.order = i as i64;
            }
        }
        if old_col != col {
            self.renumber(old_col);
        }
        Some(col_done)
    }

    pub fn add_task(&mut self, mut task: Task) -> u64 {
        self.next_id += 1;
        task.id = self.next_id;
        if task.column == 0 || self.column(task.column).is_none() {
            task.column = self.first_open_column();
        }
        task.order = self.column_tasks(task.column).len() as i64;
        self.tasks.push(task);
        self.next_id
    }

    pub fn add_column(&mut self, name: String) {
        self.next_column_id += 1;
        // Novas colunas entram antes da primeira coluna "feito".
        let pos = self.columns.iter().position(|c| c.done).unwrap_or(self.columns.len());
        self.columns.insert(pos, Column { id: self.next_column_id, name, done: false, doing: false });
    }

    /// Apaga uma coluna e passa os cartões dela para a primeira coluna que sobra.
    pub fn delete_column(&mut self, id: u64) -> bool {
        if self.columns.len() <= 1 {
            return false;
        }
        self.columns.retain(|c| c.id != id);
        for t in self.tasks.iter_mut().filter(|t| t.column == id) {
            t.column = 0;
        }
        self.normalize();
        true
    }

    pub fn move_column(&mut self, id: u64, delta: i32) {
        if let Some(i) = self.columns.iter().position(|c| c.id == id) {
            let j = i as i32 + delta;
            if j >= 0 && (j as usize) < self.columns.len() {
                self.columns.swap(i, j as usize);
            }
        }
    }

    /// Marca a coluna como "concluída" ou "em curso" (só uma "em curso").
    pub fn set_column_kind(&mut self, id: u64, done: bool, doing: bool) {
        for c in &mut self.columns {
            if doing && c.id != id {
                c.doing = false;
            }
            if c.id == id {
                c.done = done;
                c.doing = doing && !done;
            }
        }
        // Os cartões da coluna passam a seguir o novo tipo.
        let now = Local::now();
        for t in self.tasks.iter_mut().filter(|t| t.column == id) {
            if t.done != done {
                t.done = done;
                t.completed_at = done.then_some(now);
            }
        }
    }

    pub fn task(&self, id: u64) -> Option<&Task> {
        self.tasks.iter().find(|t| t.id == id)
    }

    pub fn task_mut(&mut self, id: u64) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|t| t.id == id)
    }

    /// Conclui/reabre uma tarefa, levando-a para a primeira coluna "feito"/"por fazer".
    /// Devolve o novo estado.
    pub fn toggle_done(&mut self, id: u64) -> bool {
        let Some(done) = self.task(id).map(|t| !t.done) else { return false };
        let target = if done {
            self.columns.iter().find(|c| c.done).map(|c| c.id)
        } else {
            Some(self.first_open_column())
        };
        match target {
            Some(col) => {
                self.move_task(id, col, None);
            }
            None => {
                // Sem coluna "feito": muda só o estado.
                if let Some(t) = self.task_mut(id) {
                    t.done = done;
                    t.completed_at = done.then(Local::now);
                }
            }
        }
        done
    }

    /// Coluna "em curso" (para onde vai um cartão quando começa o foco nele).
    pub fn doing_column(&self) -> Option<u64> {
        self.columns.iter().find(|c| c.doing && !c.done).map(|c| c.id)
    }

    pub fn delete_task(&mut self, id: u64) {
        self.tasks.retain(|t| t.id != id);
    }

    // ---------- projetos ----------

    pub fn project(&self, id: u64) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    pub fn project_by_name(&self, name: &str) -> Option<&Project> {
        self.projects.iter().find(|p| p.name.eq_ignore_ascii_case(name.trim()))
    }

    /// Devolve o id do projeto com este nome, criando-o (ativo) se ainda não existir.
    pub fn ensure_project(&mut self, name: &str) -> Option<u64> {
        let name = name.trim().trim_start_matches('+').trim();
        if name.is_empty() {
            return None;
        }
        if let Some(p) = self.project_by_name(name) {
            return Some(p.id);
        }
        self.next_project_id += 1;
        self.projects.push(Project {
            id: self.next_project_id,
            name: name.to_string(),
            status: ProjectStatus::Active,
            description: String::new(),
            created: Local::now(),
        });
        Some(self.next_project_id)
    }

    /// Tarefas de um projeto (`None` = tarefas sem projeto).
    pub fn project_tasks(&self, name: Option<&str>) -> Vec<&Task> {
        self.tasks
            .iter()
            .filter(|t| match (name, t.project.as_deref()) {
                (None, None) => true,
                (Some(n), Some(p)) => p.eq_ignore_ascii_case(n),
                _ => false,
            })
            .collect()
    }

    /// Muda o nome do projeto (e das tarefas dele). Falha se o nome estiver vazio ou já existir.
    pub fn rename_project(&mut self, id: u64, new: &str) -> bool {
        let new = new.trim().trim_start_matches('+').trim().to_string();
        if new.is_empty() || self.projects.iter().any(|p| p.id != id && p.name.eq_ignore_ascii_case(&new)) {
            return false;
        }
        let Some(old) = self.project(id).map(|p| p.name.clone()) else { return false };
        for t in &mut self.tasks {
            if t.project.as_deref().is_some_and(|p| p.eq_ignore_ascii_case(&old)) {
                t.project = Some(new.clone());
            }
        }
        for s in &mut self.sessions {
            if s.project.as_deref().is_some_and(|p| p.eq_ignore_ascii_case(&old)) {
                s.project = Some(new.clone());
            }
        }
        if let Some(p) = self.projects.iter_mut().find(|p| p.id == id) {
            p.name = new;
        }
        true
    }

    /// Apaga o projeto. Com `delete_tasks` as tarefas dele também são apagadas;
    /// sem isso ficam como "sem projeto". Devolve os ids das tarefas apagadas.
    pub fn delete_project(&mut self, id: u64, delete_tasks: bool) -> Vec<u64> {
        let Some(name) = self.project(id).map(|p| p.name.clone()) else { return Vec::new() };
        let in_project = |t: &Task| t.project.as_deref().is_some_and(|p| p.eq_ignore_ascii_case(&name));
        let mut removed = Vec::new();
        if delete_tasks {
            removed = self.tasks.iter().filter(|t| in_project(t)).map(|t| t.id).collect();
            self.tasks.retain(|t| !in_project(t));
        } else {
            for t in self.tasks.iter_mut().filter(|t| in_project(t)) {
                t.project = None;
            }
        }
        self.projects.retain(|p| p.id != id);
        removed
    }

    /// Tarefas com prazo num dia, por prioridade.
    pub fn tasks_on(&self, day: NaiveDate) -> Vec<&Task> {
        let mut v: Vec<&Task> = self.tasks.iter().filter(|t| t.due == Some(day)).collect();
        v.sort_by(|a, b| a.done.cmp(&b.done).then(a.priority.cmp(&b.priority)).then(a.id.cmp(&b.id)));
        v
    }

    /// Regista tempo de foco na sessão e na tarefa ligada (se houver).
    pub fn record_focus(&mut self, task_id: Option<u64>, secs: u64, date: NaiveDate) {
        if secs == 0 {
            return;
        }
        let project = task_id.and_then(|id| self.task(id)).and_then(|t| t.project.clone());
        if let Some(t) = task_id.and_then(|id| self.task_mut(id)) {
            t.focus_secs += secs;
        }
        self.sessions.push(FocusSession { date, task_id, project, secs });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(title: &str) -> Task {
        Task {
            id: 0,
            title: title.into(),
            done: false,
            priority: Priority::Medium,
            due: None,
            project: None,
            created: Local::now(),
            completed_at: None,
            focus_secs: 0,
            column: 0,
            order: 0,
            notes: String::new(),
            subtasks: vec![],
        }
    }

    fn board() -> (Data, u64, u64, u64) {
        let mut d = Data::default();
        d.normalize();
        let ids: Vec<u64> = d.columns.iter().map(|c| c.id).collect();
        (d, ids[0], ids[1], ids[2])
    }

    #[test]
    fn default_columns_and_migration() {
        let mut d = Data::default();
        let mut old = task("antiga feita");
        old.done = true;
        d.tasks.push(Task { id: 1, ..old });
        d.tasks.push(Task { id: 2, ..task("antiga") });
        d.normalize();
        assert_eq!(d.columns.len(), 3);
        assert!(d.columns[2].done && d.columns[1].doing);
        assert_eq!(d.task(1).unwrap().column, d.columns[2].id);
        assert_eq!(d.task(2).unwrap().column, d.columns[0].id);
    }

    #[test]
    fn move_reorders_and_marks_done() {
        let (mut d, todo, doing, done) = board();
        let a = d.add_task(task("a"));
        let b = d.add_task(task("b"));
        let c = d.add_task(task("c"));
        // c para antes de a
        d.move_task(c, todo, Some(a));
        let order: Vec<u64> = d.column_tasks(todo).iter().map(|t| t.id).collect();
        assert_eq!(order, vec![c, a, b]);
        // a para "em curso" e depois para "feito"
        assert_eq!(d.move_task(a, doing, None), Some(false));
        assert_eq!(d.move_task(a, done, None), Some(true));
        assert!(d.task(a).unwrap().done && d.task(a).unwrap().completed_at.is_some());
        let order: Vec<u64> = d.column_tasks(todo).iter().map(|t| t.id).collect();
        assert_eq!(order, vec![c, b]);
        assert_eq!(d.column_tasks(todo)[1].order, 1, "coluna de origem renumerada");
    }

    #[test]
    fn toggle_moves_between_columns() {
        let (mut d, todo, _, done) = board();
        let a = d.add_task(task("a"));
        assert!(d.toggle_done(a));
        assert_eq!(d.task(a).unwrap().column, done);
        assert!(!d.toggle_done(a));
        assert_eq!(d.task(a).unwrap().column, todo);
    }

    #[test]
    fn delete_column_keeps_cards() {
        let (mut d, todo, doing, _) = board();
        let a = d.add_task(task("a"));
        d.move_task(a, doing, None);
        assert!(d.delete_column(doing));
        assert_eq!(d.task(a).unwrap().column, todo);
        assert_eq!(d.doing_column(), None);
    }

    #[test]
    fn projects_migrate_rename_and_delete() {
        let mut d = Data::default();
        d.tasks.push(Task { id: 1, project: Some("Curso".into()), ..task("a") });
        d.tasks.push(Task { id: 2, project: Some("curso".into()), ..task("b") });
        d.tasks.push(Task { id: 3, ..task("solta") });
        d.normalize();
        assert_eq!(d.projects.len(), 1, "um só projeto, sem distinguir maiúsculas");
        assert_eq!(d.projects[0].status, ProjectStatus::Active);
        assert_eq!(d.task(2).unwrap().project.as_deref(), Some("Curso"), "nome canónico");
        assert_eq!(d.project_tasks(Some("CURSO")).len(), 2);
        assert_eq!(d.project_tasks(None).len(), 1);

        let id = d.projects[0].id;
        let other = d.ensure_project("Casa").unwrap();
        assert_eq!(d.ensure_project("+casa"), Some(other), "não duplica");
        assert!(!d.rename_project(id, "casa"), "nome já usado");
        assert!(d.rename_project(id, "Rust"));
        assert_eq!(d.task(1).unwrap().project.as_deref(), Some("Rust"));

        assert!(d.delete_project(id, false).is_empty());
        assert_eq!(d.task(1).unwrap().project, None, "tarefas ficam sem projeto");
        assert_eq!(d.projects.len(), 1);

        // Apagar com as tarefas: só as desse projeto desaparecem.
        d.task_mut(1).unwrap().project = Some("Casa".into());
        let removed = d.delete_project(other, true);
        assert_eq!(removed, vec![1]);
        assert!(d.task(1).is_none());
        assert!(d.task(2).is_some() && d.task(3).is_some());
        assert!(d.projects.is_empty());
    }

    #[test]
    fn tasks_on_day() {
        let (mut d, ..) = board();
        let day = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
        d.add_task(Task { due: Some(day), priority: Priority::Low, ..task("baixa") });
        d.add_task(Task { due: Some(day), priority: Priority::High, ..task("alta") });
        d.add_task(task("sem prazo"));
        let titles: Vec<&str> = d.tasks_on(day).iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, vec!["alta", "baixa"]);
    }

    #[test]
    fn app_toggles() {
        let mut s = Settings::default();
        assert_eq!(s.active_apps(), vec!["steam.exe".to_string()], "Discord vem desligado");
        s.set_app_enabled("discord.exe", true);
        assert!(s.app_enabled("discord.exe"));
        assert_eq!(s.active_apps().len(), 2);
        s.set_app_enabled("steam.exe", false);
        s.remove_app("steam.exe");
        assert!(s.disabled_apps.is_empty() && s.blocked_apps == vec!["discord.exe".to_string()]);
        // Dados antigos sem os campos novos: Discord desligado e admin ligado.
        let old: Settings = serde_json::from_str(r#"{"blocked_apps":["discord.exe"]}"#).unwrap();
        assert!(old.always_admin && old.active_apps().is_empty());
    }

    #[test]
    fn new_column_goes_before_done() {
        let (mut d, ..) = board();
        d.add_column("🧪 Revisão".into());
        assert_eq!(d.columns[2].name, "🧪 Revisão");
        assert!(d.columns[3].done);
    }
}
