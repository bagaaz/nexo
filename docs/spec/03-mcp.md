# 03 — Especificação do Servidor MCP (`plane-mcp-server`)

> **Fonte analisada (Observado):** `_ref/plane-mcp-server` (`makeplane/plane-mcp-server`, Python 3.10+ / `FastMCP` + `plane-sdk`) e evidência estática REA `ev_532624a2fd408af202e33648dbe60ad036f6ad18a7240a08364083e1f9e6a863`.

---

## 1. Arquitetura do Servidor MCP Oficial

### 1.1 Linguagem, Stack e Modos de Transporte (`plane_mcp/__main__.py`, `server.py`)
O servidor oficial é escrito em **Python** sobre **FastMCP** e expõe 3 modos de transporte selecionados por argumento posicional (`python -m plane_mcp <mode>`):

| Transporte | Comando / Endpoint | Autenticação | Uso Principal |
|---|---|---|---|
| **stdio** | `plane-mcp-server stdio` | Env vars: `PLANE_API_KEY`, `PLANE_WORKSPACE_SLUG`, `PLANE_BASE_URL` (default `https://api.plane.so`) | Clientes locais (Claude Desktop, Cursor, Windsurf, VS Code, Antigravity, Codex, Claude Code). |
| **Streamable HTTP** | `plane-mcp-server http` (porta `8211`) | Dois caminhos montados no mesmo ASGI:<br>1) `/http/api-key/mcp` — headers `x-api-key` + `x-workspace-slug`<br>2) `/oauth/mcp` — fluxo OAuth 2.1 completo | Agentes remotos ou múltiplos clientes locais compartilhando uma instância HTTP. |
| **SSE (Legado)** | `plane-mcp-server sse` | OAuth 2.1 | Compatibilidade retroativa com clientes MCP antigos. |

### 1.2 Padrão de Consolidação Resource-Action + Aliases Legados (`tools/registry.py`, `legacy.py`, `middleware.py`)
Uma descoberta arquitetural crucial no código atual do `plane-mcp-server`:
- **Antes:** o servidor anunciava **177 tools individuais** (`list_projects`, `create_work_item`, `update_work_item`, etc.), consumindo enorme janela de contexto do LLM.
- **Agora (Arquitetura Atual):** anuncia **33 tools consolidadas por recurso** (cobrindo **233 ações** no total, ~74k caracteres de manifesto), onde cada tool recebe um parâmetro obrigatório `action: Literal[...]` (exceto `get_pql_reference`, que não tem `action`).
- **Pipeline de 3 Middlewares (`middleware.py`):**
  1. `PlaneLoggingMiddleware` — registra `tool`, `resource` e `action` em JSON.
  2. `CoerceArguments` (`coercion.py`) — repara argumentos serializados como string pelo LLM (ex.: `'["uuid1"]'` → `["uuid1"]`, `"10"` → `10`, `"true"` → `True`) antes da validação de schema!
  3. `ValidateActionArguments` — rejeita chamadas sem `action` (respondendo com a lista exata de ações suportadas) e rejeita parâmetros que não pertencem à `action` escolhida (evitando que parâmetros ignorados silenciosamente gerem respostas enganosas).
- **Compatibilidade com Nomes Legados (`legacy.py`):** **169 dos 177 nomes antigos** continuam funcionando de forma transparente caso um agente chame `create_work_item` ou `list_projects` diretamente (mapeando `work_item_id` → `workitem_id`), sem poluir `tools/list`!
- **Resources e Prompts MCP:** O servidor oficial **não registra** `mcp.resource` nem `mcp.prompt`; toda a superfície é exposta como `tools` (incluindo `get_pql_reference` como tool `readOnlyHint=True` e leitura de imagens inline retornando `Image` do MCP).

---

## 2. Catálogo Completo das 33 Tools MCP (233 Ações)

A ordem em `RESOURCES` (`tools/registry.py:55-89`) é fixa para preservar prompt-cache dos clientes MCP. Abaixo agrupamos por domínio indicando **Escopo CE/Local** (20 tools nucleares do Plane CE) vs. **Escopo Comercial/Enterprise** (13 tools marcadas com `@plan_gated` no código oficial).

