# ADR-0117: A label says who set it, a rule names a home or a repository and is somebody's, and no label takes a session out of a quota

Status: proposed
Date: 2026-12-27
Amends: ADR-0088, ADR-0111, ADR-0113

## Context
The owner's hub is to show the work by project, and a project is the value of the label `project` (ADR-0088; `docs/cleanup-plan.md`, 4.1). A page built on the labels shows each of their gaps:

- A session has its labels as one object, and nobody can say who set each. So a rule that is changed or deleted leaves what it gave, right or wrong.
- A rule is one absolute directory. `~/workspace/app` on a Mac and on Linux are two rules, and a worktree elsewhere is a third. Which repository a directory is of, the hub does not know: the clients guess it from the folder's name.
- Rules are an admin's and label everybody's sessions. A member can make none for their own, nor see one.
- A quota may go by a label (ADR-0111), and whoever may label a session may take it out of one. That was said there and left, when there was one person. An account can be shared now (ADR-0113).

Control v2 has the words for most of this since 0.30 (`Label.set` and `by`; `Rule.remote`, `node`, `person`, `everyone`; `cleared`), and the hub refuses them as not known to it.

[[EXP-20261227-nxk3yk]]: git's own files say which remote a directory is a checkout of, in thirteen kinds of checkouts, without git. An address may have a credential in it: one in 41 here has.

## Decision
**1. Who set a label is kept for each**: a rule, by its id; a person, by the client that they used (`client:phone`, or `session:…` where an agent did it for them); or an app, `app:<id>`. What a start gives is set by whoever starts. A fork has its parent's labels as set by whoever forks it, as it carries that work on, also where no rule reaches.

**2. A rule gives and takes back.** When it is set, changed or deleted, exactly the sessions that it gave a label, or gives one now, are looked at again. A label that a person or an app set is never touched by a rule, and one that they took off a session stays off it. A dry run says how many sessions gain or change a label (`filed`) and how many lose one (`cleared`).

**3. What a rule goes by**, one of the two, and with either perhaps one machine:

| | Matches a session that began | |
|---|---|---|
| `cwd` | in this directory or below | `~` is the home of the user that its node runs as; a whole path is one, on each machine that has it |
| `remote` | in a checkout of this repository, or of one below this name | `github.com/some/app`; `github.com/some` is all of theirs |

- **Where it began counts**, and no `cd` after that.
- **A repository's name** is the host and the path of its address, without the user, a password, the port and `.git`: `git@github.com:some/app.git` and `https://github.com/some/app` are one. It is the address of `origin`, or of the only remote that there is. **The node makes the name and sends that alone**, and an address that is not clearly one has no name, as what somebody mistyped may be a password; the hub asks the same of what a node sends, and its length. A name may be of any script, with its marks, and holds nothing that cannot be seen. **Two that look alike are two**, `github.com` with a Cyrillic letter in it as well: a rule goes by the letters. And a secret that somebody wrote in the place of the host or of a folder looks as a host and a folder do, and is told. An alias that somebody's ssh or git knows is its own host, and a rule can name it as it is.
- The node reads git's files and runs nothing of the repository's. Nothing waits for them: a disk that does not answer has the session without a repository until it does, and after five seconds keeps no other waiting.

**4. What wins**, for each key by itself:
1. what a person or an app set;
2. a rule of the session's own person, before one for everybody;
3. of these a directory within the checkout, then the repository, then a directory above it. So a repository is filed as itself though all of `~/work` is `misc`, and a part of a large one can be a project of its own;
4. the longer of two directories or of two names; then the rule that names the machine; then the first by its id.

**5. A rule is somebody's.** It labels its person's sessions, on every machine. A member makes rules for their own (`ManageOwnLabelRules`, a right of its own that the built-in policies give to everybody in a role). For everybody, or for another person, an admin makes them (`ManageLabelRules`, as before). An app and a session have neither right: what they label they label by hand. Two people may use one id.

A rule that an admin made for somebody is the admin's word and not that person's: it counts as decided (6), and its person can neither change it nor take it away. They see it among their own, as it labels their sessions, with whose it is, by the person and not the device.

**6. No label takes a session out of a quota, but by somebody who may make rules for everybody.** A session is counted by two readings of its labels:
- as they stand: what is shown, filtered and added up;
- **as those who decide have them**: what an admin set or an admin's rule gives, without what the session's person, their apps and their own rules changed since. Who set a rule says whose word it is, and not whom it is for. It is so also where a session has its sixteen labels and no room to show it.

