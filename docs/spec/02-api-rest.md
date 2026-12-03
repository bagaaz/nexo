# 02 — Especificação da API REST (Pública v1 + Interna de Aplicação + Webhooks)

> **Fonte analisada (Observado):**
> - API Pública v1: `apps/api/plane/api/urls/*`, `apps/api/plane/api/views/*`, `apps/api/plane/api/serializers/*`, `apps/api/plane/api/middleware/api_authentication.py`, `apps/api/plane/utils/paginator.py`.
> - API Interna da UI Web: `apps/api/plane/app/urls/*` e `apps/api/plane/app/views/*`.
> - Webhooks e Exportadores: `apps/api/plane/bgtasks/webhook_task.py` e `apps/api/plane/bgtasks/export_task.py`.

---

## 1. Convenções Globais da API Pública (`/api/v1/`)

### 1.1 Autenticação (`api/middleware/api_authentication.py`)
- **Header:** `X-API-Key: <token>` (case-insensitive no HTTP; no Django `X-Api-Key`).
- Valida `APIToken` ativo (`is_active = True`) e não expirado (`expired_at IS NULL OR expired_at > now`), atualizando `last_used`.
- Falha retorna `401 Unauthorized` com `{"detail": "Given API token is not valid"}`.

> **Adaptação Local Mono-Usuário:** Na versão Windows local, conexões vindas da própria WebView2 / `127.0.0.1` podem operar com sessão local implícita quando chamadas pela UI (`/api/...`), enquanto `/api/v1/...` aceita tanto `X-API-Key` configurado pelo usuário quanto um modo *loopback local* opcional nas configurações.

### 1.2 Paginação por Cursor (`utils/paginator.py`)
Todas as rotas de listagem de `/api/v1/` utilizam `OffsetPaginator` codificado como cursor `value:offset:is_prev` (ex.: `100:1:0` = `limit=100, page=1, is_prev=0`):

- **Query params de entrada:**
  - `per_page`: inteiro `1..1000` (default depende do endpoint, geralmente `100`, máximo `MAX_LIMIT = 1000`).
  - `cursor`: string no formato `<limit>:<page_offset>:<is_prev>` (ex.: `"50:1:0"`).
  - `order_by`: campo de ordenação com prefixo `-` opcional para decrescente (ex.: `"-created_at"`, `"sort_order"`, `"-updated_at"`, `"priority"`).
- **Envelope JSON de resposta paginada (Observado):**
```json
{
  "grouped_by": null,
  "sub_grouped_by": null,
  "total_count": 142,
  "next_cursor": "50:1:0",
  "prev_cursor": "50:-1:1",
  "next_page_results": true,
  "prev_page_results": false,
  "count": 50,
  "total_pages": 3,
  "total_results": 142,
  "extra_stats": null,
  "results": [ ... ]
}
```

### 1.3 Projeção Esparsa (`fields`) e Expansão (`expand`) (`api/views/base.py:151-160`)
Qualquer endpoint que herde de `BaseAPIView` / `BaseSerializer` aceita:
- `?fields=id,name,state,priority,sequence_id` — retorna apenas as chaves solicitadas em cada item.
- `?expand=state,assignees,labels,project,type` — substitui UUIDs/arrays de UUIDs pelos objetos aninhados serializados.

### 1.4 Rate Limiting e Tratamento de Erros (`api/views/base.py:72-136`)
- Headers opcionais de resposta: `X-RateLimit-Remaining`, `X-RateLimit-Reset` (na versão local mono-usuário não precisamos impor limite artificial de `60 req/min`, mas podemos emitir `X-RateLimit-Remaining: 9999` para compatibilidade com SDKs).
- Formato padrão de erro:
  - `400 Bad Request`: `{"error": "The payload is not valid"}` / `{"error": "Request body must be a JSON object or array."}`
  - `404 Not Found`: `{"error": "The requested resource does not exist."}`
  - `500 Internal Server Error`: `{"error": "Something went wrong please try again later"}`

---

