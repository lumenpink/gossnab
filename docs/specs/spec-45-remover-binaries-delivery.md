# Spec #45: Remover [binaries] do Manifesto de Entrega do Gossnab

## 1. Contexto e Motivação
O repositório Gossnab é exclusivamente um serviço de backend conteinerizado gerenciado pelo Kombinat sob a seção `[services]` no nó `obizero`. O manifesto `.gost/delivery.toml` continha uma seção obsoleta `[binaries] target = "banca"`. Durante a orquestração do CD pelo Kombinat (`kn delivery`), o Kombinat tenta baixar pacotes tarball de binários para a Banca no R2, gerando um erro 404 e marcando a entrega como falha.

## 2. Escopo
- Remover a seção `[binaries]` de `.gost/delivery.toml`.
- Atualizar `tests/delivery_manifest_spec.rs` para garantir que o manifesto não declare `[binaries]`, mantendo estritamente a seção `[services]`.
- Validar conformidade normativa estrita com `cccp check --strict`.

## 3. Plano de Implementação (GOST DD-TDD)
1. Fase 3: Especificação técnica (este documento).
2. Fase 4: Teste Red em `tests/delivery_manifest_spec.rs` (`assert!(!content.contains("[binaries]"))`).
3. Fase 5: Atualização de `.gost/delivery.toml`.
4. Fase 6-7: Refatoração / Mutação (N/A).
5. Fase 8: Quality Gate (`cargo test` e `cccp check --strict`).
6. Fase 9: Fechamento do ticket e sincronização.

## 4. Árvore de Decisão e Guardiã da Natasha
- **Por que remover [binaries] em vez de criar um pacote vazio?** A Metanorma GOST v3 define o princípio de presença ativa: apenas as seções que representam frentes reais de distribuição devem constar no manifesto. Como o Gossnab não é distribuído na vitrine de downloads da Banca, manter `[binaries]` é uma dívida técnica e um acoplamento errôneo.

## 5. Resultados e Validação
- cccp check: 24/24 PASS (100% de conformidade com Lilya 2.2.0).
- testes: `tests/delivery_manifest_spec.rs` passou confirmando exclusao de [binaries] e presenca estrita de [services].
