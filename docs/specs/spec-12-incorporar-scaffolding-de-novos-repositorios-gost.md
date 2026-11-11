# Especificação Técnica: Incorporar Scaffolding de Novos Repositórios GOST (Ticket #12)

## 1. Contexto e Motivação
A criação e inicialização de novos projetos padronizados sob a norma GOST (`gost new` / `gost init`) pertencia ao `cccp`. Para manter o `cccp` concentrado exclusivamente em orquestrar o ciclo de desenvolvimento e commit dentro de um repositório já existente, o provisionamento de novos projetos (`gossnab new` / `gossnab init`) foi migrado para o `gossnab`.

## 2. Decisões Arquiteturais e Alternativas Descartadas (Para a Natasha)
- **Estrutura Canônica Minimalista e Desacoplada:**
  - *Decisão:* Gerar `.rules/profile.toml` apontando para a norma oficial (`lilya` em `gambi.2lp.in`), arquivo de versão inicial `VERSION`, licença SPDX padrão (GPL-3.0), `.gitignore`, `.editorconfig` e templates de linguagem em `src/scaffold.rs`.
  - *Alternativa descartada:* Fazer download síncrono de templates complexos via rede durante o scaffolding. Descartada para permitir criação 100% offline e imediata de novos repositórios.
  - *Alternativa descartada:* Manter geradores específicos de scaffolding dentro do cccp. Descartada pois provisionamento de ecossistema pertence à autoridade de abastecimento (gossnab).

## 3. Resultados da Execução
- Adição de `src/scaffold.rs` com rotina de inicialização de repositórios.
- Subcomando `gossnab new` (e alias `gossnab init`) na CLI.
- Suíte de testes automatizados em `tests/scaffold_test.rs`.
