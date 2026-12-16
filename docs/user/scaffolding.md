# Provisionamento de Repositórios (`gossnab new`)

O comando `gossnab new` (alias `gossnab init`) executa o **rito do Dia Zero** (gossnab#92): ele **não** cria o repositório na forja nem o ticket de inauguração — os dois são atos prévios de quem opera. A ordem é:

1. Crie o repositório na forja e abra o ticket de inauguração (por padrão o **#1**) com a descrição do app.
2. Rode `gossnab new <nome> --forge <host> --profile <perfil>`: o comando **verifica** na forja que o ticket de inauguração existe e está aberto (sem ticket, aborta sem criar arquivo algum), faz o `git init` local, executa `cccp start <ticket>` **antes de gravar o primeiro arquivo** e só então grava a anatomia mínima do perfil, com o `origin` apontando para o repositório da forja.
3. Ao final, ele aciona `cccp gost setup`, `cccp hook --install --force` e registra o repositório no catálogo/webhook quando há servidor Gossnab configurado.

Forja e perfil são parâmetros obrigatórios: passados por flag ou **perguntados no terminal** quando ausentes. Se a inauguração não for o ticket #1, informe `--genesis-ticket <n>`.

## Uso Básico

```bash
# Dia Zero completo: repo e ticket #1 já criados na forja
gossnab new meu-servico --forge gambi.2lp.in --profile lilya

# Criar projeto em diretório específico com linguagem e descrição customizadas
gossnab new minha-lib --forge gambi.2lp.in --profile lilya -l python --license MIT -d ~/src/minha-lib --desc "Biblioteca utilitária"

# Inauguração em outro ticket, sem assemble nem hooks ao final
gossnab new meu-app --forge gambi.2lp.in --profile kollontai --genesis-ticket 7 --no-assemble --no-hooks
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
| `--forge` | *(obrigatório)* | Host da forja do Dia Zero (ex.: `gambi.2lp.in`); perguntado no terminal se ausente |
| `--genesis-ticket` | `1` | Número do ticket de inauguração a verificar e iniciar |
| `--no-assemble` | `false` | Não acionar `cccp gost assemble` após gerar a anatomia |
| `--no-hooks` | `false` | Não acionar `cccp hook --install --force` após gerar a anatomia |
| `--remote` | `false` | **Legado, sem efeito de criação**: o rito do Dia Zero é o comportamento padrão |
| `--private` | `false` | **Legado, sem efeito**: a visibilidade é definida na criação do repo na forja |

## Anatomia Gerada (GOST v3 + Lilya 2.3.0)

- `.gost/profile.toml`: Fonte Única da Verdade declarativa (`url`, `version`, `languages`).
- `.gost/metadata.json`: Manifesto estrutural (`schema_version = "1.0.0"`).
- `.gost/delivery.toml`: Manifesto declarativo de entrega contínua (`[sites]`).
- `.cccprc`: Configuração da forja primária (`gambi.2lp.in`) e espelhos (`codeberg`, `github`).
- `VERSION` (`0.1.0-dev.1`), `CHANGELOG.md`, `LICENSE` (texto SPDX completo), `.editorconfig`, `.gitignore`.
- `README.md` (≤ 50 linhas, com afirmação identitária transfeminista), `site/_headers` e `site/index.html`.
- `.forgejo/workflows/ci.yml`: Esteira com `cancel-in-progress`, verificação de formatação (`fmt --check`) e tolerância zero a avisos (`-D warnings` / `--strict`).
- Arquivos iniciais da stack selecionada (em Rust: `Cargo.toml` com `edition = "2024"` e `[profile.release]`, `src/lib.rs` exportando `pub const VERSION`).
