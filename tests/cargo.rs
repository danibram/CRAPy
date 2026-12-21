use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::tempdir;

#[test]
fn cargo_subcommand_matches_the_cli_outside_a_rust_project() {
    let root = tempdir().unwrap();
    let bin = Path::new(env!("CARGO_BIN_EXE_cargo-crapy"))
        .parent()
        .unwrap();
    let mut paths = vec![bin.to_owned()];
    paths.extend(env::split_paths(&env::var_os("PATH").unwrap()));
    let path = env::join_paths(paths).unwrap();
    let home = tempdir().unwrap();
    fs::create_dir(root.path().join("crapy")).unwrap();
    fs::write(
        root.path().join("crapy/demo.py"),
        "def cost(x):\n    return x\n",
    )
    .unwrap();
    fs::write(root.path().join("limits.toml"), "parameters = 0").unwrap();
    for (args, exit) in [
        (vec!["--version"], 0),
        (vec!["--help"], 0),
        (vec!["--json"], 0),
        (vec!["crapy", "--functions"], 0),
        (vec!["crapy", "--config", "limits.toml", "--json"], 1),
        (vec!["missing", "--json"], 2),
        (vec!["crapy", "--ratchet", "--json"], 2),
    ] {
        let direct = Command::new(env!("CARGO_BIN_EXE_crapy"))
            .current_dir(root.path())
            .args(&args)
            .output()
            .unwrap();
        let via_cargo = Command::new(env!("CARGO"))
            .current_dir(root.path())
            .env("PATH", &path)
            .env("CARGO_HOME", home.path())
            .arg("crapy")
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(direct.status.code(), Some(exit));
        assert_eq!(via_cargo.status.code(), Some(exit), "{via_cargo:?}");
        assert_eq!(via_cargo.stdout, direct.stdout, "{args:?}");
    }
}
