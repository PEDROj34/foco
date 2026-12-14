//! Bloqueio durante o foco:
//! - apps: fecha os processos cujo nome está na lista;
//! - sites: escreve um bloco marcado no ficheiro hosts do Windows (precisa de administrador)
//!   e retira-o no fim do foco, ao sair da app e no arranque (caso a app tenha caído).

use std::io::ErrorKind;
use std::path::PathBuf;

use sysinfo::{ProcessesToUpdate, System};

const BEGIN: &str = "# FOCO-BEGIN (gerado pela app Foco; sai sozinho no fim do foco)";
const END: &str = "# FOCO-END";

/// Processos que nunca fechamos, mesmo que alguém os ponha na lista.
const PROTECTED: &[&str] = &[
    "system", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe", "services.exe",
    "lsass.exe", "svchost.exe", "dwm.exe", "explorer.exe", "foco.exe", "conhost.exe",
    "fontdrvhost.exe", "sihost.exe", "ctfmon.exe", "taskhostw.exe", "runtimebroker.exe",
];

/// Normaliza "Discord" / "discord.EXE" → "discord.exe".
pub fn normalize_app(name: &str) -> Option<String> {
    let n = name.trim().trim_matches('"').to_lowercase();
    let n = n.rsplit(['\\', '/']).next().unwrap_or(&n).to_string();
    if n.is_empty() || n.contains(char::is_whitespace) && !n.ends_with(".exe") {
        return None;
    }
    let n = if n.ends_with(".exe") { n } else { format!("{n}.exe") };
    (!PROTECTED.contains(&n.as_str())).then_some(n)
}

/// Normaliza "https://www.YouTube.com/watch" → "youtube.com". Rejeita tudo o que não for domínio.
pub fn normalize_site(site: &str) -> Option<String> {
    let s = site.trim().to_lowercase();
    let s = s.split("://").last().unwrap_or(&s);
    let s = s.split(['/', '?', '#', ':']).next().unwrap_or("");
    let s = s.strip_prefix("www.").unwrap_or(s).trim_matches('.');
    let valid = s.contains('.')
        && s.len() <= 253
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
        && !s.split('.').any(|label| label.is_empty() || label.starts_with('-'));
    valid.then(|| s.to_string())
}

pub struct AppBlocker {
    /// `None` se o sysinfo não arrancar; aí o bloqueio de apps fica inativo.
    sys: Option<System>,
}

impl AppBlocker {
    pub fn new() -> Self {
        Self { sys: System::new().ok() }
    }

    /// Fecha os processos bloqueados; devolve os nomes que fechou.
    pub fn enforce(&mut self, blocked: &[String]) -> Vec<String> {
        let Some(sys) = self.sys.as_mut() else { return Vec::new() };
        if blocked.is_empty() {
            return Vec::new();
        }
        sys.refresh_processes(ProcessesToUpdate::All, true);
        let own_pid = std::process::id();
        let mut killed = Vec::new();
        for (pid, proc_) in sys.processes() {
            if pid.as_u32() == own_pid {
                continue;
            }
            let name = proc_.name().to_string_lossy().to_lowercase();
            if PROTECTED.contains(&name.as_str()) {
                continue;
            }
            if blocked.iter().any(|b| *b == name) && proc_.kill() && !killed.contains(&name) {
                killed.push(name);
            }
        }
        killed
    }

    /// Nomes das apps abertas agora que faz sentido bloquear: sem processos do Windows
    /// (pasta do sistema), sem os protegidos, sem repetidos, por ordem alfabética.
    pub fn running_apps(&mut self) -> Vec<String> {
        let Some(sys) = self.sys.as_mut() else { return Vec::new() };
        sys.refresh_processes(ProcessesToUpdate::All, true);
        let windir = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()).to_lowercase();
        let mut apps: Vec<String> = sys
            .processes()
            .values()
            .filter(|p| {
                p.exe()
                    .map(|e| e.to_string_lossy().to_lowercase())
                    .is_some_and(|e| !e.starts_with(&windir))
            })
            .filter_map(|p| normalize_app(&p.name().to_string_lossy()))
            .collect();
        apps.sort();
        apps.dedup();
        apps
    }
}

#[derive(Debug)]
pub enum HostsError {
    NeedsAdmin,
    Other(String),
}

impl std::fmt::Display for HostsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HostsError::NeedsAdmin => write!(f, "Para bloquear sites, abre o Foco como administrador"),
            HostsError::Other(e) => write!(f, "Erro no ficheiro hosts: {e}"),
        }
    }
}

fn hosts_path() -> PathBuf {
    let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
    root.join("System32").join("drivers").join("etc").join("hosts")
}

