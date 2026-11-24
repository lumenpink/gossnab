# Spec #48: Cancelamento Automático de Runs Obsoletas na Mesma Branch

## 1. Contexto e Motivação
No ecossistema de desenvolvimento contínuo (GOST DD-TDD), cada fase de ticket gera commits sucessivos na mesma branch de trabalho (`feat/*` ou `fix/*`).

Como o runner de CI/CD (`baquara-runner`) opera com capacidade serial (1 job por vez), pushes rápidos em sequência acabam enfileirando múltiplas execuções redundantes para a mesma branch. Isso acarreta:
- Monopolização do runner por pipelines cujo resultado já foi tornado obsoleto por um commit posterior.
- Desperdício de ciclos de CPU, I/O e energia na máquina de desenvolvimento.
- Atraso na entrega e validação do commit mais recente.

Esta especificação define o mecanismo de **debounce / auto-cancellation de runs obsoletas** no Gossnab.

## 2. Escopo
- **Módulo `forges.rs`:**
  - Implementar método `cancel_action_run(&self, info: &RepoForgeInfo, run_id: u64) -> Result<(), String>`.
  - Suporte à API Forgejo (`POST /api/v1/repos/{owner}/{repo}/actions/runs/{run_id}/cancel`, respondendo HTTP 204).
  - Suporte à API GitHub (`POST /repos/{owner}/{repo}/actions/runs/{run_id}/cancel`, respondendo HTTP 202).
- **Módulo `lib.rs` / `webhooks`:**
  - Ao receber um evento de `push` via webhook do Forgejo ou GitHub:
    - Identificar o repositório e a branch de destino (`ref`, ex: `refs/heads/feat/...`).
    - Consultar as runs ativas (`waiting`, `running`, `queued`) daquele repositório.
    - Se houver runs pendentes anteriores para a **mesma branch** com SHA diferente do commit atual, disparar o cancelamento dessas runs antigas via `cancel_action_run`.
    - Manter apenas a run correspondente ao commit mais recente.
  - Expor função auxiliar `cancel_obsolete_branch_runs(...)` que pode ser invocada tanto no webhook quanto via rotina de sincronização periódica de fila.
- **Validação Normativa:**
  - Teste unitário e de integração em `tests/auto_cancel_obsolete_runs_test.rs` simulando cenário com múltiplas runs pendentes na mesma branch.
  - Garantir tratamento seguro: nunca cancelar runs de branches diferentes e ignorar erros silenciosamente se a run já tiver sido finalizada (HTTP 204/HTTP 404).

## 3. Plano de Implementação (GOST DD-TDD)
1. **Fase 3 (Spec):** Este documento técnico em `docs/specs/spec-48-cancelamento-runs-obsoletas.md`.
2. **Fase 4 (Red Test):** Teste `tests/auto_cancel_obsolete_runs_test.rs` esperando cancelamento de runs redundantes.
3. **Fase 5 (Green Implement):** Implementar `cancel_action_run` em `forges.rs` e lógica em `lib.rs`.
4. **Fase 6 (Refactor):** Limpeza e zero warnings.
5. **Fase 7 (Mutation):** N/A.
6. **Fase 8 (Quality Gate):** `cargo test`, `cargo clippy`, `cargo fmt`, `cccp check --strict`.
7. **Fase 9 (Finish):** Fechamento e merge com laudo.

## 4. Árvore de Decisão e Guardiã da Natasha
- **Por que cancelar apenas runs com SHA diferente da mesma branch?** Natasha precisa de previsibilidade: se o push for o mesmo commit ou se um rerun for solicitado intencionalmente, a run ativa não deve ser abortada. O cancelamento aplica-se exclusivamente a execuções superadas por commits mais novos.
- **Por que considerar tanto `waiting`/`queued` quanto `running`?** Em runners seriais, quando um novo commit chega, o job em execução muitas vezes já está testando um código ultrapassado. No entanto, cancelar `waiting` é prioritário (evita ocupar a fila), e cancelar `running` libera o runner imediatamente para o código novo. Ambas as situações são suportadas pelo endpoint `/cancel` da forja.
- **Alternativa descartada:** Configurar `concurrency.cancel-in-progress: true` no workflow YAML de cada repositório. Descartado porque:
  1. O Forgejo/Gitea Actions implementa o parser de `concurrency` de forma parcial e inconsistente em algumas versões.
  2. Exigiria alterar os workflows de dezenas de repositórios mantidos individualmente.
  3. Centralizar no Gossnab garante controle unificado e observabilidade imediata no dashboard.

## 5. Laudo de Validação Normativa (Fase 8)
- **Data da Validação:** 2026-11-24
- **Branch:** `feat/48-cancelamento-automatico-de-runs-obsoletas-na-mesma-branch`
- **Resultados dos Testes e Quality Gate:**
  - `cargo fmt --check`: 100% de conformidade com formatação canônica.
  - `cargo clippy --all-targets -- -D warnings`: Aprovado com 0 avisos / 0 erros.
  - `cargo test`: 18 suítes de teste executadas com sucesso (incluindo o novo teste unitário `tests/auto_cancel_obsolete_runs_test.rs`).
  - `cccp check --strict`: 24/24 verificações aprovadas (100% de conformidade normativa).
- **Conclusão:** O mecanismo de auto-cancellation de runs obsoletas para a mesma branch está validado e pronto para integração.


