# Especificação Técnica — Ticket #18
# Correção de Colisão de Tipo do Argumento `server` entre `Cli` e `ConfigArgs`

- **Ticket:** #18
- **Tipo:** `fix(cli)`
- **Escopo:** Desambiguação de definições de argumentos no parser Clap para o subcomando `config`.

---

## 1. Contexto & Motivação

Durante a execução de `gn config` ou `gossnab config`, o runtime entrava em pânico imediato:
```text
thread 'main' panicked at ... clap_builder/src/parser/error.rs:32:9:
Mismatch between definition and access of `server`. Could not downcast to TypeId(...), need to downcast to TypeId(...)
```

A causa raiz foi a declaração simultânea de:
1. `Cli.server: Option<String>` com atributo `global = true`.
2. `ConfigArgs.server: bool` com atributo `long = "server"`.

Como `Cli.server` é propagado globalmente para todos os subcomandos, o parser interno do Clap esperava manipular um `String`, mas a estrutura `ConfigArgs` tentava desserializar um `bool`, gerando falha de downcast em tempo de execução.

---

## 2. Decisões Arquiteturais (Árvore de Decisão para a Natasha)

- **Por que purgar a flag redundante `server: bool` em `ConfigArgs`?**
  - *Alternativa descartada:* Renomear o campo em `ConfigArgs` para `--show-server` ou `--url`.
  - *Motivo do descarte:* O subcomando `gn config` tem como finalidade primordial inspecionar e exibir o endpoint configurado de acordo com a hierarquia de resolução. Uma flag interna booleana dentro de `config` era supérflua e gerava redundância (`gn config --server`). O comando limpo `gn config` sem sub-flags atende diretamente à especificação do Ticket #17.
- **Estrutura de `ConfigArgs`:**
  - Manter `pub struct ConfigArgs {}` (vazia e extensível para futuras chaves de configuração, se necessário).

---

## 3. Critérios de Aceitação

1. O parser do Clap não deve entrar em pânico ao inicializar `Cli::try_parse_from(["gn", "config"])`.
2. Um teste de integração automatizado deve validar o parse de `gn config`.
3. Conformidade estrita (100%) no `cccp check --strict` e zero warnings no `cargo clippy`.
