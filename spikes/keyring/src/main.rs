//! Phase 0 keyring spike: add/read/delete against Windows Credential
//! Manager. Usage: `keyring-spike set|get|delete`
//! Run `set` in one process invocation and `get` in a *separate*
//! invocation to prove persistence across restarts.

const SERVICE: &str = "RustyHarness-spike";
const USER: &str = "test-user";
const VALUE: &str = "phase0-test-secret";

fn entry() -> Result<keyring::Entry, keyring::Error> {
    keyring::Entry::new(SERVICE, USER)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "get".into());
    match mode.as_str() {
        "set" => {
            entry()?.set_password(VALUE)?;
            println!("set: stored password for {SERVICE}/{USER}");
        }
        "get" => match entry()?.get_password() {
            Ok(v) => {
                println!("get: retrieved password = {v:?}");
                println!("get: matches expected = {}", v == VALUE);
            }
            Err(e) => {
                println!("get: error: {e}");
                std::process::exit(2);
            }
        },
        "delete" => match entry()?.delete_credential() {
            Ok(()) => println!("delete: credential removed"),
            Err(e) => {
                println!("delete: error (may already be absent): {e}");
                std::process::exit(2);
            }
        },
        other => {
            eprintln!("usage: keyring-spike set|get|delete (got {other:?})");
            std::process::exit(1);
        }
    }
    Ok(())
}