---

### 2.1 Domínio Nuclear CE — Obrigatório na Versão Local (20 Tools)

#### 1. `workspace` — Configurações do Workspace Conectado
- **Ações:**
  - `retrieve` *(read)* — retorna `{slug, id, name}` do workspace atual.
  - `get_features` *(read)* — retorna flags de funcionalidades do workspace.
  - `update_features` — altera flags opcionais (`project_grouping`, `initiatives`, `teams`, `customers`, `wiki`, `pi`).
- **Aliases legados:** `get_features`, `update_workspace_features`.

#### 2. `member` — Usuário Atual e Membros
- **Ações:**
  - `me` *(read)* — `GET /api/v1/users/me/` (usuário autenticado).
  - `list_workspace` *(read)* — `GET /api/v1/workspaces/{slug}/members-lite/` (opcionais: `first_name`, `last_name`, `email`, `display_name`, `role_slug`, `is_active`, `is_bot`, `cursor`, `per_page`, `order_by`).
  - `list_project` *(read)* — `GET .../projects/{project_id}/members/` (`requires: project_id`).
  - `list_roles`, `retrieve_role`, `add_to_project`, `change_project_role`, `remove_from_project`, `change_workspace_role`.
- **Aliases legados:** `get_me`, `get_workspace_members`, `get_project_members`, `list_roles`, `retrieve_role`.

#### 3. `project` — Projetos
- **Ações:**
  - `list` *(read)* — `GET .../projects-lite/` (opcionais: `cursor`, `per_page`, `order_by`).
  - `retrieve` *(read)* — `GET .../projects/{project_id}/` (`requires: project_id`).
  - `create` — `POST .../projects/` (`requires: name, identifier`; opcionais: `description`, `description_html`, `project_lead`, `default_assignee`, `emoji`, `cover_image`, `timezone`, `archive_in`, `close_in`, `external_source`, `external_id`).
  - `update` — `PATCH .../projects/{project_id}/` (`requires: project_id`; opcionais: todos acima + `network`, `default_state`, `estimate`, `is_time_tracking_enabled`).
  - `delete` *(destructive)* — `DELETE .../projects/{project_id}/`.
  - `archive` / `unarchive` — `POST` / `DELETE .../projects/{project_id}/archive/`.
  - `worklog_summary` *(read)* — `GET .../projects/{project_id}/summary/`.
  - `get_features` *(read)* / `update_features` — lê/ativa `modules`, `cycles`, `views`, `pages`, `intakes`, `workitem_types`, `epics`, `parallel_cycles`, `project_updates`, `workflows`.
- **Aliases legados:** `list_projects`, `retrieve_project`, `create_project`, `update_project`, `delete_project`, `get_project_worklog_summary`, `update_project_features`.

#### 4. `state` — Estados de Workflow
- **Ações:**
  - `list` *(read)* — `GET .../projects/{project_id}/states/` (opcionais: `project_id`, `cursor`, `per_page`).
  - `retrieve` *(read)* — `GET .../states/{state_id}/` (`requires: state_id`, opcional `project_id`).
  - `create` — `POST .../states/` (`requires: name, color`; opcionais: `project_id`, `description`, `sequence`, `group`, `default`, `external_source`, `external_id`).
  - `update` — `PATCH .../states/{state_id}/` (`requires: state_id`; opcionais: `project_id`, `name`, `color`, `description`, `sequence`, `group`, `default`).
  - `delete` *(destructive)* — `DELETE .../states/{state_id}/`.
- **Aliases legados:** `list_states`, `retrieve_state`, `create_state`, `update_state`, `delete_state`.

#### 5. `label` — Etiquetas (Labels)
- **Ações:**
  - `list` *(read)* — `requires: project_id`; opcionais: `cursor`, `per_page`.
  - `retrieve` *(read)* — `requires: project_id, label_id`.
  - `create` — `requires: project_id, name`; opcionais: `color`, `description`, `parent`, `sort_order`, `external_source`, `external_id`.
  - `update` — `requires: project_id, label_id`; opcionais acima.
  - `delete` *(destructive)* — `requires: project_id, label_id`.
