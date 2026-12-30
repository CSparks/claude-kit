//! The styles and fonts of the page, written as one style sheet beside a folder of fonts.

use std::path::Path;
use std::{fs, io};

/// The style files under the source folder, in the order the browser must read them: a later one wins over an earlier one.
const STYLES: &[&str] = &[
    "components/Pager.css",
    "shell/tabs/ProjectChoices.css",
    "shell/tabs/PhoneSwitcher.css",
    "shell/tabs/ProjectPicker.css",
    "shell/tabs/ProjectTabBar.css",
    "shell/Toast.css",
    "shell/Dropdown.css",
    "shell/TopBar.css",
    "shell/AppShell.css",
    "components/Modal.css",
    "components/ticket/NewTicketForm.css",
    "shell/ProjectHead.css",
    "components/Badge.css",
    "screens/kanban/Kanban.css",
    "components/ProjectSection.css",
    "pages/AllBoards.css",
    "components/QuestionsBanner.css",
    "screens/home/Home.css",
    "components/toolbar/Toolbar.css",
    "screens/overview/Overview.css",
    "screens/settings/Settings.css",
    "components/Markdown.css",
    "components/ticket/ActivityStream.css",
    "components/ticket/Chip.css",
    "components/ticket/NotesLog.css",
    "pages/TicketDetail.css",
    "screens/mentions/Mentions.css",
    "components/Highlight.css",
    "screens/questions/Questions.css",
    "App.css",
    "styles/tokens.css",
    "index.css",
];
const FONTS: [&str; 2] = ["hanken-grotesk", "jetbrains-mono"];
/// How a font's own style sheet names its files.
const FONT_FILE: &str = "url(./files/";

fn read(path: &Path) -> io::Result<String> {
    fs::read_to_string(path).map_err(|why| io::Error::new(why.kind(), format!("{}: {why}", path.display())))
}

/// Copies the files a font's style sheet names and the licence they are given under, and gives the sheet with their new places.
fn font(from: &Path, name: &str, out: &Path) -> io::Result<String> {
    let folder = from.join(name);
    let sheet = read(&folder.join("index.css"))?;
    for file in sheet.split(FONT_FILE).skip(1).filter_map(|rest| rest.split(')').next()) {
        fs::copy(folder.join("files").join(file), out.join("fonts").join(file))?;
    }
    fs::copy(folder.join("LICENSE"), out.join("fonts").join(format!("{name}-LICENSE.txt")))?;
    Ok(sheet.replace(FONT_FILE, "url(/fonts/"))
}

/// Writes `page.css` and `fonts/` into `out` from the styles in `styles` and the font packages in `fonts`.
pub fn write(styles: &Path, fonts: &Path, out: &Path) -> io::Result<()> {
    fs::create_dir_all(out.join("fonts"))?;
    let mut sheet = String::new();
    for name in FONTS {
        sheet += &font(fonts, name, out)?;
    }
    for name in STYLES {
        sheet += &read(&styles.join(name))?;
        sheet.push('\n');
    }
    fs::write(out.join("page.css"), sheet)
}
