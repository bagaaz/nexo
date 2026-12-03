# 04 — Mapa de Telas, Layouts, Navegação e Atalhos de Teclado

> **Fonte analisada (Observado):** `apps/web/app/routes.ts`, árvore `apps/web/app/(all)/*` (102 arquivos `page.tsx`/`layout.tsx`), `apps/web/components/*`, `apps/web/components/power-k/*` (Command Palette e atalhos) e evidência estática REA `ev_193849c38df0dc083afbbb34e59ad8814cb8ed12645e7ff92adc723b87a8b653` / `ev_45e1859c67e022378e065b21d463ba148b8d14cf38b79faeb07b1e43218ee08a`.

---

## 1. Estrutura Macro do Shell da Aplicação (App Layout)

Toda a área autenticada de trabalho vive sob `/[workspaceSlug]/` com um shell dividido em 3 regiões fixas:

```
┌──────────────────────────────────────────────────────────────────────────────┐
│ [Sidebar 250px (colapsável)] │ [Header Global 52px (--height-header: 3.25rem)]│
│  ├─ Seletor de Workspace     │  ├─ Breadcrumbs (Projeto > Seção > Item)      │
│  │  + Busca/Power-K (Ctrl+K) │  ├─ Seletor de Layout (List|Kanban|Cal|Sheet|Gantt)
│  │  + Botão Novo Work Item   │  ├─ Botões Filters / Display / Analytics      │
│  ├─ Navegação Pessoal        │  └─ Botão Primário contextual ("Add work item")│
│  │  • Home                   ├───────────────────────────────────────────────┤
│  │  • Your Work              │                                               │
│  │  • Inbox (Notifications)  │      Área Principal de Conteúdo               │
│  ├─ Workspace                │      (--padding-page: 1.35rem / 21.6px)       │
│  │  • Projects               │                                               │
│  │  • Views (All/Assigned..) │                                               │
│  │  • Active Cycles          │                                  ┌────────────┤
│  │  • Analytics              │                                  │ Peek Panel │
│  │  • Stickies / Drafts      │                                  │ (Drawer    │
│  ├─ Favorites (com pastas)   │                                  │  lateral   │
│  └─ Your Projects (Acordeão) │                                  │  opcional) │
│     └─ 🚀 Projeto A          │                                  │            │
│        • Work Items          │                                  │            │
│        • Cycles              │                                  │            │
│        • Modules             │                                  │            │
│        • Views               │                                  │            │
│        • Pages               │                                  │            │
│        • Intake              │                                  │            │
└──────────────────────────────┴──────────────────────────────────┴────────────┘
```

### Dimensões Estruturais Observadas (`packages/constants/src/sidebar.ts`, `variables.css`)
- **Largura padrão da Sidebar:** `250px` (`SIDEBAR_WIDTH = 250`; expandida/redimensionável até `EXTENDED_SIDEBAR_WIDTH = 300px`; modo recolhido flutuante ao passar o mouse na borda esquerda).
- **Altura do Header superior:** `52px` (`--height-header: 3.25rem`).
- **Padding padrão de página:** `1.35rem` (`~21.6px`, `--padding-page`).
- **Modos de projetos na Sidebar:** `ACCORDION` (expande sub-itens de cada projeto inline) ou `TABBED` (clicar no projeto abre abas no topo).

---

## 2. Diagrama de Navegação entre Telas

