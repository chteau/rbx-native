//! A zip of files kept as they are, each starting where it can be mapped
//! into memory.

/// Android's own padding field: the alignment, then zeros.
const PADDING: u16 = 0xd935;
/// 1980-01-01, the first day a zip knows.
const DATE: u16 = 0x21;

#[derive(Default)]
pub(super) struct Zip {
    bytes: Vec<u8>,
    directory: Vec<u8>,
    files: u16,
}

/// The parts Android signs apart.
pub(super) struct Parts {
    pub files: Vec<u8>,
    pub directory: Vec<u8>,
    /// The end record, saying the directory follows the files directly.
    pub end: Vec<u8>,
}

/// Where in the end record the directory's place is.
pub(super) const DIRECTORY_AT: usize = 16;

fn place(at: usize) -> Result<u32, String> {
    u32::try_from(at).map_err(|_| "the game is too big for a phone app (4 GB)".to_owned())
}

impl Zip {
    pub(super) fn add(&mut self, name: &str, bytes: &[u8], align: usize) -> Result<(), String> {
        self.put(name, bytes, align, 0o644)
    }

    /// [`Zip::add`] for a file that may be run once unpacked.
    pub(super) fn add_program(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        self.put(name, bytes, 4, 0o755)
    }

    fn put(&mut self, name: &str, bytes: &[u8], align: usize, mode: u32) -> Result<(), String> {
        let start = place(self.bytes.len())?;
        let size = place(bytes.len())?;
        let named = u16::try_from(name.len()).map_err(|_| "a file's name is too long")?;
        let mut common = Vec::new();
        // Version 1.0, names in UTF-8, stored.
        for field in [10u16, 0x800, 0, 0, DATE] {
            common.extend(field.to_le_bytes());
        }
        common.extend(crc32fast::hash(bytes).to_le_bytes());
        common.extend(size.to_le_bytes());
        common.extend(size.to_le_bytes());
        common.extend(named.to_le_bytes());

        let unpadded = self.bytes.len() + 30 + name.len() + 6;
        let padding = unpadded.next_multiple_of(align) - unpadded;
        self.bytes.extend(b"PK\x03\x04");
        self.bytes.extend(&common);
        self.bytes.extend((padding as u16 + 6).to_le_bytes());
        self.bytes.extend(name.as_bytes());
        self.bytes.extend(PADDING.to_le_bytes());
        self.bytes.extend((padding as u16 + 2).to_le_bytes());
        self.bytes.extend((align as u16).to_le_bytes());
        self.bytes.resize(self.bytes.len() + padding, 0);
        self.bytes.extend(bytes);

        // Made on a Unix, whose file modes these are.
        self.directory.extend(b"PK\x01\x02\x0a\x03");
        self.directory.extend(&common);
        // No extra field, comment, disk or attributes of its content.
        self.directory.extend([0; 8]);
        self.directory
            .extend(((0o100_000 | mode) << 16).to_le_bytes());
        self.directory.extend(start.to_le_bytes());
        self.directory.extend(name.as_bytes());
        self.files += 1;
        Ok(())
    }

    pub(super) fn finish(self) -> Result<Parts, String> {
        let mut end = b"PK\x05\x06\0\0\0\0".to_vec();
        end.extend(self.files.to_le_bytes());
        end.extend(self.files.to_le_bytes());
        end.extend(place(self.directory.len())?.to_le_bytes());
        end.extend(place(self.bytes.len())?.to_le_bytes());
        end.extend([0, 0]);
        Ok(Parts {
            files: self.bytes,
            directory: self.directory,
            end,
        })
    }
}
