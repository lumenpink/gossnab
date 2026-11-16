use std::fs;
use std::path::Path;

#[test]
fn test_gost_v3_and_lilya_2_1_profile_conformance() {
    // 1. GOSTVER legado deve ter sido expurgado
    assert!(
        !Path::new("GOSTVER").exists(),
        "GOSTVER legado deve ser purgado definitivamente"
    );

    // 2. .rules/profile.toml deve existir e conter a versao canônica
    let profile_toml = fs::read_to_string(".rules/profile.toml")
        .expect(".rules/profile.toml deve existir como SSOT do perfil");
    assert!(
        profile_toml.contains("version = \"2.1.0\"") || profile_toml.contains("version = '2.1.0'"),
        "Perfil deve declarar versao 2.1.0"
    );
    assert!(
        profile_toml.contains("https://lilya.2lp.in/profile.md"),
        "Perfil deve apontar para url canonica do perfil lilya"
    );

    // 3. Catalogo declarativo de regras .rules/rules.toml
    let rules_toml = fs::read_to_string(".rules/rules.toml")
        .expect(".rules/rules.toml deve conter catalogo declarativo");
    assert!(
        rules_toml.contains("[rules."),
        ".rules/rules.toml deve conter regras declarativas"
    );

    // 4. Contrato de upgrade e metadados
    assert!(
        Path::new(".gost/UPGRADE.md").exists(),
        ".gost/UPGRADE.md deve existir"
    );
    let meta_json = fs::read_to_string(".gost/metadata.json")
        .expect(".gost/metadata.json deve existir");
    assert!(
        meta_json.contains("\"slug\": \"gossnab\""),
        "Metadados devem declarar slug gossnab"
    );

    // 5. Especificação GOST.md compilada deve existir e ser não-vazia
    let gost_md = fs::read_to_string(".gost/GOST.md")
        .expect(".gost/GOST.md deve existir");
    assert!(
        !gost_md.trim().is_empty() && gost_md.contains("GOST"),
        ".gost/GOST.md deve conter especificacao valida"
    );
}
