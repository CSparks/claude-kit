# Deliberate differences from the JavaScript (kit-store share 4)

Each makes a check stricter, never looser.

| Input | JavaScript | Rust | Ticket |
|---|---|---|---|
| git cannot list the changes of a claimed file (not a repository, no HEAD, git fails) | the file counts as clean and the claim is dropped | the claim is kept | KIT-T2283 |
| a claimed file whose name holds pathspec characters (`a[1].rs`) after a commit of `a1.rs` | the claim is released | the claim is kept | KIT-T2283 |
| a claimed file whose name starts or ends with a space | dropped: the listed name is trimmed | kept | KIT-T2283 |
| a claim or holder registry entry that cannot be read | no claim | an error for the caller to refuse on | KIT-T2283 |
| a transcript that cannot be read, asked for the turn's tool calls | no calls | no answer (`None`) | KIT-T2283 |
| an inbox note that cannot be read | skipped | listed as waiting | KIT-T2283 |
| a capability table that cannot be read | `jobBlock` throws | an error for the caller to refuse on | KIT-T2283 |
| an inbox that exists and cannot be listed | throws | listed as one waiting note | KIT-T2283 |
| a cached waste measurement that is `null` or half written | used as "no waste" | measured again | KIT-T2283 |

The waste cache is written to a new file and renamed into place; the JavaScript writes it in place.
