//! Text of the stores as formatted content, in GitHub's kind of markdown. One line end is a line break, since the stores hold
//! prose written line by line. Markup in the text is shown as text, and a link that could run a script goes nowhere.

use comrak::{markdown_to_html, Options};
use leptos::prelude::*;

fn formatted(text: &str) -> String {
    let mut options = Options::default();
    options.extension.strikethrough = true;
    options.extension.table = true;
    options.extension.autolink = true;
    options.extension.tasklist = true;
    options.extension.footnotes = true;
    options.render.hardbreaks = true;
    options.render.tasklist_classes = true;
    options.render.escape = true;
    markdown_to_html(text, &options)
}

/// `class` joins the class of all formatted text.
pub fn markdown(text: &str, class: &str) -> impl IntoView {
    view! { <div class=format!("md {class}").trim_end().to_string() inner_html=formatted(text)></div> }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_is_text_and_a_script_link_goes_nowhere() {
        let html = formatted("<img src=x onerror=alert(1)>\n\na <b>word</b> [x](javascript:alert(1)) ![y](data:text/html,z)");
        assert!(!html.contains("<img src=\"x") && !html.contains("<b>") && !html.contains("javascript:") && !html.contains("data:"), "{html}");
        assert!(html.contains("&lt;b&gt;word&lt;/b&gt;"), "{html}");
    }

    #[test]
    fn it_is_the_markdown_of_github_with_line_breaks() {
        let html = formatted("one\ntwo ~~gone~~\n\n- [x] done\n\n| a | b |\n|---|:-:|\n| 1 | 2 |\n\nhttps://example.com");
        for part in ["one<br />\ntwo <del>gone</del>", "<table>", "type=\"checkbox\"", "checked", "<a href=\"https://example.com\">"] {
            assert!(html.contains(part), "{part} in {html}");
        }
    }
}
