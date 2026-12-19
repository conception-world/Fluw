pub fn encode(body: &str) -> Vec<u8> {
    let mut out = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    out.extend_from_slice(body.as_bytes());
    out
}

#[derive(Default)]
pub struct Decoder {
    buf: Vec<u8>,
}

impl Decoder {
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        while let Some(end) = find(&self.buf, b"\r\n\r\n") {
            let header = String::from_utf8_lossy(&self.buf[..end]).into_owned();
            let start = end + 4;
            let Some(len) = content_length(&header) else {
                self.buf.drain(..start);
                continue;
            };
            if self.buf.len() < start + len {
                break;
            }
            out.push(String::from_utf8_lossy(&self.buf[start..start + len]).into_owned());
            self.buf.drain(..start + len);
        }
        out
    }
}

fn content_length(header: &str) -> Option<usize> {
    header.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.trim().eq_ignore_ascii_case("content-length").then(|| value.trim().parse().ok())?
    })
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_counts_bytes_not_chars() {
        let out = encode(r#"{"a":"ação"}"#);
        assert_eq!(String::from_utf8(out).unwrap(), "Content-Length: 14\r\n\r\n{\"a\":\"ação\"}");
    }

    #[test]
    fn decode_split_across_chunks() {
        let mut d = Decoder::default();
        let bytes = encode(r#"{"id":1}"#);
        assert!(d.push(&bytes[..10]).is_empty());
        assert!(d.push(&bytes[10..25]).is_empty());
        assert_eq!(d.push(&bytes[25..]), [r#"{"id":1}"#]);
    }

    #[test]
    fn decode_two_messages_in_one_chunk() {
        let mut d = Decoder::default();
        let mut bytes = encode(r#"{"id":1}"#);
        bytes.extend(encode(r#"{"id":2}"#));
        assert_eq!(d.push(&bytes), [r#"{"id":1}"#, r#"{"id":2}"#]);
    }

    #[test]
    fn decode_accepts_extra_headers_and_case() {
        let mut d = Decoder::default();
        let raw = b"content-length: 2\r\nContent-Type: application/vscode-jsonrpc\r\n\r\n{}";
        assert_eq!(d.push(raw), ["{}"]);
    }

    #[test]
    fn decode_multibyte_body() {
        let mut d = Decoder::default();
        let bytes = encode(r#"{"m":"é"}"#);
        let (a, b) = bytes.split_at(bytes.len() - 3);
        assert!(d.push(a).is_empty());
        assert_eq!(d.push(b), [r#"{"m":"é"}"#]);
    }
}
