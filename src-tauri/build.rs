fn main() {
    // sqlx::migrate! embeds the migrations at compile time, but Cargo will not
    // automatically rebuild the binary when only migration files change.
    println!("cargo:rerun-if-changed=src/db/migrations");
    tauri_build::build()
}
