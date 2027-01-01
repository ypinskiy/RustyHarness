//! Bounded asynchronous capture for child-process output.
//!
//! Finite limits retain a full prefix and a rolling tail so callers can
//! produce a useful head/tail truncation without buffering the entire
//! stream. `usize::MAX` deliberately means uncapped and never preallocates
//! based on that value.

use std::io;
use tokio::io::{AsyncRead, AsyncReadExt};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedOutput {
    pub bytes: Vec<u8>,
    pub total_bytes: u64,
    pub truncated: bool,
}

/// # Errors
///
/// Returns an I/O error when the input stream cannot be read.
pub async fn read_capped<R: AsyncRead + Unpin>(
    mut reader: R,
    max_bytes: usize,
) -> io::Result<CapturedOutput> {
    let uncapped = max_bytes == usize::MAX;
    let keep = if uncapped { 0 } else { (max_bytes / 2).max(1) };
    let mut full = Vec::new();
    let mut tail = Vec::new();
    let mut total_bytes = 0u64;
    let mut chunk = [0u8; 8192];

    loop {
        let read = reader.read(&mut chunk).await?;
        if read == 0 {
            break;
        }
        total_bytes = total_bytes.saturating_add(read as u64);
        if uncapped || full.len() < max_bytes {
            let take = if uncapped {
                read
            } else {
                (max_bytes - full.len()).min(read)
            };
            full.extend_from_slice(&chunk[..take]);
        }
        if !uncapped {
            tail.extend_from_slice(&chunk[..read]);
            if tail.len() > keep {
                let excess = tail.len() - keep;
                tail.drain(..excess);
            }
        }
    }

    let truncated = !uncapped && total_bytes > max_bytes as u64;
    let bytes = if truncated {
        let mut output = full[..keep.min(full.len())].to_vec();
        output.extend_from_slice(b"\n... [output truncated] ...\n");
        output.extend_from_slice(&tail);
        output
    } else {
        full
    };
    Ok(CapturedOutput {
        bytes,
        total_bytes,
        truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn finite_capture_is_bounded_and_keeps_tail() {
        let input = b"0123456789abcdef".repeat(1024);
        let captured = read_capped(&input[..], 32).await.unwrap();
        assert!(captured.truncated);
        assert!(captured.total_bytes > 32);
        assert!(captured.bytes.len() < 200);
        assert!(captured.bytes.starts_with(b"0123"));
        assert!(captured.bytes.ends_with(b"abcdef"));
    }

    #[tokio::test]
    async fn uncapped_capture_does_not_preallocate_huge_buffers() {
        let captured = read_capped(&b"hello"[..], usize::MAX).await.unwrap();
        assert!(!captured.truncated);
        assert_eq!(captured.bytes, b"hello");
    }
}
