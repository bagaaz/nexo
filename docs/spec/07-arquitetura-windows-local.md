# 07 — Arquitetura da Versão Windows Local Mono-Usuário (Rust vs. Go)

> **Objetivo:** Especificar a arquitetura técnica *clean-room* da nossa versão do Plane feita sob medida para **um único usuário local no Windows 10/11**, ultraleve, instantânea, offline-first, com **telas fiéis ao Plane**, **API REST v1 compatível** e **servidor MCP nativo embutido**.

---

## 1. Por que o Plane Oficial é Pesado Localmente (Diagnóstico Observado)

No repositório `makeplane/plane` (`docker-compose.yml` / `AGENTS.md`), rodar o Plane localmente exige **8 a 10 processos/containers simultâneos**:
1. `plane-api` (Python / Django + Gunicorn workers)
2. `plane-worker` (Celery worker em Python)
3. `plane-beat` (Celery Beat scheduler)
4. `plane-live` (Node.js + Hocuspocus/Yjs WebSocket server)
5. `plane-web` + `plane-space` + `plane-admin` (Node.js / React Router SSR)
6. `plane-db` (PostgreSQL 15)
7. `plane-redis` (Redis / Valkey)
8. `plane-mq` (RabbitMQ)
9. `plane-minio` (MinIO S3 object storage) + `plane-proxy` (Caddy)

**Custo real observado dessa pilha no Windows (via Docker Desktop / WSL2):** `3,5 GB a 6 GB de RAM`, centenas de MB de I/O em repouso e `20–60s` de inicialização.

### O Salto Arquitetural para Mono-Usuário Local
Para **1 usuário local no Windows**, **100% dessa infraestrutura distribuída colapsa em UM ÚNICO EXECUTÁVEL NATIVO (`~12–20 MB`)**:
- **PostgreSQL** → **SQLite 3 embutido (`WAL` + `FTS5` + `JSONB`)** em arquivo único (`plane.db`).
- **MinIO / S3** → Pasta local `%LOCALAPPDATA%\Nexo\assets\`.
- **Redis + RabbitMQ + Celery** → Tasks assíncronas em memória (Tokio em Rust / Goroutines em Go) + canal de eventos interno (`SSE` / Tauri Events) para atualizar a UI na hora!
- **Hocuspocus / Yjs Live** → Persistência direta do JSON/HTML do editor TipTap em `< 1ms` no SQLite.
- **Python FastMCP separado** → Modo `nexo.exe mcp` (`stdio`) + endpoint `/mcp` (`Streamable HTTP`) **dentro do mesmo binário**!

---

## 2. Comparativo Técnico: **Rust** vs. **Go** para Windows Desktop Local

Ambos atendem muito bem, mas possuem trade-offs claros no Windows:

| Critério | **Rust (`Tauri v2` + `Axum` + `rusqlite`)** | **Go (`Wails v2/v3` + `chi/stdlib` + `modernc.org/sqlite`)** |
|---|---|---|
| **Shell Desktop Nativo no Windows** | **Tauri v2** (maduro, estável, usa `WebView2` nativo do Windows 10/11, System Tray, Global Shortcuts, File Dialogs, Auto-updater e gerador oficial `.msi` / `.exe` NSIS). | **Wails v2** (estável, também usa `WebView2`, mas v3 ainda em evolução; menos recursos nativos de janela/plugins prontos que Tauri v2). |
| **SQLite + FTS5 no Windows** | **`rusqlite` (`bundled` com C SQLite oficial + `fts5` + `json1`)** compilado estaticamente no `.exe` na velocidade máxima nativa do SQLite em C! | Opção A: `mattn/go-sqlite3` (exige `CGO` + MinGW no Windows, compilação mais lenta).<br>Opção B: `modernc.org/sqlite` (Go puro sem CGO, ~1.5x–2x mais lento que o C SQLite, mas ainda rápido). |
| **Consumo de Memória do Backend** | **`~8–15 MB` RSS** (sem Garbage Collector; latência previsível zero-pause). | **`~20–35 MB` RSS** (runtime Go + GC muito eficiente). |
| **Tamanho do Executável (`.exe`)** | **`~10–16 MB`** (com `strip = true`, `lto = true`, assets frontend comprimidos embutidos). | **`~15–25 MB`** (com `go:embed` dos assets frontend). |
| **Tempo de Boot Frio no Windows** | **`< 150 ms`** para abrir a janela + SQLite pronto. | **`~150–250 ms`** para abrir a janela + SQLite pronto. |
| **Servidor REST + MCP Simultâneo** | `axum` (REST `/api/v1/` + `/api/` + `/mcp` Streamable HTTP) + modo CLI `nexo.exe mcp` (`stdio`) compartilhando exatamente a mesma crate `plane-core`! | `net/http` + `mcp-go` compartilhando o mesmo pacote interno `core`. |
| **Velocidade de Desenvolvimento** | Compilação incremental um pouco mais lenta; exige modelagem de tipos rigorosa (vantagem: quase zero bugs de `null`/concorrência em produção, ótimo com `serde`). | Compilação quase instantânea (`< 2s`), código imperativo mais simples de escrever rapidamente. |
| **Alinhamento com o Workspace** | A pasta do projeto já se chama `nexo`, e Rust + Tauri v2 é hoje a referência ouro para apps desktop ultraleves no Windows. | Excelente alternativa caso prefira ciclo de build instantâneo sem borrow-checker. |

### Veredito e Recomendação (**Recomendado: Rust + Tauri v2 + Axum + SQLite WAL/FTS5**)
Recomendamos **Rust** pelos seguintes motivos práticos no Windows:
1. **Tauri v2** entrega integração de primeira classe com o **Windows WebView2** (já pré-instalado em todo Windows 10/11 — o instalador NSIS fica com **~8–12 MB** em vez dos ~120 MB do Electron!), suporte nativo a **System Tray** (manter a API e o MCP ativos em segundo plano quando o usuário fecha a janela!), diálogos nativos e instalador `.exe` / `.msi` assinado.
2. **`rusqlite` (`bundled-full`)** compila a engine oficial em C do SQLite com **FTS5**, **JSON1** e **R-Tree** direto dentro do `.exe` sem depender de DLLs externas.
3. **Mesmo binário para UI Desktop, Servidor API REST e MCP `stdio`:**
   - Abrir pelo ícone do Windows (`nexo.exe`): abre a janela nativa (Tauri v2) + sobe `Axum` em `127.0.0.1:43110` (`/api/v1/...`, `/api/...`, `/mcp`).
   - Rodar via agente IA (`nexo.exe mcp`): entra silenciosamente em modo **MCP `stdio`** (`SUBSYSTEM:CONSOLE` condicional ou binário irmão `nexo-mcp.exe` de 5 MB no mesmo diretório do instalador para evitar qualquer flash de console no Windows!).

> **Detalhe importante de Windows (`SUBSYSTEM:WINDOWS` vs `stdio`):** No Windows, um executável compilado com `#![windows_subsystem = "windows"]` (necessário para não abrir janela preta de `cmd.exe` junto com a GUI) desconecta `stdin/stdout` por padrão. A solução mais limpa no Windows é gerar **dois binários a partir do mesmo workspace Cargo** compartilhando `plane-core`:
> 1. `plane.exe` (`windows_subsystem = "windows"`): App Desktop GUI + System Tray + Servidor HTTP (`REST v1` + `MCP HTTP`).
> 2. `nexo-mcp.exe` (`windows_subsystem = "console"`, `~5 MB`): Servidor MCP `stdio` puro ultrarrápido para Claude Desktop / Cursor / VS Code / Antigravity!

