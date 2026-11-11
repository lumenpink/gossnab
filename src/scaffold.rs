//! Gossnab Repository Scaffolding Engine
//! Provisions standard GOST-compliant repositories with canonical rules, profile, and structure.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

pub struct ScaffoldOptions {
    pub name: String,
    pub lang: String,
    pub license: String,
    pub target_dir: Option<PathBuf>,
    pub profile_url: Option<String>,
}

impl Default for ScaffoldOptions {
    fn default() -> Self {
        Self {
            name: "novo-app".to_string(),
            lang: "rust".to_string(),
            license: "GPL-3.0".to_string(),
            target_dir: None,
            profile_url: Some("https://gambi.2lp.in/lumen/gost-profile-lilya".to_string()),
        }
    }
}

pub fn scaffold_repository(opts: &ScaffoldOptions) -> Result<PathBuf, String> {
    let root = opts
        .target_dir
        .clone()
        .unwrap_or_else(|| PathBuf::from(&opts.name));

    if root.exists() && root.read_dir().map_err(|e| e.to_string())?.next().is_some() {
        return Err(format!(
            "O diretório de destino '{}' já existe e não está vazio.",
            root.display()
        ));
    }

    fs::create_dir_all(&root)
        .map_err(|e| format!("Falha ao criar diretório '{}': {}", root.display(), e))?;

    // 1. Inicializa repositório Git
    let init_res = Command::new("git")
        .args(["init", "-b", "main"])
        .current_dir(&root)
        .output()
        .map_err(|e| format!("Falha ao executar 'git init': {}", e))?;

    if !init_res.status.success() {
        return Err("Falha ao inicializar repositório Git".to_string());
    }

    // 2. Cria estrutura canônica .rules/profile.toml
    let rules_dir = root.join(".rules");
    fs::create_dir_all(&rules_dir).map_err(|e| e.to_string())?;

    let prof_url = opts
        .profile_url
        .as_deref()
        .unwrap_or("https://gambi.2lp.in/lumen/gost-profile-lilya");

    let profile_toml = format!(
        "[profile]\nname = \"lilya\"\nurl = \"{}\"\nversion = \"1.0.0\"\n",
        prof_url
    );
    fs::write(rules_dir.join("profile.toml"), profile_toml).map_err(|e| e.to_string())?;

    // 3. VERSION inicial
    fs::write(root.join("VERSION"), "0.1.0-dev.1\n").map_err(|e| e.to_string())?;

    // 4. LICENSE
    let license_content = format!(
        "{}\n\nCopyright (c) 2026 Lumen Pink (Baquara) <hi@lumen.pink>\n\nDistributed under the terms of {}\n",
        opts.license, opts.license
    );
    fs::write(root.join("LICENSE"), license_content).map_err(|e| e.to_string())?;

    // 5. .gitignore
    let gitignore = match opts.lang.as_str() {
        "rust" => "/target\nCargo.lock\n**/*.rs.bk\n.local\n.env\n",
        "python" => "__pycache__/\n*.py[cod]\n.venv/\n.env\n",
        _ => "target/\nbuild/\ndist/\n.env\n",
    };
    fs::write(root.join(".gitignore"), gitignore).map_err(|e| e.to_string())?;

    // 6. .editorconfig
    let editorconfig = "root = true\n\n[*]\nindent_style = space\nindent_size = 4\nend_of_line = lf\ncharset = utf-8\ntrim_trailing_whitespace = true\ninsert_final_newline = true\n";
    fs::write(root.join(".editorconfig"), editorconfig).map_err(|e| e.to_string())?;

    // 7. README.md
    let readme = format!(
        "# {}\n\nRepositório provisionado sob conformidade com a norma GOST.\n",
        opts.name
    );
    fs::write(root.join("README.md"), readme).map_err(|e| e.to_string())?;

    // 8. Scaffolding de linguagem
    if opts.lang == "rust" {
        let cargo_toml = format!(
            "[package]\nname = \"{}\"\nversion = \"0.1.0-dev.1\"\nedition = \"2021\"\nlicense = \"{}\"\n\n[dependencies]\n",
            opts.name, opts.license
        );
        fs::write(root.join("Cargo.toml"), cargo_toml).map_err(|e| e.to_string())?;

        let src_dir = root.join("src");
        fs::create_dir_all(&src_dir).map_err(|e| e.to_string())?;
        fs::write(
            src_dir.join("lib.rs"),
            format!(
                "//! {}\n\npub fn hello() -> &'static str {{\n    \"Hello, Gosplan!\"\n}}\n",
                opts.name
            ),
        )
        .map_err(|e| e.to_string())?;
    }

    Ok(root)
}

pub fn cmd_new(opts: &ScaffoldOptions) -> Result<(), String> {
    println!(
        "★ [GOSSNAB INIT] Provisionando novo repositório '{}' ({license}, {lang})...",
        opts.name,
        license = opts.license,
        lang = opts.lang
    );
    let path = scaffold_repository(opts)?;
    println!(
        "✓ Repositório provisionado com sucesso em: {}",
        path.display()
    );
    println!("  Próximos passos:");
    println!("    cd {}", path.display());
    println!("    cccp ticket list");
    Ok(())
}
