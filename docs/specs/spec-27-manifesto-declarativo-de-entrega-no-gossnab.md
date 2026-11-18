# Especificação — Ticket #27: Manifesto Declarativo de Entrega no Gossnab

## 1. Contexto e Motivação
O Gossnab opera simultaneamente como:
1. Uma ferramenta de linha de comando (`gn` / `gossnab`) para gestão de tickets, triagem assistida e catálogo.
2. Um daemon de retaguarda (`gossnabd`) que recebe webhooks da forja primária em `gambi.2lp.in` e gerencia o catálogo em tempo real.

O manifesto declarativo `.gost/delivery.toml` deve expressar essas duas frentes de entrega via convenção de presença ativa.

## 2. Escopo Técnico
1. **Declaração do Manifesto `.gost/delivery.toml`:**
   ```toml
   # Manifesto Declarativo de Continuous Deployment (CD) — Gossnab
   [binaries]
   target = "banca"

   [services]
   target = "ssh-docker"
   compose_file = "stacks/gossnab/compose.yaml"
   health_probe = "/api/v1/healthz"
   ```
2. **Validação:**
   - Garantir que o indexador de catálogo (`CatalogEntry`) e o motor de delivery do Kombinat reconheçam as seções `binaries` e `services`.

## 3. Árvore de Decisão Técnica (Natasha)
- **Por que declarar `[binaries]` e `[services]`?**
  Diferente do CCCP (que é apenas CLI), o Gossnab possui um serviço persistente conteinerizado rodando na infraestrutura central e binários distribuídos aos operadores. A presença ativa mapeia precisamente as duas entregas sem overhead.

## 4. Laudo de Resolução (Fase 9)
- **Status:** Concluído com 100% de conformidade GOST.
- **Implementação:** Arquivo `.gost/delivery.toml` com seções `[binaries]` (target `banca`) e `[services]` (target `ssh-docker`, compose `stacks/gossnab/compose.yaml` e probe `/api/v1/healthz`).
- **Validação:** Testes em `tests/delivery_manifest_spec.rs`, conformidade integral de 24 checks no `cccp check --strict`.
