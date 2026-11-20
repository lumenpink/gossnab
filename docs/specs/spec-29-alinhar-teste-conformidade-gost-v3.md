# Especificação do Ticket #29: Alinhar Teste de Conformidade com Padrão .gost da Norma v3

## 1. Contexto e Motivação
Na migração para a metanorma GOST v3.0.0 e perfil Lilya 2.1.0, o diretório legado `.rules/` foi integralmente purgado e substituído pela pasta canônica `.gost/`, contendo `GOST.md`, `rules.toml`, `delivery.toml` e `metadata.json`.
Contudo, o teste de integração `tests/gost_v3_profile_conformance_test.rs` ainda continha asserções exigindo a existência de `.rules/profile.toml` e `.rules/rules.toml`, provocando pânico e falha do job de CI no Forgejo Actions.

## 2. Requisitos da Correção
1. Atualizar `tests/gost_v3_profile_conformance_test.rs`:
   - Assegurar que tanto `GOSTVER` quanto o diretório `.rules/` estejam definitivamente ausentes (purgados).
   - Validar que o catálogo de regras declarativas `.gost/rules.toml` existe e contém declarações `[rules.]`.
   - Validar que `.gost/GOST.md` existe e referencia a árvore de herança de perfis (`kollontai` e `lilya`).
   - Manter as asserções de `.gost/metadata.json` (`slug: gossnab`).
2. O teste `cargo test --test gost_v3_profile_conformance_test` deve passar com 100% de sucesso.

## 3. Árvore de Decisões e Registro Arquitetural (para a Natasha)
1. **Remoção de `.rules/profile.toml` do Teste:**
   - *Contexto:* O perfil Lilya 2.1.0 e o maestro `cccp` consolidaram as regras diretamente em `.gost/rules.toml`.
   - *Decisão:* Substituir os testes de `.rules/profile.toml` por checagens de `.gost/rules.toml` e `.gost/GOST.md`.
