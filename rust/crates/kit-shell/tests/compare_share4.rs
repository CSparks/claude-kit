//! Share 4 of kit-shell (hits) gives the same answers as the JavaScript it ports, the listed differences aside.

mod common;
mod share4;

#[test]
fn share4_agrees_with_javascript() {
    let ctx = share4::Context::new();
    common::compare("share4", |name, input| ctx.answer(name, input));
}
