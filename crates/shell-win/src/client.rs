//! A client of the running app's pipe (the MCP bridge, `swiftpeek <file>` handing a file
//! over, `swiftpeek quit`). Plain `std` I/O: a named pipe opens like a file.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};
use std::time::{Duration, Instant};

use swiftpeek_protocol::Outcome;
use swiftpeek_protocol::wire::{self, ClientMsg, Hello};

/// `ERROR_PIPE_BUSY`: every instance is taken; another one is being created.
const PIPE_BUSY: i32 = 231;

/// A connection to the app.
#[derive(Debug)]
pub struct Client {
    reader: BufReader<File>,
    writer: File,
}

impl Client {
    /// Connects to `pipe`, retrying for up to `wait` while it does not exist yet (the app is
    /// starting) or is busy.
    ///
    /// # Errors
    /// When the pipe cannot be opened in time.
    pub fn connect(pipe: &str, wait: Duration) -> io::Result<Self> {
        let start = Instant::now();
        loop {
            match std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(pipe)
            {
                Ok(f) => {
                    let writer = f.try_clone()?;
                    return Ok(Self {
                        reader: BufReader::new(f),
                        writer,
                    });
                }
                Err(e) => {
                    let retry =
                        e.kind() == io::ErrorKind::NotFound || e.raw_os_error() == Some(PIPE_BUSY);
                    if !retry || start.elapsed() >= wait {
                        return Err(e);
                    }
                    std::thread::sleep(Duration::from_millis(15));
                }
            }
        }
    }

    fn exchange(&mut self, msg: &ClientMsg) -> io::Result<String> {
        let mut line = wire::encode_client(msg);
        line.push('\n');
        self.writer.write_all(line.as_bytes())?;
        self.writer.flush()?;
        let mut reply = String::new();
        if self.reader.read_line(&mut reply)? == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "the app closed the connection",
            ));
        }
        Ok(reply)
    }

    /// Asks who the app is.
    ///
    /// # Errors
    /// I/O errors, or an answer that is not a SwiftPeek hello.
    pub fn hello(&mut self) -> io::Result<Hello> {
        let reply = self.exchange(&ClientMsg::Hello)?;
        wire::decode_hello(reply.trim_end()).map_err(io::Error::other)
    }

    /// Sends a message and reads its outcome.
    ///
    /// # Errors
    /// I/O errors, or an answer that is not an outcome.
    pub fn send(&mut self, msg: &ClientMsg) -> io::Result<Outcome> {
        let reply = self.exchange(msg)?;
        wire::decode_outcome(reply.trim_end()).map_err(io::Error::other)
    }
}
