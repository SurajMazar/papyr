# Test fixtures

Made from papyr's own minimal PDF, so they carry papyr's licence.

| File | How it was made |
|---|---|
| `plain.pdf` | `cargo test -p papyr-core --test make_fixtures -- --ignored` |
| `aes256-user-papyr.pdf` | `qpdf --encrypt papyr owner-secret 256 -- plain.pdf aes256-user-papyr.pdf` (user password `papyr`) |
| `rc4-128-no-user-password.pdf` | `qpdf --allow-weak-crypto --encrypt "" owner-secret 128 --use-aes=n -- plain.pdf rc4-128-no-user-password.pdf` (opens without a password) |