---

## 3. Arquitetura Interna Proposta (Workspace Rust)

```mermaid
flowchart TB
    subgraph UI["Frontend Empacotado (React 19 + Vite + Tailwind v4 + Tokens Propel)"]
        VIEWS["Telas do Plane (List, Kanban, Calendar, Sheet, Gantt)"]
        EDITOR["Editor Rich-Text TipTap (Pages, Descrições, Comentários)"]
        POWERK["Power-K (Ctrl+K) + Atalhos Globais"]
    end

    subgraph BIN1["plane.exe (Tauri v2 Desktop + Background Daemon)"]
        TAURI["Tauri v2 Host (WebView2, Tray, Janela, Notificações)"]
        AXUM["Servidor Local Axum (127.0.0.1:43110)\n• /api/v1/* (API Pública compatível)\n• /api/* (Rotas da UI)\n• /mcp (MCP Streamable HTTP)\n• /events (SSE Live Reload)"]
        WATCHER["File/DB Change Notifier\n(detecta escrita externa do nexo-mcp.exe)"]
    end

    subgraph BIN2["nexo-mcp.exe (CLI / MCP stdio)"]
        STDIO["Loop JSON-RPC 2.0 MCP sobre stdin/stdout\n(33 tools / 20 nucleares CE + 169 aliases legados)"]
    end

    subgraph CORE["Crate Compartilhada: plane-core"]
        SERVICES["Regras de Domínio\n(Issues, Sequences, Activities, Cycles, Modules, Pages, Views, Webhooks)"]
        PQL["Parser & Compilador PQL -> SQL"]
        REPO["Camada SQLite (rusqlite bundled + WAL + FTS5)"]
    end

    subgraph DISK["%LOCALAPPDATA%\\Nexo\\ (ou pasta ./data em Modo Portátil)"]
        SQLITE[("plane.db (SQLite WAL)")]
        ASSETS[("assets/ (Anexos e Imagens)")]
        BACKUPS[("backups/ (Snapshots automáticos)")]
    end

    UI <-->|"HTTP loopback / Tauri IPC + SSE"| AXUM
    TAURI --- AXUM
    AXUM --> CORE
    STDIO --> CORE
    CORE --> SQLITE
    CORE --> ASSETS
    SQLITE -.->|"PRAGMA data_version / FS watch"| WATCHER -.->|"SSE invalidate"| UI
```