- **Aliases legados:** `list_labels`, `retrieve_label`, `create_label`, `update_label`, `delete_label`.

#### 6. `project_estimate` — Sistema de Estimativa e Pontos
- **Ações:**
  - `retrieve` *(read)* (`project_id`), `create` (`project_id, name` + `type`, `description`, `last_used`), `update` (`project_id`), `delete` *(destructive)* (`project_id`), `link` (`project_id, estimate_id`).
  - `list_points` *(read)* (`project_id, estimate_id`), `create_points` (`project_id, estimate_id, points`), `update_point` (`project_id, estimate_id, estimate_point_id` + `value, key, description`), `delete_point` *(destructive)*.
- **Aliases legados:** `get_project_estimate`, `create_project_estimate`, `update_project_estimate`, `delete_project_estimate`, `link_estimate_to_project`, `list_project_estimate_points`, `create_project_estimate_points`, `update_project_estimate_point`, `delete_project_estimate_point`.

#### 7. `workitem` — Work Items (Issues / Tarefas / Épicos)
- **Campos de escrita (`WRITE_FIELDS`):** `name`, `assignees` (`list[str]`), `labels` (`list[str]`), `type_id`, `point`, `description_html`, `description_stripped`, `priority` (`urgent|high|medium|low|none`), `start_date`, `target_date`, `sort_order`, `is_draft`, `parent`, `state`, `estimate_point`, `external_source`, `external_id`.
- **Nota sobre menções (`toolkit/mentions.py`):** Converte automaticamente tokens `@[user-uuid]` em `description_html` para tags `<mention-component>` do editor TipTap e vice-versa!
- **Ações (13):**
  - `list` *(read)* — opcionais: `project_id` (se omitido, busca em todo o workspace!), `pql`, `order_by`, `per_page`, `cursor`, `expand`, `fields`, `external_id`, `external_source`.
  - `list_archived` *(read)* — `requires: project_id`; opcionais: `pql` + campos de query.
  - `retrieve` *(read)* — `requires: project_id, workitem_id`; opcionais: `expand`, `fields`.
  - `retrieve_by_identifier` *(read)* — `requires: workitem_identifier` (ex.: `"ENG-42"`); opcionais: `expand`, `fields`.
  - `search` *(read)* — `requires: query`; busca textual em todo o workspace (`/work-items/search/`).
  - `count` *(read)* — opcionais: `project_id`, `pql`, `group_by`, `sub_group_by` (valores válidos de `group_by`: `state_id`, `state__group`, `priority`, `project_id`, `type_id`, `labels__id`, `assignees__id`, `issue_module__module_id`, `cycle_id`, `created_by`, `target_date`, `start_date`).
  - `create` — `requires: project_id, name`; opcionais: todos de `WRITE_FIELDS`.
  - `update` — `requires: project_id, workitem_id`; altera apenas os campos informados.
  - `delete` *(destructive)* — `requires: project_id, workitem_id`.
  - `archive` — `requires: project_id, workitem_id`; opcional: `archive: bool = True` (`False` desarquiva; exige estado `completed` ou `cancelled`).
  - `manage_assignee` — `requires: project_id, workitem_id`; opcionais: `add_user_id`, `remove_user_id` (faz merge incremental, removendo antes de adicionar).
  - `manage_label` — `requires: project_id, workitem_id`; opcionais: `add_label_id`, `remove_label_id` (merge incremental).
  - `read_description_image` *(read)* — `requires: project_id, workitem_id, asset_id` (retorna objeto `Image` nativo do MCP para visão multimodal!).
- **Aliases legados:** `list_work_items`, `list_archived_work_items`, `retrieve_work_item`, `retrieve_work_item_by_identifier`, `search_work_items`, `count_work_items`, `create_work_item`, `update_work_item`, `delete_work_item`, `manage_work_item_archive`, `manage_work_item_assignee`, `manage_work_item_label`.