A quota counts a session that *either* reading puts under it. So a member labels and files as they like, and nothing is refused to them; they can bring a session under a quota, and never out of one. One of the quota *without a project* stays in that too, whatever they call its project.
- Not so for the quotas of an account of their own: there the labels as they stand are all that counts, since they may set the quota itself.
- An app is taken for its person. So an app of an admin's files as its admin would.
- A session (ADR-0110) still changes no label that a quota goes by, on itself or below it.
- **This holds for labels and for no more.** Where a session works is its machine's word, and whoever runs the machine can have it say another directory, or write another address into a `.git/config`: then no rule for a project finds it. That cannot be held from here. **A quota on the person is the wall**, and one on a project is for people who mean well.
- Nobody's quota is another for the change: what is on a record today counts as set by whoever decides.

**7. Shares go by a person** and by no label (ADR-0113), so no label gives anybody an account. A policy of somebody's own can go by a label, as it is a session's tag. That is so since ADR-0088 and stays so: it is the label as it stands. A policy that is to give a member something should name the person, or a label that they may not set.

**8. What each sees.**

| | An admin, a monitor | A member, and an app of theirs |
|---|---|---|
| rules | all | their own, and not that there are others; an app none at all |
| who set a label of a session they see | all of it | a rule of their own by its id, any other as *a rule*; themselves by the client, another person by name and not by device |
| values of a label | of all sessions | of the sessions that they see |

**9. What is there counts so.** A label held today that a rule of today still gives, with the same value, is that rule's; every other is a person's, whose is not known. The rules of today are everybody's.

**10. On the record**, four new tables and nothing changed (0009): `rules`, `label_sources`, `session_places`, `node_homes`. The labels as they stand stay where they are, so every query and a hub of 0.31 reads them. A rule that 0.31 can hold, a whole directory for everybody, is written into its table as well, so the way back keeps what was set. What a hub of 0.31 changed meanwhile is a person's by the time 0.32 is back, and so is what a rule gave that was deleted there; what began there is filed by the rules that 0.31 does not know as the hub starts.

**11. Old and new side by side.** A node of 0.31 says no home and no repository: `~` is then what the path itself shows (`/home/<name>`, `/Users/<name>`, `/root`), and a rule by repository does not reach its sessions. Control v1 lists and sets whole directories for everybody, and is told of no other rule. A client of 0.31 on v2 shows what it is given, as the fields are not new.

**The owner's word**, of 2026-12-27. Two of these were put to them, each with a pick: that a member's own label never takes a session out of a project's quota (6), and that a member may make and see rules for their own sessions alone (5 and 8). "Go with your picks." Both are settled; the record as a whole is still theirs to accept.

## Alternatives considered
- **Refusing a label that leaves a quota.** Then *sessions without a project: 5%* would keep a member from ever filing a session, and starting one anew under a label would go round it.
- **Quotas by the admin's reading alone**: a project that a member names could have no quota.
- **Leaving it, and pointing to a person's quota**: that one does hold, and stays the better wall. But whoever sets a project's quota on an account that they share means it.
- **The repository before every directory, or after every one**: the first makes a part of a large repository no project; by the second one rule for all of `~/work` hides each repository in it.
- **The guess by the folder's name, in the hub**: two folders called `app` are one project.
- **Asking git**: it is not on every machine's path for the node, and it would be started in a directory that nobody trusted (ADR-0114).
- **Rules that follow a `cd`**: a session's project would change while it works.
- **A project as a thing of its own**, with members and settings: the owner decided against it (4.1).

## Consequences
- What a member's session used can stand under two projects' quotas at once. The page has to say so where a quota is shown.
- Setting a rule reads every session's labels once: a few thousand in some milliseconds, and it is seldom.
- A folder whose remote is changed later stays filed by the one that it had when the session began.
- Whoever writes a `.git/config` by hand says of which repository their folder is. That files their own sessions, and it can bring them out of the quota of a project (6).
- Who has a policy file of their own (`--policies`) from before 0.32 lacks `own-label-rules`: there members make no rules until it is added.
- `docs/cleanup-plan.md` 4.1 has the page. This record is what it stands on, and it is drawn before it is built.