```mermaid
flowchart TD
    BOOT["Inicialização do App Local"] --> HOME["/:slug (Workspace Home)"]

    HOME --> YOUR_WORK["/:slug/profile/:userId (Your Work)"]
    HOME --> STICKIES["/:slug/stickies (Notas Rápidas)"]
    HOME --> DRAFTS["/:slug/drafts (Rascunhos)"]
    HOME --> WS_VIEWS["/:slug/workspace-views (Global Views)"]
    HOME --> ANALYTICS["/:slug/analytics/:tabId (Analytics)"]
    HOME --> PROJ_LIST["/:slug/projects (Lista de Projetos)"]
    HOME --> WS_SETTINGS["/:slug/settings (Configurações)"]

    PROJ_LIST --> PROJ_ISSUES["/:slug/projects/:projectId/issues (Work Items)"]
    PROJ_ISSUES --> BROWSE["/:slug/browse/:workItemKey (ex.: PROJ-42)"]
    PROJ_ISSUES --> ISSUE_DETAIL["/:slug/projects/:projectId/issues/:issueId"]
    PROJ_ISSUES --> CYCLES["/:slug/projects/:projectId/cycles"]
    PROJ_ISSUES --> MODULES["/:slug/projects/:projectId/modules"]
    PROJ_ISSUES --> VIEWS["/:slug/projects/:projectId/views"]
    PROJ_ISSUES --> PAGES["/:slug/projects/:projectId/pages"]
    PROJ_ISSUES --> INTAKE["/:slug/projects/:projectId/intake"]
    PROJ_ISSUES --> ARCHIVES["/:slug/projects/:projectId/archives/*"]
    PROJ_ISSUES --> PROJ_SETTINGS["/:slug/settings/projects/:projectId/*"]

    CYCLES --> CYCLE_DETAIL[".../cycles/:cycleId (Work Items + Burndown)"]
    MODULES --> MODULE_DETAIL[".../modules/:moduleId (Work Items + Progresso)"]
    VIEWS --> VIEW_DETAIL[".../views/:viewId (Work Items Filtrados)"]
    PAGES --> PAGE_EDITOR[".../pages/:pageId (Editor Rich-Text TipTap)"]
```

---

## 3. Catálogo Completo de Rotas e Telas (`apps/web/app/(all)`)

### 3.1 Nível Workspace (`/[workspaceSlug]/...`)

| Rota (URL) | Arquivo Fonte | Propósito e Componentes Principais | Status Versão Local |
|---|---|---|---|
| `/[workspaceSlug]` | `(projects)/page.tsx` | **Workspace Home:** Saudação com data/hora, widgets configuráveis (*Quick Links*, *Recents*, *Stickies* recentes, resumo de itens atrasados/atribuídos). Permite reordenar/ocultar widgets (`WorkspaceHomePreference`). | **MVP** |
| `/[workspaceSlug]/profile/[userId]`<br>`.../[profileViewId]`<br>`.../activity` | `(projects)/profile/[userId]/*` | **Your Work / Perfil:** Abas *Summary* (cards de estatísticas: criados, atribuídos, inscritos + gráfico heatmap de atividade anual estilo GitHub + gráfico de concluídos por prioridade/estado), *Assigned*, *Created*, *Subscribed* e *Activity* (feed cronológico). | **MVP** |
| `/[workspaceSlug]/projects` | `(projects)/projects/(list)/page.tsx` | **Galeria de Projetos:** Cards de projetos com capa, emoji/ícone, identificador (`PROJ`), contador de membros/estados, busca por nome, filtro arquivados/ativos, favoritar estrela e botão *Add Project*. | **MVP** |
| `/[workspaceSlug]/workspace-views`<br>`/[workspaceSlug]/workspace-views/[globalViewId]` | `(projects)/workspace-views/*` | **Global Views (All Work Items):** Tabela/Planilha consolidada atravessando todos os projetos do workspace. Inclui 4 views fixas (*All work items*, *Assigned*, *Created*, *Subscribed*) + views customizadas salvas. | **MVP** |
| `/[workspaceSlug]/active-cycles` | `(projects)/active-cycles/page.tsx` | **Active Cycles:** Visão consolidada dos ciclos em andamento em todos os projetos, com barra de progresso e burndown resumido. | **Fase 2** |
| `/[workspaceSlug]/analytics/[tabId]` | `(projects)/analytics/[tabId]/page.tsx` | **Workspace Analytics:** Abas *Scope and Demand* e *Custom Analytics*. Cards de KPIs e gráficos (Recharts) filtráveis por projeto/ciclo/módulo e eixo X/Y configurável. | **Fase 2** |
| `/[workspaceSlug]/stickies` | `(projects)/stickies/page.tsx` | **Stickies:** Grade estilo mural de post-its coloridos com busca e auto-save rich-text. | **MVP** |
| `/[workspaceSlug]/drafts` | `(projects)/drafts/page.tsx` | **Drafts:** Lista de work items em rascunho salvos antes de publicação, com botão para promover a work item definitivo. | **Fase 2** |
| `/[workspaceSlug]/notifications` | `(projects)/notifications/page.tsx` | **Inbox / Notificações:** Lista mestre-detalhe de notificações (lidas, não lidas, snoozed, arquivadas). *(Em mono-usuário local pode ser simplificada para lembretes de itens vencendo hoje/atrasados!)* | **Opcional / Simplificar** |
| `/[workspaceSlug]/browse/[workItem]` | `(projects)/browse/[workItem]/page.tsx` | **Permalink por Identificador (`/browse/PROJ-42`):** Abre diretamente a página completa do work item usando a chave legível `IDENTIFIER-SEQUENCE`! | **MVP** |

