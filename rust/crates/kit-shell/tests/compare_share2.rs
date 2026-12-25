//! Share 2 of kit-shell (inert) gives the same answers as the JavaScript it ports, the listed differences aside.

mod common;
mod share2;

#[test]
fn share2_agrees_with_javascript() {
    let ctx = share2::Context::new();
    common::compare("share2", |name, input| ctx.answer(name, input));
}
