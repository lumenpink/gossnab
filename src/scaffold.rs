//! Gossnab Repository Scaffolding Engine
//! Provisions standard GOST v3 / Lilya-compliant repositories with `.gost/profile.toml` SSOT.

use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const DEFAULT_PROFILE_URL: &str = "https://lilya.2lp.in";
pub const DEFAULT_PROFILE_VERSION: &str = "2.3.0";
pub const DEFAULT_OWNER: &str = "lumen";
pub const DEFAULT_FORGE_DOMAIN: &str = "gambi.2lp.in";
pub const DEFAULT_MIRROR_OWNER: &str = "lumenpink";
pub const DEFAULT_VERSION_CONTENT: &str = "0.1.0-dev.1\n";

#[derive(Debug, Clone)]
pub struct ScaffoldOptions {
    pub name: String,
    pub lang: String,
    pub license: String,
    pub target_dir: Option<PathBuf>,
    pub profile_url: Option<String>,
    pub profile_version: Option<String>,
    pub desc: Option<String>,
    pub site_type: Option<String>,
    pub owner: Option<String>,
    pub run_assemble: bool,
    pub install_hooks: bool,
    pub remote: bool,
    pub private: bool,
    pub server_url: Option<String>,
    /// Forja do rito do Dia Zero (host, ex.: `gambi.2lp.in`) — parâmetro
    /// obrigatório do `gn new` (gossnab#92).
    pub forge_host: Option<String>,
    /// Número do ticket de inauguração verificado antes de qualquer
    /// ação (padrão 1; emenda 14747 do gossnab#92).
    pub genesis_ticket: u64,
}

impl Default for ScaffoldOptions {
    fn default() -> Self {
        Self {
            name: "novo-app".to_string(),
            lang: "rust".to_string(),
            license: "GPL-3.0".to_string(),
            target_dir: None,
            profile_url: Some(DEFAULT_PROFILE_URL.to_string()),
            profile_version: Some(DEFAULT_PROFILE_VERSION.to_string()),
            desc: None,
            site_type: Some("app".to_string()),
            owner: Some(DEFAULT_OWNER.to_string()),
            run_assemble: true,
            install_hooks: true,
            remote: false,
            private: false,
            server_url: None,
            forge_host: None,
            genesis_ticket: 1,
        }
    }
}

#[derive(Serialize)]
struct GostProfileToml {
    url: String,
    version: String,
    languages: Vec<String>,
}

/// Resolves profile aliases (`lilya`, `lumen`, `kollontai`) or URLs to a canonical base URL.
pub fn resolve_profile_url(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("lilya")
        || trimmed.eq_ignore_ascii_case("lumen")
        || trimmed.eq_ignore_ascii_case("default")
    {
        return DEFAULT_PROFILE_URL.to_string();
    }
    if trimmed.eq_ignore_ascii_case("kollontai") {
        return "https://kollontai.2lp.in".to_string();
    }
    trimmed
        .strip_suffix("/profile.md")
        .unwrap_or(trimmed)
        .trim_end_matches('/')
        .to_string()
}

