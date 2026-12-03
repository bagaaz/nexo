# 01 — Modelo de Dados do Plane e Schema SQLite Local

> **Fonte analisada (Observado):** `apps/api/plane/db/models/*` e `apps/api/plane/db/mixins.py` no commit `723bb178f97b87e80a23df9eed134eb1388d7465` (`makeplane/plane`, licença `AGPL-3.0-only`).
> **Objetivo:** Documentar todas as entidades, campos, enums literais, restrições de integridade e semântica de persistência do Plane Community Edition (CE), seguido de um **DDL SQLite (WAL + FTS5)** limpo (*clean-room*) projetado especificamente para a nossa versão mono-usuário local no Windows.

---

## 1. Hierarquia de Classes Base e Mixins (`mixins.py`, `base.py`, `workspace.py`, `project.py`)

Todas as tabelas de domínio herdam de uma cadeia de modelos abstratos do Django:

| Classe Abstrata | Arquivo | Campos / Comportamento (Observado) |
|---|---|---|
| `TimeAuditModel` | `db/mixins.py` | `created_at` (`DateTime`, auto\_now\_add), `updated_at` (`DateTime`, auto\_now). |
| `UserAuditModel` | `db/mixins.py` | `created_by_id` (`UUID`, FK `users`, null), `updated_by_id` (`UUID`, FK `users`, null). |
| `SoftDeleteModel` | `db/mixins.py` | `deleted_at` (`DateTime`, null). O `SoftDeletionManager` padrão aplica `.filter(deleted_at__isnull=True)` em todas as queries e propaga soft-delete assíncrono via `soft_delete_related_objects`. |
| `AuditModel` | `db/mixins.py` | Combina `TimeAuditModel` + `UserAuditModel` + `SoftDeleteModel`. |
| `BaseModel` | `db/models/base.py` | Herda `AuditModel`; define `id` (`UUID v4` PK) e popula `created_by` / `updated_by` automaticamente. |
| `WorkspaceBaseModel` | `db/models/workspace.py` | Herda `BaseModel`; adiciona `workspace_id` (`UUID` FK `workspaces`, NOT NULL) e `project_id` (`UUID` FK `projects`, NULL). |
| `ProjectBaseModel` | `db/models/project.py` | Herda `BaseModel`; adiciona `workspace_id` (`UUID` FK `workspaces`, NOT NULL) e `project_id` (`UUID` FK `projects`, NOT NULL). |
| `ChangeTrackerMixin` | `db/mixins.py` | Rastreia valores originais em memória (`TRACKED_FIELDS`) antes de `save()` para disparar sincronizações (ex.: `completed_at` em `Issue`, espelhamento em `Description`). |

> **Padrão de Unicidade com Soft-Delete (Observado):** Quase todas as `UniqueConstraint` do Plane usam índice parcial `condition=Q(deleted_at__isnull=True)` (compatível nativamente com SQLite via `CREATE UNIQUE INDEX ... WHERE deleted_at IS NULL`).

---

## 2. Diagrama Entidade-Relacionamento Principal

```mermaid
erDiagram
    WORKSPACE ||--o{ PROJECT : "possui"
    WORKSPACE ||--o{ PAGE : "possui (global/projeto)"
    WORKSPACE ||--o{ STICKY : "possui"
    WORKSPACE ||--o{ ISSUE_VIEW : "possui"
    WORKSPACE ||--o{ DRAFT_ISSUE : "possui"
    WORKSPACE ||--o{ USER_FAVORITE : "possui"
    WORKSPACE ||--o{ WEBHOOK : "possui"
    WORKSPACE ||--o{ API_TOKEN : "possui"

    PROJECT ||--o{ STATE : "define estados"
    PROJECT ||--o{ LABEL : "define labels"
    PROJECT ||--o{ ESTIMATE : "usa estimativa"
    ESTIMATE ||--o{ ESTIMATE_POINT : "pontos"
    PROJECT ||--o{ ISSUE : "contém work items"
    PROJECT ||--o{ ISSUE_SEQUENCE : "numera (PROJ-N)"
    PROJECT ||--o{ CYCLE : "iterações"
    PROJECT ||--o{ MODULE : "módulos"
    PROJECT ||--o{ INTAKE : "fila triagem"
    PROJECT ||--o{ PROJECT_PAGE : "vincula páginas"

    STATE ||--o{ ISSUE : "estado atual"
    ISSUE ||--o{ ISSUE : "parent / sub-issues"
    ISSUE ||--o{ ISSUE_RELATION : "bloqueios e relações"
    ISSUE ||--o{ ISSUE_LABEL : "N:N labels"
    ISSUE ||--o{ CYCLE_ISSUE : "1 ciclo ativo / N histórico"
    ISSUE ||--o{ MODULE_ISSUE : "N:N módulos"
    ISSUE ||--o{ ISSUE_COMMENT : "comentários"
    ISSUE ||--o{ ISSUE_ACTIVITY : "histórico/auditoria"
    ISSUE ||--o{ ISSUE_LINK : "links externos"
    ISSUE ||--o{ FILE_ASSET : "anexos"
    ISSUE ||--o{ ISSUE_REACTION : "reações emoji"
    ISSUE ||--o{ INTAKE_ISSUE : "entrada de triagem"
```

---

## 3. Catálogo Detalhado de Entidades (Observado no Backend)

### 3.1 Usuário, Perfil, Sessão e Tokens (`user.py`, `api.py`, `session.py`, `device.py`)

#### `User` (`users` — `db/models/user.py`)
- **Identificação:** `id` (`UUID` PK), `username` (`VARCHAR(128)` UNIQUE), `email` (`VARCHAR(255)` UNIQUE NULL), `display_name` (`VARCHAR(255)` default `""`), `first_name`, `last_name`, `mobile_number`.
- **Mídia:** `avatar` (`TEXT`), `avatar_asset_id` (`FK FileAsset`), `cover_image` (`URL`), `cover_image_asset_id` (`FK FileAsset`).
- **Preferências/Flags:** `user_timezone` (`VARCHAR(255)` default `"UTC"`), `is_bot` (`BOOL` default `False`), `bot_type` (`"WORKSPACE_SEED"`), `is_active`, `is_superuser`, `is_staff`, `is_managed`, `last_active`.

