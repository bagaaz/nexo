# 06 — Funcionalidades, Regras de Negócio e Matriz de Escopo

> **Fonte analisada (Observado):** `apps/api/plane/app/views/*`, `apps/api/plane/bgtasks/issue_activities_task.py`, `apps/api/plane/bgtasks/issue_automation_task.py`, `packages/constants/src/*`, `packages/editor/*` e `packages/i18n/src/locales/*`.

---

## 1. Criação de Projeto e Provisionamento Padrão

Ao criar um novo Projeto (`POST /workspaces/{slug}/projects/`):
1. **Validação do `identifier`:** 1 a 12 caracteres alfanuméricos/sublinhado em caixa alta (ex.: `APP`, `RUST`), único dentro do workspace e registrado também no histórico de identificadores para evitar colisões.
2. **Estados padrão provisionados automaticamente (`packages/constants/src/state.ts`):**
   | Ordem (`sequence`) | Nome (`name`) | Grupo (`group`) | Cor (`color`) | `default` |
   |---|---|---|---|---|
   | `15000` | `Backlog` | `backlog` | `#D9D9D9` | `true` |
   | `25000` | `Todo` | `unstarted` | `#3F76FF` | `false` |
   | `35000` | `In Progress` | `started` | `#F59E0B` | `false` |
   | `45000` | `Done` | `completed` | `#16A34A` | `false` |
   | `55000` | `Cancelled` | `cancelled` | `#DC2626` | `false` |
   - Caso `intake_view` seja ativado, provisiona também o estado oculto `Triage` (`group="triage"`, `is_triage=true`, cor `#FF7700`) e o registro padrão `Intake`.
3. **Preferências de exibição iniciais (`ProjectUserProperty`):**
   - `display_filters`: `{"layout": "list", "group_by": "state", "order_by": "sort_order", "sub_issue": true, "show_empty_groups": true}`
   - `display_properties`: todas `true` por padrão (`key`, `state`, `priority`, `assignee`, `labels`, `start_date`, `due_date`, `estimate`, `cycle`, `modules`, `sub_issue_count`, `attachment_count`, `link`).

---

## 2. Ciclo de Vida e Regras de Work Items (`Issue`)

### 2.1 Numeração Monotônica (`sequence_id`) e Ordenação (`sort_order`)
- Cada projeto mantém um contador monotônico (`PROJ-1`, `PROJ-2`, ...). Em PostgreSQL o Plane usa `pg_advisory_xact_lock`; em **SQLite WAL** uma simples transação `BEGIN IMMEDIATE` já garante atomicidade absoluta sem contenção em modo mono-usuário (`UPDATE project_sequences SET last_sequence = last_sequence + 1 WHERE project_id = ? RETURNING last_sequence`).
- Excluir um work item **nunca reutiliza** seu `sequence_id`.
- **Ordenação manual (`sort_order`):** Novos itens recebem `max(sort_order no estado) + 10000` (ou `65535` se vazio). Ao arrastar um card entre os itens `A` e `B`, o novo `sort_order` é `(A.sort_order + B.sort_order) / 2.0`. Se a diferença ficar menor que `0.0001`, reindexa a coluna em múltiplos de `10000`.

### 2.2 Transições de Estado, `completed_at` e Arquivamento
- **Estado padrão:** Se `state_id` não for enviado na criação, atribui o estado `is_default = true` (não-triage) do projeto.
- **`completed_at` automático (`issue.py:240-255`):**
  - Quando `state_id` muda para um estado com `group == "completed"`, grava `completed_at = now()`.
  - Quando sai de `"completed"` para qualquer outro grupo (`backlog`, `unstarted`, `started`, `cancelled`), limpa `completed_at = NULL`.
- **Regra de Arquivamento (`ARCHIVABLE_STATE_GROUPS`):**
  - Somente work items cujo estado atual pertence a **`completed` ou `cancelled`** podem ser arquivados manualmente ou por automação (`archive_in`).
  - Itens arquivados saem das listagens normais, cycles e modules, mas permanecem consultáveis em *Archives* e via `workitem(action="list_archived")` no MCP.
- **Automações de Projeto (`bgtasks/issue_automation_task.py`):**
  - `archive_in` (`1..12` meses): arquiva automaticamente itens em `completed`/`cancelled` sem atualização há `N` meses.
  - `close_in` (`1..12` meses): move itens abertos inativos há `N` meses para o estado `cancelled`.
  - *(Na versão local Windows, rodamos essa verificação leve uma vez na abertura do app em `< 5ms`, sem precisar de Celery Beat!)*

