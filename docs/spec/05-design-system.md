# 05 — Design System, Paleta de Cores, Tipografia e Componentes (`@makeplane/propel`)

> **Fonte analisada (Observado — Artefato Publicado + Código):**
> - Pacote publicado `@makeplane/propel@0.9.7` (`_ref/propel/package/dist/styles/variables.css` — 1.900 linhas, `animations.css` — 266 linhas, `propel.css`, e 69 componentes em `dist/components/*`), inspecionado com REA (`ev_6a5cbef46438276aed20f23a6cb25bbf4a30181a7f73b488ae5dad7ddfcf557e`, SHA-256 `acea1a69e69c63184eca1873c9fd3a6fd9488f78434a2279c9c06888cda7bcb6`).
> - `packages/tailwind-config/index.css`, `pnpm-workspace.yaml` e `packages/constants/src/{state,label,themes,sidebar}.ts`.
>
> **Descoberta importante:** Na versão atual do Plane (Tailwind CSS v4), os tokens visuais **não** moram mais apenas no monorepo; `packages/tailwind-config/index.css` importa diretamente `@import "@makeplane/propel/styles";`. Todos os valores `oklch(...)` abaixo foram extraídos literalmente de `variables.css`, acompanhados da conversão matemática exata para **sRGB `#HEX`** para uso imediato em qualquer stack (WebView2/CSS ou renderizador nativo).

---

## 1. Tipografia e Fontes (`variables.css:1380-1717`, `pnpm-workspace.yaml`)

### 1.1 Famílias Tipográficas Empacotadas (`@fontsource`)
O Plane empacota localmente (zero dependência de Google Fonts online — ideal para app local offline!):
1. **UI / Headings & Body (`@fontsource-variable/inter@5.2.8`):**
   ```css
   --font-heading: "Inter Variable", ui-sans-serif, system-ui, sans-serif, "Segoe UI Emoji";
   --font-body:    "Inter Variable", ui-sans-serif, system-ui, sans-serif, "Segoe UI Emoji";
   ```
2. **Código / Identificadores Monospace (`@fontsource/ibm-plex-mono@5.2.7`):**
   ```css
   --font-code: "IBM Plex Mono", ui-monospace, Consolas, "Courier New", monospace;
   ```
3. **Ícones de Prioridade / Glifos Auxiliares (`@fontsource/material-symbols-rounded@5.2.30`):**
   - Usado em conjunto com a biblioteca própria de ícones SVG do Propel (`@makeplane/propel/icons` — ~460 pares `*Outline` / `*Filled`) e `lucide-react@0.469.0`.

> **Detalhe sutil que dá a identidade visual do Plane (`variables.css:1395-1400` + `index.css:22`):**
> - O peso **regular** do Plane **não é `400`** — é **`450`** (`--font-weight-regular: 450`), graças à fonte variável `Inter Variable`! Isso deixa o texto de listas densas mais nítido no Windows DirectWrite/ClearType.
> - `font-variant-ligatures: none;` e `-webkit-font-smoothing: antialiased;` são aplicados globalmente.

### 1.2 Pesos, Tracking e Escala Tipográfica Literal

| Token de Peso | Valor | Token de Tracking | Valor |
|---|---|---|---|
| `--font-weight-light` | `350` | `--tracking-extra-tight` | `-0.004em` |
| `--font-weight-regular` | `450` | `--tracking-tight` | `-0.002em` |
| `--font-weight-medium` | `500` | `--tracking-default` | `0em` |
| `--font-weight-semibold` | `600` | `--tracking-wide` | `0.002em` |
| `--font-weight-bold` | `700` | | |
| `--font-weight-heavy` | `800` | | |

