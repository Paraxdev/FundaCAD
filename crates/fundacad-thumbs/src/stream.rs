use std::io::{Error, ErrorKind, Read, Result, Seek, SeekFrom};

use windows::Win32::System::Com::{IStream, STREAM_SEEK_CUR, STREAM_SEEK_END, STREAM_SEEK_SET};

pub struct Stream(pub IStream);

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        let most = u32::try_from(buf.len()).unwrap_or(u32::MAX);
        let mut read = 0;
        // SAFETY: the stream writes at most `most` bytes, which the buffer holds.
        unsafe { self.0.Read(buf.as_mut_ptr().cast(), most, Some(&mut read)) }.ok()?;
        Ok(read.min(most) as usize)
    }
}

impl Seek for Stream {
    fn seek(&mut self, to: SeekFrom) -> Result<u64> {
        let (by, origin) = match to {
            SeekFrom::Start(at) => {
                (i64::try_from(at).map_err(|_| Error::from(ErrorKind::InvalidInput))?, STREAM_SEEK_SET)
            }
            SeekFrom::Current(by) => (by, STREAM_SEEK_CUR),
            SeekFrom::End(by) => (by, STREAM_SEEK_END),
        };
        let mut at = 0;
        // SAFETY: `at` outlives the call.
        unsafe { self.0.Seek(by, origin, Some(&mut at)) }?;
        Ok(at)
    }
}