### 2.3 Hierarquia Pai/Sub-issues e Relações Bidirecionais
- **Sub-issues (`parent_id`):** Um work item pode ter sub-issues (e na tela do pai exibe-se a barra de progresso `concluídas / total` + distribuição por grupo de estado). Impedir ciclos (`A -> B -> A` ou `parent_id == id`).
- **Relações (`IssueRelation`):**
  - Armazenadas de forma direcionada e exibidas em ambos os lados com o rótulo inverso correspondente:
    - `blocked_by` ↔ `blocking` (exibe ícone de alerta vermelho no card bloqueado!)
    - `relates_to` ↔ `relates_to`
    - `duplicate` ↔ `duplicate`
    - `start_before` ↔ `start_after`
    - `finish_before` ↔ `finish_after`
    - `implemented_by` ↔ `implements`

---

## 3. Rastreamento Automático de Atividades (`bgtasks/issue_activities_task.py`)

Toda mutação em um `Issue` ou seus sub-recursos grava registros em `issue_activities` compartilhando o mesmo `epoch` (timestamp Unix da operação). Os **19 rastreadores** observados no código são:

| Função Observada | `field` gravado | `verb` | Exemplo de `comment` gerado |
|---|---|---|---|
| `create_issue_activity` | `None` | `created` | `"created the work item"` |
| `track_name` | `name` | `updated` | `"updated the name to"` |
| `track_description` | `description` | `updated` | `"updated the description to"` *(coalesce se a última atividade do mesmo autor já foi `description`!)* |
| `track_state` | `state` | `updated` | `"updated the state to"` (`old_identifier`/`new_identifier` = state UUID) |
| `track_priority` | `priority` | `updated` | `"updated the priority to"` |
| `track_parent` | `parent` | `updated` | `"updated the parent issue to"` (`PROJ-10`) |
| `track_start_date` | `start_date` | `updated` | `"updated the start date to"` |
| `track_target_date` | `target_date` | `updated` | `"updated the due date to"` |
| `track_labels` | `labels` | `updated` | `"added the label"` / `"removed the label"` (1 registro por label alterada) |
| `track_assignees` | `assignees` | `updated` | `"added the assignee"` / `"removed the assignee"` |
| `track_estimate_points` | `estimate` | `updated` | `"updated the estimate point to"` |
| `track_archive_at` | `archived_at` | `updated` | `"archived the work item"` / `"restored the work item"` |
| `create/update/delete_comment_activity` | `comment` | `created`/`updated`/`deleted` | Vincula `issue_comment_id` |
| `create/delete_cycle_issue_activity` | `cycles` | `updated` | `"added to cycle"` / `"removed from cycle"` |
| `create/delete_module_issue_activity` | `modules` | `updated` | `"added to module"` / `"removed from module"` |
| `create/update/delete_link_activity` | `link` | `created`/`updated`/`deleted` | URL adicionada/editada/removida |
| `create/delete_attachment_activity` | `attachment` | `created`/`deleted` | Nome do arquivo anexado/removido |
| `create/delete_issue_relation_activity` | `<relation_type>` | `created`/`deleted` | Registra atividade **nos dois work items** da relação! |

---

## 4. Motor de Filtros, PQL, Agrupamento e Ordenação

### 4.1 Filtros da UI + PQL (Plane Query Language)
- **Propriedades filtráveis:** `state`, `state_group`, `priority`, `assignees`, `created_by`, `labels`, `cycle`, `module`, `project`, `issue_type`, `start_date`, `target_date`, `created_at`, `updated_at`, `is_draft`, `is_archived`.
- **Operadores (`rich-filters` & `pql_reference.py`):** igualdade (`=`), diferença (`!=`), inclusão (`IN`, `NOT IN`), comparação de datas (`<`, `<=`, `>`, `>=`, `BETWEEN`), nulidade (`IS NULL`, `IS NOT NULL`, `IS EMPTY`), busca textual (`~` via `issues_fts`) e funções dinâmicas (`today()`, `startOfWeek()`, `daysAgo(n)`, `isOverdue()`, `openStates()`, `activeCycle()`).

### 4.2 Agrupamento (`group_by` / `sub_group_by`) e Ordenação (`order_by`)
- **`group_by` suportados:** `state`, `state_detail.group`, `priority`, `labels`, `assignees`, `cycle`, `module`, `project`, `created_by`, `None`.
- **`order_by` suportados:** `sort_order` (Manual), `-created_at`, `created_at`, `-updated_at`, `updated_at`, `start_date`, `-start_date`, `target_date`, `-target_date`, `-priority`, `priority` (ordem lógica: `urgent > high > medium > low > none`), `state__name`, `estimate_point__key`.

---

## 5. Regras Específicas de Cycles, Modules, Pages, Views, Stickies e i18n

