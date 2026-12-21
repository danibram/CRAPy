// Purpose: Rebuild each checkout when several copies share a Cargo target directory.
// Invariants: Copies can preserve source timestamps across different implementations.
// Verify: cargo test --offline --quiet

fn main() {
    println!("cargo::rerun-if-changed=.");
}
