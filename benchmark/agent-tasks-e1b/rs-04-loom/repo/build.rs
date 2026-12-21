// Purpose: Rebuild fresh copies that share a Cargo target directory.
// Invariants: Copies can have matching file timestamps and different source code.
// Verify: cargo test --offline --quiet

fn main() {
    println!("cargo::rerun-if-changed=.");
}
