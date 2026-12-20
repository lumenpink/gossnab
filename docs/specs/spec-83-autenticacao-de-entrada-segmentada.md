# Spec 83 — Autenticação de entrada segmentada (Authelia, tokens de serviço e segredo de webhook)

> Ticket: gossnab#83 (parte do ticketzão gossnab#77)
> Lado do proxy: lumen/tulipa-infra#142 (fechado em 2026-12-15) — o Caddy
> remove `Remote-*` do cliente e injeta os dele após o `forward_auth` da
> Authelia; tokens de serviço usam obrigatoriamente o prefixo `goss_svc_`.
> Emissão do token da Blau: gossnab#84 (dependente deste).

## Problema

O router (`app_router_with_state`, `src/lib.rs`) não tinha nenhuma
autenticação de entrada: dashboard, leituras da API, `retry`,
`catalog/ingest`, `convergence/reconcile`, `events/deployment` e o
webhook do Forgejo estavam abertos a quem alcançasse a porta. Só o
webhook do GitHub verificava assinatura (HMAC, fail-closed). O serviço
vive na tailnet, mas a postura é paranoica (decisão da Lumen).

## Desenho: segmentos de acesso

Toda rota do router pertence a exatamente um segmento. A matriz abaixo
é a fonte da verdade e é espelhada em código (`src/auth.rs`,
`ROUTE_SEGMENTS`); rota sem segmento definido **não é servida**
(fail-closed: o middleware responde 404 antes do handler).

| Segmento | Quem autentica | Credencial |
|---|---|---|
| `public` | ninguém | — |
| `read` | humana via Authelia **ou** token de serviço | proxy confiável + `Remote-User`, ou Bearer com escopo `read` |
| `admin` | humana via Authelia **ou** token de serviço | proxy confiável + `Remote-User`, ou Bearer com escopo `admin` |
| `deploy` | máquina (Kombinat) | Bearer com escopo `write` — **sem** via humana |
| `webhook-forgejo` | máquina (Forgejo) | HMAC-SHA256 do corpo, segredo compartilhado |
| `webhook-github` | máquina (GitHub) | HMAC-SHA256 (`X-Hub-Signature-256`), como já existia |
| `webhook-sourcehut` | — | sem esquema de segredo: com a autenticação armada, responde 503 (fail-closed) |

Escopos de token: `read`, `write`, `admin`. `admin` implica `read` e
`write` na conferência de escopo.

### Matriz rota → segmento

