# Spec 84 — Token de serviço read-only para a Blau + comandos `dispatches`/`queue` no cliente

> Ticket: gossnab#84 (parte do ticketzão gossnab#77)
> Depende de: gossnab#83 (mergeado, PR #101) — a matriz de segmentos e
> a verificação de tokens vivem em `src/auth.rs`.
> Lado de produção (armar as envs): ticket próprio no tulipa-infra.

## Problema

A Blau não conseguia ler o log de despachos do Gossnab por API
autenticada nem por CLI: o servidor não tinha autenticação de entrada
(resolvido no #83) e o cliente `gossnab` não tinha comandos de
dispatches/queue. Foi o bloqueio concreto na conferência da La Craia
dev.362 na Pratilera (2026-12-14).

## Reconciliação com o #83 (o que este ticket muda do desenho original)

O corpo do ticket foi escrito antes do #83; a implementação segue o
caminho que o #83 de fato lê (registrado no ticket, comentário 16609):

1. **Sem tabela SQLite de tokens.** O #83 lê os hashes de
   `GOSSNAB_SERVICE_TOKENS` (`nome:sha256hex:escopo1,escopo2`, entradas
   separadas por `;`). Os comandos administrativos abaixo operam sobre
   essa representação: o que eles emitem é exatamente o que o servidor
   autentica na subida seguinte.
2. **Escopo insuficiente responde 401** (semântica do middleware do
   #83), não 403: credencial ausente, inválida, revogada ou sem o
   escopo do segmento — tudo 401, sem fallback anônimo.
3. **Sem expiração de token.** O formato da env não tem campo de
   expiração; o ciclo de vida é a revogação (remover a entrada da env
   e reiniciar o daemon). `--expires-days` foi recusado.

## Emissão e gestão (CLI do daemon, `gossnabd`)

Novos subcomandos em `gossnabd` (não sobem o servidor):

- `gossnabd create-service-token --name <nome> [--scope read|write|admin]...`
  Gera um token `goss_svc_<64 hex>` a partir de 32 bytes de
  `/dev/urandom`, imprime o valor **uma única vez** (sessão da
  operadora) e a entrada `nome:sha256hex:escopos` pronta para
  `GOSSNAB_SERVICE_TOKENS`. O valor nunca é gravado em arquivo, log ou
  banco pelo comando — quem guarda o valor é a operadora/cofre.
- `gossnabd list-service-tokens` — lê `GOSSNAB_SERVICE_TOKENS` do
  ambiente e lista nome e escopos de cada entrada (e o prefixo do
  hash, para conferência). Valores não são recuperáveis do hash e
  nunca aparecem.
- `gossnabd revoke-service-token --name <nome>` — remove a entrada da
  representação lida do ambiente e imprime a env resultante (só
  hashes), para a operadora aplicar na stack; a revogação vale na
  próxima subida do daemon.

A lógica vive em `src/service_tokens.rs` (pura e testável):
`generate_service_token()`, `entry_for(name, token, scopes)`,
`compose_env(existing, entry)`, `remove_entry(env, name)` e
`parse_entries(env)` (sobre `AuthConfig::parse_service_tokens`).

## Auditoria

O middleware do #83 passa a registrar em stderr cada acesso
autenticado por token de serviço e cada apresentação de Bearer
rejeitada, no formato:

```
[AUDITORIA] token=<nome> <METODO> <rota>
[AUDITORIA] token=rejeitado <METODO> <rota>
```

Só nome do token, método e rota — nunca o valor, o conteúdo da
requisição ou a resposta.

## Cliente (`gossnab`)

Novos comandos, usando a resolução de servidor existente
(`--server`/`GOSSNAB_URL`/config) e o token da env `GOSSNAB_TOKEN`
(mesma env que o cliente do Kombinat já usa), enviado como
`Authorization: Bearer <token>` quando presente:

- `gossnab dispatches [--app <trecho>] [--status <status>] [--limit <n>]`
  — `GET /api/v1/dispatches` com os filtros da API (#80).
- `gossnab dispatches <id>` — `GET /api/v1/dispatches/{id}`, detalhe
  completo incluindo `log_output` e `error_message`.
- `gossnab queue` — `GET /api/v1/queue`.
- `gossnab ci` — `GET /api/v1/ci/runs`.

HTTP ≠ 200 vira erro com o status nomeado (401 sem token válido é o
caso esperado com a auth armada). A lógica HTTP/formatação vive em
`src/server_reads.rs`, com formatadores puros testáveis sobre os
tipos de `src/models.rs`.

## Aceite (espelho do ticket, reconciliado)

- Criar o token da Blau (`blau`, `read`), armar a env, ler dispatches
  e o detalhe com log via CLI → 200; `POST retry` com ele → 401;
  revogar (remover a entrada) → 401 nas leituras.
- Auditoria registrada sem valor do token.
- Suíte verde; ciclo via cccp, laudo ph9.