#### `Profile` (`profiles` — `db/models/user.py`)
Relação `1:1` com `User`:
- `theme` (`JSON` default `{}` — armazena tema/cores customizadas).
- `is_app_rail_docked` (`BOOL` default `True`), `is_smooth_cursor_enabled` (`BOOL` default `False`).
- `language` (`VARCHAR(255)` default `"en"` — 22 locales suportados no frontend, incluindo `pt-BR`).
- `start_of_the_week` (`SMALLINT` default `0`: `0=Sunday .. 6=Saturday`).
- `last_workspace_id` (`UUID` NULL), `background_color` (`VARCHAR(255)`).
- Campos de onboarding/cloud: `is_onboarded`, `onboarding_step`, `is_tour_completed`, `billing_address*`, `company_name`, `role`, `use_case`.

#### `APIToken` (`api_tokens` — `db/models/api.py`)
- `token` (`VARCHAR(255)` UNIQUE INDEX — enviado no header `X-Api-Key`), `label` (`VARCHAR(255)`), `description` (`TEXT`).
- `user_id` (`FK User`), `user_type` (`0=Human`, `1=Bot`), `workspace_id` (`FK Workspace` NULL).
- `is_active` (`BOOL` default `True`), `last_used` (`DateTime` NULL), `expired_at` (`DateTime` NULL).
- Acompanhado de `APIActivityLog` (`api_activity_logs`) que audita `token_identifier`, `path`, `method`, `query_params`, `response_code` etc.

*(Entidades exclusivamente multi-usuário/cloud em `user.py`, `session.py`, `device.py`, `social_connection.py`: `Account`, `SocialLoginConnection`, `Session`, `Device`, `DeviceSession`.)*

---

### 3.2 Workspace e Preferências de Navegação (`workspace.py`, `favorite.py`, `recent_visit.py`)

#### `Workspace` (`workspaces` — `db/models/workspace.py`)
- `name` (`VARCHAR(80)`), `slug` (`Slug(48)` UNIQUE INDEX — usado em todas as rotas `/[workspaceSlug]/...` e `/api/v1/workspaces/{slug}/...`).
- `owner_id` (`FK User`), `timezone` (`VARCHAR(255)` default `"UTC"`), `logo` (`TEXT`), `logo_asset_id` (`FK FileAsset`), `background_color`, `organization_size`.

#### Tabelas Auxiliares de Workspace
- `WorkspaceMember` (`workspace_members`): `workspace_id`, `member_id`, `role` (`20=ADMIN`, `15=MEMBER`, `5=GUEST`), `view_props` (`JSON`), `default_props` (`JSON`), `issue_props` (`JSON`), `is_active`.
- `WorkspaceUserProperties` (`workspace_user_properties`): `filters`, `display_filters`, `display_properties`, `rich_filters`, `navigation_project_limit` (default `10`), `navigation_control_preference` (`ACCORDION` / `TABBED`).
- `WorkspaceHomePreference` (`workspace_home_preferences`): widgets da Home (`key`, `is_enabled`, `config`, `sort_order`).
- `WorkspaceUserPreference` (`workspace_user_preferences`): itens fixados na sidebar (`key`, `is_pinned`, `sort_order`).
- `WorkspaceUserLink` (`workspace_user_links`): quick links da Home (`title`, `url`, `metadata`).
- `WorkspaceTheme` (`workspace_themes`): temas customizados (`name`, `colors` JSON).
- `UserFavorite` (`user_favorites` — `favorite.py`): favoritos na sidebar, com suporte a pastas (`entity_type`, `entity_identifier` UUID, `name`, `is_folder` BOOL, `sequence` FLOAT default `65535`, `parent_id` auto-FK).
- `UserRecentVisit` (`user_recent_visits` — `recent_visit.py`): `entity_name` (`VIEW`, `PAGE`, `ISSUE`, `CYCLE`, `MODULE`, `PROJECT`), `entity_identifier` (`UUID`), `visited_at`.

---

### 3.3 Projeto e Configurações de Projeto (`project.py`, `state.py`, `label.py`, `estimate.py`, `issue_type.py`)

#### `Project` (`projects` — `db/models/project.py`)
- **Identificação:** `name` (`VARCHAR(255)`, único por workspace quando `deleted_at IS NULL`), `identifier` (`VARCHAR(12)`, indexado, único por workspace e espelhado em `ProjectIdentifier`; proíbe caracteres `&+,:;$^}{*=?@#|'<>.()%!-`), `description` (`TEXT`), `description_text` (`JSON`), `description_html` (`JSON`).
- **Aparência:** `logo_props` (`JSON` default `{}` — guarda `in_use: "emoji" | "icon"`, valor do ícone/cor), `emoji`, `icon_prop`, `cover_image`, `cover_image_asset_id`.
- **Visibilidade e Defaults:** `network` (`0=Secret`, `2=Public`, default `2`), `project_lead_id` (`FK User` NULL), `default_assignee_id` (`FK User` NULL), `default_state_id` (`FK State` NULL), `estimate_id` (`FK Estimate` NULL), `timezone` (`VARCHAR(255)` default `"UTC"`).
- **Feature Toggles (habilitam abas na sidebar do projeto):**
  - `cycle_view` (`BOOL` default `False`)
  - `module_view` (`BOOL` default `False`)
  - `issue_views_view` (`BOOL` default `False`)
  - `page_view` (`BOOL` default `True`)
  - `intake_view` (`BOOL` default `False`)
  - `is_time_tracking_enabled` (`BOOL` default `False`)
  - `is_issue_type_enabled` (`BOOL` default `False`)
- **Automações e Ciclo de Vida:** `archive_in` (`INT` `0..12` meses, default `0`), `close_in` (`INT` `0..12` meses, default `0`), `archived_at` (`DateTime` NULL).
- **Preferências de Visualização por Projeto:** `ProjectUserProperty` (`project_user_properties`) armazena `filters`, `display_filters`, `display_properties`, `rich_filters`, `preferences` e `sort_order` do projeto na sidebar.

