# Backlog — modo servidor, clientes remotos e usuários

Decisão (2026-12-04): o Nexo continua nativo (Rust + Slint), **sem interface web**. Dois modos de uso:

- **Local (padrão):** como hoje. Um usuário implícito, SQLite local, sem login, sem rede. Não pode quebrar.
- **Servidor + clientes:** o servidor guarda os dados e as contas; cada cliente instalado informa endereço e credenciais e passa a usar o servidor.

Regra de trabalho: cada item entra pequeno, **com testes**, é commitado e só então vem o próximo. Item só vai para "feito" com a suíte inteira verde.

## Decisões já tomadas

1. Preferências de interface (tema, colunas recolhidas, tamanho da janela) ficam **locais** em cada cliente.
2. **Sem edição offline** no modo remoto: servidor fora do ar = aviso e somente leitura.
3. Atualização entre clientes por **consulta periódica** de um contador de mudanças (não há push).
4. **TLS por proxy reverso** (Caddy/nginx), documentado; o servidor avisa quando exposto sem TLS.
5. Login por **e-mail e senha** (sem SSO); o admin define a senha inicial; sem e-mail transacional.
6. Papéis fixos: **administrador, membro, leitor**; acesso por projeto = lista de membros.
7. Segurança mínima: senha com tamanho mínimo, bloqueio temporário após tentativas erradas, tokens com validade e revogáveis.
8. Hash de senha: PBKDF2-HMAC-SHA256 com muitas iterações, sem dependência nova (reusa o HMAC de `src/webhook.rs`).

## Fase 1 — servidor com contas

- [x] 1.1 `--server` / `--bind` / `NEXO_BIND`: `--server` escuta em `0.0.0.0` (sem janela); sem ele o padrão continua `127.0.0.1`. Fora de loopback a chave de API é obrigatória sozinha e há aviso de TLS no log. Só aceita IP ou `localhost` (nome de host iria ao DNS). `--show-api-key` imprime a chave (o servidor não tem janela). Testes: `tests/server.rs` e `tests/cli.rs`.
- [ ] 1.2 Modelo de usuários: colunas de e-mail único, hash de senha, papel e ativo na tabela `users`; migração sem perder os dados (o usuário `local` vira o dono dos dados atuais).
- [ ] 1.3 Hash de senha (PBKDF2) + política de senha; testes com vetores conhecidos.
- [ ] 1.4 `--create-admin` (primeiro administrador) e criação/edição/desativação de usuários pela API (só admin).
- [ ] 1.5 Login: e-mail+senha → token por dispositivo (guardado só como hash), validade, logout, revogação.
- [ ] 1.6 Bloqueio temporário por tentativas erradas (por conta e por origem).
- [ ] 1.7 Chaves pessoais de API por usuário (agentes de IA e scripts), nomeadas e revogáveis; a chave única atual continua valendo só no modo local.
- [ ] 1.8 Autoria real: atividades e comentários apontam para o usuário (hoje é o texto `'Você'`); migração dos dados antigos.
- [ ] 1.9 Responsável(is) por item (`issue_assignees`), na API, no MCP e na interface.
- [ ] 1.10 Papéis e membros de projeto: matriz de permissão aplicada em **todas** as rotas da API e do MCP.
- [ ] 1.11 Testes de ataque: força bruta, token revogado/expirado, token de outro usuário, projeto sem permissão, leitor tentando escrever, membro tentando virar admin, IDs de outro projeto, corpo malformado.
- [ ] 1.12 Contador de mudanças exposto na API (para a consulta periódica dos clientes).

## Fase 2 — cliente remoto

- [ ] 2.1 Levantar a lacuna de API: quais dos 56 métodos de `Db` que a janela usa não têm rota (backup, import/export CSV, comentários, links, transferência de ciclo...).
- [ ] 2.2 Fechar a lacuna na API, com testes por rota.
- [ ] 2.3 Trait `Store` com esses métodos; `Db` a implementa (modo local) sem mudar comportamento.
- [ ] 2.4 Migrar `main.rs` (119 pontos) para `Store`, em lotes pequenos, suíte de interface verde a cada lote.
- [ ] 2.5 `RemoteStore` (cliente HTTP); mesmos testes executados contra local e remoto para provar equivalência.
- [ ] 2.6 Configurações: "Modo local" / "Conectar a servidor" (endereço + e-mail/senha), teste de conexão, troca de modo sem perder dados locais.
- [ ] 2.7 Servidor fora do ar: aviso e somente leitura; reconexão automática.
- [ ] 2.8 Consulta periódica do contador de mudanças atualizando a interface.

## Fase 3 — acabamento multiusuário

- [ ] 3.1 Tela de usuários (admin): criar, desativar, trocar papel, redefinir senha.
- [ ] 3.2 Trocar a própria senha; listar e revogar os próprios dispositivos/tokens.
- [ ] 3.3 Filtro "meus itens" e campo `assignee` no PQL.
- [ ] 3.4 Gerenciar membros de projeto pela interface.
- [ ] 3.5 Documentação de instalação do servidor (systemd, proxy reverso com TLS, backup do banco).
- [ ] 3.6 Pacote do servidor (`.deb` com serviço systemd).

## Riscos

- **Autenticação própria é a parte mais delicada:** um erro expõe todos os dados. Os testes de ataque (1.11) não substituem **revisão externa antes de expor o servidor na internet**.
- **Compatibilidade com clientes do Plane:** a API atual assume um usuário só (`/users/me/`, chave única); pode mudar.
- **Concorrência:** SQLite em WAL atende equipe pequena (dezenas de usuários); acima disso precisa reavaliar.
- **Fase 2 é a maior:** a interface lê o banco direto em 119 pontos.

## Fora de escopo (por enquanto)

Interface web, SSO, e-mail transacional/recuperação de senha, edição offline com sincronização, papéis customizáveis, notificações push.
