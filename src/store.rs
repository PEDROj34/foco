//! Guarda os dados em %APPDATA%\Foco\data.json.

use std::path::PathBuf;

use anyhow::{Context, Result};

use crate::model::Data;

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Foco")
}

fn data_file() -> PathBuf {
    data_dir().join("data.json")
}

/// Carrega os dados; se o ficheiro não existir começa vazio.
/// Se estiver corrompido, guarda uma cópia `.bak` e começa vazio, para não perder nada.
pub fn load() -> Data {
    let path = data_file();
    let mut data = match std::fs::read_to_string(&path) {
        Err(_) => Data::default(),
        Ok(text) => match serde_json::from_str(&text) {
            Ok(data) => data,
            Err(err) => {
                eprintln!("data.json inválido ({err}); a guardar cópia em data.json.bak");
                let _ = std::fs::copy(&path, path.with_extension("json.bak"));
                Data::default()
            }
        },
    };
    data.normalize();
    data
}

/// Grava de forma atómica: escreve num temporário e renomeia.
pub fn save(data: &Data) -> Result<()> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir).with_context(|| format!("criar {}", dir.display()))?;
    let path = data_file();
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(data)?;
    std::fs::write(&tmp, json).with_context(|| format!("escrever {}", tmp.display()))?;
    std::fs::rename(&tmp, &path).with_context(|| format!("substituir {}", path.display()))?;
    Ok(())
}