| Escala Semântica | Tamanho (`rem` / `px`) | `line-height` | `letter-spacing` | Uso Principal na UI |
|---|---|---|---|---|
| `h1` (`--text-32`) | `2.000rem` (`32px`) | `1.2` | `0em` | Título de Page (Wiki) / Onboarding |
| `h2` (`--text-28`) | `1.750rem` (`28px`) | `1.2` | `0em` | Títulos grandes de seção |
| `h3` (`--text-24`) | `1.500rem` (`24px`) | `1.2` | `0em` | Título principal de Work Item (Full Page) |
| `h4` (`--text-20`) | `1.250rem` (`20px`) | `1.2` | `0em` | Cabeçalhos de páginas de Settings / Home |
| `h5` (`--text-18`) | `1.125rem` (`18px`) | `1.2` | `0em` | Títulos de Modais (`DialogTitle`) e Cards |
| `h6` (`--text-16`) | `1.000rem` (`16px`) | `1.3` | `0em` | Subtítulos de painéis |
| `body-md` (`--text-16`) | `1.000rem` (`16px`) | `1.54` | `0em` | Corpo do editor Rich-Text (Pages) |
| `body-sm` (`--text-14`) | `0.875rem` (`14px`) | `1.54` | `0em` | **Texto padrão de linhas de Work Items e Inputs** |
| `body-xs` (`--text-13`) | `0.8125rem` (`13px`) | `1.54` | `0em` | **Itens da Sidebar, botões `md`, menus e tabelas** |
| `body-2xs` (`--text-12`) | `0.750rem` (`12px`) | `1.54` | `0em` | Metadados secundários e descrições curtas |
| `caption-md` (`--text-12`) | `0.750rem` (`12px`) | `1.2` | `0em` | Chips/Pills, chaves `PROJ-42`, cabeçalhos de coluna |
| `caption-sm` (`--text-11`) | `0.6875rem` (`11px`) | `1.2` | `0em` | Badges compactos, contadores, atalhos `ShortcutBadge` |
| `caption-xs` (`--text-10`) | `0.625rem` (`10px`) | `1.2` | `0.01em` | Rótulos de seção em caixa alta / micro-badges |

---

## 2. Sistema de Cores e Temas (`variables.css:1-1377`)

O Plane suporta **5 modos de tema** acionados via atributo `data-theme` no `<html>`:
1. `data-theme="light"` (Light padrão)
2. `data-theme="dark"` (Dark padrão — grafite frio azulado `hue ~230.8°`)
3. `data-theme="light-contrast"` (Alto contraste claro — bordas `#0F0F10`)
4. `data-theme="dark-contrast"` (Alto contraste escuro — bordas `#E4E6E7`)
5. `data-custom-theme="true"` + `--custom-brand-base` e `--custom-neutral-base` (calcula toda a rampa dinamicamente via `color-mix(in oklch, ...)`!).

### 2.1 Escala Neutra e Brand (Valores Literais `oklch` + `#HEX` Convertido)

| Escala | Light Mode (`oklch`) | Light `#HEX` | Dark Mode (`oklch`) | Dark `#HEX` |
|---|---|---|---|---|
| `--neutral-white` | `oklch(1 0 0)` | `#FFFFFF` | `oklch(0.9851 0 0)` | `#FAFAFA` |
| `--neutral-100` | `oklch(0.9911 0 0)` | `#FCFCFC` | `oklch(0.1917 0.002 286.21)` | `#141415` |
| `--neutral-200` | `oklch(0.9821 0 0)` | `#F9F9F9` | `oklch(0.2158 0.0025 230.82)` | `#181A1B` |
| `--neutral-300` | `oklch(0.9614 0.0013 286.38)` | `#F2F2F3` | `oklch(0.2378 0.0029 230.83)` | `#1D1F20` |
| `--neutral-400` | `oklch(0.9396 0.0017 247.84)` | `#EAEBEC` | `oklch(0.2593 0.0033 230.84)` | `#222425` |
| `--neutral-500` | `oklch(0.9123 0.0017 247.84)` | `#E1E2E3` | `oklch(0.3011 0.0041 230.85)` | `#2C2E30` |
| `--neutral-600` | `oklch(0.8782 0.0035 247.86)` | `#D5D7D9` | `oklch(0.3415 0.0049 230.86)` | `#36393A` |
| `--neutral-700` | `oklch(0.8466 0.0043 236.51)` | `#CACDCF` | `oklch(0.3999 0.0059 230.87)` | `#45484A` |
| `--neutral-800` | `oklch(0.5819 0.0089 228.96)` | `#767C7F` | `oklch(0.5989 0.0096 230.88)` | `#7A8185` |
| `--neutral-900` | `oklch(0.4928 0.0079 233.77)` | `#5D6265` | `oklch(0.6835 0.0074 230.81)` | `#959A9D` |
| `--neutral-1000` | `oklch(0.4176 0.0072 239.98)` | `#494D50` | `oklch(0.7655 0.0054 230.76)` | `#AFB3B6` |
| `--neutral-1100` | `oklch(0.3225 0.0045 219.62)` | `#313435` | `oklch(0.8455 0.0035 230.72)` | `#CACDCE` |
| `--neutral-1200` | `oklch(0.1689 0.0021 286.18)` | `#0F0F10` | `oklch(0.9235 0.001733 230.6853)` | `#E4E6E7` |
| `--neutral-black` | `oklch(0.1149 0 0)` | `#050505` | `oklch(0.1689 0.0021 286.18)` | `#0F0F10` |
| **`--brand-default`** | **`oklch(0.4799 0.1158 242.91)`** | **`#006399`** | **`oklch(0.6311 0.126281 238.01)`** | **`#2893CC`** |
| `--brand-200` | `oklch(0.9715 0.0167 230.9)` | `#EBF8FF` | `oklch(0.2513 0.0418 234.6)` | `#0A2533` |
| `--brand-700` | `oklch(0.6766 0.1665 243.91)` | `#009FF5` | `oklch(0.700818 0.114497 235.2901)` | `#4CA9DC` |
| `--brand-900` | `oklch(0.4347 0.104093 242.4823)` | `#005685` | `oklch(0.8969 0.040089 231.35)` | `#C3E2F3` |

