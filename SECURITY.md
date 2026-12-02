# Security policy

## Supported versions

Security fixes are provided for the latest 0.2.x release. Older releases may not receive updates.

## Reporting a vulnerability

Please do not open a public issue for security-sensitive reports. Use GitHub's private vulnerability reporting for this repository:

1. Open the **Security** tab.
2. Choose **Report a vulnerability**.
3. Include the affected version, Windows version, reproduction steps, and any relevant logs.

If private reporting is not available, open a minimal issue asking for a private contact channel without disclosing the vulnerability.

## Scope

Pulsar is a local desktop application. It starts a local llama.cpp server on `127.0.0.1`, stores data in `data\`, and accesses public search endpoints. Reports about local data exposure, unsafe file handling, command injection, dependency vulnerabilities, or release asset integrity are in scope.

The model and llama.cpp are third-party components; report upstream issues to their respective projects when appropriate.

## Data and logs

Logs may contain search queries and page titles. Redact personal data before sharing logs in an issue or security report.
