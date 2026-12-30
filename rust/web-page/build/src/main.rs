//! Builds the kit's web page into a folder that `kit-web` serves: `cargo run -p build-page -- <folder>`. The folder gets
//! `index.html`, the compiled page (`page.js`, `page_bg.wasm`), its styles and its fonts.

mod styles;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::{env, fs};

use wasm_bindgen_cli_support::Bindgen;

const TARGET: &str = "wasm32-unknown-unknown";
const PACKAGE: &str = "kit-page";

/// The folder cargo builds into: this program stands in `<folder>/<profile>/`.
fn cargo_folder() -> Result<PathBuf, Box<dyn Error>> {
    let program = env::current_exe()?;
    Ok(program.ancestors().nth(2).ok_or("this program stands in no cargo folder")?.to_path_buf())
}

fn compiled(page: &Path) -> Result<PathBuf, Box<dyn Error>> {
    let folder = cargo_folder()?;
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = Command::new(cargo).current_dir(page).args(["build", "--release", "--target", TARGET, "--package", PACKAGE, "--target-dir"]).arg(&folder).status()?;
    if !status.success() {
        return Err("the page did not compile".into());
    }
    Ok(folder.join(TARGET).join("release").join(PACKAGE).with_extension("wasm"))
}

fn build(out: &Path) -> Result<(), Box<dyn Error>> {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).parent().ok_or("the page's folder is gone")?.to_path_buf();
    let look = page.join("../../ui");
    fs::create_dir_all(out)?;
    Bindgen::new().input_path(compiled(&page)?).web(true)?.typescript(false).out_name("page").generate(out)?;
    styles::write(&look.join("src"), &look.join("node_modules/@fontsource-variable"), out)?;
    fs::copy(look.join("public/favicon.svg"), out.join("favicon.svg"))?;
    fs::copy(page.join("index.html"), out.join("index.html"))?;
    Ok(())
}

fn main() -> ExitCode {
    let Some(out) = env::args_os().nth(1) else {
        eprintln!("usage: build-page <folder to write the page into>");
        return ExitCode::FAILURE;
    };
    match build(Path::new(&out)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("build-page: {why}");
            ExitCode::FAILURE
        }
    }
}
