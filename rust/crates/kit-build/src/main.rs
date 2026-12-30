fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let code = kit_build::run_copy::answer(&args);
    std::process::exit(code.unwrap_or_else(|| kit_build::entry::main(args.iter().map(|arg| arg.to_string_lossy().into_owned()).collect())));
}
