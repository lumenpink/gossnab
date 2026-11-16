# Especificação Técnica — Ticket #25
# Incorporação do Binário kn e Volumes de Credenciais no Container Gossnab

- **Ticket:** #25
- **Tipo:** `build(docker)`
- **Escopo:** Inclusão do binário `kn` (Kombinat), ferramentas de runtime (`openssh-client`, `ca-certificates`) e mapeamento de volumes de credenciais no container `gossnabd`.

---

## 1. Contexto & Motivação

Como o Kombinat foi convertido em ferramenta CLI pura (`kn`) acionada diretamente pelo `gossnabd` para despachos da Banca (Cloudflare R2) e deploys SSH, o ambiente de execução conteinerizado do Gossnab deve conter o executável `kn` acessível no `$PATH` (`/usr/local/bin/kn`), além de utilitários de rede essenciais (`openssh-client`, `ca-certificates`).
Além disso, o arquivo `compose.yaml` deve mapear o volume de persistência do SQLite (`/data`) e o diretório de chaves/credenciais (`./keys` ou `./credentials`) de forma hermética e em modo somente-leitura (`:ro`).

---

## 2. Decisões Arquiteturais (Árvore de Decisão para a Natasha)

- **Como disponibilizar o binário `kn` no container?**
  - No estágio final do `Dockerfile`, copia-se o binário `kn` para `/usr/local/bin/kn` com permissões de execução para o usuário não-root `appuser` (1000:1000).
- **Pacotes adicionais na imagem final:**
  - `ca-certificates`: Essencial para validação de certificados TLS em chamadas HTTPS contra o Cloudflare R2 e API da Gambi.
  - `openssh-client`: Necessário para execução de deploys remotos de stacks via SSH nos servidores (`obizero`, `obione`, `obitwo`).
- **Persistência de Dados e Credenciais:**
  - O `compose.yaml` declara o volume `./data:/data` para o SQLite `gossnab.db`.
  - Montagem de credenciais/chaves: `./keys:/etc/gossnab/keys:ro` para garantir que o processo leia chaves sem risco de sobrescrita.

---

## 3. Critérios de Aceitação

1. O `Dockerfile` instala `openssh-client` e `ca-certificates` na imagem de execução final.
2. O `Dockerfile` provisiona `/usr/local/bin/kn`.
3. O `compose.yaml` mapeia volumes para `/data` e chaves `:ro`.
4. Conformidade estrita (100%) no `cccp check --strict`.
