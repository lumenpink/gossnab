use std::fs;
use std::path::Path;

#[test]
fn test_gost_v3_and_lilya_2_1_profile_conformance() {
    // 1. GOSTVER e .rules legados devem ter sido expurgados definitivamente
    assert!(
        !Path::new("GOSTVER").exists(),
        "GOSTVER legado deve ser purgado definitivamente"
    );
    assert!(
        !Path::new(".rules").exists(),
        ".rules legado deve ser purgado definitivamente"
    );

    // 2. Catalogo declarativo de regras .gost/rules.toml
    let rules_toml = fs::read_to_string(".gost/rules.toml")
        .expect(".gost/rules.toml deve conter catalogo declarativo");
    assert!(
        rules_toml.contains("[rules."),
        ".gost/rules.toml deve conter regras declarativas"
    );
    assert!(
        rules_toml.contains("KOLLONTAI-018"),
        ".gost/rules.toml deve conter regra KOLLONTAI-018"
    );

    // 3. Manifesto declarativo de entrega e metadados
    assert!(
        Path::new(".gost/delivery.toml").exists(),
        ".gost/delivery.toml deve existir"
    );
    let meta_json =
        fs::read_to_string(".gost/metadata.json").expect(".gost/metadata.json deve existir");
    assert!(
        meta_json.contains("\"slug\": \"gossnab\""),
        "Metadados devem declarar slug gossnab"
    );

    // 4. Especificação GOST.md compilada deve existir e ser não-vazia
    let gost_md = fs::read_to_string(".gost/GOST.md").expect(".gost/GOST.md deve existir");
    assert!(
        !gost_md.trim().is_empty() && (gost_md.contains("kollontai") || gost_md.contains("lilya")),
        ".gost/GOST.md deve conter especificacao valida referenciando perfis"
    );
}
