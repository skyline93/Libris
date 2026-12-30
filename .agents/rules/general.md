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
