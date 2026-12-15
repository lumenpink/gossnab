# CI e espelho no GitHub

Contrato permanente de como a CI do gossnab se divide entre as duas forjas.

## Canônica

A forja canônica é a Gambi (`gambi.2lp.in/lumen/gossnab`): tickets, PRs,
ciclo cccp e releases nascem e fecham lá. O GitHub
(`github.com/lumenpink/gossnab`) é espelho público (vitrine) e runner
externo de checks, alimentado por push mirror da Gambi
(`sync_on_commit`, conferido sincronizado em 2026-12-15).

A virada de canônica pro GitHub é decisão separada, fora deste contrato:
enquanto ela não for tomada, issues e PRs vivem na Gambi.

## Workflows

- `.forgejo/workflows/ci.yml` — workflow canônico da Gambi. Roda o job
  `check` (fmt, clippy, testes e auditoria cccp condicional, em
  `ubuntu-latest`, sem contêiner hermético) e o job
  `build-and-deploy-docker` (build/push da imagem pra `gambi.2lp.in` e
  publicação do release marker que dispara o CD da stack autohospedada,
  com segredos da forja). Não mover nem separar: o
  `build-and-deploy-docker` é CD interno e continua exclusivo deste
  arquivo.
- `.github/workflows/ci.yml` — espelho de checks pro GitHub Actions.
  Contém **somente** o job de checks, equivalente ao job `check`
  canônico (mesmos comandos, mesma ordem), em `ubuntu-latest`, sem
  contêiner e sem segredos: as dependências do `Cargo.lock` são todas do
  crates.io, então o job não precisa de registro interno nem de
  `crates.2lp.in`. O passo de auditoria do cccp é condicional e se
  auto-omite onde o binário não existe, como no canônico. O job tem a
  guarda `if: github.server_url == 'https://github.com'`: se a Forgejo
  ler este arquivo pelo fallback, o job é pulado sem custo.

O Actions do espelho precisa estar habilitado no GitHub (repo criado
por push mirror nasce com Actions desabilitado; habilitado via API em
2026-12-15).

## Regra de sincronia

Quem muda o job de checks muda os dois arquivos no mesmo ciclo,
mantendo comandos e ordem idênticos. O teste
`tests/github_workflow_test.rs` trava a equivalência, a guarda, e a
ausência de segredos, de CD e de registro interno no workflow do
GitHub.
