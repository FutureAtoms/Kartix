use anyhow::Result;
use kartix_lib::provider::doc_gen::{
    check_generated_files, default_repo_root, generate_files, write_generated_files,
};
use kartix_lib::provider::registry::Registry;

fn main() -> Result<()> {
    let check_only = std::env::args().skip(1).any(|arg| arg == "--check");
    let registry = Registry::load();
    let generated = generate_files(&registry);
    let repo_root = default_repo_root();

    if check_only {
        check_generated_files(&repo_root, &generated)?;
        println!("provider docs are up to date");
    } else {
        write_generated_files(&repo_root, &generated)?;
        println!("generated {} provider docs", generated.len());
    }

    Ok(())
}