### 2.2 Tokens Semânticos Finais (Superfícies, Textos e Bordas)

| Token Semântico | Mapeamento Light (`#HEX`) | Mapeamento Dark (`#HEX`) | Onde é usado |
|---|---|---|---|
| `--bg-canvas` (`bg-canvas`) | `--neutral-300` (`#F2F2F3`) | `--neutral-black` (`#0F0F10`) | Fundo externo / Sidebar rail |
| `--bg-surface-1` (`bg-surface-1`) | `--neutral-white` (`#FFFFFF`) | `--neutral-100` (`#141415`) | Área principal de página / listas |
| `--bg-surface-2` (`bg-surface-2`) | `--neutral-100` (`#FCFCFC`) | `--neutral-200` (`#181A1B`) | Painéis secundários / Sidebar |
| `--bg-layer-1` (`bg-layer-1`) | `--neutral-200` (`#F9F9F9`) | `--neutral-200` (`#181A1B`) | Cabeçalhos de grupo / colunas Kanban |
| `--bg-layer-1-hover` | `--neutral-300` (`#F2F2F3`) | `--neutral-300` (`#1D1F20`) | Hover de linha ou item de menu |
| `--bg-layer-2` (`bg-layer-2`) | `--neutral-white` (`#FFFFFF`) | `--neutral-300` (`#1D1F20`) | Cards do Kanban, Modais, Popovers |
| `--bg-accent-primary` | `--brand-default` (`#006399`) | `--brand-default` (`#2893CC`) | Botão primário (`Button primary`), estados ativos |
| `--bg-accent-subtle` | `--brand-200` (`#EBF8FF`) | `--brand-200` (`#0A2533`) | Item selecionado na Sidebar / chips ativos |
| `--bg-danger-primary` | `--red-700` (`#BF2C22`) | `--red-500` (`#DB3E33`) | Botão destrutivo (`Button danger`) |
| `--bg-success-primary` | `--green-800` (`#2F934B`) | `--green-500` (`#36AB57`) | Indicadores de conclusão / sucesso |
| `--bg-warning-primary` | `--amber-800` (`#BB4D00`) | `--amber-600` (`#FE9A00`) | Alertas de prazo / atenção |
| `--border-subtle` | `--neutral-400` (`#EAEBEC`) | `--neutral-400` (`#222425`) | Divisórias de linhas, header e sidebar |
| `--border-strong` | `--neutral-600` (`#D5D7D9`) | `--neutral-600` (`#36393A`) | Borda de inputs, pills `outline` e cards |
| `--txt-primary` (`text-primary`) | `--neutral-1200` (`#0F0F10`) | `--neutral-1200` (`#E4E6E7`) | Títulos, nomes de work items |
| `--txt-secondary` | `--neutral-1100` (`#313435`) | `--neutral-1100` (`#CACDCE`) | Subtítulos, itens normais de navegação |
| `--txt-tertiary` | `--neutral-1000` (`#494D50`) | `--neutral-1000` (`#AFB3B6`) | Chaves `PROJ-42`, contadores, metadados |
| `--txt-placeholder` | `--neutral-900` (`#5D6265`) | `--neutral-900` (`#959A9D`) | Placeholders de campos e ícones inativos |
| `--txt-disabled` | `--neutral-800` (`#767C7F`) | `--neutral-800` (`#7A8185`) | Controles desabilitados |

---

### 2.3 Cores de Prioridade, Grupos de Estado e Labels