## 2. Catálogo Completo de Endpoints da API Pública v1 (`/api/v1/`)

> **Nota Importante (Observado em `api/urls/work_item.py`):** O Plane mantém rotas espelhadas em `/issues/` (legado) e `/work-items/` (atual) apontando exatamente para as mesmas `View` classes! Nossa reimplementação deve registrar **ambos os prefixos** no roteador HTTP para garantir 100% de compatibilidade com qualquer versão do `plane-sdk` e do `plane-mcp-server`.

### 2.1 Usuários, Membros e Workspace (`user.py`, `member.py`, `sticky.py`)

| Método | Path (`/api/v1/...`) | Query / Body | Resposta / Notas |
|---|---|---|---|
| `GET` | `/users/me/` | — | Dados do usuário autenticado (`id`, `email`, `display_name`, `first_name`, `last_name`, `avatar_url`, `user_timezone`). |
| `GET` | `/workspaces/{slug}/members/` | — | Lista de membros do workspace (`BaseMemberLiteAPISerializer`: `id`, `display_name`, `email`, `role`, `avatar_url`, `is_bot`). |
| `GET` | `/workspaces/{slug}/members-lite/` | `cursor`, `per_page`, `order_by` | Lista paginada leve de membros do workspace (usada pelo MCP `member`). |
| `GET, POST` | `/workspaces/{slug}/projects/{project_id}/members/` *(e `/project-members/`)* | POST: `{"member": uuid, "role": 20}` | Lista ou adiciona membro ao projeto. |
| `GET` | `/workspaces/{slug}/projects/{project_id}/project-members-lite/` | `cursor`, `per_page` | Lista paginada leve de membros do projeto. |
| `PATCH, DELETE` | `/workspaces/{slug}/projects/{project_id}/members/{pk}/` *(e `/project-members/{pk}/`)* | PATCH: `{"role": 15}` | Atualiza papel ou remove membro. |
| `GET, POST` | `/workspaces/{slug}/stickies/` | `cursor`, `per_page`, `query`; POST: `name`, `description_html`, `color`, `background_color` | Lista ou cria nota adesiva rápida (Sticky). |
| `GET, PATCH, DELETE` | `/workspaces/{slug}/stickies/{id}/` | Campos parciais de Sticky | Detalha, edita ou apaga Sticky (`204`). |

---

### 2.2 Projetos (`api/urls/project.py`, `api/serializers/project.py`)

| Método | Path (`/api/v1/...`) | Request Body / Query Params | Status / Resposta |
|---|---|---|---|
| `GET` | `/workspaces/{slug}/projects/` | `cursor`, `per_page`, `order_by`, `fields`, `expand` | `200` Paginado (`ProjectSerializer`). |
| `GET` | `/workspaces/{slug}/projects-lite/` | `cursor`, `per_page`, `order_by` | `200` Paginado leve (usado pelo MCP `project(action="list")`). |
| `POST` | `/workspaces/{slug}/projects/` | **Obrigatórios:** `name`, `identifier` (1–12 chars). **Opcionais:** `description`, `project_lead`, `default_assignee`, `emoji`, `icon_prop`, `cover_image`, `module_view`, `cycle_view`, `issue_views_view`, `page_view`, `intake_view`, `archive_in`, `close_in`, `timezone`, `is_issue_type_enabled`, `is_time_tracking_enabled`, `external_source`, `external_id`. | `201` Cria projeto + cria os **5 estados padrão** (`Backlog`, `Todo`, `In Progress`, `Done`, `Cancelled`) + estado `Triage` se aplicável. |
| `GET` | `/workspaces/{slug}/projects/{pk}/` | `fields`, `expand` | `200` Detalhe completo do projeto. |
| `PATCH` | `/workspaces/{slug}/projects/{pk}/` | Qualquer subconjunto de criação + `default_state`, `estimate`, `network` | `200` Projeto atualizado. |
| `DELETE` | `/workspaces/{slug}/projects/{pk}/` | — | `204` Soft-delete do projeto. |
| `POST` | `/workspaces/{slug}/projects/{project_id}/archive/` | — | `200` Arquiva projeto (`archived_at = now`). |
| `DELETE` | `/workspaces/{slug}/projects/{project_id}/archive/` | — | `204` Desarquiva projeto (`archived_at = null`). |
| `GET` | `/workspaces/{slug}/projects/{project_id}/summary/` | — | `200` Resumo de horas/worklogs por item. |

