# Security Policy

## Reporting a Vulnerability

If you discover a security vulnerability (for example authentication bypass, remote code execution, ticket forgery, or leaked credentials), **do not open a public issue or PR**.

Instead, please report it privately using **GitHub Security Advisories** (`Security` tab → `Report a vulnerability`) on `kobenipremium-max/NeonPlay`.

## Hard Repository Rules

- Never commit `.env` files, passwords, signing keystores (`.jks`/`.keystore`), private keys (`.pem`/`.key`), or personal access tokens.
- Automated `ci-secret-guard` checks block any PR containing leaked credential patterns or forbidden artifacts.
