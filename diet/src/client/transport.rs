//! The transport: bytes to a server and back, with every way it can fail
//! given a name.
//!
//! One rule governs the whole file. **A failure is never an empty answer.**
//! In prior work a timeout and a server that returned nothing were the same
//! empty string by the time anything read them, and the census counted the
//! first as the second for a whole campaign. Here the only way to get a
//! string out of this module is for a server to have sent one.

use std::error::Error;
use std::fmt;
use std::io::{self, Read as _, Write as _};
use std::time::{Duration, Instant};

/// Somewhere to send a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    /// The host, as written.
    pub host: String,
    /// The port.
    pub port: u16,
    /// The path, beginning with `/`.
    pub path: String,
    /// Whether it is spoken over TLS: an `https` URL (#555).
    pub tls: bool,
}

/// Why a URL is not an endpoint this client will use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EndpointError {
    /// A scheme this client does not speak: anything but `http` and
    /// `https`. An `https` endpoint is spoken over TLS or not at all
    /// ([`super::tls`]); it is never downgraded to the clear.
    Scheme(String),
    /// No host between the scheme and the path.
    NoHost,
    /// The URL holds a name or a password before an `@`.
    Credentials,
    /// A port that is not a number, or is zero.
    Port(String),
}

impl fmt::Display for EndpointError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Scheme(scheme) => write!(
                f,
                "`{scheme}` is not a scheme this client speaks: it speaks `http` and `https`"
            ),
            Self::NoHost => f.write_str("the URL names no host"),
            Self::Credentials => f.write_str(
                "it holds a name or a password before an `@`. Leave them out, because an address \
                 is shown to anyone who looks. A key has a place of its own (--key-file)",
            ),
            Self::Port(text) => write!(f, "`{text}` is not a port"),
        }
    }
}

impl Error for EndpointError {}

impl Endpoint {
    /// The endpoint `url` names.
    ///
    /// # Errors
    ///
    /// Returns [`EndpointError`] for a scheme other than `http` or `https`,
    /// a URL with no host, or an unreadable port.
    pub fn parse(url: &str) -> Result<Self, EndpointError> {
        let (tls, rest) = match url.split_once("://") {
            Some(("http", rest)) => (false, rest),
            Some(("https", rest)) => (true, rest),
            Some((scheme, _)) => return Err(EndpointError::Scheme(scheme.to_owned())),
            None => return Err(EndpointError::Scheme(String::new())),
        };

        // The host ends where a path, a query or a fragment begins (RFC 3986,
        // 3.2). Read past one, a key could go to another server than the one
        // that a reader of the address sees. A fragment is never sent.
        let sent = rest.split_once('#').map_or(rest, |(sent, _)| sent);
        let (authority, path) = sent.split_at(sent.find(['/', '?']).unwrap_or(sent.len()));
        if authority.is_empty() {
            return Err(EndpointError::NoHost);
        }
        // Looked for past a `?` and a `#` too, which a password may hold.
        if rest.split('/').next().unwrap_or_default().contains('@') {
            return Err(EndpointError::Credentials);
        }

        let (host, port) = match authority.rsplit_once(':') {
            Some((host, text)) => {
                // A password with a `/` in it reads as a port up to there.
                let port: u16 = text.parse().map_err(|_| {
                    if rest.contains('@') {
                        EndpointError::Credentials
                    } else {
                        EndpointError::Port(text.to_owned())
                    }
                })?;
                if port == 0 {
                    return Err(EndpointError::Port(text.to_owned()));
                }
                (host, port)
            }
            None => (authority, if tls { 443 } else { 80 }),
        };
        if host.is_empty() {
            return Err(EndpointError::NoHost);
        }

        Ok(Self {
            host: host.to_owned(),
            port,
            path: if path.starts_with('/') {
                path.to_owned()
            } else {
                format!("/{path}")
            },
            tls,
        })
    }

