# Spec #62 — Limitar retries e ignorar nightlies obsoletas na reconciliação

- **Ticket:** `#62`
- **Escopo:** `src/convergence.rs`, `tests/convergence_reconcile_test.rs`

## Contexto e Árvore de Decisões
`filter_eligible_packages_to_reconcile` re-enfileirava todas as versões `generic` sem `status == "success"` a cada hora, incluindo versões `nightly` já superadas por builds mais novos (cujos artefatos podem já ter sido purgados) ou versões com falhas permanentes repetidas.
- **Escolha adotada:**
  1. Ignorar versões `nightly` (`dev`/`nightly`) quando existir outro pacote `nightly` do mesmo app com `id` maior (mais recente).
  2. Ignorar qualquer `(app, version)` que já acumule `>= 3` dispatches com `status == "failed"`.
- **Alternativa descartada:** remover manualmente pacotes da forja toda vez que uma build intermediária falha.