/// Generates complete SPDX license text accepted by GOST / KOLLONTAI-017.
/// O job `notify` canônico da fase final de CI (Ticket #112 —
/// contrato em docs/api-and-contracts.md §4.2.2): última fase,
/// `if: success()`, manifesto montado dos descritores que os
/// demais jobs publicam, o mesmo `ci-manifest.json` publicado na
/// release `latest` antes do envio assinado ao receptor do #111.
/// `needs` lista todos os demais jobs do workflow — com o job
/// `version-bump` do gossnab#109, ele entra na lista e o notify
/// segue sendo a última fase.
pub fn notify_job_yaml(needs: &[&str]) -> String {
    let mut yaml = String::new();
    yaml.push_str("  notify:\n");
    yaml.push_str("    # Fase final canônica (gossnab#112): avisa o Gossnab uma\n");
    yaml.push_str("    # única vez por (repo, SHA), com o manifesto de artefatos.\n");
    yaml.push_str(&format!("    needs: [{}]\n", needs.join(", ")));
    yaml.push_str("    if: success()\n");
    yaml.push_str("    runs-on: ubuntu-latest\n");
    yaml.push_str("    permissions:\n      contents: write\n");
    yaml.push_str(
        "    steps:\n\
         \x20     - name: Baixar os descritores dos artefatos\n\
         \x20       uses: actions/download-artifact@v4\n\
         \x20       continue-on-error: true\n\
         \x20       with:\n\
         \x20         pattern: descriptor-*\n\
         \x20         path: descriptors\n\
         \x20         merge-multiple: true\n\
         \x20     - name: Montar o manifesto\n\
         \x20       id: manifest\n\
         \x20       run: |\n\
         \x20         count=$(find descriptors -name '*.json' 2>/dev/null | wc -l)\n\
         \x20         echo \"count=$count\" >> \"$GITHUB_OUTPUT\"\n\
         \x20         if [ \"$count\" -gt 0 ]; then\n\
         \x20           jq -s '{repo: \"${{ github.repository }}\", sha: \"${{ github.sha }}\", artifacts: .}' descriptors/*.json > ci-manifest.json\n\
         \x20         fi\n\
         \x20     - name: Publicar o manifesto na release latest\n\
         \x20       if: steps.manifest.outputs.count != '0'\n\
         \x20       env:\n\
         \x20         GH_TOKEN: ${{ github.token }}\n\
         \x20       run: |\n\
         \x20         gh release view latest >/dev/null 2>&1 || gh release create latest --prerelease --title \"latest (CI)\"\n\
         \x20         gh release upload latest ci-manifest.json --clobber\n\
         \x20     - name: Notificar o Gossnab (ci_ready)\n\
         \x20       if: steps.manifest.outputs.count != '0'\n\
         \x20       env:\n\
         \x20         GOSSNAB_NOTIFY_SECRET: ${{ secrets.GOSSNAB_NOTIFY_SECRET }}\n\
         \x20       run: |\n\
         \x20         sig=$(openssl dgst -sha256 -hmac \"$GOSSNAB_NOTIFY_SECRET\" ci-manifest.json | sed 's/^.*= //')\n\
         \x20         curl -fsS -X POST https://gossnab.2lp.in/api/v1/webhooks/github \\\n\
         \x20           -H \"X-GitHub-Event: ci_ready\" \\\n\
         \x20           -H \"X-Hub-Signature-256: sha256=$sig\" \\\n\
         \x20           -H \"Content-Type: application/json\" \\\n\
         \x20           --data-binary @ci-manifest.json\n",
    );
    yaml
}

pub fn generate_license_text(spdx: &str, project_name: &str) -> String {
    let year = "2026";

    match spdx.trim() {
        "GPL-3.0" | "GPLv3" => format!(
            "GNU GENERAL PUBLIC LICENSE\n\
             Version 3, 29 June 2007\n\n\
             Copyright (C) {} {}\n\n\
             This program is free software: you can redistribute it and/or modify\n\
             it under the terms of the GNU General Public License as published by\n\
             the Free Software Foundation, either version 3 of the License, or\n\
             (at your option) any later version.\n\n\
             This program is distributed in the hope that it will be useful,\n\
             but WITHOUT ANY WARRANTY; without even the implied warranty of\n\
             MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the\n\
             GNU General Public License for more details.\n",
            year, project_name
        ),
        "AGPL-3.0" | "AGPLv3" => format!(
            "GNU AFFERO GENERAL PUBLIC LICENSE\n\
             Version 3, 19 November 2007\n\n\
             Copyright (C) {} {}\n\n\
             This program is free software: you can redistribute it and/or modify\n\
             it under the terms of the GNU Affero General Public License as published by\n\
             the Free Software Foundation, either version 3 of the License, or\n\
             (at your option) any later version.\n",
            year, project_name
        ),
        "Apache-2.0" | "Apache" => format!(
            "Apache License\n\
             Version 2.0, January 2004\n\
             http://www.apache.org/licenses/\n\n\
             Copyright {} {}\n\n\
             Licensed under the Apache License, Version 2.0 (the \"License\");\n\
             you may not use this file except in compliance with the License.\n\
             You may obtain a copy of the License at\n\n\
                 http://www.apache.org/licenses/LICENSE-2.0\n\n\
             Unless required by applicable law or agreed to in writing, software\n\
             distributed under the License is distributed on an \"AS IS\" BASIS,\n\
             WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.\n\
             See the License for the specific language governing permissions and\n\
             limitations under the License.\n",
            year, project_name
        ),
        "CC-BY-SA-4.0" | "CC-BY-SA" => {
            "Creative Commons Attribution-ShareAlike 4.0 International (CC-BY-SA 4.0)\n\n\
             You are free to:\n\
             - Share — copy and redistribute the material in any medium or format\n\
             - Adapt — remix, transform, and build upon the material for any purpose, even commercially.\n\n\
             Under the following terms:\n\
             - Attribution — You must give appropriate credit, provide a link to the license,\n\
               and indicate if changes were made.\n\
             - ShareAlike — If you remix, transform, or build upon the material, you must\n\
               distribute your contributions under the same license as the original.\n"
                .to_string()
        }
        "MIT" => format!(
            "MIT License\n\n\
             Copyright (c) {} {}\n\n\
             Permission is hereby granted, free of charge, to any person obtaining a copy\n\
             of this software and associated documentation files (the \"Software\"), to deal\n\
             in the Software without restriction, including without limitation the rights\n\
             to use, copy, modify, merge, publish, distribute, sublicense, and/or sell\n\
             copies of the Software, and to permit persons to whom the Software is\n\
             furnished to do so, subject to the following conditions:\n\n\
             The above copyright notice and this permission notice shall be included in all\n\
             copies or substantial portions of the Software.\n\n\
             THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR\n\
             IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,\n\
             FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE\n\
             AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER\n\
             LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,\n\
             OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE\n\
             SOFTWARE.\n",
            year, project_name
        ),
        _ => format!(
            "Software License: {}\nCopyright (c) {} {}\n",
            spdx, year, project_name
        ),
    }
}