---

### 2.3 Estados, Labels e Estimativas (`state.py`, `label.py`, `estimate.py`)

| Método | Path (`/api/v1/...`) | Request Body / Query Params | Status / Resposta |
|---|---|---|---|
| `GET` | `/workspaces/{slug}/projects/{project_id}/states/` | `cursor`, `per_page` | `200` Lista estados ordenados por `sequence`. |
| `POST` | `/workspaces/{slug}/projects/{project_id}/states/` | **Obrigatórios:** `name`, `color`. **Opcionais:** `description`, `sequence`, `group` (`backlog`, `unstarted`, `started`, `completed`, `cancelled`), `default`, `external_source`, `external_id`. | `201` Cria estado; se `default=true`, desmarca o anterior. |
| `GET, PATCH, DELETE` | `/workspaces/{slug}/projects/{project_id}/states/{state_id}/` | Campos parciais de `State` | `200` / `204` (impede deletar o único estado do grupo ou o `default`). |
| `GET` | `/workspaces/{slug}/projects/{project_id}/labels/` | `cursor`, `per_page` | `200` Lista labels do projeto. |
| `POST` | `/workspaces/{slug}/projects/{project_id}/labels/` | **Obrigatório:** `name`. **Opcionais:** `color`, `description`, `parent` (UUID), `sort_order`, `external_source`, `external_id`. | `201` Cria label. |
| `GET, PATCH, DELETE` | `/workspaces/{slug}/projects/{project_id}/labels/{pk}/` | Campos parciais de `Label` | `200` / `204`. |
| `GET, POST, PATCH, DELETE` | `/workspaces/{slug}/projects/{project_id}/estimates/` | POST: `name`, `type` (`points`\|`categories`), `description` | `200` / `201` / `204` Estimativa ativa do projeto. |
| `GET, POST` | `/workspaces/{slug}/projects/{project_id}/estimates/{estimate_id}/estimate-points/` | POST: `points: [{"key": 1, "value": "1"}, ...]` | `200` / `201` Pontos de estimativa. |
| `PATCH, DELETE` | `/workspaces/{slug}/projects/{project_id}/estimates/{estimate_id}/estimate-points/{estimate_point_id}/` | `key`, `value`, `description` | `200` / `204`. |

---

### 2.4 Work Items / Issues e Sub-recursos (`api/urls/work_item.py`, `api/serializers/issue.py`)

*(Todas as rotas abaixo aceitam tanto `/work-items/` quanto `/issues/`.)*

