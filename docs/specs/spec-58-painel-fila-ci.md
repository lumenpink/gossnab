# Especificação Técnica — Ticket #58
## Painel Compacto de Fila de CI no Dashboard (`ok`, `running`, `na fila`, `falha`)

### 1. Contexto e Problema
A aba `Fila de CI/Actions` atual do dashboard do `gossnab` consome apenas `state.active_jobs` (`/api/v1/queue`), que só exibe jobs em memória recebidos via webhook enquanto estão ativos (`waiting`/`running`). Ela não reflete o estado real da fila na Gambi nem exibe execuções recentes concluídas (`ok` / `falha`) como a lista de CI da página inicial do Forgejo/Gambi.

### 2. Árvore de Decisões (Registro para a Natasha)
- **Decisão: Endpoint `GET /api/v1/ci/runs` com normalização estrita para 4 estados e cache curto (15s)**
  - `normalize_ci_status(status, conclusion)` mapeia qualquer status/conclusão do Forgejo para exatamente um dos 4 rótulos: `"running"`, `"na fila"`, `"ok"`, `"falha"`.
  - Os runs são buscados dos repositórios do catálogo na Gambi com cache em memória de 15 segundos para evitar rajadas de requests na forja durante o auto-refresh de 5s do dashboard.
  - Ordenação: `"running"` primeiro, depois `"na fila"`, depois os demais (`"ok"`, `"falha"`) por `id` decrescente (mais recentes no topo).
  - *Alternativa descartada:* Depender apenas dos webhooks `workflow_job` para popular `active_jobs`.
  - *Motivo:* Webhooks podem atrasar ou perder estado em restarts do container `gossnabd`, e não preservam o histórico imediato de `ok`/`falha` visível na página inicial da Gambi.

### 3. Critérios de Aceite
- [ ] `GET /api/v1/ci/runs` retorna HTTP 200 com `runs` e contadores (`ok`, `running`, `queued`, `failed`).
- [ ] `normalize_ci_status` mapeia corretamente para `"ok"`, `"running"`, `"na fila"`, `"falha"`.
- [ ] `dashboard.html` consome `/api/v1/ci/runs` na aba de Fila de CI exibindo os 4 estados e link para a Gambi.
- [ ] Testes aprovados (`cd_dashboard_and_logs_test`, `cccp check --strict`).
