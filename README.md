<p align="center"><img src="assets/logo.png" width="96" alt="Logo do Foco"></p>

<h1 align="center">Foco</h1>

<p align="center">Gestor de projetos e tarefas para Windows, com Pomodoro e bloqueio de distrações.<br>
Feito em Rust com <a href="https://www.gpui.rs/">GPUI</a> — rápido, leve e 100% local.</p>

## Funcionalidades

- **Projetos em cartões** — página em grelha com projetos *Ativos*, *Ideias por fazer* e *Concluídos*, com progresso, prazos e tempo de foco de cada um.
- **Kanban por projeto** — arrasta cartões entre colunas personalizáveis, com subtarefas, notas, prioridade e prazo.
- **Calendário** — vê o mês inteiro, acrescenta tarefas no dia que quiseres e arrasta-as entre dias.
- **Pomodoro** — blocos de foco e pausas configuráveis; focar num cartão move-o para "Em curso" e conta o tempo.
- **Bloqueio de distrações** — durante o foco fecha as apps que escolheres (cada uma com o seu interruptor) e bloqueia sites.
- **Entrada rápida** — `Estudar Rust !a +curso @amanhã` cria a tarefa com prioridade, projeto e prazo. Atalho global **Ctrl+Alt+T**.
- **Estatísticas** — tempo de foco por dia e por projeto, e sequência de dias.

## Instalar

1. Vai às [Releases](../../releases/latest) e descarrega o `FocoSetup-x.y.z.exe`.
2. Abre-o e segue o instalador (cria atalhos no menu Iniciar e, se quiseres, no ambiente de trabalho).

> O Windows SmartScreen pode avisar "O Windows protegeu o seu PC", porque o instalador não tem assinatura digital paga. Carrega em **Mais informações → Executar mesmo assim**.

O Foco pede permissão de administrador ao abrir: é necessária para bloquear sites (através do ficheiro `hosts` do Windows). Podes desligar isto em **Definições → Administrador**; nesse caso o bloqueio de sites fica desativado.

Requisitos: Windows 10/11 de 64 bits.

## Os teus dados

Tudo fica **só no teu computador**, num único ficheiro:

```
%APPDATA%\Foco\data.json
```

Não há contas, servidores nem telemetria. Para fazer cópia de segurança ou passar para outro PC, copia esse ficheiro. Desinstalar o Foco não o apaga.

## Compilar a partir do código

Precisas do [Rust](https://rustup.rs/) (toolchain MSVC) e, para o instalador, do [Inno Setup 6](https://jrsoftware.org/isinfo.php).

```powershell
git clone https://github.com/PEDROj34/foco.git
cd foco
cargo run --release              # compila e abre
cargo test                       # corre os testes
.\installer\build.ps1            # gera dist\FocoSetup-<versão>.exe
```

Se a pasta tiver um caminho muito longo e o link falhar com `LNK1104`, usa uma pasta de compilação curta, por exemplo `$env:CARGO_TARGET_DIR = 'C:\foco-target'`.

## Licença

[MIT](LICENSE)