#### `State` (`states` — `db/models/state.py`)
- `name` (`VARCHAR(255)`, único por `(project_id, name)` ativo), `slug` (`Slug(100)`), `description` (`TEXT`), `color` (`VARCHAR(255)` HEX ex.: `"#3f76ff"`).
- `group` (`VARCHAR(20)` enum `StateGroup`, default `"backlog"`):
  - `"backlog"` | `"unstarted"` | `"started"` | `"completed"` | `"cancelled"` | `"triage"`
- `sequence` (`FLOAT` default `65535` — ordem das colunas no Kanban/List), `default` (`BOOL` default `False`), `is_triage` (`BOOL` default `False`).
- O manager padrão `StateManager` oculta estados onde `is_triage=True` (usados apenas pelo `Intake`).

#### `Label` (`labels` — `db/models/label.py`)
- `name` (`VARCHAR(255)` — único por projeto ou por workspace quando `project_id IS NULL`), `color` (`VARCHAR(255)` HEX), `description` (`TEXT`).
- `parent_id` (`FK self` NULL — permite agrupamento hierárquico de labels de 2 níveis), `sort_order` (`FLOAT` default `65535`).

#### `Estimate` e `EstimatePoint` (`estimates`, `estimate_points` — `db/models/estimate.py`)
- `Estimate`: `name` (`VARCHAR(255)`), `description` (`TEXT`), `type` (`"categories"` | `"points"`, default `"categories"`), `last_used` (`BOOL`).
- `EstimatePoint`: `estimate_id` (`FK Estimate`), `key` (`INT >= 0`, ex. `0..7` ou `1..6`), `value` (`VARCHAR(255)`, ex. `"1"`, `"2"`, `"XS"`, `"Easy"`), `description` (`TEXT`).

#### `IssueType` e `ProjectIssueType` (`issue_types`, `project_issue_types` — `db/models/issue_type.py`)
- `IssueType`: `workspace_id`, `name`, `description`, `logo_props` (`JSON`), `is_epic` (`BOOL`), `is_default` (`BOOL`), `is_active` (`BOOL`), `level` (`FLOAT`).
- `ProjectIssueType`: habilita tipos por projeto (`project_id`, `issue_type_id`, `level`, `is_default`).

---

### 3.4 Work Items / Issues e Sub-recursos (`issue.py`, `draft.py`, `intake.py`)

#### `Issue` (`issues` — `db/models/issue.py`)
| Campo | Tipo no Django | Default / Null | Regras Observadas |
|---|---|---|---|
| `id` | `UUIDField` | `uuid4` PK | Identificador universal |
| `workspace_id`, `project_id` | `UUIDField` FK | NOT NULL | Escopo obrigatório |
| `sequence_id` | `IntegerField` | `1` | Sequencial monotônico por projeto (`PROJ-1`, `PROJ-2`). Calculado sob lock transacional + gravado em `IssueSequence` (nunca reutilizado se deletado). |
| `name` | `CharField(255)` | NOT NULL | Título do work item |
| `description_html` | `TextField` | `"<p></p>"` | Fonte canônica renderizável (TipTap HTML) |
| `description_json` | `JSONField` | `{}` | Árvore ProseMirror/TipTap JSON |
| `description_stripped` | `TextField` | `NULL` | Texto puro extraído via `strip_tags(description_html)` na gravação (usado em busca) |
| `description_binary` | `BinaryField` | `NULL` | Snapshot binário Yjs CRDT (edição colaborativa) |
| `state_id` | `UUIDField` FK | NULL | Se omitido no `save()`, assume o `State(default=True, is_triage=False)` do projeto |
| `priority` | `CharField(30)` | `"none"` | Enum literal: `"urgent"`, `"high"`, `"medium"`, `"low"`, `"none"` |
| `parent_id` | `UUIDField` FK `self` | NULL | Hierarquia pai/sub-issue (`on_delete=CASCADE`) |
| `estimate_point_id` | `UUIDField` FK | NULL | Referência a `EstimatePoint` (`point` legado `0..12` ainda existe no modelo) |
| `type_id` | `UUIDField` FK | NULL | Referência a `IssueType` |
| `start_date` | `DateField` | NULL | Data inicial (`YYYY-MM-DD`) |
| `target_date` | `DateField` | NULL | Data alvo / *due date* (`YYYY-MM-DD`) |
| `sort_order` | `FloatField` | `65535.0` | Ao criar, recebe `max(sort_order no mesmo state) + 10000`; permite inserção fracionária no drag-and-drop `(prev + next) / 2` |
| `completed_at` | `DateTimeField` | NULL | Preenchido automaticamente quando `state.group == "completed"`, limpo caso contrário |
| `archived_at` | `DateField` | NULL | Apenas itens em grupos `completed` ou `cancelled` podem ser arquivados |
| `is_draft` | `BooleanField` | `False` | Excluído do `IssueManager` padrão (`issue_objects`) |
| `external_source`, `external_id` | `CharField(255)` | NULL | Idempotência para integrações/MCP |

> **Filtro implícito de `Issue.issue_objects` (Observado em `issue.py:92-101`):** exclui registros com `deleted_at != NULL`, `state.group == "triage"`, `archived_at != NULL`, `project.archived_at != NULL` e `is_draft == True`.

#### Tabelas Satélites de `Issue` (`issue.py`)
- **`IssueSequence` (`issue_sequences`):** `project_id`, `issue_id` (`SET_NULL`), `sequence` (`BIGINT` indexado), `deleted` (`BOOL`). Garante que apagar `PROJ-5` faz o próximo item continuar sendo `PROJ-6`.
- **`IssueAssignee` (`issue_assignees`):** `issue_id`, `assignee_id` (parcialmente único com `deleted_at IS NULL`).
- **`IssueLabel` (`issue_labels`):** `issue_id`, `label_id`.
- **`IssueRelation` (`issue_relations`):** `issue_id`, `related_issue_id`, `relation_type` (default `"blocked_by"`).
  - Valores armazenados (`IssueRelationChoices`): `"duplicate"`, `"relates_to"`, `"blocked_by"`, `"start_before"`, `"finish_before"`, `"implemented_by"`.
  - Pares inversos derivados na leitura (`_RELATION_PAIRS`):
    - `blocked_by` ↔ `blocking`
    - `relates_to` ↔ `relates_to` (simétrico)
    - `duplicate` ↔ `duplicate` (simétrico)
    - `start_before` ↔ `start_after`
    - `finish_before` ↔ `finish_after`
    - `implemented_by` ↔ `implements`
  - *(Nota: `IssueBlocker` ainda existe como tabela legada `issue_blockers`, mas o sistema atual usa `IssueRelation`.)*
