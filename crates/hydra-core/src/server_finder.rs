//! Dev-OS fork: finds the Marelle servers of the home network. The question
//! goes to everybody on one UDP port (`server/src/discovery.ts` answers it);
//! each answer is then checked like a typed address.

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::own_server::{self, Found};

const PORT: u16 = 47631;
const QUESTION: &[u8] = b"marelle-server?";
/// How long the answers are waited for; the question is asked again halfway,
/// as such a message can get lost.
const WAIT: Duration = Duration::from_millis(1600);
/// The name a Raspberry Pi has when nobody changed it, for a server that is
/// older than this search.
const USUAL: &str = "raspberrypi.local:3000";

/// A server that answered, and the name of its machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nearby {
    pub found: Found,
    pub host: String,
}

#[derive(Deserialize)]
struct Answer {
    name: String,
    id: String,
    port: u16,
    #[serde(default)]
    host: String,
}

/// The servers of the network, on a worker. This PC's own is not one.
pub fn find(client: &reqwest::blocking::Client) -> Vec<Nearby> {
    let usual = {
        let client = client.clone();
        std::thread::spawn(move || own_server::check(&client, USUAL).ok())
    };
    let mut nearby: Vec<Nearby> = ask(PORT, &places(), WAIT)
        .into_iter()
        .filter_map(|(id, (address, host))| {
            let found = own_server::check(client, &address.to_string()).ok()?;
            (found.server.id == id).then_some(Nearby { found, host })
        })
        .collect();
    if let Some(found) = usual.join().ok().flatten()
        && nearby.iter().all(|n| n.found.server.id != found.server.id)
    {
        nearby.push(Nearby {
            found,
            host: "raspberrypi".into(),
        });
    }
    nearby
}

/// Where to ask from, and whom: each network this PC is on.
/// `HYDRA_DEV_NEARBY=1`: this PC alone, in test mode.
fn places() -> Vec<(Ipv4Addr, Ipv4Addr)> {
    if crate::test_mode::account_writes_blocked() && std::env::var_os("HYDRA_DEV_NEARBY").is_some()
    {
        return vec![(Ipv4Addr::LOCALHOST, Ipv4Addr::LOCALHOST)];
    }
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|interface| match interface.addr {
            if_addrs::IfAddr::V4(v4) if !v4.ip.is_loopback() && v4.ip.is_private() => {
                Some((v4.ip, v4.broadcast.unwrap_or(Ipv4Addr::BROADCAST)))
            }
            _ => None,
        })
        .collect()
}

/// The answers, by server.
fn ask(
    port: u16,
    places: &[(Ipv4Addr, Ipv4Addr)],
    wait: Duration,
) -> BTreeMap<String, (SocketAddr, String)> {
    let sockets: Vec<(UdpSocket, SocketAddr)> = places
        .iter()
        .filter_map(|(from, to)| {
            let socket = UdpSocket::bind((*from, 0)).ok()?;
            socket.set_broadcast(true).ok()?;
            socket
                .set_read_timeout(Some(Duration::from_millis(40)))
                .ok()?;
            Some((socket, SocketAddr::from((*to, port))))
        })
        .collect();
    let mut answers = BTreeMap::new();
    if sockets.is_empty() {
        return answers;
    }
    let start = Instant::now();
    let mut asked = 0;
    while start.elapsed() < wait {
        if asked == 0 || (asked == 1 && start.elapsed() > wait / 2) {
            asked += 1;
            for (socket, to) in &sockets {
                let _ = socket.send_to(QUESTION, to);
            }
        }
        for (socket, _) in &sockets {
            let mut bytes = [0; 512];
            // an error is a timeout, or a machine that has no such server
            while start.elapsed() < wait
                && let Ok((size, from)) = socket.recv_from(&mut bytes)
            {
                if let Some((id, server)) = read(&bytes[..size], from) {
                    answers.entry(id).or_insert(server);
                }
            }
        }
    }
    answers
}

/// The address is the sender's: an answer can't point somewhere else.
fn read(bytes: &[u8], from: SocketAddr) -> Option<(String, (SocketAddr, String))> {
    let answer: Answer = serde_json::from_slice(bytes).ok()?;
    let ok = answer.name == "marelle-server"
        && own_server::valid_id(&answer.id)
        && answer.port != 0
        && matches!(from.ip(), IpAddr::V4(_));
    let host = answer
        .host
        .chars()
        .filter(|c| c.is_alphanumeric() || "-._ ".contains(*c))
        .take(64)
        .collect();
    ok.then(|| (answer.id, (SocketAddr::new(from.ip(), answer.port), host)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_is_found_and_strange_answers_are_not() {
        let server = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = server.local_addr().unwrap().port();
        let answering = std::thread::spawn(move || {
            let mut bytes = [0; 64];
            let (size, from) = server.recv_from(&mut bytes).unwrap();
            assert_eq!(&bytes[..size], QUESTION);
            for answer in [
                "not json",
                r#"{"name":"other","id":"a","port":1}"#,
                r#"{"name":"marelle-server","id":"../x","port":1}"#,
                r#"{"name":"marelle-server","id":"abc","port":0}"#,
                r#"{"name":"marelle-server","id":"abc","port":3000,"host":"pi<b>"}"#,
            ] {
                server.send_to(answer.as_bytes(), from).unwrap();
            }
        });
        let here = [(Ipv4Addr::LOCALHOST, Ipv4Addr::LOCALHOST)];
        let answers = ask(port, &here, Duration::from_millis(400));
        answering.join().unwrap();
        assert_eq!(answers.len(), 1);
        let (address, host) = &answers["abc"];
        assert_eq!(address.to_string(), "127.0.0.1:3000");
        assert_eq!(host, "pib");
    }

    /// Needs the server to run on this network: see the README.
    #[test]
    #[ignore]
    fn the_server_of_the_network_answers() {
        let client = reqwest::blocking::Client::new();
        let nearby = find(&client);
        println!("{nearby:?}");
        assert!(!nearby.is_empty());
    }
}
