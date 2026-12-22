<!-- part of the yajna skill, written by `yajna skill` -->

# Data

A file too large for git goes into a data store, outside it, and an `ART` page in git says what it is and names it by its
hash.

```
yajna data add <file>… --project PRJ-… [--run RUN-…]     # store it, and write its ART page
yajna data push [--to <store>]                           # copy to another store
yajna data get [ART-…|RUN-…|<path>…]                     # write it out where its page says, checked
yajna data status                                        # what is here, and which stores hold it
yajna data check --staged                                # before a commit: staged files too large for git
```

- **Nothing over 5 MB goes into git** (`[data] git_max`). `data check --staged` lists such files with the command that stores
  each, and exits 1. An agent asks before adding anything over a few MB to git itself.
- **Adding** stores the file in this machine's `local` store, leaves it where it was, and writes a page with `store: xet`, its
  hashes, `size` and `path`: where `data get` writes it, `data/<ART id>/<name>` for a file from outside the repo, its own
  path for one inside, added to `.gitignore`. What versions or files share is stored once.
- **A folder** (an imaging session, a dataset) is one page, a bundle: `yajna data add <folder>`. `data get --only '*.tif'` writes
  out part of it.
- **A run's outputs** of 1 MB or more (`[data] outputs_min`) are stored when `run record --outputs` or `result --outputs` records
  them; `yajna data get RUN-…` brings them back, never over a changed one.
- **Stores** are named per machine in `~/.config/yajna/config.toml`; `[data] push` in `yajna.toml` lists those `data push` copies
  to, and `data pull` brings what `local` lacks. A store on another machine needs only ssh, sh and tar there.

  ```toml
  [stores]
  lab  = "/mnt/lab-storage/yajna-store"
  gpu1 = { ssh = "gpu1", path = "/data/yajna-store" }
  ```

- **Removing is a person's to ask for.** `yajna data free <ART…>` deletes a written-out copy that is unchanged and stored.
  `yajna data drop <ART…> --from <store>` removes data from a store, once `[data] copies` others (1 when unset) hold it
  whole.
- `[data] compression = "zstd"` makes images and tables much smaller, readable by yajna only; the default, `lz4`, is the Xet
  format's own.
- A page that only names a path (`store: path`) is stored with `yajna data add --art ART-… [<path>]`.
