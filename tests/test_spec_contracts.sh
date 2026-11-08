#!/usr/bin/env bash
set -euo pipefail

DOC="docs/api-and-contracts.md"
README="README.md"
FAILED=0

check() {
    local desc="$1"
    shift
    echo -n "-> $desc... "
    if "$@"; then
        echo "✅ OK"
    else
        echo "❌ FALHOU"
        FAILED=1
    fi
}

echo "=== [TEST] Auditoria de Especificação e Contratos do Gossnab (#3) ==="

check "1. Verificando presença de docs/api-and-contracts.md" test -f "$DOC"
check "2. Verificando ausência de docs/specs efêmero" test ! -d "docs/specs"
check "3. Verificando Seção 9 de OpenAPI 3.1" grep -qF "Governança de Contratos OpenAPI 3.1" "$DOC"
check "4. Verificando contrato docs/openapi.yaml" grep -qF "docs/openapi.yaml" "$DOC"
check "5. Verificando adoção de utoipa" grep -qF "utoipa" "$DOC"
check "6. Verificando endpoint de fila integrada" grep -qF "GET /api/v1/queue" "$DOC"
check "7. Verificando endpoint de pending-cd" grep -qF "GET /api/v1/artifacts/pending-cd" "$DOC"
check "8. Verificando endpoint de deployment event" grep -qF "POST /api/v1/events/deployment" "$DOC"
check "9. Verificando README atualizado como SSOT" grep -qi "Fonte Única da Verdade" "$README"

if [ $FAILED -ne 0 ]; then
    echo "💥 Falha na validação da documentação viva."
    exit 1
fi

echo "🎉 Documentação e contratos canônicos 100% aprovados!"
exit 0
