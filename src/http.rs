use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    thread,
    time::Duration,
};

use crate::{Res, store::Repo};

pub struct Req {
    pub method: String,
    pub path: String,
    pub body: Vec<u8>,
}

pub type Reply = (u16, &'static str, Vec<u8>);
type Handler = fn(&Repo, &Req, bool) -> Res<Reply>;

const MAX_BODY: usize = 256 << 20;

fn read(stream: &TcpStream, local: Option<u16>) -> Res<Req> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut reader = BufReader::new(stream);
    let (mut line, mut header) = (String::new(), String::new());
    reader.read_line(&mut line)?;
    let (mut length, mut host) = (0, String::new());
    while reader.read_line(&mut header)? > 2 {
        let (name, value) = header.split_once(':').unwrap_or_default();
        match name.trim().to_ascii_lowercase().as_str() {
            "content-length" => length = value.trim().parse()?,
            "host" => host = value.trim().to_ascii_lowercase(),
            _ => {}
        }
        header.clear();
    }
    if let Some(port) = local
        && ![format!("127.0.0.1:{port}"), format!("localhost:{port}")].contains(&host)
    {
        return Err("forbidden host".into());
    }
    if length > MAX_BODY {
        return Err("body too large".into());
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let mut parts = line.split(' ');
    let method = parts.next().unwrap_or("GET").to_string();
    let path = parts.next().unwrap_or("/").to_string();
    Ok(Req { method, path, body })
}

fn answer(
    repo: &Repo,
    mut stream: TcpStream,
    local: Option<u16>,
    hub: bool,
    handle: Handler,
) -> Res<()> {
    let req = read(&stream, local);
    let head = req.as_ref().is_ok_and(|r| r.method == "HEAD");
    let (status, kind, body) = req
        .and_then(|r| handle(repo, &r, hub))
        .unwrap_or_else(|e| (500, "text/plain", e.to_string().into_bytes()));
    write!(
        stream,
        "HTTP/1.1 {status} -\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    if !head {
        stream.write_all(&body)?;
    }
    Ok(())
}

pub fn serve(repo: &Repo, addr: &str, hub: bool, handle: Handler) -> Res<()> {
    let listener = TcpListener::bind(addr)?;
    let bound = listener.local_addr()?;
    let local = bound.ip().is_loopback().then_some(bound.port());
    let shown = match hub {
        false => format!("ui at http://localhost:{}", bound.port()),
        true => format!("hub at http://{bound}, no authentication"),
    };
    println!("chronosphere {shown} (Ctrl-C to stop)");
    #[cfg(unix)]
    crate::auto::restart_on_rebuild()?;
    for stream in listener.incoming() {
        let (repo, stream) = (
            Repo {
                root: repo.root.clone(),
            },
            stream?,
        );
        thread::spawn(move || answer(&repo, stream, local, hub, handle).map_err(|e| e.to_string()));
    }
    Ok(())
}

pub fn request(method: &str, url: &str, body: &[u8]) -> Res<(u16, Vec<u8>)> {
    let rest = url
        .strip_prefix("http://")
        .ok_or("hub url must start with http://")?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let mut stream = TcpStream::connect(host)?;
    write!(
        stream,
        "{method} /{path} HTTP/1.1\r\nHost: {host}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)?;
    let mut reply = vec![];
    stream.read_to_end(&mut reply)?;
    let split = reply
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or("bad reply from hub")?;
    let status = String::from_utf8_lossy(&reply[..split])
        .split(' ')
        .nth(1)
        .unwrap_or("0")
        .parse()?;
    Ok((status, reply[split + 4..].to_vec()))
}
