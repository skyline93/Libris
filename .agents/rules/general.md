# General Development Rules

These rules apply to every project. They contain nothing project-specific and
can be copied into other repositories as they are.

## Code

- Keep source files small. A single file over 300 lines should be considered for
  splitting along clear responsibility or module boundaries. A single file over
  500 lines must be split, and must not keep growing. Split along the code's own
  structure (modules or components), not at an arbitrary line count.
- Write code comments and documentation in English. The only Chinese document is
  `README.zh-CN.md`, the Chinese README.
- Write READMEs according to the
  [Standard Readme](https://github.com/RichardLitt/standard-readme) specification.

## Version control

- Follow
  [GitHub Flow](https://docs.github.com/en/get-started/using-github/github-flow).
  `main` is always in a releasable state. Do all work on a short-lived branch
  created from `main`, and merge it back through a pull request.
- Keep the whole project under version control. Land changes as small, coherent
  commits, and leave no work uncommitted at the end of a task.
- Follow [Conventional Commits](https://www.conventionalcommits.org/) for commit
  messages and [Semantic Versioning](https://semver.org/) for releases. Check
  commit messages with [commitlint](https://commitlint.js.org/) in the CI
  pipeline.

## Quality

- Define quality gates and automated checks for the code, and run them in the CI
  pipeline. A change is not ready to merge until every gate passes.

## Defects

- Treat every user-reported problem, system bug and known defect as a chance to
  fix the system rather than the symptom. Propose the solution as four explicit
  parts:
  - **Root cause analysis (RCA).** State the observed behaviour, how to reproduce
    it, and the underlying cause, not the place where it happened to surface.
    Keep asking why until the answer is a design decision, a missing check or a
    missing test rather than a single line of code.
  - **Corrective and preventive action (CAPA).** Corrective: the change that
    removes the confirmed cause. Preventive: the test, assertion, lint rule,
    invariant or documentation that stops the same class of defect from coming
    back, including any other place that shares the same pattern.
  - **Technical debt management.** Name the debt the defect exposes and decide
    explicitly to repay it now, schedule it, or accept it with a stated reason.
    Record accepted debt somewhere durable, not only in a commit message.
  - **Architecture and design review.** Check whether the cause points to a flaw
    in the design rather than a slip in the implementation. If it does, update
    the design documents and the architecture before or together with the fix.
- Do not close a defect report with only a patch. Either all four parts are
  answered, or the parts that do not apply are dismissed with a reason.
