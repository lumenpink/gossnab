# Spec #46: Aceitar Ação 'created' para Pacotes Cargo no Webhook do Forgejo

## 1. Contexto e Motivação
O endpoint de webhooks do Forgejo (`/api/v1/webhooks/forgejo`) continha uma salvaguarda que descartava qualquer evento de pacote com ação `action == "created"`, assumindo que a forja sempre emitiria uma ação subsequente `published` quando os arquivos estivessem prontos.

Contudo, a auditoria dos logs em produção revelou uma assimetria fundamental no comportamento do Forgejo:
- **Pacotes Generic e Container:** O upload ocorre em múltiplos passos HTTP, emitindo `created` na inicialização do pacote e `published` na finalização dos arquivos.
- **Pacotes Cargo (`cargo publish`):** A publicação de uma crate é atômica no registry do Cargo. A Forgejo emite exclusivamente `action: "created"`, sem qualquer emissão posterior de `published`.

Como consequência, todas as publicações de crates de bibliotecas (`joaju-table`, `joaju-markdown`, etc.) estavam sendo silenciosamente descartadas pelo filtro de entrada, impedindo o disparo automático do `kn cascade`.

## 2. Escopo
- Extrair `pkg_type` antes de avaliar a ação `created`.
- Permitir que eventos com `action == "created"` sejam processados normalmente quando `pkg_type.eq_ignore_ascii_case("cargo")`.
- Manter o descarte de `action == "created"` para pacotes `generic` ou `container` para evitar race conditions antes da conclusão do upload de binários.
- Adicionar teste automatizado cobrindo a recepção de `action == "created"` com tipo `cargo`.
- Validar suíte de testes (`cargo test`) e conformidade normativa (`cccp check --strict`).

## 3. Plano de Implementação (GOST DD-TDD)
1. **Fase 3 (Spec):** Este documento técnico.
2. **Fase 4 (Red Test):** Teste em `tests/cd_dashboard_and_logs_test.rs` simulando webhook com `action: "created"` e `type: "cargo"` (falha comprovada).
3. **Fase 5 (Green Implement):** Ajuste da condicional em `src/lib.rs`.
4. **Fase 6 (Refactor):** Limpeza e verificação de clippy.
5. **Fase 7 (Mutation):** N/A.
6. **Fase 8 (Quality Gate):** `cargo test`, `cargo clippy`, `cccp check --strict`.
7. **Fase 9 (Finish):** Fechamento e rollout da nova imagem.

## 4. Árvore de Decisão e Guardiã da Natasha
- **Por que diferenciar por `pkg_type`?** Natasha precisa saber que o Forgejo implementa protocolos de pacotes heterogêneos. Tratar todos os pacotes com a mesma máquina de estados de Generic Packages silenciava o Cargo Registry. A diferenciação explícita preserva a segurança para generic packages enquanto reativa a automação para crates Cargo.
- **Alternativa descartada:** Remover o filtro de `created` para todos os pacotes. Rejeitado porque reintroduziria race conditions em `kn delivery` de binários genéricos antes da finalização do upload.

## 5. Resultados e Validação
- **cargo test:** 16 suítes de testes aprovadas (100%).
- **cargo clippy:** zero erros com `--all-targets -- -D warnings`.
- **cccp check --strict:** 24/24 PASS (100% de conformidade normativa).
- **Status final:** Aprovado para merge na branch principal e rollout no obizero.
