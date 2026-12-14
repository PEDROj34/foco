// Embute o ícone (assets/foco.ico) no foco.exe: aparece no Explorador, no atalho,
// na barra de tarefas e na janela.
fn main() {
    println!("cargo:rerun-if-changed=assets/foco.rc");
    println!("cargo:rerun-if-changed=assets/foco.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("assets/foco.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("não consegui compilar o ícone (assets/foco.rc)");
    }
}
