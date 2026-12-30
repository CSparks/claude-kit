//! The kit's web page: what waits on the maintainer, and the boards, questions and mentions of every project. It runs in the
//! browser and asks the server it came from (`kit-web`) for everything it shows. `cargo run -p build-page` builds it.

mod live;
mod parts;
mod rules;
mod screens;
mod server;
mod shell;
mod ticket;

fn main() {
    leptos::mount::mount_to_body(shell::App);
}
