#![cfg(any(
    all(windows, target_arch = "x86_64"),
    all(
        any(target_os = "macos", target_os = "linux"),
        any(target_arch = "aarch64", target_arch = "x86_64")
    )
))]

use std::{
    path::Path,
    process::{Command, Output},
};

fn check(output: Output, code: i32, expected: &str) {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    println!("{}\n{stdout}{stderr}", output.status);
    assert_eq!(output.status.code(), Some(code));
    assert!(
        stdout.contains(expected) || stderr.contains(expected),
        "missing {expected:?}"
    );
}

fn check_binaries(prefix: &Path, mut command: impl FnMut(&Path) -> Command) {
    for name in ["crapy", "cargo-crapy"] {
        let path = prefix.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        let mut installed = |args: &[&str]| {
            println!("{} {args:?}", path.display());
            command(&path).args(args).output().unwrap()
        };
        check(installed(&["--version"]), 0, env!("CARGO_PKG_VERSION"));
        check(
            installed(&["examples/review/shipping.ts"]),
            1,
            "CRAPy  REVIEW",
        );
        check(
            installed(&["examples/review/shipping-fixed.ts"]),
            0,
            "CRAPy  CONTINUE",
        );
    }
}

#[cfg(unix)]
mod unix {
    use super::{check, check_binaries};
    use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

    fn install(pinned: bool, bad_checksum: bool) {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let tools = root.join("tools");
        let fixture = root.join("fixture");
        let home = root.join("home");
        for dir in [&tools, &fixture, &home] {
            fs::create_dir(dir).unwrap();
        }
        let (target, checksum) = match (std::env::consts::OS, std::env::consts::ARCH) {
            ("macos", "aarch64") => ("aarch64-apple-darwin", "shasum"),
            ("macos", "x86_64") => ("x86_64-apple-darwin", "shasum"),
            ("linux", "aarch64") => ("aarch64-unknown-linux-gnu", "sha256sum"),
            ("linux", "x86_64") => ("x86_64-unknown-linux-gnu", "sha256sum"),
            _ => panic!("unsupported release platform"),
        };
        for name in [
            "uname", "mktemp", "mkdir", "rm", "awk", "grep", "tar", "gzip", "install", "cp",
            checksum,
        ] {
            let source = ["/usr/bin", "/bin"]
                .iter()
                .map(|dir| Path::new(dir).join(name))
                .find(|path| path.is_file())
                .unwrap_or_else(|| panic!("missing system utility {name}"));
            std::os::unix::fs::symlink(source, tools.join(name)).unwrap();
        }

        for (name, binary) in [
            ("crapy", env!("CARGO_BIN_EXE_crapy")),
            ("cargo-crapy", env!("CARGO_BIN_EXE_cargo-crapy")),
        ] {
            fs::copy(binary, fixture.join(name)).unwrap();
        }
        let tag = concat!("v", env!("CARGO_PKG_VERSION"));
        let archive = format!("crapy-{tag}-{target}.tar.gz");
        let command = |program: &str| {
            let mut command = Command::new(tools.join(program));
            command
                .env_clear()
                .env("HOME", &home)
                .env("PATH", &tools)
                .env("TMPDIR", root)
                .current_dir(&fixture);
            command
        };
        check(
            command("tar")
                .args(["-czf", &archive, "crapy", "cargo-crapy"])
                .output()
                .unwrap(),
            0,
            "",
        );
        let mut hash = command(checksum);
        if checksum == "shasum" {
            hash.args(["-a", "256"]);
        }
        let digest = hash.arg(&archive).output().unwrap();
        assert!(digest.status.success(), "{digest:?}");
        let mut sums = String::from_utf8(digest.stdout).unwrap();
        if bad_checksum {
            let wrong = if sums.starts_with('0') { "1" } else { "0" };
            sums.replace_range(..1, wrong);
        }
        fs::write(fixture.join("SHA256SUMS"), sums).unwrap();

        let curl = tools.join("curl");
        fs::write(
            &curl,
            r#"#!/bin/sh
set -eu
[ "$#" -eq 4 ] && [ "$1" = -fsSL ] && [ "$3" = -o ] || exit 90
case "$4" in
  SHA256SUMS|"$ARCHIVE") ;;
  *) exit 91 ;;
esac
[ "$2" = "$RELEASE_URL/$4" ] || exit 92
cp "$FIXTURE/$4" "$4"
"#,
        )
        .unwrap();
        fs::set_permissions(curl, fs::Permissions::from_mode(0o755)).unwrap();

        let prefix = if pinned {
            root.join("custom bin")
        } else {
            home.join(".local/bin")
        };
        let binaries = ["crapy", "cargo-crapy"];
        if bad_checksum {
            fs::create_dir_all(&prefix).unwrap();
            for name in binaries {
                fs::write(prefix.join(name), format!("previous {name}")).unwrap();
            }
        }
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut installer = Command::new("/bin/sh");
        installer
            .env_clear()
            .env("HOME", &home)
            .env("PATH", &tools)
            .env("TMPDIR", root)
            .env("FIXTURE", &fixture)
            .env("ARCHIVE", &archive)
            .env(
                "RELEASE_URL",
                format!(
                    "https://github.com/danibram/CRAPy/releases/{}",
                    if pinned {
                        format!("download/{tag}")
                    } else {
                        "latest/download".into()
                    }
                ),
            )
            .arg(repo.join("install.sh"));
        if pinned {
            installer.env("CRAPY_BIN_DIR", &prefix).arg(tag);
        }
        let output = installer.output().unwrap();
        if bad_checksum {
            check(output, 1, &format!("{archive}: FAILED"));
            for name in binaries {
                assert_eq!(
                    fs::read_to_string(prefix.join(name)).unwrap(),
                    format!("previous {name}")
                );
            }
            return;
        }

        check(output, 0, "Installed in ");
        check_binaries(&prefix, |binary| {
            let mut command = Command::new(binary);
            command
                .env_clear()
                .env("HOME", &home)
                .env("PATH", &tools)
                .current_dir(repo);
            command
        });
    }

    #[test]
    fn cr017_default_empty_prefix() {
        install(false, false);
    }

    #[test]
    fn cr017_pinned_custom_prefix() {
        install(true, false);
    }

    #[test]
    fn cr017_bad_checksum_preserves_binaries() {
        install(true, true);
    }
}