#### Prioridades (`variables.css:146-151, 556-561` e `issue/filter.ts`)
| Prioridade | Ícone (Material Symbols / Propel) | Light (`oklch` → `#HEX`) | Dark (`oklch` → `#HEX`) |
|---|---|---|---|
| **Urgent** (`urgent`) | `error` (exclamação em círculo/caixa) | `oklch(0.5225 0.1931 27.84)` → **`#C0221F`** | `oklch(0.6196 0.2036 26.80)` → **`#E7413C`** |
| **High** (`high`) | `signal_cellular_alt` (3 barras cheias) | `oklch(0.5534 0.1739 38.4)` → **`#C2410C`** | `oklch(0.7207 0.1745 48.61)` → **`#F97D2E`** |
| **Medium** (`medium`) | `signal_cellular_alt_2_bar` (2 barras) | `oklch(0.6339 0.1386 65.59)` → **`#C2760C`** | `oklch(0.7163 0.1165 80.56)` → **`#C99B45`** |
| **Low** (`low`) | `signal_cellular_alt_1_bar` (1 barra) | `oklch(0.5461 0.2152 262.88)` → **`#2563EB`** | `oklch(0.7532 0.1273 258.52)` → **`#7CB0FF`** |
| **None** (`none`) | `block` (círculo tracejado/cortado) | `oklch(0.6138 0.0159 254.66)` → **`#7E858E`** | `oklch(0.6372 0.0158 254.65)` → **`#858C95`** |

#### Grupos de Estado (`packages/constants/src/state.ts` + `variables.css:242-249`)
| Grupo (`StateGroup`) | Estado Inicial Criado no Projeto | Cor Default (`state.ts`) | Token Ícone Propel (`variables.css`) | Representação Visual do Ícone |
|---|---|---|---|---|
| `backlog` | **Backlog** | `#D9D9D9` | `--state-steel` (`#848890`) | Círculo pontilhado |
| `unstarted` | **Todo** | `#3F76FF` | `--state-grey` (`#6A6E76`) | Círculo vazado contínuo |
| `started` | **In Progress** | `#F59E0B` | `--state-amber` (`#CE8509`) | Círculo meio-preenchido (arco parcial) |
| `completed` | **Done** | `#16A34A` | `--state-green` (`#3B9C4D`) | Círculo preenchido com *check* |
| `cancelled` | **Cancelled** | `#DC2626` | `--state-slate` (`#76829D`) | Círculo com `×` |
| `triage` | **Triage** *(Intake)* | `#FF7700` | `--state-amber` | Triângulo/bandeja de triagem |

#### Paleta Padrão de Labels (`packages/constants/src/label.ts`)
```ts
export const LABEL_COLOR_OPTIONS = [
  "#FF6900", "#FCB900", "#7BDCB5", "#00D084", "#8ED1FC",
  "#0693E3", "#ABB8C3", "#EB144C", "#F78DA7", "#9900EF",
];
```
Além disso, o Propel define 8 famílias cromáticas semânticas para `Badge` (`indigo`, `emerald`, `grey`, `crimson`, `yellow`, `orange`, `pink`, `purple`) com pares automáticos `--label-<cor>-bg` / `--label-<cor>-text` / `--label-<cor>-border` para Light e Dark.

---

## 3. Geometria: Control Ladder, Sombras, Raios e Popups (`variables.css:920-1025`)

O Propel unifica **todos** os botões, inputs, selects e pills numa única escada geométrica na grade de `4px` (**`md = 28px` é a âncora de densidade do Plane**, o que explica por que a interface parece tão limpa, compacta e rápida comparada a apps web genéricos de `40px`!):

| Degrau (`size`) | Altura (`--control-height-*`) | Padding Horizontal Botão | Inset Campo c/ Borda | Gap Ícone-Texto | Tamanho do Ícone | Border Radius |
|---|---|---|---|---|---|---|
| `xs` | `20px` (`1.25rem`) | `6px` (`0.375rem`) | — | `4px` | `14px` | `4px` (`0.25rem`) |
| `sm` | `24px` (`1.50rem`) | `8px` (`0.500rem`) | — | `4px` | `14px` | `6px` (`0.375rem`) |
| **`md` (Padrão)** | **`28px` (`1.75rem`)** | **`10px` (`0.625rem`)** | **`8px` (`0.500rem`)** | **`6px`** | **`16px`** | **`6px` (`0.375rem`)** |
| `lg` | `32px` (`2.00rem`) | `12px` (`0.750rem`) | `10px` (`0.625rem`) | `6px` | `16px` | `6px` (`0.375rem`) |
| `xl` | `36px` (`2.25rem`) | `14px` (`0.875rem`) | `12px` (`0.750rem`) | `6px` | `16px` | `8px` (`0.500rem`) |
| `2xl` | `40px` (`2.50rem`) | `16px` (`1.000rem`) | `14px` (`0.875rem`) | `8px` | `20px` | `8px` (`0.500rem`) |

