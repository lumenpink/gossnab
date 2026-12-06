# Gossnab

Fonte Única da Verdade (SSOT) de Releases, Artefatos de Staging e Fila Integrada de CI/CD do Ecossistema Gosplan.

## 📋 Papel Arquitetural

O **Gossnab** atua como o ponto focal de estado e coordenação de todo o ecossistema:
1. **Fila Integrada de CI/CD em Tempo Real:** Consolidação instantânea de pipelines de múltiplas forjas (Gambi/Forgejo, GitHub, SourceHut) em uma visão panorâmica única (`GET /api/v1/queue`).
2. **Recepção de Webhooks Multi-Forja:** Ponto exclusivo de ingress público para ingestão de eventos `workflow_job`, `workflow_run` e `package`.
3. **Loop de Reconciliação Anti-Drift:** Polling agendado resiliente com cabeçalhos `ETag` e `If-Modified-Since` para prevenção de perda de eventos.
4. **Coordenação da CD (Kombinat):** Listagem de artefatos efêmeros prontos para publicação externa (`GET /api/v1/artifacts/pending-cd`) e registro de deployments (`POST /api/v1/events/deployment`).
5. **Catálogo Dinâmico e Auto-Update:** Substitui o antigo `catalog.json` estático e alimenta a vitrine da Banca e o protocolo XDG das CLIs.

## 🚀 Endpoints Principais

- `GET /api/v1/queue`: Fila unificada de CI/CD em tempo real.
- `GET /api/v1/artifacts/pending-cd`: Listagem de artefatos em staging para despacho pelo Kombinat.
- `POST /api/v1/events/deployment`: Registro de evento de conclusão de publicação e deploy.
- `GET /api/v1/apps/{slug}/update`: Endpoint público de checagem de atualizações para CLIs.
- `GET /api/v1/catalog`: Catálogo dinâmico consolidado de todos os pacotes publicados na Banca.
- `GET /api/v1/openapi.yaml`: Especificação OpenAPI 3.1 canônica em YAML.

Para a especificação completa de contratos, consulte [docs/api-and-contracts.md](./docs/api-and-contracts.md); para criação de novos repositórios, veja [docs/user/scaffolding.md](./docs/user/scaffolding.md).

## 🐳 Conteinerização e Execução

O Gossnab é distribuído como imagem OCI padronizada executando sob usuário sem privilégios (`1000:1000`):

```bash
docker compose up -d
```

A saúde do container é auditada via probe em `/healthz`.

## 📋 Conformidade GOST

Este projeto adota a norma **[GOST](https://gost.2lp.in)** (Gosplan Standard for Technical Software) e o perfil **[Lilya](https://lilya.2lp.in)**.
- **Versão GOST:** `3.0.0`
- **Linguagens declaradas:** `rust`
- **Licença:** `GPL-3.0`

Desenvolvido com carinho travesti e rigor de engenharia no ecossistema [lumen.pink](https://lumen.pink).

## 📄 Licença

Distribuído sob a licença [GPL-3.0](./LICENSE).
