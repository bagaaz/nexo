# Especificação Completa — Nexo (Windows Single-User Edition)

Este diretório contém o levantamento de engenharia reversa / análise estática e a especificação funcional, visual e arquitetural completa do **Plane** ([makeplane/plane](https://github.com/makeplane/plane)), do **Servidor MCP Oficial** ([makeplane/plane-mcp-server](https://github.com/makeplane/plane-mcp-server)) e da biblioteca publicada de Design System **`@makeplane/propel@0.9.7`**, visando a construção *clean-room* de uma versão **mono-usuário local para Windows**, ultraleve e rápida, em **Rust** (ou Go).

---

## Índice dos Documentos de Especificação

| Documento | Conteúdo Principal |
|---|---|
| [01-modelo-de-dados.md](./01-modelo-de-dados.md) | Hierarquia `AuditModel`/`SoftDeleteModel`, catálogo de todas as entidades do Django (`Issue`, `Project`, `State`, `Label`, `Estimate`, `Cycle`, `Module`, `Page`, `IssueView`, `Intake`, `Sticky`, `IssueActivity`, `IssueRelation`, etc.), diagrama `erDiagram` e **DDL SQLite completo (`WAL` + `FTS5`)** para mono-usuário. |
| [02-api-rest.md](./02-api-rest.md) | Convenções da API pública `/api/v1/` (`X-API-Key`, paginação por cursor `limit:offset:is_prev`, `expand`, `fields`), todos os endpoints públicos, resumo das 234 rotas internas `/api/` por tela, payload assinado `HMAC-SHA256` de **Webhooks** e formatos de **Exportação** (`CSV`, `JSON`, `XLSX`). |
| [03-mcp.md](./03-mcp.md) | Arquitetura do `plane-mcp-server` (transportes `stdio`, `Streamable HTTP` e `SSE`), middlewares de coerção/validação, catálogo completo das **33 tools consolidadas (233 ações)** + **169 aliases legados**, referência completa da **Plane Query Language (PQL)** e desenho do MCP embutido no binário Windows. |
| [04-telas-e-navegacao.md](./04-telas-e-navegacao.md) | Shell da aplicação (`Sidebar 250px`, `Header 52px`), diagrama de navegação, todas as rotas de Workspace, Projeto e Settings, os **5 layouts de Work Items** (*List, Kanban, Calendar, Spreadsheet, Gantt*), modos de *Peek Overview*, *Power-K (`Ctrl+K`)* e tabela completa de **atalhos de teclado**. |
| [05-design-system.md](./05-design-system.md) | Tokens literais extraídos do pacote publicado `@makeplane/propel@0.9.7`: fontes (`Inter Variable` peso regular `450`, `IBM Plex Mono`), escala tipográfica, paleta completa `oklch(...)` + `#HEX` convertido (Light, Dark, High-Contrast), cores de prioridades, grupos de estado e labels, *Control Ladder* (`20px`–`40px`, âncora `md = 28px`), variantes de componentes e CSS pronto para uso. |
| [06-funcionalidades-e-regras.md](./06-funcionalidades-e-regras.md) | Regras de negócio observadas no código: provisionamento padrão de projeto, `sequence_id` monotônico (`PROJ-N`), cálculo de `sort_order`, sincronização de `completed_at`, regras de arquivamento, os 19 rastreadores de `IssueActivity`, Cycles/Burndown, Modules, Pages/Backlinks, i18n (`pt-BR`/`en`) e **Matriz MVP vs. Fase 2 vs. Fora de Escopo**. |
| [07-arquitetura-windows-local.md](./07-arquitetura-windows-local.md) | Diagnóstico de peso do Plane original (8–10 serviços Docker, ~4 GB RAM) vs. arquitetura local colapsada em binário único; comparativo detalhado **Rust (`Tauri v2` + `Axum` + `rusqlite`) vs. Go (`Wails` + `sqlite`)**; sincronização em tempo real entre `nexo-mcp.exe` (`stdio`) e a janela aberta via SQLite WAL + SSE; modo portátil/instalador NSIS e roadmap em 4 fases. |

---

## Registro de Evidências da Análise (REA + Código-Fonte)

Seguindo a metodologia do **REA (Reverse Engineer Anything)**, distinguimos artefatos publicados analisados estaticamente, código-fonte inspecionado diretamente e decisões arquiteturais propostas para a nossa reimplementação:

### 1. Artefatos e Repositórios Inspecionados
| Alvo | Tipo / Versão | Identidade / Hash Observado | Evidência REA / Escopo |
|---|---|---|---|
| `makeplane/plane` (`apps/web`) | Árvore JS/TS React Router (`1.870` arquivos) | Commit `723bb178f97b87e80a23df9eed134eb1388d7465`<br>SHA-256 container: `0aa90506a09c73d0f52033f45d03e556b1329b3dfe79f6ec59a6b9166c93e3b4` | `ev_193849c38df0dc083afbbb34e59ad8814cb8ed12645e7ff92adc723b87a8b653` (`analyze_javascript_application`) & `ev_45e1859c67e022378e065b21d463ba148b8d14cf38b79faeb07b1e43218ee08a` (`javascript-routes`) |
| `@makeplane/propel` | Pacote npm compilado publicado (`v0.9.7`, `dist/`) | SHA-256 container: `acea1a69e69c63184eca1873c9fd3a6fd9488f78434a2279c9c06888cda7bcb6` | `ev_6a5cbef46438276aed20f23a6cb25bbf4a30181a7f73b488ae5dad7ddfcf557e` (`analyze_javascript_application`) + extração integral de `dist/styles/variables.css`, `animations.css` e `.d.ts` dos 69 componentes |
| `makeplane/plane-mcp-server` | Repositório oficial MCP (`Python` / `FastMCP`, 57 arquivos) | SHA-256 container: `8f500518a52653620e71481491439784731fd787a2f8d1348925b60906fdee18` | `ev_532624a2fd408af202e33648dbe60ad036f6ad18a7240a08364083e1f9e6a863` / `ev_cb1e70ad4a3eb2061efafe5c72f1eeb3b89f52b38a8d9376a587afaaed2306dc` + extração AST das 33 tools / 233 `Action`s |
| `makeplane/plane` (`apps/api`) | Backend Django REST (`784` arquivos `.py`) | Commit `723bb178f97b87e80a23df9eed134eb1388d7465` | Extração AST de 109 classes `Model`/`Choices`, 75 rotas `/api/v1/`, 234 rotas `/api/` e 64 serializers |

### 2. Limites e Distinção Observado vs. Inferido
- **Observado estaticamente:** Modelos do banco CE, rotas e serializers REST, tools/ações/aliases/PQL do MCP oficial, rotas do frontend web, atalhos do Power-K e todos os tokens CSS/tipográficos publicados no `@makeplane/propel@0.9.7` (nenhum código do alvo foi executado em runtime).
- **Fora da árvore CE pública (Unknowns explícitos):** As 13 tools comerciais marcadas com `@plan_gated` no `plane-mcp-server` (ex.: `customer`, `initiative`, `release`, `workitem_property`) consomem endpoints presentes apenas na edição comercial fechada do Plane; seus contratos de entrada foram observados nas assinaturas do `plane-mcp-server` e classificados adequadamente na matriz de escopo.
- **Escolhas de Design (*Clean-Room*):** O schema SQLite + FTS5 ([01](./01-modelo-de-dados.md)), a exposição dupla do MCP (`stdio` + `HTTP` embutidos, [03](./03-mcp.md)) e a arquitetura em Rust + Tauri v2 + Axum ([07](./07-arquitetura-windows-local.md)) são decisões de engenharia próprias para atingir máxima leveza no Windows sem herdar código `AGPL-3.0`.