1. **Cycles (`cycles`):**
   - Não permite sobreposição de datas entre dois cycles ativos do mesmo projeto (`date-check`), a menos que `parallel_cycles` esteja habilitado.
   - **Burndown Chart:** Calcula diariamente `total_scope` (itens/pontos no ciclo naquela data) vs. `completed` vs. linha guia ideal linear entre `start_date` e `end_date`.
   - **Transferir pendentes (`transfer-issues`):** Só permitido após o encerramento do ciclo (`end_date < now` ou ação `complete`); move todos os itens de grupos não-`completed`/`cancelled` para o novo ciclo e salva o `progress_snapshot` histórico do ciclo encerrado.
2. **Modules (`modules`):**
   - Relação `N:N` livre com work items (`module_issues`).
   - Possui status manual próprio (`backlog`, `planned`, `in-progress`, `paused`, `completed`, `cancelled`), datas `start_date`/`target_date` e links de referência (`module_links`).
3. **Pages (`pages` — Editor TipTap `@plane/editor`):**
   - Suporta headings `H1..H6`, listas ordenadas/bullet/task-list (`[ ]`), tabelas com resize, blocos de código com syntax highlight, citações, callouts, divisores, imagens locais (drag-and-drop ou `Ctrl+V` da área de transferência!), links e menções inline a work items (`#PROJ-42` / `@`) que alimentam `page_references` (*backlinks*).
   - Página com `is_locked = true` impede edição até ser destrancada; exclusão definitiva exige arquivar antes (`archived_at != null`).
4. **Internacionalização (`packages/i18n`):**
   - O Plane possui **22 idiomas** completos em `packages/i18n/src/locales/` (incluindo **`pt-BR`** e **`en`**!). Na nossa versão local podemos suportar **`pt-BR`** (padrão) e **`en`** desde o MVP.

---

## 6. Matriz de Priorização para a Versão Local Mono-Usuário (Windows)

| Módulo / Funcionalidade | Escopo Sugerido | Justificativa para Uso Individual Local |
|---|---|---|
| Workspace local + Múltiplos Projetos + Estados + Labels hierárquicas + Estimativas | **MVP (Fase 1)** | Núcleo essencial de organização. |
| Work Items completos (Chave `PROJ-N`, prioridades, datas, sub-issues, relações, links, anexos locais, comentários, reações, histórico `IssueActivity`) | **MVP (Fase 1)** | Paridade total com a experiência diária do Plane. |
| Layouts **List**, **Kanban** (com swimlanes e drag-and-drop) e **Spreadsheet** | **MVP (Fase 1)** | Os 3 layouts mais usados no dia a dia. |
| Layouts **Calendar** e **Timeline / Gantt** (com dependências) | **MVP / Fase 1.5** | Altíssimo valor visual para planejamento individual. |
| **Peek Overview** (Side Drawer / Modal / Full Page) + **Command Palette (`Ctrl+K`)** + **Atalhos de Teclado** | **MVP (Fase 1)** | Essencial para sensação de rapidez e fluidez nativa. |
| **Cycles** (com Burndown e transferência) + **Modules** + **Saved Views** (Projeto e Global) | **MVP (Fase 1)** | Diferenciais centrais do Plane sobre um Kanban simples. |
| **Pages (Wiki Rich-Text TipTap)** com subpáginas, backlinks para issues e colagem de imagens | **MVP (Fase 1)** | Documentação integrada às tarefas, 100% offline. |
| **Stickies** + **Workspace Home** + **Your Work** (heatmap de produtividade pessoal) + **Favoritos** | **MVP (Fase 1)** | Excelente para painel diário do usuário único. |
| **API REST `/api/v1/`** + **Servidor MCP Embutido (`stdio` + `HTTP`)** + **Compilador PQL + Busca FTS5** | **MVP (Fase 1)** | Requisito central solicitado: integração imediata com agentes de IA e automações! |
| Temas **Light / Dark / High Contrast** com paleta Propel exata + Idiomas **`pt-BR` / `en`** + **Backup/Export CSV/JSON/SQLite** | **MVP (Fase 1)** | Identidade visual fiel e segurança dos dados locais. |
| **Intake (Triage)** + **Drafts** + **Time Tracking (`work_log`)** + **Analytics avançado** + **Webhooks locais** + **Export XLSX** + **Importador JSON/CSV/GitHub** | **Fase 2** | Complementos úteis após o núcleo estar sólido. |
| Login/Senha, OAuth/SSO, Convites por e-mail, Papéis RBAC (`Guest`/`Member`), Billing/Planos, Colaboração multi-cursor Yjs/Redis (`apps/live`), Sites públicos (`apps/space`), Redis/Celery/RabbitMQ/S3/PostgreSQL | **Fora de Escopo (Remover)** | Complexidade de nuvem multi-tenant desnecessária que deixa o Plane oficial pesado (~8 containers Docker, >3 GB RAM). |