| Método | Path (`/api/v1/...`) | Query / Body | Status / Resposta |
|---|---|---|---|
| `GET` | `/workspaces/{slug}/work-items/search/` | `?search=<termo>&project_id=<uuid>&workspace_search=true` | `200` Busca textual por identificador (`PROJ-12`) ou título (`IssueSearchSerializer`). |
| `GET` | `/workspaces/{slug}/work-items/{project_identifier}-{issue_identifier}/` | `expand`, `fields` (ex.: `/work-items/ENG-42/`) | `200` Detalhe direto pela chave amigável! |
| `GET` | `/workspaces/{slug}/projects/{project_id}/work-items/` | `cursor`, `per_page`, `order_by`, `expand`, `fields`, `state`, `priority`, `assignees`, `labels`, `created_by`, `start_date`, `target_date`, `pql`, `external_source`, `external_id` | `200` Lista paginada de work items (`IssueSerializer` / `IssueExpandSerializer`). |
| `POST` | `/workspaces/{slug}/projects/{project_id}/work-items/` | **Obrigatório:** `name`. **Opcionais:** `description_html`, `state`, `priority` (`urgent`\|`high`\|`medium`\|`low`\|`none`), `assignees` (`[uuid]`), `labels` (`[uuid]`), `parent` (`uuid`), `estimate_point` (`uuid`), `type_id` (`uuid`), `start_date`, `target_date`, `sort_order`, `is_draft`, `external_source`, `external_id`. | `201` Cria work item, gera `sequence_id`, grava `IssueActivity(verb="created")` e dispara webhooks. |
| `GET` | `/workspaces/{slug}/projects/{project_id}/work-items/{pk}/` | `expand`, `fields` | `200` Detalhe do work item. |
| `PATCH` | `/workspaces/{slug}/projects/{project_id}/work-items/{pk}/` | Subconjunto dos campos de escrita | `200` Atualiza campos, sincroniza `completed_at`, grava `IssueActivity` por campo alterado. |
| `DELETE` | `/workspaces/{slug}/projects/{project_id}/work-items/{pk}/` | — | `204` Soft-delete do work item. |
| `GET, POST` | `/workspaces/{slug}/projects/{project_id}/work-items/{issue_id}/links/` | POST: `{"url": "https://...", "title": "..."}` | `200` / `201` Links externos anexados ao item. |
| `GET, PATCH, DELETE` | `/workspaces/{slug}/projects/{project_id}/work-items/{issue_id}/links/{pk}/` | `title`, `url` | `200` / `204`. |
| `GET, POST` | `/workspaces/{slug}/projects/{project_id}/work-items/{issue_id}/comments/` | POST: `{"comment_html": "<p>...</p>", "access": "INTERNAL"}` | `200` / `201` Comentários do work item. |
| `GET, PATCH, DELETE` | `/workspaces/{slug}/projects/{project_id}/work-items/{issue_id}/comments/{pk}/` | `comment_html`, `access` | `200` / `204` (PATCH define `edited_at = now`). |
| `GET` | `/workspaces/{slug}/projects/{project_id}/work-items/{issue_id}/activities/` | `cursor`, `per_page` | `200` Histórico paginado (`IssueActivitySerializer`). |
| `GET` | `/workspaces/{slug}/projects/{project_id}/work-items/{issue_id}/activities/{pk}/` | — | `200` Detalhe de 1 evento de atividade. |
| `GET, POST` | `/workspaces/{slug}/projects/{project_id}/work-items/{issue_id}/attachments/` *(e `/issue-attachments/`)* | POST (`multipart/form-data` ou metadados de upload: `name`, `size`, `type`) | `200` / `201` Lista ou cria anexo. |
| `GET, PATCH, DELETE` | `/workspaces/{slug}/projects/{project_id}/work-items/{issue_id}/attachments/{pk}/` | — | `200` (URL de download / metadados) / `204`. |
| `GET, POST` | `/workspaces/{slug}/projects/{project_id}/work-items/{issue_id}/relations/` | POST: `{"related_issue": uuid, "relation_type": "blocked_by"}` ou `issues: [uuid]` | `200` (agrupado por tipo + inversos) / `201`. |

---

### 2.5 Cycles, Modules, Intake e Assets (`cycle.py`, `module.py`, `intake.py`, `asset.py`)