    /// The same, its path the one that chat requests go to. A base URL --
    /// one with no path, or whose path ends in `/v1`, whatever comes before
    /// it, as providers write theirs (`https://HOST/api/v1`) -- is completed
    /// with `/chat/completions`. A server's bare base URL was a 404 on the
    /// first request (#496's live turn). Any other path is the operator's,
    /// kept as written.
    #[must_use]
    pub fn for_chat(mut self) -> Self {
        let (path, query) = split_query(&self.path);
        let base = path.trim_end_matches('/');
        let completed = match base {
            "" => format!("/v1{CHAT_COMPLETIONS}{query}"),
            base if base.ends_with("/v1") => format!("{base}{CHAT_COMPLETIONS}{query}"),
            _ => return self,
        };
        self.path = completed;
        self
    }

    /// The path of the server's model list: beside its chat requests, under
    /// the same base, and `/v1/models` for a path that names no base.
    #[must_use]
    pub fn models_path(&self) -> String {
        let chat = self.clone().for_chat().path;
        let (path, query) = split_query(&chat);
        path.trim_end_matches('/')
            .strip_suffix(CHAT_COMPLETIONS)
            .map_or_else(
                || "/v1/models".to_owned(),
                |base| format!("{base}/models{query}"),
            )
    }

    /// Its path as it may be shown: without its query, where some gateways
    /// take a key.
    #[must_use]
    pub fn path_shown(&self) -> &str {
        split_query(&self.path).0
    }

    /// Its host and port as a URL and a `Host` header write them: the port
    /// left out where it is the scheme's own, as every client leaves it. A
    /// gateway that routes by the `Host` it was configured with matches
    /// `HOST`, and need not match `HOST:443`.
    #[must_use]
    pub fn authority(&self) -> String {
        if self.port == if self.tls { 443 } else { 80 } {
            self.host.clone()
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    /// Its scheme: `https` over TLS, `http` otherwise.
    #[must_use]
    pub fn scheme(&self) -> &'static str {
        if self.tls { "https" } else { "http" }
    }
}

/// `url`, an address that a person gave, as it may be shown: without its
/// query, where some gateways take a key. One with an `@` in it may hold a
/// password, and is not repeated.
#[must_use]
pub fn printable(url: &str) -> &str {
    if url.contains('@') {
        "the address"
    } else {
        split_query(url).0
    }
}

/// The path of the chat requests under a base URL.
const CHAT_COMPLETIONS: &str = "/chat/completions";

/// A path and the query after it, its `?` with it: some gateways name an API
/// version there, on every route.
fn split_query(path: &str) -> (&str, &str) {
    path.find('?').map_or((path, ""), |at| path.split_at(at))
}

/// What a server sent back at the HTTP layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpReply {
    /// The status code.
    pub status: u16,
    /// The body, as bytes decoded lossily into text. A server that sends
    /// something that is not UTF-8 has still sent something, and a reader
    /// downstream will say so about the JSON rather than the socket.
    pub body: String,
}

/// Why a request did not produce a reply.
///
/// Every variant is a fact about the transport. None of them is an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportFailure {
    /// The connection was never made.
    Connect(String),
    /// The request could not be written.
    Write(String),
    /// The reply could not be read.
    Read(String),
    /// The server did not finish in time.
    Timeout {
        /// How long it had.
        after: Duration,
    },
    /// The server announced more body than it sent.
    Truncated {
        /// The length the header announced.
        announced: usize,
        /// How much arrived.
        received: usize,
    },
    /// The first line was not an HTTP status line.
    Malformed(String),
    /// The reply's framing could not be read: a chunked body whose sizes are
    /// not sizes, or one the server never finished.
    Framing(String),
}

impl fmt::Display for TransportFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connect(why) => write!(f, "could not connect: {why}"),
            Self::Write(why) => write!(f, "could not send the request: {why}"),
            Self::Read(why) => write!(f, "could not read the reply: {why}"),
            Self::Timeout { after } => {
                write!(f, "the server did not answer within {after:?}")
            }
            Self::Truncated {
                announced,
                received,
            } => write!(
                f,
                "the reply announced {announced} bytes of body and sent {received}"
            ),
            Self::Malformed(line) => {
                write!(f, "the reply's first line is not a status line: {line}")
            }
            Self::Framing(why) => write!(f, "the reply's framing could not be read: {why}"),
        }
    }
}