### Sombras e Overlays
- `--shadow-raised-100`: `0px 1px 6px -1px rgb(41 47 61 / 0.03), 0px 1px 4px 0px rgb(41 47 61 / 0.04)`
- `--shadow-raised-200`: `0px 1px 2px -1px rgb(41 47 61 / 0.06), 0px 1px 3px 0px rgb(41 47 61 / 0.05)` *(Cards Kanban)*
- `--shadow-overlay-100`: `0px 10px 10px -5px rgb(41 47 61 / 0.04), 0px 10px 40px -5px rgb(41 47 61 / 0.04)` *(Menus/Dropdowns)*
- `--shadow-overlay-200`: `0px 10px 10px -10px rgb(41 47 61 / 0.04), 0px 30px 60px -12px rgb(41 47 61 / 0.10)` *(Modais/Dialogs)*
- **Largura de Popups/Menus:** mínimo `204px` (`--popup-width-min: 12.75rem`), máximo `400px` (`--popup-width-max: 25rem`).
- **Largura de Modais (`DialogContent`):** `xs = 480px`, `sm = 576px`, `md = 672px` (default), `lg = 800px`, `xl = 1000px`, `full = 100vw - 160px`.
- **Scrollbars customizadas:** invisíveis em repouso (`transparent`), revelam pílula arredondada (`6px` de largura útil em `scrollbar-md`) apenas no `:hover` do container!

---

## 4. Variantes dos Componentes Primitivos (`@makeplane/propel/dist/elements/*`)

- **`Button` / `IconButton`:**
  - `variant`: `"primary"` (fundo `--bg-accent-primary`, texto branco) | `"secondary"` (fundo `--bg-layer-2`, borda `--border-strong`) | `"tertiary"` (fundo `--bg-layer-1`, sem borda) | `"ghost"` (transparente, hover `--bg-layer-transparent-hover`) | `"danger"` | `"danger-outline"`.
  - `size`: `"xs"` | `"sm"` | `"md"` | `"lg"`.
- **`Pill` (seletores inline de propriedades como State/Priority/Date nas linhas e modais):**
  - `variant`: `"outline"` (borda `--border-strong`) | `"soft"` (fundo preenchido sem borda) | `"ghost"`.
  - `size`: `"xs"` (`20px`) | `"sm"` (`24px`) | `"md"` (`28px`).
- **`Badge`:**
  - `variant`: `"neutral"` | `"brand"` | `"info"` | `"success"` | `"warning"` | `"danger"` | `"grey"` | `"indigo"` | `"emerald"` | `"crimson"` | `"yellow"` | `"orange"` | `"purple"`.
  - `size`: `"xs"` | `"sm"` | `"md"`.
- **`Input` / `InputField`:**
  - `size`: `"md"` (`28px`) | `"lg"` (`32px`) | `"xl"` (`36px`) | `"2xl"` (`40px` — usado na barra de busca do Power-K).

---

## 5. Folha CSS Base Pronta para Reutilização (`tokens.css`)

Este bloco CSS autocontido reproduz fielmente a aparência Light e Dark do Plane em qualquer WebView2 moderna (Chromium 111+, que suporta `oklch()` nativamente no Windows 10/11):

