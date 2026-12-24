fn main() {
    // Cargo does not notice new migration files on its own.
    println!("cargo:rerun-if-changed=../../docker/migrations");
}
