# ADR-026: LocalApiServer Transport Binding

**Status:** Complete  
**Chain:** ADR-025, ADR-028

## Decision

- `LocalApiServer` binds to `127.0.0.1:6274` by default. Configuration selects another address and port, TLS or a Unix socket.
- HTTP requests use `application/json` bodies; SSE responses use `text/event-stream`.
- The server runs for the lifetime of the owning runtime process and stops with it.
- Complete; transport layer is in effect per ADR-028.

## References

- [RFC 7230](https://www.rfc-editor.org/rfc/rfc7230): HTTP/1.1 message syntax
- Server-Sent Events: <https://html.spec.whatwg.org/multipage/server-sent-events.html>