#### 8. `get_pql_reference` — Referência da Plane Query Language (PQL)
- **Parâmetro único (sem `action`):** `detail: Literal["brief", "full"] = "full"`.
- **Propósito:** Retorna a gramática completa do PQL usado no parâmetro `pql` das tools `workitem`, `cycle`, `module`, `view` e `dashboard`:
  - **Campos:** `priority`, `stateGroup`, `isDraft`, `isArchived`, `title ~ "..."`, `text ~ "..."`, `id = "PROJ-11"`, `dueDate`, `startDate`, `createdAt`, `updatedAt`, `assignee`, `state`, `label`, `cycle`, `module`, `project`, `createdBy`, `type`.
  - **Operadores:** `=`, `!=`, `>`, `>=`, `<`, `<=`, `~`, `IN (...)`, `NOT IN (...)`, `IS NULL`, `IS NOT NULL`, `IS EMPTY`, `IS NOT EMPTY`, `BETWEEN a AND b`, `AND`, `OR`, `NOT`.
  - **Funções:** `today()`, `now()`, `startOfWeek()`, `endOfWeek()`, `startOfMonth()`, `daysAgo(n)`, `daysFromNow(n)`, `currentUser()`, `activeCycle()`, `completedCycles()`, `upcomingCycles()`, `openStates()`, `closedStates()`, `activeStates()`, `isOverdue()`, `hasNoAssignee()`, `hasNoLabel()`, `isTopLevel()`, `isSubWorkItem()`, `hasChildren()`, `childOf("PROJ-5")`, `blockedBy("PROJ-5")`, `blocks("PROJ-5")`.

#### 9. `workitem_comment` — Comentários em Work Items
- **Ações:** `list` *(read)* (`project_id, workitem_id`), `retrieve` *(read)* (`+ comment_id`), `create` (`project_id, workitem_id, comment_html` + `access`), `update` (`project_id, workitem_id, comment_id` + `comment_html`), `delete` *(destructive)*.
- **Aliases legados:** `list_work_item_comments`, `retrieve_work_item_comment`, `create_work_item_comment`, `update_work_item_comment`, `delete_work_item_comment`.

#### 10. `workitem_activity` — Histórico de Alterações
- **Ações:** `list` *(read)* (`project_id, workitem_id` + `cursor, per_page`), `retrieve` *(read)* (`project_id, workitem_id, activity_id`).
- **Aliases legados:** `list_work_item_activities`, `retrieve_work_item_activity`.

#### 11. `workitem_link` — Links Externos do Work Item
- **Ações:** `list` *(read)*, `retrieve` *(read)*, `create` (`project_id, workitem_id, url` + `title`), `update` (`+ link_id`), `delete` *(destructive)*.
- **Aliases legados:** `list_work_item_links`, `retrieve_work_item_link`, `create_work_item_link`, `update_work_item_link`, `delete_work_item_link`.

#### 12. `workitem_attachment` — Anexos do Work Item
- **Ações:**
  - `list` *(read)* (`project_id, workitem_id`)
  - `read` *(read)* (`project_id, workitem_id, attachment_id` — retorna imagens como `Image` MCP e textos inline!)
  - `download_url` *(read)* (`project_id, workitem_id, attachment_id`)
  - `upload_from_url` (`project_id, workitem_id, url` + `name` — na versão local, convém aceitar também `local_file_path`!)
  - `delete` *(destructive)* (`project_id, workitem_id, attachment_id`).

#### 13. `workitem_relation` — Relações e Dependências entre Work Items
- **Ações:**
  - `list` *(read)* (`project_id, workitem_id`)
  - `create` (`project_id, workitem_id, workitem_ids` + `relation_type`: `blocked_by`, `blocking`, `relates_to`, `duplicate`, `start_before`, `finish_before`)
  - `delete` *(destructive)* (`project_id, workitem_id, related_workitem_id` + `is_dependency`)
  - *(Ações de definições customizadas comerciais: `list_definitions`, `create_definition`, `update_definition`, `delete_definition`.)*