### Sincronização Instantânea entre Agente MCP Externo e Janela Aberta!
Imagine o fluxo real de uso no Windows:
1. Você está com o `plane.exe` aberto na tela do **Kanban** do projeto.
2. No seu editor/terminal (Cursor, Claude Code ou Antigravity), você pede à IA: *"Crie 5 tarefas para o módulo de autenticação no projeto APP e mova a APP-12 para In Progress"*.
3. O agente chama `nexo-mcp.exe` (`stdio`) **ou** `http://127.0.0.1:43110/mcp`:
   - Se chamar via HTTP (`127.0.0.1:43110/mcp`), o próprio `Axum` emite imediatamente um evento `SSE` para a WebView2 atualizar a tela em `< 10ms`!
   - Se chamar via `nexo-mcp.exe` (`stdio`) gravando direto no `plane.db` (SQLite WAL), o watcher leve em `plane.exe` monitora o arquivo `-wal` / `PRAGMA data_version` e dispara o evento `SSE` para a UI recarregar os cards **instantaneamente na sua frente**, sem precisar apertar F5!

---

## 4. Estratégia de Frontend: Fidelidade Visual + Leveza

Para que o layout, as cores (`oklch`), a tipografia (`Inter Variable` peso `450` + `IBM Plex Mono`) e a usabilidade fiquem **muito próximos do Plane original**, mas muito mais leves e limpos:

| Camada Frontend | Escolha Recomendada | Por quê |
|---|---|---|
| **Build & Runtime** | **React 19 + TypeScript + Vite (SPA estática pré-compilada)** | Sem Node.js em produção! Os arquivos `.html/.js/.css/.woff2` compilados (~1.5 MB gzip) ficam embutidos dentro do `plane.exe`. |
| **Estilização & Cores** | **Tailwind CSS v4 + `tokens.css` (paleta literal do Propel)** + fontes `@fontsource-variable/inter` e `@fontsource/ibm-plex-mono` locais | Reproduz **exatamente** as cores, contrastes, alturas (`28px` control ladder), sombras e temas Light/Dark do Plane, 100% offline. |
| **Primitivos Acessíveis** | **`@base-ui/react`** (ou Radix UI) + `lucide-react` | Mesma base técnica do `@makeplane/propel`, porém com código próprio *clean-room* (evitando a licença `AGPL-3.0` do código do Plane/Propel!). |
| **Estado & Cache** | **TanStack Query (React Query) + Zustand** + listener `EventSource` (`/events`) | Muito mais simples e previsível que as dezenas de stores MobX do Plane original; invalidação automática em tempo real quando o MCP altera dados. |
| **Drag-and-Drop** | **`@atlaskit/pragmatic-drag-and-drop`** (ou `@dnd-kit/core`) | Leve (~10 kB), suporta listas virtualizadas, Kanban com swimlanes e árvores de páginas/favoritos. |
| **Editor Rich-Text** | **TipTap v2/v3** (com extensões TaskList, Table, CodeBlockLowlight, Image paste/drop, SlashMenu `/`, Mention `@PROJ-42`) | Compatível com `description_html` e `description_json` esperados pela API REST e pelas tools MCP (`workitem`, `page`, `workitem_comment`). |
| **Gráficos** | **Recharts** (ou SVG nativo leve para Burndown + Heatmap) | Renderiza Burndown de Cycles, Heatmap anual em *Your Work* e gráficos de Analytics. |

> **Nota importante sobre Licenciamento (*Clean-Room*):**
> O repositório `makeplane/plane` e o pacote `@makeplane/propel` são licenciados sob **AGPL-3.0-only**. Construindo nossa implementação **do zero** em Rust/Go + React a partir destas especificações funcionais e de interoperabilidade (API/MCP), usando bibliotecas permissivas (`MIT`/`Apache-2.0`: Tauri, Axum, Rusqlite, Base UI, TipTap, Lucide, Fontsource Inter OFL), nosso projeto permanece **100% livre de código AGPL**!

---

## 5. Instalação, Armazenamento e Experiência Nativa no Windows