| Método | Path (`/api/v1/...`) | Query / Body | Status / Resposta |
|---|---|---|---|
| `GET, POST` | `/workspaces/{slug}/projects/{project_id}/cycles/` | `?cycle_view=all\|current\|upcoming\|completed\|draft`; POST: `name`, `owned_by`, `description`, `start_date`, `end_date`, `timezone` | `200` / `201` (`CycleSerializer` com contadores `total_issues`, `completed_issues`, etc.). |
| `GET` | `/workspaces/{slug}/projects/{project_id}/cycles-lite/` | `cursor`, `per_page` | `200` Lista leve de cycles. |
| `GET, PATCH, DELETE` | `/workspaces/{slug}/projects/{project_id}/cycles/{pk}/` | Campos parciais de `Cycle` | `200` / `204`. |
| `GET, POST` | `/workspaces/{slug}/projects/{project_id}/cycles/{cycle_id}/cycle-issues/` | POST: `{"issues": [uuid, ...]}` | `200` (work items do ciclo) / `201` (adiciona itens ao ciclo). |
| `GET, DELETE` | `/workspaces/{slug}/projects/{project_id}/cycles/{cycle_id}/cycle-issues/{issue_id}/` | — | `200` / `204` Remove work item do ciclo. |
| `POST` | `/workspaces/{slug}/projects/{project_id}/cycles/{cycle_id}/transfer-issues/` | `{"new_cycle_id": uuid}` | `200` Transfere todos os work items não concluídos para `new_cycle_id` e congela `progress_snapshot`. |
| `POST` | `/workspaces/{slug}/projects/{project_id}/cycles/{cycle_id}/archive/` | — | `200` Arquiva ciclo encerrado. |
| `GET` | `/workspaces/{slug}/projects/{project_id}/archived-cycles/` | `cursor`, `per_page` | `200` Lista ciclos arquivados. |
| `DELETE` | `/workspaces/{slug}/projects/{project_id}/archived-cycles/{cycle_id}/unarchive/` | — | `204` Desarquiva ciclo. |
| `GET, POST` | `/workspaces/{slug}/projects/{project_id}/modules/` | POST: `name`, `description`, `start_date`, `target_date`, `status`, `lead`, `members` | `200` / `201` Módulos do projeto. |
| `GET` | `/workspaces/{slug}/projects/{project_id}/modules-lite/` | `cursor`, `per_page` | `200` Lista leve de módulos. |
| `GET, PATCH, DELETE` | `/workspaces/{slug}/projects/{project_id}/modules/{pk}/` | Campos parciais de `Module` | `200` / `204`. |
| `GET, POST` | `/workspaces/{slug}/projects/{project_id}/modules/{module_id}/module-issues/` | POST: `{"issues": [uuid, ...]}` | `200` / `201` Vincula work items ao módulo. |
| `DELETE` | `/workspaces/{slug}/projects/{project_id}/modules/{module_id}/module-issues/{issue_id}/` | — | `204` Desvincula work item do módulo. |
| `POST` / `GET` / `DELETE` | `.../modules/{pk}/archive/`, `.../archived-modules/`, `.../archived-modules/{pk}/unarchive/` | — | Arquivamento/desarquivamento de módulos. |
| `GET, POST` | `/workspaces/{slug}/projects/{project_id}/intake-issues/` | POST: `{"issue": {"name": "...", "description_html": "...", "priority": "medium"}}` | `200` / `201` Lista ou submete item na fila Intake. |
| `GET, PATCH, DELETE` | `/workspaces/{slug}/projects/{project_id}/intake-issues/{issue_id}/` | PATCH: `status` (`-2,-1,0,1,2`), `snoozed_till`, `duplicate_to`, `issue` | `200` / `204` Triagem (Aceitar move para estado padrão do projeto!). |
| `POST` / `GET, PATCH, DELETE` | `/workspaces/{slug}/assets/` e `/workspaces/{slug}/assets/{asset_id}/` | Upload e download de assets genéricos | `200` / `201` / `204` (No local: grava direto em disco sem S3 presigned URLs, mantendo resposta compatível). |

---

## 3. Resumo da API Interna de Aplicação (`/api/...` — `apps/api/plane/app/urls/*`)

Enquanto `/api/v1/` atende integrações externas e o SDK/MCP, o frontend React (`apps/web`) consome `/api/...` (234 rotas mapeadas). Abaixo estão os grupos adicionais que **não** existem em `/api/v1/` ou oferecem payloads otimizados para as telas:

| Domínio / Tela | Método + Path Principal (`/api/...`) | Propósito na UI |
|---|---|---|
| **Bootstrap / Usuário** | `GET/PATCH /users/me/`, `GET /users/me/settings/`, `GET/PATCH /users/me/profile/`, `GET /users/me/workspaces/` | Carrega tema, idioma, fuso horário, dia inicial da semana e workspace ativo. |
| **Dashboard / Your Work** | `GET /users/me/workspaces/{slug}/dashboard/`<br>`GET /users/me/workspaces/{slug}/activity-graph/`<br>`GET /users/me/workspaces/{slug}/issues-completed-graph/`<br>`GET /workspaces/{slug}/user-stats/{user_id}/`<br>`GET /workspaces/{slug}/user-issues/{user_id}/`<br>`GET /workspaces/{slug}/user-activity/{user_id}/` | Alimenta a Home (widgets, saudação, quick links, visitas recentes) e a tela *Your Work* (heatmap anual de contribuições, gráfico de concluídos por semana e lista pessoal). |
| **Sidebar, Favoritos e Recentes** | `GET/POST/PATCH/DELETE /workspaces/{slug}/user-favorites/`<br>`GET /workspaces/{slug}/recent-visits/`<br>`GET/PATCH /workspaces/{slug}/home-preferences/`<br>`GET/POST/DELETE /workspaces/{slug}/quick-links/` | Pastas e itens favoritados na sidebar (com reordenação `sequence`), itens visitados recentemente e customização da Home. |
| **Work Items (UI v2 + Operações em Lote)** | `GET /workspaces/{slug}/projects/{project_id}/v2/issues/`<br>`GET /workspaces/{slug}/projects/{project_id}/issues-detail/`<br>`POST .../bulk-delete-issues/`, `POST .../bulk-archive-issues/`, `POST .../issue-dates/`<br>`GET/POST .../issues/{issue_id}/sub-issues/`<br>`GET/POST/DELETE .../issues/{issue_id}/reactions/`<br>`POST .../issues/{issue_id}/remove-relation/`<br>`GET/POST .../issues/{pk}/archive/` e `GET .../archived-issues/`<br>`GET/PATCH .../projects/{project_id}/user-properties/` | Paginação agrupada (`GroupedOffsetPaginator` para colunas do Kanban e grupos da Lista), atualização de datas em lote no Gantt, sub-issues com resumo de distribuição de estados, reações emoji e persistência de filtros/layout por projeto. |
| **Views Salvas** | `GET/POST/PATCH/DELETE /workspaces/{slug}/projects/{project_id}/views/`<br>`GET/POST/PATCH/DELETE /workspaces/{slug}/views/`<br>`GET /workspaces/{slug}/issues/` | Views salvas por projeto e Global Views de workspace (`All Issues`, `Assigned`, `Created`, `Subscribed` + customizadas). |
| **Pages (Wiki)** | `GET /workspaces/{slug}/projects/{project_id}/pages-summary/`<br>`GET/POST/PATCH/DELETE /workspaces/{slug}/projects/{project_id}/pages/{page_id}/`<br>`POST .../pages/{page_id}/lock/`, `.../archive/`, `.../access/`, `.../duplicate/`<br>`GET .../pages/{page_id}/versions/` | Contadores por aba (Públicas/Privadas/Arquivadas), árvore de páginas/subpáginas, bloqueio de edição, duplicação e histórico de versões. |
| **Cycles Burndown & Progresso** | `GET .../cycles/{cycle_id}/progress/`<br>`GET .../cycles/{cycle_id}/analytics/`<br>`POST .../cycles/date-check/` | Dados diários de escopo vs. concluídos (gráfico de burndown/burnup) e validação de sobreposição de datas entre cycles. |
| **Busca Global (`Ctrl+K`)** | `GET /workspaces/{slug}/search/?search=...`<br>`GET /workspaces/{slug}/entity-search/`<br>`GET /workspaces/{slug}/projects/{project_id}/search-issues/` | Busca unificada para a Command Palette (`Power-K`) e vinculadores de relações/pais/menções. |
| **Analytics** | `GET /workspaces/{slug}/analytics/`<br>`GET /workspaces/{slug}/default-analytics/`<br>`GET /workspaces/{slug}/advance-analytics-stats/` e `...-charts/` | KPIs de total/iniciados/concluídos/backlog/atrasados e séries para gráficos de barras/pizza/linhas. |
| **Drafts** | `GET/POST/PATCH/DELETE /workspaces/{slug}/draft-issues/`<br>`POST /workspaces/{slug}/draft-to-issue/{draft_id}/` | Rascunhos salvos quando o usuário fecha o modal de criação ou cria um rascunho explícito, e promoção para work item real. |
| **Tokens e Webhooks** | `GET/POST/DELETE /users/api-tokens/{pk}/`<br>`GET/POST/PATCH/DELETE /workspaces/{slug}/webhooks/{pk}/`<br>`POST .../webhooks/{pk}/regenerate/` e `GET .../webhook-logs/{webhook_id}/` | Gestão de API Keys e Webhooks locais com logs de entrega. |
| **Exportação** | `POST/GET /workspaces/{slug}/export-issues/` | Exportação de work items filtrados em `CSV`, `JSON` ou `XLSX`. |