fn normalized_languages(raw_lang: &str) -> Vec<String> {
    let items: Vec<String> = raw_lang
        .split(',')
        .map(|s| s.trim().to_lowercase())
        .map(|s| match s.as_str() {
            "ts" | "js" | "typescript" => "javascript".to_string(),
            _ => s,
        })
        .filter(|s| !s.is_empty() && s != "generic" && s != "none")
        .collect();
    if items.is_empty() {
        vec!["shell".to_string()]
    } else {
        items
    }
}

fn write_gost_anatomy(
    root: &Path,
    opts: &ScaffoldOptions,
    desc: &str,
    owner: &str,
) -> Result<(), String> {
    let gost_dir = root.join(".gost");
    fs::create_dir_all(&gost_dir).map_err(|e| e.to_string())?;

    let prof_url = resolve_profile_url(opts.profile_url.as_deref().unwrap_or(DEFAULT_PROFILE_URL));
    let prof_ver = opts
        .profile_version
        .as_deref()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or(DEFAULT_PROFILE_VERSION)
        .to_string();
    let langs = normalized_languages(&opts.lang);

    let profile_toml = toml::to_string_pretty(&GostProfileToml {
        url: prof_url,
        version: prof_ver,
        languages: langs.clone(),
    })
    .map_err(|e| format!("Falha ao serializar .gost/profile.toml: {}", e))?;
    fs::write(gost_dir.join("profile.toml"), profile_toml).map_err(|e| e.to_string())?;

    let site_type = opts
        .site_type
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("app");

    let metadata = serde_json::json!({
        "schema_version": "1.0.0",
        "slug": opts.name,
        "title": opts.name,
        "site_type": site_type,
        "tagline": desc,
        "summary": desc,
        "abstract": format!("Projeto {} estruturado conforme a norma GOST v3 e o perfil Lilya.", opts.name),
        "tags": ["gost", "gosplan", langs[0], "transfeminist"],
        "icon": "📦",
        "theme": {
            "bg_color": "#1e1e2e",
            "accent_color": "#cba6f7"
        }
    });
    let meta_json = serde_json::to_string_pretty(&metadata)
        .map_err(|e| format!("Falha ao serializar .gost/metadata.json: {}", e))?;
    fs::write(gost_dir.join("metadata.json"), format!("{}\n", meta_json))
        .map_err(|e| e.to_string())?;

    let delivery_toml = format!(
        "# Manifesto Declarativo de Entrega Contínua (CD) — {}\n\
         # Princípio de presença ativa (GOST v3)\n\n\
         [sites]\n\
         target = \"cloudflare-pages\"\n\
         domain = \"{}.2lp.in\"\n\
         dir = \"site\"\n",
        opts.name, opts.name
    );
    fs::write(gost_dir.join("delivery.toml"), delivery_toml).map_err(|e| e.to_string())?;

    let cccprc = format!(
        "agent_var_lang = portuguese\n\
         primary_forge_type = forgejo\n\
         primary_forge_domain = {}\n\
         primary_owner = {}\n\
         primary_repo = {}\n\
         primary_ssh_url = git@{}:{}/{}.git\n\
         mirrors = codeberg,github\n\
         mirror_owner = {}\n",
        DEFAULT_FORGE_DOMAIN,
        owner,
        opts.name,
        DEFAULT_FORGE_DOMAIN,
        owner,
        opts.name,
        DEFAULT_MIRROR_OWNER
    );
    fs::write(root.join(".cccprc"), cccprc).map_err(|e| e.to_string())?;
    Ok(())
}

