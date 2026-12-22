<!-- part of the yajna skill, written by `yajna skill` -->

# Exporting, importing and moving out

**To an institution's ELN.** `yajna export` cuts a read-only bundle of the pages changed since the last one (`--dry-run`, `--since
<commit>`, or IDs): a page of HTML each, their markdown, a manifest and checksums, under `~/.cache/yajna/exports/`. The
notebook must validate and have nothing uncommitted. Commit the row it adds to `notes/exports.tsv`, and upload the bundle by
hand. Nobody edits there, and nothing comes back.

**From Benchling.** `yajna import benchling exports/ --project PRJ-0004 --dry-run` reads files exported by hand: a GenBank record
becomes a `MAT` page, an entry saved as the API gives it an `EXP` page. Parts bound to Benchling are named, not imported.
Importing the same files again skips them.

**A project into a repo of its own.** `yajna graduate PRJ-0002 --to github:ada/growth`, with the new repo checked out empty beside
the lab (or `--into <path>`), when its owner asks:

- its code moves with its history and becomes the root of the new repo; its notebook goes with it, its page as
  `notes/README.md`, `PRJ-0001`. Experiments and runs keep their IDs, and links to what stays in the lab gain its
  namespace;
- the lab's page says `status: moved` and where to, and the lab's copy is never edited again;
- the commits its runs and reviews name become those of the new history; what has no match is reported, and such a run gets
  `commit: unknown` and why (`--commits-only` does this part alone);
- left to do: `nix flake lock`, the commits in both repos, the new one's remote and push, and a log line.
