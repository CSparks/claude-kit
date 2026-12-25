//! The options of each git subcommand that are known to run no program and write no file the call does not name. A call
//! is judged by its subcommand only when every option is here in exactly this spelling; an abbreviation, a bundle with a
//! letter not listed and any other option get no such verdict.
//!
//! A list is words: `-x` a flag (flags may be bundled), `-x:` takes a value attached or next, `-x?` takes only an
//! attached one, `-#` a number as in `-5`; `--name` stands alone, `--name=` carries its value, `--name:` takes it either
//! way.

const HELP: &str = "-h --help";

const DIFF: &str = "-p -u --patch -s --no-patch --stat --stat= --numstat --shortstat --dirstat --dirstat= --summary \
    --compact-summary --name-only --name-status --raw -M? -C? -B? --find-renames --find-renames= --find-copies \
    --no-renames -w --ignore-all-space -b --ignore-space-change --ignore-blank-lines --ignore-space-at-eol -U? \
    --unified= --color --color= --no-color --word-diff --word-diff= --color-words --diff-filter= --abbrev --abbrev= \
    --no-abbrev --full-index --binary --relative --relative= --no-ext-diff --no-textconv --cached --staged --check \
    --exit-code --quiet -q -R --merge-base -S: -G: --pickaxe-regex --patience --histogram --minimal --stat-width= \
    --src-prefix= --dst-prefix= --no-prefix -z -r --no-commit-id --root -t";

const LOG: &str = "--oneline --graph --all --branches --tags --remotes -n: -# --max-count: --skip: --since: --until: \
    --after: --before: --author: --committer: --grep: -i --regexp-ignore-case -E --extended-regexp -F --fixed-strings \
    --all-match --invert-grep --follow --reverse --no-merges --merges --first-parent --decorate --decorate= \
    --no-decorate --pretty --pretty= --format: --date: --parents --left-right --cherry-pick --count --topo-order \
    --date-order -g --walk-reflogs --reflog --not -L: --full-history --simplify-by-decoration --source --no-walk";

const COMMIT: &str = "-m: --message: -F: --file: -a --all --amend --no-edit -q --quiet -n --no-verify --allow-empty \
    --allow-empty-message -s --signoff -v --verbose -o --only -i --include --author: --date: --no-gpg-sign --fixup: \
    --squash: -C: --reuse-message: -c: --trailer: --no-status --dry-run --porcelain --short --branch";

