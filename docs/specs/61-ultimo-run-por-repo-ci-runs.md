# Spec #61 — Considerar apenas o último run por repositório em `/api/v1/ci/runs`

- **Ticket:** `#61`
- **Escopo:** `src/lib.rs`, `tests/cd_dashboard_and_logs_test.rs`

## Contexto e Árvore de Decisões
`collect_ci_runs_parallel` inseria todos os runs retornados pela forja para cada repositório e truncava o resultado em 40 itens após ordenar `falha` antes de `ok`. Com isso, falhas históricas antigas de um mesmo repositório saturavam a lista e zeravam a contagem de `ok`.
- **Escolha adotada:** selecionar apenas o último run (`max_by_key(|r| r.id)`) de cada repositório e ampliar o limite para `100` (cobrindo todos os ~73 repositórios).
- **Alternativa descartada:** manter histórico multi-run por repositório com deduplicação apenas na UI, o que distorceria os contadores da API.