/// Tira o nosso bloco (se existir) de um texto do ficheiro hosts.
fn strip_block(text: &str) -> String {
    let mut out = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if line.starts_with("# FOCO-BEGIN") {
            inside = true;
            continue;
        }
        if inside {
            if line.starts_with(END) {
                inside = false;
            }
            continue;
        }
        out.push(line);
    }
    let mut s = out.join("\r\n");
    while s.ends_with("\r\n\r\n") {
        s.truncate(s.len() - 2);
    }
    if !s.is_empty() && !s.ends_with("\r\n") {
        s.push_str("\r\n");
    }
    s
}

fn with_block(text: &str, sites: &[String]) -> String {
    let mut s = strip_block(text);
    if sites.is_empty() {
        return s;
    }
    s.push_str("\r\n");
    s.push_str(BEGIN);
    s.push_str("\r\n");
    for site in sites {
        for host in [site.clone(), format!("www.{site}")] {
            s.push_str(&format!("0.0.0.0 {host}\r\n:: {host}\r\n"));
        }
    }
    s.push_str(END);
    s.push_str("\r\n");
    s
}

fn write_hosts(new_text: &str) -> Result<bool, HostsError> {
    let path = hosts_path();
    let current = std::fs::read_to_string(&path).map_err(|e| HostsError::Other(e.to_string()))?;
    if current.replace("\r\n", "\n") == new_text.replace("\r\n", "\n") {
        return Ok(false);
    }
    std::fs::write(&path, new_text).map_err(|e| match e.kind() {
        ErrorKind::PermissionDenied => HostsError::NeedsAdmin,
        _ => HostsError::Other(e.to_string()),
    })?;
    flush_dns();
    Ok(true)
}

/// Põe os sites no hosts. Devolve Ok(true) se mudou alguma coisa.
pub fn block_sites(sites: &[String]) -> Result<bool, HostsError> {
    let current = std::fs::read_to_string(hosts_path()).map_err(|e| HostsError::Other(e.to_string()))?;
    write_hosts(&with_block(&current, sites))
}

/// Retira o bloco do hosts (sem efeito se não houver).
pub fn unblock_sites() -> Result<bool, HostsError> {
    let current = std::fs::read_to_string(hosts_path()).map_err(|e| HostsError::Other(e.to_string()))?;
    if !current.contains("# FOCO-BEGIN") {
        return Ok(false);
    }
    write_hosts(&strip_block(&current))
}

/// Sabe se conseguimos editar o hosts (ou seja, se estamos como administrador).
pub fn can_edit_hosts() -> bool {
    std::fs::OpenOptions::new().append(true).open(hosts_path()).is_ok()
}

fn flush_dns() {
    let mut cmd = std::process::Command::new("ipconfig");
    cmd.arg("/flushdns");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = cmd.output();
}

/// Argumento passado à cópia elevada, para nunca voltar a pedir elevação (evita ciclos).
pub const NO_ELEVATE_ARG: &str = "--sem-elevar";

/// Volta a abrir o Foco como administrador (o Windows mostra o UAC).
/// Devolve `true` só se a nova cópia arrancou (`false` se cancelares o UAC).
pub fn relaunch_as_admin() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let exe = exe.to_string_lossy().replace('\'', "''");
    let mut cmd = std::process::Command::new("powershell");
    cmd.args(["-NoProfile", "-WindowStyle", "Hidden", "-Command"]).arg(format!(
        "try {{ Start-Process -FilePath '{exe}' -ArgumentList '{NO_ELEVATE_ARG}' -Verb RunAs -ErrorAction Stop; exit 0 }} catch {{ exit 1 }}"
    ));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.status().is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_apps() {
        assert_eq!(normalize_app("Discord").as_deref(), Some("discord.exe"));
        assert_eq!(normalize_app("C:\\Games\\Steam\\steam.EXE").as_deref(), Some("steam.exe"));
        assert_eq!(normalize_app("explorer"), None, "protegido");
        assert_eq!(normalize_app("   "), None);
    }

    #[test]
    fn normalizes_sites() {
        assert_eq!(normalize_site("https://www.YouTube.com/watch?v=1").as_deref(), Some("youtube.com"));
        assert_eq!(normalize_site("reddit.com").as_deref(), Some("reddit.com"));
        assert_eq!(normalize_site("localhost"), None);
        assert_eq!(normalize_site("bad host.com"), None);
        assert_eq!(normalize_site("evil.com\r\n1.2.3.4 bank.com"), None);
    }

    #[test]
    fn block_round_trip_keeps_user_lines() {
        let original = "# hosts do Windows\r\n127.0.0.1 meu.local\r\n";
        let blocked = with_block(original, &["youtube.com".into()]);
        assert!(blocked.contains("0.0.0.0 www.youtube.com"));
        assert!(blocked.starts_with(original));
        assert_eq!(strip_block(&blocked), original);
        // Aplicar duas vezes não duplica o bloco.
        assert_eq!(with_block(&blocked, &["youtube.com".into()]), blocked);
    }
}
