//! Text with the words that are searched for marked. It is drawn as text, never as markup.

use leptos::either::Either;
use leptos::prelude::*;

use crate::rules::marked::pieces;

pub fn highlighted(text: String, words: Memo<String>) -> impl IntoView {
    move || {
        let words = words.get();
        if words.trim().is_empty() {
            return Either::Left(text.clone());
        }
        let piece = |(text, is_hit): (String, bool)| if is_hit { Either::Left(view! { <mark class="search-hit">{text}</mark> }) } else { Either::Right(view! { <span>{text}</span> }) };
        Either::Right(pieces(&text, &words).into_iter().map(piece).collect_view())
    }
}
