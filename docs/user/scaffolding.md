# Provisionamento de Repositórios (`gossnab new`)

O comando `gossnab new` (alias `gossnab init`) cria um novo repositório local já estruturado sob a norma **GOST v3** e o perfil **Lilya 2.3.0**, pronto para aprovação em `cccp check --strict` desde o primeiro commit. Ao final do provisionamento local, ele aciona `cccp gost setup` e `cccp hook --install --force`.

## Uso Básico

```bash
# Criar projeto Rust padrão (perfil lilya 2.3.0, licença GPL-3.0)
gossnab new meu-servico

# Criar projeto em diretório específico com linguagem e descrição customizadas
gossnab new minha-lib -l python --license MIT -d ~/src/minha-lib --desc "Biblioteca utilitária"

# Criar sem executar assemble remoto ou instalação de hooks
gossnab new meu-app --no-assemble --no-hooks
```

## Opções Principais

| Flag | Padrão | Descrição |
| :--- | :--- | :--- |
| `<name>` | *(obrigatório)* | Nome do repositório/projeto |
| `-l, --lang` | `rust` | Linguagem/stack (`rust`, `python`, `ts`, `shell`, `generic`) |
| `--license` | `GPL-3.0` | Identificador SPDX (`GPL-3.0`, `AGPL-3.0`, `Apache-2.0`, `CC-BY-SA-4.0`, `MIT`) |
| `-d, --dir` | `./<name>` | Diretório de destino |
| `--desc` | *(padrão GOST)* | Descrição curta usada em `README.md`, `.gost/metadata.json` e `site/index.html` |
| `--profile` | `lilya` | Perfil normativo (`lilya`, `kollontai` ou URL base) |
| `--profile-version` | `2.3.0` | Versão do perfil declarada em `.gost/profile.toml` |
| `--site-type` | `app` | Arquétipo em `.gost/metadata.json` (`app`, `library`, `service`, `doc`) |
| `--owner` | `lumen` | Proprietária na forja primária (`gambi.2lp.in`) para `.cccprc` |
| `--no-assemble` | `false` | Não acionar `cccp gost assemble` após gerar a anatomia |
| `--no-hooks` | `false` | Não acionar `cccp hook --install --force` após gerar a anatomia |
| `--remote` | `false` | Executar Protocolo do Dia Zero remoto (criar repo na Gambi, configurar `origin` SSH, abrir Ticket #1, registrar no catálogo SSOT e cadastrar webhook) |
| `--private` | `false` | Criar o repositório remoto como privado (usado em conjunto com `--remote`) |

## Anatomia Gerada (GOST v3 + Lilya 2.3.0)

- `.gost/profile.toml`: Fonte Única da Verdade declarativa (`url`, `version`, `languages`).
- `.gost/metadata.json`: Manifesto estrutural (`schema_version = "1.0.0"`).
- `.gost/delivery.toml`: Manifesto declarativo de entrega contínua (`[sites]`).
- `.cccprc`: Configuração da forja primária (`gambi.2lp.in`) e espelhos (`codeberg`, `github`).
- `VERSION` (`0.1.0-dev.1`), `CHANGELOG.md`, `LICENSE` (texto SPDX completo), `.editorconfig`, `.gitignore`.
- `README.md` (≤ 50 linhas, com afirmação identitária transfeminista), `site/_headers` e `site/index.html`.
- `.forgejo/workflows/ci.yml`: Esteira com `cancel-in-progress`, verificação de formatação (`fmt --check`) e tolerância zero a avisos (`-D warnings` / `--strict`).
- Arquivos iniciais da stack selecionada (em Rust: `Cargo.toml` com `edition = "2024"` e `[profile.release]`, `src/lib.rs` exportando `pub const VERSION`).