impl Error for TransportFailure {}

/// Something that can put a body in front of a server and get one back.
///
/// A trait so that a replay can stand where a socket stands. The meditation
/// controller and the integration lane drive the same client; only this
/// changes.
pub trait Transport {
    /// Send `body` and return what came back, giving up at `deadline`.
    ///
    /// # Errors
    ///
    /// Returns [`TransportFailure`] when no reply arrived. An HTTP error
    /// status is a reply and is returned as one -- deciding what a 4xx means
    /// is the client's job, not the transport's.
    fn send(&self, body: &str, deadline: Instant) -> Result<HttpReply, TransportFailure>;

    /// Where this transport sends, for the record.
    fn describes(&self) -> String;
}

/// HTTP/1.1 over a socket.
///
/// One request per connection, `Connection: close`. Keep-alive is a
/// throughput concern and this client's throughput numbers are not yet
/// anybody's claim; a connection pool whose reuse policy nobody measured
/// would be a variable in every later measurement.
#[derive(Debug, Clone)]
pub struct Http {
    endpoint: Endpoint,
    reply_cap: usize,
    trust: super::tls::Trust,
}

impl Http {
    /// A transport pointed at `endpoint`, reading at most
    /// [`MAX_REPLY_BYTES`].
    #[must_use]
    pub fn new(endpoint: Endpoint) -> Self {
        Self {
            endpoint,
            reply_cap: MAX_REPLY_BYTES,
            trust: super::tls::Trust::default(),
        }
    }

    /// The same, with a smaller cap.
    ///
    /// A cap of 64 MiB is a guard nothing can afford to fire in a test, and a
    /// guard nobody has seen fire is not a guard. This is how it is seen.
    #[must_use]
    pub fn with_reply_cap(endpoint: Endpoint, reply_cap: usize) -> Self {
        Self {
            endpoint,
            reply_cap,
            trust: super::tls::Trust::default(),
        }
    }

    /// The same, trusting `trust`'s roots for an `https` endpoint.
    #[must_use]
    pub fn with_trust(mut self, trust: super::tls::Trust) -> Self {
        self.trust = trust;
        self
    }
}

/// How much reply this client will read before it stops, unless a caller
/// says otherwise.
///
/// A server that streams forever is a server that fills memory. The cap is
/// generous against any single completion and finite against a broken one.
pub const MAX_REPLY_BYTES: usize = 64 * 1024 * 1024;

/// Whether an I/O error is the deadline arriving.
pub(super) fn is_timeout(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    )
}

impl Transport for Http {
    fn send(&self, body: &str, deadline: Instant) -> Result<HttpReply, TransportFailure> {
        let request = format!(
            "POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\n\
             Accept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            self.endpoint.path,
            self.endpoint.authority(),
            body.len(),
            body
        );
        exchange(
            (&self.endpoint, &self.trust, None),
            &request,
            self.reply_cap,
            deadline,
        )
    }

    fn describes(&self) -> String {
        format!(
            "{}://{}:{}{}",
            self.endpoint.scheme(),
            self.endpoint.host,
            self.endpoint.port,
            self.endpoint.path_shown()
        )
    }
}

