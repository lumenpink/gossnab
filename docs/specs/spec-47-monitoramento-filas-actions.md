# Spec #47: Monitoramento e Observabilidade das Filas de Actions das Forjas

## 1. Contexto e Motivação
O Gossnab orquestra o ciclo de entrega contínua (CD) e automação em cascata (`kn cascade`), mas até então dependia passivamente da recepção de webhooks para rastrear execuções.

Contudo, forjas baseadas em Forgejo (como a Gambi) e Gitea **não possuem** webhooks para o ciclo de vida de Actions (`workflow_run` ou `workflow_job`), eventos que só existem nativamente no GitHub. Consequentemente, o Gossnab ficava completamente cego sobre:
- O estado de ocupação do runner serial (`baquara-runner`).
- Quais workflows estão atualmente em execução (`running`) ou represados em espera (`waiting`).
- Por que disparos em cascata ou entregas demoram para ser concluídos quando há pipelines extensos na fila.

Esta especificação estabelece o mecanismo ativo de monitoramento de filas via API REST das forjas, sincronizando o estado com o endpoint `/api/v1/queue` e o painel de controle visual.

## 2. Escopo
- **Módulo `forges.rs`:**
  - Definir estrutura `ForgeActionRun` contendo `id`, `title`, `status`, `event`, `head_branch`, `head_sha`, `html_url`, `created_at`, `updated_at`.
  - Implementar método `fetch_actions_runs(&self, info: &RepoForgeInfo, status_filter: Option<&str>, limit: usize) -> Result<Vec<ForgeActionRun>, String>` compatível com Forgejo (`/api/v1/repos/{owner}/{repo}/actions/runs`) e GitHub (`/repos/{owner}/{repo}/actions/runs`).
  - Implementar parser tolerante a variações estruturais entre forjas.
- **Módulo `lib.rs` / `models.rs`:**
  - Sincronizar runs ativas (`waiting`, `running`) de repositórios do catálogo ou com atividade recente em `state.active_jobs`.
  - Expor a telemetria atualizada em `GET /api/v1/queue` com contagem e lista ordenada de itens.
- **Painel de Controle (`src/ui/dashboard.html`):**
  - Adicionar aba "Fila de Actions (CI/CD)" com atualização automática em tempo real (intervalo de 5s).
  - Exibir tabela com repositório/app, ID do workflow/run, branch, commit SHA abreviado, status com cores distintivas (`running` em azul, `waiting` em amarelo) e link direto para a forja.
- **Validação Normativa:**
  - Testes automatizados cobrindo parsing de runs de actions da forja e a resposta do endpoint `/api/v1/queue`.
  - Suíte completa `cargo test`, linter `cargo clippy --all-targets -- -D warnings` e conformidade `cccp check --strict`.

## 3. Plano de Implementação (GOST DD-TDD)
1. **Fase 3 (Spec):** Este documento técnico.
2. **Fase 4 (Red Test):** Criação de teste de integração em `tests/queue_actions_monitor_test.rs` verificando o cliente de actions da forja e a rota `/api/v1/queue` com dados de actions.
3. **Fase 5 (Green Implement):** Implementação em `forges.rs`, integração em `lib.rs` e visualização em `dashboard.html`.
4. **Fase 6 (Refactor):** Otimização de concorrência e zero warnings.
5. **Fase 7 (Mutation):** N/A (integração de API e UI).
6. **Fase 8 (Quality Gate):** `cargo test`, `cargo clippy`, `cargo fmt`, `cccp check --strict`.
7. **Fase 9 (Finish):** Laudo e fechamento do ticket.

## 4. Árvore de Decisão e Guardiã da Natasha
- **Por que consulta ativa à API REST em vez de esperar por webhooks?** Natasha precisa saber que o Forgejo não suporta saída de webhooks para Actions. Esperar por webhooks resultaria em um painel perpetuamente vazio para todos os repositórios hospedados na Gambi.
- **Por que reaproveitar o contrato de `QueueItem` existente?** O Gossnab já declarava o schema `QueueItem` e `QueueResponse` em sua especificação OpenAPI. Mapear as `ForgeActionRun` diretamente para este modelo evita quebrar clientes de API existentes e unifica a semântica de fila entre forjas heterogêneas.
- **Alternativa descartada:** Acessar o socket do Docker local do runner (`/var/run/docker.sock`). Descartado sumariamente por violar o isolamento de privilégios e a portabilidade de nós remotos. Natasha poderá mover o Gossnab ou os runners para nós distintos sem qualquer acoplamento de infraestrutura.

## 5. Laudo de Validação Normativa (Fase 8)
- **Data da Validação:** 2026-11-24
- **Branch:** `feat/47-monitoramento-e-observabilidade-das-filas-de-actions-das-forjas`
- **Resultados dos Testes e Quality Gate:**
  - `cargo fmt --check`: 100% em conformidade com o estilo oficial.
  - `cargo clippy --all-targets -- -D warnings`: Aprovado com 0 avisos / 0 erros.
  - `cargo test`: 17 suítes de teste executadas com sucesso, incluindo os novos testes unitários e de integração em `tests/queue_actions_monitor_test.rs` (2 testes específicos aprovados: parsing de payload de actions da forja e consolidação do endpoint `/api/v1/queue`).
  - `cccp check --strict`: 24/24 verificações aprovadas (100% de compliance normativa).
- **Conclusão:** O ciclo de monitoramento e visualização de filas de Actions atende plenamente aos critérios de aceitação e está pronto para integração.


