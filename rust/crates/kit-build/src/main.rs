fn main() {
    std::process::exit(kit_build::entry::main(std::env::args_os().skip(1).map(|arg| arg.to_string_lossy().into_owned()).collect()));
}
