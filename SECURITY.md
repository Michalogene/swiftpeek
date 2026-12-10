# Security Policy

## Supported versions
SwiftPeek is pre-release. Security fixes go to the latest release (once there is one) and `main`.

## Threat model in one paragraph
SwiftPeek reads Swift source files and interprets them; it never compiles or executes native
code from them, never opens network connections on its own, and exposes its MCP server only over
stdio and a per-user named pipe. Untrusted input therefore means: Swift files, asset files and
MCP requests. A crash, hang, unbounded memory use, file access outside the project root, or any
way for a Swift file to run code or reach the network is a vulnerability.

## Reporting a vulnerability
Please **do not open a public issue**. Use GitHub's private vulnerability reporting
("Report a vulnerability" in the repository's Security tab). Include the input that triggers the
problem, the SwiftPeek version and your Windows version. We aim to acknowledge reports within
7 days and to publish a fix and an advisory as soon as one is ready.
