# Security policy

## Reporting a vulnerability

Report security issues **privately, through GitHub's private vulnerability
reporting** for this repository: open the repository's **Security** tab and
choose **Report a vulnerability**. That is the only reporting channel; there
is no security email address.

Please do not open a public issue, pull request or discussion for a suspected
vulnerability.

Private vulnerability reporting is a repository setting the repository owner
enables. If the **Report a vulnerability** button is not shown, the setting is
not yet on; do not fall back to a public channel.

## What is in scope

This repository's code and the files it delivers: the `statecraft-cli` binary,
its crates under `crates/`, and the harness, hooks and setup-profile templates
it installs into other repositories. Findings in spec-spine itself belong to
that project's own policy.

## Supported versions

This repository releases its own binaries and lists them under **Releases**
(spec `057`; decision `F-02` was narrowed on 2026-10-20 to allow it).

Before 1.0, only the latest released minor line gets security fixes. A minor
line is every release with the same first two version numbers. When a new minor
version is released, the line before it gets no more fixes: update to the newest
release.

A report is welcome for any version, and for the current `main`.
