# Especificação Técnica — Ticket #54

## 1. Problema Identificado
1. No `gossnab`, quando um comando `kn` falha (código de saída diferente de zero), se o processo não tiver emitido texto no `stderr` (por exemplo, erros impressos em `stdout`), a mensagem de erro registrada no banco de dados ficava vazia (`""`).
2. No `Dockerfile`, a variável de controle de cache `KN_CACHEBUST` precisa ser incrementada para forçar o download dos novos binários musl estáticos compilados pela esteira do `kombinat` e `cccp`, impedindo o reuso da camada cacheada com a versão dinâmica (glibc 2.39).

## 2. Decisão Técnica (Árvore de Decisão para a Natasha)
- **Alternativa Descartada:** Depender apenas de `stderr` para extrair mensagens de erro de comandos filhos.
  - *Motivo do descarte:* Muitas ferramentas CLI em Rust imprimem o rastreio ou o erro detalhado no `stdout` ou em stream mista antes de sair. A Natasha precisa ter o motivo do erro explícito na interface sem precisar inspecionar containers manualmente.
- **Solução Adotada:** Implementar fallback em `enqueue_and_spawn_kn`: se `stderr` estiver em branco após a falha, utilizar o `stdout` como mensagem de erro, ou um identificador canônico de código de saída caso ambos estejam vazios. Incrementar `KN_CACHEBUST` no `Dockerfile`.

## 3. Escopo de Mudanças
- `src/lib.rs`:
  - Lógica de fallback para `clean_err` ao persistir dispatches com status `failed`.
- `Dockerfile`:
  - Atualização de `ARG KN_CACHEBUST=20261124`.

## 4. Validação e Critérios de Aceite
- [x] Testes unitários e de integração de dispatches passando.
- [x] `cargo fmt --check` 100% aderente.
- [x] `cargo clippy --all-targets -- -D warnings` sem warnings.
- [x] `cccp check --strict` 100% (24/24).
