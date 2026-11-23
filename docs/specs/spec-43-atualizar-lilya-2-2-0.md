# Spec #43: Atualizar Perfil Lilya para Versão 2.2.0

## 1. Contexto e Motivação
Com o lançamento do GOST Lilya 2.2.0 e Kollontai 2.2.0, o compilador Rust de referência foi atualizado para rustc >= 1.100.0 e as rotas canônicas de regras foram unificadas. O repositório gossnab precisa atualizar suas definições de governança (.gost/GOST.md e .gost/rules.toml) para herdar as regras e padrões da versão 2.2.0.

## 2. Escopo
- Atualizar referências de `2.1.0` para `2.2.0` em `.gost/GOST.md` e `.gost/rules.toml`.
- Atualizar requisito de compilador Rust para `rustc >= 1.100.0` em `.gost/GOST.md`.
- Validar conformidade estrita com `cccp check --strict`.
- Validar suíte de testes do repositório (`cargo test`).

## 3. Plano de Implementação (GOST DD-TDD)
1. Fase 3: Especificação técnica (este documento).
2. Fase 4: Teste Red (N/A - atualização de governança).
3. Fase 5: Atualização de `.gost/GOST.md` e `.gost/rules.toml`.
4. Fase 6-7: Refatoração e Mutação (N/A).
5. Fase 8: Quality Gate (`cargo test` e `cccp check --strict`).
6. Fase 9: Fechamento do ticket e integração.

## 4. Árvore de Decisão e Guardiã da Natasha
- **Por que atualizar para Lilya 2.2.0?** O gossnab orquestra as dependências e o grafo do ecossistema, sendo essencial manter sua própria governança no mesmo nível das normas canônicas para evitar inconsistências em pipelines de auditoria e cascade.
- **Alternativa descartada:** Manter 2.1.0 causaria divergência com as bibliotecas satélites e alertas em checks estritos.

## 5. Resultados e Validação
- cccp check: 24/24 PASS (100% de conformidade com Lilya 2.2.0).
- cargo test: Todas as 16 suítes de testes unitários e de integração passaram com 100% de sucesso.
