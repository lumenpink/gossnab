# Spec #49: Corrigir Download de Ferramentas no Dockerfile e Suporte a Pacotes Generic

## 1. Contexto e Motivação
A esteira de integração contínua (CI) e o ciclo de entrega de contêineres do Gossnab enfrentavam duas falhas impeditivas:
1. **Falha no Build do Dockerfile:** A imagem do contêiner tentava baixar `kn` e `cccp-linux-amd64` de caminhos inexistentes ou inconsistentes em `https://gambi.2lp.in/api/packages/lumen/generic/...`, falhando com código HTTP 404.
2. **Descarte de Eventos de Pacotes Generic:** O Gossnab descartava webhooks de pacotes com ação `created` assumindo que a forja enviaria um subsequente `published`. Contudo, para pacotes genéricos (`type: generic`, ex: `banca`), o Forgejo emite apenas o evento `created`. Com isso, artefatos gerados pelo CI não disparavam o CD.
3. **Healthcheck Inválido no Docker Compose:** O contêiner estava como `unhealthy` devido ao uso do `wget`, que não existe na imagem base `debian:bookworm-slim`.

Esta especificação define o alinhamento das URLs de artefatos, o tratamento correto de ações de pacotes no webhook e o ajuste do healthcheck.

## 2. Escopo
- **`Dockerfile`:**
  - Ajustar o download das ferramentas no estágio final:
    - `kn`: `https://gambi.2lp.in/api/packages/lumen/generic/kombinat/nightly/kn`
    - `cccp`: `https://gambi.2lp.in/api/packages/lumen/generic/cccp/nightly/cccp`
  - Garantir permissão de execução (`chmod +x`).
- **`src/lib.rs`:**
  - Atualizar a guarda de ações em `post_forgejo_webhook`:
    - Permitir que ações `created` e `published` processem o fluxo para pacotes `cargo` e `generic`.
    - Manter a deduplicação temporal (janela de 15 segundos) para mitigar eventuais disparos em duplicidade.
- **`stacks/gossnab/docker-compose.yml`:**
  - Alterar o comando de healthcheck para `curl -fsSL http://127.0.0.1:8080/healthz || exit 1` (pois `curl` está presente na imagem).
- **Validação:**
  - Testes unitários/integração validando que o webhook processa pacotes genéricos em evento `created`.
  - Quality Gate `cargo fmt`, `cargo clippy`, `cargo test` e `cccp check --strict`.

## 3. Plano de Implementação (GOST DD-TDD)
1. **Fase 3 (Spec):** Esta documentação técnica em `docs/specs/spec-49-corrigir-dockerfile-e-generic-packages.md`.
2. **Fase 4 (Red Test):** Teste em `tests/webhooks_test.rs` verificando aceitação de pacotes genéricos em ação `created`.
3. **Fase 5 (Green Implement):** Ajustar `Dockerfile`, `src/lib.rs` e `stacks/gossnab/docker-compose.yml`.
4. **Fase 6 (Refactor):** Limpeza.
5. **Fase 8 (Quality Gate):** Validação completa.
6. **Fase 9 (Finish):** Fechamento e merge.

## 4. Árvore de Decisão e Guardiã da Natasha
- **Por que unificar o download em `/kn` e `/cccp`?** O registro de pacotes genéricos da Gambi indexa os artefatos pelo nome fornecido no momento do upload. Padronizar como `/kn` e `/cccp` elimina divergências de nomenclatura com sufixos de arquitetura na esteira de automação.
- **Por que aceitar `created` para pacotes genéricos?** No Forgejo, pacotes genéricos enviados via API REST (`PUT /api/packages/{owner}/generic/{name}/{version}/{file}`) disparam apenas o evento `created`. Descartar `created` congelava a entrega de todos os serviços que publicam artefatos compilados genéricos.

## 5. Laudo de Validação Normativa (Fase 8)
- **Data da Validação:** 2026-11-24
- **Branch:** `fix/49-corrigir-download-de-ferramentas-no-dockerfile-e-suporte-a-pacotes-generic`
- **Resultados dos Testes e Quality Gate:**
  - `cargo fmt --check`: 100% aprovado.
  - `cargo clippy --all-targets -- -D warnings`: Aprovado com 0 avisos / 0 erros.
  - `cargo test`: 18 suítes de teste executadas com sucesso, incluindo o novo teste unitário `test_forgejo_webhook_generic_package_created_enqueues_staging`.
  - `cccp check --strict`: 24/24 verificações aprovadas (100% de conformidade normativa).
  - **Docker Compose:** Contêiner `gossnabd` recarregado com healthcheck `curl` funcionando e em estado `healthy`.
  - **Generic Packages da Gambi:** Uploads canônicos de `/kn` e `/cccp` realizados e testados com sucesso via HTTP 200.


