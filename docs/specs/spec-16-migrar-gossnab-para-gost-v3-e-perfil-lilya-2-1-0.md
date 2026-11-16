# Especificação Técnica — Ticket #16
# Migração Normativa do Gossnab para Metanorma GOST v3.0.0 e Perfil Lilya v2.1.0

- **Ticket:** #16
- **Tipo:** `chore(profile)`
- **Escopo:** Transição normativa linear do repositório `gossnab`, purga do formato legado `GOSTVER`, adoção do catálogo declarativo `.rules/rules.toml` e declaração canônica em `.rules/profile.toml`.

---

## 1. Contexto & Motivação

O ecossistema Gosplan foi padronizado sob a Metanorma GOST v3.0.0 e o Perfil Lilya v2.1.0, com resolução linear de upgrade sem retrocompatibilidade (Tickets #176 e #177 do `cccp`).
O repositório `gossnab` ainda utiliza o legado `GOSTVER` com GOST v2.0.0 e perfil não-linear `profiles/lumen.md`, resultando em falha imediata na auditoria estrita (`NO-RULES-FOUND`).

A transição deve ser completada sem atalhos ou pontes híbridas:
1. Purgar definitivamente o arquivo `GOSTVER`.
2. Adotar `.rules/profile.toml` como a única Fonte da Verdade (SSOT) de governança.
3. Importar o catálogo declarativo de regras em `.rules/rules.toml` e `.rules/RULES.toml`.
4. Documentar o contrato de transição em `.gost/UPGRADE.md` e metadados em `.gost/metadata.json`.
5. Compilar a especificação formal unificada em `.gost/GOST.md`.

---

## 2. Decisões Arquiteturais (Árvore de Decisão para a Natasha)

- **Por que purgar o `GOSTVER` em vez de mantê-lo como compatibilidade?**
  - *Alternativa descartada:* Manter `GOSTVER` e `.rules/profile.toml` em sincronia dupla.
  - *Motivo do descarte:* Viola o princípio de Unicidade de Interface e Fonte Única da Verdade. Gera drift silencioso caso uma ferramenta atualize um arquivo e ignore o outro. Natasha enfrentaria incerteza sobre qual versão rege as regras do repositório.
- **Por que migrar para o Perfil Lilya v2.1.0?**
  - O Perfil Lilya v2.1.0 incorpora as 24 regras normativas canônicas, auditoria determinística de qualidade e suporte à resolução linear sem fallbacks implícitos.
- **Por que usar `cccp upgrade 2.1.0`?**
  - Garante que a cadeia de migração linear declarada em `UPGRADE.md` seja respeitada e auditada automaticamente.

---

## 3. Critérios de Aceitação

- [x] Arquivo `GOSTVER` completamente removido do repositório.
- [x] Arquivo `.rules/profile.toml` criado contendo `url = "https://lilya.2lp.in/profile.md"` e `version = "2.1.0"`.
- [x] Catálogo declarativo presente em `.rules/rules.toml` e `.rules/RULES.toml`.
- [x] Contrato de upgrade gerado em `.gost/UPGRADE.md` e metadados em `.gost/metadata.json`.
- [x] Auditoria estrita `cccp check --strict` aprovada com 100% de conformidade (24/24 regras).
- [x] Suíte de testes e formatação do repositório íntegras (`cargo fmt --check`, `cargo clippy`, `cargo test`).
