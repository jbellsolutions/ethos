//! Orgo computer provider — wire-protocol adapter.
//!
//! One process per operation: read exactly one JSON request from stdin,
//! write exactly one JSON response to stdout, exit. Implements the
//! `buzz-computer-provider` contract (docs/computer-provider.md).

use std::io::Read;

fn main() {
    let _ = rustls::crypto::ring::default_provider().install_default();

    let mut input = String::new();
    if let Err(e) = std::io::stdin().read_to_string(&mut input) {
        eprintln!("could not read the request from stdin: {e}");
        std::process::exit(1);
    }

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");

    let output = rt.block_on(ethos_computer::handle_wire_request(&input));
    println!("{output}");
}
