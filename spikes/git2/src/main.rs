//! Phase 0 git2 spike: vendored libgit2 build on this Windows host.
//! If this compiles, `git2` can be used without a system libgit2.
//! Exercises: init a repo, write a file, stage it, commit, status.

use std::fs;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("rustyharness-git2-spike-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;

    let repo = git2::Repository::init(&dir)?;
    println!(
        "init: is_bare={} workdir={:?}",
        repo.is_bare(),
        repo.workdir()
    );

    fs::write(dir.join("hello.txt"), "hello git2\n")?;
    let mut index = repo.index()?;
    index.add_path(Path::new("hello.txt"))?;
    index.write()?;
    let tree_oid = index.write_tree()?;
    let tree = repo.find_tree(tree_oid)?;
    let sig = git2::Signature::now("Spike", "spike@example.invalid")?;
    let commit_oid = repo.commit(Some("HEAD"), &sig, &sig, "spike commit", &tree, &[])?;
    println!("commit: {commit_oid}");

    let statuses = repo.statuses(None)?;
    println!("status entries after commit: {}", statuses.len());
    println!(
        "HEAD: {}",
        repo.head()?
            .target()
            .map(|o| o.to_string())
            .unwrap_or_default()
    );
    let _ = fs::remove_dir_all(&dir);
    println!("OK");
    Ok(())
}