- **`IssueLink` (`issue_links`):** `issue_id`, `title` (`VARCHAR(255)` NULL), `url` (`TEXT`), `metadata` (`JSON` — OpenGraph/título coletado em background).
- **`FileAsset` (`file_assets` — `asset.py`) e `IssueAttachment` (`issue_attachments`):** Armazenamento unificado v2 em `FileAsset` com `attributes` (`JSON`: `name`, `type`, `size`), `asset` (caminho relativo no storage), `size` (`FLOAT`), `entity_type` (ex.: `ISSUE_ATTACHMENT`, `ISSUE_DESCRIPTION`, `COMMENT_DESCRIPTION`, `PAGE_DESCRIPTION`, `PROJECT_COVER`, `USER_AVATAR`, `WORKSPACE_LOGO`), `entity_identifier`, `is_uploaded`, `project_id`, `issue_id`, `comment_id`, `page_id`.
- **`IssueComment` (`issue_comments`):** `issue_id`, `actor_id`, `comment_html` (`"<p></p>"`), `comment_json` (`{}`), `comment_stripped` (`""`), `access` (`"INTERNAL"` | `"EXTERNAL"`), `edited_at` (`DateTime` NULL), `parent_id` (`FK self` NULL), `description_id` (`1:1 Description`).
- **`IssueActivity` (`issue_activities`):** Log imutável de auditoria do work item:
  - `issue_id` (`DO_NOTHING`), `actor_id`, `verb` (ex.: `"created"`, `"updated"`, `"deleted"`), `field` (ex.: `"state"`, `"priority"`, `"labels"`, `"assignees"`, `"target_date"`, `"start_date"`, `"name"`, `"description"`, `"parent"`, `"estimate"`, `"cycles"`, `"modules"`, `"link"`, `"attachment"`, `"comment"`, `"archived_at"`), `old_value`, `new_value`, `old_identifier` (`UUID`), `new_identifier` (`UUID`), `comment` (frase legível ex.: `"updated the priority to"`), `issue_comment_id`, `epoch` (`FLOAT` — agrupa mudanças da mesma requisição).
- **`IssueReaction` (`issue_reactions`) e `CommentReaction` (`comment_reactions`):** `issue_id` / `comment_id`, `actor_id`, `reaction` (`TEXT` — código/emoji).
- **`IssueSubscriber` (`issue_subscribers`), `IssueMention` (`issue_mentions`), `IssueVote` (`issue_votes`):** inscrição de notificações, menções `@usuario` na descrição e votos `-1 / +1`.
- **`IssueVersion` (`issue_versions`) e `IssueDescriptionVersion` (`issue_description_versions`):** histórico de snapshots de propriedades e de descrições salvas.

#### `DraftIssue` (`draft_issues` — `db/models/draft.py`)
Rascunhos globais do workspace antes de virarem `Issue` definitiva (possui `DraftIssueAssignee`, `DraftIssueLabel`, `DraftIssueModule`, `DraftIssueCycle`). Conversão via endpoint `draft-to-issue`.

#### `Intake` e `IntakeIssue` (`intakes`, `intake_issues` — `db/models/intake.py`)
- `Intake`: fila de triagem do projeto (`name`, `description`, `is_default`, `view_props`, `logo_props`).
- `IntakeIssue`: associa um `Issue` (criado no estado `group="triage"`) à fila de triagem:
  - `status` (`INT` default `-2`): `-2 = Pending`, `-1 = Rejected`, `0 = Snoozed`, `1 = Accepted`, `2 = Duplicate`.
  - `snoozed_till` (`DateTime` NULL), `duplicate_to_id` (`FK Issue` NULL), `source` (`"IN_APP"` ou externo), `source_email`.

---

### 3.5 Cycles, Modules, Views, Pages, Stickies, Notificações, Analytics e Webhooks

#### `Cycle` e `CycleIssue` (`cycles`, `cycle_issues` — `db/models/cycle.py`)
- `Cycle`: `name`, `description`, `start_date` (`DateTime` NULL), `end_date` (`DateTime` NULL), `owned_by_id` (`FK User`), `view_props` (`JSON`), `sort_order` (`65535`), `progress_snapshot` (`JSON` — congelado quando o ciclo encerra, alimentando o gráfico de burndown), `archived_at` (`DateTime` NULL), `logo_props` (`JSON`), `timezone` (`"UTC"`), `version` (`INT` default `1`).
- Status derivado por datas: *Current/Active* (`start_date <= now <= end_date`), *Upcoming* (`start_date > now`), *Completed* (`end_date < now`), *Draft* (sem datas).
- `CycleIssue`: vínculo `(cycle_id, issue_id)`. Na CE (sem `parallel_cycles`), um work item pertence a no máximo 1 ciclo ativo por vez.
- `CycleUserProperties`: filtros/layout próprios do usuário dentro da tela do ciclo.

#### `Module`, `ModuleIssue`, `ModuleLink` (`modules`, `module_issues`, `module_links` — `db/models/module.py`)
- `Module`: `name`, `description`, `start_date` (`Date` NULL), `target_date` (`Date` NULL), `status` (`"backlog"` | `"planned"` | `"in-progress"` | `"paused"` | `"completed"` | `"cancelled"`, default `"planned"`), `lead_id` (`FK User` NULL), `view_props` (`JSON`), `sort_order` (`65535`), `archived_at` (`DateTime` NULL), `logo_props` (`JSON`).
- Relação `N:N` com `Issue` via `ModuleIssue` (um work item pode estar em múltiplos módulos simultaneamente!), membros via `ModuleMember` e links externos via `ModuleLink` (`title`, `url`, `metadata`).

#### `IssueView` (`issue_views` — `db/models/view.py`)
- Filtros salvos no nível de projeto (`project_id != NULL`) ou de workspace (`project_id IS NULL`):
- `name`, `description`, `query` (`JSON` — filtro compilado), `filters` (`JSON`), `display_filters` (`JSON`), `display_properties` (`JSON`), `rich_filters` (`JSON` — AST de filtros avançados / PQL), `access` (`0=Private`, `1=Public`), `is_locked` (`BOOL`), `sort_order` (`65535`), `logo_props`, `archived_at`.

