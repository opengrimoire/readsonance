/// What a book may ask for. The defaults leave room for large illustrated books.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Files in the archive.
    pub entries: usize,
    /// Size of one file after decompression, in bytes.
    pub entry_bytes: u64,
    /// Size of one text file after decompression, in bytes.
    pub text_bytes: u64,
    /// Everything that is read from one archive, in bytes. A file that is read again counts once.
    pub total_bytes: u64,
    /// How many times larger than its compressed form a file can be.
    pub compression_ratio: u64,
    /// Files smaller than this are not checked for their ratio, because repeated markup compresses
    /// very well.
    pub ratio_free_bytes: u64,
    /// Nodes in one document.
    pub nodes: usize,
    /// Elements inside each other in one document.
    pub depth: usize,
    /// Attributes of one element.
    pub attributes: usize,
    /// Documents in the reading order.
    pub sections: usize,
    /// Memory for the text of all sections together, in bytes.
    pub text_memory: usize,
    /// Entries of the table of contents. The rest is left out.
    pub contents: usize,
    /// Size of a file of another format, which a web view converts in memory, in bytes.
    pub converted_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        const MEBIBYTE: u64 = 1024 * 1024;
        Self {
            entries: 20_000,
            entry_bytes: 256 * MEBIBYTE,
            text_bytes: 32 * MEBIBYTE,
            total_bytes: 2048 * MEBIBYTE,
            compression_ratio: 200,
            ratio_free_bytes: MEBIBYTE,
            nodes: 1_000_000,
            depth: 512,
            attributes: 10_000,
            sections: 10_000,
            text_memory: 256 * 1024 * 1024,
            contents: 10_000,
            converted_bytes: 256 * MEBIBYTE,
        }
    }
}
