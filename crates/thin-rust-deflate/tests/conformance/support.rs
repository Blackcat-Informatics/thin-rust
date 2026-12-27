// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Generated inputs, and streams built one bit at a time.
#![expect(
    clippy::cast_possible_truncation,
    reason = "each value fits the field that receives it"
)]

use thin_rust_crc32::Crc32;
use thin_rust_deflate::{Error, GzipDecoder, Inflater, Status, inflate};

/// A method that sets one limit of a decoder.
pub(crate) type SetLimit = fn(&mut GzipDecoder, u64);

/// A 64-bit linear congruential generator, read from its top bits.
pub(crate) struct Random(u64);

impl Random {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed ^ 0x2545_F491_4F6C_DD1D)
    }

    /// The next value below `bound`.
    pub(crate) fn below(&mut self, bound: usize) -> usize {
        self.0 = self.0.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(1);
        (self.0 >> 33) as usize % bound
    }

    pub(crate) fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.below(256) as u8).collect()
    }
}

/// Words of a small vocabulary in random order.
pub(crate) fn text(len: usize, seed: u64) -> Vec<u8> {
    const WORDS: &str = "the subject predicate object graph literal of and a resource language \
                         datatype blank node triple quad";
    let words: Vec<&str> = WORDS.split(' ').collect();
    let mut random = Random::new(seed);
    let mut out = Vec::with_capacity(len + 16);
    while out.len() < len {
        out.extend_from_slice(words[random.below(words.len())].as_bytes());
        out.push(if random.below(12) == 0 { b'\n' } else { b' ' });
    }
    out.truncate(len);
    out
}

/// Lines that differ in a number.
pub(crate) fn lines(len: usize, seed: u64) -> Vec<u8> {
    let mut random = Random::new(seed);
    let mut out = Vec::with_capacity(len + 128);
    while out.len() < len {
        let n = random.below(1000);
        let line = format!("<http://example.org/s{n}> <http://example.org/p> \"v{n}\" .\n");
        out.extend_from_slice(line.as_bytes());
    }
    out.truncate(len);
    out
}

/// The result for a whole stream. An error must be the same one, at the same
/// offset, when the input arrives one byte at a time and leaves through a
/// small slice.
pub(crate) fn decode(raw: &[u8]) -> Result<Vec<u8>, Error> {
    let whole = inflate::decompress(raw);
    let mut inflater = Inflater::new();
    let mut out = Vec::new();
    let mut room = [0; 7];
    let mut pieces = raw.chunks(1);
    let mut piece: &[u8] = &[];
    let in_pieces = loop {
        match inflater.feed(piece, &mut room) {
            Err(error) => break Err(error),
            Ok(progress) => {
                out.extend_from_slice(&room[..progress.written]);
                piece = &piece[progress.consumed..];
                match progress.status {
                    Status::StreamEnd => break Ok(true),
                    Status::OutputFull => {}
                    Status::NeedsInput => match pieces.next() {
                        Some(next) => piece = next,
                        None => break Ok(false),
                    },
                }
            }
        }
    };
    match in_pieces {
        Err(error) => {
            assert_eq!(whole, Err(error));
            assert_eq!(inflater.feed(raw, &mut room), Err(error), "an error stays");
        }
        Ok(ended) => {
            if let Ok(bytes) = &whole {
                assert_eq!(bytes, &out);
            }
            assert!(ended || whole.is_err());
        }
    }
    whole
}

/// A writer of the bit order of RFC 1951 §3.1.1.
#[derive(Default)]
pub(crate) struct Bits {
    out: Vec<u8>,
    acc: u32,
    count: u32,
}

impl Bits {
    /// A field, least significant bit first.
    pub(crate) fn put(&mut self, value: u32, count: u32) {
        for bit in 0..count {
            self.acc |= ((value >> bit) & 1) << self.count;
            self.count += 1;
            if self.count == 8 {
                self.out.push(self.acc as u8);
                (self.acc, self.count) = (0, 0);
            }
        }
    }

    /// A Huffman code, most significant bit first.
    pub(crate) fn code(&mut self, code: u32, len: u32) {
        for bit in (0..len).rev() {
            self.put(code >> bit, 1);
        }
    }

    pub(crate) fn align(&mut self) {
        while self.count > 0 {
            self.put(0, 1);
        }
    }

    pub(crate) fn finish(mut self) -> Vec<u8> {
        self.align();
        self.out
    }

    /// The offset of the byte that takes the next bit.
    pub(crate) fn offset(&self) -> u64 {
        self.out.len() as u64
    }

    /// A literal/length symbol of the fixed code (RFC 1951 §3.2.6).
    pub(crate) fn fixed(&mut self, symbol: u32) {
        match symbol {
            0..=143 => self.code(0x30 + symbol, 8),
            144..=255 => self.code(0x190 + symbol - 144, 9),
            256..=279 => self.code(symbol - 256, 7),
            _ => self.code(0xC0 + symbol - 280, 8),
        }
    }

    pub(crate) fn header(&mut self, last: bool, kind: u32) {
        self.put(u32::from(last), 1);
        self.put(kind, 2);
    }

    /// A stored block of at most 65535 bytes.
    pub(crate) fn stored(&mut self, data: &[u8], last: bool) {
        self.header(last, 0);
        self.align();
        let len = data.len() as u16;
        self.out.extend_from_slice(&len.to_le_bytes());
        self.out.extend_from_slice(&(!len).to_le_bytes());
        self.out.extend_from_slice(data);
    }

    /// The header of a last dynamic block. The code-length code gives the
    /// symbols 0 to 15 four bits each, and every length is written out.
    pub(crate) fn dynamic(&mut self, litlen: &[u8], dist: &[u8]) {
        self.header(true, 2);
        self.put((litlen.len() - 257) as u32, 5);
        self.put((dist.len() - 1) as u32, 5);
        self.put(19 - 4, 4);
        // Three symbols that repeat lengths come first and have no code here.
        for at in 0..19 {
            self.put(if at < 3 { 0 } else { 4 }, 3);
        }
        for &len in litlen.iter().chain(dist) {
            self.code(u32::from(len), 4);
        }
    }
}

/// The canonical codes for `lengths` (RFC 1951 §3.2.2).
pub(crate) fn canonical(lengths: &[u8]) -> Vec<u32> {
    let mut codes = vec![0; lengths.len()];
    let mut next = 0;
    for len in 1..=15 {
        for (code, _) in codes.iter_mut().zip(lengths).filter(|(_, l)| **l == len) {
            *code = next;
            next += 1;
        }
        next <<= 1;
    }
    codes
}

/// A gzip member around `body` whose trailer describes `payload`.
pub(crate) fn member(flags: u8, body: &[u8], payload: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1f, 0x8b, 8, flags, 0, 0, 0, 0, 0, 255];
    out.extend_from_slice(body);
    out.extend_from_slice(&Crc32::checksum(payload).to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out
}
