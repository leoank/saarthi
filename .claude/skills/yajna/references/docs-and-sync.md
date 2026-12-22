<!-- part of the yajna skill, written by `yajna skill` -->

# Documents and Google Docs

Documents for people (meeting notes, proposals, reports, admin) are `DOC` pages:

```
yajna new doc "Committee meeting" --kind meeting --dir thesis   # meeting, proposal, report, admin, logistics, note
yajna adopt thesis/g2a-proposal.md --type doc --kind proposal --dry-run   # a file that exists becomes a page
```

- Ask where one should live, if its owner has not said. The first in a directory outside `notes/` adds that directory to
  `[docs] dirs`. Only files there with a yajna `id` are pages.
- **A meeting document is a series**: a `## <date>` section each, the newest first, with agenda, notes, decisions, actions as
  checkboxes and transcript; `date` is the latest.
- **`yajna adopt`** keeps a file's body and history and renames it to begin with its ID, so say so, and run `--dry-run`
  first. A `doc` stays in its directory, any other type moves to where it lives.

## Google Docs

People who never open the repo read and comment there. A page with `sync: {provider: gdoc, mode: publish}` is published; a
document is from the start.

```
yajna sync login --client client_secret.json   # once, by the owner of the documents
yajna sync --dry-run                            # what would be made or changed
yajna sync [ID …]                               # publish, and bring comments back
yajna sync pull [ID …]                          # for mode: mirror, bring edits back too
```

- The document keeps its address for good, and its folder follows the page's.
- Comments come back under the page's `## Review` as checkboxes. Tick one to resolve it there at the next sync. That section
  is never published.
- **`mode: mirror`** brings edits back: `yajna sync pull` merges them into the page as an uncommitted change. Show the owner the
  `git diff`, and leave conflict markers for them unless they ask. A mirror page is published only once it is
  committed. A pull can be thrown away and pulled again, but then `yajna sync` refuses to publish over what is not in
  the page: `--overwrite`, which discards the document's edits, is the owner's to ask for.
- A page that cites papers needs pandoc on PATH, for its *References*.
- The credentials are in `~/.config/yajna/gdoc.json`, never in a repo, and reach only documents yajna made.
