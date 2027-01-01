# tiny_http 0.12.0, patched for Kestrel

The published crate with these changes. Each one is marked `Kestrel:` in the source.

- The TLS handshake runs on the connection's own thread. It used to run on the one accept thread, so a single silent client stopped the whole hub.
- Connections time out after 60 seconds with no data, and at most 1024 are open at once.
- A request line or header over 16 KB, or more than 100 headers, closes the connection.
- An unread request body is thrown away in 64 KB pieces. It used to allocate the whole length the client claimed, so one request could crash the hub.
- A failed accept, or a client that hangs up early, no longer stops the server.
- The certificate can be replaced while the server runs.

Tests, benches and examples are left out. License: MIT or Apache-2.0, as in the original.
