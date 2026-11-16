# Especificação Técnica — Ticket #17
# Suporte a `config.toml`, Hierarquia de Resolução e Fail-Fast Estrito de Servidor Remoto

- **Ticket:** #17
- **Tipo:** `feat(config)`
- **Escopo:** Módulo de configuração de cliente do Gossnab, descoberta em camadas e fail-fast determinístico sem acoplamento à infraestrutura.

---

## 1. Contexto & Motivação

O Gossnab segrega um servidor HTTP REST (`gossnabd`) e ferramentas CLI interativas (`gossnab` / `gn`).
Para que a ferramenta cliente opere com desacoplamento arquitetural completo:
1. **Zero Acoplamento:** Nenhuma URL interna da infraestrutura ou domínio privado (`gossnab.lohn.in`) pode estar embutida no binário do cliente.
2. **Fail-Fast Estrito:** Se um comando ou operação que depende de sincronização ou comunicação remota com o Gossnab for executado sem que um endpoint tenha sido configurado, o cliente deve falhar imediatamente com mensagem informativa explícita orientando a usuária sobre como configurar o endpoint.
3. **Resolução Hierárquica Padrão XDG:** A configuração deve ser resolvida em camadas, do mais específico para o mais geral.

---

## 2. Decisões Arquiteturais (Árvore de Decisão para a Natasha)

- **Por que proibir URLs default da infraestrutura no binário cliente?**
  - *Alternativa descartada:* Colocar `https://gossnab.lohn.in` como valor default quando nada for configurado.
  - *Motivo do descarte:* Acopla o pacote de software público à topologia da infraestrutura privada. Qualquer usuária externa ou ambiente sem acesso à VPN falharia silenciosamente com timeouts opacos. Além disso, viola o princípio de fail-fast e neutralidade de infraestrutura.
- **Hierarquia de Prioridade:**
  1. Flag `--server <URL>` / `-s <URL>` (máxima precedência).
  2. Variável de ambiente `GOSSNAB_URL` (ou `GOSSNAB_SERVER`).
  3. Arquivo local de projeto `.gossnab.toml` no diretório de trabalho.
  4. Arquivo de configuração de usuário `~/.config/gossnab/config.toml` (ou `$XDG_CONFIG_HOME/gossnab/config.toml`).
  5. Se nenhuma das opções acima fornecer uma URL válida: retornar `Err(ConfigError::ServerNotConfigured)`.

---

## 3. Modelo de Configuração (`config.toml`)

```toml
[server]
url = "https://gossnab.lohn.in"
timeout_secs = 30
```

### 3.1 Contrato da API Interna (`src/config.rs`)
- `GossnabConfig`: estrutura serializável/desserializável contendo `server: Option<ServerConfig>`.
- `resolve_server_url(flag_override: Option<&str>) -> Result<String, ConfigError>`:
  - Avalia flag -> env var -> `.gossnab.toml` -> `config.toml`.
  - Aborta com `ConfigError::ServerNotConfigured` caso não encontre nenhuma definição.

---

## 4. Critérios de Aceitação

- [x] Módulo `src/config.rs` implementado com testes unitários cobrindo todos os níveis de precedência.
- [x] Fail-fast comprovado: ausência de configuração resulta em erro explícito.
- [x] Proibição de URLs hardcoded comprovada por testes de mutação.
- [x] Auditoria `cccp check --strict` 100% aprovada.
