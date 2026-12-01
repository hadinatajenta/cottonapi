use crate::SseMessage;

#[derive(Debug, Default)]
pub struct SseParser {
    buffer: Vec<u8>,
    event: Option<String>,
    data_lines: Vec<String>,
    id: Option<String>,
    retry: Option<u64>,
    has_data: bool,
}

impl SseParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, chunk: &[u8], elapsed_ms: u64) -> Vec<SseMessage> {
        self.buffer.extend_from_slice(chunk);
        let mut messages = Vec::new();

        while let Some(newline_pos) = self.buffer.iter().position(|&b| b == b'\n') {
            let mut line_bytes: Vec<u8> = self.buffer.drain(..=newline_pos).collect();
            if line_bytes.last() == Some(&b'\n') {
                line_bytes.pop();
            }
            if line_bytes.last() == Some(&b'\r') {
                line_bytes.pop();
            }
            let line = String::from_utf8_lossy(&line_bytes);
            if let Some(msg) = self.process_line(&line, elapsed_ms) {
                messages.push(msg);
            }
        }

        messages
    }

    pub fn finish(&mut self, elapsed_ms: u64) -> Option<SseMessage> {
        if !self.buffer.is_empty() {
            let mut line_bytes = std::mem::take(&mut self.buffer);
            if line_bytes.last() == Some(&b'\r') {
                line_bytes.pop();
            }
            let line = String::from_utf8_lossy(&line_bytes);
            if let Some(msg) = self.process_line(&line, elapsed_ms) {
                return Some(msg);
            }
        }
        self.dispatch(elapsed_ms)
    }

    fn process_line(&mut self, line: &str, elapsed_ms: u64) -> Option<SseMessage> {
        if line.is_empty() {
            return self.dispatch(elapsed_ms);
        }

        if line.starts_with(':') {
            return None;
        }

        let (field, value) = match line.split_once(':') {
            Some((f, rest)) => (f, rest.strip_prefix(' ').unwrap_or(rest)),
            None => (line, ""),
        };

        match field {
            "data" => {
                self.data_lines.push(value.to_string());
                self.has_data = true;
            }
            "event" => {
                self.event = Some(value.to_string());
            }
            "id" => {
                if !value.contains('\0') {
                    self.id = Some(value.to_string());
                }
            }
            "retry" => {
                if let Ok(ms) = value.trim().parse::<u64>() {
                    self.retry = Some(ms);
                }
            }
            _ => {}
        }

        None
    }

    fn dispatch(&mut self, elapsed_ms: u64) -> Option<SseMessage> {
        if !self.has_data {
            self.event = None;
            self.id = None;
            self.retry = None;
            self.data_lines.clear();
            return None;
        }

        let data = self.data_lines.join("\n");
        self.data_lines.clear();
        self.has_data = false;

        Some(SseMessage {
            event: self.event.take(),
            data,
            id: self.id.take(),
            retry: self.retry.take(),
            received_ms: elapsed_ms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::SseParser;

    #[test]
    fn parses_split_chunks_crlf_comments_and_multiline_data() {
        let mut parser = SseParser::new();

        let m1 = parser.push(b": keepalive\r\nevent: update\r\nid: 1\r\nre", 10);
        assert!(m1.is_empty());

        let m2 = parser.push(b"try: 2500\r\ndata: line one\r\ndata:  line two\r\n\r\n", 25);
        assert_eq!(m2.len(), 1);
        assert_eq!(m2[0].event.as_deref(), Some("update"));
        assert_eq!(m2[0].id.as_deref(), Some("1"));
        assert_eq!(m2[0].retry, Some(2500));
        assert_eq!(m2[0].data, "line one\n line two");
        assert_eq!(m2[0].received_ms, 25);

        let m3 = parser.push(b"data: trailing without blank line", 40);
        assert!(m3.is_empty());

        let final_msg = parser.finish(50).expect("finish should flush trailing event");
        assert_eq!(final_msg.data, "trailing without blank line");
        assert_eq!(final_msg.event, None);
        assert_eq!(final_msg.received_ms, 50);
    }

    #[test]
    fn ignores_comment_only_blocks() {
        let mut parser = SseParser::new();
        let msgs = parser.push(b": ping\n\n", 5);
        assert!(msgs.is_empty());
        assert!(parser.finish(10).is_none());
    }
}
