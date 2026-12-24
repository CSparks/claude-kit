//! The one route for vendoring an unmodified third-party tree into a repo (hooks/lib/vendor-route.mjs).

pub const VENDOR_ROUTE: [&str; 6] = [
    "Vendoring a third-party tree verbatim (a crate copied from the cargo registry into patches/), when the maintainer asked for it:",
    "list its folder once in the .claude-kit-ignore.yaml at the root of the repo that holds it (a submodule has its own):",
    "    \"*\":",
    "      - rust/patches/**",
    "Every check then skips that folder: cp -r copies it and an Edit patches its over-long files. Commit the entry with the tree.",
    "Ordinary source stays gated.",
];