> **Recomendação Arquitetural (Unificação inteligente na versão local):** Na nossa versão em Rust/Go, o mesmo módulo de domínio alimentará `/api/v1/...` (contrato estrito do Plane SDK / MCP) e `/api/...` (rotas consumidas pela nossa UI), evitando duplicação de regras de validação, geração de `sequence_id`, logs de `IssueActivity` e disparo de `Webhooks`.

---

## 4. Webhooks (`bgtasks/webhook_task.py`)

Quando `Webhook.is_active == True` e o flag booleano do domínio correspondente (`project`, `issue`, `module`, `cycle`, `issue_comment`) está habilitado:

- **Método:** `POST <webhook.url>` (timeout `30s`, lê no máximo `10 KiB` da resposta para gravar em `webhook_logs`).
- **Headers enviados:**
  - `Content-Type: application/json`
  - `User-Agent: Autopilot`
  - `X-Plane-Delivery: <uuid4>`
  - `X-Plane-Event: <event>` (`project` | `issue` | `cycle` | `module` | `cycle_issue` | `module_issue` | `issue_comment` | `intake_issue`)
  - `X-Plane-Signature: <hex_hmac_sha256>` — calculado como `HMAC-SHA256(secret_key, raw_json_bytes)`.
- **Corpo JSON do Payload:**
```json
{
  "event": "issue",
  "action": "created",
  "webhook_id": "2c9a...",
  "workspace_id": "8b10...",
  "data": { ...objeto serializado (ex.: IssueExpandSerializer com labels e assignees)... },
  "activity": {
    "field": "state",
    "new_value": "Done",
    "old_value": "In Progress",
    "actor": { "id": "...", "display_name": "..." },
    "old_identifier": "...",
    "new_identifier": "..."
  }
}
```
*(Valores de `action`: `"created"`, `"updated"`, `"deleted"`.)*

---

## 5. Exportadores (`bgtasks/export_task.py`)

Formatos suportados para exportação de Work Items (por um ou múltiplos projetos):
1. **CSV (`.csv`)**
2. **JSON (`.json`)**
3. **Excel (`.xlsx`)**

Colunas exportadas por linha: `ID` (`PROJ-123`), `Project`, `Name`, `Description` (texto limpo), `State`, `State Group`, `Priority`, `Assignees`, `Labels`, `Start Date`, `Target Date`, `Estimate`, `Cycle Name`, `Modules`, `Subscribers`, `Parent`, `Created At`, `Updated At`, `Completed At`, `Archived At`, `Link Count`, `Attachment Count`, `Sub-Issues Count`.

> **Melhoria Local Windows:** Em vez de enfileirar no Celery + S3 + enviar link por e-mail como no Plane Cloud, no app desktop Windows abrimos o diálogo nativo **"Salvar Como..."** (ou retornamos stream imediato no download HTTP em `< 50ms`)!
