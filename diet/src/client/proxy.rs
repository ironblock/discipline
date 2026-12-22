//! The proxy that a server of the operator's own is reached through, as the
//! environment names it for every program: `HTTPS_PROXY`, but for the hosts
//! that `NO_PROXY` lists.
//!
//! Only an `https` endpoint goes through one, over a tunnel (`CONNECT`): the
//! proxy is told the host and carries bytes it cannot read, and the TLS
//! session is with the server itself. No password of a proxy's own is sent:
//! the environment that would hold it is one the model's commands can read.

use std::io::{Read, Write};

use super::transport::Endpoint;

/// The variables that name a proxy and what does not go through it, each in
/// both of its spellings.
pub const VARIABLES: [&str; 4] = ["HTTPS_PROXY", "https_proxy", "NO_PROXY", "no_proxy"];

/// How much of a proxy's answer is read before it is no answer.
const LONGEST_ANSWER: usize = 16 * 1024;

/// A proxy that carries a connection to an `https` endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proxy {
    /// Its host.
    pub host: String,
    /// Its port.
    pub port: u16,
}

impl Proxy {
    /// The proxy for `endpoint` under the environment `var` reads: none for
    /// an `http` endpoint, for this machine itself, or for a host that
    /// `NO_PROXY` lists.
    ///
    /// # Errors
    ///
    /// A sentence, for a proxy this client cannot use: one that holds a
    /// password, or is spoken to in another way than `http`.
    pub fn of(
        endpoint: &Endpoint,
        var: impl Fn(&str) -> Option<String>,
    ) -> Result<Option<Self>, String> {
        let either = |upper: &str, lower: &str| {
            [lower, upper]
                .into_iter()
                .find_map(|name| var(name).filter(|value| !value.trim().is_empty()))
        };
        let Some(named) = either("HTTPS_PROXY", "https_proxy").filter(|_| endpoint.tls) else {
            return Ok(None);
        };
        let host = endpoint.host.to_ascii_lowercase();
        let here = ["localhost", "127.0.0.1"].contains(&host.as_str());
        if here || either("NO_PROXY", "no_proxy").is_some_and(|list| listed(&list, &host)) {
            return Ok(None);
        }
        let named = named.trim();
        if named.contains('@') {
            return Err(
                "HTTPS_PROXY holds a name or a password, which the model's commands could read, \
                 so name a proxy that asks for none"
                    .to_owned(),
            );
        }
        let url = if named.contains("://") {
            named.to_owned()
        } else {
            format!("http://{named}")
        };
        match Endpoint::parse(&url) {
            Ok(proxy) if !proxy.tls => Ok(Some(Self {
                host: proxy.host,
                port: proxy.port,
            })),
            _ => Err(format!(
                "HTTPS_PROXY is {named}, and this program reaches a proxy at an http address \
                 only, such as http://HOST:3128"
            )),
        }
    }

    /// Ask the proxy on `socket` to carry the connection on to `endpoint`,
    /// and read its answer to the blank line that ends it: every byte after
    /// that is the server's.
    ///
    /// # Errors
    ///
    /// When the socket fails, or the proxy refuses.
    pub fn tunnel(
        &self,
        socket: &mut (impl Read + Write),
        endpoint: &Endpoint,
    ) -> std::io::Result<()> {
        let to = format!("{}:{}", endpoint.host, endpoint.port);
        socket.write_all(format!("CONNECT {to} HTTP/1.1\r\nHost: {to}\r\n\r\n").as_bytes())?;
        socket.flush()?;
        let mut answer = Vec::new();
        let mut byte = [0_u8; 1];
        while !answer.ends_with(b"\r\n\r\n") && answer.len() < LONGEST_ANSWER {
            if socket.read(&mut byte)? == 0 {
                break;
            }
            answer.push(byte[0]);
        }
        let answer = String::from_utf8_lossy(&answer);
        let first = answer.lines().next().unwrap_or_default();
        let carried = first
            .split_whitespace()
            .nth(1)
            .is_some_and(|status| status.len() == 3 && status.starts_with('2'));
        if carried {
            Ok(())
        } else {
            Err(std::io::Error::other(format!(
                "the proxy at {}:{} did not carry the connection to {to}: it answered `{first}`",
                self.host, self.port
            )))
        }
    }
}