/// Write `request` to `endpoint`'s host and port -- over TLS under `trust`
/// for an `https` one, through `proxy` when there is one -- and read one
/// reply of at most `reply_cap` bytes, giving up at `deadline`. One
/// connection, closed after.
pub(super) fn exchange(
    (endpoint, trust, proxy): (&Endpoint, &super::tls::Trust, Option<&super::proxy::Proxy>),
    request: &str,
    reply_cap: usize,
    deadline: Instant,
) -> Result<HttpReply, TransportFailure> {
    // How long the call actually took is what a timeout reports. The
    // budget it was given is already in the regimen; the elapsed time is
    // the measurement, and reporting the budget back as though it were
    // one is a number that always agrees with itself.
    let started = Instant::now();
    let remaining = |now: Instant| deadline.checked_duration_since(now);

    let mut stream = super::tls::connect(endpoint, (trust, proxy), deadline, started)?;

    // Both directions carry the deadline. A socket with a read timeout and
    // no write timeout stalls forever against a server that never drains
    // its receive buffer, which is a hang that looks like a slow model.
    let Some(budget) = remaining(Instant::now()) else {
        return Err(TransportFailure::Timeout {
            after: started.elapsed(),
        });
    };
    stream
        .socket()
        .set_write_timeout(Some(budget))
        .and_then(|()| stream.socket().set_read_timeout(Some(budget)))
        .map_err(|why| TransportFailure::Connect(why.to_string()))?;

    stream
        .write_all(request.as_bytes())
        .and_then(|()| stream.flush())
        .map_err(|why| {
            if is_timeout(&why) {
                TransportFailure::Timeout {
                    after: started.elapsed(),
                }
            } else {
                TransportFailure::Write(why.to_string())
            }
        })?;

    let mut raw = Vec::new();
    let mut buffer = [0_u8; 16 * 1024];
    loop {
        // Re-arm the read timeout on every pass. A single `set_read_timeout`
        // bounds each read, not the call: a server dribbling one byte per
        // interval would never trip it, and this loop would be the stall it
        // exists to catch.
        let Some(budget) = remaining(Instant::now()) else {
            return Err(TransportFailure::Timeout {
                after: started.elapsed(),
            });
        };
        stream
            .socket()
            .set_read_timeout(Some(budget))
            .map_err(|why| TransportFailure::Read(why.to_string()))?;

        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => {
                raw.extend_from_slice(&buffer[..count]);
                if raw.len() > reply_cap {
                    let cap = reply_cap;
                    return Err(TransportFailure::Read(format!(
                        "the reply passed {cap} bytes and was not finished"
                    )));
                }
                if let Some(reply) = complete(&raw)? {
                    return Ok(reply);
                }
            }
            Err(why) if why.kind() == io::ErrorKind::Interrupted => {}
            Err(why) if is_timeout(&why) => {
                return Err(TransportFailure::Timeout {
                    after: started.elapsed(),
                });
            }
            Err(why) => return Err(TransportFailure::Read(why.to_string())),
        }
    }

    finish(&raw)
}

/// Where the headers end, if they have.
pub(super) fn header_end(raw: &[u8]) -> Option<usize> {
    raw.windows(4).position(|window| window == b"\r\n\r\n")
}

/// How a reply says where its body ends.
///
/// Read from the headers rather than assumed. A client that only knew
/// `Content-Length` would hand a chunked reply's framing bytes to the JSON
/// reader and call the result unreadable -- a true statement about the wrong
/// thing, and one that would send somebody looking at the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Framing {
    /// `Content-Length` announced this many bytes.
    Length(usize),
    /// `Transfer-Encoding: chunked`.
    Chunked,
    /// Neither: the body ends when the connection does.
    ToClose,
}

/// The value of the first header named `name`.
///
/// `find_map` with the `?` inside the CLOSURE, which is the whole point. This
/// was a `for` loop with the same `?` in its body, where it returns from the
/// function -- so the status line, which has no colon, ended the search on the
/// first iteration and this answered `None` for every reply ever written. The
/// client fell back to reading until the server closed. It worked, because the
/// servers under test closed; against one that did not it would have sat there
/// until its deadline and reported a timeout about a server that had already
/// answered.
///
/// The status line is deliberately NOT skipped. A `skip(1)` was here and was
/// removed: for it to change any answer, the text before a status line's first
/// colon would have to trim to a header name, and it begins `HTTP/`. A guard
/// that cannot fire is not a guard, and the rule it was standing for is the
/// paragraph above.
fn header<'a>(headers: &'a str, name: &str) -> Option<&'a str> {
    headers.split("\r\n").find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.trim().eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

