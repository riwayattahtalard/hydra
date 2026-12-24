//! Dev-OS fork: a picture asked for twice at once is downloaded once.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use hydra_media::images::{Source, fetch, set_cache_dir};

#[test]
fn the_same_picture_is_downloaded_once() {
    let folder = std::env::temp_dir().join(format!("marelle-one-download-{}", std::process::id()));
    set_cache_dir(folder.clone());
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/hero.jpg", server.local_addr().unwrap());
    let asked = Arc::new(AtomicUsize::new(0));
    let count = asked.clone();
    std::thread::spawn(move || {
        for stream in server.incoming() {
            let mut stream = stream.unwrap();
            count.fetch_add(1, Ordering::SeqCst);
            std::thread::spawn(move || {
                let _ = stream.read(&mut [0; 2048]);
                // long enough for the others to ask meanwhile
                std::thread::sleep(Duration::from_millis(300));
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 7\r\nConnection: close\r\n\r\npicture",
                );
            });
        }
    });
    let _ = rustls::crypto::ring::default_provider().install_default();
    let http = reqwest::blocking::Client::new();
    let asks: Vec<_> = (0..4)
        .map(|_| {
            let (http, source) = (http.clone(), Source::Url(url.clone()));
            std::thread::spawn(move || fetch(&http, &source))
        })
        .collect();
    for ask in asks {
        assert_eq!(ask.join().unwrap().as_deref(), Some(&b"picture"[..]));
    }
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    let _ = std::fs::remove_dir_all(folder);
}
