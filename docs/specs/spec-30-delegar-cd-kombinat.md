# Especificação do Ticket #30: Delegar Reset de Container do Gossnab ao Kombinat

## 1. Contexto e Motivação
O workflow `.forgejo/workflows/ci.yml` executava SSH direto no nó `obizero` (`docker compose pull && up -d`). Com o Kombinat orquestrando resets a partir do webhook da Gambi, a CI deve apenas construir e enviar a imagem para `gambi.2lp.in`.

## 2. Requisitos
1. Remover o step `CD on obizero via SSH` de `.forgejo/workflows/ci.yml`.
2. Alinhar `[services]` (`stack`, `node`, `healthz`) em `.gost/delivery.toml`.
