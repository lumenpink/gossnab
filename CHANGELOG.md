# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Fixed
- **test:** alinhar teste de conformidade com padrao .gost da norma v3 (closes #29)
- **cli:** purgar campo conflitante server de ConfigArgs eliminando panico em gn config (closes #18)

### Changed
- **profile:** migrar o repositório para GOST v3 e Perfil Lilya v2.1.0, purgar GOSTVER e adotar catálogo declarativo .rules/rules.toml (closes #16)
- **arch:** segregar o servidor HTTP Axum no binário dedicado `gossnabd` e purgar `serve` do cliente CLI `gossnab`/`gn` (closes #14)


### Added
- **docker:** incorporar binario kn e volumes de credenciais na imagem container (closes #25)
- **dispatch:** persistir fila de entregas no sqlite e disparar kn dispatch de forma assincrona (closes #24)
- **hook:** registro automatico de webhooks na forja remota (closes #23)
- **catalog:** scan padrao de workspace e filtro de repositorios locais (closes #22)
- **batch:** resolucao dinamica de workspace e delegacao de push ao cccp (closes #21)
- **db:** persistencia sqlite no gossnabd e consumo exclusivo via api (closes #20)
- **workspace:** padronizar workspace root e parser de URN forge:owner/repo (closes #19)
- **config:** suporte a config.toml, resolucao hierarquica e fail-fast de servidor remoto (closes #17)
- **cli:** incorporar atalho de duas letras `gn` para o CLI do Gossnab (closes #13)
- **scaffold:** incorporar scaffolding de repositórios com `gossnab new` / `gossnab init` (closes #12)

### Added
- **catalog:** incorporar catálogo multi-repositório e operações em lote batch push (closes #11)

### Added
- **ai:** incorporar motor de triagem inteligente e subcomando `gossnab divan` (closes #10)

### Added
- **forges:** incorporar clientes de forjas remotas e subcomando `gossnab ticket` (closes #9)

### Added
- **docker:** conteinerizar gossnab com dockerfile multi-stage e compose (closes #2)
- **api:** implementar endpoints para cd kombinat e catalogo dinamico da banca (closes #6)
- **queue:** implementar motor de fila em tempo real e loop anti-drift (closes #5)
- **webhooks:** implementar ingestao multi-forja e rotas de webhooks (closes #4)
- **contract:** implementar utoipa com exportacao de docs/openapi.yaml e validacao fail-fast (closes #7)
- **spec:** definir especificacao formal da api e contratos openapi do gossnab (closes #3)
- Inicialização do repositório em conformidade com o padrão GOST.
