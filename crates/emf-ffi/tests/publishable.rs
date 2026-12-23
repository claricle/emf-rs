//! `cargo publish` rejects a path dependency that carries no `version`, so the
//! dependency on the parser crate must name the version this workspace releases.

#[test]
fn the_parser_dependency_names_the_workspace_version() {
    let manifest = include_str!("../Cargo.toml");
    let line = manifest
        .lines()
        .find(|line| line.trim_start().starts_with("eikogram-emf-core"))
        .expect("emf-ffi depends on eikogram-emf-core");
    let expected = format!("version = \"{}\"", env!("CARGO_PKG_VERSION"));
    assert!(
        line.contains(&expected),
        "dependency line `{line}` must contain `{expected}` to be publishable"
    );
}