1. **Locais de Dados Padrão no Windows:**
   - Banco de dados: `%LOCALAPPDATA%\Nexo\plane.db` (+ `plane.db-wal`, `plane.db-shm`)
   - Anexos e imagens: `%LOCALAPPDATA%\Nexo\assets\<workspace_id>\`
   - Backups automáticos diários (rotacionando os últimos 7 dias via `VACUUM INTO`): `%LOCALAPPDATA%\Nexo\backups\plane-YYYY-MM-DD.db`
   - Configuração do servidor (`port`, `enable_http_api`, `require_api_key_on_loopback`): `%LOCALAPPDATA%\Nexo\config.toml`
2. **Modo Portátil (Pendrive / Pasta Sincronizada OneDrive/Dropbox):**
   - Se existir um arquivo `portable.flag` ou pasta `./data` ao lado do `plane.exe`, grava tudo localmente em `./data` sem tocar em `%LOCALAPPDATA%` nem no Registro do Windows!
3. **Integração com o Windows:**
   - **System Tray:** Minimizar para a bandeja do sistema mantendo API REST (`127.0.0.1:43110`) e MCP HTTP ativos em background consumindo `< 15 MB` de RAM quando a janela está fechada (o Tauri pode destruir a WebView2 ao fechar a janela e recriá-la em `< 150ms` ao clicar no ícone da bandeja!).
   - **Atalho Global Opcional do Sistema (`Alt+Space` ou `Ctrl+Shift+Space`):** Captura rápida de Work Item / Sticky de qualquer aplicativo do Windows.
   - **Instalador:** NSIS `.exe` (~10 MB, instalação por usuário sem exigir privilégio de Administrador!) + pacote `.zip` portátil.

---

## 6. Estrutura de Pastas Sugerida para o Projeto (`nexo`)

```text
nexo/
├── Cargo.toml                  # Workspace Cargo
├── crates/
│   ├── plane-core/             # Domínio, SQLite (migrations, FTS5), PQL parser, atividades, webhooks
│   ├── plane-server/           # Rotas Axum (/api/v1/*, /api/*, /mcp Streamable HTTP, /events SSE)
│   ├── nexo-mcp-cli/          # Binário nexo-mcp.exe (transporte MCP stdio puro)
│   └── plane-desktop/          # Binário plane.exe (Tauri v2, System Tray, WebView2, janelas)
├── web/                        # Frontend React 19 + TypeScript + Vite + Tailwind v4
│   ├── src/
│   │   ├── styles/tokens.css   # Paleta OKLCH + tipografia Inter Variable / IBM Plex Mono
│   │   ├── components/ui/      # Button, Pill, Badge, Dialog, Input, Popover, Select, Shortcut
│   │   ├── components/editor/  # Editor TipTap (Pages, Descrições e Comentários)
│   │   ├── features/           # projects, issues (5 layouts), cycles, modules, views, pages, stickies
│   │   └── power-k/            # Command Palette (Ctrl+K) e handler global de atalhos
└── docs/
    └── spec/                   # Especificações completas analisadas (00..07)
```

---

## 7. Roadmap de Implementação em Fases Enxutas

| Fase | Entregáveis | Resultado Prático |
|---|---|---|
| **Fase 1 — Fundação Backend + Banco + MCP** | Workspace Cargo (`plane-core`, `plane-server`, `nexo-mcp-cli`), migrations SQLite + FTS5, parser PQL, endpoints `/api/v1/` essenciais + servidor MCP (`stdio` e `HTTP`) com as 20 tools nucleares e aliases legados. | Já é possível gerenciar projetos, estados, labels, cycles, modules, pages e work items via API e agentes MCP em `< 2ms`! |
| **Fase 2 — Shell Desktop + Design System + Core Work Items** | App Tauri v2 + Frontend React/Tailwind v4 com `tokens.css` (Light/Dark), Sidebar, Projetos, Configurações (States/Labels/Estimates/MCP), Work Items em **List**, **Kanban** e **Spreadsheet**, **Peek Drawer**, **Full Page** (TipTap, sub-issues, relações, comentários, anexos, histórico) e **Power-K (`Ctrl+K`)**. | App desktop Windows funcional para uso diário completo! |
| **Fase 3 — Cycles, Modules, Views, Pages & Painéis Pessoais** | **Cycles** (com Burndown e transferência), **Modules**, **Saved Views** (Projeto + Global), **Pages (Wiki)** com árvore e backlinks, **Stickies**, **Workspace Home** e **Your Work** (heatmap). | Paridade funcional completa com o Plane CE em um único `.exe` leve. |
| **Fase 4 — Layouts Avançados, Import/Export & Polimento Windows** | Layouts **Calendar** e **Timeline/Gantt**, **Intake**, **Time Tracking**, **Analytics**, **Webhooks**, Export/Import (`CSV`/`JSON`/`XLSX`), Backup automático, System Tray com economia de WebView2 e instalador NSIS `.exe` para Windows. | Produto desktop pronto para distribuição e uso intensivo no Windows. |