#### `Page`, `ProjectPage`, `PageLabel`, `PageLog`, `PageVersion` (`db/models/page.py`)
- `Page`: documento rich-text estilo Wiki/Notion (`name`, `description_html`, `description_json`, `description_stripped`, `description_binary`, `access` `0=Public | 1=Private`, `color`, `parent_id` auto-FK para subpáginas em árvore, `is_locked` BOOL, `archived_at` Date NULL, `view_props` JSON — ex.: `full_width`, `is_global` BOOL, `logo_props`, `sort_order`).
- `ProjectPage`: tabela de junção `project_id` ↔ `page_id`.
- `PageLog`: rastreia referências embutidas dentro da página (`to_do`, `issue`, `image`, `video`, `file`, `link`, `cycle`, `module`, `back_link`, `forward_link`, `page_mention`, `user_mention`) para montar *backlinks* bidirecionais!
- `PageVersion`: snapshots históricos de conteúdo (`last_saved_at`, `description_html`, `description_json`).

#### `Sticky` (`stickies` — `db/models/sticky.py`)
- Notas rápidas adesivas na Home do workspace: `name` (`TEXT`), `description` (`JSON`), `description_html`, `description_stripped`, `color`, `background_color`, `sort_order` (`65535`), `workspace_id`, `owner_id`.

#### `AnalyticView`, `Webhook`, `ExporterHistory`, `Importer`, `Notification`, `DeployBoard`
- `AnalyticView` (`analytic_views`): visões analíticas salvas (`name`, `description`, `query`, `query_dict`).
- `Webhook` (`webhooks`) + `WebhookLog` (`webhook_logs`): entrega HTTP assinada com HMAC-SHA256 (`url`, `secret_key`, `is_active`, flags por domínio `project`, `issue`, `module`, `cycle`, `issue_comment`).
- `ExporterHistory` (`exporters`): histórico de exportações `csv` / `xlsx` / `json`.
- `Notification` (`notifications`): caixa de entrada de avisos (`title`, `data`, `entity_name`, `entity_identifier`, `read_at`, `snoozed_till`, `archived_at`).

---

## 4. Recomendações para a Versão Local Mono-Usuário (Windows)

### O que MANTER integralmente
1. **Identificadores e chaves compatíveis com API/MCP:** UUIDs (TEXT 36 chars, preferencialmente UUIDv7 ou UUIDv4), `Workspace` (mantendo um workspace local padrão ex. `local`, permitindo criar múltiplos workspaces se o usuário quiser separar "Pessoal" e "Trabalho"!), `Project` com `identifier` (`PROJ-123`) e `IssueSequence` monotônico.
2. **Modelo completo de Work Items:** `State` (6 grupos incluindo `triage`), `Priority` (5 níveis), `Label` hierárquica, `Estimate` + `EstimatePoint`, `Parent/Sub-issues`, `IssueRelation` (6 tipos + inversos), `Cycle` + `progress_snapshot`, `Module` (N:N), `IssueView`, `Page` hierárquica + `PageLog` (backlinks) + `PageVersion`, `IntakeIssue`, `IssueComment`, `IssueActivity`, `IssueLink`, `FileAsset`, `Sticky`, `DraftIssue`, `UserFavorite`, `UserRecentVisit`, `APIToken`, `Webhook`.
3. **Busca textual instantânea:** Adicionar tabelas virtuais **SQLite FTS5** (`issues_fts`, `pages_fts`) sincronizadas por triggers sobre `name`, `sequence_key` (`PROJ-123`) e `description_stripped` — entrega busca em `< 2ms` localmente sem precisar de PostgreSQL ou Elasticsearch!

### O que SIMPLIFICAR ou REMOVER
1. **Autenticação e Multi-tenancy pesado (REMOVER):** `Session`, `Device`, `DeviceSession`, `SocialLoginConnection`, `Account` (OAuth Google/GitHub/GitLab), `WorkspaceMemberInvite`, `ProjectMemberInvite`, `ProjectPublicMember`, `EmailNotificationLog`, `Team`. Criamos um único registro fixo em `users` (`Local User`) na inicialização do banco! Mantemos `workspace_members` / `project_members` mínimos (ou view virtual) apenas para que respostas da API REST v1 e tools MCP (`member(action="me")`, `assignees`) mantenham **100% de compatibilidade de contrato JSON**.
2. **Colaboração tempo-real Yjs/Hocuspocus (`description_binary` / `apps/live`) (SIMPLIFICAR):** Em app mono-usuário local não há edição concorrente multi-cursor via Redis/WebSocket; salvamos `description_html` + `description_json` + `description_stripped` diretamente no SQLite!
3. **Tabelas duplicadas/legadas (UNIFICAR):**
   - Remover `IssueBlocker` (substituído por `IssueRelation` com `blocked_by`).
   - Remover `IssueAttachment` legado e usar apenas `file_assets` apontando para `%LOCALAPPDATA%\Nexo\assets\<workspace_id>\<uuid>-<filename>`.
   - Remover `Description` espelhada separada para comentários (`comment_html` / `comment_json` no próprio `issue_comments` já basta).
   - Remover `DeployBoard` / `ProjectDeployBoard` (`apps/space` público na nuvem) e integrações SaaS (`Github*Sync`, `SlackProjectSync`).

---

## 5. Proposta de Schema SQLite Simplificado (DDL Completo)

Configuração obrigatória de conexão no boot (Rust/Go):
```sql
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = ON;
PRAGMA temp_store = MEMORY;
PRAGMA cache_size = -20000; -- ~20 MB cache em RAM
PRAGMA mmap_size = 268435456; -- 256 MB memory-mapped I/O
```

### DDL Principal (`schema.sql`)