/// The lists of one subcommand; empty for one that may run with no option at all.
fn lists(sub: &str) -> &'static [&'static str] {
    match sub {
        "log" | "show" | "rev-list" | "reflog" => &[DIFF, LOG],
        "diff" | "diff-files" | "diff-index" | "diff-tree" => &[DIFF],
        "commit" => &[COMMIT],
        "status" => &["-s --short -b --branch --porcelain --porcelain= -u? --untracked-files --untracked-files= \
            --ignored --ignored= -z -v --no-renames --renames --ahead-behind --no-ahead-behind --long \
            --ignore-submodules --ignore-submodules="],
        "add" => &["-A --all -u --update -N --intent-to-add -n --dry-run -f --force -v --verbose -p --patch --chmod= \
            --renormalize --sparse -i"],
        "push" => &["-u --set-upstream -f --force --force-with-lease --force-with-lease= -n --dry-run --tags \
            --follow-tags --no-verify -q --quiet -v --verbose --delete -d --atomic --porcelain --prune --all \
            --progress --no-progress -o:"],
        "pull" => &["--rebase --rebase= -r --ff-only --no-rebase --ff --no-ff --autostash --no-autostash -q --quiet -v \
            --prune -p --tags --no-tags --recurse-submodules --recurse-submodules= --no-edit --depth: --progress"],
        "fetch" => &["-p --prune --all --tags -t --no-tags -q --quiet -v --verbose --depth: --unshallow --dry-run -f \
            --force --recurse-submodules --recurse-submodules= --progress --prune-tags -a --append --multiple -j: \
            --jobs: --update-head-ok --shallow-since="],
        "clone" => &["-q --quiet --depth: --branch: -b: --single-branch --no-single-branch --recursive \
            --recurse-submodules --bare --mirror --no-checkout -n --local -l --no-local --no-hardlinks --shared -s \
            --filter= --sparse --progress --origin: -o: --no-tags"],
        "ls-remote" => &["--heads -h --tags -t --refs --exit-code --symref --get-url -q --quiet --sort="],
        "archive" => &["--format= -o: --output= --prefix= --remote= -l --list -v -#"],
        "grep" => &["-n --line-number -i --ignore-case -l --files-with-matches --name-only -L --files-without-match -c \
            --count -w --word-regexp -v --invert-match -E --extended-regexp -F --fixed-strings -G --basic-regexp -P \
            --perl-regexp -h -H -I --cached --untracked --no-index --heading --break -p --show-function -W \
            --function-context -e: -f: -A: -B: -C: -# -q --quiet --color --color= --no-color --full-name --and --or \
            --not --all-match -o --only-matching --max-depth: --threads: -z --column -m: --max-count: \
            --exclude-standard --no-exclude-standard"],
        "ls-files" => &["-m --modified -o --others -i --ignored -c --cached -d --deleted -s --stage -z -u --unmerged -k \
            --killed --exclude-standard --exclude: -x: --exclude-from= -X: --exclude-per-directory= --error-unmatch \
            --full-name --eol --directory --no-empty-directory -t -v -f --deduplicate --recurse-submodules --abbrev \
            --abbrev= --format="],
        "ls-tree" => &["-r -d -l -t -z --name-only --name-status --long --full-name --full-tree --abbrev --abbrev= \
            --format= --object-only"],
        "rev-parse" => &["--show-toplevel --abbrev-ref --abbrev-ref= --short --short= --verify -q --quiet --git-dir \
            --git-common-dir --is-inside-work-tree --is-inside-git-dir --is-bare-repository --show-prefix --show-cdup \
            --show-superproject-working-tree --absolute-git-dir --symbolic-full-name --symbolic --git-path: --all \
            --branches --tags --remotes --default: --sq --path-format= --is-shallow-repository"],
        "branch" => &["-a --all -r --remotes -v --verbose -l --list --show-current --contains --contains= \
            --no-contains --merged --no-merged --points-at: --sort= --format= -d --delete -D -m -M --move -c -C --copy \
            -f --force -u: --set-upstream-to= --unset-upstream -q --quiet --track --no-track -t --color --no-color \
            --column --no-column --abbrev="],
        "tag" => &["-l --list -a --annotate -m: -F: -d --delete -f --force -n? --sort= --format= --contains \
            --points-at: --merged -s -v"],
        "stash" => &["-m: --message: -u --include-untracked -a --all -k --keep-index --no-keep-index -p --patch --stat \
            --name-only --name-status -q --quiet -S --staged --index --oneline --format= --pretty= --date="],
        "checkout" => &["-b: -B: -q --quiet -f --force --track -t --no-track --detach --orphan: --ours --theirs \
            --merge -m -p --patch"],
        "switch" => &["-c: -C: --create: -q --quiet --detach -d -f --force --discard-changes --orphan: -m --merge -t \
            --track --no-track"],
        "restore" => &["--staged -S --worktree -W --source: -s: -p --patch -q --quiet --ours --theirs"],
        "reset" => &["--hard --soft --mixed --keep --merge -q --quiet -p --patch -N"],
        "rm" => &["-r -f --force --cached -q --quiet -n --dry-run --ignore-unmatch"],
        "mv" => &["-f --force -k -n --dry-run -v --verbose"],
        "merge" => &["--no-ff --ff --ff-only --squash --no-commit --commit --no-edit --abort --continue --quit -m: -F: \
            -X: --strategy-option= -q --quiet -v --stat --no-stat -n --no-verify --autostash \
            --allow-unrelated-histories --log"],
        "rebase" => &["-x: --exec: -i --interactive --continue --abort --skip --quit --onto: --autostash \
            --no-autostash --autosquash -r --rebase-merges -q --quiet -v --no-verify --keep-base --root -f \
            --force-rebase --no-ff --stat -X: --strategy-option= --update-refs --empty="],
        "merge-base" => &["--is-ancestor --fork-point --octopus -a --all --independent"],
        "remote" => &["-v --verbose -f --prune -n --push --all -t: -m:"],
        "worktree" => &["--porcelain -v --verbose -b: -f --force --detach"],
        "config" => &["--get --get-all --get-regexp --list -l --global --local --system --unset --unset-all --add \
            --replace-all --show-origin --show-scope --name-only -z --type= --bool --int --path --file: -f:"],
        "blame" | "annotate" => &["-L: -w -M? -C? -s -e -l -t --porcelain --line-porcelain --date: --abbrev="],
        "cat-file" => &["-p -t -s -e --batch --batch= --batch-check --batch-check= --batch-all-objects"],
        "for-each-ref" => &["--sort= --format: --count= --contains --merged --no-merged --points-at:"],
        "cherry-pick" | "revert" => {
            &["--continue --abort --skip --quit --no-commit -n -x -e --no-edit -m: -s --allow-empty"]
        }
        "apply" => &["--check --stat --numstat --summary --cached --index -R --reverse --3way -3 --whitespace= \
            --recount -v --verbose --include= --exclude= --directory= --reject"],
        "am" => &["--continue --abort --skip --3way -3"],
        "describe" => &["--tags --always --dirty --dirty= --long --abbrev= --match: --all --contains --exact-match"],
        "shortlog" => &["-s -n -e --all --summary --numbered --email"],
        "show-ref" => &["--verify --hash --heads --tags -q --quiet -d --dereference --abbrev --head"],
        "hash-object" => &["-w --stdin -t: --path="],
        "update-index" => &["--add --remove --chmod= --refresh --assume-unchanged --no-assume-unchanged \
            --skip-worktree --no-skip-worktree --cacheinfo: -q"],
        "check-ignore" => &["-v --verbose -q --quiet --no-index --stdin -n --non-matching -z"],
        "check-attr" => &["-a --all --stdin -z"],
        "symbolic-ref" => &["--short -q --quiet -d"],
        "update-ref" => &["-d -m: --no-deref"],
        "count-objects" => &["-v -H"],
        "gc" => &["--auto --prune= -q --quiet --aggressive"],
        "clean" => &["-n --dry-run -f -d -x -X -q --quiet -e:"],
        "submodule" => &["--init --recursive --remote --depth: --quiet -q --status --checkout --merge --rebase -b: \
            --force -f --cached --name:"],
        "notes" => &["-m: -F: -f --ref="],
        "name-rev" => &["--name-only --tags --always"],
        "bisect" => &["--term-old= --term-new= --no-checkout --first-parent"],
        "format-patch" => &["--stdout -o: -# -n --numbered"],
        "init" => &["--bare -q --quiet --initial-branch= -b:"],
        "fsck" => &["--full --no-dangling"],
        "version" => &["--build-options"],
        "difftool" | "mergetool" => &["-y --no-prompt -d --dir-diff --tool-help --stat --cached --staged"],
        _ => &[],
    }
}