#### 14. `workitem_subscriber` — Inscritos no Work Item
- **Ações:** `list` *(read)*, `manage` (`workitem_identifier` ou `project_id + workitem_id`, `add_user_id`, `remove_user_id`).

#### 15. `cycle` — Ciclos / Sprints
- **Ações (11):**
  - `list` *(read)* (`project_id` + `archived`, `status`, `cursor`, `per_page`, `order_by`)
  - `retrieve` *(read)* (`project_id, cycle_id`)
  - `create` (`project_id, name, owned_by` + `description`, `start_date`, `end_date`, `timezone`)
  - `update` (`project_id, cycle_id` + campos acima)
  - `delete` *(destructive)* (`project_id, cycle_id`)
  - `list_workitems` *(read)* (`project_id, cycle_id` + `pql`, `order_by`, `cursor`, `per_page`, `expand`, `fields`)
  - `manage_workitems` (`project_id, cycle_id` + `add_ids`, `remove_ids`)
  - `transfer_workitems` (`project_id, cycle_id, new_cycle_id` — move pendentes após encerramento)
  - `complete` (`project_id, cycle_id` — define `end_date = hoje`)
  - `archive` / `unarchive` (`project_id, cycle_id`).

#### 16. `module` — Módulos de Funcionalidades
- **Ações (9):** `list` *(read)*, `retrieve` *(read)*, `create` (`project_id, name` + `description, start_date, target_date, status, lead, members`), `update`, `delete` *(destructive)*, `list_workitems` *(read)* (`+ pql`), `manage_workitems` (`add_ids, remove_ids`), `archive`, `unarchive`.

#### 17. `page` — Páginas (Wiki de Workspace ou Projeto)
- **Ações (10):**
  - `list` *(read)* (opcional `project_id`, `cursor`, `per_page`)
  - `retrieve` *(read)* (`page_id` + opcional `project_id`)
  - `create` (`name, description_html` + `project_id`, `parent_id`, `access`, `color`, `is_locked`)
  - `update` (`page_id` + `project_id`, `name`, `description_html` — recusa edição se `is_locked` ou `archived_at != null`)
  - `archive` (`page_id` + `archive: bool = True`)
  - `delete` *(destructive)* (`page_id` — exige estar arquivada antes!)
  - `list_workitem_pages`, `attach_to_workitem`, `detach_from_workitem`, `set_collection`.

#### 18. `view` — Views Salvas
- **Ações (5):** `list` *(read)* (opcional `project_id`), `retrieve` *(read)* (`view_id`), `create` (`name` + `project_id, description, pql, access`), `update` (`view_id`), `delete` *(destructive)* (`view_id`).

#### 19. `intake` — Fila de Triagem (Intake)
- **Ações (5):** `list` *(read)* (`project_id`), `retrieve` *(read)* (`project_id, workitem_id`), `create` (`project_id, name` + `description_html, priority`), `update` (`project_id, workitem_id` + `status` `-2..2`, `snoozed_till`, `duplicate_to`), `delete` *(destructive)*.

#### 20. `work_log` — Apontamento de Tempo (Time Tracking)
- **Ações (4):** `list` *(read)* (`project_id, workitem_id`), `create` (`project_id, workitem_id, duration` + `description`), `update` (`+ work_log_id`), `delete` *(destructive)*. *(No Plane Cloud é `@plan_gated`, mas no nosso app local mono-usuário é trivial e muito útil manter liberado no SQLite!)*

---

### 2.2 Tools Comerciais / Enterprise do Servidor Oficial (13 Tools — Fase 2 ou Fora de Escopo MVP)

