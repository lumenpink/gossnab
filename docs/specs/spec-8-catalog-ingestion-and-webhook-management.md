# Especificação Técnica: Ingestão de Catálogo e Gestão de Webhooks (Ticket #8)

## 1. Contexto e Motivação
Atualmente, o CCCP atua como editor local de um arquivo estático `catalog.json` e tenta interagir diretamente com a API do Forgejo para verificar webhooks e manipular repositórios. Essa arquitetura fragmenta o estado, exige tokens de administração em máquinas locais de desenvolvimento e gera concorrência no arquivo de catálogo.

O Gossnab, como Órgão Central de Abastecimento e Fonte Única da Verdade (SSOT) do ecossistema, passa a custodiar o catálogo dinâmico de repositórios e a gerenciar os webhooks de cada projeto de forma centralizada e idempotente.

## 2. Decisões Arquiteturais e Alternativas Descartadas (Para a Natasha)
- **Ingestão e Servidão Centralizada do Catálogo (`/api/v1/catalog`):**
  - *Decisão:* O Gossnab mantém os repositórios do ecossistema em seu estado dinâmico (`AppState`), com suporte à ingestão inicial (*seed*) de arquivos `catalog.json` e atualização via `POST /api/v1/catalog/ingest`.
  - *Alternativa descartada:* Manter o arquivo `catalog.json` editável localmente em cada repositório ou no `$HOME`. Descartada porque causava conflito de merge contínuo entre máquinas e nós.
- **Gestão de Webhooks por Repositório (`/api/v1/repos/{owner}/{repo}/hooks`):**
  - *Decisão:* O cadastro de webhooks é feito por repositório pelo próprio Gossnab (que detém o token da forja `gambi.2lp.in`). Ele aponta os hooks de cada projeto para o seu endpoint canônico `/api/v1/webhooks/forgejo`.
  - *Alternativa descartada:* Webhook global da forja. Descartada pois misturava tráfego de todos os projetos, dificultando controle fino e auditoria isolada de entregas.
- **Health Check do Repositório (`/api/v1/repos/{owner}/{repo}/health`):**
  - *Decisão:* Expor endpoint de diagnóstico informando se o repositório está catalogado, se os webhooks estão ativos e se há pendências.
  - *Alternativa descartada:* Fazer o CCCP chamar a API do Forgejo durante o `cccp check`. Descartada pois quebrava execuções offline e exigia tokens privilegiados no desenvolvedor.

## 3. Plano de Fases (DD-TDD)
- **Fase 4 (Red Test):** Testes em `tests/catalog_and_webhooks_management_test.rs` validando ingestão de repositórios, consulta a `GET /api/v1/catalog`, cadastro de webhook via `POST /api/v1/repos/{owner}/{repo}/hooks` e verificação via `GET /api/v1/repos/{owner}/{repo}/health`.
- **Fase 5 (Green Implement):** Implementar modelos de `RepoEntry`, endpoints de catálogo e hooks em `src/lib.rs` e `src/models.rs`.
- **Fase 7 (Mutation Test):** Testes de mutação garantindo que falhas de token ou parâmetros inválidos retornem erros HTTP apropriados (400/404) e não corrompam o estado.
- **Fase 8 (Quality Gate):** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` e execução de toda a suíte de testes.
- **Fase 9 (Close):** Laudo de fechamento e merge na `main`.
