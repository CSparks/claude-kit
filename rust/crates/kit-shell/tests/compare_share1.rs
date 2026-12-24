//! Share 1 of kit-shell gives the same answers as the JavaScript it ports.

mod common;
mod share1;

#[test]
fn share1_agrees_with_javascript() {
    let ctx = share1::Context::new();
    common::compare("share1", |name, input| ctx.answer(name, input));
}