/// How this reply's body is framed.
///
/// `Transfer-Encoding` wins over `Content-Length` where a server sends both,
/// which is what RFC 9112 says and also the safe way round: reading a chunked
/// body as a flat one hands framing bytes to a parser.
pub(super) fn framing(headers: &str) -> Framing {
    if header(headers, "transfer-encoding")
        .is_some_and(|value| value.to_ascii_lowercase().contains("chunked"))
    {
        return Framing::Chunked;
    }
    match header(headers, "content-length").and_then(|value| value.parse().ok()) {
        Some(length) => Framing::Length(length),
        None => Framing::ToClose,
    }
}

/// How far a chunked body has got.
#[derive(Debug, PartialEq, Eq)]
enum Chunked {
    /// The terminal chunk arrived; this is the body.
    Whole(Vec<u8>),
    /// Well-formed so far, and not finished.
    More,
    /// Not chunked framing at all.
    Broken(String),
}

/// A chunked body, decoded as it arrives.
///
/// The ONE chunk decoder in this crate. [`dechunk`] is this fed a whole body
/// at once, and a streamed reply (`super::stream`) is this fed each read as
/// it lands -- two decoders of one framing would be two readers that can
/// disagree about where a body ends, which is the class this crate is built
/// against. Nothing is consumed until a whole unit (a size line and its
/// chunk, or the terminal chunk and its blank line) has arrived, so a read
/// that ends mid-chunk simply leaves it pending for the next.
#[derive(Debug, Default)]
pub(super) struct Dechunker {
    pending: Vec<u8>,
    done: bool,
}

impl Dechunker {
    /// Feed `bytes`; return whatever body they complete.
    ///
    /// # Errors
    ///
    /// Why the bytes are not chunked framing at all.
    pub(super) fn feed(&mut self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        if self.done {
            return Ok(out);
        }
        self.pending.extend_from_slice(bytes);
        let mut consumed = 0;
        loop {
            let rest = &self.pending[consumed..];
            let Some(end) = rest.windows(2).position(|window| window == b"\r\n") else {
                break;
            };
            let line = String::from_utf8_lossy(&rest[..end]);
            // A chunk size may carry extensions after a `;`. They are not
            // ours to interpret, but they are legal, so they are skipped
            // rather than treated as part of the number.
            let digits = line.split(';').next().unwrap_or_default().trim();
            let Ok(size) = usize::from_str_radix(digits, 16) else {
                return Err(format!("`{digits}` is not a chunk size"));
            };
            let rest = &rest[end + 2..];
            if size == 0 {
                // Trailers, then the blank line. Waiting for that terminator
                // is what keeps a trailer out of the body.
                self.done = rest.windows(2).any(|window| window == b"\r\n");
                break;
            }
            // `rest.len() < size + 2` is what this was, and `size` comes off
            // the wire: `ffffffffffffffff` is a legal hex chunk size, the add
            // overflows, and the client panics -- which is the one outcome a
            // record cannot spell. Subtracting from a length we hold cannot
            // overflow.
            if rest.len().saturating_sub(2) < size {
                break;
            }
            out.extend_from_slice(&rest[..size]);
            if &rest[size..size + 2] != b"\r\n" {
                return Err("a chunk does not end where its size says".to_owned());
            }
            consumed += end + 2 + size + 2;
        }
        self.pending.drain(..consumed);
        Ok(out)
    }

    /// Whether the terminal chunk has arrived.
    pub(super) fn is_done(&self) -> bool {
        self.done
    }
}

/// Decode a chunked body that is all here: [`Dechunker`], fed once.
fn dechunk(raw: &[u8]) -> Chunked {
    let mut decoder = Dechunker::default();
    match decoder.feed(raw) {
        Err(why) => Chunked::Broken(why),
        Ok(body) if decoder.is_done() => Chunked::Whole(body),
        Ok(_) => Chunked::More,
    }
}

