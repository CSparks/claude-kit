//! One question with its answers, the newest first. The older ones are closed unless the search finds its words in one.

use leptos::either::Either;
use leptos::prelude::*;

use crate::parts::highlight::highlighted;
use crate::parts::markdown::markdown;
use crate::rules::time::{full, short};
use crate::server::types::{Answer, Question};

fn answer(Answer { at, text }: Answer, words: Memo<String>) -> impl IntoView {
    let shown = move || {
        if words.with(|words| words.trim().is_empty()) {
            Either::Left(markdown(&text, "question-answer-text"))
        } else {
            Either::Right(view! { <p class="question-answer-text">{highlighted(text.clone(), words)}</p> })
        }
    };
    view! { <div class="ans">{shown}<small>{format!("Answered {}", full(&at))}</small></div> }
}

fn earlier(answers: Vec<Answer>, words: Memo<String>) -> impl IntoView {
    let texts: Vec<String> = answers.iter().map(|answer| answer.text.to_lowercase()).collect();
    let is_found = Memo::new(move |_| {
        let words = words.get().trim().to_lowercase();
        !words.is_empty() && texts.iter().any(|text| text.contains(&words))
    });
    view! {
        <details class="question-earlier" open=is_found>
            <summary>{format!("Earlier answers ({})", answers.len())}</summary>
            {answers.into_iter().map(|one| answer(one, words)).collect_view()}
        </details>
    }
}

pub fn question(question: Question, words: Memo<String>, shows_project: bool) -> impl IntoView {
    let Question { id, asked, project_name, words: heading, message, status, mut answers, dismissed, unseen } = question;
    let newest = answers.pop().map(|newest| answer(newest, words));
    answers.reverse();
    let whole = (message != heading).then(|| view! { <details class="question-message"><summary>"The whole message"</summary><p>{highlighted(message, words)}</p></details> });
    view! {
        <article class=if unseen { "faq unread" } else { "faq" } id=id>
            <h3 class="fq">{highlighted(heading, words)}</h3>
            <div class="fmeta">
                <span class=format!("stat {status}")>{status.clone()}</span>
                {unseen.then(|| view! { <span class="mk new" role="img" aria-label="New answer"></span> })}
                {shows_project.then(|| view! { <span class="proj">{project_name}</span> })}
                <span>{format!("Asked {}", short(&asked))}</span>
            </div>
            {newest}
            {(!answers.is_empty()).then(|| earlier(answers, words))}
            {(status == "open").then(|| view! { <div class="ans none"><p>"No answer yet."</p></div> })}
            {dismissed.map(|dismissed| view! { <p class="note">{format!("Not a question: {}", dismissed.reason)}</p> })}
            {whole}
        </article>
    }
}
