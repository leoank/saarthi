<!-- part of the yajna skill, written by `yajna skill` -->

# Protocols, materials and references

## Protocols

A `PRO` page is free markdown but for `## Steps`, an ordered list where a step may end with a block of attributes:

```markdown
## Steps
1. Thaw [[MAT-0210]] on ice. {duration: 15m, materials: [MAT-0210], check: "tube on ice"}
2. Add 200 uL of buffer to each tube. {duration: 5m, materials: [MAT-0042], volume: 200uL}
3. Spin at 4000 g. {duration: 10m, equipment: [EQP-0007], hazard: "balance the rotor"}
4. Incubate at 37C. {duration: 2h, wait: true, equipment: [EQP-0002]}
```

- Known attributes: `duration` (`15m`, `1h30m`, `90s`), `wait`, `parallel`, `materials`, `equipment`, `volume`, `temp`, `measure`,
  `record`, `check`, `hazard`, `checkpoint`, `actor`. Others are allowed.
- Steps are numbered from 1 without gaps. `PRO-0012@3.s4` is step 4 of version 3: raise `version` whenever a step changes, and
  say why under *Notes*.
- **A codified protocol's steps are generated.** With `stage: codified` they come from the Python file in `source:`,
  `notes/protocols/PRO-0012/protocol.py`. Change the code, raise the version in its `metadata` and on the page together,
  then `yajna-protocol page <page>`; never edit those steps by hand (`--check` fails when they are stale). The first time,
  `yajna-protocol page <page> --source <file>`. `yajna-protocol render <file> -p n=4` prints the steps for a run's parameters.

## Materials

Keep `status` (`in_stock`, `low`, `out`, `ordered`), `location` (freezer, rack, box, position), `quantity` and `unit` current.
A hardware part is a material of `kind: part`, with `supplier`, `part_number`, `url` and `lead_time`.

## References

Papers live in Zotero, exported to `references/library.bib`; a paper's citation key is its identity.

- Cite from any page: `the cloning chip of [@shih2015cloning]`. A page may add a bibliography of its own, `bibliography:
  proposal.bib`, relative to it.
- `yajna ref shih2015cloning` shows the entry and the pages that cite it; `--note` makes its reading note,
  `notes/references/shih2015cloning.md`, for what the paper means to this work.
- File a paper in Zotero under `Projects/PRJ-0001 <slug>` for each project it serves, and tag it `to-read`, `skimmed` or
  `read`.