fn write_common_files(
    root: &Path,
    opts: &ScaffoldOptions,
    desc: &str,
    prof_ver: &str,
) -> Result<(), String> {
    fs::write(root.join("VERSION"), DEFAULT_VERSION_CONTENT).map_err(|e| e.to_string())?;

    let changelog = "# Changelog\n\n\
        All notable changes to this project will be documented in this file.\n\n\
        The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),\n\
        and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).\n\n\
        ## [Unreleased]\n\n\
        ### Added\n\
        - Inicialização do repositório em conformidade com a norma GOST v3.\n";
    fs::write(root.join("CHANGELOG.md"), changelog).map_err(|e| e.to_string())?;

    let license_text = generate_license_text(&opts.license, &opts.name);
    fs::write(root.join("LICENSE"), license_text).map_err(|e| e.to_string())?;

    let editorconfig = "root = true\n\n\
        [*]\n\
        charset = utf-8\n\
        end_of_line = lf\n\
        insert_final_newline = true\n\
        trim_trailing_whitespace = true\n\
        indent_style = space\n\
        indent_size = 4\n\n\
        [*.md]\n\
        trim_trailing_whitespace = false\n";
    fs::write(root.join(".editorconfig"), editorconfig).map_err(|e| e.to_string())?;

    let stack_ignores = match opts.lang.to_lowercase().as_str() {
        "rust" => "/target/\n**/*.rs.bk\n",
        "python" => "__pycache__/\n*.py[cod]\n.venv/\n",
        "ts" | "js" | "javascript" | "typescript" => "/node_modules/\n/dist/\n/build/\n",
        _ => "/target/\n/build/\n/dist/\n",
    };
    let gitignore = format!(
        "# Dependências e artefatos de compilação\n\
         {stack_ignores}\n\
         # Caches e arquivos locais\n\
         .cache/\n\
         .local/\n\
         .env\n\
         *.tmp\n\
         *.log\n\
         .DS_Store\n\n\
         # Metadados de agentes locais\n\
         .antigravity/\n"
    );
    fs::write(root.join(".gitignore"), gitignore).map_err(|e| e.to_string())?;

    let readme = format!(
        "# {}\n\n\
         {}\n\n\
         ## Conformidade GOST\n\n\
         Este projeto adota a norma **[GOST](https://gost.2lp.in)** e o perfil **[Lilya](https://lilya.2lp.in)** (`{}`).\n\
         - **Linguagens:** `{}`\n\
         - **Licença:** `{}`\n\n\
         ```bash\n\
         cccp check --strict\n\
         ```\n\n\
         Desenvolvido com carinho travesti e rigor de engenharia no ecossistema [lumen.pink](https://lumen.pink).\n",
        opts.name, desc, prof_ver, opts.lang, opts.license
    );
    fs::write(root.join("README.md"), readme).map_err(|e| e.to_string())?;

    let site_dir = root.join("site");
    fs::create_dir_all(&site_dir).map_err(|e| e.to_string())?;
    let headers = "/*\n  X-Content-Type-Options: nosniff\n  X-Frame-Options: DENY\n  Referrer-Policy: strict-origin-when-cross-origin\n";
    fs::write(site_dir.join("_headers"), headers).map_err(|e| e.to_string())?;

    let index_html = format!(
        "<!DOCTYPE html>\n\
         <html lang=\"pt-BR\">\n\
         <head>\n\
           <meta charset=\"UTF-8\">\n\
           <meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\n\
           <title>{0} — Documentação</title>\n\
           <style>\n\
             body {{ font-family: monospace, sans-serif; max-width: 800px; margin: 40px auto; padding: 0 20px; background: #1e1e2e; color: #cdd6f4; line-height: 1.6; }}\n\
             a {{ color: #cba6f7; }}\n\
           </style>\n\
         </head>\n\
         <body>\n\
           <h1>{0}</h1>\n\
           <p>{1}</p>\n\
           <footer>\n\
             <p>Licença {2} · <a href=\"https://travesti.2lp.in/\">travesti.2lp.in</a> · <a href=\"https://lumen.pink\">lumen.pink</a></p>\n\
           </footer>\n\
         </body>\n\
         </html>\n",
        opts.name, desc, opts.license
    );
    fs::write(site_dir.join("index.html"), index_html).map_err(|e| e.to_string())?;

    let workflows_dir = root.join(".forgejo/workflows");
    fs::create_dir_all(&workflows_dir).map_err(|e| e.to_string())?;
    let ci_steps = match opts.lang.to_lowercase().as_str() {
        "rust" => {
            "      - name: Format Check\n        run: cargo fmt --check\n\
             \n      - name: Clippy Check (Zero Warnings)\n        run: cargo clippy --all-targets -- -D warnings\n\
             \n      - name: Run Tests\n        run: cargo test --all-targets\n"
        }
        "python" => {
            "      - name: Format Check\n        run: black --check .\n\
             \n      - name: Run Tests\n        run: pytest\n"
        }
        "ts" | "js" | "javascript" | "typescript" => {
            "      - name: Format Check\n        run: npx prettier --check .\n\
             \n      - name: Run Tests\n        run: npm test\n"
        }
        _ => {
            "      - name: Format Check\n        run: npx prettier --check site/ README.md\n"
        }
    };
    let ci_yml = format!(
        "name: CI\n\n\
         on:\n\
           push:\n\
             branches: [main]\n\
           pull_request:\n\
             branches: [main]\n\n\
         concurrency:\n\
           group: ${{{{ github.workflow }}}}-${{{{ github.ref }}}}\n\
           cancel-in-progress: true\n\n\
         jobs:\n\
           check:\n\
             runs-on: ubuntu-latest\n\
             steps:\n\
               - uses: https://{0}/actions/checkout@v4\n\
         {1}\n\
               - name: GOST Compliance Audit\n\
                 run: |\n\
                   if command -v cccp >/dev/null 2>&1; then\n\
                     cccp check --strict\n\
                   fi\n",
        DEFAULT_FORGE_DOMAIN, ci_steps
    );
    // A fase final canônica do #112 fecha o workflow gerado: o
    // notify precisa de todos os jobs que o molde cria (hoje, só o
    // check; o version-bump do gossnab#109 entra no needs quando o
    // molde o gerar).
    let ci_yml = format!("{}\n{}", ci_yml, notify_job_yaml(&["check"]));
    fs::write(workflows_dir.join("ci.yml"), ci_yml).map_err(|e| e.to_string())?;

    Ok(())
}

