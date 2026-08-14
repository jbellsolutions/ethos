//! The mock computer provider (spec `docs/computer-provider.md`).
//!
//! One process per operation: read exactly one JSON request from stdin,
//! write exactly one JSON response to stdout, exit. The exit code carries
//! exactly one bit — 0 for a response that was produced, 1 for a failure to
//! produce one — matching `buzz-backend-kubernetes`'s provider ABI so a
//! caller doesn't need a second code path for "the harness protocol's
//! provider" versus "the computer contract's provider."

use std::io::Read;

fn main() {
    let mut input = String::new();
    if let Err(e) = std::io::stdin().read_to_string(&mut input) {
        eprintln!("could not read the request from stdin: {e}");
        std::process::exit(1);
    }
    println!("{}", buzz_computer_provider::respond_json(&input));
}