---

### 3.2 Nível Projeto (`/[workspaceSlug]/projects/[projectId]/...`)

#### A. Tela Principal de Work Items (`.../issues/(list)/page.tsx`)
É o coração do Plane. Suporta **5 layouts intercambiáveis** sem perder o contexto de filtros:

1. **List Layout (`list`):**
   - Linhas compactas agrupadas por `state` (padrão), `priority`, `labels`, `assignees`, `cycle`, `module` ou sem agrupamento (`None`).
   - Cabeçalho de grupo colapsável exibindo ícone do grupo, nome, badge numérico de contagem e botão `+` para criar item já preenchido naquele grupo.
   - Cada linha exibe chips inline clicáveis conforme `display_properties` ativas (`key`, `state`, `priority`, `labels`, `start_date`, `due_date`, `estimate`, `cycle`, `modules`, `sub_issue_count`, `attachment_count`, `link`), permitindo **alterar estado, prioridade, data ou label diretamente na linha sem abrir o item**.
   - Quick-add inline no rodapé de cada grupo.
2. **Kanban Board (`kanban`):**
   - Colunas horizontais baseadas em `group_by` (padrão `state`) e raias horizontais opcionais (`sub_group_by`, ex.: `priority` = *swimlanes*!).
   - Drag-and-drop fluido (`@atlaskit/pragmatic-drag-and-drop`) recalculando `sort_order` e alterando o campo correspondente ao mudar de coluna/raia.
   - Opção de ocultar/recolher colunas vazias ou específicas.
3. **Calendar Layout (`calendar`):**
   - Visão mensal ou semanal baseada em `target_date`, permitindo arrastar um card entre dias para reagendar `target_date` e criar item clicando em um dia específico.
4. **Spreadsheet Layout (`spreadsheet`):**
   - Tabela densa com colunas redimensionáveis e ordenáveis (`SPREADSHEET_PROPERTY_LIST`), edição célula-a-célula e seleção múltipla para ações em lote (*Bulk Update / Archive / Delete*).
5. **Timeline / Gantt Layout (`gantt`):**
   - Cronograma horizontal por dia/semana/mês/trimestre renderizando barras de `start_date` a `target_date`, redimensionamento de bordas da barra por drag, setas de dependências (`blocked_by` / `start_before` / `finish_before`) e botão *Today*.

#### B. Detalhe do Work Item: Peek Overview vs. Página Completa (`.../issues/(detail)/[issueId]/page.tsx`)
Ao clicar em um work item, o usuário pode abri-lo em **3 modos de Peek Overview** (configurável):
- **Side Peek (padrão):** Drawer deslizante à direita (`~50%` ou `640px`), mantendo a lista/Kanban visível à esquerda.
- **Modal Center Peek:** Modal centralizado (`lg`/`xl`).
- **Full Screen (`/projects/:id/issues/:issueId` ou `/browse/PROJ-42`):** Layout de 2 colunas:
  - **Coluna Principal (esquerda):** Identificador `PROJ-42` + copiar link, Título editável inline, Editor Rich-Text TipTap completo (com slash commands `/`, checklists, blocos de código, tabelas, imagens coladas da área de transferência e callouts), barra de *Sub-work-items* (com barra de progresso percentual e criação rápida), *Relations* (`Blocking`, `Blocked by`, `Relates to`, `Duplicate`), *Links* e *Attachments*, seguidos da seção *Activity & Comments* (filtro *All* | *Comments* | *Activity*, reações emoji e caixa de novo comentário).
  - **Painel de Propriedades (direita):** `State`, `Assignees`, `Priority`, `Estimate`, `Start date`, `Due date`, `Cycle`, `Modules`, `Labels`, `Parent`, `Created at / Updated at`, Arquivar e Excluir.

