//! What the `println!`/`eprintln!` shadows in `main` write through: a line
//! to stdout or stderr, with any error dropped.

use std::fmt::Arguments;
use std::io::Write;

/// Writes `args` and a newline to `out`. A failed write is dropped: there is
/// nowhere left to report a console that is gone.
pub(crate) fn line(out: &mut impl Write, args: Arguments) {
    let _ = writeln!(out, "{args}");
}

#[cfg(test)]
mod tests {
    use std::io::{self, Write};

    use super::line;

    /// A pipe whose reader went away.
    struct Closed;

    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        }
    }

    #[test]
    fn a_closed_console_is_not_a_panic() {
        line(&mut Closed, format_args!("rbxstudio: {}", "still running"));
    }

    #[test]
    fn a_line_ends_with_a_newline() {
        let mut out = Vec::new();
        line(&mut out, format_args!("loading {}…", "Place.rbxl"));
        assert_eq!(out, "loading Place.rbxl…\n".as_bytes());
    }
}