/// A reply, if `raw` already holds a whole one.
///
/// Returns `Ok(None)` while more is still expected, which is how a
/// `Content-Length` reply is answered before the server closes: waiting for
/// the close would add the server's linger to every call.
fn complete(raw: &[u8]) -> Result<Option<HttpReply>, TransportFailure> {
    let Some(end) = header_end(raw) else {
        return Ok(None);
    };
    let headers = String::from_utf8_lossy(&raw[..end]);
    let body = &raw[end + 4..];
    let whole = match framing(&headers) {
        Framing::Length(announced) if body.len() >= announced => {
            String::from_utf8_lossy(&body[..announced]).into_owned()
        }
        Framing::Chunked => match dechunk(body) {
            Chunked::Whole(decoded) => String::from_utf8_lossy(&decoded).into_owned(),
            Chunked::More => return Ok(None),
            Chunked::Broken(why) => return Err(TransportFailure::Framing(why)),
        },
        Framing::Length(_) | Framing::ToClose => return Ok(None),
    };
    Ok(Some(HttpReply {
        status: status_of(&headers)?,
        body: whole,
    }))
}

/// A reply from everything the server sent before closing.
fn finish(raw: &[u8]) -> Result<HttpReply, TransportFailure> {
    let Some(end) = header_end(raw) else {
        return Err(TransportFailure::Malformed(
            String::from_utf8_lossy(raw).chars().take(120).collect(),
        ));
    };
    let headers = String::from_utf8_lossy(&raw[..end]);
    let body = &raw[end + 4..];
    let whole = match framing(&headers) {
        Framing::Length(announced) => {
            if body.len() < announced {
                return Err(TransportFailure::Truncated {
                    announced,
                    received: body.len(),
                });
            }
            String::from_utf8_lossy(&body[..announced]).into_owned()
        }
        Framing::Chunked => match dechunk(body) {
            Chunked::Whole(decoded) => String::from_utf8_lossy(&decoded).into_owned(),
            Chunked::More => {
                return Err(TransportFailure::Framing(
                    "the connection closed inside a chunked body".to_owned(),
                ));
            }
            Chunked::Broken(why) => return Err(TransportFailure::Framing(why)),
        },
        Framing::ToClose => String::from_utf8_lossy(body).into_owned(),
    };
    Ok(HttpReply {
        status: status_of(&headers)?,
        body: whole,
    })
}

