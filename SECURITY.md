# Security

## Reporting a problem

Please don't open a public issue. [Report it privately on GitHub](https://github.com/justinthevoid/recipe/security/advisories/new), with a file or steps that show the problem. Only the maintainer can see the report.

Recipe is maintained by one person in their spare time. Expect a first reply within a week.

## Supported versions

Fixes go into the newest release, betas included, and the website. Older versions don't get updates.

## What matters most

Recipe reads preset files on the user's device. There is no server, account or database. The likely problems are:

- a damaged or hostile NP3 or XMP file that crashes the converter, hangs it or uses up memory
- the command line tool writing somewhere it shouldn't
- the website sending a preset or photo anywhere
- a compromised dependency or release download