fn listed(lists: &[&str], word: &str) -> bool {
    lists.iter().chain([&HELP]).any(|list| list.split_ascii_whitespace().any(|w| w == word))
}

/// What a listed option takes from the words after it, `None` for an option not listed.
fn long_option(lists: &[&str], option: &str) -> Option<bool> {
    match option.split_once('=') {
        Some((name, _)) => (listed(lists, &format!("{name}=")) || listed(lists, &format!("{name}:"))).then_some(false),
        None if listed(lists, option) => Some(false),
        None => listed(lists, &format!("{option}:")).then_some(true),
    }
}

/// As [`long_option`] for a single-dash word, read letter by letter.
fn short_bundle(lists: &[&str], bundle: &str) -> Option<bool> {
    if !bundle.is_empty() && bundle.bytes().all(|b| b.is_ascii_digit()) {
        return listed(lists, "-#").then_some(false);
    }
    for (at, letter) in bundle.char_indices() {
        let rest = &bundle[at + letter.len_utf8()..];
        if listed(lists, &format!("-{letter}:")) {
            return Some(rest.is_empty());
        }
        if listed(lists, &format!("-{letter}?")) {
            return Some(false);
        }
        if !listed(lists, &format!("-{letter}")) {
            return None;
        }
    }
    Some(false)
}

/// The first option of the call that is not on its subcommand's list. The words `bisect run` hands on are its command's.
pub fn unlisted_option<'a>(sub: &str, args: &'a [String]) -> Option<&'a str> {
    let lists = lists(sub);
    let mut words = args.iter();
    while let Some(word) = words.next() {
        if word == "--" || (sub == "bisect" && word == "run") {
            break;
        }
        let taken = match word.strip_prefix('-') {
            None | Some("") => continue,
            Some(rest) if rest.starts_with('-') => long_option(lists, word),
            Some(rest) => short_bundle(lists, rest),
        };
        match taken {
            Some(true) => {
                words.next();
            }
            Some(false) => {}
            None => return Some(word),
        }
    }
    None
}
