# Deliberate differences from the JavaScript (kit-store share 5)

Each makes a check stricter, never looser. The tests are in `holes.rs`.

| Input | JavaScript | Rust | Ticket |
|---|---|---|---|
| a tree tag naming a network or device path (`\\server`, `//server`, `\\?\`, `\\.\`) | the path is looked up and may become the dispatch's tree | refused before any file or git call: the session checkout counts | KIT-T2283 |
| a transcript naming a longer run id or file name that holds the finished run's (`j-1-ab` for `j-1-a`) | the run counts as seen | the run stays unread | KIT-T2283 |

The folder match and the script text of the process stop were closed in both (KIT-T2299), so they are not differences.