```sql
-- 1. Usuário Local Único + Perfil
CREATE TABLE users (
    id TEXT PRIMARY KEY,
    username TEXT NOT NULL UNIQUE,
    email TEXT UNIQUE,
    display_name TEXT NOT NULL DEFAULT 'Você',
    first_name TEXT NOT NULL DEFAULT '',
    last_name TEXT NOT NULL DEFAULT '',
    avatar_asset_id TEXT,
    user_timezone TEXT NOT NULL DEFAULT 'America/Sao_Paulo',
    is_bot INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE profiles (
    user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    theme TEXT NOT NULL DEFAULT '{"theme":"system"}', -- JSON
    language TEXT NOT NULL DEFAULT 'pt-BR',
    start_of_the_week INTEGER NOT NULL DEFAULT 0, -- 0=Dom .. 6=Sab
    is_app_rail_docked INTEGER NOT NULL DEFAULT 1,
    last_workspace_slug TEXT DEFAULT 'local',
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

-- 2. Tokens de API (para scripts locais e clientes MCP externos via HTTP)
CREATE TABLE api_tokens (
    id TEXT PRIMARY KEY,
    label TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    token TEXT NOT NULL UNIQUE,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    workspace_id TEXT REFERENCES workspaces(id) ON DELETE CASCADE,
    is_active INTEGER NOT NULL DEFAULT 1,
    last_used TEXT,
    expired_at TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);

-- 3. Workspaces (1 padrão 'local', suporta múltiplos)
CREATE TABLE workspaces (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    slug TEXT NOT NULL UNIQUE,
    owner_id TEXT NOT NULL REFERENCES users(id),
    logo_asset_id TEXT,
    timezone TEXT NOT NULL DEFAULT 'America/Sao_Paulo',
    background_color TEXT NOT NULL DEFAULT '#006399',
    view_props TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);

-- 4. Projetos
CREATE TABLE projects (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    identifier TEXT NOT NULL, -- Ex.: 'PROJ' (max 12 chars)
    description TEXT NOT NULL DEFAULT '',
    description_html TEXT NOT NULL DEFAULT '<p></p>',
    network INTEGER NOT NULL DEFAULT 2,
    project_lead_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    default_assignee_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    default_state_id TEXT,
    estimate_id TEXT,
    logo_props TEXT NOT NULL DEFAULT '{}', -- {"in_use":"emoji","emoji":{"value":"🚀"}}
    cover_image_asset_id TEXT,
    cycle_view INTEGER NOT NULL DEFAULT 1,
    module_view INTEGER NOT NULL DEFAULT 1,
    issue_views_view INTEGER NOT NULL DEFAULT 1,
    page_view INTEGER NOT NULL DEFAULT 1,
    intake_view INTEGER NOT NULL DEFAULT 0,
    is_time_tracking_enabled INTEGER NOT NULL DEFAULT 0,
    is_issue_type_enabled INTEGER NOT NULL DEFAULT 0,
    archive_in INTEGER NOT NULL DEFAULT 0,
    close_in INTEGER NOT NULL DEFAULT 0,
    timezone TEXT NOT NULL DEFAULT 'America/Sao_Paulo',
    sort_order REAL NOT NULL DEFAULT 65535.0,
    user_properties TEXT NOT NULL DEFAULT '{}', -- filters, display_filters, display_properties
    external_source TEXT,
    external_id TEXT,
    archived_at TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);
CREATE UNIQUE INDEX idx_projects_ws_ident ON projects(workspace_id, identifier) WHERE deleted_at IS NULL;
CREATE UNIQUE INDEX idx_projects_ws_name ON projects(workspace_id, name) WHERE deleted_at IS NULL;

-- 5. Estados de Workflow
CREATE TABLE states (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    slug TEXT NOT NULL DEFAULT '',
    description TEXT NOT NULL DEFAULT '',
    color TEXT NOT NULL DEFAULT '#848890',
    "group" TEXT NOT NULL DEFAULT 'backlog'
        CHECK ("group" IN ('backlog', 'unstarted', 'started', 'completed', 'cancelled', 'triage')),
    sequence REAL NOT NULL DEFAULT 65535.0,
    is_triage INTEGER NOT NULL DEFAULT 0,
    is_default INTEGER NOT NULL DEFAULT 0,
    external_source TEXT,
    external_id TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);
CREATE UNIQUE INDEX idx_states_proj_name ON states(project_id, name) WHERE deleted_at IS NULL;

-- 6. Labels (Hierárquicas, de Projeto ou Workspace)
CREATE TABLE labels (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    project_id TEXT REFERENCES projects(id) ON DELETE CASCADE,
    parent_id TEXT REFERENCES labels(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    color TEXT NOT NULL DEFAULT '#3F76FF',
    sort_order REAL NOT NULL DEFAULT 65535.0,
    external_source TEXT,
    external_id TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);
CREATE UNIQUE INDEX idx_labels_proj_name ON labels(project_id, name) WHERE project_id IS NOT NULL AND deleted_at IS NULL;

-- 7. Sistemas de Estimativa e Pontos
CREATE TABLE estimates (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    type TEXT NOT NULL DEFAULT 'points' CHECK (type IN ('categories', 'points', 'time')),
    last_used INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);

CREATE TABLE estimate_points (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    estimate_id TEXT NOT NULL REFERENCES estimates(id) ON DELETE CASCADE,
    key INTEGER NOT NULL DEFAULT 0,
    value TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);

-- 8. Tipos de Work Item (Opcional por projeto)
CREATE TABLE issue_types (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    logo_props TEXT NOT NULL DEFAULT '{}',
    is_epic INTEGER NOT NULL DEFAULT 0,
    is_default INTEGER NOT NULL DEFAULT 0,
    is_active INTEGER NOT NULL DEFAULT 1,
    level REAL NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);

-- 9. Sequência Monotônica por Projeto + Work Items (Issues)
CREATE TABLE project_sequences (
    project_id TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
    last_sequence INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE issues (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    sequence_id INTEGER NOT NULL,
    parent_id TEXT REFERENCES issues(id) ON DELETE CASCADE,
    state_id TEXT REFERENCES states(id) ON DELETE SET NULL,
    estimate_point_id TEXT REFERENCES estimate_points(id) ON DELETE SET NULL,
    type_id TEXT REFERENCES issue_types(id) ON DELETE SET NULL,
    name TEXT NOT NULL,
    description_html TEXT NOT NULL DEFAULT '<p></p>',
    description_json TEXT NOT NULL DEFAULT '{}',
    description_stripped TEXT NOT NULL DEFAULT '',
    priority TEXT NOT NULL DEFAULT 'none'
        CHECK (priority IN ('urgent', 'high', 'medium', 'low', 'none')),
    start_date TEXT,  -- YYYY-MM-DD
    target_date TEXT, -- YYYY-MM-DD
    sort_order REAL NOT NULL DEFAULT 65535.0,
    is_draft INTEGER NOT NULL DEFAULT 0,
    completed_at TEXT,
    archived_at TEXT, -- YYYY-MM-DD
    created_by_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    updated_by_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    external_source TEXT,
    external_id TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);
CREATE UNIQUE INDEX idx_issues_proj_seq ON issues(project_id, sequence_id);
CREATE INDEX idx_issues_proj_state_sort ON issues(project_id, state_id, sort_order) WHERE deleted_at IS NULL;
CREATE INDEX idx_issues_parent ON issues(parent_id) WHERE deleted_at IS NULL;
CREATE INDEX idx_issues_dates ON issues(project_id, start_date, target_date) WHERE deleted_at IS NULL;

-- Índice Full-Text Search (FTS5) para busca instantânea (< 2ms)
CREATE VIRTUAL TABLE issues_fts USING fts5(
    issue_id UNINDEXED,
    workspace_id UNINDEXED,
    project_id UNINDEXED,
    identifier_key, -- ex.: 'PROJ-42'
    name,
    description_stripped,
    tokenize = 'unicode61 remove_diacritics 2'
);

-- 10. Tabelas Satélites de Issue
CREATE TABLE issue_assignees (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    assignee_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);
CREATE UNIQUE INDEX idx_issue_assignees_uniq ON issue_assignees(issue_id, assignee_id) WHERE deleted_at IS NULL;

CREATE TABLE issue_labels (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    label_id TEXT NOT NULL REFERENCES labels(id) ON DELETE CASCADE,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);
CREATE UNIQUE INDEX idx_issue_labels_uniq ON issue_labels(issue_id, label_id) WHERE deleted_at IS NULL;

CREATE TABLE issue_relations (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    related_issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    relation_type TEXT NOT NULL DEFAULT 'blocked_by'
        CHECK (relation_type IN ('duplicate', 'relates_to', 'blocked_by', 'start_before', 'finish_before', 'implemented_by')),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);
CREATE UNIQUE INDEX idx_issue_relations_uniq ON issue_relations(issue_id, related_issue_id) WHERE deleted_at IS NULL;

CREATE TABLE issue_links (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    title TEXT,
    url TEXT NOT NULL,
    metadata TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);

CREATE TABLE issue_comments (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    parent_id TEXT REFERENCES issue_comments(id) ON DELETE CASCADE,
    actor_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    comment_html TEXT NOT NULL DEFAULT '<p></p>',
    comment_json TEXT NOT NULL DEFAULT '{}',
    comment_stripped TEXT NOT NULL DEFAULT '',
    access TEXT NOT NULL DEFAULT 'INTERNAL',
    edited_at TEXT,
    external_source TEXT,
    external_id TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);
CREATE INDEX idx_issue_comments_issue ON issue_comments(issue_id, created_at) WHERE deleted_at IS NULL;

CREATE TABLE issue_activities (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    issue_id TEXT REFERENCES issues(id) ON DELETE SET NULL,
    issue_comment_id TEXT REFERENCES issue_comments(id) ON DELETE SET NULL,
    actor_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    verb TEXT NOT NULL DEFAULT 'created',
    field TEXT,
    old_value TEXT,
    new_value TEXT,
    old_identifier TEXT,
    new_identifier TEXT,
    comment TEXT NOT NULL DEFAULT '',
    epoch REAL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE INDEX idx_issue_activities_issue ON issue_activities(issue_id, created_at DESC);

CREATE TABLE reactions (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    entity_type TEXT NOT NULL CHECK (entity_type IN ('issue', 'comment')),
    entity_id TEXT NOT NULL,
    actor_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    reaction TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE UNIQUE INDEX idx_reactions_uniq ON reactions(entity_type, entity_id, actor_id, reaction);

CREATE TABLE work_logs (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    logged_by_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    duration INTEGER NOT NULL DEFAULT 0, -- minutos
    description TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);

-- 11. Arquivos Locais (Anexos, Imagens Inline, Avatares, Capas)
CREATE TABLE file_assets (
    id TEXT PRIMARY KEY,
    workspace_id TEXT REFERENCES workspaces(id) ON DELETE CASCADE,
    project_id TEXT REFERENCES projects(id) ON DELETE CASCADE,
    issue_id TEXT REFERENCES issues(id) ON DELETE CASCADE,
    comment_id TEXT REFERENCES issue_comments(id) ON DELETE CASCADE,
    page_id TEXT,
    entity_type TEXT NOT NULL,
    entity_identifier TEXT,
    file_name TEXT NOT NULL,
    mime_type TEXT NOT NULL DEFAULT 'application/octet-stream',
    size INTEGER NOT NULL DEFAULT 0,
    relative_path TEXT NOT NULL, -- relativo ao diretório local de dados
    attributes TEXT NOT NULL DEFAULT '{}',
    is_uploaded INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);

-- 12. Cycles (Sprints / Iterações)
CREATE TABLE cycles (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    start_date TEXT,
    end_date TEXT,
    owned_by_id TEXT NOT NULL REFERENCES users(id),
    view_props TEXT NOT NULL DEFAULT '{}',
    progress_snapshot TEXT NOT NULL DEFAULT '{}',
    logo_props TEXT NOT NULL DEFAULT '{}',
    sort_order REAL NOT NULL DEFAULT 65535.0,
    timezone TEXT NOT NULL DEFAULT 'America/Sao_Paulo',
    external_source TEXT,
    external_id TEXT,
    archived_at TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);

CREATE TABLE cycle_issues (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    cycle_id TEXT NOT NULL REFERENCES cycles(id) ON DELETE CASCADE,
    issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);
CREATE UNIQUE INDEX idx_cycle_issues_uniq ON cycle_issues(cycle_id, issue_id) WHERE deleted_at IS NULL;

-- 13. Modules (Agrupadores de Funcionalidades)
CREATE TABLE modules (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    start_date TEXT,
    target_date TEXT,
    status TEXT NOT NULL DEFAULT 'planned'
        CHECK (status IN ('backlog', 'planned', 'in-progress', 'paused', 'completed', 'cancelled')),
    lead_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    view_props TEXT NOT NULL DEFAULT '{}',
    logo_props TEXT NOT NULL DEFAULT '{}',
    sort_order REAL NOT NULL DEFAULT 65535.0,
    external_source TEXT,
    external_id TEXT,
    archived_at TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);
CREATE UNIQUE INDEX idx_modules_proj_name ON modules(project_id, name) WHERE deleted_at IS NULL;

CREATE TABLE module_issues (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    module_id TEXT NOT NULL REFERENCES modules(id) ON DELETE CASCADE,
    issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);
CREATE UNIQUE INDEX idx_module_issues_uniq ON module_issues(module_id, issue_id) WHERE deleted_at IS NULL;

CREATE TABLE module_links (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    module_id TEXT NOT NULL REFERENCES modules(id) ON DELETE CASCADE,
    title TEXT,
    url TEXT NOT NULL,
    metadata TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);

-- 14. Intake (Fila de Triagem)
CREATE TABLE intakes (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    name TEXT NOT NULL DEFAULT 'Intake',
    description TEXT NOT NULL DEFAULT '',
    is_default INTEGER NOT NULL DEFAULT 1,
    view_props TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);

CREATE TABLE intake_issues (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    intake_id TEXT NOT NULL REFERENCES intakes(id) ON DELETE CASCADE,
    issue_id TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    status INTEGER NOT NULL DEFAULT -2 CHECK (status IN (-2, -1, 0, 1, 2)),
    snoozed_till TEXT,
    duplicate_to_id TEXT REFERENCES issues(id) ON DELETE SET NULL,
    source TEXT DEFAULT 'IN_APP',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);

-- 15. Views (Filtros Salvos de Projeto e Workspace)
CREATE TABLE issue_views (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    project_id TEXT REFERENCES projects(id) ON DELETE CASCADE, -- NULL = Workspace View
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    query TEXT NOT NULL DEFAULT '{}',
    filters TEXT NOT NULL DEFAULT '{}',
    display_filters TEXT NOT NULL DEFAULT '{}',
    display_properties TEXT NOT NULL DEFAULT '{}',
    rich_filters TEXT NOT NULL DEFAULT '{}',
    pql TEXT DEFAULT '',
    access INTEGER NOT NULL DEFAULT 1,
    is_locked INTEGER NOT NULL DEFAULT 0,
    logo_props TEXT NOT NULL DEFAULT '{}',
    sort_order REAL NOT NULL DEFAULT 65535.0,
    owned_by_id TEXT NOT NULL REFERENCES users(id),
    archived_at TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);

-- 16. Pages (Wiki / Documentos Rich-Text)
CREATE TABLE pages (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    project_id TEXT REFERENCES projects(id) ON DELETE CASCADE, -- NULL = Página de Workspace
    parent_id TEXT REFERENCES pages(id) ON DELETE CASCADE,
    owned_by_id TEXT NOT NULL REFERENCES users(id),
    name TEXT NOT NULL DEFAULT '',
    description_html TEXT NOT NULL DEFAULT '<p></p>',
    description_json TEXT NOT NULL DEFAULT '{}',
    description_stripped TEXT NOT NULL DEFAULT '',
    color TEXT NOT NULL DEFAULT '',
    logo_props TEXT NOT NULL DEFAULT '{}',
    view_props TEXT NOT NULL DEFAULT '{"full_width":false}',
    access INTEGER NOT NULL DEFAULT 0,
    is_locked INTEGER NOT NULL DEFAULT 0,
    sort_order REAL NOT NULL DEFAULT 65535.0,
    external_source TEXT,
    external_id TEXT,
    archived_at TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);

CREATE VIRTUAL TABLE pages_fts USING fts5(
    page_id UNINDEXED,
    workspace_id UNINDEXED,
    project_id UNINDEXED,
    name,
    description_stripped,
    tokenize = 'unicode61 remove_diacritics 2'
);

CREATE TABLE page_versions (
    id TEXT PRIMARY KEY,
    page_id TEXT NOT NULL REFERENCES pages(id) ON DELETE CASCADE,
    description_html TEXT NOT NULL,
    description_json TEXT NOT NULL DEFAULT '{}',
    last_saved_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE page_references (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    page_id TEXT NOT NULL REFERENCES pages(id) ON DELETE CASCADE,
    entity_type TEXT NOT NULL, -- 'issue', 'page_mention', 'cycle', 'module'
    entity_identifier TEXT NOT NULL
);

-- 17. Stickies, Favoritos, Visitas Recentes e Webhooks
CREATE TABLE stickies (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    owner_id TEXT NOT NULL REFERENCES users(id),
    name TEXT,
    description_html TEXT NOT NULL DEFAULT '<p></p>',
    description_json TEXT NOT NULL DEFAULT '{}',
    description_stripped TEXT NOT NULL DEFAULT '',
    color TEXT,
    background_color TEXT,
    sort_order REAL NOT NULL DEFAULT 65535.0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);

CREATE TABLE user_favorites (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    parent_id TEXT REFERENCES user_favorites(id) ON DELETE CASCADE,
    entity_type TEXT NOT NULL, -- 'project', 'cycle', 'module', 'view', 'page', 'folder'
    entity_identifier TEXT,
    name TEXT,
    is_folder INTEGER NOT NULL DEFAULT 0,
    sequence REAL NOT NULL DEFAULT 65535.0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);

CREATE TABLE user_recent_visits (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    project_id TEXT REFERENCES projects(id) ON DELETE CASCADE,
    entity_name TEXT NOT NULL, -- 'PROJECT', 'ISSUE', 'CYCLE', 'MODULE', 'VIEW', 'PAGE'
    entity_identifier TEXT NOT NULL,
    visited_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE webhooks (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    url TEXT NOT NULL,
    secret_key TEXT NOT NULL,
    is_active INTEGER NOT NULL DEFAULT 1,
    project INTEGER NOT NULL DEFAULT 0,
    issue INTEGER NOT NULL DEFAULT 1,
    module INTEGER NOT NULL DEFAULT 0,
    cycle INTEGER NOT NULL DEFAULT 0,
    issue_comment INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    deleted_at TEXT
);
```
