# Especificação Técnica — Ticket #55
## Ignorar Pacotes `container` e Versão `latest` no Webhook e Reconciliador

### 1. Contexto e Problema
Quando uma esteira publica uma imagem Docker com tag `latest` na Gambi (ex.: `resenha:latest`, tipo `container`), o webhook do Forgejo e a rotina de reconciliação eventual (`convergence.rs`) filtram apenas digests `sha256:...` e prefixos internos de CI (`gost-ci-*`, `kaniko-cache`). Como resultado, o `gossnabd` enfileira `kn delivery` para `resenha @ latest`, que tenta baixar binários `latest` do Generic Packages e falha com HTTP 404.

### 2. Árvore de Decisões (Registro para a Natasha)
- **Decisão: Ignorar `pkg_type == "container"` e `version == "latest"` no filtro de elegibilidade**
  - Tanto em `lib.rs` (webhook Forgejo) quanto em `convergence.rs` (`filter_eligible_packages_to_reconcile`), pacotes do tipo `container` ou com versão `latest` devem ser descartados antes de enfileirar qualquer dispatch `cd`.
  - *Alternativa descartada:* Ignorar apenas `version == "latest"`.
  - *Motivo:* Imagens de container podem eventualmente ter tags de versão semântica ou `nightly` que também não correspondem a artefatos do Generic Packages; o `kn delivery` trata frentes declaradas no `delivery.toml` disparadas pelo pacote `generic`/`cargo`, enquanto o deploy de containers é gerido pela própria esteira/docker.

### 3. Critérios de Aceite
- [x] Webhook do Forgejo ignora evento `package` com `type = "container"` ou `version = "latest"`.
- [x] `filter_eligible_packages_to_reconcile` ignora `pkg_type == "container"` e `version == "latest"`.
- [x] Testes unitários e de integração aprovados (`webhooks_test`, `convergence_reconcile_test`, `cccp check --strict`).
