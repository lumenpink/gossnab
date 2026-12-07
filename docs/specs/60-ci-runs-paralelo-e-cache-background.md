# Spec #60 — Paralelizar coleta de `/api/v1/ci/runs` e aquecer cache em background

- **Ticket:** `#60`
- **Escopo:** `src/lib.rs`, `src/forges.rs`, `src/server_cli.rs`, `tests/cd_dashboard_and_logs_test.rs`

## Contexto e Problema
`GET /api/v1/ci/runs` consultava todos os repositórios Gambi (~73) em loop sequencial síncrono com timeout padrão de 10s por requisição, causando timeouts >30s no dashboard e omitindo runs ativos (`waiting`/`running`).

## Árvore de Decisões
1. **Concorrência na coleta (`std::thread::scope` com pool limitado vs `tokio` async client):**
   - *Alternativa descartada:* reescrever `ForgeClient` (`ureq`) para `reqwest` async. Aumentaria o escopo e dependências sem necessidade.
   - *Escolha adotada:* `collect_ci_runs_parallel` usando `std::thread::scope` (até 10 workers simultâneos) com `ForgeClient::with_timeout(Duration::from_secs(4))`.
2. **Cache quente e `stale-while-revalidate`:**
   - *Escolha adotada:* `server_cli.rs` aquece `ci_runs_cache` no startup e atualiza a cada 20s em background via `refresh_ci_runs_cache`. Se `get_ci_runs` receber requisição com cache expirado (>=15s), devolve o cache existente imediatamente e dispara refresh assíncrono em background.

## Critérios de Aceite
- `collect_ci_runs_parallel` executa múltiplas consultas em paralelo, ordena por prioridade (`running`, `na fila`, `falha`, `ok`) e contabiliza os totais corretamente.
- `GET /api/v1/ci/runs` retorna em milissegundos quando o cache está preenchido.

## Evolução `#70` — Eliminação do Polling em Rajada no Forgejo
- **Problema observado:** O loop de 20s em `server_cli.rs` disparava ~83 requisições em rajada a cada 20s contra o Forgejo com timeout de 4s, mantendo o Forgejo em 56–194% de CPU e gerando `500 LoadAttributes: context canceled`.
- **Decisão adotada:**
  1. `server_cli.rs` realiza apenas o aquecimento inicial no startup; o ciclo de manutenção (60s) **não** varre todos os repositórios quando o sistema está ocioso — só consulta repositórios marcados como *dirty* por webhooks (`ci_runs_dirty_repos`) ou que possuam runs em `running`/`na fila` no cache (`select_repos_for_ci_refresh`).
  2. `GET /api/v1/ci/runs` usa TTL longo (`300s`) para refresh completo em background quando o cache já existe, evitando rajadas sob demanda.
  3. Timeout de `ForgeClient` ajustado para `10s` em `refresh_ci_runs_cache` para não cancelar consultas legítimas do Forgejo.
- **Alternativas descartadas:**
  - *Apenas aumentar o intervalo de 20s para 60s mantendo varredura completa:* descartada por manter rajadas periódicas de ~80 requisições mesmo sem nenhuma atividade de CI.
  - *Remover `/api/v1/ci/runs`:* descartada porque o painel (`dashboard.html`) consome o endpoint.