| Método | Rota | Segmento |
|---|---|---|
| GET | `/healthz` | public |
| GET | `/api/v1/apps/:slug/update` | public |
| GET | `/` | read |
| GET | `/swagger-ui/*`, `/api/v1/openapi.json`, `/api/v1/openapi.yaml` | read |
| GET | `/api/v1/queue` | read |
| GET | `/api/v1/ci/runs` | read |
| GET | `/api/v1/dispatches` | read |
| GET | `/api/v1/dispatches/summary` | read |
| GET | `/api/v1/dispatches/:id` | read |
| GET | `/api/v1/artifacts/pending-cd` | read |
| GET | `/api/v1/catalog` | read |
| GET | `/api/v1/repos/:owner/:repo/health` | read |
| POST | `/api/v1/dispatches/:id/retry` | admin |
| POST | `/api/v1/catalog/ingest` | admin |
| POST | `/api/v1/convergence/reconcile` | admin |
| POST | `/api/v1/repos/:owner/:repo/hooks` | admin |
| POST | `/api/v1/events/deployment` | deploy |
| POST | `/api/v1/webhooks/forgejo` | webhook-forgejo |
| POST | `/api/v1/webhooks/github` | webhook-github |
| POST | `/api/v1/webhooks/github/recover` | admin (gossnab#111 — disparo por recuperação do manifesto publicado) |
| POST | `/api/v1/webhooks/sourcehut` | webhook-sourcehut |

`HEAD` segue o segmento do `GET` correspondente (o axum serve `HEAD`
nas rotas `GET`).

## Como o servidor reconhece "veio do proxy confiável"

`Remote-User`/`Remote-Groups` só são honrados quando a requisição
traz o header `X-Gossnab-Proxy-Secret` com o segredo compartilhado
entre o Caddy e o gossnabd (comparação em tempo constante). Sem esse
header — ou com valor errado — os headers `Remote-*` são tratados
como forjados e descartados: requisição direta com `Remote-User`
recebe 401 nas rotas protegidas. O segredo chega ao gossnabd só por
ambiente (`GOSSNAB_PROXY_SECRET`), nunca pelo repositório; o lado do
Caddy (injetar o header após o `forward_auth`) é contrato de infra
registrado a partir desta spec.

## Token de serviço

- Formato: `goss_svc_<segredo>` — o prefixo `goss_svc_` é obrigatório
  (contrato do tulipa-infra#142); token sem o prefixo é rejeitado
  antes da conferência de hash.
- Verificação própria por hash: o servidor guarda apenas o SHA-256
  (hex) de cada token; o token apresentado é hasheado e comparado em
  tempo constante contra os hashes configurados.
- Configuração por ambiente, `GOSSNAB_SERVICE_TOKENS`, entradas
  separadas por `;`, cada uma `nome:sha256hex:escopo1,escopo2`.
  Nenhum valor de token vive no repositório, em ticket ou em log.
- Este ticket entrega o middleware e a matriz; a emissão de tokens
  reais é do #84.

## Webhook do Forgejo

O handler passa a receber o corpo bruto e verifica o HMAC-SHA256 do
corpo com o segredo compartilhado (`GOSSNAB_FORGEJO_WEBHOOK_SECRET`),
aceito nos headers `X-Forgejo-Signature` ou `X-Gitea-Signature`
(hex minúsculo, comparação em tempo constante) — mesmo esquema do
webhook do GitHub. Sem segredo configurado com a autenticação armada:
503 (fail-closed). Assinatura ausente ou inválida: 401, sem fallback
anônimo. Assinatura válida: fluxo normal do handler (202).

## Armar a autenticação (contrato de configuração)

`AuthConfig::from_env` lê `GOSSNAB_PROXY_SECRET`,
`GOSSNAB_SERVICE_TOKENS`, `GOSSNAB_FORGEJO_WEBHOOK_SECRET` e
`GOSSNAB_GITHUB_WEBHOOK_SECRET`:

- **Nenhuma** definida → autenticação desarmada (comportamento
  histórico; o daemon registra aviso ruidoso na subida). É o modo dos
  testes e do uso local da biblioteca.
- **Parte** definida → erro fatal de configuração na subida do
  daemon (`ERR_AUTH_CONFIG`), com a lista do que falta: configuração
  parcial é defeito, não degradação silenciosa (fail-fast, GOST §2.3).
- **Todas** definidas e válidas → autenticação armada; o middleware
  passa a exigir credencial por segmento.

A configuração vive em `AppState.auth`; `Default` é desarmada e o
daemon (`server_cli`) é quem arma via `from_env`.

## Testes (aceite do ticket)

Suíte nova `tests/auth_segments_test.rs`, com `AuthConfig` de teste
explícita no estado (sem depender de ambiente):

- sem credencial → 401 em rota `read`, `admin` e `deploy`;
- `Remote-User` forjado direto (sem segredo do proxy) → 401;
- via proxy confiável (segredo certo + `Remote-User`) → 200;
- token com escopo insuficiente → 401; com escopo certo → 200/202;
- token sem prefixo `goss_svc_` → 401;
- webhook Forgejo sem/com segredo errado → 401; com segredo certo → 202;
- `/healthz` e `/apps/:slug/update` → 200 sem auth;
- rota fora da matriz → 404 (não servida).
