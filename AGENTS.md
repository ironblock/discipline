# For agents working in this repository

- **What this is and why** is in [`README.md`](README.md). Read it first. Each directory's own README says what is there.
- **This is a prototype.** The tree holds what the prototype runs. Anything else leaves, with one line in [`docs/removed.md`](docs/removed.md) that says what it was, what it showed and where to find it.
- **Change as much as necessary, and as little as possible.** Add no rule, check, format or lever that the task did not ask for.
- **If the task does not settle a question, stop and ask.**
- **Only the maintainer's own words say what he decided, approved or wants.** Do not write that for him.
- **Nothing private goes into the tree, an issue or a pull request.** The hygiene rule in [`CONTRIBUTING.md`](CONTRIBUTING.md) says what private means. `./verify.sh --only hygiene` checks the tree, and `./verify.sh --only history` checks the commits.
- **Before you push,** run `./verify.sh`. `./verify.sh --list` names each check.
