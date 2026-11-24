# Spec #50: Convergência Eventual Periódica de Pacotes e Releases da Forja

## 1. Contexto e Motivação
O Gossnab opera orientado a eventos via webhooks das forjas (Gambi/Forgejo, GitHub). Contudo, em cenários do mundo real:
- Falhas temporárias de rede, reinicializações de contêiner ou picos de carga podem causar perda ou descarte de webhooks.
- Determinados tipos de artefatos ou eventos podem não ter sido processados em tempo hábil.

Para garantir que o ecossistema convirja para o estado desejado mesmo após falhas transitórias, esta especificação introduz um mecanismo de **convergência eventual ativa e periódica** no Gossnab.

## 2. Escopo
- **Módulo `forges.rs`:**
  - Implementar estrutura `ForgePackageItem` e método `fetch_packages(&self, owner: &str, limit: usize) -> Result<Vec<ForgePackageItem>, String>` consultando `/api/v1/packages/{owner}`.
  - Implementar método `fetch_releases(&self, info: &RepoForgeInfo, limit: usize) -> Result<Vec<ForgeReleaseItem>, String>`.
- **Módulo `convergence.rs` / `lib.rs`:**
  - Implementar rotina de reconciliação `reconcile_forge_state(state: &Arc<AppState>, owner: &str) -> Result<ReconciliationReport, String>`.
  - **Critérios de Idempotência e Descarte:**
    1. Para cada pacote ou release encontrado na forja:
       - Verificar no banco SQLite (`dispatches`) se já existe registro com status `success` para a mesma tupla `(app, version, kind)`. Se existir, ignora (idempotência).
       - Verificar se a versão é anterior a uma versão já entregue com sucesso para aquele canal (descarte de artefatos obsoletos).
       - Filtrar e ignorar pacotes internos (ex: `kaniko-cache`, `*-static`, sha256 digests).
    2. Se um pacote elegível ainda não foi despachado, acionar `enqueue_and_spawn_kn(...)` para recuperar a entrega/bump pendente.
  - **Agendamento em Segundo Plano:**
    - Inicializar uma tarefa periódica (`tokio::spawn`) executada em intervalo configurável (padrão: 60 minutos, configurável via `GOSSNAB_CONVERGENCE_INTERVAL_SECS`).
    - Expor endpoint administrativo `POST /api/v1/convergence/reconcile` para acionar a reconciliação manualmente sob demanda.
- **Validação Normativa:**
  - Testes unitários com mock/payloads simulando pacotes já processados e pacotes não processados, garantindo idempotência e descarte de obsoletos.
  - Quality Gate `cargo fmt`, `cargo clippy`, `cargo test` e `cccp check --strict`.

## 3. Plano de Implementação (GOST DD-TDD)
1. **Fase 3 (Spec):** Este documento técnico em `docs/specs/spec-50-convergencia-eventual.md`.
2. **Fase 4 (Red Test):** Teste unitário em `tests/convergence_reconcile_test.rs`.
3. **Fase 5 (Green Implement):** Implementação em `forges.rs`, `convergence.rs`, `lib.rs` e rota REST.
4. **Fase 6 (Refactor):** Otimizações e zero warnings.
5. **Fase 8 (Quality Gate):** Validação dos 24 checks do CCCP e testes completos.
6. **Fase 9 (Finish):** Fechamento e merge com laudo.

## 4. Árvore de Decisão e Guardiã da Natasha
- **Por que reconciliar via API em vez de re-emitir webhooks na forja?** Nem todas as forjas permitem re-emissão em lote de webhooks retroativos e o acesso administrativo a hooks pode ser restrito. A consulta via API REST é universal, idempotente e não polui o log de entregas de hooks da forja.
- **Por que verificar no SQLite `dispatches` antes de enfileirar?** Natasha precisa de garantias contra tempestades de build e deploys duplicados. Ao consultar o histórico persistido, o Gossnab garante que artefatos já entregues no passado nunca sejam reprocessados em loops infinitos.

## 5. Laudo de Validação Normativa (Fase 8)
- **Data da Validação:** 2026-11-24
- **Branch:** `feat/50-convergencia-eventual-periodica-de-pacotes-e-releases-da-forja`
- **Resultados dos Testes e Quality Gate:**
  - `cargo fmt --check`: 100% de conformidade com o estilo oficial.
  - `cargo clippy --all-targets -- -D warnings`: Aprovado com 0 avisos / 0 erros.
  - `cargo test`: 19 suítes de teste executadas com sucesso (incluindo o novo teste unitário `convergence_reconcile_test` e `openapi_conformance_test` sincronizado).
  - `cccp check --strict`: 24/24 verificações aprovadas (100% de conformidade normativa).
  - `docs/openapi.yaml`: Atualizado em estrita paridade com a nova rota `POST /api/v1/convergence/reconcile`.