No código do `plane-mcp-server`, estas 13 tools dependem de endpoints exclusivos da edição comercial (Plane Pro/Business/Enterprise):
1. `workitem_type` (`list`, `retrieve`, `resolve`, `create`, `update`, `delete`, `import_to_project`) — *Recomendado incluir na Fase 2 pois o modelo `IssueType` já existe no CE!*
2. `workitem_property` (14 ações de custom fields `cf[...]`) — *Fase 2/3*.
3. `milestone` (7 ações de marcos por projeto) — *Fase 2 (muito simples em SQLite)*.
4. `template` (4 ações de templates reutilizáveis) — *Fase 2*.
5. `collection` (13 ações de pastas de páginas Wiki) — *Fora de escopo MVP (páginas já têm `parent_id`)*.
6. `dashboard` (14 ações de widgets customizados) — *Fora de escopo MVP (já temos Analytics nativo)*.
7. `initiative` (10 ações multi-projeto executivo) — *Fora de escopo mono-usuário*.
8. `release`, `release_label`, `release_tag` (gestão de releases) — *Fase 3 opcional*.
9. `customer`, `customer_property`, `customer_request` (CRM de clientes) — *Fora de escopo mono-usuário*.

---

## 3. Como Expor o MCP na Nossa Versão Local Windows

Em vez de exigir que o usuário instale Python + `uv` + configure variáveis `PLANE_API_KEY` manualmente, nossa versão em **Rust** (ou Go) deve embutir o servidor MCP **diretamente no mesmo executável nativo** (`nexo.exe`):

```mermaid
flowchart LR
    subgraph Clientes_IA["Agentes de IA no Windows"]
        C1["Claude Desktop / Cursor / Windsurf"]
        C2["Antigravity / VS Code / Claude Code"]
    end

    subgraph App_Windows["nexo.exe (Binário Único)"]
        STDIO["Subcomando: nexo.exe mcp\n(JSON-RPC 2.0 sobre stdio)"]
        HTTP_MCP["Endpoint Local: http://127.0.0.1:43110/mcp\n(MCP Streamable HTTP)"]
        CORE["Core Engine + Parser PQL\n(Acesso direto ou IPC local)"]
        DB[("SQLite WAL + FTS5\n%LOCALAPPDATA%\\Nexo\\plane.db")]
    end

    C1 -->|"stdio"| STDIO --> CORE
    C2 -->|"Streamable HTTP"| HTTP_MCP --> CORE
    CORE --> DB
```

### Requisitos de Design do Nosso MCP Local:
1. **Zero dependências externas (sem Python, Node ou Docker):**
   - Modo **stdio**: executar `C:\Users\<user>\AppData\Local\Nexo\nexo.exe mcp` fala JSON-RPC 2.0 MCP direto no `stdin/stdout` abrindo o banco SQLite em modo `WAL` (leituras e escritas concorrentes seguras com a janela aberta do app desktop, + notificação local para atualizar a UI em tempo real!).
   - Modo **Streamable HTTP**: enquanto o app desktop estiver aberto (ou na bandeja do Windows / System Tray), expõe `http://127.0.0.1:43110/mcp` (com validação opcional de `X-API-Key` configurável na tela *Settings > API & MCP*).
2. **100% de compatibilidade de nomes e assinaturas:**
   - Manter exatamente os **mesmos nomes das tools** (`workitem`, `project`, `cycle`, `module`, `state`, `label`, `project_estimate`, `page`, `view`, `intake`, `workitem_comment`, `workitem_activity`, `workitem_link`, `workitem_attachment`, `workitem_relation`, `workitem_subscriber`, `work_log`, `member`, `workspace`, `get_pql_reference`) **e** o resolvedor de aliases legados (`create_work_item`, `list_projects`, etc.).
   - Manter os middlewares de **coerção tolerante** (`CoerceArguments`) e **validação estrita por `action`** (`ValidateActionArguments`), além do compilador **PQL → SQL SQLite / FTS5**.
   - **Bônus local exclusivo:** em `workitem_attachment`, além de `upload_from_url`, suportar `upload_from_path` (caminho local no Windows) para que agentes de IA anexem prints/arquivos locais diretamente aos cards sem precisar hospedá-los em URL!
   - Botão **"Copiar configuração MCP (Claude / Cursor / VS Code)"** dentro da tela de Configurações do app Windows, gerando o JSON pronto com o caminho exato do executável instalado.
