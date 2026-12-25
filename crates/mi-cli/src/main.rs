fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = mi_macos::maybe_handle_macos_perm_probe_cli(&args, None) {
        std::process::exit(code);
    }
    let code = mi_cli::cli::run(&args);
    std::process::exit(code);
}
