# Security Policy

These pages open files that other people wrote, in the browser of someone signed in to TMA Cloud. Treat every
document, file name and address as possibly hostile.

## Reporting a vulnerability

Report it privately through
[GitHub private vulnerability reporting](https://github.com/TMA-Cloud/tma-office/security/advisories/new).
Do not open a public issue with a working exploit, a secret or someone's data.

Include:

- the versions of tma-office (`docker exec tma-cloud-office tma-office --version`) and TMA Cloud, and the browser;
- which page: Word, its view-only page, Excel, PowerPoint or PDF;
- exact steps to reproduce, with what you expected and what happened;
- a document that shows it, if you can make one without private contents.

A problem in an editor itself may belong to its own project, which [THIRD-PARTY.md](THIRD-PARTY.md) names. Report it here
if you are not sure.

## Supported versions

Fixes go into the latest release. TMA Cloud's `./update.sh` fetches it.
