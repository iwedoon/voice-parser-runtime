//! The small part of HTTP/1.1 the server needs.
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;

const MAX_HEAD: u64 = 64 * 1024;
const MAX_BODY: usize = 256 * 1024 * 1024;

pub struct Request {
    pub method: String,
    pub path: String,
    pub content_type: String,
    pub body: Vec<u8>,
}

pub fn read_request(stream: &TcpStream) -> Result<Request, String> {
    let mut reader = BufReader::new(stream);
    let mut head = (&mut reader).take(MAX_HEAD);
    let mut line = String::new();
    head.read_line(&mut line).map_err(|e| e.to_string())?;
    let mut first = line.split_whitespace();
    let method = first.next().ok_or("empty request")?.to_string();
    let path = first.next().ok_or("bad request line")?.to_string();
    let (mut length, mut content_type, mut expect) = (0usize, String::new(), false);
    loop {
        line.clear();
        if head.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
            return Err("incomplete request header".into());
        }
        let header = line.trim_end();
        if header.is_empty() {
            break;
        }
        let Some((name, value)) = header.split_once(':') else { continue };
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.parse().map_err(|_| "bad Content-Length")?,
            "content-type" => content_type = value.to_string(),
            "expect" => expect = value.eq_ignore_ascii_case("100-continue"),
            _ => {}
        }
    }
    if length > MAX_BODY {
        return Err("request is too large".into());
    }
    if expect {
        // .NET waits for this before it sends the body.
        (&*stream).write_all(b"HTTP/1.1 100 Continue\r\n\r\n").map_err(|e| e.to_string())?;
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).map_err(|e| e.to_string())?;
    Ok(Request { method, path, content_type, body })
}

pub fn respond(mut stream: &TcpStream, status: &str, json: &str) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        json.len()
    );
    let _ = stream.write_all(head.as_bytes()).and_then(|_| stream.write_all(json.as_bytes()));
}

fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    haystack.get(from..)?.windows(needle.len()).position(|w| w == needle).map(|i| i + from)
}

/// Content of the multipart/form-data field `name`.
pub fn form_field<'a>(content_type: &str, body: &'a [u8], name: &str) -> Option<&'a [u8]> {
    let boundary = content_type.split(';').find_map(|p| p.trim().strip_prefix("boundary="))?.trim_matches('"');
    if boundary.is_empty() {
        return None;
    }
    let delimiter = format!("--{boundary}");
    let end_mark = format!("\r\n--{boundary}");
    let wanted = format!("name=\"{name}\"");
    let mut at = find(body, delimiter.as_bytes(), 0)? + delimiter.len();
    loop {
        let head_end = find(body, b"\r\n\r\n", at)?;
        let data = head_end + 4;
        let end = find(body, end_mark.as_bytes(), data)?;
        let head = String::from_utf8_lossy(&body[at..head_end]);
        if head.split(|c| c == ';' || c == '\r' || c == '\n').any(|p| p.trim() == wanted) {
            return Some(&body[data..end]);
        }
        at = end + end_mark.len();
    }
}

pub fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: &[u8] = b"--XX\r\nContent-Disposition: form-data; name=\"temperature\"\r\n\r\n0\r\n\
        --XX\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.wav\"\r\nContent-Type: audio/wav\r\n\r\nRI\r\nFF\r\n--XX--\r\n";

    #[test]
    fn finds_form_fields() {
        let t = "multipart/form-data; boundary=XX";
        assert_eq!(form_field(t, BODY, "file").unwrap(), b"RI\r\nFF");
        assert_eq!(form_field(t, BODY, "temperature").unwrap(), b"0");
        assert!(form_field(t, BODY, "a.wav").is_none());
        assert!(form_field("text/plain", BODY, "file").is_none());
    }

    #[test]
    fn escapes_json() {
        assert_eq!(json_string("a\"b\\\n"), "\"a\\\"b\\\\\\u000a\"");
    }
}
