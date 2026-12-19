#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--fluw-hook") {
        std::process::exit(fluw_lib::run_hook(&args));
    }
    if args.get(1).map(String::as_str) == Some("--fluw-mcp") {
        std::process::exit(fluw_lib::run_mcp(&args));
    }
    fluw_lib::run()
}