fn write_stack_files(root: &Path, opts: &ScaffoldOptions, desc: &str) -> Result<(), String> {
    match opts.lang.to_lowercase().as_str() {
        "rust" => {
            let cargo_toml = format!(
                "[package]\n\
                 name = \"{}\"\n\
                 version = \"0.1.0-dev.1\"\n\
                 edition = \"2024\"\n\
                 description = \"{}\"\n\
                 license = \"{}\"\n\n\
                 [dependencies]\n\n\
                 [profile.release]\n\
                 opt-level = 3\n\
                 lto = \"fat\"\n\
                 codegen-units = 1\n\
                 panic = \"abort\"\n\
                 strip = true\n",
                opts.name, desc, opts.license
            );
            fs::write(root.join("Cargo.toml"), cargo_toml).map_err(|e| e.to_string())?;

            let src_dir = root.join("src");
            fs::create_dir_all(&src_dir).map_err(|e| e.to_string())?;
            let lib_rs = format!(
                "//! {}\n\n\
                 pub const VERSION: &str = env!(\"CARGO_PKG_VERSION\");\n\n\
                 pub fn hello() -> &'static str {{\n    \"Hello, Gosplan!\"\n}}\n",
                opts.name
            );
            fs::write(src_dir.join("lib.rs"), lib_rs).map_err(|e| e.to_string())?;
        }
        "python" => {
            let pkg_name = opts.name.replace('-', "_");
            let pyproject = format!(
                "[project]\n\
                 name = \"{}\"\n\
                 version = \"0.1.0.dev1\"\n\
                 description = \"{}\"\n\
                 license = {{ text = \"{}\" }}\n\
                 requires-python = \">=3.12\"\n",
                opts.name, desc, opts.license
            );
            fs::write(root.join("pyproject.toml"), pyproject).map_err(|e| e.to_string())?;

            let pkg_dir = root.join("src").join(&pkg_name);
            fs::create_dir_all(&pkg_dir).map_err(|e| e.to_string())?;
            fs::write(
                pkg_dir.join("__init__.py"),
                format!(
                    "\"\"\"{}.\"\"\"\n\n__version__ = \"0.1.0-dev.1\"\n",
                    opts.name
                ),
            )
            .map_err(|e| e.to_string())?;
        }
        "ts" | "js" | "javascript" | "typescript" => {
            let package_json = serde_json::json!({
                "name": opts.name,
                "version": "0.1.0-dev.1",
                "description": desc,
                "license": opts.license,
                "type": "module",
                "scripts": {
                    "test": "node --test"
                }
            });
            let serialized = serde_json::to_string_pretty(&package_json)
                .map_err(|e| format!("Falha ao serializar package.json: {}", e))?;
            fs::write(root.join("package.json"), format!("{}\n", serialized))
                .map_err(|e| e.to_string())?;

            let src_dir = root.join("src");
            fs::create_dir_all(&src_dir).map_err(|e| e.to_string())?;
            fs::write(
                src_dir.join("index.ts"),
                "export const VERSION = \"0.1.0-dev.1\";\n",
            )
            .map_err(|e| e.to_string())?;
        }
        "shell" => {
            let bin_dir = root.join("bin");
            fs::create_dir_all(&bin_dir).map_err(|e| e.to_string())?;
            let script = format!(
                "#!/usr/bin/env sh\nset -eu\n# {}\necho \"Hello, Gosplan!\"\n",
                opts.name
            );
            fs::write(bin_dir.join(format!("{}.sh", opts.name)), script)
                .map_err(|e| e.to_string())?;
        }
        _ => {}
    }
    Ok(())
}

