# Nexo · DevConecta

Versão **single-user, nativa e ultraleve** inspirada no [Plane](https://github.com/makeplane/plane), construída do zero em **Rust + Slint + SQLite (WAL + FTS5)** — **zero navegador, zero WebView, zero React**, com interface 100% em **Português (`pt-BR`)**, **API REST (`/api/v1/`)** e **Servidor MCP (`stdio` + Streamable HTTP)** integrados.

> **Nexo** = conexão, e "fazer nexo" = fazer sentido. Antes chamado *Plane Local*: o app continua lendo o banco antigo (`~/.local/share/plane-local/plane.db` ou `%LOCALAPPDATA%\PlaneLocal\plane.db`) se ele existir, e as variáveis `PLANE_*` seguem aceitas como alternativa às `NEXO_*`.

---

## Principais Recursos

- **Interface Nativa com tema DevConecta (Claro & Escuro):** tokens do design system DevConecta (Palatinate Blue `#204AE3`, Night, White Smoke), barra lateral Night com a logo oficial, fonte `Poppins` (OFL, `assets/fonts/Poppins-OFL.txt`) + `IBM Plex Mono` para identificadores, layout responsivo (sidebar vira trilho abaixo de 1000px, peek flutua em janelas estreitas) e sidebar retrátil (`Ctrl+B`). Ícone do app e do instalador: símbolo DevConecta (`assets/app.ico`, `assets/brand/`).
- **Projetos, Estados e Etiquetas:** Identificadores imutáveis (`APP-1`, `APP-2`...) com sequência monotônica, 5 grupos semânticos de estado (`Backlog`, `Não iniciado`, `Em andamento`, `Concluído`, `Cancelado`) e sincronização automática de `completed_at`.
- **Lista Agrupada & Quadro Kanban:** Alternância instantânea entre Lista e Kanban, criação rápida inline (`+ Criar item`), filtros por prioridade e busca full-text (`FTS5`).
- **Planilha & Calendário:** a Planilha mostra uma linha por item com colunas de estado, prioridade, rótulo, estimativa, ciclo e vencimento (clique no estado/prioridade avança o valor). O Calendário mensal posiciona os itens pela data de vencimento, com navegação entre meses e botão "Hoje".
- **Gaveta Lateral (Side Peek Drawer):** Edição completa sem sair do quadro, sub-itens, links externos, comentários e log auditável de atividades.
- **Ciclos (sprints):** datas sem sobreposição, um ciclo por item, progresso, burndown (ideal × restantes), transferência de pendências de ciclo encerrado e arquivamento. Tela própria em **Ciclos** e filtro "Ver itens".
- **Módulos:** agrupamento N:N de itens com status (`Backlog`, `Planejado`, `Em andamento`, `Pausado`, `Concluído`, `Cancelado`), datas e progresso.
- **Estimativas:** escala por projeto (Fibonacci, Linear, Quadrados ou Camiseta) em Configurações → Projeto; valor por item no Peek e na lista.
- **Relações entre itens:** `Bloqueado por`/`Bloqueando`, `Relacionado a`, `Duplicado de`, `Começa antes/depois de`, `Termina antes/depois de`, `Implementa`/`Implementado por`, exibidas nos dois lados; itens bloqueados ganham alerta na lista e no Kanban.
- **Páginas (Wiki):** Editor Markdown/texto por projeto ou workspace, com bloqueio de edição e arquivamento.
- **Command Palette (`Ctrl+K`):** Busca global instantânea de tarefas, páginas e ações rápidas.
- **API REST Local (`127.0.0.1:43110/api/v1/`):** Compatível com o envelope paginado por cursor do Plane, busca `FTS5`, consulta por chave legível (`APP-1`) e autenticação `X-API-Key`.
- **Servidor MCP Oficialmente Alinhado:** Suporta `stdio` (`nexo-mcp`) e Streamable HTTP (`POST http://127.0.0.1:43110/mcp`), expondo as 11 ferramentas unificadas (`workspace`, `member`, `project`, `state`, `label`, `workitem`, `workitem_comment`, `workitem_activity`, `workitem_link`, `page`, `get_pql_reference`), mais de 35 aliases legados e filtro **PQL** (`stateGroup IN openStates()`, `isOverdue()`, `priority = "urgent"`, etc.).

---

## Instalação

Os pacotes prontos para **Windows (x64)** e **Linux (x64)** são gerados na pasta [`dist/`](dist/):

### Windows (x86_64)
1. **Instalador Nativo (`.exe` único):** Execute `dist\Nexo-Setup-0.1.0-x64.exe` (ou `Nexo-Setup-0.1.0-x64.exe /S` para instalação silenciosa).
   - Instala `nexo.exe` e `nexo-mcp.exe` em `%LOCALAPPDATA%\Programs\Nexo` (sem exigir permissão de Administrador).
   - Cria atalhos na Área de Trabalho e no Menu Iniciar e adiciona `nexo-mcp.exe` ao `PATH` do usuário.
   - Registra desinstalador em *Aplicativos Instalados* do Windows (preservando seu banco em `%LOCALAPPDATA%\Nexo\nexo.db`).
2. **Edição Portátil (`.zip`):** Extraia `dist\nexo-windows-x86_64-portable.zip` em qualquer pasta ou pendrive e execute `nexo.exe`.

### Linux (x86_64)
1. **Debian / Ubuntu / Mint (`.deb`):**
   ```bash
   sudo dpkg -i dist/nexo_0.1.0_amd64.deb
   ```
2. **Qualquer distribuição sem root (`.tar.gz`):**
   ```bash
   tar -xzf dist/nexo-linux-x86_64.tar.gz
   ./nexo-linux-x86_64/install.sh
   ```
   Os dados ficam em `~/.local/share/nexo/nexo.db` (ou no caminho definido em `NEXO_DB_PATH`).

---

> **Bandeja do sistema (Windows):** fechar a janela não encerra o Nexo, ele segue em segundo plano com a API e o MCP no ar. Para reabrir, clique no ícone perto do relógio. Para encerrar de vez, use **Sair** no menu do ícone ou o botão ✕ no rodapé da barra lateral.

> **Dados:** em Configurações há **Exportar (JSON + CSV)**, **Importar CSV** (lê `imports/importar.csv` na pasta de dados e cria os itens no projeto aberto; aceita `,` ou `;` e ignora nomes repetidos) e **Backup agora** (também há um backup automático diário em `backups/`, com as 7 mais recentes). Para restaurar, feche o app e rode `nexo --restore <backup.db>`; o banco anterior fica como `nexo.db.antes-restore`.
> **Webhooks:** `POST /api/v1/webhooks/` (`url` http/https, `secret` opcional), `GET /api/v1/webhooks/logs/` para as últimas entregas. 3 tentativas por evento; eventos de itens, comentários, ciclos e módulos.

> **Importar de um Plane oficial:** em Configurações → Aparência e Armazenamento Local, informe a URL do Plane (ex.: `http://localhost` no Docker padrão), o *slug* do workspace (o trecho da URL do Plane) e uma API key (Plane → Perfil → Tokens de API). Importa projetos, estados, etiquetas, itens (pai, prioridade, datas, descrição), comentários e links. Não importa ciclos, módulos, páginas, anexos nem estimativas. Pode rodar de novo sem duplicar (itens com o mesmo nome no projeto são pulados).

## Atalhos de Teclado

| Atalho | Ação |
|---|---|
| `Ctrl+K` | Abrir Command Palette (busca global e ações rápidas) |
| `Ctrl+N` | Criar novo item de trabalho |
| `Ctrl+B` | Recolher / expandir barra lateral |
| `Esc` | Fechar modal, Command Palette ou gaveta lateral |

---

## Uso da API REST & MCP

Na própria interface (**Configurações → API & MCP**), você visualiza sua `X-API-Key` e copia com 1 clique o JSON pronto para **Claude Desktop, Cursor, VS Code ou Antigravity**:

```json
{
  "mcpServers": {
    "nexo-stdio": {
      "command": "nexo-mcp"
    },
    "nexo-http": {
      "url": "http://127.0.0.1:43110/mcp",
      "headers": { "X-API-Key": "<SUA_API_KEY>" }
    }
  }
}
```

Exemplo rápido via `curl`:

```bash
curl -H "X-API-Key: <SUA_API_KEY>" http://127.0.0.1:43110/api/v1/workspaces/local/work-items/APP-1/
```

---

## Especificações e Compilação

- **Especificação completa (8 documentos):** [`docs/spec/README.md`](docs/spec/README.md)
- **Testes unitários e E2E:**
  ```bash
  ./.toolchain/run_cargo.sh test --offline
  python3 scripts/test_e2e.py
  ```
- **Gerar todos os instaladores (`dist/`):**
  ```bash
  chmod +x scripts/package_all.sh && ./scripts/package_all.sh
  ```