```css
:root,
[data-theme="light"] {
  /* Fonts */
  --font-sans: "Inter Variable", "Inter", system-ui, -apple-system, "Segoe UI", sans-serif;
  --font-mono: "IBM Plex Mono", Consolas, monospace;

  /* Priority */
  --priority-urgent: oklch(0.5225 0.1931 27.84);
  --priority-high: oklch(0.5534 0.1739 38.4);
  --priority-medium: oklch(0.6339 0.1386 65.59);
  --priority-low: oklch(0.5461 0.2152 262.88);
  --priority-none: oklch(0.6138 0.0159 254.66);

  /* State Icons */
  --state-backlog: oklch(0.626 0.0129 264.48);
  --state-unstarted: oklch(0.5375 0.0134 264.46);
  --state-started: oklch(0.675392 0.143996 70.6276);
  --state-completed: oklch(0.6166 0.1469 147.06);
  --state-cancelled: oklch(0.606746 0.044136 266.4101);

  /* Neutrals & Brand (Light) */
  --neutral-white: oklch(1 0 0);
  --neutral-100: oklch(0.9911 0 0);
  --neutral-200: oklch(0.9821 0 0);
  --neutral-300: oklch(0.9614 0.0013 286.38);
  --neutral-400: oklch(0.9396 0.0017 247.84);
  --neutral-500: oklch(0.9123 0.0017 247.84);
  --neutral-600: oklch(0.8782 0.0035 247.86);
  --neutral-700: oklch(0.8466 0.0043 236.51);
  --neutral-800: oklch(0.5819 0.0089 228.96);
  --neutral-900: oklch(0.4928 0.0079 233.77);
  --neutral-1000: oklch(0.4176 0.0072 239.98);
  --neutral-1100: oklch(0.3225 0.0045 219.62);
  --neutral-1200: oklch(0.1689 0.0021 286.18);
  --brand-default: oklch(0.4799 0.1158 242.91);
  --brand-hover: oklch(0.4347 0.1041 242.48);
  --brand-subtle: oklch(0.9715 0.0167 230.9);

  /* Semantic Surfaces, Borders & Text */
  --bg-canvas: var(--neutral-300);
  --bg-surface-1: var(--neutral-white);
  --bg-surface-2: var(--neutral-100);
  --bg-layer-1: var(--neutral-200);
  --bg-layer-1-hover: var(--neutral-300);
  --bg-layer-2: var(--neutral-white);
  --bg-accent-primary: var(--brand-default);
  --bg-accent-primary-hover: var(--brand-hover);
  --bg-accent-subtle: var(--brand-subtle);
  --border-subtle: var(--neutral-400);
  --border-strong: var(--neutral-600);
  --txt-primary: var(--neutral-1200);
  --txt-secondary: var(--neutral-1100);
  --txt-tertiary: var(--neutral-1000);
  --txt-placeholder: var(--neutral-900);
  --txt-disabled: var(--neutral-800);

  /* Layout & Control Ladder */
  --sidebar-width: 250px;
  --header-height: 3.25rem; /* 52px */
  --page-padding: 1.35rem;
  --control-xs: 1.25rem; /* 20px */
  --control-sm: 1.5rem;  /* 24px */
  --control-md: 1.75rem; /* 28px */
  --control-lg: 2rem;    /* 32px */
  --radius-sm: 0.25rem;  /* 4px */
  --radius-md: 0.375rem; /* 6px */
  --radius-lg: 0.5rem;   /* 8px */
}

[data-theme="dark"] {
  --priority-urgent: oklch(0.6196 0.2036 26.80);
  --priority-high: oklch(0.7207 0.1745 48.61);
  --priority-medium: oklch(0.7163 0.1165 80.56);
  --priority-low: oklch(0.7532 0.1273 258.52);
  --priority-none: oklch(0.6372 0.0158 254.65);

  --neutral-black: oklch(0.1689 0.0021 286.18);
  --neutral-100: oklch(0.1917 0.002 286.21);
  --neutral-200: oklch(0.2158 0.0025 230.82);
  --neutral-300: oklch(0.2378 0.0029 230.83);
  --neutral-400: oklch(0.2593 0.0033 230.84);
  --neutral-500: oklch(0.3011 0.0041 230.85);
  --neutral-600: oklch(0.3415 0.0049 230.86);
  --neutral-700: oklch(0.3999 0.0059 230.87);
  --neutral-800: oklch(0.5989 0.0096 230.88);
  --neutral-900: oklch(0.6835 0.0074 230.81);
  --neutral-1000: oklch(0.7655 0.0054 230.76);
  --neutral-1100: oklch(0.8455 0.0035 230.72);
  --neutral-1200: oklch(0.9235 0.001733 230.6853);
  --brand-default: oklch(0.6311 0.126281 238.01);
  --brand-hover: oklch(0.7008 0.1145 235.29);
  --brand-subtle: oklch(0.2513 0.0418 234.6);

  --bg-canvas: var(--neutral-black);
  --bg-surface-1: var(--neutral-100);
  --bg-surface-2: var(--neutral-200);
  --bg-layer-1: var(--neutral-200);
  --bg-layer-1-hover: var(--neutral-300);
  --bg-layer-2: var(--neutral-300);
}

body {
  font-family: var(--font-sans);
  font-weight: 450;
  font-size: 0.875rem;
  background-color: var(--bg-canvas);
  color: var(--txt-primary);
  font-variant-ligatures: none;
  -webkit-font-smoothing: antialiased;
}
```
