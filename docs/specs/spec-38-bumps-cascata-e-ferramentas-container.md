# Spec #38 — Roteamento de Bumps para `kn cascade` e Toolchain no Container `gossnabd`

## Contexto e Objetivo
Integrar o `gossnabd` ao motor `kn cascade` do Kombinat para que versões **taggeadas (estáveis)** de crates Cargo, normas/perfis GOST e ferramentas de CI (`cccp`, `lunokhod`, `gossnab`) disparem bumps automáticos visíveis na aba **Bumps & Cascata** do painel web.

## Árvore de Decisões (para a Natasha)
- **`cargo` + `rustc` copiados do estágio `builder` (`rust:alpine`):** o `cargo` empacotado no `alpine:3.20` não suporta `edition = "2024"`, usado em `kombinat` e outros repos. Copiar do estágio `builder` garante compatibilidade total para `cargo update -p <pkg>`.
- **`cccp` e `git` no container:** necessários para `kn cascade --kind gost` clonar em `/tmp`, atualizar `GOSTVER`, rodar `cccp repo assemble` (recompilando `.gost/GOST.md`) e dar push `chore(gost)` direto na `main`.
- **Somente versões taggeadas (estáveis):** `is_tagged_stable_version` bloqueia qualquer `-dev`, `nightly`, `-rc` ou metadata `+...` antes mesmo de enfileirar bump no `gossnabd`.