/// Cria o diretório de destino e roda `git init` — nenhum arquivo de
/// anatomia é gravado aqui. É o passo local que precede o `cccp start`
/// no rito do Dia Zero (gossnab#92).
fn init_local_repo(opts: &ScaffoldOptions) -> Result<PathBuf, String> {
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

    let init_res = Command::new("git")
        .args(["init", "-b", "main"])
        .current_dir(&root)
        .output()
        .map_err(|e| format!("Falha ao executar 'git init': {}", e))?;

    if !init_res.status.success() {
        return Err("Falha ao inicializar repositório Git".to_string());
    }

    Ok(root)
}

/// Grava a anatomia mínima do perfil sobre um repo já iniciado.
fn write_anatomy(root: &Path, opts: &ScaffoldOptions) -> Result<(), String> {
    let desc = opts
        .desc
        .as_deref()
        .filter(|d| !d.trim().is_empty())
        .unwrap_or("Repositório provisionado sob conformidade com a norma GOST v3.");
    let owner = opts
        .owner
        .as_deref()
        .filter(|o| !o.trim().is_empty())
        .unwrap_or(DEFAULT_OWNER);
    let prof_ver = opts
        .profile_version
        .as_deref()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or(DEFAULT_PROFILE_VERSION);

    write_gost_anatomy(root, opts, desc, owner)?;
    write_common_files(root, opts, desc, prof_ver)?;
    write_stack_files(root, opts, desc)?;
    Ok(())
}

pub fn scaffold_repository(opts: &ScaffoldOptions) -> Result<PathBuf, String> {
    let root = init_local_repo(opts)?;
    write_anatomy(&root, opts)?;
    Ok(root)
}

fn run_cccp_step(root: &Path, args: &[&str], label: &str) {
    match Command::new("cccp").arg("-C").arg(root).args(args).output() {
        Ok(out) if out.status.success() => {
            println!("  ✓ {}", label);
        }
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr);
            eprintln!(
                "  ! Aviso ao executar '{}' ({}): {}",
                label,
                out.status,
                err.trim()
            );
        }
        Err(e) => {
            eprintln!(
                "  ! Aviso: 'cccp' não disponível para '{}' ({}). Execute manualmente depois.",
                label, e
            );
        }
    }
}

/// Configura ou atualiza o remote `origin` de forma idempotente em um repositório Git local.
pub fn configure_git_origin(root: &Path, ssh_url: &str) -> Result<(), String> {
    let check = Command::new("git")
        .args(["remote", "get-url", "origin"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("Falha ao verificar remote origin: {}", e))?;

    let args = if check.status.success() {
        ["remote", "set-url", "origin", ssh_url]
    } else {
        ["remote", "add", "origin", ssh_url]
    };

    let status = Command::new("git")
        .args(args)
        .current_dir(root)
        .status()
        .map_err(|e| format!("Falha ao configurar remote origin '{}': {}", ssh_url, e))?;

    if status.success() {
        Ok(())
    } else {
        Err(format!("git remote {:?} retornou erro", args))
    }
}

/// Dependências injetáveis do rito do Dia Zero (gossnab#92): a
/// consulta do ticket de inauguração na forja e a invocação do
/// `cccp start`. Em produção são a forja real e o processo `cccp`;
/// nos testes, falsas que gravam a ordem das chamadas.
pub struct DayZeroDeps<'a> {
    pub check_ticket:
        &'a dyn Fn(&crate::forges::RepoForgeInfo, u64) -> Result<crate::forges::ForgeIssue, String>,
    pub run_start: &'a dyn Fn(&Path, u64, &crate::forges::RepoForgeInfo) -> Result<(), String>,
}

