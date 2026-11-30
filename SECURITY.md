# Security

**Please don't open a public issue for a vulnerability.** Report it privately through GitHub: **Security → Report a vulnerability** on this repository. You'll get a reply within 7 days, and credit if you'd like it.

Kestrel is a side project maintained when time allows. Only the latest release gets security fixes.

## How Kestrel is built, for context

1. The hub runs on one PC on your network. Screens talk only to the hub. Nothing talks to a cloud service.
2. The admin app signs in with a password. Screens sign in with a player token.
3. The hub stores its settings, content and screen screenshots in its data folder.
4. Web content you upload runs in a sandbox on each screen.

## What to report

1. Getting into the hub or admin without the password or a valid token.
2. Running code on the hub PC or a player.
3. Reading or changing content, settings or screenshots without signing in.
4. A screen showing content from anything other than its own hub.
5. Secrets ending up in logs, files or URLs where they shouldn't be.

## Running it safely

1. Use HTTPS. Setup can make a certificate for you.
2. Keep the hub on a staff network, not the guest Wi-Fi.
3. Use a long admin password.
4. Lock the options panel on screens in public areas.