#### C. Demais Seções do Projeto
| Rota (URL) | Propósito e Componentes | Prioridade Local |
|---|---|---|
| `.../cycles` e `.../cycles/[cycleId]` | **Cycles:** Aba *Active* (card destacado do ciclo atual com progresso por grupo de estado, gráfico *Burndown* escopo × ideal × real e transferidor de pendentes) + listas *Upcoming* e *Completed*. Clicar num ciclo abre a mesma engine de 5 layouts de Work Items filtrada por aquele ciclo! | **MVP** |
| `.../modules` e `.../modules/[moduleId]` | **Modules:** Visão em Lista, Cards (Grid) ou Timeline (Gantt de módulos!). Exibe status (`Backlog`, `Planned`, `In Progress`, `Paused`, `Completed`, `Cancelled`), datas, progresso percentual e links do módulo. Clicar abre os Work Items do módulo. | **MVP** |
| `.../views` e `.../views/[viewId]` | **Project Views:** Lista de filtros salvos do projeto (com ícone, descrição, favorito e botão *Publish/Lock*). Clicar abre os Work Items aplicando `filters` / `rich_filters` / `display_filters` salvos, com botão *Update view* caso o filtro seja modificado. | **MVP** |
| `.../pages` e `.../pages/[pageId]` | **Pages (Wiki):** Lista filtrável em abas (*Public*, *Private*, *Archived*), busca por nome e árvore hierárquica de subpáginas. O editor (`[pageId]`) tem sumário lateral automático (*Table of Contents* flutuante à direita dos headings `H1..H3`), modo largura total (`full_width`), bloqueio de edição (`is_locked`), exportação Markdown/PDF, histórico de versões e menções `@PROJ-42` a work items! | **MVP** |
| `.../intake` | **Intake (Triage):** Layout dividido (*split-view*): lista de triagem à esquerda filtrada por `Pending` / `Snoozed` / `Accepted` / `Rejected` / `Duplicate` e detalhe à direita com botões rápidos **Accept** (abre seletor de estado inicial), **Decline**, **Snooze** e **Mark as Duplicate**. | **Fase 2** |
| `.../archives/issues`, `.../cycles`, `.../modules` | **Archives:** Consulta, visualização e restauração (*Unarchive*) de work items, cycles e modules arquivados. | **MVP** |

---

### 3.3 Telas de Configurações (`Settings`) e Modais Globais

#### Configurações de Workspace (`/[workspaceSlug]/settings/...`)
- **General (`settings/page.tsx`):** Nome do workspace, logo, slug, fuso horário e exclusão do workspace.
- **API Tokens & MCP *(Nossa tela unificada local)*:** Criação/revogação de Personal Access Tokens (`X-API-Key`), status e porta do servidor HTTP/MCP local, botão de 1 clique para copiar JSON de configuração MCP e caminho do banco SQLite / botão de **Backup & Restore (`.db` / `.zip`)**.
- **Webhooks (`settings/webhooks`):** Lista de URLs de webhook, secret HMAC, toggles de eventos e log de entregas.
- **Exports (`settings/exports`):** Exportação em CSV, JSON e XLSX.
- *(Telas do Plane original **removidas** no modo mono-usuário local: `settings/billing`, `settings/members`, convites `/invitations`, `/sign-up`, `/accounts/forgot-password`, `/onboarding` multi-step de marketing.)*

#### Configurações de Projeto (`/[workspaceSlug]/settings/projects/[projectId]/...`)
- **General:** Nome, identificador (`PROJ`), descrição, emoji/ícone, capa, fuso horário, arquivar/excluir projeto.
- **Features:** Switches com descrição para ligar/desligar *Cycles*, *Modules*, *Views*, *Pages*, *Intake*, *Time Tracking* e *Work Item Types* naquele projeto.
- **States:** Lista agrupada pelos 5 grupos (`Backlog`, `Unstarted`, `Started`, `Completed`, `Cancelled`); criar, editar nome/cor, reordenar por drag-and-drop e definir estado `Default`.
- **Labels:** Criação/edição de labels com seletor de cor + agrupamento em grupos pai/filho por drag-and-drop.
- **Estimates:** Escolha de sistema de estimativa (*Points*: Fibonacci `1,2,3,5,8,13`, Linear `1..6`, Squares `1,4,9,16,25,36`; *Categories*: T-Shirt `XS..XXL`, Easy-to-Hard; ou *Custom*).
- **Automations:** Auto-archive de itens concluídos após `X` meses e auto-close de itens inativos após `X` meses.

