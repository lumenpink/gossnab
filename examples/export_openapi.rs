use std::fs;

fn main() {
    let yaml = gossnab::openapi_yaml().expect("Failed to serialize OpenAPI to YAML");
    fs::write("docs/openapi.yaml", yaml).expect("Failed to write docs/openapi.yaml");
    println!("Successfully exported docs/openapi.yaml");
}