/// Executa o rito do Dia Zero do `gn new` (spec-92): parâmetros
/// obrigatórios e perfil válido, **verificação prévia** do ticket de
/// inauguração na forja, init local sem arquivos, `cccp start` e só
/// então a anatomia, com o `origin` apontando para o repo que já
/// existe na forja. O `gn new` não cria repo nem ticket — verifica os
/// que a operadora criou; qualquer falha antes da anatomia aborta sem
/// criar nada (e a falha do start remove o diretório recém-iniciado).
pub fn run_day_zero(opts: &ScaffoldOptions, deps: &DayZeroDeps) -> Result<PathBuf, String> {
    use crate::forges::{build_ssh_remote_url, parse_remote_url};

    // 1. Parâmetros obrigatórios (emenda 14747): forja e norma/perfil.
    let forge_host = opts
        .forge_host
        .as_deref()
        .map(str::trim)
        .filter(|h| !h.is_empty())
        .ok_or_else(|| {
            "ERR_DAYZERO_FORGE_REQUIRED: a forja é parâmetro obrigatório do Dia Zero \
             (ex.: --forge gambi.2lp.in) — sem ela não há onde verificar o ticket de inauguração."
                .to_string()
        })?;
    let profile_input = opts
        .profile_url
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .ok_or_else(|| {
            "ERR_DAYZERO_PROFILE_REQUIRED: a norma/perfil é parâmetro obrigatório do Dia Zero \
             (ex.: --profile lilya) — a anatomia nasce sob um perfil declarado."
                .to_string()
        })?;

    // 2. Perfil válido: a resolução precisa render uma URL http(s).
    let profile_url = resolve_profile_url(profile_input);
    if !profile_url.starts_with("https://") && !profile_url.starts_with("http://") {
        return Err(format!(
            "ERR_DAYZERO_PROFILE_INVALID: o perfil '{}' não resolve para uma URL http(s) (resolvido: '{}') — use um apelido conhecido (lilya, kollontai) ou a URL base do perfil.",
            profile_input, profile_url
        ));
    }

    let owner = opts
        .owner
        .as_deref()
        .filter(|o| !o.trim().is_empty())
        .unwrap_or(DEFAULT_OWNER);
    let info = parse_remote_url(&format!("https://{}/{}/{}", forge_host, owner, opts.name))
        .ok_or_else(|| {
            format!(
                "ERR_DAYZERO_FORGE_REQUIRED: não foi possível montar as coordenadas do repo em '{}' para {}/{}",
                forge_host, owner, opts.name
            )
        })?;

    // 3. Verificação prévia do ticket de inauguração — antes de
    // qualquer ação local, inclusive da criação do diretório.
    let ticket = opts.genesis_ticket;
    let issue = (deps.check_ticket)(&info, ticket).map_err(|e| {
        format!(
            "ERR_DAYZERO_TICKET_NOT_FOUND: o ticket de inauguração #{} não foi confirmado em {} ({}) — crie o repo e abra o ticket de inauguração na forja antes de rodar o gn new. Detalhe: {}",
            ticket, forge_host, info.repo_url(), e
        )
    })?;
    if issue.state != "open" {
        return Err(format!(
            "ERR_DAYZERO_TICKET_CLOSED: o ticket de inauguração #{} existe em {}, mas está '{}' — o Dia Zero exige o ticket aberto.",
            ticket, forge_host, issue.state
        ));
    }
    println!(
        "  ✓ Ticket de inauguração #{} confirmado aberto em {}: {}",
        ticket, forge_host, issue.title
    );

    // 4. Init local, sem gravar arquivo algum.
    let root = init_local_repo(opts)?;

    // 5. cccp start (contrato do cccp#209) — antes do primeiro arquivo.
    if let Err(e) = (deps.run_start)(&root, ticket, &info) {
        // Sem estado parcial silencioso: o diretório recém-iniciado
        // (que contém só o .git) é removido.
        let _ = fs::remove_dir_all(&root);
        return Err(format!(
            "ERR_DAYZERO_START_FAILED: o 'cccp start {}' falhou e o diretório '{}' foi removido, sem anatomia gravada. Detalhe: {}",
            ticket,
            root.display(),
            e
        ));
    }
    println!(
        "  ✓ cccp start {} executado — branch do ticket ativa antes do primeiro arquivo",
        ticket
    );

    // 6. Anatomia, sobre a branch que o start abriu.
    write_anatomy(&root, opts)?;
    println!(
        "  ✓ Anatomia mínima gravada conforme o perfil {}",
        profile_url
    );

    // 7. Origin: o repo já existe na forja.
    let ssh_url = build_ssh_remote_url(forge_host, owner, &opts.name);
    configure_git_origin(&root, &ssh_url)?;
    println!("  ✓ Remote 'origin' configurado: {}", ssh_url);

    Ok(root)
}