/// `value`, a proxy's address, with any name and password in it cut to a
/// bare `@`, which [`Proxy::of`] still refuses: what a program may keep in
/// an environment that the model's commands can read.
#[must_use]
pub fn redacted(value: &str) -> String {
    value.rsplit_once('@').map_or_else(
        || value.to_owned(),
        |(before, host)| {
            let scheme = before
                .split_once("://")
                .map_or(String::new(), |(scheme, _)| format!("{scheme}://"));
            format!("{scheme}@{host}")
        },
    )
}

/// Whether `NO_PROXY`'s `list` holds `host`: `*`, the host itself, or a
/// domain it is under, written with its leading dot or without.
fn listed(list: &str, host: &str) -> bool {
    list.split(',')
        .map(|entry| entry.trim().trim_start_matches('.').to_ascii_lowercase())
        .filter(|entry| !entry.is_empty())
        .any(|entry| {
            entry == "*"
                || host == entry
                || host
                    .strip_suffix(entry.as_str())
                    .is_some_and(|under| under.ends_with('.'))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The proxy for `url` under `variables`.
    fn of(url: &str, variables: &[(&str, &str)]) -> Result<Option<String>, String> {
        let endpoint = Endpoint::parse(url).expect("an endpoint");
        Proxy::of(&endpoint, |name| {
            variables
                .iter()
                .find(|(named, _)| *named == name)
                .map(|(_, value)| (*value).to_owned())
        })
        .map(|proxy| proxy.map(|proxy| format!("{}:{}", proxy.host, proxy.port)))
    }

    #[test]
    fn an_https_endpoint_goes_through_the_proxy_the_environment_names() {
        let proxy = ("HTTPS_PROXY", "http://proxy.test:3128");
        let through = || Ok(Some("proxy.test:3128".to_owned()));
        assert_eq!(of("https://api.test/v1", &[]), Ok(None));
        assert_eq!(of("https://api.test/v1", &[("HTTPS_PROXY", " ")]), Ok(None));
        assert_eq!(of("https://api.test/v1", &[proxy]), through());
        assert_eq!(
            of("https://api.test/v1", &[("https_proxy", "proxy.test:3128")]),
            through()
        );
        // An address in the clear, and this machine, are reached directly.
        assert_eq!(of("http://api.test/v1", &[proxy]), Ok(None));
        assert_eq!(of("https://localhost:8000/v1", &[proxy]), Ok(None));
        for (list, direct) in [
            ("api.test", true),
            (".test", true),
            ("test", true),
            ("other.test, API.TEST", true),
            ("*", true),
            ("pi.test", false),
            ("api.test.example", false),
            ("", false),
        ] {
            assert_eq!(
                of("https://api.test/v1", &[proxy, ("NO_PROXY", list)]),
                if direct { Ok(None) } else { through() },
                "{list:?}"
            );
        }
    }

    #[test]
    fn a_proxy_with_a_password_or_another_scheme_is_refused_and_no_password_repeated() {
        let host = "proxy.test:3128";
        let after = |name: &str| format!("{name}@{host}");
        let with_a_password = after("http://me:s3cret");
        let refused = of(
            "https://api.test/v1",
            &[("HTTPS_PROXY", with_a_password.as_str())],
        )
        .expect_err("a password");
        assert!(!refused.contains("s3cret"), "{refused}");
        // What crosses to the program that runs the model's commands.
        for (held, kept) in [
            (with_a_password, after("http://")),
            (after("me:s3@cret"), after("")),
            (host.to_owned(), host.to_owned()),
        ] {
            assert_eq!(redacted(&held), kept);
        }
        assert_eq!(
            of(
                "https://api.test/v1",
                &[("HTTPS_PROXY", after("http://").as_str())]
            ),
            Err(refused)
        );
        for other in ["socks5://proxy.test:1080", "https://proxy.test:443"] {
            assert!(of("https://api.test/v1", &[("HTTPS_PROXY", other)]).is_err());
        }
    }
}
