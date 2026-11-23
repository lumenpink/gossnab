# Spec #44: Ignorar Pacotes *-static no Despacho de CD do Webhook

## 1. Contexto e Motivação
Pacotes que terminam com o sufixo `-static` (ex.: `joaju-static`, `joaju-markdown-static`) são artefatos binários estáticos C-ABI produzidos para consumo interno de linking e não possuem ações de entrega contínua (CD) nem manifestos `.gost/delivery.toml` associados. Quando o Forgejo emite um webhook de publicação para esses pacotes, o Gossnab atualmente tenta despachar `kn delivery --app <app>-static`, gerando erros 404 e poluição desnecessária no histórico de dispatches.

## 2. Escopo
- Adicionar a regra de exclusão `app.ends_with("-static")` em `post_forgejo_webhook` em `src/lib.rs`.
- Adicionar teste unitário de regressão confirmando que pacotes terminados em `-static` retornam `202 Accepted` sem enfileirar dispatches de CD nem registrar artefatos em `staging_artifacts`.
- Validar conformidade estrita com `cccp check --strict`.

## 3. Plano de Implementação (GOST DD-TDD)
1. Fase 3: Especificação técnica (este documento).
2. Fase 4: Teste Red em `tests/webhooks_test.rs`.
3. Fase 5: Implementação da condição de filtro em `src/lib.rs`.
4. Fase 6-7: Refatoração e verificação de integridade.
5. Fase 8: Quality Gate (`cargo test` e `cccp check --strict`).
6. Fase 9: Fechamento do ticket e sincronização.

## 4. Árvore de Decisão e Guardiã da Natasha
- **Por que filtrar por padrão `*-static` em vez de lista estrita?** O ecossistema padronizou as bibliotecas estáticas C-ABI com o sufixo `-static`. Filtrar pelo padrão preserva a flexibilidade para novos satélites sem exigir atualizações manuais no código a cada nova biblioteca interna.
- **Alternativa descartada:** Criar arquivos `.gost/delivery.toml` vazios ou `enabled = false` em cada repositório criaria boilerplate desnecessário violando o princípio de zero dívida técnica.

## 5. Resultados e Validação
- cccp check: 24/24 PASS (100% de conformidade com Lilya 2.2.0).
- cargo test: Todas as 16 suítes de testes, incluindo `test_forgejo_webhook_ignores_static_libraries`, passaram com 100% de sucesso.