#[cfg(windows)]
#[test]
fn cr017_windows_release_guide() {
    use std::{env, fs};

    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let guide = fs::read_to_string(repo.join("docs/releases.md"))
        .unwrap()
        .replace("\r\n", "\n");
    let (_, block) = guide.split_once("```powershell\n").unwrap();
    let (block, _) = block.split_once("\n```").unwrap();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let fixture = root.join("fixture");
    fs::create_dir(&fixture).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_crapy"), fixture.join("crapy.exe")).unwrap();
    fs::copy(
        env!("CARGO_BIN_EXE_cargo-crapy"),
        fixture.join("cargo-crapy.exe"),
    )
    .unwrap();
    let script = r#"$ErrorActionPreference = 'Stop'
function Install-FromGuide {
__GUIDE__
}
$version = $env:FIXTURE_TAG
$file = "crapy-$version-x86_64-pc-windows-msvc.zip"
$zip = Join-Path $PWD "fixture/$file"
Compress-Archive -Path fixture/crapy.exe, fixture/cargo-crapy.exe -DestinationPath $zip
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash
$badHash = '0' * 64
"$badHash  $file" | Set-Content fixture/SHA256SUMS

function Invoke-WebRequest($Uri, $OutFile) {
    $base = "https://github.com/danibram/CRAPy/releases/download/$env:FIXTURE_TAG"
    $name = Split-Path $OutFile -Leaf
    if (($name -cne "crapy-$env:FIXTURE_TAG-x86_64-pc-windows-msvc.zip" -and $name -cne 'SHA256SUMS') -or $Uri -cne "$base/$name") {
        throw "Unexpected download $Uri"
    }
    Copy-Item -LiteralPath (Join-Path $PWD "fixture/$name") -Destination $OutFile
}

$clean = $env:LOCALAPPDATA
$env:LOCALAPPDATA = Join-Path $clean 'existing install'
$prefix = Join-Path $env:LOCALAPPDATA 'CRAPy'
New-Item -ItemType Directory -Force $prefix | Out-Null
$names = 'crapy.exe', 'cargo-crapy.exe'
foreach ($name in $names) {
    Set-Content -LiteralPath (Join-Path $prefix $name) -Value "previous $name" -NoNewline
}
try {
    Install-FromGuide
    throw 'Guide accepted a bad checksum'
} catch {
    if ($_.Exception.Message -cne 'Checksum mismatch') { throw }
}
foreach ($name in $names) {
    if ((Get-Content -LiteralPath (Join-Path $prefix $name) -Raw) -cne "previous $name") {
        throw "Bad checksum replaced $name"
    }
}
Write-Output 'Checksum mismatch preserved both executables'
$env:LOCALAPPDATA = $clean
if (Test-Path -LiteralPath (Join-Path $clean 'CRAPy')) { throw 'Expected an empty prefix' }
"$hash  $file" | Set-Content fixture/SHA256SUMS
Install-FromGuide
exit $LASTEXITCODE
"#
    .replace("__GUIDE__", block);
    let pwsh = env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .map(|dir| dir.join("pwsh.exe"))
        .find(|path| path.is_absolute() && path.is_file())
        .unwrap_or_else(|| {
            Path::new(&env::var_os("SystemRoot").unwrap())
                .join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
        });
    println!("Testing the release guide with {}", pwsh.display());
    let empty_path = root.join("empty");
    fs::create_dir(&empty_path).unwrap();
    check(
        Command::new(pwsh)
            .args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg(script)
            .env("FIXTURE_TAG", concat!("v", env!("CARGO_PKG_VERSION")))
            .env("PATH", &empty_path)
            .env("LOCALAPPDATA", root)
            .env("TEMP", root)
            .env("TMP", root)
            .current_dir(root)
            .output()
            .unwrap(),
        0,
        env!("CARGO_PKG_VERSION"),
    );
    check_binaries(&root.join("CRAPy"), |binary| {
        let mut command = Command::new(binary);
        command
            .env("PATH", &empty_path)
            .env("LOCALAPPDATA", root)
            .current_dir(repo);
        command
    });
}
