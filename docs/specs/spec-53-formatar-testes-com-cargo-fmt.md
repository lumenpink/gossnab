# Especificação Técnica — Ticket #53

## 1. Problema Identificado
A Run de CI #2483 no Forgejo (Gambi) falhou durante a etapa de `Format Check` (`cargo fmt --check`).
A análise do log indicou discrepâncias nas quebras de linha e ordenação de imports em dois arquivos de testes de integração:
- `tests/convergence_reconcile_test.rs`: Quebras de linha nas declarações literais de vetor e nas asserções de teste.
- `tests/auto_cancel_obsolete_runs_test.rs`: Ordenação alfabética de imports `serde_json::json`.

## 2. Decisão Técnica (Árvore de Decisão para a Natasha)
- **Alternativa Descartada:** Ignorar o passo de checagem ou desativar `cargo fmt --check` no CI.
  - *Motivo do descarte:* O padrão do repositório é rígido e a Natasha precisa de consistência visual absoluta e zero ruído de diff em futuras manutenções.
- **Solução Adotada:** Execução integral de `cargo fmt` nos arquivos afetados e validação preventiva com `cargo fmt --check`, `cargo clippy` e `cargo test` antes de submeter ao upstream.

## 3. Escopo de Mudanças
- `tests/convergence_reconcile_test.rs`: Formatação canônica via `cargo fmt`.
- `tests/auto_cancel_obsolete_runs_test.rs`: Formatação canônica via `cargo fmt`.
- `Cargo.lock`: Atualização do hash de versão de desenvolvimento.
- `docs/specs/spec-53-formatar-testes-com-cargo-fmt.md`: Registro da decisão e do histórico.

## 4. Validação e Critérios de Aceite
- [x] `cargo fmt --check` executado sem nenhum apontamento de erro ou warning.
- [x] Suíte completa de testes unitários e de integração (`cargo test`) aprovada.
- [x] Auditoria de conformidade `cccp check --strict` com índice de 100% (24/24).
