# Spec 94 — Webhook do GitHub: validar checks verdes e despachar o publish da dev

> Ticket: gossnab#94 (pacote de revisão da norma, macro lumen/gost#50)
> Contrato com a outra ponta: comentário "Contrato gossnab#94 ↔
> kombinat#58" postado neste ticket e no lumen/kombinat#58 **antes**
> das implementações. Este documento o incorpora por referência.

## Problema

O endpoint `POST /api/v1/webhooks/github` é um stub: devolve 202 e
não faz nada. No desenho de publicação dupla (lumen/gost#63), é ele
quem transforma "checks verdes no GitHub" em "despacho de publish da
dev pro Kombinat" — o GitHub não publica artefato nenhum, só avisa; o
Gossnab é o serviço de porta pública que valida e despacha.

## Desenho (`src/github_webhook.rs`, novo)

### Autenticidade

- `hmac_sha256(secret, body)` sobre a crate `sha2` (HMAC RFC 2104,
  bloco de 64 bytes), e `verify_github_signature(secret, body,
  header)` comparando o header `X-Hub-Signature-256`
  (`sha256=<hex>`) em tempo constante.
- Segredo: env `GOSSNAB_GITHUB_WEBHOOK_SECRET`. Sem segredo
  configurado, o endpoint recusa tudo com 503 (fail-closed);
  assinatura ausente/inválida → 401. Nada é despachado nesses casos.

### Fatos e decisão (puros)

- `parse_check_suite_event(payload) -> Option<CheckSuiteFacts>`:
  extrai `repository.full_name`, dono, nome, `check_suite.head_sha`,
  `conclusion`, `action` e a divergência
  (`head_commit.id` presente e diferente do `head_sha`).
- `decide_publish_dispatch(facts, repo_known, already_dispatched)
  -> PublishDecision`: `Dispatch` só quando **tudo** vale — ação
  `completed`, conclusão `success`, repo catalogado, SHA hex de 40
  caracteres, sem divergência, ainda não despachado. Cada recusa é um
  `IgnoreReason` nomeado: `NotCompleted`, `NotGreen`, `UnknownRepo`,
  `InvalidSha`, `DivergentSha`, `AlreadyDispatched`.

### Despacho (exatamente um por repo+SHA)

- `process_github_event(state, facts) -> PublishDecision`: resolve
  `repo_known` (catálogo persistido: slug ou nome) e
  `already_dispatched` (`Database::dispatch_exists(app, kind,
  version)` — consulta exata nova no `db.rs`), decide e, no
  `Dispatch`, chama o `enqueue_and_spawn_kn` existente com
  `kind = "publish-dev"`, `channel = "dev"`, `app = <nome do repo>`,
  `version = <SHA>` e os argumentos do contrato:
  `kn publish crate --repo <dono/nome> --sha <sha40>`
  (`kn_args_for_publish`).

### Handler

`post_github_webhook` deixa de ser stub: lê o corpo bruto e os
headers, delega a `handle_github_webhook(state, secret, event,
signature, body) -> (StatusCode, PublishDecision-ish)` — 503 sem
segredo, 401 assinatura inválida, 400 JSON inválido, 202 para todo o
resto (evento ignorado ou despacho feito; a decisão é logada).
Evento diferente de `check_suite` → 202 ignorado.

### Webhook perdido: reconciliação por polling

- `fetch_check_suites(owner, repo)`: consulta
  `GET https://api.github.com/repos/<dono>/<repo>/check-suites`
  (token opcional via env `GITHUB_TOKEN`) e devolve os fatos das
  suítes recentes no mesmo formato do webhook.
- `run_github_reconcile_tick(state)`: para cada repo catalogado,
  busca as suítes e aplica `process_github_event` a cada uma — a
  **mesma** decisão e a **mesma** idempotência do webhook. Erro num
  repo é logado e não derruba os demais.
- Amarração: laço próprio no `server_cli` ao lado do laço de
  reconciliação de CI, com intervalo longo (600 s) — webhook
  gerencia o estado, polling só reconcilia, com orçamento de carga.

### Dependência nova

`sha2 = "0.11"` entra como dependência direta (já está no
`Cargo.lock` como transitiva, mesma versão) — é a peça que falta
para o HMAC; a construção HMAC em si é local e testada contra o
vetor público documentado pelo GitHub.

## Testes (`tests/github_webhook_test.rs`)

1. HMAC confere com o vetor do GitHub (segredo e corpo documentados);
   assinatura válida passa, corpo adulterado falha, header ausente
   ou malformado falha.
2. Parse: payload `check_suite` completo vira fatos; payload com
   `head_commit.id` divergente marca divergência; payload sem
   `check_suite` → `None`.
3. Matriz da decisão: verde+catalogado+novo → `Dispatch` com os
   argumentos exatos do contrato; conclusão vermelha → `NotGreen`;
   ação não-`completed` → `NotCompleted`; repo desconhecido →
   `UnknownRepo`; SHA curto → `InvalidSha`; divergente →
   `DivergentSha`; já despachado → `AlreadyDispatched`.
4. Ponta a ponta com estado e banco temporários: evento verde gera
   **exatamente um** dispatch `publish-dev` com `version = SHA` e o
   comando do contrato; o mesmo evento de novo não gera o segundo;
   conclusão vermelha e repo desconhecido não geram nenhum.
5. `handle_github_webhook`: sem segredo → 503; assinatura errada →
   401; JSON inválido → 400; evento de outro tipo → 202 sem
   despacho.
