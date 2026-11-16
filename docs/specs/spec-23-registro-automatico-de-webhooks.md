# Especificação Técnica — Ticket #23
# Registro Automático de Webhooks na Forja Remota e na SSOT Central

- **Ticket:** #23
- **Tipo:** `feat(hook)`
- **Escopo:** Subcomando `gn hook register [REPO]` para provisionamento de webhooks na forja remota e notificação na SSOT do `gossnabd`.

---

## 1. Contexto & Motivação

O ecossistema Gosplan necessita de ingestão contínua de eventos (push, issues, pull requests, releases e packages) para manter a fila anti-drift do `gossnabd` e os fluxos de automação do `kombinat` atualizados em tempo real.
Atualmente, o cadastro desses webhooks na forja (ex.: Gambi/Forgejo, Codeberg, GitHub) dependia de configuração manual via navegador ou scripts avulsos. O subcomando `gn hook register` automatiza o provisionamento do webhook na API da forja remota e notifica a SSOT do `gossnabd` (`/api/v1/repos/{owner}/{repo}/hooks`) em uma única etapa segura.

---

## 2. Decisões Arquiteturais (Árvore de Decisão para a Natasha)

- **Como localizar o repositório a registrar?**
  - Se `[REPO]` for omitido, o comando inspeciona o repositório git no diretório corrente (`.`) ou `--dir`, lendo o remote `origin`.
  - Se `[REPO]` for informado (ex: `gossnab` ou `lumen/gossnab` ou `gambi:lumen/gossnab`):
    1. Verifica se existe uma pasta com esse nome no workspace local (`~/src`).
    2. Se não existir localmente ou for uma URN, resolve os metadados (forja, owner, repo) via catálogo SSOT ou parse direto da URN.
- **Qual URL de webhook registrar na forja remota?**
  - O Gossnab possui rotas segregadas por software de forja:
    - Forgejo/Codeberg: `{server_url}/api/v1/webhooks/forgejo`
    - GitHub: `{server_url}/api/v1/webhooks/github`
  - O valor padrão de `{server_url}` vem de `config.toml` (`https://gossnab.lohn.in`) ou flag `--server`.
- **Como lidar com webhooks já existentes?**
  - Se a forja retornar conflito (ex.: status HTTP 409 ou indicando que o hook já existe com o mesmo target URL), o comando não deve falhar com pânico: deve reportar idempotência de forma elegante e garantir que a SSOT do Gossnab também tenha o registro.
- **Fail-Fast de Autenticação:**
  - Caso o token de acesso da forja remota (`GITEA_TOKEN`, `FORGEJO_TOKEN`, `GAMBI_TOKEN` ou `GITHUB_TOKEN`) não esteja configurado no ambiente, o comando falha imediatamente instruindo o desenvolvedor sobre qual variável exportar.

---

## 3. Interfaces e Comportamento

### 3.1 Subcomandos Clap (`src/cli.rs`)

```rust
#[derive(Subcommand, Debug, Clone)]
pub enum Commands {
    // ...
    /// Gerenciamento de webhooks de repositórios
    Hook(HookArgs),
}

#[derive(Args, Debug, Clone)]
pub struct HookArgs {
    #[command(subcommand)]
    pub action: HookAction,
}

#[derive(Subcommand, Debug, Clone)]
pub enum HookAction {
    /// Registra webhook na forja remota e na SSOT central
    Register {
        /// Repositório alvo (nome da pasta, slug 'owner/repo' ou URN 'forge:owner/repo'). Padrão: diretório corrente
        repo: Option<String>,

        /// URL customizada do endpoint de webhook (padrão: <server_url>/api/v1/webhooks/<forja>)
        #[arg(long)]
        target_url: Option<String>,
    },
}
```

### 3.2 Cliente de Webhooks na Forja (`src/forges.rs`)

Método em `ForgeClient`:
`pub fn register_repo_webhook(&self, info: &RepoForgeInfo, target_url: &str) -> Result<String, String>`

---

## 4. Critérios de Aceitação

1. `gn hook register` registra o webhook na forja remota correspondente e no `gossnabd`.
2. Fail-fast amigável caso não haja token configurado para a forja remota.
3. Tratamento idempotente caso o webhook já se encontre registrado.
4. Conformidade estrita (100%) no `cccp check --strict`.
