# Especificação Técnica — Ticket #56
## Coletor de Lixo (Retenção) para Versões `nightly` Antigas na Gambi

### 1. Contexto e Problema
Quando um delivery falha e é posteriormente superado por uma versão mais nova, ou quando a purga de `site.tar.gz` é adiada para o sucesso do ciclo, pacotes `generic` `nightly` antigos/abandonados podem permanecer acumulados na Gambi indefinidamente.

### 2. Árvore de Decisões (Registro para a Natasha)
- **Decisão: Política de retenção na convergência mantendo as últimas `N = 2` versões `nightly` por pacote `generic`**
  - Implementada função pura `select_obsolete_nightly_packages_to_purge(packages, existing_dispatches, keep_latest)` em `src/convergence.rs`.
  - Critérios estritos para eleger uma versão para purga:
    1. `pkg_type == "generic"` e versão `nightly` (`contains("dev") || contains("nightly")`). Pacotes `stable` e `cargo` nunca são purgados automaticamente.
    2. O aplicativo já possui ao menos um dispatch `success` em `existing_dispatches` (garantindo que nunca apagaremos um pacote antes de haver uma entrega bem-sucedida mais recente).
    3. Agrupado por `pkg.name`, ordenado de mais recente para mais antigo por `created_at`: preserva as `keep_latest` (`2`) versões mais novas e marca apenas as excedentes (que não sejam a própria versão de um dispatch `success` mais recente) para exclusão via `DELETE /api/v1/packages/{owner}/generic/{name}/{version}` na Gambi.
  - *Alternativa descartada:* Purgar imediatamente após falha ou por TTL cego sem checar sucesso.
  - *Motivo:* Purgar sem sucesso prévio poderia apagar a única versão funcionando; manter `keep_latest = 2` preserva margem para rollback rápido e evita acúmulo infinito na Gambi.

### 3. Critérios de Aceite
- [x] `select_obsolete_nightly_packages_to_purge` preserva versões estáveis, preserva as `N` mais recentes e seleciona apenas `nightly` excedentes após sucesso confirmado.
- [x] `reconcile_forge_packages` executa a purga dos pacotes selecionados via `ForgeClient::delete_package`.
- [x] Testes aprovados (`convergence_reconcile_test`, `cccp check --strict`).
