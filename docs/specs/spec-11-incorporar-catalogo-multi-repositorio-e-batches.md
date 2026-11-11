# Especificação Técnica: Incorporar Catálogo Multi-Repositório e Batches (Ticket #11)

## 1. Contexto e Motivação
A gestão do índice de repositórios do ecossistema (`catalog.json`) e a orquestração de operações multi-repositório em lote (`batch push` e varredura de workspaces) anteriormente residiam dentro do `cccp`. O `cccp` frequentemente enfrentava concorrência e corrupção acidental do `catalog.json` local.

Com o `gossnab` consolidado como o ecossistema e autoridade de catálogo, as operações de catálogo (`gossnab catalog list`, `gossnab catalog scan`) e comandos em lote (`gossnab batch push`) foram incorporados ao `gossnab`.

## 2. Decisões Arquiteturais e Alternativas Descartadas (Para a Natasha)
- **Desacoplamento e Varredura Autônoma:**
  - *Decisão:* Implementar `src/catalog.rs` com descoberta automática via varredura de diretórios locais (`scan_workspace`), leitura determinística de remotes origin e serialização do catálogo centralizado.
  - *Alternativa descartada:* Manter a edição e mutação concorrente de um arquivo `catalog.json` estático versionado dentro de cada clone de repositório. Descartada pois causava conflitos frequentes de mesclagem e drift de versões.
  - *Alternativa descartada:* Forçar autenticação SSH embutida no gossnab. Descartada em favor de delegar o `push` para o binário `git` do ambiente, respeitando as chaves e credenciais do agente SSH do usuário.

## 3. Resultados da Execução
- Adição de `src/catalog.rs` com comandos de catálogo e batches.
- Subcomandos `gossnab catalog list`, `gossnab catalog scan` e `gossnab batch push`.
- Suíte de testes em `tests/catalog_batches_test.rs`.
