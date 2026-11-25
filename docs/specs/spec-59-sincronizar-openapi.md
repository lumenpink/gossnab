# Especificação Técnica — Ticket #59
## Sincronização de `docs/openapi.yaml` com `GET /api/v1/ci/runs`

### 1. Contexto e Problema
A adição de `GET /api/v1/ci/runs` (`CiRunEntry`, `CiRunsResponse`) em `ApiDoc` exigia a atualização do artefato versionado `docs/openapi.yaml`, causando falha no teste `test_openapi_schema_generation_and_export` na esteira do `gossnab`.

### 2. Árvore de Decisões (Registro para a Natasha)
- **Decisão: Regenerar `docs/openapi.yaml` com `cargo run --example export_openapi`**
  - *Alternativa descartada:* Editar manualmente `docs/openapi.yaml`.
  - *Motivo:* O teste `openapi_conformance_test` exige paridade byte-a-byte com a saída de `gossnab::openapi_yaml()`.

### 3. Critérios de Aceite
- [x] `openapi_conformance_test` aprovado (2/2).
- [x] `cccp check --strict` aprovado (24/24).
