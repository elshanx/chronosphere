use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    thread,
    time::Duration,
};

use serde_json::{Value, json};

use crate::{Res, report::changes, store::Repo};

const PAGE: &str = include_str!("ui.html");

fn route(repo: &Repo, path: &str) -> Res<(&'static str, Vec<u8>)> {
    let data = |v: Value| Ok(("application/json", v.to_string().into_bytes()));
    if path == "/" {
        return Ok(("text/html; charset=utf-8", PAGE.into()));
    }
    if path == "/log" {
        let log: Vec<Value> = repo
            .history()?
            .into_iter()
            .map(|(id, s)| json!({"id": id, "time": s.time, "intent": s.intent, "prompt": s.prompt, "model": s.model}))
            .collect();
        return data(json!(log));
    }
    if path == "/diff/working" {
        let (old, new) = repo.working()?;
        return data(json!(changes(repo, &old, &new)?));
    }
    if let Some(id) = path.strip_prefix("/diff/") {
        let s = repo.load(&repo.resolve(id)?)?;
        return data(json!(changes(repo, &repo.parent_files(&s)?, &s.files)?));
    }
    match path.strip_prefix("/blob/") {
        Some(h) if h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()) => {
            Ok(("text/plain; charset=utf-8", repo.blob(h)?))
        }
        _ => Err(format!("not found: {path}").into()),
    }
}

fn serve(repo: &Repo, mut stream: TcpStream, port: u16) -> Res<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(&stream);
    let (mut line, mut header) = (String::new(), String::new());
    reader.read_line(&mut line)?;
    let mut local = false;
    while reader.read_line(&mut header)? > 2 {
        let host = header.trim().to_ascii_lowercase();
        local |= [
            format!("host: 127.0.0.1:{port}"),
            format!("host: localhost:{port}"),
        ]
        .contains(&host);
        header.clear();
    }
    let path = line.split(' ').nth(1).unwrap_or("/");
    let result = match local {
        true => route(repo, path),
        false => Err("forbidden host".into()),
    };
    let (status, kind, body) = match result {
        Ok((kind, body)) => ("200 OK", kind, body),
        Err(e) => (
            "500 Internal Server Error",
            "text/plain",
            e.to_string().into_bytes(),
        ),
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)?;
    Ok(())
}

pub fn run(repo: &Repo, port: u16) -> Res<()> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    println!("chronosphere ui at http://localhost:{port} (Ctrl-C to stop)");
    for stream in listener.incoming() {
        let (repo, stream) = (
            Repo {
                root: repo.root.clone(),
            },
            stream?,
        );
        thread::spawn(move || serve(&repo, stream, port).map_err(|e| e.to_string()));
    }
    Ok(())
}
