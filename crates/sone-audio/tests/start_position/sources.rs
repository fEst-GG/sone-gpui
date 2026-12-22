use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use sone_audio::local_media::{MediaOpener, MediaReader};

const NOT_FOUND: &str = "404 Not Found";
const BAD_GATEWAY: &str = "502 Bad Gateway";

pub fn serve(files: HashMap<String, Vec<u8>>) -> u16 {
    serve_until(files, Arc::default())
}

pub fn serve_until(files: HashMap<String, Vec<u8>>, is_expired: Arc<AtomicBool>) -> u16 {
    serve_files(files, is_expired, NOT_FOUND)
}

pub fn serve_behind_failing_proxy(files: HashMap<String, Vec<u8>>) -> u16 {
    serve_files(files, Arc::default(), BAD_GATEWAY)
}

fn serve_files(
    files: HashMap<String, Vec<u8>>,
    is_expired: Arc<AtomicBool>,
    missing_status: &'static str,
) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().expect("local addr").port();
    let files = Arc::new(files);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let files = Arc::clone(&files);
            let is_expired = Arc::clone(&is_expired);
            std::thread::spawn(move || {
                let mut reader = BufReader::new(&stream);
                let mut line = String::new();
                let mut path = None;
                let mut range_start = None;
                while reader.read_line(&mut line).map(|n| n > 2).unwrap_or(false) {
                    if path.is_none() {
                        path = line.split_whitespace().nth(1).map(str::to_string);
                    }
                    let lowercase_line = line.to_ascii_lowercase();
                    if let Some(range) = lowercase_line.strip_prefix("range: bytes=") {
                        range_start = range.split('-').next().and_then(|s| s.parse().ok());
                    }
                    line.clear();
                }
                let mut stream = &stream;
                if is_expired.load(Ordering::Acquire) {
                    let _ = stream.write_all(
                        b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                    return;
                }
                let Some(body) = path.and_then(|path| files.get(&path)) else {
                    let _ = stream.write_all(
                        format!(
                            "HTTP/1.1 {missing_status}\r\nContent-Length: 0\r\n\
                             Connection: close\r\n\r\n"
                        )
                        .as_bytes(),
                    );
                    return;
                };
                let head = match range_start {
                    Some(start) => format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{}/{}\r\n",
                        body.len() - 1,
                        body.len()
                    ),
                    None => "HTTP/1.1 200 OK\r\n".to_string(),
                };
                let part = &body[range_start.unwrap_or(0).min(body.len())..];
                let head = format!(
                    "{head}Content-Length: {}\r\nAccept-Ranges: bytes\r\n\
                     Content-Type: application/octet-stream\r\nConnection: close\r\n\r\n",
                    part.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(part);
            });
        }
    });
    port
}

pub struct MemoryOpener(pub Vec<u8>);

struct MemoryReader(Vec<u8>);

impl MediaOpener for MemoryOpener {
    fn open(&self, _: &str) -> Result<Box<dyn MediaReader>, String> {
        Ok(Box::new(MemoryReader(self.0.clone())))
    }
}

impl MediaReader for MemoryReader {
    fn size_bytes(&self) -> u64 {
        self.0.len() as u64
    }

    fn read_at(&mut self, offset: u64, buffer: &mut [u8]) -> Result<usize, String> {
        let start = (offset as usize).min(self.0.len());
        let count = buffer.len().min(self.0.len() - start);
        buffer[..count].copy_from_slice(&self.0[start..start + count]);
        Ok(count)
    }
}