#### Modais Globais Principais
1. **Create / Edit Work Item Modal (`ni` ou `c`):** Seletor de Projeto no topo, switch *Create more* no rodapé (mantém modal aberto após salvar para cadastro em série!), título, editor rich-text e barra horizontal de pills (`State`, `Priority`, `Assignees`, `Labels`, `Start Date`, `Due Date`, `Cycle`, `Module`, `Estimate`, `Parent`). Se fechado com texto preenchido, oferece salvar em *Drafts*.
2. **Power-K Command Palette (`Ctrl+K` / `Cmd+K`):** Busca global instantânea + execução de ações contextuais + troca de tema/idioma + navegação por teclado.
3. **Keyboard Shortcuts Sheet (`Ctrl+/` ou `?`):** Modal `xs` (`480px × 61vh`) com campo de busca filtrando todos os atalhos disponíveis.

---

## 4. Tabela Completa de Atalhos de Teclado (`apps/web/components/power-k/*`)

Observados literalmente nos arquivos `power-k/config/*` e `power-k/ui/pages/context-based/*` (no Windows `cmd` equivale a `Ctrl`):

### 4.1 Globais e Criação Rápida (`keySequence` de 2 teclas em sequência, estilo Vim/Linear)
| Atalho (Windows) | ID do Comando | Ação |
|---|---|---|
| `Ctrl + K` | `toggle_power_k` | Abre/fecha a Command Palette (Power-K) |
| `?` ou `Ctrl + /` | `shortcuts_modal` | Abre a janela de ajuda de atalhos de teclado |
| `Ctrl + B` *(sidebar)* | `toggle_sidebar` | Recolhe / expande a barra lateral |
| `C` ou `N` → `I` | `create_work_item` | Abre modal de **Novo Work Item** |
| `N` → `P` | `create_project` | Abre modal de **Novo Projeto** |
| `N` → `C` | `create_cycle` | Abre modal de **Novo Cycle** |
| `N` → `M` | `create_module` | Abre modal de **Novo Module** |
| `N` → `V` | `create_view` | Abre modal de **Nova View** |
| `N` → `D` | `create_page` | Cria **Nova Page (Documento)** |

### 4.2 Navegação (`G` = *Go to*, `O` = *Open picker*)
| Sequência | Destino | Sequência | Destino |
|---|---|---|---|
| `G` → `H` | Ir para Workspace **Home** | `G` → `I` | Ir para **Work Items** do projeto atual |
| `G` → `Y` | Ir para **Your Work** | `G` → `C` | Ir para **Cycles** do projeto atual |
| `G` → `P` | Ir para lista de **Projects** | `G` → `M` | Ir para **Modules** do projeto atual |
| `G` → `A` | Ir para **Analytics** | `G` → `V` | Ir para **Views** do projeto atual |
| `G` → `J` | Ir para **Drafts** | `G` → `D` | Ir para **Pages** do projeto atual |
| `G` → `R` | Ir para **Archives** | `G` → `K` | Ir para **Intake** do projeto atual |
| `G` → `S` | Ir para **Settings** | `O` → `P` | Abrir seletor rápido de **Projeto** |
| `O` → `C` | Abrir seletor rápido de **Cycle** | `O` → `M` | Abrir seletor rápido de **Module** |
| `O` → `V` | Abrir seletor rápido de **View** | `O` → `W` | Abrir seletor de **Workspace** |

### 4.3 Contextuais (Quando um Work Item ou Page está aberto/focado)
| Atalho | Contexto | Ação |
|---|---|---|
| `S` | Work Item | Alterar **State** (Estado) |
| `P` | Work Item | Alterar **Priority** (Prioridade) |
| `L` | Work Item | Adicionar/remover **Labels** |
| `A` / `I` | Work Item | Alterar **Assignees** / Atribuir a mim |
| `Shift + E` | Work Item | Alterar **Estimate** |
| `Shift + C` | Work Item | Vincular a **Cycle** |
| `Shift + M` | Work Item | Vincular a **Module** |
| `Ctrl + .` | Work Item | Copiar identificador (`PROJ-42`) |
| `Ctrl + Shift + '` | Work Item | Copiar título do work item |
| `Ctrl + Shift + ,` | Work Item / Page | Copiar URL/link interno |
| `Ctrl + Backspace` | Work Item | Excluir work item (com confirmação) |
| `Shift + L` | Page | Trancar / destrancar edição da página (`Lock`) |
| `Shift + F` | Page | Favoritar / desfavoritar página |
| `Shift + R` | Page | Arquivar / restaurar página |