/// The status code the first line carries.
pub(super) fn status_of(headers: &str) -> Result<u16, TransportFailure> {
    let first = headers.split("\r\n").next().unwrap_or_default();
    let mut parts = first.split(' ');
    let version = parts.next().unwrap_or_default();
    if !version.starts_with("HTTP/") {
        return Err(TransportFailure::Malformed(first.to_owned()));
    }
    parts
        .next()
        .and_then(|code| code.parse().ok())
        .ok_or_else(|| TransportFailure::Malformed(first.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::{Chunked, Endpoint, EndpointError, Framing, dechunk, framing, printable};

    /// A name or a password in an address is refused and not repeated, and
    /// neither is a query, where some gateways take a key.
    #[test]
    fn an_address_with_a_password_is_refused_and_no_secret_in_one_is_shown() {
        let me = "me:hunter2";
        for url in [
            format!("https://{me}@HOST/v1"),
            format!("http://{me}@HOST:8000/v1"),
            format!("https://{me}/5@HOST/v1"),
            "https://hunter2@HOST".to_owned(),
        ] {
            let refused = Endpoint::parse(&url).expect_err("a password");
            assert_eq!(refused, EndpointError::Credentials, "{url}");
            for shown in [refused.to_string(), printable(&url).to_owned()] {
                assert!(!shown.contains("hunter2"), "{shown}");
            }
        }
        assert_eq!(printable("https://HOST/v1?key=hunter2"), "https://HOST/v1");
        let keyed = Endpoint::parse("https://HOST/v1?key=hunter2").expect("an endpoint");
        assert_eq!(keyed.for_chat().path_shown(), "/v1/chat/completions");
        // A path may hold an `@` of its own.
        assert!(Endpoint::parse("https://HOST/@team/v1").is_ok());
    }

    /// A gateway that routes by the `Host` it knows itself under is sent no
    /// port that the scheme implies, and any other port.
    #[test]
    fn an_authority_names_a_port_only_where_the_scheme_does_not() {
        for (given, authority) in [
            ("https://HOST/v1", "HOST"),
            ("https://HOST:443/v1", "HOST"),
            ("http://HOST", "HOST"),
            ("http://HOST:8000/v1", "HOST:8000"),
            ("https://HOST:80/v1", "HOST:80"),
        ] {
            let endpoint = Endpoint::parse(given).expect(given);
            assert_eq!(endpoint.authority(), authority, "{given}");
        }
    }

    /// A base URL as each provider writes it reaches its chat requests and
    /// its model list, under one base; any other path is used as written.
    #[test]
    fn a_base_url_is_completed_whatever_comes_before_its_v1() {
        for (given, chat, models) in [
            ("http://HOST:8000", "/v1/chat/completions", "/v1/models"),
            ("http://HOST:8000/", "/v1/chat/completions", "/v1/models"),
            ("http://HOST:8000/v1", "/v1/chat/completions", "/v1/models"),
            ("http://HOST:8000/v1/", "/v1/chat/completions", "/v1/models"),
            (
                "https://openrouter.ai/api/v1",
                "/api/v1/chat/completions",
                "/api/v1/models",
            ),
            (
                "https://bedrock-mantle.REGION.api.aws/v1",
                "/v1/chat/completions",
                "/v1/models",
            ),
            (
                "https://bedrock-mantle.REGION.api.aws/openai/v1",
                "/openai/v1/chat/completions",
                "/openai/v1/models",
            ),
            (
                "https://HOST/openai/v1?api-version=1",
                "/openai/v1/chat/completions?api-version=1",
                "/openai/v1/models?api-version=1",
            ),
            // Its chat path already: as written, its models beside it.
            (
                "http://HOST:8000/v1/chat/completions",
                "/v1/chat/completions",
                "/v1/models",
            ),
            (
                "https://openrouter.ai/api/v1/chat/completions",
                "/api/v1/chat/completions",
                "/api/v1/models",
            ),
            (
                "https://HOST/api/v4/chat/completions",
                "/api/v4/chat/completions",
                "/api/v4/models",
            ),
            // No base this client knows: as written.
            ("http://HOST:8000/chat", "/chat", "/v1/models"),
            ("https://HOST/api/v4", "/api/v4", "/v1/models"),
            ("https://HOST/apiv1", "/apiv1", "/v1/models"),
        ] {
            let endpoint = Endpoint::parse(given).expect(given);
            assert_eq!(endpoint.models_path(), models, "{given}");
            let endpoint = endpoint.for_chat();
            assert_eq!(endpoint.path, chat, "{given}");
            assert_eq!(endpoint.models_path(), models, "{given}, completed");
            assert_eq!(endpoint.clone().for_chat(), endpoint, "{given}, twice");
        }
    }

    #[test]
    fn a_chunked_body_is_whole_only_when_its_terminator_has_arrived() {
        assert_eq!(
            dechunk(b"5\r\nhello\r\n5\r\nworld\r\n0\r\n\r\n"),
            Chunked::Whole(b"helloworld".to_vec())
        );
        assert_eq!(
            dechunk(b"5\r\nhello\r\n"),
            Chunked::More,
            "well-formed so far is not finished"
        );
        assert_eq!(
            dechunk(b"5\r\nhello\r\n0\r\n"),
            Chunked::More,
            "the terminal chunk still needs its blank line, or a trailer joins the body"
        );
        assert_eq!(
            dechunk(b"5;name=value\r\nhello\r\n0\r\n\r\n"),
            Chunked::Whole(b"hello".to_vec()),
            "a chunk extension is legal and is not part of the size"
        );
        assert!(matches!(dechunk(b"zz\r\nhello\r\n"), Chunked::Broken(_)));
        assert_eq!(
            dechunk(b"ffffffffffffffff\r\nhello\r\n0\r\n\r\n"),
            Chunked::More,
            "a chunk size is a number a SERVER chose. `usize::MAX` is legal hex, and \
             `size + 2` on it overflows -- a panic, which is the one outcome a record \
             cannot spell"
        );
        assert!(
            matches!(dechunk(b"5\r\nhelloXX0\r\n\r\n"), Chunked::Broken(_)),
            "a chunk that does not end where its size says is broken framing, not a \
             shorter body"
        );
    }

    #[test]
    fn the_framing_is_read_from_the_headers_and_chunked_wins() {
        assert_eq!(
            framing("HTTP/1.1 200 \r\nContent-Length: 12"),
            Framing::Length(12),
            "the status line carries no colon, and a reader that gives up on it \
             reports no length for any reply ever sent"
        );
        assert_eq!(framing("HTTP/1.1 200 \r\nX: y"), Framing::ToClose);
        assert_eq!(
            framing("HTTP/1.1 200 \r\nContent-Length: 12\r\nTransfer-Encoding: chunked"),
            Framing::Chunked,
            "reading a chunked body as a flat one hands framing bytes to a parser"
        );
    }

    /// #555: an `https` URL is a TLS endpoint, on 443 when it names no
    /// port; any other scheme is still refused.
    #[test]
    fn an_https_url_is_a_tls_endpoint_and_another_scheme_is_refused() {
        assert_eq!(
            Endpoint::parse("https://api.example/v1/messages"),
            Ok(Endpoint {
                host: "api.example".to_owned(),
                port: 443,
                path: "/v1/messages".to_owned(),
                tls: true,
            })
        );
        let tls = Endpoint::parse("https://box.example:8443/v1").expect("an endpoint");
        assert_eq!((tls.port, tls.scheme()), (8443, "https"));
        assert_eq!(
            Endpoint::parse("ftp://box.example/v1"),
            Err(EndpointError::Scheme("ftp".to_owned()))
        );
    }

    #[test]
    fn an_endpoint_is_read_or_refused_with_a_reason() {
        assert_eq!(
            Endpoint::parse("http://127.0.0.1:8080/v1/chat/completions"),
            Ok(Endpoint {
                host: "127.0.0.1".to_owned(),
                port: 8080,
                path: "/v1/chat/completions".to_owned(),
                tls: false,
            })
        );
        assert_eq!(
            Endpoint::parse("http://localhost"),
            Ok(Endpoint {
                host: "localhost".to_owned(),
                port: 80,
                path: "/".to_owned(),
                tls: false,
            }),
            "no port means the scheme's port, and no path means the root"
        );
        assert_eq!(Endpoint::parse("http:///v1"), Err(EndpointError::NoHost));
        // The host ends at a query or a fragment as it does at a path.
        for (url, path) in [
            ("http://host:28910?x.host:28911/v1", "/?x.host:28911/v1"),
            ("http://host:28910#x.host:28911/v1", "/"),
            ("http://host:28910/v1?x=1#y", "/v1?x=1"),
        ] {
            let read = Endpoint::parse(url).expect(url);
            assert_eq!(
                (read.host.as_str(), read.port, read.path.as_str()),
                ("host", 28910, path),
                "{url}"
            );
        }
        assert_eq!(
            Endpoint::parse("http://me:pa?ss@host/v1"),
            Err(EndpointError::Credentials)
        );
        assert_eq!(
            Endpoint::parse("http://host:0/v1"),
            Err(EndpointError::Port("0".to_owned())),
            "port zero asks the kernel to choose, which is not a server to call"
        );
        assert_eq!(
            Endpoint::parse("http://host:eighty/v1"),
            Err(EndpointError::Port("eighty".to_owned()))
        );
        assert_eq!(
            Endpoint::parse("127.0.0.1:8080"),
            Err(EndpointError::Scheme(String::new())),
            "a bare authority names no scheme, and guessing one is guessing"
        );
    }
}
