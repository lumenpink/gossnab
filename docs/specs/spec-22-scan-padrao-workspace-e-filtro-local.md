# Especificação Técnica — Ticket #22
# Scan Padrão de Workspace e Filtro de Repositórios Locais no Catálogo

- **Ticket:** #22
- **Tipo:** `feat(catalog)`
- **Escopo:** Ergonomia de varredura e visibilidade local de repositórios no comando `catalog`.

---

## 1. Contexto & Motivação

Atualmente, `gn catalog scan` exigia que o usuário passasse um caminho ou caía por engano no diretório corrente (`.`), mesmo que houvesse um workspace canônico configurado (`~/src`).
Além disso, `gn catalog list` sempre listava todos os repositórios cadastrados na SSOT remota sem indicar quais deles estão efetivamente clonados na máquina do desenvolvedor.

---

## 2. Decisões Arquiteturais (Árvore de Decisão para a Natasha)

- **Por que `scan` sem argumentos deve apontar para `workspace.root`?**
  - *Alternativa descartada:* Manter `.` como valor padrão.
  - *Motivo do descarte:* O desenvolvedor raramente quer escanear a pasta atual caso esteja navegando em subpastas; o objetivo do scan é sincronizar o ecossistema local inteiro definido em `~/.config/gossnab/config.toml` (`~/src`).
- **Como funciona o filtro `--local` em `catalog list`?**
  - *Alternativa descartada:* Ter um comando separado `gn local-repos`.
  - *Motivo do descarte:* `catalog list` já é a visualização oficial. Uma flag booleana `--local` (ou `-l`) filtra ou destaca os repositórios presentes no disco local, mantendo a coesão da interface.
  - *Resolução:* O `gn` busca a lista canônica na API remota e cruza em memória com os diretórios `.git` encontrados sob o `workspace.root` local.

---

## 3. Interfaces e Comportamento

### 3.1 Subcomandos Clap (`src/cli.rs`)

```rust
#[derive(Subcommand, Debug, Clone)]
pub enum CatalogAction {
    /// Listar repositórios indexados no catálogo
    List {
        /// Filtrar apenas repositórios presentes no workspace local
        #[arg(short, long, default_value_t = false)]
        local: bool,
    },

    /// Varrer workspace e indexar repositórios git na SSOT
    Scan {
        /// Diretório a varrer (padrão: workspace.root da configuração)
        path: Option<PathBuf>,
    },
}
```

### 3.2 Implementação (`src/catalog.rs`)

- `cmd_catalog_scan(scan_dir: Option<&Path>, server_override: Option<&str>)`:
  Se `scan_dir` for `None`, usa `crate::config::resolve_workspace_root()`.
- `cmd_catalog_list(server_override: Option<&str>, local_only: bool)`:
  Se `local_only == true`, descobre URNs locais sob `workspace.root` e filtra a lista exibida.

---

## 4. Critérios de Aceitação

1. `gn catalog scan` sem parâmetros varre o diretório `workspace.root` configurado.
2. `gn catalog list --local` exibe apenas repositórios presentes localmente no workspace.
3. Conformidade estrita (100%) no `cccp check --strict`.
