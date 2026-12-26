# CI e espelho no GitHub

Contrato permanente de como a CI do gossnab roda.

## Canônica e papéis

- A forja canônica é a Gambi (`gambi.2lp.in/lumen/gossnab`): código,
  tickets, PRs, ciclo cccp e merges nascem e fecham lá.
- O GitHub (`github.com/lumenpink/gossnab`) é espelho público por push
  mirror (`sync_on_commit`) e **executor de toda a CI** — checks e
  publicação de artefatos (decisão da Lumen, 2026-12-20: toda a CI roda
  no GitHub, teste e deploy de artefato; a entrega em casa é camada
  separada, do Kombinat).
- O runner local da forja está aposentado, salvo caso pontual decidido
  por ela; o Actions da Gambi está desligado nos repos.

## Workflow único

`.github/workflows/ci.yml` é o único workflow do repo. O
`.forgejo/workflows/` foi removido por inteiro (gossnab#110). Todos os
jobs carregam a guarda `if: github.server_url == 'https://github.com'`:
se a Forgejo ler o arquivo pelo fallback, os jobs são pulados sem
custo.

Jobs:

- `check` — `cargo fmt --check`, `cargo clippy --all-targets -- -D
  warnings`, `cargo test --all-targets` e a auditoria cccp condicional,
  que se auto-omite onde o binário não existe. Em `ubuntu-latest`, sem
  contêiner e sem registro interno: as dependências do `Cargo.lock` são
  todas do crates.io.
- `build-and-publish-image` — roda em push pra `main`, em tag `v*` ou
  em `workflow_dispatch`, sempre depois do `check` verde. Builda a
  imagem do `Dockerfile` e publica no **GHCR do próprio repo**:
  `ghcr.io/${{ github.repository }}`, com a tag da VERSION canônica
  (arquivo `VERSION`, sem o metadado de build) e a tag `latest`.
  Autenticação com o `GITHUB_TOKEN` do run (`packages: write`), sem
  segredo de infra. O build-arg `KN_CACHEBUST` (sha + run id) força a
  renovação da camada de ferramentas externas (`kn` e `cccp`) no
  `Dockerfile`.

## Desacoplamento (decisão dela, 2026-12-21)

- Nenhum endereço da infra dela hardcoded no workflow: nomes de imagem
  e destinos de artefato derivam do contexto do próprio repo
  (`github.repository`, GHCR do repo) ou de variáveis do repo.
- Passo que depender de variável do repo não setada é **pulado como
  verde**: quem clonar e rodar o workflow sem a infra dela vê a esteira
  passar.
- O passo de *release marker* (PUT no registro da Gambi pra disparar o
  CD da stack autohospedada) foi aposentado junto com o workflow da
  forja: a entrega em casa consome a imagem publicada no GHCR, e a
  notificação pós-verde segue o desenho do molde notify/OIDC — a
  adoção dele por repo é fatia separada deste contrato.

## Ferramentas Android na imagem do gossnabd

O `kn` roda dentro do contêiner do gossnabd e, na delivery mobile pra
Pratilera, alinha e assina o APK no servidor (kombinat#75). Por isso a
imagem carrega, **explícitos no `Dockerfile`** e no `PATH`, os três
binários que o `kn` invoca pelo nome:

- `apksigner` — jar versionado no repo (`apksigner.jar`) com o wrapper
  `apksigner-wrapper.sh`, instalado em `/usr/local/bin/apksigner`
  sobre o JRE declarado na imagem.
- `zipalign` — pacote Debian bookworm `zipalign`, que instala
  `/usr/bin/zipalign`.
- `aapt2` — pacote Debian bookworm `aapt`, que instala
  `/usr/bin/aapt2`.

Nada disso pode depender da camada gravável do contêiner: ferramenta
que só existe porque um deploy anterior a instalou na mão some na
recriação e a delivery volta a morrer com `ERR_ZIPALIGN_MISSING`,
`ERR_AAPT2_MISSING` ou `ERR_APKSIGNER_MISSING`. O contrato é travado
por `tests/container_conformance_test.rs` (gossnab#129).

### `jarsigner`: o JDK headless na imagem (gossnab#147)

Além do APK, o `kn` assina dentro do contêiner o `index-v1.jar` da
Pratilera, e quem assina jar é o `jarsigner`. O `jarsigner` **só
existe no JDK**: o pacote `openjdk-17-jre-headless` instala apenas
`java` e `keytool`. Por isso o estágio de produção do `Dockerfile`
declara **`openjdk-17-jdk-headless`** — que entrega o `jarsigner` e
segue servindo de runtime pro jar do `apksigner`.

Sem o `jarsigner`, a delivery da Pratilera do kombinat cai no
fallback simulado e publica o `index-v1.jar` **sem assinatura** —
foi o que congelou os clientes F-Droid/Droid-ify em 18/12/2026
(sintoma no banca#145; a remoção do fallback é o kombinat#110). O
contrato é travado por `tests/container_conformance_test.rs`
(gossnab#147): JDK headless presente no estágio de produção e JRE
headless ausente dele.

### Origem ancorada e guarda do binário `kn` (gossnab#128 / gossnab#133)

O `Dockerfile` baixa o `kn` da release ancorada do `kombinat` no GitHub
(padrão `KN_REPO=lumenpink/kombinat`, `KN_VERSION=v0.1.1`,
`KN_URL=https://github.com/${KN_REPO}/releases/download/${KN_VERSION}/kn`,
`KN_SHA256=1898d3871d4ae5f6234d177c6cda03e921896a5b8c628c0c6283331db8b06df2`),
parametrizada por `ARG` para permitir override sem hardcode rígido. A
atualização de `v0.1.0` para `v0.1.1` (`gossnab#133`) incorpora a
correção do `kombinat#93` no `kn` (mapeamento host→dono `gambi.2lp.in` →
`lumen` no `publish-dev` e sanitização de credenciais embutidas nos erros
de clone).

- **Alternativas descartadas:**
  - Manter o Generic Package `kombinat/nightly` na Gambi: rota aposentada
    (`kombinat#72`) e estagnada em `0.1.0-dev.150`.
  - Apontar para a tag `nightly` no GitHub: sem âncora na Gambi, o push
    mirror poda a tag no espelho e converte a release em draft (`404`).
  - Permanecer na `v0.1.0` ou omitir o `KN_SHA256` do `v0.1.1`: a
    `v0.1.0` falha nos `publish-dev` montando `lumenpink` na Gambi; sem
    `KN_SHA256` pinado perde-se a verificação determinística do binário.
  - Sobrescrever `/usr/local/bin/kn` na camada gravável em produção:
    recriação do contêiner reverte silenciosamente para a versão da imagem.
- **Guarda de defasagem no build:** logo após baixar e dar permissão de
  execução ao `/usr/local/bin/kn`, o `Dockerfile` executa
  `/usr/local/bin/kn --version`, falha explicitamente se o marcador
  `ERR_ZIPALIGN_MISSING` (`kombinat#75`) estiver ausente no binário e,
  quando `KN_SHA256` estiver preenchido, valida o checksum SHA-256. Assim
  nenhum build futuro passa silenciosamente com `kn` pré-`kombinat#75`.

## Deploy em casa

Fora deste workflow: o nó de casa puxa a imagem publicada no GHCR e
recria o contêiner (veículo tulipa-infra#228). Este workflow nunca faz
SSH, `docker compose` nem reset de contêiner.

## Regra de sincronia

Quem muda os jobs muda no mesmo ciclo os testes de contrato —
`tests/github_workflow_test.rs` e
`tests/container_conformance_test.rs` — que travam: a guarda, os
comandos de check, a publicação derivada do repo, a ausência do
`.forgejo/workflows/` e a ausência de endereços da infra e de segredos
além do `GITHUB_TOKEN`.

## Histórico

Até 2026-12-20 a CI era dividida: `.forgejo/workflows/ci.yml` canônico
com `check` + `build-and-deploy-docker` (build/push pro registro da
Gambi e release marker) e `.github/workflows/ci.yml` como espelho só de
checks, com Actions do espelho habilitado via API em 2026-12-15. As
specs `docs/specs/spec-15-ci-cd-docker-image-gossnabd.md` e
`docs/specs/spec-30-delegar-cd-kombinat.md` descrevem aquele desenho e
estão **superseded** por este contrato e pelas decisões de
2026-12-20/21.
