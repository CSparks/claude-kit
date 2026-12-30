//! The checkout `code`, `sym` and `file` search (scripts/code-root.mjs): the one of the nearest work store above the caller,
//! unless the caller stands in another git checkout.

use kit_base::jspath::{self, Style};
use kit_base::local_files;
use kit_base::local_path::LocalPath;
use kit_base::paths::git_root;
use kit_store::store_link::checkout_of_store_root;
use kit_store::unbounded::{is_unbounded, resolve_store_root};

use crate::ctx::Ctx;

fn contains(ctx: &Ctx, dir: &str, path: &str) -> bool {
    let real = |path: &str| local_files::real(path).unwrap_or_else(|| ctx.resolve(path));
    let rel = jspath::relative(Style::native(), &real(dir), &real(path));
    !rel.starts_with("..") && !jspath::is_absolute(Style::native(), &rel)
}

pub fn code_root(ctx: &Ctx, cwd: &str, explicit: Option<&LocalPath>) -> String {
    let checkout_of = |root: &str| checkout_of_store_root(root, &ctx.registry, &ctx.registry_file);
    let repo = || Some(git_root(cwd, &ctx.env)).filter(|repo| !repo.is_empty());
    if let Some(root) = explicit {
        return checkout_of(root.as_str());
    }
    match resolve_store_root(cwd, &ctx.env).filter(|store| !is_unbounded(store, &ctx.env, cwd)) {
        Some(store) => {
            let checkout = checkout_of(&store);
            if contains(ctx, &checkout, cwd) { checkout } else { repo().unwrap_or(checkout) }
        }
        None => repo().unwrap_or_else(|| checkout_of(&resolve_store_root(cwd, &ctx.env).unwrap_or_else(|| cwd.to_string()))),
    }
}
