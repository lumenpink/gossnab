# Spec #51: Reexecução Manual de Dispatches de CD via Interface Web e API

## 1. Contexto e Motivação
O Gossnab orquestra entregas (`kn delivery`) e propagações em cascata (`kn cascade`). Em operações cotidianas, incidentes transitórios (como oscilação temporária de DNS, lentidão passageira da CDN/R2 ou instabilidade momentânea de conexão) podem marcar um dispatch como `failed`.

Atualmente, recuperar um dispatch com falha exigiria:
- Acessar o terminal e rodar comandos manuais `kn` ou `cccp`.
- Ou refazer um push forçado / novo commit na esteira do projeto, sobrecarregando a fila serial do runner (`baquara-runner`).

Esta especificação define o mecanismo de **reexecução pontual (retry) de dispatches**, tanto via API REST quanto diretamente por meio de ação na interface visual do dashboard.

## 2. Escopo
- **API REST (`src/lib.rs`):**
  - Implementar endpoint `POST /api/v1/dispatches/{id}/retry`:
    - Busca o registro original no banco SQLite de dispatches.
    - Se não existir, retorna `404 Not Found`.
    - Recupera `app`, `version`, `channel`, `kind` e o comando executado.
    - Se for do tipo `cd`: reconstrói ou reaproveita os argumentos para invocar `enqueue_and_spawn_kn(state, app, version, channel, "cd", kn_args)`.
    - Se for do tipo `bump`: enfileira nova execução com os mesmos argumentos.
    - Retorna status `202 Accepted` com novo identificador de dispatch gerado.
- **Interface Web (`src/ui/dashboard.html`):**
  - Na coluna "Ação" da tabela de dispatches:
    - Para qualquer dispatch (ou especialmente com status `failed`), adicionar botão **"Reexecutar"** (ou "Retry") ao lado de "Ver Log".
    - Adicionar função JavaScript `retryDispatch(id)` disparando `fetch('/api/v1/dispatches/' + id + '/retry', { method: 'POST' })`.
    - Exibir toast/notificação visual de despacho aceito e recarregar a lista automaticamente.
- **Validação Normativa:**
  - Teste de integração em `tests/dispatch_retry_test.rs` validando que invocar `/retry` sobre um dispatch existente enfileira um novo job e retorna `202 Accepted`.
  - Paridade de OpenAPI (`docs/openapi.yaml`).
  - Suíte completa de testes, clippy e `cccp check --strict`.

## 3. Plano de Implementação (GOST DD-TDD)
1. **Fase 3 (Spec):** Este documento técnico em `docs/specs/spec-51-reexecucao-manual-dispatches.md`.
2. **Fase 4 (Red Test):** Teste unitário/integração em `tests/dispatch_retry_test.rs`.
3. **Fase 5 (Green Implement):** Implementação da rota `POST /api/v1/dispatches/{id}/retry` e atualização do dashboard HTML.
4. **Fase 6 (Refactor):** Otimizações e paridade de OpenAPI.
5. **Fase 8 (Quality Gate):** Suíte completa de testes, clippy e 24/24 no `cccp check --strict`.
6. **Fase 9 (Finish):** Fechamento e merge com laudo.

## 4. Árvore de Decisão e Guardiã da Natasha
- **Por que gerar um novo `dispatch_id` em vez de mutar o registro antigo?** Natasha precisa de rastreabilidade e auditoria imutável do histórico. Manter a tentativa que falhou e registrar a nova execução garante que saibamos quando o problema inicial ocorreu e quando foi corrigido.
- **Por que permitir retry diretamente pela interface?** Operadoras e mantenedoras não precisam de privilégios de SSH no nó do Gossnab para reexecutar uma entrega que caiu por timeout transitório. Um clique na interface web aciona a mesma infraestrutura hermética do daemon.

## 5. Laudo de Validação Normativa (Fase 8)
- **Data da Validação:** 2026-11-24
- **Branch:** `feat/51-reexecucao-manual-de-dispatches-de-cd-via-interface-web-e-api`
- **Resultados dos Testes e Quality Gate:**
  - `cargo fmt --check`: 100% de conformidade com o estilo oficial.
  - `cargo clippy --all-targets -- -D warnings`: Aprovado com 0 avisos / 0 erros.
  - `cargo test`: 20 suítes de teste executadas com sucesso (incluindo o novo teste unitário `dispatch_retry_test` e `openapi_conformance_test`).
  - `cccp check --strict`: 24/24 verificações aprovadas (100% de conformidade normativa).
  - `docs/openapi.yaml`: Atualizado em estrita paridade com a nova rota `POST /api/v1/dispatches/{id}/retry`.
  - `src/ui/dashboard.html`: Botão "Retry" estilizado adicionado na tabela de dispatches com integração visual e recarregamento automático.