/// Executor de produção do `cccp start` (contrato do cccp#209):
/// falha do start é fatal para o rito, diferente dos pós-passos que
/// só avisam.
fn run_cccp_start(
    root: &Path,
    ticket: u64,
    info: &crate::forges::RepoForgeInfo,
) -> Result<(), String> {
    let repo_coord = format!("{}/{}", info.owner, info.repo);
    let ticket_str = ticket.to_string();
    let out = Command::new("cccp")
        .arg("-C")
        .arg(root)
        .args([
            "start",
            &ticket_str,
            "--forge",
            &info.host,
            "--repo",
            &repo_coord,
        ])
        .output()
        .map_err(|e| format!("falha ao executar 'cccp start': {}", e))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "cccp start saiu com {}: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// Pós-passo remoto do Dia Zero: registra o repo no catálogo SSOT do
/// Gossnab e registra o webhook, quando há servidor configurado.
/// (A criação do repo e do ticket NÃO mora mais aqui: é ato prévio da
/// operadora, verificado pelo `run_day_zero`.)
pub fn finish_remote_day_zero(root: &Path, opts: &ScaffoldOptions) -> Result<(), String> {
    let owner = opts
        .owner
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(DEFAULT_OWNER);
    let desc = opts
        .desc
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Componente do ecossistema Lumen Pink em conformidade com a norma GOST.");
    let forge_host = opts
        .forge_host
        .as_deref()
        .filter(|h| !h.trim().is_empty())
        .unwrap_or(DEFAULT_FORGE_DOMAIN);
    let ssh_url = crate::forges::build_ssh_remote_url(forge_host, owner, &opts.name);

    if let Ok(server_url) = crate::config::resolve_server_url(opts.server_url.as_deref()) {
        let entry = crate::models::RepoEntry {
            name: opts.name.clone(),
            forge: "gambi".to_string(),
            slug: format!("{}/{}", owner, opts.name),
            aliases: vec![format!("gambi:{}/{}", owner, opts.name)],
            description: desc.to_string(),
            topics: vec![],
            license: opts.license.clone(),
            website: "".to_string(),
            is_upstream: true,
            is_mirror: false,
            open_tickets: Some(1),
            ci_status: vec![],
            canonical_url: Some(ssh_url.clone()),
            server_host: Some(DEFAULT_FORGE_DOMAIN.to_string()),
        };
        let ingest_url = format!("{}/api/v1/catalog/ingest", server_url.trim_end_matches('/'));
        match ureq::post(&ingest_url).send_json(vec![entry]) {
            Ok(resp) if resp.status() == 200 || resp.status() == 201 => {
                println!("  ✓ Catálogo SSOT Gossnab atualizado ({})", server_url);
            }
            Ok(resp) => {
                eprintln!(
                    "  ! Aviso: catálogo Gossnab retornou HTTP {}",
                    resp.status()
                );
            }
            Err(e) => {
                eprintln!("  ! Aviso: falha ao registrar no catálogo Gossnab: {}", e);
            }
        }
    } else {
        eprintln!(
            "  ! Aviso: servidor Gossnab não configurado; pulando registro no catálogo e webhook."
        );
    }

    if crate::config::resolve_server_url(opts.server_url.as_deref()).is_ok() {
        crate::hooks::cmd_hook_register(root, None, None, opts.server_url.as_deref())?;
    }

    Ok(())
}

pub fn cmd_new(opts: &ScaffoldOptions) -> Result<(), String> {
    println!(
        "★ [GOSSNAB NEW] Dia Zero de '{}' ({license}, {lang})...",
        opts.name,
        license = opts.license,
        lang = opts.lang
    );
    if opts.remote || opts.private {
        println!(
            "  ! Aviso: --remote/--private são legado — o rito do Dia Zero é o comportamento padrão do gn new e NÃO cria repo nem ticket na forja (verifica os que já existem)."
        );
    }

    let client = crate::forges::ForgeClient::new();
    let deps = DayZeroDeps {
        check_ticket: &|info: &crate::forges::RepoForgeInfo, number: u64| {
            client.fetch_single_issue(info, number)
        },
        run_start: &run_cccp_start,
    };
    let path = run_day_zero(opts, &deps)?;

    if opts.run_assemble {
        run_cccp_step(&path, &["gost", "setup"], "cccp gost setup");
    }
    if opts.install_hooks {
        run_cccp_step(
            &path,
            &["hook", "--install", "--force"],
            "cccp hook --install",
        );
    }
    finish_remote_day_zero(&path, opts)?;

    println!(
        "✓ Repositório provisionado com sucesso em: {}",
        path.display()
    );
    println!("  Próximos passos:");
    println!("    cd {}", path.display());
    println!("    cccp check --strict");
    println!("    gossnab ticket list");
    Ok(())
}
