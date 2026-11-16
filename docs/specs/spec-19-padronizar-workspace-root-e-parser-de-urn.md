# Especificação Técnica — Ticket #19
# Padronização de Workspace Root (`~/src`) e Parser Canônico de URN (`forge:owner/repo`)

- **Ticket:** #19
- **Tipo:** `feat(workspace)`
- **Escopo:** Configuração canônica de workspace do desenvolvedor e desambiguação universal de repositórios via URN.

---

## 1. Contexto & Motivação

Atualmente, o Gossnab tratava o catálogo associando caminhos locais absolutos (`/home/lumen/src/lalala`) diretamente ao catálogo compartilhado e utilizava apenas o nome da pasta (`path.file_name()`) como identificador (`slug`).

Isso gerava duas falhas arquiteturais graves:
1. **Acoplamento a caminhos de máquina:** Quebra para equipes ou quando um projeto é clonado em outro caminho.
2. **Colisão de Slugs:** Se a desenvolvedora tiver `lumen/lalala` na Gambi e `lumen/lalala` no Codeberg, ou se outro desenvolvedor tiver `joao/lalala`, o sistema colidia ou sobrescrevia registros.

---

## 2. Decisões Arquiteturais (Árvore de Decisão para a Natasha)

- **Por que fixar a convenção canônica em `~/src`?**
  - *Alternativa descartada:* Exigir que cada usuário configure manualmente a raiz do workspace antes de rodar qualquer comando.
  - *Motivo do descarte:* Convenção sobre configuração reduz atritos e garante previsibilidade. O diretório `~/src` é o padrão adotado na plataforma.
  - *Comportamento:* Se `[workspace] root` estiver ausente em `~/.config/gossnab/config.toml`, o sistema assume `$HOME/src` e grava a chave no arquivo para garantir determinismo explícito.
- **Por que a identidade universal deve ser uma URN `forge:owner/repo`?**
  - *Alternativa descartada:* Usar apenas o nome do repositório (`lalala`) ou apenas `owner/repo` (`lumen/lalala`).
  - *Motivo do descarte:* Um mesmo desenvolvedor pode manter um repositório na forja interna (`gambi:lumen/lalala`) e uma versão ou fork no Codeberg (`codeberg:lumen/lalala`) ou GitHub (`github:lumen/lalala`). A forja é parte indissociável da identidade canônica.
- **Como tratar nomes de pastas arbitrários locais?**
  - A identidade local é resolvida via `git remote get-url origin` lida no diretório, e nunca pelo nome da pasta. Se a pasta se chamar `lalala2`, o `gn` extrai o remote e associa à URN correta.

---

## 3. Modelo de Dados e Interfaces

### 3.1 Configuração do Workspace (`src/config.rs`)

```toml
[server]
url = "https://gossnab.lohn.in"

[workspace]
root = "~/src"
```

Funções:
- `resolve_workspace_root() -> PathBuf`: Retorna o diretório expandido (`/home/<user>/src`). Caso não esteja no TOML, persiste a convenção no arquivo.

### 3.2 Estrutura e Parser de URN (`src/forges.rs` ou `src/models.rs`)

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoUrn {
    pub forge: String,
    pub owner: String,
    pub repo: String,
}

impl RepoUrn {
    pub fn canonical(&self) -> String {
        format!("{}:{}/{}", self.forge, self.owner, self.repo)
    }
}

pub fn parse_repo_urn(remote_url: &str) -> Result<RepoUrn, String>;
```

Formatos suportados:
- `git@gambi.2lp.in:lumen/lalala.git` ➔ `gambi:lumen/lalala`
- `https://gambi.2lp.in/lumen/lalala.git` ➔ `gambi:lumen/lalala`
- `git@codeberg.org:lumen/lalala.git` ➔ `codeberg:lumen/lalala`
- `git@github.com:joao/lalala.git` ➔ `github:joao/lalala`
- `https://gitlab.com/equipe/projeto.git` ➔ `gitlab:equipe/projeto`

---

## 4. Critérios de Aceitação

1. `resolve_workspace_root()` deve expandir `~/src` e criar/atualizar `config.toml` se o campo estiver ausente.
2. `parse_repo_urn()` deve extrair com precisão `forge`, `owner` e `repo` de URLs SSH e HTTPS.
3. Testes automatizados cobrindo parsing de múltiplos hosts e expansão de caminho.
4. Conformidade estrita (100%) no `cccp check --strict`.
