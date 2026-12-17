//! portable-pty 0.9 requests PSEUDOCONSOLE_INHERIT_CURSOR on Windows.
//! A new tab has no parent cursor to inherit. Answer the initial DSR for
//! an empty screen before sending keystrokes, even if the WebView has not
//! mounted yet. The terminal handles all subsequent reports itself.
//! https://learn.microsoft.com/windows/console/creating-a-pseudoconsole-session
use crate::pty_queue::Drain;
use std::{io::Write, sync::mpsc, thread, time::Duration};

const REPORT: &[u8] = b"\x1b[6n";
const HOME: &[u8] = b"\x1b[1;1R";
const PREAMBLE: usize = 256;

pub(crate) struct Startup {
    reply: Option<mpsc::SyncSender<()>>,
    partial: Vec<u8>,
    scanned: usize,
}

impl Startup {
    pub(crate) fn attach(mut writer: impl Write + Send + 'static, drain: Drain) -> Self {
        let (reply, requested) = mpsc::sync_channel(0);
        // Keep writes on the PTY writer thread. If the host neither asks for
        // a position nor prints anything, never leave input blocked forever.
        thread::spawn(move || {
            let need_cursor = requested.recv_timeout(Duration::from_secs(2)).is_ok();
            drop(requested);
            #[cfg(all(test, windows))]
            eprintln!("ConPTY startup cursor query={need_cursor}");
            if need_cursor && writer.write_all(HOME).is_err() {
                return;
            }
            drain.run(writer, || {});
        });
        Self {
            reply: Some(reply),
            partial: Vec::new(),
            scanned: 0,
        }
    }

    pub(crate) fn packet(&mut self, bytes: &[u8]) -> Vec<u8> {
        if self.reply.is_none() {
            return bytes.to_vec();
        }
        let mut frame = std::mem::take(&mut self.partial);
        frame.extend_from_slice(bytes);
        let mut start = 0;
        // Only accept a cursor query in the initial run of CSI sequences.
        // Control sequences can straddle pipe reads. Never strip application
        // queries after the first printable output, or after the initial DSR.
        while start < frame.len() {
            if self.scanned + start >= PREAMBLE || frame[start] != 0x1b {
                self.reply.take();
                break;
            }
            let rest = &frame[start..];
            if rest.len() > 1 && rest[1] != b'[' {
                self.reply.take();
                break;
            }
            let end = rest
                .iter()
                .skip(2)
                .take(PREAMBLE)
                .position(|b| (0x40..=0x7e).contains(b));
            let Some(length) = end.map(|i| i + 3) else {
                if rest.len() >= PREAMBLE {
                    self.reply.take();
                } else {
                    self.partial = frame.split_off(start);
                }
                break;
            };
            if &rest[..length] == REPORT {
                // A late query must reach the emulator if the writer has
                // already timed out. Suppress only requests answered here.
                if self.reply.take().is_some_and(|tx| tx.send(()).is_ok()) {
                    frame.drain(start..start + length);
                }
                break;
            }
            start += length;
        }
        self.scanned += start;
        frame
    }

    pub(crate) fn finish(self) -> Vec<u8> {
        self.partial
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pty_queue;
    use std::io;
    struct Capture(mpsc::Sender<Vec<u8>>);
    impl Write for Capture {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.send(buf.to_owned()).unwrap();
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    fn fixture() -> (Startup, pty_queue::Writer, mpsc::Receiver<Vec<u8>>) {
        let (writer, drain) = pty_queue::channel();
        let (tx, rx) = mpsc::channel();
        (Startup::attach(Capture(tx), drain), writer, rx)
    }
    #[test]
    fn replies_once_before_queued_input_at_every_split() {
        let stream = b"\x1b[?9001h\x1b[?1004h\x1b[6nReady\x1b[6n";
        for split in 0..=stream.len() {
            let (mut startup, writer, rx) = fixture();
            writer.send(b"input");
            let mut shown = startup.packet(&stream[..split]);
            shown.extend(startup.packet(&stream[split..]));
            shown.extend(startup.finish());
            assert_eq!(shown, b"\x1b[?9001h\x1b[?1004hReady\x1b[6n");
            drop(writer);
            assert_eq!(
                rx.into_iter().flatten().collect::<Vec<_>>(),
                b"\x1b[1;1Rinput"
            );
        }
    }
    #[test]
    fn ordinary_output_and_unfinished_sequences_are_lossless() {
        for stream in [
            &b"app\x1b[6n"[..],
            b"\x1b[",
            b"\x1b[?25l\x1b",
            b"\x1b]title\x07",
        ] {
            let (mut startup, writer, rx) = fixture();
            let mut shown = Vec::new();
            for byte in stream {
                shown.extend(startup.packet(&[*byte]))
            }
            shown.extend(startup.finish());
            assert_eq!(shown, stream);
            drop(writer);
            assert!(rx.into_iter().next().is_none());
        }
    }
    #[test]
    fn unanswered_or_late_queries_are_delegated_to_terminal() {
        let (tx, rx) = mpsc::sync_channel(0);
        drop(rx);
        let mut s = Startup {
            reply: Some(tx),
            partial: Vec::new(),
            scanned: 0,
        };
        assert_eq!(s.packet(REPORT), REPORT);
    }
}
